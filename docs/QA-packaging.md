# 衡境 · Aequalis — 发布构建与无控制台启动

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-11-27 |
| 目标 | 双击/脚本启动时**不出现黑色控制台窗口**，且不依赖 Vite 开发服务器 |
| 结论 | 两个发布二进制均为 **GUI 子系统**；应用内嵌前端；服务日志落盘；已在本机验证 |

![发布构建启动后的窗口](../design/app-release.png)

---

## 1. 问题与修复

| 问题 | 原因 | 修复 |
| --- | --- | --- |
| 启动时出现黑色控制台 | `src-tauri/main.rs` 只在 release 设置 `windows_subsystem`；服务是 console 子系统 | 应用无条件 `windows_subsystem = "windows"`；服务 release 同样为 GUI 子系统 |
| 服务在 release 下无输出、无法排障 | GUI 子系统没有控制台 | 服务改为写 `%LOCALAPPDATA%\Aequalis\svc.log`（时间戳 + 事件），debug 构建同时打印 |
| release 版打开后显示 `ERR_CONNECTION_REFUSED` | `src-tauri` 缺少 `custom-protocol` feature，Tauri 仍去连 `devUrl` | 增加 `[features] default = ["custom-protocol"]`，release 内嵌 `dist` |
| 从工作区启动行为异常 | 本机沙箱对工作区二进制的进程视图/文件写入有限制 | 发布脚本同时复制到 `%LOCALAPPDATA%\Aequalis\app`，启动脚本优先使用该路径 |

## 2. 验证

### 2.1 PE 子系统

```text
release\aequalis.exe      magic=0x20B subsystem=2 (GUI)
release\aequalis-svc.exe  magic=0x20B subsystem=2 (GUI)
```

子系统 2 = Windows GUI，不会创建控制台；`conhost.exe` 不会作为子进程出现。

### 2.2 内嵌前端

- 停止 Vite（1421 端口无监听）后启动 `release\aequalis.exe`，窗口正常渲染进程页。
- 状态条显示「服务已连接」，检查器、筛选、优先级控件可用。

### 2.3 服务日志

```text
1795783267941 aequalis-svc 0.1.0 starting
1795783267941 pipe: \\.\pipe\aequalis.svc.v1
1795783267960 ETW: unavailable (StartTraceW failed: 5); falling back to 1 Hz polling
1795783267960 ready
1795783269793 client accepted: pid=10904 image=C:\Users\yaohui\AppData\Local\Aequalis\app\aequalis.exe
```

- 无控制台也能看到启动、鉴权、ETW 降级与错误。
- 日志路径：`%LOCALAPPDATA%\Aequalis\svc.log`。

### 2.4 CLI 模式

GUI 子系统下 `--dump/--probe/--bench` 仍可用**重定向**获取输出：

```powershell
Start-Process -FilePath .\release\aequalis-svc.exe -ArgumentList '--probe' `
  -RedirectStandardOutput probe.txt -Wait
```

## 3. 发布与启动

```powershell
# 1) 构建（服务需 ASCII target；中文路径见 README）
cargo build --release -p aequalis --features custom-protocol
$env:CARGO_TARGET_DIR = "C:\aequalis-target"
cargo build --release -p aequalis-svc
Remove-Item Env:CARGO_TARGET_DIR

# 2) 发布到 .\release 与 %LOCALAPPDATA%\Aequalis\app
.\scripts\publish-local.ps1

# 3) 启动（服务隐藏 + 应用 GUI，无黑框）
.\scripts\run.ps1
```

体积：`aequalis.exe` 8.7 MB，`aequalis-svc.exe` 2.2 MB。

## 4. 仍未做

- 安装器（NSIS）已构建并完成静默安装/卸载验证；GitHub `v0.1.1` 已发布，0.1.0 → 0.1.1 的下载、安装、服务重启和自动重启已实测。
- 代码签名：无发布证书，安装包仍未签名；自签测试仅验证了脚本链路。
- 服务安装需要管理员：本机服务停止/重启 hook 已做现场更新测试（`/S /UPDATE`，服务 PID 9584 → 5988；真实 0.1.0 → 0.1.1 更新 PID 23028 → 21512），测试后已删除服务并恢复用户目录服务；当前系统服务仍未安装。
- 开机自启已由应用侧设置页实现（HKCU 启动项 + `--tray`）。

## 5. 验收清单

- [x] 应用发布二进制为 GUI 子系统，双击无控制台。
- [x] 服务发布二进制为 GUI 子系统，由脚本/Script 启动无控制台。
- [x] 无 Vite 时可打开完整 UI。
- [x] 服务日志可读，包含鉴权与 ETW 状态。
- [x] `--probe` 在 GUI 子系统下可通过重定向取输出。
- [x] NSIS 安装器落位与卸载（`/S`，无系统服务状态）。
- [x] 真实服务安装（管理员环境）与已安装服务下的更新现场验证（测试后已清理）。
- [x] GitHub `v0.1.1` 发布与 0.1.0 → 0.1.1 自动更新端到端验证。
- [ ] 发布证书签名。
