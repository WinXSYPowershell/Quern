//! Quern VM 剪贴板引擎
//!
//! 读：clp itm 1 @stack@   把当前剪贴板文本压入栈
//! 写：clp wrt @stack@      把栈顶内容写入剪贴板
//!     clp wrt "字面量"     把字面量写入剪贴板

use arboard::Clipboard;
use std::collections::HashMap;

pub fn clipboard_read(
    index: usize,
    stack_name: &str,
    stacks: &mut HashMap<String, Vec<String>>,
) {
    if index != 1 {
        eprintln!(
            "Runtime Error: clp itm — only index 1 (current clipboard) is supported, got {}.",
            index
        );
        return;
    }

    let mut cb = match Clipboard::new() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Runtime Error: Cannot access clipboard: {}", e);
            return;
        }
    };

    match cb.get_text() {
        Ok(text) => {
            if let Some(stack) = stacks.get_mut(stack_name) {
                stack.push(text);
            } else {
                eprintln!("Runtime Error: Stack '{}' not found", stack_name);
            }
        }
        Err(e) => eprintln!("Runtime Error: Failed to read clipboard: {}", e),
    }
}

pub fn clipboard_write(content: &str) {
    let mut cb = match Clipboard::new() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Runtime Error: Cannot access clipboard: {}", e);
            return;
        }
    };
    if let Err(e) = cb.set_text(content.to_string()) {
        eprintln!("Runtime Error: Failed to write clipboard: {}", e);
    }
}