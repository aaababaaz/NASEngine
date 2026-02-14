use chumsky::span::SimpleSpan;
use nas_engine::ast::{AssignOp, Path, PathSegment, Spanned, Statement, Value};
use nas_engine::lexer::{lex, Token};
use nas_engine::parser::parse;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

// Helper to create dummy spanned
fn s<T>(value: T) -> Spanned<T> {
    Spanned::new(value, SimpleSpan::new(0, 0))
}

// Helper to create Spanned<Path> from string
fn p(path_str: &str) -> Spanned<Path<'_>> {
    let segments = path_str
        .split('.')
        .map(|part| {
            if part.ends_with(']') && part.contains('[') {
                let parts: Vec<&str> = part.split('[').collect();
                let name = parts[0];
                let idx = parts[1].trim_end_matches(']').parse::<usize>().unwrap();
                vec![
                    s(PathSegment::Ident(Cow::Owned(name.to_string()))),
                    s(PathSegment::Index(idx)),
                ]
            } else {
                vec![s(PathSegment::Ident(Cow::Owned(part.to_string())))]
            }
        })
        .flatten()
        .collect();
    s(Path {
        absolute: false,
        segments,
    })
}

// Strip spans helpers (Copied from complete_tdd_tests for isolation)
fn strip_spans_from_value(value: &Value) -> Value<'static> {
    match value {
        Value::Null => Value::Null,
        Value::Bool(b) => Value::Bool(*b),
        Value::Number(n) => Value::Number(*n),
        Value::String(s) => Value::String(Cow::Owned(s.to_string())),
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| Spanned::new(strip_spans_from_value(&v.value), SimpleSpan::new(0, 0)))
                .collect(),
        ),
        Value::Object(obj) => Value::Object(
            obj.iter()
                .map(|(k, v)| {
                    (
                        Cow::Owned(k.to_string()),
                        Spanned::new(strip_spans_from_value(&v.value), SimpleSpan::new(0, 0)),
                    )
                })
                .collect(),
        ),
        Value::Table { fields, rows } => Value::Table {
            fields: fields.iter().map(|f| Cow::Owned(f.to_string())).collect(),
            rows: rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|v| {
                            Spanned::new(strip_spans_from_value(&v.value), SimpleSpan::new(0, 0))
                        })
                        .collect()
                })
                .collect(),
        },
    }
}

fn strip_spans_from_path(path: &Path) -> Path<'static> {
    let segments = path
        .segments
        .iter()
        .map(|seg| {
            let value = match &seg.value {
                PathSegment::Ident(s) => PathSegment::Ident(Cow::Owned(s.to_string())),
                PathSegment::Quoted(s) => PathSegment::Quoted(Cow::Owned(s.to_string())),
                PathSegment::Index(i) => PathSegment::Index(*i),
                PathSegment::Bracketed(s) => PathSegment::Bracketed(Cow::Owned(s.to_string())),
                PathSegment::Condition(_) => panic!("Not supported in parser test helper yet"),
            };
            Spanned::new(value, SimpleSpan::new(0, 0))
        })
        .collect();
    Path {
        absolute: path.absolute,
        segments,
    }
}

#[test]
fn parser_should_handle_basic_assignments() {
    let source = "a = 1\nb.c += \"hello\"\nd[0] -= null";
    let expected_tokens = vec![
        Token::Ident("a".to_string().into()),
        Token::Assign,
        Token::Num("1".to_string()),
        Token::Newline,
        Token::Ident("b".to_string().into()),
        Token::Dot,
        Token::Ident("c".to_string().into()),
        Token::AddAssign,
        Token::Str("hello".to_string().into()),
        Token::Newline,
        Token::Ident("d".to_string().into()),
        Token::LBracket,
        Token::Num("0".to_string()),
        Token::RBracket,
        Token::SubAssign,
        Token::Null,
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).unwrap();
    assert_eq!(statements.len(), 3);

    let expected_stmt1 = Statement::Assignment {
        path: p("a"),
        op: AssignOp::Assign,
        value: s(Value::Number(1.0)),
        comment: None,
    };

    match (&statements[0].value, &expected_stmt1) {
        (
            Statement::Assignment {
                path: p1,
                value: v1,
                op: o1,
                ..
            },
            Statement::Assignment {
                path: p2,
                value: v2,
                op: o2,
                ..
            },
        ) => {
            assert_eq!(
                strip_spans_from_path(&p1.value),
                strip_spans_from_path(&p2.value)
            );
            assert_eq!(
                strip_spans_from_value(&v1.value),
                strip_spans_from_value(&v2.value)
            );
            assert_eq!(o1, o2);
        }
        _ => panic!("Mismatch"),
    }
}

#[test]
fn parser_should_handle_simple_context_block() {
    let source = "user.profile:\n  name = \"Echo\"\n  level = 99";

    let expected_tokens = vec![
        Token::Ident("user".to_string().into()),
        Token::Dot,
        Token::Ident("profile".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("name".to_string().into()),
        Token::Assign,
        Token::Str("Echo".to_string().into()),
        Token::Newline,
        Token::Ident("level".to_string().into()),
        Token::Assign,
        Token::Num("99".to_string()),
        Token::Newline,
        Token::Dedent(0),
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).unwrap();
    assert_eq!(statements.len(), 1);
}

#[test]
fn parser_should_handle_simplest_context_block() {
    let source = "a:\n  b = 1";

    let expected_tokens = vec![
        Token::Ident("a".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("b".to_string().into()),
        Token::Assign,
        Token::Num("1".to_string()),
        Token::Newline,
        Token::Dedent(0),
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).unwrap();
    assert_eq!(statements.len(), 1);
}

#[test]
fn parser_should_handle_nested_context_blocks() {
    let source = r#"
a:
  b = 1
  c:
    d = 2
e = 3
    "#;

    let expected_tokens = vec![
        Token::Ident("a".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(2),
        Token::Ident("b".to_string().into()),
        Token::Assign,
        Token::Num("1".to_string()),
        Token::Newline,
        Token::Ident("c".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(4),
        Token::Ident("d".to_string().into()),
        Token::Assign,
        Token::Num("2".to_string()),
        Token::Newline,
        Token::Dedent(2),
        Token::Dedent(0),
        Token::Ident("e".to_string().into()),
        Token::Assign,
        Token::Num("3".to_string()),
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).unwrap();
    assert_eq!(statements.len(), 2);
}

#[test]
fn parser_should_handle_complex_context_blocks_with_errors() {
    let source = r#"
a:  // aasde
    b.d:
        a = 123
        b = "asd"
        c:
          a = "abcd"

        ccdd = "ass"

    accc = "absf"

    e.f.g:
      aww = 25535
      y = "gg"

    ccc = "sss"

b = 2

c.d:
    ok = "asd"
    kk:
        cc = 123

        ee = 456
    ccc = "abc"

g = "aeedd"
    "#;

    let expected_tokens = vec![
        Token::Ident("a".to_string().into()),
        Token::Colon,
        Token::Comment(" aasde".to_string().into()),
        Token::Newline,
        Token::Indent(4),
        Token::Ident("b".to_string().into()),
        Token::Dot,
        Token::Ident("d".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(8),
        Token::Ident("a".to_string().into()),
        Token::Assign,
        Token::Num("123".to_string()),
        Token::Newline,
        Token::Ident("b".to_string().into()),
        Token::Assign,
        Token::Str("asd".to_string().into()),
        Token::Newline,
        Token::Ident("c".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(10),
        Token::Ident("a".to_string().into()),
        Token::Assign,
        Token::Str("abcd".to_string().into()),
        Token::Newline,
        Token::Dedent(8),
        Token::Ident("ccdd".to_string().into()),
        Token::Assign,
        Token::Str("ass".to_string().into()),
        Token::Newline,
        Token::Dedent(4),
        Token::Ident("accc".to_string().into()),
        Token::Assign,
        Token::Str("absf".to_string().into()),
        Token::Newline,
        Token::Ident("e".to_string().into()),
        Token::Dot,
        Token::Ident("f".to_string().into()),
        Token::Dot,
        Token::Ident("g".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(6),
        Token::Ident("aww".to_string().into()),
        Token::Assign,
        Token::Num("25535".to_string()),
        Token::Newline,
        Token::Ident("y".to_string().into()),
        Token::Assign,
        Token::Str("gg".to_string().into()),
        Token::Newline,
        Token::Dedent(4),
        Token::Ident("ccc".to_string().into()),
        Token::Assign,
        Token::Str("sss".to_string().into()),
        Token::Newline,
        Token::Dedent(0),
        Token::Ident("b".to_string().into()),
        Token::Assign,
        Token::Num("2".to_string()),
        Token::Newline,
        Token::Ident("c".to_string().into()),
        Token::Dot,
        Token::Ident("d".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(4),
        Token::Ident("ok".to_string().into()),
        Token::Assign,
        Token::Str("asd".to_string().into()),
        Token::Newline,
        Token::Ident("kk".to_string().into()),
        Token::Colon,
        Token::Newline,
        Token::Indent(8),
        Token::Ident("cc".to_string().into()),
        Token::Assign,
        Token::Num("123".to_string()),
        Token::Newline,
        Token::Ident("ee".to_string().into()),
        Token::Assign,
        Token::Num("456".to_string()),
        Token::Newline,
        Token::Dedent(4),
        Token::Ident("ccc".to_string().into()),
        Token::Assign,
        Token::Str("abc".to_string().into()),
        Token::Newline,
        Token::Dedent(0),
        Token::Ident("g".to_string().into()),
        Token::Assign,
        Token::Str("aeedd".to_string().into()),
        Token::Newline,
        Token::Eof,
    ];

    let tokens = lex(source)
        .unwrap()
        .into_iter()
        .map(|(t, _)| t)
        .collect::<Vec<_>>();
    assert_eq!(tokens, expected_tokens);

    let statements = parse(source).expect("Should parse");
    // Rough structure check
    assert_eq!(statements.len(), 4);
}
