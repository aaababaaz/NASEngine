use crate::ast::{PathSegment, Span};
use crate::error::{ConstraintViolation, Context, Evidence, NasError, SchemaType};
use crate::value::Value;
use ariadne::Source;
use serde_json::Value as JsonValue;
use std::borrow::Cow;

use super::path::{delete_at_path, get_mut_path, get_path_val, set_create_path, span_to_loc};
use super::schema::validate_write;
use super::table::is_table;
use super::State;

pub(super) fn exec_assign(state: &mut State, path: &[PathSegment], value: JsonValue) -> Result<(), NasError> {
    if value.is_null() {
        delete_at_path(&mut state.0 .0, path);
    } else {
        set_create_path(&mut state.0 .0, path, value);
    }
    Ok(())
}

pub(super) fn exec_add_assign(
    state: &mut State,
    path: &[PathSegment],
    rhs: JsonValue,
    span: Span,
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

pub(super) fn exec_sub_assign(
    state: &mut State,
    path: &[PathSegment],
    rhs: JsonValue,
    span: Span,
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

