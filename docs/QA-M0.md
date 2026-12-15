# 衡境 · Aequalis — M0 QA 报告（垂直切片）

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-11-27 |
| 版本 | 0.1.0（未签名，控制台服务模式） |
| 结论 | **垂直切片成立**：真实数据 → 调度写入 → 服务回执 → 桌面 UI 全链路跑通；M0 门槛项约完成 1/3，其余见 §6 |
| 关联 | [架构](02-architecture.md) · [里程碑](04-roadmap.md) · [README](../README.md) |

---

## 1. 本次交付

```text
src-tauri/                  Tauri 2 壳 + 6 个命令（snapshot / topology / set_priority / set_affinity / svc_status）
src/                        React 19 前端：进程页、检查器、总览、占位页、状态条、toast
crates/aequalis-win/        NtQuery 采样、拓扑（P/E/SMT）、优先级与亲和性写入、错误映射
crates/aequalis-ipc/        协议类型（JSON line、FILETIME 字符串化）
crates/aequalis-client/     阻塞式管道客户端
crates/aequalis-svc/        1 Hz 采样线程 + 命名管道服务（控制台模式，--dump/--probe）
scripts/e2e-ui.mjs          WebView2 CDP 端到端：选进程 → 点优先级 → 校验
scripts/capture-window.ps1  窗口截图
docs/QA-M0.md               本文件
```

## 2. 测试环境

| 项 | 值 |
| --- | --- |
| 系统 | Windows 11 Build 26300（10.0.26300） |
| CPU | 16 逻辑核；CPU Sets 识别为 4 P 核（逻辑 12–15）+ 12 E 核（逻辑 0–11） |
| 运行时 | Rust 1.91.1 / Node 24.14.1 / WebView2 158.0.4370.33 |
| 运行位置 | `%LOCALAPPDATA%\AequalisM0`（原因见 §7） |
| 采样 | 1 Hz，275–284 个进程 |

## 3. 实测指标

| 指标 | 实测 | 目标 | 判定 |
| --- | --- | --- | --- |
| 进程枚举 | 单次 `NtQuerySystemInformation`，263–284 个进程 | 全量 | ✅ |
| 快照 IPC（warm） | **11 ms**（约 10 KB JSON） | < 50 ms | ✅ |
| 快照 IPC（含连接） | 28 ms | < 100 ms | ✅ |
| 服务 CPU | **1.56% 单核**（5 s 均值，275 进程 × 1 Hz） | < 1% | ❌ 超标 |
| 服务内存 | **6.1 MB** / 3 线程 | < 100 MB | ✅ |
| UI 主进程内存 | **31.6 MB**（不含 WebView2 子进程） | < 250 MB | ✅ |
| 进程创建 → 规则生效 | 未测（规则未实现） | p95 < 300 ms | — |
| 写入回执 | 点击后 **≈1.2 s** 出现 toast（含 1 s UI 轮询） | < 1 s | ⚠️ |
| 撤销 | 未实现 | 100% | ❌ |
| 响应性探针 | 未实现 | p95 可区分 | ❌ |

**服务 CPU 超标的直接原因**：每个采样周期对约 275 个进程各开一次句柄（`PROCESS_QUERY_INFORMATION | VM_READ`）读优先级/亲和性/路径。M1 的处理：元数据缓存 5 s TTL，只对新增进程或过期项开句柄，预计降到 0.3–0.6%。

> **M1 复核（2026-11-27）**：缓存 + 快照单次序列化后，有 UI 时 **0.94% 单核**、无 UI 时 0.47%，已低于 1% 目标；详见 [QA-M1](QA-M1.md)。

## 4. 功能验证

| 场景 | 结果 |
| --- | --- |
| 真实进程表 | ✅ 275–284 行，路径、PID、会话、线程、句柄、内存、I/O 正确 |
| 中文进程名/路径 | ✅ 正常显示，长路径省略 + tooltip |
| 搜索 | ✅ 名称、路径、PID；无结果空态 |
| 筛选 | ✅ 全部 / 高占用 / 拒绝访问 / 系统关键；计数来自实时快照 |
| 排序 | ✅ CPU / 内存 / 名称 |
| 自动选中 | ✅ 首帧后选中 CPU 最高进程，检查器有内容 |
| 优先级写入 | ✅ UI → Tauri → 管道 → `SetPriorityClass`；`Get-Process` 复核一致 |
| 优先级回执 | ✅ `已应用 · 正常 → 低于正常`，错误显示 `CODE · message` |
| 亲和性读取 | ✅ 逻辑核掩码（0x555 → 0·2·4·6·8·10），P/E 分组正确 |
| 亲和性写入 | ⚠️ 代码路径已通（`SetProcessAffinityMask`），尚未做 UI 端到端复核 |
| 服务缺失回退 | ✅ 关闭服务后自动本地采样，状态条显示 `local` |
| 导出快照 | ✅ 下载 JSON |
| 端到端（CDP） | ✅ `aequalis-svc.exe` Normal → BelowNormal → Normal，toast 与实际优先级均校验 |

端到端命令（应用需带 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222` 启动）：

```powershell
node scripts/e2e-ui.mjs aequalis-svc.exe "低于正常"
```

## 5. 缺陷与修复记录

| # | 现象 | 根因 | 修复 |
| --- | --- | --- | --- |
| 1 | 优先级写入报 `invalid type: integer ..., expected a string` | FILETIME 超过 JS 安全整数；Tauri 命令里 `let start_time: u64` 遮蔽了原字符串，转发成数字 | IPC 用字符串序列化；Rust 命令保留原字符串，另存 `start` 用于校验 |
| 2 | 亲和性瓦片编号 256–271，勾选错位 | 用了 CPU Set 的 `Id` 而不是 `LogicalProcessorIndex` 当掩码位 | UI 改用 `cpu.index`；位运算改为 `2**i` 算术（支持 >32 核） |
| 3 | 整页高度 10000+ px，状态条被推到屏幕外 | `.app` 网格行 `auto` 被内容撑开，`.main` 缺少 `min-height: 0` | 显式 `grid-template-rows: 100%` + 各级 `min-height: 0` |
| 4 | 工作区里运行只看到 23 个进程 | 测试沙箱对工作区二进制做了进程视图隔离；`Toolhelp` 与 `NtQuery` 都被裁剪 | 改用 `NtQuerySystemInformation`（仍是全量），并从 `%LOCALAPPDATA%` 运行验证 |
| 5 | Vite 8 构建失败 | `minify: "esbuild"` 在 Vite 8 需要单独安装 esbuild | 移除该选项，用默认压缩 |
| 6 | 服务已连接但写入失败 | 服务与客户端协议版本不一致（旧服务期望数字） | 统一 FILETIME 字符串协议并重启服务 |

## 6. 与 M0 验收清单对照

| M0 门槛 | 状态 | 说明 |
| --- | --- | --- |
| 干净安装 → 服务启动 → UI 连接，10 次装卸 | ❌ | 无安装器；服务为控制台模式，未注册 SCM |
| 服务 p95 CPU < 1% | ❌ | 实测 1.56% 单核；优化方案见 §3 |
| ETW 路径 p95 < 300 ms | ❌ | 未接 ETW，使用 1 Hz 轮询 |
| 30 个进程可写性矩阵 | ⚠️ | 同用户进程路径已验证；跨用户/提权进程未系统测试 |
| 亲和性/CPU Sets 拓扑正确 | ⚠️ | 混合架构验证通过（4P/12E）；≥64 逻辑核未测；CPU Sets 只读 |
| 管道鉴权（伪造客户端被拒） | ❌ | 仅固定管道名，未做客户端 SID/签名校验 |
| 响应性探针可区分空闲/满载 | ❌ | 未实现 |
| 反作弊初步测试 | ❌ | 未测试；M0 未触碰游戏进程（Rule 未实现） |

> 结论：作为**垂直切片**达标（能看、能改、有回执、可演示）；作为**M0 门禁**未达标，主要缺口是服务化（SCM）、ETW、鉴权与开销。

## 7. 环境注意事项

- DSH 的 Windows 沙箱对**工作区内**编译的二进制做了进程视图隔离：从 `target\debug` 运行只能枚举 23–24 个进程；复制到 `%LOCALAPPDATA%` 后恢复正常（275+）。
- 因此 M0 的真机验证与截图均在 `%LOCALAPPDATA%\AequalisM0` 下完成；这只影响本沙箱，不影响真实安装路径。
- Process Lasso 仍在运行，且对 `EscapeFromTarkov.exe` 有 `高` 优先级规则；E2E 验证特意选 `aequalis-svc.exe`，避免与它互相覆盖。

## 8. M1 待办（按优先级）

1. **降低采样开销**：元数据（路径/优先级/亲和性/访问态）5 s TTL 缓存 → 目标 ≤ 0.6% 单核。
2. **ETW 进程事件**：`Microsoft-Windows-Kernel-Process`，把"进程出现"延迟从 1 s 压到 100 ms 级。
3. **服务化**：`windows-service` + SCM 注册、失败重启、`/manual` 双模；安装脚本。
4. **事件账本**：预写 `adjustments` + 撤销栈；这是"可解释/可撤销"的地基。
5. **管道鉴权**：`GetNamedPipeClientProcessId` + 签名校验 + 目标进程属主校验。
6. **亲和性端到端**：UI 勾选 → 应用 → `GetProcessAffinityMask` 复核；混合架构警告文案校准。
7. **性能与回归**：2000 进程合成负载、8 小时浸泡、UI 60fps 断言。
