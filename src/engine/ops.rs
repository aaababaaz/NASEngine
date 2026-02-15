use crate::ast::{PathSegment, Span};
use crate::error::{ConstraintViolation, Context, Evidence, NasError, SchemaType};
use crate::value::Value;
use ariadne::Source;
use serde_json::Value as JsonValue;
use std::borrow::Cow;

use super::path::{delete_at_path, get_mut_path, get_path_val, set_create_path, span_to_loc};
use super::schema::{get_schema_node, validate_write};
use super::table::{is_table, legacy_table_to_array_of_objects};
use super::State;

pub(super) fn exec_assign(state: &mut State, path: &[PathSegment], value: JsonValue) -> Result<(), NasError> {
    if value.is_null() {
        delete_at_path(&mut state.0 .0, path);
    } else {
        set_create_path(&mut state.0 .0, path, value);
    }
    Ok(())
}

pub(super) fn exec_assign_schema(
    state: &mut State,
    path: &[PathSegment],
    value: JsonValue,
) -> Result<(), NasError> {
    // Schema is stored under `__nas__.schema` as an object tree. Array template indices like
    // `.0` / `[0]` are represented as string keys ("0"), not JSON arrays.
    let mut normalized = Vec::with_capacity(path.len());
    for seg in path {
        match seg {
            PathSegment::Index(i) => {
                normalized.push(PathSegment::Ident(Cow::Owned(i.to_string())));
            }
            _ => normalized.push(seg.clone()),
        }
    }
    exec_assign(state, &normalized, value)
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
        let table_val = get_path_val(state, path).unwrap();

        // Derive a stable field order for positional row adds (`+= [v1,v2,...]`).
        // Priority:
        // 1) schema-defined order (A: direct children; B: __attr.fields.*; optional __attr.fields_order)
        // 2) existing rows' key encounter order (stable with `preserve_order`)
        let field_order: Option<Vec<String>> = match table_val {
            JsonValue::Array(arr) => {
                let schema_fields = schema_table_field_order(state, path);
                if schema_fields.is_some() {
                    schema_fields
                } else {
                    let mut fields = Vec::new();
                    let mut seen = std::collections::HashSet::new();
                    for row in arr {
                        let Some(obj) = row.as_object() else { continue };
                        for k in obj.keys() {
                            if seen.insert(k.clone()) {
                                fields.push(k.clone());
                            }
                        }
                    }
                    if fields.is_empty() { None } else { Some(fields) }
                }
            }
            JsonValue::Object(obj) => obj
                .get("fields")
                .and_then(|f| f.as_array())
                .map(|fields| {
                    fields
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect::<Vec<_>>()
                }),
            _ => None,
        };

        let row_obj = match rhs {
            JsonValue::Object(_) => rhs,
            JsonValue::Array(new_row) => {
                let fields = field_order.ok_or_else(|| {
                    NasError::single(ConstraintViolation {
                        expected: Evidence::Missing,
                        found: Evidence::Missing,
                        context: Context::Execution("Table Field Order Unknown".to_string()),
                        location: span_to_loc(span, source),
                        source_line: None,
                        current_context: None,
                    })
                })?;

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

                let mut map = serde_json::Map::new();
                for (i, field_name) in fields.iter().enumerate() {
                    let cell_val = &new_row[i];
                    if !cell_val.is_null() {
                        map.insert(field_name.clone(), cell_val.clone());
                    }
                }
                JsonValue::Object(map)
            }
            _ => {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Type(SchemaType::Object),
                    found: Evidence::Value(Value(rhs)),
                    context: Context::Execution("Table Add Row".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
        };

        if let JsonValue::Object(map) = &row_obj {
            for (k, cell_val) in map {
                let mut field_path = path.to_vec();
                field_path.push(PathSegment::Ident(Cow::Owned(k.clone())));
                validate_write(state, &field_path, cell_val, span, source)?;
            }
        }

        let table_val_mut = get_mut_path(state, path).unwrap();
        // Backward compatibility: migrate legacy {"__type":"table","fields","rows"} into array-of-objects.
        if let Some(next) = legacy_table_to_array_of_objects(table_val_mut) {
            *table_val_mut = next;
        }

        if let Some(arr) = table_val_mut.as_array_mut() {
            arr.push(row_obj);
            return Ok(());
        }

        return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Array),
            found: Evidence::Value(Value(table_val_mut.clone())),
            context: Context::Execution("Table Malformed".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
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

fn schema_table_field_order(state: &State, path: &[PathSegment]) -> Option<Vec<String>> {
    let node = get_schema_node(state, path)?;

    if let Some(arr) = node
        .get("__attr")
        .and_then(|a| a.get("fields_order"))
        .and_then(|v| v.as_array())
    {
        let fields: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect();
        if !fields.is_empty() {
            return Some(fields);
        }
    }

    if let Some(fields_obj) = node
        .get("__attr")
        .and_then(|a| a.get("fields"))
        .and_then(|f| f.as_object())
    {
        let fields: Vec<String> = fields_obj.keys().cloned().collect();
        if !fields.is_empty() {
            return Some(fields);
        }
    }

    None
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
