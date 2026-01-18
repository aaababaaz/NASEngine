use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_error_report_format() {
    let script = "x = 10\nx += \"bad\"";
    let out = execute(ExecutionInput { script: script.to_string(), initial_state: State::new() });

    assert!(out.error.is_some());
    // Check structured trace
    assert!(!out.trace.is_empty());
    assert_eq!(out.trace[0].line, 1);
    assert_eq!(out.trace[0].code, "x = 10");
    assert_eq!(out.trace[0].new_val, "10.0");
}