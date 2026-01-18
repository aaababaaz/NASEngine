//! 定义 NAS 引擎使用的错误类型。

use thiserror::Error;

/// 引擎可能产生的所有错误的类型。
#[derive(Debug, Error)]
pub enum NasError {
    /// 在解析阶段发生的错误。
    #[error("解析错误:\n{0}")]
    ParseError(String),

    /// 在执行脚本期间发生的错误。
    #[error("{0}")]
    RuntimeError(String),
}

/// 引擎操作的通用结果类型。
pub type Result<T> = std::result::Result<T, NasError>;
        