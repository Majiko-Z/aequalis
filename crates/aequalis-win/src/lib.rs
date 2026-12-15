//! Win32/NT layer: sampling, topology, and the only place that mutates
//! process scheduling attributes.
//!
//! This crate never trusts a pid alone: every mutation takes the expected
//! process start time and refuses when it does not match (pids are reused).

pub mod action;
pub mod auth;
pub mod cpu_limit;
pub mod error;
pub mod fps;
pub mod mem;
pub mod nt;
pub mod power;
pub mod priority;
pub mod process;
pub mod sampler;
pub mod topology;

pub use action::{read_affinity, read_priority, set_affinity, set_priority};
pub use cpu_limit::{apply_cpu_limit, release_cpu_limit};
pub use error::WinError;
pub use fps::rtss_fps;
pub use mem::{foreground_pid, trim_process};
pub use power::{
    on_ac_power, overlay_performance_active, plans as power_plans,
    set_active as set_power_plan, set_overlay_performance,
};
pub use priority::Priority;
pub use process::terminate_process;
pub use sampler::{memory_status, Sampler};
pub use topology::topology;

/// A process is "critical" when touching its scheduling can hang the session.
/// This list is intentionally hard-coded and not user-editable.
pub const CRITICAL_NAMES: &[&str] = &[
    "system",
    "idle",
    "registry",
    "memcompression",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "dwm.exe",
    "audiodg.exe",
    "msmpeng.exe",
    "securityhealthservice.exe",
];

pub fn critical_process_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    CRITICAL_NAMES.iter().any(|c| *c == lower)
}
