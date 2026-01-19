//! 错误报告和状态可视化模块。

use crate::engine::ExecutionOutput;
use ariadne::{Report, ReportKind, Label, Source, Color};
use serde_json::Value as JsonValue;
use std::io::Write;

/// 生成完整的执行报告，包含追踪、错误诊断和带注释的最终状态。
pub fn create_report(output: &ExecutionOutput, source: &str) -> String {
    let mut buffer = Vec::new();

    // 1. Trace
    if !output.trace.is_empty() {
        writeln!(&mut buffer, "=== Execution Trace ===").unwrap();
        for step in &output.trace {
            write!(&mut buffer, "✓ Line {}: {} ({} -> {})", step.line, step.code, step.old_val, step.new_val).unwrap();
            if let Some(c) = &step.comment {
                write!(&mut buffer, "  // {}", c).unwrap();
            }
            writeln!(&mut buffer).unwrap();
        }
        writeln!(&mut buffer).unwrap();
    }

    // 2. Errors
    if let Some(err) = &output.error {
        for v in &err.violations {
            let label_msg = format!("Expected {:?}, Found {:?}", v.expected, v.found);
            Report::build(ReportKind::Error, "script.nas", v.location.offset)
                .with_message(format!("Runtime Error: {}", v.context))
                .with_label(
                    Label::new(("script.nas", v.location.offset..v.location.offset + 1)) // Approximate span
                        .with_message(label_msg)
                        .with_color(Color::Red),
                )
                .finish()
                .write(("script.nas", Source::from(source)), &mut buffer)
                .unwrap();
        }
    }

    // 3. Current State (JSONC)
    if let Some(state) = &output.final_state {
        writeln!(&mut buffer, "\n=== Current State ===").unwrap();
        let schema_root = state.0.0.get("__nas__").and_then(|v| v.get("schema"));
        let jsonc = state_to_jsonc(&state.to_json(), schema_root, 0);
        writeln!(&mut buffer, "{}", jsonc).unwrap();
    } else {
        writeln!(&mut buffer, "\n=== Current State (Unavailable) ===").unwrap();
    }

    String::from_utf8_lossy(&buffer).to_string()
}

pub fn state_to_jsonc(val: &JsonValue, schema: Option<&JsonValue>, indent: usize) -> String {
    let indent_str = "  ".repeat(indent);
    match val {
        JsonValue::Object(map) => {
            if map.is_empty() { return "{}".to_string(); }
            let mut s = String::from("{\n");
            for (k, v) in map {
                if k == "__nas__" { continue; }

                let child_schema = schema.and_then(|s| s.get(k));
                let attr = child_schema.and_then(|s| s.get("__attr"));

                // Metadata collection
                let desc = attr.and_then(|a| a.get("description")).and_then(|d| d.as_str());
                let type_ = attr.and_then(|a| a.get("type")).and_then(|t| t.as_str());
                let constraint = attr.and_then(|a| a.get("constraint")).and_then(|c| c.as_str());

                // Inject comments
                let mut comments = Vec::new();
                if let Some(d) = desc {
                    for line in d.lines() { comments.push(line.to_string()); }
                }

                let mut meta_parts = Vec::new();
                if let Some(t) = type_ { meta_parts.push(format!("type: {}", t)); }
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

                s.push_str(&format!("{}  {:?}: {},\n", indent_str, k, state_to_jsonc(v, child_schema, indent + 1)));
            }
            s.push_str(&format!("{}}}", indent_str));
            s
        }
        JsonValue::Array(arr) => {
            if arr.is_empty() { return "[]".to_string(); }
            let mut s = String::from("[\n");
            let child_schema = schema.and_then(|s| s.get("0"));
            for v in arr {
                s.push_str(&format!("{}  {},\n", indent_str, state_to_jsonc(v, child_schema, indent + 1)));
            }
            s.push_str(&format!("{}]", indent_str));
            s
        }
        _ => val.to_string(),
    }
}