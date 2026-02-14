use nas_engine::ast::{ComparisonOp, ConditionExpr, PathSegment, Statement, Value};
use nas_engine::engine::{execute, ExecutionInput, State};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn test_lexer_conditional_path() {
    let script = "users[age > 18] = null";

    let expected_tokens = vec![
        Token::Ident("users".to_string().into()),
        Token::LBracket,
        Token::Ident("age".to_string().into()),
        Token::Gt,
        Token::Num("18".to_string()),
        Token::RBracket,
        Token::Assign,
        Token::Null,
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(script).unwrap();
    let actual_tokens: Vec<Token> = tokens.into_iter().map(|(t, _)| t).collect();

    assert_eq!(actual_tokens, expected_tokens);
}

#[test]
fn test_parser_conditional_path() {
    let script = "users[age > 18] = null";
    let statements = parse(script).expect("Parsing failed");

    assert_eq!(statements.len(), 1);

    match &statements[0].value {
        Statement::Assignment { path, value, .. } => {
            let segments = &path.value.segments;
            assert_eq!(segments.len(), 2);

            if let PathSegment::Ident(name) = &segments[0].value {
                assert_eq!(name, "users");
            } else {
                panic!("Expected Ident users");
            }

            if let PathSegment::Condition(cond) = &segments[1].value {
                match cond {
                    ConditionExpr::Comparison { field, op, value } => {
                        assert_eq!(field, "age");
                        assert_eq!(op, &ComparisonOp::Gt);
                        if let Value::Number(n) = value.value {
                            assert_eq!(n, 18.0);
                        } else {
                            panic!("Expected Number 18");
                        }
                    }
                    _ => panic!("Expected Comparison"),
                }
            } else {
                panic!("Expected Condition segment");
            }

            assert!(matches!(value.value, Value::Null));
        }
        _ => panic!("Expected Assignment"),
    }
}

#[test]
fn test_parser_complex_condition() {
    let script = "users[age > 18 AND status = \"active\"] = null";
    let statements = parse(script).expect("Parsing complex condition failed");

    assert_eq!(statements.len(), 1);

    match &statements[0].value {
        Statement::Assignment { path, .. } => {
            let segments = &path.value.segments;
            if let PathSegment::Condition(cond) = &segments[1].value {
                match cond {
                    ConditionExpr::And(left, right) => {
                        // Left: age > 18
                        match &**left {
                            ConditionExpr::Comparison { field, op, .. } => {
                                assert_eq!(field, "age");
                                assert_eq!(op, &ComparisonOp::Gt);
                            }
                            _ => panic!("Left should be comparison"),
                        }
                        // Right: status = "active"
                        match &**right {
                            ConditionExpr::Comparison { field, op, .. } => {
                                assert_eq!(field, "status");
                                assert_eq!(op, &ComparisonOp::Eq);
                            }
                            _ => panic!("Right should be comparison"),
                        }
                    }
                    _ => panic!("Expected And expression"),
                }
            }
        }
        _ => panic!("Expected Assignment"),
    }
}

#[test]
fn test_execution_table_update_condition() {
    let setup_script = "users = @TABLE{id, name, age}: [1, Alice, 20; 2, Bob, 15]";
    let initial_state = State::new();
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state,
    });
    assert!(setup_out.error.is_none());
    let state = setup_out.final_state.unwrap();

    let script = "users[age > 18].name = \"Adult\"";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    assert!(out.error.is_none());

    let final_state = out.final_state.unwrap();
    let json = final_state.to_json();
    let rows = json
        .get("users")
        .unwrap()
        .get("rows")
        .unwrap()
        .as_array()
        .unwrap();

    assert_eq!(rows[0].as_array().unwrap()[1], json!("Adult"));
    assert_eq!(rows[1].as_array().unwrap()[1], json!("Bob"));
}

#[test]
fn test_execution_complex_condition() {
    let setup_script =
        "users = @TABLE{id, age, status}: [1, 20, active; 2, 25, inactive; 3, 15, active]";
    let initial_state = State::new();
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state,
    });
    let state = setup_out.final_state.unwrap();

    // age > 18 AND status = "active"
    let script = "users[age > 18 AND status = \"active\"].id = 999";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    assert!(out.error.is_none());

    let final_state = out.final_state.unwrap();
    let json = final_state.to_json();
    let rows = json
        .get("users")
        .unwrap()
        .get("rows")
        .unwrap()
        .as_array()
        .unwrap();

    // Row 1: 20, active -> match -> id=999
    assert_eq!(rows[0].as_array().unwrap()[0], json!(999.0));
    // Row 2: 25, inactive -> no match
    assert_eq!(rows[1].as_array().unwrap()[0], json!(2.0));
    // Row 3: 15, active -> no match
    assert_eq!(rows[2].as_array().unwrap()[0], json!(3.0));
}

#[test]
fn test_execution_table_delete_condition() {
    let setup_script = "users = @TABLE{id, age}: [1, 20; 2, 15; 3, 25]";
    let initial_state = State::new();
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state,
    });
    let state = setup_out.final_state.unwrap();

    let script = "users[age < 18] = null";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    assert!(out.error.is_none());

    let final_state = out.final_state.unwrap();
    let json = final_state.to_json();
    let rows = json
        .get("users")
        .unwrap()
        .get("rows")
        .unwrap()
        .as_array()
        .unwrap();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].as_array().unwrap()[0], json!(1.0));
    assert_eq!(rows[1].as_array().unwrap()[0], json!(3.0));
}

#[test]
fn test_execution_table_increment_condition() {
    let setup_script = "items = @TABLE{id, qty}: [1, 10; 2, 5]";
    let initial_state = State::new();
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state,
    });
    let state = setup_out.final_state.unwrap();

    let script = "items[qty < 10].qty += 5";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    assert!(out.error.is_none());

    let final_state = out.final_state.unwrap();
    let json = final_state.to_json();
    let rows = json
        .get("items")
        .unwrap()
        .get("rows")
        .unwrap()
        .as_array()
        .unwrap();

    assert_eq!(rows[0].as_array().unwrap()[1], json!(10.0));
    assert_eq!(rows[1].as_array().unwrap()[1], json!(10.0));
}
