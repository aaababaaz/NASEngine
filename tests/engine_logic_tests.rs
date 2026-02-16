use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_assignment_basics() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "x = 10".to_string(),
        initial_state: state.clone(),
    });
    assert_eq!(
        out1.final_state.unwrap().0.get("x").unwrap().as_f64(),
        Some(10.0)
    );

    let out2 = execute(ExecutionInput {
        script: "x = 20".to_string(),
        initial_state: state,
    });
    assert_eq!(
        out2.final_state.unwrap().0.get("x").unwrap().as_f64(),
        Some(20.0)
    );
}

#[test]
fn test_assignment_deletion() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "obj.field = 1".to_string(),
        initial_state: state,
    });
    let state1 = out1.final_state.unwrap();
    assert!(state1.0.get("obj").unwrap().get("field").is_some());

    let out2 = execute(ExecutionInput {
        script: "obj.field = null".to_string(),
        initial_state: state1,
    });
    let state2 = out2.final_state.unwrap();
    assert!(state2
        .0
        .get("obj")
        .unwrap()
        .as_object()
        .unwrap()
        .get("field")
        .is_none());
}

#[test]
fn test_array_squeeze_deletion() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "arr = [1, 2, 3]".to_string(),
        initial_state: state,
    });
    let state1 = out1.final_state.unwrap();

    let out2 = execute(ExecutionInput {
        script: "arr[1] = null".to_string(),
        initial_state: state1,
    });
    let state2 = out2.final_state.unwrap();
    let arr = state2.0.get("arr").unwrap().as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0].as_f64(), Some(1.0));
    assert_eq!(arr[1].as_f64(), Some(3.0));
}

#[test]
fn test_add_assign_number() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "x = 10\nx += 5".to_string(),
        initial_state: state,
    });
    assert_eq!(
        out1.final_state.unwrap().0.get("x").unwrap().as_f64(),
        Some(15.0)
    );
}

#[test]
fn test_sub_assign_number() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "x = 10\nx -= 3".to_string(),
        initial_state: state,
    });
    assert_eq!(
        out1.final_state.unwrap().0.get("x").unwrap().as_f64(),
        Some(7.0)
    );
}

#[test]
fn test_add_assign_array_push() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "list = [100]\nlist += 200".to_string(),
        initial_state: state,
    });
    let arr = out1
        .final_state
        .unwrap()
        .0
        .get("list")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[1].as_f64(), Some(200.0));
}

#[test]
fn test_add_assign_empty_array_push() {
    let state = State::new();
    let out = execute(ExecutionInput {
        script: "list = []\nlist += 1".to_string(),
        initial_state: state,
    });
    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);
    let arr = out
        .final_state
        .unwrap()
        .0
        .get("list")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0].as_f64(), Some(1.0));
}

#[test]
fn test_sub_assign_array_remove() {
    let state = State::new();
    let out1 = execute(ExecutionInput {
        script: "list = [1, 2, 3, 2]\nlist -= 2".to_string(),
        initial_state: state,
    });
    let arr = out1
        .final_state
        .unwrap()
        .0
        .get("list")
        .unwrap()
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0].as_f64(), Some(1.0));
    assert_eq!(arr[1].as_f64(), Some(3.0));
    assert_eq!(arr[2].as_f64(), Some(2.0)); // The last 2 remains
}

#[test]
fn test_ops_on_missing_path() {
    let state = State::new();
    let out = execute(ExecutionInput {
        script: "missing += 1".to_string(),
        initial_state: state,
    });
    assert!(out.error.is_some());
}
