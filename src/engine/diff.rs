use crate::value::Value;
use serde::Serialize;
use serde_json::Value as JsonValue;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StateDiff {
    pub added: HashMap<String, Value>,
    pub removed: HashMap<String, Value>,
    pub modified: HashMap<String, (Value, Value)>,
}

impl StateDiff {
    pub fn new() -> Self {
        Self {
            added: HashMap::new(),
            removed: HashMap::new(),
            modified: HashMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.modified.is_empty()
    }
}

pub(super) fn compute_diff(old: &JsonValue, new: &JsonValue) -> StateDiff {
    let mut diff = StateDiff::new();
    diff_recursive(old, new, "".to_string(), &mut diff);
    diff
}

fn diff_recursive(old: &JsonValue, new: &JsonValue, path: String, acc: &mut StateDiff) {
    match (old, new) {
        (JsonValue::Object(old_map), JsonValue::Object(new_map)) => {
            let mut all_keys: HashSet<&String> = old_map.keys().collect();
            all_keys.extend(new_map.keys());

            for key in all_keys {
                let sub_path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{}.{}", path, key)
                };

                match (old_map.get(key), new_map.get(key)) {
                    (Some(old_val), Some(new_val)) => {
                        diff_recursive(old_val, new_val, sub_path, acc);
                    }
                    (None, Some(new_val)) => {
                        acc.added.insert(sub_path, Value(new_val.clone()));
                    }
                    (Some(old_val), None) => {
                        acc.removed.insert(sub_path, Value(old_val.clone()));
                    }
                    (None, None) => unreachable!(),
                }
            }
        }
        (JsonValue::Array(old_arr), JsonValue::Array(new_arr)) => {
            let max_len = std::cmp::max(old_arr.len(), new_arr.len());
            for i in 0..max_len {
                let sub_path = if path.is_empty() {
                    i.to_string()
                } else {
                    format!("{}.{}", path, i)
                };

                if i < old_arr.len() && i < new_arr.len() {
                    diff_recursive(&old_arr[i], &new_arr[i], sub_path, acc);
                } else if i >= old_arr.len() {
                    acc.added.insert(sub_path, Value(new_arr[i].clone()));
                } else {
                    acc.removed.insert(sub_path, Value(old_arr[i].clone()));
                }
            }
        }
        (o, n) if o != n => {
            acc.modified
                .insert(path, (Value(o.clone()), Value(n.clone())));
        }
        _ => {}
    }
}

