//! NAS 引擎的核心无状态执行逻辑。

use crate::ast::{AssignOp, ComparisonOp, ConditionExpr, Path, PathSegment, Spanned, Statement, Span};
use crate::error::{NasError, ConstraintViolation, Evidence, Context, Location, SchemaType};
use crate::value::Value;
use crate::parser::parse;
use serde_json::Value as JsonValue;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use ariadne::Source;
use std::borrow::Cow;

/// 执行状态封装
#[derive(Debug, Clone, PartialEq)]
pub struct State(pub Value);

impl State {
    pub fn new() -> Self {
        State(Value::object())
    }

    pub fn to_json(&self) -> JsonValue {
        // Filter __nas__
        let mut v = self.0.0.clone();
        if let Some(obj) = v.as_object_mut() {
            obj.remove("__nas__");
        }
        v
    }

    pub fn to_full_json(&self) -> JsonValue {
        self.0.0.clone()
    }
}

/// 状态差异对象
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StateDiff {
    pub added: HashMap<String, Value>,
    pub removed: HashMap<String, Value>,
    pub modified: HashMap<String, (Value, Value)>,
}

impl StateDiff {
    pub fn new() -> Self {
        Self {
            added: HashMap::new(),
            removed: HashMap::new(),
            modified: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.modified.is_empty()
    }
}

/// 执行步骤记录
#[derive(Debug, Clone, PartialEq)]
pub struct ExecStep {
    pub line: usize,
    pub code: String,
    pub old_val: String,
    pub new_val: String,
    pub comment: Option<String>,
}

#[derive(Debug)]
pub struct ExecutionInput {
    pub script: String,
    pub initial_state: State,
}

#[derive(Debug)]
pub struct ExecutionOutput {
    pub final_state: Option<State>,
    pub error: Option<NasError>,
    pub diff: Option<StateDiff>,
    pub trace: Vec<ExecStep>,
}

pub fn execute(input: ExecutionInput) -> ExecutionOutput {
    let mut state = input.initial_state.clone();
    let mut trace = Vec::new();

    // 1. Parse
    let ast = match parse(&input.script) {
        Ok(ast) => ast,
        Err(e) => return ExecutionOutput { final_state: None, error: Some(e), diff: None, trace },
    };

    // 2. Execute
    let source = Source::from(input.script.as_str());
    let mut context_stack = Vec::new();

    match execute_block(&mut state, &ast, &mut context_stack, &source, &input.script, &mut trace) {
        Ok(_) => {
            let diff = compute_diff(&input.initial_state.to_json(), &state.to_json());
            ExecutionOutput { final_state: Some(state), error: None, diff: Some(diff), trace }
        },
        Err(e) => {
            let diff = compute_diff(&input.initial_state.to_json(), &state.to_json());
            ExecutionOutput { final_state: Some(state), error: Some(e), diff: Some(diff), trace }
        },
    }
}

fn compute_diff(old: &JsonValue, new: &JsonValue) -> StateDiff {
    let mut diff = StateDiff::new();
    diff_recursive(old, new, "".to_string(), &mut diff);
    diff
}

fn diff_recursive(old: &JsonValue, new: &JsonValue, path: String, acc: &mut StateDiff) {
    match (old, new) {
        (JsonValue::Object(old_map), JsonValue::Object(new_map)) => {
            let mut all_keys: HashSet<&String> = old_map.keys().collect();
            all_keys.extend(new_map.keys());

            for key in all_keys {
                let sub_path = if path.is_empty() { key.clone() } else { format!("{}.{}", path, key) };

                match (old_map.get(key), new_map.get(key)) {
                    (Some(old_val), Some(new_val)) => {
                        diff_recursive(old_val, new_val, sub_path, acc);
                    },
                    (None, Some(new_val)) => {
                        acc.added.insert(sub_path, Value(new_val.clone()));
                    },
                    (Some(old_val), None) => {
                        acc.removed.insert(sub_path, Value(old_val.clone()));
                    },
                    (None, None) => unreachable!(),
                }
            }
        },
        (JsonValue::Array(old_arr), JsonValue::Array(new_arr)) => {
            let max_len = std::cmp::max(old_arr.len(), new_arr.len());
            for i in 0..max_len {
                let sub_path = if path.is_empty() { i.to_string() } else { format!("{}.{}", path, i) };

                if i < old_arr.len() && i < new_arr.len() {
                    diff_recursive(&old_arr[i], &new_arr[i], sub_path, acc);
                } else if i >= old_arr.len() {
                    acc.added.insert(sub_path, Value(new_arr[i].clone()));
                } else {
                    acc.removed.insert(sub_path, Value(old_arr[i].clone()));
                }
            }
        },
        (o, n) if o != n => {
            acc.modified.insert(path, (Value(o.clone()), Value(n.clone())));
        },
        _ => {}
    }
}

fn execute_block<'a>(
    state: &mut State,
    statements: &[Spanned<Statement<'a>>],
    context: &mut Vec<PathSegment<'a>>,
    source: &Source<&str>,
    script_str: &str,
    trace: &mut Vec<ExecStep>,
) -> Result<(), NasError> {
    for stmt in statements {
        match &stmt.value {
            Statement::Assignment { path, op, value, comment } => {
                let full_path = resolve_full_path(context, &path.value);
                let json_val = ast_value_to_json(&value.value);

                // Capture old value for trace (approximate for conditional updates)
                let old_val = fmt_val(get_path_val(state, &full_path));

                // Security Guard
                if is_security_violation(&full_path) {
                    return Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Missing,
                        found: Evidence::Path(path_to_string(&full_path)),
                        context: Context::Security("Restricted Path".to_string()),
                        location: span_to_loc(stmt.span, source),
                        source_line: None,
                        current_context: None,
                    }));
                }

                // Check for Table Operation (Condition)
                if let Some(cond_idx) = full_path.iter().position(|s| matches!(s, PathSegment::Condition(_))) {
                    execute_table_op(state, &full_path, cond_idx, op, &json_val, stmt.span, source)?;
                } else {
                    // Standard Execution
                    let res = if is_schema_def(&full_path) {
                        exec_assign(state, &full_path, json_val)
                    } else {
                        match op {
                            AssignOp::Assign => {
                                validate_write(state, &full_path, &json_val, stmt.span, source)?;
                                exec_assign(state, &full_path, json_val)
                            },
                            AssignOp::AddAssign => {
                                validate_const(state, &full_path, stmt.span, source)?;
                                let target_val = get_path_val(state, &full_path);
                                if let Some(JsonValue::Array(_)) = target_val {
                                    let mut elem_path = full_path.clone();
                                    elem_path.push(PathSegment::Index(0));
                                    validate_write(state, &elem_path, &json_val, stmt.span, source)?;
                                } else if is_table(target_val) {
                                    // Table: Skip validate_write on root.
                                } else {
                                    validate_write(state, &full_path, &json_val, stmt.span, source)?;
                                }
                                exec_add_assign(state, &full_path, json_val, stmt.span, source)
                            },
                            AssignOp::SubAssign => {
                                validate_const(state, &full_path, stmt.span, source)?;
                                exec_sub_assign(state, &full_path, json_val, stmt.span, source)
                            },
                        }
                    };

                    if let Err(e) = res {
                        return Err(e);
                    }
                }

                // Capture new value for trace
                let new_val = fmt_val(get_path_val(state, &full_path));

                // Construct trace step
                let line = source.get_offset_line(stmt.span.start).map(|(_, l, _)| l + 1).unwrap_or(0);
                let code_snippet = script_str.get(stmt.span.start..stmt.span.end).unwrap_or("???").trim().to_string();

                trace.push(ExecStep {
                    line,
                    code: code_snippet,
                    old_val,
                    new_val,
                    comment: comment.clone(),
                });
            }
            Statement::Block { path, statements, .. } => {
                let original_len = context.len();
                context.extend(path.value.segments.iter().map(|s| s.value.clone()));
                let res = execute_block(state, statements, context, source, script_str, trace);
                context.truncate(original_len);
                if let Err(e) = res { return Err(e); }
            }
            Statement::Comment(_) => {}
        }
    }
    Ok(())
}

fn is_table(val: Option<&JsonValue>) -> bool {
    val.and_then(|v| v.as_object())
       .and_then(|o| o.get("__type"))
       .and_then(|t| t.as_str())
       == Some("table")
}

// v1.4 Table Operations
fn execute_table_op(
    state: &mut State,
    full_path: &[PathSegment],
    cond_idx: usize,
    op: &AssignOp,
    rhs_val: &JsonValue,
    span: Span,
    source: &Source<&str>
) -> Result<(), NasError> {
    let table_path = &full_path[0..cond_idx];
    let condition = match &full_path[cond_idx] {
        PathSegment::Condition(c) => c,
        _ => unreachable!(),
    };
    let tail_path = &full_path[cond_idx + 1..];

    // Validate schema constraints (Type, Const) before operation
    // For Assign
    if matches!(op, AssignOp::Assign) {
        validate_write(state, full_path, rhs_val, span, source)?;
    } else {
        // For Add/Sub, verify Const (type is checked by operation logic)
        validate_const(state, full_path, span, source)?;
    }

    // Get Table (mutably)
    let table_val = get_mut_path(state, table_path).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Value(Value(JsonValue::Object(serde_json::Map::new()))),
        found: Evidence::Missing,
        context: Context::Execution("Table Operation".to_string()),
        location: span_to_loc(span, source),
        source_line: None,
        current_context: None,
    }))?;

    if !is_table(Some(table_val)) {
         return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Object),
            found: Evidence::Value(Value(table_val.clone())),
            context: Context::Execution("Not a Table".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
    }

    let fields_val = table_val.get("fields").and_then(|f| f.as_array()).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Missing, found: Evidence::Missing, context: Context::Execution("Table Malformed".to_string()), location: span_to_loc(span, source), source_line: None, current_context: None,
    }))?.clone();

    let fields: Vec<String> = fields_val.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect();

    let rows = table_val.get_mut("rows").and_then(|r| r.as_array_mut()).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Missing, found: Evidence::Missing, context: Context::Execution("Table Malformed".to_string()), location: span_to_loc(span, source), source_line: None, current_context: None,
    }))?;

    // Collect indices to modify/delete to avoid borrow issues
    let mut indices_to_process = Vec::new();
    for (i, row_val) in rows.iter().enumerate() {
        if let JsonValue::Array(row) = row_val {
            if eval_condition(condition, row, &fields) {
                indices_to_process.push(i);
            }
        }
    }

    // Process
    if tail_path.is_empty() {
        // Table row delete
        if matches!(op, AssignOp::Assign) && rhs_val.is_null() {
            // Delete rows. We iterate in reverse to keep indices valid.
            for i in indices_to_process.into_iter().rev() {
                rows.remove(i);
            }
        } else {
             return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Missing, found: Evidence::Operation(format!("{:?}", op)),
                context: Context::Execution("Unsupported Table Op".to_string()),
                location: span_to_loc(span, source), source_line: None, current_context: None,
            }));
        }
    } else {
        // Column update
        let col_segment = &tail_path[0];
        let col_name = seg_str(col_segment);

        let col_idx = match fields.iter().position(|f| f == &col_name) {
            Some(i) => i,
            None => {
                // Dynamic column addition?
                if matches!(op, AssignOp::Assign) {
                    return Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Path(col_name), found: Evidence::Missing,
                        context: Context::Execution("Column not found".to_string()),
                        location: span_to_loc(span, source), source_line: None, current_context: None,
                    }));
                } else {
                    return Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Path(col_name), found: Evidence::Missing,
                        context: Context::Execution("Column not found".to_string()),
                        location: span_to_loc(span, source), source_line: None, current_context: None,
                    }));
                }
            }
        };

        for i in indices_to_process {
            if let Some(row) = rows.get_mut(i).and_then(|r| r.as_array_mut()) {
                if col_idx < row.len() {
                    let cell = &mut row[col_idx];
                    // Apply operation
                    match op {
                        AssignOp::Assign => {
                            // TODO: Validate?
                            *cell = rhs_val.clone();
                        },
                        AssignOp::AddAssign => {
                            let current_opt = cell.as_f64();
                            let rhs_opt = rhs_val.as_f64();

                            if let (Some(a), Some(b)) = (current_opt, rhs_opt) {
                                let res = a + b;
                                *cell = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
                            } else {
                                return Err(NasError::single(ConstraintViolation {
                                    expected: Evidence::Type(SchemaType::Number),
                                    found: Evidence::Value(Value(cell.clone())),
                                    context: Context::Execution("Table AddAssign Type Mismatch".to_string()),
                                    location: span_to_loc(span, source),
                                    source_line: None,
                                    current_context: None,
                                }));
                            }
                        },
                        AssignOp::SubAssign => {
                            let current_opt = cell.as_f64();
                            let rhs_opt = rhs_val.as_f64();

                            if let (Some(a), Some(b)) = (current_opt, rhs_opt) {
                                let res = a - b;
                                *cell = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
                            } else {
                                return Err(NasError::single(ConstraintViolation {
                                    expected: Evidence::Type(SchemaType::Number),
                                    found: Evidence::Value(Value(cell.clone())),
                                    context: Context::Execution("Table SubAssign Type Mismatch".to_string()),
                                    location: span_to_loc(span, source),
                                    source_line: None,
                                    current_context: None,
                                }));
                            }
                        },
                    }
                }
            }
        }
    }

    Ok(())
}

fn eval_condition(cond: &ConditionExpr, row: &[JsonValue], fields: &[String]) -> bool {
    match cond {
        ConditionExpr::Comparison { field, op, value } => {
            let field_name = field.to_string();
            let idx = match fields.iter().position(|f| *f == field_name) {
                Some(i) => i,
                None => return false,
            };
            if idx >= row.len() { return false; }
            let cell_val = &row[idx];
            let target_val = ast_value_to_json(&value.value);

            compare_values(cell_val, op, &target_val)
        },
        ConditionExpr::And(l, r) => eval_condition(l, row, fields) && eval_condition(r, row, fields),
        ConditionExpr::Or(l, r) => eval_condition(l, row, fields) || eval_condition(r, row, fields),
    }
}

fn compare_values(left: &JsonValue, op: &ComparisonOp, right: &JsonValue) -> bool {
    match (left, right) {
        (JsonValue::Number(l), JsonValue::Number(r)) => {
            let l_f = l.as_f64().unwrap_or(0.0);
            let r_f = r.as_f64().unwrap_or(0.0);
            match op {
                ComparisonOp::Eq => (l_f - r_f).abs() < f64::EPSILON,
                ComparisonOp::Ne => (l_f - r_f).abs() > f64::EPSILON,
                ComparisonOp::Gt => l_f > r_f,
                ComparisonOp::Lt => l_f < r_f,
                ComparisonOp::Ge => l_f >= r_f,
                ComparisonOp::Le => l_f <= r_f,
            }
        },
        (JsonValue::String(l), JsonValue::String(r)) => {
            match op {
                ComparisonOp::Eq => l == r,
                ComparisonOp::Ne => l != r,
                ComparisonOp::Gt => l > r,
                ComparisonOp::Lt => l < r,
                ComparisonOp::Ge => l >= r,
                ComparisonOp::Le => l <= r,
            }
        },
        // Bool/Null Eq/Ne
        (l, r) => {
            match op {
                ComparisonOp::Eq => l == r,
                ComparisonOp::Ne => l != r,
                _ => false,
            }
        }
    }
}

fn fmt_val(val: Option<&JsonValue>) -> String {
    match val {
        Some(v) => v.to_string(),
        None => "undefined".to_string(),
    }
}

fn resolve_full_path<'a>(context: &[PathSegment<'a>], local_path: &Path<'a>) -> Vec<PathSegment<'a>> {
    let mut full = Vec::with_capacity(context.len() + local_path.segments.len());
    full.extend_from_slice(context);
    full.extend(local_path.segments.iter().map(|s| s.value.clone()));
    full
}

fn is_security_violation(path: &[PathSegment]) -> bool {
    if let Some(first) = path.first() {
        if seg_str(first) == "__nas__" {
            if path.len() < 2 || seg_str(&path[1]) != "schema" {
                return true;
            }
        }
    }
    let is_schema = path.len() >= 2 && seg_str(&path[0]) == "__nas__" && seg_str(&path[1]) == "schema";
    if !is_schema {
        for seg in path {
            if seg_str(seg) == "__attr" {
                return true;
            }
        }
    }
    false
}

fn is_schema_def(path: &[PathSegment]) -> bool {
    path.len() >= 2 && seg_str(&path[0]) == "__nas__" && seg_str(&path[1]) == "schema"
}

fn validate_const(state: &State, path: &[PathSegment], span: crate::ast::Span, source: &Source<&str>) -> Result<(), NasError> {
    for i in (0..path.len()).rev() {
        let sub_path = &path[0..=i];
        if let Some(node) = get_schema_node(state, sub_path) {
            if let Some(attr) = node.get("__attr") {
                if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                    if constraint.contains("const") {
                        let is_parent_check = i < path.len() - 1;
                        let val_exists = get_path_val(state, sub_path).is_some();

                        // v1.4: If path contains condition, we assume we are modifying existing data (query update)
                        let is_conditional_update = sub_path.iter().any(|s| matches!(s, PathSegment::Condition(_)));

                        if is_parent_check || val_exists || is_conditional_update {
                             return Err(NasError::single(ConstraintViolation {
                                expected: Evidence::Constraint("const (immutable)".to_string()),
                                found: Evidence::Operation("Modify".to_string()),
                                context: Context::Validation("Const Check".to_string()),
                                location: span_to_loc(span, source),
                                source_line: None,
                                current_context: None,
                            }));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn validate_write(state: &State, path: &[PathSegment], value: &JsonValue, span: crate::ast::Span, source: &Source<&str>) -> Result<(), NasError> {
    validate_const(state, path, span, source)?;

    let schema_node = get_schema_node(state, path);
    if let Some(node) = schema_node {
        if let Some(attr) = node.get("__attr") {
            if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                if constraint.contains("required") && value.is_null() {
                    return Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Constraint("required".to_string()),
                        found: Evidence::Value(Value(value.clone())),
                        context: Context::Validation("Required Check".to_string()),
                        location: span_to_loc(span, source),
                        source_line: None,
                        current_context: None,
                    }));
                }
            }

            if let Some(type_val) = attr.get("type").and_then(|v| v.as_str()) {
                if type_val != "any" && !value.is_null() {
                    let valid = match type_val {
                        "string" => value.is_string(),
                        "number" => value.is_number(),
                        "boolean" => value.is_boolean(),
                        "array" => value.is_array(),
                        "object" => value.is_object(),
                        _ => true,
                    };
                    if !valid {
                        return Err(NasError::single(ConstraintViolation {
                            expected: Evidence::Type(match type_val {
                                "string" => SchemaType::String,
                                "number" => SchemaType::Number,
                                "boolean" => SchemaType::Boolean,
                                "array" => SchemaType::Array,
                                "object" => SchemaType::Object,
                                _ => SchemaType::Any,
                            }),
                            found: Evidence::Value(Value(value.clone())),
                            context: Context::Validation("Type Check".to_string()),
                            location: span_to_loc(span, source),
                            source_line: None,
                            current_context: None,
                        }));
                    }
                }
            }
        }
    }
    Ok(())
}

fn exec_assign(state: &mut State, path: &[PathSegment], value: JsonValue) -> Result<(), NasError> {
    if value.is_null() {
        delete_at_path(&mut state.0.0, path);
    } else {
        set_create_path(&mut state.0.0, path, value);
    }
    Ok(())
}

fn exec_add_assign(
    state: &mut State,
    path: &[PathSegment],
    rhs: JsonValue,
    span: crate::ast::Span,
    source: &Source<&str>
) -> Result<(), NasError> {
    // Phase 1: Check if Table and Validate
    let is_table_target = if let Some(val) = get_path_val(state, path) {
        is_table(Some(val))
    } else { false };

    if is_table_target {
        // Handle Table logic
        if let JsonValue::Array(new_row) = &rhs {
            // 1. Get fields (Clone to release borrow)
            let fields = {
                let table_val = get_path_val(state, path).unwrap();
                let fields_val = table_val.as_object().unwrap().get("fields")
                    .and_then(|f| f.as_array())
                    .ok_or_else(|| NasError::single(ConstraintViolation {
                        expected: Evidence::Missing, found: Evidence::Missing, context: Context::Execution("Table Malformed".to_string()), location: span_to_loc(span, source), source_line: None, current_context: None,
                    }))?.clone();
                fields_val.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect::<Vec<String>>()
            };

            // 2. Validate row elements
            for (i, cell_val) in new_row.iter().enumerate() {
                if i < fields.len() {
                    let field_name = &fields[i];
                    let mut field_path = path.to_vec();
                    field_path.push(PathSegment::Ident(Cow::Owned(field_name.clone())));
                    validate_write(state, &field_path, cell_val, span, source)?;
                }
            }

            // 3. Mutate
            let table_val_mut = get_mut_path(state, path).unwrap(); // Should exist
            let rows = table_val_mut.as_object_mut().unwrap().get_mut("rows")
                .and_then(|r| r.as_array_mut())
                .unwrap();
            rows.push(rhs);

            return Ok(());
        } else {
             return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Array),
                found: Evidence::Value(Value(rhs)),
                context: Context::Execution("Table Add Row".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }));
        }
    }

    // Phase 2: Standard Logic (Number/Array)
    let target = get_mut_path(state, path).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Value(Value(JsonValue::Null)),
        found: Evidence::Missing,
        context: Context::Execution("AddAssign".to_string()),
        location: span_to_loc(span, source),
        source_line: None,
        current_context: None,
    }))?;

    match target {
        JsonValue::Number(n) => {
            if let JsonValue::Number(rhs_n) = rhs {
                let res = n.as_f64().unwrap_or(0.0) + rhs_n.as_f64().unwrap_or(0.0);
                *target = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
            } else {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Type(SchemaType::Number),
                    found: Evidence::Value(Value(rhs)),
                    context: Context::Execution("AddAssign".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
        }
        JsonValue::Array(arr) => {
            if !rhs.is_null() {
                arr.push(rhs);
            }
        }
        _ => return Err(NasError::single(ConstraintViolation {
             expected: Evidence::Type(SchemaType::Number),
             found: Evidence::Value(Value(target.clone())),
             context: Context::Execution("AddAssign Target".to_string()),
             location: span_to_loc(span, source),
             source_line: None,
             current_context: None,
        })),
    }
    Ok(())
}

fn exec_sub_assign(
    state: &mut State,
    path: &[PathSegment],
    rhs: JsonValue,
    span: crate::ast::Span,
    source: &Source<&str>
) -> Result<(), NasError> {
     let target = get_mut_path(state, path).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Value(Value(JsonValue::Null)),
        found: Evidence::Missing,
        context: Context::Execution("SubAssign".to_string()),
        location: span_to_loc(span, source),
        source_line: None,
        current_context: None,
    }))?;

    match target {
        JsonValue::Number(n) => {
            if let JsonValue::Number(rhs_n) = rhs {
                let res = n.as_f64().unwrap_or(0.0) - rhs_n.as_f64().unwrap_or(0.0);
                *target = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
            } else {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Type(SchemaType::Number),
                    found: Evidence::Value(Value(rhs)),
                    context: Context::Execution("SubAssign".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
        }
        JsonValue::Array(arr) => {
            if !rhs.is_null() {
                if let Some(pos) = arr.iter().position(|x| x == &rhs) {
                    arr.remove(pos);
                }
            }
        }
        _ => return Err(NasError::single(ConstraintViolation {
             expected: Evidence::Type(SchemaType::Number),
             found: Evidence::Value(Value(target.clone())),
             context: Context::Execution("SubAssign Target".to_string()),
             location: span_to_loc(span, source),
             source_line: None,
             current_context: None,
        })),
    }
    Ok(())
}

fn seg_str(seg: &PathSegment) -> String {
    match seg {
        PathSegment::Ident(s) | PathSegment::Quoted(s) | PathSegment::Bracketed(s) => s.to_string(),
        PathSegment::Index(i) => i.to_string(),
        PathSegment::Condition(c) => format!("{:?}", c),
    }
}

fn get_path_val<'a>(state: &'a State, path: &[PathSegment]) -> Option<&'a JsonValue> {
    let mut current = &state.0.0;
    for segment in path {
        // v1.4: cannot traverse through Condition
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array()?.get(*i)?,
            _ => current.as_object()?.get(&seg_str(segment))?,
        }
    }
    Some(current)
}

fn get_mut_path<'a>(state: &'a mut State, path: &[PathSegment]) -> Option<&'a mut JsonValue> {
    let mut current = &mut state.0.0;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array_mut()?.get_mut(*i)?,
            _ => current.as_object_mut()?.get_mut(&seg_str(segment))?,
        }
    }
    Some(current)
}

fn set_create_path(root: &mut JsonValue, path: &[PathSegment], value: JsonValue) {
    if path.is_empty() { *root = value; return; }
    let mut current = root;
    for (idx, segment) in path.iter().enumerate().take(path.len() - 1) {
        if let PathSegment::Condition(_) = segment { return; } // Cannot traverse

        let next_segment = &path[idx + 1];
        let next_is_index = matches!(next_segment, PathSegment::Index(_));
        match segment {
            PathSegment::Index(idx_val) => {
                if !current.is_array() { *current = JsonValue::Array(vec![]); }
                let arr = current.as_array_mut().unwrap();
                if *idx_val >= arr.len() { arr.resize(*idx_val + 1, JsonValue::Null); }
                current = &mut arr[*idx_val];
            }
            key_seg => {
                let key = seg_str(key_seg);
                if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
                let obj = current.as_object_mut().unwrap();
                current = obj.entry(key).or_insert_with(|| {
                    if next_is_index { JsonValue::Array(vec![]) } else { JsonValue::Object(serde_json::Map::new()) }
                });
            }
        }
    }
    let last = path.last().unwrap();
    if let PathSegment::Condition(_) = last { return; }
    match last {
        PathSegment::Index(idx_val) => {
            if !current.is_array() { *current = JsonValue::Array(vec![]); }
            let arr = current.as_array_mut().unwrap();
            if *idx_val >= arr.len() { arr.resize(*idx_val + 1, JsonValue::Null); }
            arr[*idx_val] = value;
        }
        key_seg => {
            let key = seg_str(key_seg);
            if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
            current.as_object_mut().unwrap().insert(key, value);
        }
    }
}

fn delete_at_path(root: &mut JsonValue, path: &[PathSegment]) {
    if path.is_empty() { *root = JsonValue::Null; return; }
    let mut current = root;
    for segment in &path[..path.len()-1] {
        if let PathSegment::Condition(_) = segment { return; }
        let next_val = match segment {
            PathSegment::Index(i) => match current { JsonValue::Array(arr) => arr.get_mut(*i), _ => None },
            key_seg => match current { JsonValue::Object(map) => map.get_mut(&seg_str(key_seg)), _ => None },
        };
        if let Some(v) = next_val { current = v; } else { return; }
        if current.is_null() { return; }
    }
    let last = path.last().unwrap();
    if let PathSegment::Condition(_) = last { return; }
    match last {
        PathSegment::Index(idx_val) => {
            if let JsonValue::Array(arr) = current { if *idx_val < arr.len() { arr.remove(*idx_val); } }
        },
        key_seg => {
            if let JsonValue::Object(map) = current { map.remove(&seg_str(key_seg)); }
        }
    }
}

fn get_schema_node<'a>(state: &State, path: &[PathSegment]) -> Option<JsonValue> {
    let mut cursor = state.0.0.get("__nas__")?.get("schema")?;
    for segment in path {
        // v1.4: Skip conditions in schema lookup
        if let PathSegment::Condition(_) = segment { continue; }

        let next = match segment {
            PathSegment::Index(i) => cursor.get(i.to_string()).or_else(|| cursor.get("0")),
            _ => cursor.get(seg_str(segment)),
        };
        match next {
            Some(v) => cursor = v,
            None => return None,
        }
    }
    Some(cursor.clone())
}

fn ast_value_to_json(val: &crate::ast::Value) -> JsonValue {
    match val {
        crate::ast::Value::Null => JsonValue::Null,
        crate::ast::Value::Bool(b) => JsonValue::Bool(*b),
        crate::ast::Value::Number(n) => serde_json::Number::from_f64(*n).map(JsonValue::Number).unwrap_or(JsonValue::Null),
        crate::ast::Value::String(s) => JsonValue::String(s.to_string()),
        crate::ast::Value::Array(arr) => JsonValue::Array(arr.iter().map(|v| ast_value_to_json(&v.value)).collect()),
        crate::ast::Value::Object(obj) => {
            let mut map = serde_json::Map::new();
            for (k, v) in obj { map.insert(k.to_string(), ast_value_to_json(&v.value)); }
            JsonValue::Object(map)
        },
        crate::ast::Value::Table { fields, rows } => {
            let mut map = serde_json::Map::new();
            map.insert("__type".to_string(), JsonValue::String("table".to_string()));
            map.insert("fields".to_string(), JsonValue::Array(fields.iter().map(|f| JsonValue::String(f.to_string())).collect()));

            let json_rows = rows.iter().map(|row| {
                JsonValue::Array(row.iter().map(|cell| ast_value_to_json(&cell.value)).collect())
            }).collect();
            map.insert("rows".to_string(), JsonValue::Array(json_rows));

            JsonValue::Object(map)
        }
    }
}

fn path_to_string(path: &[PathSegment]) -> String {
    path.iter().map(|s| seg_str(s)).collect::<Vec<_>>().join(".")
}

fn span_to_loc(span: crate::ast::Span, source: &Source<&str>) -> Location {
    let (line, col) = source.get_offset_line(span.start).map(|(_, l, c)| (l + 1, c + 1)).unwrap_or((0, 0));
    Location { line, column: col, offset: span.start }
}
