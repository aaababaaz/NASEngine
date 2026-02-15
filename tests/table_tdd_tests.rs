use nas_engine::ast::{PathSegment, Statement, Value};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

#[test]
fn test_table_definition_lexer() {
    let script = "npcs = @TABLE{id,name,hp}: [1,Guard,100; 2,Bandit,80]";

    // Stage 1: Lexer Prediction
    let expected_tokens = vec![
        Token::Ident("npcs".to_string().into()),
        Token::Assign,
        Token::AtTable,
        Token::LBrace,
        Token::Ident("id".to_string().into()),
        Token::Comma,
        Token::Ident("name".to_string().into()),
        Token::Comma,
        Token::Ident("hp".to_string().into()),
        Token::RBrace,
        Token::Colon,
        Token::LBracket,
        Token::Num("1".to_string()),
        Token::Comma,
        Token::Ident("Guard".to_string().into()),
        Token::Comma,
        Token::Num("100".to_string()),
        Token::SemiColon,
        Token::Num("2".to_string()),
        Token::Comma,
        Token::Ident("Bandit".to_string().into()),
        Token::Comma,
        Token::Num("80".to_string()),
        Token::RBracket,
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(script).unwrap();
    let actual_tokens: Vec<Token> = tokens.into_iter().map(|(t, _)| t).collect();

    assert_eq!(actual_tokens, expected_tokens);
}

#[test]
fn test_table_definition_parser() {
    let script = "npcs = @TABLE{id,name,hp}: [1,Guard,100; 2,Bandit,80]";

    let statements = parse(script).expect("Should parse table definition");

    assert_eq!(statements.len(), 1);

    match &statements[0].value {
        Statement::Assignment { path, value, .. } => {
            // Check Path
            if let PathSegment::Ident(name) = &path.value.segments[0].value {
                assert_eq!(name, "npcs");
            } else {
                panic!("Expected Ident for path");
            }

            match &value.value {
                Value::Table { fields, rows } => {
                    assert_eq!(
                        fields,
                        &vec![
                            Cow::Borrowed("id"),
                            Cow::Borrowed("name"),
                            Cow::Borrowed("hp")
                        ]
                    );

                    assert_eq!(rows.len(), 2);

                    // Row 1
                    let row1 = &rows[0];
                    assert_eq!(row1.len(), 3);
                    match &row1[0].value {
                        Value::Number(n) => assert_eq!(*n, 1.0),
                        _ => panic!("Wrong type"),
                    }
                    match &row1[1].value {
                        Value::String(s) => assert_eq!(s, "Guard"),
                        _ => panic!("Wrong type"),
                    }
                    match &row1[2].value {
                        Value::Number(n) => assert_eq!(*n, 100.0),
                        _ => panic!("Wrong type"),
                    }

                    // Row 2
                    let row2 = &rows[1];
                    assert_eq!(row2.len(), 3);
                    match &row2[0].value {
                        Value::Number(n) => assert_eq!(*n, 2.0),
                        _ => panic!("Wrong type"),
                    }
                    match &row2[1].value {
                        Value::String(s) => assert_eq!(s, "Bandit"),
                        _ => panic!("Wrong type"),
                    }
                    match &row2[2].value {
                        Value::Number(n) => assert_eq!(*n, 80.0),
                        _ => panic!("Wrong type"),
                    }
                }
                _ => panic!("Expected Value::Table"),
            }
        }
        _ => panic!("Expected Assignment"),
    }
}

#[test]
fn test_table_with_quoted_fields_and_values() {
    let script = "data = @TABLE{id,\"name with space\"}: [1,\"Item One\"]";

    let statements = parse(script).expect("Should parse table with quotes");

    match &statements[0].value {
        Statement::Assignment { value, .. } => match &value.value {
            Value::Table { fields, rows } => {
                assert_eq!(fields[1], "name with space");
                match &rows[0][1].value {
                    Value::String(s) => assert_eq!(s, "Item One"),
                    _ => panic!("Wrong type"),
                }
            }
            _ => panic!("Expected Value::Table"),
        },
        _ => panic!("Expected Assignment"),
    }
}

#[test]
fn test_table_execution_update() {
    // Corrected indentation to avoid syntax error
    let script = "npcs = @TABLE{id,name,hp}: [1,Guard,100; 2,Bandit,80]";
    let input = nas_engine::ExecutionInput {
        script: script.to_string(),
        initial_state: nas_engine::State::new(),
    };
    let output = nas_engine::execute(input);
    assert!(
        output.error.is_none(),
        "Execution failed: {:?}",
        output.error
    );

    let state = output.final_state.unwrap();
    let json = state.to_json();
    let rows = json.get("npcs").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"].as_f64(), Some(1.0));
    assert_eq!(rows[0]["name"].as_str(), Some("Guard"));
    assert_eq!(rows[0]["hp"].as_f64(), Some(100.0));
}
