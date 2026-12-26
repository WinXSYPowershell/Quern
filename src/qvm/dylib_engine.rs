//! Quern VM 动态库引擎
//!
//! 加载：ldl "path.so" / ldl @var@
//! 调用：lib run "func" arg1 arg2 ...
//!
//! 约定被调用函数签名：
//!   extern "C" fn(argc: i32, argv: *const *const c_char) -> *mut c_char
//! 返回值指针按约定由 Rust 侧 CString::from_raw 释放（即库应返回 CString::into_raw 的结果，
//! 或使用同一分配器分配）。

use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use libloading::{Library, Symbol};

/// 动态库句柄集合：路径 -> Library
static LIBS: std::sync::Mutex<Option<HashMap<String, Library>>> =
    std::sync::Mutex::new(None);

fn with_libs<F, R>(f: F) -> R
where
    F: FnOnce(&mut HashMap<String, Library>) -> R,
{
    let mut guard = LIBS.lock().unwrap();
    let map = guard.get_or_insert_with(HashMap::new);
    f(map)
}

/// 加载动态库
pub fn load_library(path: &str) -> Result<(), String> {
    with_libs(|libs| {
        if libs.contains_key(path) {
            return Ok(()); // 已加载
        }
        let lib = unsafe {
            Library::new(path)
                .map_err(|e| format!("Failed to load library '{}': {}", path, e))?
        };
        libs.insert(path.to_string(), lib);
        Ok(())
    })
}

/// 调用已加载库中的函数
pub fn call_library_function(func_name: &str, args: &[String]) -> Result<String, String> {
    with_libs(|libs| {
        if libs.is_empty() {
            return Err("No libraries loaded. Use 'ldl <path>' first.".to_string());
        }

        for (_path, lib) in libs.iter() {
            // SAFETY: 符号名与签名由用户保证匹配
            let sym: Result<Symbol<extern "C" fn(i32, *const *const c_char) -> *mut c_char>, _> =
                unsafe { lib.get(func_name.as_bytes()) };

            if let Ok(func) = sym {
                // 准备 C 字符串参数
                let c_args: Vec<CString> = args
                    .iter()
                    .map(|a| {
                        CString::new(a.as_str()).unwrap_or_else(|_| CString::new("").unwrap())
                    })
                    .collect();
                let c_ptrs: Vec<*const c_char> = c_args.iter().map(|c| c.as_ptr()).collect();

                // 函数指针为 extern "C" fn，直接调用无需 unsafe
                let ret_ptr = func(c_args.len() as i32, c_ptrs.as_ptr());

                if ret_ptr.is_null() {
                    return Ok(String::new());
                }

                // SAFETY: 约定返回 CString::into_raw 的指针
                let ret_cstr = unsafe { CStr::from_ptr(ret_ptr) };
                let result = ret_cstr.to_string_lossy().into_owned();

                // 释放返回的字符串
                unsafe {
                    let _ = CString::from_raw(ret_ptr);
                }

                return Ok(result);
            }
        }

        Err(format!(
            "Function '{}' not found in any loaded library.",
            func_name
        ))
    })
}

/// 卸载所有已加载库（可选）
pub fn unload_all() {
    let mut guard = LIBS.lock().unwrap();
    if let Some(map) = guard.as_mut() {
        map.clear();
    }
}