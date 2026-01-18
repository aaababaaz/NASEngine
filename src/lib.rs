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

// 重新导出核心组件，方便库的使用者
pub use engine::NasEngine;
pub use parser::NasParser;
pub use value::Value;
        