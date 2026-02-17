//! 错误报告和状态可视化模块。

use crate::ast::{AssignOp, PathSegment, Spanned, Statement, Value};
use crate::engine::{ExecutionOutput, TableOpSummary, TableRowChange, TraceEvent};
use crate::nas_dump::{NasDumpOptions, NasFormatter};
use crate::parser::parse_recovery;
use crate::toon::{ToonFormatter, ToonOptions};
use ariadne::{Color, Config, Label, LabelAttach, Report, ReportKind, Source};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::io::Write;

/// 生成完整的执行报告，包含追踪、错误诊断和带注释的最终状态。
pub fn create_report(output: &ExecutionOutput, source: &str) -> String {
    let mut buffer = Vec::new();

    // 1) Annotated Script (LLM/DM-facing)
    writeln!(&mut buffer, "=== Annotated Script ===").unwrap();
    write!(&mut buffer, "{}", create_annotated_script(output, source)).unwrap();
    writeln!(&mut buffer).unwrap();

    // Settings
    let (compact_mode, output_format, annotate_mode, force_tabular_arrays) = {
        let json = output.final_state.to_full_json();
        let settings = json.get("__nas__").and_then(|n| n.get("settings"));
        let report = settings.and_then(|s| s.get("report"));
        let toon = settings.and_then(|s| s.get("toon"));
        let compact = report
            .and_then(|r| r.get("compact"))
            .and_then(|c| c.as_bool())
            .unwrap_or(false);
        let format = report
            .and_then(|r| r.get("format"))
            .and_then(|f| f.as_str())
            .unwrap_or("jsonc")
            .to_string();
        let annotate = report
            .and_then(|r| r.get("annotate"))
            .and_then(|a| a.as_bool())
            .unwrap_or(false);
        let force_tabular = toon
            .and_then(|t| t.get("force_tabular_arrays"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);
        (compact, format, annotate, force_tabular)
    };

    let config = Config::default()
        .with_compact(compact_mode)
        .with_cross_gap(false)
        .with_label_attach(LabelAttach::Start);

    // 2) Ariadne Error Report (detailed appendix)
    if let Some(err) = &output.error {
        writeln!(&mut buffer, "=== Ariadne Error Report ===").unwrap();
        for v in &err.violations {
            let label_msg = format!("Expected {:?}, Found {:?}", v.expected, v.found);
            let span = ("script.nas", v.location.offset..v.location.offset + 1);
            Report::build(ReportKind::Error, span.clone())
                .with_config(config)
                .with_message(format!("Runtime Error: {}", v.context))
                .with_label(
                    Label::new(span)
                        .with_message(label_msg)
                        .with_color(Color::Red),
                )
                .finish()
                .write(("script.nas", Source::from(source)), &mut buffer)
                .unwrap();
        }
        writeln!(&mut buffer).unwrap();
    }

    // 3) Current State
    let state = &output.final_state;
    writeln!(&mut buffer, "\n=== Current State ===").unwrap();
    let schema_root = state.0 .0.get("__nas__").and_then(|v| v.get("schema"));
    if output_format == "toon" {
        let toon_options = ToonOptions {
            annotate: annotate_mode,
            force_tabular_arrays,
        };
        writeln!(
            &mut buffer,
            "{}",
            ToonFormatter::format_with_schema_options(&state.to_json(), schema_root, toon_options)
        )
        .unwrap();
    } else if output_format == "nas" {
        let nas_options = NasDumpOptions {
            annotate: annotate_mode,
            ..NasDumpOptions::default()
        };
        writeln!(
            &mut buffer,
            "{}",
            NasFormatter::format_with_schema_options(&state.to_json(), schema_root, nas_options)
        )
        .unwrap();
    } else {
        // Default JSONC
        let jsonc = state_to_jsonc(&state.to_json(), schema_root, 0);
        writeln!(&mut buffer, "{}", jsonc).unwrap();
    }

    String::from_utf8_lossy(&buffer).to_string()
}

struct StmtMeta<'a> {
    full_path: Option<Vec<PathSegment<'a>>>,
    op: Option<AssignOp>,
    rhs: Option<JsonValue>,
}

fn create_annotated_script(output: &ExecutionOutput, source: &str) -> String {
    let mut lines: Vec<String> = source
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    if lines.is_empty() {
        lines.push(String::new());
    }

    let line_count = lines.len();
    let mut prefix: Vec<char> = vec!['-'; line_count];
    let mut above: Vec<Vec<String>> = vec![Vec::new(); line_count];
    let mut below: Vec<Vec<String>> = vec![Vec::new(); line_count];

    let mut successes: HashMap<usize, Vec<&crate::engine::ExecStep>> = HashMap::new();
    let mut failures: HashMap<usize, Vec<&crate::error::ConstraintViolation>> = HashMap::new();
    let mut warnings: HashMap<usize, Vec<&str>> = HashMap::new();

    for event in &output.trace {
        match event {
            TraceEvent::Success(step) => {
                if step.line > 0 {
                    successes.entry(step.line).or_default().push(step);
                }
            }
            TraceEvent::Failure(v) => {
                if v.location.line > 0 {
                    failures.entry(v.location.line).or_default().push(v);
                }
            }
            TraceEvent::Warning(msg, line, _) => {
                if *line > 0 {
                    warnings.entry(*line).or_default().push(msg.as_str());
                }
            }
        }
    }

    let full_json = output.final_state.to_full_json();
    let schema_root = full_json.get("__nas__").and_then(|n| n.get("schema"));

    let (stmts_opt, _) = parse_recovery(source);
    let parsed_source = Source::from(source);
    let mut metas: HashMap<usize, StmtMeta<'_>> = HashMap::new();
    if let Some(stmts) = stmts_opt {
        let mut ctx: Vec<PathSegment> = Vec::new();
        collect_stmt_meta(&stmts, &mut ctx, &parsed_source, &mut metas);
    }

    for line_no in 1..=line_count {
        let idx = line_no - 1;

        // Determine prefix (fail > warn > success > neutral).
        if failures.contains_key(&line_no) {
            prefix[idx] = '✗';
        } else if warnings.contains_key(&line_no) {
            prefix[idx] = '⚠';
        } else if successes.contains_key(&line_no) {
            prefix[idx] = '✓';
        } else {
            prefix[idx] = '-';
        }

        // Schema annotations (always on for Annotated Script)
        if let Some(meta) = metas.get(&line_no) {
            if let Some(full_path) = &meta.full_path {
                let info = schema_info(schema_root, full_path);
                for d in info.description_lines {
                    above[idx].push(format!("// {}", d));
                }
                if let Some(constraint_line) = info.constraint_line {
                    above[idx].push(format!("// | constraint: {}", constraint_line));
                }

                // Value diff (only when we have an execution step on this line)
                if let Some(steps) = successes.get(&line_no) {
                    for step in steps {
                        if let Some(table) = &step.table {
                            let op_str = meta.op.as_ref().map(assign_op_str).unwrap_or("=");
                            let rhs_str = meta
                                .rhs
                                .as_ref()
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "?".to_string());
                            above[idx].push(format!(
                                "// | table | hit={} | path: {} | op: {} {}",
                                table.hit, table.target_path, op_str, rhs_str
                            ));

                            let has_anomaly = table.hit == 0
                                || table
                                    .changed_rows
                                    .iter()
                                    .any(|c| c.created || c.type_change);
                            if has_anomaly && prefix[idx] == '✓' {
                                prefix[idx] = '⚠';
                            }
                            if table.hit > 0 && !table.changed_rows.is_empty() {
                                let table_path = full_path
                                    .iter()
                                    .position(|s| matches!(s, PathSegment::Condition(_)))
                                    .map(|pos| &full_path[..pos])
                                    .unwrap_or(full_path.as_slice());
                                below[idx].extend(render_table_changes(
                                    table,
                                    schema_root,
                                    table_path,
                                ));
                            }
                        } else {
                            let schema_type = info.schema_type.as_deref().unwrap_or("any");
                            let old_disp = normalize_undefined(&step.old_val);
                            let new_disp = normalize_undefined(&step.new_val);
                            let (old_disp, new_disp) = add_type_hints_on_change(
                                &step.old_val,
                                &step.new_val,
                                old_disp,
                                new_disp,
                            );
                            above[idx].push(format!(
                                "// | schema: {} | value: {} -> {}",
                                schema_type, old_disp, new_disp
                            ));
                        }
                    }
                }
            }
        }

        // Errors / warnings (always closest to the line)
        if let Some(vs) = failures.get(&line_no) {
            for v in vs {
                above[idx].push(format!("// Error: {}", v.context));
            }
        }
        if let Some(ws) = warnings.get(&line_no) {
            for w in ws {
                above[idx].push(format!("// Warning: {}", w));
            }
        }
    }

    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        for c in &above[i] {
            out.push_str(c);
            out.push('\n');
        }
        out.push(prefix[i]);
        out.push(' ');
        out.push('[');
        out.push_str(&(i + 1).to_string());
        out.push(']');
        if !line.is_empty() {
            out.push(' ');
            out.push_str(line);
        }
        out.push('\n');

        for l in &below[i] {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

fn collect_stmt_meta<'a>(
    stmts: &[Spanned<Statement<'a>>],
    ctx: &mut Vec<PathSegment<'a>>,
    source: &Source<&str>,
    out: &mut HashMap<usize, StmtMeta<'a>>,
) {
    for stmt in stmts {
        let line = source
            .get_byte_line(stmt.span.start)
            .map(|(_, l, _)| l + 1)
            .unwrap_or(0);

        match &stmt.value {
            Statement::Assignment {
                path, op, value, ..
            } => {
                let mut full = ctx.clone();
                full.extend(path.value.segments.iter().map(|s| s.value.clone()));
                out.insert(
                    line,
                    StmtMeta {
                        full_path: Some(full),
                        op: Some(op.clone()),
                        rhs: Some(ast_value_to_json(&value.value)),
                    },
                );
            }
            Statement::Block {
                path, statements, ..
            } => {
                let mut full = ctx.clone();
                full.extend(path.value.segments.iter().map(|s| s.value.clone()));
                out.insert(
                    line,
                    StmtMeta {
                        full_path: Some(full.clone()),
                        op: None,
                        rhs: None,
                    },
                );
                let orig = ctx.len();
                ctx.extend(path.value.segments.iter().map(|s| s.value.clone()));
                collect_stmt_meta(statements, ctx, source, out);
                ctx.truncate(orig);
            }
            _ => {}
        }
    }
}

fn assign_op_str(op: &AssignOp) -> &'static str {
    match op {
        AssignOp::Assign => "=",
        AssignOp::AddAssign => "+=",
        AssignOp::SubAssign => "-=",
    }
}

fn normalize_undefined(s: &str) -> String {
    if s == "undefined" {
        "null".to_string()
    } else {
        s.to_string()
    }
}

fn parse_json_value(raw: &str) -> Option<JsonValue> {
    if raw == "undefined" {
        return None;
    }
    serde_json::from_str(raw).ok()
}

fn add_type_hints_on_change(
    old_raw: &str,
    new_raw: &str,
    old_disp: String,
    new_disp: String,
) -> (String, String) {
    let Some(old_val) = parse_json_value(old_raw) else {
        return (old_disp, new_disp);
    };
    let Some(new_val) = parse_json_value(new_raw) else {
        return (old_disp, new_disp);
    };

    // `null` does not participate in type-change reporting (reduce noise on first writes / deletions).
    if old_val.is_null() || new_val.is_null() {
        return (old_disp, new_disp);
    }

    if json_type_name(&old_val) != json_type_name(&new_val) {
        return (
            format!("{}({})", old_disp, json_type_name(&old_val)),
            format!("{}({})", new_disp, json_type_name(&new_val)),
        );
    }

    (old_disp, new_disp)
}

struct SchemaInfo {
    description_lines: Vec<String>,
    constraint_line: Option<String>,
    schema_type: Option<String>,
}

fn schema_info<'a>(schema_root: Option<&'a JsonValue>, path: &[PathSegment]) -> SchemaInfo {
    let node = get_schema_node(schema_root, path);
    let attr = node.and_then(|n| n.get("__attr"));

    let desc = attr
        .and_then(|a| a.get("description"))
        .and_then(|d| d.as_str())
        .map(|s| s.lines().map(|l| l.to_string()).collect::<Vec<_>>())
        .unwrap_or_default();

    let schema_type = attr
        .and_then(|a| a.get("type"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string());

    let constraint_raw = attr
        .and_then(|a| a.get("constraint"))
        .and_then(|c| c.as_str())
        .unwrap_or("");

    let mut has_required = false;
    let mut has_const = false;
    for p in constraint_raw
        .split(',')
        .map(|s| s.trim().to_ascii_lowercase())
    {
        if p == "required" {
            has_required = true;
        } else if p == "const" {
            has_const = true;
        }
    }
    let mut parts = Vec::new();
    if has_required {
        parts.push("required");
    }
    if has_const {
        parts.push("const");
    }
    let constraint_line = if parts.is_empty() {
        None
    } else {
        Some(parts.join(","))
    };

    SchemaInfo {
        description_lines: desc,
        constraint_line,
        schema_type,
    }
}

fn get_schema_node<'a>(
    schema_root: Option<&'a JsonValue>,
    path: &[PathSegment],
) -> Option<&'a JsonValue> {
    let mut cursor = schema_root?;
    for seg in path {
        if matches!(seg, PathSegment::Condition(_)) {
            continue;
        }
        let key = match seg {
            PathSegment::Ident(s) | PathSegment::Quoted(s) | PathSegment::Bracketed(s) => {
                s.as_ref()
            }
            PathSegment::Index(i) => {
                let direct = cursor.get(i.to_string());
                let fallback = cursor.get("0");
                cursor = direct.or(fallback)?;
                continue;
            }
            PathSegment::Condition(_) => continue,
        };

        let next = cursor.get(key).or_else(|| {
            cursor
                .get("__attr")
                .and_then(|a| a.get("fields"))
                .and_then(|f| f.as_object())
                .and_then(|fields| fields.get(key))
        })?;
        cursor = next;
    }
    Some(cursor)
}

fn ast_value_to_json(val: &Value) -> JsonValue {
    match val {
        Value::Null => JsonValue::Null,
        Value::Bool(b) => JsonValue::Bool(*b),
        Value::Number(n) => serde_json::Number::from_f64(*n)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        Value::String(s) => JsonValue::String(s.to_string()),
        Value::Array(arr) => {
            JsonValue::Array(arr.iter().map(|v| ast_value_to_json(&v.value)).collect())
        }
        Value::Object(obj) => {
            let mut map = serde_json::Map::new();
            for (k, v) in obj {
                map.insert(k.to_string(), ast_value_to_json(&v.value));
            }
            JsonValue::Object(map)
        }
        Value::Table { fields, rows } => {
            let mut out_rows = Vec::new();
            for row in rows {
                let mut obj = serde_json::Map::new();
                for (i, field) in fields.iter().enumerate() {
                    let Some(cell) = row.get(i) else { continue };
                    let cell_json = ast_value_to_json(&cell.value);
                    if !cell_json.is_null() {
                        obj.insert(field.to_string(), cell_json);
                    }
                }
                out_rows.push(JsonValue::Object(obj));
            }
            JsonValue::Array(out_rows)
        }
    }
}

fn render_table_changes(
    summary: &TableOpSummary,
    schema_root: Option<&JsonValue>,
    table_path: &[PathSegment],
) -> Vec<String> {
    let mut cols: Vec<String> = Vec::new();

    // schema.fields_order first (if present)
    let table_schema = get_schema_node(schema_root, table_path);
    if let Some(order) = table_schema
        .and_then(|n| n.get("__attr"))
        .and_then(|a| a.get("fields_order"))
        .and_then(|v| v.as_array())
    {
        for f in order {
            if let Some(s) = f.as_str() {
                cols.push(s.to_string());
            }
        }
    }

    // then union of keys from changed rows (in encounter order)
    for rc in &summary.changed_rows {
        for k in rc.after_row.keys() {
            if !cols.contains(k) {
                cols.push(k.to_string());
            }
        }
    }

    // ensure target path column exists
    if !cols.contains(&summary.target_path) {
        cols.push(summary.target_path.clone());
    }

    let mut out = Vec::new();
    out.push(String::new());
    out.push("| row | ".to_string() + &cols.join(" | ") + " |");
    out.push("|---:|".to_string() + &cols.iter().map(|_| ":---|").collect::<Vec<_>>().join(""));

    for rc in &summary.changed_rows {
        let mut cells = Vec::new();
        for col in &cols {
            if col == &summary.target_path {
                cells.push(format_table_target_cell(rc, summary));
                continue;
            }
            let v = rc.after_row.get(col).cloned().unwrap_or(JsonValue::Null);
            cells.push(escape_md_cell(&v.to_string()));
        }
        out.push(format!("| {} | {} |", rc.row_index, cells.join(" | ")));
    }

    out
}

fn format_table_target_cell(rc: &TableRowChange, summary: &TableOpSummary) -> String {
    let mut cell = if rc.type_change {
        format!(
            "{}({}) → {}({})",
            escape_md_cell(&rc.old_target.to_string()),
            json_type_name(&rc.old_target),
            escape_md_cell(&rc.new_target.to_string()),
            json_type_name(&rc.new_target)
        )
    } else {
        format!(
            "{} → {}",
            escape_md_cell(&rc.old_target.to_string()),
            escape_md_cell(&rc.new_target.to_string())
        )
    };

    if rc.created {
        cell.push_str(&format!(" // created `{}`", summary.target_path));
    } else if rc.type_change {
        cell.push_str(" // type change");
    }
    cell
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

fn escape_md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', "\\n")
}

pub fn state_to_jsonc(val: &JsonValue, schema: Option<&JsonValue>, indent: usize) -> String {
    let indent_str = "  ".repeat(indent);
    match val {
        JsonValue::Object(map) => {
            if map.is_empty() {
                return "{}".to_string();
            }
            let mut s = String::from("{\n");
            for (k, v) in map {
                if k == "__nas__" {
                    continue;
                }

                let child_schema = schema.and_then(|s| s.get(k));
                let attr = child_schema.and_then(|s| s.get("__attr"));

                // Metadata collection
                let desc = attr
                    .and_then(|a| a.get("description"))
                    .and_then(|d| d.as_str());
                let type_ = attr.and_then(|a| a.get("type")).and_then(|t| t.as_str());
                let constraint = attr
                    .and_then(|a| a.get("constraint"))
                    .and_then(|c| c.as_str());

                // Inject comments
                let mut comments = Vec::new();
                if let Some(d) = desc {
                    for line in d.lines() {
                        comments.push(line.to_string());
                    }
                }

                let mut meta_parts = Vec::new();
                if let Some(t) = type_ {
                    meta_parts.push(format!("type: {}", t));
                }
                if let Some(c) = constraint {
                    if !c.is_empty() {
                        meta_parts.push(format!("constraint: {}", c));
                    }
                }

                if !meta_parts.is_empty() {
                    comments.push(format!("| {}", meta_parts.join(", ")));
                }

                for comment in comments {
                    s.push_str(&format!("{}  // {}\n", indent_str, comment));
                }

                s.push_str(&format!(
                    "{}  {:?}: {},\n",
                    indent_str,
                    k,
                    state_to_jsonc(v, child_schema, indent + 1)
                ));
            }
            s.push_str(&format!("{}}}", indent_str));
            s
        }
        JsonValue::Array(arr) => {
            if arr.is_empty() {
                return "[]".to_string();
            }
            let mut s = String::from("[\n");
            let child_schema = schema.and_then(|s| s.get("0")); // [0] template fallback
            for v in arr {
                s.push_str(&format!(
                    "{}  {},\n",
                    indent_str,
                    state_to_jsonc(v, child_schema, indent + 1)
                ));
            }
            s.push_str(&format!("{}]", indent_str));
            s
        }
        _ => val.to_string(),
    }
}
