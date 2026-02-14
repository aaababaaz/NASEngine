use nas_engine::{execute, Evidence, ExecutionInput, SchemaType, State};

#[test]
fn test_stateless_execution_basic() {
    let initial_state = State::new();
    let script = "x = 10";
    let input = ExecutionInput {
        script: script.to_string(),
        initial_state,
    };
    let output = execute(input);

    assert!(output.error.is_none());
    let state = output.final_state.unwrap();
    assert_eq!(state.0.get("x").unwrap().as_f64(), Some(10.0));

    // Check diff
    let diff = output.diff.unwrap();
    assert!(diff.added.contains_key("x"));
}

#[test]
fn test_stateless_persistence() {
    let state0 = State::new();
    let out1 = execute(ExecutionInput {
        script: "x = 1".to_string(),
        initial_state: state0,
    });
    let state1 = out1.final_state.unwrap();

    let out2 = execute(ExecutionInput {
        script: "x += 1".to_string(),
        initial_state: state1.clone(),
    });
    let state2 = out2.final_state.unwrap();

    assert_eq!(state2.0.get("x").unwrap().as_f64(), Some(2.0));

    // Verify pure function
    let out2_replay = execute(ExecutionInput {
        script: "x += 1".to_string(),
        initial_state: state1,
    });
    assert_eq!(
        out2_replay
            .final_state
            .unwrap()
            .0
            .get("x")
            .unwrap()
            .as_f64(),
        Some(2.0)
    );
}

#[test]
fn test_schema_security_guard() {
    let state = State::new();
    let script = "__nas__.hacked = 1";
    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });

    assert!(output.error.is_some());
    let err = output.error.unwrap();
    let v = &err.violations[0];
    match &v.found {
        Evidence::Path(_) => {} // Expected
        _ => panic!("Expected Evidence::Path, got {:?}", v.found),
    }
}

#[test]
fn test_schema_validation() {
    let state = State::new();
    let schema_script = r#"__nas__.schema.user.age.__attr.type = "number""#;
    let out1 = execute(ExecutionInput {
        script: schema_script.to_string(),
        initial_state: state,
    });
    let state_with_schema = out1.final_state.unwrap();

    let out_valid = execute(ExecutionInput {
        script: "user.age = 25".to_string(),
        initial_state: state_with_schema.clone(),
    });
    assert!(out_valid.error.is_none());

    let out_invalid = execute(ExecutionInput {
        script: "user.age = \"old\"".to_string(),
        initial_state: state_with_schema,
    });
    assert!(out_invalid.error.is_some());
    let err = out_invalid.error.unwrap();
    let v = &err.violations[0];
    assert!(matches!(v.expected, Evidence::Type(SchemaType::Number)));
}

#[test]
fn test_state_diff_logic() {
    let state = State::new();
    // Left-aligned script to avoid indentation tokens
    let script = "x = 1\ny = 2\nz = [10]";
    let out1 = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: state,
    });

    if let Some(e) = &out1.error {
        panic!("Setup failed: {}", e);
    }
    let state1 = out1.final_state.unwrap();

    // Modification script (Left-aligned)
    let mod_script = "x = 10\ny = null\nz += 20\nnew_field = \"hi\"";

    let out2 = execute(ExecutionInput {
        script: mod_script.to_string(),
        initial_state: state1,
    });

    if let Some(e) = &out2.error {
        panic!("Diff execution failed: {}", e);
    }
    let diff = out2.diff.unwrap();

    // Check Modified
    assert!(
        diff.modified.contains_key("x"),
        "Modified missing x: {:?}",
        diff.modified
    );

    // Check Removed
    assert!(
        diff.removed.contains_key("y"),
        "Removed missing y: {:?}",
        diff.removed
    );

    // Check Added
    assert!(
        diff.added.contains_key("new_field"),
        "Added missing new_field: {:?}",
        diff.added
    );

    // Check Array (Added element 20 at index 1)
    // Diff recursive maps array indices to "z.1"
    assert!(
        diff.added.contains_key("z.1"),
        "Added missing z.1: {:?}",
        diff.added
    );
}
