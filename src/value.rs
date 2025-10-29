//! 定义在 NAS 引擎中操作的值类型。

use serde_json::Value as JsonValue;

/// 引擎内部使用的 `Value` 类型。
/// 它是 `serde_json::Value` 的包装器，以便未来可以添加更多 NAS 特定的功能或优化。
#[derive(Debug, Clone, PartialEq)]
pub struct Value(pub JsonValue);

impl Value {
    /// 创建一个空的 JSON 对象 (`Value::Object`)。
    pub fn object() -> Self {
        Value(JsonValue::Object(serde_json::Map::new()))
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
