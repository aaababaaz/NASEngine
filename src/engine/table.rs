use crate::ast::{AssignOp, ComparisonOp, ConditionExpr, PathSegment, Span};
use crate::error::{ConstraintViolation, Context, Evidence, NasError, SchemaType};
use crate::value::Value;
use ariadne::Source;
use serde_json::Value as JsonValue;
use std::borrow::Cow;

use super::path::{
    delete_at_path, get_mut_path, get_mut_val_in_json, get_path_val, get_val_in_json, seg_str,
    set_create_path, span_to_loc,
};
use super::schema::{validate_const, validate_write};
use super::util::ast_value_to_json;
use super::{State, TraceEvent};

pub(super) fn is_table(val: Option<&JsonValue>) -> bool {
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

pub(super) fn execute_table_op(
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
                                context: Context::Execution(
                                    "Table AddAssign Type Mismatch".to_string(),
                                ),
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
                                context: Context::Execution(
                                    "Table SubAssign Type Mismatch".to_string(),
                                ),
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
        (JsonValue::Null, JsonValue::Null) => matches!(op, ComparisonOp::Eq),
        _ => false,
    }
}

