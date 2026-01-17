use nas_engine::engine::NasEngine;
use nas_engine::parser::NasParser;
use serde_json::Value as JsonValue;

#[test]
fn test_engine_object_assignment() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let ast = parser.parse("user.name = \"Alice\"").unwrap();
    engine.execute(&ast).unwrap();

    let state = engine.state();
    assert!(state.is_object());
    assert_eq!(state.get("user").unwrap().get("name").unwrap(), &JsonValue::String("Alice".to_string()));
}

#[test]
fn test_engine_array_assignment_and_structure() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    // Use left-aligned string to avoid indentation mismatch due to trim()
    let script = "
items[0] = \"Sword\"
items[1] = \"Shield\"
";

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let state = engine.state();
    let items = state.get("items").expect("items should exist");

    assert!(items.is_array(), "Items should be a JSON Array, found: {:?}", items);

    let arr = items.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0], JsonValue::String("Sword".to_string()));
    assert_eq!(arr[1], JsonValue::String("Shield".to_string()));
}

#[test]
fn test_engine_nested_array_assignment() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = "matrix[0].val = 100";

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let state = engine.state();
    let matrix = state.get("matrix").unwrap().as_array().unwrap();
    assert_eq!(matrix.len(), 1);

    let el = &matrix[0];
    assert!(el.is_object());
    assert_eq!(el.get("val").unwrap().as_f64().unwrap(), 100.0);
}

#[test]
fn test_engine_array_dot_syntax() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = "scores.0 = 99";

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let state = engine.state();
    let scores = state.get("scores").unwrap().as_array().unwrap();
    assert_eq!(scores[0].as_f64().unwrap(), 99.0);
}
        