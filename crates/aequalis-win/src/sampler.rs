use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use aequalis_ipc::{ProcInfo, Snapshot};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetActiveProcessorCount, GetActiveProcessorGroupCount, GetPriorityClass,
    GetProcessAffinityMask, GetSystemTimes, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SET_INFORMATION, PROCESS_VM_READ,
};

use crate::action::{
    cpu_sets_of, efficiency_of, gpu_priority_of, io_priority_of, memory_priority_of,
};
use crate::critical_process_name;
use crate::nt::query_processes;
use crate::priority::Priority;

struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

pub fn memory_status() -> (u64, u64) {
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
        (status.ullTotalPhys, status.ullAvailPhys)
    } else {
        (0, 0)
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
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

/// Stateful 1 Hz sampler.
/// Expensive per-process metadata (requires a handle) is cached; opening a
/// handle for every process on every tick was the M0 CPU hotspot.
const META_TTL: Duration = Duration::from_secs(5);

#[derive(Clone)]
struct Meta {
    image: Option<String>,
    priority_raw: Option<u32>,
    affinity_mask: Option<u64>,
    cpu_sets: Vec<u32>,
    gpu_priority: Option<String>,
    efficiency_mode: Option<bool>,
    io_priority: Option<String>,
    memory_priority: Option<String>,
    access: bool,
    checked: Instant,
}

pub struct Sampler {
    ncpu: u32,
    last: Option<Instant>,
    prev: HashMap<u32, (u64, u64)>, // pid -> (cpu 100ns, create time)
    prev_sys: Option<(u64, u64, u64)>,
    meta: HashMap<u32, Meta>,
    identity: HashMap<(u32, u64), ProcessIdentity>,
    invalidations: Arc<Mutex<HashSet<u32>>>,
    source: String,
}

#[derive(Clone, Default)]
struct ProcessIdentity {
    command_line: Option<String>,
    publisher: Option<String>,
}

impl Sampler {
    pub fn new() -> Self {
        Self::with_source("local")
    }

    pub fn with_source(source: &str) -> Self {
        let groups = unsafe { GetActiveProcessorGroupCount() };
        let mut ncpu = 0u32;
        for group in 0..groups {
            ncpu += unsafe { GetActiveProcessorCount(group) };
        }
        Self {
            ncpu: ncpu.max(1),
            last: None,
            prev: HashMap::new(),
            prev_sys: None,
            meta: HashMap::new(),
            identity: HashMap::new(),
            invalidations: Arc::new(Mutex::new(HashSet::new())),
            source: source.to_string(),
        }
    }

    /// Handle used by the write path to drop cached priority/affinity after a
    /// successful mutation, so the next snapshot reflects it immediately.
    pub fn invalidator(&self) -> Arc<Mutex<HashSet<u32>>> {
        Arc::clone(&self.invalidations)
    }

    pub fn sample(&mut self) -> Snapshot {
        let now = Instant::now();
        let dt = self
            .last
            .map(|last| now.duration_since(last).as_secs_f64())
            .unwrap_or(0.0)
            .max(0.001);
        self.last = Some(now);
        let system_cpu = self.system_cpu();

        let raw = match query_processes() {
            Ok(raw) => raw,
            Err(_) => return self.empty(system_cpu),
        };

        let mut processes = Vec::with_capacity(raw.len());
        let mut next_prev = HashMap::with_capacity(raw.len());

        if let Ok(mut pending) = self.invalidations.lock() {
            for pid in pending.drain() {
                self.meta.remove(&pid);
            }
        }

        for entry in raw {
            let pid = entry.pid;
            let name = if entry.name.is_empty() {
                match pid {
                    0 => "System Idle Process".to_string(),
                    4 => "System".to_string(),
                    _ => format!("pid-{pid}"),
                }
            } else {
                entry.name
            };
            let is_critical = critical_process_name(&name);

            let (cpu_percent, prev) = match self.prev.get(&pid) {
                Some((prev_cpu, prev_start))
                    if *prev_start == entry.create_time && entry.create_time != 0 =>
                {
                    let delta =
                        entry.cpu_time_100ns.saturating_sub(*prev_cpu) as f64 / 10_000_000.0;
                    let pct = (delta / dt / self.ncpu as f64 * 100.0).clamp(0.0, 100.0);
                    (
                        ((pct * 10.0).round() / 10.0) as f32,
                        (entry.cpu_time_100ns, entry.create_time),
                    )
                }
                _ => (0.0, (entry.cpu_time_100ns, entry.create_time)),
            };
            next_prev.insert(pid, prev);

            let meta = match self.meta.get(&pid) {
                Some(meta) if meta.checked.elapsed() < META_TTL => meta.clone(),
                _ => {
                    let fresh = probe_meta(pid);
                    self.meta.insert(pid, fresh.clone());
                    fresh
                }
            };
            let (image, priority_raw, affinity_mask) =
                (meta.image.clone(), meta.priority_raw, meta.affinity_mask);

            let identity = self
                .identity
                .entry((pid, entry.create_time))
                .or_insert_with(|| ProcessIdentity {
                    command_line: crate::command_line(pid),
                    publisher: crate::publisher(pid),
                })
                .clone();
            processes.push(ProcInfo {
                pid,
                parent_pid: entry.parent_pid,
                start_time: entry.create_time,
                name,
                image,
                command_line: identity.command_line,
                publisher: identity.publisher,
                session: entry.session,
                threads: entry.threads,
                handles: entry.handles,
                cpu_percent,
                cpu_time_ms: entry.cpu_time_100ns / 10_000,
                working_set: entry.working_set,
                private_bytes: entry.private_bytes,
                io_read: entry.io_read,
                io_write: entry.io_write,
                priority: priority_raw
                    .and_then(Priority::from_raw)
                    .map(|priority| priority.as_str().to_string()),
                priority_raw,
                affinity_mask,
                cpu_sets: meta.cpu_sets,
                gpu_priority: meta.gpu_priority,
                efficiency_mode: meta.efficiency_mode,
                io_priority: meta.io_priority,
                memory_priority: meta.memory_priority,
                access: meta.access,
                is_critical,
                suspended: false,
                managed: false,
                drifted: false,
            });
        }

        self.prev = next_prev;
        let live: HashSet<u32> = self.prev.keys().copied().collect();
        let live_pairs: HashSet<(u32, u64)> = processes
            .iter()
            .map(|process| (process.pid, process.start_time))
            .collect();
        self.meta.retain(|pid, _| live.contains(pid));
        self.identity.retain(|key, _| live_pairs.contains(key));
        processes.sort_by(|a, b| {
            b.cpu_percent
                .partial_cmp(&a.cpu_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.working_set.cmp(&a.working_set))
        });

        let (total_memory, available_memory) = memory_status();
        Snapshot {
            ts_ms: now_ms(),
            system_cpu,
            logical_cpus: self.ncpu,
            total_memory,
            available_memory,
            process_count: processes.len() as u32,
            sampled_by: self.source.clone(),
            processes,
        }
    }

    fn empty(&self, system_cpu: f32) -> Snapshot {
        let (total_memory, available_memory) = memory_status();
        Snapshot {
            ts_ms: now_ms(),
            system_cpu,
            logical_cpus: self.ncpu,
            total_memory,
            available_memory,
            process_count: 0,
            sampled_by: self.source.clone(),
            processes: Vec::new(),
        }
    }

    fn system_cpu(&mut self) -> f32 {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        let idle = filetime_to_u64(idle);
        let kernel = filetime_to_u64(kernel);
        let user = filetime_to_u64(user);

        let pct = match self.prev_sys {
            Some((prev_idle, prev_kernel, prev_user)) => {
                let delta_idle = idle.saturating_sub(prev_idle) as f64;
                let delta_kernel = kernel.saturating_sub(prev_kernel) as f64;
                let delta_user = user.saturating_sub(prev_user) as f64;
                let total = delta_kernel + delta_user;
                if total <= 0.0 {
                    0.0
                } else {
                    ((total - delta_idle) / total * 100.0).clamp(0.0, 100.0)
                }
            }
            None => 0.0,
        };
        self.prev_sys = Some((idle, kernel, user));
        (((pct * 10.0).round() / 10.0) as f32).clamp(0.0, 100.0)
    }
}

fn probe_meta(pid: u32) -> Meta {
    match open_for_query(pid) {
        Some(handle) => Meta {
            image: image_path(handle.0),
            priority_raw: priority_of(handle.0),
            affinity_mask: affinity_of(handle.0),
            cpu_sets: cpu_sets_of(handle.0),
            gpu_priority: gpu_priority_of(handle.0),
            efficiency_mode: efficiency_of(handle.0),
            io_priority: io_priority_of(handle.0).map(io_name),
            memory_priority: memory_priority_of(handle.0).map(memory_name),
            access: true,
            checked: Instant::now(),
        },
        None => Meta {
            image: None,
            priority_raw: None,
            affinity_mask: None,
            cpu_sets: Vec::new(),
            gpu_priority: None,
            efficiency_mode: None,
            io_priority: None,
            memory_priority: None,
            access: false,
            checked: Instant::now(),
        },
    }
}

fn open_for_query(pid: u32) -> Option<Owned> {
    let full = PROCESS_QUERY_INFORMATION
        | PROCESS_SET_INFORMATION
        | PROCESS_VM_READ
        | PROCESS_QUERY_LIMITED_INFORMATION;
    unsafe { OpenProcess(full, false, pid) }
        .ok()
        .or_else(|| unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok())
        .map(Owned)
}

fn priority_of(handle: HANDLE) -> Option<u32> {
    let raw = unsafe { GetPriorityClass(handle) };
    (raw != 0).then_some(raw)
}

fn io_name(value: i32) -> String {
    match value {
        0 => "veryLow",
        1 => "low",
        2 => "normal",
        3 => "high",
        4 => "critical",
        _ => "unknown",
    }
    .to_string()
}

fn memory_name(value: u32) -> String {
    match value {
        1 => "veryLow",
        2 => "low",
        3 => "medium",
        4 => "belowNormal",
        5 => "normal",
        _ => "unknown",
    }
    .to_string()
}

fn affinity_of(handle: HANDLE) -> Option<u64> {
    let mut process_mask = 0usize;
    let mut system_mask = 0usize;
    unsafe { GetProcessAffinityMask(handle, &mut process_mask, &mut system_mask) }
        .ok()
        .map(|_| process_mask as u64)
}
