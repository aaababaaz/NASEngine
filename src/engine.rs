//! NAS 引擎的核心执行逻辑。

use crate::ast::{PathSegment, Statement};
use crate::error::Result;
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

    /// ��行单个语句。
    fn execute_statement(&mut self, statement: &Statement) -> Result<()> {
        match statement {
            Statement::Assignment { path, value, .. } => {
                // TODO: 实现赋值逻辑。
                // 这需要将 AST 中的 `Value` 转换为 `serde_json::Value`。
                // 转换逻辑应该与将来为 `ast::Value` 实现的 `Into<serde_json::Value>` trait 一致。
                println!("提示: 赋值逻辑尚未实现。路径: {:?}, 值: {:?}", path, value);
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
    #[allow(dead_code)] // 暂时允许此未使用代码，因为实现被标记为 TODO
    fn set_at_path(&mut self, path: &crate::ast::Path, new_value: JsonValue) {
        // 修复: 从 `path` 元组中解构出 `segments` 和 `_span`
        let (segments, _span) = path;

        if segments.is_empty() {
            self.state = new_value;
            return;
        }

        let mut current = &mut self.state;
        
        // 遍历除了最后一个键之外的所有键，以确保路径存在
        // 修复: 遍历 `segments` 而不是 `path`
        for segment in &segments[..segments.len() - 1] {
            // 修复: 使用 `segment.0` 获取 `PathSegment` 中的 `String`
            let key = &segment.0;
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
        // 修复: 使用 `segments.last().unwrap().0` 获取最后一个段的 `String`
        let final_key = &segments.last().unwrap().0;
        if let Some(obj) = current.as_object_mut() {
            obj.insert(final_key.clone(), new_value);
        }
    }
}
