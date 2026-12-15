use aequalis_ipc::ActionResult;
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Threading::{
    GetPriorityClass, GetProcessAffinityMask, GetProcessTimes, OpenProcess,
    QueryFullProcessImageNameW, SetPriorityClass, SetProcessAffinityMask, PROCESS_NAME_WIN32,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
};

use crate::critical_process_name;
use crate::error::WinError;
use crate::priority::Priority;

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open(pid: u32) -> Result<Owned, WinError> {
    let access =
        PROCESS_SET_INFORMATION | PROCESS_QUERY_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION;
    unsafe { OpenProcess(access, false, pid) }
        .map(Owned)
        .map_err(|e| WinError::from_win32(pid, e))
}

fn creation_time(handle: HANDLE) -> Option<u64> {
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }.ok()?;
    Some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
}

fn image_path(handle: HANDLE) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut len = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
    }
    Some(String::from_utf16_lossy(&buffer[..len as usize]))
}

fn exe_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

fn check_start(pid: u32, expected_start: u64, handle: HANDLE) -> Result<(), WinError> {
    let actual = creation_time(handle).ok_or(WinError::AccessDenied { pid })?;
    if expected_start != 0 && actual != expected_start {
        return Err(WinError::StaleTarget { pid });
    }
    Ok(())
}

fn check_target(pid: u32, expected_start: u64, handle: HANDLE) -> Result<(), WinError> {
    check_start(pid, expected_start, handle)?;
    if let Some(path) = image_path(handle) {
        if critical_process_name(&exe_name(&path)) {
            return Err(WinError::Critical { pid });
        }
    }
    Ok(())
}

/// Read the current priority class (used by the undo path for conflict checks).
pub fn read_priority(pid: u32, expected_start: u64) -> Result<Option<Priority>, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    Ok(Priority::from_raw(unsafe { GetPriorityClass(handle.0) }))
}

/// Read the current affinity mask (used by the undo path for conflict checks).
pub fn read_affinity(pid: u32, expected_start: u64) -> Result<u64, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    let mut process_mask = 0usize;
    let mut system_mask = 0usize;
    unsafe { GetProcessAffinityMask(handle.0, &mut process_mask, &mut system_mask) }
        .map_err(|e| WinError::from_win32(pid, e))?;
    Ok(process_mask as u64)
}

/// Change a process priority class. Realtime requires an explicit opt-in and
/// is refused by policy for now.
pub fn set_priority(
    pid: u32,
    expected_start: u64,
    target: Priority,
    allow_realtime: bool,
) -> Result<ActionResult, WinError> {
    if target == Priority::Realtime && !allow_realtime {
        return Err(WinError::Unsupported(
            "实时优先级当前被策略禁用".to_string(),
        ));
    }

    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;

    let before_raw = unsafe { GetPriorityClass(handle.0) };
    let before = Priority::from_raw(before_raw);
    if before == Some(target) {
        return Ok(ActionResult {
            pid,
            applied: true,
            before: before.map(|p| p.as_str().to_string()),
            after: before.map(|p| p.as_str().to_string()),
            message: "已是目标优先级".to_string(),
        });
    }

    unsafe { SetPriorityClass(handle.0, target.to_flag()) }
        .map_err(|e| WinError::from_win32(pid, e))?;

    let after_raw = unsafe { GetPriorityClass(handle.0) };
    let after = Priority::from_raw(after_raw).unwrap_or(target);

    Ok(ActionResult {
        pid,
        applied: true,
        before: before.map(|p| p.as_str().to_string()),
        after: Some(after.as_str().to_string()),
        message: format!(
            "{} → {}",
            before.map(|p| p.label_zh()).unwrap_or("未知"),
            after.label_zh()
        ),
    })
}

/// Change a process affinity mask. The mask must be non-zero and a subset of
/// the system affinity mask (only currently available processors).
pub fn set_affinity(pid: u32, expected_start: u64, mask: u64) -> Result<ActionResult, WinError> {
    if mask == 0 {
        return Err(WinError::Unsupported("亲和性掩码不能为空".to_string()));
    }

    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;

    let mut process_mask = 0usize;
    let mut system_mask = 0usize;
    unsafe { GetProcessAffinityMask(handle.0, &mut process_mask, &mut system_mask) }
        .map_err(|e| WinError::from_win32(pid, e))?;

    if mask & !(system_mask as u64) != 0 {
        return Err(WinError::Unsupported(
            "掩码包含当前系统不可用的处理器".to_string(),
        ));
    }

    unsafe { SetProcessAffinityMask(handle.0, mask as usize) }
        .map_err(|e| WinError::from_win32(pid, e))?;

    let mut after_mask = 0usize;
    let mut ignored = 0usize;
    let _ = unsafe { GetProcessAffinityMask(handle.0, &mut after_mask, &mut ignored) };

    Ok(ActionResult {
        pid,
        applied: true,
        before: Some(format!("0x{process_mask:X}")),
        after: Some(format!("0x{after_mask:X}")),
        message: format!("亲和性 0x{process_mask:X} → 0x{after_mask:X}"),
    })
}
