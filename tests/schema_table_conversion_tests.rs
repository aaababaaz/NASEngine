use nas_engine::engine::{execute, ExecutionInput, State};
use nas_engine::error::Context;
use serde_json::json;

#[test]
fn test_schema_type_table_allows_existing_array_of_objects() {
    let script = r#"
data = [{"id": 1}, {"id": 2}]
__nas__.schema.data.__attr.type = "table"
data[id=2].name = "Bob"
"#;

    let out = execute(ExecutionInput {
        script: script.trim().to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "unexpected error: {:?}", out.error);

    let json_state = out.final_state.unwrap().to_json();
    let rows = json_state.get("data").unwrap().as_array().unwrap();
    assert_eq!(rows[0]["id"], json!(1.0));
    assert_eq!(rows[1]["id"], json!(2.0));
    assert_eq!(rows[1]["name"], json!("Bob"));
}

#[test]
fn test_schema_type_table_rejects_existing_array_non_object_shape() {
    let script = r#"
data = [1, 2, 3]
__nas__.schema.data.__attr.type = "table"
"#;

    let out = execute(ExecutionInput {
        script: script.trim().to_string(),
        initial_state: State::new(),
    });
    let err = out.error.expect("expected error");
    assert!(matches!(
        err.violations[0].context,
        Context::Execution(ref s) if s == "Schema Type Conversion"
    ));
}

#[test]
fn test_schema_type_table_rejects_existing_array_mixed_shape() {
    let script = r#"
data = [{"id": 1}, 2]
__nas__.schema.data.__attr.type = "table"
"#;

    let out = execute(ExecutionInput {
        script: script.trim().to_string(),
        initial_state: State::new(),
    });
    let err = out.error.expect("expected error");
    assert!(matches!(
        err.violations[0].context,
        Context::Execution(ref s) if s == "Schema Type Conversion"
    ));
}

#[test]
fn test_schema_type_table_allows_existing_empty_array() {
    let script = r#"
data = []
__nas__.schema.data.__attr.type = "table"
"#;

    let out = execute(ExecutionInput {
        script: script.trim().to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "unexpected error: {:?}", out.error);
}
