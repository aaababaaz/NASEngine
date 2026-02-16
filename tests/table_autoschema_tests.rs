use nas_engine::{execute, ExecutionInput, State};
use serde_json::json;

#[test]
fn test_table_literal_autowrites_schema_type_and_fields_order() {
    let script = r#"
users = @TABLE{id, age}: [1, 20]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);

    let state = out.final_state.expect("final_state should exist");
    let full = state.to_full_json();

    assert_eq!(
        full["__nas__"]["schema"]["users"]["__attr"]["type"],
        json!("table")
    );
    assert_eq!(
        full["__nas__"]["schema"]["users"]["__attr"]["fields_order"],
        json!(["id", "age"])
    );
}

#[test]
fn test_table_literal_does_not_override_existing_fields_order() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.__attr.fields_order = ["age", "id"]
users = @TABLE{id, age}: [1, 20]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);

    let state = out.final_state.expect("final_state should exist");
    let full = state.to_full_json();

    assert_eq!(
        full["__nas__"]["schema"]["users"]["__attr"]["fields_order"],
        json!(["age", "id"])
    );
}
