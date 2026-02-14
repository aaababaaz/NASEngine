use nas_engine::{create_report, execute, ExecutionInput, State};
use regex::Regex;

fn strip_ansi(s: &str) -> String {
    let re = Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    re.replace_all(s, "").to_string()
}

#[test]
fn test_report_contains_ariadne_art_on_error() {
    let script = "x = 10\nx += \"string\""; // Type error
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_some());

    let report = create_report(&out, script);
    let clean_report = strip_ansi(&report);

    println!("--- Report ---\n{}", clean_report);

    // Check for Ariadne visual elements
    assert!(clean_report.contains("Runtime Error"));
    assert!(clean_report.contains("Expected Type(Number)"));
    // Check for source code inclusion
    assert!(clean_report.contains("x += \"string\""));
    // Check for visual lines (indicators of ariadne output)
    assert!(clean_report.contains("│"));
    assert!(clean_report.contains("╯"));
}

#[test]
fn test_report_alignment_with_unicode() {
    // Chinese characters take 3 bytes. If span handling is wrong (char vs byte), the caret will point to wrong place or panic.
    let script = "角色 = 1\n角色 += \"error\"";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let report = create_report(&out, script);
    let clean_report = strip_ansi(&report);

    println!("--- Unicode Report ---\n{}", clean_report);

    assert!(clean_report.contains("角色 += \"error\""));
    // The error is on line 2
    assert!(clean_report.contains("2 │ 角色 += \"error\""));
}
