use nas_engine::engine::{execute, ExecutionInput, State};
use serde_json::json;

#[test]
fn test_table_row_becoming_empty_object_is_pruned() {
    let script = r#"
t = @TABLE{id,name}: [2, alice; 3, null]
t[id=3].id = null
"#;

    let out = execute(ExecutionInput {
        script: script.trim().to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "unexpected error: {:?}", out.error);

    let json_state = out.final_state.unwrap().to_json();
    let rows = json_state.get("t").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0], json!({"id": 2.0, "name": "alice"}));
}
