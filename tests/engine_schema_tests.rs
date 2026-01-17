use nas_engine::engine::NasEngine;
use nas_engine::parser::NasParser;

#[test]
fn test_schema_const_validation() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    // Define strict schema: 'ver' is const
    let schema = r#"
    __nas__.schema.sys:
        ver.__attr.constraint = "const"
        ver.__attr.type = "number"
    "#;
    engine.execute(&parser.parse(schema).unwrap()).unwrap();

    // Initial set allowed
    engine.execute(&parser.parse("sys.ver = 1").unwrap()).unwrap();

    // Second set blocked
    let res = engine.execute(&parser.parse("sys.ver = 2").unwrap());
    assert!(res.is_err(), "Modification of const value should fail");

    // Check value unchanged
    let val = engine.state().get("sys").unwrap().get("ver").unwrap().as_f64();
    assert_eq!(val, Some(1.0));
}

#[test]
fn test_schema_type_validation() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let schema = r#"
    __nas__.schema.count.__attr.type = "number"
    "#;
    engine.execute(&parser.parse(schema).unwrap()).unwrap();

    // Valid assignment
    assert!(engine.execute(&parser.parse("count = 10").unwrap()).is_ok());

    // Invalid assignment (string to number)
    let res = engine.execute(&parser.parse("count = 'lots'").unwrap());
    assert!(res.is_err(), "Type mismatch should fail");
}

#[test]
fn test_schema_structure_is_object() {
    // Verify that defining schema using [0] creates Object keys in __nas__ space
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = r#"
    __nas__.schema.list[0].__attr.type = "any"
    "#;
    engine.execute(&parser.parse(script).unwrap()).unwrap();

    let state = engine.state();
    // __nas__ -> schema -> list -> "0" -> __attr
    let list_node = state.get("__nas__").unwrap()
        .get("schema").unwrap()
        .get("list").unwrap();

    assert!(list_node.is_object(), "Schema node should be Object even if created via index syntax");
    assert!(list_node.get("0").is_some(), "Index '0' should be mapped to Key '0'");
}
        