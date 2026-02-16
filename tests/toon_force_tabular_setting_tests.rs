use nas_engine::{create_report, execute, ExecutionInput, State};

#[test]
fn test_report_setting_force_tabular_arrays_can_be_disabled() {
    let script = r#"
__nas__.settings.report.format = "toon"
__nas__.settings.toon.force_tabular_arrays = false

__nas__.schema.npcs.__attr.type = "table"
__nas__.schema.npcs.__attr.fields_order = ["id","name"]

npcs = [{"id": 1}, {"name": "Bandit"}]
"#;

    let out = execute(ExecutionInput {
        script: script.trim().to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "unexpected error: {:?}", out.error);

    let report = create_report(&out, script.trim());
    assert!(report.contains("=== Current State ==="));
    assert!(report.contains("npcs[2]:"));
    assert!(report.contains("  - id: 1"));
    assert!(report.contains("  - name: Bandit"));
    assert!(!report.contains("npcs[2]{id,name}:"));
}
