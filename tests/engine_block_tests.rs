use nas_engine::{execute, ExecutionInput, State};
use serde_json::Value as JsonValue;

#[test]
fn test_block_execution_structure() {
    let state = State::new();
    let script = r#"
role:
    name = "Warrior"
    stats:
        hp = 100
        mp = 50
    "#;
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    let final_s = out.final_state.unwrap();
    let role = final_s.0.get("role").unwrap();
    assert_eq!(
        role.get("name").unwrap(),
        &JsonValue::String("Warrior".to_string())
    );
    assert_eq!(
        role.get("stats").unwrap().get("hp").unwrap().as_f64(),
        Some(100.0)
    );
}

#[test]
fn test_block_array_interaction() {
    let state = State::new();
    let script = r#"
items[0]:
    id = "sword"
    damage = 10
    "#;
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    let final_s = out.final_state.unwrap();
    let items = final_s.0.get("items").unwrap().as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].get("id").unwrap(), "sword");
}
