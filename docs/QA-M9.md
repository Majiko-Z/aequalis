# 衡境 · Aequalis — M9 进程/GPU/线程/定时器控制

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-16 |
| 范围 | 挂起/恢复、GPU 优先级与适配器偏好、线程级亲和/优先级/优先级提升、系统定时器精度 |
| 结论 | 控制能力均已落地并实机验证；GPU 优先级只对带 GPU 上下文的进程有效；定时器精度受 Windows 版本/进程级语义限制 |
| 关联 | [M8 QA](QA-M8.md) · [差距清单](06-gap-vs-processlasso.md) |

---

## 1. 挂起/恢复

- 服务命令 `set_suspended`，`NtSuspendProcess` / `NtResumeProcess`；
- 打开句柄要求 `PROCESS_SUSPEND_RESUME`，并校验启动时间/系统关键进程；
- 快照 `ProcInfo.suspended` 由服务状态表维护；
- 检查器「进程控制」按钮，事件页标签“挂起/恢复”，账本/撤销支持。

实测：对 `cmd.exe` 挂起后快照 `suspended=true`；恢复后 `false`；返回消息分别为“进程已挂起/已恢复”。

## 2. GPU 优先级与适配器偏好

### GPU 优先级

- 动态调用 gdi32 `D3DKMTSetProcessSchedulingPriorityClass` / `Get...`；
- 等级 idle / belowNormal / normal / aboveNormal / high；realtime 策略禁用；
- 快照 `gpuPriority` 读回（读取需要 `PROCESS_SET_INFORMATION` 权限，采样器已加；没有 GPU 上下文的进程会返回 invalid parameter，读回为空）；
- 规则动作 `gpuPriority`、条件回滚、冲突、导入导出、账本/撤销；
- 检查器 GPU 优先级下拉。

实测：
- `cmd.exe`（无 GPU 上下文）设置返回 `STATUS_INVALID_PARAMETER`（0xC000000D），符合预期；
- Chrome GPU 进程设置 `normal → high`，等待 6 秒后快照回读 `high`；恢复后 `normal`；
- 检测到带 GPU 上下文的进程（Chrome、DeepSeek Harness、WeChat 等）可读回 `normal`。

### 适配器偏好

- 当前用户注册表 `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`；
- 以完整映像路径为值名，写 `GpuPreference=1`（省电）/`2`（高性能），移除时恢复系统默认；
- 通过 Tauri 应用层读写，避免 SYSTEM 服务写错 HKCU；
- 检查器下拉，重启目标进程后生效。

实测：`C:\Windows\System32\cmd.exe` 写入 high 后读回 high，恢复 system 后读回 system。

## 3. 线程级控制

- Toolhelp 枚举进程线程；
- 列表：TID、线程优先级、优先级提升状态、亲和性；
- 逐线程：
  - `SetThreadPriority`（idle…critical）
  - `SetThreadPriorityBoost`（启用/禁用）
  - `SetThreadAffinityMask`（十六进制掩码）
- 目标校验：PID 归属、进程启动时间、系统关键进程拒绝；
- 检查器「线程」区，输入框失焦应用亲和性，逐行下拉/开关。

实测：`cmd.exe` 4 个线程：
- 线程 13664：优先级 `normal → aboveNormal`；
- 优先级提升 `enabled → disabled`；
- 亲和性 `0xFFFF → 0xFF`；
- 重新列表读回 `aboveNormal / disabled / 0xFF`。
线程亲和性读取通过临时设置并恢复掩码实现（Windows 没有公开 GetThreadAffinityMask）。
线程动作不写主账本，属于即时线程级控制。

## 4. 系统定时器精度

- 性能页开关 → `ServiceConfig.timerResolution`；
- 服务调用 `NtSetTimerResolution(5000, true/false)`，并记录服务日志；
- 启动时关闭不报错（`STATUS_TIMER_RESOLUTION_NOT_SET` 视为已关闭）；
- UI 标明 Windows 10/11 的计时器分辨率可能按进程生效。

实测：服务日志：
```
timer resolution: off (requested=15625, actual=..., current=156250)
timer resolution: on  (requested=5000, actual=5000, current=5000)
```
`actual` 在关闭时为系统步进值。外部 Python 进程查询默认仍为 156250/10000，说明 Windows 11 的计时器分辨率并非全局一律 0.5ms；服务进程自身请求生效。最终是否提高游戏/前台进程精度取决于系统版本与前台进程请求。

## 5. UI

- 检查器新增 GPU、线程、进程控制区（[截图](../design/app-inspector-m9.png)）；
- 规则页新增 GPU 优先级动作（[截图](../design/app-rules.png)）；
- 性能页新增保持唤醒、高精度定时器（[截图](../design/app-performance.png)）。

## 6. 验收

- [x] 挂起/恢复 + 快照状态
- [x] GPU 优先级（GPU 进程）、规则、账本/撤销
- [x] 适配器偏好注册表读写
- [x] 线程列表/优先级/提升开关/亲和性
- [x] 定时器精度服务请求
- [x] 规则/UI 构建与发布
- [x] NSIS 安装器构建（app + 服务同目录）
- [x] 代码签名脚本（需证书；本会话未签名）
- [x] Tauri updater 插件/权限/配置/设置页检查入口
- [x] 更新包签名（本地测试密钥）与 `latest.json` 生成脚本
- [x] GitHub 发布与真实更新安装（v0.1.1，0.1.0 → 0.1.1 实测）
- [x] 中英静态界面与常见服务消息（少量服务端错误仍中文）

## 7. 安装器与签名

- `scripts/build-installer.ps1`：构建服务、调用 Tauri NSIS、把 `aequalis-svc.exe` 放到安装目录 exe 同目录；
- 安装包：`release/Aequalis_0.1.1_x64-setup.exe`（约 4.28 MiB，含 updater 资源与签名产物）；
- `scripts/sign-release.ps1`：通过 `AEQUALIS_CERT_THUMBPRINT` 指定证书，调用 signtool 签 app/service/installer；
- 本机没有可用代码签名证书，因此未生成带 Authenticode 签名的安装包；安装器内置服务但“安装为系统服务”仍需在设置页点一次并确认 UAC。
- `scripts/nsis-hooks.nsh` + `tauri.conf.json` 的 `bundle.windows.nsis.installerHooks`：
  - `NSIS_HOOK_PREINSTALL` 查询 `AequalisSvc`；存在就 `sc stop`，等待最多 15 秒到 STOPPED；停止失败/超时会在交互安装中提示，静默安装则中止，避免覆盖被锁定的服务 exe；
  - 只有更新前服务正在运行时，`NSIS_HOOK_POSTINSTALL` 才会 `sc start` 恢复；原本已停止的服务保持停止；
  - 无服务存在时查询返回 1060 并跳过，不影响普通安装。

安装器实测（无系统服务状态）：
- 静默运行 `Aequalis_0.1.0_x64-setup.exe /S`，实际安装到 `C:\Program Files\Aequalis`（per-machine 默认；本次 `/D=...` 未覆盖安装目录）；
- 落位文件：`aequalis.exe`、`aequalis-svc.exe`、`uninstall.exe`，服务在应用 exe 同目录；
- PE 子系统：应用/服务均为 GUI（subsystem=2），卸载器为 GUI（PE32，subsystem=2），没有控制台窗口；
- `Get-AuthenticodeSignature` 显示应用 `NotSigned`（本机无发布证书）；
- 运行 `uninstall.exe /S` 返回 0，`C:\Program Files\Aequalis` 与 HKLM Uninstall 键均已移除；
- 测试时未安装 Windows 服务，因此“已安装服务且正在运行”的停止/重启分支先只做了构建与代码检查；
- 随后做了服务运行实测：把 `AequalisSvc` 安装为指向 `C:\Program Files\Aequalis\aequalis-svc.exe` 的 Windows 服务并启动，运行 `Aequalis_0.1.0_x64-setup.exe /S /UPDATE`；更新前服务 `Running`（PID 9584），更新后服务 `Running`（PID 5988，已重启），安装器退出码 0；
- 实测后已删除服务、卸载测试安装、移除测试期间生成的 `systemprofile\...\Aequalis` 数据，并恢复本机用户目录的 `aequalis-svc.exe` 控制台服务；当前 `sc query AequalisSvc` 为 1060（未安装）。

签名链路验证（自签测试证书，未用于发布）：
- 用 `New-SelfSignedCertificate -Type CodeSigningCert` 创建临时证书，对安装器副本执行 `sign-release.ps1 -Thumbprint ... -Files ...`；
- 首次执行暴露并修复了脚本 bug：回退到的 `signtool.exe` 是 `FileInfo`，没有 `.Source`，现改为显式 `$signtoolPath`；
- 修复后 signtool 返回 `Successfully signed`，`Get-AuthenticodeSignature` 读取到
  `CN=Aequalis Test Signing`，状态为 `UnknownError`（自签根不受信任，属预期）；
- 增加 PFX 工作流：`scripts/sign-release.ps1 -PfxPath ... -PfxPassword ...` 会临时导入
  `CurrentUser\My`，签名后 finally 删除；已用自签 PFX 复测成功（签名后证书无残留）；
- 时间戳服务器不总是可达；脚本增加 `-NoTimestamp`，测试期间遇到时间戳失败后使用该开关完成签名的自签验证；
- 测试证书已从 `Cert:\CurrentUser\My` 删除，测试副本与 PFX 也已清理；发布包仍未做 Authenticode 签名。

## 8. 自动更新（已发布端到端验证）

- Tauri 2 updater + process 插件，capability 允许 check/download/install/restart；
- 设置页“软件更新”显示当前版本、检查更新、下载/安装并重启；
- 配置 endpoint：`https://github.com/Majiko-Z/aequalis/releases/latest/download/latest.json`；
- 更新密钥：公开密钥写入 `tauri.conf.json`；私钥在
  `C:\Users\yaohui\.tauri\aequalis-updater.key`（不提交仓库；丢失后无法再发更新）；
- `scripts/build-installer.ps1` 设置 `TAURI_SIGNING_PRIVATE_KEY` 后构建，产出 setup.exe + `.sig`；
- `scripts/build-update-manifest.ps1` 生成 `latest.json`（version/notes/pub_date/platforms signature/url）。

验证：
- GitHub release `v0.1.1` 已发布，资产包含安装器、`.sig`、`latest.json`；`releases/latest/download/latest.json` 可访问。
- 真实端到端：安装 0.1.0 + SYSTEM 服务 → 设置页发现 0.1.1 → 下载 → 安装 → 自动重启；结果 app 0.1.1、服务 0.1.1，服务 PID 23028 → 21512，`svc_status` 为 connected/system。
- 期间修复两个 updater 阻塞：
  - `latest.json` 的 UTF-8 BOM 导致 `error decoding response body`；改为无 BOM UTF-8。
  - NSIS `displayLanguageSelector=true` + updater 默认 passive 导致更新停在“Installer Language”；0.1.1 安装器改为不显示语言选择，updater 使用 `windows.installMode = quiet`。
- 安装器已加停止/重启 `AequalisSvc` 的 NSIS hook，并完成“服务正在运行”的更新实测（见第 7 节）。
- 仍缺真实 Authenticode 代码签名证书；发布包当前 `NotSigned`。

## 9. i18n（框架 + 主壳）

- `src/i18n.ts`：`useSyncExternalStore` 订阅语言，`t(zh, en)` 查字典，`localStorage["aequalis.language"]` 持久化，监听 `storage` 事件同步悬浮窗；
- 设置页新增“界面语言”中文/English 切换；`<html lang>` 同步；
- 已翻译：侧栏导航/快速视图/场景预设、顶栏状态与搜索、页面标题/副标题、设置页全部文案、软件更新区、悬浮窗占位；进程页筛选/表头/状态/空态、检查器的调度区/CPU 上限/更多调度/GPU/CPU Sets/线程/进程控制/详情/底部提示；规则页表单/列表/提示/通知、性能页全部 panel、事件页、总览页、占位页。
- 后台服务返回的常见结果消息在 UI 边界做英文映射（优先级、亲和性、CPU Sets、Efficiency、线程、规则、ProBalance、撤销等）；英文模式下 `notify` 标题与详情统一经过映射。
- 验证：切到 English 后逐页扫描，Overview / Processes / Performance / Events 的页面文本无中文；Rules 只剩用户自己创建的中文规则名（数据），其余文案为英文；服务动作 toast 实测 `Applied · Already at target priority | PID 9248 · written to the event ledger`；切回中文正常。截图 [app-settings-en.png](../design/app-settings-en.png)、[app-processes-en.png](../design/app-processes-en.png)、[app-inspector-en.png](../design/app-inspector-en.png)、[app-rules-en.png](../design/app-rules-en.png)、[app-performance-en.png](../design/app-performance-en.png)、[app-events-en.png](../design/app-events-en.png)、[app-overview-en.png](../design/app-overview-en.png)；
- **边界**：极少数服务端错误/诊断消息仍可能带中文；用户数据（规则名、进程名、路径）不翻译。当前 English 覆盖静态 UI 与常见动作回执，不是服务端全量本地化。

## 10. 边界

| 项 | 说明 |
| --- | --- |
| GPU 优先级 | 无 GPU 上下文进程会返回无效参数；GPU 实时档禁用 |
| 适配器偏好 | 仅当前用户；目标进程重启后生效 |
| 线程控制 | 不写主账本；线程亲和性读取是临时设置/恢复；线程级 CPU Sets 未做 |
| 挂起状态 | 由服务状态表维护；服务重启或外部恢复可能造成 UI 状态不同步 |
| 定时器精度 | Windows 版本/进程级语义限制；不是系统全局 0.5ms 保证 |
| 测试清理 | 测试 cmd/ping 进程已清理，Chrome GPU 优先级已恢复 normal，GPU 偏好已恢复 system |
