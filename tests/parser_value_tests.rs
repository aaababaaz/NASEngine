use nas_engine::ast::Value;
use nas_engine::parser::test_parse_value;
use pretty_assertions::assert_eq;

#[test]
fn test_parse_simple_values() {
    assert_eq!(test_parse_value("null").unwrap().value, Value::Null);
    assert_eq!(test_parse_value("true").unwrap().value, Value::Bool(true));
    match test_parse_value("123").unwrap().value {
        Value::Number(n) => assert_eq!(n, 123.0),
        _ => panic!(),
    }
    match test_parse_value("-123.45").unwrap().value {
        Value::Number(n) => assert_eq!(n, -123.45),
        _ => panic!(),
    }
    match test_parse_value("\"hello\"").unwrap().value {
        Value::String(s) => assert_eq!(s, "hello"),
        _ => panic!(),
    }
}

#[test]
fn test_parse_array() {
    let res = test_parse_value("[1, 2, 3]").unwrap();
    match res.value {
        Value::Array(v) => assert_eq!(v.len(), 3),
        _ => panic!(),
    }
}

#[test]
fn test_parse_object() {
    let res = test_parse_value("{\"k\": \"v\"}").unwrap();
    match res.value {
        Value::Object(v) => assert_eq!(v.len(), 1),
        _ => panic!(),
    }
}
        