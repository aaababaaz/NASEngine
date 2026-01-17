//! 测试引擎的赋值、删除、运算逻辑 (Engine V1.3 Semantics)

use nas_engine::engine::NasEngine;
use nas_engine::parser::NasParser;

#[test]
fn test_assignment_basics() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    let ast = parser.parse("x = 10").unwrap();
    engine.execute(&ast).unwrap();
    assert_eq!(engine.state().get("x").unwrap().as_f64(), Some(10.0));

    let ast = parser.parse("x = 20").unwrap();
    engine.execute(&ast).unwrap();
    assert_eq!(engine.state().get("x").unwrap().as_f64(), Some(20.0));
}

#[test]
fn test_assignment_deletion() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    engine.execute(&parser.parse("obj.field = 1").unwrap()).unwrap();
    assert!(engine.state().get("obj").unwrap().get("field").is_some());

    engine.execute(&parser.parse("obj.field = null").unwrap()).unwrap();
    assert!(engine.state().get("obj").unwrap().as_object().unwrap().get("field").is_none());
}

#[test]
fn test_array_squeeze_deletion() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    engine.execute(&parser.parse("arr = [1, 2, 3]").unwrap()).unwrap();
    engine.execute(&parser.parse("arr[1] = null").unwrap()).unwrap();

    let arr = engine.state().get("arr").unwrap().as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0].as_f64(), Some(1.0));
    assert_eq!(arr[1].as_f64(), Some(3.0));
}

#[test]
fn test_add_assign_number() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    engine.execute(&parser.parse("x = 10").unwrap()).unwrap();
    engine.execute(&parser.parse("x += 5").unwrap()).unwrap();

    assert_eq!(engine.state().get("x").unwrap().as_f64(), Some(15.0));
}

#[test]
fn test_sub_assign_number() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    engine.execute(&parser.parse("x = 10").unwrap()).unwrap();
    engine.execute(&parser.parse("x -= 3").unwrap()).unwrap();

    assert_eq!(engine.state().get("x").unwrap().as_f64(), Some(7.0));
}

#[test]
fn test_add_assign_array_push() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    engine.execute(&parser.parse("list = [100]").unwrap()).unwrap();
    engine.execute(&parser.parse("list += 200").unwrap()).unwrap();

    let arr = engine.state().get("list").unwrap().as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[1].as_f64(), Some(200.0));
}

#[test]
fn test_sub_assign_array_remove() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();

    engine.execute(&parser.parse("list = [1, 2, 3, 2]").unwrap()).unwrap();
    engine.execute(&parser.parse("list -= 2").unwrap()).unwrap();

    let arr = engine.state().get("list").unwrap().as_array().unwrap();
    assert_eq!(arr.len(), 3);
    assert_eq!(arr[0].as_f64(), Some(1.0));
    assert_eq!(arr[1].as_f64(), Some(3.0));
    assert_eq!(arr[2].as_f64(), Some(2.0));
}

#[test]
fn test_ops_on_missing_path() {
    let mut engine = NasEngine::new();
    let parser = NasParser::new();
    let result = engine.execute(&parser.parse("missing += 1").unwrap());
    assert!(result.is_err());
}
        