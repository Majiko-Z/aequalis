# 衡境 · Aequalis

**Windows 进程调度工作台**：看得见谁在抢 CPU，改得动它的优先级与核心，记得住你的规则，每一步都能解释、能撤销。

> 与「聆境 · Auralis」同一设计家族：同一个暗色工业语言、同一套三栏壳与命令面板。聆境管声音的去处，衡境管**算力的去处**。

![衡境 Aequalis UI 概念稿](design/ui-concept.png)

---

## 现在是什么状态

**M0 垂直切片 → M1 账本/撤销 → M2 存储/漂移/鉴权/服务入口 → M3 规则引擎 → M4 系统照顾与常驻 → M5 自动化增强 → M6 规则/看门狗补齐 → M7 额外调度维度 → M8 CPU Sets/保持唤醒 → M9 进程/GPU/线程/定时器控制（2026-12-16）**：真实进程表、规则、账本与撤销、ProBalance v2、CPU 上限与实例上限、Watchdog、Efficiency Mode / I/O / 内存优先级、CPU Sets、GPU 优先级/适配器偏好、线程级控制、挂起/恢复、高精度定时器、电源计划/叠加、保持唤醒、托盘/自启动、整体占用与透明悬浮窗。

![衡境 Aequalis 实机截图](design/app-native.png)

已经能做的事：

- 读取全量进程（`NtQuerySystemInformation`，单次系统调用，1 Hz）。
- 进程表：搜索、筛选（全部/受管/高占用/拒绝访问/系统关键）、排序、检查器。
- **规则**：进程名/路径/命令行/发布者匹配，前台/电源条件（条件失效自动恢复），优先级/亲和性，实例上限，CPU 上限，CPU 阈值 Watchdog，退出后重启，冲突提示（含静态模式重叠），JSON 导入导出，默认优先级/亲和性；启动时应用，可预览、启停、立即应用。
- **Watchdog**：CPU 持续超阈值时降级/终止/记录；`keepRunning` 由托盘应用在匹配进程退出后重启（应用需在线）。
- **ProBalance v2**：排除名单、服务与前台子树保护、最多压制数、最长保持时间；关闭时恢复已压制进程。
- **CPU 上限**：Job 硬上限（10–100%），检查器内应用/移除。
- **额外调度维度**：Efficiency Mode（EcoQoS）、I/O 优先级、内存优先级；检查器可改，规则可自动应用，写账本可撤销。
- **CPU Sets**：检查器多选 CPU 瓦片应用/清除；规则支持全部/P 核/E 核预设；账本可撤销。
- **保持唤醒**：服务与应用线程通过 `SetThreadExecutionState` 阻止系统睡眠（不阻止关屏）。
- **进程/GPU/线程控制**：挂起/恢复；GPU 优先级（D3DKMT）与适配器偏好；线程级优先级/提升/亲和性；高精度定时器开关。
- **安装器 / 签名脚本**：`scripts/build-installer.ps1` 构建 NSIS 安装器并携带服务；`scripts/sign-release.ps1` 可对 app/service/installer 签名（需要代码签名证书）；安装器在更新/安装前停止 `AequalisSvc`、完成后再恢复，避免服务 exe 被锁定；卸载器会停止并删除已安装的服务。AequalisSvc 不会被安装器/自启动自动创建，只有设置按钮或脚本才安装。交互卸载前会逐项询问是否恢复/移除 Aequalis 写入的 GPU 适配器偏好、自启动项，以及检测到的手动 IFEO 优先级；静默卸载跳过。
- **发布工程化**：NSIS 安装器已构建并做过静默安装/卸载实测；代码签名脚本用临时自签证书验证过链路，但本机没有发布证书；Tauri updater 已发布 GitHub `v0.1.2`，并实测 0.1.1 → 0.1.2 的发现、下载、安装、服务重启和自动重启；更新检查/下载失败时设置页提供友好的手动下载按钮。最终发布资产已从 GitHub 直接下载并校验大小、SHA-256 和签名清单；发布包仍未 Authenticode 签名。
- **开机自启 / 后台执行**：设置页可写 HKCU `--tray` UI 自启；UI 启动时自动以当前用户拉起同目录 `aequalis-svc.exe` 本地 worker，无需管理员或系统服务即可在托盘后台执行路径等规则（2026-12-16 实测）。只有希望 UI 完全退出后仍运行或使用 SYSTEM FPS/ETW 时，才需要安装 `AequalisSvc`。`仅前台` 与保活仍需要 UI 托盘。
- **i18n**：中英切换；静态界面（导航/设置/悬浮窗/进程/检查器/规则/性能/事件/总览）已完成英文翻译，常见服务回执与通知在 UI 边界映射；极少数服务端错误消息仍为中文。
- **电源叠加 / Gaming Mode**：最大性能叠加不改用户电源计划；前台游戏匹配时自动开启。
- 改优先级（6 档，实时档禁用）与亲和性（处理器组 + 逻辑核掩码），通过命名管道交给服务执行。
- **进程快捷菜单**：右键进程行提供优先级、挂起/恢复、效率模式、钉住为规则、复制路径；同时屏蔽 WebView 默认右键菜单。
- **设置页滚动**：小窗口下设置页可滚动，避免底部配置和更新区被 flex 压缩裁切。
- **规则引擎**：按进程名/路径（`*` `?` 通配）匹配，自动设置优先级与亲和性；进程启动时应用，支持影响面预览、启停、立即应用、删除，以及从检查器一键「钉住为规则」。
- **电源计划 / 性能模式**：枚举平衡/高性能/节能并切换当前系统方案；托盘可一键切换。
- **ProBalance**：高负载时把持续吃 CPU 的后台普通进程降到「低于正常」，负载回落后恢复原值；不碰前台与系统关键进程。
- **智能内存整理**：按工作集阈值 `EmptyWorkingSet`，支持手动与可选自动间隔。
- **托盘与自启动**：关闭主窗口收进托盘；托盘菜单显示/性能模式/悬浮窗/退出；HKCU 启动项以 `--tray` 仅托盘启动。
- **整体占用**：总览与性能页显示 CPU/内存百分比、总量；悬浮窗同步显示。
- **透明悬浮窗**：紧凑透明胶囊，置顶、跳过任务栏，显示 CPU/MEM/GPU/前台进程与 FPS；GPU 通过 PDH GPU Engine 计数器采样，无需管理员。设置里可切换“悬浮窗可拖动”开关：开启后拖动并保存位置，关闭后鼠标穿透；位置、开关状态和是否显示都会在下次启动恢复。FPS 由第一方 ETW（DxgKrnl Present）统计，服务以 SYSTEM 运行时生效。
- **操作账本（SQLite）**：前值/后值/来源/结果写入 `%LOCALAPPDATA%\Aequalis\aequalis.db`，服务重启后重新载入；规则来源 `rule:<id>`、ProBalance 来源 `probalance`。
- **撤销**：事件页、状态条、`Ctrl+Z` 三处入口；撤销前校验当前值，冲突时拒绝而不是盲目写回。
- **漂移检测**：进程优先级/亲和性被外部改动后，进程表标记「外部修改」，检查器显示同一状态。
- **管道鉴权**：只接受 `aequalis.exe` 客户端，并校验客户端与服务用户一致（SYSTEM 服务放行任意交互用户）。
- **服务化入口**：`--service` 走 SCM 分发器；`install-service.ps1` / `uninstall-service.ps1` 安装、失败重启、卸载。
- **ETW**：`Microsoft-Windows-Kernel-Process` 实时会话唤醒采样；无管理员权限时明确降级到 1 Hz 并打印原因。
- 服务不可用时自动退回本地采样；状态条如实显示 `service` / `local` / `preview`。
- 拓扑识别：CPU Sets + EfficiencyClass，区分 P/E 核与 SMT 兄弟；覆盖 Thread Director 警告。
- 失败原因可见：拒绝访问、系统关键、参数错误都映射成中文回执，不吞错误。
- 导出当前快照为 JSON。
- WebView2 CDP 端到端脚本：`scripts/e2e-ui.mjs`、`scripts/e2e-ledger.mjs`、`scripts/e2e-undo-key.mjs`（应用需以 `--remote-debugging-port=9222` 启动）。

![规则页](design/app-rules.png)

![性能页](design/app-performance.png)

![悬浮窗（紧凑透明布局；当前普通用户模式下 FPS 显示 —，实机 ETW FPS 需服务以 SYSTEM 运行）](design/overlay-compact.png)

详细记录：[M0 QA](docs/QA-M0.md) · [M1 QA](docs/QA-M1.md) · [M2 QA](docs/QA-M2.md) · [M3 QA](docs/QA-M3.md) · [M4 QA](docs/QA-M4.md)。

| 文档 | 内容 |
| --- | --- |
| [使用手册](docs/USER-MANUAL.md) | 带截图的安装、进程、规则、性能、事件、设置、历史和故障排查 |
| [功能验证记录](docs/VERIFICATION.md) | 已验证/部分验证/未验证矩阵、实测记录与边界 |
| [产品需求（PRD）](docs/00-product-brief.md) | 定位、用户、竞品、1.0 范围、成功指标、风险 |
| [技术选型](docs/01-technology-selection.md) | Tauri 2 + React + Rust + 独立服务；Windows 能力矩阵 |
| [系统架构](docs/02-architecture.md) | 进程模型、数据模型、IPC、ProBalance、安全、测试 |
| [UI 设计规范](docs/03-ui-design.md) | 品牌、信息架构、页面规格、组件、状态、可访问性 |
| [里程碑规划](docs/04-roadmap.md) | M0–M6、日期、验收门槛、风险登记 |
| [竞品解剖](docs/05-competitive-teardown.md) | Process Lasso 19.x 的机制、参数、API 面与结构性缺陷 |
| [M0 QA](docs/QA-M0.md) | 采样/写入链路、实测指标、缺陷与门禁差距 |
| [M1 QA](docs/QA-M1.md) | 账本、撤销、`Ctrl+Z`、采样开销与端到端验证 |
| [M2 QA](docs/QA-M2.md) | SQLite、漂移检测、管道鉴权、SCM 入口、ETW 降级 |
| [M3 QA](docs/QA-M3.md) | 规则对象、匹配、启动时应用、影响面预览、钉住规则 |
| [M4 QA](docs/QA-M4.md) | 电源计划、ProBalance、内存整理、托盘/自启动、悬浮窗 |
| [M5 QA](docs/QA-M5.md) | 规则条件/冲突/导入导出、ProBalance v2、CPU/实例上限、电源叠加 |
| [M6 QA](docs/QA-M6.md) | 命令行/发布者匹配、Watchdog、条件回滚、静态冲突、CPU 上限规则 |
| [M7 QA](docs/QA-M7.md) | Efficiency Mode、I/O 优先级、内存优先级、账本/撤销 |
| [M8 QA](docs/QA-M8.md) | CPU Sets 软亲和、保持唤醒 |
| [M9 QA](docs/QA-M9.md) | 挂起/恢复、GPU 优先级/适配器偏好、线程级控制、定时器精度 |
| [差距清单](docs/06-gap-vs-processlasso.md) | 对照 Process Lasso 的支持/部分支持/未支持功能 |
| [启用 FPS](docs/enable-fps.md) | 为什么需要管理员/SYSTEM、安装服务、验证与回退 |
| [发布与启动](docs/QA-packaging.md) | GUI 子系统、无控制台、内嵌前端与发布脚本 |
| [安装器](release/Aequalis_0.1.2_x64-setup.exe) | NSIS 安装包（app + service 同目录，含 updater 资源） |
| [GitHub release v0.1.2](https://github.com/Majiko-Z/aequalis/releases/tag/v0.1.2) | 已发布安装器、updater 签名和 latest.json；0.1.1 → 0.1.2 自动更新已实测 |
| [更新清单脚本](scripts/build-update-manifest.ps1) | 生成无 BOM 的 latest.json（用于 GitHub release） |
| [ADR-0001](docs/adr/0001-service-architecture.md) | 服务宿主 + 业务进程 |
| [ADR-0002](docs/adr/0002-sampling-and-events.md) | 采样与事件策略 |
| [ADR-0003](docs/adr/0003-affinity-vs-cpu-sets.md) | 亲和性 vs CPU Sets |

设计资产：

- 可交互概念稿：[design/ui-concept.html](design/ui-concept.html)
- 设计令牌：[design/tokens.css](design/tokens.css)
- 徽记：[design/logo.svg](design/logo.svg)

---

## 怎么跑

### 直接运行发布构建（无控制台、不依赖 Vite）

```powershell
# 1) 构建（release 必须带 custom-protocol 才会内嵌前端）
cargo build --release -p aequalis --features custom-protocol
$env:CARGO_TARGET_DIR = "C:\aequalis-target"
cargo build --release -p aequalis-svc
Remove-Item Env:CARGO_TARGET_DIR

# 2) 发布到 .\release 与 %LOCALAPPDATA%\Aequalis\app
#    会先停止正在运行的应用/服务，避免文件被占用
.\scripts\publish-local.ps1

# 3) 启动：服务隐藏、应用 GUI，不会出现黑色控制台
.\scripts\run.ps1
```

两个发布二进制都是 **GUI 子系统**；服务日志在 `%LOCALAPPDATA%\Aequalis\svc.log`。详见 [发布与无控制台启动](docs/QA-packaging.md)。

- 关闭主窗口只会收进托盘，真正退出用托盘菜单「退出」。
- 「设置」里可开启开机自启动：写入 HKCU 启动项并带 `--tray`，登录后只显示托盘。
- 「设置」里可开启悬浮窗：半透明、置顶、鼠标穿透。FPS 通过第一方 ETW 统计，需要把服务安装为 Windows 服务（管理员/SYSTEM）；普通用户运行服务时显示 `—`。启用步骤见 [启用 FPS](docs/enable-fps.md)。
- 「性能」页可切换电源计划、开关 ProBalance、执行内存整理。

### 开发模式

```powershell
npm install

# 终端 1：采样服务（debug 构建保留控制台输出）
cargo run -p aequalis-svc

# 终端 2：Vite + Tauri
npm run tauri:dev
```

不启动服务也能用：应用会退回本地采样，只能管理当前用户的进程。

安装为 Windows 服务（需要**管理员**终端；服务以 LocalSystem 运行，才能在登录前生效、访问 ETW/提权进程，并启用第一方 FPS 统计）：

```powershell
.\scripts\install-service.ps1 -StartNow
# 卸载
.\scripts\uninstall-service.ps1
```

安装包（当前未签名；提供证书后可签名）：

```powershell
# 只用已存在的发布证书
$env:AEQUALIS_CERT_THUMBPRINT = "<thumbprint>"
.\scripts\build-installer.ps1 -Sign

# 或临时导入 PFX（签名后脚本会删除临时证书）
.\scripts\sign-release.ps1 -PfxPath "C:\path\aequalis.pfx" -PfxPassword "<password>"

# 时间戳服务器不可达时
.\scripts\sign-release.ps1 -PfxPath "C:\path\aequalis.pfx" -PfxPassword "<password>" -NoTimestamp
```

# 直接构建
npm run tauri:build -- --bundles nsis
```

NSIS 安装器实测记录见 [QA-M9](docs/QA-M9.md)：静默安装到 `C:\Program Files\Aequalis`，应用与服务均为 GUI 子系统，卸载返回 0 并清理安装目录与卸载注册表项。

> **路径含中文时**：bundled SQLite 的 MSVC 编译会报 `D8050`。把构建目录指到纯 ASCII 路径即可：
> ```powershell
> $env:CARGO_TARGET_DIR = "C:\aequalis-target"
> cargo build -p aequalis-svc
> ```

---

## 产品一句话

> 它不承诺"让电脑变快"，它承诺**让每一次调度决定都可见、可解释、可撤回**。

1.0 的验收标准：一个没用过这类工具的人，能在 3 分钟内给游戏绑定"只用 P 核 + 高于正常优先级"，重启后规则仍生效，并且随时能一键全部还原。

---

## 技术路线（一句话版）

```text
Tauri 2 (React 19 + TS)  ──命名管道──▶  aequalis-svc (Rust, LocalSystem)
        UI 只读                        采样 / 规则 / 执行 / 账本
                                              │
                                  NtQuerySystemInformation + ETW
                                  SetProcess* / CPU Sets / Job / Power
                                              │
                                         SQLite (ProgramData)
```

- 全用户态，不加载驱动。
- 规则对象化（一个应用一条规则），不是"按动作分表"。
- 每次写操作预写账本 → 可撤销、可崩溃恢复。
- 服务用最小命令面 + 管道鉴权 + 目标进程所有权校验。

---

## 里程碑（概览）| 里程碑 | 日期 | 结果 |
| --- | --- | --- |
| M0 | 2026-11-27 → 12-11 | 壳 + 服务 + IPC + 采样跑通，8 个假设有结论 |
| M1 | 12-12 → 2027-01-08 | 2000 进程实时台账、搜索、检查器 |
| M2 | 01-09 → 02-04 | 六类调度属性写入 + 撤销 + 漂移检测 |
| M3 | 02-15 → 03-14 | 规则引擎、模拟、冲突检测、导入导出 |
| M4 | 03-15 → 04-11 | ProBalance、响应性、电源/性能模式 |
| M5 | 04-12 → 05-09 | 历史曲线、诊断包、首启向导、Beta |
| M6 | 05-10 → 05-30 | 安装/升级/签名/安全审查，1.0 |

详见 [里程碑规划](docs/04-roadmap.md)。

---

## 下一步（M0 第一周）

1. `pnpm create tauri-app aequalis --template react-ts`，接入本仓库 `design/tokens.css` 与三栏壳。
2. `cargo new --lib crates/aequalis-{core,win,ipc,store}`，`cargo new crates/aequalis-{svc,host}`，建立 workspace 与 CI。
3. 先写 `aequalis-win` 的**只读**能力：进程快照、CPU 差分、拓扑（P/E、SMT、组）、响应性探针。
4. 再写 `aequalis-svc` 的最小管道服务与 `svc.status`，用 PowerShell 客户端验证鉴权。
5. 最后才接 UI：进程表接真实快照，检查器只读；写操作留给 M2。
6. 用 30 个真实进程跑一遍"优先级/亲和性可写性矩阵"，把失败原因记进 `docs/QA-M0.md`。

---

## 待你拍板

| # | 决策 | 建议 |
| --- | --- | --- |
| D1 | 产品名「衡境 · Aequalis」 | 可换；发布前需商标检索 |
| D2 | Tauri 2 + Rust 技术栈 | 采纳（复用聆境经验） |
| D3 | 1.0 是否含后台服务 | 必须含，否则无法开机生效 |
| D4 | CPU 限速是否进 1.0 | 实验性进入，默认关闭 |

---

## 法律边界

- 不复制 Process Lasso 的代码、界面、图标、文案、语言资源；不绕过其许可。
- 竞品分析仅基于安装物、配置文件、日志与二进制可打印字符串，结论用于确认技术路线。
- 仅使用公开文档化 API；未文档化 API 需 ADR 特批并提供回退。
