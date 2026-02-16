use nas_engine::{execute, ExecutionInput, State};

#[test]
fn test_rhs_path_expression_in_assignment_has_friendly_parse_error() {
    let script = r#"角色列表.风见琉璃 = 角色列表.默认
当前角色ID = "风见琉璃"
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let err = out.error.expect("expected parse error");
    assert_eq!(err.violations.len(), 1);
    let v = &err.violations[0];

    let msg = v.context.to_string();
    assert!(
        msg.contains("Right-hand side of `=` must be a literal value"),
        "unexpected error: {}",
        msg
    );

    assert_eq!(
        v.source_line.as_deref(),
        Some("角色列表.风见琉璃 = 角色列表.默认")
    );
    assert_eq!(v.location.line, 1);
}

#[test]
fn test_rhs_path_expression_reports_correct_line_with_leading_comments() {
    let script = r#"// 初始化角色：将默认模板重命名为风见琉璃
角色列表.风见琉璃 = 角色列表.默认
角色列表.默认 = null
当前角色ID = "风见琉璃"
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });

    let err = out.error.expect("expected parse error");
    assert_eq!(err.violations.len(), 1);
    let v = &err.violations[0];
    assert_eq!(
        v.source_line.as_deref(),
        Some("角色列表.风见琉璃 = 角色列表.默认")
    );
    assert_eq!(v.location.line, 2);
}
