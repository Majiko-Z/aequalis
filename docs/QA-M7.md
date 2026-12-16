# 衡境 · Aequalis — M7 额外调度维度

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-16 |
| 范围 | Efficiency Mode（EcoQoS）、I/O 优先级、内存优先级：读回、手动调整、规则动作、账本/撤销、检查器/规则 UI |
| 结论 | 三项均已落地并实机验证；CPU Sets / 处理器组软亲和仍未做 |
| 关联 | [M6 QA](QA-M6.md) · [差距清单](06-gap-vs-processlasso.md) |

---

## 1. 实现

### 读回

采样器为每个可访问进程读取：

| 字段 | API |
| --- | --- |
| `efficiencyMode` | `GetProcessInformation(ProcessPowerThrottling)`，看 `EXECUTION_SPEED` 位 |
| `ioPriority` | `NtQueryInformationProcess(ProcessIoPriority=33)` |
| `memoryPriority` | `GetProcessInformation(ProcessMemoryPriority)`，1–5 映射 |

`ProcInfo` 增加三个字段，随 1 Hz 快照进入 UI；检查器显示当前值。

### 写入

| 动作 | API | 取值 |
| --- | --- | --- |
| Efficiency Mode | `SetProcessInformation(ProcessPowerThrottling)`，`EXECUTION_SPEED | IGNORE_TIMER_RESOLUTION` | 开/关 |
| I/O 优先级 | `NtSetInformationProcess(ProcessIoPriority)` | veryLow / low / normal / high / critical |
| 内存优先级 | `SetProcessInformation(ProcessMemoryPriority)` | veryLow / low / medium / belowNormal / normal |

写入前均校验 PID 启动时间与系统关键进程黑名单；系统关键/无权限进程拒绝。

### 规则

- 规则新增 `efficiencyMode`（true/false/null）、`ioPriority`、`memoryPriority`；
- 可只用这三类动作建规则，不强制优先级/亲和性；
- 条件规则失效时恢复原值（扩展 `ConditionalApplied`）；
- 冲突检测比较新增动作；
- JSON 导入导出包含新字段；
- 规则 CPU 上限等 M6 行为保持不变。

### 账本 / 撤销

- 动作类型新增 `efficiency` / `io_priority` / `memory_priority`；
- 手动调整写入账本，事件页和状态栏显示对应中文；
- `ledger.undo` 对三者做当前值冲突检查后恢复原值；
- `DesiredState` 跟踪三者，漂移检测覆盖全部五个动作。

## 2. 实机验证

### 手动调整 + 撤销

对 `cmd.exe`（PID 27364）：

| 动作 | 前值 | 后值 |
| --- | --- | --- |
| Efficiency Mode | off | on |
| I/O 优先级 | normal | low |
| 内存优先级 | normal | low |

等待 2 秒后快照回读：`eff=true, io=low, mem=low`。随后撤销内存优先级事件：`已撤销：内存 normal → low`，回读 `mem=normal`，`eff=true`、`io=low` 保持不变。说明：
- 三项读回链路正确；
- 账本/撤销只还原目标动作，不影响其他动作。

另在一条新 `cmd.exe` 上开启 Efficiency + I/O low，再分别撤销两条事件：返回“已撤销：Efficiency Mode 已开启”“已撤销：I/O normal → low”，回读 `eff=false, io=normal`。

### 规则应用

WMI 启动带唯一命令行的 `powershell.exe`，创建仅含三项动作的规则（`efficiencyMode=true, ioPriority=low, memoryPriority=low`）：

- `matched=3, applied=3`；
- 目标快照回读：`efficiencyMode=true, ioPriority=low, memoryPriority=low`；
- 规则随后删除，测试进程结束。

测试期间被匹配的进程已恢复（其余 `chrome/WeChatAppEx/WebView2` 的 Efficiency Mode 是 Windows 自身后台策略，不是本次规则；`OneDrive.Sync.Service`、`bitsumsessionagent` 的 low 值来自系统/既有软件）。

### UI

- 检查器新增「更多调度」区：Efficiency Mode 开关、I/O 下拉、内存下拉；
- 规则表单新增第三行调度字段；
- 截图见 [检查器](../design/app-inspector-m7.png)、[规则页](../design/app-rules.png)。

## 3. 验收

- [x] 三项 API 读回进入快照
- [x] 手动调整写入并回读
- [x] 账本记录、事件页显示、撤销（内存实测；三类均已实现）
- [x] 规则动作、条件回滚、冲突比较、导入导出
- [x] 检查器/规则 UI
- [x] 系统关键进程保护（沿用既有检查）

## 4. 边界

| 项 | 说明 |
| --- | --- |
| CPU Sets / 处理器组软亲和 | 未做；当前仍是硬亲和掩码 |
| Efficiency Mode 支持面 | 依赖 Windows 版本；旧系统或特殊进程可能返回错误，服务记录日志 |
| I/O 优先级 | 使用 ntdll `NtSetInformationProcess(33)`；普通进程通常可写，受保护进程拒绝 |
| GPU 优先级 | 未做 |
| 手动值跨重启 | 仍只靠规则；进程重启后手动值不保留 |
| 测试清理 | 遗留的 `m6-cap` 燃烧器与多组 ping 测试进程已结束；未触碰无关用户进程 |
