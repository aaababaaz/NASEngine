use serde_json::Value as JsonValue;

pub(super) fn fmt_val(val: Option<&JsonValue>) -> String {
    match val {
        Some(v) => v.to_string(),
        None => "undefined".to_string(),
    }
}

pub(super) fn ast_value_to_json(val: &crate::ast::Value) -> JsonValue {
    match val {
        crate::ast::Value::Null => JsonValue::Null,
        crate::ast::Value::Bool(b) => JsonValue::Bool(*b),
        crate::ast::Value::Number(n) => serde_json::Number::from_f64(*n)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        crate::ast::Value::String(s) => JsonValue::String(s.to_string()),
        crate::ast::Value::Array(arr) => {
            JsonValue::Array(arr.iter().map(|v| ast_value_to_json(&v.value)).collect())
        }
        crate::ast::Value::Object(obj) => {
            let mut map = serde_json::Map::new();
            for (k, v) in obj {
                map.insert(k.to_string(), ast_value_to_json(&v.value));
            }
            JsonValue::Object(map)
        }
        crate::ast::Value::Table { fields, rows } => {
            // v1.5 direction: represent tables as JSON array-of-objects (NoSQL style),
            // and only render as tabular arrays at output time (TOON / JSONC formatting).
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
