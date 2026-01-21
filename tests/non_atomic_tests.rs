use nas_engine::{execute, ExecutionInput, State, TraceEvent};

#[test]
fn test_mixed_valid_and_invalid_execution() {
    // Phase 1: Setup atomic mode = false
    let setup_script = "__nas__.settings.transaction_atomic_mode = false";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    let initial_state = setup_out.final_state.expect("Setup failed");

    // Phase 2: Run test
    let script = r#"
a = 200

b.c:
   awgaigig
   y:
   s:
     o="gg"
   a:
     l:
      e
     t: yh
     p gh
       oo
     z:
        e=3

d = 300
"#;

    let input = ExecutionInput {
        script: script.to_string(),
        initial_state,
    };

    let output = execute(input);

    // Verify State
    if let Some(state) = &output.final_state {
        let json = state.to_json();
        assert_eq!(json["a"], 200.0, "Root assignment a=200 failed");
        assert_eq!(json["d"], 300.0, "Root assignment d=300 failed");
        assert_eq!(json["b"]["c"]["s"]["o"], "gg", "Nested assignment o=\"gg\" failed");
        assert_eq!(json["b"]["c"]["a"]["z"]["e"], 3.0, "Nested assignment e=3 inside z inside a failed");
    } else {
        panic!("Final state is None (Execution failed atomically?)");
    }

    // Verify Trace
    let failures: Vec<_> = output.trace.iter().filter(|e| matches!(e, TraceEvent::Failure(_))).collect();
    assert!(failures.len() >= 5, "Expected at least 5 failures");

    let warnings: Vec<_> = output.trace.iter().filter(|e| matches!(e, TraceEvent::Warning(_, _, _))).collect();
    assert!(warnings.len() >= 1, "Expected at least 1 warning for 'y:'");
    match warnings[0] {
        TraceEvent::Warning(msg, _, _) => assert!(msg.contains("Empty block"), "Warning message mismatch"),
        _ => panic!("Expected warning"),    
    }
}
    