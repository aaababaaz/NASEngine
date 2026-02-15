use nas_engine::{execute, ExecutionInput, State};
use serde_json::json;

#[test]
fn test_table_cell_type_validation() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.type = "number"

users = @TABLE{id, name, age}: [1, Alice, 20]

users[id=1].age = "old"  // Should fail type check
    "#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_some(),
        "Execution should fail due to type mismatch"
    );
    let err = output.error.unwrap();
    // The error message contains "Type Check" in the context, e.g., "Validation(Type Check)"
    assert!(
        err.to_string().contains("Type Check"),
        "Error should be about type check. Got: {}",
        err
    );
}

#[test]
fn test_table_cell_const_validation() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.id.__attr.constraint = "const"

users = @TABLE{id, name}: [1, Alice]

users[name="Alice"].id = 2  // Should fail const check
    "#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_some(),
        "Execution should fail due to const violation"
    );
    let err = output.error.unwrap();
    assert!(
        err.to_string().contains("Const Check"),
        "Error should be about const check. Got: {}",
        err
    );
}

#[test]
fn test_table_row_add_validation() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.type = "number"

users = @TABLE{name, age}: [Alice, 20]

users += ["Bob", "fifteen"]  // Should fail type check for age
    "#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_some(),
        "Execution should fail due to row type mismatch"
    );
    let err = output.error.unwrap();
    assert!(
        err.to_string().contains("Type Check"),
        "Error should be about type check. Got: {}",
        err
    );
}

#[test]
fn test_table_row_add_success() {
    let script = r#"
__nas__.schema.users.__attr.type = "table"
__nas__.schema.users.age.__attr.type = "number"

users = @TABLE{name, age}: [Alice, 20]

users += ["Bob", 15]
    "#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Execution failed: {:?}",
        output.error
    );
    let state = output.final_state.unwrap();
    let json_val = state.to_json();
    let users = json_val.get("users").unwrap().as_array().unwrap();
    assert_eq!(users.len(), 2);
    let row = users[1].as_object().unwrap();
    assert_eq!(row.get("age").unwrap(), &json!(15.0));
}

#[test]
fn test_table_row_add_success_empty_table_uses_schema_field_order() {
    let script = r#"
__nas__.schema.users.__attr:
  type = "table"
  fields:
    name.__attr.type = "string"
    age.__attr.type = "number"

users = @TABLE{name, age}: []
users += ["Bob", 15]
    "#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Execution failed: {:?}",
        output.error
    );
    let state = output.final_state.unwrap();
    let json_val = state.to_json();
    let users = json_val.get("users").unwrap().as_array().unwrap();
    assert_eq!(users.len(), 1);
    let row = users[0].as_object().unwrap();
    assert_eq!(row.get("name").unwrap(), &json!("Bob"));
    assert_eq!(row.get("age").unwrap(), &json!(15.0));
}
