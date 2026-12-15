# 衡境 · Aequalis — 技术选型

| 项目 | 内容 |
| --- | --- |
| 文档版本 | v0.1（规划基线） |
| 日期 | 2026-11-26 |
| 状态 | 已决策；M0 原型后复审 |
| 关联 | [PRD](00-product-brief.md) · [架构](02-architecture.md) · [竞品解剖](05-competitive-teardown.md) · [ADR](adr/) |

---

## 1. 结论先行

**Tauri 2（Rust）+ React 19 / TypeScript + 独立 Windows 服务（Rust）**，与聆境共享设计系统与工程习惯，但**不复用其音频代码**。

| 层 | 选择 | 决策理由 |
| --- | --- | --- |
| 桌面壳 | **Tauri 2** | 安装包小、常驻内存低；Rust 侧可直接调用 Win32；与聆境同一套壳与打包链路 |
| 前端 | **React 19 + TypeScript + Vite + Tailwind 4 + Radix primitives** | 虚拟化大表格、命令面板、检查器这类交互用 Web 技术迭代最快 |
| 图表 | **uPlot（时序）+ Canvas 自绘（迷你曲线/热力）** | uPlot ~40 KB，10 万点仍流畅；不引入 ECharts 级别体积 |
| 表格 | **自研虚拟列表 + 固定列**（参考聆境 M2.3 的实现经验） | 500–2000 行、每秒刷新；避免重型表格库的受控渲染开销 |
| 核心引擎 | **Rust + `windows` crate（Win32/NT）** | 直接控制进程句柄、处理器组、CPU Sets、Job、电源 API |
| 后台服务 | **Rust + `windows-service` + 自有服务宿主** | 以 LocalSystem 常驻，开机即生效；可独立运行调试 |
| 存储 | **SQLite（rusqlite，WAL）** | 单机事务可靠；规则/事件/历史三张主表；迁移可控 |
| IPC | **命名管道（ACL 限制）+ 长度前缀 MessagePack** | 有认证、有边界、易审计；不用共享内存裸传结构体 |
| 安装 | **NSIS（per-machine，含服务注册）+ 代码签名** | 服务需要管理员；一次 UAC 完成安装与服务注册 |
| 测试 | **cargo-nextest + insta + proptest；Vitest；Playwright（Edge）** | 规则匹配与亲和性掩码适合属性测试；UI 用真浏览器回归 |

**核心边界**：

- 目标系统 **Windows 10 22H2 x64（Build 19045）及以上**；Windows 11 22H2+ 为主力验证平台。
- 全用户态实现，**不加载内核驱动**；不使用未文档化 API 作为唯一路径。
- 服务是可选组件：未安装服务时进入"便携模式"（仅能管理当前用户、不能开机生效）。

---

## 2. 选型约束与权重

| 约束 | 含义 | 对选型的实际影响 |
| --- | --- | --- |
| 常驻开销 | 24×7 在后台，用户会盯着任务管理器 | 服务 p95 < 1% 单核、RSS < 100 MB；排除 Electron |
| 实时性 | 进程启动后 300ms 内应用规则 | 需要 ETW 或高频采样；Rust 无 GC，延迟可控 |
| 权限模型 | 要动别人的进程，必须提权 | 必须有一个 SYSTEM 服务；GUI 保持中完整性 |
| UI 上限 | 表格 + 图表 + 检查器 + 命令面板 | Web 前端优势明显 |
| 可维护性 | 单人/小团队长期维护 | 单一语言后端（Rust）+ 单一前端语言（TS），边界清晰 |
| 安全 | 特权服务是最大攻击面 | 最小命令面、严格 schema、审计、签名 |
| 交付 | 安装包小、可签名、可升级 | Tauri NSIS + 独立服务二进制 |

评分权重：**系统控制力 25%、性能与体积 20%、UI 表现 20%、开发效率 15%、安全/权限 10%、生态 10%**。

---

## 3. 候选方案对比

| 方案 | 控制力 | 性能/体积 | UI | 开发效率 | 安全/权限 | 生态 | 加权 |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **Tauri 2 + React + Rust** | 5 | 5 | 5 | 3.5 | 4 | 4 | **4.55** |
| .NET 8 + WinUI 3 + C# | 4.5 | 3.5 | 3.5 | 5 | 4 | 4.5 | 4.15 |
| C++ + Qt 6 | 5 | 4.5 | 3 | 2 | 4 | 3.5 | 3.80 |
| C# + Avalonia | 4.5 | 4 | 3.5 | 4.5 | 4 | 3.5 | 4.00 |
| Electron + Node 原生插件 | 3.5 | 1.5 | 5 | 4.5 | 2.5 | 4 | 3.45 |
| Flutter Desktop | 2.5 | 3.5 | 4 | 3 | 3 | 2.5 | 3.15 |

### 3.1 Tauri 2 + React + Rust（选择）

**优势**

- Rust 侧用 `windows` crate 直接覆盖 `NtQuerySystemInformation`、`SetProcessInformation`、CPU Sets、Job、电源 API；无托管运行时抖动。
- 前端可复用聆境的设计令牌、壳层、命令面板、虚拟列表与截图回归脚本，**UI 起点不是零**。
- 安装包预计 8–14 MB（不含 WebView2 运行时）；服务二进制 3–5 MB。
- Tauri 的能力模型（capability/permission）天然适合"前端不能直接调系统"的架构：所有写操作必须经 Rust 命令层。

**代价与应对**

- 双语言协作成本：用 `tauri-specta` 生成 TS 类型，IPC 契约单一来源。
- WebView2 仍是额外进程（~100–150 MB），但只在窗口可见时活跃；隐藏到托盘后 WebView 可被挂起。
- Rust 的 Win32 错误处理冗长：统一 `Win32Error` 包装 + `thiserror`，并保留 `GetLastError` 原文。

### 3.2 .NET 8 + WinUI 3 / WPF（次优）

C# 的 P/Invoke 生态成熟，`System.Diagnostics.Process` 覆盖基础场景，服务用 `Microsoft.Extensions.Hosting.WindowsServices` 很省事。未选原因：

- WinUI 3 的自绘表格/虚拟化/主题定制成本高；WPF 视觉现代化成本高，难以达到聆境级质感。
- 自包含发布 60–100 MB，与"轻"的目标冲突（框架依赖则可，但用户体验差）。
- 深水区（处理器组、CPU Sets、Job 嵌套、ETW）仍需大量 P/Invoke，C# 的优势被抵消。

> 如果由更熟 C# 的团队接手，这是最合理的备选；架构可以一对一映射（服务 + IPC + SQLite + 规则引擎）。

### 3.3 C++ + Qt 6（不选）

控制力最好，但 UI 迭代、可访问性、设计还原成本过高；单人项目不划算。

### 3.4 Electron（不选）

UI 生态最好，但常驻内存与安装体积直接违背产品前提；且仍需原生插件做 Win32。

### 3.5 Flutter（不选）

表格/图表/桌面集成都要自建；Windows 系统集成生态薄。

---

## 4. 后端技术栈

| 关注点 | 选择 | 说明 |
| --- | --- | --- |
| Win32 绑定 | `windows` crate（`Win32_System_Threading`、`System_ProcessStatus`、`System_Power`、`System_JobObjects`、`System_Performance`、`System_EventTrace`） | 只开必需 feature，控制编译时间与体积 |
| 服务 | `windows-service` + 自有 `srvstub` 风格宿主 | 服务宿主极薄；业务进程可 `/manual` 运行 |
| 异步 | **std 线程 + 有界通道**（不用 tokio 做主循环） | 采样是固定节拍任务，async 反而增加抖动与依赖 |
| IPC 序列化 | `rmp-serde`（MessagePack）+ 长度前缀帧 | 体积小、解析快；schema 用 `serde` + `deny_unknown_fields` |
| 存储 | `rusqlite`（bundled） + `refinery` 或自写迁移 | 单写者（服务），UI 只通过 IPC 查询 |
| 日志 | `tracing` + 本地滚动文件（JSONL）+ 事件表 | 诊断日志与用户可见事件分离 |
| 时间 | `windows` 的 QPC + `chrono` 仅用于展示 | 采样与迟滞判定用单调时钟 |
| 错误 | `thiserror` + `Win32Error(u32)` | 保留原始错误码，UI 可映射成人话 |
| 测试 | `cargo-nextest`、`insta`（快照）、`proptest`（掩码/规则匹配） | 关键算法属性测试 |
| 基准 | `criterion`（采样、规则匹配、序列化） | 守住性能预算 |

**不引入**：tokio 全功能、ORM（sqlx/diesel）、GUI 原生控件、任何需要管理员权限的第三方驱动。

---

## 5. 前端技术栈

| 关注点 | 选择 | 说明 |
| --- | --- | --- |
| 框架 | React 19 + TypeScript 5.9（strict） | 与聆境一致 |
| 构建 | Vite 8 | 与聆境一致，构建快 |
| 样式 | Tailwind 4 + CSS 变量（`design/tokens.css`） | 令牌单一来源 |
| 基础组件 | Radix primitives（dialog/menu/tooltip/switch/select） | 可访问性由 primitives 兜底，不引整套 UI 框架 |
| 虚拟列表 | 自研（固定行高 + 区间渲染） | 参考聆境 M2.3 经验；5000 行滚动 60fps |
| 时序图 | uPlot | 小、快、Canvas 渲染 |
| 状态 | `useSyncExternalStore` 自建 store + 选择器 | 避免全树重渲染；不引 Redux |
| 数据层 | 单一 `bridge.ts` 封装 IPC，Zod 校验返回值 | 前端永不直接信任数值 |
| 测试 | Vitest + Testing Library；Playwright（Edge）做视觉与缩放回归 | 复用聆境的 `zoom-check` 思路 |

---

## 6. Windows 能力矩阵与门控

| 能力 | 最低版本 | 探测方式 | 门控策略 |
| --- | --- | --- | --- |
| 优先级类（6 档） | Win7+ | 直接调用 | 全量开放；实时档需二次确认 + 服务权限 |
| 亲和性（单处理器组） | Win7+ | `GetActiveProcessorGroupCount` | 全量开放 |
| 亲和性（跨组 / >64 逻辑核） | Win10+ | 组数 > 1 | 按组编辑；跨组"扩展"1.1 再评估 |
| CPU Sets | Win10 | `GetSystemCpuSetInformation` 是否可用 | 可用则显示；缺失则隐藏并解释 |
| 能效模式（EcoQoS） | Win10 1709+ | `SetProcessInformation(ProcessPowerThrottling)` 试调用 | Win10 上标注"效果取决于硬件"；Win11 正常展示 |
| 内存优先级 | Win8+ | 试调用 | 高级面板 |
| I/O 优先级 | 未文档化 | 试调用 `NtSetInformationProcess(ProcessIoPriority)` | **实验性**，失败静默回退并标注"此系统不支持" |
| Job CPU 硬上限 | Win8+ | 试创建 Job 并查询 | 实验性，默认关闭；检测到反作弊/启动器时拒绝 |
| 电源 overlay 切换 | Win10 1809+ | `PowerGetActualOverlayScheme` | 可用则用 overlay；否则回退切计划的等效实现 |
| 电源计划切换 | Win7+ | `PowerSetActiveScheme` | 全量；恢复原计划 |
| 保持唤醒 | Win7+ | `SetThreadExecutionState` | 全量 |
| ETW 进程事件 | Win10+ | `StartTraceW` + provider 探测 | 不可用则降级为 500ms 轮询 |
| 处理器拓扑（P/E、SMT、NUMA） | Win10+ | `GetLogicalProcessorInformationEx` + CPU Set `EfficiencyClass` | 决定亲和性 UI 的分组与警告 |
| 其他用户 / 提权进程 | 需服务 | `OpenProcess` 返回 `ERROR_ACCESS_DENIED` | 显示"需要后台服务"或"受保护进程"，不静默失败 |

> **门控原则**（沿用聆境）：入口不消失；不可用时说明"最低版本 / 当前版本 / 替代路径"。

---

## 7. 打包、签名与更新

- **安装**：NSIS per-machine；安装时一次 UAC 完成：写 `Program Files`、注册服务（`sc create` 或 `CreateServiceW`）、写 `ProgramData` 初始配置、注册卸载信息。
- **服务配置**：`SERVICE_AUTO_START`（延迟启动可选项）、`FailureActions` 三次重启、`SERVICE_CONFIG_DELAYED_AUTO_START_INFO`。
- **签名**：主程序、服务、卸载器、安装包全部签名；推荐 Azure Trusted Signing（成本低于 EV 证书，2025 年后被 SmartScreen 逐步接受）或 OV 证书 + 积累信誉。
- **更新**：内置"检查更新"默认开启但**不自动下载**（下载需用户确认）；升级服务需停服 → 替换 → 迁移数据库 → 启动；失败自动回滚旧版本。
- **卸载**：停止并删除服务（先还原所有受管进程）→ 询问是否保留规则/历史（默认保留 30 天？不，默认删除但先导出提示）→ 删除文件。
- **体积预算**：安装包 ≤ 15 MB；安装后 ≤ 60 MB（含服务与资源）。

---

## 8. 开发工具链

```text
Rust stable (1.8x) + cargo workspace
  crates: aequalis-core, aequalis-win, aequalis-ipc, aequalis-svc, aequalis-ui(src-tauri)
Node 22 + pnpm
  scripts: dev / build / test / check / ui:shot / ui:zoom / sbom
CI: fmt + clippy -D warnings + nextest + vitest + tsc + vite build + 体积记录
```

- **CI 矩阵**：`windows-2022`（Win10 语义无法在 CI 复现，真机测试单独做）；单测不依赖真实进程，用注入的 `SystemProbe` trait。
- **真机矩阵**：Win10 22H2、Win11 23H2/24H2/25H2；Intel 混合架构；AMD 双 CCD；≥64 逻辑核工作站（处理器组）。
- **静态检查**：`cargo-deny`（许可证/漏洞）、`cargo-audit`；前端 `eslint` + `tsc --noEmit`。
- **SBOM**：`cargo sbom` / `cyclonedx`，随发布产出。

---

## 9. 技术风险与 M0 必须验证的假设

| # | 假设 | 验证方式 | 不成立时的退路 |
| --- | --- | --- | --- |
| H1 | 服务能在 300ms 内对 ETW 进程启动事件做出反应并应用规则 | M0 写 PoC：启动 100 次记事本/浏览器，测量 | 降级为 250ms 轮询；接受 1s 内生效 |
| H2 | 1 Hz 采样 500 进程 + 每 3s 评估规则，服务 CPU < 1% | 负载仪 + 内置指标 | 降低采样频率、按需采样（只对受管进程高频） |
| H3 | CPU Sets 与亲和性在不同拓扑下都能正确读写 | 三台真机 | 只暴露亲和性，CPU Sets 降级为只读 |
| H4 | 提权进程/服务进程的优先级修改在 90% 场景成功 | 对 30 个常见进程批量测试 | 明确"拒绝访问"清单，UI 如实展示 |
| H5 | Job 硬上限不会破坏 Chrome/Steam/游戏启动 | 5 个应用 + 3 款游戏 | 保持实验性并默认关闭，或 1.1 再上 |
| H6 | 反作弊不会因 OpenProcess + 调度属性而误判 | 3–5 款带 EAC/BattlEye 的游戏实测 | 提供"游戏进程保护"默认跳过 + 白名单 |
| H7 | Tauri WebView 在 500 行/秒刷新下不掉帧 | M1 性能测试 | 降到 2 Hz UI 刷新 + 增量 diff |
| H8 | 安装/卸载/升级服务在无网络、无重启条件下可重复 | 10 次安装-卸载循环 | 提供修复模式与手动 `sc` 脚本 |

---

## 10. 决策清单

| 编号 | 决策 | 状态 |
| --- | --- | --- |
| D2 | Tauri 2 + React + Rust + 独立服务 | 采纳（待你确认） |
| D3 | 1.0 含后台服务 | 建议采纳，M2 前必须定 |
| D4 | CPU 限速实验性进入 1.0 | 建议采纳 |
| D6 | SQLite 而非 INI/JSON 作为主存储 | 采纳 |
| D7 | 命名管道而非共享内存做 IPC | 采纳 |
| D8 | 服务宿主与业务进程分离（学 `srvstub` 模式） | 采纳 |

对应 ADR：[0001 服务化架构](adr/0001-service-architecture.md) · [0002 采样与事件](adr/0002-sampling-and-events.md) · [0003 亲和性与 CPU Sets](adr/0003-affinity-vs-cpu-sets.md)。
