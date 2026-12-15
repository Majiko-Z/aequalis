//! Working-set trimming ("smart memory trim") and foreground process lookup.

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub fn trim_process(pid: u32, start_time: u64) -> Result<u64, String> {
    let _ = start_time; // caller validates identity from its own snapshot
    let handle = unsafe {
        OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, false, pid)
            .map_err(|err| format!("OpenProcess({pid}) failed: {err}"))?
    };
    let mut before = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let mut after = before;
    unsafe {
        let _ = GetProcessMemoryInfo(handle, &mut before, before.cb);
    }
    let result = unsafe { EmptyWorkingSet(handle) };
    unsafe {
        let _ = GetProcessMemoryInfo(handle, &mut after, after.cb);
        let _ = CloseHandle(handle);
    }
    result.map_err(|err| format!("EmptyWorkingSet({pid}) failed: {err}"))?;
    Ok(before.WorkingSetSize.saturating_sub(after.WorkingSetSize) as u64)
}

pub fn foreground_pid() -> Option<u32> {
    let window = unsafe { GetForegroundWindow() };
    if window.0.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
    }
    (pid > 0).then_some(pid)
}
