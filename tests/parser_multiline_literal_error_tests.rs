use nas_engine::{create_report, execute, ExecutionInput, State, Value};
use serde_json::json;

#[test]
fn test_multiline_object_literal_has_friendly_parse_error_and_source_line() {
    let script = "foo = {\n}\n";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let err = out.error.expect("expected parse error");
    let msg = err.to_string();
    assert!(
        msg.contains("Multiline value literal is not supported"),
        "unexpected error: {}",
        msg
    );
    assert_eq!(err.violations.len(), 1);
    assert!(
        err.violations[0]
            .source_line
            .as_deref()
            .unwrap_or("")
            .contains("foo = {"),
        "expected source_line to include the offending line; got: {:?}",
        err.violations[0].source_line
    );
}

#[test]
fn test_comment_inside_literal_has_friendly_parse_error() {
    let script = "foo = { // hi\n}\n";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let err = out.error.expect("expected parse error");
    let msg = err.to_string();
    assert!(
        msg.contains("`//` inside literals is not supported"),
        "unexpected error: {}",
        msg
    );
}

#[test]
fn test_report_still_includes_current_state_on_parse_error() {
    let script = "foo = {\n}\n";
    let initial_state = State(Value(json!({"a": 1})));

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state,
    });

    let report = create_report(&out, script);
    assert!(report.contains("=== Current State ==="));
    assert!(!report.contains("Current State (Unavailable)"));
    assert!(report.contains("\"a\": 1"));
}
