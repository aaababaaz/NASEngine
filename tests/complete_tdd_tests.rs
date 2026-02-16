use chumsky::span::SimpleSpan;
use nas_engine::ast::{AssignOp, ConditionExpr, Path, PathSegment, Spanned, Statement, Value};
use nas_engine::engine::{execute, ExecutionInput};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use nas_engine::State;
use pretty_assertions::assert_eq;
use serde_json::json;
use std::borrow::Cow;

// Helper to create dummy spanned
fn s<T>(value: T) -> Spanned<T> {
    Spanned::new(value, SimpleSpan::new(0, 0))
}

// Helper to create Spanned<Path> from string (simple dot-separated identifiers only)
fn p(path_str: &str) -> Spanned<Path<'_>> {
    let segments = path_str
        .split('.')
        .map(|part| s(PathSegment::Ident(Cow::Owned(part.to_string()))))
        .collect();
    s(Path {
        absolute: false,
        segments,
    })
}

// Recursively strip spans for comparison
fn strip_spans_from_condition(cond: &ConditionExpr) -> ConditionExpr<'static> {
    match cond {
        ConditionExpr::Comparison { field, op, value } => ConditionExpr::Comparison {
            field: Cow::Owned(field.to_string()),
            op: op.clone(),
            value: Spanned::new(strip_spans_from_value(&value.value), SimpleSpan::new(0, 0)),
        },
        ConditionExpr::And(l, r) => ConditionExpr::And(
            Box::new(strip_spans_from_condition(l)),
            Box::new(strip_spans_from_condition(r)),
        ),
        ConditionExpr::Or(l, r) => ConditionExpr::Or(
            Box::new(strip_spans_from_condition(l)),
            Box::new(strip_spans_from_condition(r)),
        ),
    }
}

fn strip_spans_from_value(value: &Value) -> Value<'static> {
    match value {
        Value::Null => Value::Null,
        Value::Bool(b) => Value::Bool(*b),
        Value::Number(n) => Value::Number(*n),
        Value::String(s) => Value::String(Cow::Owned(s.to_string())),
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| Spanned::new(strip_spans_from_value(&v.value), SimpleSpan::new(0, 0)))
                .collect(),
        ),
        Value::Object(obj) => Value::Object(
            obj.iter()
                .map(|(k, v)| {
                    (
                        Cow::Owned(k.to_string()),
                        Spanned::new(strip_spans_from_value(&v.value), SimpleSpan::new(0, 0)),
                    )
                })
                .collect(),
        ),
        Value::Table { fields, rows } => Value::Table {
            fields: fields.iter().map(|f| Cow::Owned(f.to_string())).collect(),
            rows: rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|v| {
                            Spanned::new(strip_spans_from_value(&v.value), SimpleSpan::new(0, 0))
                        })
                        .collect()
                })
                .collect(),
        },
    }
}

fn strip_spans_from_path(path: &Path) -> Path<'static> {
    let segments = path
        .segments
        .iter()
        .map(|seg| {
            let value = match &seg.value {
                PathSegment::Ident(s) => PathSegment::Ident(Cow::Owned(s.to_string())),
                PathSegment::Quoted(s) => PathSegment::Quoted(Cow::Owned(s.to_string())),
                PathSegment::Index(i) => PathSegment::Index(*i),
                PathSegment::Bracketed(s) => PathSegment::Bracketed(Cow::Owned(s.to_string())),
                PathSegment::Condition(c) => PathSegment::Condition(strip_spans_from_condition(c)),
            };
            Spanned::new(value, SimpleSpan::new(0, 0))
        })
        .collect();
    Path {
        absolute: path.absolute,
        segments,
    }
}

#[test]
fn test_complete_tdd_basic_assignment() {
    let source = "player.health = 100\nplayer.score = 0\nplayer.score += 50";

    let expected_tokens = vec![
        Token::Ident("player".to_string().into()),
        Token::Dot,
        Token::Ident("health".to_string().into()),
        Token::Assign,
        Token::Num("100".to_string()),
        Token::Newline,
        Token::Ident("player".to_string().into()),
        Token::Dot,
        Token::Ident("score".to_string().into()),
        Token::Assign,
        Token::Num("0".to_string()),
        Token::Newline,
        Token::Ident("player".to_string().into()),
        Token::Dot,
        Token::Ident("score".to_string().into()),
        Token::AddAssign,
        Token::Num("50".to_string()),
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).unwrap();
    assert_eq!(statements.len(), 3);

    // Check first statement: player.health = 100
    match &statements[0].value {
        Statement::Assignment {
            path, op, value, ..
        } => {
            assert_eq!(
                path.value.segments[0].value,
                PathSegment::Ident(Cow::Borrowed("player"))
            );
            assert_eq!(
                path.value.segments[1].value,
                PathSegment::Ident(Cow::Borrowed("health"))
            );
            assert_eq!(op, &AssignOp::Assign);
            match &value.value {
                Value::Number(n) => assert_eq!(*n, 100.0),
                _ => panic!("Expected number"),
            }
        }
        _ => panic!("Expected assignment"),
    }

    let initial_state = State::new();
    let input = ExecutionInput {
        script: source.to_string(),
        initial_state,
    };

    let output = execute(input);
    assert!(output.error.is_none());
    let final_state = output.final_state.unwrap();

    // Use floats for JSON number comparison
    assert_eq!(
        final_state.to_json(),
        json!({
            "player": {
                "health": 100.0,
                "score": 50.0
            }
        })
    );
}

#[test]
fn test_complete_tdd_v12_schema_assignment() {
    let source = "__nas__.schema.user.__attr.constraint = \"required\"\n__nas__.schema.user.__attr.property_type = \"object\"\n__nas__.schema.user.__attr.description = \"User information\"\n\nuser.name = \"Alice\"\nuser.age = 25";

    let expected_tokens = vec![
        Token::Ident("__nas__".to_string().into()),
        Token::Dot,
        Token::Ident("schema".to_string().into()),
        Token::Dot,
        Token::Ident("user".to_string().into()),
        Token::Dot,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("constraint".to_string().into()),
        Token::Assign,
        Token::Str("required".to_string().into()),
        Token::Newline,
        Token::Ident("__nas__".to_string().into()),
        Token::Dot,
        Token::Ident("schema".to_string().into()),
        Token::Dot,
        Token::Ident("user".to_string().into()),
        Token::Dot,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("property_type".to_string().into()),
        Token::Assign,
        Token::Str("object".to_string().into()),
        Token::Newline,
        Token::Ident("__nas__".to_string().into()),
        Token::Dot,
        Token::Ident("schema".to_string().into()),
        Token::Dot,
        Token::Ident("user".to_string().into()),
        Token::Dot,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("description".to_string().into()),
        Token::Assign,
        Token::Str("User information".to_string().into()),
        Token::Newline,
        // Blank line is skipped by lexer, so only one newline here?
        // Actually the previous newline terminated the statement.
        // The blank line adds nothing.
        // So NO extra newline here.
        Token::Ident("user".to_string().into()),
        Token::Dot,
        Token::Ident("name".to_string().into()),
        Token::Assign,
        Token::Str("Alice".to_string().into()),
        Token::Newline,
        Token::Ident("user".to_string().into()),
        Token::Dot,
        Token::Ident("age".to_string().into()),
        Token::Assign,
        Token::Num("25".to_string()),
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).unwrap();
    assert_eq!(statements.len(), 5);

    // Verify parser output using p() helper
    let expected_statements = vec![
        Statement::Assignment {
            path: p("__nas__.schema.user.__attr.constraint"),
            op: AssignOp::Assign,
            value: s(Value::String(Cow::Borrowed("required"))),
            comment: None,
        },
        Statement::Assignment {
            path: p("__nas__.schema.user.__attr.property_type"),
            op: AssignOp::Assign,
            value: s(Value::String(Cow::Borrowed("object"))),
            comment: None,
        },
        Statement::Assignment {
            path: p("__nas__.schema.user.__attr.description"),
            op: AssignOp::Assign,
            value: s(Value::String(Cow::Borrowed("User information"))),
            comment: None,
        },
        Statement::Assignment {
            path: p("user.name"),
            op: AssignOp::Assign,
            value: s(Value::String(Cow::Borrowed("Alice"))),
            comment: None,
        },
        Statement::Assignment {
            path: p("user.age"),
            op: AssignOp::Assign,
            value: s(Value::Number(25.0)),
            comment: None,
        },
    ];

    for (i, stmt) in statements.iter().enumerate() {
        match (&stmt.value, &expected_statements[i]) {
            (
                Statement::Assignment {
                    path: p1,
                    value: v1,
                    ..
                },
                Statement::Assignment {
                    path: p2,
                    value: v2,
                    ..
                },
            ) => {
                assert_eq!(
                    strip_spans_from_path(&p1.value),
                    strip_spans_from_path(&p2.value)
                );
                assert_eq!(
                    strip_spans_from_value(&v1.value),
                    strip_spans_from_value(&v2.value)
                );
            }
            _ => panic!("Statement type mismatch"),
        }
    }

    let initial_state = State::new();
    let input = ExecutionInput {
        script: source.to_string(),
        initial_state,
    };

    let output = execute(input);
    assert!(output.error.is_none());

    let final_state = output.final_state.unwrap();
    let full_json = final_state.to_full_json();

    assert_eq!(
        full_json["__nas__"]["schema"]["user"]["__attr"]["constraint"],
        "required"
    );
    assert_eq!(full_json["user"]["name"], "Alice");
}

#[test]
fn test_in_script_schema_modification_is_active_immediately() {
    let script = r#"__nas__.schema.config.__attr.constraint = "required"
__nas__.schema.config.__attr.property_type = "object"
__nas__.schema.config.value.__attr.constraint = "required"
__nas__.schema.config.value.__attr.property_type = "number"
config.value = 10
__nas__.schema.config.value.__attr.constraint = "required,const"
config.value = 20"#;

    let initial_state = State::new();
    let input = ExecutionInput {
        script: script.to_string(),
        initial_state,
    };

    let output = execute(input);
    let state = output.final_state.expect("final_state should exist");
    let full = state.to_full_json();
    assert_eq!(
        full["__nas__"]["schema"]["config"]["value"]["__attr"]["constraint"], "required,const",
        "schema constraint should update immediately"
    );
    assert!(
        output.error.is_some(),
        "Should fail due to const constraint"
    );
}

#[test]
fn test_incremental_schema_definition_is_merged() {
    let script = r#"data.a = 100
__nas__.schema.data.a.__attr.constraint = "required"
__nas__.schema.data.a.__attr.property_type = "number"
data.b = "hello"
__nas__.schema.data.b.__attr.constraint = "required"
__nas__.schema.data.b.__attr.property_type = "string""#;

    let initial_state = State::new();
    let input = ExecutionInput {
        script: script.to_string(),
        initial_state,
    };

    let output = execute(input);
    assert!(output.error.is_none());
}

#[test]
fn test_complete_tdd_nested_context_block() {
    let source = "game:\n  player:\n    name = \"Bob\"\n    health = 80\n  enemy_count = 3\ngame.difficulty = \"hard\"";

    let expected_tokens = vec![
        Token::Ident("game".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("player".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(4),
        Token::Ident("name".to_string().into()),
        Token::Assign,
        Token::Str("Bob".to_string().into()),
        Token::Newline,
        Token::Ident("health".to_string().into()),
        Token::Assign,
        Token::Num("80".to_string()),
        Token::Newline,
        Token::Dedent(2),
        Token::Ident("enemy_count".to_string().into()),
        Token::Assign,
        Token::Num("3".to_string()),
        Token::Newline,
        Token::Dedent(0),
        Token::Ident("game".to_string().into()),
        Token::Dot,
        Token::Ident("difficulty".to_string().into()),
        Token::Assign,
        Token::Str("hard".to_string().into()),
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let initial_state = State::new();
    let input = ExecutionInput {
        script: source.to_string(),
        initial_state,
    };

    let output = execute(input);
    assert!(output.error.is_none());

    let final_state = output.final_state.unwrap();
    // Use floats
    assert_eq!(
        final_state.to_json(),
        json!({
            "game": {
                "player": {
                    "name": "Bob",
                    "health": 80.0
                },
                "enemy_count": 3.0,
                "difficulty": "hard"
            }
        })
    );
}

#[test]
fn test_complete_tdd_unicode_support() {
    let source = "角色.雪 莱菜.生命值 = 100\n角色.雪 莱菜.等级 = 5";

    let expected_tokens = vec![
        Token::Ident("角色".to_string().into()),
        Token::Dot,
        // Because of whitespace in identifier being split by lexer and rejoined by parser
        Token::Ident("雪".to_string().into()),
        Token::Ident("莱菜".to_string().into()),
        Token::Dot,
        Token::Ident("生命值".to_string().into()),
        Token::Assign,
        Token::Num("100".to_string()),
        Token::Newline,
        Token::Ident("角色".to_string().into()),
        Token::Dot,
        Token::Ident("雪".to_string().into()),
        Token::Ident("莱菜".to_string().into()),
        Token::Dot,
        Token::Ident("等级".to_string().into()),
        Token::Assign,
        Token::Num("5".to_string()),
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let initial_state = State::new();
    let input = ExecutionInput {
        script: source.to_string(),
        initial_state,
    };

    let output = execute(input);
    assert!(output.error.is_none());

    let final_state = output.final_state.unwrap();
    // Use floats
    assert_eq!(
        final_state.to_json(),
        json!({
            "角色": {
                "雪 莱菜": {
                    "生命值": 100.0,
                    "等级": 5.0
                }
            }
        })
    );
}
