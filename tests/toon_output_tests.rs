use nas_engine::toon::ToonFormatter;
use nas_engine::toon::ToonOptions;
use serde_json::json;

#[test]
fn test_toon_formatter_simple() {
    let v = json!({ "key": "value" });
    let output = ToonFormatter::format(&v);
    assert_eq!(output, "key: value");
}

#[test]
fn test_toon_formatter_nested() {
    let v = json!({
        "user": {
            "name": "Alice",
            "age": 30
        }
    });
    // Keys sorted alphabetically (age, name) due to serde_json default map
    // NAS requires encounter order, but for test generation here we check existence/structure.
    // Ideally use preserved order.
    // Output:
    // user:
    //   age: 30
    //   name: Alice

    let output = ToonFormatter::format(&v);
    assert!(output.contains("user:\n"));
    assert!(output.contains("  name: Alice"));
    assert!(output.contains("  age: 30"));
}

#[test]
fn test_toon_formatter_table() {
    // Array-of-objects should be rendered as TOON tabular array
    let v = json!({
        "npcs": [
            {"id": 1, "name": "Guard"},
            {"id": 2, "name": "Bandit"}
        ]
    });

    let output = ToonFormatter::format(&v);

    // npcs[2]{id,name}:
    //   1,Guard
    //   2,Bandit

    let expected = "npcs[2]{id,name}:\n  1,Guard\n  2,Bandit";
    assert_eq!(output, expected);
}

#[test]
fn test_toon_formatter_table_prefers_schema_field_order() {
    let v = json!({
        "npcs": [
            {"name": "Guard", "id": 1},
            {"name": "Bandit", "id": 2}
        ]
    });
    let schema = json!({
        "npcs": {
            "__attr": {
                "type": "table",
                "fields_order": ["id", "name"]
            }
        }
    });

    let output = ToonFormatter::format_with_schema(&v, Some(&schema));
    let expected = "npcs[2]{id,name}:\n  1,Guard\n  2,Bandit";
    assert_eq!(output, expected);
}

#[test]
fn test_toon_formatter_table_schema_tabularizes_sparse_rows() {
    let v = json!({
        "npcs": [
            {"id": 1},
            {"name": "Bandit"}
        ]
    });
    let schema = json!({
        "npcs": {
            "__attr": {
                "type": "table",
                "fields_order": ["id", "name"]
            }
        }
    });

    let output = ToonFormatter::format_with_schema(&v, Some(&schema));
    let expected = "npcs[2]{id,name}:\n  1,null\n  null,Bandit";
    assert_eq!(output, expected);
}

#[test]
fn test_toon_formatter_table_schema_force_tabular_disabled_falls_back_to_list_items() {
    let v = json!({
        "npcs": [
            {"id": 1},
            {"name": "Bandit"}
        ]
    });
    let schema = json!({
        "npcs": {
            "__attr": {
                "type": "table",
                "fields_order": ["id", "name"]
            }
        }
    });

    let output = ToonFormatter::format_with_schema_options(
        &v,
        Some(&schema),
        ToonOptions {
            annotate: false,
            force_tabular_arrays: false,
        },
    );
    let expected = "npcs[2]:\n  - id: 1\n  - name: Bandit";
    assert_eq!(output, expected);
}

#[test]
fn test_toon_formatter_array_inline() {
    let v = json!({ "list": [1, 2, 3] });
    let output = ToonFormatter::format(&v);
    assert_eq!(output, "list[3]: 1,2,3");
}

#[test]
fn test_toon_formatter_array_expanded() {
    let v = json!({ "list": [{"a": 1}, {"b": 2}] });
    let output = ToonFormatter::format(&v);
    // list[2]:
    //   - a: 1
    //   - b: 2
    // Or if first key inline logic applied:

    assert!(output.contains("list[2]:\n"));
    assert!(output.contains("  - a: 1"));
    assert!(output.contains("  - b: 2"));
}

#[test]
fn test_toon_quoting() {
    let v = json!({ "key": "value,with,commas" });
    let output = ToonFormatter::format(&v);
    assert_eq!(output, r#"key: "value,with,commas""#);

    let v2 = json!({ "key": "normal" });
    let output2 = ToonFormatter::format(&v2);
    assert_eq!(output2, "key: normal");
}
