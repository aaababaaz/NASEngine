use crate::ast::{Path, PathSegment, Span};
use crate::error::{ConstraintViolation, Context, Evidence, Location, NasError, SchemaType};
use crate::value::Value;
use ariadne::Source;
use serde_json::Value as JsonValue;

use super::State;

pub(super) fn resolve_full_path<'a>(
    context: &[PathSegment<'a>],
    local_path: &Path<'a>,
) -> Vec<PathSegment<'a>> {
    let mut full = Vec::with_capacity(context.len() + local_path.segments.len());
    full.extend_from_slice(context);
    full.extend(local_path.segments.iter().map(|s| s.value.clone()));
    full
}

pub(super) fn seg_str(seg: &PathSegment) -> String {
    match seg {
        PathSegment::Ident(s) | PathSegment::Quoted(s) | PathSegment::Bracketed(s) => s.to_string(),
        PathSegment::Index(i) => i.to_string(),
        PathSegment::Condition(c) => format!("{:?}", c),
    }
}

pub(super) fn path_to_string(path: &[PathSegment]) -> String {
    path.iter().map(seg_str).collect::<Vec<_>>().join(".")
}

pub(super) fn span_to_loc(span: Span, source: &Source<&str>) -> Location {
    let (line, col) = source
        .get_byte_line(span.start)
        .and_then(|(line_obj, l, c)| {
            let line_text = source.get_line_text(line_obj)?;
            let c = line_text[..c.min(line_text.len())].chars().count();
            Some((l + 1, c + 1))
        })
        .unwrap_or((0, 0));
    Location {
        line,
        column: col,
        offset: span.start,
    }
}

pub(super) fn get_path_val<'a>(state: &'a State, path: &[PathSegment]) -> Option<&'a JsonValue> {
    let mut current = &state.0 .0;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array()?.get(*i)?,
            _ => current.as_object()?.get(&seg_str(segment))?,
        };
    }
    Some(current)
}

pub(super) fn get_mut_path<'a>(
    state: &'a mut State,
    path: &[PathSegment],
) -> Option<&'a mut JsonValue> {
    let mut current = &mut state.0 .0;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array_mut()?.get_mut(*i)?,
            _ => current.as_object_mut()?.get_mut(&seg_str(segment))?,
        };
    }
    Some(current)
}

pub(super) fn get_val_in_json<'a>(
    root: &'a JsonValue,
    path: &[PathSegment],
) -> Option<&'a JsonValue> {
    let mut current = root;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array()?.get(*i)?,
            _ => current.as_object()?.get(&seg_str(segment))?,
        };
    }
    Some(current)
}

pub(super) fn get_mut_val_in_json<'a>(
    root: &'a mut JsonValue,
    path: &[PathSegment],
) -> Option<&'a mut JsonValue> {
    let mut current = root;
    for segment in path {
        if let PathSegment::Condition(_) = segment {
            return None;
        }
        current = match segment {
            PathSegment::Index(i) => current.as_array_mut()?.get_mut(*i)?,
            _ => current.as_object_mut()?.get_mut(&seg_str(segment))?,
        };
    }
    Some(current)
}

pub(super) fn set_create_path(
    root: &mut JsonValue,
    path: &[PathSegment],
    value: JsonValue,
    span: Span,
    source: &Source<&str>,
) -> Result<(), NasError> {
    if path.is_empty() {
        *root = value;
        return Ok(());
    }
    let mut current = root;
    for (idx, segment) in path.iter().enumerate().take(path.len() - 1) {
        if let PathSegment::Condition(_) = segment {
            return Ok(());
        }

        let next_segment = &path[idx + 1];
        let next_is_index = matches!(next_segment, PathSegment::Index(_));
        match segment {
            PathSegment::Index(idx_val) => {
                if current.is_null() {
                    *current = JsonValue::Array(vec![]);
                } else if !current.is_array() {
                    return Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Type(SchemaType::Array),
                        found: Evidence::Value(Value(current.clone())),
                        context: Context::Execution("Path Type Conflict".to_string()),
                        location: span_to_loc(span, source),
                        source_line: None,
                        current_context: None,
                    }));
                }
                let arr = current.as_array_mut().unwrap();
                if *idx_val >= arr.len() {
                    arr.resize(*idx_val + 1, JsonValue::Null);
                }
                current = &mut arr[*idx_val];
            }
            key_seg => {
                let key = seg_str(key_seg);
                if current.is_null() {
                    *current = JsonValue::Object(serde_json::Map::new());
                } else if !current.is_object() {
                    return Err(NasError::single(ConstraintViolation {
                        expected: Evidence::Type(SchemaType::Object),
                        found: Evidence::Value(Value(current.clone())),
                        context: Context::Execution("Path Type Conflict".to_string()),
                        location: span_to_loc(span, source),
                        source_line: None,
                        current_context: None,
                    }));
                }
                let obj = current.as_object_mut().unwrap();
                current = obj.entry(key).or_insert_with(|| {
                    if next_is_index {
                        JsonValue::Array(vec![])
                    } else {
                        JsonValue::Object(serde_json::Map::new())
                    }
                });
                // create-or-update: allow deep creation only when the existing node is null
                if current.is_null() {
                    *current = if next_is_index {
                        JsonValue::Array(vec![])
                    } else {
                        JsonValue::Object(serde_json::Map::new())
                    };
                }
            }
        }
    }
    let last = path.last().unwrap();
    if let PathSegment::Condition(_) = last {
        return Ok(());
    }
    match last {
        PathSegment::Index(idx_val) => {
            if current.is_null() {
                *current = JsonValue::Array(vec![]);
            } else if !current.is_array() {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Type(SchemaType::Array),
                    found: Evidence::Value(Value(current.clone())),
                    context: Context::Execution("Path Type Conflict".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
            let arr = current.as_array_mut().unwrap();
            if *idx_val >= arr.len() {
                arr.resize(*idx_val + 1, JsonValue::Null);
            }
            arr[*idx_val] = value;
        }
        key_seg => {
            let key = seg_str(key_seg);
            if current.is_null() {
                *current = JsonValue::Object(serde_json::Map::new());
            } else if !current.is_object() {
                return Err(NasError::single(ConstraintViolation {
                    expected: Evidence::Type(SchemaType::Object),
                    found: Evidence::Value(Value(current.clone())),
                    context: Context::Execution("Path Type Conflict".to_string()),
                    location: span_to_loc(span, source),
                    source_line: None,
                    current_context: None,
                }));
            }
            current.as_object_mut().unwrap().insert(key, value);
        }
    }
    Ok(())
}

pub(super) fn delete_at_path(root: &mut JsonValue, path: &[PathSegment]) {
    if path.is_empty() {
        *root = JsonValue::Null;
        return;
    }
    let mut current = root;
    for segment in &path[..path.len() - 1] {
        if let PathSegment::Condition(_) = segment {
            return;
        }
        let next_val = match segment {
            PathSegment::Index(i) => match current {
                JsonValue::Array(arr) => arr.get_mut(*i),
                _ => None,
            },
            key_seg => match current {
                JsonValue::Object(map) => map.get_mut(&seg_str(key_seg)),
                _ => None,
            },
        };
        if let Some(v) = next_val {
            current = v;
        } else {
            return;
        }
        if current.is_null() {
            return;
        }
    }
    let last = path.last().unwrap();
    if let PathSegment::Condition(_) = last {
        return;
    }
    match last {
        PathSegment::Index(idx_val) => {
            if let JsonValue::Array(arr) = current {
                if *idx_val < arr.len() {
                    arr.remove(*idx_val);
                }
            }
        }
        key_seg => {
            if let JsonValue::Object(map) = current {
                map.remove(&seg_str(key_seg));
            }
        }
    }
}
