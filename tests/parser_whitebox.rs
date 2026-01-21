use nas_engine::parser::{NasParser, parse};
use nas_engine::ast::Statement;
use pretty_assertions::assert_eq;

#[test]
fn test_block_parsing_robustness() {
    let script = "block:\n  valid = 1\n  garbage_line\n  valid_2 = 2";
    let stmts = parse(script).expect("Should parse with recovery");

    assert_eq!(stmts.len(), 1); // One block statement
    if let Statement::Block { statements, .. } = &stmts[0].value {
        assert_eq!(statements.len(), 3);
        // 1. Assignment
        assert!(matches!(statements[0].value, Statement::Assignment { .. }));
        // 2. ParseError (garbage)
        assert!(matches!(statements[1].value, Statement::ParseError(_)));
        // 3. Assignment
        assert!(matches!(statements[2].value, Statement::Assignment { .. }));
    } else {
        panic!("Expected block");
    }
}

#[test]
fn test_block_recovery_preserves_tail() {
    let script = "block:\n  bad_syntax\nnext = 1";
    let stmts = parse(script).expect("Should parse");

    // Should have Block and Assignment
    assert_eq!(stmts.len(), 2);

    match &stmts[0].value {
        Statement::Block { statements, .. } => {
            assert_eq!(statements.len(), 1); // The bad line captured as ParseError
            assert!(matches!(statements[0].value, Statement::ParseError(_)));
        }
        _ => panic!("Expected block"),
    }

    match &stmts[1].value {
        Statement::Assignment { .. } => {},
        _ => panic!("Expected assignment after block"),
    }
}
        