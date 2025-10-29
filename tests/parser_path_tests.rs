//! 针对 `parser.rs` 中路径解析功能的集成测试。

use nas_engine::ast::PathSegment;
use nas_engine::parser::quoted_path_parser;
use chumsky::prelude::*;

#[test]
fn test_quoted_path_parser_success_cases() {
    let parser = quoted_path_parser();

    // 成功案例
    let test_cases = vec![
        ("\"角色\"", "角色"),
        ("\"大大 阿秋\"", "大大 阿秋"),
        ("\"魔力水晶（0.26个单位魔法）\"", "魔力水晶（0.26个单位魔法）"),
        ("\"123\"", "123"),
        ("\"_special-characters_!@#$%\"", "_special-characters_!@#$%"),
        ("\"\"", ""), // 空字符串
    ];

    for (input, expected_text) in test_cases {
        let result = parser.parse(input);
        assert!(result.is_ok(), "Expected parser to succeed for input: {}", input);
        
        let PathSegment(text, span) = result.unwrap();
        assert_eq!(text, expected_text, "Parsed text does not match for input: {}", input);
        assert_eq!(span.start, 0, "Span start should be 0 for input: {}", input);
        assert_eq!(span.end, input.len(), "Span end should match input length for: {}", input);
    }
}

#[test]
fn test_quoted_path_parser_failure_cases() {
    let parser = quoted_path_parser();

    // 失败案例
    let test_cases = vec![
        "角色",               // 缺少引号
        "\"未闭合的字符串",   // 缺少结束引号
        "\"\"\"",             // 多余的引号
        "",                   // 空输入
        " \"带空格前缀\"",     // 前导空格
        "\"带空格后缀\" ",     // 尾随空格
    ];

    for input in test_cases {
        let result = parser.parse(input);
        assert!(result.is_err(), "Expected parser to fail for input: {}", input);
    }
}
