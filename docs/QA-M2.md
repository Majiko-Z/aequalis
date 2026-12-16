# 衡境 · Aequalis — M2 切片 QA（SQLite、漂移、鉴权、服务化、ETW）

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-11-27 |
| 版本 | 0.1.0（未签名） |
| 结论 | 四项落地并验证：SQLite 账本、漂移检测、管道鉴权、SCM 服务入口；ETW 代码已接但本机无管理员权限，验证的是**降级路径** |
| 关联 | [M0 QA](QA-M0.md) · [M1 QA](QA-M1.md) · [架构](02-architecture.md) · [里程碑](04-roadmap.md) |

---

## 1. 本次交付

| 能力 | 实现 |
| --- | --- |
| SQLite 账本 | 新 crate `aequalis-store`：`events` 表 + 索引，WAL 模式；写入/查询/撤销/期望状态一次查询；替换 M1 的 JSONL |
| 漂移检测 | `ProcInfo` 增加 `managed` / `drifted`；服务每拍用 `desired_all()` 对比账本期望值，UI 显示「受管 / 外部修改」 |
| 管道鉴权 | 连接后取客户端 PID → 镜像名必须为 `aequalis.exe` 且路径为服务同目录 → 客户端用户 SID 必须与服务一致（SYSTEM 服务放行交互用户；管道 DACL 允许 IU） |
| SCM 服务化 | `--service` 走 `ServiceControlDispatcher`，控制处理器支持 Stop；`install-service.ps1` / `uninstall-service.ps1`（需管理员） |
| ETW | `Microsoft-Windows-Kernel-Process` 实时会话；ProcessStart 唤醒采样线程；失败时明确打印原因并回退 1 Hz 轮询 |
| 事件页文案 | 账本路径改为 `aequalis.db`，并说明冲突语义 |

## 2. 验证结果

| 场景 | 结果 |
| --- | --- |
| SQLite 持久化 | 3 条事件写入 `%LOCALAPPDATA%\Aequalis\aequalis.db`；服务重启后 `ledger.recent` 仍返回 1 条历史事件 |
| 漂移检测 | UI 把 `powershell.exe` 设为「低于正常」→ 外部改回「正常」→ 快照 `managed=true, drifted=true`，进程表状态「外部修改」，检查器徽标「外部修改」 |
| 撤销冲突 | 对漂移进程点撤销 → `CONFLICT · 已被外部修改：当前 normal，账本记录 belowNormal；未撤销`，实际优先级未变 |
| 鉴权通过 | 真实 UI（`aequalis.exe`）被接受：`client accepted: pid=... image=...` |
| 鉴权拒绝 | PowerShell 管道客户端被拒：连接立即关闭，日志 `client rejected: 客户端镜像 "powershell.exe" 不在允许列表` |
| ETW 降级 | 非管理员启动：`ETW: unavailable (StartTraceW failed: 5); falling back to 1 Hz polling`，采样继续 |
| ETW 正常路径 | **未验证**（需要管理员/SYSTEM）；代码与失败分支已跑通 |
| SCM 模式 | 控制台直接 `--service` 返回 `service dispatcher failed: IO error in winapi call`（预期：非 SCM 启动）；安装脚本在非管理员下明确拒绝 |
| 服务安装/启动 | **未验证**（本机无法提权）；脚本需在管理员终端执行 |
| 单测 | `aequalis-store` 3 项、`aequalis-win` 2 项全部通过 |

## 3. 实测指标

| 指标 | M1 | 本次 | 说明 |
| --- | --- | --- | --- |
| 服务 CPU（无 UI） | 0.47% 单核 | **0.62%** | 增加 SQLite `desired_all` 查询（280 进程/秒） |
| 服务 CPU（有 UI） | 0.94% | **1.09–1.46%** | 多次 10–30 s 采样波动；快照序列化仍占大头 |
| 服务内存 | 6.7 MB | **8.5 MB** | SQLite + WAL |
| 数据库 | JSONL 1.7 KB | **4 KB + WAL 54 KB** | 3 条事件 |
| 鉴权开销 | — | 仅连接时一次 | 不进入每秒路径 |
| 漂移查询 | — | 约 0.1–0.2 ms/次 | 单表、3 行 |

> 有 UI 时略高于 1% 目标，主要来自 1 Hz 快照的 JSON 序列化（~290 进程、含完整路径）。下一步：快照拆分（列表轻字段 + 详情按需）或换二进制帧；这是 M2 剩余的性能项。

## 4. 关键实现

- **期望状态**：`SELECT pid, start_time, action, after ... ORDER BY ts_ms`，按进程折叠成 `DesiredState { priority, affinity }`；每拍一次查询，避免 N 次。
- **漂移语义**：只比较「账本有期望值」的动作；当前值缺失（拒绝访问）不算漂移，避免把权限问题误报成外部修改。
- **鉴权顺序**：先取客户端 PID 和镜像名，再比用户 SID；镜像名不匹配直接断开，不进入协议解析。
- **ETW 只做唤醒**：不解析事件负载，ProcessStart（Id=1）即唤醒；采样线程仍以 `NtQuerySystemInformation` 为准，避免 payload schema 变化。
- **SCM Stop**：`accept_client()` 阻塞在 `ConnectNamedPipe`，控制处理器置位后 400 ms 退出进程，避免 SCM 等待超时。

## 5. 环境与构建注意

- **中文路径会让 bundled SQLite 编译失败**：`cl.exe` 报 `D8050`（无法执行 c1.dll）。解决办法是把 target 指到纯 ASCII 路径：
  ```powershell
  $env:CARGO_TARGET_DIR = "C:\aequalis-target"
  cargo build -p aequalis-svc
  ```
  这是 MSVC 在非 ASCII 路径下的问题，不是代码问题。
- **ETW 需要管理员**：控制台模式（用户令牌）拿不到实时会话；安装为服务（LocalSystem）后才应成功。当前构建的验证止于降级路径。
- **`--allow-any-client`**：仅供开发调试，会跳过鉴权并在启动日志中警告。

## 6. 已知差距与下一步

| 项 | 状态 | 下一步 |
| --- | --- | --- |
| 鉴权强度 | 镜像名 + 同目录路径 + 同用户 SID（SYSTEM 服务放行交互用户）；未验签 | 代码签名 + `WinVerifyTrust`，管道 ACL 收敛到安装用户 |
| ETW 正常路径 | 已验证（2026-12-16） | SYSTEM 服务下 `ETW/FPS active`；实时 FPS 数值未用真实 GPU 前台测量 |
| SCM 安装 | 脚本就绪、未实装 | 管理员终端执行 install-service.ps1，验证 Stop/重启/失败恢复 |
| 漂移处理 | 只标记，不自动夺回 | 增加 `observe / reapply / release` 三策略 |
| 快照开销 | 1 Hz 全量 JSON | 拆 `proc.list`（轻）与 `proc.detail`（重），或二进制帧 |
| 规则/自动化 | 未开始 | M3 规则对象 + 匹配 + 模拟 + 冲突检测 |

## 7. 验收清单

- [x] 事件写入 SQLite，重启后可读。
- [x] 外部修改被标记为「外部修改」，撤销返回冲突且不改系统。
- [x] 未授权客户端无法读取/写入账本。
- [x] ETW 失败时明确报告并保持 1 Hz 采样。
- [x] `--service` 非 SCM 启动有明确错误，不崩溃。
- [x] ETW 成功路径（2026-12-16：SYSTEM 服务日志 `ETW: active` / `FPS: active`）。
- [x] 服务真实安装、开机自启、Stop/重启（2026-12-16：管理员环境实测；测试后已清理）。
- [ ] 有 UI 时服务 CPU < 1%（当前 1.1–1.5%）。

后续（2026-12-16）：SYSTEM 服务的默认管道 DACL 曾导致普通权限 UI 无法连接；已改为允许交互用户连接（IU）并校验客户端路径必须是服务同目录的 `aequalis.exe`。实测普通权限 UI 连接成功、`svc_status` 为 `connected=true, system=true`，SYSTEM 服务日志显示 ETW/FPS active。详见 [VERIFICATION](VERIFICATION.md)。
