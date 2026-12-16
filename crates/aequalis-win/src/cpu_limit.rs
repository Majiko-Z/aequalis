//! CPU Limiter: a per-process Job object with a hard CPU rate cap.

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation,
    SetInformationJobObject, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION,
    JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
};

use crate::read_priority;

/// Returns an opaque job handle (isize) that must be released with
/// `release_cpu_limit` when the process exits or the user removes the cap.
pub fn apply_cpu_limit(pid: u32, start_time: u64, percent: u32) -> Result<isize, String> {
    if !(1..=100).contains(&percent) {
        return Err("CPU 上限必须在 1–100% 之间".to_string());
    }
    read_priority(pid, start_time).map_err(|err| err.to_string())?;

    unsafe {
        let job = CreateJobObjectW(None, PCWSTR::null())
            .map_err(|err| format!("CreateJobObjectW: {err}"))?;
        let mut info = JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
            ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
            ..Default::default()
        };
        info.Anonymous.CpuRate = percent * 100;

        if let Err(err) = SetInformationJobObject(
            job,
            JobObjectCpuRateControlInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
        ) {
            let _ = CloseHandle(job);
            return Err(format!("SetInformationJobObject: {err}"));
        }

        let process = OpenProcess(
            PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION | PROCESS_TERMINATE,
            false,
            pid,
        )
        .map_err(|err| {
            let _ = CloseHandle(job);
            format!("OpenProcess({pid}): {err}")
        })?;
        let assigned = AssignProcessToJobObject(job, process);
        let _ = CloseHandle(process);
        if let Err(err) = assigned {
            let _ = CloseHandle(job);
            return Err(format!(
                "AssignProcessToJobObject: {err}（进程可能已在不可嵌套的 Job 中）"
            ));
        }
        Ok(job.0 as isize)
    }
}

pub fn release_cpu_limit(handle: isize) {
    if handle != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(handle as *mut core::ffi::c_void));
        }
    }
}
