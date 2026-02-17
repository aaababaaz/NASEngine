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
use super::schema::{schema_declares_table, validate_const, validate_write};
use super::util::ast_value_to_json;
use super::{State, TableOpSummary, TableRowChange, TraceEvent};

struct TableSummaryCollector<'a> {
    target_path: &'a str,
    changes: &'a mut Vec<TableRowChange>,
}

pub(super) fn is_table(val: Option<&JsonValue>) -> bool {
    match val {
        Some(JsonValue::Array(arr)) => arr.iter().all(|v| v.is_object()),
        _ => false,
    }
}

pub(super) fn looks_like_table_nonempty(val: &JsonValue) -> bool {
    match val {
        JsonValue::Array(arr) if !arr.is_empty() => arr.iter().all(|v| v.is_object()),
        _ => false,
    }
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
    let Some(cond_pos) = path
        .iter()
        .position(|s| matches!(s, PathSegment::Condition(_)))
    else {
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

    // Primary representation: array-of-objects (NoSQL style).
    let rows = table_val.as_array().ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Array),
            found: Evidence::Value(Value(table_val.clone())),
            context: Context::Execution("Table Malformed".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    if !rows.is_empty() {
        validate_condition_fields_exist(rows, condition, span, source)?;
    }

    let mut matched_rows: Vec<&serde_json::Map<String, JsonValue>> = Vec::new();
    for row_val in rows {
        let row = row_val.as_object().ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Object),
                found: Evidence::Value(Value(row_val.clone())),
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;
        if eval_condition(condition, row) {
            matched_rows.push(row);
        }
    }

    if matched_rows.is_empty() {
        return Ok(false);
    }

    if tail_path.is_empty() {
        return Ok(true);
    }

    let col_name = seg_str(&tail_path[0]);
    let cell_path = &tail_path[1..];
    let any_nested_condition = cell_path
        .iter()
        .any(|s| matches!(s, PathSegment::Condition(_)));

    if !any_nested_condition {
        return Ok(true);
    }

    for row in matched_rows {
        let cell = row.get(&col_name).unwrap_or(&JsonValue::Null);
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
) -> Result<TableOpSummary, NasError> {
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

    // Disambiguation: empty arrays are ambiguous (array vs table). For table operations, require
    // either an explicit schema `type="table"` or a non-empty array-of-objects.
    if !schema_declares_table(state, table_path) && !looks_like_table_nonempty(table_val) {
        return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Array),
            found: Evidence::Value(Value(table_val.clone())),
            context: Context::Execution("Not a Table".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
    }

    let target_path = target_path_string(tail_path);

    if !table_op_any_target(table_val, condition, tail_path, op, span, source)? {
        trace.push(TraceEvent::Warning(
            format!(
                "Table condition matched 0 rows: {}",
                format_path_with_conditions(full_path)
            ),
            span_to_loc(span, source).line,
            current_context,
        ));
        return Ok(TableOpSummary {
            hit: 0,
            target_path,
            changed_rows: Vec::new(),
        });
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

    let mut changed_rows = Vec::new();
    let (_applied, hit) = apply_table_op_mut(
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
        Some(&mut TableSummaryCollector {
            target_path: &target_path,
            changes: &mut changed_rows,
        }),
    )?;

    Ok(TableOpSummary {
        hit,
        target_path,
        changed_rows,
    })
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
    mut summary: Option<&mut TableSummaryCollector<'_>>,
) -> Result<(bool, usize), NasError> {
    if !is_table(Some(table_val)) {
        return Err(NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Array),
            found: Evidence::Value(Value(table_val.clone())),
            context: Context::Execution("Not a Table".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        }));
    }

    let table_snapshot = table_val.clone();
    let rows = table_val.as_array_mut().ok_or_else(|| {
        NasError::single(ConstraintViolation {
            expected: Evidence::Type(SchemaType::Array),
            found: Evidence::Value(Value(table_snapshot)),
            context: Context::Execution("Table Malformed".to_string()),
            location: span_to_loc(span, source),
            source_line: None,
            current_context: None,
        })
    })?;

    if !rows.is_empty() {
        validate_condition_fields_exist(rows, condition, span, source)?;
    }

    let mut indices_to_process = Vec::new();
    for (i, row_val) in rows.iter().enumerate() {
        let row = row_val.as_object().ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Object),
                found: Evidence::Value(Value(row_val.clone())),
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;
        if eval_condition(condition, row) {
            indices_to_process.push(i);
        }
    }

    if indices_to_process.is_empty() {
        return Ok((false, 0));
    }

    if tail_path.is_empty() {
        if matches!(op, AssignOp::Assign) && rhs_val.is_null() {
            let hit = indices_to_process.len();
            for i in indices_to_process.into_iter().rev() {
                rows.remove(i);
            }
            return Ok((true, hit));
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

    let col_name = seg_str(&tail_path[0]);
    let cell_path = &tail_path[1..];
    let any_nested_condition = cell_path
        .iter()
        .any(|s| matches!(s, PathSegment::Condition(_)));

    if warn_dynamic_column && matches!(op, AssignOp::Assign) && !any_nested_condition {
        let column_exists = rows.iter().any(|row_val| {
            row_val
                .as_object()
                .map(|o| o.contains_key(&col_name))
                .unwrap_or(false)
        });
        if !column_exists {
            let mut p = table_path_prefix.to_vec();
            p.push(PathSegment::Ident(Cow::Owned(col_name.clone())));
            trace.push(TraceEvent::Warning(
                format!(
                    "Dynamic column created: {}",
                    format_path_with_conditions(&p)
                ),
                span_to_loc(span, source).line,
                current_context.to_string(),
            ));
        }
    }

    if matches!(op, AssignOp::Assign) {
        let hit = indices_to_process.len();
        for i in indices_to_process {
            let row_val = rows.get_mut(i).unwrap();
            let row = row_val.as_object_mut().unwrap();
            let before_row = row.clone();
            let existed = row.contains_key(&col_name);

            if cell_path.is_empty() {
                if rhs_val.is_null() {
                    row.remove(&col_name);
                } else {
                    row.insert(col_name.clone(), rhs_val.clone());
                }
                if let Some(summary) = summary.as_deref_mut() {
                    let after_row = row.clone();
                    if before_row != after_row {
                        let (old_opt, new_opt) = (
                            get_field_value(&before_row, summary.target_path).cloned(),
                            get_field_value(&after_row, summary.target_path).cloned(),
                        );
                        let created = old_opt.is_none() && new_opt.is_some();
                        let type_change =
                            old_opt
                                .as_ref()
                                .zip(new_opt.as_ref())
                                .is_some_and(|(o, n)| {
                                    json_type_name(o) != json_type_name(n)
                                        && !o.is_null()
                                        && !n.is_null()
                                });
                        summary.changes.push(TableRowChange {
                            row_index: i,
                            after_row,
                            old_target: old_opt.unwrap_or(JsonValue::Null),
                            new_target: new_opt.unwrap_or(JsonValue::Null),
                            created,
                            type_change,
                        });
                    }
                }
                continue;
            }

            let mut cell = row.get(&col_name).cloned().unwrap_or(JsonValue::Null);
            let mut cell_prefix = Vec::from(table_path_prefix);
            cell_prefix.push(PathSegment::Condition(condition.clone()));
            cell_prefix.push(PathSegment::Ident(Cow::Owned(col_name.clone())));
            let applied = apply_op_to_value(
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

            // Avoid creating a new column when the nested op is effectively a no-op.
            if applied || existed {
                if cell.is_null() {
                    row.remove(&col_name);
                } else {
                    row.insert(col_name.clone(), cell);
                }
            }

            if let Some(summary) = summary.as_deref_mut() {
                let after_row = row.clone();
                if before_row != after_row {
                    let (old_opt, new_opt) = (
                        get_field_value(&before_row, summary.target_path).cloned(),
                        get_field_value(&after_row, summary.target_path).cloned(),
                    );
                    let created = old_opt.is_none() && new_opt.is_some();
                    let type_change =
                        old_opt
                            .as_ref()
                            .zip(new_opt.as_ref())
                            .is_some_and(|(o, n)| {
                                json_type_name(o) != json_type_name(n)
                                    && !o.is_null()
                                    && !n.is_null()
                            });
                    summary.changes.push(TableRowChange {
                        row_index: i,
                        after_row,
                        old_target: old_opt.unwrap_or(JsonValue::Null),
                        new_target: new_opt.unwrap_or(JsonValue::Null),
                        created,
                        type_change,
                    });
                }
            }
        }
        // If a row becomes completely empty (all cells are null/unset), treat it as deleted.
        rows.retain(|row_val| row_val.as_object().map(|o| !o.is_empty()).unwrap_or(true));
        return Ok((true, hit));
    }

    // For += and -= on table cells, enforce statement-level atomicity by computing all updates
    // first, then applying them.
    let hit = indices_to_process.len();
    let mut updates: Vec<(usize, JsonValue, serde_json::Map<String, JsonValue>)> = Vec::new();
    for &i in &indices_to_process {
        let row = rows.get(i).and_then(|r| r.as_object()).ok_or_else(|| {
            NasError::single(ConstraintViolation {
                expected: Evidence::Type(SchemaType::Object),
                found: Evidence::Missing,
                context: Context::Execution("Table Malformed".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            })
        })?;

        let before_row = row.clone();
        let cell = row.get(&col_name).unwrap_or(&JsonValue::Null);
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
                            context: Context::Execution(
                                "Table AddAssign Type Mismatch".to_string(),
                            ),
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
                            context: Context::Execution(
                                "Table SubAssign Type Mismatch".to_string(),
                            ),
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

        updates.push((i, new_cell, before_row));
    }

    for (i, new_cell, before_row) in updates {
        let row = rows
            .get_mut(i)
            .and_then(|r| r.as_object_mut())
            .ok_or_else(|| {
                NasError::single(ConstraintViolation {
                    expected: Evidence::Type(SchemaType::Object),
                    found: Evidence::Missing,
                    context: Context::Execution("Table Malformed".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                })
            })?;
        if new_cell.is_null() {
            row.remove(&col_name);
        } else {
            row.insert(col_name.clone(), new_cell);
        }

        if let Some(summary) = summary.as_deref_mut() {
            let after_row = row.clone();
            if before_row != after_row {
                let (old_opt, new_opt) = (
                    get_field_value(&before_row, summary.target_path).cloned(),
                    get_field_value(&after_row, summary.target_path).cloned(),
                );
                let created = old_opt.is_none() && new_opt.is_some();
                let type_change = old_opt
                    .as_ref()
                    .zip(new_opt.as_ref())
                    .is_some_and(|(o, n)| {
                        json_type_name(o) != json_type_name(n) && !o.is_null() && !n.is_null()
                    });
                summary.changes.push(TableRowChange {
                    row_index: i,
                    after_row,
                    old_target: old_opt.unwrap_or(JsonValue::Null),
                    new_target: new_opt.unwrap_or(JsonValue::Null),
                    created,
                    type_change,
                });
            }
        }
    }

    // If a row becomes completely empty (all cells are null/unset), treat it as deleted.
    rows.retain(|row_val| row_val.as_object().map(|o| !o.is_empty()).unwrap_or(true));
    Ok((true, hit))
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
    let Some(cond_pos) = path
        .iter()
        .position(|s| matches!(s, PathSegment::Condition(_)))
    else {
        match op {
            AssignOp::Assign => {
                if path.is_empty() {
                    *value = rhs_val.clone();
                } else if rhs_val.is_null() {
                    delete_at_path(value, path);
                } else {
                    set_create_path(value, path, rhs_val.clone(), span, source)?;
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
        None,
    )
    .map(|(applied, _hit)| applied)
}

fn target_path_string(tail_path: &[PathSegment]) -> String {
    if tail_path.is_empty() {
        return "<row>".to_string();
    }
    let mut out = String::new();
    for seg in tail_path {
        if matches!(seg, PathSegment::Condition(_)) {
            continue;
        }
        if !out.is_empty() {
            out.push('.');
        }
        out.push_str(&seg_str(seg));
    }
    out
}

fn json_type_name(v: &JsonValue) -> &'static str {
    match v {
        JsonValue::Null => "null",
        JsonValue::Bool(_) => "boolean",
        JsonValue::Number(_) => "number",
        JsonValue::String(_) => "string",
        JsonValue::Array(_) => "array",
        JsonValue::Object(_) => "object",
    }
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

fn eval_condition(cond: &ConditionExpr, row: &serde_json::Map<String, JsonValue>) -> bool {
    match cond {
        ConditionExpr::Comparison { field, op, value } => {
            let Some(cell_val) = get_field_value(row, field.as_ref()) else {
                return false;
            };
            let target_val = ast_value_to_json(&value.value);
            compare_values(cell_val, op, &target_val)
        }
        ConditionExpr::And(l, r) => eval_condition(l, row) && eval_condition(r, row),
        ConditionExpr::Or(l, r) => eval_condition(l, row) || eval_condition(r, row),
    }
}

fn collect_condition_fields<'a>(cond: &'a ConditionExpr, out: &mut Vec<&'a str>) {
    match cond {
        ConditionExpr::Comparison { field, .. } => out.push(field.as_ref()),
        ConditionExpr::And(l, r) | ConditionExpr::Or(l, r) => {
            collect_condition_fields(l, out);
            collect_condition_fields(r, out);
        }
    }
}

fn get_field_value<'a>(
    row: &'a serde_json::Map<String, JsonValue>,
    field_path: &str,
) -> Option<&'a JsonValue> {
    let mut parts = field_path.split('.').filter(|p| !p.is_empty());
    let first = parts.next()?;
    let mut cur = row.get(first)?;
    for seg in parts {
        match cur {
            JsonValue::Object(map) => {
                cur = map.get(seg)?;
            }
            JsonValue::Array(arr) => {
                let idx: usize = seg.parse().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

fn validate_condition_fields_exist(
    rows: &[JsonValue],
    condition: &ConditionExpr,
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    fn row_has_field_path(row: &serde_json::Map<String, JsonValue>, field_path: &str) -> bool {
        get_field_value(row, field_path).is_some()
    }

    let mut fields = Vec::new();
    collect_condition_fields(condition, &mut fields);

    // Strict safety: if a condition references a field path that does not exist in ANY row, fail.
    // This catches typos like `meta.confidnce` and prevents accidental broad updates.
    for f in fields {
        let any = rows.iter().any(|row_val| {
            row_val
                .as_object()
                .map(|o| row_has_field_path(o, f))
                .unwrap_or(false)
        });
        if !any {
            return Err(NasError::single(ConstraintViolation {
                expected: Evidence::Constraint("Existing field path in table rows".to_string()),
                found: Evidence::Token(f.to_string()),
                context: Context::Execution("Unknown Condition Field".to_string()),
                location: span_to_loc(span, source),
                source_line: None,
                current_context: None,
            }));
        }
    }
    Ok(())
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
