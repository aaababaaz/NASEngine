//! 错误报告和状态可视化模块。

use crate::engine::{ExecutionOutput, TraceEvent};
use crate::toon::{ToonFormatter, ToonOptions};
use ariadne::{Color, Config, Label, LabelAttach, Report, ReportKind, Source};
use serde_json::Value as JsonValue;
use std::io::Write;

/// 生成完整的执行报告，包含追踪、错误诊断和带注释的最终状态。
pub fn create_report(output: &ExecutionOutput, source: &str) -> String {
    let mut buffer = Vec::new();

    // 1. Trace
    if !output.trace.is_empty() {
        writeln!(&mut buffer, "=== Execution Trace ===").unwrap();
        for event in &output.trace {
            match event {
                TraceEvent::Success(step) => {
                    write!(
                        &mut buffer,
                        "✓ Line {}: {} = {} ({} -> {})",
                        step.line, step.path, step.new_val, step.old_val, step.new_val
                    )
                    .unwrap();
                    if let Some(c) = &step.comment {
                        write!(&mut buffer, "  // {}", c).unwrap();
                    }
                    writeln!(&mut buffer).unwrap();
                }
                TraceEvent::Failure(v) => {
                    let ctx_str = if let Some(c) = &v.current_context {
                        if !c.is_empty() {
                            format!("[{}] ", c)
                        } else {
                            "".to_string()
                        }
                    } else {
                        "".to_string()
                    };
                    writeln!(
                        &mut buffer,
                        "✗ Line {}: {}Error: {}",
                        v.location.line, ctx_str, v.context
                    )
                    .unwrap();
                }
                TraceEvent::Warning(msg, line, ctx) => {
                    let ctx_str = if ctx.is_empty() {
                        "".to_string()
                    } else {
                        format!("[{}] ", ctx)
                    };
                    writeln!(&mut buffer, "⚠ Line {}: {}Warning: {}", line, ctx_str, msg).unwrap();
                }
            }
        }
        writeln!(&mut buffer).unwrap();
    }

    // Settings
    let (compact_mode, output_format, annotate_mode, force_tabular_arrays) =
        if let Some(state) = &output.final_state {
            let json = state.to_full_json();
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
        } else {
            (false, "jsonc".to_string(), false, true)
        };

    let config = Config::default()
        .with_compact(compact_mode)
        .with_cross_gap(false)
        .with_label_attach(LabelAttach::Start);

    // 2. Errors
    if let Some(err) = &output.error {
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
    }

    // 3. Current State
    if let Some(state) = &output.final_state {
        writeln!(&mut buffer, "\n=== Current State ===").unwrap();
        if output_format == "toon" {
            let schema_root = state.0 .0.get("__nas__").and_then(|v| v.get("schema"));
            let toon_options = ToonOptions {
                annotate: annotate_mode,
                force_tabular_arrays,
            };
            writeln!(
                &mut buffer,
                "{}",
                ToonFormatter::format_with_schema_options(
                    &state.to_json(),
                    schema_root,
                    toon_options
                )
            )
            .unwrap();
        } else {
            // Default JSONC
            let schema_root = state.0 .0.get("__nas__").and_then(|v| v.get("schema"));
            let jsonc = state_to_jsonc(&state.to_json(), schema_root, 0);
            writeln!(&mut buffer, "{}", jsonc).unwrap();
        }
    } else {
        writeln!(&mut buffer, "\n=== Current State (Unavailable) ===").unwrap();
    }

    String::from_utf8_lossy(&buffer).to_string()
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
