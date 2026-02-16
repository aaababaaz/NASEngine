use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_standalone_condition_expression_is_a_parse_error() {
    let script = "a.b.c == 20\n";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let err = out.error.expect("expected parse error");
    let msg = err.to_string();
    assert!(
        msg.contains("Condition expressions are only valid inside table[cond]"),
        "unexpected error: {}",
        msg
    );
    assert_eq!(err.violations.len(), 1);
    assert!(
        err.violations[0]
            .source_line
            .as_deref()
            .unwrap_or("")
            .contains("a.b.c == 20"),
        "expected source_line to include the offending line; got: {:?}",
        err.violations[0].source_line
    );
}
