//! 解析器模块的公共接口。
//!
//! 具体的解析逻辑将由您使用 `chumsky` 在此处实现。

use crate::ast::{Statement, PathSegment};
use crate::error::{NasError, Result};
use chumsky::prelude::*;

/// NAS 解析器结构体。
/// 在一个真实的实现中，这将存储一个 `chumsky` 解析器。
pub struct NasParser;

impl NasParser {
    /// 创建一个新的解析器实例。
    pub fn new() -> Self {
        Self
    }

    /// 解析一个完整的 NAS 脚本字符串。
    pub fn parse(&self, _input: &str) -> Result<Vec<Statement>> {
        // 您的实现将在这里构建并运行 chumsky 解析器。
        // 解析器需要将路径字符串（如 "a.b.c"）转换为 `Path`（即 `vec!["a", "b", "c"]`）。
        Err(NasError::ParseError("Parser not yet implemented.".to_string()))
    }
}

/// 解析一个带双引号的字符串路径段。
pub fn quoted_path_parser<'src>() -> impl Parser<'src, &'src str, PathSegment, extra::Err<Rich<'src, char>>> {
    just('"')
        .ignore_then(none_of('"').repeated().collect::<String>())
        .then_ignore(just('"'))
        .map_with(|text, e| PathSegment(text, e.span()))
        .labelled("a quoted path segment")
}

/// 解析一个带单引号的字符串路径段。
pub fn single_quoted_path_parser<'src>() -> impl Parser<'src, &'src str, PathSegment, extra::Err<Rich<'src, char>>> {
    just('\'')
        .ignore_then(none_of('\'').repeated().collect::<String>())
        .then_ignore(just('\''))
        .map_with(|text, e| PathSegment(text, e.span()))
        .labelled("a single-quoted path segment")
}

// --- 测试和开发入口 ---
fn parser_main() {
    // 测试用例
    let inputs = vec![
        "\"大大 阿秋\"",
        "'单引号路径'",
        "角色", // 这个会在后面测试
    ];

    println!("--- 测试双引号路径解析器 ---");
    for input in &inputs {
        println!("尝试解析: {:?}", input);
        match quoted_path_parser().parse(input) {
            Ok(segment) => println!("  -> 成功: {:?}\n", segment),
            Err(e) => println!("  -> 失败: {:?}\n", e),
        }
    }
    
    println!("--- 测试单引号路径解析器 ---");
    for input in &inputs {
        println!("尝试解析: {:?}", input);
        match single_quoted_path_parser().parse(input) {
            Ok(segment) => println!("  -> 成功: {:?}\n", segment),
            Err(e) => println!("  -> 失败: {:?}\n", e),
        }
    }
}
