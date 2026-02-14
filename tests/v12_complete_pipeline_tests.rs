use nas_engine::lexer::{lex, Token};
use nas_engine::{
    ast::{PathSegment as AstPathSegment, Statement},
    parser::parse,
};
use pretty_assertions::assert_eq;

#[test]
fn test_complete_script_to_statements_pipeline() {
    let script = r#"
user:
  ID = "unique_user"
  profile:
    name = "Alice"
    age = 25
"#;

    let tokens: Vec<Token> = lex(script).unwrap().into_iter().map(|(t, _)| t).collect();

    let expected_tokens: Vec<Token> = vec![
        // No leading newline
        Token::Ident("user".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("ID".to_string().into()),
        Token::Assign,
        Token::Str("unique_user".to_string().into()),
        Token::Newline,
        Token::Ident("profile".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(4),
        Token::Ident("name".to_string().into()),
        Token::Assign,
        Token::Str("Alice".to_string().into()),
        Token::Newline,
        Token::Ident("age".to_string().into()),
        Token::Assign,
        Token::Num("25".to_string()),
        Token::Newline,
        Token::Dedent(2),
        Token::Dedent(0),
        Token::Eof,
    ];

    assert_eq!(tokens, expected_tokens, "Lexer tokens mismatch");

    let statements = parse(script).expect("Parser should not fail");

    // We only check structure roughly as exact comparison requires verbose setup
    assert_eq!(statements.len(), 1);
    match &statements[0].value {
        Statement::Block {
            path,
            statements: body,
            ..
        } => {
            assert_eq!(
                path.value.segments[0].value,
                AstPathSegment::Ident(std::borrow::Cow::Borrowed("user"))
            );
            assert_eq!(body.len(), 2);
        }
        _ => panic!("Expected Block"),
    }
}

#[test]
fn test_v12_schema_complete_pipeline() {
    let script = r#"
__nas__.schema.user:
  __attr.type = "object"
  __attr.constraint = "required"
  __attr.description = "用户模型"

  ID.__attr.type = "string"
  ID.__attr.constraint = "const"
  ID.__attr.description = "用户ID"

user:
  ID = "test_user"
"#;

    let tokens: Vec<Token> = lex(script).unwrap().into_iter().map(|(t, _)| t).collect();

    let expected_tokens: Vec<Token> = vec![
        // No leading newline
        Token::Ident("__nas__".to_string().into()),
        Token::Dot,
        Token::Ident("schema".to_string().into()),
        Token::Dot,
        Token::Ident("user".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("type".to_string().into()),
        Token::Assign,
        Token::Str("object".to_string().into()),
        Token::Newline,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("constraint".to_string().into()),
        Token::Assign,
        Token::Str("required".to_string().into()),
        Token::Newline,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("description".to_string().into()),
        Token::Assign,
        Token::Str("用户模型".to_string().into()),
        Token::Newline,
        // No Newline here (swallowed)
        Token::Ident("ID".to_string().into()),
        Token::Dot,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("type".to_string().into()),
        Token::Assign,
        Token::Str("string".to_string().into()),
        Token::Newline,
        Token::Ident("ID".to_string().into()),
        Token::Dot,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("constraint".to_string().into()),
        Token::Assign,
        Token::Str("const".to_string().into()),
        Token::Newline,
        Token::Ident("ID".to_string().into()),
        Token::Dot,
        Token::Ident("__attr".to_string().into()),
        Token::Dot,
        Token::Ident("description".to_string().into()),
        Token::Assign,
        Token::Str("用户ID".to_string().into()),
        Token::Newline,
        Token::Dedent(0),
        // No Newline here (swallowed)
        Token::Ident("user".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("ID".to_string().into()),
        Token::Assign,
        Token::Str("test_user".to_string().into()),
        Token::Newline,
        Token::Dedent(0),
        Token::Eof,
    ];

    assert_eq!(tokens, expected_tokens);

    let statements = parse(script).expect("Should parse");
    assert_eq!(statements.len(), 2); // 2 blocks
}
