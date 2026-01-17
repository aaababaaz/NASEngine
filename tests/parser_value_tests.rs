use nas_engine::ast::Value;
use nas_engine::parser::value_parser_for_test;
use chumsky::Parser;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

#[test]
fn test_parse_null() {
    let parser = value_parser_for_test();
    let result = parser.parse("null").into_output().unwrap();
    assert_eq!(result.value, Value::Null);
}

#[test]
fn test_parse_booleans() {
    let parser = value_parser_for_test();

    let result = parser.parse("true").into_output().unwrap();
    assert_eq!(result.value, Value::Bool(true));

    let result = parser.parse("false").into_output().unwrap();
    assert_eq!(result.value, Value::Bool(false));
}

#[test]
fn test_parse_numbers() {
    let parser = value_parser_for_test();

    let result = parser.parse("123").into_output().unwrap();
    match result.value {
        Value::Number(n) => assert_eq!(n, 123.0),
        _ => panic!("Expected number"),
    }

    let result = parser.parse("123.456").into_output().unwrap();
    match result.value {
        Value::Number(n) => assert_eq!(n, 123.456),
        _ => panic!("Expected number"),
    }
}

#[test]
fn test_parse_strings() {
    let parser = value_parser_for_test();

    // Basic
    let result = parser.parse("\"hello\"").into_output().unwrap();
    // Comparing Cow with string literal checks equality with &str or String
    assert_eq!(result.value, Value::String(Cow::Borrowed("hello")));

    // Single quoted
    let result = parser.parse("'hello'").into_output().unwrap();
    match result.value {
        Value::String(s) => assert_eq!(s, "hello"),
        _ => panic!("Expected string"),
    }

    // Escapes
    let result = parser.parse("\"line\\nbreak\"").into_output().unwrap();
    match result.value {
        Value::String(s) => assert_eq!(s, "line\nbreak"),
        _ => panic!("Expected string"),
    }
}

#[test]
fn test_parse_arrays() {
    let parser = value_parser_for_test();

    let result = parser.parse("[1, \"a\", true]").into_output().unwrap();
    match result.value {
        Value::Array(items) => {
            assert_eq!(items.len(), 3);
            assert!(matches!(items[0].value, Value::Number(_)));
            assert!(matches!(items[1].value, Value::String(_)));
            assert!(matches!(items[2].value, Value::Bool(true)));
        }
        _ => panic!("Expected array"),
    }
}

#[test]
fn test_parse_objects() {
    let parser = value_parser_for_test();

    // Basic
    let result = parser.parse("{\"key\": 123}").into_output().unwrap();
    match result.value {
        Value::Object(fields) => {
            assert_eq!(fields.len(), 1);
            assert_eq!(fields[0].0, "key");
            match fields[0].1.value {
                Value::Number(n) => assert_eq!(n, 123.0),
                _ => panic!("Expected number"),
            }
        }
        _ => panic!("Expected object"),
    }
}
        