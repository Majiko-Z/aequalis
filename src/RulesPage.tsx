import { useEffect, useMemo, useRef, useState } from "react";
import { ApiError, api } from "./bridge";
import { t } from "./i18n";
import "./rules.css";
import type {
  PowerSource,
  PriorityKey,
  Rule,
  RuleDraft,
  RuleMatch,
  Snapshot,
  Topology,
} from "./types";

const PRIORITY_OPTIONS: { value: "" | PriorityKey; label: string }[] = [
  { value: "", label: "不改变优先级" },
  { value: "idle", label: "空闲" },
  { value: "belowNormal", label: "低于正常" },
  { value: "normal", label: "正常" },
  { value: "aboveNormal", label: "高于正常" },
  { value: "high", label: "高" },
];

const PRIORITY_LABEL: Record<PriorityKey, string> = {
  idle: "空闲",
  belowNormal: "低于正常",
  normal: "正常",
  aboveNormal: "高于正常",
  high: "高",
  realtime: "实时",
};

type AffinityPreset = "" | "all" | "p" | "e";

const AFFINITY_OPTIONS: { value: AffinityPreset; label: string }[] = [
  { value: "", label: "不改变亲和性" },
  { value: "all", label: "全部逻辑核" },
  { value: "p", label: "仅 P 核" },
  { value: "e", label: "仅 E 核" },
];

export default function RulesPage({
  rules,
  topology,
  snapshot,
  onChanged,
  notify,
}: {
  rules: Rule[];
  topology: Topology | null;
  snapshot: Snapshot | null;
  onChanged: () => void;
  notify: (kind: "success" | "error", title: string, detail?: string) => void;
}) {
  const [name, setName] = useState("");
  const [kind, setKind] = useState<"name" | "path" | "command" | "publisher">("name");
  const [pattern, setPattern] = useState("");
  const [priority, setPriority] = useState<"" | PriorityKey>("");
  const [affinityPreset, setAffinityPreset] = useState<AffinityPreset>("");
  const [foregroundOnly, setForegroundOnly] = useState(false);
  const [powerSource, setPowerSource] = useState<PowerSource>("any");
  const [maxInstances, setMaxInstances] = useState("");
  const [keepRunning, setKeepRunning] = useState(false);
  const [watchdogCpu, setWatchdogCpu] = useState("");
  const [watchdogSecs, setWatchdogSecs] = useState("10");
  const [watchdogAction, setWatchdogAction] = useState<
    "none" | "lower" | "terminate" | "notify"
  >("none");
  const [cpuLimit, setCpuLimit] = useState("");
  const [efficiencyMode, setEfficiencyMode] = useState<"" | "on" | "off">("");
  const [ioPriority, setIoPriority] = useState("");
  const [memoryPriority, setMemoryPriority] = useState("");
  const [cpuSetsPreset, setCpuSetsPreset] = useState<"" | "all" | "p" | "e">("");
  const [gpuPriority, setGpuPriority] = useState("");
  const [conflicts, setConflicts] = useState<string[]>([]);
  const [matches, setMatches] = useState<RuleMatch[]>([]);
  const [saving, setSaving] = useState(false);
  const [pendingRule, setPendingRule] = useState<string | null>(null);
  const importRef = useRef<HTMLInputElement>(null);

  const presetMask = useMemo(() => {
    const cpus = topology?.cpus ?? [];
    const pick =
      affinityPreset === "all"
        ? cpus
        : affinityPreset === "p"
          ? cpus.filter((cpu) => cpu.kind === "p")
          : affinityPreset === "e"
            ? cpus.filter((cpu) => cpu.kind === "e")
            : [];
    return pick.reduce((mask, cpu) => mask + 2 ** cpu.index, 0);
  }, [affinityPreset, topology]);

  const cpuSetIds = useMemo(() => {
    const cpus = topology?.cpus ?? [];
    const pick =
      cpuSetsPreset === "all"
        ? cpus
        : cpuSetsPreset === "p"
          ? cpus.filter((cpu) => cpu.kind === "p")
          : cpuSetsPreset === "e"
            ? cpus.filter((cpu) => cpu.kind === "e")
            : [];
    return pick.map((cpu) => cpu.id);
  }, [cpuSetsPreset, topology]);

  const draft: RuleDraft = useMemo(
    () => ({
      id: null,
      name: name.trim() || t("未命名规则"),
      enabled: true,
      matchKind: kind,
      matchPattern: pattern.trim(),
      priority: priority || null,
      affinity: affinityPreset ? presetMask : null,
      foregroundOnly,
      powerSource,
      maxInstances: maxInstances ? Number(maxInstances) : null,
      keepRunning,
      watchdogCpu: watchdogCpu ? Number(watchdogCpu) : null,
      watchdogSecs: Number(watchdogSecs) || 10,
      watchdogAction,
      cpuLimit: cpuLimit ? Number(cpuLimit) : null,
      efficiencyMode:
        efficiencyMode === "" ? null : efficiencyMode === "on",
      ioPriority: ioPriority || null,
      memoryPriority: memoryPriority || null,
      cpuSets: cpuSetIds.length ? cpuSetIds : null,
      gpuPriority: gpuPriority || null,
    }),
    [
      name,
      kind,
      pattern,
      priority,
      affinityPreset,
      presetMask,
      foregroundOnly,
      powerSource,
      maxInstances,
      keepRunning,
      watchdogCpu,
      watchdogSecs,
      watchdogAction,
      cpuLimit,
      efficiencyMode,
      ioPriority,
      memoryPriority,
      cpuSetIds,
      gpuPriority,
    ],
  );

  const hasAction =
    priority !== "" ||
    affinityPreset !== "" ||
    keepRunning ||
    (watchdogCpu !== "" && watchdogAction !== "none") ||
    cpuLimit !== "" ||
    maxInstances !== "" ||
    efficiencyMode !== "" ||
    ioPriority !== "" ||
    memoryPriority !== "" ||
    cpuSetsPreset !== "" ||
    gpuPriority !== "";
  const canSave = pattern.trim().length > 0 && hasAction && !saving;

  useEffect(() => {
    if (!pattern.trim() || !hasAction) {
      setMatches([]);
      return;
    }
    let alive = true;
    const timer = window.setTimeout(() => {
      api
        .ruleTest(draft)
        .then((result) => {
          if (alive) setMatches(result.matches);
        })
        .catch(() => {
          if (alive) setMatches([]);
        });
    }, 350);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [draft, hasAction, pattern]);

  const save = async () => {
    if (!canSave) return;
    setSaving(true);
    try {
      const result = await api.ruleUpsert(draft);
      setConflicts(result.conflicts);
      if (result.conflicts.length) {
        notify(
      "error",
      t(
        `规则「${result.rule.name}」已保存，但存在冲突`,
        `Rule "${result.rule.name}" was saved with conflicts`,
      ),
      result.conflicts[0],
    );
      } else {
        notify(
      "success",
      t(`已保存规则「${result.rule.name}」`, `Rule "${result.rule.name}" saved`),
      result.apply.message,
    );
      }
      setName("");
      setPattern("");
      setPriority("");
      setAffinityPreset("");
      setForegroundOnly(false);
      setPowerSource("any");
      setMaxInstances("");
      setKeepRunning(false);
      setWatchdogCpu("");
      setWatchdogSecs("10");
      setWatchdogAction("none");
      setCpuLimit("");
      setEfficiencyMode("");
      setIoPriority("");
      setMemoryPriority("");
      setCpuSetsPreset("");
      setGpuPriority("");
      setMatches([]);
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("保存规则失败"), `${error.code} · ${error.message}`);
    } finally {
      setSaving(false);
    }
  };

  const toggle = async (rule: Rule) => {
    try {
      await api.ruleSetEnabled(rule.id, !rule.enabled);
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("切换规则失败"), `${error.code} · ${error.message}`);
    }
  };

  const apply = async (rule: Rule) => {
    setPendingRule(rule.id);
    try {
      const result = await api.ruleApply(rule.id);
      notify("success", t(`已应用「${rule.name}」`, `Applied "${rule.name}"`), result.message);
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("应用规则失败"), `${error.code} · ${error.message}`);
    } finally {
      setPendingRule(null);
    }
  };

  const remove = async (rule: Rule) => {
    if (!window.confirm(t(`删除规则「${rule.name}」？`, `Delete rule "${rule.name}"?`))) return;
    try {
      await api.ruleDelete(rule.id);
      notify("success", t(`已删除「${rule.name}」`, `Deleted "${rule.name}"`));
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("删除规则失败"), `${error.code} · ${error.message}`);
    }
  };

  const exportRules = async () => {
    try {
      const json = await api.ruleExport();
      const blob = new Blob([json], { type: "application/json" });
      const url = URL.createObjectURL(blob);
      const anchor = document.createElement("a");
      anchor.href = url;
      anchor.download = "aequalis-rules.json";
      anchor.click();
      URL.revokeObjectURL(url);
      notify("success", t("规则已导出"), "aequalis-rules.json");
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("导出规则失败"), `${error.code} · ${error.message}`);
    }
  };

  const importRules = async (file: File | undefined) => {
    if (!file) return;
    try {
      const text = await file.text();
      const result = await api.ruleImport(text);
      if (result.failed) {
        notify(
          "error",
          t(
            `导入完成：${result.imported} 条成功，${result.failed} 条失败`,
            `Import finished: ${result.imported} succeeded, ${result.failed} failed`,
          ),
          result.errors[0],
        );
      } else {
        notify("success", t(`已导入 ${result.imported} 条规则`, `Imported ${result.imported} rules`), file.name);
      }
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", t("导入规则失败"), `${error.code} · ${error.message}`);
    } finally {
      if (importRef.current) importRef.current.value = "";
    }
  };

  return (
    <section className="page rules-page">
      <div className="eyebrow">— {t("工作台 / 规则")}</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>{t("规则")}</h1>
            <span className="count-badge">{rules.length} RULES</span>
          </div>
          <p className="page-sub">
            {t("一个应用一条规则：匹配后自动设置优先级与亲和性；进程启动时应用，写入账本。")}
          </p>
        </div>
        <div className="page-actions">
          <button className="btn" onClick={exportRules}>
            {t("导出规则")}
          </button>
          <button className="btn" onClick={() => importRef.current?.click()}>
            {t("导入规则")}
          </button>
          <input
            ref={importRef}
            type="file"
            accept="application/json,.json"
            hidden
            onChange={(event) => void importRules(event.target.files?.[0])}
          />
        </div>
      </div>

      <div className="rule-form">
        <div className="rule-form-head">
          {t("新建规则")}
          <span className="hint">
            {snapshot
              ? t(`当前 ${snapshot.processCount} 个进程`, `${snapshot.processCount} processes`)
              : t("等待快照")}
          </span>
        </div>
        <div className="rule-form-grid">
          <label className="field">
            <span>{t("名称")}</span>
            <input
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder={t("例如：游戏只用 P 核", "e.g. Game on P-cores")}
            />
          </label>
          <label className="field">
            <span>{t("匹配方式")}</span>
            <select
              value={kind}
              onChange={(event) => setKind(event.target.value as "name" | "path")}
            >
              <option value="name">{t("进程名（支持 * ?）")}</option>
              <option value="path">{t("完整路径")}</option>
              <option value="command">{t("命令行")}</option>
              <option value="publisher">{t("发布者（公司名）")}</option>
            </select>
          </label>
          <label className="field wide">
            <span>{t("匹配模式")}</span>
            <input
              value={pattern}
              onChange={(event) => setPattern(event.target.value)}
              placeholder={
                kind === "name"
                  ? t("game*.exe", "game*.exe")
                  : kind === "path"
                    ? "D:\\Games\\*"
                    : kind === "command"
                      ? "*--gpu*"
                      : "Valve*"
              }
            />
          </label>
          <label className="field">
            <span>{t("优先级")}</span>
            <select
              value={priority}
              onChange={(event) => setPriority(event.target.value as "" | PriorityKey)}
            >
              {PRIORITY_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {t(option.label)}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>{t("亲和性")}</span>
            <select
              value={affinityPreset}
              onChange={(event) => setAffinityPreset(event.target.value as AffinityPreset)}
            >
              {AFFINITY_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {t(option.label)}
                </option>
              ))}
            </select>
          </label>
          <div className="rule-form-actions">
            <button className="btn primary" onClick={save} disabled={!canSave}>
              {saving ? t("保存中…") : t("保存规则")}
            </button>
          </div>
        </div>
        <div className="rule-conditions">
          <label>
            <input
              type="checkbox"
              checked={foregroundOnly}
              onChange={(event) => setForegroundOnly(event.target.checked)}
            />
            {t("仅当前台时应用")}
          </label>
          <label>
            {t("电源条件")}
            <select
              value={powerSource}
              onChange={(event) => setPowerSource(event.target.value as PowerSource)}
            >
              <option value="any">{t("不限")}</option>
              <option value="ac">{t("仅交流电")}</option>
              <option value="battery">{t("仅电池")}</option>
            </select>
          </label>
          <label>
            {t("最多实例")}
            <input
              type="number"
              min={1}
              max={32}
              value={maxInstances}
              placeholder={t("不限")}
              onChange={(event) => setMaxInstances(event.target.value)}
            />
          </label>
          {foregroundOnly || powerSource !== "any" ? (
            <span className="hint">
              {t("条件不满足时跳过；条件失效会恢复原值")}
            </span>
          ) : null}
        </div>
        <div className="rule-conditions">
          <label>
            <input
              type="checkbox"
              checked={keepRunning}
              onChange={(event) => setKeepRunning(event.target.checked)}
            />
            {t("退出后重启（应用在线时）")}
          </label>
          <label>
            Watchdog CPU
            <input
              type="number"
              min={1}
              max={100}
              value={watchdogCpu}
              placeholder={t("不启用")}
              onChange={(event) => setWatchdogCpu(event.target.value)}
            />
            %
          </label>
          <label>
            {t("持续")}
            <input
              type="number"
              min={1}
              max={3600}
              value={watchdogSecs}
              onChange={(event) => setWatchdogSecs(event.target.value)}
            />
            {t("秒")}
          </label>
          <label>
            {t("动作")}
            <select
              value={watchdogAction}
              onChange={(event) =>
                setWatchdogAction(
                  event.target.value as "none" | "lower" | "terminate" | "notify",
                )
              }
            >
              <option value="none">{t("不启用")}</option>
              <option value="lower">{t("降低优先级")}</option>
              <option value="terminate">{t("终止进程")}</option>
              <option value="notify">{t("仅记录")}</option>
            </select>
          </label>
          <label>
            {t("CPU 上限")}
            <input
              type="number"
              min={1}
              max={100}
              value={cpuLimit}
              placeholder={t("不限")}
              onChange={(event) => setCpuLimit(event.target.value)}
            />
            %
          </label>
        </div>
        <div className="rule-conditions">
          <label>
            Efficiency Mode
            <select
              value={efficiencyMode}
              onChange={(event) =>
                setEfficiencyMode(
                  event.target.value as "" | "on" | "off",
                )
              }
            >
              <option value="">{t("不设置")}</option>
              <option value="on">{t("开启")}</option>
              <option value="off">{t("关闭")}</option>
            </select>
          </label>
          <label>
            {t("I/O 优先级")}
            <select
              value={ioPriority}
              onChange={(event) => setIoPriority(event.target.value)}
            >
              <option value="">{t("不设置")}</option>
              <option value="veryLow">{t("很低")}</option>
              <option value="low">{t("低")}</option>
              <option value="normal">{t("正常")}</option>
              <option value="high">{t("高")}</option>
            </select>
          </label>
          <label>
            {t("内存优先级")}
            <select
              value={memoryPriority}
              onChange={(event) => setMemoryPriority(event.target.value)}
            >
              <option value="">{t("不设置")}</option>
              <option value="veryLow">{t("很低")}</option>
              <option value="low">{t("低")}</option>
              <option value="medium">{t("中")}</option>
              <option value="belowNormal">{t("低于正常")}</option>
              <option value="normal">{t("正常")}</option>
            </select>
          </label>
          <label>
            {t("CPU Sets（软亲和）")}
            <select
              value={cpuSetsPreset}
              onChange={(event) =>
                setCpuSetsPreset(
                  event.target.value as "" | "all" | "p" | "e",
                )
              }
            >
              <option value="">{t("不设置")}</option>
              <option value="all">{t("全部逻辑核")}</option>
              <option value="p">{t("仅 P 核")}</option>
              <option value="e">{t("仅 E 核")}</option>
            </select>
          </label>
          <label>
            {t("GPU 优先级")}
            <select
              value={gpuPriority}
              onChange={(event) => setGpuPriority(event.target.value)}
            >
              <option value="">{t("不设置")}</option>
              <option value="idle">{t("空闲")}</option>
              <option value="belowNormal">{t("低于正常")}</option>
              <option value="normal">{t("正常")}</option>
              <option value="aboveNormal">{t("高于正常")}</option>
              <option value="high">{t("高")}</option>
            </select>
          </label>
        </div>
        <div className="rule-preview">
          {!pattern.trim() ? (
            <span className="muted">{t("输入匹配模式后显示影响面。")}</span>
          ) : !hasAction ? (
            <span className="muted">
              {t("至少选择一个动作（优先级、亲和性、实例上限、Watchdog、保活或 CPU 上限）。")}
            </span>
          ) : (
            <>
              <span className="preview-count">
                {t("当前匹配", "Matched")} <b>{matches.length}</b> {t("个进程", "processes")}
              </span>
              {affinityPreset ? (
                <span className="mono muted">
                  {t("亲和性")} 0x{presetMask.toString(16).toUpperCase()}
                </span>
              ) : null}
              <span className="preview-names">
                {matches.slice(0, 5).map((match) => match.image).join(t("、", ", "))}
                {matches.length > 5 ? ` ${t("等", "+")} ${matches.length} ${t("个", "total")}` : ""}
              </span>
            </>
          )}
        </div>
      </div>

      {conflicts.length ? (
        <div className="rule-conflicts">
          <b>{t("规则冲突")}</b>
          <span>
            {conflicts[0]}
            {conflicts.length > 1 ? ` ${t("（另有", "(+")} ${conflicts.length - 1} ${t("条）", "more)")}` : ""}
          </span>
        </div>
      ) : null}

      <div className="rule-list">
        <div className="rule-head">
          <span>{t("规则")}</span>
          <span>{t("匹配")}</span>
          <span>{t("动作")}</span>
          <span>{t("命中")}</span>
          <span>{t("状态")}</span>
          <span />
        </div>
        {rules.length === 0 ? (
          <div className="empty">
            <div className="empty-title">{t("还没有规则")}</div>
            <div className="empty-sub">
              {t("在上方创建，或在进程检查器里点「钉住为规则」。")}
            </div>
          </div>
        ) : (
          rules.map((rule) => (
            <div className={`rule-row ${rule.enabled ? "" : "disabled"}`} key={rule.id}>
              <div className="rule-name">
                <b>{rule.name}</b>
                <span className="mono">{rule.matchPattern}</span>
              </div>
              <span className="rule-match">
                {rule.matchKind === "name"
                  ? t("进程名")
                  : rule.matchKind === "path"
                    ? t("路径")
                    : rule.matchKind === "command"
                      ? t("命令行")
                      : t("发布者")}
                {rule.foregroundOnly ? <i className="cond">{t("前台")}</i> : null}
                {rule.powerSource !== "any" ? (
                  <i className="cond">
                    {rule.powerSource === "ac" ? t("交流电") : t("电池")}
                  </i>
                ) : null}
                {rule.maxInstances ? (
                  <i className="cond">{t("最多", "Max")} {rule.maxInstances} {t("个", "instances")}</i>
                ) : null}
                {rule.keepRunning ? <i className="cond">{t("保活")}</i> : null}
                {rule.watchdogCpu && rule.watchdogAction !== "none" ? (
                  <i className="cond">
                    {t("看门狗", "Watchdog")} {rule.watchdogCpu}%/{rule.watchdogSecs}s
                  </i>
                ) : null}
                {rule.cpuLimit ? <i className="cond">CPU ≤ {rule.cpuLimit}%</i> : null}
                {rule.efficiencyMode !== null ? (
                  <i className="cond">Eco {rule.efficiencyMode ? t("开") : t("关")}</i>
                ) : null}
                {rule.ioPriority ? (
                  <i className="cond">I/O {rule.ioPriority}</i>
                ) : null}
                {rule.memoryPriority ? (
                  <i className="cond">MEM {rule.memoryPriority}</i>
                ) : null}
                {rule.cpuSets ? (
                  <i className="cond">CPU Sets {rule.cpuSets.length}</i>
                ) : null}
                {rule.gpuPriority ? (
                  <i className="cond">GPU {rule.gpuPriority}</i>
                ) : null}
              </span>
              <span className="rule-actions">
                {rule.priority ? (
                  <span className="prio" data-prio={rule.priority}>
                    {t(PRIORITY_LABEL[rule.priority])}
                  </span>
                ) : null}
                {rule.affinity ? <span className="aff mono">{rule.affinity}</span> : null}
              </span>
              <span className="mono muted">{rule.hitCount}</span>
              <button
                className={`toggle ${rule.enabled ? "on" : ""}`}
                onClick={() => toggle(rule)}
                aria-pressed={rule.enabled}
                aria-label={rule.enabled ? t("停用规则") : t("启用规则")}
              >
                <i />
              </button>
              <div className="rule-row-actions">
                <button
                  className="btn small"
                  onClick={() => apply(rule)}
                  disabled={pendingRule === rule.id || !rule.enabled}
                >
                  {pendingRule === rule.id ? t("应用中…") : t("立即应用")}
                </button>
                <button className="rule-delete" onClick={() => remove(rule)}>
                  {t("删除")}
                </button>
              </div>
            </div>
          ))
        )}
      </div>

      <div className="panel muted-panel" style={{ marginTop: 14 }}>
        <div className="panel-head">{t("规则如何生效")}</div>
        <p className="panel-text">
          {t("规则在服务启动时对现有进程执行一次，之后只对")}<b>{t("新出现")}</b>{t("的进程执行；每次调整都写入账本，来源标为")}{" "}
          <span className="mono">rule:&lt;id&gt;</span>{t("。停用规则不会回滚已生效的调整，可在事件页撤销。")}
        </p>
      </div>
    </section>
  );
}
