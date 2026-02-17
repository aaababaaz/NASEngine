use nas_engine::{execute, ExecutionInput, State, TraceEvent};

#[test]
fn test_required_missing_is_critical_error_at_block_end() {
    let script = r#"
__nas__.schema.user.core.life.__attr.constraint = "required"

user:
  core:
    other = 1
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        out.error.is_some(),
        "Expected missing-required to be a critical error."
    );
    assert!(
        out.trace.iter().any(|e| match e {
            TraceEvent::Failure(v) => v
                .context
                .to_string()
                .contains("Missing required: user.core.life"),
            _ => false,
        }),
        "Expected a missing-required error. Trace: {:?}",
        out.trace
    );
}

#[test]
fn test_required_table_column_is_critical_error_aggregated_by_rows() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.constraint = "required"

users = [{"name":"Alice","age":30},{"name":"Bob"}]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        out.error.is_some(),
        "Expected missing-required table column to be a critical error."
    );
    assert!(
        out.trace.iter().any(|e| match e {
            TraceEvent::Failure(v) => v
                .context
                .to_string()
                .contains("Missing required: users.age"),
            _ => false,
        }),
        "Expected a missing-required column error. Trace: {:?}",
        out.trace
    );
}
