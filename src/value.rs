//! 定义在 NAS 引擎中操作的值类型。

use std::ops::{Deref, DerefMut};
use serde_json::Value as JsonValue;

/// 引擎内部使用的 `Value` 类型。
/// 它是 `serde_json::Value` 的透明包装器，通过 `Deref` trait 提供对其所有方法的直接访问。
/// 这允许我们保留一个独立的类型空间，同时避免了手动访问内部 `.0` 的不便。
#[derive(Debug, Clone, PartialEq)]
pub struct Value(pub JsonValue);

impl Value {
    /// 创建一个空的 JSON 对象 (`Value::Object`)。
    pub fn object() -> Self {
        Value(JsonValue::Object(serde_json::Map::new()))
    }
}

// 实现自动解引用，允许 `&Value` 被当作 `&JsonValue` 使用
impl Deref for Value {
    type Target = JsonValue;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

// 实现自动可变解引用，允许 `&mut Value` 被当作 `&mut JsonValue` 使用
impl DerefMut for Value {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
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
