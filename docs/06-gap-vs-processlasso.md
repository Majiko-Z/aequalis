# 衡境 vs Process Lasso：能力差距清单

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-11-28 |
| 对照对象 | 本机 Process Lasso 19.x（配置键 + 二进制 API 面 + 实际界面） |
| 当前实现 | M0–M5：进程表、优先级/亲和性、规则条件/冲突/导入导出/默认动作、账本/撤销、ProBalance v2、内存整理、CPU 上限、实例上限、电源计划/叠加、Gaming Mode、托盘/自启动、悬浮窗 |
| 依据 | [竞品解剖](05-competitive-teardown.md) · [M3 QA](QA-M3.md) · [M4 QA](QA-M4.md) · [M5 QA](QA-M5.md) · [路线图](04-roadmap.md) |

> **更新（2026-11-28）**：本文写于 M4 结束后。规则条件/冲突/导入导出/默认动作、ProBalance 排除与上限、CPU Limiter、实例上限、电源叠加、Gaming Mode 已在 M5 落地；**Watchdog 仍未实现**。以 [M5 QA](QA-M5.md) 为准。

> 状态图例：✅ 已有；🟡 部分/基础版；❌ 未支持；⏸ 有意不做。

---

## 1. 调度动作

| 能力 | 状态 | 差距 |
| --- | --- | --- |
| CPU 优先级类（Idle…High） | ✅ | 实时档禁用；无 Realtime 开关 |
| CPU 硬亲和性（掩码） | ✅ | 仅处理器组 0、进程级；>64 逻辑核的 Processor Group 未完整覆盖 |
| 每线程亲和性 / 线程优先级 / 优先级提升开关 | ❌ | 只改进程级 priority class |
| CPU Sets（软亲和、推荐核） | ❌ | 当前是硬掩码；ADR-0003 计划后续改 CPU Sets |
| I/O 优先级 | ❌ | Process Lasso 可设 Very Low…High |
| 内存优先级 | ❌ | 未调用 `SetProcessInformation(MemoryPriority)` |
| GPU 优先级 / 适配器偏好 | ❌ | 只展示整体 GPU 占位，无每进程 GPU 调度 |
| Efficiency Mode / EcoQoS / PowerThrottling | ❌ | PL 的 `EfficiencyMode` 表；我们未接 `SetProcessInformation` |
| 挂起 / 恢复进程 | ❌ | PL 用 `NtSuspendProcess`（实例均衡/限流） |
| 保持唤醒（Keep Awake） | ❌ | 未调用 `SetThreadExecutionState` |
| 系统定时器精度（1 ms） | ❌ | 未调用 `NtSetTimerResolution` |

## 2. 规则与自动化

| 能力 | 状态 | 差距 |
| --- | --- | --- |
| 按进程名 / 完整路径匹配（`*` `?`） | ✅ | 大小写不敏感 |
| 发布者 / 签名主体 / 命令行 / 父进程 / 用户 / 会话 / 正则 | ❌ | 规则只有 name/path 两种匹配 |
| 进程启动时应用 | ✅ | 启动扫描 + 新 PID 检测 |
| 规则条件（仅前台、电源、时间窗、负载） | ❌ | 没有 `guards`；`foreground_only` 等未实现 |
| 规则排序 / 冲突检测 / 完整模拟 | 🟡 | 按创建顺序执行，同字段后者覆盖；预览只显示命中数量与名单 |
| 默认优先级 / 默认亲和性（所有新进程） | ❌ | 只能用规则近似；PL 的 `DefaultPriorities`/`DefaultAffinities` 无对应 |
| 命名亲和性预设 / 按 CCD 预设 | ❌ | 只有 P 核 / E 核 / 全核 |
| 规则导入 / 导出 / schema 迁移 | ❌ | 数据在 SQLite，无 JSON 导入导出 |
| 手动调整跨重启保留 | 🟡 | 账本期望值只在进程存活期；重启后要重新应用，持久化靠规则 |
| Watchdog / 自动重启 / KeepRunning | ❌ | 无阈值触发、无重启动作 |
| 实例数限制 / 禁止运行 / 启动拦截 | ❌ | PL 的 `InstanceLimitedProcesses`、`DisallowedProcesses` 无对应 |
| CPU Limiter（Job 硬限流 / 一次性限流） | ❌ | 无 Job 对象限流 |
| 前台提升（Foreground Boost） | ⏸ | 有意不做：会与 ProBalance 对冲；可作为 opt-in 再加 |
| Gaming Mode 自动检测与切换 | ❌ | 无游戏进程检测 + 性能 overlay 切换 |

## 3. ProBalance / 内存 / 电源

| 能力 | 状态 | 差距 |
| --- | --- | --- |
| ProBalance（CPU 配额 + 迟滞） | 🟡 | 固定 70% 总 CPU、单进程 >2% 持续 3 拍、降 Normal/AboveNormal → BelowNormal；回落到 <60% 恢复 |
| ProBalance 排除名单 / 服务排除 / 前台子进程 | ❌ | 只跳过系统关键、无权限、当前前台；没有用户排除列表，也不排除前台子进程与服务 |
| ProBalance 降 I/O / 降亲和性 / 改 Idle | ❌ | 只降 CPU 优先级 |
| ProBalance 最大压制数 / 最长保持 / 空闲暂停 | ❌ | 无 8 个上限、无 60 s 上限、无空闲暂停 |
| SmartTrim（工作集） | 🟡 | 手动 + 可配置自动间隔，`EmptyWorkingSet` 按阈值；默认 30 分钟 / 200 MB |
| SmartTrim 排除名单 / 仅空闲 / 清 standby / file cache | ❌ | 不做 standby/file cache 清理（有意，收益有争议）；也没有排除列表 |
| 电源计划切换（平衡/高性能/节能） | ✅ | 切的是当前用户电源方案 |
| 电源 overlay 方案（最大性能叠加） | ❌ | PL 用 `PowerSetActiveOverlayScheme`，不改用户原方案；我们直接改 active scheme |
| PowerSaver / IdleSaver / LoadBasedPowerSwitcher | ❌ | 无空闲/负载/电池触发的自动切换 |
| 按进程默认电源计划 | ❌ | 无 `DefaultPowerSchemes` 对应 |
| 电池 / 交流供电条件 | ❌ | 无电源来源守卫 |

## 4. 进程表、观测与体验

| 能力 | 状态 | 差距 |
| --- | --- | --- |
| 进程表 / 搜索 / 筛选 / 排序 / 检查器 | ✅ | 名称、PID、CPU、内存、优先级、亲和性、状态 |
| 规则页 / 影响面预览 / 「钉住为规则」 | ✅ | 第一刀；不可编辑规则，只能删除重建 |
| 账本 / 撤销 / 冲突检测 / 漂移标记 | ✅ | 这是相对 PL 的优势；PL 日志不可撤销 |
| 进程图标 / 发布者 / 命令行 / 版本 / 包信息 | ❌ | 只有首字母图标和路径 |
| 每进程 I/O / GPU 占用 | 🟡 | I/O 读写有；GPU 只有整体占位 |
| 24 h 历史曲线 / CPU 温度 / 响应性指标 | ❌ | 只有 1 Hz 快照与检查器 60 s 迷你曲线 |
| 日志导出 CSV / 诊断包 / 按特性粒度审计 | ❌ | SQLite 事件表，无导出/诊断包 |
| 系统整体 CPU/内存 / 悬浮窗 FPS | ✅ | FPS 为第一方 ETW，但需服务以 SYSTEM/管理员运行 |
| 托盘 / 自启动（--tray）/ 关闭到托盘 | ✅ | 托盘菜单含性能模式、悬浮窗、退出 |
| 多语言 | ❌ | 当前中文优先，未做 i18n 资源 |
| 高 DPI / 可访问性 | 🟡 | 缩放可用；键盘/读屏未系统验证 |
| 多用户 / 每会话代理 | 🟡 | SYSTEM 服务可管理所有用户，但只有一个 UI 进程，无 PL 的 `bitsumsessionagent` |
| 安装器 / 代码签名 / 自动更新 / SBOM | ❌ | Tauri NSIS 配置在，但未构建签名；无更新检查 |
| 设置导入导出 / 备份恢复 | ❌ | 只有 SQLite 文件，无用户级导出 |

## 5. 有意不做的部分

不是所有差距都要补：

- **清 standby list / file cache**：收益有争议，容易让用户误以为"释放内存"；只做工作集裁剪。
- **默认开启 Foreground Boost**：与 ProBalance 互相打架；如果做，必须默认关闭并解释。
- **任意命令的 Watchdog**：安全边界太大；动作收敛为通知/降级/重启。
- **默认遥测/云更新**：保持本地优先，更新检查默认关闭。

---

## 6. 建议补齐顺序

| 优先级 | 内容 | 理由 |
| --- | --- | --- |
| P0 | 规则条件（前台/电源）、发布者/命令行匹配、冲突检测、导入导出、默认优先级 | 规则是产品核心；当前只是第一刀 |
| P0 | ProBalance 排除名单、服务/前台子进程排除、最大压制数/最长保持 | 避免误伤；这是日常稳定性的关键 |
| P1 | CPU Limiter、实例限制、Watchdog/KeepRunning | PL 的高频"管控"能力 |
| P1 | 电源 overlay 方案、Gaming Mode、Idle/Load 自动切换 | 性能模式不破坏用户原方案 |
| P1 | CPU Sets / Efficiency Mode / I/O 优先级 | 更细的调度维度；先做 CPU Sets 与 EcoQoS |
| P2 | 24 h 历史、响应性曲线、CSV/诊断包 | 观测与可解释性 |
| P2 | 安装器、签名、自动更新、i18n | 发布工程化（M6） |

> 一句话：**基础调度、规则第一刀、账本/撤销、ProBalance v1、托盘/悬浮窗已经能打；差距集中在自动化深度（条件/冲突/导入导出）、额外调度维度（I/O、内存、GPU、CPU Sets、Efficiency）、进程管控（限流/实例/看门狗）、历史观测与发布工程化。**
