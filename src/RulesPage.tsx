import { useEffect, useMemo, useRef, useState } from "react";
import { ApiError, api } from "./bridge";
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
  const [kind, setKind] = useState<"name" | "path">("name");
  const [pattern, setPattern] = useState("");
  const [priority, setPriority] = useState<"" | PriorityKey>("");
  const [affinityPreset, setAffinityPreset] = useState<AffinityPreset>("");
  const [foregroundOnly, setForegroundOnly] = useState(false);
  const [powerSource, setPowerSource] = useState<PowerSource>("any");
  const [maxInstances, setMaxInstances] = useState("");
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

  const draft: RuleDraft = useMemo(
    () => ({
      id: null,
      name: name.trim() || "未命名规则",
      enabled: true,
      matchKind: kind,
      matchPattern: pattern.trim(),
      priority: priority || null,
      affinity: affinityPreset ? presetMask : null,
      foregroundOnly,
      powerSource,
      maxInstances: maxInstances ? Number(maxInstances) : null,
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
    ],
  );

  const hasAction = priority !== "" || affinityPreset !== "";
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
        notify("error", `规则「${result.rule.name}」已保存，但存在冲突`, result.conflicts[0]);
      } else {
        notify("success", `已保存规则「${result.rule.name}」`, result.apply.message);
      }
      setName("");
      setPattern("");
      setPriority("");
      setAffinityPreset("");
      setForegroundOnly(false);
      setPowerSource("any");
      setMaxInstances("");
      setMatches([]);
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", "保存规则失败", `${error.code} · ${error.message}`);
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
      notify("error", "切换规则失败", `${error.code} · ${error.message}`);
    }
  };

  const apply = async (rule: Rule) => {
    setPendingRule(rule.id);
    try {
      const result = await api.ruleApply(rule.id);
      notify("success", `已应用「${rule.name}」`, result.message);
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", "应用规则失败", `${error.code} · ${error.message}`);
    } finally {
      setPendingRule(null);
    }
  };

  const remove = async (rule: Rule) => {
    if (!window.confirm(`删除规则「${rule.name}」？`)) return;
    try {
      await api.ruleDelete(rule.id);
      notify("success", `已删除「${rule.name}」`);
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", "删除规则失败", `${error.code} · ${error.message}`);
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
      notify("success", "规则已导出", "aequalis-rules.json");
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", "导出规则失败", `${error.code} · ${error.message}`);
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
          `导入完成：${result.imported} 条成功，${result.failed} 条失败`,
          result.errors[0],
        );
      } else {
        notify("success", `已导入 ${result.imported} 条规则`, file.name);
      }
      onChanged();
    } catch (cause) {
      const error = cause as ApiError;
      notify("error", "导入规则失败", `${error.code} · ${error.message}`);
    } finally {
      if (importRef.current) importRef.current.value = "";
    }
  };

  return (
    <section className="page rules-page">
      <div className="eyebrow">— 工作台 / 规则</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>规则</h1>
            <span className="count-badge">{rules.length} RULES</span>
          </div>
          <p className="page-sub">
            一个应用一条规则：匹配后自动设置优先级与亲和性；进程启动时应用，写入账本。
          </p>
        </div>
        <div className="page-actions">
          <button className="btn" onClick={exportRules}>
            导出规则
          </button>
          <button className="btn" onClick={() => importRef.current?.click()}>
            导入规则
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
          新建规则
          <span className="hint">{snapshot ? `当前 ${snapshot.processCount} 个进程` : "等待快照"}</span>
        </div>
        <div className="rule-form-grid">
          <label className="field">
            <span>名称</span>
            <input
              value={name}
              onChange={(event) => setName(event.target.value)}
              placeholder="例如：游戏只用 P 核"
            />
          </label>
          <label className="field">
            <span>匹配方式</span>
            <select
              value={kind}
              onChange={(event) => setKind(event.target.value as "name" | "path")}
            >
              <option value="name">进程名（支持 * ?）</option>
              <option value="path">完整路径</option>
            </select>
          </label>
          <label className="field wide">
            <span>匹配模式</span>
            <input
              value={pattern}
              onChange={(event) => setPattern(event.target.value)}
              placeholder={kind === "name" ? "game*.exe" : "D:\\Games\\*"}
            />
          </label>
          <label className="field">
            <span>优先级</span>
            <select
              value={priority}
              onChange={(event) => setPriority(event.target.value as "" | PriorityKey)}
            >
              {PRIORITY_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
          <label className="field">
            <span>亲和性</span>
            <select
              value={affinityPreset}
              onChange={(event) => setAffinityPreset(event.target.value as AffinityPreset)}
            >
              {AFFINITY_OPTIONS.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.label}
                </option>
              ))}
            </select>
          </label>
          <div className="rule-form-actions">
            <button className="btn primary" onClick={save} disabled={!canSave}>
              {saving ? "保存中…" : "保存规则"}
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
            仅当前台时应用
          </label>
          <label>
            电源条件
            <select
              value={powerSource}
              onChange={(event) => setPowerSource(event.target.value as PowerSource)}
            >
              <option value="any">不限</option>
              <option value="ac">仅交流电</option>
              <option value="battery">仅电池</option>
            </select>
          </label>
          <label>
            最多实例
            <input
              type="number"
              min={1}
              max={32}
              value={maxInstances}
              placeholder="不限"
              onChange={(event) => setMaxInstances(event.target.value)}
            />
          </label>
          {foregroundOnly || powerSource !== "any" ? (
            <span className="hint">条件不满足时跳过；不自动回滚已生效的调整</span>
          ) : null}
        </div>
        <div className="rule-preview">
          {!pattern.trim() ? (
            <span className="muted">输入匹配模式后显示影响面。</span>
          ) : !hasAction ? (
            <span className="muted">至少选择一个动作（优先级或亲和性）。</span>
          ) : (
            <>
              <span className="preview-count">
                当前匹配 <b>{matches.length}</b> 个进程
              </span>
              {affinityPreset ? (
                <span className="mono muted">
                  亲和性 0x{presetMask.toString(16).toUpperCase()}
                </span>
              ) : null}
              <span className="preview-names">
                {matches.slice(0, 5).map((match) => match.image).join("、")}
                {matches.length > 5 ? ` 等 ${matches.length} 个` : ""}
              </span>
            </>
          )}
        </div>
      </div>

      {conflicts.length ? (
        <div className="rule-conflicts">
          <b>规则冲突</b>
          <span>
            {conflicts[0]}
            {conflicts.length > 1 ? `（另有 ${conflicts.length - 1} 条）` : ""}
          </span>
        </div>
      ) : null}

      <div className="rule-list">
        <div className="rule-head">
          <span>规则</span>
          <span>匹配</span>
          <span>动作</span>
          <span>命中</span>
          <span>状态</span>
          <span />
        </div>
        {rules.length === 0 ? (
          <div className="empty">
            <div className="empty-title">还没有规则</div>
            <div className="empty-sub">在上方创建，或在进程检查器里点「钉住为规则」。</div>
          </div>
        ) : (
          rules.map((rule) => (
            <div className={`rule-row ${rule.enabled ? "" : "disabled"}`} key={rule.id}>
              <div className="rule-name">
                <b>{rule.name}</b>
                <span className="mono">{rule.matchPattern}</span>
              </div>
              <span className="rule-match">
                {rule.matchKind === "name" ? "进程名" : "路径"}
                {rule.foregroundOnly ? <i className="cond">前台</i> : null}
                {rule.powerSource !== "any" ? (
                  <i className="cond">
                    {rule.powerSource === "ac" ? "交流电" : "电池"}
                  </i>
                ) : null}
                {rule.maxInstances ? (
                  <i className="cond">最多 {rule.maxInstances} 个</i>
                ) : null}
              </span>
              <span className="rule-actions">
                {rule.priority ? (
                  <span className="prio" data-prio={rule.priority}>
                    {PRIORITY_LABEL[rule.priority]}
                  </span>
                ) : null}
                {rule.affinity ? <span className="aff mono">{rule.affinity}</span> : null}
              </span>
              <span className="mono muted">{rule.hitCount}</span>
              <button
                className={`toggle ${rule.enabled ? "on" : ""}`}
                onClick={() => toggle(rule)}
                aria-pressed={rule.enabled}
                aria-label={rule.enabled ? "停用规则" : "启用规则"}
              >
                <i />
              </button>
              <div className="rule-row-actions">
                <button
                  className="btn small"
                  onClick={() => apply(rule)}
                  disabled={pendingRule === rule.id || !rule.enabled}
                >
                  {pendingRule === rule.id ? "应用中…" : "立即应用"}
                </button>
                <button className="rule-delete" onClick={() => remove(rule)}>
                  删除
                </button>
              </div>
            </div>
          ))
        )}
      </div>

      <div className="panel muted-panel" style={{ marginTop: 14 }}>
        <div className="panel-head">规则如何生效</div>
        <p className="panel-text">
          规则在服务启动时对现有进程执行一次，之后只对<b>新出现</b>的进程执行；每次调整都写入账本，
          来源标为 <span className="mono">rule:&lt;id&gt;</span>。停用规则不会回滚已生效的调整，
          可在事件页撤销。
        </p>
      </div>
    </section>
  );
}
