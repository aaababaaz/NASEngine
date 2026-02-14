//! NAS 引擎的核心无状态执行逻辑。

use crate::ast::{
    AssignOp, ComparisonOp, ConditionExpr, Path, PathSegment, Span, Spanned, Statement,
};
use crate::error::{ConstraintViolation, Context, Evidence, Location, NasError, SchemaType};
use crate::parser::parse_recovery;
use crate::value::Value;
use ariadne::Source;
use serde::Serialize;
use serde_json::Value as JsonValue;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct State(pub Value);

impl State {
    pub fn new() -> Self {
        State(Value::object())
    }

    pub fn to_json(&self) -> JsonValue {
        let mut v = self.0 .0.clone();
        if let Some(obj) = v.as_object_mut() {
            obj.remove("__nas__");
        }
        v
    }

    pub fn to_full_json(&self) -> JsonValue {
        self.0 .0.clone()
    }
}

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

#[derive(Debug, Clone, PartialEq)]
pub struct ExecStep {
    pub line: usize,
    pub path: String, // Full path
    pub code: String,
    pub old_val: String,
    pub new_val: String,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TraceEvent {
    Success(ExecStep),
    Failure(ConstraintViolation),
    Warning(String, usize, String),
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
    pub trace: Vec<TraceEvent>,
}

pub fn execute(input: ExecutionInput) -> ExecutionOutput {
    execute_internal(input)
}

fn execute_internal(input: ExecutionInput) -> ExecutionOutput {
    let mut state = input.initial_state.clone();
    let mut trace = Vec::new();
    let mut violations = Vec::new();

    // Determine atomic mode from initial state
    let atomic = is_atomic(&state);

    let (ast_opt, parse_err) = parse_recovery(&input.script);

    if let Some(e) = parse_err {
        for v in e.violations {
            trace.push(TraceEvent::Failure(v.clone()));
            violations.push(v);
        }
        // If atomic, abort on parse errors
        if atomic {
            let diff = compute_diff(&input.initial_state.to_json(), &state.to_json());
            return ExecutionOutput {
                final_state: Some(state),
                error: Some(NasError { violations }),
                diff: Some(diff),
                trace,
            };
        }
    }

    let ast = ast_opt.unwrap_or_default();

    let source = Source::from(input.script.as_str());
    let mut context_stack = Vec::new();

    let exec_res = execute_block(
        &mut state,
        &ast,
        &mut context_stack,
        &source,
        &input.script,
        &mut trace,
        &mut violations,
        atomic,
    );

    let final_error = if violations.is_empty() {
        None
    } else {
        Some(NasError { violations })
    };
    let diff = compute_diff(&input.initial_state.to_json(), &state.to_json());

    match exec_res {
        Ok(_) => ExecutionOutput {
            final_state: Some(state),
            error: final_error,
            diff: Some(diff),
            trace,
        },
        Err(_) => ExecutionOutput {
            final_state: Some(state),
            error: final_error,
            diff: Some(diff),
            trace,
        },
    }
}

fn is_atomic(state: &State) -> bool {
    state
        .0
        .get("__nas__")
        .and_then(|n| n.get("settings"))
        .and_then(|s| s.get("transaction_atomic_mode"))
        .and_then(|v| v.as_bool())
        .unwrap_or(true)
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
                let sub_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{}.{}", path, key)
                };

                match (old_map.get(key), new_map.get(key)) {
                    (Some(old_val), Some(new_val)) => {
                        diff_recursive(old_val, new_val, sub_path, acc);
                    }
                    (None, Some(new_val)) => {
                        acc.added.insert(sub_path, Value(new_val.clone()));
                    }
                    (Some(old_val), None) => {
                        acc.removed.insert(sub_path, Value(old_val.clone()));
                    }
                    (None, None) => unreachable!(),
                }
            }
        }
        (JsonValue::Array(old_arr), JsonValue::Array(new_arr)) => {
            let max_len = std::cmp::max(old_arr.len(), new_arr.len());
            for i in 0..max_len {
                let sub_path = if path.is_empty() {
                    i.to_string()
                } else {
                    format!("{}.{}", path, i)
                };

                if i < old_arr.len() && i < new_arr.len() {
                    diff_recursive(&old_arr[i], &new_arr[i], sub_path, acc);
                } else if i >= old_arr.len() {
                    acc.added.insert(sub_path, Value(new_arr[i].clone()));
                } else {
                    acc.removed.insert(sub_path, Value(old_arr[i].clone()));
                }
            }
        }
        (o, n) if o != n => {
            acc.modified
                .insert(path, (Value(o.clone()), Value(n.clone())));
        }
        _ => {}
    }
}

fn execute_block<'a>(
    state: &mut State,
    statements: &[Spanned<Statement<'a>>],
    context: &mut Vec<PathSegment<'a>>,
    source: &Source<&str>,
    script_str: &str,
    trace: &mut Vec<TraceEvent>,
    violations: &mut Vec<ConstraintViolation>,
    atomic: bool,
) -> Result<(), NasError> {
    for stmt in statements {
        if let Statement::ParseError(msg) = &stmt.value {
            let context_str = path_to_string(context);

            if msg.starts_with("POSSIBLE_EMPTY_BLOCK:") {
                let code = msg.strip_prefix("POSSIBLE_EMPTY_BLOCK: ").unwrap_or("?");
                trace.push(TraceEvent::Warning(
                    format!("Empty block: {}", code),
                    span_to_loc(stmt.span, source).line,
                    context_str,
                ));
                continue;
            }

            let violation = ConstraintViolation {
                expected: Evidence::Operation("Valid Statement (Assignment or Block)".to_string()),
                found: Evidence::Token("Invalid Sequence".to_string()),
                context: Context::Parsing(msg.clone()),
                location: span_to_loc(stmt.span, source),
                source_line: None,
                current_context: Some(context_str),
            };
            trace.push(TraceEvent::Failure(violation.clone()));
            violations.push(violation);
            if atomic {
                return Err(NasError {
                    violations: violations.clone(),
                });
            }
            continue;
        }

        let result = match &stmt.value {
            Statement::Assignment {
                path,
                op,
                value,
                comment,
            } => {
                let full_path = resolve_full_path(context, &path.value);
                let full_path_str = path_to_string(&full_path);
                let current_context_str = path_to_string(context);
                let json_val = ast_value_to_json(&value.value);
                let old_val = fmt_val(get_path_val(state, &full_path));

                if is_security_violation(&full_path) {
                    Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Missing,
                        found: Evidence::Path(full_path_str.clone()),
                        context: Context::Security("Restricted Path".to_string()),
                        location: span_to_loc(stmt.span, source),
                        source_line: None,
                        current_context: Some(current_context_str.clone()),
                    }))
                } else {
                    let op_res = if let Some(cond_idx) = full_path
                        .iter()
                        .position(|s| matches!(s, PathSegment::Condition(_)))
                    {
                        execute_table_op(
                            state,
                            &full_path,
                            cond_idx,
                            op,
                            &json_val,
                            stmt.span,
                            source,
                            trace,
                            current_context_str.clone(),
                        )
                    } else if is_schema_def(&full_path) {
                        exec_assign(state, &full_path, json_val)
                    } else {
                        match op {
                            AssignOp::Assign => {
                                validate_write(state, &full_path, &json_val, stmt.span, source)
                                    .and_then(|_| exec_assign(state, &full_path, json_val))
                            }
                            AssignOp::AddAssign => {
                                validate_const(state, &full_path, stmt.span, source)?;
                                exec_add_assign(state, &full_path, json_val, stmt.span, source)
                            }
                            AssignOp::SubAssign => validate_const(
                                state, &full_path, stmt.span, source,
                            )
                            .and_then(|_| {
                                exec_sub_assign(state, &full_path, json_val, stmt.span, source)
                            }),
                        }
                    };

                    match op_res {
                        Ok(_) => {
                            let new_val = fmt_val(get_path_val(state, &full_path));
                            let line = source
                                .get_offset_line(stmt.span.start)
                                .map(|(_, l, _)| l + 1)
                                .unwrap_or(0);
                            let code = script_str
                                .get(stmt.span.start..stmt.span.end)
                                .unwrap_or("?")
                                .trim()
                                .to_string();
                            Ok(ExecStep {
                                line,
                                path: full_path_str,
                                code,
                                old_val,
                                new_val,
                                comment: comment.clone(),
                            })
                        }
                        Err(e) => Err(e),
                    }
                }
            }
            Statement::Block {
                path,
                statements: inner_stmts,
                ..
            } => {
                let original_len = context.len();
                context.extend(path.value.segments.iter().map(|s| s.value.clone()));

                let res = execute_block(
                    state,
                    inner_stmts,
                    context,
                    source,
                    script_str,
                    trace,
                    violations,
                    atomic,
                );
                context.truncate(original_len);
                match res {
                    Ok(_) => Ok(ExecStep {
                        line: 0,
                        path: "".to_string(),
                        code: "".to_string(),
                        old_val: "".to_string(),
                        new_val: "".to_string(),
                        comment: None,
                    }),
                    Err(e) => Err(e),
                }
            }
            Statement::Comment(_) => Ok(ExecStep {
                line: 0,
                path: "".to_string(),
                code: "".to_string(),
                old_val: "".to_string(),
                new_val: "".to_string(),
                comment: None,
            }),
            Statement::ParseError(_) => unreachable!(),
        };

        match result {
            Ok(step) => {
                if !step.code.is_empty() {
                    trace.push(TraceEvent::Success(step));
                }
            }
            Err(e) => {
                for mut v in e.violations {
                    if v.current_context.is_none() {
                        v.current_context = Some(path_to_string(context));
                    }
                    trace.push(TraceEvent::Failure(v.clone()));
                    violations.push(v);
                }
                if atomic {
                    return Err(NasError {
                        violations: violations.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

// ... helper functions ...

fn is_table(val: Option<&JsonValue>) -> bool {
    val.and_then(|v| v.as_object())
        .and_then(|o| o.get("__type"))
        .and_then(|t| t.as_str())
        == Some("table")
}

fn warn_dynamic_column_enabled(state: &State) -> bool {
    state
        .0
        .0
        .get("__nas__")
        .and_then(|n| n.get("settings"))
        .and_then(|s| s.get("table"))
        .and_then(|t| t.get("warn_dynamic_column"))
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
}

fn format_path_with_conditions(path: &[PathSegment]) -> String {
    let mut out = String::new();
    for seg in path {
        match seg {
            PathSegment::Condition(expr) => {
                out.push('[');
                out.push_str(&format_condition_expr(expr));
                out.push(']');
            }
            PathSegment::Index(i) => {
                out.push('[');
                out.push_str(&i.to_string());
                out.push(']');
            }
            _ => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(&seg_str(seg));
            }
        }
    }
    out
}

fn get_val_in_json<'a>(root: &'a JsonValue, path: &[PathSegment]) -> Option<&'a JsonValue> {
    let mut current = root;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array()?.get(*i)?,
            _ => current.as_object()?.get(&seg_str(segment))?,
        };
    }
    Some(current)
}

fn get_mut_val_in_json<'a>(
    root: &'a mut JsonValue,
    path: &[PathSegment],
) -> Option<&'a mut JsonValue> {
    let mut current = root;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array_mut()?.get_mut(*i)?,
            _ => current.as_object_mut()?.get_mut(&seg_str(segment))?,
        };
    }
    Some(current)
}

fn value_path_any_target(
    value: &JsonValue,
    path: &[PathSegment],
    op: &AssignOp,
    span: Span,
    source: &Source<&str>,
) -> Result<bool, NasError> {
    let Some(cond_pos) = path.iter().position(|s| matches!(s, PathSegment::Condition(_))) else {
        return Ok(true);
    };

    let prefix = &path[..cond_pos];
    let condition = match &path[cond_pos] {
        PathSegment::Condition(c) => c,
        _ => unreachable!(),
    };
    let tail = &path[cond_pos + 1..];

    let Some(nested_val) = get_val_in_json(value, prefix) else {
        return Ok(false);
    };
    if nested_val.is_null() {
        return Ok(false);
    }
    if !is_table(Some(nested_val)) {
        return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Object),
            found: Evidence::Value(Value(nested_val.clone())),
            context: Context::Execution("Not a Table".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
    }

    table_op_any_target(nested_val, condition, tail, op, span, source)
}

fn table_op_any_target(
    table_val: &JsonValue,
    condition: &ConditionExpr,
    tail_path: &[PathSegment],
    op: &AssignOp,
    span: Span,
    source: &Source<&str>,
) -> Result<bool, NasError> {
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

    let fields_val = table_val.get("fields").and_then(|f| f.as_array()).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Missing,
            found: Evidence::Missing,
            context: Context::Execution("Table Malformed".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;
    let fields: Vec<String> = fields_val
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();

    let rows = table_val.get("rows").and_then(|r| r.as_array()).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Missing,
            found: Evidence::Missing,
            context: Context::Execution("Table Malformed".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    let mut indices_to_process = Vec::new();
    for (i, row_val) in rows.iter().enumerate() {
        if let JsonValue::Array(row) = row_val {
            if eval_condition(condition, row, &fields) {
                indices_to_process.push(i);
            }
        }
    }
    if indices_to_process.is_empty() {
        return Ok(false);
    }

    if tail_path.is_empty() {
        return Ok(true);
    }

    let col_name = seg_str(&tail_path[0]);
    let col_idx = fields.iter().position(|f| f == &col_name);
    let cell_path = &tail_path[1..];
    let starts_with_condition = cell_path
        .first()
        .is_some_and(|s| matches!(s, PathSegment::Condition(_)));

    if col_idx.is_none() {
        if matches!(op, AssignOp::Assign) && !starts_with_condition {
            return Ok(true);
        }
        if !matches!(op, AssignOp::Assign) {
            return Ok(true);
        }
        return Ok(false);
    }

    if !cell_path.iter().any(|s| matches!(s, PathSegment::Condition(_))) {
        return Ok(true);
    }

    let col_idx = col_idx.unwrap();
    for &i in &indices_to_process {
        let row = rows.get(i).and_then(|r| r.as_array()).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;
        if col_idx >= row.len() {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }));
        }

        let cell = &row[col_idx];
        if value_path_any_target(cell, cell_path, op, span, source)? {
            return Ok(true);
        }
    }

    Ok(false)
}

// ... execute_table_op ...
fn execute_table_op(
    state: &mut State,
    full_path: &[PathSegment],
    cond_idx: usize,
    op: &AssignOp,
    rhs_val: &JsonValue,
    span: Span,
    source: &Source<&str>,
    trace: &mut Vec<TraceEvent>,
    current_context: String,
) -> Result<(), NasError> {
    let table_path = &full_path[0..cond_idx];
    let condition = match &full_path[cond_idx] {
        PathSegment::Condition(c) => c,
        _ => unreachable!(),
    };
    let tail_path = &full_path[cond_idx + 1..];

    let table_val = get_path_val(state, table_path).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Value(Value(JsonValue::Object(serde_json::Map::new()))),
            found: Evidence::Missing,
            context: Context::Execution("Table Operation".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    if !table_op_any_target(table_val, condition, tail_path, op, span, source)? {
        trace.push(TraceEvent::Warning(
            format!(
                "Table condition matched 0 rows: {}",
                format_path_with_conditions(full_path)
            ),
            span_to_loc(span, source).line,
            current_context,
        ));
        return Ok(());
    }

    // Phase 2: conditional validation. If 0 rows match, the statement is a no-op (with warning)
    // and MUST NOT produce validation errors.
    match op {
        AssignOp::Assign => {
            if tail_path.is_empty() {
                validate_const(state, full_path, span, source)?;
            } else {
                validate_write(state, full_path, rhs_val, span, source)?;
            }
        }
        AssignOp::AddAssign | AssignOp::SubAssign => {
            validate_const(state, full_path, span, source)?;
        }
    }

    // Phase 3: apply mutations.
    let warn_dynamic_column = warn_dynamic_column_enabled(state);
    let table_val = get_mut_path(state, table_path).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Value(Value(JsonValue::Object(serde_json::Map::new()))),
            found: Evidence::Missing,
            context: Context::Execution("Table Operation".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    apply_table_op_mut(
        warn_dynamic_column,
        table_val,
        &full_path[0..cond_idx],
        condition,
        tail_path,
        op,
        rhs_val,
        span,
        source,
        trace,
        &current_context,
    )?;

    Ok(())
}

fn apply_table_op_mut(
    warn_dynamic_column: bool,
    table_val: &mut JsonValue,
    table_path_prefix: &[PathSegment],
    condition: &ConditionExpr,
    tail_path: &[PathSegment],
    op: &AssignOp,
    rhs_val: &JsonValue,
    span: Span,
    source: &Source<&str>,
    trace: &mut Vec<TraceEvent>,
    current_context: &str,
) -> Result<bool, NasError> {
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

    let fields_val = table_val
        .get("fields")
        .and_then(|f| f.as_array())
        .ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;
    let mut fields: Vec<String> = fields_val
        .iter()
        .filter_map(|v| v.as_str().map(|s| s.to_string()))
        .collect();

    let rows_val = table_val.get("rows").and_then(|r| r.as_array()).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Missing,
            found: Evidence::Missing,
            context: Context::Execution("Table Malformed".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    let mut indices_to_process = Vec::new();
    for (i, row_val) in rows_val.iter().enumerate() {
        if let JsonValue::Array(row) = row_val {
            if eval_condition(condition, row, &fields) {
                indices_to_process.push(i);
            }
        }
    }

    if indices_to_process.is_empty() {
        return Ok(false);
    }

    if tail_path.is_empty() {
        if matches!(op, AssignOp::Assign) && rhs_val.is_null() {
            let rows = table_val
                .get_mut("rows")
                .and_then(|r| r.as_array_mut())
                .ok_or_else(|| {
                    NasError::single(ConstraintViolation {
                        expected: Evidence::Missing,
                        found: Evidence::Missing,
                        context: Context::Execution("Table Malformed".to_string()),
                        location: span_to_loc(span, source),
                        source_line: None,
                        current_context: None,
                    })
                })?;
            for i in indices_to_process.into_iter().rev() {
                rows.remove(i);
            }
            return Ok(true);
        }

        return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Missing,
            found: Evidence::Operation(format!("{:?}", op)),
            context: Context::Execution("Unsupported Table Op".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
    }

    let col_segment = &tail_path[0];
    let col_name = seg_str(col_segment);
    let cell_path = &tail_path[1..];
    let starts_with_condition = cell_path
        .first()
        .is_some_and(|s| matches!(s, PathSegment::Condition(_)));

    let col_idx = match fields.iter().position(|f| f == &col_name) {
        Some(i) => i,
        None => {
            if matches!(op, AssignOp::Assign) && !starts_with_condition {
                // Dynamic column creation (extend all rows).
                let new_idx = {
                    let fields_json = table_val
                        .get_mut("fields")
                        .and_then(|f| f.as_array_mut())
                        .ok_or_else(|| {
                            NasError::single(ConstraintViolation {
                                expected: Evidence::Missing,
                                found: Evidence::Missing,
                                context: Context::Execution("Table Malformed".to_string()),
                                location: span_to_loc(span, source),
                                source_line: None,
                                current_context: None,
                            })
                        })?;
                    let new_idx = fields_json.len();
                    fields_json.push(JsonValue::String(col_name.clone()));
                    new_idx
                };
                {
                    let rows_json = table_val
                        .get_mut("rows")
                        .and_then(|r| r.as_array_mut())
                        .ok_or_else(|| {
                            NasError::single(ConstraintViolation {
                                expected: Evidence::Missing,
                                found: Evidence::Missing,
                                context: Context::Execution("Table Malformed".to_string()),
                                location: span_to_loc(span, source),
                                source_line: None,
                                current_context: None,
                            })
                        })?;
                    for row_val in rows_json.iter_mut() {
                        let row = row_val.as_array_mut().ok_or_else(|| {
                            NasError::single(ConstraintViolation {
                                expected: Evidence::Missing,
                                found: Evidence::Missing,
                                context: Context::Execution("Table Malformed".to_string()),
                                location: span_to_loc(span, source),
                                source_line: None,
                                current_context: None,
                            })
                        })?;
                        row.push(JsonValue::Null);
                    }
                }
                fields.push(col_name.clone());

                if warn_dynamic_column {
                    let mut p = table_path_prefix.to_vec();
                    p.push(PathSegment::Ident(Cow::Owned(col_name.clone())));
                    trace.push(TraceEvent::Warning(
                        format!("Dynamic column created: {}", format_path_with_conditions(&p)),
                        span_to_loc(span, source).line,
                        current_context.to_string(),
                    ));
                }

                new_idx
            } else if matches!(op, AssignOp::Assign) && starts_with_condition {
                // A nested table operation on a missing column: treat as no-op for this table.
                return Ok(false);
            } else {
                let valid_cols = fields.join(", ");
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Path(format!("Column one of: [{}]", valid_cols)),
                    found: Evidence::Path(col_name),
                    context: Context::Execution("Table Column Missing".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
        }
    };

    let rows = table_val
        .get_mut("rows")
        .and_then(|r| r.as_array_mut())
        .ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;

    if matches!(op, AssignOp::Assign) {
        for i in indices_to_process {
            let row = rows.get_mut(i).and_then(|r| r.as_array_mut()).ok_or_else(|| {
                NasError::single(ConstraintViolation {
                    expected: Evidence::Missing,
                    found: Evidence::Missing,
                    context: Context::Execution("Table Malformed".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                })
            })?;
            if col_idx >= row.len() {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Missing,
                    found: Evidence::Missing,
                    context: Context::Execution("Table Malformed".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }

            if cell_path.is_empty() {
                row[col_idx] = rhs_val.clone();
                continue;
            }

            let mut cell = row[col_idx].clone();
            let mut cell_prefix = Vec::from(table_path_prefix);
            cell_prefix.push(PathSegment::Condition(condition.clone()));
            cell_prefix.push(PathSegment::Ident(Cow::Owned(col_name.clone())));
            apply_op_to_value(
                warn_dynamic_column,
                &mut cell,
                &cell_prefix,
                cell_path,
                op,
                rhs_val,
                span,
                source,
                trace,
                current_context,
            )?;
            row[col_idx] = cell;
        }
        return Ok(true);
    }

    // For += and -= on table cells, enforce statement-level atomicity by computing all updates
    // first, then applying them.
    let mut updates: Vec<(usize, JsonValue)> = Vec::new();
    for &i in &indices_to_process {
        let row = rows.get(i).and_then(|r| r.as_array()).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;
        let cell = row.get(col_idx).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;

        let mut new_cell = cell.clone();
        if cell_path.is_empty() {
            new_cell = match op {
                AssignOp::Assign => unreachable!(),
                AssignOp::AddAssign => match cell {
                    JsonValue::Number(n) => {
                        let rhs_n = rhs_val.as_f64().ok_or_else(|| {
                            NasError::single(ConstraintViolation {
                                expected: Evidence::Type(SchemaType::Number),
                                found: Evidence::Value(Value(rhs_val.clone())),
                                context: Context::Execution("Table AddAssign Type Mismatch".to_string()),
                                location: span_to_loc(span, source),
                                source_line: None,
                                current_context: None,
                            })
                        })?;
                        let cur = n.as_f64().unwrap_or(0.0);
                        serde_json::Number::from_f64(cur + rhs_n)
                            .map(JsonValue::Number)
                            .unwrap_or(JsonValue::Null)
                    }
                    JsonValue::Array(arr) => {
                        if rhs_val.is_null() {
                            JsonValue::Array(arr.clone())
                        } else {
                            let mut next = arr.clone();
                            next.push(rhs_val.clone());
                            JsonValue::Array(next)
                        }
                    }
                    _ => {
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
                AssignOp::SubAssign => match cell {
                    JsonValue::Number(n) => {
                        let rhs_n = rhs_val.as_f64().ok_or_else(|| {
                            NasError::single(ConstraintViolation {
                                expected: Evidence::Type(SchemaType::Number),
                                found: Evidence::Value(Value(rhs_val.clone())),
                                context: Context::Execution("Table SubAssign Type Mismatch".to_string()),
                                location: span_to_loc(span, source),
                                source_line: None,
                                current_context: None,
                            })
                        })?;
                        let cur = n.as_f64().unwrap_or(0.0);
                        serde_json::Number::from_f64(cur - rhs_n)
                            .map(JsonValue::Number)
                            .unwrap_or(JsonValue::Null)
                    }
                    JsonValue::Array(arr) => {
                        if rhs_val.is_null() {
                            JsonValue::Array(arr.clone())
                        } else {
                            let mut next = arr.clone();
                            if let Some(pos) = next.iter().position(|x| x == rhs_val) {
                                next.remove(pos);
                            }
                            JsonValue::Array(next)
                        }
                    }
                    _ => {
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
            };
        } else {
            let mut cell_prefix = Vec::from(table_path_prefix);
            cell_prefix.push(PathSegment::Condition(condition.clone()));
            cell_prefix.push(PathSegment::Ident(Cow::Owned(col_name.clone())));
            apply_op_to_value(
                warn_dynamic_column,
                &mut new_cell,
                &cell_prefix,
                cell_path,
                op,
                rhs_val,
                span,
                source,
                trace,
                current_context,
            )?;
        }

        updates.push((i, new_cell));
    }

    for (i, new_cell) in updates {
        let row = rows.get_mut(i).and_then(|r| r.as_array_mut()).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;
        if col_idx >= row.len() {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Missing,
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }));
        }
        row[col_idx] = new_cell;
    }

    Ok(true)
}

fn apply_op_to_value(
    warn_dynamic_column: bool,
    value: &mut JsonValue,
    value_path_prefix: &[PathSegment],
    path: &[PathSegment],
    op: &AssignOp,
    rhs_val: &JsonValue,
    span: Span,
    source: &Source<&str>,
    trace: &mut Vec<TraceEvent>,
    current_context: &str,
) -> Result<bool, NasError> {
    let Some(cond_pos) = path.iter().position(|s| matches!(s, PathSegment::Condition(_))) else {
        match op {
            AssignOp::Assign => {
                if path.is_empty() {
                    *value = rhs_val.clone();
                } else if rhs_val.is_null() {
                    delete_at_path(value, path);
                } else {
                    set_create_path(value, path, rhs_val.clone());
                }
            }
            AssignOp::AddAssign => {
                apply_add_assign_in_value(value, path, rhs_val.clone(), span, source)?;
            }
            AssignOp::SubAssign => {
                apply_sub_assign_in_value(value, path, rhs_val.clone(), span, source)?;
            }
        }
        return Ok(true);
    };

    let prefix = &path[..cond_pos];
    let condition = match &path[cond_pos] {
        PathSegment::Condition(c) => c,
        _ => unreachable!(),
    };
    let tail = &path[cond_pos + 1..];

    let Some(nested) = (if prefix.is_empty() {
        Some(value)
    } else {
        get_mut_val_in_json(value, prefix)
    }) else {
        return Ok(false);
    };

    if nested.is_null() {
        return Ok(false);
    }
    if !is_table(Some(nested)) {
        return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Object),
            found: Evidence::Value(Value(nested.clone())),
            context: Context::Execution("Not a Table".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
    }

    let mut nested_prefix = value_path_prefix.to_vec();
    nested_prefix.extend_from_slice(prefix);
    apply_table_op_mut(
        warn_dynamic_column,
        nested,
        &nested_prefix,
        condition,
        tail,
        op,
        rhs_val,
        span,
        source,
        trace,
        current_context,
    )
}

fn apply_add_assign_in_value(
    root: &mut JsonValue,
    path: &[PathSegment],
    rhs: JsonValue,
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    let target = if path.is_empty() {
        root
    } else {
        get_mut_val_in_json(root, path).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Value(Value(JsonValue::Null)),
                found: Evidence::Missing,
                context: Context::Execution("AddAssign".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?
    };

    match target {
        JsonValue::Number(n) => {
            if let JsonValue::Number(rhs_n) = rhs {
                let res = n.as_f64().unwrap_or(0.0) + rhs_n.as_f64().unwrap_or(0.0);
                *target = serde_json::Number::from_f64(res)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null);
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
        _ => {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Number),
                found: Evidence::Value(Value(target.clone())),
                context: Context::Execution("AddAssign Target".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }))
        }
    }
    Ok(())
}

fn apply_sub_assign_in_value(
    root: &mut JsonValue,
    path: &[PathSegment],
    rhs: JsonValue,
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    let target = if path.is_empty() {
        root
    } else {
        get_mut_val_in_json(root, path).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Value(Value(JsonValue::Null)),
                found: Evidence::Missing,
                context: Context::Execution("SubAssign".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?
    };

    match target {
        JsonValue::Number(n) => {
            if let JsonValue::Number(rhs_n) = rhs {
                let res = n.as_f64().unwrap_or(0.0) - rhs_n.as_f64().unwrap_or(0.0);
                *target = serde_json::Number::from_f64(res)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null);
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
        _ => {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Number),
                found: Evidence::Value(Value(target.clone())),
                context: Context::Execution("SubAssign Target".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }))
        }
    }
    Ok(())
}

fn format_condition_expr(expr: &ConditionExpr) -> String {
    format_condition_expr_prec(expr, 0)
}

fn format_condition_expr_prec(expr: &ConditionExpr, parent_prec: u8) -> String {
    let prec = match expr {
        ConditionExpr::Comparison { .. } => 3,
        ConditionExpr::And(..) => 2,
        ConditionExpr::Or(..) => 1,
    };

    let s = match expr {
        ConditionExpr::Comparison { field, op, value } => format!(
            "{} {} {}",
            field,
            match op {
                ComparisonOp::Eq => "=",
                ComparisonOp::Ne => "!=",
                ComparisonOp::Gt => ">",
                ComparisonOp::Lt => "<",
                ComparisonOp::Ge => ">=",
                ComparisonOp::Le => "<=",
            },
            ast_value_to_json(&value.value).to_string()
        ),
        ConditionExpr::And(l, r) => format!(
            "{} AND {}",
            format_condition_expr_prec(l, prec),
            format_condition_expr_prec(r, prec)
        ),
        ConditionExpr::Or(l, r) => format!(
            "{} OR {}",
            format_condition_expr_prec(l, prec),
            format_condition_expr_prec(r, prec)
        ),
    };

    if prec < parent_prec {
        format!("({})", s)
    } else {
        s
    }
}

fn eval_condition(cond: &ConditionExpr, row: &[JsonValue], fields: &[String]) -> bool {
    match cond {
        ConditionExpr::Comparison { field, op, value } => {
            let field_name = field.to_string();
            let idx = match fields.iter().position(|f| *f == field_name) {
                Some(i) => i,
                None => return false,
            };
            if idx >= row.len() {
                return false;
            }
            let cell_val = &row[idx];
            let target_val = ast_value_to_json(&value.value);
            compare_values(cell_val, op, &target_val)
        }
        ConditionExpr::And(l, r) => {
            eval_condition(l, row, fields) && eval_condition(r, row, fields)
        }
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
        }
        (JsonValue::String(l), JsonValue::String(r)) => match op {
            ComparisonOp::Eq => l == r,
            ComparisonOp::Ne => l != r,
            ComparisonOp::Gt => l > r,
            ComparisonOp::Lt => l < r,
            ComparisonOp::Ge => l >= r,
            ComparisonOp::Le => l <= r,
        },
        (JsonValue::Bool(l), JsonValue::Bool(r)) => match op {
            ComparisonOp::Eq => l == r,
            ComparisonOp::Ne => l != r,
            ComparisonOp::Gt => l > r,
            ComparisonOp::Lt => l < r,
            ComparisonOp::Ge => l >= r,
            ComparisonOp::Le => l <= r,
        },
        (JsonValue::Null, JsonValue::Null) => {
            matches!(op, ComparisonOp::Eq)
        }
        _ => false,
    }
}

fn fmt_val(val: Option<&JsonValue>) -> String {
    match val {
        Some(v) => v.to_string(),
        None => "undefined".to_string(),
    }
}

fn resolve_full_path<'a>(
    context: &[PathSegment<'a>],
    local_path: &Path<'a>,
) -> Vec<PathSegment<'a>> {
    let mut full = Vec::with_capacity(context.len() + local_path.segments.len());
    full.extend_from_slice(context);
    full.extend(local_path.segments.iter().map(|s| s.value.clone()));
    full
}

fn is_security_violation(path: &[PathSegment]) -> bool {
    if let Some(first) = path.first() {
        if seg_str(first) == "__nas__" {
            // Allow schema AND settings
            if path.len() < 2 {
                return true;
            }
            let second = seg_str(&path[1]);
            if second != "schema" && second != "settings" {
                return true;
            }
        }
    }
    let is_schema =
        path.len() >= 2 && seg_str(&path[0]) == "__nas__" && seg_str(&path[1]) == "schema";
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

fn validate_const(
    state: &State,
    path: &[PathSegment],
    span: crate::ast::Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    for i in (0..path.len()).rev() {
        let sub_path = &path[0..=i];
        if let Some(node) = get_schema_node(state, sub_path) {
            if let Some(attr) = node.get("__attr") {
                if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                    if constraint.contains("const") {
                        let is_parent_check = i < path.len() - 1;
                        let val_exists = get_path_val(state, sub_path).is_some();
                        let is_conditional_update = sub_path
                            .iter()
                            .any(|s| matches!(s, PathSegment::Condition(_)));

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

fn validate_write(
    state: &State,
    path: &[PathSegment],
    value: &JsonValue,
    span: crate::ast::Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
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
        delete_at_path(&mut state.0 .0, path);
    } else {
        set_create_path(&mut state.0 .0, path, value);
    }
    Ok(())
}

fn exec_add_assign(
    state: &mut State,
    path: &[PathSegment],
    rhs: JsonValue,
    span: crate::ast::Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    let is_table_target = if let Some(val) = get_path_val(state, path) {
        is_table(Some(val))
    } else {
        false
    };

    if is_table_target {
        if let JsonValue::Array(new_row) = &rhs {
            let fields = {
                let table_val = get_path_val(state, path).unwrap();
                let fields_val = table_val
                    .as_object()
                    .unwrap()
                    .get("fields")
                    .and_then(|f| f.as_array())
                    .ok_or_else(|| {
                        NasError::single(ConstraintViolation {
                            expected: Evidence::Missing,
                            found: Evidence::Missing,
                            context: Context::Execution("Table Malformed".to_string()),
                            location: span_to_loc(span, source),
                            source_line: None,
                            current_context: None,
                        })
                    })?
                    .clone();
                fields_val
                    .iter()
                    .filter_map(|v| v.as_str().map(|s| s.to_string()))
                    .collect::<Vec<String>>()
            };

            // STRICT ROW WIDTH CHECK
            if new_row.len() != fields.len() {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Constraint(format!("Row width {}", fields.len())),
                    found: Evidence::Value(Value(JsonValue::String(format!(
                        "Row width {}",
                        new_row.len()
                    )))),
                    context: Context::Execution("Table Row Width Mismatch".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }

            for (i, cell_val) in new_row.iter().enumerate() {
                if i < fields.len() {
                    let field_name = &fields[i];
                    let mut field_path = path.to_vec();
                    field_path.push(PathSegment::Ident(Cow::Owned(field_name.clone())));
                    validate_write(state, &field_path, cell_val, span, source)?;
                }
            }

            let table_val_mut = get_mut_path(state, path).unwrap();
            let rows = table_val_mut
                .as_object_mut()
                .unwrap()
                .get_mut("rows")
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

    let target = get_mut_path(state, path).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Value(Value(JsonValue::Null)),
            found: Evidence::Missing,
            context: Context::Execution("AddAssign".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    match target {
        JsonValue::Number(n) => {
            if let JsonValue::Number(rhs_n) = rhs {
                let res = n.as_f64().unwrap_or(0.0) + rhs_n.as_f64().unwrap_or(0.0);
                *target = serde_json::Number::from_f64(res)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null);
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
        _ => {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Number),
                found: Evidence::Value(Value(target.clone())),
                context: Context::Execution("AddAssign Target".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }))
        }
    }
    Ok(())
}

fn exec_sub_assign(
    state: &mut State,
    path: &[PathSegment],
    rhs: JsonValue,
    span: crate::ast::Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    let target = get_mut_path(state, path).ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Value(Value(JsonValue::Null)),
            found: Evidence::Missing,
            context: Context::Execution("SubAssign".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    match target {
        JsonValue::Number(n) => {
            if let JsonValue::Number(rhs_n) = rhs {
                let res = n.as_f64().unwrap_or(0.0) - rhs_n.as_f64().unwrap_or(0.0);
                *target = serde_json::Number::from_f64(res)
                    .map(JsonValue::Number)
                    .unwrap_or(JsonValue::Null);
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
        _ => {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Number),
                found: Evidence::Value(Value(target.clone())),
                context: Context::Execution("SubAssign Target".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }))
        }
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
    let mut current = &state.0 .0;
    for segment in path {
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
    let mut current = &mut state.0 .0;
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
    if path.is_empty() {
        *root = value;
        return;
    }
    let mut current = root;
    for (idx, segment) in path.iter().enumerate().take(path.len() - 1) {
        if let PathSegment::Condition(_) = segment {
            return;
        }

        let next_segment = &path[idx + 1];
        let next_is_index = matches!(next_segment, PathSegment::Index(_));
        match segment {
            PathSegment::Index(idx_val) => {
                if !current.is_array() {
                    *current = JsonValue::Array(vec![]);
                }
                let arr = current.as_array_mut().unwrap();
                if *idx_val >= arr.len() {
                    arr.resize(*idx_val + 1, JsonValue::Null);
                }
                current = &mut arr[*idx_val];
            }
            key_seg => {
                let key = seg_str(key_seg);
                if !current.is_object() {
                    *current = JsonValue::Object(serde_json::Map::new());
                }
                let obj = current.as_object_mut().unwrap();
                current = obj.entry(key).or_insert_with(|| {
                    if next_is_index {
                        JsonValue::Array(vec![])
                    } else {
                        JsonValue::Object(serde_json::Map::new())
                    }
                });
            }
        }
    }
    let last = path.last().unwrap();
    if let PathSegment::Condition(_) = last {
        return;
    }
    match last {
        PathSegment::Index(idx_val) => {
            if !current.is_array() {
                *current = JsonValue::Array(vec![]);
            }
            let arr = current.as_array_mut().unwrap();
            if *idx_val >= arr.len() {
                arr.resize(*idx_val + 1, JsonValue::Null);
            }
            arr[*idx_val] = value;
        }
        key_seg => {
            let key = seg_str(key_seg);
            if !current.is_object() {
                *current = JsonValue::Object(serde_json::Map::new());
            }
            current.as_object_mut().unwrap().insert(key, value);
        }
    }
}

fn delete_at_path(root: &mut JsonValue, path: &[PathSegment]) {
    if path.is_empty() {
        *root = JsonValue::Null;
        return;
    }
    let mut current = root;
    for segment in &path[..path.len() - 1] {
        if let PathSegment::Condition(_) = segment {
            return;
        }
        let next_val = match segment {
            PathSegment::Index(i) => match current {
                JsonValue::Array(arr) => arr.get_mut(*i),
                _ => None,
            },
            key_seg => match current {
                JsonValue::Object(map) => map.get_mut(&seg_str(key_seg)),
                _ => None,
            },
        };
        if let Some(v) = next_val {
            current = v;
        } else {
            return;
        }
        if current.is_null() {
            return;
        }
    }
    let last = path.last().unwrap();
    if let PathSegment::Condition(_) = last {
        return;
    }
    match last {
        PathSegment::Index(idx_val) => {
            if let JsonValue::Array(arr) = current {
                if *idx_val < arr.len() {
                    arr.remove(*idx_val);
                }
            }
        }
        key_seg => {
            if let JsonValue::Object(map) = current {
                map.remove(&seg_str(key_seg));
            }
        }
    }
}

fn get_schema_node<'a>(state: &State, path: &[PathSegment]) -> Option<JsonValue> {
    let mut cursor = state.0 .0.get("__nas__")?.get("schema")?;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            continue;
        }

        let next = match segment {
            PathSegment::Index(i) => cursor.get(i.to_string()).or_else(|| cursor.get("0")),
            _ => cursor.get(seg_str(segment)).or_else(|| {
                cursor
                    .get("__attr")
                    .and_then(|a| a.get("fields"))
                    .and_then(|f| f.as_object())
                    .and_then(|fields| fields.get(&seg_str(segment)))
            }),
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
        crate::ast::Value::Number(n) => serde_json::Number::from_f64(*n)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        crate::ast::Value::String(s) => JsonValue::String(s.to_string()),
        crate::ast::Value::Array(arr) => {
            JsonValue::Array(arr.iter().map(|v| ast_value_to_json(&v.value)).collect())
        }
        crate::ast::Value::Object(obj) => {
            let mut map = serde_json::Map::new();
            for (k, v) in obj {
                map.insert(k.to_string(), ast_value_to_json(&v.value));
            }
            JsonValue::Object(map)
        }
        crate::ast::Value::Table { fields, rows } => {
            let mut map = serde_json::Map::new();
            map.insert("__type".to_string(), JsonValue::String("table".to_string()));
            map.insert(
                "fields".to_string(),
                JsonValue::Array(
                    fields
                        .iter()
                        .map(|f| JsonValue::String(f.to_string()))
                        .collect(),
                ),
            );

            let json_rows = rows
                .iter()
                .map(|row| {
                    JsonValue::Array(
                        row.iter()
                            .map(|cell| ast_value_to_json(&cell.value))
                            .collect(),
                    )
                })
                .collect();
            map.insert("rows".to_string(), JsonValue::Array(json_rows));

            JsonValue::Object(map)
        }
    }
}

fn path_to_string(path: &[PathSegment]) -> String {
    path.iter()
        .map(|s| seg_str(s))
        .collect::<Vec<_>>()
        .join(".")
}

fn span_to_loc(span: crate::ast::Span, source: &Source<&str>) -> Location {
    let (line, col) = source
        .get_offset_line(span.start)
        .map(|(_, l, c)| (l + 1, c + 1))
        .unwrap_or((0, 0));
    Location {
        line,
        column: col,
        offset: span.start,
    }
}
