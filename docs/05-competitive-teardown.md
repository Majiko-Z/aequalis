# 衡境 · Aequalis — 竞品解剖（Process Lasso 19.x）

| 项目 | 内容 |
| --- | --- |
| 文档版本 | v0.1 |
| 日期 | 2026-11-26 |
| 对象 | 本机安装的 Process Lasso（`E:\Application\Process Lasso`，v19.x，Bitsum LLC） |
| 目的 | 用**黑盒行为 + 安装物观察**确定其原理与能力边界，作为衡境的设计输入 |
| 关联 | [PRD](00-product-brief.md) · [技术选型](01-technology-selection.md) · [架构](02-architecture.md) |

> **方法与边界（重要）**
>
> 本文只使用四类公开可得的信息：**安装目录的文件清单与版本信息**、**服务注册信息**、**程序自己写出的配置文件与日志**、**二进制中的可打印字符串（API 名、设置名）**。不反编译业务逻辑、不复制代码、不复制界面/图标/文案、不绕过许可与激活。
>
> 目的不是"抄一个 Process Lasso"，而是回答三个问题：它靠什么机制工作？哪些机制值得借鉴？哪些结构性缺陷是我们必须避开的？所有实现均为独立设计（clean-room），证据只用于确认"这条路走得通"。

---

## 1. 运行实体与部署形态

### 1.1 安装目录（约 40 个文件）

| 文件 | 大小 | 角色（观察结论） |
| --- | --- | --- |
| `ProcessLasso.exe` | 3.2 MB | 主 GUI |
| `ProcessGovernor.exe` | 1.6 MB | 核心引擎：采样、规则、调度干预、日志写入 |
| `srvstub.exe` | 135 KB | **服务宿主**：只负责以服务身份拉起并守护 Governor |
| `bitsumsessionagent.exe` | 185 KB | 会话代理（推断：每用户会话相关） |
| `pl_rsrc_*.dll` × 16 | 各 ~2 MB | 语言资源包（含简体/繁体中文） |
| `Insights.exe` / `LatencyTest.exe` / `IRQControl.exe` | 0.5–1 MB | 相邻工具：洞察面板、DPC/延迟测试、中断亲和性 |
| `ThreadRacer.exe` / `CPUEater.exe` | — | 压测/演示用小工具 |
| `TweakScheduler.exe` / `vistammsc.exe` | — | 调度器/MMCSS 相关调整 |
| `LogViewer.exe` | 875 KB | 日志查看器 |
| `InstallHelper.exe` / `QuickUpgrade.exe` / `plActivate.exe` | — | 安装、升级、激活 |
| `uninstall.exe` | 305 KB | 卸载 |

**结论**：单个 GUI 进程 + 单个核心引擎进程 + 一个极薄的服务宿主，是这类产品的经典三元结构；语言资源外置为 DLL，便于 16 语言分发包。

### 1.2 服务注册（`sc qc ProcessGovernor`）

```text
SERVICE_NAME     : ProcessGovernor
DISPLAY_NAME     : Process Lasso Core (Process Governor)
TYPE             : 10  WIN32_OWN_PROCESS
START_TYPE       : 2   AUTO_START
SERVICE_START_NAME: LocalSystem
BINARY_PATH_NAME : "…\srvstub.exe" "…\processgovernor.exe" "ProcessGovernor"
                   /exitevent:Global\ProcessGovernorExitEvent
```

**结论**：

- 业务逻辑**不在**服务进程里，而在 `srvstub` 拉起的子进程中；服务宿主只做生命周期托管与退出信号（全局事件 `Global\ProcessGovernorExitEvent`）。这样同一份 Governor 既能被服务拉起，也能用 `/manual` 手动运行调试（安装目录里确实有 `start-governor.bat` / `stop-governor.bat`）。
- 以 **LocalSystem** 运行，因此能打开其他用户、提权进程；这是"全机生效"的前提代价——也是最大的攻击面。

### 1.3 数据目录

```text
C:\ProgramData\ProcessLasso\
├─ config\prolasso.ini     (11 KB, UTF-16LE + BOM)
├─ logs\processlasso.log   (UTF-8（BOM）CSV，11 列，追加写)
└─ temp\
```

注册表：`HKLM\SOFTWARE\ProcessLasso`（`Language`、`Install_Dir`、`GUIStart=2`、`CoreStart=4`、`UpdateChecksEnabled`、`ProBalanceDefaultsApplied=20240315` 等）、`HKLM\SOFTWARE\Bitsum\Counters`。

**结论**：配置与日志放在 **ProgramData**（机器级、所有用户共享），GUI 偏好放注册表；没有数据库。配置可被任何本机管理员直接编辑——简单，但没有 schema 校验、并发写保护与迁移机制。

---

## 2. 配置模型：按"动作"分列的扁平列表

`prolasso.ini` 共 186 行、约 20 个 section。关键 section 与真实值（来自本机配置，已脱敏无关路径）：

```ini
[OutOfControlProcessRestraint]      ; ← ProBalance
OocOn=false
TotalProcessorUsageBeforeRestraint=70
PerProcessUsageBeforeRestraint=14
TimeOverQuotaBeforeRestraint=2700
PerProcessUsageForRestore=3
MinimumTimeOfRestraint=2100
MaximumTimeOfRestraint=0
TameOnlyNormal=true
ExcludeForegroundProcesses2=true
ExcludeChildrenOfForeground=true
ExcludeServices=true
LowerToIdleInsteadOfBelowNormal=false
DoNotLowerPriorityClass=false
LowerIOPriorityDuringRestraint=false
RestrainByAffinity=false
DoNotAdjustAffinityIfCustomized=true
DisableProBalanceWhenSysIdle=false
DisableProBalanceIfSysIdleThisManyMS=30000
OocExclusions=

[ProcessDefaults]
NamedAffinities=
DefaultPriorities=escapefromtarkov.exe,high
DefaultAffinitiesEx=escapefromtarkov.exe,0,0;2;4;6;8;10
DefaultIOPriorities=
DefaultMemoryPriorities=
DefaultGPUPriorities=
DefaultGPUAdapterPreferences=d:\…\escapefromtarkov.exe,2,…
DefaultPowerSchemes=escapefromtarkov.exe;高性能
CPUSets=
KeepRunningProcessesEx=
ThreadPriorityBoosts=
MatchWildcardsToPathnames=true
MatchOnCommandLine=false

[ProcessAllowances]
AllowedProcesses=
DisallowedProcesses=
InstanceLimitedProcesses=
InstanceManagedCPUAffinities=
ProcessThrottles=
OneTimeProcessThrottles=
CPULimitRules=
StartupBoostRules=
EfficiencyMode=EscapeFromTarkov.exe,0

[AdvancedRules]
WatchdogRules2=
ProcessorGroupExtended=
DivideCPUPercentThresholdsBySystemCPUCount=false

[GamingMode]
GamingModeEnabled=false
AutomaticGamingModeProcessPaths=escapefromtarkov.exe

[PowerSaver] / [LoadBasedPowerSwitcher] / [ForegroundBoosting] / [SystemTrayIcon] / [Logging] / [MemoryManagement] / [Sampling]
```

### 2.1 观察到的设计

- **规则不是对象，而是"每个动作一张名单"**：优先级一张表、亲和性一张表、I/O 优先级一张表、GPU 偏好一张表、电源计划一张表、能效模式一张表、实例限制一张表、看门狗一张表……同一个应用要写 5 处。
- **匹配键主要是 exe 名**，可选通配符匹配全路径（`MatchWildcardsToPathnames`）或命令行（`MatchOnCommandLine`）。
- **数值用逗号/分号串编码**：`exe,high`、`exe,0,0;2;4;6;8;10`、`exe;高性能`；没有引号转义与 schema。
- **布尔值与枚举遍布注释缺失的键**（`TameOnlyNormal`、`RestrainByAffinity`、`DoNotAdjustAffinityIfCustomized`），语义靠文档与经验。

### 2.2 我们的判断

| 维度 | Process Lasso | 衡境的选择 |
| --- | --- | --- |
| 存储 | INI 扁平列表 | SQLite + 规则对象（`match` + `actions[]` + `guards`） |
| 表达力 | 一个应用 × N 张表，天然无法表达"仅当游戏前台时"或"两个动作的优先级" | 规则有顺序、条件、冲突检测，可预览 |
| 可移植性 | 复制 INI 即可，但格式脆弱 | JSON 导入导出（带 schema 版本），内部存 SQLite |
| 校验 | 无 | schema 校验 + 迁移 + 损坏回滚 |
| 多人/多用户 | 机器级共享 | 规则机器级、偏好用户级；未来支持按用户生效 |

> **这是最值得我们改的结构**：把"按动作分表"换成"以应用为中心的规则对象"，用户心智从"我要去五个地方配同一个游戏"变成"给这个应用写一条规则"。

---

## 3. ProBalance：配额 + 迟滞的状态机

从配置键可以直接还原出它的判定链路（参数为本机默认值）：

```text
每 1s 采样（UpdateSpeedCore=1000）
   │
   ├─ 系统总 CPU > 70% ?  ──否──▶ 不做任何事
   │
   ├─ 单个进程 CPU > 14% 且 持续 > 2700ms ? ──否──▶ 继续观察
   │
   ├─ 排除：前台进程、前台进程的子进程、服务、用户在排除名单中的进程
   │
   ├─ 动作：Normal → BelowNormal（`LowerToIdleInsteadOfBelowNormal` 可改为 Idle；
   │         `TameOnlyNormal=true` 表示只动 Normal 档；可选降 I/O 优先级）
   │
   ├─ 约束：最少保持 2100ms；最多 0（无限）；系统空闲 30s 后暂停
   │
   └─ 恢复：该进程 CPU 回落到 < 3% 时还原原优先级（可播提示音、可换托盘图标）
```

**结论**：

1. 它是**配额驱动的比例控制器**，不是"响应性下降就降级"。响应性（Responsiveness）在 GUI 里是独立指标曲线，主要用于展示。
2. 参数暴露得非常彻底（14%/2700ms/70%/3%/2100ms），这是"专家工具"的典型做法：可调，但用户不知道该怎么调。
3. `TameOnlyNormal`、`ExcludeServices`、`ExcludeForegroundProcesses2` 这些默认值说明它踩过很多坑：**降级前台/服务会直接毁掉体验**。

**我们的设计回应（ProBalance v1）**：

- 保留"配额 + 迟滞"的骨架（这是被验证过的），但把触发条件升级为**双条件**：`系统压力（总 CPU 或响应性 p95）` **且** `单进程配额超限`。响应性是我们自己测的（见架构 §7），不依赖第三方。
- 增加**硬上限**：同时被压制的进程 ≤ 8 个；单次压制 ≤ 60s；只降不升；永不触碰关键进程名单。
- 每次决策写结构化事件：`{规则: ProBalance, 进程, 前值, 后值, 触发: {总CPU: 82%, 该进程: 31%, 持续: 4.2s, 响应性p95: 61ms}, 预计恢复条件: CPU<3%}`，并带 `undo_token`。
- 默认参数**不暴露**在首屏，收进"高级"；预设给三档（保守/均衡/激进）。

---

## 4. 调度能力面：二进制里确认的 API

从 `ProcessGovernor.exe` 的可打印字符串中提取到的 Win32/NT API（去重）：

| 类别 | API（实际出现） | 推断用途 |
| --- | --- | --- |
| 进程/线程枚举 | `NtQuerySystemInformation` | 全量进程/线程/CPU 时间采样（比 Toolhelp 快且全） |
| 优先级 | `SetProcessSchedulingPriorityClass`、`SetThreadPriority`、`SetProcessPriorityBoost`、`SetThreadPriorityBoost` | 优先级类、线程优先级、关闭动态提升 |
| 亲和性 | `SetProcessAffinityMask`、`GetProcessAffinityMask`、`GetProcessGroupAffinity`、`SetThreadGroupAffinity`、`GetActiveProcessorGroupCount` | 处理器组感知的亲和性 |
| CPU Sets | `GetSystemCpuSetInformation`、`SetProcessDefaultCpuSets`、`SetProcessDefaultCpuSetMasks`、`GetProcessDefaultCpuSets` | 软亲和（推荐核） |
| 进程属性 | `SetProcessInformation` | 能效模式（PowerThrottling）、内存优先级等 |
| 挂起/恢复 | `NtSuspendProcess`、`NtResumeProcess`、`SuspendThread` | 挂起进程（实例均衡/限流用） |
| 内存 | `SetProcessWorkingSetSize` | 工作集裁剪（SmartTrim） |
| 计时器 | `NtQueryTimerResolution`、`NtSetTimerResolution` | 1ms 定时器精度（可选开机设置） |
| 电源 | `PowerSetActiveScheme`、`PowerDuplicateScheme`、`PowerWriteACValueIndex`、`PowerReadFriendlyName`、`PowerGetActualOverlayScheme`、`PowerSetActiveOverlayScheme` | 电源计划创建/切换、**overlay 方案**切换 |
| 唤醒 | `SetThreadExecutionState` | 保持唤醒 |
| NUMA/组 | `GetNumaHighestNodeNumber` | 拓扑展示与组扩展 |
| 同步 | `CreateMutexW`/`OpenMutexW`、`CreateEventW`/`SetEvent` | 单实例、退出信号、跨进程协调 |

**结论**：

- 整个能力面**完全在用户态、文档化 API 范围内**（`NtSetTimerResolution`/`NtSuspendProcess` 属 NT 未文档化但长期稳定）。这意味着"不做驱动也能做到 90% 的事"——这条路线成立。
- **`PowerSetActiveOverlayScheme` 已被日志证实**：日志里的"活动电源计划已更改…现为 最大性能叠加"，说明"性能模式"切的是 overlay（叠加方案）而不是用户的电源计划。这是最值得照搬的机制：既生效，又不破坏用户原来的选择。
- 没有发现 I/O 优先级 API 的字符串（`IoPriority` 只作为设置名出现），说明它至少部分通过未文档化路径实现；我们应把 I/O 优先级列为**实验性**，并准备回退。

---

## 5. 其它子系统（从配置键还原）

| 子系统 | 参数/行为 | 评价 |
| --- | --- | --- |
| **SmartTrim** | 内存占用 > 65% 时，每 15 分钟裁剪工作集（最小 196 MB）、可选清 standby list / file cache；排除名单 | 收益有争议；"清 standby" 常被误认为释放内存。我们 1.0 不做自动清理，只提供"查看"与手动裁剪（实验） |
| **ForegroundBoosting** | 给前台进程提优先级（默认 `0x8000` = AboveNormal）、可选 GPU 提升、排除名单 | 与 ProBalance 互为对冲；我们 1.0 不做自动提升，避免"两套自动化打架" |
| **GamingMode** | 检测指定游戏进程 → 切性能 overlay（日志显示"最大性能叠加"），进程退出后恢复 | 方向正确；我们用 overlay + 场景预设，且不创建自有电源计划（除非用户勾选） |
| **IdleSaver / PowerSaver** | 空闲 N 分钟切省电计划，可排除游戏模式 | 我们做，但默认关闭并解释触发条件 |
| **LoadBasedPowerSwitcher** | 按 CPU 负载高低切计划，带最小停留时间与平均窗口 | 容易抖动；我们只在有明确场景时提供 |
| **Keep Awake** | `SetThreadExecutionState` 阻止睡眠 | 做 |
| **CPU Limiter** | `CPULimitRules` + `ProcessThrottles`，可一次性限流 | 用 Job 硬上限可行，但嵌套 Job 与反作弊有风险；我们实验性提供 |
| **Instance Limit / Disallowed** | 限制实例数、禁止运行 | 做，但禁止运行必须显式确认且不静默杀进程 |
| **Watchdog** | `WatchdogRules2`，阈值触发动作 | 做，但动作收敛为"通知/降级/重启"，不做任意命令 |
| **Audit / Logging** | 每个特性开关独立，如 `LogProBalanceBegin/End`、`LogCPUSets`、`LogEfficiencyMode` | 粒度细是优点；我们用统一事件模型 + 分类 |
| **多语言** | 16 个语言 DLL，每个 ~2 MB | 我们用 JSON i18n，先中英 |
| **更新** | `QuickUpgrade.exe` + 注册表 `UpdateChecksEnabled` | 我们做可选更新检查，默认关闭遥测 |

---

## 6. 日志与审计：有留痕，但没有"可撤销"

**格式**：UTF-8（带 BOM）CSV，追加写，11 列，每行一个事件：

```text
UTC(FILETIME) | LocalTime | Machine | User | PID | Basename | ActionId | Action | Info | Path | CommandLine
```

真实样例（本机）：

```csv
"134393895113435996","2026-11-17 19:45:11","YAOHUI-PC","SYSTEM","7260","processgovernor.exe","61","(0x3d) 配置文件已加载","配置来源：C:\ProgramData\ProcessLasso\config\prolasso.ini","E:\Application\Process Lasso","<按选项未包含>"
```

本机 439 条记录中出现的事件类型（`ActionId` / `Action`）：

| ActionId | Action | 说明 |
| --- | --- | --- |
| 21 (0x15) | 进程 CPU 相关性已调整 | 值为 `0;2;4;6;8;10` |
| 22 (0x16) | 进程优先级已调整 | 值为 `高` |
| 25 / 26 | 自动性能模式 开启 / 关闭 | 因"检测到指定的游戏进程正在运行/不再运行" |
| 28 / 30 | 活动电源计划已更改 | 值为"最大性能叠加"（overlay），进程退出后恢复 |
| 60 / 61 / 62 | 进程管理已开始 / 配置文件已加载 / 管理范围 | 服务启动自述 |
| 100 (0x64) | 设置进程 CPU 相关性时出错 | 本机出现 6 次，**只在日志里，UI 无解释** |
| 104 | 专业版功能不再可用 | 许可相关 |
| 110 (0x6e) | 设置效率模式 | 值为"关闭" |

**评价**：

- 优点：**每一次干预都留痕**，连"设置效率模式""电源 overlay 切换"都有记录；`ActionId` 半结构化、可分类统计；`Path`/`CommandLine` 可用于追责。
- 缺点：
  1. `Action`/`Info` 是**本地化自由文本**，跨语言、跨版本不可机器解析；
  2. **没有前值**——只写"优先级已调整：高"，不写"从正常变成高"，因此无法回滚；
  3. **没有事务/撤销令牌**，无法把一次自动化动作与它的还原配对；
  4. 所有事件平铺在一个文件里，无查询、无分页、无保留策略；
  5. `Path` 与 `CommandLine` 默认记录，隐私面较大（可选关闭）。
- 最刺眼的是 **100 号错误**：亲和性设置失败 6 次，日志里有、UI 里没有对应解释。衡境的"三态（生效 / 待应用 / 拒绝）+ 原因"就是冲这个来的。

> 这正是最大的产品机会：**同样的事件，加上"前值 / 后值 / 原因 / 撤销令牌"，就从日志变成可解释、可回滚的操作账本。**

---

## 7. 界面结构（从官方截图与本机配置推断）

- 顶部：CPU / 内存 / 响应性 / GPU 多曲线图（可分别开关，见 `[GUI] ShowGraph*`），并叠加 ProBalance 事件标记。
- 中部：进程表（名称、PID、优先级、亲和性、CPU、内存、规则列）。
- 底部/侧边：Actions Log（动作日志）。
- 独立视图：规则列表（Rules view）、亲和性选择对话框（含"命名亲和性"与按 CCD 预设）、进程匹配对话框（列出已安装游戏）、设置树。
- 托盘：图标随 ProBalance 状态变化，可显示响应性而非 CPU 占用。

**可借鉴**：图表—列表—日志三区同时可见，让"现象—对象—动作"形成一条视线，这个信息架构是对的。
**要避免**：把 20 个设置项平铺成树；把对话框做成表单堆叠；用"lasso"式的术语体系（"Out of control process restraint" 这种命名对普通用户是天书）。

---

## 8. 借鉴 / 差异化 / 不复制

### 8.1 直接借鉴（机制层面，独立实现）

1. **服务宿主 + 业务进程分离**（`srvstub` 模式）：服务只做生命周期，业务可手动运行调试，崩溃可被宿主重启。
2. **ProBalance 的配额 + 迟滞骨架**：阈值、最小保持时间、恢复阈值、排除前台/服务/子进程。
3. **电源 overlay 切换**：不破坏用户当前电源计划。
4. **细粒度事件记录**：每个自动化动作都留痕。
5. **处理器组 / CPU Sets 双轨**：亲和性做硬绑定，CPU Sets 做软偏好。
6. **托盘状态随守护状态变化**：用户一眼知道"它现在有没有在动我的系统"。

### 8.2 必须做得不同

| # | Process Lasso 的结构性问题 | 衡境的设计 |
| --- | --- | --- |
| 1 | 规则按动作分散在 N 张表 | 统一规则对象，一个应用一条规则 |
| 2 | 日志不可撤销、无结构化原因 | 事件账本 + undo token + 前后值 |
| 3 | 参数裸露、无预设 | 场景预设 + 高级面板渐进披露 |
| 4 | 无 dry-run | 规则模拟：显示"当前会命中哪些进程、将改什么" |
| 5 | 无冲突检测 | 两条规则命中同一进程时提示并给优先级顺序 |
| 6 | UI 是 Win32 时代的专家工具 | 聆境级视觉与交互；三栏 + 检查器 + 命令面板 |
| 7 | 无"为什么这次没生效" | 每个进程显示"规则命中 / 拒绝访问 / 被外部修改"三态 |
| 8 | 机器级配置无校验 | 规则 schema + 迁移 + 导入校验 |
| 9 | 混合架构上锁核的后果不说明 | 修改亲和性时明确警告 Thread Director 覆盖，并推荐 CPU Sets |
| 10 | 无统一的"全部还原" | 一键还原 + 停服/卸载自动还原 |

### 8.3 不复制清单（法律与伦理边界）

- 不复制其 UI 布局、图标、配色、文案、帮助文档与语言资源。
- 不复制其代码、PDB 路径、内部命名（如 `OocOn`、`TameOnlyNormal`）。
- 不绕过激活/许可，不修改其安装目录文件，不将其二进制打包进我们的产品。
- 对外宣传只做事实性比较（"支持优先级/亲和性/规则"），不使用其商标，不暗示关联。
- 本文所有结论以"机制可行"为目的；实现代码全部独立编写。

---

## 9. 给设计的三条硬结论

1. **路线成立**：纯用户态 + LocalSystem 服务即可覆盖 90% 的能力，不需要驱动。
2. **真正的护城河是"可解释 + 可逆"**，不是"能不能调"——这正是竞品最薄的地方。
3. **数据模型必须一开始就做对**：规则对象化、事件结构化。这两件事后期返工代价极高。
