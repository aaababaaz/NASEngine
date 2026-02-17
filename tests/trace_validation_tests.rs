use nas_engine::{create_report, execute, ExecutionInput, State};

#[test]
fn test_trace_validation() {
    // Phase 1: Setup atomic mode = false
    let setup_script = "__nas__.settings.transaction_atomic_mode = false";
    let setup_out = execute(ExecutionInput {
        script: setup_script.to_string(),
        initial_state: State::new(),
    });
    let initial_state = setup_out.final_state;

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

    // Annotated Script is the primary report in v1.5 direction
    assert!(report.contains("=== Annotated Script ==="));

    // Successes (original source lines preserved)
    assert!(
        report.contains("✓ [2] a = 200"),
        "Missing success for a=200"
    );
    assert!(
        report.contains("✓ [8]      o=\"gg\""),
        "Missing success for o=\"gg\""
    );
    assert!(
        report.contains("✓ [16]         e=3"),
        "Missing success for e=3"
    );
    assert!(
        report.contains("✓ [18] d = 300"),
        "Missing success for d=300"
    );

    // Failures (error comment is above the offending line)
    assert!(
        report.contains("// Error: Parsing(Unrecognized syntax: `awgaigig`.)")
            && report.contains("✗ [5]    awgaigig"),
        "Missing/Wrong error for awgaigig"
    );
    assert!(
        report.contains("// Error: Parsing(Unrecognized syntax: `e`.)")
            && report.contains("✗ [11]       e"),
        "Missing/Wrong error for e"
    );
    assert!(
        report.contains("// Error: Parsing(Unrecognized syntax: `t : yh`.)")
            && report.contains("✗ [12]      t: yh"),
        "Missing/Wrong error for t: yh"
    );
    assert!(
        report.contains("// Error: Parsing(Unrecognized syntax: `p gh`.)")
            && report.contains("✗ [13]      p gh"),
        "Missing/Wrong error for p gh"
    );
    assert!(
        report.contains("// Error: Parsing(Unexpected indentation block.)")
            && report.contains("✗ [14]        oo"),
        "Missing error for oo"
    );

    // Warning
    assert!(
        report.contains("// Warning: Empty block: y :") && report.contains("⚠ [6]    y:"),
        "Missing warning for y:"
    );
}
