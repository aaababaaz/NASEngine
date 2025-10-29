//! NAS 引擎的核心执行逻辑。

use crate::ast::Statement;
use crate::error::Result; // 移除未使用的 NasError
use crate::value::Value as EngineValue;

/// NAS 引擎，负责执行解析后的 AST。
pub struct NasEngine {
    /// 引擎的内部状态，即 `__nas__` 之外的根状态。
    state: EngineValue,
}

impl NasEngine {
    /// 创建一个具有新空状态的引擎实例。
    pub fn new() -> Self {
        Self {
            state: EngineValue::object(),
        }
    }

    /// 获取当前状态的不可变引用。
    pub fn state(&self) -> &EngineValue {
        &self.state
    }

    /// 执行一系列 NAS 语句。
    pub fn execute(&mut self, statements: &[Statement]) -> Result<()> {
        for stmt in statements {
            self.execute_statement(stmt)?;
        }
        Ok(())
    }

    /// 执行单个语句。
    fn execute_statement(&mut self, statement: &Statement) -> Result<()> {
        match statement {
            Statement::Assignment { path, value, .. } => {
                // TODO: 将 AST::Value 转换为 Engine::Value
                let engine_value = ast_value_to_engine_value(value);
                self.state.set_path(path, engine_value);
            }
            Statement::Add { path, value, .. } => {
                // TODO: 实现 `+=` 逻辑
                println!("提示: `+=` 逻辑尚未实现。路径: {}, 值: {:?}", path, value);
            }
            Statement::Subtract { path, value, .. } => {
                // TODO: 实现 `-=` 逻辑
                println!("提示: `-=` 逻辑尚未实现。路径: {}, 值: {:?}", path, value);
            }
            Statement::ContextBlock { path, statements, .. } => {
                // TODO: 实现上下文块逻辑，例如创建一个子状态
                println!("提示: 上下文块逻辑尚未实现。路径: {}", path);
                // 简单地递归执行内部语句，不处理路径前缀
                self.execute(statements)?;
            }
            Statement::Comment { .. } => {
                // 注释在执行阶段被忽略
            }
        }
        Ok(())
    }
}

/// 辅助函数：将 AST 中的 `Value` 转换为引擎内部使用的 `Value`。
fn ast_value_to_engine_value(ast_val: &crate::ast::Value) -> EngineValue {
    match ast_val {
        crate::ast::Value::String(s) => EngineValue(serde_json::Value::String(s.clone())),
        crate::ast::Value::Number(n) => EngineValue(serde_json::Value::Number(serde_json::Number::from_f64(*n).unwrap())),
        crate::ast::Value::Boolean(b) => EngineValue(serde_json::Value::Bool(*b)),
        crate::ast::Value::Null => EngineValue(serde_json::Value::Null),
    }
}
