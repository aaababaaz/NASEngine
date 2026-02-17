use nas_engine::{
    create_report, execute,
    nas_dump::{NasDumpOptions, NasFormatter},
    reporting::state_to_jsonc,
    toon::{ToonFormatter, ToonOptions},
    version, ExecutionInput, State, Value,
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn execute_nas(script: &str, state_json: &str) -> String {
    // For better error messages in the console
    #[cfg(feature = "console_error_panic_hook")]
    console_error_panic_hook::set_once();

    let initial_state_json: serde_json::Value =
        serde_json::from_str(state_json).unwrap_or_else(|_| serde_json::json!({}));
    // Value wraps serde_json::Value, State wraps Value
    let initial_state = State(Value(initial_state_json));

    let input = ExecutionInput {
        script: script.to_string(),
        initial_state,
    };

    let output = execute(input);

    let report = create_report(&output, script);

    let formatted_state = {
        let state = &output.final_state;

        // Retrieve schema + settings for formatting if available.
        let full_json = state.to_full_json();
        let nas = full_json.get("__nas__");
        let schema = nas.and_then(|v| v.get("schema"));
        let settings = nas.and_then(|v| v.get("settings"));
        let report = settings.and_then(|s| s.get("report"));
        let toon = settings.and_then(|s| s.get("toon"));

        let output_format = report
            .and_then(|r| r.get("format"))
            .and_then(|v| v.as_str())
            .unwrap_or("jsonc");
        let annotate = report
            .and_then(|r| r.get("annotate"))
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let force_tabular_arrays = toon
            .and_then(|t| t.get("force_tabular_arrays"))
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        if output_format == "toon" {
            ToonFormatter::format_with_schema_options(
                &state.to_json(),
                schema,
                ToonOptions {
                    annotate,
                    force_tabular_arrays,
                },
            )
        } else if output_format == "nas" {
            NasFormatter::format_with_schema_options(
                &state.to_json(),
                schema,
                NasDumpOptions {
                    annotate,
                    ..NasDumpOptions::default()
                },
            )
        } else {
            // Default JSONC
            state_to_jsonc(&state.to_json(), schema, 0)
        }
    };

    // --- Step-by-step serialization for debugging ---

    let serializable_diff = output.diff.map(|diff| {
        serde_json::json!({
            "added": diff.added.into_iter().map(|(p, v)| (p.to_string(), v.0)).collect::<serde_json::Map<String, serde_json::Value>>(),
            "removed": diff.removed.into_iter().map(|(p, v)| (p.to_string(), v.0)).collect::<serde_json::Map<String, serde_json::Value>>(),
            "modified": diff.modified.into_iter().map(|(p, v)| (p.to_string(), serde_json::to_value((v.0.0, v.1.0)).unwrap())).collect::<serde_json::Map<String, serde_json::Value>>(),
        })
    });

    let result = serde_json::json!({
        "engine": {
            "name": version::ENGINE_NAME,
            "version": version::ENGINE_VERSION,
            "git_sha": version::GIT_SHA,
            "git_describe": version::GIT_DESCRIBE,
            "git_dirty": version::git_is_dirty(),
            "build_id": version::BUILD_ID,
        },
        "final_state": output.final_state.to_full_json(),
        "diff": serializable_diff,
        "error": output.error,
        "formatted_state": formatted_state,
        "report": report,
    });

    serde_json::to_string(&result)
        .unwrap_or_else(|e| serde_json::json!({ "serialization_error": e.to_string() }).to_string())
}

// A simple test to ensure the wasm module can be built and works.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_execution() {
        let script = r#"
a.b = 10
a.c = "hello"
"#;
        let initial_state = "{}";
        let result_json = execute_nas(script, initial_state);

        let result_value: serde_json::Value = serde_json::from_str(&result_json).unwrap();

        // Check for absence of errors
        assert!(
            result_value["error"].is_null(),
            "Execution should not produce an error. Got: {:?}",
            result_value["error"]
        );
        assert!(
            result_value.get("serialization_error").is_none(),
            "Serialization should not fail."
        );

        // Check the raw final state
        let final_state = result_value
            .get("final_state")
            .expect("final_state should exist");
        assert_eq!(final_state["a"]["b"].as_f64(), Some(10.0));
        assert_eq!(final_state["a"]["c"].as_str(), Some("hello"));

        // Check that a diff was produced
        assert!(
            result_value["diff"].is_object(),
            "A diff object should be present."
        );

        // Check that a formatted state string was produced
        assert!(
            result_value["formatted_state"].is_string(),
            "A formatted_state string should be present."
        );

        // Check that a report string was produced
        assert!(
            result_value["report"].is_string(),
            "A report string should be present."
        );
    }

    #[test]
    fn test_sequential_execution() {
        // Step 1: Create initial state
        let script1 = "a.b = 10";
        let initial_state1 = "{}";
        let result_json1 = execute_nas(script1, initial_state1);
        let result_value1: serde_json::Value = serde_json::from_str(&result_json1).unwrap();

        assert!(result_value1["error"].is_null());
        let final_state1 = result_value1.get("final_state").unwrap();
        assert_eq!(final_state1["a"]["b"].as_f64(), Some(10.0));

        // Prepare for Step 2
        let initial_state2 = final_state1.to_string();
        let script2 = "a.b += 5";

        // Step 2: Update the state
        let result_json2 = execute_nas(script2, &initial_state2);
        let result_value2: serde_json::Value = serde_json::from_str(&result_json2).unwrap();

        assert!(result_value2["error"].is_null());
        let final_state2 = result_value2.get("final_state").unwrap();
        assert_eq!(final_state2["a"]["b"].as_f64(), Some(15.0));

        // Check the diff for the second operation
        let diff2 = result_value2.get("diff").unwrap();
        let modified_val = &diff2["modified"]["a.b"];
        assert_eq!(modified_val[0].as_f64(), Some(10.0));
        assert_eq!(modified_val[1].as_f64(), Some(15.0));
    }

    #[test]
    fn test_schema_persistence() {
        // Step 1: Define a schema and initialize state
        let script1 = r#"
__nas__.schema.user:
    name.__attr.constraint = "required"
    name.__attr.type = "string"
    age.__attr.type = "number"

user.name = "Echo"
"#;
        let initial_state1 = "{}";
        let result_json1 = execute_nas(script1, initial_state1);
        let result_value1: serde_json::Value = serde_json::from_str(&result_json1).unwrap();

        assert!(
            result_value1["error"].is_null(),
            "Step 1 should not produce an error."
        );
        let final_state1 = result_value1
            .get("final_state")
            .expect("Step 1 should have a final_state.");

        // Verify state and schema persistence
        assert_eq!(final_state1["user"]["name"].as_str(), Some("Echo"));
        // __nas__ is part of the root Value, not a separate peer.
        let user_obj = final_state1.get("user").unwrap();
        assert!(
            user_obj.get("__nas__").is_none(),
            "Schema info should not be inside the user object directly."
        );
        assert!(
            final_state1.get("__nas__").is_some(),
            "Schema information should be persisted at the root in '__nas__'."
        );

        // Prepare for Step 2
        let initial_state2 = final_state1.to_string();
        let script2 = "user.name = null"; // Attempt to violate the schema constraint

        // Step 2: Execute a script that should fail based on the persisted schema
        let result_json2 = execute_nas(script2, &initial_state2);
        let result_value2: serde_json::Value = serde_json::from_str(&result_json2).unwrap();

        assert!(
            result_value2["error"].is_object(),
            "Step 2 should produce a schema violation error."
        );
    }

    #[test]
    fn test_formatted_state_respects_report_format_toon() {
        let script = r#"
__nas__.settings.report.format = "toon"

foo = 1
"#;
        let initial_state = "{}";
        let result_json = execute_nas(script, initial_state);
        let result_value: serde_json::Value = serde_json::from_str(&result_json).unwrap();

        let formatted = result_value["formatted_state"]
            .as_str()
            .expect("formatted_state should be a string");
        assert!(
            formatted.contains("foo: 1"),
            "expected TOON formatted state, got: {:?}",
            formatted
        );
    }
}
