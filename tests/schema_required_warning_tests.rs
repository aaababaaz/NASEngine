use nas_engine::{execute, ExecutionInput, State, TraceEvent};

#[test]
fn test_required_missing_emits_warning_at_block_end() {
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

    assert!(out.error.is_none());
    assert!(
        out.trace.iter().any(|e| match e {
            TraceEvent::Warning(msg, _, _) => msg.contains("Missing required: user.core.life"),
            _ => false,
        }),
        "Expected a missing-required warning. Trace: {:?}",
        out.trace
    );
}

#[test]
fn test_required_table_column_warns_aggregated_by_rows() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.constraint = "required"

users = [{"name":"Alice","age":30},{"name":"Bob"}]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_none());
    assert!(
        out.trace.iter().any(|e| match e {
            TraceEvent::Warning(msg, _, _) => msg.contains("Missing required: users.age"),
            _ => false,
        }),
        "Expected a missing-required column warning. Trace: {:?}",
        out.trace
    );
}

