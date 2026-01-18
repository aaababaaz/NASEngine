//! NAS 引擎的核心执行逻辑。
//! 支持 Rich Error Reporting。

use crate::ast::{AssignOp, Path, PathSegment, Spanned, Statement};
use crate::error::{NasError, Result};
use serde_json::Value as JsonValue;
use ariadne::{Report, ReportKind, Label, Source, Color};

pub struct NasEngine {
    state: JsonValue,
}

impl NasEngine {
    pub fn new() -> Self {
        Self {
            state: JsonValue::Object(serde_json::Map::new()),
        }
    }

    pub fn state(&self) -> &JsonValue {
        &self.state
    }

    fn seg_str(seg: &PathSegment<'_>) -> String {
        match seg {
            PathSegment::Ident(s) | PathSegment::Quoted(s) | PathSegment::Bracketed(s) => s.to_string(),
            PathSegment::Index(i) => i.to_string(),
        }
    }

    pub fn execute<'a>(&mut self, statements: &[Spanned<Statement<'a>>]) -> Result<()> {
        let mut context_stack = Vec::new();
        self.execute_block(statements, &mut context_stack, "")
    }

    pub fn execute_with_source<'a>(&mut self, statements: &[Spanned<Statement<'a>>], source: &str) -> Result<()> {
        let mut context_stack = Vec::new();
        self.execute_block(statements, &mut context_stack, source)
    }

    fn execute_block<'a>(
        &mut self,
        statements: &[Spanned<Statement<'a>>],
        context: &mut Vec<PathSegment<'a>>,
        source: &str,
    ) -> Result<()> {
        for (i, stmt) in statements.iter().enumerate() {
            let res = match &stmt.value {
                Statement::Assignment { path, op, value, .. } => {
                    let json_val = self.ast_value_to_json(&value.value);
                    let full_path = self.resolve_full_path(context, &path.value);

                    if self.is_attr_access(&full_path) && !self.is_schema_def(&full_path) {
                         Err(self.runtime_error("Invalid access: __attr is reserved for schema definition", stmt.span, source))
                    } else {
                        // Validation logic
                        match op {
                            AssignOp::Assign => {
                                self.validate_write(&full_path, &json_val, stmt.span, source)?;
                                self.exec_assign(&full_path, json_val)
                            },
                            AssignOp::AddAssign => {
                                self.validate_const(&full_path, stmt.span, source)?;
                                self.exec_add_assign(&full_path, json_val)
                            },
                            AssignOp::SubAssign => {
                                self.validate_const(&full_path, stmt.span, source)?;
                                self.exec_sub_assign(&full_path, json_val)
                            },
                        }.map_err(|e| self.enrich_error(e, stmt.span, source))
                    }
                }
                Statement::Block { path, statements, .. } => {
                    let original_len = context.len();
                    context.extend(path.value.segments.iter().map(|s| s.value.clone()));
                    let r = self.execute_block(statements, context, source);
                    context.truncate(original_len);
                    r
                }
                Statement::Comment(_) => Ok(()),
            };

            if let Err(e) = res {
                return Err(self.format_report(i, stmt, e, source));
            }
        }
        Ok(())
    }

    fn validate_write<'a>(&self, path: &[PathSegment<'a>], value: &JsonValue, span: crate::ast::Span, source: &str) -> Result<()> {
        if self.is_schema_def(path) { return Ok(()); } // No validation for schema definition

        self.validate_const(path, span, source)?;

        if let Some(schema_node) = self.get_schema_node(path) {
            if let Some(attr) = schema_node.get("__attr") {
                // Type Check
                if let Some(type_val) = attr.get("type").and_then(|v| v.as_str()) {
                    if type_val != "any" && !value.is_null() {
                        let valid = match type_val {
                            "string" => value.is_string(),
                            "number" => value.is_number(),
                            "boolean" => value.is_boolean(),
                            "array" => value.is_array(),
                            "object" => value.is_object(),
                            _ => true,
                        };
                        if !valid {
                            return Err(self.runtime_error(format!("Type mismatch: expected {}, got {:?}", type_val, value), span, source));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn validate_const<'a>(&self, path: &[PathSegment<'a>], span: crate::ast::Span, source: &str) -> Result<()> {
        if let Some(schema_node) = self.get_schema_node(path) {
            if let Some(attr) = schema_node.get("__attr") {
                if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                    if constraint.contains("const") {
                        // Check if value already exists
                        if self.get_path_val(path).is_some() {
                            return Err(self.runtime_error("Cannot modify const field", span, source));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    // Get schema definition for a data path
    // Maps data path `user.items[0]` to schema path `__nas__.schema.user.items[0]` (or fallback)
    fn get_schema_node<'a>(&self, path: &[PathSegment<'a>]) -> Option<&JsonValue> {
        // Construct schema path prefix
        let mut cursor = match self.state.get("__nas__").and_then(|v| v.get("schema")) {
            Some(v) => v,
            None => return None,
        };

        for segment in path {
            let next = match segment {
                PathSegment::Index(i) => {
                    // Try exact index, then [0]
                    cursor.get(i.to_string())
                        .or_else(|| cursor.get("0"))
                },
                _ => cursor.get(Self::seg_str(segment)),
            };

            match next {
                Some(v) => cursor = v,
                None => return None, // Strict schema path matching? Or allow implicit? NAS allows implicit.
            }
        }
        Some(cursor)
    }

    fn get_path_val<'a>(&self, path: &[PathSegment<'a>]) -> Option<&JsonValue> {
        let mut current = &self.state;
        for segment in path {
            current = match segment {
                PathSegment::Index(i) => current.as_array()?.get(*i)?,
                _ => current.as_object()?.get(&Self::seg_str(segment))?,
            }
        }
        Some(current)
    }

    fn format_report<'a>(&self, line_idx: usize, stmt: &Spanned<Statement<'a>>, error: NasError, source: &str) -> NasError {
        if source.is_empty() { return error; }

        let span = std::ops::Range { start: stmt.span.start, end: stmt.span.end };
        let mut buffer = Vec::new();

        Report::build(ReportKind::Error, "script.nas", span.start)
            .with_message(format!("Execution failed at statement {}", line_idx + 1))
            .with_label(
                Label::new(("script.nas", span))
                    .with_message(format!("{}", error))
                    .with_color(Color::Red),
            )
            .finish()
            .write(("script.nas", Source::from(source)), &mut buffer)
            .unwrap();

        let report = String::from_utf8_lossy(&buffer).to_string();
        let state_dump = serde_json::to_string_pretty(&self.state).unwrap_or_default();

        NasError::RuntimeError(format!(
            "=== NAS Execution: Partial Success ===\n\n{}\n\n=== Current State (after partial execution) ===\n{}\n",
            report, state_dump
        ))
    }

    fn runtime_error(&self, msg: impl Into<String>, _span: crate::ast::Span, _source: &str) -> NasError {
        NasError::RuntimeError(msg.into())
    }

    fn enrich_error(&self, err: NasError, _span: crate::ast::Span, _source: &str) -> NasError {
        err
    }

    fn is_attr_access<'a>(&self, segments: &[PathSegment<'a>]) -> bool {
        segments.iter().any(|s| Self::seg_str(s) == "__attr")
    }

    fn is_schema_def<'a>(&self, segments: &[PathSegment<'a>]) -> bool {
        segments.first().map(|s| Self::seg_str(s) == "__nas__").unwrap_or(false)
    }

    fn exec_assign<'a>(&mut self, segments: &[PathSegment<'a>], value: JsonValue) -> Result<()> {
        if value.is_null() {
            return self.delete_at_path(segments);
        }
        self.set_create_path(segments, value);
        Ok(())
    }

    fn exec_add_assign<'a>(&mut self, segments: &[PathSegment<'a>], rhs: JsonValue) -> Result<()> {
        let target = self.get_mut_path(segments).ok_or_else(|| {
            NasError::RuntimeError(format!("Path not found for +="))
        })?;

        match target {
            JsonValue::Number(n) => {
                if let JsonValue::Number(rhs_n) = rhs {
                    let res = n.as_f64().unwrap_or(0.0) + rhs_n.as_f64().unwrap_or(0.0);
                    *target = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
                } else {
                    return Err(NasError::RuntimeError(format!("Type mismatch: Cannot add {:?} to number", rhs)));
                }
            }
            JsonValue::Array(arr) => {
                if !rhs.is_null() {
                    arr.push(rhs);
                }
            }
            _ => return Err(NasError::RuntimeError(format!("+= target must be number or array"))),
        }
        Ok(())
    }

    fn exec_sub_assign<'a>(&mut self, segments: &[PathSegment<'a>], rhs: JsonValue) -> Result<()> {
        let target = self.get_mut_path(segments).ok_or_else(|| {
            NasError::RuntimeError(format!("Path not found for -="))
        })?;

        match target {
            JsonValue::Number(n) => {
                if let JsonValue::Number(rhs_n) = rhs {
                    let res = n.as_f64().unwrap_or(0.0) - rhs_n.as_f64().unwrap_or(0.0);
                    *target = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
                } else {
                    return Err(NasError::RuntimeError(format!("Type mismatch: Cannot subtract {:?} from number", rhs)));
                }
            }
            JsonValue::Array(arr) => {
                if !rhs.is_null() {
                    if let Some(pos) = arr.iter().position(|x| x == &rhs) {
                        arr.remove(pos);
                    }
                }
            }
            _ => return Err(NasError::RuntimeError(format!("-= target must be number or array"))),
        }
        Ok(())
    }

    fn set_create_path<'a>(&mut self, segments: &[PathSegment<'a>], new_value: JsonValue) {
        if segments.is_empty() { self.state = new_value; return; }
        let mut current = &mut self.state;
        for (idx, segment) in segments.iter().enumerate().take(segments.len() - 1) {
            let next_segment = &segments[idx + 1];
            let next_is_index = matches!(next_segment, PathSegment::Index(_));
            match segment {
                PathSegment::Index(idx_val) => {
                    if !current.is_array() { *current = JsonValue::Array(vec![]); }
                    let arr = current.as_array_mut().unwrap();
                    if *idx_val >= arr.len() { arr.resize(*idx_val + 1, JsonValue::Null); }
                    current = &mut arr[*idx_val];
                }
                key_seg => {
                    let key = Self::seg_str(key_seg);
                    if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
                    let obj = current.as_object_mut().unwrap();
                    current = obj.entry(key).or_insert_with(|| {
                        if next_is_index { JsonValue::Array(vec![]) } else { JsonValue::Object(serde_json::Map::new()) }
                    });
                }
            }
        }
        let last = segments.last().unwrap();
        match last {
            PathSegment::Index(idx_val) => {
                if !current.is_array() { *current = JsonValue::Array(vec![]); }
                let arr = current.as_array_mut().unwrap();
                if *idx_val >= arr.len() { arr.resize(*idx_val + 1, JsonValue::Null); }
                arr[*idx_val] = new_value;
            }
            key_seg => {
                let key = Self::seg_str(key_seg);
                if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
                current.as_object_mut().unwrap().insert(key, new_value);
            }
        }
    }

    fn delete_at_path<'a>(&mut self, segments: &[PathSegment<'a>]) -> Result<()> {
        if segments.is_empty() { self.state = JsonValue::Null; return Ok(()); }
        let mut current = &mut self.state;
        for segment in &segments[..segments.len()-1] {
            let next_val = match segment {
                PathSegment::Index(i) => match current { JsonValue::Array(arr) => arr.get_mut(*i), _ => None },
                key_seg => match current { JsonValue::Object(map) => map.get_mut(&Self::seg_str(key_seg)), _ => None },
            };
            if let Some(v) = next_val { current = v; } else { return Ok(()); }
            if current.is_null() { return Ok(()); }
        }
        let last = segments.last().unwrap();
        match last {
            PathSegment::Index(idx_val) => {
                if let JsonValue::Array(arr) = current { if *idx_val < arr.len() { arr.remove(*idx_val); } }
            },
            key_seg => {
                if let JsonValue::Object(map) = current { map.remove(&Self::seg_str(key_seg)); }
            }
        }
        Ok(())
    }

    fn get_mut_path<'b, 'a>(&'b mut self, segments: &[PathSegment<'a>]) -> Option<&'b mut JsonValue> {
        let mut current = &mut self.state;
        for segment in segments {
            let next = match segment {
                PathSegment::Index(i) => current.as_array_mut()?.get_mut(*i)?,
                key_seg => current.as_object_mut()?.get_mut(&Self::seg_str(key_seg))?,
            };
            current = next;
        }
        Some(current)
    }

    fn resolve_full_path<'a>(&self, context: &[PathSegment<'a>], local_path: &Path<'a>) -> Vec<PathSegment<'a>> {
        let mut full = Vec::with_capacity(context.len() + local_path.segments.len());
        full.extend_from_slice(context);
        full.extend(local_path.segments.iter().map(|s| s.value.clone()));
        full
    }

    fn ast_value_to_json<'a>(&self, val: &crate::ast::Value<'a>) -> JsonValue {
        match val {
            crate::ast::Value::Null => JsonValue::Null,
            crate::ast::Value::Bool(b) => JsonValue::Bool(*b),
            crate::ast::Value::Number(n) => serde_json::Number::from_f64(*n).map(JsonValue::Number).unwrap_or(JsonValue::Null),
            crate::ast::Value::String(s) => JsonValue::String(s.to_string()),
            crate::ast::Value::Array(arr) => JsonValue::Array(arr.iter().map(|v| self.ast_value_to_json(&v.value)).collect()),
            crate::ast::Value::Object(obj) => {
                let mut map = serde_json::Map::new();
                for (k, v) in obj { map.insert(k.to_string(), self.ast_value_to_json(&v.value)); }
                JsonValue::Object(map)
            }
        }
    }
}
        