use nas_engine::{execute, ExecutionInput, State};
use serde_json::Value as JsonValue;

#[test]
fn test_engine_object_assignment() {
    let state = State::new();
    let out = execute(ExecutionInput {
        script: "user.name = \"Alice\"".to_string(),
        initial_state: state,
    });
    let final_s = out.final_state.unwrap();
    assert_eq!(
        final_s.0.get("user").unwrap().get("name").unwrap(),
        &JsonValue::String("Alice".to_string())
    );
}

#[test]
fn test_engine_array_assignment_and_structure() {
    let state = State::new();
    let script = "items[0] = \"Sword\"\nitems[1] = \"Shield\"";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    let final_s = out.final_state.unwrap();
    let items = final_s.0.get("items").unwrap().as_array().unwrap();
    assert_eq!(items.len(), 2);
}

#[test]
fn test_engine_nested_array_assignment() {
    let state = State::new();
    let out = execute(ExecutionInput {
        script: "matrix[0].val = 100".to_string(),
        initial_state: state,
    });
    let final_s = out.final_state.unwrap();
    let matrix = final_s.0.get("matrix").unwrap().as_array().unwrap();
    assert_eq!(matrix[0].get("val").unwrap().as_f64(), Some(100.0));
}

#[test]
fn test_engine_array_dot_syntax() {
    let state = State::new();
    let out = execute(ExecutionInput {
        script: "scores.0 = 99".to_string(),
        initial_state: state,
    });
    let final_s = out.final_state.unwrap();
    let scores = final_s.0.get("scores").unwrap().as_array().unwrap();
    assert_eq!(scores[0].as_f64(), Some(99.0));
}
