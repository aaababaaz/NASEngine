//! 针对 `parser.rs` 中路径解析功能的集成测试。
//! Updated for AST lifetime changes (Cow) and v1.3 strict Ident.

use nas_engine::ast::{Path, PathSegment};
use nas_engine::parser::{quoted_path_parser, single_quoted_path_parser, path_parser, path_part_parser};
use chumsky::Parser;
use pretty_assertions::assert_eq;

// 辅助函数：提取 Segment 的文本内容
fn get_segment_text(segment: &PathSegment) -> String {
    match segment {
        PathSegment::Ident(s) => s.to_string(),
        PathSegment::Quoted(s) => s.to_string(),
        PathSegment::Bracketed(s) => s.to_string(),
        PathSegment::Index(i) => i.to_string(),
    }
}

// 辅助函数：将路径转换为字符串列表
fn path_to_strings(path: &Path) -> Vec<String> {
    path.segments.iter().map(|seg| get_segment_text(&seg.value)).collect()
}

#[test]
fn test_quoted_path_parser_success_cases() {
    let parser = quoted_path_parser();

    let test_cases = vec![
        ("\"角色\"", "角色"),
        ("\"大大 阿秋\"", "大大 阿秋"),
        ("\"123\"", "123"),
        ("\"\"", ""),
    ];

    for (input, expected_text) in test_cases {
        let result = parser.parse(input);
        let output = result.into_output();
        assert!(output.is_some(), "Expected parser to succeed for input: {}", input);
        match output.unwrap().value {
            PathSegment::Quoted(ref text) => assert_eq!(text, expected_text),
            _ => panic!("Expected Quoted segment"),
        }
    }
}

#[test]
fn test_quoted_path_parser_failure_cases() {
    let parser = quoted_path_parser();
    let test_cases = vec!["角色", "\"未闭合", "\"\"\""];
    for input in test_cases {
        assert!(parser.parse(input).into_output().is_none(), "Fail: {}", input);
    }
}

#[test]
fn test_single_quoted_path_parser_success_cases() {
    let parser = single_quoted_path_parser();
    let test_cases = vec![("'角色'", "角色"), ("'123'", "123"), ("''", "")];
    for (input, expected_text) in test_cases {
        let output = parser.parse(input).into_output();
        assert!(output.is_some());
        match output.unwrap().value {
            PathSegment::Quoted(ref text) => assert_eq!(text, expected_text),
            _ => panic!(),
        }
    }
}

#[test]
fn test_single_quoted_path_parser_failure_cases() {
    let parser = single_quoted_path_parser();
    for input in vec!["角色", "'未闭合"] {
        assert!(parser.parse(input).into_output().is_none());
    }
}

#[test]
fn test_path_parser_success_cases() {
    let parser = path_parser();
    let test_cases = vec![
        ("角色", vec!["角色"]),
        ("角色.乌鸦", vec!["角色", "乌鸦"]),
        ("items[0]", vec!["items", "0"]),
        ("items.0", vec!["items", "0"]),
        (".角色", vec!["角色"]),
    ];

    for (input, expected_segments) in test_cases {
        let output = parser.parse(input).into_output();
        assert!(output.is_some(), "Fail: {}", input);
        assert_eq!(path_to_strings(&output.unwrap().value), expected_segments);
    }
}

#[test]
fn test_path_parser_failure_cases() {
    let parser = path_parser();
    for input in vec!["", "."] {
        assert!(parser.parse(input).into_output().is_none());
    }
}

#[test]
fn test_path_part_parser_success_cases() {
    let parser = path_part_parser();
    let test_cases = vec![("角色", "角色"), ("items", "items"), ("0", "0")];
    for (input, expected) in test_cases {
        let output = parser.parse(input).into_output().unwrap();
        assert_eq!(get_segment_text(&output.value), expected);
    }
}

#[test]
fn test_path_part_parser_failure_cases() {
    let parser = path_part_parser();
    let test_cases = vec![".", "", "with-dash", "大大 阿秋"];
    for input in test_cases {
        assert!(parser.parse(input).into_output().is_none(), "Should fail: {}", input);
    }
}

#[test]
fn test_v1_3_dot_indexing_types() {
    let parser = path_parser();
    let output = parser.parse("items.0").into_output().unwrap();
    match &output.value.segments[1].value {
        PathSegment::Index(i) => assert_eq!(*i, 0),
        _ => panic!(),
    }
}

#[test]
fn test_v1_3_bracket_indexing_types() {
    let parser = path_parser();
    let output = parser.parse("items[10]").into_output().unwrap();
    match &output.value.segments[1].value {
        PathSegment::Index(i) => assert_eq!(*i, 10),
        _ => panic!(),
    }
}

#[test]
fn test_mixed_chaining() {
    let parser = path_parser();
    let result = parser.parse("data.users[0].details.0.id").into_output().unwrap();
    let segments = result.value.segments;
    assert_eq!(segments.len(), 6);
    assert!(matches!(segments[2].value, PathSegment::Index(0)));
    assert!(matches!(segments[4].value, PathSegment::Index(0)));
}
        