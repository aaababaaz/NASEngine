use nas_engine::ast::{AssignOp, Statement};
use nas_engine::parser::NasParser;
use pretty_assertions::assert_eq;

#[test]
fn test_parse_assignment() {
    let parser = NasParser::new();
    let result = parser.parse("a.b = 100").unwrap();
    assert_eq!(result.len(), 1);
    match &result[0].value {
        Statement::Assignment { op, .. } => assert_eq!(op, &AssignOp::Assign),
        _ => panic!("Expected assignment"),
    }
}

#[test]
fn test_parse_compound_assignment() {
    let parser = NasParser::new();
    // Test AddAssign
    let result = parser.parse("health += 10").unwrap();
    match &result[0].value {
        Statement::Assignment { op, .. } => assert_eq!(op, &AssignOp::AddAssign),
        _ => panic!("Expected add assignment"),
    }

    // Test SubAssign (Verify parser correctness)
    let result = parser.parse("health -= 10").unwrap();
    match &result[0].value {
        Statement::Assignment { op, .. } => assert_eq!(op, &AssignOp::SubAssign),
        _ => panic!("Expected sub assignment"),
    }
}

#[test]
fn test_parse_block() {
    let parser = NasParser::new();
    let result = parser.parse("player:\n  xp=100").unwrap();
    assert_eq!(result.len(), 1);
    match &result[0].value {
        Statement::Block {
            path, statements, ..
        } => {
            assert_eq!(path.value.segments.len(), 1);
            assert_eq!(statements.len(), 1);
        }
        _ => panic!("Expected block"),
    }
}

#[test]
fn test_comments() {
    let parser = NasParser::new();
    let script = "
// Init
x = 1
# Check
";
    let result = parser.parse(script).unwrap();
    // Comments are now statements
    // // Init -> Comment
    // x = 1 -> Assignment
    // # Check -> Comment
    assert_eq!(result.len(), 3);
}
