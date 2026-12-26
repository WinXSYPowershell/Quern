use shared_memory::{Shmem, ShmemConf};
use std::sync::Mutex;

const SHM_NAME: &str = "/qb_shared_mem"; // POSIX 名称，以 / 开头

/// `Shmem` 内部持有 `*mut c_void`（Windows 上是 `ViewOfFile`），
/// 不自动实现 `Send`。我们通过 `Mutex` 串行化所有访问，
/// 保证不会有两个线程同时操作同一块 `Shmem`，所以手动实现 `Send` 是安全的。
struct ShmHandle(Shmem);
unsafe impl Send for ShmHandle {}

/// 全局共享内存句柄（QVM 是单例执行，用 Mutex 保护足够）
static SHM: Mutex<Option<ShmHandle>> = Mutex::new(None);

/// 解析 "1mb" / "64kb" / "1024" 为字节数
fn parse_size(s: &str) -> Result<usize, String> {
    let s = s.trim().to_lowercase();
    let (num_str, mult) = if s.ends_with("kb") {
        (&s[..s.len() - 2], 1024)
    } else if s.ends_with("mb") {
        (&s[..s.len() - 2], 1024 * 1024)
    } else if s.ends_with("gb") {
        (&s[..s.len() - 2], 1024 * 1024 * 1024)
    } else {
        (s.as_str(), 1)
    };
    let n: usize = num_str.parse().map_err(|_| format!("Invalid size: {}", s))?;
    Ok(n * mult)
}

pub fn shm_create(size_str: &str) -> Result<(), String> {
    let size = parse_size(size_str)?;
    if size < 8 {
        return Err("Shared memory size must be at least 8 bytes (4-byte header)".to_string());
    }

    let mut guard = SHM.lock().unwrap();

    // 如果已经打开过，先释放旧的
    *guard = None;

    let shmem = ShmemConf::new()
        .size(size)
        .os_id(SHM_NAME)
        .create()
        .map_err(|e| format!("Failed to create shared memory: {}", e))?;

    *guard = Some(ShmHandle(shmem));
    Ok(())
}

pub fn shm_read(stack_name: &str, stacks: &mut std::collections::HashMap<String, Vec<String>>) {
    let guard = SHM.lock().unwrap();
    let shmem = match guard.as_ref() {
        Some(h) => &h.0,
        None => {
            eprintln!("Runtime Error: Shared memory not created. Use 'shm crt <size>' first.");
            return;
        }
    };

    // as_slice 是 unsafe：调用方需保证期间没有别的写入。
    // 我们在 Mutex 保护下，且 QVM 单线程执行，满足这个前提。
    let data = unsafe { shmem.as_slice() };
    if data.len() < 4 {
        eprintln!("Runtime Error: Shared memory too small (corrupted header).");
        return;
    }

    let len = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
    let len = len.min(data.len() - 4); // 防御性截断

    let content = std::str::from_utf8(&data[4..4 + len])
        .unwrap_or("")
        .to_string();

    if let Some(stack) = stacks.get_mut(stack_name) {
        stack.push(content);
    } else {
        eprintln!("Runtime Error: Stack '{}' not found", stack_name);
    }
}

pub fn shm_write(stack_name: &str, stacks: &std::collections::HashMap<String, Vec<String>>) {
    let content = match stacks.get(stack_name).and_then(|s| s.last()) {
        Some(v) => v.as_bytes(),
        None => {
            eprintln!("Runtime Error: Stack '{}' is empty, nothing to write.", stack_name);
            return;
        }
    };

    let guard = SHM.lock().unwrap();
    let shmem = match guard.as_ref() {
        Some(h) => &h.0,
        None => {
            eprintln!("Runtime Error: Shared memory not created. Use 'shm crt <size>' first.");
            return;
        }
    };

    let data_ptr = shmem.as_ptr();
    let capacity = shmem.len() - 4; // 减去 4 字节头

    if content.len() > capacity {
        eprintln!(
            "Runtime Error: Content too large for shared memory ({} > {} bytes).",
            content.len(),
            capacity
        );
        return;
    }

    unsafe {
        // 写长度头
        let len_bytes = (content.len() as u32).to_le_bytes();
        std::ptr::copy_nonoverlapping(len_bytes.as_ptr(), data_ptr, 4);

        // 写数据体
        std::ptr::copy_nonoverlapping(content.as_ptr(), data_ptr.add(4), content.len());
    }
}

pub fn shm_delete() -> Result<(), String> {
    let mut guard = SHM.lock().unwrap();
    *guard = None; // Drop 时会 unlink
    Ok(())
}