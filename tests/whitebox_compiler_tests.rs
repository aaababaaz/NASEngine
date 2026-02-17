use nas_engine::{create_report, execute, ExecutionInput, State};
use regex::Regex;

fn strip_ansi(s: &str) -> String {
    let re = Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    re.replace_all(s, "").to_string()
}

#[test]
fn test_compiler_report_with_schema_injection() {
    // We set a valid value first so it appears in the final state with comments,
    // then trigger an error.
    let script = r#"
__nas__.schema.user.name.__attr.type = "string"
__nas__.schema.user.name.__attr.description = "Player Name"
user.name = "Alice"
user.name = 123
"#;
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_some());

    // Generate Report
    let report = create_report(&out, script);
    let msg = strip_ansi(&report);
    println!("{}", msg);

    // Verify Annotated Script
    assert!(msg.contains("=== Annotated Script ==="));
    // Check line format (line numbers are 1-based and include the leading newline in `script`)
    assert!(msg.contains("✓ [4] user.name = \"Alice\""));

    // Verify Error + Ariadne appendix
    assert!(msg.contains("=== Ariadne Error Report ==="));
    assert!(msg.contains("Runtime Error"));

    // Verify JSONC with Schema Injection
    assert!(msg.contains("=== Current State ==="));
    // Should show "Player Name" in comments associated with user.name "Alice"
    assert!(
        msg.contains("// Player Name"),
        "Missing description comment"
    );
    assert!(
        msg.contains(r#""name": "Alice""#),
        "Missing valid state value"
    );
}

#[test]
fn test_compiler_report_success_with_comments() {
    let script = "__nas__.schema.config.__attr.description = \"Config Node\"\nconfig.val = 1";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let report = create_report(&out, script);
    let msg = strip_ansi(&report);
    println!("{}", msg);

    assert!(msg.contains("// Config Node"));
    assert!(msg.contains("\"config\": {"));
}
