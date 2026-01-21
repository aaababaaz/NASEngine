use nas_engine::{execute, ExecutionInput, State, create_report};

#[test]
fn test_trace_validation() {
    // Phase 1: Setup atomic mode = false
    let setup_script = "__nas__.settings.transaction_atomic_mode = false";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    let initial_state = setup_out.final_state.expect("Setup failed");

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
    let report = create_report(&output, script);

    println!("Report output:\n{}", report);

    // Verify Successes with Full Paths
    assert!(report.contains("✓ Line 2: a = 200"), "Missing success for a=200");
    assert!(report.contains("✓ Line 8: b.c.s.o = \"gg\""), "Missing success for o=\"gg\"");
    assert!(report.contains("✓ Line 16: b.c.a.z.e = 3.0"), "Missing success for e=3");
    assert!(report.contains("✓ Line 18: d = 300"), "Missing success for d=300");

    // Verify Failures with Context
    assert!(report.contains("✗ Line 5: [b.c] Error: Parsing(Unrecognized syntax: `awgaigig`. Expected 'key = value' assignment or 'key:' block.)"), "Missing/Wrong error for awgaigig");
    assert!(report.contains("✗ Line 11: [b.c.a.l] Error: Parsing(Unrecognized syntax: `e`. Expected 'key = value' assignment or 'key:' block.)"), "Missing/Wrong error for e");
    assert!(report.contains("✗ Line 12: [b.c.a] Error: Parsing(Unrecognized syntax: `t : yh`. Likely malformed block or invalid key-value separator (use '=').)"), "Missing/Wrong error for t: yh");
    assert!(report.contains("✗ Line 13: [b.c.a] Error: Parsing(Unrecognized syntax: `p gh`. Expected 'key = value' assignment or 'key:' block.)"), "Missing/Wrong error for p gh");

    // oo: Unexpected indentation
    assert!(report.contains("✗ Line 14: [b.c.a] Error: Parsing(Unexpected indentation block. Check if parent statement is valid or missing colon.)"), "Missing error for oo");

    // Verify Warning
    assert!(report.contains("⚠ Line 6: [b.c] Warning: Empty block: y :"), "Missing warning for y:");
}
    