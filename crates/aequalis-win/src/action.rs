use aequalis_ipc::ActionResult;
use windows::core::{s, w, PWSTR};
use windows::Wdk::System::Threading::{NtQueryInformationProcess, ProcessIoPriority};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::{
    GetPriorityClass, GetProcessAffinityMask, GetProcessDefaultCpuSets, GetProcessInformation,
    GetProcessTimes, OpenProcess, ProcessMemoryPriority, ProcessPowerThrottling,
    QueryFullProcessImageNameW, SetPriorityClass, SetProcessAffinityMask, SetProcessDefaultCpuSets,
    SetProcessInformation, MEMORY_PRIORITY_INFORMATION, PROCESS_NAME_WIN32,
    PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION,
    PROCESS_SUSPEND_RESUME,
};

use crate::critical_process_name;
use crate::error::WinError;
use crate::priority::Priority;

struct Owned(HANDLE);

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSetInformationProcess(
        process: HANDLE,
        class: u32,
        info: *const core::ffi::c_void,
        length: u32,
    ) -> windows::Win32::Foundation::NTSTATUS;
    fn NtSuspendProcess(process: HANDLE) -> windows::Win32::Foundation::NTSTATUS;
    fn NtResumeProcess(process: HANDLE) -> windows::Win32::Foundation::NTSTATUS;
}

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

pub(crate) fn cpu_sets_of(handle: HANDLE) -> Vec<u32> {
    let mut required = 0u32;
    unsafe {
        let _ = GetProcessDefaultCpuSets(handle, None, &mut required);
    }
    if required == 0 {
        return Vec::new();
    }
    let mut ids = vec![0u32; required as usize];
    let mut got = 0u32;
    let ok = unsafe { GetProcessDefaultCpuSets(handle, Some(&mut ids), &mut got) };
    if ok.as_bool() {
        ids.truncate(got as usize);
        ids
    } else {
        Vec::new()
    }
}

fn cpu_set_text(ids: &[u32]) -> String {
    if ids.is_empty() {
        "默认".to_string()
    } else {
        ids.iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

type GpuGetFn = unsafe extern "system" fn(HANDLE, *mut i32) -> i32;
type GpuSetFn = unsafe extern "system" fn(HANDLE, i32) -> i32;

fn gpu_api() -> Option<(GpuGetFn, GpuSetFn)> {
    unsafe {
        let module = LoadLibraryW(w!("gdi32.dll")).ok()?;
        let get = GetProcAddress(module, s!("D3DKMTGetProcessSchedulingPriorityClass"))?;
        let set = GetProcAddress(module, s!("D3DKMTSetProcessSchedulingPriorityClass"))?;
        Some((std::mem::transmute(get), std::mem::transmute(set)))
    }
}

fn gpu_priority_name(value: i32) -> &'static str {
    match value {
        0 => "idle",
        1 => "belowNormal",
        2 => "normal",
        3 => "aboveNormal",
        4 => "high",
        5 => "realtime",
        _ => "unknown",
    }
}

fn gpu_priority_value(name: &str) -> Option<i32> {
    match name {
        "idle" => Some(0),
        "belowNormal" => Some(1),
        "normal" => Some(2),
        "aboveNormal" => Some(3),
        "high" => Some(4),
        _ => None,
    }
}

pub(crate) fn gpu_priority_of(handle: HANDLE) -> Option<String> {
    let (get, _) = gpu_api()?;
    let mut value = 2i32;
    let status = unsafe { get(handle, &mut value) };
    (status >= 0).then(|| gpu_priority_name(value).to_string())
}

pub fn read_gpu_priority(pid: u32, expected_start: u64) -> Result<String, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    gpu_priority_of(handle.0).ok_or(WinError::AccessDenied { pid })
}

pub fn set_gpu_priority(
    pid: u32,
    expected_start: u64,
    level: &str,
) -> Result<ActionResult, WinError> {
    let Some(target) = gpu_priority_value(level) else {
        return Err(WinError::Unsupported(format!("未知 GPU 优先级 {level}")));
    };
    if target >= 5 {
        return Err(WinError::Unsupported(
            "GPU 实时优先级当前被策略禁用".to_string(),
        ));
    }
    let (_, set) = gpu_api()
        .ok_or_else(|| WinError::Unsupported("D3DKMT GPU 优先级 API 不可用".to_string()))?;
    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;
    let before = gpu_priority_of(handle.0);
    if before.as_deref() == Some(level) {
        return Ok(ActionResult {
            pid,
            applied: true,
            before: before.clone(),
            after: before,
            message: "已是目标 GPU 优先级".to_string(),
        });
    }
    let status = unsafe { set(handle.0, target) };
    if status < 0 {
        return Err(WinError::Unsupported(format!(
            "设置 GPU 优先级失败: 0x{status:08X}"
        )));
    }
    let after = gpu_priority_of(handle.0);
    Ok(ActionResult {
        pid,
        applied: true,
        before: before.clone(),
        after: after.clone(),
        message: format!(
            "GPU {} → {}",
            before.as_deref().unwrap_or("unknown"),
            after.as_deref().unwrap_or("unknown")
        ),
    })
}

pub fn set_suspended(
    pid: u32,
    expected_start: u64,
    suspended: bool,
) -> Result<ActionResult, WinError> {
    let access = PROCESS_SUSPEND_RESUME | PROCESS_QUERY_INFORMATION;
    let handle = unsafe { OpenProcess(access, false, pid) }
        .map(Owned)
        .map_err(|e| WinError::from_win32(pid, e))?;
    check_target(pid, expected_start, handle.0)?;
    let status = unsafe {
        if suspended {
            NtSuspendProcess(handle.0)
        } else {
            NtResumeProcess(handle.0)
        }
    };
    if status.0 < 0 {
        return Err(WinError::Unsupported(format!(
            "{}进程失败: 0x{:08X}",
            if suspended { "挂起" } else { "恢复" },
            status.0
        )));
    }
    Ok(ActionResult {
        pid,
        applied: true,
        before: Some(if suspended { "running" } else { "suspended" }.to_string()),
        after: Some(if suspended { "suspended" } else { "running" }.to_string()),
        message: if suspended {
            "进程已挂起".to_string()
        } else {
            "进程已恢复".to_string()
        },
    })
}

pub fn read_cpu_sets(pid: u32, expected_start: u64) -> Result<Vec<u32>, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    Ok(cpu_sets_of(handle.0))
}

pub fn set_cpu_sets(pid: u32, expected_start: u64, ids: &[u32]) -> Result<ActionResult, WinError> {
    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;

    let topology = crate::topology::topology();
    for id in ids {
        if !topology.cpus.iter().any(|cpu| cpu.id == *id) {
            return Err(WinError::Unsupported(format!("CPU Set {id} 不存在")));
        }
    }

    let before = cpu_sets_of(handle.0);
    let target: Vec<u32> = {
        let mut sorted = ids.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        sorted
    };
    if before == target {
        return Ok(ActionResult {
            pid,
            applied: true,
            before: Some(cpu_set_text(&before)),
            after: Some(cpu_set_text(&target)),
            message: "已是目标 CPU Sets".to_string(),
        });
    }

    let ok = unsafe {
        SetProcessDefaultCpuSets(
            handle.0,
            if target.is_empty() {
                None
            } else {
                Some(target.as_slice())
            },
        )
    };
    if !ok.as_bool() {
        return Err(WinError::AccessDenied { pid });
    }

    let after = cpu_sets_of(handle.0);
    Ok(ActionResult {
        pid,
        applied: true,
        before: Some(cpu_set_text(&before)),
        after: Some(cpu_set_text(&after)),
        message: format!(
            "CPU Sets {} → {}",
            cpu_set_text(&before),
            cpu_set_text(&after)
        ),
    })
}

pub(crate) fn efficiency_of(handle: HANDLE) -> Option<bool> {
    let mut state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: 0,
        StateMask: 0,
    };
    unsafe {
        GetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &mut state as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .ok()?;
    Some(state.StateMask & PROCESS_POWER_THROTTLING_EXECUTION_SPEED != 0)
}

pub(crate) fn io_priority_of(handle: HANDLE) -> Option<i32> {
    let mut value = 0i32;
    let mut returned = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(
            handle,
            ProcessIoPriority,
            &mut value as *mut _ as *mut core::ffi::c_void,
            4,
            &mut returned,
        )
    };
    (status.0 >= 0).then_some(value)
}

pub(crate) fn memory_priority_of(handle: HANDLE) -> Option<u32> {
    let mut info = MEMORY_PRIORITY_INFORMATION::default();
    unsafe {
        GetProcessInformation(
            handle,
            ProcessMemoryPriority,
            &mut info as *mut _ as *mut core::ffi::c_void,
            std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        )
    }
    .ok()?;
    Some(info.MemoryPriority.0)
}

fn io_priority_name(value: i32) -> &'static str {
    match value {
        0 => "veryLow",
        1 => "low",
        2 => "normal",
        3 => "high",
        4 => "critical",
        _ => "unknown",
    }
}

fn io_priority_value(name: &str) -> Option<i32> {
    match name {
        "veryLow" => Some(0),
        "low" => Some(1),
        "normal" => Some(2),
        "high" => Some(3),
        "critical" => Some(4),
        _ => None,
    }
}

fn memory_priority_value(name: &str) -> Option<u32> {
    match name {
        "veryLow" => Some(1),
        "low" => Some(2),
        "medium" => Some(3),
        "belowNormal" => Some(4),
        "normal" => Some(5),
        _ => None,
    }
}

fn memory_priority_name(value: u32) -> &'static str {
    match value {
        1 => "veryLow",
        2 => "low",
        3 => "medium",
        4 => "belowNormal",
        5 => "normal",
        _ => "unknown",
    }
}

pub fn read_efficiency(pid: u32, expected_start: u64) -> Result<bool, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    efficiency_of(handle.0).ok_or(WinError::AccessDenied { pid })
}

pub fn set_efficiency(
    pid: u32,
    expected_start: u64,
    enabled: bool,
) -> Result<ActionResult, WinError> {
    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;
    let before = efficiency_of(handle.0).unwrap_or(false);
    if before == enabled {
        return Ok(ActionResult {
            pid,
            applied: true,
            before: Some(if before { "on" } else { "off" }.to_string()),
            after: Some(if enabled { "on" } else { "off" }.to_string()),
            message: "已是目标 Efficiency Mode".to_string(),
        });
    }

    let control =
        PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    let state = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: control,
        StateMask: if enabled { control } else { 0 },
    };
    unsafe {
        SetProcessInformation(
            handle.0,
            ProcessPowerThrottling,
            &state as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .map_err(|e| WinError::from_win32(pid, e))?;

    let after = efficiency_of(handle.0).unwrap_or(enabled);
    Ok(ActionResult {
        pid,
        applied: true,
        before: Some(if before { "on" } else { "off" }.to_string()),
        after: Some(if after { "on" } else { "off" }.to_string()),
        message: if after {
            "Efficiency Mode 已开启".to_string()
        } else {
            "Efficiency Mode 已关闭".to_string()
        },
    })
}

pub fn read_io_priority(pid: u32, expected_start: u64) -> Result<String, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    io_priority_of(handle.0)
        .map(io_priority_name)
        .map(str::to_string)
        .ok_or(WinError::AccessDenied { pid })
}

pub fn set_io_priority(
    pid: u32,
    expected_start: u64,
    level: &str,
) -> Result<ActionResult, WinError> {
    let Some(target) = io_priority_value(level) else {
        return Err(WinError::Unsupported(format!("未知 I/O 优先级 {level}")));
    };
    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;
    let before = io_priority_of(handle.0);
    if before == Some(target) {
        return Ok(ActionResult {
            pid,
            applied: true,
            before: Some(level.to_string()),
            after: Some(level.to_string()),
            message: "已是目标 I/O 优先级".to_string(),
        });
    }
    let status = unsafe {
        NtSetInformationProcess(
            handle.0,
            ProcessIoPriority.0 as u32,
            &target as *const _ as *const core::ffi::c_void,
            4,
        )
    };
    if status.0 < 0 {
        return Err(WinError::Unsupported(format!(
            "设置 I/O 优先级失败: 0x{:08X}",
            status.0
        )));
    }
    let after = io_priority_of(handle.0).unwrap_or(target);
    Ok(ActionResult {
        pid,
        applied: true,
        before: before.map(io_priority_name).map(str::to_string),
        after: Some(io_priority_name(after).to_string()),
        message: format!(
            "I/O {} → {}",
            before.map(io_priority_name).unwrap_or("unknown"),
            io_priority_name(after)
        ),
    })
}

pub fn read_memory_priority(pid: u32, expected_start: u64) -> Result<String, WinError> {
    let handle = open(pid)?;
    check_start(pid, expected_start, handle.0)?;
    memory_priority_of(handle.0)
        .map(memory_priority_name)
        .map(str::to_string)
        .ok_or(WinError::AccessDenied { pid })
}

pub fn set_memory_priority(
    pid: u32,
    expected_start: u64,
    level: &str,
) -> Result<ActionResult, WinError> {
    let Some(target) = memory_priority_value(level) else {
        return Err(WinError::Unsupported(format!("未知内存优先级 {level}")));
    };
    let handle = open(pid)?;
    check_target(pid, expected_start, handle.0)?;
    let before = memory_priority_of(handle.0);
    if before == Some(target) {
        return Ok(ActionResult {
            pid,
            applied: true,
            before: Some(level.to_string()),
            after: Some(level.to_string()),
            message: "已是目标内存优先级".to_string(),
        });
    }
    let info = MEMORY_PRIORITY_INFORMATION {
        MemoryPriority: windows::Win32::System::Threading::MEMORY_PRIORITY(target),
    };
    unsafe {
        SetProcessInformation(
            handle.0,
            ProcessMemoryPriority,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        )
    }
    .map_err(|e| WinError::from_win32(pid, e))?;
    let after = memory_priority_of(handle.0).unwrap_or(target);
    Ok(ActionResult {
        pid,
        applied: true,
        before: before.map(memory_priority_name).map(str::to_string),
        after: Some(memory_priority_name(after).to_string()),
        message: format!(
            "内存 {} → {}",
            before.map(memory_priority_name).unwrap_or("unknown"),
            memory_priority_name(after)
        ),
    })
}
