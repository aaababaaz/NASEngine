use nas_engine::engine::NasEngine;
use nas_engine::parser::NasParser;
use pretty_assertions::assert_eq;

#[test]
fn test_schema_const_validation() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    // Use left-aligned string to avoid leading indentation tokens
    let script = "__nas__.schema.user:\n    ID.__attr.constraint = \"const\"\n";

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let script_init = "user.ID = 123";
    let ast_init = parser.parse(script_init).unwrap();
    engine.execute(&ast_init).unwrap();

    let script_mod = "user.ID = 456";
    let ast_mod = parser.parse(script_mod).unwrap();

    // Should fail because const
    assert!(engine.execute(&ast_mod).is_err());
}

#[test]
fn test_schema_type_validation() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = "__nas__.schema.user:\n    age.__attr.type = \"number\"\n";

    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let script_valid = "user.age = 10";
    let ast_valid = parser.parse(script_valid).unwrap();
    engine.execute(&ast_valid).unwrap();

    // Fail: string to number
    let script_fail = "user.age = \"ten\"";
    let ast_fail = parser.parse(script_fail).unwrap();
    assert!(engine.execute(&ast_fail).is_err());
}

#[test]
fn test_schema_structure_is_object() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let script = "__nas__.schema.data:\n    __attr.type = \"object\"\n";
    let ast = parser.parse(script).unwrap();
    engine.execute(&ast).unwrap();

    let script_val = "data.key = 1";
    let ast_val = parser.parse(script_val).unwrap();
    engine.execute(&ast_val).unwrap();
}
        