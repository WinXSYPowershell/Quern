//! Quern VM JSON 引擎
//!
//! 写：crt s / psh s "list:main" / psh s "string:key:val" / jsn out.json
//! 读：jsn out.json rad "main/key" @s@

use serde::Serialize;
use serde_json::ser::PrettyFormatter;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fs;

/// 栈底 → 栈顶依次消费条目，构建 JSON 写文件。
pub fn json_write(path: &str, stack_name: &str, stacks: &HashMap<String, Vec<String>>) {
    let stack = match stacks.get(stack_name) {
        Some(s) => s,
        None => {
            eprintln!("Runtime Error: Stack '{}' not found", stack_name);
            return;
        }
    };

    let mut root: Map<String, Value> = Map::new();
    let mut current_key: Option<String> = None;

    for entry in stack.iter() {
        if let Some(key) = entry.strip_prefix("list:") {
            let key_owned = key.to_string();
            // 已存在同名对象则保留（支持切回同一对象累积字段）
            if !matches!(root.get(&key_owned), Some(Value::Object(_))) {
                root.insert(key_owned.clone(), Value::Object(Map::new()));
            }
            current_key = Some(key_owned);
        } else if let Some(rest) = entry.strip_prefix("string:") {
            let (k, v) = split_first_colon(rest);
            match (k, &current_key) {
                (Some(k), Some(target)) => {
                    if let Some(Value::Object(obj)) = root.get_mut(target) {
                        obj.insert(k.to_string(), Value::String(v.to_string()));
                    }
                }
                _ => eprintln!("Warning: Malformed string entry '{}'", entry),
            }
        } else if let Some(rest) = entry.strip_prefix("bool:") {
            let (k, v) = split_first_colon(rest);
            match (k, &current_key) {
                (Some(k), Some(target)) => {
                    let bv = match v {
                        "true" => Some(true),
                        "false" => Some(false),
                        _ => None,
                    };
                    if let Some(bv) = bv {
                        if let Some(Value::Object(obj)) = root.get_mut(target) {
                            obj.insert(k.to_string(), Value::Bool(bv));
                        }
                    } else {
                        eprintln!("Warning: Invalid bool '{}', expected true/false", v);
                    }
                }
                _ => eprintln!("Warning: Malformed bool entry '{}'", entry),
            }
        } else if let Some(rest) = entry.strip_prefix("num:") {
            let (k, v) = split_first_colon(rest);
            match (k, &current_key) {
                (Some(k), Some(target)) => match v.parse::<f64>() {
                    Ok(n) => match serde_json::Number::from_f64(n) {
                        Some(num) => {
                            if let Some(Value::Object(obj)) = root.get_mut(target) {
                                obj.insert(k.to_string(), Value::Number(num));
                            }
                        }
                        None => eprintln!("Warning: Cannot represent '{}' as number", v),
                    },
                    Err(_) => eprintln!("Warning: Invalid number '{}'", v),
                },
                _ => eprintln!("Warning: Malformed num entry '{}'", entry),
            }
        } else if let Some(rest) = entry.strip_prefix("null:") {
            if let Some(target) = &current_key {
                if let Some(Value::Object(obj)) = root.get_mut(target) {
                    obj.insert(rest.to_string(), Value::Null);
                }
            }
        } else {
            eprintln!("Warning: Unknown entry '{}', skipping", entry);
        }
    }

    let value = Value::Object(root);
    match to_pretty(&value) {
        Ok(text) => {
            if let Err(e) = fs::write(path, text) {
                eprintln!("Runtime Error: Failed to write '{}': {}", path, e);
            }
        }
        Err(e) => eprintln!("Runtime Error: Failed to serialize JSON: {}", e),
    }
}

/// 从 JSON 文件按 `/` 路径取值，压入栈。
pub fn json_read(
    path: &str,
    json_path: &str,
    stack_name: &str,
    stacks: &mut HashMap<String, Vec<String>>,
) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Runtime Error: Failed to read '{}': {}", path, e);
            return;
        }
    };
    let root: Value = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("Runtime Error: Failed to parse JSON '{}': {}", path, e);
            return;
        }
    };

    let mut current = &root;
    let mut walked = Vec::new();
    for seg in json_path.split('/') {
        if seg.is_empty() {
            continue;
        }
        walked.push(seg);
        current = match current {
            Value::Object(map) => match map.get(seg) {
                Some(v) => v,
                None => {
                    eprintln!(
                        "Runtime Error: JSON path '{}' — segment '{}' not found (keys: {:?})",
                        json_path, seg,
                        map.keys().collect::<Vec<_>>()
                    );
                    return;
                }
            },
            Value::Array(arr) => match seg.parse::<usize>() {
                Ok(idx) => match arr.get(idx) {
                    Some(v) => v,
                    None => {
                        eprintln!(
                            "Runtime Error: JSON path '{}' — index {} out of bounds (len {})",
                            json_path, idx, arr.len()
                        );
                        return;
                    }
                },
                Err(_) => {
                    eprintln!(
                        "Runtime Error: JSON path '{}' — '{}' not a numeric index",
                        json_path, seg
                    );
                    return;
                }
            },
            _ => {
                eprintln!(
                    "Runtime Error: JSON path '{}' — cannot descend at '{}'",
                    json_path, walked.join("/")
                );
                return;
            }
        };
    }

    let val_str = match current {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => "null".to_string(),
        other => serde_json::to_string(other).unwrap_or_default(),
    };

    if let Some(stack) = stacks.get_mut(stack_name) {
        stack.push(val_str);
    } else {
        eprintln!("Runtime Error: Stack '{}' not found", stack_name);
    }
}

// ============================================================
// 辅助
// ============================================================

/// 按第一个 `:` 分割，右侧可包含更多冒号
fn split_first_colon(s: &str) -> (Option<&str>, &str) {
    match s.find(':') {
        Some(pos) => (Some(&s[..pos]), &s[pos + 1..]),
        None => (None, ""),
    }
}

/// 4 空格缩进格式（serde_json 默认 2 空格）
fn to_pretty(value: &Value) -> Result<String, serde_json::Error> {
    let mut buf = Vec::new();
    let formatter = PrettyFormatter::with_indent(b"    ");
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
    value.serialize(&mut ser)?;
    String::from_utf8(buf)
        .map_err(|e| serde::ser::Error::custom(format!("UTF-8: {}", e)))
}