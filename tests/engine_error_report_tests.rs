use nas_engine::{NasParser, NasEngine};

#[test]
fn test_error_report_format() {
    let script = "x = 10\nx += 5\nx += \"bad\"";
    let parser = NasParser::new();
    let ast = parser.parse(script).unwrap();
    let mut engine = NasEngine::new();

    let err = engine.execute_with_source(&ast, script).unwrap_err();
    let msg = format!("{}", err);

    println!("{}", msg);

    // Check Execution Trace
    assert!(msg.contains("=== Execution Trace ==="));
    assert!(msg.contains("Line 1: x = 10 (undefined -> 10.0)"));
    assert!(msg.contains("Line 2: x += 5 (10.0 -> 15.0)"));

    // Check Ariadne Error (simplified check)
    assert!(msg.contains("Runtime Error"));
    assert!(msg.contains("Type mismatch"));

    // Check Current State
    assert!(msg.contains("=== Current State ==="));
    assert!(msg.contains("\"x\": 15.0"));
}
