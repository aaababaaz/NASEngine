use crate::ast::{AssignOp, PathSegment, Spanned, Statement};
use crate::error::{ConstraintViolation, Context, Evidence, NasError};
use crate::parser::parse_recovery;
use ariadne::Source;
use std::collections::HashSet;

use super::diff::compute_diff;
use super::ops::{exec_add_assign, exec_assign, exec_assign_schema, exec_sub_assign};
use super::path::{get_path_val, path_to_string, resolve_full_path, span_to_loc};
use super::schema::{
    check_missing_required, ensure_table_schema, is_schema_def, is_security_violation,
    validate_const, validate_write,
};
use super::table::execute_table_op;
use super::util::{ast_value_to_json, fmt_val};
use super::{ExecStep, ExecutionInput, ExecutionOutput, State, TraceEvent};

pub(super) fn execute_internal(input: ExecutionInput) -> ExecutionOutput {
    let mut state = input.initial_state.clone();
    let mut trace = Vec::new();
    let mut violations = Vec::new();
    let mut required_warned: HashSet<String> = HashSet::new();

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
                final_state: state,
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
        &mut required_warned,
        atomic,
    );

    // Root "block end": check for missing required fields once per path.
    // Only run when execution reaches the end of the script (atomic mode can stop early).
    if exec_res.is_ok() {
        let script_line_starts = std::iter::once(0usize)
            .chain(input.script.bytes().enumerate().filter_map(|(i, b)| {
                if b == b'\n' {
                    Some(i + 1)
                } else {
                    None
                }
            }))
            .collect::<Vec<_>>();
        let script_last_line = input.script.lines().count().max(1);
        let offset = script_line_starts
            .get(script_last_line.saturating_sub(1))
            .copied()
            .unwrap_or(0);
        let source_line = input
            .script
            .lines()
            .nth(script_last_line.saturating_sub(1))
            .map(|l| l.trim_end_matches('\r').to_string());

        check_missing_required(
            &state,
            &[],
            crate::error::Location {
                line: script_last_line,
                column: 1,
                offset,
            },
            source_line,
            &mut trace,
            &mut violations,
            &mut required_warned,
            "".to_string(),
        );
    }

    let final_error = if violations.is_empty() {
        None
    } else {
        Some(NasError { violations })
    };
    let diff = compute_diff(&input.initial_state.to_json(), &state.to_json());

    match exec_res {
        Ok(_) => ExecutionOutput {
            final_state: state,
            error: final_error,
            diff: Some(diff),
            trace,
        },
        Err(_) => ExecutionOutput {
            final_state: state,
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

fn execute_block<'a>(
    state: &mut State,
    statements: &[Spanned<Statement<'a>>],
    context: &mut Vec<PathSegment<'a>>,
    source: &Source<&str>,
    script_str: &str,
    trace: &mut Vec<TraceEvent>,
    violations: &mut Vec<ConstraintViolation>,
    required_warned: &mut HashSet<String>,
    atomic: bool,
) -> Result<(), NasError> {
    for stmt in statements {
        if let Statement::ParseError(msg) = &stmt.value {
            let context_str = path_to_string(context);
            let loc = span_to_loc(stmt.span, source);
            let source_line = script_str
                .lines()
                .nth(loc.line.saturating_sub(1))
                .map(|l| l.trim_end_matches('\r').to_string());

            if msg.starts_with("POSSIBLE_EMPTY_BLOCK:") {
                let code = msg.strip_prefix("POSSIBLE_EMPTY_BLOCK: ").unwrap_or("?");
                trace.push(TraceEvent::Warning(
                    format!("Empty block: {}", code),
                    loc.line,
                    context_str,
                ));
                continue;
            }

            if msg.starts_with("POSSIBLE_MULTILINE_LITERAL:") {
                let code = msg
                    .strip_prefix("POSSIBLE_MULTILINE_LITERAL: ")
                    .unwrap_or("?");
                let violation = ConstraintViolation {
                    expected: Evidence::Operation("Single-line value or block syntax".to_string()),
                    found: Evidence::Token("Multiline literal".to_string()),
                    context: Context::Parsing(format!(
                        "Multiline value literal is not supported; `\\n` ends the statement. Use blocks (`path:` + indented assignments) instead of multi-line `{{...}}` / `[...]` / `@TABLE...`. Note: `//` inside literals is not supported—move comments outside. Offending line: `{}`.",
                        code
                    )),
                    location: loc,
                    source_line,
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

            if msg.starts_with("POSSIBLE_CONDITION_EXPR_STMT:") {
                let code = msg
                    .strip_prefix("POSSIBLE_CONDITION_EXPR_STMT: ")
                    .unwrap_or("?");
                let violation = ConstraintViolation {
                    expected: Evidence::Operation("Assignment or block".to_string()),
                    found: Evidence::Token("Condition expression".to_string()),
                    context: Context::Parsing(format!(
                        "Condition expressions are only valid inside table[cond]. NAS does not support standalone condition statements or value expressions (e.g. `a.b.c == 20`). Use assignment (`path = value`) or a conditional update (`table[cond].field = value`). Offending line: `{}`.",
                        code
                    )),
                    location: loc,
                    source_line,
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

            if msg.starts_with("POSSIBLE_PATH_VALUE_RHS:") {
                let code = msg.strip_prefix("POSSIBLE_PATH_VALUE_RHS: ").unwrap_or("?");
                let violation = ConstraintViolation {
                    expected: Evidence::Operation("Literal value on RHS".to_string()),
                    found: Evidence::Token("Path expression".to_string()),
                    context: Context::Parsing(format!(
                        "Right-hand side of `=` must be a literal value (string/number/bool/null/object/array/@TABLE). NAS does not support reading/copying from another path (e.g. `a = b.c`). If you meant the literal string `b.c`, quote it: `a = \"b.c\"`. Offending line: `{}`.",
                        code
                    )),
                    location: loc,
                    source_line,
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

            let violation = ConstraintViolation {
                expected: Evidence::Operation("Valid Statement (Assignment or Block)".to_string()),
                found: Evidence::Token("Invalid Sequence".to_string()),
                context: Context::Parsing(msg.clone()),
                location: loc,
                source_line,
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
                let mut table_summary = None;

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
                        match execute_table_op(
                            state,
                            &full_path,
                            cond_idx,
                            op,
                            &json_val,
                            stmt.span,
                            source,
                            trace,
                            current_context_str.clone(),
                        ) {
                            Ok(summary) => {
                                table_summary = Some(summary);
                                Ok(())
                            }
                            Err(e) => Err(e),
                        }
                    } else if is_schema_def(&full_path) {
                        exec_assign_schema(state, &full_path, json_val, stmt.span, source)
                    } else {
                        match op {
                            AssignOp::Assign => {
                                validate_write(state, &full_path, &json_val, stmt.span, source)
                                    .and_then(|_| exec_assign(state, &full_path, json_val, stmt.span, source))
                                    .and_then(|_| {
                                        // v1.5: creating a table via `@TABLE{...}` auto-writes schema metadata
                                        // to keep table identity unambiguous and provide stable field order.
                                        if let crate::ast::Value::Table { fields, .. } = &value.value {
                                            let is_under_nas = matches!(full_path.first(), Some(PathSegment::Ident(s)) if s.as_ref() == "__nas__")
                                                || matches!(full_path.first(), Some(PathSegment::Quoted(s)) if s.as_ref() == "__nas__")
                                                || matches!(full_path.first(), Some(PathSegment::Bracketed(s)) if s.as_ref() == "__nas__");
                                            if !is_under_nas {
                                                ensure_table_schema(state, &full_path, fields, stmt.span, source)?;
                                            }
                                        }
                                        Ok(())
                                    })
                            }
                            AssignOp::AddAssign => validate_const(
                                state, &full_path, stmt.span, source,
                            )
                            .and_then(|_| {
                                exec_add_assign(state, &full_path, json_val, stmt.span, source)
                            }),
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
                                .get_byte_line(stmt.span.start)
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
                                table: table_summary,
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
                    required_warned,
                    atomic,
                );

                // Block end: check for missing required fields under this block prefix.
                if res.is_ok() {
                    let loc = span_to_loc(stmt.span, source);
                    let source_line = script_str
                        .lines()
                        .nth(loc.line.saturating_sub(1))
                        .map(|l| l.trim_end_matches('\r').to_string());

                    let before = violations.len();
                    check_missing_required(
                        state,
                        context,
                        loc,
                        source_line,
                        trace,
                        violations,
                        required_warned,
                        path_to_string(context),
                    );
                    if atomic && violations.len() > before {
                        return Err(NasError {
                            violations: violations.clone(),
                        });
                    }
                }

                context.truncate(original_len);
                match res {
                    Ok(_) => Ok(ExecStep {
                        line: 0,
                        path: "".to_string(),
                        code: "".to_string(),
                        old_val: "".to_string(),
                        new_val: "".to_string(),
                        comment: None,
                        table: None,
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
                table: None,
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
