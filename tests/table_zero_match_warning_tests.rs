use nas_engine::{execute, ExecutionInput, State, TraceEvent};

#[test]
fn test_table_zero_match_emits_warning_and_continues() {
    let script = r#"
users = @TABLE{id, age}: [1, 20; 2, 30]
users[id=999].age = 123
x = 1
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Expected no error for 0-match table update. Got: {:?}",
        output.error
    );

    let state = output.final_state.expect("final_state should exist");
    assert_eq!(state.to_json().get("x").and_then(|v| v.as_f64()), Some(1.0));

    let warned = output.trace.iter().any(|e| {
        matches!(
            e,
            TraceEvent::Warning(msg, _, _) if msg.contains("Table condition matched 0 rows")
        )
    });
    assert!(warned, "Expected a warning for 0-match table operation");
}

#[test]
fn test_table_zero_match_skips_validation_errors() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.type = "number"
__nas__.schema.users.age.__attr.constraint = "required"

users = @TABLE{id, age}: [1, 20]
users[id=999].age = null
x = 1
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Expected no error for 0-match table update even with invalid RHS. Got: {:?}",
        output.error
    );

    let state = output.final_state.expect("final_state should exist");
    assert_eq!(state.to_json().get("x").and_then(|v| v.as_f64()), Some(1.0));

    let warned = output.trace.iter().any(|e| {
        matches!(
            e,
            TraceEvent::Warning(msg, _, _) if msg.contains("Table condition matched 0 rows")
        )
    });
    assert!(warned, "Expected a warning for 0-match table operation");
}

#[test]
fn test_table_match_enforces_required_constraint() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.type = "number"
__nas__.schema.users.age.__attr.constraint = "required"

users = @TABLE{id, age}: [1, 20]
users[id=1].age = null
x = 1
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_some(),
        "Expected error when updating a required field to null"
    );

    // Default mode is atomic; later statements should not execute.
    let state = output.final_state.expect("final_state should exist");
    assert!(state.to_json().get("x").is_none(), "x should not be set");
}

