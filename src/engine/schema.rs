use crate::ast::{PathSegment, Span};
use crate::error::{ConstraintViolation, Context, Evidence, NasError, SchemaType};
use crate::value::Value;
use ariadne::Source;
use serde_json::Value as JsonValue;

use super::path::{get_path_val, seg_str, span_to_loc};
use super::State;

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
    for i in (0..path.len()).rev() {
        let sub_path = &path[0..=i];
        if let Some(node) = get_schema_node(state, sub_path) {
            if let Some(attr) = node.get("__attr") {
                if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                    if constraint.contains("const") {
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

