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
            let mut map = serde_json::Map::new();
            map.insert("__type".to_string(), JsonValue::String("table".to_string()));
            map.insert(
                "fields".to_string(),
                JsonValue::Array(fields.iter().map(|f| JsonValue::String(f.to_string())).collect()),
            );
            map.insert(
                "rows".to_string(),
                JsonValue::Array(
                    rows.iter()
                        .map(|row| {
                            JsonValue::Array(row.iter().map(|v| ast_value_to_json(&v.value)).collect())
                        })
                        .collect(),
                ),
            );
            JsonValue::Object(map)
        }
    }
}

