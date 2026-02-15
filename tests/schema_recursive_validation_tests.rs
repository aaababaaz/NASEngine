use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_recursive_validation_object_assignment() {
    let script = r#"
__nas__.schema.user.core.life.__attr.type = "number"
user.core = {"life":"old"}
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_some());
    assert!(out.error.unwrap().to_string().contains("Type Check"));
}

#[test]
fn test_recursive_validation_array_assignment() {
    let script = r#"
__nas__.schema.items.0.__attr.type = "number"
items = [1, "two"]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_some());
    assert!(out.error.unwrap().to_string().contains("Type Check"));
}

#[test]
fn test_recursive_validation_table_assignment() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.type = "number"

users = @TABLE{name, age}: [Alice, "old"]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(out.error.is_some());
    assert!(out.error.unwrap().to_string().contains("Type Check"));
}

