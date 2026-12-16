# 启用 FPS：让服务以管理员 / SYSTEM 运行

| 项目 | 内容 |
| --- | --- |
| 目标 | 让第一方 ETW（DxgKrnl Present）能启动实时内核会话，从而显示真实 FPS |
| 约束 | Windows 只允许管理员或 LocalSystem 启动实时内核 ETW 会话；普通用户服务必然 `StartTraceW=5` |
| 建议 | 安装为 Windows 服务（SYSTEM），一次 UAC，之后开机自动生效 |

---

## 为什么需要这一步

悬浮窗的 FPS 不是猜测，也不是读第三方共享内存：

```text
DxgKrnl Present_Info (ETW) → 前台 PID 的呈现事件 → 1 秒滚动窗口 → FPS
```

`StartTraceW` 创建实时内核会话时需要 `SeSystemProfilePrivilege`（或 SYSTEM 身份）。普通用户令牌没有这个权限，所以日志会写：

```text
FPS: unavailable (StartTraceW failed: 5 (FPS 需要服务以管理员/SYSTEM 运行))
```

这不是可以靠代码绕过的限制；Process Lasso 的 `srvstub` 同样以 SYSTEM 运行。

## 方式一：安装为系统服务（推荐，永久生效）

### 从应用里

1. 打开「设置」→「后台服务身份」，应显示 **普通用户 · FPS 不可用**。
2. 点 **安装为系统服务**。
3. 在 Windows UAC 对话框点「是」。
4. 等待约 2 秒，状态变为 **系统服务 · FPS 可用**；悬浮窗的 FPS 开始显示数值。

### 从管理员 PowerShell

```powershell
cd F:\zhangyaohui\项目\aequalis
.\scripts\install-service.ps1 -StartNow
```

脚本会：

- 停止当前普通用户运行的 `aequalis-svc.exe`；
- 首次安装时把 `%LOCALAPPDATA%\Aequalis\aequalis.db*` 复制到 SYSTEM 的 profile 目录，保留规则与账本；
- 用 `sc.exe` 创建 `AequalisSvc`（LocalSystem、自动启动、失败重启）；
- 启动服务。

### 验证

```powershell
sc.exe query AequalisSvc
Get-Content "$env:LOCALAPPDATA\Aequalis\svc.log" -Tail 20
```

当前用户的日志会变成 SYSTEM 的日志，实际路径：

```text
C:\Windows\System32\config\systemprofile\AppData\Local\Aequalis\svc.log
```

应看到：

```text
ETW: active (Microsoft-Windows-Kernel-Process)
FPS: active (DxgKrnl Present_Info over ETW)
```

应用无需以管理员运行；它以普通用户连接 SYSTEM 服务的命名管道（SYSTEM 服务放行交互用户）。

### 卸载 / 回到普通用户

```powershell
# 管理员
.\scripts\uninstall-service.ps1

# 普通终端：重新启动用户态服务
.\scripts\run.ps1
```

## 方式二：临时以管理员运行服务（仅本次开机）

不想装服务、只想验证 FPS：

```powershell
# 普通终端
Get-Process aequalis-svc -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Process "$env:LOCALAPPDATA\Aequalis\app\aequalis-svc.exe" -Verb RunAs
```

UAC 确认后，服务以**管理员身份的当前用户**运行：

- 数据仍在 `%LOCALAPPDATA%\Aequalis`，规则/账本不动；
- 「设置」显示 **管理员进程 · FPS 可用**；
- 注销/重启后失效，需要再次执行。

## 常见问题

| 现象 | 原因 / 处理 |
| --- | --- |
| 状态仍是「普通用户 · FPS 不可用」 | 服务没重启；确认 `aequalis-svc` 进程是新启动的，再看日志 |
| 安装后规则没了 | 首次安装会复制 `%LOCALAPPDATA%` 的 DB；如果 SYSTEM profile 里已有旧 DB 则不会覆盖，可先删除 `C:\Windows\System32\config\systemprofile\AppData\Local\Aequalis\aequalis.db` 再装 |
| 服务启动失败 | `sc.exe query AequalisSvc` 看状态；`install-service.ps1` 需管理员；确认 `%LOCALAPPDATA%\Aequalis\app\aequalis-svc.exe` 存在 |
| FPS 仍为 `—` | 前台窗口没有 D3D/呈现事件（桌面、部分 OpenGL 独占全屏）；切到游戏/无边框窗口再看 |
| 独占全屏看不到悬浮窗 | 置顶普通窗口无法覆盖独占全屏；改用无边框窗口 |

## 当前验证状态

- 普通用户路径：`StartTraceW=5`、日志正确、悬浮窗 `—`，已验证。
- SYSTEM/管理员路径：2026-12-16 已在 SYSTEM 服务下实测，服务日志显示 `ETW: active (Microsoft-Windows-Kernel-Process)` 与 `FPS: active (DxgKrnl Present_Info over ETW)`，普通权限 UI 连接成功（`svc_status` 为 service/system）。
- 同次测试修复了 SYSTEM 服务默认管道 DACL 不允许普通权限 UI 连接的问题；服务现在允许交互用户连接，并校验客户端路径为服务同目录 `aequalis.exe`。因此请使用与 `AequalisSvc` 同目录安装的 UI；从另一份便携副本启动的 `aequalis.exe` 不会连接到这个服务。
- 0.1.1 实测前台 Windows Terminal 时 `overlay_metrics.fps` 约为 1.9–5.5；Chrome 前台为 null，因为其 Present 事件来自 GPU 子进程，当前计数器只绑定前台 PID。
- 悬浮窗截图里的 120 FPS 来自合成的 RTSS 回退映射，仅用于验证读取与排版。
