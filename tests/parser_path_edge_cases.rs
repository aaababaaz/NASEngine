use nas_engine::ast::{PathSegment, Statement};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::{parse, test_parse_path};
use nas_engine::{execute, ExecutionInput, State};
use pretty_assertions::assert_eq;
use serde_json::json;
use std::borrow::Cow;

#[test]
fn test_strict_lexer_tokens_hash_ident() {
    let src = "神圣#光辉";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Ident(Cow::Borrowed("神圣#光辉")),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_strict_lexer_tokens_space_ident() {
    let src = "阿棒 大大";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Ident(Cow::Borrowed("阿棒")),
            Token::Ident(Cow::Borrowed("大大")),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_strict_lexer_tokens_plus_expr() {
    let src = "1+1";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Num("1".to_string()),
            Token::Plus,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_path_parser_ident_with_space() {
    let res = test_parse_path("NPC角色.阿棒 大大.生命值").unwrap();
    let segments = res.value.segments;
    assert_eq!(segments.len(), 3);
    match &segments[1].value {
        PathSegment::Ident(s) => assert_eq!(s, "阿棒 大大"),
        _ => panic!("Expected Ident"),
    }
}

#[test]
fn test_exact_spacing_in_ident() {
    let input = "角色.a s feg  gw hh e h                   e         e jj sh hdh                 d jjjt rt g.生命值";
    let expected =
        "a s feg  gw hh e h                   e         e jj sh hdh                 d jjjt rt g";
    let res = test_parse_path(input).unwrap();
    match &res.value.segments[1].value {
        PathSegment::Ident(s) => assert_eq!(s, expected),
        _ => panic!("Expected Ident"),
    }
}

#[test]
fn test_e2e_exact_spacing_in_ident() {
    // Exact End-to-End Key Verification
    let input_script = "角色.a s feg  gw hh e h                   e         e jj sh hdh                 d jjjt rt g.生命值 = 200";
    let expected_key =
        "a s feg  gw hh e h                   e         e jj sh hdh                 d jjjt rt g";

    let input = ExecutionInput {
        script: input_script.to_string(),
        initial_state: State::new(),
    };

    let output = execute(input);
    assert!(
        output.error.is_none(),
        "Execution failed: {:?}",
        output.error
    );

    let final_state = output.final_state.unwrap();
    let json_val = final_state.to_json();

    // Verify correct nesting and key existence with exact spaces
    let role = json_val.get("角色").expect("Root key '角色' missing");
    let deep_obj = role
        .get(expected_key)
        .expect("Long key with exact spacing missing");
    let hp = deep_obj.get("生命值").expect("Key '生命值' missing");

    assert_eq!(hp, &json!(200.0));
}

#[test]
fn test_path_parser_ident_with_hash() {
    let res = test_parse_path("NPC角色.神圣#光辉.生命值").unwrap();
    let segments = res.value.segments;
    assert_eq!(segments.len(), 3);
    match &segments[1].value {
        PathSegment::Ident(s) => assert_eq!(s, "神圣#光辉"),
        _ => panic!("Expected Ident"),
    }
}

#[test]
fn test_e2e_hash_ident() {
    let input_script = "NPC角色.神圣#光辉.生命值 = 300";
    let input = ExecutionInput {
        script: input_script.to_string(),
        initial_state: State::new(),
    };
    let output = execute(input);
    assert!(output.error.is_none());
    let json_val = output.final_state.unwrap().to_json();
    assert_eq!(
        json_val
            .get("NPC角色")
            .unwrap()
            .get("神圣#光辉")
            .unwrap()
            .get("生命值")
            .unwrap(),
        &json!(300.0)
    );
}

#[test]
fn test_path_parser_ident_with_double_slash() {
    let res = test_parse_path("NPC角色.神圣//光辉.生命值").unwrap();
    let segments = res.value.segments;
    assert_eq!(segments.len(), 3);
    match &segments[1].value {
        PathSegment::Ident(s) => assert_eq!(s, "神圣//光辉"),
        _ => panic!("Expected Ident"),
    }
}

#[test]
fn test_path_parser_ident_with_plus_expression() {
    let res = test_parse_path("NPC角色.理想1+1.生命值").unwrap();
    let segments = res.value.segments;
    assert_eq!(segments.len(), 3);
    match &segments[1].value {
        PathSegment::Ident(s) => assert_eq!(s, "理想1+1"),
        _ => panic!("Expected Ident"),
    }
}

#[test]
fn test_full_statement_with_hash_ident_and_comment() {
    let script = "NPC角色.神圣#光辉.生命值 = 300 // 正常注释";
    let statements = parse(script).unwrap();
    assert_eq!(statements.len(), 1);
    match &statements[0].value {
        Statement::Assignment {
            path,
            value,
            comment,
            ..
        } => {
            let segments = &path.value.segments;
            match &segments[1].value {
                PathSegment::Ident(s) => assert_eq!(s, "神圣#光辉"),
                _ => panic!("Expected Ident"),
            }
            match value.value {
                nas_engine::ast::Value::Number(n) => assert_eq!(n, 300.0),
                _ => panic!("Expected number"),
            }
            assert_eq!(comment.as_deref(), Some(" 正常注释"));
        }
        _ => panic!("Expected Assignment"),
    }
}

#[test]
fn test_lexing_edge_case_slash_at_start_of_token() {
    let src = "/div";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Ident(Cow::Borrowed("/div")),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_lexing_edge_case_hash_at_start_of_token() {
    let src = "#div";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Comment(Cow::Borrowed("div")),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_lexing_edge_case_hash_inside_token_no_space() {
    let src = "div#1";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Ident(Cow::Borrowed("div#1")),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_lexing_edge_case_hash_with_space() {
    let src = "div #1";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(
        tokens,
        vec![
            Token::Ident(Cow::Borrowed("div")),
            Token::Comment(Cow::Borrowed("1")),
            Token::Newline,
            Token::Eof
        ]
    );
}
