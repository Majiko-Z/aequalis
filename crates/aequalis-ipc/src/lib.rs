//! Wire protocol shared by the service, the client and the UI.
//!
//! Transport: newline-delimited JSON over a named pipe. One request per line;
//! one response per line. The protocol is intentionally boring and strict:
//! unknown commands are rejected, ids are echoed back, and every response
//! carries the protocol version.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const PROTOCOL_VERSION: u32 = 1;
pub const PIPE_PATH: &str = r"\\.\pipe\aequalis.svc.v1";

/// Serialize `u64` as a JSON string so JavaScript never loses precision on
/// FILETIME values (> 2^53).
pub mod u64_str {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.to_string())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let raw = String::deserialize(deserializer)?;
        raw.parse::<u64>().map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub v: u32,
    pub id: u64,
    pub cmd: String,
    #[serde(default)]
    pub args: Value,
}

impl Request {
    pub fn new(id: u64, cmd: impl Into<String>, args: Value) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            id,
            cmd: cmd.into(),
            args,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub v: u32,
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

impl Response {
    pub fn ok(id: u64, data: Value) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            id,
            ok: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn err(id: u64, code: &str, message: impl Into<String>) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            id,
            ok: false,
            data: None,
            error: Some(ApiError {
                code: code.to_string(),
                message: message.into(),
            }),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiError {
    pub code: String,
    pub message: String,
}

// ───────────────────────── Domain types ─────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcInfo {
    pub pid: u32,
    pub parent_pid: u32,
    /// Process creation time (FILETIME). Together with the pid it is the
    /// identity of a process; pids are reused.
    #[serde(with = "u64_str")]
    pub start_time: u64,
    pub name: String,
    pub image: Option<String>,
    #[serde(default)]
    pub command_line: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    pub session: u32,
    pub threads: u32,
    pub handles: u32,
    pub cpu_percent: f32,
    pub cpu_time_ms: u64,
    pub working_set: u64,
    pub private_bytes: u64,
    pub io_read: u64,
    pub io_write: u64,
    pub priority: Option<String>,
    pub priority_raw: Option<u32>,
    pub affinity_mask: Option<u64>,
    #[serde(default)]
    pub cpu_sets: Vec<u32>,
    #[serde(default)]
    pub gpu_priority: Option<String>,
    #[serde(default)]
    pub efficiency_mode: Option<bool>,
    #[serde(default)]
    pub io_priority: Option<String>,
    #[serde(default)]
    pub memory_priority: Option<String>,
    pub access: bool,
    pub is_critical: bool,
    #[serde(default)]
    pub suspended: bool,
    /// A ledger rule/action targets this process.
    pub managed: bool,
    /// The current value no longer matches the ledger's desired value.
    pub drifted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub ts_ms: u64,
    pub system_cpu: f32,
    pub logical_cpus: u32,
    pub process_count: u32,
    pub total_memory: u64,
    pub available_memory: u64,
    pub sampled_by: String,
    pub processes: Vec<ProcInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuInfo {
    pub id: u32,
    pub group: u16,
    pub index: u8,
    pub core: u8,
    /// 0 = performance core; >0 = efficiency core (Intel hybrid).
    pub efficiency: u8,
    /// "p" | "e" | "std"
    pub kind: String,
    pub smt: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Topology {
    pub logical_cpus: u32,
    pub groups: u16,
    pub hybrid: bool,
    pub p_cores: u32,
    pub e_cores: u32,
    pub cpus: Vec<CpuInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetPriorityArgs {
    pub pid: u32,
    #[serde(with = "u64_str")]
    pub start_time: u64,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetAffinityArgs {
    pub pid: u32,
    #[serde(with = "u64_str")]
    pub start_time: u64,
    pub mask: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub pid: u32,
    pub applied: bool,
    pub before: Option<String>,
    pub after: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadInfo {
    pub tid: u32,
    pub priority: Option<String>,
    pub boost: Option<bool>,
    pub affinity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadActionResult {
    pub tid: u32,
    pub before: Option<String>,
    pub after: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    pub connected: bool,
    pub mode: String,
    pub pipe: String,
    pub protocol: u32,
    pub version: String,
    /// Service token is LocalSystem (SCM install).
    pub system: bool,
    /// Service token is elevated (admin console or SYSTEM).
    pub elevated: bool,
}

/// One line in the operation ledger. Adjustments and undos share the shape so
/// the UI can render a single timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEvent {
    pub id: String,
    pub ts_ms: u64,
    /// "adjust" | "undo"
    pub kind: String,
    pub pid: u32,
    #[serde(with = "u64_str")]
    pub start_time: u64,
    pub image: String,
    /// "priority" | "affinity"
    pub action: String,
    pub before: Option<String>,
    pub after: Option<String>,
    /// "manual" | "undo"
    pub source: String,
    /// "applied" | "undone" | "conflict" | "failed"
    pub status: String,
    pub message: String,
    pub target_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoArgs {
    pub id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UndoResult {
    pub undone: bool,
    pub message: String,
    pub event: Option<LedgerEvent>,
}

/// A persisted rule. `affinity` is stored as `0x...` text so the ledger and
/// the UI use the same representation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// "name" | "path"
    pub match_kind: String,
    pub match_pattern: String,
    pub priority: Option<String>,
    pub affinity: Option<String>,
    #[serde(default)]
    pub foreground_only: bool,
    /// "any" | "ac" | "battery"
    #[serde(default = "default_power_source")]
    pub power_source: String,
    #[serde(default)]
    pub max_instances: Option<u32>,
    #[serde(default)]
    pub keep_running: bool,
    #[serde(default)]
    pub watchdog_cpu: Option<f32>,
    #[serde(default = "default_watchdog_secs")]
    pub watchdog_secs: u32,
    #[serde(default = "default_watchdog_action")]
    pub watchdog_action: String,
    #[serde(default)]
    pub cpu_limit: Option<u32>,
    #[serde(default)]
    pub efficiency_mode: Option<bool>,
    #[serde(default)]
    pub io_priority: Option<String>,
    #[serde(default)]
    pub memory_priority: Option<String>,
    #[serde(default)]
    pub cpu_sets: Option<Vec<u32>>,
    #[serde(default)]
    pub gpu_priority: Option<String>,
    pub created_at: u64,
    pub hit_count: u64,
    pub last_hit_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleDraft {
    /// None = create, Some = update
    pub id: Option<String>,
    pub name: String,
    pub enabled: bool,
    pub match_kind: String,
    pub match_pattern: String,
    pub priority: Option<String>,
    pub affinity: Option<u64>,
    #[serde(default)]
    pub foreground_only: bool,
    #[serde(default = "default_power_source")]
    pub power_source: String,
    #[serde(default)]
    pub max_instances: Option<u32>,
    #[serde(default)]
    pub keep_running: bool,
    #[serde(default)]
    pub watchdog_cpu: Option<f32>,
    #[serde(default = "default_watchdog_secs")]
    pub watchdog_secs: u32,
    #[serde(default = "default_watchdog_action")]
    pub watchdog_action: String,
    #[serde(default)]
    pub cpu_limit: Option<u32>,
    #[serde(default)]
    pub efficiency_mode: Option<bool>,
    #[serde(default)]
    pub io_priority: Option<String>,
    #[serde(default)]
    pub memory_priority: Option<String>,
    #[serde(default)]
    pub cpu_sets: Option<Vec<u32>>,
    #[serde(default)]
    pub gpu_priority: Option<String>,
}

fn default_watchdog_secs() -> u32 {
    10
}

fn default_watchdog_action() -> String {
    "none".to_string()
}

fn default_power_source() -> String {
    "any".to_string()
}

fn default_probalance_max() -> u32 {
    8
}

fn default_probalance_max_secs() -> u64 {
    60
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleMatch {
    pub pid: u32,
    #[serde(with = "u64_str")]
    pub start_time: u64,
    pub image: String,
    pub priority: Option<String>,
    pub affinity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTestResult {
    pub matches: Vec<RuleMatch>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleApplyResult {
    pub matched: u32,
    pub applied: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleUpsertResult {
    pub rule: Rule,
    pub apply: RuleApplyResult,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlan {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerStatus {
    pub plans: Vec<PowerPlan>,
    pub active: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemTrimResult {
    pub trimmed: u32,
    pub failed: u32,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServiceConfig {
    pub probalance: bool,
    pub probalance_threshold: f32,
    #[serde(default)]
    pub probalance_exclusions: Vec<String>,
    #[serde(default = "default_probalance_max")]
    pub probalance_max: u32,
    #[serde(default = "default_probalance_max_secs")]
    pub probalance_max_secs: u64,
    pub mem_trim_auto: bool,
    pub mem_trim_interval_min: u32,
    pub mem_trim_min_mb: u64,
    #[serde(default)]
    pub default_priority: Option<String>,
    #[serde(default)]
    pub default_affinity: Option<String>,
    #[serde(default)]
    pub gaming_mode: bool,
    #[serde(default)]
    pub gaming_patterns: Vec<String>,
    #[serde(default)]
    pub keep_awake: bool,
    #[serde(default)]
    pub timer_resolution: bool,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            probalance: true,
            probalance_threshold: 70.0,
            probalance_exclusions: Vec::new(),
            probalance_max: default_probalance_max(),
            probalance_max_secs: default_probalance_max_secs(),
            mem_trim_auto: false,
            mem_trim_interval_min: 30,
            mem_trim_min_mb: 200,
            default_priority: None,
            default_affinity: None,
            gaming_mode: false,
            gaming_patterns: Vec::new(),
            keep_awake: false,
            timer_resolution: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayMetrics {
    pub cpu: f32,
    pub memory_percent: f32,
    pub fps: Option<f32>,
    pub gpu: Option<f32>,
    pub foreground: Option<String>,
}

pub mod error_code {
    pub const UNAUTHORIZED: &str = "UNAUTHORIZED";
    pub const STALE_TARGET: &str = "STALE_TARGET";
    pub const NOT_FOUND: &str = "NOT_FOUND";
    pub const ACCESS_DENIED: &str = "ACCESS_DENIED";
    pub const PROTECTED: &str = "PROTECTED_PROCESS";
    pub const UNSUPPORTED: &str = "UNSUPPORTED";
    pub const INVALID_ARGUMENT: &str = "INVALID_ARGUMENT";
    pub const CRITICAL_PROCESS: &str = "CRITICAL_PROCESS";
    pub const CONFLICT: &str = "CONFLICT";
    pub const INTERNAL: &str = "INTERNAL";
}
