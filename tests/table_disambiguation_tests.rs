use nas_engine::{execute, ExecutionInput, State, TraceEvent};

#[test]
fn test_empty_array_is_not_a_table_without_schema() {
    let script = r#"
list = []
list[id=1].x = 1
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        out.error.is_some(),
        "Expected error for table op on empty non-table array"
    );
    assert!(out.error.unwrap().to_string().contains("Not a Table"));
}

#[test]
fn test_empty_table_created_by_table_literal_allows_condition_noop_with_warning() {
    let script = r#"
users = @TABLE{id, age}: []
users[id=1].age = 10
x = 1
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);
    let state = out.final_state.expect("final_state should exist");
    assert_eq!(state.to_json().get("x").and_then(|v| v.as_f64()), Some(1.0));

    let warned = out.trace.iter().any(|e| {
        matches!(
            e,
            TraceEvent::Warning(msg, _, _) if msg.contains("Table condition matched 0 rows")
        )
    });
    assert!(warned, "Expected a warning for 0-match on empty table");
}
