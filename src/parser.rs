//! 解析器模块的公共接口。
//!
//! 具体的解析逻辑将由您使用 `chumsky` 在此处实现。

use crate::ast::{Path, PathSegment, Statement, Value, Span};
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
        .labelled("QUOTED_PATH_SEGMENT")
}

/// 解析一个带单引号的字符串路径段。
pub fn single_quoted_path_parser<'src>() -> impl Parser<'src, &'src str, PathSegment, extra::Err<Rich<'src, char>>> {
    just('\'')
        .ignore_then(none_of('\'').repeated().collect::<String>())
        .then_ignore(just('\''))
        .map_with(|text, e| PathSegment(text, e.span()))
        .labelled("SINGLE_QUOTED_PATH_SEGMENT")
}

/// 解析一个不带引号的路径段。
/// 它会一直消耗字符，直到遇到路径分隔符 `.` 或语句的结尾。
pub fn path_part_parser<'src>() -> impl Parser<'src, &'src str, PathSegment, extra::Err<Rich<'src, char>>> {
    // 修正: 一个路径段由一个或多个非点号的字符组成
    none_of('.')
        .repeated()
        .at_least(1)
        .collect::<String>()
        .map_with(|text, e| PathSegment(text, e.span()))
        .labelled("PATH_PART")
}

/// 解析一个完整的路径段，可以是带引号的或不带引号的。
pub fn path_segment_parser<'src>() -> impl Parser<'src, &'src str, PathSegment, extra::Err<Rich<'src, char>>> {
    // 使用 `choice` 组合子，优先尝试解析带引号的字符串
    choice((
        quoted_path_parser(),
        single_quoted_path_parser(),
        path_part_parser(),
    ))
    .labelled("PATH_SEGMENT")
}

/// 解析一个由点号连接的完整路径。
pub fn path_parser<'src>() -> impl Parser<'src, &'src str, Path, extra::Err<Rich<'src, char>>> {
    path_segment_parser()
        .separated_by(just('.'))
        .at_least(1) // 路径至少需要一个段
        .collect::<Vec<PathSegment>>()
        .map_with(|segments, e| (segments, e.span()))
        .labelled("PATH")
}

// fn parser_main<'src>() -> impl Parser<'src, &'src str, Result<Vec<Statement>, Vec<NasError>>, extra::Err<Rich<'src, char>>> {                                                                                                                                                                                            
                                                                                                                                                                                                                                                                                                                            
//     let path_ident = choice((                                                                                                                                                                                                                                                                                            
                                                                                                                                                                                                                                                                                                                            
//     ));                                                                                                                                                                                                                                                                                                                  
// }
