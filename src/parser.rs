//! 解析器模块的公共接口。
//!
//! 具体的解析逻辑将由您使用 `chumsky` 在此处实现。

use crate::ast::{PathSegment, Statement, Value, Span};
use crate::error::{NasError, Result};
use chumsky::prelude::*;
use chumsky::span::SimpleSpan;

/// NAS 解析器结构体。
pub struct NasParser;

impl NasParser {
    /// 创建一个新的解析器实例。
    pub fn new() -> Self {
        Self
    }

    /// 解析一个完整的 NAS 脚本字符串。
    pub fn parse(&self, _input: &str) -> Result<Vec<Statement>> {
        Err(NasError::ParseError("Parser not yet implemented.".to_string()))
    }
}

// --- 解析器构建块 ---

/// 解析一个带引号的字符串路径段。
pub fn quoted_path_parser() -> impl Parser<char, PathSegment, Error = Rich<char>> {
    just('"')
        .ignore_then(none_of('"').repeated().collect::<String>())
        .then_ignore(just('"'))
        .map_with_span(|text, span| PathSegment(text, span))
        .labelled("a quoted path segment")
}

// --- 测试和开发入口 ---
fn parser_main() {
    // 测试用例
    let inputs = vec![
        "\"大大 阿秋\"",
        "\"魔力水晶（0.26个单位魔法）\"",
        "\"常规字符串\"",
    ];

    for input in inputs {
        println!("尝试解析: {:?}", input);
        match quoted_path_parser().parse(input) {
            Ok(segment) => println!("  -> 成功: {:?}\n", segment),
            Err(e) => println!("  -> 失败: {:?}\n", e),
        }
    }
}

// 为了在开发时方便运行 `parser_main`，可以将其在 `main.rs` 或此处调用
// 目前仅作为函数存在，等待被集成到 `NasParser::parse` 中
