use nas_engine::ast::PathSegment;
use nas_engine::parser::{test_parse_path, test_parse_segment};
use pretty_assertions::assert_eq;

// 辅助函数：提取 Segment 的文本内容
fn get_segment_text(segment: &PathSegment) -> String {
    match segment {
        PathSegment::Ident(s) => s.to_string(),
        PathSegment::Quoted(s) => s.to_string(),
        PathSegment::Bracketed(s) => s.to_string(),
        PathSegment::Index(i) => i.to_string(),
        PathSegment::Condition(c) => format!("{:?}", c),
    }
}

#[test]
fn test_path_segment_parsing() {
    let cases = vec![
        ("角色", "角色"),
        ("\"角色\"", "角色"),
        ("'123'", "123"),
        ("123", "123"),             // Index
        ("阿棒 大大", "阿棒 大大"), // Space ident
        ("理想1+1", "理想1+1"),     // Mixed ident
    ];

    for (input, expected) in cases {
        let res = test_parse_segment(input);
        assert!(res.is_ok(), "Failed to parse: {}", input);
        assert_eq!(get_segment_text(&res.unwrap().value), expected);
    }
}

#[test]
fn test_full_path() {
    let input = "角色.乌鸦.装备.武器";
    let res = test_parse_path(input).unwrap();
    let segments: Vec<String> = res
        .value
        .segments
        .iter()
        .map(|s| get_segment_text(&s.value))
        .collect();
    assert_eq!(segments, vec!["角色", "乌鸦", "装备", "武器"]);
}

#[test]
fn test_indices() {
    let input = "items[0].val";
    let res = test_parse_path(input).unwrap();
    let segments: Vec<String> = res
        .value
        .segments
        .iter()
        .map(|s| get_segment_text(&s.value))
        .collect();
    assert_eq!(segments, vec!["items", "0", "val"]);
}

#[test]
fn test_dot_index() {
    let input = "items.0.val";
    let res = test_parse_path(input).unwrap();
    let segments: Vec<String> = res
        .value
        .segments
        .iter()
        .map(|s| get_segment_text(&s.value))
        .collect();
    assert_eq!(segments, vec!["items", "0", "val"]);
}
