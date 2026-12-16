# 衡境 · Aequalis — M6 规则/看门狗补齐

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-16 |
| 范围 | 命令行/发布者匹配、Watchdog（CPU 触发 + 退出重启）、条件规则回滚、静态冲突检测、CPU 上限规则化 |
| 结论 | 上一轮列出的“还没做的”全部实现；发布者仍是文件公司名，不是 Authenticode 签名主体 |
| 关联 | [M5 QA](QA-M5.md) · [差距清单](06-gap-vs-processlasso.md) |

---

## 1. 规则匹配：命令行与发布者

| 能力 | 实现 |
| --- | --- |
| 命令行 | `NtQueryInformationProcess(ProcessCommandLineInformation)`，在采样器新进程时读取一次，缓存到进程身份表 |
| 发布者 | 读取文件版本资源 `StringFileInfo/…/CompanyName`（如 `Google LLC`、`GitHub, Inc.`） |
| 规则类型 | `matchKind` 新增 `command` / `publisher`，支持 `* ?` 通配 |
| 快照 | `ProcInfo.commandLine` / `ProcInfo.publisher` 下发到 UI |

验证：

- 用 `cmd.exe /k echo unique-m6-token ...` 创建 `matchKind=command, pattern=*unique-m6-token*`：匹配并应用，目标优先级 `normal → belowNormal`。
- 创建 `matchKind=publisher, pattern=GitHub*`：匹配 8 个进程、调整 6 个；其余发布者样例为 `Eclipse Adoptium`、`Google LLC`。
- 测试规则已删除；测试期间被降低优先级的 9 个 `DeepSeek Harness.exe` 已恢复为 `Normal`。

> 未做：Authenticode 签名链验证与签名者 CN。当前“发布者”是版本资源的公司名，可能被自签文件伪造。

## 2. Watchdog

### CPU 阈值触发（服务侧）

规则新增：`watchdogCpu`（1–100）、`watchdogSecs`、`watchdogAction`：

- `lower`：持续达到阈值后降到 `BelowNormal`，写账本，来源 `watchdog:<ruleId>`；
- `terminate`：终止进程（受条件、匹配、可访问性限制）；
- `notify`：只写服务日志。

验证：WMI 启动 `powershell.exe` 燃烧器，规则 `watchdogCpu=5, watchdogSecs=3, action=lower`；7 秒后目标 CPU 6.2%，优先级 `normal → belowNormal`。

后续验证（2026-12-16）：用三条命令行匹配规则分别测 `terminate`/`notify`/`lower`，匹配唯一标记的三个 PowerShell 燃烧器（阈值 3%、持续 3 秒）：
- `terminate`：目标 PID 11016 在 9 秒后不存在，服务日志记录 `terminated`;
- `notify`：PID 11192 仍在运行、优先级 normal，服务日志持续记录 watchdog 通知；
- `lower`：PID 19820 仍在运行、优先级 `belowNormal`，账本新增 `watchdog:<ruleId>` 的 priority 事件；
- `notify`/`terminate` 不写账本，只有 `lower` 写账本；三条测试规则已删除，燃烧器进程已清理。

> 组合用法：`watchdogAction=terminate` + `keepRunning=true` 等价于“CPU 持续超阈值 → 服务终止 → 应用侧保活重启”。

### 退出后重启（应用侧 KeepRunning）

规则新增 `keepRunning`。保活由用户会话里的托盘应用执行，避免 SYSTEM 服务把程序启动到 session 0：

- 应用每秒用快照跟踪规则匹配；
- 匹配消失 5 秒后、距上次重启超过 15 秒，调用 Tauri `launch_process` 重启 `image`；
- 应用不在线时不保证保活。

验证：创建 `charmap.exe` 保活规则，启动 PID 29996 → 手动结束 → 约 15 秒后出现新 PID 30292。测试规则后已删除并关闭 charmap。

## 3. 条件规则自动回滚

- 条件规则（前台/电源）第一次在采样器里应用时记录原优先级/亲和性；
- 条件失效时，仅当当前值仍等于规则值才恢复原值，并写账本“条件失效，恢复原优先级/原亲和性”；
- 规则删除/停用仍不会自动回滚（与现有账本语义一致）。

验证账本：`WindowsTerminal.exe` 在前台时 `normal → high`；切到 Aequalis 后出现“条件失效，恢复原优先级”`high → normal`；命令执行使终端回到前台后又重新应用。说明“应用→回滚→再应用”闭环成立。

修复：`apply_rule_now`（规则保存/启用后的立即应用）对条件规则改为跳过，交给采样器记录原值，避免先应用后无法回滚。

## 4. 静态冲突检测

在原来的“当前运行进程命中”检查之外，新增模式重叠判断：

- 同 `matchKind`、动作不同、通配模式可能重叠即提示；
- 保守算法：字面量用匹配判断；双通配比较最长字面前缀/后缀是否兼容；
- 无运行进程也会提示。

验证：创建两个不存在的模式 `zzz-noexist*.exe`（high）与 `zzz-noexistent.exe`（belowNormal），第二条返回“「静态冲突 B」与「静态冲突 A」的模式可能重叠，但动作不同”。

## 5. CPU 上限规则化

- 规则新增 `cpuLimit`（1–100%），在启动扫描和新进程上创建 Job 硬上限；
- 手动 Inspect 上限仍可临时应用；规则上限随进程与规则库持久化；
- 不覆盖已有 Job 限制（同一进程已有限制时跳过）。

验证：规则命中新进程时服务日志记录 `CPU limit 5% on powershell.exe`。测试模式 `*m6-cap*` 意外命中了文件名/命令行含该字符串的 node 与 DSH 进程，已停止服务（释放 Job 句柄）、用 SQLite 清理测试规则并重启；DSH 进程优先级已恢复。后续测试应使用不会出现在脚本文件名中的模式。

## 6. 验收

- [x] 命令行匹配
- [x] 发布者（公司名）匹配
- [x] CPU 阈值 Watchdog（lower 实测）
- [x] CPU 阈值 Watchdog（terminate/notify，2026-12-16 实测）
- [x] 退出后重启 KeepRunning（实测）
- [x] 条件规则回滚（账本实测）
- [x] 静态冲突提示
- [x] CPU 上限规则化（日志）
- [x] 无优先级/亲和性的纯保活规则可创建（UI/核心校验放开）

## 7. 仍未完成

| 项 | 说明 |
| --- | --- |
| Authenticode 签名/签名者 CN | 当前用公司名 |
| Watchdog `terminate`/`notify` 的专门 UI 验证 | 后续 2026-12-16 已通过 API 规则实测；UI 表单仍以同一规则字段执行 |
| 规则删除/停用后的回滚 | 仍不自动恢复 |
| I/O 优先级、内存优先级、Efficiency Mode、CPU Sets 等 | 仍属差距清单后续项 |
| CPU 上限规则对已有进程立即生效 | 当前在启动扫描/新进程上应用；规则创建后已存在进程需重启或手动应用 |
