import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ApiError, api, globMatch, isTauri, processKey } from "./bridge";
import { localizeServiceMessage, t, useLanguage } from "./i18n";
import PerformancePage from "./PerformancePage";
import RulesPage from "./RulesPage";
import SettingsPage from "./SettingsPage";
import type {
  ActionResult,
  CpuInfo,
  LedgerEvent,
  LedgerStatus,
  PowerStatus,
  PriorityKey,
  ProcInfo,
  Rule,
  ServiceConfig,
  ServiceStatus,
  Snapshot,
  ThreadInfo,
  Topology,
} from "./types";

type PageId =  | "overview"
  | "processes"
  | "rules"
  | "automation"
  | "performance"
  | "events"
  | "settings";

type FilterId = "all" | "hot" | "managed" | "denied" | "critical";

type ProcessMenuState = { process: ProcInfo; x: number; y: number };

type IconName =
  | "overview"
  | "processes"
  | "rules"
  | "automation"
  | "performance"
  | "events"
  | "settings"
  | "search"
  | "download"
  | "close"
  | "alert"
  | "lock"
  | "chevron"
  | "check"
  | "cpu";

const NAV: { id: PageId; label: string; icon: IconName }[] = [
  { id: "overview", label: "总览", icon: "overview" },
  { id: "processes", label: "进程", icon: "processes" },
  { id: "rules", label: "规则", icon: "rules" },
  { id: "automation", label: "自动化", icon: "automation" },
  { id: "performance", label: "性能", icon: "performance" },
  { id: "events", label: "事件", icon: "events" },
];

const PRIORITIES: { key: PriorityKey; label: string }[] = [
  { key: "idle", label: "空闲" },
  { key: "belowNormal", label: "低于正常" },
  { key: "normal", label: "正常" },
  { key: "aboveNormal", label: "高于正常" },
  { key: "high", label: "高" },
];

const PRIORITY_LABEL: Record<PriorityKey, string> = {
  idle: "空闲",
  belowNormal: "低于正常",
  normal: "正常",
  aboveNormal: "高于正常",
  high: "高",
  realtime: "实时",
};

function formatBytes(bytes: number): string {
  if (!bytes) return "—";
  const mb = bytes / (1024 * 1024);
  if (mb >= 1024) return `${(mb / 1024).toFixed(1)} GB`;
  if (mb >= 10) return `${Math.round(mb)} MB`;
  return `${mb.toFixed(1)} MB`;
}

function formatPercent(value: number): string {
  return value >= 10 ? value.toFixed(1) : value.toFixed(1);
}

function Icon({ name, size = 16 }: { name: IconName; size?: number }) {
  const common = {
    width: size,
    height: size,
    viewBox: "0 0 16 16",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.4,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
  };
  switch (name) {
    case "overview":
      return (
        <svg {...common}>
          <rect x="2.2" y="2.2" width="4.8" height="4.8" rx="1.2" />
          <rect x="9" y="2.2" width="4.8" height="4.8" rx="1.2" />
          <rect x="2.2" y="9" width="4.8" height="4.8" rx="1.2" />
          <rect x="9" y="9" width="4.8" height="4.8" rx="1.2" />
        </svg>
      );
    case "processes":
      return (
        <svg {...common}>
          <path d="M3 4.2H13M3 8H13M3 11.8H10" />
        </svg>
      );
    case "rules":
      return (
        <svg {...common}>
          <path d="M8 1.9 13 3.7V8c0 3.1-2.1 5.2-5 6.2-2.9-1-5-3.1-5-6.2V3.7z" />
          <path d="M5.8 8 7.3 9.5 10.4 6.4" />
        </svg>
      );
    case "automation":
      return (
        <svg {...common}>
          <path d="M2 5h12M2 11h12" />
          <circle cx="6" cy="5" r="1.8" fill="var(--bg-sidebar)" />
          <circle cx="10.5" cy="11" r="1.8" fill="var(--bg-sidebar)" />
        </svg>
      );
    case "performance":
      return (
        <svg {...common}>
          <path d="M1.6 9h2.8L6 4.4l2.3 7.8L10.2 7l1.4 2h2.8" />
        </svg>
      );
    case "events":
      return (
        <svg {...common}>
          <circle cx="8" cy="8" r="5.8" />
          <path d="M8 4.8v3.4l2.2 1.4" />
        </svg>
      );
    case "settings":
      return (
        <svg
          width={size}
          height={size}
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth={2}
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z" />
        </svg>
      );
    case "search":
      return (
        <svg {...common}>
          <circle cx="7" cy="7" r="4.4" />
          <path d="M10.3 10.3l3.1 3.1" />
        </svg>
      );
    case "download":
      return (
        <svg {...common}>
          <path d="M8 2.5v7.2M5.2 7l2.8 2.8L10.8 7M3 13h10" />
        </svg>
      );
    case "close":
      return (
        <svg {...common}>
          <path d="M4 4l8 8M12 4l-8 8" />
        </svg>
      );
    case "alert":
      return (
        <svg {...common}>
          <path d="M8 2.2 14 13H2z" />
          <path d="M8 6v3.2" />
          <circle cx="8" cy="11.2" r=".8" fill="currentColor" stroke="none" />
        </svg>
      );
    case "lock":
      return (
        <svg {...common}>
          <rect x="3.6" y="7" width="8.8" height="6.4" rx="1.4" />
          <path d="M5.8 7V5.2a2.2 2.2 0 0 1 4.4 0V7" />
        </svg>
      );
    case "chevron":
      return (
        <svg {...common}>
          <path d="M6.2 4l4 4-4 4" />
        </svg>
      );
    case "check":
      return (
        <svg {...common} strokeWidth={1.8}>
          <path d="M3.6 8.4 6.4 11.2 12.4 4.8" />
        </svg>
      );
    case "cpu":
      return (
        <svg {...common}>
          <rect x="4.4" y="4.4" width="7.2" height="7.2" rx="1.4" />
          <path d="M6 2v1.6M10 2v1.6M6 12.4V14M10 12.4V14M2 6h1.6M2 10h1.6M12.4 6H14M12.4 10H14" />
        </svg>
      );
    default:
      return null;
  }
}

function Sparkline({ values, height = 44 }: { values: number[]; height?: number }) {
  const width = 300;
  const series = values.length === 1 ? [values[0], values[0]] : values;
  const max = Math.max(20, ...values) * 1.15;
  const points = series.length
    ? series.map((value, index) => {
        const x = (index / Math.max(1, series.length - 1)) * width;
        const y = height - (value / max) * (height - 4) - 2;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
    : [];
  const line = points.join(" ");
  const area = points.length ? `M0,${height} L${points.join(" L")} L${width},${height} Z` : "";
  return (
    <svg
      className="spark"
      viewBox={`0 0 ${width} ${height}`}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id="spark-fill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#8d7cff" stopOpacity=".26" />
          <stop offset="1" stopColor="#8d7cff" stopOpacity="0" />
        </linearGradient>
      </defs>
      {area ? <path d={area} fill="url(#spark-fill)" /> : null}
      {line ? <polyline points={line} fill="none" stroke="#8d7cff" strokeWidth="1.4" /> : null}
    </svg>
  );
}

function useSnapshot() {
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    const load = async () => {
      try {
        const next = await api.snapshot();
        if (!alive) return;
        setSnapshot(next);
        setError(null);
      } catch (cause) {
        if (!alive) return;
        setError(cause instanceof Error ? cause.message : String(cause));
      }
    };
    void load();
    const timer = window.setInterval(load, 1000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  return { snapshot, error };
}

function ruleMatchesProcess(rule: Rule, process: ProcInfo): boolean {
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

export default function App() {
  const { snapshot, error } = useSnapshot();
  const language = useLanguage();
  const [topology, setTopology] = useState<Topology | null>(null);
  const [status, setStatus] = useState<ServiceStatus | null>(null);
  const [page, setPage] = useState<PageId>("processes");
  const [filter, setFilter] = useState<FilterId>("all");
  const [query, setQuery] = useState("");
  const [sortKey, setSortKey] = useState<"cpu" | "memory" | "name">("cpu");
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [processMenu, setProcessMenu] = useState<ProcessMenuState | null>(null);
  const [toast, setToast] = useState<{ kind: "success" | "error"; title: string; detail?: string } | null>(null);
  const [pending, setPending] = useState(false);
  const [events, setEvents] = useState<LedgerEvent[]>([]);
  const [rules, setRules] = useState<Rule[]>([]);
  const [config, setConfig] = useState<ServiceConfig | null>(null);
  const [power, setPower] = useState<PowerStatus | null>(null);
  const [autostart, setAutostart] = useState(false);
  const [overlay, setOverlay] = useState(false);
  const [overlayInteractive, setOverlayInteractive] = useState<boolean>(() => {
    if (typeof localStorage === "undefined") return false;
    return localStorage.getItem("aequalis.overlayInteractive") === "1";
  });
  const [gpuPreference, setGpuPreference] = useState("system");
  const searchRef = useRef<HTMLInputElement>(null);
  const keepAliveRef = useRef<
    Map<string, { image: string; lastSeen: number; lastLaunch: number }>
  >(new Map());

  const refreshRules = useCallback(() => {
    void api
      .ruleList()
      .then(setRules)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refreshRules();
    const timer = window.setInterval(refreshRules, 5000);
    return () => window.clearInterval(timer);
  }, [refreshRules]);

  useEffect(() => {
    void api
      .configGet()
      .then(setConfig)
      .catch(() => undefined);
    void api
      .powerStatus()
      .then(setPower)
      .catch(() => undefined);
    void api
      .autostartGet()
      .then(setAutostart)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    if (!config) return;
    void api
      .setKeepAwake(config.keepAwake)
      .catch(() => undefined);
  }, [config?.keepAwake]);

  const refreshLedger = useCallback(() => {
    void api
      .ledgerRecent(120)
      .then(setEvents)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refreshLedger();
    const timer = window.setInterval(refreshLedger, 3000);
    return () => window.clearInterval(timer);
  }, [refreshLedger]);

  useEffect(() => {
    void api.topology().then(setTopology).catch(() => setTopology(null));
    const loadStatus = () => void api.serviceStatus().then(setStatus).catch(() => setStatus(null));
    loadStatus();
    const timer = window.setInterval(loadStatus, 5000);
    return () => window.clearInterval(timer);
  }, []);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        searchRef.current?.focus();
      }
      if (event.key === "Escape") {
        setQuery("");
        searchRef.current?.blur();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  useEffect(() => {
    if (!toast) return;
    const timer = window.setTimeout(() => setToast(null), 4200);
    return () => window.clearTimeout(timer);
  }, [toast]);

  const rows = useMemo(() => {
    const processes = (snapshot?.processes ?? []).filter(
      (process) => process.pid !== 0 && process.pid !== 4,
    );
    let list = processes;
    if (filter === "hot") list = list.filter((process) => process.cpuPercent >= 1);
    if (filter === "managed") list = list.filter((process) => process.managed || process.drifted);
    if (filter === "denied") list = list.filter((process) => !process.access);
    if (filter === "critical") list = list.filter((process) => process.isCritical);
    const needle = query.trim().toLowerCase();
    if (needle) {
      list = list.filter(
        (process) =>
          process.name.toLowerCase().includes(needle) ||
          (process.image ?? "").toLowerCase().includes(needle) ||
          String(process.pid) === needle,
      );
    }
    const sorted = [...list];
    sorted.sort((a, b) => {
      if (sortKey === "name") return a.name.localeCompare(b.name);
      if (sortKey === "memory") return b.workingSet - a.workingSet;
      return b.cpuPercent - a.cpuPercent;
    });
    return sorted;
  }, [snapshot, filter, query, sortKey]);

  const selected = useMemo(() => {
    if (!selectedKey) return null;
    return (
      snapshot?.processes.find((process) => processKey(process) === selectedKey) ?? null
    );
  }, [snapshot, selectedKey]);

  useEffect(() => {
    if (!selected?.image) {
      setGpuPreference("system");
      return;
    }
    let alive = true;
    void api
      .gpuPreferenceGet(selected.image)
      .then((value) => {
        if (alive) setGpuPreference(value);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [selected?.image]);

  const autoSelected = useRef(false);
  useEffect(() => {
    if (autoSelected.current || selectedKey || rows.length === 0) return;
    autoSelected.current = true;
    setSelectedKey(processKey(rows[0]));
  }, [rows, selectedKey]);

  useEffect(() => {
    if (!isTauri) return;
    void getCurrentWindow()
      .setTheme("dark")
      .catch(() => undefined);
  }, []);

  const historyRef = useRef<{ key: string | null; values: number[] }>({
    key: null,
    values: [],
  });
  const [history, setHistory] = useState<number[]>([]);

  useEffect(() => {
    if (!selected) {
      historyRef.current = { key: null, values: [] };
      setHistory([]);
      return;
    }
    const key = processKey(selected);
    if (historyRef.current.key !== key) {
      historyRef.current = { key, values: [] };
    }
    historyRef.current.values = [
      ...historyRef.current.values.slice(-59),
      selected.cpuPercent,
    ];
    setHistory(historyRef.current.values);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [snapshot?.tsMs, selectedKey]);

  const notify = useCallback((kind: "success" | "error", title: string, detail?: string) => {
    setToast({
      kind,
      title: localizeServiceMessage(title),
      detail: detail ? localizeServiceMessage(detail) : undefined,
    });
  }, []);

  // Keep-running watchdog lives in the user-session app so a SYSTEM service
  // never tries to launch programs into session 0.
  useEffect(() => {
    if (!snapshot) return;
    const state = keepAliveRef.current;
    const now = Date.now();
    for (const rule of rules) {
      if (!rule.enabled || !rule.keepRunning) continue;
      const matches = snapshot.processes.filter((process) =>
        ruleMatchesProcess(rule, process),
      );
      const previous = state.get(rule.id);
      if (matches.length > 0) {
        const image =
          matches.find((process) => process.image)?.image ?? previous?.image;
        if (image) {
          state.set(rule.id, {
            image,
            lastSeen: now,
            lastLaunch: previous?.lastLaunch ?? 0,
          });
        }
        continue;
      }
      if (
        previous?.image &&
        now - previous.lastSeen > 5000 &&
        now - previous.lastLaunch > 15000
      ) {
        state.set(rule.id, { ...previous, lastLaunch: now });
        void api
          .launchProcess(previous.image)
          .then(() =>
            notify(
              "success",
              t(
                `保活：已重启 ${previous.image.split("\\").pop()}`,
                `Keep running: restarted ${previous.image.split("\\").pop()}`,
              ),
              t(`规则「${rule.name}」`, `Rule "${rule.name}"`),
            ),
          )
          .catch((cause) =>
            notify("error", t(`保活重启失败：${rule.name}`, `Keep-running restart failed: ${rule.name}`), String(cause)),
          );
      }
    }
  }, [snapshot, rules, notify]);

  const handleResult = useCallback(
    (result: ActionResult) => {
      notify(
        "success",
        t(`已应用 · ${result.message}`, `Applied · ${result.message}`),
        `PID ${result.pid} · ${t("已记入事件账本", "written to the event ledger")}`,
      );
      refreshLedger();
    },
    [notify, refreshLedger],
  );

  const handleUndo = useCallback(
    async (id?: string) => {
      try {
        const result = await api.undo(id);
        notify(
          "success",
          result.message,
          result.event
            ? `${result.event.image || `PID ${result.event.pid}`} · ${t("账本已更新", "ledger updated")}`
            : undefined,
        );
      } catch (cause) {
        const apiError = cause as ApiError;
        notify("error", t("撤销失败"), `${apiError.code} · ${apiError.message}`);
      } finally {
        refreshLedger();
      }
    },
    [notify, refreshLedger],
  );

  const pinRuleFor = useCallback(
    async (target: ProcInfo) => {
      try {
        // The context menu can be open across a snapshot tick. Read the current
        // service state so pinning saves what is actually applied now.
        const fresh = await api
          .snapshot()
          .then((next) =>
            next.processes.find(
              (process) =>
                process.pid === target.pid && process.startTime === target.startTime,
            ),
          )
          .catch(() => undefined);
        const pinned = fresh ?? target;
        const result = await api.ruleUpsert({
          id: null,
          name: `${pinned.name} ${t("规则", "rule")}`,
          enabled: true,
          matchKind: "name",
          matchPattern: pinned.name,
          priority: pinned.priority ?? null,
          affinity: pinned.affinityMask ?? null,
          foregroundOnly: false,
          powerSource: "any",
          maxInstances: null,
          keepRunning: false,
          watchdogCpu: null,
          watchdogSecs: 10,
          watchdogAction: "none",
          cpuLimit: null,
          efficiencyMode: null,
          ioPriority: null,
          memoryPriority: null,
          cpuSets: null,
          gpuPriority: null,
        });
        notify(
          "success",
          t(`已钉住「${result.rule.name}」`, `Pinned "${result.rule.name}"`),
          result.apply.message,
        );
        refreshRules();
      } catch (cause) {
        const apiError = cause as ApiError;
        notify("error", t("创建规则失败"), `${apiError.code} · ${apiError.message}`);
      }
    },
    [notify, refreshRules],
  );

  const pinRule = useCallback(async () => {
    if (selected) await pinRuleFor(selected);
  }, [pinRuleFor, selected]);

  useEffect(() => {
    if (typeof localStorage === "undefined") return;
    if (localStorage.getItem("aequalis.overlay") === "1") {
      void api
        .overlayToggle(true, overlayInteractive)
        .then(setOverlay)
        .catch(() => undefined);
    }
  }, []);

  const handlePower = useCallback(
    async (guid: string) => {
      try {
        const status = await api.powerSet(guid);
        setPower(status);
        const name = status.plans.find((plan) => plan.active)?.name ?? t("电源计划");
        notify(
          "success",
          t(`已切换到「${name}」`, `Switched to "${name}"`),
          t("系统电源计划已更新", "System power plan updated"),
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("切换电源计划失败"), `${error.code} · ${error.message}`);
      }
    },
    [notify],
  );

  const handleConfig = useCallback(
    async (patch: Partial<ServiceConfig>) => {
      if (!config) return;
      const previous = config;
      const next = { ...config, ...patch };
      setConfig(next);
      try {
        const saved = await api.configSet(next);
        setConfig(saved);
      } catch (cause) {
        setConfig(previous);
        const error = cause as ApiError;
        notify("error", t("保存设置失败"), `${error.code} · ${error.message}`);
      }
    },
    [config, notify],
  );

  const handleCpuLimit = useCallback(
    async (percent: number | null) => {
      if (!selected) return;
      try {
        const result = await api.setCpuLimit(selected.pid, selected.startTime, percent);
        notify("success", result.message);
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 CPU 上限失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify],
  );

  const handleEfficiency = useCallback(
    async (enabled: boolean) => {
      if (!selected) return;
      try {
        const result = await api.setEfficiency(selected.pid, selected.startTime, enabled);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 Efficiency Mode 失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify, refreshLedger],
  );

  const handleIoPriority = useCallback(
    async (level: string) => {
      if (!selected) return;
      try {
        const result = await api.setIoPriority(selected.pid, selected.startTime, level);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 I/O 优先级失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify, refreshLedger],
  );

  const handleMemoryPriority = useCallback(
    async (level: string) => {
      if (!selected) return;
      try {
        const result = await api.setMemoryPriority(selected.pid, selected.startTime, level);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置内存优先级失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify, refreshLedger],
  );

  const handleCpuSets = useCallback(
    async (ids: number[]) => {
      if (!selected) return;
      try {
        const result = await api.setCpuSets(selected.pid, selected.startTime, ids);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 CPU Sets 失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify, refreshLedger],
  );

  const handleSuspend = useCallback(
    async (suspended: boolean) => {
      if (!selected) return;
      try {
        const result = await api.setSuspended(selected.pid, selected.startTime, suspended);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("挂起/恢复失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify, refreshLedger],
  );

  const handleGpuPriority = useCallback(
    async (level: string) => {
      if (!selected) return;
      try {
        const result = await api.setGpuPriority(selected.pid, selected.startTime, level);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 GPU 优先级失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected, notify, refreshLedger],
  );

  const handleGpuPreference = useCallback(
    async (preference: string) => {
      if (!selected?.image) return;
      try {
        const saved = await api.gpuPreferenceSet(selected.image, preference);
        setGpuPreference(saved);
        notify(
          "success",
          t("GPU 适配器偏好已保存"),
          t("对之后启动/重新初始化的进程生效；必要时重启目标进程"),
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 GPU 适配器偏好失败"), `${error.code} · ${error.message}`);
      }
    },
    [selected?.image, notify],
  );

  const handleTrim = useCallback(
    async (minMb: number) => {
      try {
        const result = await api.memTrim(minMb);
        const freed = (result.freedBytes / (1024 * 1024)).toFixed(1);
        notify(
          "success",
          t("内存整理完成"),
          t(
            `整理 ${result.trimmed} 个进程，释放 ${freed} MB${
              result.failed ? ` · ${result.failed} 个失败` : ""
            }`,
            `Trimmed ${result.trimmed} processes, freed ${freed} MB${
              result.failed ? ` · ${result.failed} failed` : ""
            }`,
          ),
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("内存整理失败"), `${error.code} · ${error.message}`);
      }
    },
    [notify],
  );

  const handleAutostart = useCallback(
    async (enabled: boolean) => {
      try {
        await api.autostartSet(enabled);
        setAutostart(enabled);
        notify(
          "success",
          enabled ? t("已开启开机自启动") : t("已关闭开机自启动"),
          enabled ? t("登录后以托盘模式启动", "Starts tray-only after sign-in") : undefined,
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("更新自启动失败"), `${error.code} · ${error.message}`);
      }
    },
    [notify],
  );

  const handleOverlay = useCallback(
    async (visible: boolean) => {
      try {
        const shown = await api.overlayToggle(visible, overlayInteractive);
        setOverlay(shown);
        localStorage.setItem("aequalis.overlay", shown ? "1" : "0");
        notify(
          "success",
          shown ? t("悬浮窗已显示") : t("悬浮窗已隐藏"),
          shown
            ? t(
                overlayInteractive ? "可拖动，位置自动保存" : "鼠标穿透，不挡操作",
                overlayInteractive ? "Draggable, position saved" : "Click-through, never blocks input",
              )
            : undefined,
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("切换悬浮窗失败"), `${error.code} · ${error.message}`);
      }
    },
    [notify, overlayInteractive],
  );

  const handleOverlayInteractive = useCallback(
    async (interactive: boolean) => {
      try {
        const saved = await api.overlaySetInteractive(interactive);
        setOverlayInteractive(saved);
        localStorage.setItem("aequalis.overlayInteractive", saved ? "1" : "0");
        notify(
          "success",
          saved ? t("悬浮窗可拖动") : t("悬浮窗已固定为鼠标穿透"),
          saved
            ? t("可按住悬浮窗拖动；位置会自动保存", "Drag the overlay; its position is saved")
            : t("鼠标穿透，点击会落到下方窗口", "Click-through; input reaches the window below"),
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置悬浮窗交互方式失败"), `${error.code} · ${error.message}`);
      }
    },
    [notify],
  );

  const handleInstallService = useCallback(async () => {
    try {
      const message = await api.installService();
      notify("success", t("已请求管理员权限"), message);
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("安装系统服务失败"), `${error.code} · ${error.message}`);
    }
  }, [notify]);

  useEffect(() => {
    if (!isTauri) return;
    let dispose: (() => void) | undefined;
    void listen<string>("tray-action", async (event) => {
      if (event.payload === "overlay") {
        const shown = await api.overlayToggle(undefined, overlayInteractive);
        setOverlay(shown);
        localStorage.setItem("aequalis.overlay", shown ? "1" : "0");
        return;
      }
      if (event.payload === "power") {
        const high =
          power?.plans.find(
            (plan) => plan.guid === "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
          ) ?? power?.plans.find((plan) => plan.name.includes("高性能"));
        const balanced =
          power?.plans.find((plan) => plan.name.includes("平衡")) ??
          power?.plans.find((plan) => plan.name.includes("Balanced"));
        if (!high) return;
        const target = power?.active === high.guid ? balanced?.guid : high.guid;
        if (target) void handlePower(target);
      }
    }).then((unlisten) => {
      dispose = unlisten;
    });
    return () => dispose?.();
  }, [power, handlePower, overlayInteractive]);

  useEffect(() => {
    const onUndoKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.key.toLowerCase() !== "z") return;
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA")) return;
      event.preventDefault();
      void handleUndo();
    };
    window.addEventListener("keydown", onUndoKey);
    return () => window.removeEventListener("keydown", onUndoKey);
  }, [handleUndo]);

  const applyPriority = useCallback(
    async (priority: PriorityKey) => {
      if (!selected || pending) return;
      setPending(true);
      try {
        handleResult(await api.setPriority(selected.pid, selected.startTime, priority));
      } catch (cause) {
        const apiError = cause as ApiError;
        notify("error", "调整失败", `${apiError.code} · ${apiError.message}`);
      } finally {
        setPending(false);
      }
    },
    [selected, pending, handleResult, notify],
  );

  const applyAffinity = useCallback(    async (mask: number) => {
      if (!selected || pending) return;
      setPending(true);
      try {
        handleResult(await api.setAffinity(selected.pid, selected.startTime, mask));
      } catch (cause) {
        const apiError = cause as ApiError;
        notify("error", "亲和性调整失败", `${apiError.code} · ${apiError.message}`);
      } finally {
        setPending(false);
      }
    },
    [selected, pending, handleResult, notify],
  );

  const openProcessMenu = useCallback((process: ProcInfo, x: number, y: number) => {
    setSelectedKey(processKey(process));
    setProcessMenu({
      process,
      x: Math.max(8, Math.min(x, window.innerWidth - 236)),
      y: Math.max(8, Math.min(y, window.innerHeight - 374)),
    });
  }, []);

  const applyPriorityTo = useCallback(
    async (target: ProcInfo, priority: PriorityKey) => {
      if (pending) return;
      setPending(true);
      try {
        handleResult(await api.setPriority(target.pid, target.startTime, priority));
      } catch (cause) {
        const apiError = cause as ApiError;
        notify("error", t("调整失败"), `${apiError.code} · ${apiError.message}`);
      } finally {
        setPending(false);
      }
    },
    [pending, handleResult, notify],
  );

  const suspendTo = useCallback(
    async (target: ProcInfo, suspended: boolean) => {
      if (pending) return;
      setPending(true);
      try {
        const result = await api.setSuspended(target.pid, target.startTime, suspended);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("挂起/恢复失败"), `${error.code} · ${error.message}`);
      } finally {
        setPending(false);
      }
    },
    [pending, notify, refreshLedger],
  );

  const efficiencyTo = useCallback(
    async (target: ProcInfo, enabled: boolean) => {
      if (pending) return;
      setPending(true);
      try {
        const result = await api.setEfficiency(target.pid, target.startTime, enabled);
        notify("success", result.message);
        refreshLedger();
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", t("设置 Efficiency Mode 失败"), `${error.code} · ${error.message}`);
      } finally {
        setPending(false);
      }
    },
    [pending, notify, refreshLedger],
  );

  const copyProcessPath = useCallback(
    async (target: ProcInfo) => {
      if (!target.image) return;
      try {
        await navigator.clipboard.writeText(target.image);
        notify("success", t("已复制进程路径"), target.image);
      } catch {
        const area = document.createElement("textarea");
        area.value = target.image;
        area.style.position = "fixed";
        area.style.opacity = "0";
        document.body.appendChild(area);
        area.select();
        const copied = document.execCommand("copy");
        area.remove();
        if (copied) notify("success", t("已复制进程路径"), target.image);
        else notify("error", t("复制失败"), target.image);
      }
    },
    [notify],
  );

  useEffect(() => {
    const suppress = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, textarea, select, [contenteditable='true']")) return;
      event.preventDefault();
    };
    window.addEventListener("contextmenu", suppress);
    return () => window.removeEventListener("contextmenu", suppress);
  }, []);

  useEffect(() => {
    if (!processMenu) return;
    const close = () => setProcessMenu(null);
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") close();
    };
    window.addEventListener("blur", close);
    window.addEventListener("resize", close);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("blur", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("keydown", onKey);
    };
  }, [processMenu]);

  const exportSnapshot = useCallback(() => {
    if (!snapshot) return;
    const blob = new Blob([JSON.stringify(snapshot, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = `aequalis-snapshot-${snapshot.tsMs}.json`;
    anchor.click();
    URL.revokeObjectURL(url);
  }, [snapshot]);

  const counts = useMemo(() => {
    const processes = (snapshot?.processes ?? []).filter(
      (process) => process.pid !== 0 && process.pid !== 4,
    );
    return {
      all: processes.length,
      hot: processes.filter((process) => process.cpuPercent >= 1).length,
      managed: processes.filter((process) => process.managed || process.drifted).length,
      denied: processes.filter((process) => !process.access).length,
      critical: processes.filter((process) => process.isCritical).length,
    };
  }, [snapshot]);

  return (
    <div className="app" data-lang={language}>
      <Sidebar
        page={page}
        onNavigate={setPage}
        counts={counts}
        ruleCount={rules.length}
        status={status}
        onFilter={(next) => {
          setFilter(next);
          setPage("processes");
        }}
      />

      <div className="main">
        <Topbar
          query={query}
          onQuery={setQuery}
          status={status}
          snapshot={snapshot}
          searchRef={searchRef}
          onFocusSearch={() => setPage("processes")}
          onSettings={() => setPage("settings")}
        />

        <div className={`content ${page === "processes" ? "" : "single"}`}>
          {page === "processes" ? (
            <>
              <ProcessPage
                rows={rows}
                counts={counts}
                filter={filter}
                onFilter={setFilter}
                query={query}
                sortKey={sortKey}
                onSort={setSortKey}
                selectedKey={selectedKey}
                onSelect={(process) => setSelectedKey(processKey(process))}
                onProcessContextMenu={openProcessMenu}
                snapshot={snapshot}
                error={error}
                onExport={exportSnapshot}
                onNewRule={() => setPage("rules")}
              />
              <Inspector
                process={selected}
                topology={topology}
                history={history}
                pending={pending}
                onPriority={applyPriority}
                onAffinity={applyAffinity}
                onPinRule={pinRule}
                onCpuLimit={handleCpuLimit}
                onEfficiency={handleEfficiency}
                onIoPriority={handleIoPriority}
                onMemoryPriority={handleMemoryPriority}
                onCpuSets={handleCpuSets}
                onSuspend={handleSuspend}
                onGpuPriority={handleGpuPriority}
                gpuPreference={gpuPreference}
                onGpuPreference={handleGpuPreference}
                notify={notify}
                onClose={() => setSelectedKey(null)}
              />
            </>
          ) : page === "overview" ? (
            <Overview
              snapshot={snapshot}
              onOpen={(process) => {
                setSelectedKey(processKey(process));
                setPage("processes");
              }}
            />
          ) : page === "rules" ? (
            <RulesPage
              rules={rules}
              topology={topology}
              snapshot={snapshot}
              onChanged={refreshRules}
              notify={notify}
            />
          ) : page === "performance" ? (
            <PerformancePage
              snapshot={snapshot}
              config={config}
              power={power}
              topology={topology}
              onPower={handlePower}
              onConfig={handleConfig}
              onTrim={handleTrim}
              notify={notify}
            />
          ) : page === "settings" ? (
            <SettingsPage
              autostart={autostart}
              overlay={overlay}
              overlayInteractive={overlayInteractive}
              serviceStatus={status}
              onAutostart={handleAutostart}
              onOverlay={handleOverlay}
              onOverlayInteractive={handleOverlayInteractive}
              onInstallService={handleInstallService}
            />
          ) : page === "events" ? (
            <EventsPage
              events={events}
              connected={status?.connected ?? false}
              onUndo={handleUndo}
            />
          ) : (
            <Placeholder page={page} />
          )}
        </div>

        <StatusBar
          snapshot={snapshot}
          status={status}
          isPreview={!isTauri}
          events={events}
          onUndo={handleUndo}
        />
      </div>

      {processMenu ? (
        <ProcessContextMenu
          menu={processMenu}
          pending={pending}
          onClose={() => setProcessMenu(null)}
          onPriority={(priority) => {
            void applyPriorityTo(processMenu.process, priority);
            setProcessMenu(null);
          }}
          onSuspend={() => {
            void suspendTo(processMenu.process, !processMenu.process.suspended);
            setProcessMenu(null);
          }}
          onEfficiency={() => {
            void efficiencyTo(processMenu.process, !processMenu.process.efficiencyMode);
            setProcessMenu(null);
          }}
          onPinRule={() => {
            void pinRuleFor(processMenu.process);
            setProcessMenu(null);
          }}
          onCopyPath={() => {
            void copyProcessPath(processMenu.process);
            setProcessMenu(null);
          }}
        />
      ) : null}

      {toast ? (
        <div className={`toast ${toast.kind}`} role="status">
          <span className="toast-icon">
            <Icon name={toast.kind === "success" ? "check" : "alert"} size={11} />
          </span>
          <div>
            <div className="toast-title">{toast.title}</div>
            {toast.detail ? <div className="toast-detail">{toast.detail}</div> : null}
          </div>
          <button className="toast-close" onClick={() => setToast(null)} aria-label="关闭">
            <Icon name="close" size={11} />
          </button>
        </div>
      ) : null}
    </div>
  );
}

function Sidebar({
  page,
  onNavigate,
  counts,
  ruleCount,
  status,
  onFilter,
}: {
  page: PageId;
  onNavigate: (page: PageId) => void;
  counts: { all: number; hot: number; managed: number; denied: number; critical: number };
  ruleCount: number;
  status: ServiceStatus | null;
  onFilter: (filter: FilterId) => void;
}) {
  const mode = status?.connected
    ? t("服务已连接")
    : status?.mode === "preview"
      ? t("预览模式")
      : t("本地采样");
  return (
    <aside className="sidebar">
      <div className="brand">
        <img src="/logo.svg" alt="衡境 Aequalis" />
        <div>
          <div className="brand-zh">衡境</div>
          <div className="brand-en">AEQUALIS</div>
        </div>
      </div>

      <nav className="nav">
        {NAV.map((item) => (
          <button
            key={item.id}
            className={`nav-item ${page === item.id ? "active" : ""}`}
            onClick={() => onNavigate(item.id)}
          >
            <Icon name={item.icon} />
            {t(item.label)}
            {item.id === "processes" ? <span className="count">{counts.all}</span> : null}
            {item.id === "rules" ? <span className="count">{ruleCount}</span> : null}
          </button>
        ))}
      </nav>

      <div className="side-label">
        <span>{t("快速视图")}</span>
      </div>
      <div className="nav">
        <button className="sub-item" onClick={() => onFilter("managed")}>
          <i className="swatch managed" />{t("受管")}<span className="count">{counts.managed}</span>
        </button>
        <button className="sub-item" onClick={() => onFilter("hot")}>
          <i className="swatch hot" />{t("高占用")}<span className="count">{counts.hot}</span>
        </button>
        <button className="sub-item" onClick={() => onFilter("critical")}>
          <i className="swatch lock" />{t("系统关键")}<span className="count">{counts.critical}</span>
        </button>
        <button className="sub-item" onClick={() => onFilter("denied")}>
          <i className="swatch deny" />{t("拒绝访问")}<span className="count">{counts.denied}</span>
        </button>
      </div>

      <div className="side-label">
        <span>{t("场景预设")}</span>
        <span className="muted tiny">M4</span>
      </div>
      <div className="nav">
        <button className="sub-item" disabled>
          <i className="swatch rule" />{t("游戏 · 只用 P 核")}
        </button>
        <button className="sub-item" disabled>
          <i className="swatch rule" />{t("创作 · 编译限核")}
        </button>
      </div>

      <div className="side-foot">
        <div className="svc-card">
          <div className="svc-top">
            <i className={`dot ${status?.connected ? "" : "amber"}`} />
            {mode}
            <span className="mono svc-version">v{status?.version ?? "0.1.2"}</span>
          </div>
          <div className="svc-meta">
            <span>{t("采样 1 Hz")}</span>
            <span className="mono">{snapshotSource(status)}</span>
          </div>
          <div className="svc-meta">
            <span>{t(`进程 ${counts.all}`, `${counts.all} processes`)}</span>
            <span>{t(`托管 ${counts.managed} · 规则 ${ruleCount}`, `Managed ${counts.managed} · Rules ${ruleCount}`)}</span>
          </div>
        </div>
        <div className="user">
          <div className="avatar">YH</div>
          <div>
            <div className="user-name">Yao Hui</div>
            <div className="user-sub">{t("本地账户")}</div>
          </div>
          <button className="icon-btn subtle" aria-label={t("设置")} onClick={() => onNavigate("settings")}>
            <Icon name="settings" />
          </button>
        </div>
      </div>
    </aside>
  );
}

function snapshotSource(status: ServiceStatus | null): string {
  if (!status) return "—";
  if (status.mode === "preview") return "fixture";
  return status.connected ? "service" : "local";
}

function Topbar({
  query,
  onQuery,
  status,
  snapshot,
  searchRef,
  onFocusSearch,
  onSettings,
}: {
  query: string;
  onQuery: (value: string) => void;
  status: ServiceStatus | null;
  snapshot: Snapshot | null;
  searchRef: RefObject<HTMLInputElement | null>;
  onFocusSearch: () => void;
  onSettings: () => void;
}) {
  return (
    <header className="topbar">
      <div className="search">
        <Icon name="search" />
        <input
          ref={searchRef}
          value={query}
          onChange={(event) => onQuery(event.target.value)}
          onFocus={onFocusSearch}
          placeholder={t("搜索进程、路径或 PID…")}
          aria-label="搜索进程"
        />
        <kbd>Ctrl K</kbd>
      </div>
      <div className={`pill ${status?.connected ? "" : "steady"}`}>
        <i className={`dot ${status?.connected ? "" : "amber"}`} />
        {status?.connected ? t("服务已连接") : status?.mode === "preview" ? t("预览模式") : t("本地采样")}
      </div>
      <div className="pill">
        CPU <b>{snapshot ? formatPercent(snapshot.systemCpu) : "—"}%</b>
      </div>
      <div className="pill">
        {t("进程")} <b>{snapshot?.processCount ?? "—"}</b>
      </div>
      <button className="icon-btn" aria-label={t("设置")} onClick={onSettings}>
        <Icon name="settings" />
      </button>
    </header>
  );
}

function ProcessContextMenu({
  menu,
  pending,
  onClose,
  onPriority,
  onSuspend,
  onEfficiency,
  onPinRule,
  onCopyPath,
}: {
  menu: ProcessMenuState;
  pending: boolean;
  onClose: () => void;
  onPriority: (priority: PriorityKey) => void;
  onSuspend: () => void;
  onEfficiency: () => void;
  onPinRule: () => void;
  onCopyPath: () => void;
}) {
  const process = menu.process;
  const canEdit = process.access && !process.isCritical && !pending;
  return (
    <div
      className="ctx-layer"
      onPointerDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        onClose();
      }}
    >
      <div
        className="ctx-menu"
        data-testid="process-context-menu"
        role="menu"
        style={{ left: menu.x, top: menu.y }}
        onContextMenu={(event) => {
          event.preventDefault();
          event.stopPropagation();
        }}
      >
        <div className="ctx-head">
          <b>{process.name}</b>
          <span>PID {process.pid}</span>
          {process.image ? <small title={process.image}>{process.image}</small> : null}
        </div>
        <div className="ctx-label">{t("优先级")}</div>
        {PRIORITIES.map((priority) => (
          <button
            key={priority.key}
            type="button"
            className={`ctx-item ${process.priority === priority.key ? "current" : ""}`}
            role="menuitem"
            disabled={!canEdit}
            onClick={() => {
              onPriority(priority.key);
              onClose();
            }}
          >
            <span className="ctx-check">{process.priority === priority.key ? "✓" : ""}</span>
            {t(priority.label)}
          </button>
        ))}
        <button
          type="button"
          className="ctx-item"
          role="menuitem"
          disabled
          title={t("实时优先级在 M0 被策略禁用", "Realtime priority is disabled by policy")}
        >
          <span className="ctx-check" />
          {t("实时")}
        </button>
        <div className="ctx-sep" />
        <button
          type="button"
          className="ctx-item"
          role="menuitem"
          disabled={!canEdit}
          onClick={() => {
            onSuspend();
            onClose();
          }}
        >
          <span className="ctx-check" />
          {process.suspended ? t("恢复进程") : t("挂起进程")}
        </button>
        <button
          type="button"
          className="ctx-item"
          role="menuitem"
          disabled={!canEdit}
          onClick={() => {
            onEfficiency();
            onClose();
          }}
        >
          <span className="ctx-check" />
          {process.efficiencyMode ? t("关闭效率模式") : t("开启效率模式")}
        </button>
        <button
          type="button"
          className="ctx-item"
          role="menuitem"
          disabled={!canEdit}
          onClick={() => {
            onPinRule();
            onClose();
          }}
          title={t("保存当前优先级与亲和性，游戏下次启动自动应用", "Save current priority and affinity for future launches")}
        >
          <span className="ctx-check" />
          {t("钉住为规则")}
        </button>
        <button
          type="button"
          className="ctx-item"
          role="menuitem"
          disabled={!process.image}
          onClick={() => {
            onCopyPath();
            onClose();
          }}
        >
          <span className="ctx-check" />
          {t("复制进程路径")}
        </button>
        {!process.access || process.isCritical ? (
          <div className="ctx-note">{t("该进程受保护或权限不足，仅可复制路径。", "Protected process: editing is unavailable.")}</div>
        ) : null}
      </div>
    </div>
  );
}

function ProcessPage({
  rows,
  counts,
  filter,
  onFilter,
  query,
  sortKey,
  onSort,
  selectedKey,
  onSelect,
  onProcessContextMenu,
  snapshot,
  error,
  onExport,
  onNewRule,
}: {
  rows: ProcInfo[];
  counts: { all: number; hot: number; managed: number; denied: number; critical: number };
  filter: FilterId;
  onFilter: (filter: FilterId) => void;
  query: string;
  sortKey: "cpu" | "memory" | "name";
  onSort: (key: "cpu" | "memory" | "name") => void;
  selectedKey: string | null;
  onSelect: (process: ProcInfo) => void;
  onProcessContextMenu: (process: ProcInfo, x: number, y: number) => void;
  snapshot: Snapshot | null;
  error: string | null;
  onExport: () => void;
  onNewRule: () => void;
}) {
  const chips: { id: FilterId; label: string; count: number }[] = [
    { id: "all", label: "全部", count: counts.all },
    { id: "managed", label: "受管", count: counts.managed },
    { id: "hot", label: "高占用", count: counts.hot },
    { id: "denied", label: "拒绝访问", count: counts.denied },
    { id: "critical", label: "系统关键", count: counts.critical },
  ];

  return (
    <section className="page">
      <div className="eyebrow">— {t("工作台 / 进程")}</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>{t("进程")}</h1>
            <span className="count-badge">{counts.all} PROCESSES</span>
          </div>
          <p className="page-sub">
            {t("按名字、路径或 PID 找到它；改优先级、绑核心。每一次改动都由服务执行并回执。")}
          </p>
        </div>
        <div className="page-actions">
          <button className="btn" onClick={onExport} disabled={!snapshot}>
            <Icon name="download" size={13} />
            {t("导出快照")}
          </button>
          <button className="btn primary" onClick={onNewRule}>
            {t("新建规则")}
          </button>
        </div>
      </div>

      {error ? (
        <div className="banner">
          <Icon name="alert" size={13} />
          <span>{t("读取进程失败：", "Failed to read processes: ")}{error}。{t("服务与本地采样都不可用。", "Service and local sampling are both unavailable.")}</span>
        </div>
      ) : null}

      <div className="toolbar">
        {chips.map((chip) => (
          <button
            key={chip.id}
            className={`chip-filter ${filter === chip.id ? "on" : ""}`}
            onClick={() => onFilter(chip.id)}
          >
            {t(chip.label)}
            <span className="n">{chip.count}</span>
          </button>
        ))}
        <div className="toolbar-right">
          <span className="toolbar-note mono">
            {query
              ? t(`匹配 ${rows.length}`, `Matched ${rows.length}`)
              : t(
                  `显示 ${Math.min(rows.length, 400)} / ${counts.all}`,
                  `Showing ${Math.min(rows.length, 400)} / ${counts.all}`,
                )}
          </span>
        </div>
      </div>

      <div className="table">
        <div className="thead">
          <button className={`th ${sortKey === "name" ? "sorted" : ""}`} onClick={() => onSort("name")}>
            {t("进程")}
          </button>
          <span className="th r">PID</span>
          <button className={`th r ${sortKey === "cpu" ? "sorted" : ""}`} onClick={() => onSort("cpu")}>
            CPU
          </button>
          <button
            className={`th r ${sortKey === "memory" ? "sorted" : ""}`}
            onClick={() => onSort("memory")}
          >
            {t("内存")}
          </button>
          <span className="th c">{t("优先级")}</span>
          <span className="th c">{t("亲和性")}</span>
          <span className="th r">{t("状态")}</span>
        </div>

        <div className="table-body">
          {!snapshot && !error
            ? Array.from({ length: 12 }, (_, index) => (
                <div className="trow skeleton" key={index}>
                  <span className="sk-name" />
                  <span />
                  <span />
                </div>
              ))
            : null}

          {rows.slice(0, 400).map((process) => {
            const key = processKey(process);
            return (
              <button
                key={key}
                className={`trow ${selectedKey === key ? "selected" : ""}`}
                onClick={() => onSelect(process)}
                onContextMenu={(event) => {
                  event.preventDefault();
                  event.stopPropagation();
                  onProcessContextMenu(process, event.clientX, event.clientY);
                }}
              >
                <span className="cell proc">
                  <span className={`picon ${iconTone(process)}`}>{initials(process.name)}</span>
                  <span className="pname">
                    <b>{process.name}</b>
                    <span>{process.image ?? `PID ${process.pid} · ${t("无法读取路径")}`}</span>
                  </span>
                </span>
                <span className="cell r num muted">{process.pid}</span>
                <span className="cell r cpu-cell">
                  <span className="cpu-bar">
                    <i
                      style={{
                        width: `${Math.max(1, Math.min(100, process.cpuPercent))}%`,
                      }}
                    />
                  </span>
                  <span className="num">{formatPercent(process.cpuPercent)}%</span>
                </span>
                <span className="cell r num muted">{formatBytes(process.workingSet)}</span>
                <span className="cell c">
                  {process.priority ? (
                    <span className="prio" data-prio={process.priority}>
                      {t(PRIORITY_LABEL[process.priority])}
                    </span>
                  ) : (
                    <span className="muted">—</span>
                  )}
                </span>
                <span className="cell c">
                  {process.affinityMask != null ? (
                    <span className="aff mono">{affinityLabel(process.affinityMask)}</span>
                  ) : (
                    <span className="muted">—</span>
                  )}
                </span>
                <span className={`cell state ${stateTone(process)}`}>
                  {process.isCritical ? <Icon name="lock" size={11} /> : <i className="d" />}
                  {process.isCritical
                    ? t("系统关键")
                    : process.drifted
                      ? t("外部修改")
                      : process.managed
                        ? t("受管")
                        : process.access
                          ? t("可管理")
                          : t("拒绝访问")}
                </span>
              </button>
            );
          })}

          {snapshot && rows.length === 0 ? (
            <div className="empty">
              <div className="empty-title">{t("没有匹配的进程")}</div>
              <div className="empty-sub">
                {t("换个关键词，或切回「全部」。", "Try another keyword, or switch back to All.")}
              </div>
            </div>
          ) : null}
        </div>

        <div className="table-foot">
          <span>{t("采样 1 Hz · 仅显示前 400 行", "Sampling 1 Hz · showing first 400 rows")}</span>
          <span className="right mono">
            {snapshot ? new Date(snapshot.tsMs).toLocaleTimeString("zh-CN", { hour12: false }) : "—"}
          </span>
        </div>
      </div>
    </section>
  );
}

function Inspector({
  process,
  topology,
  history,
  pending,
  onPriority,
  onAffinity,
  onPinRule,
  onCpuLimit,
  onEfficiency,
  onIoPriority,
  onMemoryPriority,
  onCpuSets,
  onSuspend,
  onGpuPriority,
  gpuPreference,
  onGpuPreference,
  notify,
  onClose,
}: {
  process: ProcInfo | null;
  topology: Topology | null;
  history: number[];
  pending: boolean;
  onPriority: (priority: PriorityKey) => void;
  onAffinity: (mask: number) => void;
  onPinRule: () => void;
  onCpuLimit: (percent: number | null) => void;
  onEfficiency: (enabled: boolean) => void;
  onIoPriority: (level: string) => void;
  onMemoryPriority: (level: string) => void;
  onCpuSets: (ids: number[]) => void;
  onSuspend: (suspended: boolean) => void;
  onGpuPriority: (level: string) => void;
  gpuPreference: string;
  onGpuPreference: (preference: string) => void;
  notify: (kind: "success" | "error", title: string, detail?: string) => void;
  onClose: () => void;
}) {
  const [mask, setMask] = useState<number>(0);
  const [cpuLimit, setCpuLimit] = useState(50);
  const [cpuSetIds, setCpuSetIds] = useState<Set<number>>(new Set());
  const [threads, setThreads] = useState<ThreadInfo[]>([]);
  const [threadsLoading, setThreadsLoading] = useState(false);

  useEffect(() => {
    setMask(process?.affinityMask ?? 0);
  }, [process?.pid, process?.startTime, process?.affinityMask]);

  useEffect(() => {
    setCpuSetIds(new Set(process?.cpuSets ?? []));
    // Reset only when the process or its CPU Sets change, not on every tick.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [process?.pid, process?.startTime, process?.cpuSets?.join(",")]);

  const refreshThreads = useCallback(async () => {
    if (!process) return;
    setThreadsLoading(true);
    try {
      setThreads(await api.threadList(process.pid, process.startTime));
    } catch (cause) {
      notify("error", "读取线程失败", String(cause));
    } finally {
      setThreadsLoading(false);
    }
  }, [process?.pid, process?.startTime, notify]);

  useEffect(() => {
    void refreshThreads();
  }, [refreshThreads]);

  const setThreadPriority = async (tid: number, priority: string) => {
    if (!process) return;
    try {
      const result = await api.threadSetPriority(
        process.pid,
        process.startTime,
        tid,
        priority,
      );
      notify("success", result.message);
      void refreshThreads();
    } catch (cause) {
      notify("error", "设置线程优先级失败", String(cause));
    }
  };

  const setThreadBoost = async (tid: number, enabled: boolean) => {
    if (!process) return;
    try {
      const result = await api.threadSetBoost(
        process.pid,
        process.startTime,
        tid,
        enabled,
      );
      notify("success", result.message);
      void refreshThreads();
    } catch (cause) {
      notify("error", "设置线程优先级提升失败", String(cause));
    }
  };

  const setThreadAffinity = async (tid: number, raw: string) => {
    if (!process) return;
    const mask = Number.parseInt(raw.replace(/^0x/i, ""), 16);
    if (!Number.isFinite(mask) || mask <= 0) {
      notify("error", "线程亲和性无效", "请输入十六进制掩码，例如 0xFF");
      return;
    }
    try {
      const result = await api.threadSetAffinity(
        process.pid,
        process.startTime,
        tid,
        mask,
      );
      notify("success", result.message);
      void refreshThreads();
    } catch (cause) {
      notify("error", "设置线程亲和性失败", String(cause));
    }
  };

  if (!process) {
    return (
      <aside className="inspector inspector-empty">
        <div className="inspector-empty-inner">
          <span className="empty-icon">
            <Icon name="cpu" size={20} />
          </span>
          <div className="empty-title">{t("选一个进程")}</div>
          <div className="empty-sub">
            {t("右侧会显示它的实时曲线、调度属性与可执行的操作。", "Its live chart, scheduling attributes and available actions will appear here.")}
          </div>
        </div>
        <div className="inspector-empty-foot">
          <kbd>↑</kbd> <kbd>↓</kbd> {t("选择 ·", "select ·")} <kbd>Esc</kbd> {t("清除搜索")}
        </div>
      </aside>
    );
  }

  const cpus = topology?.cpus ?? [];
  const pCores = cpus.filter((cpu) => cpu.kind === "p");
  const eCores = cpus.filter((cpu) => cpu.kind === "e");
  const stdCores = cpus.filter((cpu) => cpu.kind === "std");
  const hybrid = topology?.hybrid ?? false;
  const canEdit = process.access && !process.isCritical;

  const toggle = (cpu: CpuInfo) => {
    if (!canEdit) return;
    setMask((current) => toggleBit(current, cpu.index));
  };

  return (
    <aside className="inspector">
      <div className="ins-head">
        <span className={`picon ${iconTone(process)}`}>{initials(process.name)}</span>
        <div className="ins-title-wrap">
          <div className="ins-title">{process.name}</div>
          <div className="ins-sub">
            {process.access ? t("句柄可打开") : t("拒绝访问")}
            {process.drifted ? (
              <span className="drift-tag"> · {t("外部修改")}</span>
            ) : process.managed ? (
              <span className="managed-tag"> · {t("受管")}</span>
            ) : null}
          </div>
          <div className="ins-sub mono ellipsis" title={process.image ?? undefined}>
            {process.image ?? t("路径不可读")}
          </div>
        </div>
        <button className="icon-btn subtle" onClick={onClose} aria-label={t("关闭检查器")}>
          <Icon name="close" size={13} />
        </button>
      </div>

      <div className="card">
        <div className="live-top">
          <span className="live-cpu mono">{formatPercent(process.cpuPercent)}</span>
          <span className="unit">% CPU</span>
          <span className="live-tag">{history.length}s</span>
        </div>
        <Sparkline values={history} />
        <div className="live-meta">
          <div>
            {t("内存")}<b>{formatBytes(process.workingSet)}</b>
          </div>
          <div>
            {t("线程")}<b>{process.threads}</b>
          </div>
          <div>
            {t("句柄")}<b>{process.handles}</b>
          </div>
          <div>
            {t("会话")}<b>{process.session}</b>
          </div>
        </div>
      </div>

      <div className="section">
        <div className="sec-title">
          {t("调度")}<span className="hint">{pending ? t("应用中…") : t("即时生效")}</span>
        </div>
        <div className="seg">
          {PRIORITIES.map((priority) => (
            <button
              key={priority.key}
              className={process.priority === priority.key ? "on" : ""}
              disabled={!canEdit || pending}
              onClick={() => onPriority(priority.key)}
            >
              {t(priority.label)}
            </button>
          ))}
          <button className="seg-disabled" disabled title={t("实时优先级在 M0 被策略禁用", "Realtime priority is disabled by policy")}>
            {t("实时")}
          </button>
        </div>

        {cpus.length ? (
          <div className="affinity">
            {hybrid ? (
              <>
                <CpuGroup
                  label={t("P 核")}
                  tone="p"
                  cpus={pCores}
                  mask={mask}
                  disabled={!canEdit}
                  onToggle={toggle}
                />
                <CpuGroup
                  label={t("E 核")}
                  tone="e"
                  cpus={eCores}
                  mask={mask}
                  disabled={!canEdit}
                  onToggle={toggle}
                />
              </>
            ) : (
              <CpuGroup
                label={t("逻辑处理器")}
                tone="std"
                cpus={stdCores}
                mask={mask}
                disabled={!canEdit}
                onToggle={toggle}
              />
            )}

            <div className="affinity-foot">
              <span className="mono">0x{mask.toString(16).toUpperCase()}</span>
              <span className="muted">
                {t("已选", "Selected")} {countBits(mask)} / {cpus.length}
              </span>
              <button
                className="btn small"
                disabled={!canEdit || pending || mask === 0 || mask === process.affinityMask}
                onClick={() => onAffinity(mask)}
              >
                {t("应用亲和性")}
              </button>
            </div>

            {hybrid ? (
              <div className="warn">
                <Icon name="alert" size={12} />
                <span>
                  {t("锁定核心会覆盖 Thread Director 的能效调度；想要「偏好」而不是「锁定」，后续版本改用 CPU 集。")}
                </span>
              </div>
            ) : null}

            <button
              className="btn pin-rule"
              disabled={!canEdit || pending || (!process.priority && !process.affinityMask)}
              onClick={onPinRule}
              title={t("把当前优先级与亲和性保存为规则，同名进程下次启动时自动应用", "Save the current priority and affinity as a rule and apply it automatically on next launch")}
            >
              {t("钉住为规则")}
            </button>
          </div>
        ) : null}
      </div>

      <div className="section">
        <div className="sec-title">
          {t("CPU 上限")}<span className="hint">{t("Job 硬上限")}</span>
        </div>
        <div className="cpu-limit">
          <input
            type="range"
            min={10}
            max={100}
            step={5}
            value={cpuLimit}
            disabled={!canEdit}
            onChange={(event) => setCpuLimit(Number(event.target.value))}
          />
          <span className="mono">{cpuLimit}%</span>
          <button
            className="btn small"
            disabled={!canEdit}
            onClick={() => onCpuLimit(cpuLimit)}
          >
            {t("应用")}
          </button>
          <button
            className="btn small"
            disabled={!canEdit}
            onClick={() => onCpuLimit(null)}
          >
            {t("移除")}
          </button>
        </div>
        <p className="panel-text">
          {t("按整机 CPU 百分比限制；部分反作弊或已在不可嵌套 Job 中的进程会拒绝。")}
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          {t("更多调度")}<span className="hint">EcoQoS / I/O / {t("内存")}</span>
        </div>
        <div className="extra-sched">
          <label>
            Efficiency Mode
            <button
              className={`toggle ${process.efficiencyMode ? "on" : ""}`}
              onClick={() => onEfficiency(!process.efficiencyMode)}
              aria-pressed={process.efficiencyMode ?? false}
              aria-label="切换 Efficiency Mode"
              disabled={!canEdit}
            >
              <i />
            </button>
            <b>{process.efficiencyMode ? t("开") : t("关")}</b>
          </label>
          <label>
            {t("I/O 优先级")}
            <select
              value={process.ioPriority ?? "normal"}
              disabled={!canEdit}
              onChange={(event) => onIoPriority(event.target.value)}
            >
              <option value="veryLow">{t("很低")}</option>
              <option value="low">{t("低")}</option>
              <option value="normal">{t("正常")}</option>
              <option value="high">{t("高")}</option>
            </select>
          </label>
          <label>
            {t("内存优先级")}
            <select
              value={process.memoryPriority ?? "normal"}
              disabled={!canEdit}
              onChange={(event) => onMemoryPriority(event.target.value)}
            >
              <option value="veryLow">{t("很低")}</option>
              <option value="low">{t("低")}</option>
              <option value="medium">{t("中")}</option>
              <option value="belowNormal">{t("低于正常")}</option>
              <option value="normal">{t("正常")}</option>
            </select>
          </label>
        </div>
        <p className="panel-text">
          {t("Efficiency Mode 会让进程使用低功耗调度（EcoQoS）；I/O 与内存优先级会立即写入账本，可在事件页撤销。")}
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          GPU<span className="hint">D3DKMT / {t("适配器偏好")}</span>
        </div>
        <div className="extra-sched">
          <label>
            {t("GPU 优先级")}
            <select
              value={process.gpuPriority ?? "normal"}
              disabled={!canEdit}
              onChange={(event) => onGpuPriority(event.target.value)}
            >
              <option value="idle">{t("空闲")}</option>
              <option value="belowNormal">{t("低于正常")}</option>
              <option value="normal">{t("正常")}</option>
              <option value="aboveNormal">{t("高于正常")}</option>
              <option value="high">{t("高")}</option>
            </select>
          </label>
          <label>
            {t("适配器偏好")}
            <select
              value={gpuPreference}
              disabled={!canEdit || !process.image}
              onChange={(event) => onGpuPreference(event.target.value)}
            >
              <option value="system">{t("跟随系统")}</option>
              <option value="power">{t("省电 GPU")}</option>
              <option value="high">{t("高性能 GPU")}</option>
            </select>
          </label>
        </div>
        <p className="panel-text">
          {t("GPU 优先级通过 D3DKMT 设置；“适配器偏好”写入当前用户 UserGpuPreferences，目标进程需重启后生效。")}
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          CPU Sets<span className="hint">{t("软亲和，不替代硬掩码")}</span>
        </div>
        {cpus.length ? (
          <>
            <div className="cpu-grid">
              {cpus.map((cpu) => {
                const on = cpuSetIds.has(cpu.id);
                return (
                  <button
                    key={cpu.id}
                    className={`cpu ${cpu.kind} ${on ? "on" : ""}`}
                    disabled={!canEdit}
                    onClick={() =>
                      setCpuSetIds((previous) => {
                        const next = new Set(previous);
                        if (next.has(cpu.id)) next.delete(cpu.id);
                        else next.add(cpu.id);
                        return next;
                      })
                    }
                    aria-pressed={on}
                    title={`CPU ${cpu.index} · Set ${cpu.id}`}
                  >
                    {cpu.index}
                  </button>
                );
              })}
            </div>
            <div className="affinity-foot">
              <span className="muted">
                {t("已选", "Selected")} {cpuSetIds.size} / {cpus.length}
              </span>
              <button
                className="btn small"
                disabled={!canEdit}
                onClick={() => onCpuSets([...cpuSetIds])}
              >
                {t("应用 CPU Sets", "Apply CPU Sets")}
              </button>
              <button
                className="btn small"
                disabled={!canEdit}
                onClick={() => onCpuSets([])}
              >
                {t("清除")}
              </button>
            </div>
          </>
        ) : (
          <div className="muted">{t("等待 CPU 拓扑。")}</div>
        )}
        <p className="panel-text">
          {t("CPU Sets 是推荐集，调度器仍可在空闲时使用其他核；要硬隔离请用上面的亲和性掩码。")}
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          {t("线程")}<span className="hint">{threadsLoading ? t("读取中…") : `${threads.length}`}</span>
        </div>
        <div className="thread-list">
          {threads.map((thread) => (
            <div className="thread-row" key={thread.tid}>
              <span className="mono">TID {thread.tid}</span>
              <select
                value={thread.priority ?? "normal"}
                disabled={!canEdit}
                onChange={(event) =>
                  void setThreadPriority(thread.tid, event.target.value)
                }
              >
                <option value="idle">{t("空闲")}</option>
                <option value="lowest">{t("最低")}</option>
                <option value="belowNormal">{t("低于正常")}</option>
                <option value="normal">{t("正常")}</option>
                <option value="aboveNormal">{t("高于正常")}</option>
                <option value="highest">{t("最高")}</option>
                <option value="critical">{t("关键")}</option>
              </select>
              <button
                className={`toggle ${thread.boost !== false ? "on" : ""}`}
                disabled={!canEdit}
                onClick={() => void setThreadBoost(thread.tid, thread.boost === false)}
                aria-pressed={thread.boost !== false}
                aria-label={t("切换线程优先级提升")}
              >
                <i />
              </button>
              <input
                className="thread-aff"
                key={`${thread.tid}-${thread.affinity ?? "mask"}`}
                defaultValue={`0x${Number.parseInt(
                  thread.affinity ?? `0x${((process.affinityMask ?? 0) >>> 0).toString(16)}`,
                  16,
                )
                  .toString(16)
                  .toUpperCase()}`}
                disabled={!canEdit}
                title={t("线程亲和性掩码（十六进制）")}
                onBlur={(event) => void setThreadAffinity(thread.tid, event.target.value)}
              />
            </div>
          ))}
          {!threads.length && !threadsLoading ? (
            <div className="muted">{t("没有可读取的线程。")}</div>
          ) : null}
        </div>
        <button className="btn small" disabled={!canEdit || threadsLoading} onClick={() => void refreshThreads()}>
          {t("刷新线程")}
        </button>
        <p className="panel-text">
          {t("优先级与提升开关作用于单个线程；亲和性输入十六进制掩码并失焦生效。系统关键进程拒绝修改。")}
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          {t("进程控制")}<span className="hint">{t("挂起 / 恢复")}</span>
        </div>
        <div className="affinity-foot">
          <span className="muted">
            {process.suspended ? t("已挂起") : t("运行中")}
          </span>
          <button
            className="btn small"
            disabled={!canEdit}
            onClick={() => onSuspend(!process.suspended)}
          >
            {process.suspended ? t("恢复进程") : t("挂起进程")}
          </button>
        </div>
        <p className="panel-text">
          {t("挂起会暂停目标的全部线程；挂起后仍可在本检查器里恢复。系统关键/无权限进程不可操作。")}
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          {t("详情")}<span className="hint mono">PID {process.pid}</span>
        </div>
        <div className="kv">
          <span>{t("父进程")}</span>
          <span className="mono">{process.parentPid || "—"}</span>
          <span>{t("启动时间")}</span>
          <span className="mono">{filetimeToDate(process.startTime)}</span>
          <span>{t("CPU 时间")}</span>
          <span className="mono">{(process.cpuTimeMs / 1000).toFixed(1)} s</span>
          <span>{t("私有内存")}</span>
          <span className="mono">{formatBytes(process.privateBytes)}</span>
          <span>{t("I/O 读 / 写")}</span>
          <span className="mono">
            {formatBytes(process.ioRead)} / {formatBytes(process.ioWrite)}
          </span>
          <span>{t("亲和性")}</span>
          <span className="mono">
            {process.affinityMask != null ? `0x${process.affinityMask.toString(16).toUpperCase()}` : "—"}
          </span>
        </div>
      </div>

      <div className="spacer" />

      <div className="danger-row">
        <button className="ghost-btn" disabled title="M2 接入还原栈">
          {t("恢复系统默认")}
        </button>
        <button className="danger-btn" disabled title={t("M2 接入，需二次确认", "M2 integration; confirmation required")}>
          {t("结束进程树")}
        </button>
      </div>
      <div className="ins-foot">
        <Icon name="lock" size={11} />
        <span>
          {canEdit
            ? t("写入通过 aequalis-svc 执行（本地模式下直接调用 Win32）。每次改动都会回执。")
            : t("该进程受保护或权限不足，当前无法调整。")}
        </span>
      </div>
    </aside>
  );
}

function CpuGroup({
  label,
  tone,
  cpus,
  mask,
  disabled,
  onToggle,
}: {
  label: string;
  tone: "p" | "e" | "std";
  cpus: CpuInfo[];
  mask: number;
  disabled: boolean;
  onToggle: (cpu: CpuInfo) => void;
}) {
  if (!cpus.length) return null;
  return (
    <div className="cpu-group">
      <div className="cpu-label">
        <i className={`core-dot ${tone}`} />
        {label} · {cpus.length}
        <span className="mono muted">
          {cpus[0].index}–{cpus[cpus.length - 1].index}
        </span>
      </div>
      <div className="cpu-grid">
        {cpus.map((cpu) => {
          const on = hasBit(mask, cpu.index);
          return (
            <button
              key={cpu.id}
              className={`cpu ${tone} ${on ? "on" : ""}`}
              disabled={disabled}
              onClick={() => onToggle(cpu)}
              aria-pressed={on}
              title={`CPU ${cpu.index}${cpu.smt ? " · SMT" : ""}`}
            >
              {cpu.index}
            </button>
          );
        })}
      </div>
    </div>
  );
}

function Overview({
  snapshot,
  onOpen,
}: {
  snapshot: Snapshot | null;
  onOpen: (process: ProcInfo) => void;
}) {
  const top = (snapshot?.processes ?? [])
    .filter((process) => process.pid !== 0)
    .slice(0, 5);
  const managed = (snapshot?.processes ?? []).filter((process) => process.access).length;
  const memoryPercent = snapshot?.totalMemory
    ? (1 - snapshot.availableMemory / snapshot.totalMemory) * 100
    : 0;

  return (
    <section className="page overview">
      <div className="eyebrow">— {t("工作台 / 总览")}</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>{t("总览")}</h1>
          </div>
          <p className="page-sub">
            {t("系统现在怎么样，谁在吃 CPU，服务是否在跑。")}
          </p>
        </div>
      </div>

      <div className="stat-grid">
        <div className="stat">
          <span className="stat-label">{t("系统 CPU")}</span>
          <span className="stat-value">{snapshot ? formatPercent(snapshot.systemCpu) : "—"}<small>%</small></span>
        </div>
        <div className="stat">
          <span className="stat-label">{t("内存")}</span>
          <span className="stat-value">
            {snapshot ? memoryPercent.toFixed(0) : "—"}
            <small>%</small>
          </span>
        </div>
        <div className="stat">
          <span className="stat-label">{t("进程")}</span>
          <span className="stat-value">{snapshot?.processCount ?? "—"}</span>
        </div>
        <div className="stat">
          <span className="stat-label">{t("可管理")}</span>
          <span className="stat-value">{managed}</span>
        </div>
      </div>

      <div className="panel">
        <div className="panel-head">
          {t("谁在吃 CPU")}<span className="hint">{t("近 1 秒 · 前 5")}</span>
        </div>
        <div className="top-list">
          {top.map((process) => (
            <button key={processKey(process)} className="top-row" onClick={() => onOpen(process)}>
              <span className={`picon ${iconTone(process)}`}>{initials(process.name)}</span>
              <span className="top-name">{process.name}</span>
              <span className="top-bar">
                <i style={{ width: `${Math.max(1, Math.min(100, process.cpuPercent))}%` }} />
              </span>
              <span className="num">{formatPercent(process.cpuPercent)}%</span>
            </button>
          ))}
        </div>
      </div>

      <div className="panel muted-panel">
        <div className="panel-head">{t("当前范围")}</div>
        <p className="panel-text">
          {t("进程表、规则、ProBalance、电源计划、内存整理与悬浮窗已打通；历史曲线与诊断包按里程碑接入。")}
        </p>
      </div>
    </section>
  );
}

function Placeholder({ page }: { page: PageId }) {
  const meta: Record<PageId, { title: string; milestone: string; text: string }> = {
    overview: { title: "总览", milestone: "M0", text: "" },
    processes: { title: "进程", milestone: "M0", text: "" },
    rules: {
      title: "规则",
      milestone: "M3",
      text: "按路径、发布者或哈希匹配，一个应用一条规则；支持模拟、冲突检测与导入导出。",
    },
    automation: {
      title: "自动化",
      milestone: "M4",
      text: "ProBalance、电源与性能模式、空闲省电。每条自动决策都会带原因、数值与撤销入口。",
    },
    performance: {
      title: "性能",
      milestone: "M5",
      text: "5 分钟到 7 天的 CPU、内存、响应性曲线，以及自动化事件标记。",
    },
    events: {
      title: "事件",
      milestone: "M2",
      text: "操作账本：前值 → 后值、来源、结果与撤销。所有写操作先记账，再执行。",
    },
    settings: {
      title: "设置",
      milestone: "M5",
      text: "服务安装、采样频率、快捷键、外观与诊断包。",
    },
  };
  const item = meta[page];
  return (
    <section className="page placeholder-page">
      <div className="placeholder-card">
        <span className="count-badge">{item.milestone}</span>
        <h1>{t(item.title)}</h1>
        <p>{t(item.text)}</p>
        <p className="muted">
          {t("按里程碑接入；当前版本先打通「进程 → 调度 → 回执」这条垂直切片。")}
        </p>
      </div>
    </section>
  );
}

function EventsPage({
  events,
  connected,
  onUndo,
}: {
  events: LedgerEvent[];
  connected: boolean;
  onUndo: (id?: string) => void;
}) {
  const rows = [...events].reverse();
  return (
    <section className="page events-page">
      <div className="eyebrow">— {t("工作台 / 事件")}</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>{t("事件")}</h1>
            <span className="count-badge">{events.length} EVENTS</span>
          </div>
          <p className="page-sub">
            {t("操作账本：谁在什么时候把什么从什么改成了什么，以及能不能撤回。")}
          </p>
        </div>
      </div>

      {!connected ? (
        <div className="banner">
          <Icon name="alert" size={13} />
          <span>{t("本地/预览模式没有服务账本；启动 aequalis-svc 后这里会记录每次写入。")}</span>
        </div>
      ) : null}

      <div className="event-list">
        <div className="event-head">
          <span>{t("时间")}</span>
          <span>{t("类型")}</span>
          <span>{t("进程")}</span>
          <span>{t("变化")}</span>
          <span>{t("结果")}</span>
          <span />
        </div>
        {rows.length === 0 ? (
          <div className="empty">
            <div className="empty-title">{t("还没有事件")}</div>
            <div className="empty-sub">
              {t("在进程页改一次优先级，这里就会出现一条带前值的记录。")}
            </div>
          </div>
        ) : (
          rows.map((event) => (
            <div className={`event-row ${event.status}`} key={event.id}>
              <span className="event-time">{shortTime(event.tsMs)}</span>
              <span className={`event-kind ${event.kind}`}>
                {event.kind === "undo" ? t("撤销") : t("调整")}
              </span>
              <span className="event-image" title={event.image}>
                {event.image || `PID ${event.pid}`}
                {event.source.startsWith("rule:") ? (
                  <i className="src-badge">{t("规则")}</i>
                ) : null}
              </span>
              <span className="event-change">
                {actionLabel(event.action)}{" "}
                {formatEventValue(event.action, event.before)} →{" "}
                {formatEventValue(event.action, event.after)}
              </span>
              <span className={`event-status ${event.status}`}>{t(statusLabel(event.status))}</span>
              {event.kind === "adjust" && event.status === "applied" ? (
                <button className="undo" onClick={() => onUndo(event.id)}>
                  {t("撤销")}
                </button>
              ) : (
                <span />
              )}
            </div>
          ))
        )}
      </div>

      <div className="panel muted-panel" style={{ marginTop: 14 }}>
        <div className="panel-head">{t("账本规则")}</div>
        <p className="panel-text">
          {t("每次写入先记账再执行；撤销会校验当前值是否仍等于账本里的「后值」，不一致就拒绝并提示冲突，而不是盲目写回。记录保存在")}
          <span className="mono"> %LOCALAPPDATA%\Aequalis\aequalis.db</span>
          {t("（SQLite），服务重启后会重新载入。", " (SQLite); reloaded when the service restarts.")}
        </p>
      </div>
    </section>
  );
}

function shortTime(ts: number): string {
  return new Date(ts).toLocaleTimeString("zh-CN", {
    hour12: false,
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function statusLabel(status: LedgerStatus): string {
  switch (status) {
    case "applied":
      return t("已生效");
    case "undone":
      return t("已撤销");
    case "conflict":
      return t("冲突");
    default:
      return t("失败");
  }
}

function actionLabel(action: string): string {
  switch (action) {
    case "priority":
      return t("优先级");
    case "affinity":
      return t("亲和性");
    case "efficiency":
      return "Efficiency Mode";
    case "io_priority":
      return t("I/O 优先级");
    case "memory_priority":
      return t("内存优先级");
    case "cpu_sets":
      return "CPU Sets";
    case "suspend":
      return t("挂起");
    case "resume":
      return t("恢复");
    case "gpu_priority":
      return t("GPU 优先级");
    default:
      return action;
  }
}

const IO_LABEL: Record<string, string> = {
  veryLow: "很低",
  low: "低",
  normal: "正常",
  high: "高",
  critical: "关键",
};

const MEMORY_LABEL: Record<string, string> = {
  veryLow: "很低",
  low: "低",
  medium: "中",
  belowNormal: "低于正常",
  normal: "正常",
};

function formatEventValue(action: string, value: string | null): string {
  if (!value) return "—";
  if (action === "priority") return t(PRIORITY_LABEL[value as PriorityKey] ?? value);
  if (action === "efficiency") {
    return value === "on" ? t("开") : value === "off" ? t("关") : value;
  }
  if (action === "io_priority") return t(IO_LABEL[value] ?? value);
  if (action === "memory_priority") return t(MEMORY_LABEL[value] ?? value);
  if (action === "cpu_sets") {
    return value === "default" ? t("默认") : value;
  }
  if (action === "suspend" || action === "resume") {
    return value === "suspended" ? t("已挂起") : t("运行中");
  }
  return value;
}

function StatusBar({
  snapshot,
  status,
  isPreview,
  events,
  onUndo,
}: {
  snapshot: Snapshot | null;
  status: ServiceStatus | null;
  isPreview: boolean;
  events: LedgerEvent[];
  onUndo: (id?: string) => void;
}) {
  const last = events[events.length - 1];
  return (
    <footer className="statusbar">
      <span className="item">
        <i className={`dot ${status?.connected ? "" : "amber"}`} />
        {status?.connected ? t("服务运行中") : isPreview ? t("浏览器预览") : t("本地采样")}
        <b>v{status?.version ?? "0.1.2"}</b>
      </span>
      <span className="sep" />
      <span className="item">
        {t("进程")} <b>{snapshot?.processCount ?? "—"}</b>
      </span>
      <span className="item">
        {t("逻辑核")} <b>{snapshot?.logicalCpus ?? "—"}</b>
      </span>
      <span className="item">
        CPU <b>{snapshot ? formatPercent(snapshot.systemCpu) : "—"}%</b>
      </span>
      <span className="sep" />
      <span className="item">{t("采样")} <b>1 Hz</b></span>
      <div className="right">
        <span className="last">
          {last ? (
            <>
              {t("最近：")}{last.image || `PID ${last.pid}`}{" "}
              {last.kind === "undo" ? t("撤销") : t(actionLabel(last.action))}{" "}
              {formatEventValue(last.action, last.before)} →{" "}
              {formatEventValue(last.action, last.after)}
              {last.kind === "adjust" && last.status === "applied" ? (
                <button className="undo" onClick={() => onUndo(last.id)}>
                  {t("撤销")}
                </button>
              ) : null}
            </>
          ) : (
            <span className="muted">{t("暂无最近操作")}</span>
          )}
        </span>
        <span className="item">
          {t("最后更新")}{" "}
          <b>
            {snapshot
              ? new Date(snapshot.tsMs).toLocaleTimeString("zh-CN", { hour12: false })
              : "—"}
          </b>
        </span>
      </div>
    </footer>
  );
}

function iconTone(process: ProcInfo): string {
  if (process.isCritical) return "critical";
  if (!process.access) return "muted";
  const name = process.name.toLowerCase();
  if (name.includes("code")) return "code";
  if (name.includes("chrome") || name.includes("edge")) return "web";
  if (name.includes("game") || name.includes("tarkov")) return "game";
  if (name.includes("svchost") || name.includes("system")) return "system";
  return "";
}

function initials(name: string): string {
  return name.replace(/\.exe$/i, "").slice(0, 2).toUpperCase();
}

function stateTone(process: ProcInfo): string {
  if (process.isCritical) return "locked";
  if (process.drifted) return "drift";
  if (process.managed) return "managed";
  return process.access ? "managed" : "denied";
}

function affinityLabel(mask: number): string {
  const bits = countBits(mask);
  if (bits >= 32) return t("全部");
  const indices: number[] = [];
  for (let bit = 0; bit < 32; bit += 1) {
    if (hasBit(mask, bit)) indices.push(bit);
  }
  if (indices.length === 0) return "—";
  const contiguous = indices.every((value, index) => index === 0 || value === indices[index - 1] + 1);
  if (contiguous) return `${indices[0]}–${indices[indices.length - 1]}`;
  if (indices.length <= 6) return indices.join("·");
  return `${indices.length} ${t("核", "cores")}`;
}

/** Affinity masks are numbers up to 2^53 in JS; bitwise ops only cover 32 bits. */
function hasBit(mask: number, index: number): boolean {
  if (index > 52) return false;
  return Math.floor(mask / 2 ** index) % 2 === 1;
}

function toggleBit(mask: number, index: number): number {
  const value = 2 ** index;
  return hasBit(mask, index) ? mask - value : mask + value;
}

function countBits(mask: number): number {
  let value = Math.max(0, Math.floor(mask));
  let count = 0;
  while (value > 0) {
    if (value % 2 === 1) count += 1;
    value = Math.floor(value / 2);
  }
  return count;
}

function filetimeToDate(filetime: string): string {
  try {
    const value = BigInt(filetime);
    const epochMs = Number(value / 10000n) - 11644473600000;
    return new Date(epochMs).toLocaleString("zh-CN", { hour12: false });
  } catch {
    return "—";
  }
}
