use nas_engine::lexer::lex;
use nas_engine::token::Token;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

// Helper macro to reduce boilerplate for rigorous token validation
macro_rules! assert_lex {
    ($src:expr, $expected:expr) => {
        let tokens = lex($src).expect("Lexing failed");
        let token_types: Vec<_> = tokens.into_iter().map(|(t, _)| t).collect();
        assert_eq!(
            token_types, $expected,
            "Token stream mismatch for input:\n{}",
            $src
        );
    };
}

#[test]
fn test_strict_schema_tokens() {
    let src = "__nas__.schema.user:\n  name.__attr.type = \"string\"";
    assert_lex!(
        src,
        vec![
            Token::Ident(Cow::Borrowed("__nas__")),
            Token::Dot,
            Token::Ident(Cow::Borrowed("schema")),
            Token::Dot,
            Token::Ident(Cow::Borrowed("user")),
            Token::Colon,
            Token::Newline,
            Token::Indent(2),
            Token::Ident(Cow::Borrowed("name")),
            Token::Dot,
            Token::Ident(Cow::Borrowed("__attr")),
            Token::Dot,
            Token::Ident(Cow::Borrowed("type")),
            Token::Assign,
            Token::Str(Cow::Borrowed("string")),
            Token::Newline,
            Token::Dedent(0),
            Token::Eof,
        ]
    );
}

#[test]
fn test_strict_array_dot_syntax() {
    let src = "user.items.0 = \"sword\"";
    assert_lex!(
        src,
        vec![
            Token::Ident(Cow::Borrowed("user")),
            Token::Dot,
            Token::Ident(Cow::Borrowed("items")),
            Token::Dot,
            Token::Num("0".to_string()),
            Token::Assign,
            Token::Str(Cow::Borrowed("sword")),
            Token::Newline,
            Token::Eof,
        ]
    );
}

#[test]
fn test_strict_array_bracket_syntax() {
    let src = "user.items[0] = \"sword\"";
    assert_lex!(
        src,
        vec![
            Token::Ident(Cow::Borrowed("user")),
            Token::Dot,
            Token::Ident(Cow::Borrowed("items")),
            Token::LBracket,
            Token::Num("0".to_string()),
            Token::RBracket,
            Token::Assign,
            Token::Str(Cow::Borrowed("sword")),
            Token::Newline,
            Token::Eof,
        ]
    );
}

#[test]
fn test_strict_block_structure_with_newlines() {
    // Lexer logic swallows empty lines (only emits Newline if current_line_has_content)
    // So "root:\n\n  child" -> root:, Newline, Indent, child...
    // Expectation: 1 Newline (from line 1).
    let src = "root:\n\n  child = 1\n";
    assert_lex!(
        src,
        vec![
            Token::Ident(Cow::Borrowed("root")),
            Token::Colon,
            Token::Newline,
            Token::Indent(2),
            Token::Ident(Cow::Borrowed("child")),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Dedent(0),
            Token::Eof,
        ]
    );
}

#[test]
fn test_strict_comment_handling() {
    let src = "x = 1 // comment\ny = 2";
    assert_lex!(
        src,
        vec![
            Token::Ident(Cow::Borrowed("x")),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Comment(Cow::Borrowed(" comment")),
            Token::Newline,
            Token::Ident(Cow::Borrowed("y")),
            Token::Assign,
            Token::Num("2".to_string()),
            Token::Newline,
            Token::Eof,
        ]
    );
}

#[test]
fn test_strict_multiline_comment_handling() {
    let src = "// Line 1\n// Line 2\nx = 1";
    assert_lex!(
        src,
        vec![
            Token::Comment(Cow::Borrowed(" Line 1")),
            Token::Newline,
            Token::Comment(Cow::Borrowed(" Line 2")),
            Token::Newline,
            Token::Ident(Cow::Borrowed("x")),
            Token::Assign,
            Token::Num("1".to_string()),
            Token::Newline,
            Token::Eof,
        ]
    );
}
