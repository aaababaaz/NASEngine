use nas_engine::ast::{ConditionExpr, PathSegment, Statement, Value};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use nas_engine::{execute, ExecutionInput, State};
use pretty_assertions::assert_eq;
use serde_json::json;

#[test]
fn test_strict_nested_table_lexer() {
    let script = "data = @TABLE{id, sub}: [1, @TABLE{a,b}: [10, 20];]";

    let expected = vec![
        Token::Ident("data".to_string().into()),
        Token::Assign,
        Token::AtTable,
        Token::LBrace,
        Token::Ident("id".to_string().into()),
        Token::Comma,
        Token::Ident("sub".to_string().into()),
        Token::RBrace,
        Token::Colon,
        Token::LBracket,
        Token::Num("1".to_string()),
        Token::Comma,
        Token::AtTable,
        Token::LBrace,
        Token::Ident("a".to_string().into()),
        Token::Comma,
        Token::Ident("b".to_string().into()),
        Token::RBrace,
        Token::Colon,
        Token::LBracket,
        Token::Num("10".to_string()),
        Token::Comma,
        Token::Num("20".to_string()),
        Token::RBracket,
        Token::SemiColon,
        Token::RBracket,
        Token::Newline,
        Token::Eof,
    ];

    let tokens: Vec<Token> = lex(script).unwrap().into_iter().map(|(t, _)| t).collect();
    assert_eq!(tokens, expected);
}

#[test]
fn test_strict_nested_table_parser() {
    let script = "data = @TABLE{id, sub}: [1, @TABLE{a,b}: [10, 20];]";
    let stmts = parse(script).expect("Parse failed");

    assert_eq!(stmts.len(), 1);

    match &stmts[0].value {
        Statement::Assignment { value, .. } => match &value.value {
            Value::Table { fields, rows } => {
                assert_eq!(fields[0], "id");
                assert_eq!(fields[1], "sub");
                assert_eq!(rows.len(), 1);
                let row = &rows[0];
                assert_eq!(row.len(), 2);
                match &row[0].value {
                    Value::Number(n) => assert_eq!(*n, 1.0),
                    _ => panic!("Expected number"),
                }
                match &row[1].value {
                    Value::Table {
                        fields: inner_f,
                        rows: inner_r,
                    } => {
                        assert_eq!(inner_f[0], "a");
                        assert_eq!(inner_f[1], "b");
                        assert_eq!(inner_r.len(), 1);
                        let inner_row = &inner_r[0];
                        match &inner_row[0].value {
                            Value::Number(n) => assert_eq!(*n, 10.0),
                            _ => panic!(),
                        }
                        match &inner_row[1].value {
                            Value::Number(n) => assert_eq!(*n, 20.0),
                            _ => panic!(),
                        }
                    }
                    _ => panic!("Expected inner table"),
                }
            }
            _ => panic!("Expected Value::Table"),
        },
        _ => panic!("Expected Assignment"),
    }
}

#[test]
fn test_strict_nested_table_execution() {
    let script = "data = @TABLE{id, sub}: [1, @TABLE{a}: [10]]";
    let input = ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    };
    let output = execute(input);
    assert!(output.error.is_none());

    let state = output.final_state.unwrap();
    let json = state.to_json();
    let data = json.get("data").expect("data missing");
    assert_eq!(data.get("__type").unwrap(), "table");
    let rows = data.get("rows").unwrap().as_array().unwrap();
    let row0 = rows[0].as_array().unwrap();
    assert_eq!(row0[0], json!(1.0));
    let inner = &row0[1];
    assert_eq!(inner.get("__type").unwrap(), "table");
    let inner_rows = inner.get("rows").unwrap().as_array().unwrap();
    assert_eq!(inner_rows[0].as_array().unwrap()[0], json!(10.0));
}

#[test]
fn test_strict_unicode_table_lexer() {
    let script = "用户 = @TABLE{ID, 姓名}: [1, 张三]";
    let expected = vec![
        Token::Ident("用户".to_string().into()),
        Token::Assign,
        Token::AtTable,
        Token::LBrace,
        Token::Ident("ID".to_string().into()),
        Token::Comma,
        Token::Ident("姓名".to_string().into()),
        Token::RBrace,
        Token::Colon,
        Token::LBracket,
        Token::Num("1".to_string()),
        Token::Comma,
        Token::Ident("张三".to_string().into()),
        Token::RBracket,
        Token::Newline,
        Token::Eof,
    ];
    let tokens: Vec<Token> = lex(script).unwrap().into_iter().map(|(t, _)| t).collect();
    assert_eq!(tokens, expected);
}

#[test]
fn test_strict_unicode_table_execution() {
    let script = "用户 = @TABLE{ID, 姓名}: [1, 张三]";
    let input = ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    };
    let output = execute(input);
    assert!(output.error.is_none());
    let json = output.final_state.unwrap().to_json();
    let table = json.get("用户").unwrap();
    let rows = table.get("rows").unwrap().as_array().unwrap();
    let row0 = rows[0].as_array().unwrap();
    assert_eq!(row0[1], json!("张三"));
}

#[test]
fn test_strict_condition_precedence_parser() {
    let script = "path[a=1 AND b=2 OR c=3] = null";
    let stmts = parse(script).expect("Parse failed");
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
fn test_strict_indentation_at_start() {
    let script = "
    user.alice.hp = 20
    user.alice.hp += 20
";
    let stmts = parse(script).expect("Parse failed");
    assert_eq!(stmts.len(), 2);
}

#[test]
fn test_strict_indentation_lexer() {
    let script = "
    x = 1
    y = 2
    ";
    let expected = vec![
        Token::Indent(4),
        Token::Ident("x".to_string().into()),
        Token::Assign,
        Token::Num("1".to_string()),
        Token::Newline,
        Token::Ident("y".to_string().into()),
        Token::Assign,
        Token::Num("2".to_string()),
        Token::Newline,
        Token::Dedent(0),
        Token::Eof,
    ];
    let tokens: Vec<Token> = lex(script).unwrap().into_iter().map(|(t, _)| t).collect();
    assert_eq!(tokens, expected);
}
