use nas_engine::ast::{PathSegment, Statement, Value};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

#[test]
fn test_nested_context_block_with_relative_paths() {
    let script = r#"
character.player:
    name = "乌鸦"
    inventory:
        .gold = 50
        items = "sword"
    "#;

    let expected_tokens = vec![
        // No leading newline
        Token::Ident("character".to_string().into()),
        Token::Dot,
        Token::Ident("player".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(4),
        Token::Ident("name".to_string().into()),
        Token::Assign,
        Token::Str("乌鸦".to_string().into()),
        Token::Newline,
        Token::Ident("inventory".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(8),
        Token::Dot,
        Token::Ident("gold".to_string().into()),
        Token::Assign,
        Token::Num("50".to_string()),
        Token::Newline,
        Token::Ident("items".to_string().into()),
        Token::Assign,
        Token::Str("sword".to_string().into()),
        Token::Newline,
        Token::Dedent(4),
        Token::Dedent(0),
        Token::Eof,
    ];

    let tokens = lex(script)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();

    assert_eq!(tokens, expected_tokens);

    let statements = parse(script).expect("Should parse");

    // Verify structure
    assert_eq!(statements.len(), 1);
    match &statements[0].value {
        Statement::Block {
            path,
            statements: body,
            ..
        } => {
            assert_eq!(path.value.segments.len(), 2);
            assert_eq!(
                path.value.segments[0].value,
                PathSegment::Ident(Cow::Borrowed("character"))
            );
            assert_eq!(
                path.value.segments[1].value,
                PathSegment::Ident(Cow::Borrowed("player"))
            );

            assert_eq!(body.len(), 2);
            // 1. name = "乌鸦"
            match &body[0].value {
                Statement::Assignment { path, value, .. } => {
                    assert_eq!(
                        path.value.segments[0].value,
                        PathSegment::Ident(Cow::Borrowed("name"))
                    );
                    match &value.value {
                        Value::String(s) => assert_eq!(s, "乌鸦"),
                        _ => panic!("Expected string value"),
                    }
                }
                _ => panic!("Expected assignment"),
            }

            // 2. inventory block
            match &body[1].value {
                Statement::Block {
                    path,
                    statements: inner_body,
                    ..
                } => {
                    assert_eq!(
                        path.value.segments[0].value,
                        PathSegment::Ident(Cow::Borrowed("inventory"))
                    );
                    assert_eq!(inner_body.len(), 2);
                }
                _ => panic!("Expected nested block"),
            }
        }
        _ => panic!("Expected Block"),
    }
}
