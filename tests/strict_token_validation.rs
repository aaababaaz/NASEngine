use nas_engine::lexer::{lex, Token};
use pretty_assertions::assert_eq;
use std::borrow::Cow;

#[test]
fn test_table_definition_strict_tokens() {
    let src = "t = @TABLE{a,b}: [1, 2]";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    let expected = vec![
        Token::Ident(Cow::Borrowed("t")),
        Token::Assign,
        Token::AtTable,
        Token::LBrace,
        Token::Ident(Cow::Borrowed("a")),
        Token::Comma,
        Token::Ident(Cow::Borrowed("b")),
        Token::RBrace,
        Token::Colon,
        Token::LBracket,
        Token::Num("1".to_string()),
        Token::Comma,
        Token::Num("2".to_string()),
        Token::RBracket,
        Token::Newline,
        Token::Eof,
    ];
    assert_eq!(tokens, expected);
}

#[test]
fn test_unicode_ident_strict() {
    let src = "角色 = 1";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    let expected = vec![
        Token::Ident(Cow::Borrowed("角色")),
        Token::Assign,
        Token::Num("1".to_string()),
        Token::Newline,
        Token::Eof,
    ];
    assert_eq!(tokens, expected);
}

#[test]
fn test_condition_strict() {
    let src = "a[x > 10] = null";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    let expected = vec![
        Token::Ident(Cow::Borrowed("a")),
        Token::LBracket,
        Token::Ident(Cow::Borrowed("x")),
        Token::Gt,
        Token::Num("10".to_string()),
        Token::RBracket,
        Token::Assign,
        Token::Null,
        Token::Newline,
        Token::Eof,
    ];
    assert_eq!(tokens, expected);
}

#[test]
fn test_logic_strict() {
    let src = "x AND y";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    let expected = vec![
        Token::Ident(Cow::Borrowed("x")),
        Token::Ident(Cow::Borrowed("AND")),
        Token::Ident(Cow::Borrowed("y")),
        Token::Newline,
        Token::Eof,
    ];
    assert_eq!(tokens, expected);
}

#[test]
fn test_complex_nesting_strict() {
    let src = "a:\n  b = 1\n  c:\n    d = 2";
    let tokens = lex(src)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    let expected = vec![
        Token::Ident(Cow::Borrowed("a")),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident(Cow::Borrowed("b")),
        Token::Assign,
        Token::Num("1".to_string()),
        Token::Newline,
        Token::Ident(Cow::Borrowed("c")),
        Token::Colon,
        Token::Newline,
        Token::Indent(4),
        Token::Ident(Cow::Borrowed("d")),
        Token::Assign,
        Token::Num("2".to_string()),
        Token::Newline,
        Token::Dedent(2),
        Token::Dedent(0),
        Token::Eof,
    ];
    assert_eq!(tokens, expected);
}
