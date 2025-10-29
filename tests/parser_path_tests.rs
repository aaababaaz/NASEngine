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
        
        // 修复: 使用 `into_output_results()` 一次性获取输出和标准 Result
        let (output, parse_result) = result.into_output_results();
        assert!(parse_result.is_ok(), "Expected parser to succeed for input: {}, errors: {:?}", input, parse_result.unwrap_err());
        
        let PathSegment(text, span) = output.unwrap();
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
        // 修复: 使用 `into_output_results()` 一次性获取输出和标准 Result
        let (output, parse_result) = result.into_output_results();
        assert!(parse_result.is_err(), "Expected parser to fail for input: {}", input);
        assert!(output.is_none(), "Expected no output for failed parse on input: {}", input);
    }
}

// --- TDD 测试案例：不带引号的路径段 ---

// 注意：这个测试会暂时失败，因为 `path_part_parser` 还不是 `pub` 的。
// 我们将在 `parser.rs` 中实现它后，这个测试就会通过。
//
// use nas_engine::parser::path_part_parser;
//
// #[test]
// fn test_path_part_parser_success_cases() {
//     let parser = path_part_parser();
//
//     let test_cases = vec![
//         ("角色", "角色"),
//         ("大大 阿秋", "大大 阿秋"),
//         ("items", "items"),
//         ("_private_var", "_private_var"),
//         ("with-dash", "with-dash"),
//     ];
//
//     for (input, expected_text) in test_cases {
//         let result = parser.parse(input);
//         assert!(result.into_result().is_ok(), "Expected parser to succeed for input: {}", input);
//
//         let PathSegment(text, span) = result.into_output().unwrap();
//         assert_eq!(text, expected_text, "Parsed text does not match for input: {}", input);
//         assert_eq!(span.start, 0, "Span start should be 0 for input: {}", input);
//         assert_eq!(span.end, input.len(), "Span end should match input length for: {}", input);
//     }
// }
//
// #[test]
// fn test_path_part_parser_failure_cases() {
//     let parser = path_part_parser();
//
//     let test_cases = vec![
//         ".",                  // 点号是分隔符
//         "=",                  // 等号是操作符
//         " ",                  // 空格是分隔符
//         "",                   // 空输入
//         "\"角色\"",           // 带引号的应该由另一个解析器处理
//     ];
//
//     for input in test_cases {
//         let result = parser.parse(input);
//         assert!(result.into_result().is_err(), "Expected parser to fail for input: {}", input);
//     }
// }
