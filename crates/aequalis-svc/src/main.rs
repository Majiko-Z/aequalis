#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Aequalis service (M2: SQLite ledger, undo, drift detection, auth, ETW).
//!
//! Usage:
//!   aequalis-svc --dump      one JSON snapshot, then exit (for smoke tests)
//!   aequalis-svc --probe     NtQuery diagnostic line
//!   aequalis-svc --bench     10 sampler iterations with timings
//!   aequalis-svc             sample at 1 Hz and serve the pipe
//!   aequalis-svc --service   run under the Service Control Manager

mod etw;
mod fps_etw;
mod gpu_usage;

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aequalis_ipc::{
    error_code, ActionResult, LedgerEvent, MemTrimResult, OverlayMetrics, PowerStatus, ProcInfo,
    Request, Response, Rule, RuleApplyResult, RuleDraft, RuleMatch, RuleTestResult,
    RuleUpsertResult, ServiceConfig, ServiceStatus, SetAffinityArgs, SetPriorityArgs, Snapshot,
    UndoArgs, UndoResult, PIPE_PATH, PROTOCOL_VERSION,
};
use aequalis_store::{DesiredState, Store};
use aequalis_win::{
    list_threads, read_affinity, read_cpu_sets, read_efficiency, read_gpu_priority,
    read_io_priority, read_memory_priority, read_priority, set_affinity, set_cpu_sets,
    set_efficiency, set_gpu_priority, set_io_priority, set_memory_priority, set_priority,
    set_suspended, set_thread_affinity, set_thread_boost, set_thread_priority, topology, Priority,
    Sampler,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FILE_FLAGS_AND_ATTRIBUTES, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};

struct ServiceState {
    snapshot: Arc<RwLock<Snapshot>>,
    store: Arc<Mutex<Store>>,
    invalidator: Arc<Mutex<HashSet<u32>>>,
    rules: Arc<RwLock<Vec<Rule>>>,
    config: Arc<RwLock<ServiceConfig>>,
    fps: Option<Arc<fps_etw::FpsCounter>>,
    foreground: Arc<AtomicU32>,
    cpu_limits: Arc<Mutex<HashMap<(u32, u64), isize>>>,
    suspended: Arc<Mutex<HashSet<(u32, u64)>>>,
    service_sid: Option<Vec<u8>>,
    allowed_client_image: Option<PathBuf>,
    enforce_auth: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--probe") {
        println!("{}", aequalis_win::nt::debug_probe());
        return;
    }
    if args.iter().any(|a| a == "--dump") {
        dump();
        return;
    }
    if args.iter().any(|a| a == "--bench") {
        bench();
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!(
            "aequalis-svc {} — --dump | --probe | --bench | --allow-any-client | --service",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    let allow_any_client = args.iter().any(|a| a == "--allow-any-client");
    if args.iter().any(|a| a == "--service") {
        if let Err(err) = service_mode::run() {
            log_line(&format!("service dispatcher failed: {err}"));
            std::process::exit(1);
        }
        return;
    }
    serve(!allow_any_client);
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

/// Release builds have no console. Everything the service says goes to a
/// rolling log next to the database; debug builds also echo to the terminal.
fn log_line(message: &str) {
    if let Some(path) = log_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{} {}", now_ms(), message);
        }
    }
    #[cfg(debug_assertions)]
    println!("{message}");
}

fn log_path() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA")
        .ok()
        .map(|base| PathBuf::from(base).join("Aequalis").join("svc.log"))
}

static EVENT_COUNTER: AtomicU64 = AtomicU64::new(0);

fn new_id(ts: u64) -> String {
    let n = EVENT_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{ts:x}-{n:x}")
}

fn bench() {
    let mut sampler = Sampler::with_source("bench");
    let first = sampler.sample();
    println!("first snapshot: {} processes", first.process_count);
    let mut total = 0u128;
    for index in 0..10 {
        thread::sleep(Duration::from_millis(1000));
        let started = Instant::now();
        let snapshot = sampler.sample();
        let elapsed = started.elapsed().as_micros();
        total += elapsed;
        println!(
            "{index}: {} processes, {elapsed} us",
            snapshot.process_count
        );
    }
    println!("average {} us", total / 10);
}

fn dump() {
    let mut sampler = Sampler::with_source("service");
    let _ = sampler.sample(); // baseline
    thread::sleep(Duration::from_millis(1000));
    let snapshot = sampler.sample();
    println!(
        "{}",
        serde_json::to_string_pretty(&snapshot).unwrap_or_default()
    );
}

fn store_path() -> PathBuf {
    std::env::var("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("Aequalis").join("aequalis.db"))
        .unwrap_or_else(|_| PathBuf::from("aequalis.db"))
}

fn apply_desired(snapshot: &mut Snapshot, desired: &HashMap<(u32, u64), DesiredState>) {
    for process in &mut snapshot.processes {
        let Some(state) = desired.get(&(process.pid, process.start_time)) else {
            continue;
        };
        process.managed = true;
        let priority_ok = state
            .priority
            .as_deref()
            .map_or(true, |want| process.priority.as_deref() == Some(want));
        let affinity_ok = state.affinity.as_deref().map_or(true, |want| {
            process
                .affinity_mask
                .map(|mask| format!("0x{mask:X}") == want)
                .unwrap_or(false)
        });
        let efficiency_ok = state
            .efficiency
            .as_deref()
            .map_or(true, |want| process.efficiency_mode == Some(want == "on"));
        let io_ok = state
            .io_priority
            .as_deref()
            .map_or(true, |want| process.io_priority.as_deref() == Some(want));
        let memory_ok = state.memory_priority.as_deref().map_or(true, |want| {
            process.memory_priority.as_deref() == Some(want)
        });
        let cpu_ok = state
            .cpu_sets
            .as_deref()
            .map_or(true, |want| cpu_sets_text(&process.cpu_sets) == want);
        let gpu_ok = state
            .gpu_priority
            .as_deref()
            .map_or(true, |want| process.gpu_priority.as_deref() == Some(want));
        process.drifted = !(priority_ok
            && affinity_ok
            && efficiency_ok
            && io_ok
            && memory_ok
            && cpu_ok
            && gpu_ok);
    }
}

#[derive(Default)]
struct ProBalanceState {
    hot: HashMap<(u32, u64), u8>,
    lowered: HashMap<(u32, u64), (String, Instant)>,
}

fn in_foreground_tree(process: &ProcInfo, processes: &[ProcInfo], foreground: u32) -> bool {
    let mut cursor = process.parent_pid;
    for _ in 0..8 {
        if cursor == 0 {
            return false;
        }
        if cursor == foreground {
            return true;
        }
        let Some(parent) = processes.iter().find(|candidate| candidate.pid == cursor) else {
            return false;
        };
        cursor = parent.parent_pid;
    }
    false
}

fn restore_lowered(
    snapshot: &Snapshot,
    entries: Vec<((u32, u64), (String, Instant))>,
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
) {
    for (key, (original, _)) in entries {
        let Some(process) = snapshot
            .processes
            .iter()
            .find(|process| process.pid == key.0 && process.start_time == key.1)
        else {
            continue;
        };
        if process.priority.as_deref() != Some("belowNormal") {
            continue;
        }
        let Some(priority) = Priority::parse(&original) else {
            continue;
        };
        if let Ok(result) = set_priority(process.pid, process.start_time, priority, false) {
            push_event(
                store,
                invalidator,
                process.pid,
                process.start_time,
                process.name.clone(),
                "priority",
                result.before.clone(),
                result.after.clone(),
                "probalance",
                format!("ProBalance 恢复: {}", result.message),
            );
        }
    }
}

fn probalance_tick(
    snapshot: &Snapshot,
    config: &ServiceConfig,
    state: &mut ProBalanceState,
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
    foreground: &AtomicU32,
) {
    if !config.probalance {
        let entries: Vec<_> = state.lowered.drain().collect();
        restore_lowered(snapshot, entries, store, invalidator);
        state.hot.clear();
        return;
    }

    // Session 0 (SCM/SYSTEM) can't see the interactive desktop; the UI pushes
    // its foreground PID with overlay metrics.
    let cached = foreground.load(Ordering::Relaxed);
    let foreground = if cached != 0 {
        Some(cached)
    } else {
        aequalis_win::foreground_pid()
    };
    let high_load = snapshot.system_cpu >= config.probalance_threshold;

    if high_load {
        for process in &snapshot.processes {
            if process.pid <= 4 || process.is_critical || !process.access {
                continue;
            }
            // Services live in session 0; never restrain them.
            if process.session == 0 {
                continue;
            }
            if let Some(pid) = foreground {
                if in_foreground_tree(process, &snapshot.processes, pid) {
                    continue;
                }
            }
            if config.probalance_exclusions.iter().any(|pattern| {
                aequalis_core::wildcard_match(pattern, &process.name)
                    || process
                        .image
                        .as_deref()
                        .is_some_and(|image| aequalis_core::wildcard_match(pattern, image))
            }) {
                continue;
            }
            if Some(process.pid) == foreground || process.cpu_percent < 2.0 {
                continue;
            }
            if state.lowered.len() >= config.probalance_max.max(1) as usize {
                continue;
            }
            let key = (process.pid, process.start_time);
            if state.lowered.contains_key(&key) {
                continue;
            }
            let count = state.hot.entry(key).or_insert(0);
            *count = count.saturating_add(1);
            if *count < 3 {
                continue;
            }
            let Some(original) = process.priority.as_deref() else {
                continue;
            };
            if original != "normal" && original != "aboveNormal" {
                continue;
            }
            match set_priority(
                process.pid,
                process.start_time,
                Priority::BelowNormal,
                false,
            ) {
                Ok(result) => {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "priority",
                        result.before.clone(),
                        result.after.clone(),
                        "probalance",
                        format!("ProBalance: {}", result.message),
                    );
                    state
                        .lowered
                        .insert(key, (original.to_string(), Instant::now()));
                    state.hot.remove(&key);
                }
                Err(err) => {
                    log_line(&format!("probalance lower {} failed: {err}", process.name));
                }
            }
        }
    } else {
        state.hot.clear();
    }

    let max_age = Duration::from_secs(config.probalance_max_secs.max(10));
    let expired: Vec<((u32, u64), (String, Instant))> = state
        .lowered
        .iter()
        .filter(|(_, (_, since))| since.elapsed() >= max_age)
        .map(|(key, value)| (*key, value.clone()))
        .collect();
    for (key, _) in &expired {
        state.lowered.remove(key);
    }
    if !expired.is_empty() {
        restore_lowered(snapshot, expired, store, invalidator);
    }

    if snapshot.system_cpu < config.probalance_threshold - 10.0 {
        let pending: Vec<((u32, u64), (String, Instant))> = state.lowered.drain().collect();
        restore_lowered(snapshot, pending, store, invalidator);
    }
}

fn trim_memory(snapshot: &Snapshot, min_mb: u64) -> MemTrimResult {
    let threshold = min_mb.saturating_mul(1024 * 1024);
    let mut result = MemTrimResult {
        trimmed: 0,
        failed: 0,
        freed_bytes: 0,
    };
    for process in &snapshot.processes {
        if process.pid <= 4 || process.is_critical || !process.access {
            continue;
        }
        if process.working_set < threshold {
            continue;
        }
        match aequalis_win::trim_process(process.pid, process.start_time) {
            Ok(freed) => {
                result.trimmed += 1;
                result.freed_bytes = result.freed_bytes.saturating_add(freed);
            }
            Err(err) => {
                result.failed += 1;
                log_line(&format!("trim {} failed: {err}", process.name));
            }
        }
    }
    result
}

#[derive(Default, Clone)]
struct DefaultActions {
    priority: Option<String>,
    affinity: Option<u64>,
}

fn rule_condition_met(
    rule: &Rule,
    process: &ProcInfo,
    foreground_pid: Option<u32>,
    on_ac: bool,
) -> bool {
    if rule.foreground_only && foreground_pid != Some(process.pid) {
        return false;
    }
    match rule.power_source.as_str() {
        "ac" => on_ac,
        "battery" => !on_ac,
        _ => true,
    }
}

fn watchdog_tick(
    snapshot: &Snapshot,
    rules: &[Rule],
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
    counters: &mut HashMap<(u32, u64, String), u32>,
    foreground_pid: Option<u32>,
    on_ac: bool,
) {
    let mut next = HashMap::new();
    for rule in rules {
        let Some(threshold) = rule.watchdog_cpu else {
            continue;
        };
        if !rule.enabled || rule.watchdog_action == "none" {
            continue;
        }
        for process in &snapshot.processes {
            if process.pid <= 4
                || process.is_critical
                || !process.access
                || !rule_matches_process(rule, process)
                || !rule_condition_met(rule, process, foreground_pid, on_ac)
                || process.cpu_percent < threshold
            {
                continue;
            }
            let key = (process.pid, process.start_time, rule.id.clone());
            let count = counters.get(&key).copied().unwrap_or(0).saturating_add(1);
            if count < rule.watchdog_secs.max(1) {
                next.insert(key, count);
                continue;
            }
            match rule.watchdog_action.as_str() {
                "lower" => {
                    if process.priority.as_deref() != Some("belowNormal") {
                        match set_priority(
                            process.pid,
                            process.start_time,
                            Priority::BelowNormal,
                            false,
                        ) {
                            Ok(result) => push_event(
                                store,
                                invalidator,
                                process.pid,
                                process.start_time,
                                process.name.clone(),
                                "priority",
                                result.before.clone(),
                                result.after.clone(),
                                &format!("watchdog:{}", rule.id),
                                format!(
                                    "Watchdog: {}% ≥ {}% 持续 {} 秒，降低优先级",
                                    process.cpu_percent, threshold, rule.watchdog_secs
                                ),
                            ),
                            Err(err) => {
                                log_line(&format!("watchdog lower {} failed: {err}", process.name))
                            }
                        }
                    }
                }
                "terminate" => {
                    match aequalis_win::terminate_process(process.pid, process.start_time) {
                        Ok(()) => log_line(&format!(
                            "watchdog {}: terminated {} ({}% ≥ {}% for {}s)",
                            rule.name,
                            process.name,
                            process.cpu_percent,
                            threshold,
                            rule.watchdog_secs
                        )),
                        Err(err) => log_line(&format!(
                            "watchdog {}: terminate {} failed: {err}",
                            rule.name, process.name
                        )),
                    }
                }
                "notify" => log_line(&format!(
                    "watchdog {}: {} {}% ≥ {}% for {}s",
                    rule.name, process.name, process.cpu_percent, threshold, rule.watchdog_secs
                )),
                _ => {}
            }
            next.insert(key, 0);
        }
    }
    *counters = next;
}

#[derive(Clone, Default)]
struct ConditionalApplied {
    priority: Option<String>,
    affinity: Option<u64>,
    efficiency: Option<bool>,
    io_priority: Option<String>,
    memory_priority: Option<String>,
    cpu_sets: Vec<u32>,
    gpu_priority: Option<String>,
}

fn cpu_sets_text(ids: &[u32]) -> String {
    if ids.is_empty() {
        "default".to_string()
    } else {
        ids.iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(",")
    }
}

fn parse_cpu_sets(text: &str) -> Vec<u32> {
    text.split(',')
        .filter_map(|part| part.trim().parse::<u32>().ok())
        .collect()
}

type ConditionalState = HashMap<(u32, u64, String), ConditionalApplied>;

fn restore_conditional(
    rule: &Rule,
    process: &mut ProcInfo,
    applied: &ConditionalApplied,
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
) {
    let source = format!("rule:{}", rule.id);
    if let (Some(want), Some(original)) = (&rule.priority, &applied.priority) {
        if process.priority.as_deref() == Some(want.as_str()) {
            if let Some(priority) = Priority::parse(original) {
                if let Ok(result) = set_priority(process.pid, process.start_time, priority, false) {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "priority",
                        result.before.clone(),
                        result.after.clone(),
                        &source,
                        format!("规则「{}」条件失效，恢复原优先级", rule.name),
                    );
                    process.priority = result.after.clone();
                }
            }
        }
    }
    if let (Some(text), Some(original)) = (&rule.affinity, &applied.affinity) {
        if parse_mask(text) == process.affinity_mask {
            if let Ok(result) = set_affinity(process.pid, process.start_time, *original) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "affinity",
                    result.before.clone(),
                    result.after.clone(),
                    &source,
                    format!("规则「{}」条件失效，恢复原亲和性", rule.name),
                );
                process.affinity_mask = Some(*original);
            }
        }
    }
    if let (Some(enabled), Some(original)) = (rule.efficiency_mode, applied.efficiency) {
        if process.efficiency_mode == Some(enabled) {
            if let Ok(result) = set_efficiency(process.pid, process.start_time, original) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "efficiency",
                    result.before.clone(),
                    result.after.clone(),
                    &source,
                    format!("规则「{}」条件失效，恢复原 Efficiency Mode", rule.name),
                );
                process.efficiency_mode = Some(original);
            }
        }
    }
    if let (Some(level), Some(original)) = (&rule.io_priority, &applied.io_priority) {
        if process.io_priority.as_deref() == Some(level.as_str()) {
            if let Ok(result) = set_io_priority(process.pid, process.start_time, original) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "io_priority",
                    result.before.clone(),
                    result.after.clone(),
                    &source,
                    format!("规则「{}」条件失效，恢复原 I/O 优先级", rule.name),
                );
                process.io_priority = Some(original.clone());
            }
        }
    }
    if let (Some(level), Some(original)) = (&rule.memory_priority, &applied.memory_priority) {
        if process.memory_priority.as_deref() == Some(level.as_str()) {
            if let Ok(result) = set_memory_priority(process.pid, process.start_time, original) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "memory_priority",
                    result.before.clone(),
                    result.after.clone(),
                    &source,
                    format!("规则「{}」条件失效，恢复原内存优先级", rule.name),
                );
                process.memory_priority = Some(original.clone());
            }
        }
    }
    if let Some(ids) = &rule.cpu_sets {
        if process.cpu_sets == *ids {
            if let Ok(result) = set_cpu_sets(process.pid, process.start_time, &applied.cpu_sets) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "cpu_sets",
                    result.before.clone(),
                    result.after.clone(),
                    &source,
                    format!("规则「{}」条件失效，恢复原 CPU Sets", rule.name),
                );
                process.cpu_sets = applied.cpu_sets.clone();
            }
        }
    }
    if let (Some(level), Some(original)) = (&rule.gpu_priority, &applied.gpu_priority) {
        if process.gpu_priority.as_deref() == Some(level.as_str()) {
            if let Ok(result) = set_gpu_priority(process.pid, process.start_time, original) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "gpu_priority",
                    result.before.clone(),
                    result.after.clone(),
                    &source,
                    format!("规则「{}」条件失效，恢复原 GPU 优先级", rule.name),
                );
                process.gpu_priority = result.after.clone();
            }
        }
    }
}

fn apply_rules(
    rules: &[Rule],
    defaults: &DefaultActions,
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
    cpu_limits: &Arc<Mutex<HashMap<(u32, u64), isize>>>,
    snapshot: &mut Snapshot,
    known: &mut HashSet<(u32, u64)>,
    conditional: &mut ConditionalState,
    apply_all: bool,
    foreground_pid: Option<u32>,
    on_ac: bool,
) {
    let mut next_known = HashSet::with_capacity(snapshot.processes.len());
    let mut instance_counts: HashMap<String, usize> = HashMap::new();
    for rule in rules {
        if rule.max_instances.is_some() {
            let count = snapshot
                .processes
                .iter()
                .filter(|process| process.pid > 4 && rule_matches_process(rule, process))
                .count();
            instance_counts.insert(rule.id.clone(), count);
        }
    }
    for process in &mut snapshot.processes {
        let key = (process.pid, process.start_time);
        let is_new = !known.contains(&key);
        next_known.insert(key);
        if process.pid <= 4 || process.is_critical || !process.access {
            continue;
        }
        let mut applied = false;
        for rule in rules {
            if !rule.enabled {
                continue;
            }
            let is_conditional = rule.foreground_only || rule.power_source != "any";
            if !apply_all && !is_new && !is_conditional {
                continue;
            }
            if !rule_matches_process(rule, process) {
                continue;
            }
            if !rule_condition_met(rule, process, foreground_pid, on_ac) {
                if is_conditional {
                    if let Some(applied) =
                        conditional.remove(&(process.pid, process.start_time, rule.id.clone()))
                    {
                        restore_conditional(rule, process, &applied, store, invalidator);
                    }
                }
                continue;
            }
            if is_new && !apply_all {
                if let Some(max_instances) = rule.max_instances {
                    let count = instance_counts.get(&rule.id).copied().unwrap_or(0);
                    if count > max_instances as usize {
                        match aequalis_win::terminate_process(process.pid, process.start_time) {
                            Ok(()) => log_line(&format!(
                                "instance limit {}: terminated {} ({} > {})",
                                rule.name, process.name, count, max_instances
                            )),
                            Err(err) => log_line(&format!(
                                "instance limit {}: terminate {} failed: {err}",
                                rule.name, process.name
                            )),
                        }
                        break;
                    }
                }
            }
            let before = ConditionalApplied {
                priority: process.priority.clone(),
                affinity: process.affinity_mask,
                efficiency: process.efficiency_mode,
                io_priority: process.io_priority.clone(),
                memory_priority: process.memory_priority.clone(),
                cpu_sets: process.cpu_sets.clone(),
                gpu_priority: process.gpu_priority.clone(),
            };
            let changed = apply_rule_to_process(store, invalidator, rule, process);
            if changed && is_conditional {
                conditional.insert((process.pid, process.start_time, rule.id.clone()), before);
            }
            if let Some(percent) = rule.cpu_limit {
                let key = (process.pid, process.start_time);
                let mut limits = cpu_limits.lock().ok();
                if limits
                    .as_ref()
                    .is_some_and(|limits| !limits.contains_key(&key))
                {
                    match aequalis_win::apply_cpu_limit(process.pid, process.start_time, percent) {
                        Ok(handle) => {
                            if let Some(limits) = limits.as_mut() {
                                limits.insert(key, handle);
                            }
                            log_line(&format!(
                                "rule {}: CPU limit {}% on {}",
                                rule.name, percent, process.name
                            ));
                        }
                        Err(err) => log_line(&format!(
                            "rule {}: CPU limit on {} failed: {err}",
                            rule.name, process.name
                        )),
                    }
                }
            }
            applied |= changed;
        }

        // Defaults only catch genuinely new processes; never re-apply on the
        // startup sweep, otherwise they would overwrite manual choices.
        if is_new && !apply_all && !applied {
            apply_defaults(store, invalidator, defaults, process);
        }
    }
    *known = next_known;
    conditional.retain(|(pid, start, _), _| {
        snapshot
            .processes
            .iter()
            .any(|process| process.pid == *pid && process.start_time == *start)
    });
}

fn apply_defaults(
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
    defaults: &DefaultActions,
    process: &mut ProcInfo,
) {
    if let Some(want) = &defaults.priority {
        if process.priority.as_deref() != Some(want.as_str()) {
            if let Some(priority) = Priority::parse(want) {
                if let Ok(result) = set_priority(process.pid, process.start_time, priority, false) {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "priority",
                        result.before.clone(),
                        result.after.clone(),
                        "default",
                        format!("默认优先级: {}", result.message),
                    );
                    process.priority = result.after.clone();
                }
            }
        }
    }
    if let Some(mask) = defaults.affinity {
        if process.affinity_mask != Some(mask) {
            if let Ok(result) = set_affinity(process.pid, process.start_time, mask) {
                push_event(
                    store,
                    invalidator,
                    process.pid,
                    process.start_time,
                    process.name.clone(),
                    "affinity",
                    result.before.clone(),
                    result.after.clone(),
                    "default",
                    format!("默认亲和性: {}", result.message),
                );
                process.affinity_mask = Some(mask);
            }
        }
    }
}

fn apply_rule_to_process(
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
    rule: &Rule,
    process: &mut ProcInfo,
) -> bool {
    let source = format!("rule:{}", rule.id);
    let mut changed = false;

    if let Some(want) = &rule.priority {
        if process.priority.as_deref() != Some(want.as_str()) {
            if let Some(priority) = Priority::parse(want) {
                match set_priority(process.pid, process.start_time, priority, false) {
                    Ok(result) => {
                        push_event(
                            store,
                            invalidator,
                            process.pid,
                            process.start_time,
                            process.name.clone(),
                            "priority",
                            result.before.clone(),
                            result.after.clone(),
                            &source,
                            format!("规则「{}」: {}", rule.name, result.message),
                        );
                        process.priority = result.after.clone();
                        changed = true;
                    }
                    Err(err) => log_line(&format!(
                        "rule {} priority on {} failed: {err}",
                        rule.id, process.name
                    )),
                }
            }
        }
    }

    if let Some(text) = &rule.affinity {
        if let Some(mask) = parse_mask(text) {
            if process.affinity_mask != Some(mask) {
                match set_affinity(process.pid, process.start_time, mask) {
                    Ok(result) => {
                        push_event(
                            store,
                            invalidator,
                            process.pid,
                            process.start_time,
                            process.name.clone(),
                            "affinity",
                            result.before.clone(),
                            result.after.clone(),
                            &source,
                            format!("规则「{}」: {}", rule.name, result.message),
                        );
                        process.affinity_mask = Some(mask);
                        changed = true;
                    }
                    Err(err) => log_line(&format!(
                        "rule {} affinity on {} failed: {err}",
                        rule.id, process.name
                    )),
                }
            }
        }
    }

    if let Some(enabled) = rule.efficiency_mode {
        if process.efficiency_mode != Some(enabled) {
            match set_efficiency(process.pid, process.start_time, enabled) {
                Ok(result) => {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "efficiency",
                        result.before.clone(),
                        result.after.clone(),
                        &source,
                        format!("规则「{}」: {}", rule.name, result.message),
                    );
                    process.efficiency_mode = Some(enabled);
                    changed = true;
                }
                Err(err) => log_line(&format!(
                    "rule {} efficiency on {} failed: {err}",
                    rule.id, process.name
                )),
            }
        }
    }

    if let Some(level) = &rule.io_priority {
        if process.io_priority.as_deref() != Some(level.as_str()) {
            match aequalis_win::set_io_priority(process.pid, process.start_time, level) {
                Ok(result) => {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "io_priority",
                        result.before.clone(),
                        result.after.clone(),
                        &source,
                        format!("规则「{}」: {}", rule.name, result.message),
                    );
                    process.io_priority = Some(level.clone());
                    changed = true;
                }
                Err(err) => log_line(&format!(
                    "rule {} io priority on {} failed: {err}",
                    rule.id, process.name
                )),
            }
        }
    }

    if let Some(level) = &rule.memory_priority {
        if process.memory_priority.as_deref() != Some(level.as_str()) {
            match aequalis_win::set_memory_priority(process.pid, process.start_time, level) {
                Ok(result) => {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "memory_priority",
                        result.before.clone(),
                        result.after.clone(),
                        &source,
                        format!("规则「{}」: {}", rule.name, result.message),
                    );
                    process.memory_priority = Some(level.clone());
                    changed = true;
                }
                Err(err) => log_line(&format!(
                    "rule {} memory priority on {} failed: {err}",
                    rule.id, process.name
                )),
            }
        }
    }

    if let Some(ids) = &rule.cpu_sets {
        if process.cpu_sets != *ids {
            match set_cpu_sets(process.pid, process.start_time, ids) {
                Ok(result) => {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "cpu_sets",
                        result.before.clone(),
                        result.after.clone(),
                        &source,
                        format!("规则「{}」: {}", rule.name, result.message),
                    );
                    process.cpu_sets = ids.clone();
                    changed = true;
                }
                Err(err) => log_line(&format!(
                    "rule {} cpu sets on {} failed: {err}",
                    rule.id, process.name
                )),
            }
        }
    }

    if let Some(level) = &rule.gpu_priority {
        if process.gpu_priority.as_deref() != Some(level.as_str()) {
            match set_gpu_priority(process.pid, process.start_time, level) {
                Ok(result) => {
                    push_event(
                        store,
                        invalidator,
                        process.pid,
                        process.start_time,
                        process.name.clone(),
                        "gpu_priority",
                        result.before.clone(),
                        result.after.clone(),
                        &source,
                        format!("规则「{}」: {}", rule.name, result.message),
                    );
                    process.gpu_priority = result.after.clone();
                    changed = true;
                }
                Err(err) => log_line(&format!(
                    "rule {} gpu priority on {} failed: {err}",
                    rule.id, process.name
                )),
            }
        }
    }

    if changed {
        if let Ok(store) = store.lock() {
            let _ = store.bump_rule_hit(&rule.id, now_ms());
        }
    }
    changed
}

fn refresh_rules(state: &ServiceState) {
    if let Ok(store) = state.store.lock() {
        if let Ok(all) = store.list_rules() {
            if let Ok(mut cache) = state.rules.write() {
                *cache = all.into_iter().filter(|rule| rule.enabled).collect();
            }
        }
    }
}

fn rule_matches_process(rule: &Rule, process: &ProcInfo) -> bool {
    aequalis_core::rule_matches_full(
        rule,
        &process.name,
        process.image.as_deref(),
        process.command_line.as_deref(),
        process.publisher.as_deref(),
    )
}

fn rule_matches_now(rule: &Rule, process: &ProcInfo) -> bool {
    process.pid > 4 && !process.is_critical && rule_matches_process(rule, process)
}

fn rule_match_info(process: &ProcInfo) -> RuleMatch {
    RuleMatch {
        pid: process.pid,
        start_time: process.start_time,
        image: process.name.clone(),
        priority: process.priority.clone(),
        affinity: process.affinity_mask.map(|mask| format!("0x{mask:X}")),
    }
}

fn apply_rule_now(state: &ServiceState, rule: &Rule) -> RuleApplyResult {
    // Conditional rules are owned by the sampler tick so original values can
    // be recorded for rollback when the condition later turns false.
    if rule.foreground_only || rule.power_source != "any" {
        return RuleApplyResult {
            matched: 0,
            applied: 0,
            message: "条件规则将在下一采样周期按条件应用".to_string(),
        };
    }
    let processes: Vec<ProcInfo> = state
        .snapshot
        .read()
        .map(|snapshot| snapshot.processes.clone())
        .unwrap_or_default();
    let mut matched = 0u32;
    let mut applied = 0u32;
    let cached = state.foreground.load(Ordering::Relaxed);
    let foreground_pid = if cached != 0 {
        Some(cached)
    } else {
        aequalis_win::foreground_pid()
    };
    let on_ac = aequalis_win::on_ac_power();
    for mut process in processes {
        if !rule_matches_now(rule, &process) {
            continue;
        }
        if !rule_condition_met(rule, &process, foreground_pid, on_ac) {
            continue;
        }
        matched += 1;
        if apply_rule_to_process(&state.store, &state.invalidator, rule, &mut process) {
            applied += 1;
        }
    }
    RuleApplyResult {
        matched,
        applied,
        message: format!("匹配 {matched} 个进程，调整 {applied} 个"),
    }
}

fn serve(enforce_auth: bool) {
    log_line(&format!(
        "aequalis-svc {} starting",
        env!("CARGO_PKG_VERSION")
    ));
    log_line(&format!("pipe: {PIPE_PATH}"));
    if !enforce_auth {
        log_line("WARNING: --allow-any-client is set; pipe authentication is disabled");
    }

    let snapshot = Arc::new(RwLock::new(Snapshot {
        ts_ms: 0,
        system_cpu: 0.0,
        logical_cpus: 1,
        total_memory: 0,
        available_memory: 0,
        process_count: 0,
        sampled_by: "service".to_string(),
        processes: Vec::new(),
    }));

    let store = match Store::open(&store_path()) {
        Ok(store) => store,
        Err(err) => {
            log_line(&format!(
                "ledger open failed: {err}; falling back to in-memory"
            ));
            Store::open_in_memory().expect("in-memory ledger")
        }
    };
    let store = Arc::new(Mutex::new(store));

    let initial_rules: Vec<Rule> = store
        .lock()
        .map(|store| store.list_rules().unwrap_or_default())
        .unwrap_or_default()
        .into_iter()
        .filter(|rule| rule.enabled)
        .collect();
    let rules = Arc::new(RwLock::new(initial_rules));
    log_line(&format!(
        "rules loaded: {}",
        rules.read().map(|r| r.len()).unwrap_or(0)
    ));

    let config: ServiceConfig = store
        .lock()
        .ok()
        .and_then(|store| store.get_setting("config").ok().flatten())
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default();
    let config = Arc::new(RwLock::new(config));

    let mut sampler = Sampler::with_source("service");
    let invalidator = sampler.invalidator();

    let (etw_tx, etw_rx) = std::sync::mpsc::channel();
    let etw_active = match etw::start(etw_tx) {
        Ok(()) => {
            log_line("ETW: active (Microsoft-Windows-Kernel-Process)");
            true
        }
        Err(err) => {
            log_line(&format!(
                "ETW: unavailable ({err}); falling back to 1 Hz polling"
            ));
            false
        }
    };

    let fps = match fps_etw::start() {
        Ok(counter) => {
            log_line("FPS: active (DxgKrnl Present_Info over ETW)");
            Some(counter)
        }
        Err(err) => {
            log_line(&format!(
                "FPS: unavailable ({err}); overlay falls back to RTSS if present"
            ));
            None
        }
    };

    match gpu_usage::start() {
        Ok(()) => log_line("GPU: active (PDH GPU Engine utilization)"),
        Err(err) => log_line(&format!("GPU: unavailable ({err})")),
    }

    let foreground = Arc::new(AtomicU32::new(0));
    let cpu_limits: Arc<Mutex<HashMap<(u32, u64), isize>>> = Arc::new(Mutex::new(HashMap::new()));
    let suspended: Arc<Mutex<HashSet<(u32, u64)>>> = Arc::new(Mutex::new(HashSet::new()));
    {
        let snapshot = Arc::clone(&snapshot);
        let store = Arc::clone(&store);
        let invalidator = Arc::clone(&invalidator);
        let rules = Arc::clone(&rules);
        let config = Arc::clone(&config);
        let foreground_task = Arc::clone(&foreground);
        let cpu_limits_task = Arc::clone(&cpu_limits);
        let suspended_task = Arc::clone(&suspended);
        thread::spawn(move || {
            let _ = sampler.sample();
            let mut known: HashSet<(u32, u64)> = HashSet::new();
            let mut apply_all = true;
            let mut probalance = ProBalanceState::default();
            let mut last_trim = Instant::now();
            let mut gaming_active = false;
            let mut watchdog: HashMap<(u32, u64, String), u32> = HashMap::new();
            let mut conditional = ConditionalState::new();
            let mut timer_resolution_applied: Option<bool> = None;
            loop {
                if etw_active {
                    let _ = etw_rx.recv_timeout(Duration::from_millis(1000));
                    while etw_rx.try_recv().is_ok() {}
                } else {
                    thread::sleep(Duration::from_millis(1000));
                }
                let mut next = sampler.sample();
                if let Ok(mut limits) = cpu_limits_task.lock() {
                    let live: HashSet<(u32, u64)> = next
                        .processes
                        .iter()
                        .map(|process| (process.pid, process.start_time))
                        .collect();
                    limits.retain(|key, handle| {
                        if live.contains(key) {
                            true
                        } else {
                            aequalis_win::release_cpu_limit(*handle);
                            false
                        }
                    });
                }
                let current = config
                    .read()
                    .map(|config| config.clone())
                    .unwrap_or_default();
                let defaults = DefaultActions {
                    priority: current.default_priority.clone(),
                    affinity: current.default_affinity.as_deref().and_then(parse_mask),
                };
                let cached_foreground = foreground_task.load(Ordering::Relaxed);
                let foreground_pid = if cached_foreground != 0 {
                    Some(cached_foreground)
                } else {
                    aequalis_win::foreground_pid()
                };
                let gaming_match = current.gaming_mode
                    && foreground_pid
                        .and_then(|pid| {
                            next.processes
                                .iter()
                                .find(|process| process.pid == pid)
                                .map(|process| process.name.as_str())
                        })
                        .is_some_and(|name| {
                            current
                                .gaming_patterns
                                .iter()
                                .any(|pattern| aequalis_core::wildcard_match(pattern, name))
                        });
                if gaming_match != gaming_active {
                    match aequalis_win::set_overlay_performance(gaming_match) {
                        Ok(active) => {
                            gaming_active = active;
                            log_line(&format!(
                                "gaming mode: performance overlay {}",
                                if active { "on" } else { "off" }
                            ));
                        }
                        Err(err) => log_line(&format!("gaming mode overlay failed: {err}")),
                    }
                }
                aequalis_win::set_keep_awake(current.keep_awake);
                if timer_resolution_applied != Some(current.timer_resolution) {
                    match aequalis_win::set_timer_resolution(current.timer_resolution) {
                        Ok((actual, current_res)) => {
                            timer_resolution_applied = Some(current.timer_resolution);
                            log_line(&format!(
                                "timer resolution: {} (requested={}, actual={}, current={})",
                                if current.timer_resolution {
                                    "on"
                                } else {
                                    "off"
                                },
                                if current.timer_resolution {
                                    5000
                                } else {
                                    15625
                                },
                                actual,
                                current_res
                            ));
                        }
                        Err(err) => log_line(&format!("timer resolution failed: {err}")),
                    }
                }
                let rule_list = rules.read().map(|rules| rules.clone()).unwrap_or_default();
                let on_ac = aequalis_win::on_ac_power();
                apply_rules(
                    &rule_list,
                    &defaults,
                    &store,
                    &invalidator,
                    &cpu_limits_task,
                    &mut next,
                    &mut known,
                    &mut conditional,
                    apply_all,
                    foreground_pid,
                    on_ac,
                );
                apply_all = false;

                watchdog_tick(
                    &next,
                    &rule_list,
                    &store,
                    &invalidator,
                    &mut watchdog,
                    foreground_pid,
                    on_ac,
                );

                probalance_tick(
                    &next,
                    &current,
                    &mut probalance,
                    &store,
                    &invalidator,
                    &foreground_task,
                );
                if current.mem_trim_auto
                    && last_trim.elapsed()
                        >= Duration::from_secs(current.mem_trim_interval_min.max(1) as u64 * 60)
                {
                    let result = trim_memory(&next, current.mem_trim_min_mb);
                    log_line(&format!(
                        "auto memory trim: {} trimmed, {} failed, {} MB freed",
                        result.trimmed,
                        result.failed,
                        result.freed_bytes / (1024 * 1024)
                    ));
                    last_trim = Instant::now();
                }

                if let Ok(store) = store.lock() {
                    if let Ok(desired) = store.desired_all() {
                        apply_desired(&mut next, &desired);
                    }
                }
                if let Ok(mut set) = suspended_task.lock() {
                    let live: HashSet<(u32, u64)> = next
                        .processes
                        .iter()
                        .map(|process| (process.pid, process.start_time))
                        .collect();
                    set.retain(|key| live.contains(key));
                    for process in &mut next.processes {
                        process.suspended = set.contains(&(process.pid, process.start_time));
                    }
                }
                if let Ok(mut guard) = snapshot.write() {
                    *guard = next;
                }
            }
        });
    }

    let state = Arc::new(ServiceState {
        snapshot,
        store,
        invalidator,
        rules,
        config,
        fps,
        foreground,
        cpu_limits,
        suspended,
        service_sid: aequalis_win::auth::current_user_sid(),
        allowed_client_image: std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(|parent| parent.join("aequalis.exe"))),
        enforce_auth,
    });

    log_line("ready");
    loop {
        match accept_client() {
            Some(handle) => {
                let state = Arc::clone(&state);
                let raw = handle.0 as isize;
                thread::spawn(move || handle_client(HANDLE(raw as *mut std::ffi::c_void), state));
            }
            None => thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn accept_client() -> Option<HANDLE> {
    let mut name: Vec<u16> = PIPE_PATH.encode_utf16().collect();
    name.push(0);

    // A SYSTEM service's default DACL only lets SYSTEM/Administrators open the
    // pipe. Interactive users must be able to connect without elevating the UI
    // (the client image is still checked by authorize_client).
    let mut descriptor = PSECURITY_DESCRIPTOR(std::ptr::null_mut());
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;IU)"),
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )
    };
    let security = if converted.is_ok() && !descriptor.0.is_null() {
        Some(SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        })
    } else {
        log_line("pipe security descriptor conversion failed; using default DACL");
        None
    };

    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(name.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(PIPE_ACCESS_DUPLEX.0),
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            8,
            64 * 1024,
            64 * 1024,
            0,
            security
                .as_ref()
                .map(|value| value as *const SECURITY_ATTRIBUTES),
        )
    };
    if !descriptor.0.is_null() {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        }
    }
    if handle.is_invalid() {
        log_line("CreateNamedPipeW failed");
        return None;
    }

    match unsafe { ConnectNamedPipe(handle, None) } {
        Ok(()) => Some(handle),
        Err(err) if is_client_connected(&err) => Some(handle),
        Err(_) => {
            unsafe {
                let _ = CloseHandle(handle);
            }
            None
        }
    }
}

fn is_client_connected(err: &windows::core::Error) -> bool {
    (err.code().0 as u32 & 0xFFFF) == 535 // ERROR_PIPE_CONNECTED
}

fn authorize_client(
    handle: HANDLE,
    service_sid: &Option<Vec<u8>>,
    allowed_image: Option<&PathBuf>,
) -> Result<aequalis_win::auth::ClientIdentity, String> {
    let identity = aequalis_win::auth::client_identity(handle)?;
    let base = identity
        .image
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if base != "aequalis.exe" {
        return Err(format!(
            "客户端镜像 {base:?} 不在允许列表（只接受 aequalis.exe）"
        ));
    }
    if let Some(expected) = allowed_image {
        if !same_windows_path(&identity.image, expected) {
            return Err(format!(
                "客户端路径 {} 与允许的 {} 不一致",
                identity.image,
                expected.display()
            ));
        }
    }
    if let Some(service_sid) = service_sid {
        if !aequalis_win::auth::is_system_sid(service_sid)
            && !aequalis_win::auth::same_sid(service_sid, &identity.user_sid)
        {
            return Err("客户端与服务运行用户不一致".to_string());
        }
    }
    Ok(identity)
}

fn same_windows_path(client: &str, expected: &PathBuf) -> bool {
    let client = client.replace('/', "\\").to_ascii_lowercase();
    let expected = expected
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    client == expected
}

#[derive(Serialize)]
struct SnapshotReply<'a> {
    v: u32,
    id: u64,
    ok: bool,
    data: &'a Snapshot,
}

fn handle_client(handle: HANDLE, state: Arc<ServiceState>) {
    if state.enforce_auth {
        match authorize_client(
            handle,
            &state.service_sid,
            state.allowed_client_image.as_ref(),
        ) {
            Ok(identity) => {
                log_line(&format!(
                    "client accepted: pid={} image={}",
                    identity.pid, identity.image
                ));
            }
            Err(reason) => {
                log_line(&format!("client rejected: {reason}"));
                unsafe {
                    let _ = CloseHandle(handle);
                }
                return;
            }
        }
    }

    let file = unsafe { File::from_raw_handle(handle.0 as std::os::windows::raw::HANDLE) };
    let mut writer = match file.try_clone() {
        Ok(writer) => writer,
        Err(_) => return,
    };
    let reader = BufReader::new(file);

    for line in reader.lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        // The snapshot is the hot path (1 Hz, ~100 KB). Serialize it directly
        // into the response instead of building a Value tree first.
        let mut frame = match serde_json::from_str::<Request>(&line) {
            Ok(request) if request.cmd == "snapshot" => match state.snapshot.read() {
                Ok(snapshot) => serde_json::to_vec(&SnapshotReply {
                    v: PROTOCOL_VERSION,
                    id: request.id,
                    ok: true,
                    data: &snapshot,
                })
                .unwrap_or_default(),
                Err(_) => serde_json::to_vec(&Response::err(
                    request.id,
                    error_code::INTERNAL,
                    "snapshot lock poisoned",
                ))
                .unwrap_or_default(),
            },
            Ok(request) => serde_json::to_vec(&dispatch(request, &state)).unwrap_or_default(),
            Err(err) => serde_json::to_vec(&Response::err(
                0,
                error_code::INVALID_ARGUMENT,
                format!("bad request: {err}"),
            ))
            .unwrap_or_default(),
        };
        frame.push(b'\n');
        if writer.write_all(&frame).is_err() || writer.flush().is_err() {
            break;
        }
    }
}

fn dispatch(request: Request, state: &Arc<ServiceState>) -> Response {
    let id = request.id;
    if request.v != PROTOCOL_VERSION {
        return Response::err(
            id,
            error_code::UNSUPPORTED,
            format!("protocol {} not supported", request.v),
        );
    }

    match request.cmd.as_str() {
        "ping" => Response::ok(
            id,
            json!({ "pong": true, "version": env!("CARGO_PKG_VERSION") }),
        ),
        "status" => {
            let sid = aequalis_win::auth::current_user_sid();
            let system = sid
                .as_ref()
                .map(|sid| aequalis_win::auth::is_system_sid(sid))
                .unwrap_or(false);
            Response::ok(
                id,
                to_value(&ServiceStatus {
                    connected: true,
                    mode: "service".to_string(),
                    pipe: PIPE_PATH.to_string(),
                    protocol: PROTOCOL_VERSION,
                    version: env!("CARGO_PKG_VERSION").to_string(),
                    system,
                    elevated: system || aequalis_win::auth::is_elevated(),
                }),
            )
        }
        "snapshot" => match state.snapshot.read() {
            Ok(snapshot) => Response::ok(id, to_value(&*snapshot)),
            Err(_) => Response::err(id, error_code::INTERNAL, "snapshot lock poisoned"),
        },
        "topology" => Response::ok(id, to_value(&topology())),
        "config.get" => match state.config.read() {
            Ok(config) => Response::ok(id, to_value(&*config)),
            Err(_) => Response::err(id, error_code::INTERNAL, "config lock poisoned"),
        },
        "config.set" => match parse::<ServiceConfig>(request.args) {
            Ok(mut config) => {
                config.probalance_threshold = config.probalance_threshold.clamp(30.0, 95.0);
                config.probalance_max = config.probalance_max.clamp(1, 32);
                config.probalance_max_secs = config.probalance_max_secs.clamp(10, 600);
                config.mem_trim_interval_min = config.mem_trim_interval_min.clamp(1, 24 * 60);
                config.mem_trim_min_mb = config.mem_trim_min_mb.min(64 * 1024);
                let saved = state.store.lock().ok().and_then(|store| {
                    serde_json::to_string(&config)
                        .ok()
                        .and_then(|json| store.set_setting("config", &json).ok())
                });
                if saved.is_none() {
                    return Response::err(id, error_code::INTERNAL, "保存配置失败");
                }
                if let Ok(mut cached) = state.config.write() {
                    *cached = config.clone();
                }
                Response::ok(id, to_value(&config))
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "power.status" => Response::ok(
            id,
            to_value(&PowerStatus {
                plans: aequalis_win::power_plans(),
                active: aequalis_win::power::active_guid(),
            }),
        ),
        "power.set" => match parse::<PowerSetArgs>(request.args) {
            Ok(args) => match aequalis_win::set_power_plan(&args.guid) {
                Ok(()) => Response::ok(
                    id,
                    to_value(&PowerStatus {
                        plans: aequalis_win::power_plans(),
                        active: aequalis_win::power::active_guid(),
                    }),
                ),
                Err(message) => Response::err(id, error_code::INTERNAL, message),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "power.overlay" => Response::ok(
            id,
            json!({ "active": aequalis_win::overlay_performance_active() }),
        ),
        "power.set_overlay" => match parse::<OverlaySetArgs>(request.args) {
            Ok(args) => match aequalis_win::set_overlay_performance(args.enabled) {
                Ok(active) => Response::ok(id, json!({ "active": active })),
                Err(message) => Response::err(id, error_code::INTERNAL, message),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "mem.trim" => match parse::<TrimArgs>(request.args) {
            Ok(args) => match state.snapshot.read() {
                Ok(snapshot) => {
                    let result = trim_memory(&snapshot, args.min_mb.unwrap_or(0));
                    Response::ok(id, to_value(&result))
                }
                Err(_) => Response::err(id, error_code::INTERNAL, "snapshot lock poisoned"),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "overlay.metrics" => match state.snapshot.read() {
            Ok(snapshot) => {
                let total = snapshot.total_memory.max(1) as f64;
                let used = total - snapshot.available_memory as f64;
                // A SYSTEM service lives in session 0 and cannot see the user's
                // foreground window; the UI passes its own foreground PID.
                let requested_pid = parse::<OverlayArgs>(request.args)
                    .ok()
                    .and_then(|args| args.foreground_pid);
                let foreground_pid = requested_pid.or_else(aequalis_win::foreground_pid);
                if let Some(pid) = foreground_pid {
                    state.foreground.store(pid, Ordering::Relaxed);
                }
                let foreground = foreground_pid.and_then(|pid| {
                    snapshot
                        .processes
                        .iter()
                        .find(|process| process.pid == pid)
                        .map(|process| process.name.clone())
                });
                let fps = state
                    .fps
                    .as_ref()
                    .and_then(|counter| {
                        foreground_pid?;
                        counter.set_target(foreground_pid.unwrap());
                        counter.fps()
                    })
                    .or_else(|| foreground_pid.and_then(aequalis_win::rtss_fps));
                Response::ok(
                    id,
                    to_value(&OverlayMetrics {
                        cpu: snapshot.system_cpu,
                        memory_percent: (used / total * 100.0) as f32,
                        fps,
                        gpu: gpu_usage::latest(),
                        foreground,
                    }),
                )
            }
            Err(_) => Response::err(id, error_code::INTERNAL, "snapshot lock poisoned"),
        },
        "rule.list" => match state.store.lock() {
            Ok(store) => match store.list_rules() {
                Ok(rules) => Response::ok(id, to_value(&rules)),
                Err(err) => Response::err(id, error_code::INTERNAL, err.to_string()),
            },
            Err(_) => Response::err(id, error_code::INTERNAL, "ledger lock poisoned"),
        },
        "rule.export" => match state.store.lock() {
            Ok(store) => match store.list_rules() {
                Ok(rules) => {
                    let bundle = RuleBundle {
                        schema: 1,
                        rules: rules.iter().map(rule_to_draft).collect(),
                    };
                    match serde_json::to_string_pretty(&bundle) {
                        Ok(json) => Response::ok(id, json!({ "json": json })),
                        Err(err) => Response::err(id, error_code::INTERNAL, err.to_string()),
                    }
                }
                Err(err) => Response::err(id, error_code::INTERNAL, err.to_string()),
            },
            Err(_) => Response::err(id, error_code::INTERNAL, "ledger lock poisoned"),
        },
        "rule.import" => match parse::<RuleImportArgs>(request.args) {
            Ok(args) => match serde_json::from_str::<RuleBundle>(&args.json) {
                Ok(bundle) if bundle.schema == 1 => {
                    let mut imported = 0u32;
                    let mut errors = Vec::new();
                    for mut draft in bundle.rules {
                        draft.id = None;
                        match upsert_rule(state, &draft) {
                            Ok(_) => imported += 1,
                            Err((_, message)) => errors.push(format!("{}: {message}", draft.name)),
                        }
                    }
                    Response::ok(
                        id,
                        json!({ "imported": imported, "failed": errors.len(), "errors": errors }),
                    )
                }
                Ok(_) => Response::err(
                    id,
                    error_code::INVALID_ARGUMENT,
                    "不支持的规则文件版本（需要 schema=1）",
                ),
                Err(err) => Response::err(
                    id,
                    error_code::INVALID_ARGUMENT,
                    format!("规则 JSON 解析失败: {err}"),
                ),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "rule.upsert" => match parse::<RuleDraft>(request.args) {
            Ok(draft) => match upsert_rule(state, &draft) {
                Ok(result) => Response::ok(id, to_value(&result)),
                Err((code, message)) => Response::err(id, code, message),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "rule.delete" => match parse::<RuleIdArgs>(request.args) {
            Ok(args) => {
                let result = state
                    .store
                    .lock()
                    .map_err(|_| "ledger lock poisoned".to_string())
                    .and_then(|store| store.delete_rule(&args.id).map_err(|err| err.to_string()));
                match result {
                    Ok(()) => {
                        refresh_rules(state);
                        Response::ok(id, json!({ "ok": true }))
                    }
                    Err(message) => Response::err(id, error_code::INTERNAL, message),
                }
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "rule.set_enabled" => match parse::<RuleEnabledArgs>(request.args) {
            Ok(args) => {
                let result = state
                    .store
                    .lock()
                    .map_err(|_| "ledger lock poisoned".to_string())
                    .and_then(|store| {
                        store
                            .set_rule_enabled(&args.id, args.enabled)
                            .map_err(|err| err.to_string())
                    });
                match result {
                    Ok(()) => {
                        refresh_rules(state);
                        let applied = if args.enabled {
                            state
                                .store
                                .lock()
                                .ok()
                                .and_then(|store| store.get_rule(&args.id).ok().flatten())
                                .map(|rule| apply_rule_now(state, &rule).applied)
                                .unwrap_or(0)
                        } else {
                            0
                        };
                        Response::ok(id, json!({ "ok": true, "applied": applied }))
                    }
                    Err(message) => Response::err(id, error_code::INTERNAL, message),
                }
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "rule.test" => match parse::<RuleDraft>(request.args) {
            Ok(draft) => match aequalis_core::draft_to_rule(&draft, "test".to_string(), 0) {
                Ok(rule) => {
                    let matches = state
                        .snapshot
                        .read()
                        .map(|snapshot| {
                            snapshot
                                .processes
                                .iter()
                                .filter(|process| rule_matches_now(&rule, process))
                                .map(rule_match_info)
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    Response::ok(id, to_value(&RuleTestResult { matches }))
                }
                Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "rule.apply" => match parse::<RuleIdArgs>(request.args) {
            Ok(args) => {
                let rule = state
                    .store
                    .lock()
                    .ok()
                    .and_then(|store| store.get_rule(&args.id).ok().flatten());
                match rule {
                    Some(rule) => Response::ok(id, to_value(&apply_rule_now(state, &rule))),
                    None => Response::err(
                        id,
                        error_code::NOT_FOUND,
                        format!("rule {} not found", args.id),
                    ),
                }
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "ledger.recent" => {
            let limit = serde_json::from_value::<RecentArgs>(request.args)
                .ok()
                .and_then(|args| args.limit)
                .unwrap_or(100)
                .min(500);
            match state.store.lock() {
                Ok(store) => match store.recent(limit) {
                    Ok(events) => Response::ok(id, to_value(&events)),
                    Err(err) => Response::err(id, error_code::INTERNAL, err.to_string()),
                },
                Err(_) => Response::err(id, error_code::INTERNAL, "ledger lock poisoned"),
            }
        }
        "ledger.undo" => match parse::<UndoArgs>(request.args) {
            Ok(args) => match undo(state, args.id.as_deref()) {
                Ok(result) => Response::ok(id, to_value(&result)),
                Err((code, message)) => Response::err(id, code, message),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_cpu_limit" => match parse::<CpuLimitArgs>(request.args) {
            Ok(args) => {
                let key = (args.pid, args.start_time);
                if let Ok(mut limits) = state.cpu_limits.lock() {
                    if let Some(old) = limits.remove(&key) {
                        aequalis_win::release_cpu_limit(old);
                    }
                }
                match args.percent.filter(|percent| *percent > 0) {
                    None => Response::ok(
                        id,
                        json!({ "applied": false, "message": "已移除 CPU 上限" }),
                    ),
                    Some(percent) => {
                        match aequalis_win::apply_cpu_limit(args.pid, args.start_time, percent) {
                            Ok(handle) => {
                                if let Ok(mut limits) = state.cpu_limits.lock() {
                                    limits.insert(key, handle);
                                }
                                Response::ok(
                                    id,
                                    json!({
                                        "applied": true,
                                        "message": format!("CPU 上限已设为 {percent}%")
                                    }),
                                )
                            }
                            Err(message) => Response::err(id, error_code::INTERNAL, message),
                        }
                    }
                }
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_priority" => match parse::<SetPriorityArgs>(request.args) {
            Ok(args) => match Priority::parse(&args.priority) {
                Some(priority) => match set_priority(args.pid, args.start_time, priority, false) {
                    Ok(result) => {
                        if result.before != result.after {
                            record(
                                state,
                                &args,
                                "priority",
                                result.before.clone(),
                                result.after.clone(),
                                result.message.clone(),
                            );
                        }
                        Response::ok(id, to_value(&result))
                    }
                    Err(err) => Response::err(id, err.code(), err.to_string()),
                },
                None => Response::err(
                    id,
                    error_code::INVALID_ARGUMENT,
                    format!("unknown priority {}", args.priority),
                ),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_affinity" => match parse::<SetAffinityArgs>(request.args) {
            Ok(args) => match set_affinity(args.pid, args.start_time, args.mask) {
                Ok(result) => {
                    if result.before != result.after {
                        record(
                            state,
                            &args,
                            "affinity",
                            result.before.clone(),
                            result.after.clone(),
                            result.message.clone(),
                        );
                    }
                    Response::ok(id, to_value(&result))
                }
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_efficiency" => match parse::<SetEfficiencyArgs>(request.args) {
            Ok(args) => match aequalis_win::set_efficiency(args.pid, args.start_time, args.enabled)
            {
                Ok(result) => {
                    if result.before != result.after {
                        record(
                            state,
                            &args,
                            "efficiency",
                            result.before.clone(),
                            result.after.clone(),
                            result.message.clone(),
                        );
                    }
                    Response::ok(id, to_value(&result))
                }
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_io_priority" => match parse::<SetLevelArgs>(request.args) {
            Ok(args) => match aequalis_win::set_io_priority(args.pid, args.start_time, &args.level)
            {
                Ok(result) => {
                    if result.before != result.after {
                        record(
                            state,
                            &args,
                            "io_priority",
                            result.before.clone(),
                            result.after.clone(),
                            result.message.clone(),
                        );
                    }
                    Response::ok(id, to_value(&result))
                }
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_memory_priority" => match parse::<SetLevelArgs>(request.args) {
            Ok(args) => {
                match aequalis_win::set_memory_priority(args.pid, args.start_time, &args.level) {
                    Ok(result) => {
                        if result.before != result.after {
                            record(
                                state,
                                &args,
                                "memory_priority",
                                result.before.clone(),
                                result.after.clone(),
                                result.message.clone(),
                            );
                        }
                        Response::ok(id, to_value(&result))
                    }
                    Err(err) => Response::err(id, err.code(), err.to_string()),
                }
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "thread.list" => match parse::<ThreadListArgs>(request.args) {
            Ok(args) => match list_threads(args.pid, args.start_time) {
                Ok(threads) => Response::ok(id, to_value(&threads)),
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "thread.set_priority" => match parse::<ThreadPriorityArgs>(request.args) {
            Ok(args) => {
                match set_thread_priority(args.pid, args.start_time, args.tid, &args.priority) {
                    Ok(result) => Response::ok(id, to_value(&result)),
                    Err(err) => Response::err(id, err.code(), err.to_string()),
                }
            }
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "thread.set_boost" => match parse::<ThreadBoostArgs>(request.args) {
            Ok(args) => match set_thread_boost(args.pid, args.start_time, args.tid, args.enabled) {
                Ok(result) => Response::ok(id, to_value(&result)),
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "thread.set_affinity" => match parse::<ThreadAffinityArgs>(request.args) {
            Ok(args) => match set_thread_affinity(args.pid, args.start_time, args.tid, args.mask) {
                Ok(result) => Response::ok(id, to_value(&result)),
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_gpu_priority" => match parse::<SetLevelArgs>(request.args) {
            Ok(args) => match set_gpu_priority(args.pid, args.start_time, &args.level) {
                Ok(result) => {
                    if result.before != result.after {
                        record(
                            state,
                            &args,
                            "gpu_priority",
                            result.before.clone(),
                            result.after.clone(),
                            result.message.clone(),
                        );
                    }
                    Response::ok(id, to_value(&result))
                }
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_cpu_sets" => match parse::<SetCpuSetsArgs>(request.args) {
            Ok(args) => match set_cpu_sets(args.pid, args.start_time, &args.ids) {
                Ok(result) => {
                    if result.before != result.after {
                        record(
                            state,
                            &args,
                            "cpu_sets",
                            result.before.clone(),
                            result.after.clone(),
                            result.message.clone(),
                        );
                    }
                    Response::ok(id, to_value(&result))
                }
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        "set_suspended" => match parse::<SetSuspendedArgs>(request.args) {
            Ok(args) => match set_suspended(args.pid, args.start_time, args.suspended) {
                Ok(result) => {
                    if let Ok(mut set) = state.suspended.lock() {
                        let key = (args.pid, args.start_time);
                        if args.suspended {
                            set.insert(key);
                        } else {
                            set.remove(&key);
                        }
                    }
                    record(
                        state,
                        &args,
                        if args.suspended { "suspend" } else { "resume" },
                        result.before.clone(),
                        result.after.clone(),
                        result.message.clone(),
                    );
                    Response::ok(id, to_value(&result))
                }
                Err(err) => Response::err(id, err.code(), err.to_string()),
            },
            Err(message) => Response::err(id, error_code::INVALID_ARGUMENT, message),
        },
        other => Response::err(
            id,
            error_code::UNSUPPORTED,
            format!("unknown command {other}"),
        ),
    }
}

#[derive(Deserialize)]
struct RecentArgs {
    limit: Option<usize>,
}

#[derive(Deserialize)]
struct RuleIdArgs {
    id: String,
}

#[derive(Deserialize)]
struct RuleEnabledArgs {
    id: String,
    enabled: bool,
}

#[derive(Deserialize)]
struct PowerSetArgs {
    guid: String,
}

#[derive(Deserialize)]
struct TrimArgs {
    min_mb: Option<u64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct OverlayArgs {
    foreground_pid: Option<u32>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleBundle {
    schema: u32,
    rules: Vec<RuleDraft>,
}

#[derive(Deserialize)]
struct RuleImportArgs {
    json: String,
}

#[derive(Deserialize)]
struct CpuLimitArgs {
    pid: u32,
    start_time: u64,
    percent: Option<u32>,
}

#[derive(Deserialize)]
struct SetEfficiencyArgs {
    pid: u32,
    start_time: u64,
    enabled: bool,
}

#[derive(Deserialize)]
struct SetLevelArgs {
    pid: u32,
    start_time: u64,
    level: String,
}

#[derive(Deserialize)]
struct SetCpuSetsArgs {
    pid: u32,
    start_time: u64,
    ids: Vec<u32>,
}

#[derive(Deserialize)]
struct SetSuspendedArgs {
    pid: u32,
    start_time: u64,
    suspended: bool,
}

#[derive(Deserialize)]
struct ThreadListArgs {
    pid: u32,
    start_time: u64,
}

#[derive(Deserialize)]
struct ThreadPriorityArgs {
    pid: u32,
    start_time: u64,
    tid: u32,
    priority: String,
}

#[derive(Deserialize)]
struct ThreadBoostArgs {
    pid: u32,
    start_time: u64,
    tid: u32,
    enabled: bool,
}

#[derive(Deserialize)]
struct ThreadAffinityArgs {
    pid: u32,
    start_time: u64,
    tid: u32,
    mask: u64,
}

#[derive(Deserialize)]
struct OverlaySetArgs {
    enabled: bool,
}

fn rule_to_draft(rule: &Rule) -> RuleDraft {
    RuleDraft {
        id: None,
        name: rule.name.clone(),
        enabled: rule.enabled,
        match_kind: rule.match_kind.clone(),
        match_pattern: rule.match_pattern.clone(),
        priority: rule.priority.clone(),
        affinity: rule.affinity.as_deref().and_then(parse_mask),
        foreground_only: rule.foreground_only,
        power_source: rule.power_source.clone(),
        max_instances: rule.max_instances,
        keep_running: rule.keep_running,
        watchdog_cpu: rule.watchdog_cpu,
        watchdog_secs: rule.watchdog_secs,
        watchdog_action: rule.watchdog_action.clone(),
        cpu_limit: rule.cpu_limit,
        efficiency_mode: rule.efficiency_mode,
        io_priority: rule.io_priority.clone(),
        memory_priority: rule.memory_priority.clone(),
        cpu_sets: rule.cpu_sets.clone(),
        gpu_priority: rule.gpu_priority.clone(),
    }
}

fn glob_patterns_overlap(a: &str, b: &str) -> bool {
    let a_has_wild = a.contains(['*', '?']);
    let b_has_wild = b.contains(['*', '?']);
    if !a_has_wild && !b_has_wild {
        return a.eq_ignore_ascii_case(b);
    }
    if !a_has_wild {
        return aequalis_core::wildcard_match(b, a);
    }
    if !b_has_wild {
        return aequalis_core::wildcard_match(a, b);
    }
    let prefix_a = a.split(['*', '?']).next().unwrap_or("").to_lowercase();
    let prefix_b = b.split(['*', '?']).next().unwrap_or("").to_lowercase();
    let suffix_a = a.rsplit(['*', '?']).next().unwrap_or("").to_lowercase();
    let suffix_b = b.rsplit(['*', '?']).next().unwrap_or("").to_lowercase();
    let prefix_ok = prefix_a.starts_with(&prefix_b) || prefix_b.starts_with(&prefix_a);
    let suffix_ok = suffix_a.ends_with(&suffix_b) || suffix_b.ends_with(&suffix_a);
    prefix_ok && suffix_ok
}

fn detect_conflicts(state: &ServiceState, new_rule: &Rule) -> Vec<String> {
    let Ok(store) = state.store.lock() else {
        return Vec::new();
    };
    let Ok(rules) = store.list_rules() else {
        return Vec::new();
    };
    let Ok(snapshot) = state.snapshot.read() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for other in &rules {
        if !other.enabled || other.id == new_rule.id {
            continue;
        }
        if other.match_kind != new_rule.match_kind {
            continue;
        }
        let priority_diff = new_rule.priority.is_some() && new_rule.priority != other.priority;
        let affinity_diff = new_rule.affinity.is_some() && new_rule.affinity != other.affinity;
        let efficiency_diff =
            new_rule.efficiency_mode.is_some() && new_rule.efficiency_mode != other.efficiency_mode;
        let io_diff = new_rule.io_priority.is_some() && new_rule.io_priority != other.io_priority;
        let memory_diff =
            new_rule.memory_priority.is_some() && new_rule.memory_priority != other.memory_priority;
        let cpu_diff = new_rule.cpu_sets.is_some() && new_rule.cpu_sets != other.cpu_sets;
        let gpu_diff =
            new_rule.gpu_priority.is_some() && new_rule.gpu_priority != other.gpu_priority;
        if (priority_diff
            || affinity_diff
            || efficiency_diff
            || io_diff
            || memory_diff
            || cpu_diff
            || gpu_diff)
            && glob_patterns_overlap(&new_rule.match_pattern, &other.match_pattern)
        {
            out.push(format!(
                "「{}」与「{}」的模式可能重叠，但动作不同",
                new_rule.name, other.name
            ));
        }
    }
    for process in &snapshot.processes {
        if !rule_matches_process(new_rule, process) {
            continue;
        }
        for other in &rules {
            if !other.enabled || other.id == new_rule.id {
                continue;
            }
            if !rule_matches_process(other, process) {
                continue;
            }
            let priority_diff = new_rule.priority.is_some() && new_rule.priority != other.priority;
            let affinity_diff = new_rule.affinity.is_some() && new_rule.affinity != other.affinity;
            let efficiency_diff = new_rule.efficiency_mode.is_some()
                && new_rule.efficiency_mode != other.efficiency_mode;
            let io_diff =
                new_rule.io_priority.is_some() && new_rule.io_priority != other.io_priority;
            let memory_diff = new_rule.memory_priority.is_some()
                && new_rule.memory_priority != other.memory_priority;
            let cpu_diff = new_rule.cpu_sets.is_some() && new_rule.cpu_sets != other.cpu_sets;
            let gpu_diff =
                new_rule.gpu_priority.is_some() && new_rule.gpu_priority != other.gpu_priority;
            if priority_diff
                || affinity_diff
                || efficiency_diff
                || io_diff
                || memory_diff
                || cpu_diff
                || gpu_diff
            {
                out.push(format!(
                    "「{}」与「{}」会同时命中 {}，但动作不同",
                    new_rule.name, other.name, process.name
                ));
            }
        }
    }
    out.sort();
    out.dedup();
    out.truncate(5);
    out
}

fn upsert_rule(
    state: &ServiceState,
    draft: &RuleDraft,
) -> Result<RuleUpsertResult, (&'static str, String)> {
    let existing = if let Some(id) = &draft.id {
        state
            .store
            .lock()
            .ok()
            .and_then(|store| store.get_rule(id).ok().flatten())
    } else {
        None
    };

    let id = draft
        .id
        .clone()
        .unwrap_or_else(|| format!("rule-{}", new_id(now_ms())));
    let created_at = existing
        .as_ref()
        .map(|rule| rule.created_at)
        .unwrap_or_else(now_ms);

    let mut rule = aequalis_core::draft_to_rule(draft, id, created_at)
        .map_err(|message| (error_code::INVALID_ARGUMENT, message))?;
    if let Some(existing) = existing {
        rule.hit_count = existing.hit_count;
        rule.last_hit_ms = existing.last_hit_ms;
    }
    let conflicts = detect_conflicts(state, &rule);

    {
        let store = state
            .store
            .lock()
            .map_err(|_| (error_code::INTERNAL, "ledger lock poisoned".to_string()))?;
        store
            .save_rule(&rule)
            .map_err(|err| (error_code::INTERNAL, err.to_string()))?;
    }

    refresh_rules(state);
    let apply = apply_rule_now(state, &rule);
    let saved = state
        .store
        .lock()
        .ok()
        .and_then(|store| store.get_rule(&rule.id).ok().flatten())
        .unwrap_or(rule);

    Ok(RuleUpsertResult {
        rule: saved,
        apply,
        conflicts,
    })
}

fn image_of(state: &ServiceState, pid: u32) -> String {
    state
        .snapshot
        .read()
        .ok()
        .and_then(|snapshot| {
            snapshot
                .processes
                .iter()
                .find(|process| process.pid == pid)
                .map(|process| process.name.clone())
        })
        .unwrap_or_default()
}

fn record(
    state: &ServiceState,
    args: &impl Identified,
    action: &str,
    before: Option<String>,
    after: Option<String>,
    message: String,
) {
    let pid = args.pid();
    let start_time = args.start_time();
    let image = image_of(state, pid);
    push_event(
        &state.store,
        &state.invalidator,
        pid,
        start_time,
        image,
        action,
        before,
        after,
        "manual",
        message,
    );
}

#[allow(clippy::too_many_arguments)]
fn push_event(
    store: &Arc<Mutex<Store>>,
    invalidator: &Arc<Mutex<HashSet<u32>>>,
    pid: u32,
    start_time: u64,
    image: String,
    action: &str,
    before: Option<String>,
    after: Option<String>,
    source: &str,
    message: String,
) {
    let ts = now_ms();
    let event = LedgerEvent {
        id: new_id(ts),
        ts_ms: ts,
        kind: "adjust".to_string(),
        pid,
        start_time,
        image,
        action: action.to_string(),
        before,
        after,
        source: source.to_string(),
        status: "applied".to_string(),
        message,
        target_id: None,
    };
    if let Ok(store) = store.lock() {
        if let Err(err) = store.insert(&event) {
            log_line(&format!("ledger insert failed: {err}"));
        }
    }
    if let Ok(mut pending) = invalidator.lock() {
        pending.insert(pid);
    }
}

trait Identified {
    fn pid(&self) -> u32;
    fn start_time(&self) -> u64;
}

impl Identified for SetPriorityArgs {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn start_time(&self) -> u64 {
        self.start_time
    }
}

impl Identified for SetAffinityArgs {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn start_time(&self) -> u64 {
        self.start_time
    }
}

impl Identified for SetEfficiencyArgs {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn start_time(&self) -> u64 {
        self.start_time
    }
}

impl Identified for SetLevelArgs {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn start_time(&self) -> u64 {
        self.start_time
    }
}

impl Identified for SetCpuSetsArgs {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn start_time(&self) -> u64 {
        self.start_time
    }
}

impl Identified for SetSuspendedArgs {
    fn pid(&self) -> u32 {
        self.pid
    }
    fn start_time(&self) -> u64 {
        self.start_time
    }
}

fn undo(state: &ServiceState, id: Option<&str>) -> Result<UndoResult, (&'static str, String)> {
    let target = {
        let store = state
            .store
            .lock()
            .map_err(|_| (error_code::INTERNAL, "ledger lock poisoned".to_string()))?;
        match id {
            Some(id) => store
                .find(id)
                .map_err(|err| (error_code::INTERNAL, err.to_string()))?
                .ok_or_else(|| (error_code::NOT_FOUND, format!("event {id} not found")))?,
            None => store
                .last_active()
                .map_err(|err| (error_code::INTERNAL, err.to_string()))?
                .ok_or_else(|| (error_code::NOT_FOUND, "没有可撤销的操作".to_string()))?,
        }
    };

    if target.status != "applied" {
        return Err((
            error_code::CONFLICT,
            format!(
                "这条操作已经{}",
                if target.status == "undone" {
                    "撤销"
                } else {
                    "失效"
                }
            ),
        ));
    }

    let conflict = |current: &str| {
        (
            error_code::CONFLICT,
            format!(
                "已被外部修改：当前 {}，账本记录 {}；未撤销",
                current,
                target.after.clone().unwrap_or_default()
            ),
        )
    };

    match target.action.as_str() {
        "priority" => {
            let before = target
                .before
                .as_deref()
                .and_then(Priority::parse)
                .ok_or_else(|| {
                    (
                        error_code::UNSUPPORTED,
                        "账本缺少可还原的优先级".to_string(),
                    )
                })?;
            let current = read_priority(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            let current_name = current
                .map(|priority| priority.as_str().to_string())
                .unwrap_or_else(|| "unknown".to_string());
            if Some(current_name.as_str()) != target.after.as_deref() {
                return Err(conflict(&current_name));
            }
            set_priority(target.pid, target.start_time, before, true)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "affinity" => {
            let before = target
                .before
                .as_deref()
                .and_then(parse_mask)
                .ok_or_else(|| {
                    (
                        error_code::UNSUPPORTED,
                        "账本缺少可还原的亲和性".to_string(),
                    )
                })?;
            let expected = target.after.as_deref().and_then(parse_mask);
            let current = read_affinity(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            if Some(current) != expected {
                return Err(conflict(&format!("0x{current:X}")));
            }
            set_affinity(target.pid, target.start_time, before)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "efficiency" => {
            let before = match target.before.as_deref() {
                Some("on") => true,
                Some("off") => false,
                _ => {
                    return Err((
                        error_code::UNSUPPORTED,
                        "账本缺少可还原的 Efficiency Mode".to_string(),
                    ))
                }
            };
            let current = read_efficiency(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            let current_name = if current { "on" } else { "off" };
            if Some(current_name) != target.after.as_deref() {
                return Err(conflict(current_name));
            }
            set_efficiency(target.pid, target.start_time, before)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "io_priority" => {
            let before = target.before.as_deref().ok_or_else(|| {
                (
                    error_code::UNSUPPORTED,
                    "账本缺少可还原的 I/O 优先级".to_string(),
                )
            })?;
            let current = read_io_priority(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            if Some(current.as_str()) != target.after.as_deref() {
                return Err(conflict(&current));
            }
            set_io_priority(target.pid, target.start_time, before)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "memory_priority" => {
            let before = target.before.as_deref().ok_or_else(|| {
                (
                    error_code::UNSUPPORTED,
                    "账本缺少可还原的内存优先级".to_string(),
                )
            })?;
            let current = read_memory_priority(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            if Some(current.as_str()) != target.after.as_deref() {
                return Err(conflict(&current));
            }
            set_memory_priority(target.pid, target.start_time, before)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "cpu_sets" => {
            let after = target.after.as_deref().unwrap_or("default");
            let before = target
                .before
                .as_deref()
                .map(parse_cpu_sets)
                .ok_or_else(|| {
                    (
                        error_code::UNSUPPORTED,
                        "账本缺少可还原的 CPU Sets".to_string(),
                    )
                })?;
            let current = read_cpu_sets(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            let current_text = cpu_sets_text(&current);
            if current_text != after {
                return Err(conflict(&current_text));
            }
            set_cpu_sets(target.pid, target.start_time, &before)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "gpu_priority" => {
            let before = target.before.as_deref().ok_or_else(|| {
                (
                    error_code::UNSUPPORTED,
                    "账本缺少可还原的 GPU 优先级".to_string(),
                )
            })?;
            let current = read_gpu_priority(target.pid, target.start_time)
                .map_err(|err| (err.code(), err.to_string()))?;
            if Some(current.as_str()) != target.after.as_deref() {
                return Err(conflict(&current));
            }
            set_gpu_priority(target.pid, target.start_time, before)
                .map_err(|err| (err.code(), err.to_string()))?;
        }
        "suspend" | "resume" => {
            let key = (target.pid, target.start_time);
            let currently_suspended = state
                .suspended
                .lock()
                .map(|set| set.contains(&key))
                .unwrap_or(false);
            let current_name = if currently_suspended {
                "suspended"
            } else {
                "running"
            };
            if Some(current_name) != target.after.as_deref() {
                return Err(conflict(current_name));
            }
            let target_suspended = target.before.as_deref() == Some("suspended");
            set_suspended(target.pid, target.start_time, target_suspended)
                .map_err(|err| (err.code(), err.to_string()))?;
            if let Ok(mut set) = state.suspended.lock() {
                if target_suspended {
                    set.insert(key);
                } else {
                    set.remove(&key);
                }
            }
        }
        other => return Err((error_code::UNSUPPORTED, format!("不支持撤销的动作 {other}"))),
    }

    let ts = now_ms();
    let mut undo_event = LedgerEvent {
        id: new_id(ts),
        ts_ms: ts,
        kind: "undo".to_string(),
        pid: target.pid,
        start_time: target.start_time,
        image: target.image.clone(),
        action: target.action.clone(),
        before: target.after.clone(),
        after: target.before.clone(),
        source: "undo".to_string(),
        status: "applied".to_string(),
        message: format!("撤销 {}", target.message),
        target_id: Some(target.id.clone()),
    };
    if let Ok(store) = state.store.lock() {
        let _ = store.mark_undone(&target.id);
        if let Err(err) = store.insert(&undo_event) {
            log_line(&format!("ledger insert failed: {err}"));
        }
    }
    if let Ok(mut pending) = state.invalidator.lock() {
        pending.insert(target.pid);
    }
    undo_event.status = "applied".to_string();

    Ok(UndoResult {
        undone: true,
        message: format!("已撤销：{}", target.message),
        event: Some(undo_event),
    })
}

fn parse_mask(raw: &str) -> Option<u64> {
    u64::from_str_radix(raw.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
}

fn parse<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|err| format!("invalid args: {err}"))
}

fn to_value<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

#[allow(dead_code)]
fn _assert_types(_: ActionResult) {}

mod service_mode {
    use super::*;
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_service::service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::service_dispatcher;

    windows_service::define_windows_service!(ffi_service_main, service_main);

    pub fn run() -> windows_service::Result<()> {
        service_dispatcher::start("AequalisSvc", ffi_service_main)
    }

    fn service_main(_args: Vec<OsString>) {
        let stop = Arc::new(AtomicBool::new(false));
        let handler_stop = Arc::clone(&stop);

        let status_handle = service_control_handler::register("AequalisSvc", move |control| {
            match control {
                ServiceControl::Stop => {
                    handler_stop.store(true, Ordering::SeqCst);
                    // accept_client() blocks in ConnectNamedPipe; let SCM see a
                    // clean stop instead of waiting on a pending connection.
                    std::thread::spawn(|| {
                        std::thread::sleep(Duration::from_millis(400));
                        std::process::exit(0);
                    });
                    ServiceControlHandlerResult::NoError
                }
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        })
        .expect("register service control handler");

        let _ = status_handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        });

        crate::serve(true);
    }
}
