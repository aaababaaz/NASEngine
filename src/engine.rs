//! NAS 引擎的核心执行逻辑。

use crate::ast::{Path, Statement, Value as AstValue};
use crate::error::{NasError, Result};
use serde_json::Value as JsonValue;

/// NAS 引擎，负责执行解析后的 AST。
pub struct NasEngine {
    /// 引擎的内部状态，即 `__nas__` 之外的根状态。
    state: JsonValue,
}

impl NasEngine {
    /// 创建一个具有新空状态的引擎实例。
    pub fn new() -> Self {
        Self {
            state: JsonValue::Object(serde_json::Map::new()),
        }
    }

    /// 获取当前状态的不可变引用。
    pub fn state(&self) -> &JsonValue {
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
                // 使用辅助函数将 AST 转换为 JSON 值
                let json_value = ast_value_to_json_value(value);
                self.set_at_path(path, json_value);
            }
            Statement::Add { path, value, .. } => {
                // TODO: 实现 `+=` 逻辑
                println!("提示: `+=` 逻辑尚未实现。路径: {:?}, 值: {:?}", path, value);
            }
            Statement::Subtract { path, value, .. } => {
                // TODO: 实现 `-=` 逻辑
                println!("提示: `-=` 逻辑尚未实现。路径: {:?}, 值: {:?}", path, value);
            }
            Statement::ContextBlock { path, statements, .. } => {
                // TODO: 实现上下文块逻辑，例如创建一个子状态
                println!("提示: 上下文块逻辑尚未实现。路径: {:?}", path);
                // 简单地递归执行内部语句，不处理路径前缀
                self.execute(statements)?;
            }
            Statement::Comment { .. } => {
                // 注释在执行阶段被忽略
            }
        }
        Ok(())
    }

    /// 在给定路径上设置一个值。如果路径中的中间对象不存在，则会自动创建。
    fn set_at_path(&mut self, path: &Path, new_value: JsonValue) {
        if path.is_empty() {
            self.state = new_value;
            return;
        }

        let mut current = &mut self.state;
        
        // 遍历除了最后一个键之外的所有键，以确保路径存在
        for key in &path[..path.len() - 1] {
            if !current.is_object() {
                *current = JsonValue::Object(serde_json::Map::new());
            }
            current = current
                .as_object_mut()
                .unwrap()
                .entry(key.clone())
                .or_insert_with(|| JsonValue::Object(serde_json::Map::new()));
        }
        
        // 获取最后一个键并设置值
        let final_key = path.last().unwrap();
        if let Some(obj) = current.as_object_mut() {
            obj.insert(final_key.clone(), new_value);
        }
    }
}

/// 辅助函数：将 AST 中的 `Value` 转换为引擎内部使用的 `JsonValue`。
fn ast_value_to_json_value(ast_val: &AstValue) -> JsonValue {
    match ast_val {
        AstValue::String(s) => JsonValue::String(s.clone()),
        AstValue::Number(n) => JsonValue::Number(serde_json::Number::from_f64(*n).unwrap()),
        AstValue::Boolean(b) => JsonValue::Bool(*b),
        AstValue::Null => JsonValue::Null,
    }
}
