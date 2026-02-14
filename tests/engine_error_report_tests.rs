use nas_engine::{execute, ExecutionInput, State, TraceEvent};

#[test]
fn test_error_report_format() {
    let script = "x = 10\nx += \"bad\"";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_some());
    // Check structured trace
    assert!(!out.trace.is_empty());

    // Use matching on TraceEvent enum
    match &out.trace[0] {
        TraceEvent::Success(step) => {
            assert_eq!(step.line, 1);
            assert_eq!(step.code, "x = 10");
            assert_eq!(step.new_val, "10.0");
        }
        _ => panic!("Expected success step"),
    }
}
