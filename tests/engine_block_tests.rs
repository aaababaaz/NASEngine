use nas_engine::engine::NasEngine;
use nas_engine::parser::NasParser;
use serde_json::Value as JsonValue;

#[test]
fn test_block_execution_structure() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = r#"
    role:
        name = "Warrior"
        stats:
            hp = 100
            mp = 50
    "#;

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let state = engine.state();

    // Verify root.role.name
    let role = state.get("role").unwrap();
    assert_eq!(role.get("name").unwrap(), &JsonValue::String("Warrior".to_string()));

    // Verify root.role.stats.hp
    let stats = role.get("stats").unwrap();
    assert_eq!(stats.get("hp").unwrap().as_f64().unwrap(), 100.0);
    assert_eq!(stats.get("mp").unwrap().as_f64().unwrap(), 50.0);
}

#[test]
fn test_block_array_interaction() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    // Verify blocks work with array indices
    let script = r#"
    items[0]:
        id = "sword"
        damage = 10
    "#;

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let state = engine.state();
    let items = state.get("items").unwrap().as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].get("id").unwrap(), "sword");
    assert_eq!(items[0].get("damage").unwrap().as_f64().unwrap(), 10.0);
}
        