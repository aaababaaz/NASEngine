//! NAS dump formatter: serialize JSON state into executable NAS statements.
//!
//! Goals:
//! - Output must be valid NAS syntax (no multi-line value literals; use blocks).
//! - Output should be reasonably readable and deterministic.
//! - Intended for "state dump" display and copy/paste workflows.

use serde_json::Value;
use std::fmt::Write;

#[derive(Debug, Clone, Copy)]
pub struct NasDumpOptions {
    /// Spaces per indentation level when emitting blocks.
    pub indent: usize,
    /// When true, emit schema comments (`__attr.description` and `type/constraint`) above keys.
    ///
    /// This is safe for execution (NAS supports line comments), but increases output size.
    pub annotate: bool,
    /// When true, quote every object key in emitted paths.
    ///
    /// When false (default), only quote keys that would be ambiguous in NAS path syntax.
    pub quote_all_keys: bool,
}

impl Default for NasDumpOptions {
    fn default() -> Self {
        Self {
            indent: 2,
            annotate: false,
            quote_all_keys: false,
        }
    }
}

pub struct NasFormatter;

impl NasFormatter {
    pub fn format(val: &Value) -> String {
        Self::format_with_schema_options(val, None, NasDumpOptions::default())
    }

    pub fn format_with_schema(val: &Value, schema_root: Option<&Value>) -> String {
        Self::format_with_schema_options(val, schema_root, NasDumpOptions::default())
    }

    pub fn format_with_schema_options(
        val: &Value,
        schema_root: Option<&Value>,
        options: NasDumpOptions,
    ) -> String {
        let mut out = String::new();
        emit_root(&mut out, val, schema_root, 0, options);
        if out.ends_with('\n') {
            out.pop();
        }
        out
    }
}

fn emit_root(
    out: &mut String,
    val: &Value,
    schema: Option<&Value>,
    depth: usize,
    options: NasDumpOptions,
) {
    match val {
        Value::Object(map) => {
            for (k, v) in map {
                if k == "__nas__" {
                    continue;
                }
                let child_schema = schema_child(schema, k);
                emit_entry(out, k, v, child_schema, depth, options);
            }
        }
        _ => {
            // Root should be an object in NAS state. For robustness, still render a synthetic root.
            emit_value_assignment(out, "__root__", val, depth, options);
        }
    }
}

fn emit_entry(
    out: &mut String,
    key: &str,
    val: &Value,
    schema: Option<&Value>,
    depth: usize,
    options: NasDumpOptions,
) {
    let key_seg = fmt_key_segment(key, options);

    match val {
        Value::Object(map) => {
            if map.is_empty() {
                emit_line(out, depth, options, &format!("{key_seg} = {{}}"));
                return;
            }

            if options.annotate {
                emit_schema_comments(out, schema, depth, options);
            }

            emit_line(out, depth, options, &format!("{key_seg}:"));
            for (child_k, child_v) in map {
                if child_k == "__nas__" {
                    continue;
                }
                let child_schema = schema_child(schema, child_k);
                emit_entry(out, child_k, child_v, child_schema, depth + 1, options);
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                emit_line(out, depth, options, &format!("{key_seg} = []"));
                return;
            }

            if options.annotate {
                emit_schema_comments(out, schema, depth, options);
            }

            emit_line(out, depth, options, &format!("{key_seg}:"));
            let child_schema = schema_child(schema, "0"); // template fallback
            for (idx, item) in arr.iter().enumerate() {
                emit_index_entry(out, idx, item, child_schema, depth + 1, options);
            }
        }
        _ => {
            if options.annotate {
                emit_schema_comments(out, schema, depth, options);
            }
            emit_value_assignment(out, &key_seg, val, depth, options);
        }
    }
}

fn emit_index_entry(
    out: &mut String,
    idx: usize,
    val: &Value,
    schema: Option<&Value>,
    depth: usize,
    options: NasDumpOptions,
) {
    match val {
        Value::Object(map) => {
            if map.is_empty() {
                emit_line(out, depth, options, &format!("{idx} = {{}}"));
                return;
            }
            emit_line(out, depth, options, &format!("{idx}:"));
            for (child_k, child_v) in map {
                if child_k == "__nas__" {
                    continue;
                }
                let child_schema = schema_child(schema, child_k);
                emit_entry(out, child_k, child_v, child_schema, depth + 1, options);
            }
        }
        Value::Array(arr) => {
            if arr.is_empty() {
                emit_line(out, depth, options, &format!("{idx} = []"));
                return;
            }
            emit_line(out, depth, options, &format!("{idx}:"));
            let child_schema = schema_child(schema, "0");
            for (sub_idx, item) in arr.iter().enumerate() {
                emit_index_entry(out, sub_idx, item, child_schema, depth + 1, options);
            }
        }
        _ => emit_value_assignment(out, &idx.to_string(), val, depth, options),
    }
}

fn emit_value_assignment(
    out: &mut String,
    key_seg: &str,
    val: &Value,
    depth: usize,
    options: NasDumpOptions,
) {
    let rhs = fmt_value(val);
    emit_line(out, depth, options, &format!("{key_seg} = {rhs}"));
}

fn emit_line(out: &mut String, depth: usize, options: NasDumpOptions, line: &str) {
    let indent = " ".repeat(depth * options.indent);
    writeln!(out, "{}{}", indent, line).unwrap();
}

fn fmt_value(val: &Value) -> String {
    match val {
        Value::Null => "null".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_string()),
        // Avoid multi-line value literals; containers are emitted via blocks.
        Value::Array(_) => "[]".to_string(),
        Value::Object(_) => "{}".to_string(),
    }
}

fn fmt_key_segment(key: &str, options: NasDumpOptions) -> String {
    if options.quote_all_keys || !is_safe_path_ident(key) {
        serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_string())
    } else {
        key.to_string()
    }
}

fn is_safe_path_ident(key: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    // Pure digits would be parsed as an array index.
    if key.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    // Keywords are tokenized before Ident.
    if matches!(key, "null" | "true" | "false") {
        return false;
    }
    // Starts with comment openers.
    if key.starts_with('#') || key.starts_with("//") {
        return false;
    }

    key.chars().all(|c| {
        !c.is_whitespace()
            && !matches!(
                c,
                '.' | ','
                    | ':'
                    | ';'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '('
                    | ')'
                    | '='
                    | '+'
                    | '-'
                    | '"'
                    | '\''
                    | '>'
                    | '<'
                    | '@'
            )
    })
}

fn schema_child<'a>(schema: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    let schema = schema?;
    schema.get(key).or_else(|| {
        schema
            .get("__attr")
            .and_then(|a| a.get("fields"))
            .and_then(|f| f.as_object())
            .and_then(|fields| fields.get(key))
    })
}

fn emit_schema_comments(
    out: &mut String,
    schema: Option<&Value>,
    depth: usize,
    options: NasDumpOptions,
) {
    let Some(node) = schema else {
        return;
    };
    let Some(attr) = node.get("__attr") else {
        return;
    };

    let desc = attr
        .get("description")
        .and_then(|d| d.as_str())
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let type_ = attr.get("type").and_then(|t| t.as_str());
    let constraint = attr.get("constraint").and_then(|c| c.as_str());

    let indent = " ".repeat(depth * options.indent);

    if let Some(d) = desc {
        for line in d.lines() {
            writeln!(out, "{}// {}", indent, line).unwrap();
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
        writeln!(out, "{}// | {}", indent, meta_parts.join(", ")).unwrap();
    }
}
