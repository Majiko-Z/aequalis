//! Tauri command layer. The UI is read-mostly: snapshots and topology can be
//! served locally, but every mutation goes through the service pipe when it is
//! available (and falls back to a direct, same-user call otherwise).

#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use aequalis_client::{Client, ClientError};
use aequalis_ipc::{
    error_code, ActionResult, LedgerEvent, MemTrimResult, OverlayMetrics, PowerStatus, Rule,
    RuleApplyResult, RuleDraft, RuleTestResult, RuleUpsertResult, ServiceConfig, ServiceStatus,
    Snapshot, Topology, UndoResult, PIPE_PATH, PROTOCOL_VERSION,
};
use aequalis_win::{Priority, Sampler, WinError};
use serde::Serialize;
use serde_json::json;
use tauri::State;

static KEEP_AWAKE: AtomicBool = AtomicBool::new(false);
static KEEP_AWAKE_THREAD: Once = Once::new();

struct AppState {
    client: Mutex<Option<Client>>,
    sampler: Mutex<Sampler>,
    local_service: Mutex<Option<Child>>,
}

impl AppState {
    fn new() -> Self {
        Self {
            client: Mutex::new(None),
            sampler: Mutex::new(Sampler::with_source("ui-local")),
            local_service: Mutex::new(None),
        }
    }
}

#[derive(Debug, Serialize)]
struct UiError {
    code: String,
    message: String,
}

impl UiError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }

    fn from_win(error: WinError) -> Self {
        Self::new(error.code(), error.to_string())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn ensure_client(state: &AppState) -> bool {
    let mut guard = lock(&state.client);
    if guard.is_none() {
        *guard = Client::connect().ok();
    }
    guard.is_some()
}

/// The tray-only user session can run its own unprivileged worker. This gives
/// path/name rules a background executor at login without installing a
/// LocalSystem service (and without UAC).
fn ensure_local_service(state: &AppState) {
    if lock(&state.client).is_some() || Client::connect().is_ok() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(directory) = exe.parent() else {
        return;
    };
    let service = directory.join("aequalis-svc.exe");
    if !service.exists() {
        return;
    }
    let mut command = Command::new(service);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    if let Ok(child) = command.spawn() {
        *lock(&state.local_service) = Some(child);
    }
}

fn stop_local_service(state: &AppState) {
    if let Some(mut child) = lock(&state.local_service).take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[tauri::command]
fn svc_status(state: State<'_, AppState>) -> ServiceStatus {
    let mut guard = lock(&state.client);
    if guard.is_none() {
        *guard = Client::connect().ok();
    }
    if let Some(client) = guard.as_mut() {
        if let Ok(status) = client.call::<ServiceStatus>("status", json!({})) {
            return status;
        }
        *guard = None;
    }
    ServiceStatus {
        connected: false,
        mode: "local".to_string(),
        pipe: PIPE_PATH.to_string(),
        protocol: PROTOCOL_VERSION,
        version: env!("CARGO_PKG_VERSION").to_string(),
        system: false,
        elevated: false,
    }
}

#[tauri::command]
fn snapshot(state: State<'_, AppState>) -> Snapshot {
    {
        let mut guard = lock(&state.client);
        if guard.is_none() {
            *guard = Client::connect().ok();
        }
        if let Some(client) = guard.as_mut() {
            match client.call::<Snapshot>("snapshot", json!({})) {
                Ok(snapshot) => return snapshot,
                Err(_) => *guard = None,
            }
        }
    }
    let mut sampler = lock(&state.sampler);
    sampler.sample()
}

#[tauri::command]
fn topology() -> Topology {
    aequalis_win::topology()
}

#[tauri::command]
fn set_priority(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    priority: String,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    let target = Priority::parse(&priority).ok_or_else(|| {
        UiError::new(
            error_code::INVALID_ARGUMENT,
            format!("unknown priority {priority}"),
        )
    })?;

    {
        let mut guard = lock(&state.client);
        if guard.is_none() {
            *guard = Client::connect().ok();
        }
        if let Some(client) = guard.as_mut() {
            match client.call::<ActionResult>(
                "set_priority",
                json!({ "pid": pid, "startTime": start_time, "priority": priority }),
            ) {
                Ok(result) => return Ok(result),
                Err(ClientError::Api { code, message }) => {
                    return Err(UiError::new(&code, message))
                }
                Err(_) => *guard = None,
            }
        }
    }

    aequalis_win::set_priority(pid, start, target, false).map_err(UiError::from_win)
}

#[tauri::command]
fn set_cpu_limit(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    percent: Option<u32>,
) -> Result<serde_json::Value, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_cpu_limit",
        json!({ "pid": pid, "start_time": start, "percent": percent }),
    )
}

#[tauri::command]
fn set_efficiency(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    enabled: bool,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_efficiency",
        json!({ "pid": pid, "start_time": start, "enabled": enabled }),
    )
}

#[tauri::command]
fn set_io_priority(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    level: String,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_io_priority",
        json!({ "pid": pid, "start_time": start, "level": level }),
    )
}

#[tauri::command]
fn set_memory_priority(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    level: String,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_memory_priority",
        json!({ "pid": pid, "start_time": start, "level": level }),
    )
}

#[tauri::command]
fn set_cpu_sets(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    ids: Vec<u32>,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_cpu_sets",
        json!({ "pid": pid, "start_time": start, "ids": ids }),
    )
}

#[tauri::command]
fn set_suspended(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    suspended: bool,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_suspended",
        json!({ "pid": pid, "start_time": start, "suspended": suspended }),
    )
}

#[tauri::command]
fn set_gpu_priority(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    level: String,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "set_gpu_priority",
        json!({ "pid": pid, "start_time": start, "level": level }),
    )
}

#[tauri::command]
fn thread_list(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
) -> Result<serde_json::Value, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "thread.list",
        json!({ "pid": pid, "start_time": start }),
    )
}

#[tauri::command]
fn thread_set_priority(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    tid: u32,
    priority: String,
) -> Result<serde_json::Value, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "thread.set_priority",
        json!({ "pid": pid, "start_time": start, "tid": tid, "priority": priority }),
    )
}

#[tauri::command]
fn thread_set_boost(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    tid: u32,
    enabled: bool,
) -> Result<serde_json::Value, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "thread.set_boost",
        json!({ "pid": pid, "start_time": start, "tid": tid, "enabled": enabled }),
    )
}

#[tauri::command]
fn thread_set_affinity(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    tid: u32,
    mask: u64,
) -> Result<serde_json::Value, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    service_call(
        &state,
        "thread.set_affinity",
        json!({ "pid": pid, "start_time": start, "tid": tid, "mask": mask }),
    )
}

#[tauri::command]
fn set_keep_awake(enabled: bool) -> Result<(), UiError> {
    KEEP_AWAKE.store(enabled, Ordering::Relaxed);
    KEEP_AWAKE_THREAD.call_once(|| {
        std::thread::spawn(|| loop {
            aequalis_win::set_keep_awake(KEEP_AWAKE.load(Ordering::Relaxed));
            std::thread::sleep(std::time::Duration::from_secs(5));
        });
    });
    Ok(())
}

#[tauri::command]
fn set_affinity(
    state: State<'_, AppState>,
    pid: u32,
    start_time: String,
    mask: u64,
) -> Result<ActionResult, UiError> {
    let start: u64 = start_time
        .parse()
        .map_err(|_| UiError::new(error_code::INVALID_ARGUMENT, "invalid startTime"))?;
    {
        let mut guard = lock(&state.client);
        if guard.is_none() {
            *guard = Client::connect().ok();
        }
        if let Some(client) = guard.as_mut() {
            match client.call::<ActionResult>(
                "set_affinity",
                json!({ "pid": pid, "startTime": start_time, "mask": mask }),
            ) {
                Ok(result) => return Ok(result),
                Err(ClientError::Api { code, message }) => {
                    return Err(UiError::new(&code, message))
                }
                Err(_) => *guard = None,
            }
        }
    }

    aequalis_win::set_affinity(pid, start, mask).map_err(UiError::from_win)
}

#[tauri::command]
fn ledger_recent(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<LedgerEvent>, UiError> {
    let mut guard = lock(&state.client);
    if guard.is_none() {
        *guard = Client::connect().ok();
    }
    if let Some(client) = guard.as_mut() {
        match client
            .call::<Vec<LedgerEvent>>("ledger.recent", json!({ "limit": limit.unwrap_or(100) }))
        {
            Ok(events) => return Ok(events),
            Err(ClientError::Api { code, message }) => return Err(UiError::new(&code, message)),
            Err(_) => *guard = None,
        }
    }
    Ok(Vec::new())
}

#[tauri::command]
fn ledger_undo(state: State<'_, AppState>, id: Option<String>) -> Result<UndoResult, UiError> {
    let mut guard = lock(&state.client);
    if guard.is_none() {
        *guard = Client::connect().ok();
    }
    if let Some(client) = guard.as_mut() {
        match client.call::<UndoResult>("ledger.undo", json!({ "id": id })) {
            Ok(result) => return Ok(result),
            Err(ClientError::Api { code, message }) => return Err(UiError::new(&code, message)),
            Err(_) => *guard = None,
        }
    }
    Err(UiError::new(
        error_code::UNSUPPORTED,
        "本地模式没有操作账本，无法撤销",
    ))
}

fn service_call<T: serde::de::DeserializeOwned>(
    state: &AppState,
    cmd: &str,
    args: serde_json::Value,
) -> Result<T, UiError> {
    let mut guard = lock(&state.client);
    if guard.is_none() {
        *guard = Client::connect().ok();
    }
    let result = {
        let client = guard.as_mut().ok_or_else(|| {
            UiError::new(
                error_code::UNSUPPORTED,
                "该操作需要后台服务（aequalis-svc）",
            )
        })?;
        client.call::<T>(cmd, args)
    };
    match result {
        Ok(value) => Ok(value),
        Err(ClientError::Api { code, message }) => Err(UiError::new(&code, message)),
        Err(err) => {
            *guard = None;
            Err(UiError::new(
                error_code::UNSUPPORTED,
                format!("服务不可用：{err}"),
            ))
        }
    }
}

#[tauri::command]
fn rule_list(state: State<'_, AppState>) -> Result<Vec<Rule>, UiError> {
    service_call(&state, "rule.list", json!({}))
}

#[tauri::command]
fn rule_upsert(state: State<'_, AppState>, draft: RuleDraft) -> Result<RuleUpsertResult, UiError> {
    let args = serde_json::to_value(draft)
        .map_err(|err| UiError::new(error_code::INVALID_ARGUMENT, err.to_string()))?;
    service_call(&state, "rule.upsert", args)
}

#[tauri::command]
fn rule_delete(state: State<'_, AppState>, id: String) -> Result<serde_json::Value, UiError> {
    service_call(&state, "rule.delete", json!({ "id": id }))
}

#[tauri::command]
fn rule_set_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<serde_json::Value, UiError> {
    service_call(
        &state,
        "rule.set_enabled",
        json!({ "id": id, "enabled": enabled }),
    )
}

#[tauri::command]
fn rule_test(state: State<'_, AppState>, draft: RuleDraft) -> Result<RuleTestResult, UiError> {
    let args = serde_json::to_value(draft)
        .map_err(|err| UiError::new(error_code::INVALID_ARGUMENT, err.to_string()))?;
    service_call(&state, "rule.test", args)
}

#[tauri::command]
fn rule_apply(state: State<'_, AppState>, id: String) -> Result<RuleApplyResult, UiError> {
    service_call(&state, "rule.apply", json!({ "id": id }))
}

#[tauri::command]
fn rule_export(state: State<'_, AppState>) -> Result<String, UiError> {
    let value: serde_json::Value = service_call(&state, "rule.export", json!({}))?;
    Ok(value
        .get("json")
        .and_then(|json| json.as_str())
        .unwrap_or_default()
        .to_string())
}

#[tauri::command]
fn rule_import(
    state: State<'_, AppState>,
    json_text: String,
) -> Result<serde_json::Value, UiError> {
    service_call(&state, "rule.import", json!({ "json": json_text }))
}

#[tauri::command]
fn launch_process(image: String) -> Result<(), UiError> {
    std::process::Command::new(&image)
        .spawn()
        .map(|_| ())
        .map_err(|err| UiError::new(error_code::INTERNAL, format!("启动 {image} 失败: {err}")))
}

#[tauri::command]
fn config_get(state: State<'_, AppState>) -> Result<ServiceConfig, UiError> {
    service_call(&state, "config.get", json!({}))
}

#[tauri::command]
fn config_set(state: State<'_, AppState>, config: ServiceConfig) -> Result<ServiceConfig, UiError> {
    let args = serde_json::to_value(config)
        .map_err(|err| UiError::new(error_code::INVALID_ARGUMENT, err.to_string()))?;
    service_call(&state, "config.set", args)
}

#[tauri::command]
fn power_status(state: State<'_, AppState>) -> Result<PowerStatus, UiError> {
    service_call(&state, "power.status", json!({}))
}

#[tauri::command]
fn power_set(state: State<'_, AppState>, guid: String) -> Result<PowerStatus, UiError> {
    service_call(&state, "power.set", json!({ "guid": guid }))
}

#[tauri::command]
fn power_overlay(state: State<'_, AppState>) -> Result<serde_json::Value, UiError> {
    service_call(&state, "power.overlay", json!({}))
}

#[tauri::command]
fn power_set_overlay(
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<serde_json::Value, UiError> {
    service_call(&state, "power.set_overlay", json!({ "enabled": enabled }))
}

#[tauri::command]
fn mem_trim(state: State<'_, AppState>, min_mb: Option<u64>) -> Result<MemTrimResult, UiError> {
    service_call(&state, "mem.trim", json!({ "min_mb": min_mb }))
}

#[tauri::command]
fn overlay_metrics(state: State<'_, AppState>) -> Result<OverlayMetrics, UiError> {
    // The service may run in session 0 (SCM/SYSTEM); ask this user-session
    // process for the real foreground PID.
    let foreground_pid = aequalis_win::foreground_pid();
    service_call(
        &state,
        "overlay.metrics",
        json!({ "foregroundPid": foreground_pid }),
    )
}

#[tauri::command]
fn overlay_toggle(app: tauri::AppHandle, show: Option<bool>, interactive: Option<bool>) -> bool {
    use tauri::Manager;
    let Some(window) = app.get_webview_window("overlay") else {
        return false;
    };
    let visible = show.unwrap_or(!window.is_visible().unwrap_or(false));
    if visible {
        let _ = window.show();
        let _ = window.set_always_on_top(true);
        #[cfg(windows)]
        {
            let click_through = !interactive.unwrap_or(false);
            set_overlay_click_through(click_through);
            // Some window-show paths reset the extended style after the show
            // request; re-apply once more on the next frame.
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(150));
                set_overlay_click_through(click_through);
            });
        }
    } else {
        let _ = window.hide();
    }
    visible
}

#[tauri::command]
fn overlay_set_interactive(app: tauri::AppHandle, interactive: bool) -> bool {
    let _ = app;
    #[cfg(windows)]
    set_overlay_click_through(!interactive);
    interactive
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "Aequalis";

#[tauri::command]
fn autostart_get() -> bool {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        return hkcu
            .open_subkey(RUN_KEY)
            .ok()
            .and_then(|key| key.get_value::<String, _>(RUN_VALUE).ok())
            .is_some();
    }
    #[cfg(not(windows))]
    false
}

#[tauri::command]
fn autostart_set(enabled: bool) -> Result<(), UiError> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let exe = std::env::current_exe()
            .map_err(|err| UiError::new(error_code::INTERNAL, err.to_string()))?;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey(RUN_KEY)
            .map_err(|err| UiError::new(error_code::INTERNAL, err.to_string()))?;
        if enabled {
            let command = format!("\"{}\" --tray", exe.display());
            key.set_value(RUN_VALUE, &command)
                .map_err(|err| UiError::new(error_code::INTERNAL, err.to_string()))?;
        } else {
            let _ = key.delete_value(RUN_VALUE);
        }
        return Ok(());
    }
    #[cfg(not(windows))]
    Err(UiError::new(error_code::UNSUPPORTED, "仅支持 Windows"))
}

/// Keep a small per-user journal of GPU preference edits so the uninstaller can
/// offer to restore only the value Aequalis changed. The file is a TSV of
/// `image<TAB>original-gpu-preference` (empty = value absent).
fn record_gpu_preference_journal(image: &str, current: &str) {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let directory = std::path::PathBuf::from(local).join("Aequalis");
    if std::fs::create_dir_all(&directory).is_err() {
        return;
    }
    let path = directory.join("gpu-preference-backup.tsv");
    if let Ok(existing) = std::fs::read_to_string(&path) {
        if existing
            .lines()
            .any(|line| line.split('\t').next() == Some(image))
        {
            return;
        }
    }
    let original = current
        .split(';')
        .find_map(|part| part.trim().strip_prefix("GpuPreference="))
        .unwrap_or("");
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        let _ = writeln!(file, "{image}\t{original}");
    }
}

#[tauri::command]
fn gpu_preference_get(image: String) -> Result<String, UiError> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let Ok(key) = hkcu.open_subkey("Software\\Microsoft\\DirectX\\UserGpuPreferences") else {
            return Ok("system".to_string());
        };
        let value: String = key.get_value(&image).unwrap_or_default();
        let preference = value
            .split(';')
            .find_map(|part| part.strip_prefix("GpuPreference="))
            .and_then(|part| part.parse::<u32>().ok());
        return Ok(match preference {
            Some(1) => "power",
            Some(2) => "high",
            _ => "system",
        }
        .to_string());
    }
    #[cfg(not(windows))]
    Err(UiError::new(error_code::UNSUPPORTED, "仅支持 Windows"))
}

#[tauri::command]
fn gpu_preference_set(image: String, preference: String) -> Result<String, UiError> {
    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let value = match preference.as_str() {
            "system" => None,
            "power" => Some("GpuPreference=1;"),
            "high" => Some("GpuPreference=2;"),
            other => {
                return Err(UiError::new(
                    error_code::INVALID_ARGUMENT,
                    format!("unknown GPU preference {other}"),
                ))
            }
        };
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey("Software\\Microsoft\\DirectX\\UserGpuPreferences")
            .map_err(|err| UiError::new(error_code::INTERNAL, err.to_string()))?;
        let current: String = key.get_value(&image).unwrap_or_default();
        let original = current
            .split(';')
            .find_map(|part| part.trim().strip_prefix("GpuPreference="))
            .unwrap_or("");
        let unchanged = match preference.as_str() {
            "system" => original.is_empty(),
            "power" => original == "1",
            "high" => original == "2",
            _ => false,
        };
        if unchanged {
            return Ok(preference);
        }
        record_gpu_preference_journal(&image, &current);
        let mut parts: Vec<String> = current
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty() && !part.starts_with("GpuPreference="))
            .map(str::to_string)
            .collect();
        if let Some(value) = value {
            parts.push(value.trim_end_matches(';').to_string());
        }
        let combined = if parts.is_empty() {
            String::new()
        } else {
            format!("{};", parts.join(";"))
        };
        if combined.is_empty() {
            let _ = key.delete_value(&image);
        } else {
            key.set_value(&image, &combined)
                .map_err(|err| UiError::new(error_code::INTERNAL, err.to_string()))?;
        }
        return Ok(preference);
    }
    #[cfg(not(windows))]
    Err(UiError::new(error_code::UNSUPPORTED, "仅支持 Windows"))
}

#[tauri::command]
fn install_service() -> Result<String, UiError> {
    let exe = std::env::current_exe()
        .map_err(|err| UiError::new(error_code::INTERNAL, err.to_string()))?;
    let Some(directory) = exe.parent() else {
        return Err(UiError::new(error_code::INTERNAL, "无法定位应用目录"));
    };
    let service = directory.join("aequalis-svc.exe");
    if !service.exists() {
        return Err(UiError::new(
            error_code::UNSUPPORTED,
            format!("同目录缺少 {}", service.display()),
        ));
    }

    let path = service.display().to_string().replace('\'', "''");
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
$svc = '{path}'
Get-Process aequalis-svc -ErrorAction SilentlyContinue | Stop-Process -Force
Stop-Service -Name 'AequalisSvc' -Force -ErrorAction SilentlyContinue
sc.exe delete AequalisSvc 2>$null | Out-Null
Start-Sleep -Milliseconds 800
$src = Join-Path $env:LOCALAPPDATA 'Aequalis'
$dst = Join-Path $env:SystemRoot 'System32\config\systemprofile\AppData\Local\Aequalis'
if ((Test-Path (Join-Path $src 'aequalis.db')) -and -not (Test-Path (Join-Path $dst 'aequalis.db'))) {{
    New-Item -ItemType Directory -Force -Path $dst | Out-Null
    Get-ChildItem -LiteralPath $src -Filter 'aequalis.db*' | Copy-Item -Destination $dst -Force
}}
$bin = '"' + $svc + '" --service'
New-Service -Name 'AequalisSvc' -BinaryPathName $bin -DisplayName 'Aequalis Process Service' -StartupType Automatic | Out-Null
sc.exe failure AequalisSvc reset= 86400 actions= restart/2000/restart/5000/restart/15000 | Out-Null
Start-Service -Name 'AequalisSvc'
"#
    );
    let encoded = encode_powershell(&script);
    let parameters = windows::core::HSTRING::from(format!(
        "-NoProfile -ExecutionPolicy Bypass -EncodedCommand {encoded}"
    ));

    use windows::core::w;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            w!("powershell.exe"),
            &parameters,
            windows::core::PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(UiError::new(
            error_code::UNSUPPORTED,
            format!(
                "未能启动管理员 PowerShell（UAC 可能被取消，代码 {}）",
                result.0 as isize
            ),
        ));
    }
    Ok("已请求管理员权限；在 UAC 确认后会安装并启动系统服务，FPS 将可用".to_string())
}

#[tauri::command]
fn open_release_page() -> Result<(), UiError> {
    use windows::core::w;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let result = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("https://github.com/Majiko-Z/aequalis/releases/latest"),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if result.0 as isize <= 32 {
        return Err(UiError::new(
            error_code::UNSUPPORTED,
            "无法打开 GitHub 下载页",
        ));
    }
    Ok(())
}

fn encode_powershell(script: &str) -> String {
    let bytes: Vec<u8> = script
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    base64(&bytes)
}

fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        output.push(TABLE[(b[0] >> 2) as usize] as char);
        output.push(TABLE[(((b[0] & 0x03) << 4) | (b[1] >> 4)) as usize] as char);
        if chunk.len() > 1 {
            output.push(TABLE[(((b[1] & 0x0f) << 2) | (b[2] >> 6)) as usize] as char);
        } else {
            output.push('=');
        }
        if chunk.len() > 2 {
            output.push(TABLE[(b[2] & 0x3f) as usize] as char);
        } else {
            output.push('=');
        }
    }
    output
}

#[tauri::command]
fn service_available(state: State<'_, AppState>) -> bool {
    ensure_client(&state)
}

#[cfg(windows)]
fn apply_dark_title_bar(window: &tauri::WebviewWindow) {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};

    if let Ok(hwnd) = window.hwnd() {
        let enabled: i32 = 1;
        // 20 = DWMWA_USE_IMMERSIVE_DARK_MODE (Win10 2004+), 19 = older builds.
        for attribute in [DWMWINDOWATTRIBUTE(20), DWMWINDOWATTRIBUTE(19)] {
            unsafe {
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    attribute,
                    &enabled as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<i32>() as u32,
                );
            }
        }
    }
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState::new())
        .setup(|app| {
            use tauri::{Emitter, Manager};

            ensure_local_service(app.state::<AppState>().inner());

            #[cfg(windows)]
            if let Some(window) = app.get_webview_window("main") {
                apply_dark_title_bar(&window);
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(900));
                    if let Some(window) = handle.get_webview_window("main") {
                        apply_dark_title_bar(&window);
                    }
                });
            }

            // Autostart means "live in the tray". Respect an explicit --show
            // (used for manual opening/automation); otherwise hide the main
            // window whenever the HKCU autostart entry exists, even if the app
            // was launched without the --tray argument.
            let args: Vec<String> = std::env::args().collect();
            let start_hidden = !args.iter().any(|arg| arg == "--show")
                && (args.iter().any(|arg| arg == "--tray") || autostart_get());
            if start_hidden {
                let handle = app.handle().clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    if let Some(window) = handle.get_webview_window("main") {
                        let _ = window.hide();
                    }
                });
            }

            let show =
                tauri::menu::MenuItem::with_id(app, "show", "显示主窗口", true, None::<&str>)?;
            let power =
                tauri::menu::MenuItem::with_id(app, "power", "切换性能模式", true, None::<&str>)?;
            let overlay = tauri::menu::MenuItem::with_id(
                app,
                "overlay",
                "显示/隐藏悬浮窗",
                true,
                None::<&str>,
            )?;
            let quit = tauri::menu::MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = tauri::menu::Menu::with_items(app, &[&show, &power, &overlay, &quit])?;

            let mut tray = tauri::tray::TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
                .tooltip("衡境 Aequalis")
                .on_tray_icon_event(|tray, event| {
                    use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(window) = tray.app_handle().get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                })
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "power" => {
                        let _ = app.emit("tray-action", "power");
                    }
                    "overlay" => {
                        let _ = app.emit("tray-action", "overlay");
                    }
                    "quit" => {
                        let state = app.state::<AppState>();
                        stop_local_service(state.inner());
                        app.exit(0);
                    }
                    _ => {}
                });
            if let Some(icon) =
                tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png")).ok()
            {
                tray = tray.icon(icon);
            } else if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            let _overlay_window = tauri::WebviewWindowBuilder::new(
                app,
                "overlay",
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("Aequalis Overlay")
            .inner_size(220.0, 34.0)
            .position(24.0, 24.0)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .maximizable(false)
            .visible(false)
            .build()?;

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" || window.label() == "overlay" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            svc_status,
            snapshot,
            topology,
            set_priority,
            set_affinity,
            set_cpu_limit,
            set_efficiency,
            set_io_priority,
            set_memory_priority,
            set_cpu_sets,
            set_suspended,
            set_gpu_priority,
            thread_list,
            thread_set_priority,
            thread_set_boost,
            thread_set_affinity,
            set_keep_awake,
            ledger_recent,
            ledger_undo,
            rule_list,
            rule_upsert,
            rule_delete,
            rule_set_enabled,
            rule_test,
            rule_apply,
            rule_export,
            rule_import,
            launch_process,
            config_get,
            config_set,
            power_status,
            power_set,
            power_overlay,
            power_set_overlay,
            mem_trim,
            overlay_metrics,
            overlay_toggle,
            overlay_set_interactive,
            autostart_get,
            autostart_set,
            gpu_preference_get,
            gpu_preference_set,
            install_service,
            open_release_page,
            service_available
        ])
        .run(tauri::generate_context!())
        .expect("error while running Aequalis");
}

#[cfg(windows)]
fn set_overlay_click_through(enabled: bool) {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT,
    };

    let hwnd = unsafe { FindWindowW(w!("Tauri Window"), w!("Aequalis Overlay")) };
    let Ok(hwnd) = hwnd else {
        return;
    };
    unsafe {
        let style = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let mut updated = style
            | WS_EX_LAYERED.0 as isize
            | WS_EX_TOOLWINDOW.0 as isize
            | WS_EX_TOPMOST.0 as isize;
        if enabled {
            updated |= WS_EX_TRANSPARENT.0 as isize;
        } else {
            updated &= !(WS_EX_TRANSPARENT.0 as isize);
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}
