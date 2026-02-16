use nas_engine::{execute, ExecutionInput, State};
use serde_json::json;

#[test]
fn test_deep_update_into_scalar_errors() {
    let script = r#"
a.b = 2
a.b.c = 3
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        out.error.is_some(),
        "Expected an error for type-conflicting deep update"
    );
    let err = out.error.unwrap().to_string();
    assert!(
        err.contains("Path Type Conflict"),
        "Unexpected error: {}",
        err
    );

    let state = out.final_state.expect("final_state should exist");
    assert_eq!(state.to_json()["a"]["b"], json!(2.0));
}

#[test]
fn test_overwrite_scalar_with_array_is_allowed() {
    let script = r#"
a.b = 2
a.b = []
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);
    let state = out.final_state.expect("final_state should exist");
    let b = &state.to_json()["a"]["b"];
    assert!(b.is_array(), "Expected array, got: {}", b);
    assert_eq!(b.as_array().unwrap().len(), 0);
}

#[test]
fn test_table_deep_update_requires_object_or_null() {
    let script = r#"
mem = @TABLE{key, meta}: ["npc:guard", 1]
mem[key="npc:guard"].meta.confidence = 0.9
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        out.error.is_some(),
        "Expected an error for deep update into non-object cell"
    );
    let err = out.error.unwrap().to_string();
    assert!(
        err.contains("Path Type Conflict"),
        "Unexpected error: {}",
        err
    );
}

#[test]
fn test_table_deep_update_creates_object_when_missing_or_null() {
    let script = r#"
mem = @TABLE{key, meta}: ["npc:guard", null]
mem[key="npc:guard"].meta.confidence = 0.9
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);
    let state = out.final_state.expect("final_state should exist");

    let json = state.to_json();
    let mem_rows = json["mem"].as_array().expect("mem should be an array");
    let row0 = mem_rows[0].as_object().expect("row0 not object");
    let meta = row0
        .get("meta")
        .and_then(|v| v.as_object())
        .expect("meta should be an object");
    assert_eq!(meta.get("confidence").and_then(|v| v.as_f64()), Some(0.9));
}
