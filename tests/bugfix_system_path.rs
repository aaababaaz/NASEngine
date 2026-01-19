use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use nas_engine::ast::{Statement, PathSegment};
use pretty_assertions::assert_eq;

#[test]
fn test_lexing_system_path() {
    // Verify __nas__ is lexed as a single Identifier, not split into _, _, nas
    let script = "__nas__";
    let tokens = lex(script).unwrap();
    // tokens[0] is (Token, Span)
    match &tokens[0].0 {
        Token::Ident(s) => assert_eq!(s, "__nas__", "Lexer split __nas__ incorrectly"),
        _ => panic!("Expected Ident(__nas__), got {:?}", tokens[0].0),
    }
}

#[test]
fn test_parsing_schema_block_start() {
    // Verify the specific failing line from the user report
    let script = "__nas__.schema.dungeon.monsters.__attr:\n  type = \"table\"";
    let stmts = parse(script).expect("Failed to parse schema block header");

    match &stmts[0].value {
        Statement::Block { path, .. } => {
            let segments = &path.value.segments;
            // __nas__ . schema . dungeon . monsters . __attr
            assert_eq!(segments.len(), 5);
            match &segments[0].value {
                PathSegment::Ident(s) => assert_eq!(s, "__nas__"),
                _ => panic!("First segment should be Ident"),
            }
            match &segments[4].value {
                PathSegment::Ident(s) => assert_eq!(s, "__attr"),
                _ => panic!("Last segment should be Ident"),
            }
        },
        _ => panic!("Expected Block statement"),
    }
}

#[test]
fn test_parsing_underscore_var() {
    // Verify standard underscore variables
    let script = "_var = 1\n__double = 2";
    let stmts = parse(script).expect("Failed to parse underscore variables");
    assert_eq!(stmts.len(), 2);
}
        