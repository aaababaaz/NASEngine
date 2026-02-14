use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_schema_const_validation() {
    let state = State::new();
    let script = "__nas__.schema.user.ID.__attr.constraint = \"const\"\nuser.ID = 123";
    let out1 = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    let state1 = out1.final_state.unwrap();

    let out2 = execute(ExecutionInput {
        script: "user.ID = 456".to_string(),
        initial_state: state1,
    });
    assert!(out2.error.is_some());
}

#[test]
fn test_schema_type_validation() {
    let state = State::new();
    let script = "__nas__.schema.user.age.__attr.type = \"number\"\nuser.age = 10";
    let out1 = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    let state1 = out1.final_state.unwrap();

    let out2 = execute(ExecutionInput {
        script: "user.age = \"ten\"".to_string(),
        initial_state: state1,
    });
    assert!(out2.error.is_some());
}

#[test]
fn test_schema_structure_is_object() {
    let state = State::new();
    let script = "__nas__.schema.data.__attr.type = \"object\"\ndata.key = 1";
    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });
    assert!(out.error.is_none());
}
