export type PriorityKey =
  | "idle"
  | "belowNormal"
  | "normal"
  | "aboveNormal"
  | "high"
  | "realtime";

export interface ProcInfo {
  pid: number;
  parentPid: number;
  /** FILETIME as a string: exceeds JS safe integer range. */
  startTime: string;
  name: string;
  image: string | null;
  session: number;
  threads: number;
  handles: number;
  cpuPercent: number;
  cpuTimeMs: number;
  workingSet: number;
  privateBytes: number;
  ioRead: number;
  ioWrite: number;
  priority: PriorityKey | null;
  priorityRaw: number | null;
  affinityMask: number | null;
  access: boolean;
  isCritical: boolean;
  /** A ledger action targets this process. */
  managed: boolean;
  /** Current value no longer matches the ledger's desired value. */
  drifted: boolean;
}

export interface Snapshot {
  tsMs: number;
  systemCpu: number;
  logicalCpus: number;
  processCount: number;
  totalMemory: number;
  availableMemory: number;
  sampledBy: string;
  processes: ProcInfo[];
}

export interface CpuInfo {
  id: number;
  group: number;
  index: number;
  core: number;
  efficiency: number;
  kind: "p" | "e" | "std";
  smt: boolean;
}

export interface Topology {
  logicalCpus: number;
  groups: number;
  hybrid: boolean;
  pCores: number;
  eCores: number;
  cpus: CpuInfo[];
}

export interface ServiceStatus {
  connected: boolean;
  mode: string;
  pipe: string;
  protocol: number;
  version: string;
  system: boolean;
  elevated: boolean;
}

export interface ActionResult {
  pid: number;
  applied: boolean;
  before: string | null;
  after: string | null;
  message: string;
}

export type LedgerStatus = "applied" | "undone" | "conflict" | "failed";

export interface LedgerEvent {
  id: string;
  tsMs: number;
  kind: "adjust" | "undo";
  pid: number;
  startTime: string;
  image: string;
  action: "priority" | "affinity";
  before: string | null;
  after: string | null;
  source: string;
  status: LedgerStatus;
  message: string;
  targetId: string | null;
}

export interface UndoResult {
  undone: boolean;
  message: string;
  event: LedgerEvent | null;
}

export type RuleKind = "name" | "path";
export type PowerSource = "any" | "ac" | "battery";

export interface Rule {
  id: string;
  name: string;
  enabled: boolean;
  matchKind: RuleKind;
  matchPattern: string;
  priority: PriorityKey | null;
  affinity: string | null;
  foregroundOnly: boolean;
  powerSource: PowerSource;
  maxInstances: number | null;
  createdAt: number;
  hitCount: number;
  lastHitMs: number | null;
}

export interface RuleDraft {
  id: string | null;
  name: string;
  enabled: boolean;
  matchKind: RuleKind;
  matchPattern: string;
  priority: PriorityKey | null;
  affinity: number | null;
  foregroundOnly: boolean;
  powerSource: PowerSource;
  maxInstances: number | null;
}

export interface RuleMatch {
  pid: number;
  startTime: string;
  image: string;
  priority: PriorityKey | null;
  affinity: string | null;
}

export interface RuleTestResult {
  matches: RuleMatch[];
}

export interface RuleApplyResult {
  matched: number;
  applied: number;
  message: string;
}

export interface RuleUpsertResult {
  rule: Rule;
  apply: RuleApplyResult;
  conflicts: string[];
}

export interface PowerPlan {
  guid: string;
  name: string;
  active: boolean;
}

export interface PowerStatus {
  plans: PowerPlan[];
  active: string | null;
}

export interface MemTrimResult {
  trimmed: number;
  failed: number;
  freedBytes: number;
}

export interface ServiceConfig {
  probalance: boolean;
  probalanceThreshold: number;
  probalanceExclusions: string[];
  probalanceMax: number;
  probalanceMaxSecs: number;
  memTrimAuto: boolean;
  memTrimIntervalMin: number;
  memTrimMinMb: number;
  defaultPriority: PriorityKey | null;
  defaultAffinity: string | null;
  gamingMode: boolean;
  gamingPatterns: string[];
}

export interface OverlayMetrics {
  cpu: number;
  memoryPercent: number;
  fps: number | null;
  gpu: number | null;
  foreground: string | null;
}
