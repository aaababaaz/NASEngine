//! NAS (Natural Action Syntax) Engine
//!
//! 一个用于解析和执行自然动作语法的Rust库。

pub mod ast;
pub mod engine;
pub mod error;
pub mod lexer;
pub mod parser;
pub mod token;
pub mod value;
pub mod reporting;
pub mod toon;

// Re-export core items
pub use engine::{execute, ExecutionInput, ExecutionOutput, State, StateDiff, TraceEvent, ExecStep};
pub use parser::NasParser;
pub use value::Value;
pub use error::{NasError, ConstraintViolation, Evidence, SchemaType};
pub use reporting::create_report;
        