//! First-party FPS counter: DxgKrnl `Present_Info` events over ETW.
//!
//! This is the same mechanism PresentMon uses for frame counting, without any
//! third-party runtime. It needs a realtime kernel ETW session, which requires
//! the service to run as administrator/SYSTEM; when it cannot start, the
//! overlay falls back to `—` (or RTSS if that happens to be running).
//!
//! Windows 11: DxgKrnl provider 802EC45A-... event 184, keyword 0x08000000.
//! Windows 10: DxgKrnl provider CA11C036-... event 42.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU16, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
    CONTROLTRACE_HANDLE, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_RAW_TIMESTAMP,
    PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

const SESSION_NAME: &str = "Aequalis-FpsTrace";
const WINDOWS_11_BUILD: u32 = 22000;

const PROVIDER_WIN11: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);
const PROVIDER_WIN10: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const EVENT_WIN11: u16 = 184;
const EVENT_WIN10: u16 = 42;
const KEYWORD_WIN11: u64 = 0x0000_0000_0800_0000;

static COUNTER: OnceLock<Arc<FpsCounter>> = OnceLock::new();
static PROVIDER: OnceLock<GUID> = OnceLock::new();
static EVENT_ID: AtomicU16 = AtomicU16::new(0);

pub struct FpsCounter {
    target: AtomicU32,
    frames: Mutex<VecDeque<i64>>,
    frequency: i64,
}

impl FpsCounter {
    fn new(frequency: i64) -> Self {
        Self {
            target: AtomicU32::new(0),
            frames: Mutex::new(VecDeque::with_capacity(600)),
            frequency,
        }
    }

    pub fn set_target(&self, pid: u32) {
        if self.target.swap(pid, Ordering::Relaxed) != pid {
            if let Ok(mut frames) = self.frames.lock() {
                frames.clear();
            }
        }
    }

    fn record(&self, pid: u32, timestamp: i64) {
        if pid == 0 || pid != self.target.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(mut frames) = self.frames.lock() {
            frames.push_back(timestamp);
            while frames.len() > 600 {
                frames.pop_front();
            }
        }
    }

    pub fn fps(&self) -> Option<f32> {
        let mut now = 0i64;
        unsafe {
            let _ = QueryPerformanceCounter(&mut now);
        }
        let frames = self.frames.lock().ok()?;
        compute_fps(&frames, now, self.frequency)
    }
}

fn compute_fps(frames: &VecDeque<i64>, now: i64, frequency: i64) -> Option<f32> {
    if frames.len() < 2 || frequency <= 0 {
        return None;
    }
    let newest = *frames.back()?;
    if now.saturating_sub(newest) > frequency * 3 {
        return None;
    }
    let cutoff = newest - frequency;
    let mut count = 0usize;
    let mut oldest = newest;
    for timestamp in frames.iter().rev() {
        if *timestamp < cutoff {
            break;
        }
        oldest = *timestamp;
        count += 1;
    }
    if count < 2 {
        return None;
    }
    let elapsed = (newest - oldest) as f32 / frequency as f32;
    (elapsed > 0.0).then_some((count - 1) as f32 / elapsed)
}

pub fn start() -> Result<Arc<FpsCounter>, String> {
    let mut frequency = 0i64;
    unsafe {
        QueryPerformanceFrequency(&mut frequency)
            .map_err(|err| format!("QueryPerformanceFrequency: {err}"))?;
    }
    if frequency <= 0 {
        return Err("invalid QPC frequency".to_string());
    }

    let counter = Arc::new(FpsCounter::new(frequency));
    let _ = COUNTER.set(Arc::clone(&counter));
    unsafe { start_inner()? };
    Ok(counter)
}

unsafe fn start_inner() -> Result<(), String> {
    stop_session();

    let name: Vec<u16> = SESSION_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let properties_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let total = properties_size + name.len() * 2;
    let mut buffer = vec![0u64; (total + 7) / 8];
    let properties = buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    std::ptr::write(properties, EVENT_TRACE_PROPERTIES::default());
    (*properties).Wnode.BufferSize = total as u32;
    (*properties).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    (*properties).Wnode.ClientContext = 1; // QPC timestamps
    (*properties).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    (*properties).FlushTimer = 1;
    (*properties).BufferSize = 16;
    (*properties).MinimumBuffers = 8;
    (*properties).MaximumBuffers = 16;
    (*properties).LoggerNameOffset = properties_size as u32;
    std::ptr::copy_nonoverlapping(
        name.as_ptr(),
        (buffer.as_mut_ptr() as *mut u8).add(properties_size) as *mut u16,
        name.len(),
    );

    let mut handle = CONTROLTRACE_HANDLE::default();
    let status = StartTraceW(&mut handle, PCWSTR(name.as_ptr()), properties);
    if status != WIN32_ERROR(0) {
        return Err(format!(
            "StartTraceW failed: {} (FPS 需要服务以管理员/SYSTEM 运行)",
            status.0
        ));
    }

    let build = os_build();
    let (provider, event_id, keyword) = if build >= WINDOWS_11_BUILD {
        (PROVIDER_WIN11, EVENT_WIN11, KEYWORD_WIN11)
    } else {
        (PROVIDER_WIN10, EVENT_WIN10, 0)
    };
    let _ = PROVIDER.set(provider);
    EVENT_ID.store(event_id, Ordering::Relaxed);

    // 1 = EVENT_TRACE_CONTROL_ENABLE, 4 = information.
    let status = EnableTraceEx2(handle, &provider, 1, 4, keyword, 0, 0, None);
    if status != WIN32_ERROR(0) {
        stop_with_handle(handle, &name, properties);
        return Err(format!("EnableTraceEx2 failed: {}", status.0));
    }

    let mut logfile = EVENT_TRACE_LOGFILEW::default();
    logfile.LoggerName = PWSTR(name.as_ptr() as *mut u16);
    logfile.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME
        | PROCESS_TRACE_MODE_EVENT_RECORD
        | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
    logfile.Anonymous2.EventRecordCallback = Some(on_event);

    let trace: PROCESSTRACE_HANDLE = OpenTraceW(&mut logfile);
    if trace.Value == 0 || trace.Value == u64::MAX {
        stop_with_handle(handle, &name, properties);
        return Err("OpenTraceW failed".to_string());
    }

    std::thread::spawn(move || {
        let _ = ProcessTrace(&[trace], None, None);
        let _ = CloseTrace(trace);
    });
    Ok(())
}

fn os_build() -> u32 {
    use windows::Win32::System::SystemInformation::{GetVersionExW, OSVERSIONINFOW};

    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(version: *mut OSVERSIONINFOW) -> i32;
    }

    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // RtlGetVersion is not subject to the compatibility shim that makes
    // GetVersionEx report 6.2 on unmanifested binaries.
    if unsafe { RtlGetVersion(&mut info) } >= 0 {
        return info.dwBuildNumber;
    }
    if unsafe { GetVersionExW(&mut info) }.is_ok() {
        return info.dwBuildNumber;
    }
    WINDOWS_11_BUILD
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    if record.is_null() {
        return;
    }
    let event = &*record;
    if event.EventHeader.EventDescriptor.Id != EVENT_ID.load(Ordering::Relaxed) {
        return;
    }
    if let Some(provider) = PROVIDER.get() {
        if event.EventHeader.ProviderId != *provider {
            return;
        }
    }
    if let Some(counter) = COUNTER.get() {
        counter.record(event.EventHeader.ProcessId, event.EventHeader.TimeStamp);
    }
}

unsafe fn stop_session() {
    let name: Vec<u16> = SESSION_NAME
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let properties_size = std::mem::size_of::<EVENT_TRACE_PROPERTIES>();
    let total = properties_size + name.len() * 2;
    let mut buffer = vec![0u64; (total + 7) / 8];
    let properties = buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    std::ptr::write(properties, EVENT_TRACE_PROPERTIES::default());
    (*properties).Wnode.BufferSize = total as u32;
    (*properties).LoggerNameOffset = properties_size as u32;
    let _ = ControlTraceW(
        CONTROLTRACE_HANDLE::default(),
        PCWSTR(name.as_ptr()),
        properties,
        EVENT_TRACE_CONTROL_STOP,
    );
}

unsafe fn stop_with_handle(
    handle: CONTROLTRACE_HANDLE,
    name: &[u16],
    properties: *mut EVENT_TRACE_PROPERTIES,
) {
    (*properties).LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    let _ = ControlTraceW(
        handle,
        PCWSTR(name.as_ptr()),
        properties,
        EVENT_TRACE_CONTROL_STOP,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_uses_last_second() {
        let mut frames = VecDeque::new();
        for timestamp in [1000, 1010, 1020, 1030, 1040, 1050] {
            frames.push_back(timestamp);
        }
        let fps = compute_fps(&frames, 1060, 1000).unwrap();
        assert!((fps - 100.0).abs() < 0.01);
    }

    #[test]
    fn stale_frames_are_ignored() {
        let mut frames = VecDeque::new();
        frames.push_back(1000);
        frames.push_back(1010);
        assert!(compute_fps(&frames, 5000, 1000).is_none());
    }
}
