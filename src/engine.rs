//! NAS 引擎的核心无状态执行逻辑。

use crate::ast::{AssignOp, Path, PathSegment, Spanned, Statement};
use crate::error::{NasError, ConstraintViolation, Evidence, Context, Location, SchemaType};
use crate::value::Value;
use crate::parser::parse;
use serde_json::Value as JsonValue;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use ariadne::Source;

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

pub struct ExecutionInput {
    pub script: String,
    pub initial_state: State,
}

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
        Err(e) => ExecutionOutput { final_state: Some(state), error: Some(e), diff: None, trace },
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

                // Capture old value for trace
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

                // Execution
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
                            } else {
                                validate_write(state, &full_path, &json_val, stmt.span, source)?;
                            }
                            exec_add_assign(state, &full_path, json_val)
                        },
                        AssignOp::SubAssign => {
                            validate_const(state, &full_path, stmt.span, source)?;
                            exec_sub_assign(state, &full_path, json_val)
                        },
                    }
                };

                if let Err(e) = res {
                    return Err(e);
                }

                // Capture new value for trace
                let new_val = fmt_val(get_path_val(state, &full_path));

                // Construct trace step
                // Fix: map the tuple from get_offset_line correctly before unwrap_or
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

                        if is_parent_check || val_exists {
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
        delete_at_path(state, path);
    } else {
        set_create_path(state, path, value);
    }
    Ok(())
}

fn exec_add_assign(state: &mut State, path: &[PathSegment], rhs: JsonValue) -> Result<(), NasError> {
    let target = get_mut_path(state, path).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Value(Value(JsonValue::Null)),
        found: Evidence::Missing,
        context: Context::Execution("AddAssign".to_string()),
        location: Default::default(),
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
                    location: Default::default(),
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
             location: Default::default(),
             source_line: None,
             current_context: None,
        })),
    }
    Ok(())
}

fn exec_sub_assign(state: &mut State, path: &[PathSegment], rhs: JsonValue) -> Result<(), NasError> {
     let target = get_mut_path(state, path).ok_or_else(|| NasError::single(ConstraintViolation {
        expected: Evidence::Value(Value(JsonValue::Null)),
        found: Evidence::Missing,
        context: Context::Execution("SubAssign".to_string()),
        location: Default::default(),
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
                    location: Default::default(),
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
             location: Default::default(),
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
    }
}

fn get_path_val<'a>(state: &'a State, path: &[PathSegment]) -> Option<&'a JsonValue> {
    let mut current = &state.0.0;
    for segment in path {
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
        current = match segment {
            PathSegment::Index(i) => current.as_array_mut()?.get_mut(*i)?,
            _ => current.as_object_mut()?.get_mut(&seg_str(segment))?,
        }
    }
    Some(current)
}

fn set_create_path(state: &mut State, path: &[PathSegment], value: JsonValue) {
    if path.is_empty() { state.0.0 = value; return; }
    let mut current = &mut state.0.0;
    for (idx, segment) in path.iter().enumerate().take(path.len() - 1) {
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

fn delete_at_path(state: &mut State, path: &[PathSegment]) {
    if path.is_empty() { state.0.0 = JsonValue::Null; return; }
    let mut current = &mut state.0.0;
    for segment in &path[..path.len()-1] {
        let next_val = match segment {
            PathSegment::Index(i) => match current { JsonValue::Array(arr) => arr.get_mut(*i), _ => None },
            key_seg => match current { JsonValue::Object(map) => map.get_mut(&seg_str(key_seg)), _ => None },
        };
        if let Some(v) = next_val { current = v; } else { return; }
        if current.is_null() { return; }
    }
    let last = path.last().unwrap();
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