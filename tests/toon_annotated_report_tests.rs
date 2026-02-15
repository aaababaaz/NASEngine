use nas_engine::{create_report, execute, ExecutionInput, State};

#[test]
fn test_toon_annotated_injects_schema_comments() {
    let script = r#"
__nas__.settings.report:
  format = "toon"
  annotate = true

__nas__.schema.角色.乌鸦.生命值.__attr.type = "number"
__nas__.schema.角色.乌鸦.生命值.__attr.description = "当前生命值"

角色.乌鸦.生命值 = 100
"#;

    let output = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let report = create_report(&output, script);

    assert!(report.contains("=== Current State ==="));
    assert!(report.contains("// 当前生命值"));
    assert!(report.contains("生命值: 100"));
}

