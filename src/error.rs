//! 定义 NAS 引擎使用的统一错误类型。

use crate::value::Value;
use serde::Serialize;
use std::fmt;

/// 统一的错误类型：结构化容器
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NasError {
    pub violations: Vec<ConstraintViolation>,
}

impl NasError {
    pub fn new(violations: Vec<ConstraintViolation>) -> Self {
        Self { violations }
    }

    pub fn single(violation: ConstraintViolation) -> Self {
        Self {
            violations: vec![violation],
        }
    }
}

impl std::error::Error for NasError {}

impl fmt::Display for NasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "NAS Execution Failed with {} violations:",
            self.violations.len()
        )?;
        for v in &self.violations {
            write!(
                f,
                "\n  - [{}] Expected {:?}, Found {:?}",
                v.context, v.expected, v.found
            )?;
            if let Some(loc) = &v.source_line {
                write!(f, "\n    At: {}", loc)?;
            }
        }
        Ok(())
    }
}

/// 单次约束违反
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConstraintViolation {
    pub expected: Evidence,
    pub found: Evidence,
    pub context: Context,
    pub location: Location,
    pub source_line: Option<String>,
    pub current_context: Option<String>,
}

/// “物证”枚举
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Evidence {
    Token(String),
    Value(Value),
    Type(SchemaType),
    EndOfInput,
    Missing,
    Unknown,
    Path(String),
    Constraint(String),
    Operation(String),
}

/// Schema 类型枚举
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum SchemaType {
    String,
    Number,
    Boolean,
    Array,
    Object,
    Any,
}

impl fmt::Display for SchemaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

/// 上下文
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Context {
    Parsing(String),
    Validation(String),
    Execution(String),
    Security(String),
}

impl fmt::Display for Context {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Context::Parsing(s) => write!(f, "Parsing({})", s),
            Context::Validation(s) => write!(f, "Validation({})", s),
            Context::Execution(s) => write!(f, "Execution({})", s),
            Context::Security(s) => write!(f, "Security({})", s),
        }
    }
}

/// 位置信息
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
pub struct Location {
    pub line: usize,
    pub column: usize,
    pub offset: usize,
}
