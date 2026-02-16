//! TOON Format Serializer for NAS Engine
//! Follows spec: https://github.com/toon-format/spec

use serde_json::Value;
use std::collections::HashSet;
use std::fmt::Write;

#[derive(Debug, Clone, Copy)]
pub struct ToonOptions {
    pub annotate: bool,
    pub force_tabular_arrays: bool,
}

impl Default for ToonOptions {
    fn default() -> Self {
        Self {
            annotate: false,
            force_tabular_arrays: true,
        }
    }
}

pub struct ToonFormatter;

impl ToonFormatter {
    pub fn format(val: &Value) -> String {
        Self::format_with_options(val, None, ToonOptions::default())
    }

    pub fn format_with_schema(val: &Value, schema_root: Option<&Value>) -> String {
        Self::format_with_options(val, schema_root, ToonOptions::default())
    }

    pub fn format_annotated(val: &Value, schema_root: Option<&Value>) -> String {
        Self::format_with_options(
            val,
            schema_root,
            ToonOptions {
                annotate: true,
                ..ToonOptions::default()
            },
        )
    }

    pub fn format_with_schema_options(
        val: &Value,
        schema_root: Option<&Value>,
        options: ToonOptions,
    ) -> String {
        Self::format_with_options(val, schema_root, options)
    }

    fn format_with_options(
        val: &Value,
        schema_root: Option<&Value>,
        options: ToonOptions,
    ) -> String {
        let mut out = String::new();
        format_recursive(&mut out, val, schema_root, 0, None, options);
        // Ensure no trailing newline? TOON spec: "No trailing newline at the end of the document"
        if out.ends_with('\n') {
            out.pop();
        }
        out
    }
}

fn format_recursive(
    out: &mut String,
    val: &Value,
    schema: Option<&Value>,
    depth: usize,
    key: Option<&str>,
    options: ToonOptions,
) {
    let indent = "  ".repeat(depth);

    if options.annotate {
        if let Some(k) = key {
            if k != "__nas__" {
                write_schema_comments(out, schema, &indent);
            }
        }
    }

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
                    let child_schema = schema_child(schema, sub_k);
                    format_recursive(out, sub_v, child_schema, depth + 1, Some(sub_k), options);
                }
            } else {
                // Root object or inline anonymous? Root usually has no key.
                for (sub_k, sub_v) in map {
                    if sub_k == "__nas__" {
                        continue;
                    }
                    let child_schema = schema_child(schema, sub_k);
                    format_recursive(out, sub_v, child_schema, depth, Some(sub_k), options);
                }
            }
        }
        Value::Array(arr) => {
            if let Some(fields) = tabular_fields_for_object_array(arr, schema, options) {
                format_object_array_tabular(out, arr, &fields, depth, key);
                return;
            }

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
                                format_recursive(
                                    &mut temp,
                                    first_v,
                                    None,
                                    0,
                                    Some(first_k),
                                    options,
                                );
                                write!(out, "{}", temp).unwrap();

                                // Print remaining fields indented
                                for (k, v) in iter {
                                    format_recursive(out, v, None, depth + 1, Some(k), options);
                                }
                            } else {
                                // Empty object "{}" inside list -> "-"
                                out.push('\n');
                            }
                        } else {
                            // Array or Table inside list
                            out.push('\n');
                            format_recursive(out, item, None, depth + 2, None, options);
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

fn write_schema_comments(out: &mut String, schema: Option<&Value>, indent: &str) {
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

    let mut comments: Vec<String> = Vec::new();
    if let Some(d) = desc {
        comments.extend(d.lines().map(|l| l.to_string()));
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

    for c in comments {
        writeln!(out, "{}// {}", indent, c).unwrap();
    }
}

fn tabular_fields_for_object_array(
    arr: &[Value],
    schema: Option<&Value>,
    options: ToonOptions,
) -> Option<Vec<String>> {
    let schema_order = schema_field_order(schema);
    let schema_is_table = schema
        .and_then(|s| s.get("__attr"))
        .and_then(|a| a.get("type"))
        .and_then(|t| t.as_str())
        == Some("table");
    let force_tabular_arrays = options.force_tabular_arrays;

    // Empty array: only tabularize when schema declares a table and provides a field order.
    if arr.is_empty() {
        if schema_is_table {
            if let Some(fields) = schema_order.clone().filter(|v| !v.is_empty()) {
                return Some(fields);
            }
        }
        return None;
    }

    let mut fields = Vec::new();
    let mut seen = HashSet::new();
    let mut intersection: Option<HashSet<String>> = None;

    for item in arr {
        let obj = item.as_object()?;
        let keys: HashSet<String> = obj.keys().cloned().collect();
        intersection = Some(match intersection.take() {
            None => keys,
            Some(prev) => prev.intersection(&keys).cloned().collect(),
        });
        for k in obj.keys() {
            if seen.insert(k.to_string()) {
                fields.push(k.to_string());
            }
        }
    }

    if fields.is_empty() {
        if schema_is_table {
            if let Some(fields) = schema_order.clone().filter(|v| !v.is_empty()) {
                return Some(fields);
            }
        }
        return None;
    }

    // Avoid accidental "tabularization" for heterogeneous arrays-of-objects
    // where no key is common across all rows (e.g. [{"a":1},{"b":2}]).
    //
    // For schema-declared tables, we can force tabular output even if rows are sparse or disjoint
    // (missing fields are rendered as `null` cells), but this is not TOON-spec tabular detection.
    // It is controlled by `__nas__.settings.toon.force_tabular_arrays` (default: true).
    let intersection_empty = intersection.as_ref().map(|s| s.is_empty()).unwrap_or(true);
    if intersection_empty && !(schema_is_table && force_tabular_arrays) {
        return None;
    }

    // Strict/spec mode: require all rows to have the same set of keys.
    // (If they do not, the encoder must fall back to "Objects as List Items".)
    if !force_tabular_arrays {
        let inter_len = intersection.as_ref().map(|s| s.len()).unwrap_or(0);
        if inter_len != fields.len() {
            return None;
        }
        for item in arr {
            let obj = item.as_object().expect("checked above");
            if obj.len() != fields.len() {
                return None;
            }
        }
    }

    // Spec guard (non-forced arrays-of-objects): require a non-empty intersection so we don't
    // accidentally tabularize disjoint objects.
    if !schema_is_table && intersection_empty {
        return None;
    }

    // Only tabularize if all present values are primitives.
    for item in arr {
        let obj = item.as_object().expect("checked above");
        for f in &fields {
            if let Some(v) = obj.get(f) {
                if !is_primitive(v) {
                    return None;
                }
            }
        }
    }

    Some(merge_field_order(schema_order, fields))
}

fn schema_field_order(schema: Option<&Value>) -> Option<Vec<String>> {
    let node = schema?;
    let attr = node.get("__attr");

    if let Some(arr) = attr
        .and_then(|a| a.get("fields_order"))
        .and_then(|v| v.as_array())
    {
        let out: Vec<String> = arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect();
        if !out.is_empty() {
            return Some(out);
        }
    }

    if let Some(obj) = attr
        .and_then(|a| a.get("fields"))
        .and_then(|v| v.as_object())
    {
        let out: Vec<String> = obj.keys().cloned().collect();
        if !out.is_empty() {
            return Some(out);
        }
    }

    // Canonical A: columns are direct children under the table node.
    if let Some(obj) = node.as_object() {
        let out: Vec<String> = obj
            .keys()
            .filter(|k| k.as_str() != "__attr")
            .cloned()
            .collect();
        if !out.is_empty() {
            return Some(out);
        }
    }

    None
}

fn merge_field_order(schema_order: Option<Vec<String>>, data_order: Vec<String>) -> Vec<String> {
    let Some(schema_fields) = schema_order else {
        return data_order;
    };

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for f in schema_fields {
        if seen.insert(f.clone()) {
            out.push(f);
        }
    }
    for f in data_order {
        if seen.insert(f.clone()) {
            out.push(f);
        }
    }

    out
}

fn format_object_array_tabular(
    out: &mut String,
    arr: &[Value],
    fields: &[String],
    depth: usize,
    key: Option<&str>,
) {
    let indent = "  ".repeat(depth);
    let fields_str = fields.join(",");

    if let Some(k) = key {
        writeln!(out, "{}{}[{}]{{{}}}:", indent, k, arr.len(), fields_str).unwrap();
    } else {
        writeln!(out, "{}[{}]{{{}}}:", indent, arr.len(), fields_str).unwrap();
    }

    let row_indent = "  ".repeat(depth + 1);
    for item in arr {
        let obj = item
            .as_object()
            .expect("checked by tabular_fields_for_object_array");
        let vals: Vec<String> = fields
            .iter()
            .map(|f| format_prim(obj.get(f).unwrap_or(&Value::Null)))
            .collect();
        writeln!(out, "{}{}", row_indent, vals.join(",")).unwrap();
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
