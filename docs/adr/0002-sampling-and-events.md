# ADR-0002：采样用 "NtQuerySystemInformation + ETW 加速 + 轮询兜底"

- 状态：已采纳
- 日期：2026-11-26
- 相关：[架构 §7](../02-architecture.md#7-采样响应性与-probalance-v1)

## 背景

需要同时满足三件事：

1. **低开销**：7×24 运行，服务 p95 < 1% 单核。
2. **低延迟**：进程创建后 300ms 内应用规则。
3. **全量**：500+ 进程、跨会话、含提权进程。

候选数据源：

| 方案 | 开销 | 延迟 | 覆盖率 | 备注 |
| --- | --- | --- | --- | --- |
| `CreateToolhelp32Snapshot` | 中 | 轮询周期 | 全量但慢 | 每次全量遍历，500 进程约 5–15ms |
| `NtQuerySystemInformation(SystemProcessInformation)` | 低 | 轮询周期 | 全量 | 一次调用拿全部进程/线程/CPU 时间，~1–3ms |
| PDH 性能计数器 | 中 | 1s | 全量 | 字符串解析、本地化名，脆弱 |
| WMI `Win32_Process` | 高 | 秒级 | 全量 | COM + WMI 服务，开销大 |
| ETW `Microsoft-Windows-Kernel-Process` | 极低 | ~10–100ms | 事件流 | 需管理员；可能丢事件；无历史 |
| `Process.Exited` 事件（.NET） | — | — | 仅自己启动的进程 | 不适用 |

## 决策

- **主循环**：`NtQuerySystemInformation(SystemProcessInformation)`，默认 1 Hz，取全量快照与 CPU 时间差。它是唯一能同时满足"低开销 + 全量 + 无依赖"的源。
- **加速器**：ETW `Microsoft-Windows-Kernel-Process` 订阅进程开始/结束，把规则应用延迟压到 300ms 内；事件只入队，由决策线程处理。
- **兜底**：ETW 不可用或丢事件时，用 PID 差分 + 500ms 轮询；UI 明确显示"降级模式"。
- **按需加深**：检查器打开时对单进程 5 Hz 采线程级数据 60 秒，关闭即停。

## 后果

**正面**

- 常态开销可控（一次系统调用 + 一次差分，无字符串解析）。
- ETW 挂了也能工作，只是慢一点；这是"优雅降级"而不是"功能消失"。
- 无第三方依赖，不受 PDH 本地化名影响。

**负面**

- `NtQuerySystemInformation` 是 NT 原生 API（未在文档中承诺稳定），需要版本兼容测试与回退到 Toolhelp。
- ETW 需要处理会话生命周期、缓冲区丢失、权限失败。
- CPU 百分比是"两次采样之间"的均值，短于 1s 的尖峰会被平滑（UI 文案要说明）。

## 备选

| 方案 | 否决原因 |
| --- | --- |
| 只用 ETW | 无历史、丢事件、首次快照仍需枚举；不适合做"当前状态" |
| 只用 PDH | 本地化字符串、计数器路径脆弱；线程级数据不足 |
| 只用 WMI | 开销与延迟都不达标 |
| 提高轮询到 200ms | CPU 开销线性上升，笔记本续航受影响 |

## 备注

竞品的 `UpdateSpeedCore=1000`（1s）与 `UpdateSpeedGUI=1000` 也印证了 1 Hz 是这类产品的合理默认值（见[解剖 §3](../05-competitive-teardown.md#3-probalance配额--迟滞的状态机)）。
