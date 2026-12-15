//! ETW process-start notifications.
//!
//! The service does not parse event payloads: a ProcessStart event from
//! `Microsoft-Windows-Kernel-Process` is enough to wake the sampler, which
//! then enumerates and applies the current state. This keeps the consumer
//! small and immune to payload schema changes.
//!
//! Realtime ETW sessions require administrative rights. When the service runs
//! as a normal user the start call fails and the sampler falls back to 1 Hz
//! polling; the failure is reported, not hidden.

use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::System::Diagnostics::Etw::{
    CloseTrace, ControlTraceW, EnableTraceEx2, OpenTraceW, ProcessTrace, StartTraceW,
    CONTROLTRACE_HANDLE, EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, PROCESSTRACE_HANDLE,
    PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME, WNODE_FLAG_TRACED_GUID,
};

const SESSION_NAME: &str = "Aequalis-ProcessTrace";
const PROCESS_START_EVENT_ID: u16 = 1;

static SIGNAL: OnceLock<Sender<()>> = OnceLock::new();

/// `Microsoft-Windows-Kernel-Process`
const KERNEL_PROCESS_PROVIDER: GUID = GUID::from_u128(0x22FB2CD6_0E7B_422B_A0C7_2FAD1FD0E716);

pub fn start(sender: Sender<()>) -> Result<(), String> {
    let _ = SIGNAL.set(sender);
    unsafe { start_inner() }
}

unsafe fn start_inner() -> Result<(), String> {
    // A stale session from a previous run would make StartTrace fail with
    // ERROR_ALREADY_EXISTS; stop it first and ignore failures.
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
    (*properties).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    (*properties).LoggerNameOffset = properties_size as u32;
    std::ptr::copy_nonoverlapping(
        name.as_ptr(),
        (buffer.as_mut_ptr() as *mut u8).add(properties_size) as *mut u16,
        name.len(),
    );

    let mut handle = CONTROLTRACE_HANDLE::default();
    let status = StartTraceW(&mut handle, PCWSTR(name.as_ptr()), properties);
    if status != WIN32_ERROR(0) {
        return Err(format!("StartTraceW failed: {}", status.0));
    }

    // 1 = EVENT_TRACE_CONTROL_ENABLE, level 5 = verbose.
    let status = EnableTraceEx2(handle, &KERNEL_PROCESS_PROVIDER, 1, 5, 0, 0, 0, None);
    if status != WIN32_ERROR(0) {
        return Err(format!(
            "EnableTraceEx2 failed: {} (需要管理员权限)",
            status.0
        ));
    }

    let mut logfile = EVENT_TRACE_LOGFILEW::default();
    logfile.LoggerName = PWSTR(name.as_ptr() as *mut u16);
    logfile.Anonymous1.ProcessTraceMode =
        PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
    logfile.Anonymous2.EventRecordCallback = Some(on_event);

    let trace: PROCESSTRACE_HANDLE = OpenTraceW(&mut logfile);
    if trace.Value == 0 || trace.Value == u64::MAX {
        return Err("OpenTraceW failed".to_string());
    }

    std::thread::spawn(move || {
        let _ = ProcessTrace(&[trace], None, None);
        let _ = CloseTrace(trace);
    });

    Ok(())
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    if record.is_null() {
        return;
    }
    let event = &*record;
    if event.EventHeader.EventDescriptor.Id == PROCESS_START_EVENT_ID {
        if let Some(sender) = SIGNAL.get() {
            let _ = sender.send(());
        }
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
