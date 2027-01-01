import { invoke } from "@tauri-apps/api/core";
import type {
  ActionResult,
  LedgerEvent,
  MemTrimResult,
  OverlayMetrics,
  PowerStatus,
  PriorityKey,
  ProcInfo,
  Rule,
  RuleApplyResult,
  RuleDraft,
  RuleMatch,
  RuleTestResult,
  RuleUpsertResult,
  ServiceConfig,
  ServiceStatus,
  Snapshot,
  ThreadActionResult,
  ThreadInfo,
  Topology,
  UndoResult,
} from "./types";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const RELEASE_URL = "https://github.com/Majiko-Z/aequalis/releases/latest";

export class ApiError extends Error {
  code: string;

  constructor(code: string, message: string) {
    super(message);
    this.code = code;
    this.name = "ApiError";
  }
}

function normalizeError(error: unknown): ApiError {
  if (error && typeof error === "object" && "code" in error) {
    const value = error as { code?: unknown; message?: unknown };
    return new ApiError(String(value.code ?? "INTERNAL"), String(value.message ?? error));
  }
  return new ApiError("INTERNAL", String(error));
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw normalizeError(error);
  }
}

// ───────────────────────── Browser preview backend ─────────────────────────
// The Vite dev server has no Tauri runtime, so the UI runs against a captured
// snapshot fixture. Mutations are kept in memory so the interaction still
// feels real during design review.

let fixture: Snapshot | null = null;
const mockPriority = new Map<number, PriorityKey>();
const mockMask = new Map<number, number>();
const mockStart = Date.now();

const MOCK_TOPOLOGY: Topology = {
  logicalCpus: 16,
  groups: 1,
  hybrid: true,
  pCores: 4,
  eCores: 12,
  cpus: Array.from({ length: 16 }, (_, index) => ({
    id: index,
    group: 0,
    index,
    core: index < 4 ? index : 4 + Math.floor((index - 4) / 2),
    efficiency: index < 4 ? 0 : 1,
    kind: index < 4 ? "p" : "e",
    smt: index >= 4,
  })),
};

async function loadFixture(): Promise<Snapshot> {
  if (!fixture) {
    const response = await fetch("/snapshot.json");
    fixture = (await response.json()) as Snapshot;
    fixture.totalMemory = fixture.totalMemory || 16 * 1024 ** 3;
    fixture.availableMemory = fixture.availableMemory || 8 * 1024 ** 3;
    for (const process of fixture.processes) {
      mockPriority.set(process.pid, process.priority ?? "normal");
      mockMask.set(process.pid, process.affinityMask ?? 0xffff);
    }
  }
  return fixture;
}

function decorate(snapshot: Snapshot): Snapshot {
  const t = (Date.now() - mockStart) / 1000;
  return {
    ...snapshot,
    tsMs: Date.now(),
    sampledBy: "preview",
    processes: snapshot.processes.map((process) => {
      const wave = Math.sin(t * 0.7 + process.pid * 0.13) * 0.6 + 0.6;
      const base = process.cpuPercent;
      const cpu =
        process.pid === 0
          ? snapshot.systemCpu || 60
          : Math.max(0, base * (0.6 + wave * 0.8) + (base > 0.2 ? wave * 0.4 : 0));
      return {
        ...process,
        cpuPercent: Math.round(cpu * 10) / 10,
        priority: mockPriority.get(process.pid) ?? process.priority,
        affinityMask: mockMask.get(process.pid) ?? process.affinityMask,
      };
    }),
  };
}

function mockSnapshot(): Promise<Snapshot> {
  return loadFixture().then(decorate);
}

function label(priority: PriorityKey): string {
  const labels: Record<PriorityKey, string> = {
    idle: "空闲",
    belowNormal: "低于正常",
    normal: "正常",
    aboveNormal: "高于正常",
    high: "高",
    realtime: "实时",
  };
  return labels[priority];
}

async function mockSetPriority(
  pid: number,
  priority: PriorityKey,
): Promise<ActionResult> {
  const snapshot = await loadFixture();
  const process = snapshot.processes.find((item) => item.pid === pid);
  if (!process) throw new ApiError("NOT_FOUND", `process ${pid} not found`);
  const before = mockPriority.get(pid) ?? process.priority ?? "normal";
  mockPriority.set(pid, priority);
  const message = `${label(before)} → ${label(priority)}`;
  pushMockEvent({
    kind: "adjust",
    pid,
    startTime: process.startTime,
    image: process.name,
    action: "priority",
    before,
    after: priority,
    source: "manual",
    status: "applied",
    message,
    targetId: null,
  });
  return {
    pid,
    applied: true,
    before,
    after: priority,
    message,
  };
}

async function mockSetAffinity(pid: number, mask: number): Promise<ActionResult> {
  const snapshot = await loadFixture();
  const process = snapshot.processes.find((item) => item.pid === pid);
  if (!process) throw new ApiError("NOT_FOUND", `process ${pid} not found`);
  const before = mockMask.get(pid) ?? process.affinityMask ?? 0;
  mockMask.set(pid, mask);
  const beforeHex = `0x${before.toString(16).toUpperCase()}`;
  const afterHex = `0x${mask.toString(16).toUpperCase()}`;
  const message = `亲和性 ${beforeHex} → ${afterHex}`;
  pushMockEvent({
    kind: "adjust",
    pid,
    startTime: process.startTime,
    image: process.name,
    action: "affinity",
    before: beforeHex,
    after: afterHex,
    source: "manual",
    status: "applied",
    message,
    targetId: null,
  });
  return { pid, applied: true, before: beforeHex, after: afterHex, message };
}

// ───────────────────────── Mock ledger ─────────────────────────

const mockLedger: LedgerEvent[] = [];
let mockEventCounter = 0;

function pushMockEvent(input: Omit<LedgerEvent, "id" | "tsMs">): LedgerEvent {
  const event: LedgerEvent = {
    ...input,
    id: `mock-${++mockEventCounter}`,
    tsMs: Date.now(),
  };
  mockLedger.push(event);
  return event;
}

async function mockLedgerRecent(limit: number): Promise<LedgerEvent[]> {
  return mockLedger.slice(-limit);
}

async function mockUndo(id?: string): Promise<UndoResult> {
  const target = id
    ? mockLedger.find((event) => event.id === id)
    : [...mockLedger]
        .reverse()
        .find((event) => event.kind === "adjust" && event.status === "applied");
  if (!target) throw new ApiError("NOT_FOUND", "没有可撤销的操作");
  if (target.status !== "applied") throw new ApiError("CONFLICT", "这条操作已经撤销");

  const snapshot = await loadFixture();
  const process = snapshot.processes.find((item) => item.pid === target.pid);
  if (!process) throw new ApiError("NOT_FOUND", `process ${target.pid} not found`);

  if (target.action === "priority") {
    const current = mockPriority.get(target.pid) ?? process.priority ?? "normal";
    if (current !== target.after) {
      throw new ApiError(
        "CONFLICT",
        `已被外部修改：当前 ${current}，账本记录 ${target.after ?? "?"}`,
      );
    }
    mockPriority.set(target.pid, (target.before as PriorityKey) ?? "normal");
  } else {
    const current = mockMask.get(target.pid) ?? process.affinityMask ?? 0;
    const expected = target.after ? Number.parseInt(target.after, 16) : 0;
    if (current !== expected) {
      throw new ApiError(
        "CONFLICT",
        `已被外部修改：当前 0x${current.toString(16).toUpperCase()}`,
      );
    }
    mockMask.set(target.pid, target.before ? Number.parseInt(target.before, 16) : 0);
  }

  target.status = "undone";
  const event = pushMockEvent({
    kind: "undo",
    pid: target.pid,
    startTime: target.startTime,
    image: target.image,
    action: target.action,
    before: target.after,
    after: target.before,
    source: "undo",
    status: "applied",
    message: `撤销 ${target.message}`,
    targetId: target.id,
  });
  return { undone: true, message: `已撤销：${target.message}`, event };
}

// ───────────────────────── Mock rules ─────────────────────────

const mockRules: Rule[] = [];
let mockRuleCounter = 0;

export function globMatch(pattern: string, value: string): boolean {
  const p = [...pattern.toLowerCase()];
  const v = [...value.toLowerCase()];
  let pi = 0;
  let vi = 0;
  let star = -1;
  let match = 0;
  while (vi < v.length) {
    if (pi < p.length && (p[pi] === "?" || p[pi] === v[vi])) {
      pi += 1;
      vi += 1;
    } else if (pi < p.length && p[pi] === "*") {
      star = pi;
      match = vi;
      pi += 1;
    } else if (star >= 0) {
      pi = star + 1;
      match += 1;
      vi = match;
    } else {
      return false;
    }
  }
  while (pi < p.length && p[pi] === "*") pi += 1;
  return pi === p.length;
}

function ruleKindEnabled(draft: RuleDraft): boolean {
  return (
    draft.priority !== null ||
    draft.affinity !== null ||
    draft.keepRunning ||
    draft.watchdogCpu !== null ||
    draft.cpuLimit !== null ||
    draft.maxInstances !== null ||
    draft.efficiencyMode !== null ||
    draft.ioPriority !== null ||
    draft.memoryPriority !== null ||
    draft.cpuSets !== null ||
    draft.gpuPriority !== null
  );
}

function ruleMatchesDraft(draft: RuleDraft, process: ProcInfo): boolean {
  const value =
    draft.matchKind === "path"
      ? process.image ?? ""
      : draft.matchKind === "command"
        ? process.commandLine ?? ""
        : draft.matchKind === "publisher"
          ? process.publisher ?? ""
          : process.name;
  return process.pid > 4 && !process.isCritical && globMatch(draft.matchPattern, value);
}

function ruleMatches(rule: Rule, process: ProcInfo): boolean {
  const value =
    rule.matchKind === "path"
      ? process.image ?? ""
      : rule.matchKind === "command"
        ? process.commandLine ?? ""
        : rule.matchKind === "publisher"
          ? process.publisher ?? ""
          : process.name;
  return process.pid > 4 && !process.isCritical && globMatch(rule.matchPattern, value);
}

function maskHex(mask: number | null): string | null {
  return mask === null ? null : `0x${mask.toString(16).toUpperCase()}`;
}

async function mockRuleList(): Promise<Rule[]> {
  return mockRules.map((rule) => ({ ...rule }));
}

async function mockRuleTest(draft: RuleDraft): Promise<RuleTestResult> {
  const snapshot = await loadFixture();
  const matches: RuleMatch[] = snapshot.processes
    .filter((process) => ruleMatchesDraft(draft, process))
    .map((process) => ({
      pid: process.pid,
      startTime: process.startTime,
      image: process.name,
      priority: mockPriority.get(process.pid) ?? process.priority,
      affinity: maskHex(mockMask.get(process.pid) ?? process.affinityMask),
    }));
  return { matches };
}

async function applyMockRule(rule: Rule): Promise<RuleApplyResult> {
  const snapshot = await loadFixture();
  let matched = 0;
  let applied = 0;
  for (const process of snapshot.processes) {
    if (!ruleMatches(rule, process)) continue;
    matched += 1;
    let changed = false;
    if (rule.priority) {
      const current = mockPriority.get(process.pid) ?? process.priority;
      if (current !== rule.priority) {
        mockPriority.set(process.pid, rule.priority);
        changed = true;
      }
    }
    if (rule.affinity) {
      const wanted = Number.parseInt(rule.affinity, 16);
      const current = mockMask.get(process.pid) ?? process.affinityMask;
      if (current !== wanted) {
        mockMask.set(process.pid, wanted);
        changed = true;
      }
    }
    if (changed) applied += 1;
  }
  rule.hitCount += applied;
  rule.lastHitMs = Date.now();
  return {
    matched,
    applied,
    message: `匹配 ${matched} 个进程，调整 ${applied} 个`,
  };
}

async function mockRuleUpsert(draft: RuleDraft): Promise<RuleUpsertResult> {
  if (!draft.name.trim() || !draft.matchPattern.trim()) {
    throw new ApiError("INVALID_ARGUMENT", "规则名与匹配模式不能为空");
  }
  if (!ruleKindEnabled(draft)) {
    throw new ApiError("INVALID_ARGUMENT", "至少需要一个动作");
  }
  const existing = draft.id ? mockRules.find((rule) => rule.id === draft.id) : undefined;
  const rule: Rule = {
    id: existing?.id ?? `mock-rule-${++mockRuleCounter}`,
    name: draft.name.trim(),
    enabled: draft.enabled,
    matchKind: draft.matchKind,
    matchPattern: draft.matchPattern.trim(),
    priority: draft.priority,
    affinity: maskHex(draft.affinity),
    foregroundOnly: draft.foregroundOnly,
    powerSource: draft.powerSource,
    maxInstances: draft.maxInstances,
    keepRunning: draft.keepRunning,
    watchdogCpu: draft.watchdogCpu,
    watchdogSecs: draft.watchdogSecs,
    watchdogAction: draft.watchdogAction,
    cpuLimit: draft.cpuLimit,
    efficiencyMode: draft.efficiencyMode,
    ioPriority: draft.ioPriority,
    memoryPriority: draft.memoryPriority,
    cpuSets: draft.cpuSets,
    gpuPriority: draft.gpuPriority,
    createdAt: existing?.createdAt ?? Date.now(),
    hitCount: existing?.hitCount ?? 0,
    lastHitMs: existing?.lastHitMs ?? null,
  };
  if (existing) {
    Object.assign(existing, rule);
  } else {
    mockRules.push(rule);
  }
  const apply = await applyMockRule(rule);
  return { rule: { ...rule }, apply, conflicts: [] };
}

async function mockRuleSetEnabled(id: string, enabled: boolean): Promise<number> {
  const rule = mockRules.find((item) => item.id === id);
  if (!rule) throw new ApiError("NOT_FOUND", "规则不存在");
  rule.enabled = enabled;
  if (!enabled) return 0;
  const result = await applyMockRule(rule);
  return result.applied;
}

async function mockRuleDelete(id: string): Promise<void> {
  const index = mockRules.findIndex((rule) => rule.id === id);
  if (index >= 0) mockRules.splice(index, 1);
}

async function mockRuleApply(id: string): Promise<RuleApplyResult> {
  const rule = mockRules.find((item) => item.id === id);
  if (!rule) throw new ApiError("NOT_FOUND", "规则不存在");
  return applyMockRule(rule);
}

const mockConfig: ServiceConfig = {
  probalance: true,
  probalanceThreshold: 70,
  probalanceExclusions: [],
  probalanceMax: 8,
  probalanceMaxSecs: 60,
  memTrimAuto: false,
  memTrimIntervalMin: 30,
  memTrimMinMb: 200,
  defaultPriority: null,
  defaultAffinity: null,
  gamingMode: false,
  gamingPatterns: [],
  keepAwake: false,
  timerResolution: false,
};
const mockPowerPlans = [
  { guid: "high", name: "高性能", active: false },
  { guid: "balanced", name: "平衡", active: true },
  { guid: "saver", name: "节能", active: false },
];
let mockOverlay = false;

function mockPowerStatus(): PowerStatus {
  return {
    plans: mockPowerPlans.map((plan) => ({ ...plan })),
    active: mockPowerPlans.find((plan) => plan.active)?.guid ?? null,
  };
}

function mockTrim(): MemTrimResult {
  return { trimmed: 3, failed: 0, freedBytes: 96 * 1024 * 1024 };
}

async function mockOverlayMetrics(): Promise<OverlayMetrics> {
  const snapshot = await loadFixture();
  const total = snapshot.totalMemory || 1;
  return {
    cpu: snapshot.systemCpu,
    memoryPercent: (1 - snapshot.availableMemory / total) * 100,
    fps: null,
    gpu: null,
    foreground: "Aequalis",
  };
}

// ───────────────────────── Public API ─────────────────────────

export const api = {
  snapshot(): Promise<Snapshot> {
    return isTauri ? call<Snapshot>("snapshot") : mockSnapshot();
  },

  topology(): Promise<Topology> {
    return isTauri ? call<Topology>("topology") : Promise.resolve(MOCK_TOPOLOGY);
  },

  serviceStatus(): Promise<ServiceStatus> {
    if (isTauri) return call<ServiceStatus>("svc_status");
    return Promise.resolve({
      connected: false,
      mode: "preview",
      pipe: "\\\\.\\pipe\\aequalis.svc.v1",
      protocol: 1,
      version: "0.1.2",
      system: false,
      elevated: false,
    });
  },

  openReleasePage(): Promise<void> {
    if (isTauri) return call<void>("open_release_page");
    window.open(RELEASE_URL, "_blank", "noopener,noreferrer");
    return Promise.resolve();
  },

  setPriority(pid: number, startTime: string, priority: PriorityKey): Promise<ActionResult> {
    if (!isTauri) return mockSetPriority(pid, priority);
    return call<ActionResult>("set_priority", { pid, startTime, priority });
  },

  setAffinity(pid: number, startTime: string, mask: number): Promise<ActionResult> {
    if (!isTauri) return mockSetAffinity(pid, mask);
    return call<ActionResult>("set_affinity", { pid, startTime, mask });
  },

  ledgerRecent(limit = 100): Promise<LedgerEvent[]> {
    if (!isTauri) return mockLedgerRecent(limit);
    return call<LedgerEvent[]>("ledger_recent", { limit });
  },

  undo(id?: string): Promise<UndoResult> {
    if (!isTauri) return mockUndo(id);
    return call<UndoResult>("ledger_undo", { id: id ?? null });
  },

  ruleList(): Promise<Rule[]> {
    if (!isTauri) return mockRuleList();
    return call<Rule[]>("rule_list");
  },

  ruleUpsert(draft: RuleDraft): Promise<RuleUpsertResult> {
    if (!isTauri) return mockRuleUpsert(draft);
    return call<RuleUpsertResult>("rule_upsert", { draft });
  },

  ruleDelete(id: string): Promise<void> {
    if (!isTauri) return mockRuleDelete(id);
    return call<void>("rule_delete", { id });
  },

  ruleSetEnabled(id: string, enabled: boolean): Promise<number> {
    if (!isTauri) return mockRuleSetEnabled(id, enabled);
    return call<{ ok: boolean; applied: number }>("rule_set_enabled", {
      id,
      enabled,
    }).then((result) => result.applied ?? 0);
  },

  ruleTest(draft: RuleDraft): Promise<RuleTestResult> {
    if (!isTauri) return mockRuleTest(draft);
    return call<RuleTestResult>("rule_test", { draft });
  },

  ruleApply(id: string): Promise<RuleApplyResult> {
    if (!isTauri) return mockRuleApply(id);
    return call<RuleApplyResult>("rule_apply", { id });
  },

  ruleExport(): Promise<string> {
    if (!isTauri) {
      return Promise.resolve(
        JSON.stringify(
          {
            schema: 1,
            rules: mockRules.map((rule) => ({
              name: rule.name,
              enabled: rule.enabled,
              matchKind: rule.matchKind,
              matchPattern: rule.matchPattern,
              priority: rule.priority,
              affinity: rule.affinity ? Number.parseInt(rule.affinity, 16) : null,
              foregroundOnly: rule.foregroundOnly,
              powerSource: rule.powerSource,
              maxInstances: rule.maxInstances ?? null,
              keepRunning: rule.keepRunning ?? false,
              watchdogCpu: rule.watchdogCpu ?? null,
              watchdogSecs: rule.watchdogSecs ?? 10,
              watchdogAction: rule.watchdogAction ?? "none",
              cpuLimit: rule.cpuLimit ?? null,
              efficiencyMode: rule.efficiencyMode ?? null,
              ioPriority: rule.ioPriority ?? null,
              memoryPriority: rule.memoryPriority ?? null,
              cpuSets: rule.cpuSets ?? null,
              gpuPriority: rule.gpuPriority ?? null,
            })),
          },
          null,
          2,
        ),
      );
    }
    return call<string>("rule_export");
  },

  ruleImport(jsonText: string): Promise<{ imported: number; failed: number; errors: string[] }> {
    if (!isTauri) {
      const bundle = JSON.parse(jsonText) as { rules: RuleDraft[] };
      let imported = 0;
      for (const rule of bundle.rules ?? []) {
        mockRules.push({
          id: `mock-rule-${++mockRuleCounter}`,
          name: rule.name,
          enabled: rule.enabled,
          matchKind: rule.matchKind,
          matchPattern: rule.matchPattern,
          priority: rule.priority,
          affinity: maskHex(rule.affinity),
          foregroundOnly: rule.foregroundOnly ?? false,
          powerSource: rule.powerSource ?? "any",
          maxInstances: rule.maxInstances ?? null,
          keepRunning: rule.keepRunning ?? false,
          watchdogCpu: rule.watchdogCpu ?? null,
          watchdogSecs: rule.watchdogSecs ?? 10,
          watchdogAction: rule.watchdogAction ?? "none",
          cpuLimit: rule.cpuLimit ?? null,
          efficiencyMode: rule.efficiencyMode ?? null,
          ioPriority: rule.ioPriority ?? null,
          memoryPriority: rule.memoryPriority ?? null,
          cpuSets: rule.cpuSets ?? null,
          gpuPriority: rule.gpuPriority ?? null,
          createdAt: Date.now(),
          hitCount: 0,
          lastHitMs: null,
        });
        imported += 1;
      }
      return Promise.resolve({ imported, failed: 0, errors: [] });
    }
    return call<{ imported: number; failed: number; errors: string[] }>("rule_import", {
      jsonText,
    });
  },

  configGet(): Promise<ServiceConfig> {
    if (!isTauri) return Promise.resolve({ ...mockConfig });
    return call<ServiceConfig>("config_get");
  },

  configSet(config: ServiceConfig): Promise<ServiceConfig> {
    if (!isTauri) {
      Object.assign(mockConfig, config);
      return Promise.resolve({ ...mockConfig });
    }
    return call<ServiceConfig>("config_set", { config });
  },

  powerStatus(): Promise<PowerStatus> {
    if (!isTauri) return Promise.resolve(mockPowerStatus());
    return call<PowerStatus>("power_status");
  },

  powerSet(guid: string): Promise<PowerStatus> {
    if (!isTauri) {
      for (const plan of mockPowerPlans) plan.active = plan.guid === guid;
      return Promise.resolve(mockPowerStatus());
    }
    return call<PowerStatus>("power_set", { guid });
  },

  powerOverlay(): Promise<{ active: boolean }> {
    if (!isTauri) return Promise.resolve({ active: false });
    return call<{ active: boolean }>("power_overlay");
  },

  powerSetOverlay(enabled: boolean): Promise<{ active: boolean }> {
    if (!isTauri) return Promise.resolve({ active: enabled });
    return call<{ active: boolean }>("power_set_overlay", { enabled });
  },

  memTrim(minMb?: number): Promise<MemTrimResult> {
    if (!isTauri) return Promise.resolve(mockTrim());
    return call<MemTrimResult>("mem_trim", { minMb: minMb ?? null });
  },

  setCpuLimit(
    pid: number,
    startTime: string,
    percent: number | null,
  ): Promise<{ applied: boolean; message: string }> {
    if (!isTauri) {
      return Promise.resolve({
        applied: percent !== null,
        message: percent === null ? "已移除 CPU 上限" : `CPU 上限已设为 ${percent}%`,
      });
    }
    return call<{ applied: boolean; message: string }>("set_cpu_limit", {
      pid,
      startTime,
      percent,
    });
  },

  setEfficiency(
    pid: number,
    startTime: string,
    enabled: boolean,
  ): Promise<ActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        pid,
        applied: true,
        before: enabled ? "off" : "on",
        after: enabled ? "on" : "off",
        message: enabled ? "Efficiency Mode 已开启" : "Efficiency Mode 已关闭",
      });
    }
    return call<ActionResult>("set_efficiency", { pid, startTime, enabled });
  },

  setIoPriority(
    pid: number,
    startTime: string,
    level: string,
  ): Promise<ActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        pid,
        applied: true,
        before: null,
        after: level,
        message: `I/O 优先级 → ${level}`,
      });
    }
    return call<ActionResult>("set_io_priority", { pid, startTime, level });
  },

  setMemoryPriority(
    pid: number,
    startTime: string,
    level: string,
  ): Promise<ActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        pid,
        applied: true,
        before: null,
        after: level,
        message: `内存优先级 → ${level}`,
      });
    }
    return call<ActionResult>("set_memory_priority", { pid, startTime, level });
  },

  setCpuSets(
    pid: number,
    startTime: string,
    ids: number[],
  ): Promise<ActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        pid,
        applied: true,
        before: null,
        after: ids.join(","),
        message: ids.length ? `CPU Sets → ${ids.join(",")}` : "已清除 CPU Sets",
      });
    }
    return call<ActionResult>("set_cpu_sets", { pid, startTime, ids });
  },

  setKeepAwake(enabled: boolean): Promise<void> {
    if (!isTauri) return Promise.resolve();
    return call<void>("set_keep_awake", { enabled });
  },

  setSuspended(
    pid: number,
    startTime: string,
    suspended: boolean,
  ): Promise<ActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        pid,
        applied: true,
        before: suspended ? "running" : "suspended",
        after: suspended ? "suspended" : "running",
        message: suspended ? "进程已挂起" : "进程已恢复",
      });
    }
    return call<ActionResult>("set_suspended", { pid, startTime, suspended });
  },

  gpuPreferenceGet(image: string): Promise<string> {
    if (!isTauri) return Promise.resolve("system");
    return call<string>("gpu_preference_get", { image });
  },

  gpuPreferenceSet(image: string, preference: string): Promise<string> {
    if (!isTauri) return Promise.resolve(preference);
    return call<string>("gpu_preference_set", { image, preference });
  },

  threadList(pid: number, startTime: string): Promise<ThreadInfo[]> {
    if (!isTauri) return Promise.resolve([]);
    return call<ThreadInfo[]>("thread_list", { pid, startTime });
  },

  threadSetPriority(
    pid: number,
    startTime: string,
    tid: number,
    priority: string,
  ): Promise<ThreadActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        tid,
        before: null,
        after: priority,
        message: `线程 ${tid} → ${priority}`,
      });
    }
    return call<ThreadActionResult>("thread_set_priority", {
      pid,
      startTime,
      tid,
      priority,
    });
  },

  threadSetBoost(
    pid: number,
    startTime: string,
    tid: number,
    enabled: boolean,
  ): Promise<ThreadActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        tid,
        before: null,
        after: enabled ? "enabled" : "disabled",
        message: enabled ? "优先级提升已开启" : "优先级提升已关闭",
      });
    }
    return call<ThreadActionResult>("thread_set_boost", {
      pid,
      startTime,
      tid,
      enabled,
    });
  },

  threadSetAffinity(
    pid: number,
    startTime: string,
    tid: number,
    mask: number,
  ): Promise<ThreadActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        tid,
        before: null,
        after: `0x${mask.toString(16).toUpperCase()}`,
        message: `线程 ${tid} 亲和性 → 0x${mask.toString(16).toUpperCase()}`,
      });
    }
    return call<ThreadActionResult>("thread_set_affinity", {
      pid,
      startTime,
      tid,
      mask,
    });
  },

  setGpuPriority(
    pid: number,
    startTime: string,
    level: string,
  ): Promise<ActionResult> {
    if (!isTauri) {
      return Promise.resolve({
        pid,
        applied: true,
        before: null,
        after: level,
        message: `GPU 优先级 → ${level}`,
      });
    }
    return call<ActionResult>("set_gpu_priority", { pid, startTime, level });
  },

  launchProcess(image: string): Promise<void> {
    if (!isTauri) return Promise.resolve();
    return call<void>("launch_process", { image });
  },

  overlayMetrics(): Promise<OverlayMetrics> {
    if (!isTauri) return mockOverlayMetrics();
    return call<OverlayMetrics>("overlay_metrics");
  },

  overlayToggle(show?: boolean, interactive?: boolean): Promise<boolean> {
    if (!isTauri) {
      mockOverlay = show ?? !mockOverlay;
      return Promise.resolve(mockOverlay);
    }
    return call<boolean>("overlay_toggle", {
      show: show ?? null,
      interactive: interactive ?? null,
    });
  },

  overlaySetInteractive(interactive: boolean): Promise<boolean> {
    if (!isTauri) return Promise.resolve(interactive);
    return call<boolean>("overlay_set_interactive", { interactive });
  },

  autostartGet(): Promise<boolean> {
    if (!isTauri) return Promise.resolve(localStorage.getItem("aequalis.autostart") === "1");
    return call<boolean>("autostart_get");
  },

  autostartSet(enabled: boolean): Promise<void> {
    if (!isTauri) {
      localStorage.setItem("aequalis.autostart", enabled ? "1" : "0");
      return Promise.resolve();
    }
    return call<void>("autostart_set", { enabled });
  },

  installService(): Promise<string> {
    if (!isTauri) {
      return Promise.resolve("浏览器预览不会安装系统服务");
    }
    return call<string>("install_service");
  },
};

export function processKey(process: ProcInfo): string {
  return `${process.pid}:${process.startTime}`;
}
