use nas_engine::nas_dump::NasFormatter;
use nas_engine::{create_report, execute, ExecutionInput, State};

#[test]
fn test_report_format_nas_renders_current_state_as_executable_nas() {
    let script = r#"
__nas__.settings.report.format = "nas"

foo = 1
bar.baz = "hi"
list = [1, 2, 3]
"#;

    let out = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out.error.is_none(), "Unexpected error: {:?}", out.error);

    let report = create_report(&out, script);
    assert!(report.contains("=== Current State ==="));
    assert!(report.contains("foo = 1"), "expected NAS dump in report");
    assert!(report.contains("bar:"), "expected object block output");
    assert!(
        report.contains("baz = \"hi\""),
        "expected nested assignment"
    );
}

#[test]
fn test_nas_dump_roundtrip_recreates_state() {
    let script = r#"
角色:
  "雪 莱菜":
    生命值 = 100
    等级 = 5

items:
  0 = "Sword"
  1 = "Shield"

npcs:
  0:
    id = 1
    name = "Guard"
    hp = 100
  1:
    id = 2
    name = "Bandit"
    hp = 80
"#;

    let out1 = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out1.error.is_none(), "Unexpected error: {:?}", out1.error);

    let state1 = out1.final_state.to_json();
    let dump = NasFormatter::format(&state1);

    let out2 = execute(ExecutionInput {
        script: dump,
        initial_state: State::new(),
    });
    assert!(out2.error.is_none(), "Unexpected error: {:?}", out2.error);

    assert_eq!(out2.final_state.to_json(), state1);
}

#[test]
fn test_nas_dump_quotes_unsafe_keys() {
    let script = r##"
"null" = 1
"0" = 2
"a b" = 3
"x.y" = 4
"#hash" = 5
"//slash" = 6
"emoji🔥" = 7

obj:
  "0" = 1
  "a b" = 2

arr:
  0:
    "a b" = 1
    "##;

    let out1 = execute(ExecutionInput {
        script: script.to_string(),
        initial_state: State::new(),
    });
    assert!(out1.error.is_none(), "Unexpected error: {:?}", out1.error);

    let state1 = out1.final_state.to_json();
    let dump = NasFormatter::format(&state1);

    // Ensure the dumper itself quotes tricky root keys.
    assert!(dump.contains("\"null\""));
    assert!(dump.contains("\"0\""));
    assert!(dump.contains("\"a b\""));
    assert!(dump.contains("\"x.y\""));
    assert!(dump.contains("\"#hash\""));
    assert!(dump.contains("\"//slash\""));
    assert!(dump.contains("emoji🔥"));

    let out2 = execute(ExecutionInput {
        script: dump,
        initial_state: State::new(),
    });
    assert!(out2.error.is_none(), "Unexpected error: {:?}", out2.error);
    assert_eq!(out2.final_state.to_json(), state1);
}
