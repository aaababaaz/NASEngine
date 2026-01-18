use nas_engine::engine::NasEngine;
use nas_engine::parser::NasParser;
use nas_engine::lexer::lex;
use nas_engine::token::Token;
use nas_engine::ast::{Statement, PathSegment};
use serde_json::Value as JsonValue;
use pretty_assertions::assert_eq;
use chumsky::span::SimpleSpan;

// Strict TDD: Verify Lexer first
#[test]
fn test_block_lexer_structure() {
    let script = r#"
role:
    name = "Warrior"
    "#;
    let tokens = lex(script).expect("Lexer failed");
    let token_types: Vec<_> = tokens.iter().map(|(t, _)| t.clone()).collect();

    println!("Tokens: {:?}", token_types);

    // Filter out newlines to check structure logic easier if needed, but we check raw
    // Check for Indent/Dedent pair
    assert!(token_types.contains(&Token::Indent));
    assert!(token_types.contains(&Token::Dedent));
}

// Helper to strip spans for comparison
fn strip_spans(stmt: Statement) -> Statement {
    match stmt {
        Statement::Block { path, statements, comment } => {
            let new_stmts = statements.into_iter().map(|s| {
                nas_engine::ast::Spanned::new(strip_spans(s.value), SimpleSpan::new(0,0))
            }).collect();
            Statement::Block {
                path: nas_engine::ast::Spanned::new(path.value, SimpleSpan::new(0,0)),
                statements: new_stmts,
                comment,
            }
        }
        Statement::Assignment { path, op, value, comment } => {
            Statement::Assignment {
                path: nas_engine::ast::Spanned::new(path.value, SimpleSpan::new(0,0)),
                op,
                value: nas_engine::ast::Spanned::new(value.value, SimpleSpan::new(0,0)),
                comment,
            }
        }
        s => s,
    }
}

#[test]
fn test_block_execution_structure() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = r#"
role:
    name = "Warrior"
    stats:
        hp = 100
        mp = 50
    "#;

    // Stage 1: Lexer
    let tokens = lex(script).unwrap();
    println!("Stage 1 Tokens: {:?}", tokens.iter().map(|(t,_)| t).collect::<Vec<_>>());

    // Stage 2: Parser
    let ast = parser.parse(script).expect("Parser failed");
    println!("Stage 2 AST: {:?}", ast);

    // Stage 3: Execution
    engine.execute(&ast).expect("Execution failed");

    let state = engine.state();

    // Verification
    let role = state.get("role").unwrap();
    assert_eq!(role.get("name").unwrap(), &JsonValue::String("Warrior".to_string()));

    let stats = role.get("stats").unwrap();
    assert_eq!(stats.get("hp").unwrap().as_f64().unwrap(), 100.0);
    assert_eq!(stats.get("mp").unwrap().as_f64().unwrap(), 50.0);
}

#[test]
fn test_block_array_interaction() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = r#"
items[0]:
    id = "sword"
    damage = 10
    "#;

    // Check lexer for this specific case
    let tokens = lex(script).unwrap();
    println!("Array block tokens: {:?}", tokens.iter().map(|(t,_)| t).collect::<Vec<_>>());

    let ast = parser.parse(script).expect("Parser failed");
    engine.execute(&ast).expect("Execution failed");

    let state = engine.state();
    let items = state.get("items").unwrap().as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].get("id").unwrap(), "sword");
    assert_eq!(items[0].get("damage").unwrap().as_f64().unwrap(), 10.0);
}
        