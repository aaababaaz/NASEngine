use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_report_format() {
    let script = "x = 1\nx += \"str\"";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_some());
    // Just verify error presence for now
}
