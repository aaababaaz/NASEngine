//! 定义 NAS 的抽象语法树 (AST)。

use chumsky::span::SimpleSpan;
use std::borrow::Cow;

pub type Span = SimpleSpan;

#[derive(Debug, Clone, PartialEq)]
pub struct Spanned<T> {
    pub value: T,
    pub span: Span,
}

impl<T> Spanned<T> {
    pub fn new(value: T, span: Span) -> Self {
        Self { value, span }
    }
}

/// 赋值操作符
#[derive(Debug, Clone, PartialEq)]
pub enum AssignOp {
    Assign,    // =
    AddAssign, // +=
    SubAssign, // -=
}

/// 比较操作符 (v1.4 新增)
#[derive(Debug, Clone, PartialEq)]
pub enum ComparisonOp {
    Eq,    // =
    Ne,    // !=
    Gt,    // >
    Lt,    // <
    Ge,    // >=
    Le,    // <=
}

/// 条件表达式 (v1.4 新增)
#[derive(Debug, Clone, PartialEq)]
pub enum ConditionExpr<'a> {
    Comparison {
        field: Cow<'a, str>,
        op: ComparisonOp,
        value: Spanned<Value<'a>>,
    },
    // 支持逻辑组合（满足现有测试用例的需求）
    And(Box<ConditionExpr<'a>>, Box<ConditionExpr<'a>>),
    Or(Box<ConditionExpr<'a>>, Box<ConditionExpr<'a>>),
}

/// 一个路径段，可以是标识符、带引号的字符串或索引。
#[derive(Debug, Clone, PartialEq)]
pub enum PathSegment<'a> {
    Ident(Cow<'a, str>),
    Quoted(Cow<'a, str>),
    Index(usize),
    Bracketed(Cow<'a, str>),
    Condition(ConditionExpr<'a>), // v1.4 新增
}

/// 一个已解析的路径。
#[derive(Debug, Clone, PartialEq)]
pub struct Path<'a> {
    pub absolute: bool, // 是否以 . 开头
    pub segments: Vec<Spanned<PathSegment<'a>>>,
}

/// 一个值。
#[derive(Debug, Clone, PartialEq)]
pub enum Value<'a> {
    Null,
    Bool(bool),
    Number(f64),
    String(Cow<'a, str>),
    Array(Vec<Spanned<Value<'a>>>),
    Object(Vec<(Cow<'a, str>, Spanned<Value<'a>>)>),
    Table {
        fields: Vec<Cow<'a, str>>,
        rows: Vec<Vec<Spanned<Value<'a>>>>
    },
}

/// 一条完整的 NAS 语句。
#[derive(Debug, Clone, PartialEq)]
pub enum Statement<'a> {
    /// 赋值操作: `path = value`, `path += value`, `path -= value`
    Assignment {
        path: Spanned<Path<'a>>,
        op: AssignOp,
        value: Spanned<Value<'a>>,
        comment: Option<String>,
    },
    /// 上下文块: `path: { ... statements ... }`
    Block {
        path: Spanned<Path<'a>>,
        statements: Vec<Spanned<Statement<'a>>>,
        comment: Option<String>,
    },
    /// 注释
    Comment(String),
}
