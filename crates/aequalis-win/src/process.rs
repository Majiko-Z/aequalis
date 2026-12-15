//! Terminate a single process after validating its identity.

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, PROCESS_TERMINATE,
};

use crate::read_priority;

pub fn terminate_process(pid: u32, start_time: u64) -> Result<(), String> {
    read_priority(pid, start_time).map_err(|err| err.to_string())?;
    let handle = unsafe {
        OpenProcess(PROCESS_TERMINATE, false, pid)
            .map_err(|err| format!("OpenProcess({pid}): {err}"))?
    };
    let result = unsafe { TerminateProcess(handle, 1) };
    unsafe {
        let _ = CloseHandle(handle);
    }
    result.map_err(|err| format!("TerminateProcess({pid}): {err}"))
}
