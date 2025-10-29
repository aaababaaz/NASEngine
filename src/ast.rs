//! 定义 NAS 的抽象语法树 (AST)。
//!
//! 注意：chumsky 的 `Span` 需要从外部库导入。
//! 您在设计解析器时需要引入它，例如 `use chumsky::prelude::*;`

// 这是一个占位符，代表您将从 chumsky 导入的 Span 类型。
// 您可以根据需要替换它，例如 `SimpleSpan` 或自定义类型。
pub type Span = std::ops::Range<usize>;

/// 一个路径段，可以是标识符或带引号的字符串。
/// 我们统一用 `String` 来表示，以简化模型。
/// `角色` -> `PathSegment("角色".to_string())`
/// `"大大 阿秋"` -> `PathSegment("大大 阿秋".to_string())`
#[derive(Debug, Clone, PartialEq)]
pub struct PathSegment(pub String, pub Span);

/// 一个已解析的路径，表示为一系列的键/段。
/// 例如 `角色.乌鸦.生命值` 会被解析为 `vec!["角色", "乌鸦", "生命值"]`。
pub type Path = (Vec<PathSegment>, Span);

/// 一条完整的 NAS 语句。
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// 赋值操作: `path = value`
    Assignment {
        /// 目标路径，例如 `vec!["角色", "乌鸦", "生命值"]`
        path: Path,
        /// 要赋予的值
        value: Value,
        /// 源代码中的位置信息
        span: Span,
    },
    /// 增加操作: `path += value`
    Add {
        path: Path,
        value: Value,
        span: Span,
    },
    /// 减少操作: `path -= value`
    Subtract {
        path: Path,
        value: Value,
        span: Span,
    },
    /// 上下文块: `path: { ... statements ... }`
    ContextBlock {
        /// 块的路径
        path: Path,
        /// 块内的所有语句
        statements: Vec<Statement>,
        span: Span,
    },
    /// 注释: `// comment`
    Comment {
        content: String,
        span: Span,
    },
}

/// 一个值，可以是字符串、数字、布尔值或 `null`。
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    String(String, Span),
    Number(f64, Span), // NAS 中的数字默认为浮点数
    Boolean(bool, Span),
    Null(Span),
}
