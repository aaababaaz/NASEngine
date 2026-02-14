use serde::{Deserialize, Serialize};
use serde_json::Value as JsonValue;
use std::ops::{Deref, DerefMut};

/// 引擎内部使用的 `Value` 类型。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Value(pub JsonValue);

impl Value {
    /// 创建一个空的 JSON 对象 (`Value::Object`)。
    pub fn object() -> Self {
        Value(JsonValue::Object(serde_json::Map::new()))
    }
}

// 实现自动解引用
impl Deref for Value {
    type Target = JsonValue;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Value {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<JsonValue> for Value {
    fn from(v: JsonValue) -> Self {
        Value(v)
    }
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
