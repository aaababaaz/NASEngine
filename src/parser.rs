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

                                                                                                                                                                                                                                                                                                                     
/// 解析一个带引号的字符串路径段。                                                                                                                                                                                                                                                                                           
pub fn quoted_path_parser<'src>() -> impl Parser<'src, &'src str, PathSegment, extra::Err<Rich<'src, char>>> {                                                                                                                                                                                                                                              
    just('"')                                                                                                                                                                                                                                                                                                                
        .ignore_then(none_of('"').repeated().collect::<String>())                                                                                                                                                                                                                                                            
        .then_ignore(just('"'))                                                                                                                                                                                                                                                                                              
        .map_with(|text, e| PathSegment(text, e.span()))                                                                                                                                                                                                                                                                 
        .labelled("a quoted path segment")
}                                             

// fn parser_main<'src>() -> impl Parser<'src, &'src str, Result<Vec<Statement>, Vec<NasError>>, extra::Err<Rich<'src, char>>> {

//     let path_ident = choice((
        
//     ));
// }