use crate::ast::{PathSegment, Span};
use crate::error::{ConstraintViolation, Context, Evidence, NasError, SchemaType};
use crate::value::Value;
use ariadne::Source;
use serde_json::Value as JsonValue;
use std::collections::HashSet;

use super::path::{get_path_val, path_to_string, seg_str, span_to_loc};
use super::table::is_table;
use super::{State, TraceEvent};

pub(super) fn is_security_violation(path: &[PathSegment]) -> bool {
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

pub(super) fn is_schema_def(path: &[PathSegment]) -> bool {
    path.len() >= 2 && seg_str(&path[0]) == "__nas__" && seg_str(&path[1]) == "schema"
}

pub(super) fn validate_const(
    state: &State,
    path: &[PathSegment],
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    // Prevent any modification inside a const subtree (prefix check).
    for i in (0..path.len()).rev() {
        let sub_path = &path[0..=i];
        if let Some(node) = get_schema_node(state, sub_path) {
            if let Some(attr) = node.get("__attr") {
                if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                    if constraint_has(constraint, "const") {
                        let is_parent_check = i < path.len() - 1;
                        let val_exists = get_path_val(state, sub_path).is_some();
                        let is_conditional_update =
                            sub_path.iter().any(|s| matches!(s, PathSegment::Condition(_)));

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

    // Deep-freeze guard: disallow overwriting an ancestor that contains already-set const descendants.
    // Example: if `user.id` is `const` and already set, then `user = {...}` must be rejected.
    if !path.iter().any(|s| matches!(s, PathSegment::Condition(_))) {
        if let Some(schema_node) = get_schema_node(state, path) {
            if has_existing_const_descendant(state, path, &schema_node) {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Constraint("const (immutable)".to_string()),
                    found: Evidence::Operation("Overwrite ancestor of const".to_string()),
                    context: Context::Validation("Const Check".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
        }
    }

    Ok(())
}

pub(super) fn validate_write(
    state: &State,
    path: &[PathSegment],
    value: &JsonValue,
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    validate_const(state, path, span, source)?;

    let schema_node = get_schema_node(state, path);
    if let Some(node) = &schema_node {
        if let Some(attr) = node.get("__attr") {
            if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                if constraint_has(constraint, "required") && value.is_null() {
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
                        "table" => is_table(Some(value)),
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
                                "table" => SchemaType::Array,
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

    // Recursive schema validation (spec v1.4): validate nested values when assigning objects/arrays/tables.
    if let Some(node) = schema_node {
        validate_recursive_value(state, path, &node, value, span, source)?;
    }
    Ok(())
}

pub(super) fn get_schema_node(state: &State, path: &[PathSegment]) -> Option<JsonValue> {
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

pub(super) fn warn_missing_required(
    state: &State,
    base_path: &[PathSegment],
    line: usize,
    trace: &mut Vec<TraceEvent>,
    warned: &mut HashSet<String>,
    current_context: String,
) {
    let Some(schema_node) = get_schema_node(state, base_path) else {
        return;
    };

    let mut path_buf: Vec<PathSegment> = base_path.to_vec();
    warn_required_in_schema_node(
        state,
        &schema_node,
        &mut path_buf,
        line,
        trace,
        warned,
        &current_context,
        false,
    );
}

fn constraint_has(constraint: &str, needle: &str) -> bool {
    constraint
        .split(',')
        .any(|c| c.trim().eq_ignore_ascii_case(needle))
}

fn node_has_required(schema_node: &JsonValue) -> bool {
    schema_node
        .get("__attr")
        .and_then(|a| a.get("constraint"))
        .and_then(|v| v.as_str())
        .is_some_and(|c| constraint_has(c, "required"))
}

fn node_has_const(schema_node: &JsonValue) -> bool {
    schema_node
        .get("__attr")
        .and_then(|a| a.get("constraint"))
        .and_then(|v| v.as_str())
        .is_some_and(|c| constraint_has(c, "const"))
}

fn node_type(schema_node: &JsonValue) -> Option<&str> {
    schema_node
        .get("__attr")
        .and_then(|a| a.get("type"))
        .and_then(|v| v.as_str())
}

fn iter_schema_children<'a>(
    schema_node: &'a JsonValue,
) -> impl Iterator<Item = (&'a str, &'a JsonValue)> + 'a {
    let direct = schema_node
        .as_object()
        .into_iter()
        .flat_map(|m| m.iter())
        .filter(|(k, _)| k.as_str() != "__attr")
        .map(|(k, v)| (k.as_str(), v));

    let fields = schema_node
        .get("__attr")
        .and_then(|a| a.get("fields"))
        .and_then(|f| f.as_object())
        .into_iter()
        .flat_map(|m| m.iter())
        .map(|(k, v)| (k.as_str(), v));

    direct.chain(fields)
}

fn child_key_to_path_segment<'a>(key: &str) -> PathSegment<'a> {
    if let Ok(i) = key.parse::<usize>() {
        PathSegment::Index(i)
    } else {
        PathSegment::Ident(std::borrow::Cow::Owned(key.to_string()))
    }
}

fn has_existing_const_descendant(state: &State, base_path: &[PathSegment], schema_node: &JsonValue) -> bool {
    // Look for any const-marked descendant node that already has a concrete value in state.
    fn rec(
        state: &State,
        base_path: &[PathSegment],
        schema_node: &JsonValue,
        rel_path: &mut Vec<PathSegment>,
    ) -> bool {
        if !rel_path.is_empty() && node_has_const(schema_node) {
            let mut full = base_path.to_vec();
            full.extend(rel_path.iter().cloned());
            if let Some(v) = get_path_val(state, &full) {
                if !v.is_null() {
                    return true;
                }
            }
        }

        for (child_key, child_node) in iter_schema_children(schema_node) {
            rel_path.push(child_key_to_path_segment(child_key));
            if rec(state, base_path, child_node, rel_path) {
                return true;
            }
            rel_path.pop();
        }
        false
    }

    let mut rel = Vec::new();
    rec(state, base_path, schema_node, &mut rel)
}

fn validate_recursive_value(
    state: &State,
    path: &[PathSegment],
    schema_node: &JsonValue,
    value: &JsonValue,
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    if value.is_null() {
        return Ok(());
    }

    match node_type(schema_node) {
        Some("table") => {
            // Table: validate each row's present fields against column schemas.
            let rows: Vec<JsonValue> = if let Some(arr) = value.as_array() {
                arr.clone()
            } else if let Some(next) = super::table::legacy_table_to_array_of_objects(value) {
                next.as_array().cloned().unwrap_or_default()
            } else {
                return Ok(());
            };

            for row in rows {
                let Some(obj) = row.as_object() else { continue };
                for (k, v) in obj {
                    let mut child_path = path.to_vec();
                    child_path.push(PathSegment::Ident(std::borrow::Cow::Owned(k.clone())));
                    validate_write(state, &child_path, v, span, source)?;
                }
            }
            Ok(())
        }
        _ => {
            if let Some(obj) = value.as_object() {
                for (k, v) in obj {
                    if k == "__nas__" {
                        continue;
                    }
                    let mut child_path = path.to_vec();
                    child_path.push(PathSegment::Ident(std::borrow::Cow::Owned(k.clone())));
                    validate_write(state, &child_path, v, span, source)?;
                }
            } else if let Some(arr) = value.as_array() {
                for (i, v) in arr.iter().enumerate() {
                    let mut child_path = path.to_vec();
                    child_path.push(PathSegment::Index(i));
                    validate_write(state, &child_path, v, span, source)?;
                }
            }
            Ok(())
        }
    }
}

fn warn_required_in_schema_node(
    state: &State,
    schema_node: &JsonValue,
    data_path: &mut Vec<PathSegment>,
    line: usize,
    trace: &mut Vec<TraceEvent>,
    warned: &mut HashSet<String>,
    current_context: &str,
    parent_is_table: bool,
) {
    // Normal required check (skip for table columns; handled at parent table node).
    if !parent_is_table && node_has_required(schema_node) {
        let missing = match get_path_val(state, data_path) {
            None => true,
            Some(v) => v.is_null(),
        };
        if missing {
            let p = path_to_string(data_path);
            if warned.insert(p.clone()) {
                trace.push(TraceEvent::Warning(
                    format!("Missing required: {}", p),
                    line,
                    current_context.to_string(),
                ));
            }
        }
    }

    let is_table_node = matches!(node_type(schema_node), Some("table"));
    if is_table_node {
        // Table column required check: warn once per missing column (aggregated by row count).
        let rows = get_path_val(state, data_path)
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let row_count = rows.len();
        for (col, col_schema) in iter_schema_children(schema_node) {
            if !node_has_required(col_schema) {
                continue;
            }
            let mut missing = 0usize;
            for row_val in &rows {
                let Some(row) = row_val.as_object() else { continue };
                match row.get(col) {
                    Some(v) if !v.is_null() => {}
                    _ => missing += 1,
                }
            }
            if missing > 0 {
                let mut p = data_path.clone();
                p.push(PathSegment::Ident(std::borrow::Cow::Owned(col.to_string())));
                let p_str = path_to_string(&p);
                if warned.insert(p_str.clone()) {
                    trace.push(TraceEvent::Warning(
                        format!(
                            "Missing required: {} (missing in {}/{} rows)",
                            p_str, missing, row_count
                        ),
                        line,
                        current_context.to_string(),
                    ));
                }
            }
        }

        // Do not descend further: table rows are not addressable as plain paths in state.
        return;
    }

    for (child_key, child_node) in iter_schema_children(schema_node) {
        data_path.push(child_key_to_path_segment(child_key));
        warn_required_in_schema_node(
            state,
            child_node,
            data_path,
            line,
            trace,
            warned,
            current_context,
            is_table_node,
        );
        data_path.pop();
    }
}
