//! NAS 引擎的核心执行逻辑。
//! v1.3 Refactor: 增加 Schema 验证 (Const, Type) 与元数据隔离处理。

use crate::ast::{AssignOp, Path, PathSegment, Spanned, Statement};
use crate::error::{NasError, Result};
use serde_json::Value as JsonValue;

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

    pub fn execute<'a>(&mut self, statements: &[Spanned<Statement<'a>>]) -> Result<()> {
        let mut context_stack = Vec::new();
        self.execute_block(statements, &mut context_stack)
    }

    fn execute_block<'a>(
        &mut self,
        statements: &[Spanned<Statement<'a>>],
        context: &mut Vec<PathSegment<'a>>
    ) -> Result<()> {
        for stmt in statements {
            match &stmt.value {
                Statement::Assignment { path, op, value, .. } => {
                    let json_val = self.ast_value_to_json(&value.value);
                    let full_path = self.resolve_full_path(context, &path.value);

                    // Skip validation for meta-operations (__nas__)
                    let is_meta = full_path.first().map_or(false, |s|
                        matches!(s, PathSegment::Ident(name) if name == "__nas__")
                    );

                    if !is_meta {
                        // Validate before Action
                        self.validate_operation(&full_path, op, &json_val)?;
                    }

                    match op {
                        AssignOp::Assign => self.exec_assign(&full_path, json_val)?,
                        AssignOp::AddAssign => self.exec_add_assign(&full_path, json_val)?,
                        AssignOp::SubAssign => self.exec_sub_assign(&full_path, json_val)?,
                    }
                }
                Statement::Block { path, statements, .. } => {
                    let original_len = context.len();
                    context.extend(path.value.segments.iter().map(|s| s.value.clone()));
                    self.execute_block(statements, context)?;
                    context.truncate(original_len);
                }
                Statement::Comment(_) => {}
            }
        }
        Ok(())
    }

    // --- Validation ---

    fn validate_operation<'a>(&self, path: &[PathSegment<'a>], op: &AssignOp, value: &JsonValue) -> Result<()> {
        let attr = self.resolve_schema_attr(path);

        if let Some(attr) = attr {
            // Check Const
            if let Some(constraint) = attr.get("constraint").and_then(|v| v.as_str()) {
                if constraint.contains("const") {
                    // If target exists, modification is forbidden
                    if self.path_exists(path) {
                        return Err(NasError::RuntimeError(format!("Const violation: cannot modify frozen path {:?}", path)));
                    }
                }
            }

            // Check Type (Only for Assign for now, +=/-= handle their own types logic)
            if let AssignOp::Assign = op {
                if !value.is_null() { // null is delete, ignore type
                    if let Some(type_name) = attr.get("type").and_then(|v| v.as_str()) {
                        let ok = match type_name {
                            "string" => value.is_string(),
                            "number" => value.is_number(),
                            "boolean" => value.is_boolean(),
                            "array" => value.is_array(),
                            "object" => value.is_object(),
                            "any" => true,
                            _ => true,
                        };
                        if !ok {
                            return Err(NasError::RuntimeError(format!("Type mismatch: expected {}, got {:?}", type_name, value)));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn path_exists<'a>(&self, segments: &[PathSegment<'a>]) -> bool {
        let mut current = &self.state;
        for segment in segments {
            current = match segment {
                PathSegment::Index(i) => match current.as_array() {
                    Some(arr) => arr.get(*i).unwrap_or(&JsonValue::Null),
                    None => return false,
                },
                key_seg => match current.as_object() {
                    Some(map) => map.get(&Self::seg_str(key_seg)).unwrap_or(&JsonValue::Null),
                    None => return false,
                }
            };
            if current.is_null() { return false; }
        }
        true
    }

    // Resolve schema: path -> __nas__.schema.path.__attr
    fn resolve_schema_attr<'a>(&self, path: &[PathSegment<'a>]) -> Option<&JsonValue> {
        // Construct schema path: __nas__, schema, [segments...], __attr
        // NOTE: Schema tree uses Object structure, so Index segments map to Key "idx"
        let mut current = &self.state;

        // Root navigation
        current = current.get("__nas__")?.get("schema")?;

        // Traversal
        for segment in path {
            // In Schema Tree, everything is Key.
            let key = Self::seg_str(segment);
            // TODO: Fallback to "0" logic? e.g. if path is items[5], check items.5, if missing check items.0?
            // For this basic impl, we check strict path.
            current = current.get(&key)?;
        }

        current.get("__attr")
    }

    // --- Core Operations ---

    fn exec_assign<'a>(&mut self, segments: &[PathSegment<'a>], value: JsonValue) -> Result<()> {
        if value.is_null() {
            return self.delete_at_path(segments);
        }
        self.set_create_path(segments, value);
        Ok(())
    }

    fn exec_add_assign<'a>(&mut self, segments: &[PathSegment<'a>], rhs: JsonValue) -> Result<()> {
        let target = self.get_mut_path(segments).ok_or_else(|| {
            NasError::RuntimeError(format!("Path not found for +=: {:?}", segments))
        })?;

        match target {
            JsonValue::Number(n) => {
                if let JsonValue::Number(rhs_n) = rhs {
                    let res = n.as_f64().unwrap_or(0.0) + rhs_n.as_f64().unwrap_or(0.0);
                    *target = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
                } else {
                    return Err(NasError::RuntimeError(format!("+= mismatch: expected number, got {:?}", rhs)));
                }
            }
            JsonValue::Array(arr) => {
                if !rhs.is_null() {
                    arr.push(rhs);
                }
            }
            _ => return Err(NasError::RuntimeError(format!("+= target must be number or array, got {:?}", target))),
        }
        Ok(())
    }

    fn exec_sub_assign<'a>(&mut self, segments: &[PathSegment<'a>], rhs: JsonValue) -> Result<()> {
        let target = self.get_mut_path(segments).ok_or_else(|| {
            NasError::RuntimeError(format!("Path not found for -=: {:?}", segments))
        })?;

        match target {
            JsonValue::Number(n) => {
                if let JsonValue::Number(rhs_n) = rhs {
                    let res = n.as_f64().unwrap_or(0.0) - rhs_n.as_f64().unwrap_or(0.0);
                    *target = serde_json::Number::from_f64(res).map(JsonValue::Number).unwrap_or(JsonValue::Null);
                } else {
                    return Err(NasError::RuntimeError(format!("-= mismatch: expected number, got {:?}", rhs)));
                }
            }
            JsonValue::Array(arr) => {
                if !rhs.is_null() {
                    if let Some(pos) = arr.iter().position(|x| x == &rhs) {
                        arr.remove(pos);
                    }
                }
            }
            _ => return Err(NasError::RuntimeError(format!("-= target must be number or array, got {:?}", target))),
        }
        Ok(())
    }

    // --- Traversals ---

    fn set_create_path<'a>(&mut self, segments: &[PathSegment<'a>], new_value: JsonValue) {
        if segments.is_empty() { self.state = new_value; return; }

        let is_meta = segments.first().map_or(false, |s| matches!(s, PathSegment::Ident(n) if n == "__nas__"));

        let mut current = &mut self.state;
        for (idx, segment) in segments.iter().enumerate().take(segments.len() - 1) {
            let next_segment = &segments[idx + 1];
            let next_is_index = matches!(next_segment, PathSegment::Index(_));

            match segment {
                PathSegment::Index(idx_val) => {
                    // Meta space rule: Always Object
                    if is_meta {
                        if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
                        let key = idx_val.to_string(); // Force index as key
                        let obj = current.as_object_mut().unwrap();
                        current = obj.entry(key).or_insert_with(|| JsonValue::Object(serde_json::Map::new()));
                    } else {
                        if !current.is_array() { *current = JsonValue::Array(vec![]); }
                        let arr = current.as_array_mut().unwrap();
                        if *idx_val >= arr.len() { arr.resize(*idx_val + 1, JsonValue::Null); }
                        current = &mut arr[*idx_val];
                    }
                }
                key_seg => {
                    let key = Self::seg_str(key_seg);
                    if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
                    let obj = current.as_object_mut().unwrap();
                    current = obj.entry(key).or_insert_with(|| {
                        // If meta, force object even if next is index
                        if next_is_index && !is_meta { JsonValue::Array(vec![]) } else { JsonValue::Object(serde_json::Map::new()) }
                    });
                }
            }
        }

        let last = segments.last().unwrap();
        match last {
            PathSegment::Index(idx_val) => {
                if is_meta {
                    if !current.is_object() { *current = JsonValue::Object(serde_json::Map::new()); }
                    let key = idx_val.to_string();
                    current.as_object_mut().unwrap().insert(key, new_value);
                } else {
                    if !current.is_array() { *current = JsonValue::Array(vec![]); }
                    let arr = current.as_array_mut().unwrap();
                    if *idx_val >= arr.len() { arr.resize(*idx_val + 1, JsonValue::Null); }
                    arr[*idx_val] = new_value;
                }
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

    // --- Util ---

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

    fn seg_str<'a>(seg: &PathSegment<'a>) -> String {
        match seg {
            PathSegment::Ident(s) | PathSegment::Quoted(s) | PathSegment::Bracketed(s) => s.to_string(),
            PathSegment::Index(i) => i.to_string(),
        }
    }
}
        