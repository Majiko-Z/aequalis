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
import { ApiError, api, isTauri, processKey } from "./bridge";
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
  Topology,
} from "./types";

type PageId =
  | "overview"
  | "processes"
  | "rules"
  | "automation"
  | "performance"
  | "events"
  | "settings";

type FilterId = "all" | "hot" | "managed" | "denied" | "critical";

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
        <svg {...common}>
          <circle cx="8" cy="8" r="2.1" />
          <path d="M8 1.8v1.6M8 12.6v1.6M1.8 8h1.6M12.6 8h1.6M3.6 3.6l1.2 1.2M11.2 11.2l1.2 1.2M12.4 3.6 11.2 4.8M4.8 11.2l-1.2 1.2" />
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

export default function App() {
  const { snapshot, error } = useSnapshot();
  const [topology, setTopology] = useState<Topology | null>(null);
  const [status, setStatus] = useState<ServiceStatus | null>(null);
  const [page, setPage] = useState<PageId>("processes");
  const [filter, setFilter] = useState<FilterId>("all");
  const [query, setQuery] = useState("");
  const [sortKey, setSortKey] = useState<"cpu" | "memory" | "name">("cpu");
  const [selectedKey, setSelectedKey] = useState<string | null>(null);
  const [toast, setToast] = useState<{ kind: "success" | "error"; title: string; detail?: string } | null>(null);
  const [pending, setPending] = useState(false);
  const [events, setEvents] = useState<LedgerEvent[]>([]);
  const [rules, setRules] = useState<Rule[]>([]);
  const [config, setConfig] = useState<ServiceConfig | null>(null);
  const [power, setPower] = useState<PowerStatus | null>(null);
  const [autostart, setAutostart] = useState(false);
  const [overlay, setOverlay] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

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
    setToast({ kind, title, detail });
  }, []);

  const handleResult = useCallback(
    (result: ActionResult) => {
      notify("success", `已应用 · ${result.message}`, `PID ${result.pid} · 已记入事件账本`);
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
          result.event ? `${result.event.image || `PID ${result.event.pid}`} · 账本已更新` : undefined,
        );
      } catch (cause) {
        const apiError = cause as ApiError;
        notify("error", "撤销失败", `${apiError.code} · ${apiError.message}`);
      } finally {
        refreshLedger();
      }
    },
    [notify, refreshLedger],
  );

  const pinRule = useCallback(async () => {
    if (!selected) return;
    try {
      const result = await api.ruleUpsert({
        id: null,
        name: `${selected.name} 规则`,
        enabled: true,
        matchKind: "name",
        matchPattern: selected.name,
        priority: selected.priority ?? null,
        affinity: selected.affinityMask ?? null,
        foregroundOnly: false,
        powerSource: "any",
        maxInstances: null,
      });
      notify("success", `已钉住「${result.rule.name}」`, result.apply.message);
      refreshRules();
    } catch (cause) {
      const apiError = cause as ApiError;
      notify("error", "创建规则失败", `${apiError.code} · ${apiError.message}`);
    }
  }, [selected, notify, refreshRules]);

  useEffect(() => {
    if (typeof localStorage === "undefined") return;
    if (localStorage.getItem("aequalis.overlay") === "1") {
      void api
        .overlayToggle(true)
        .then(setOverlay)
        .catch(() => undefined);
    }
  }, []);

  const handlePower = useCallback(
    async (guid: string) => {
      try {
        const status = await api.powerSet(guid);
        setPower(status);
        const name = status.plans.find((plan) => plan.active)?.name ?? "电源计划";
        notify("success", `已切换到「${name}」`, "系统电源计划已更新");
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", "切换电源计划失败", `${error.code} · ${error.message}`);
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
        notify("error", "保存设置失败", `${error.code} · ${error.message}`);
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
        notify("error", "设置 CPU 上限失败", `${error.code} · ${error.message}`);
      }
    },
    [selected, notify],
  );

  const handleTrim = useCallback(
    async (minMb: number) => {
      try {
        const result = await api.memTrim(minMb);
        const freed = (result.freedBytes / (1024 * 1024)).toFixed(1);
        notify(
          "success",
          "内存整理完成",
          `整理 ${result.trimmed} 个进程，释放 ${freed} MB${
            result.failed ? ` · ${result.failed} 个失败` : ""
          }`,
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", "内存整理失败", `${error.code} · ${error.message}`);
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
          enabled ? "已开启开机自启动" : "已关闭开机自启动",
          enabled ? "登录后以托盘模式启动" : undefined,
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", "更新自启动失败", `${error.code} · ${error.message}`);
      }
    },
    [notify],
  );

  const handleOverlay = useCallback(
    async (visible: boolean) => {
      try {
        const shown = await api.overlayToggle(visible);
        setOverlay(shown);
        localStorage.setItem("aequalis.overlay", shown ? "1" : "0");
        notify(
          "success",
          shown ? "悬浮窗已显示" : "悬浮窗已隐藏",
          shown ? "鼠标穿透，不挡操作" : undefined,
        );
      } catch (cause) {
        const error = cause as ApiError;
        notify("error", "切换悬浮窗失败", `${error.code} · ${error.message}`);
      }
    },
    [notify],
  );

  const handleInstallService = useCallback(async () => {
    try {
      const message = await api.installService();
      notify("success", "已请求管理员权限", message);
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", "安装系统服务失败", `${error.code} · ${error.message}`);
    }
  }, [notify]);

  useEffect(() => {
    if (!isTauri) return;
    let dispose: (() => void) | undefined;
    void listen<string>("tray-action", async (event) => {
      if (event.payload === "overlay") {
        const shown = await api.overlayToggle();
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
  }, [power, handlePower]);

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
    <div className="app">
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
              serviceStatus={status}
              onAutostart={handleAutostart}
              onOverlay={handleOverlay}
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
  const mode = status?.connected ? "服务已连接" : status?.mode === "preview" ? "预览模式" : "本地采样";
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
            {item.label}
            {item.id === "processes" ? <span className="count">{counts.all}</span> : null}
            {item.id === "rules" ? <span className="count">{ruleCount}</span> : null}
          </button>
        ))}
      </nav>

      <div className="side-label">
        <span>快速视图</span>
      </div>
      <div className="nav">
        <button className="sub-item" onClick={() => onFilter("managed")}>
          <i className="swatch managed" />受管<span className="count">{counts.managed}</span>
        </button>
        <button className="sub-item" onClick={() => onFilter("hot")}>
          <i className="swatch hot" />高占用<span className="count">{counts.hot}</span>
        </button>
        <button className="sub-item" onClick={() => onFilter("critical")}>
          <i className="swatch lock" />系统关键<span className="count">{counts.critical}</span>
        </button>
        <button className="sub-item" onClick={() => onFilter("denied")}>
          <i className="swatch deny" />拒绝访问<span className="count">{counts.denied}</span>
        </button>
      </div>

      <div className="side-label">
        <span>场景预设</span>
        <span className="muted tiny">M4</span>
      </div>
      <div className="nav">
        <button className="sub-item" disabled>
          <i className="swatch rule" />游戏 · 只用 P 核
        </button>
        <button className="sub-item" disabled>
          <i className="swatch rule" />创作 · 编译限核
        </button>
      </div>

      <div className="side-foot">
        <div className="svc-card">
          <div className="svc-top">
            <i className={`dot ${status?.connected ? "" : "amber"}`} />
            {mode}
            <span className="mono svc-version">v{status?.version ?? "0.1.0"}</span>
          </div>
          <div className="svc-meta">
            <span>采样 1 Hz</span>
            <span className="mono">{snapshotSource(status)}</span>
          </div>
          <div className="svc-meta">
            <span>进程 {counts.all}</span>
            <span>托管 {counts.managed} · 规则 {ruleCount}</span>
          </div>
        </div>
        <div className="user">
          <div className="avatar">YH</div>
          <div>
            <div className="user-name">Yao Hui</div>
            <div className="user-sub">本地账户</div>
          </div>
          <button className="icon-btn subtle" aria-label="设置" onClick={() => onNavigate("settings")}>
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
          placeholder="搜索进程、路径或 PID…"
          aria-label="搜索进程"
        />
        <kbd>Ctrl K</kbd>
      </div>
      <div className={`pill ${status?.connected ? "" : "steady"}`}>
        <i className={`dot ${status?.connected ? "" : "amber"}`} />
        {status?.connected ? "服务已连接" : status?.mode === "preview" ? "预览模式" : "本地采样"}
      </div>
      <div className="pill">
        CPU <b>{snapshot ? formatPercent(snapshot.systemCpu) : "—"}%</b>
      </div>
      <div className="pill">
        进程 <b>{snapshot?.processCount ?? "—"}</b>
      </div>
      <button className="icon-btn" aria-label="设置" onClick={onSettings}>
        <Icon name="settings" />
      </button>
    </header>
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
      <div className="eyebrow">— 工作台 / 进程</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>进程</h1>
            <span className="count-badge">{counts.all} PROCESSES</span>
          </div>
          <p className="page-sub">
            按名字、路径或 PID 找到它；改优先级、绑核心。每一次改动都由服务执行并回执。
          </p>
        </div>
        <div className="page-actions">
          <button className="btn" onClick={onExport} disabled={!snapshot}>
            <Icon name="download" size={13} />
            导出快照
          </button>
          <button className="btn primary" onClick={onNewRule}>
            新建规则
          </button>
        </div>
      </div>

      {error ? (
        <div className="banner">
          <Icon name="alert" size={13} />
          <span>读取进程失败：{error}。服务与本地采样都不可用。</span>
        </div>
      ) : null}

      <div className="toolbar">
        {chips.map((chip) => (
          <button
            key={chip.id}
            className={`chip-filter ${filter === chip.id ? "on" : ""}`}
            onClick={() => onFilter(chip.id)}
          >
            {chip.label}
            <span className="n">{chip.count}</span>
          </button>
        ))}
        <div className="toolbar-right">
          <span className="toolbar-note mono">
            {query ? `匹配 ${rows.length}` : `显示 ${Math.min(rows.length, 400)} / ${counts.all}`}
          </span>
        </div>
      </div>

      <div className="table">
        <div className="thead">
          <button className={`th ${sortKey === "name" ? "sorted" : ""}`} onClick={() => onSort("name")}>
            进程
          </button>
          <span className="th r">PID</span>
          <button className={`th r ${sortKey === "cpu" ? "sorted" : ""}`} onClick={() => onSort("cpu")}>
            CPU
          </button>
          <button
            className={`th r ${sortKey === "memory" ? "sorted" : ""}`}
            onClick={() => onSort("memory")}
          >
            内存
          </button>
          <span className="th c">优先级</span>
          <span className="th c">亲和性</span>
          <span className="th r">状态</span>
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
              >
                <span className="cell proc">
                  <span className={`picon ${iconTone(process)}`}>{initials(process.name)}</span>
                  <span className="pname">
                    <b>{process.name}</b>
                    <span>{process.image ?? `PID ${process.pid} · 无法读取路径`}</span>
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
                      {PRIORITY_LABEL[process.priority]}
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
                    ? "系统关键"
                    : process.drifted
                      ? "外部修改"
                      : process.managed
                        ? "受管"
                        : process.access
                          ? "可管理"
                          : "拒绝访问"}
                </span>
              </button>
            );
          })}

          {snapshot && rows.length === 0 ? (
            <div className="empty">
              <div className="empty-title">没有匹配的进程</div>
              <div className="empty-sub">换个关键词，或切回「全部」。</div>
            </div>
          ) : null}
        </div>

        <div className="table-foot">
          <span>采样 1 Hz · 仅显示前 400 行</span>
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
  onClose: () => void;
}) {
  const [mask, setMask] = useState<number>(0);
  const [cpuLimit, setCpuLimit] = useState(50);

  useEffect(() => {
    setMask(process?.affinityMask ?? 0);
  }, [process?.pid, process?.startTime]);

  if (!process) {
    return (
      <aside className="inspector inspector-empty">
        <div className="inspector-empty-inner">
          <span className="empty-icon">
            <Icon name="cpu" size={20} />
          </span>
          <div className="empty-title">选一个进程</div>
          <div className="empty-sub">
            右侧会显示它的实时曲线、调度属性与可执行的操作。
          </div>
        </div>
        <div className="inspector-empty-foot">
          <kbd>↑</kbd> <kbd>↓</kbd> 选择 · <kbd>Esc</kbd> 清除搜索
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
            {process.access ? "句柄可打开" : "拒绝访问"}
            {process.drifted ? (
              <span className="drift-tag"> · 外部修改</span>
            ) : process.managed ? (
              <span className="managed-tag"> · 受管</span>
            ) : null}
          </div>
          <div className="ins-sub mono ellipsis" title={process.image ?? undefined}>
            {process.image ?? "路径不可读"}
          </div>
        </div>
        <button className="icon-btn subtle" onClick={onClose} aria-label="关闭检查器">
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
            内存<b>{formatBytes(process.workingSet)}</b>
          </div>
          <div>
            线程<b>{process.threads}</b>
          </div>
          <div>
            句柄<b>{process.handles}</b>
          </div>
          <div>
            会话<b>{process.session}</b>
          </div>
        </div>
      </div>

      <div className="section">
        <div className="sec-title">
          调度<span className="hint">{pending ? "应用中…" : "即时生效"}</span>
        </div>
        <div className="seg">
          {PRIORITIES.map((priority) => (
            <button
              key={priority.key}
              className={process.priority === priority.key ? "on" : ""}
              disabled={!canEdit || pending}
              onClick={() => onPriority(priority.key)}
            >
              {priority.label}
            </button>
          ))}
          <button className="seg-disabled" disabled title="实时优先级在 M0 被策略禁用">
            实时
          </button>
        </div>

        {cpus.length ? (
          <div className="affinity">
            {hybrid ? (
              <>
                <CpuGroup
                  label="P 核"
                  tone="p"
                  cpus={pCores}
                  mask={mask}
                  disabled={!canEdit}
                  onToggle={toggle}
                />
                <CpuGroup
                  label="E 核"
                  tone="e"
                  cpus={eCores}
                  mask={mask}
                  disabled={!canEdit}
                  onToggle={toggle}
                />
              </>
            ) : (
              <CpuGroup
                label="逻辑处理器"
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
                已选 {countBits(mask)} / {cpus.length}
              </span>
              <button
                className="btn small"
                disabled={!canEdit || pending || mask === 0 || mask === process.affinityMask}
                onClick={() => onAffinity(mask)}
              >
                应用亲和性
              </button>
            </div>

            {hybrid ? (
              <div className="warn">
                <Icon name="alert" size={12} />
                <span>
                  锁定核心会覆盖 Thread Director 的能效调度；想要「偏好」而不是「锁定」，后续版本改用 CPU 集。
                </span>
              </div>
            ) : null}

            <button
              className="btn pin-rule"
              disabled={!canEdit || pending || (!process.priority && !process.affinityMask)}
              onClick={onPinRule}
              title="把当前优先级与亲和性保存为规则，同名进程下次启动时自动应用"
            >
              钉住为规则
            </button>
          </div>
        ) : null}
      </div>

      <div className="section">
        <div className="sec-title">
          CPU 上限<span className="hint">Job 硬上限</span>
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
            应用
          </button>
          <button
            className="btn small"
            disabled={!canEdit}
            onClick={() => onCpuLimit(null)}
          >
            移除
          </button>
        </div>
        <p className="panel-text">
          按整机 CPU 百分比限制；部分反作弊或已在不可嵌套 Job 中的进程会拒绝。
        </p>
      </div>

      <div className="section">
        <div className="sec-title">
          详情<span className="hint mono">PID {process.pid}</span>
        </div>
        <div className="kv">
          <span>父进程</span>
          <span className="mono">{process.parentPid || "—"}</span>
          <span>启动时间</span>
          <span className="mono">{filetimeToDate(process.startTime)}</span>
          <span>CPU 时间</span>
          <span className="mono">{(process.cpuTimeMs / 1000).toFixed(1)} s</span>
          <span>私有内存</span>
          <span className="mono">{formatBytes(process.privateBytes)}</span>
          <span>I/O 读 / 写</span>
          <span className="mono">
            {formatBytes(process.ioRead)} / {formatBytes(process.ioWrite)}
          </span>
          <span>亲和性</span>
          <span className="mono">
            {process.affinityMask != null ? `0x${process.affinityMask.toString(16).toUpperCase()}` : "—"}
          </span>
        </div>
      </div>

      <div className="spacer" />

      <div className="danger-row">
        <button className="ghost-btn" disabled title="M2 接入还原栈">
          恢复系统默认
        </button>
        <button className="danger-btn" disabled title="M2 接入，需二次确认">
          结束进程树
        </button>
      </div>
      <div className="ins-foot">
        <Icon name="lock" size={11} />
        <span>
          {canEdit
            ? "写入通过 aequalis-svc 执行（本地模式下直接调用 Win32）。每次改动都会回执。"
            : "该进程受保护或权限不足，当前无法调整。"}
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
      <div className="eyebrow">— 工作台 / 总览</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>总览</h1>
          </div>
          <p className="page-sub">系统现在怎么样，谁在吃 CPU，服务是否在跑。</p>
        </div>
      </div>

      <div className="stat-grid">
        <div className="stat">
          <span className="stat-label">系统 CPU</span>
          <span className="stat-value">{snapshot ? formatPercent(snapshot.systemCpu) : "—"}<small>%</small></span>
        </div>
        <div className="stat">
          <span className="stat-label">内存</span>
          <span className="stat-value">
            {snapshot ? memoryPercent.toFixed(0) : "—"}
            <small>%</small>
          </span>
        </div>
        <div className="stat">
          <span className="stat-label">进程</span>
          <span className="stat-value">{snapshot?.processCount ?? "—"}</span>
        </div>
        <div className="stat">
          <span className="stat-label">可管理</span>
          <span className="stat-value">{managed}</span>
        </div>
      </div>

      <div className="panel">
        <div className="panel-head">
          谁在吃 CPU<span className="hint">近 1 秒 · 前 5</span>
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
        <div className="panel-head">当前范围</div>
        <p className="panel-text">
          进程表、规则、ProBalance、电源计划、内存整理与悬浮窗已打通；历史曲线与诊断包按里程碑接入。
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
        <h1>{item.title}</h1>
        <p>{item.text}</p>
        <p className="muted">按里程碑接入；当前版本先打通「进程 → 调度 → 回执」这条垂直切片。</p>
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
      <div className="eyebrow">— 工作台 / 事件</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>事件</h1>
            <span className="count-badge">{events.length} EVENTS</span>
          </div>
          <p className="page-sub">
            操作账本：谁在什么时候把什么从什么改成了什么，以及能不能撤回。
          </p>
        </div>
      </div>

      {!connected ? (
        <div className="banner">
          <Icon name="alert" size={13} />
          <span>本地/预览模式没有服务账本；启动 aequalis-svc 后这里会记录每次写入。</span>
        </div>
      ) : null}

      <div className="event-list">
        <div className="event-head">
          <span>时间</span>
          <span>类型</span>
          <span>进程</span>
          <span>变化</span>
          <span>结果</span>
          <span />
        </div>
        {rows.length === 0 ? (
          <div className="empty">
            <div className="empty-title">还没有事件</div>
            <div className="empty-sub">在进程页改一次优先级，这里就会出现一条带前值的记录。</div>
          </div>
        ) : (
          rows.map((event) => (
            <div className={`event-row ${event.status}`} key={event.id}>
              <span className="event-time">{shortTime(event.tsMs)}</span>
              <span className={`event-kind ${event.kind}`}>
                {event.kind === "undo" ? "撤销" : "调整"}
              </span>
              <span className="event-image" title={event.image}>
                {event.image || `PID ${event.pid}`}
                {event.source.startsWith("rule:") ? (
                  <i className="src-badge">规则</i>
                ) : null}
              </span>
              <span className="event-change">
                {event.action === "priority" ? "优先级" : "亲和性"}{" "}
                {formatEventValue(event.action, event.before)} →{" "}
                {formatEventValue(event.action, event.after)}
              </span>
              <span className={`event-status ${event.status}`}>{statusLabel(event.status)}</span>
              {event.kind === "adjust" && event.status === "applied" ? (
                <button className="undo" onClick={() => onUndo(event.id)}>
                  撤销
                </button>
              ) : (
                <span />
              )}
            </div>
          ))
        )}
      </div>

      <div className="panel muted-panel" style={{ marginTop: 14 }}>
        <div className="panel-head">账本规则</div>
        <p className="panel-text">
          每次写入先记账再执行；撤销会校验当前值是否仍等于账本里的「后值」，
          不一致就拒绝并提示冲突，而不是盲目写回。记录保存在
          <span className="mono"> %LOCALAPPDATA%\Aequalis\aequalis.db</span>（SQLite），服务重启后会重新载入。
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
      return "已生效";
    case "undone":
      return "已撤销";
    case "conflict":
      return "冲突";
    default:
      return "失败";
  }
}

function formatEventValue(action: string, value: string | null): string {
  if (!value) return "—";
  if (action === "priority") return PRIORITY_LABEL[value as PriorityKey] ?? value;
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
        {status?.connected ? "服务运行中" : isPreview ? "浏览器预览" : "本地采样"}
        <b>v0.1.0</b>
      </span>
      <span className="sep" />
      <span className="item">
        进程 <b>{snapshot?.processCount ?? "—"}</b>
      </span>
      <span className="item">
        逻辑核 <b>{snapshot?.logicalCpus ?? "—"}</b>
      </span>
      <span className="item">
        CPU <b>{snapshot ? formatPercent(snapshot.systemCpu) : "—"}%</b>
      </span>
      <span className="sep" />
      <span className="item">采样 <b>1 Hz</b></span>
      <div className="right">
        <span className="last">
          {last ? (
            <>
              最近：{last.image || `PID ${last.pid}`}{" "}
              {last.kind === "undo"
                ? "撤销"
                : last.action === "priority"
                  ? "优先级"
                  : "亲和性"}{" "}
              {formatEventValue(last.action, last.before)} →{" "}
              {formatEventValue(last.action, last.after)}
              {last.kind === "adjust" && last.status === "applied" ? (
                <button className="undo" onClick={() => onUndo(last.id)}>
                  撤销
                </button>
              ) : null}
            </>
          ) : (
            <span className="muted">暂无最近操作</span>
          )}
        </span>
        <span className="item">
          最后更新{" "}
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
  if (bits >= 32) return "全部";
  const indices: number[] = [];
  for (let bit = 0; bit < 32; bit += 1) {
    if (hasBit(mask, bit)) indices.push(bit);
  }
  if (indices.length === 0) return "—";
  const contiguous = indices.every((value, index) => index === 0 || value === indices[index - 1] + 1);
  if (contiguous) return `${indices[0]}–${indices[indices.length - 1]}`;
  if (indices.length <= 6) return indices.join("·");
  return `${indices.length} 核`;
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
