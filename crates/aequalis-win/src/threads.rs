//! Thread-level affinity, priority and priority-boost controls.

use aequalis_ipc::{ThreadActionResult, ThreadInfo};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
use windows::Win32::System::Threading::{
    GetProcessAffinityMask, GetProcessIdOfThread, GetThreadPriority, GetThreadPriorityBoost,
    OpenProcess, OpenThread, QueryFullProcessImageNameW, SetThreadAffinityMask, SetThreadPriority,
    SetThreadPriorityBoost, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY, THREAD_PRIORITY_ABOVE_NORMAL,
    THREAD_PRIORITY_BELOW_NORMAL, THREAD_PRIORITY_HIGHEST, THREAD_PRIORITY_IDLE,
    THREAD_PRIORITY_LOWEST, THREAD_PRIORITY_NORMAL, THREAD_PRIORITY_TIME_CRITICAL,
    THREAD_QUERY_INFORMATION, THREAD_SET_INFORMATION,
};

use crate::critical_process_name;
use crate::error::WinError;

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn process_handle(pid: u32) -> Result<Owned, WinError> {
    let access = PROCESS_QUERY_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION;
    unsafe { OpenProcess(access, false, pid) }
        .map(Owned)
        .map_err(|err| WinError::from_win32(pid, err))
}

fn image_path(handle: HANDLE) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

fn creation_time(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe {
        windows::Win32::System::Threading::GetProcessTimes(
            handle,
            &mut creation,
            &mut exit,
            &mut kernel,
            &mut user,
        )
    }
    .ok()?;
    Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
}

fn validate_process(
    pid: u32,
    expected_start: u64,
    block_critical: bool,
) -> Result<Owned, WinError> {
    let handle = process_handle(pid)?;
    let actual = creation_time(handle.0).ok_or(WinError::AccessDenied { pid })?;
    if expected_start != 0 && actual != expected_start {
        return Err(WinError::StaleTarget { pid });
    }
    if block_critical {
        if let Some(path) = image_path(handle.0) {
            let name = path.rsplit(['\\', '/']).next().unwrap_or(&path);
            if critical_process_name(name) {
                return Err(WinError::Critical { pid });
            }
        }
    }
    Ok(handle)
}

fn priority_name(raw: i32) -> &'static str {
    match raw {
        -15 => "idle",
        -2 => "lowest",
        -1 => "belowNormal",
        0 => "normal",
        1 => "aboveNormal",
        2 => "highest",
        15 => "critical",
        _ => "unknown",
    }
}

fn priority_value(name: &str) -> Option<THREAD_PRIORITY> {
    match name {
        "idle" => Some(THREAD_PRIORITY_IDLE),
        "lowest" => Some(THREAD_PRIORITY_LOWEST),
        "belowNormal" => Some(THREAD_PRIORITY_BELOW_NORMAL),
        "normal" => Some(THREAD_PRIORITY_NORMAL),
        "aboveNormal" => Some(THREAD_PRIORITY_ABOVE_NORMAL),
        "highest" => Some(THREAD_PRIORITY_HIGHEST),
        "critical" => Some(THREAD_PRIORITY_TIME_CRITICAL),
        _ => None,
    }
}

fn open_thread(tid: u32) -> Result<Owned, WinError> {
    let access = THREAD_QUERY_INFORMATION | THREAD_SET_INFORMATION;
    unsafe { OpenThread(access, false, tid) }
        .map(Owned)
        .map_err(|err| WinError::from_win32(tid, err))
}

fn check_thread(pid: u32, tid: u32, handle: HANDLE) -> Result<(), WinError> {
    if unsafe { GetProcessIdOfThread(handle) } != pid {
        return Err(WinError::StaleTarget { pid });
    }
    let _ = tid;
    Ok(())
}

fn thread_boost(handle: HANDLE) -> Option<bool> {
    let mut disabled = windows::core::BOOL(0);
    unsafe { GetThreadPriorityBoost(handle, &mut disabled) }.ok()?;
    Some(!disabled.as_bool())
}

fn thread_affinity(handle: HANDLE, process_mask: usize) -> Option<String> {
    if process_mask == 0 {
        return None;
    }
    // There is no GetThreadAffinityMask API. Temporarily apply the process mask
    // (which returns the previous thread mask), then restore the previous mask.
    let previous = unsafe { SetThreadAffinityMask(handle, process_mask) };
    if previous == 0 {
        return None;
    }
    if previous != process_mask {
        unsafe {
            let _ = SetThreadAffinityMask(handle, previous);
        }
    }
    Some(format!("0x{previous:X}"))
}

pub fn list_threads(pid: u32, expected_start: u64) -> Result<Vec<ThreadInfo>, WinError> {
    let process = validate_process(pid, expected_start, false)?;
    let mut process_mask = 0usize;
    let mut system_mask = 0usize;
    unsafe { GetProcessAffinityMask(process.0, &mut process_mask, &mut system_mask) }.ok();
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }
        .map_err(|err| WinError::from_win32(pid, err))?;
    let _snapshot = Owned(snapshot);
    let mut entry = THREADENTRY32 {
        dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut out = Vec::new();
    unsafe {
        if Thread32First(snapshot, &mut entry).is_ok() {
            loop {
                if entry.th32OwnerProcessID == pid {
                    if let Ok(thread) = open_thread(entry.th32ThreadID) {
                        let raw = GetThreadPriority(thread.0);
                        out.push(ThreadInfo {
                            tid: entry.th32ThreadID,
                            priority: (raw != 0x7fff_ffff).then(|| priority_name(raw).to_string()),
                            boost: thread_boost(thread.0),
                            affinity: thread_affinity(thread.0, process_mask),
                        });
                    }
                }
                if Thread32Next(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
    }
    out.sort_by_key(|thread| thread.tid);
    Ok(out)
}

pub fn set_thread_priority(
    pid: u32,
    expected_start: u64,
    tid: u32,
    level: &str,
) -> Result<ThreadActionResult, WinError> {
    let Some(target) = priority_value(level) else {
        return Err(WinError::Unsupported(format!("未知线程优先级 {level}")));
    };
    let _process = validate_process(pid, expected_start, true)?;
    let thread = open_thread(tid)?;
    check_thread(pid, tid, thread.0)?;
    let before = unsafe { GetThreadPriority(thread.0) };
    if before != 0x7fff_ffff && before == target.0 {
        return Ok(ThreadActionResult {
            tid,
            before: Some(priority_name(before).to_string()),
            after: Some(priority_name(before).to_string()),
            message: "已是目标线程优先级".to_string(),
        });
    }
    unsafe { SetThreadPriority(thread.0, target) }.map_err(|err| WinError::from_win32(pid, err))?;
    let after = unsafe { GetThreadPriority(thread.0) };
    Ok(ThreadActionResult {
        tid,
        before: (before != 0x7fff_ffff).then(|| priority_name(before).to_string()),
        after: (after != 0x7fff_ffff).then(|| priority_name(after).to_string()),
        message: format!(
            "线程 {}: {} → {}",
            tid,
            if before != 0x7fff_ffff {
                priority_name(before)
            } else {
                "unknown"
            },
            if after != 0x7fff_ffff {
                priority_name(after)
            } else {
                "unknown"
            }
        ),
    })
}

pub fn set_thread_boost(
    pid: u32,
    expected_start: u64,
    tid: u32,
    enabled: bool,
) -> Result<ThreadActionResult, WinError> {
    let _process = validate_process(pid, expected_start, true)?;
    let thread = open_thread(tid)?;
    check_thread(pid, tid, thread.0)?;
    let before = thread_boost(thread.0);
    unsafe { SetThreadPriorityBoost(thread.0, !enabled) }
        .map_err(|err| WinError::from_win32(pid, err))?;
    let after = thread_boost(thread.0);
    Ok(ThreadActionResult {
        tid,
        before: before.map(|value| if value { "enabled" } else { "disabled" }.to_string()),
        after: after.map(|value| if value { "enabled" } else { "disabled" }.to_string()),
        message: if enabled {
            "线程优先级提升已开启".to_string()
        } else {
            "线程优先级提升已关闭".to_string()
        },
    })
}

pub fn set_thread_affinity(
    pid: u32,
    expected_start: u64,
    tid: u32,
    mask: u64,
) -> Result<ThreadActionResult, WinError> {
    if mask == 0 {
        return Err(WinError::Unsupported("亲和性掩码不能为空".to_string()));
    }
    let process = validate_process(pid, expected_start, true)?;
    let mut process_mask = 0usize;
    let mut system_mask = 0usize;
    unsafe { GetProcessAffinityMask(process.0, &mut process_mask, &mut system_mask) }
        .map_err(|err| WinError::from_win32(pid, err))?;
    if mask & !(system_mask as u64) != 0 {
        return Err(WinError::Unsupported(
            "掩码包含当前系统不可用的处理器".to_string(),
        ));
    }
    let thread = open_thread(tid)?;
    check_thread(pid, tid, thread.0)?;
    let previous = unsafe { SetThreadAffinityMask(thread.0, mask as usize) };
    if previous == 0 {
        return Err(WinError::from_win32(
            pid,
            windows::core::Error::from_thread(),
        ));
    }
    Ok(ThreadActionResult {
        tid,
        before: Some(format!("0x{previous:X}")),
        after: Some(format!("0x{mask:X}")),
        message: format!("线程 {tid} 亲和性 0x{previous:X} → 0x{mask:X}"),
    })
}
