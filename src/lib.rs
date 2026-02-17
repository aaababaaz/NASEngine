//! NAS (Natural Action Syntax) Engine
//!
//! 一个用于解析和执行自然动作语法的Rust库。

pub mod ast;
pub mod engine;
pub mod error;
pub mod lexer;
pub mod nas_dump;
pub mod parser;
pub mod reporting;
pub mod token;
pub mod toon;
pub mod value;
pub mod version;

// Re-export core items
pub use engine::{
    execute, ExecStep, ExecutionInput, ExecutionOutput, State, StateDiff, TraceEvent,
};
pub use error::{ConstraintViolation, Evidence, NasError, SchemaType};
pub use parser::NasParser;
pub use reporting::create_report;
pub use value::Value;
