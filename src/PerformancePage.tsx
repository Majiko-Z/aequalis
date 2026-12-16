import { useEffect, useState } from "react";
import { api } from "./bridge";
import { t } from "./i18n";
import "./performance.css";
import type { PowerStatus, PriorityKey, ServiceConfig, Snapshot, Topology } from "./types";

const DEFAULT_PRIORITIES: { value: "" | PriorityKey; label: string }[] = [
  { value: "", label: "不设置" },
  { value: "idle", label: "空闲" },
  { value: "belowNormal", label: "低于正常" },
  { value: "normal", label: "正常" },
  { value: "aboveNormal", label: "高于正常" },
  { value: "high", label: "高" },
];

function formatGB(bytes: number): string {
  if (!bytes) return "—";
  return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
}

function maskFor(topology: Topology | null, kind: "all" | "p" | "e"): number {
  const cpus = topology?.cpus ?? [];
  const pick =
    kind === "all" ? cpus : cpus.filter((cpu) => cpu.kind === kind);
  return pick.reduce((mask, cpu) => mask + 2 ** cpu.index, 0);
}

function affinityValue(topology: Topology | null, hex: string | null): string {
  if (!hex) return "";
  const mask = Number.parseInt(hex, 16);
  if (mask === maskFor(topology, "all")) return "all";
  if (mask === maskFor(topology, "p")) return "p";
  if (mask === maskFor(topology, "e")) return "e";
  return "custom";
}

export default function PerformancePage({
  snapshot,
  config,
  power,
  topology,
  onPower,
  onConfig,
  onTrim,
  notify,
}: {
  snapshot: Snapshot | null;
  config: ServiceConfig | null;
  power: PowerStatus | null;
  topology: Topology | null;
  onPower: (guid: string) => void;
  onConfig: (patch: Partial<ServiceConfig>) => void;
  onTrim: (minMb: number) => void;
  notify: (kind: "success" | "error", title: string, detail?: string) => void;
}) {
  const total = snapshot?.totalMemory ?? 0;
  const used = total - (snapshot?.availableMemory ?? 0);
  const memoryPercent = total ? (used / total) * 100 : 0;
  const cpu = snapshot?.systemCpu ?? 0;
  const [overlayActive, setOverlayActive] = useState(false);

  useEffect(() => {
    void api
      .powerOverlay()
      .then((value) => setOverlayActive(value.active))
      .catch(() => undefined);
  }, []);

  const toggleOverlay = async (enabled: boolean) => {
    try {
      const value = await api.powerSetOverlay(enabled);
      setOverlayActive(value.active);
      notify(
        "success",
        value.active ? t("性能叠加已开启") : t("性能叠加已关闭"),
        t("不改写当前电源计划")
      );
    } catch (cause) {
      notify("error", t("切换性能叠加失败"), String(cause));
    }
  };

  return (
    <section className="page perf-page">
      <div className="eyebrow">— {t("工作台 / 性能")}</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>{t("性能")}</h1>
          </div>
          <p className="page-sub">
            {t("整体占用、电源计划、ProBalance 与内存整理。")}
          </p>
        </div>
      </div>

      <div className="gauge-grid">
        <div className="gauge-card">
          <div className="gauge-label">{t("系统 CPU")}</div>
          <div className="gauge-value">
            {cpu.toFixed(1)}
            <small>%</small>
          </div>
          <div className="gauge-track">
            <i style={{ width: `${Math.max(1, Math.min(100, cpu))}%` }} />
          </div>
          <div className="gauge-foot">
            {snapshot?.logicalCpus ?? "—"} {t("个逻辑处理器")}
          </div>
        </div>
        <div className="gauge-card mem">
          <div className="gauge-label">{t("内存")}</div>
          <div className="gauge-value">
            {memoryPercent.toFixed(0)}
            <small>%</small>
          </div>
          <div className="gauge-track">
            <i style={{ width: `${Math.max(1, Math.min(100, memoryPercent))}%` }} />
          </div>
          <div className="gauge-foot">
            {formatGB(used)} / {formatGB(total)}
          </div>
        </div>
      </div>

      <div className="perf-grid">
        <div className="panel">
          <div className="panel-head">
            {t("电源计划")}<span className="hint">{power?.active ? t("当前生效") : t("服务不可用")}</span>
          </div>
          <div className="plan-list">
            {(power?.plans ?? []).map((plan) => (
              <button
                key={plan.guid}
                className={`plan ${plan.active ? "on" : ""}`}
                onClick={() => onPower(plan.guid)}
                disabled={plan.active}
              >
                <span>{t(plan.name)}</span>
                {plan.active ? <i className="plan-dot" /> : null}
              </button>
            ))}
            {!power?.plans.length ? (
              <p className="muted">{t("读取电源计划需要后台服务。")}</p>
            ) : null}
          </div>
          <p className="panel-text">
            {t("「性能模式」即切换到高性能计划；也可直接选择平衡/节能。写入系统当前电源方案，不修改计划内容。")}
          </p>
          <label className="perf-field">
            <span>{t("性能叠加")}</span>
            <button
              className={`toggle ${overlayActive ? "on" : ""}`}
              onClick={() => void toggleOverlay(!overlayActive)}
              aria-pressed={overlayActive}
              aria-label={t("切换性能叠加")}
            >
              <i />
            </button>
            <b>{overlayActive ? t("最大性能") : t("跟随系统")}</b>
          </label>
          <div className="perf-note">
            {t("使用 Windows 电源模式叠加（Power Overlay），不改写用户当前电源计划。")}
          </div>
          <label className="perf-field">
            <span>{t("保持唤醒")}</span>
            <button
              className={`toggle ${config?.keepAwake ? "on" : ""}`}
              onClick={() => onConfig({ keepAwake: !config?.keepAwake })}
              aria-pressed={config?.keepAwake ?? false}
              aria-label={t("切换保持唤醒")}
            >
              <i />
            </button>
            <b>{config?.keepAwake ? t("阻止睡眠") : t("跟随系统")}</b>
          </label>
          <div className="perf-note">
            {t("使用 SetThreadExecutionState 阻止系统睡眠；屏幕仍可关闭。")}
          </div>
          <label className="perf-field">
            <span>{t("高精度定时器")}</span>
            <button
              className={`toggle ${config?.timerResolution ? "on" : ""}`}
              onClick={() =>
                onConfig({ timerResolution: !config?.timerResolution })
              }
              aria-pressed={config?.timerResolution ?? false}
              aria-label={t("切换高精度定时器")}
            >
              <i />
            </button>
            <b>{config?.timerResolution ? "0.5 ms" : t("系统默认")}</b>
          </label>
          <div className="perf-note">
            {t("请求 NtSetTimerResolution(5000)；Windows 10/11 的计时器分辨率行为可能按进程生效。")}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head">
            ProBalance
            <button
              className={`toggle ${config?.probalance ? "on" : ""}`}
              onClick={() => onConfig({ probalance: !config?.probalance })}
              aria-pressed={config?.probalance ?? false}
              aria-label={t("切换 ProBalance")}
            >
              <i />
            </button>
          </div>
          <p className="panel-text">
            {t("高负载时把连续 3 秒占用超过 2% 的后台进程降到「低于正常」，负载回落后恢复原优先级；前台进程不动，系统关键进程不动。")}
          </p>
          <label className="perf-field">
            <span>{t("触发阈值")}</span>
            <input
              type="range"
              min={50}
              max={90}
              step={5}
              value={config?.probalanceThreshold ?? 70}
              onChange={(event) =>
                onConfig({ probalanceThreshold: Number(event.target.value) })
              }
            />
            <b>{config?.probalanceThreshold ?? 70}%</b>
          </label>
          <label className="perf-field">
            <span>{t("最多压制")}</span>
            <input
              type="number"
              min={1}
              max={32}
              value={config?.probalanceMax ?? 8}
              onChange={(event) => onConfig({ probalanceMax: Number(event.target.value) })}
            />
            <b>{t("个", "procs")}</b>
          </label>
          <label className="perf-field">
            <span>{t("最长保持")}</span>
            <input
              type="number"
              min={10}
              max={600}
              step={10}
              value={config?.probalanceMaxSecs ?? 60}
              onChange={(event) => onConfig({ probalanceMaxSecs: Number(event.target.value) })}
            />
            <b>{t("秒")}</b>
          </label>
          <label className="perf-field">
            <span>{t("排除名单")}</span>
            <input
              defaultValue={(config?.probalanceExclusions ?? []).join(", ")}
              placeholder="game.exe, chrome.exe"
              onBlur={(event) =>
                onConfig({
                  probalanceExclusions: event.target.value
                    .split(",")
                    .map((item) => item.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <div className="perf-note">
            {t("自动调整写入账本，来源标记为")} <span className="mono">probalance</span>.{" "}
            {t("服务与前台子进程不会被压制。")}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head">
            {t("智能内存整理")}<span className="hint">EmptyWorkingSet</span>
          </div>
          <p className="panel-text">
            {t("对工作集超过阈值的可管理进程回收工作集。前台正在使用的程序不会被强制整理。")}
          </p>
          <div className="trim-row">
            <button
              className="btn primary"
              onClick={() => onTrim(config?.memTrimMinMb ?? 200)}
            >
              {t("立即整理")}
            </button>
            <span className="muted">
              {t("阈值")} {config?.memTrimMinMb ?? 200} MB
            </span>
          </div>
          <label className="perf-field">
            <span>{t("自动整理")}</span>
            <button
              className={`toggle ${config?.memTrimAuto ? "on" : ""}`}
              onClick={() => onConfig({ memTrimAuto: !config?.memTrimAuto })}
              aria-pressed={config?.memTrimAuto ?? false}
              aria-label={t("切换自动内存整理")}
            >
              <i />
            </button>
            <b>{t("每")} {config?.memTrimIntervalMin ?? 30} {t("分钟")}</b>
          </label>
          <label className="perf-field">
            <span>{t("整理阈值")}</span>
            <input
              type="number"
              min={50}
              max={4096}
              step={50}
              value={config?.memTrimMinMb ?? 200}
              onChange={(event) =>
                onConfig({ memTrimMinMb: Number(event.target.value) })
              }
            />
            <b>MB</b>
          </label>
          <div className="perf-note">
            {t("自动整理默认关闭，只对工作集超过阈值的进程执行；结果写入服务日志。")}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head">
            {t("默认动作")}<span className="hint">{t("仅新进程")}</span>
          </div>
          <p className="panel-text">
            {t("没有规则命中时，新出现的进程使用这里的默认值；不会覆盖已有进程，也不影响手动调整。")}
          </p>
          <label className="perf-field">
            <span>{t("默认优先级")}</span>
            <select
              value={config?.defaultPriority ?? ""}
              onChange={(event) =>
                onConfig({
                  defaultPriority:
                    (event.target.value as "" | PriorityKey) || null,
                })
              }
            >
              {DEFAULT_PRIORITIES.map((option) => (
                <option key={option.value} value={option.value}>
                  {t(option.label)}
                </option>
              ))}
            </select>
          </label>
          <label className="perf-field">
            <span>{t("默认亲和性")}</span>
            <select
              value={affinityValue(topology, config?.defaultAffinity ?? null)}
              onChange={(event) => {
                const value = event.target.value;
                const mask =
                  value === "all" || value === "p" || value === "e"
                    ? maskFor(topology, value)
                    : null;
                onConfig({
                  defaultAffinity: mask
                    ? `0x${mask.toString(16).toUpperCase()}`
                    : null,
                });
              }}
            >
              <option value="">{t("不设置")}</option>
              <option value="all">{t("全部逻辑核")}</option>
              <option value="p">{t("仅 P 核")}</option>
              <option value="e">{t("仅 E 核")}</option>
              {affinityValue(topology, config?.defaultAffinity ?? null) === "custom" ? (
                <option value="custom">{t("自定义（保留）")}</option>
              ) : null}
            </select>
          </label>
          <div className="perf-note">
            {t("默认动作来源标记为")} <span className="mono">default</span>{t("可在事件页撤销。")}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head">
            {t("游戏模式")}<span className="hint">{t("前台触发")}</span>
          </div>
          <p className="panel-text">
            {t("前台进程匹配列表时切到「最大性能」叠加；匹配消失后恢复。只改叠加，不切换用户电源计划。")}
          </p>
          <label className="perf-field">
            <span>{t("启用")}</span>
            <button
              className={`toggle ${config?.gamingMode ? "on" : ""}`}
              onClick={() => onConfig({ gamingMode: !config?.gamingMode })}
              aria-pressed={config?.gamingMode ?? false}
              aria-label={t("切换游戏模式")}
            >
              <i />
            </button>
            <b>{config?.gamingMode ? t("开") : t("关")}</b>
          </label>
          <label className="perf-field">
            <span>{t("游戏列表")}</span>
            <input
              defaultValue={(config?.gamingPatterns ?? []).join(", ")}
              placeholder="game.exe, escape*.exe"
              onBlur={(event) =>
                onConfig({
                  gamingPatterns: event.target.value
                    .split(",")
                    .map((item) => item.trim())
                    .filter(Boolean),
                })
              }
            />
          </label>
          <div className="perf-note">
            {t("支持")} <span className="mono">*</span> <span className="mono">?</span> {t("通配；")}
            {t("依赖服务取到前台进程（SYSTEM 服务时由 UI 传入）。")}
          </div>
        </div>

        <div className="panel">
          <div className="panel-head">{t("当前状态")}</div>
          <div className="perf-status">
            <div>
              <span>{t("服务")}</span>
              <b>{snapshot?.sampledBy ?? "—"}</b>
            </div>
            <div>
              <span>{t("采样")}</span>
              <b>1 Hz</b>
            </div>
            <div>
              <span>{t("进程")}</span>
              <b>{snapshot?.processCount ?? "—"}</b>
            </div>
            <div>
              <span>{t("内存占用")}</span>
              <b>{formatGB(used)}</b>
            </div>
          </div>
          <button
            className="btn"
            onClick={() =>
              notify(
                "success",
                t("性能页已就绪"),
                t("电源计划、ProBalance 与内存整理均由后台服务执行"),
              )
            }
          >
            {t("服务说明")}
          </button>
        </div>
      </div>
    </section>
  );
}
