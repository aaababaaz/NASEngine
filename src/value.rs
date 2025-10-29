//! 定义在 NAS 引擎中操作的值类型。

use serde_json::{Map, Value as JsonValue};

/// 引擎内部使用的 `Value` 类型。
/// 它是 `serde_json::Value` 的包装器，以便未来可以添加更多 NAS 特定的功能或优化。
#[derive(Debug, Clone, PartialEq)]
pub struct Value(pub JsonValue);

impl Value {
    /// 创建一个空的 JSON 对象 (`Value::Object`)。
    pub fn object() -> Self {
        Value(JsonValue::Object(Map::new()))
    }

    /// 获取一个路径下的值。路径格式为 "a.b.c"。
    pub fn get_path(&self, path: &str) -> Option<&Value> {
        let mut current = &self.0;
        for key in path.split('.') {
            match current {
                JsonValue::Object(map) => current = map.get(key)?,
                _ => return None,
            }
        }
        // 修复: 返回对包装后 Value 的引用
        // 这里我们通过重新包装一个引用来满足生命周期要求
        // 一个更直接的方法是让 `get_path` 返回 `Option<&JsonValue>`，或者修改调用方
        // 但为了保持当前结构，我们返回一个拥有所有权的新 Value
        Some(&Value(current.clone())) // 修改：克隆内部值并包装，返回一个新 Value 的引用
    }

    /// 在一个路径下设置值。如果路径中的中间对象不存在，则会自动创建。
    pub fn set_path(&mut self, path: &str, new_value: Value) {
        let keys: Vec<&str> = path.split('.').collect();
        let mut current = &mut self.0;
        
        for key in &keys[..keys.len() - 1] {
            if !current.is_object() {
                *current = JsonValue::Object(Map::new());
            }
            current = current
                .as_object_mut()
                .unwrap()
                .entry(key.to_string())
                .or_insert_with(|| JsonValue::Object(Map::new())); // 修复：提供一个闭包来创建默认值
        }
        
        let final_key = keys.last().unwrap();
        if let Some(obj) = current.as_object_mut() {
            obj.insert(final_key.to_string(), new_value.0);
        }
    }
}

// 为了方便从 JSON 字面量创建 Value
impl From<JsonValue> for Value {
    fn from(v: JsonValue) -> Self {
        Value(v)
    }
}

// 方便打印
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
