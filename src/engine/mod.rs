//! NAS 引擎的核心无状态执行逻辑。

mod diff;
mod exec;
mod ops;
mod path;
mod schema;
mod table;
mod util;

pub use diff::StateDiff;

use crate::error::{ConstraintViolation, NasError};
use crate::value::Value;
use serde_json::Value as JsonValue;

#[derive(Debug, Clone, PartialEq)]
pub struct TableRowChange {
    pub row_index: usize,
    pub after_row: serde_json::Map<String, JsonValue>,
    pub old_target: JsonValue,
    pub new_target: JsonValue,
    pub created: bool,
    pub type_change: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableOpSummary {
    pub hit: usize,
    pub target_path: String,
    pub changed_rows: Vec<TableRowChange>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct State(pub Value);

impl State {
    pub fn new() -> Self {
        State(Value::object())
    }

    pub fn to_json(&self) -> JsonValue {
        let mut v = self.0 .0.clone();
        if let Some(obj) = v.as_object_mut() {
            obj.remove("__nas__");
        }
        v
    }

    pub fn to_full_json(&self) -> JsonValue {
        self.0 .0.clone()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExecStep {
    pub line: usize,
    pub path: String, // Full path
    pub code: String,
    pub old_val: String,
    pub new_val: String,
    pub comment: Option<String>,
    pub table: Option<TableOpSummary>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TraceEvent {
    Success(ExecStep),
    Failure(ConstraintViolation),
    Warning(String, usize, String),
}

#[derive(Debug)]
pub struct ExecutionInput {
    pub script: String,
    pub initial_state: State,
}

#[derive(Debug)]
pub struct ExecutionOutput {
    pub final_state: State,
    pub error: Option<NasError>,
    pub diff: Option<StateDiff>,
    pub trace: Vec<TraceEvent>,
}

pub fn execute(input: ExecutionInput) -> ExecutionOutput {
    exec::execute_internal(input)
}
