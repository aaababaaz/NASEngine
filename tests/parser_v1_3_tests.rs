use nas_engine::ast::PathSegment;
use nas_engine::parser::test_parse_path;
use pretty_assertions::assert_eq;

#[test]
fn test_v1_3_dot_indexing_types() {
    let input = "items.0";
    let output = test_parse_path(input).unwrap();
    let segments = output.value.segments;
    match &segments[1].value {
        PathSegment::Index(i) => assert_eq!(*i, 0),
        _ => panic!(
            "Second segment should be Index via dot syntax, got {:?}",
            segments[1].value
        ),
    }
}

#[test]
fn test_v1_3_bracket_indexing_types() {
    let input = "items[10]";
    let output = test_parse_path(input).unwrap();
    let segments = output.value.segments;
    match &segments[1].value {
        PathSegment::Index(i) => assert_eq!(*i, 10),
        _ => panic!(
            "Second segment should be Index via brackets, got {:?}",
            segments[1].value
        ),
    }
}

#[test]
fn test_mixed_chaining() {
    let input = "data.users[0].details.0.id";
    let result = test_parse_path(input).unwrap();
    let segments = result.value.segments;
    assert_eq!(segments.len(), 6);
    match &segments[2].value {
        PathSegment::Index(i) => assert_eq!(*i, 0),
        _ => panic!("Expected Index(0) at [2], got {:?}", segments[2].value),
    }
    match &segments[4].value {
        PathSegment::Index(i) => assert_eq!(*i, 0),
        _ => panic!("Expected Index(0) at [4], got {:?}", segments[4].value),
    }
}
