use nas_engine::{execute, ExecutionInput, State};
use serde_json::json;

#[test]
fn test_empty_table_row_add_uses_auto_fields_order() {
    let script = r#"
users = @TABLE{id, age}: []
users += [1, 20]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);

    let state = out.final_state.expect("final_state should exist");
    let json_state = state.to_json();
    let users = json_state
        .get("users")
        .and_then(|v| v.as_array())
        .expect("users should be an array");
    assert_eq!(users.len(), 1);
    let row0 = users[0].as_object().expect("row0 not object");
    assert_eq!(row0.get("id"), Some(&json!(1.0)));
    assert_eq!(row0.get("age"), Some(&json!(20.0)));
}

#[test]
fn test_empty_table_row_add_uses_canonical_schema_children_order() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.id.__attr.type = "number"
__nas__.schema.users.age.__attr.type = "number"
users = []
users += [1, 20]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);

    let state = out.final_state.expect("final_state should exist");
    let json_state = state.to_json();
    let users = json_state
        .get("users")
        .and_then(|v| v.as_array())
        .expect("users should be an array");
    assert_eq!(users.len(), 1);
    let row0 = users[0].as_object().expect("row0 not object");
    assert_eq!(row0.get("id"), Some(&json!(1.0)));
    assert_eq!(row0.get("age"), Some(&json!(20.0)));
}
