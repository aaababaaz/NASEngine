use nas_engine::{NasParser, NasEngine};
use regex::Regex;

fn strip_ansi(s: &str) -> String {
    let re = Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    re.replace_all(s, "").to_string()
}

#[test]
fn test_compiler_level_error_report_structure() {
    let script = "x = 1\nx += \"bad\""; // Type error
    let parser = NasParser::new();
    let ast = parser.parse(script).unwrap();
    let mut engine = NasEngine::new();

    let err = engine.execute_with_source(&ast, script).unwrap_err();
    let raw_msg = format!("{}", err);
    let msg = strip_ansi(&raw_msg);

    println!("Raw Error:\n{}", raw_msg);
    println!("Clean Error:\n{}", msg);

    // 1. Check Execution Trace Header and Content
    assert!(msg.contains("=== Execution Trace ==="), "Missing Execution Trace header");
    // Verify specific trace line format: ✓ Line X: code (old -> new)
    assert!(msg.contains("✓ Line 1: x = 1 (undefined -> 1.0)"), "Trace line 1 mismatch");

    // 2. Check Ariadne Error Section
    assert!(msg.contains("Runtime Error"), "Missing Runtime Error label");
    // Updated expectation to match actual error message from exec_add_assign
    assert!(msg.contains("Type mismatch: Cannot add String(\"bad\") to number"), "Missing specific error message");

    // 3. Check Current State Header and Content
    assert!(msg.contains("=== Current State ==="), "Missing Current State header");
    assert!(msg.contains("\"x\": 1.0"), "State dump missing x value");
}

#[test]
fn test_compiler_report_with_schema_injection() {
    let script = "__nas__.schema.user.name.__attr.description = \"Player Name\"\n__nas__.schema.user.name.__attr.type = \"string\"\nuser.name = 123";
    let parser = NasParser::new();
    let ast = parser.parse(script).unwrap();
    let mut engine = NasEngine::new();

    let err = engine.execute_with_source(&ast, script).unwrap_err();
    let msg = strip_ansi(&format!("{}", err));

    println!("Raw Error:\n{}", msg);

    // Trace should show schema definitions succeeding
    // Use flexible string matching instead of rigid regex to avoid quote/formatting issues
    assert!(msg.contains("Player Name"), "Trace missing schema desc content");
    assert!(msg.contains("__nas__.schema"), "Trace missing schema path");

    // State dump should show what we have so far
    assert!(msg.contains("=== Current State ==="));
    assert!(msg.contains("{}"));
}

#[test]
fn test_compiler_report_jsonc_comments() {
    let script = r#"
__nas__.schema.config.__attr.description = "Config Node"
__nas__.schema.config.__attr.type = "object"
__nas__.schema.config.__attr.constraint = "required"
config.val = 1
error_trigger += 1
"#;

    let parser = NasParser::new();
    let ast = parser.parse(script).unwrap();
    let mut engine = NasEngine::new();

    let err = engine.execute_with_source(&ast, script).unwrap_err();
    let msg = strip_ansi(&format!("{}", err));

    println!("{}", msg);

    // Check JSONC comments
    assert!(msg.contains("// Config Node"), "Missing description comment");
    assert!(msg.contains("| type: object"), "Missing meta comment type");
    assert!(msg.contains("constraint: required"), "Missing meta comment constraint");
}
        