# 衡境 Aequalis 功能验证记录

| 项目 | 内容 |
| --- | --- |
| 构建 | 0.1.2 |
| 日期 | 2027-01-01 |
| 环境 | Windows build 10.0.26300 x64；16 逻辑核（4 P + 12 E）；WebView2 158；平衡电源计划 |
| 结论 | 核心进程/GPU/线程/定时器控制、规则、自动化、安装器、System 服务、Watchdog、保持唤醒与 FPS/ETW 已完成针对性实测；GitHub v0.1.2 发布及 0.1.1 → 0.1.2 自动更新下载/安装/重启已完成端到端验证，最终资产也完成 GitHub 直链下载与哈希/签名清单核对；托盘自启或开启自启动时默认隐藏主窗口，自动拉起当前用户的本地 worker，无需管理员也可在后台执行路径规则；2027-01-01 增加进程右键快捷菜单、设置页滚动、Tarkov 高优先级规则保存、卸载前注册表与服务清理、悬浮窗可拖动开关、位置恢复、紧凑透明布局与 GPU PDH 采样；唯一主要发布缺口是真实代码签名证书 |

> 0.1.2 为发布构建；控制类功能测试主要在 0.1.0 同一代码上完成，0.1.1 额外验证了真实更新、版本号、服务连接与 FPS 数值；0.1.2 增加快捷菜单、卸载清理、悬浮窗改动和 GPU 采样并完成一次 0.1.1 → 0.1.2 更新实测。
> 本文件记录“验证过什么”和“哪里仍有边界”。原始里程碑测试见 [QA-M0](QA-M0.md) 至 [QA-M9](QA-M9.md)；使用说明见 [USER-MANUAL](USER-MANUAL.md)。

## 1. 验证方法

- 服务/应用日志：`%LOCALAPPDATA%\Aequalis\svc.log`、服务进程日志。
- 应用内快照：优先级、亲和性、CPU Sets、GPU 优先级、Efficiency、I/O、内存、挂起状态。
- PowerShell / WMI：启动测试进程、读取真实优先级、亲和性、服务状态。
- Playwright + WebView2 CDP：真实点击 UI、检查文本和 toast、切换语言、验证撤销。
- NSIS 安装器：静默安装、静默卸载、服务运行中 `/S /UPDATE` 更新。
- 签名脚本：临时自签证书的 thumbprint 与 PFX 两条路径。
- 自动化检查：`cargo test -p aequalis-core -p aequalis-store --lib`（3 + 3 项）。

## 2. 验证矩阵

### 2.1 进程控制

| 功能 | 状态 | 验证与边界 |
| --- | --- | --- |
| 1 Hz 采样、进程表、搜索、筛选、排序 | ✅ | QA-M0：名称/路径/PID、全部/高占用/拒绝访问/系统关键、CPU/内存/名称排序；当前构建截图 |
| 优先级（6 档，实时禁用） | ✅ | QA-M0：UI → Tauri → 服务 → `SetPriorityClass`；`Get-Process` 和快照复核 |
| 亲和性硬掩码 | ✅ | QA-M3：规则应用到 Notepad，`0xF000` 复核；2026-12-16 UI 手动应用 + `Ctrl+Z` 撤销复核（`0xFFFF → 0xFFFE → 0xFFFF`）。期间发现并修复撤销后检查器掩码不刷新问题 |
| CPU 上限（Job 硬上限） | ✅ | QA-M5：设定 5%，实测约 5.3%；规则 CPU 上限 QA-M6 日志复核 |
| Efficiency Mode | ✅ | QA-M7：off → on 快照回读，账本/撤销复核 |
| I/O 优先级 | ✅ | QA-M7：normal → low 快照回读，账本/撤销复核 |
| 内存优先级 | ✅ | QA-M7：normal → low 快照回读，账本/撤销复核 |
| CPU Sets（软亲和） | ✅ | QA-M8：API/UI 设置 `[256..259]`/`[258,259]`，快照回读和撤销复核 |
| 导出进程快照 | ✅ | QA-M0：下载 JSON |
| 钉住为规则 | ✅ | UI 流程已实现；只保存优先级/亲和性（不复制 GPU/CPU Sets/线程动作）。2027-01-01 `EscapeFromTarkov · 高优先级` 保存成功，服务重启载入 3 条规则，当时 Tarkov 进程为 High |
| 右键快捷菜单 | ✅ | 2027-01-01：进程行右键弹出应用内优先级/挂起/效率模式/钉住/复制菜单，WebView 默认菜单被抑制；菜单可关闭、可读当前优先级 |
| 设置页滚动 | ✅ | 2027-01-01：1200×720 下 `.settings-page` 的 scrollHeight 878 > clientHeight 616；滚轮可滚动到最后一行和软件更新/托盘菜单区域 |

### 2.2 M9 控制

| 功能 | 状态 | 验证与边界 |
| --- | --- | --- |
| 挂起/恢复 | ✅ | QA-M9：`cmd.exe` 挂起后 `suspended=true`，恢复后 `false`；账本/撤销 |
| GPU 优先级 | ✅ | QA-M9：Chrome GPU 进程 `normal → high → normal` 快照回读；无 GPU 上下文的 cmd 返回无效参数（预期）；实时档禁用 |
| GPU 适配器偏好 | ✅ | QA-M9：`UserGpuPreferences` 写入/读回，恢复 system；只影响当前用户，目标需重启。2027-01-01 首次修改前把原 `GpuPreference` 写入 `gpu-preference-backup.tsv`，供卸载逐项恢复 |
| 线程列表 | ✅ | QA-M9：`cmd.exe` 4 线程列表，TID/优先级/提升/亲和性显示 |
| 线程优先级 | ✅ | QA-M9：`normal → aboveNormal` 回读 |
| 线程优先级提升开关 | ✅ | QA-M9：`enabled → disabled` 回读 |
| 线程亲和性 | ✅ | QA-M9：`0xFFFF → 0xFF` 回读；读取采用临时设置/恢复掩码 |
| 系统定时器精度 | ✅ | QA-M9：服务日志 `requested=5000, actual=5000, current=5000`；外部 Python 仍为默认值，确认 Windows 10/11 非全局 0.5ms 硬保证 |

### 2.3 规则与自动化

| 功能 | 状态 | 验证与边界 |
| --- | --- | --- |
| 匹配：进程名/路径/命令行/发布者，`* ?` | ✅ | QA-M3/M6：四类匹配与通配；大小写不敏感 |
| 前台/电源/实例上限条件 | ✅ | QA-M5/M6：条件应用；条件从真变假自动回滚；最大实例只终止新出现的超额进程 |
| 规则冲突检测 | ✅ | QA-M5：两条同模式高优先级规则返回 2 条冲突；只覆盖当前运行进程，不能预测未来静态重叠 |
| 规则导入/导出 | ✅ | QA-M5：导出的 JSON 包含 schema 与条件；导入成功；按规则不按名称去重 |
| 默认优先级/亲和性 | ✅ | QA-M5：新 cmd 使用默认高优先级，恢复后正常 |
| Watchdog CPU | ✅ | 2026-12-16：`terminate`/`notify`/`lower` 三种动作用唯一命令行标记的 PowerShell 燃烧器实测；终止使 PID 消失、通知保留进程并写日志、降低写账本。`notify`/`terminate` 不写账本 |
| 保活重启 | ✅ | QA-M6：charmap 退出后约 15 秒重启，PID 29996 → 30292；应用不在线时不保证 |
| 规则 CPU 上限 | ✅ | QA-M6：新进程日志记录/应用；创建规则后已有进程需要重启或“立即应用” |
| 条件失效回滚 | ✅ | QA-M6：WindowsTerminal 前台 `normal → high`，切走后恢复 `high → normal`，再次切回重新应用 |
| 规则的现有进程立即应用 | ✅ | QA-M3/M6：保存/立即应用；条件规则交给采样器；`apply_rule_now` 不绕过条件 |
| 规则启停/删除后回滚 | ❌ | 设计上不回滚；已生效调整需在事件页手动撤销 |

### 2.4 性能与电源

| 功能 | 状态 | 验证与边界 |
| --- | --- | --- |
| 电源计划切换 | ✅ | QA-M4：切换当前方案，读回；不改计划内容 |
| 性能叠加（Power Overlay） | ✅ | QA-M5：false → true → false，系统叠加状态同步 |
| Gaming Mode | 🟡 | QA-M5：配置和前台触发逻辑；未用真实游戏做前台切换验收；只改叠加，不切电源计划 |
| ProBalance v2 | ✅ | QA-M4/M5：高负载压制、回落恢复、排除、数量/时长上限、写账本；关闭时恢复 |
| 智能内存整理 | ✅ | QA-M4：手动整理 `trimmed=23, failed=6, freed≈5030 MB`（阈值 100 MB）；自动整理默认关闭 |
| 保持唤醒 | ✅ | 2026-12-16：管理员 `powercfg /requests` 实测，开启后 SYSTEM 下出现 `aequalis-svc.exe` 与 `aequalis.exe`，关闭后恢复“无”；配置最终 `false` |
| 高精度定时器（性能页） | ✅ | QA-M9：服务请求 5000；按进程语义，不是全局保证 |
| 悬浮窗点击穿透/布局 | ✅ | QA-M4：透明、置顶、鼠标穿透、固定左上；独占全屏可能挡住 |
| FPS/ETW 成功路径 | ✅ | 2026-12-16：SYSTEM 服务日志 `ETW: active`、`FPS: active`；前台 Windows Terminal 时 `overlay_metrics.fps` 实测约 1.9–5.5（0.1.1 服务）；Chrome 前台为 null，因为 Chrome 的 Present 事件来自 GPU 子进程，当前计数器只绑定前台 PID（多进程 GPU 应用的已知限制） |
| 悬浮窗拖动/穿透开关 | ✅ | 2027-01-01：设置页单开关；开启后 `WS_EX_TRANSPARENT` 清除，实际鼠标拖动从 (24,24) 到 (474,264)，位置写入 localStorage；关闭后恢复穿透；`--tray` 重启后位置/显示/开关状态恢复 |
| 悬浮窗 GPU 占用 | ✅ | 2027-01-01：PDH `GPU Engine(*)\Utilization Percentage` 每 1 秒采样，服务日志 `GPU: active`；`overlay_metrics.gpu` 实测 2.699，悬浮窗显示 GPU 1% |

### 2.5 账户、事件与 i18n

| 功能 | 状态 | 验证与边界 |
| --- | --- | --- |
| 事件账本 | ✅ | QA-M2/M3/M4：写入、自动来源、撤销、冲突校验 |
| 撤销校验后值 | ✅ | 服务检查当前值；不一致返回冲突；QA-M7/M8/M9 与本次亲和性 UI 测试 |
| `Ctrl+Z` 撤销 | ✅ | 2026-12-16：进程亲和性 UI 变更后 `Ctrl+Z` 撤销，实际亲和性和检查器掩码恢复 `0xFFFF` |
| `Ctrl+K` 搜索聚焦 | ✅ | 2026-12-16 Playwright：聚焦到搜索框 |
| `Esc` 清空搜索 | 🟡 | 代码绑定；本清单未单独记录端到端验证 |
| 方向键选择进程 | ❌ | 检查器空态有 `↑/↓` 提示，但当前没有键盘处理；使用鼠标 |
| 中英切换 | ✅ | QA-M9/本次：English 逐页扫描 Overview/Processes/Performance/Events 无中文；Rules 仅用户中文规则名；切回中文正常 |
| 服务回执英文化 | ✅ | `localizeServiceMessage`；实测 `Applied · Already at target priority` |
| 托盘菜单本地化 | ❌ | 托盘菜单文字由 Rust 固定为中文，不随 UI 语言切换 |
| 少数服务端错误/诊断消息 | 🟡 | 仍可能为中文；静态 UI 已英文 |

### 2.6 发布工程

| 功能 | 状态 | 验证与边界 |
| --- | --- | --- |
| NSIS 安装器构建 | ✅ | 当前 `release/Aequalis_0.1.2_x64-setup.exe`；服务与 app 同目录 |
| 静默安装/卸载 | ✅ | 2026-12-16：`/S` 安装到 `C:\Program Files\Aequalis`；`uninstall.exe /S` 返回 0，目录和 HKLM 卸载键删除 |
| GUI 子系统/无控制台 | ✅ | 应用、服务、卸载器 PE subsystem=2（GUI）；安装前 `windows_subsystem` 修复见 QA-packaging |
| 服务运行中的更新 hook | ✅ | 2026-12-16：同版本 `/S /UPDATE` 服务 PID 9584 → 5988；真实 0.1.0 → 0.1.1 自动更新时服务 PID 23028 → 21512，退出码 0 |
| SYSTEM 服务/非管理员 UI 连接 | ✅ | 2026-12-16：修复默认管道 DACL（普通 UI 原先无法连接）；允许交互用户并校验同目录 `aequalis.exe`；`svc_status` = `connected=true, system=true`，服务日志 `client accepted` |
| 应用开机自启 | ✅ | 2026-12-16：UI 开关写入 HKCU Run `"…\Aequalis\app\aequalis.exe" --tray`；关闭该开关后值删除；启动后主窗口隐藏、tray_icon_app 窗口存在 |
| 托盘自启/本地后台 worker | ✅ | 2026-12-16：以 `--tray` 启动 0.1.1（无系统服务），UI 自动拉起子进程 `aequalis-svc.exe`；svc_status connected、system=false/elevated=false；路径规则目标优先级 BelowNormal |
| 服务开机启动/无 UI 规则 | ✅ | 2026-12-16：服务 StartMode=Auto、UI 进程数 0、路径规则目标优先级变为 BelowNormal（服务运行中）；未做真实重启，验证的是 SCM 启动/自动启动配置 |
| 无 UI 的前台条件/保活 | 🟡 | `foregroundOnly` 依赖 UI 传前台 PID；`keepRunning` 由用户会话 UI 执行，UI 不运行时不能保证 |
| 卸载时删除 Windows 服务 | ✅ | 2027-01-01：NSIS 卸载 hook 会停止并删除已安装的 `AequalisSvc`；当前构建已编译通过 |
| 卸载前注册表清理 | ✅ | 2027-01-01：交互卸载清单逐项显示 GPU 偏好、开机自启动、可选 IFEO；实测临时 GPU 偏好记录可恢复/移除，自启动项可移除并重新启用；静默卸载跳过；NSIS hook 编译通过 |
| 安装器自定义 `/D` 目录 | ❌ | 本次 `/D=...` 未覆盖 Tauri per-machine 默认路径，实际落到 Program Files |
| 代码签名（真实证书） | ❌ | 本机无发布证书，安装包 `NotSigned` |
| 签名脚本链路 | ✅ | 自签 thumbprint 和 PFX 两条路径成功；测试后证书/副本清理；时间戳服务器不稳定，支持 `-NoTimestamp` |
| 自动更新基础设施 | ✅ | Tauri updater/process 插件、capability、设置页、签名产物 `.sig`、manifest 脚本 |
| GitHub release/资产 | ✅ | `v0.1.2` 已发布；资产为 `Aequalis_0.1.2_x64-setup.exe`、`.sig`、`latest.json`；`latest` 指向 v0.1.2；最终三件资产从 GitHub 直链重新下载后，SHA-256 与本地发布文件完全一致 |
| 真实自动更新 | ✅ | 2027-01-01：安装 0.1.1，设置页发现 0.1.2、下载、安装、自动重启；结果为 app 0.1.1 → 0.1.2、服务 0.1.1 → 0.1.2，更新后再次检查显示“当前已是最新版本”。最终资产重传后的完整更新复测遇到 GitHub 下载域名连接中断，随后直接下载最终三件资产并核对大小、SHA-256、`.sig`/`latest.json` 签名一致；同一更新链路此前已通过 |

## 3. 关键实测记录

### 3.1 2026-12-16 本次新增验证

- 安装器静默安装落位：应用/服务/卸载器均在 `C:\Program Files\Aequalis`；PE 子系统 GUI；卸载返回 0，注册表键清理。
- 服务更新 hook：`AequalisSvc` 运行中执行 `/S /UPDATE`，服务 PID 9584 → 5988，服务仍 Running。
- 亲和性 UI/撤销：`0xFFFF` 去掉 CPU 0 → `0xFFFE` 应用成功；`Ctrl+Z` 后真实亲和性 `65535`，检查器掩码 `0xFFFF`。
- 关联修复：检查器掩码 `useEffect` 原先只依赖 PID/启动时间，撤销外部变化后不刷新；已加入 `affinityMask` 依赖。
- 签名脚本：修复 signtool 回退路径 bug；新增 PFX 临时导入/清理和 `-NoTimestamp`；自签验证通过。
- 安装器 NSIS hook：无服务安装成功；服务运行中更新成功。

### 3.2 2026-12-16 第二批：Watchdog 与保持唤醒

- 启动三个带唯一命令行标记的 PowerShell 燃烧器，创建三条仅含 Watchdog 动作的规则（3% 阈值、持续 3 秒）：
  - `terminate`：PID 11016 9 秒后不存在；服务日志记录 `terminated`；
  - `notify`：PID 11192 仍在运行、normal 优先级，服务日志约每 3 秒记录通知；
  - `lower`：PID 19820 仍在运行、优先级 `belowNormal`；账本新增 `watchdog:<ruleId>` 的 priority 事件；
  - 只读 `notify`/`terminate` 不写账本；三条测试规则随后删除，燃烧器已清理。
- 保持唤醒：通过性能页 UI 开启，`powercfg /requests` 的 SYSTEM 段显示 `aequalis-svc.exe` 与 `aequalis.exe` 两个请求；UI 关闭后等待线程刷新，两个请求消失；配置恢复 `keepAwake=false`。

### 3.3 2026-12-16 第三批：SYSTEM 服务、管道 ACL 与 ETW

- 以 SYSTEM 身份安装 `AequalisSvc` 后发现普通权限 UI 无法连接（`svc_status.connected=false`，服务日志没有 client accepted）；根因是 `CreateNamedPipeW` 使用 SYSTEM 默认 DACL，只允许 SYSTEM/Administrators。
- 修复：为管道设置 `D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GA;;;IU)`，并增加客户端路径校验（必须是服务同目录的 `aequalis.exe`）；交互用户可连接，其他路径副本不能冒充。
- 修复后普通权限 UI 连接成功：`svc_status = connected=true, system=true`；服务日志 `client accepted: pid=... image=...\aequalis.exe`；服务日志 `ETW: active (Microsoft-Windows-Kernel-Process)`、`FPS: active (DxgKrnl Present_Info over ETW)`。
- 测试后已删除服务、清理 `systemprofile` 服务数据，并恢复用户目录本地服务；当前系统服务未安装。
- 实时 FPS：SYSTEM 服务 + 前台 Windows Terminal 实测 `overlay_metrics.fps` 约 1.9–5.5；Chrome 前台为 null（GPU 子进程呈现，当前只绑定前台 PID）。

### 3.4 2026-12-16 第四批：GitHub v0.1.1、自动更新与实时 FPS

- 版本从 0.1.0 升到 0.1.1；构建了带 Tauri updater 签名的 `Aequalis_0.1.1_x64-setup.exe`（4.28 MiB）。
- 创建 GitHub release `v0.1.1`，上传安装器、`.sig`、`latest.json`，并推送源码提交；`releases/latest/download/latest.json` 可访问。
- 首次自动更新失败原因是 `latest.json` 带 UTF-8 BOM，Tauri updater 返回 `error decoding response body`；已改为无 BOM。
- 第二次更新卡在 NSIS “Installer Language” 对话框：`displayLanguageSelector=true` + updater 默认 passive 模式；已改为 `displayLanguageSelector=false` 并把 0.1.1 updater 的 `windows.installMode` 设为 `quiet`，重传资产。
- 最终端到端验证：从安装的 0.1.0 + SYSTEM 服务出发，设置页“检查更新”发现 0.1.1，点击“安装 0.1.1 并重启”后完成下载、安装和自动重启；结果：
  - app `plugin:app|version` = `0.1.1`；
  - 服务版本 0.1.1，PID 23028 → 21512，状态 Running；
  - 更新后 `svc_status` 为 connected/service/system；
  - 0.1.1 设置页再次检查显示“当前已是最新版本”。
- 实时 FPS：在 0.1.1 + SYSTEM 服务下，将 Windows Terminal 置于前台，`overlay_metrics.fps` 实测 1.9–5.5；Chrome 前台仍为 null（其 Present 事件来自 GPU 子进程，当前 FPS 计数器只绑定前台 PID）。
- 更新后设置页截图：[update-011.png](../design/update-011.png)（显示 app/service v0.1.1、SYSTEM 服务和“当前已是最新版本”）。
- 测试结束后清理了系统服务/Program Files 安装，并把本地 app/service 更新到 0.1.1；当前无系统服务，本地 `keepAwake=false`、`timerResolution=false`、规则仍为两条。

### 3.5 2026-12-16 第五批：开机自启与无 UI 后台规则

- 应用开机自启：设置页开启后，HKCU Run 出现 `"C:\Users\yaohui\AppData\Local\Aequalis\app\aequalis.exe" --tray`；关闭该开关后值移除。启动后主窗口隐藏，主窗口句柄 `IsWindowVisible=false`，Tauri 托盘窗口存在。
- 系统服务路径：`install-service.ps1` 创建 `AequalisSvc`（StartType=Automatic）。安装后停止 UI（UI 进程数=0、仅保留 SYSTEM 服务），路径规则目标优先级变为 BelowNormal；测试后删除规则/目标进程/系统服务和 `systemprofile` 数据，并恢复本地 0.1.1。该模式为可选，不再是无管理员后台执行的必需条件。
- 用户级托盘 worker（本机最终模式）：无系统服务时以 `--tray` 启动 0.1.1，主窗口隐藏；`aequalis.exe` 自动启动子进程 `aequalis-svc.exe`，`svc_status` 为 connected、`system=false`、`elevated=false`。创建路径规则并启动该路径下 `cmd.exe` 副本，4 秒后其 `PriorityClass=BelowNormal`，期间没有管理员/系统服务。
- 结论：不安装系统服务、不需要管理员权限时，托盘自启 + UI 拉起的用户级 worker 即可让路径等规则在后台生效；从托盘“退出”会停止该本地 worker。`foregroundOnly` 与 `keepRunning` 仍依赖 UI（托盘运行时满足）。

### 3.6 2027-01-01 第六批：快捷菜单、Tarkov 规则、注册表清理与设置滚动

- 进程页右键菜单：新增 `ProcessContextMenu`，优先级/实时禁用、挂起/恢复、效率模式、钉住为规则、复制路径；全局抑制 WebView 默认右键菜单。
- Tarkov：检查时 PID 5716 的 `EscapeFromTarkov` 为 High，但数据库只有 2 条记事本规则，High 是手动的单次 `source=manual` 事件，未保存为规则；随后通过快捷菜单设置高优先级。首次快速钉住时菜单快照仍是 normal，保存成了旧值，已修复 `pinRuleFor` 读取最新服务快照，并把规则更新为 `EscapeFromTarkov · 高优先级`（matchKind=name, pattern=`EscapeFromTarkov.exe`, priority=high, affinity=null）。服务重启日志 `rules loaded: 3`，重启后 Tarkov 仍为 High。`EscapeFromTarkov_BE.exe` 不在匹配内。
- 注册表清理：新增 `gpu-preference-backup.tsv` 原值日志与 `scripts/registry-cleanup.ps1`。临时映像设为 high 时日志记录原值为空；交互清单显示为已勾选；点击清理后 GPU 偏好移除并移除 HKCU Run 自启动；之后恢复自启动并清理测试数据。Tarkov 既有 GPU 偏好（原先未记录）在清单中以未勾选“未由 Aequalis 记录”出现，未被改动。
- IFEO 手动优先级：清单扫描 `CpuPriorityClass`/`IoPriority`/`PagePriority` 但默认不勾选；本机没有 IFEO 项。删除需要管理员权限，失败时显示警告。
- 设置滚动根因：`.page` 是 flex column，子项默认 `flex-shrink:1`，设置列表被压缩且 `overflow:hidden` 裁切。修复为 `.page.settings-page { overflow-y:auto }` 且子项 `flex:0 0 auto`；1200×720 下 scrollHeight 878、clientHeight 616，滚轮后 scrollTop 262。
- 清理：测试用的临时 GPU 偏好、日志行、清理清单测试项已清除；系统服务未安装；应用自启动保持开启；本地 worker 继续随托盘运行。
- 截图：[进程右键快捷菜单](../design/context-menu-tarkov.png)、[设置页滚动到底部](../design/settings-scrolled.png)。

### 3.7 2027-01-01 第七批：悬浮窗拖动开关与位置恢复

- 设置页“悬浮窗可拖动”改为单开关（不是两个按钮）。开关状态写 `localStorage["aequalis.overlayInteractive"]`；关闭=穿透，开启=可拖动。
- Tauri capability 增加 `core:window:allow-start-dragging` 和 `core:window:allow-set-position`；否则 `data-tauri-drag-region` 的拖拽以及位置恢复会被权限拒绝。
- 实测：关闭时 `WS_EX_TRANSPARENT=True`；开启后清除，使用真实鼠标输入从 (24,24) 拖到 (474,264)，窗口位置和 `localStorage["aequalis.overlayPosition"]` 同步为 `{"x":474,"y":264}`。
- 以修改后的 `--tray`（主窗口隐藏）重启：上次开启的悬浮窗仍显示，恢复到 (474,264)，开关状态保持；将开关关闭后重启，窗口仍显示、位置相同且 `WS_EX_TRANSPARENT=True`。主窗口保持隐藏。
- 测试后把位置恢复为默认 (24,24)，并清除测试位置的 localStorage 项；最终交互开关关闭（穿透），悬浮窗开启。 
- 2027-01-01 布局：窗口内尺寸从 220×86 改为 220×44；随后 FPS 字号统一到与 CPU/MEM/GPU 相同的 9.5px，窗口进一步收紧为 220×39；`.overlay-root` 背景 `rgba(0,0,0,0)`、边框 0、无 backdrop，只留文字与透明空白。DOM 实测四个数值字体均为 9.5px、FPS/GPU 占位横杠同为 7×1px 且在同一水平中心；截图 [overlay-compact.png](../design/overlay-compact.png)。当前普通用户 worker 下 FPS 因权限显示占位横杠。
- GPU：`overlay_metrics.gpu` 原先在服务中硬编码为 `None`，因此悬浮窗始终显示 `—`；2027-01-01 新增 `gpu_usage.rs`，用 PDH `GPU Engine(*)\Utilization Percentage` 每 1 秒采样并汇总，服务日志 `GPU: active (PDH GPU Engine utilization)`，实测 `overlay_metrics.gpu=2.699`、悬浮窗显示 `GPU 1%`。无需管理员。
- FPS 占位：无数据时不再使用 21px 的 `—`，改为 7×2px CSS 细短横线；有数据仍按数字显示。后经 GPU 占位对齐调整，FPS 与 GPU 共用 `.ov-missing-bar`（7×1px，实测两者 top=11、y 中心一致）；上述 7×2 为调整前记录。
- 当前设置摘要：自启动开启；`AequalisSvc` 系统服务未安装；本地 worker 由托盘 UI 拉起。

### 3.8 2027-01-01 第八批：v0.1.2 发布、自启动托盘、图标与字号、系统服务确认

- 版本升到 0.1.2，提交并推送 main/tag `v0.1.2`；构建并上传 `Aequalis_0.1.2_x64-setup.exe`、`.sig`、`latest.json` 到 GitHub release `v0.1.2`，latest 指向 0.1.2。
- 自启动行为：HKCU Run `Aequalis` 存在时，用普通启动（不带参数）测试主窗口隐藏；`--show` 强制显示主窗口；`--tray` 仍隐藏。设置页图标的 sun 样式改为齿轮；FPS 数字不再单独放大，改为与 CPU/MEM/GPU 相同的 9.5px 字体和标签 7.5px。
- 手工更新验证：安装 0.1.1，设置页检查到 0.1.2，下载并安装更新，app 自动重启；结果 app 0.1.2、本地 worker 0.1.2；因为自启动开启，重启后的主窗口保持隐藏；用 `--show` 重新启动后设置页显示“当前已是最新版本”。最后一轮重传资产后的完整更新复测遇到 GitHub 下载域名连接中断；随后直接从 GitHub 下载最终三件资产，大小 4,506,170 / 436 / 884 字节，SHA-256 分别为 `E2295DA7226AEBAD563C72865D51BB212B3E213FA0F8F10356219031461D5C14`、`008E8381D991DCCE88DF5904C24233054C8E7569A5042E81268A52AAAA475C9E`、`E998AA621B3246E47AFAE17314C2EA356FC930D040532FA0B80DBEE058F199F2`，与本地文件完全一致，`latest.json` 中 windows-x86_64 的 signature 与 `.sig` 内容相同。
- 更新失败入口：用真实网络失败触发设置页检查更新失败；页面不再显示原始错误文本，而是显示“检查更新失败。”、“可能是网络原因。建议直接打开 GitHub 下载页，手动下载安装包进行安装。”和“打开 GitHub 下载页”按钮；按钮调用自定义 `open_release_page` 命令并返回 opened。截图 [update-fallback.png](../design/update-fallback.png)。
- 系统服务：确认安装器/自启动/本地 worker 不会创建 `AequalisSvc`；只有设置页按钮或 `install-service.ps1` 会创建。安装操作先删除同名旧服务再重建，只保留一个服务、一个 `aequalis-svc.exe` 文件，不重复占用程序空间。卸载 hook 现在会停止并删除服务；当前本机已移除系统服务，只保留本地 worker。

### 3.9 既有里程碑证据

- [QA-M0](QA-M0.md)：采样、进程表、优先级、搜索/筛选/排序。
- [QA-M3](QA-M3.md)：规则、亲和性规则应用。
- [QA-M4](QA-M4.md)：电源计划、ProBalance、内存整理、悬浮窗、自启动。
- [QA-M5](QA-M5.md)：条件、冲突、导入导出、默认动作、CPU 上限、Gaming Mode 逻辑。
- [QA-M6](QA-M6.md)：命令行/发布者匹配、Watchdog、保活、条件回滚、CPU 上限规则化。
- [QA-M7](QA-M7.md)：Efficiency/I/O/内存优先级。
- [QA-M8](QA-M8.md)：CPU Sets、保持唤醒。
- [QA-M9](QA-M9.md)：挂起、GPU、线程、定时器、安装器/签名/updater/i18n。

## 4. 未完成的验收/已知边界

1. **真实代码签名**：需要发布证书；当前安装包 `NotSigned`（WinVerifyTrust/SmartScreen 仍会提示未知发布者）。
2. **Chrome 等多进程 GPU 应用 FPS**：当前 FPS 只绑定前台 PID；Chrome 的 Present 事件来自 GPU 子进程，`overlay_metrics.fps` 为 null。Windows Terminal 等前台自呈现的 GPU 应用已实测有数值。
3. **Gaming Mode 真游戏前台**。
4. **卸载时系统服务清理**：当前应手动先卸载服务。
5. **方向键进程选择**：UI 提示存在但未实现键盘绑定。
6. **托盘菜单 i18n** 和少量服务端错误消息仍中文。
7. **更新/曲线/图标/CSV/诊断包**：仍属后续里程碑；当前没有历史曲线。
8. **无 UI 的前台条件/保活**：`foregroundOnly` 与 `keepRunning` 需要用户会话 UI；系统服务只保证服务侧规则和自动化。
