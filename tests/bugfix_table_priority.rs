use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use nas_engine::ast::{Statement, Value};
use pretty_assertions::assert_eq;

#[test]
fn test_lexer_at_table_is_not_ident() {
    // Regression test: verify @TABLE is lexed as AtTable token, not Ident("@TABLE") or Ident("TABLE")
    let script = "@TABLE";
    let tokens = lex(script).unwrap();
    // tokens[0] is (Token, Span), check the Token part
    assert_eq!(tokens[0].0, Token::AtTable, "Lexer failed to prioritize @TABLE keyword");
}

#[test]
fn test_parser_table_value_priority() {
    // Regression test: verify parser chooses Table value variant over Ident value variant
    // Previous failure mode: Parser saw "t =" then "@TABLE" and tried to parse as Ident, failing or backtracking incorrectly
    let script = "t = @TABLE{col}: [1]";
    let stmts = parse(script).expect("Parser failed to recognize Table value structure");

    assert_eq!(stmts.len(), 1);
    match &stmts[0].value {
        Statement::Assignment { value, .. } => {
            match &value.value {
                Value::Table { fields, rows } => {
                    assert_eq!(fields.len(), 1);
                    assert_eq!(rows.len(), 1);
                },
                _ => panic!("Expected Value::Table, got {:?}", value.value),
            }
        },
        _ => panic!("Expected Statement::Assignment"),
    }
}

#[test]
fn test_complex_table_scenario() {
    // The specific scenario that failed in the chat interaction
    let script = "game.npcs = @TABLE{id,name,role,hp}: [1,Guard,soldier,100; 2,Rat,beast,20;]";
    let stmts = parse(script).expect("Failed to parse complex table assignment");
    assert_eq!(stmts.len(), 1);
}
        