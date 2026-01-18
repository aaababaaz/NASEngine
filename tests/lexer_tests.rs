use nas_engine::lexer::lex;
use nas_engine::token::Token;
use pretty_assertions::assert_eq;

fn assert_tokens(input: &str, expected: &[Token]) {
    let tokens = lex(input).unwrap();
    let token_types: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
    assert_eq!(token_types, expected);
}

#[test]
fn test_lex_basic_assignment() {
    assert_tokens(
        "x = 1",
        &[
            Token::Ident("x".into()),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Newline
        ]
    );
}

#[test]
fn test_lex_block() {
    let input = "root:\n  child = true";
    assert_tokens(
        input,
        &[
            Token::Ident("root".into()),
            Token::Colon,
            Token::Newline,
            Token::Indent,
            Token::Ident("child".into()),
            Token::Assign,
            Token::Bool(true),
            Token::Newline,
            Token::Dedent,
        ]
    );
}

#[test]
fn test_lex_array_index() {
    assert_tokens(
        "items[0] = \"a\"",
        &[
            Token::Ident("items".into()),
            Token::LBracket,
            Token::Num("0".to_string()),
            Token::RBracket,
            Token::Assign,
            Token::Str("a".into()),
            Token::Newline
        ]
    );
}

#[test]
fn test_lex_dot_index() {
    assert_tokens(
        "items.0 = \"a\"",
        &[
            Token::Ident("items".into()),
            Token::Dot,
            Token::Num("0".to_string()),
            Token::Assign,
            Token::Str("a".into()),
            Token::Newline
        ]
    );
}

#[test]
fn test_lex_comments() {
    assert_tokens(
        "// c\nx = 1 # c2",
        &[
            Token::Comment(" c".into()),
            Token::Newline,
            Token::Ident("x".into()),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Comment(" c2".into()),
            Token::Newline
        ]
    );
}

#[test]
fn test_lex_operators() {
    assert_tokens(
        "x += 1\ny -= 2",
        &[
            Token::Ident("x".into()),
            Token::AddAssign,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Ident("y".into()),
            Token::SubAssign,
            Token::Num("2".to_string()),
            Token::Newline
        ]
    );
}

#[test]
fn test_lex_float() {
    assert_tokens(
        "x = 1.5",
        &[
            Token::Ident("x".into()),
            Token::Assign,
            Token::Num("1.5".to_string()),
            Token::Newline
        ]
    );
}

#[test]
fn test_lex_ident_with_space() {
    // Note: The lexer sees space-separated idents as separate tokens.
    // The PARSER combines them.
    assert_tokens(
        "阿棒 大大 = 1",
        &[
            Token::Ident("阿棒".into()),
            Token::Ident("大大".into()),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Newline
        ]
    );
}
        