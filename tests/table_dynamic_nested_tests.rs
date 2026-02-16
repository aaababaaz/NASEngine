use nas_engine::{execute, ExecutionInput, State, TraceEvent};
use serde_json::Value as JsonValue;

#[test]
fn test_table_dynamic_column_created_on_assign() {
    let script = r#"
users = @TABLE{id, age}: [1, 20; 2, 40]
users[age>30].senior = true
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Unexpected error: {:?}",
        output.error
    );

    let state = output.final_state.expect("final_state should exist");
    let json = state.to_json();
    let users = json.get("users").expect("users missing");
    let rows = users.as_array().expect("users should be an array");
    assert_eq!(rows.len(), 2);
    let row0 = rows[0].as_object().expect("row0 not object");
    let row1 = rows[1].as_object().expect("row1 not object");
    assert!(row0.get("senior").is_none(), "row0 senior should be absent");
    assert_eq!(row1.get("senior"), Some(&JsonValue::Bool(true)));
}

#[test]
fn test_table_dynamic_column_warning_setting() {
    let script = r#"
__nas__.settings.table.warn_dynamic_column = true
users = @TABLE{id, age}: [1, 20]
users[id=1].newcol = 1
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Unexpected error: {:?}",
        output.error
    );

    let warned = output.trace.iter().any(|e| {
        matches!(
            e,
            TraceEvent::Warning(msg, _, _) if msg.contains("Dynamic column created")
        )
    });
    assert!(warned, "Expected a warning for dynamic column creation");
}

#[test]
fn test_table_deep_update_in_object_cell() {
    let script = r#"
mem = @TABLE{key, meta}: ["npc:guard", {"source":"dm","confidence":0.8}]
mem[key="npc:guard"].meta.confidence = 0.9
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(
        output.error.is_none(),
        "Unexpected error: {:?}",
        output.error
    );

    let state = output.final_state.expect("final_state should exist");
    let json = state.to_json();
    let mem = json.get("mem").expect("mem missing");
    let rows = mem.as_array().expect("mem should be an array");
    let row0 = rows[0].as_object().expect("row0 not object");
    let meta = row0
        .get("meta")
        .and_then(|v| v.as_object())
        .expect("meta not object");
    assert_eq!(meta.get("source").and_then(|v| v.as_str()), Some("dm"));
    assert_eq!(meta.get("confidence").and_then(|v| v.as_f64()), Some(0.9));
}

#[test]
fn test_table_nested_table_condition_update() {
    let script = r#"
npcs = @TABLE{id, loot}: [1, @TABLE{item, qty}: ["Potion", 2; "Sword", 1];]
npcs[id=1].loot[item="Potion"].qty += 1
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(
        output.error.is_none(),
        "Unexpected error: {:?}",
        output.error
    );

    let state = output.final_state.expect("final_state should exist");
    let json = state.to_json();
    let npcs = json.get("npcs").expect("npcs missing");
    let rows = npcs.as_array().expect("npcs should be an array");
    let row0 = rows[0].as_object().expect("row0 not object");
    let loot = row0.get("loot").expect("loot missing");
    let loot_rows = loot.as_array().expect("loot should be an array");
    let potion_row = loot_rows[0].as_object().expect("potion row not object");
    assert_eq!(
        potion_row.get("item").and_then(|v| v.as_str()),
        Some("Potion")
    );
    assert_eq!(potion_row.get("qty").and_then(|v| v.as_f64()), Some(3.0));
}

#[test]
fn test_nested_condition_zero_match_skips_validation_errors() {
    let script = r#"
__nas__.schema.npcs.__attr.type = "table"
__nas__.schema.npcs.loot.__attr.type = "table"
__nas__.schema.npcs.loot.qty.__attr.type = "number"

npcs = @TABLE{id, loot}: [1, @TABLE{item, qty}: ["Sword", 1];]
npcs[id=1].loot[item="Potion"].qty = "bad"
x = 1
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    assert!(
        output.error.is_none(),
        "Expected no error because inner condition matches 0 rows. Got: {:?}",
        output.error
    );
    let state = output.final_state.expect("final_state should exist");
    assert_eq!(state.to_json().get("x").and_then(|v| v.as_f64()), Some(1.0));

    let warned = output.trace.iter().any(|e| {
        matches!(
            e,
            TraceEvent::Warning(msg, _, _) if msg.contains("Table condition matched 0 rows")
        )
    });
    assert!(
        warned,
        "Expected a warning for 0-match nested table operation"
    );
}
