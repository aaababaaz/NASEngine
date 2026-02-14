//! TOON Format Serializer for NAS Engine
//! Follows spec: https://github.com/toon-format/spec

use serde_json::Value;
use std::fmt::Write;

pub struct ToonFormatter;

impl ToonFormatter {
    pub fn format(val: &Value) -> String {
        let mut out = String::new();
        format_recursive(&mut out, val, 0, None);
        // Ensure no trailing newline? TOON spec: "No trailing newline at the end of the document"
        if out.ends_with('\n') {
            out.pop();
        }
        out
    }
}

fn format_recursive(out: &mut String, val: &Value, depth: usize, key: Option<&str>) {
    // Check for internal Table representation
    if let Some(obj) = val.as_object() {
        if obj.get("__type").and_then(|t| t.as_str()) == Some("table") {
            format_table(out, obj, depth, key);
            return;
        }
    }

    let indent = "  ".repeat(depth);

    match val {
        Value::Object(map) => {
            if let Some(k) = key {
                // Nested object or keyed object
                // If it's empty, "key:" alone
                writeln!(out, "{}{}:", indent, k).unwrap();
                for (sub_k, sub_v) in map {
                    if sub_k == "__nas__" {
                        continue;
                    } // Hide system internal state
                    format_recursive(out, sub_v, depth + 1, Some(sub_k));
                }
            } else {
                // Root object or inline anonymous? Root usually has no key.
                for (sub_k, sub_v) in map {
                    if sub_k == "__nas__" {
                        continue;
                    }
                    format_recursive(out, sub_v, depth, Some(sub_k));
                }
            }
        }
        Value::Array(arr) => {
            if let Some(k) = key {
                write!(out, "{}{}[{}]:", indent, k, arr.len()).unwrap();
            } else {
                write!(out, "{}[{}]:", indent, arr.len()).unwrap();
            }

            if arr.is_empty() {
                out.push('\n');
                return;
            }

            // Primitive array detection (numbers, booleans, simple strings)
            let is_prim = arr.iter().all(is_primitive);

            if is_prim {
                out.push(' ');
                let elems: Vec<String> = arr.iter().map(format_prim).collect();
                out.push_str(&elems.join(","));
                out.push('\n');
            } else {
                out.push('\n');
                for item in arr {
                    let sub_indent = "  ".repeat(depth + 1);
                    write!(out, "{}- ", sub_indent).unwrap();

                    if item.is_object() || item.is_array() {
                        if let Some(obj) = item.as_object() {
                            let mut iter = obj.iter().filter(|(k, _)| k.as_str() != "__nas__");
                            if let Some((first_k, first_v)) = iter.next() {
                                // Print first field inline: "key: val" or "key:"
                                let mut temp = String::new();
                                format_recursive(&mut temp, first_v, 0, Some(first_k));
                                write!(out, "{}", temp).unwrap();

                                // Print remaining fields indented
                                for (k, v) in iter {
                                    format_recursive(out, v, depth + 1, Some(k));
                                }
                            } else {
                                // Empty object "{}" inside list -> "-"
                                out.push('\n');
                            }
                        } else {
                            // Array or Table inside list
                            out.push('\n');
                            format_recursive(out, item, depth + 2, None);
                        }
                    } else {
                        writeln!(out, "{}", format_prim(item)).unwrap();
                    }
                }
            }
        }
        _ => {
            // Leaf value
            let s = format_prim(val);
            if let Some(k) = key {
                writeln!(out, "{}{}: {}", indent, k, s).unwrap();
            } else {
                writeln!(out, "{}{}", indent, s).unwrap();
            }
        }
    }
}

fn format_table(
    out: &mut String,
    obj: &serde_json::Map<String, Value>,
    depth: usize,
    key: Option<&str>,
) {
    let indent = "  ".repeat(depth);
    let fields_val = obj.get("fields").and_then(|v| v.as_array());
    let rows_val = obj.get("rows").and_then(|v| v.as_array());

    if let (Some(fields_arr), Some(rows_arr)) = (fields_val, rows_val) {
        let fields: Vec<String> = fields_arr
            .iter()
            .map(|v| v.as_str().unwrap_or("").to_string())
            .collect();
        let rows_len = rows_arr.len();
        let fields_str = fields.join(",");

        if let Some(k) = key {
            // key[N]{f1,f2}:
            writeln!(out, "{}{}[{}]{{{}}}:", indent, k, rows_len, fields_str).unwrap();
        } else {
            writeln!(out, "{}[{}]{{{}}}:", indent, rows_len, fields_str).unwrap();
        }

        let row_indent = "  ".repeat(depth + 1);
        for row in rows_arr {
            if let Some(arr) = row.as_array() {
                let vals: Vec<String> = arr.iter().map(format_prim).collect();
                writeln!(out, "{}{}", row_indent, vals.join(",")).unwrap();
            }
        }
    }
}

fn is_primitive(v: &Value) -> bool {
    !v.is_array() && !v.is_object()
}

fn format_prim(v: &Value) -> String {
    match v {
        Value::String(s) => {
            let needs_quote = s.is_empty()
                || s.trim() != s
                || s.contains(|c| {
                    matches!(
                        c,
                        ':' | '"' | '\\' | '[' | ']' | '{' | '}' | '\n' | '\r' | '\t' | ','
                    )
                })
                || s.starts_with('-')
                || matches!(s.as_str(), "true" | "false" | "null");

            if needs_quote {
                serde_json::to_string(s).unwrap()
            } else {
                s.to_string()
            }
        }
        Value::Null => "null".to_string(),
        _ => v.to_string(), // Number, Bool
    }
}
