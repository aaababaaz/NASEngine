use nas_engine::ast::{ComparisonOp, ConditionExpr, PathSegment, Statement, Value};
use nas_engine::engine::{execute, ExecutionInput, State};
use nas_engine::error::Context;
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
fn test_lexer_condition_symbol_ops() {
    let script = r#"users[age > 18 && status = "active" || vip = true] = null"#;

    let expected_tokens = vec![
        Token::Ident("users".to_string().into()),
        Token::LBracket,
        Token::Ident("age".to_string().into()),
        Token::Gt,
        Token::Num("18".to_string()),
        Token::Ident("&&".to_string().into()),
        Token::Ident("status".to_string().into()),
        Token::Assign,
        Token::Str("active".to_string().into()),
        Token::Ident("||".to_string().into()),
        Token::Ident("vip".to_string().into()),
        Token::Assign,
        Token::Bool(true),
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
fn test_parser_condition_symbol_ops_precedence() {
    let script = "path[a=1 && b=2 || c=3] = null";
    let stmts = parse(script).expect("Parsing failed");
    match &stmts[0].value {
        Statement::Assignment { path, .. } => {
            let seg = &path.value.segments[1].value;
            if let PathSegment::Condition(expr) = seg {
                match expr {
                    ConditionExpr::Or(left_box, right_box) => {
                        match &**right_box {
                            ConditionExpr::Comparison { field, .. } => assert_eq!(field, "c"),
                            _ => panic!(),
                        }
                        match &**left_box {
                            ConditionExpr::And(l, r) => {
                                match &**l {
                                    ConditionExpr::Comparison { field, .. } => {
                                        assert_eq!(field, "a")
                                    }
                                    _ => panic!(),
                                }
                                match &**r {
                                    ConditionExpr::Comparison { field, .. } => {
                                        assert_eq!(field, "b")
                                    }
                                    _ => panic!(),
                                }
                            }
                            _ => panic!(),
                        }
                    }
                    _ => panic!(),
                }
            } else {
                panic!()
            }
        }
        _ => panic!(),
    }
}

#[test]
fn test_parser_condition_parentheses_precedence() {
    let script = "path[(a=1 OR b=2) AND c=3] = null";
    let stmts = parse(script).expect("Parsing failed");
    match &stmts[0].value {
        Statement::Assignment { path, .. } => {
            let seg = &path.value.segments[1].value;
            if let PathSegment::Condition(expr) = seg {
                match expr {
                    ConditionExpr::And(left_box, right_box) => {
                        match &**right_box {
                            ConditionExpr::Comparison { field, .. } => assert_eq!(field, "c"),
                            _ => panic!(),
                        }
                        match &**left_box {
                            ConditionExpr::Or(l, r) => {
                                match &**l {
                                    ConditionExpr::Comparison { field, .. } => {
                                        assert_eq!(field, "a")
                                    }
                                    _ => panic!(),
                                }
                                match &**r {
                                    ConditionExpr::Comparison { field, .. } => {
                                        assert_eq!(field, "b")
                                    }
                                    _ => panic!(),
                                }
                            }
                            _ => panic!(),
                        }
                    }
                    _ => panic!(),
                }
            } else {
                panic!()
            }
        }
        _ => panic!(),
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
    let rows = json.get("users").unwrap().as_array().unwrap();

    assert_eq!(rows[0]["name"], json!("Adult"));
    assert_eq!(rows[1]["name"], json!("Bob"));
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
    let rows = json.get("users").unwrap().as_array().unwrap();

    // Row 1: 20, active -> match -> id=999
    assert_eq!(rows[0]["id"], json!(999.0));
    // Row 2: 25, inactive -> no match
    assert_eq!(rows[1]["id"], json!(2.0));
    // Row 3: 15, active -> no match
    assert_eq!(rows[2]["id"], json!(3.0));
}

#[test]
fn test_execution_condition_symbol_ops_precedence() {
    let setup_script = "t = @TABLE{a, b, c}: [1, 2, 0; 1, 0, 3; 0, 2, 0]";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    assert!(setup_out.error.is_none());

    let script = "t[a=1 && b=2 || c=3].flag = true";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: setup_out.final_state.unwrap(),
    });
    assert!(out.error.is_none());

    let json = out.final_state.unwrap().to_json();
    let rows = json.get("t").unwrap().as_array().unwrap();

    let row0 = rows[0].as_object().unwrap();
    let row1 = rows[1].as_object().unwrap();
    let row2 = rows[2].as_object().unwrap();

    assert_eq!(row0.get("flag"), Some(&json!(true)));
    assert_eq!(row1.get("flag"), Some(&json!(true)));
    assert_eq!(row2.get("flag"), None);
}

#[test]
fn test_execution_condition_parentheses_precedence() {
    let setup_script = "t = @TABLE{a, b, c}: [1, 0, 3; 0, 2, 3; 1, 2, 0]";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    assert!(setup_out.error.is_none());

    let script = "t[(a=1 OR b=2) AND c=3].hit = true";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: setup_out.final_state.unwrap(),
    });
    assert!(out.error.is_none());

    let json = out.final_state.unwrap().to_json();
    let rows = json.get("t").unwrap().as_array().unwrap();

    let row0 = rows[0].as_object().unwrap();
    let row1 = rows[1].as_object().unwrap();
    let row2 = rows[2].as_object().unwrap();

    assert_eq!(row0.get("hit"), Some(&json!(true)));
    assert_eq!(row1.get("hit"), Some(&json!(true)));
    assert_eq!(row2.get("hit"), None);
}

#[test]
fn test_execution_condition_unicode_field() {
    let setup_script = "t = @TABLE{状态🔥, id}: [active, 1; inactive, 2]";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    assert!(setup_out.error.is_none());

    let script = "t[状态🔥 = \"active\"].flag = true";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: setup_out.final_state.unwrap(),
    });
    assert!(out.error.is_none());

    let json = out.final_state.unwrap().to_json();
    let rows = json.get("t").unwrap().as_array().unwrap();
    assert_eq!(rows[0].as_object().unwrap().get("flag"), Some(&json!(true)));
    assert_eq!(rows[1].as_object().unwrap().get("flag"), None);
}

#[test]
fn test_execution_condition_dotted_field_path() {
    let setup_script =
        r#"mem = @TABLE{key, meta}: ["a", {"confidence": 0.9}; "b", {"confidence": 0.2}]"#;
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    assert!(setup_out.error.is_none());

    let script = "mem[meta.confidence > 0.5].ok = true";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: setup_out.final_state.unwrap(),
    });
    assert!(out.error.is_none());

    let json = out.final_state.unwrap().to_json();
    let rows = json.get("mem").unwrap().as_array().unwrap();
    assert_eq!(rows[0].as_object().unwrap().get("ok"), Some(&json!(true)));
    assert_eq!(rows[1].as_object().unwrap().get("ok"), None);
}

#[test]
fn test_execution_unknown_condition_field_errors() {
    let setup_script = "t = @TABLE{a}: [1; 2]";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    assert!(setup_out.error.is_none());

    let script = "t[b=1].x = 1";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: setup_out.final_state.unwrap(),
    });
    let err = out.error.expect("Expected error");
    assert!(matches!(
        err.violations[0].context,
        Context::Execution(ref s) if s == "Unknown Condition Field"
    ));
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
    let rows = json.get("users").unwrap().as_array().unwrap();

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["id"], json!(1.0));
    assert_eq!(rows[1]["id"], json!(3.0));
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
    let rows = json.get("items").unwrap().as_array().unwrap();

    assert_eq!(rows[0]["qty"], json!(10.0));
    assert_eq!(rows[1]["qty"], json!(10.0));
}
