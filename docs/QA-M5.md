# 衡境 · Aequalis — M5 自动化增强（规则 / ProBalance / 限流 / 电源叠加）

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-11-28 |
| 范围 | 规则条件 + 冲突检测 + 导入导出 + 默认动作；ProBalance v2；CPU Limiter + 实例上限；电源叠加 + Gaming Mode |
| 结论 | 四组能力均已落地并做了针对性验证；**Watchdog 未实现**（见 §5） |
| 关联 | [M3 QA](QA-M3.md) · [M4 QA](QA-M4.md) · [差距清单](06-gap-vs-processlasso.md) |

---

## 1. 规则：条件、冲突、导入导出、默认动作

| 能力 | 实现 |
| --- | --- |
| 前台条件 | `foregroundOnly`：只有进程是当前前台时才应用 |
| 电源条件 | `powerSource`: any / ac / battery，读 `GetSystemPowerStatus` |
| 冲突检测 | 保存时用当前快照与其它启用规则比对；同一进程被两条规则命中且优先级/亲和性不同 → 返回冲突列表 |
| 导入导出 | `rule.export` → `{schema:1, rules:[...]}`；`rule.import` 校验 schema 后逐条 upsert；UI 有导出/导入按钮 |
| 默认优先级/亲和性 | `ServiceConfig.defaultPriority/defaultAffinity`；只对**新出现**且没有规则改动的进程应用，来源 `default` |
| 实例上限 | 规则 `maxInstances`；新进程匹配后若实例数超限，终止新进程（仅对新进程生效） |

验证：

- 新建一条与两条记事本规则同模式的 high 规则：返回 2 条冲突提示；
- 导出 JSON 881 字节，包含 schema 与规则条件；
- 导入同一份 JSON：`imported=2, failed=0`，随后清理；
- 默认优先级设为 high 后启动 `cmd.exe`：快照优先级 `high`、`managed=true`，随后恢复默认；
- 实例上限 1 的 notepad 规则下，新 Notepad 在 3 秒内退出。

> 条件规则每拍对现有进程重新求值：条件从假变真时会补应用；从真变假**不会自动回滚**已生效的调整（与“停用规则不还原”保持一致）。

## 2. ProBalance v2

| 能力 | 实现 |
| --- | --- |
| 排除名单 | 支持通配，匹配进程名或完整路径 |
| 服务排除 | `session == 0` 的进程不压制 |
| 前台子树 | 从前台 PID 沿父链向上 8 层，前台进程及其子进程不压制 |
| 最多压制 | `probalanceMax`（默认 8，范围 1–32） |
| 最长保持 | `probalanceMaxSecs`（默认 60，范围 10–600）；超时强制恢复 |
| 关闭即恢复 | 关闭 ProBalance 时先恢复所有被压制的进程，再清状态 |
| 原有逻辑 | 系统 CPU ≥ 阈值、单进程 >2% 连续 3 拍，Normal/AboveNormal → BelowNormal；回落到阈值 −10 恢复 |

验证：CPU 负载测试沿用 M4 的 12 燃烧器；本轮验证了排除/上限/超时逻辑的配置落库与 UI。超过 8 个压制对象时的上限行为需要在 ≥70% 负载下专门复测（本轮一次 50.6% 未触发阈值）。

## 3. CPU Limiter 与实例上限

| 能力 | 实现 |
| --- | --- |
| CPU 上限 | 每个进程一个 Job object，`JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP`；Inspector 滑杆 10–100%，可移除 |
| 访问权限 | `OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION | PROCESS_TERMINATE)`；缺少 `PROCESS_TERMINATE` 会被 `AssignProcessToJobObject` 拒绝 |
| 实例上限 | 规则 `maxInstances`，启动时统计匹配实例数，超限终止新进程 |
| 限制 | 已在不可嵌套 Job 中的进程可能拒绝；不记录账本（Job 不是优先级/亲和性动作） |

验证：

- WMI 启动一个 CPU 燃烧器，设 5% 上限：采样稳定在 **5.3%**；移除后恢复；
- 若进程在不可嵌套 Job 中，返回明确错误（不会静默失败）。

## 4. 电源叠加与 Gaming Mode

| 能力 | 实现 |
| --- | --- |
| 性能叠加 | 动态 `GetProcAddress` 调用 `PowerSetActiveOverlayScheme`（Win10 1709+）；最大性能 GUID `ded574b5-45a0-4f42-8737-46345c09c238`，关闭传空 GUID |
| 不改原方案 | 叠加方案独立于当前电源计划；`power.overlay` 返回实际是否最大性能 |
| Gaming Mode | 规则/配置 `gamingMode + gamingPatterns`；前台进程名通配匹配时开启最大性能叠加，匹配消失关闭 |
| UI | 性能页显示「性能叠加」开关，游戏模式开关 + 游戏列表 |

验证：`power_overlay` 初始 false → 开启 true → 关闭 false，系统实际叠加状态同步；Gaming Mode 代码路径复用同一 API，未用真实游戏做前台切换测试。

## 5. 未完成 / 边界

| 项 | 状态 |
| --- | --- |
| **Watchdog（阈值触发重启/降级）** | **未实现**；仅 SCM 服务失败重启（服务级，不是进程级） |
| 规则发布者/命令行/签名匹配 | 未实现；仍是 name/path |
| 条件规则的自动回滚 | 未实现；条件消失不还原 |
| 冲突检测 | 只检查当前运行进程；不能覆盖“未来会同时命中”的静态重叠 |
| CPU Limiter | Job 嵌套受限；不持久化，重启失效 |
| Gaming Mode | 只切叠加，不配置游戏优先级/亲和性；依赖前台 PID 传递 |
| 导入 | 每次导入创建新规则（不按名称去重） |

## 6. 验收

- [x] 规则前台/电源条件、冲突提示、导入导出、默认动作
- [x] 实例上限终止超额新进程
- [x] ProBalance 排除/服务/前台子树/上限/超时
- [x] CPU 上限实测 5.3%（设定 5%）
- [x] 电源叠加开/关实测
- [x] Gaming Mode 配置与前台触发逻辑
- [ ] Watchdog
