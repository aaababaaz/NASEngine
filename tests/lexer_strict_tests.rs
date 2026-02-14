use nas_engine::lexer::lex;
use nas_engine::token::Token;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

#[test]
fn test_strict_basic_assignment() {
    let src = "x = 10";
    let tokens = lex(src).unwrap();
    let t: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        t,
        vec![
            Token::Ident(Cow::Borrowed("x")),
            Token::Assign,
            Token::Num("10".to_string()),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_strict_dot_index() {
    let src = "items.0 = 1";
    let tokens = lex(src).unwrap();
    let t: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        t,
        vec![
            Token::Ident(Cow::Borrowed("items")),
            Token::Dot,
            Token::Num("0".to_string()),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_strict_ident_with_space() {
    let src = "name = 阿棒 大大";
    let tokens = lex(src).unwrap();
    let t: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
    // Note: lexer produces separate Idents for space separated words. Parser combines them.
    assert_eq!(
        t,
        vec![
            Token::Ident(Cow::Borrowed("name")),
            Token::Assign,
            Token::Ident(Cow::Borrowed("阿棒")),
            Token::Ident(Cow::Borrowed("大大")),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_strict_arithmetic_tokenization() {
    let src = "val += 1 + 1";
    let tokens = lex(src).unwrap();
    let t: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        t,
        vec![
            Token::Ident(Cow::Borrowed("val")),
            Token::AddAssign,
            Token::Num("1".to_string()),
            Token::Plus,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Eof
        ]
    );
}

#[test]
fn test_strict_block_structure() {
    let src = "root:\n  nested = 1";
    let tokens = lex(src).unwrap();
    let t: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
    assert_eq!(
        t,
        vec![
            Token::Ident(Cow::Borrowed("root")),
            Token::Colon,
            Token::Newline,
            Token::Indent(2),
            Token::Ident(Cow::Borrowed("nested")),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Dedent(0),
            Token::Eof
        ]
    );
}
