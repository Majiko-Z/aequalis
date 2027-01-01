# 衡境 · Aequalis — M4 系统照顾与常驻

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-11-27 |
| 范围 | 电源计划/性能模式、ProBalance、内存整理、托盘与自启动、整体占用、透明悬浮窗 |
| 结论 | 六项全部落地并实测；FPS 改为第一方 ETW（DxgKrnl Present），需服务以管理员/SYSTEM 运行；RTSS 仅可选回退 |
| 关联 | [M3 QA](QA-M3.md) · [路线图](04-roadmap.md) · [架构](02-architecture.md) |

![性能页：整体 CPU/内存、电源计划、ProBalance、内存整理](../design/app-performance.png)

---

## 1. 交付内容

| 能力 | 实现 |
| --- | --- |
| 电源计划 | `PowerEnumerate` 枚举、`PowerGetActiveScheme` 读当前、`PowerSetActiveScheme` 切换；性能模式=高性能计划 |
| ProBalance | 系统 CPU ≥ 阈值（默认 70%）时，连续 3 拍 CPU > 2% 的后台普通进程降到「低于正常」；负载回落到阈值 −10 以下恢复 |
| 内存整理 | 后台 `EmptyWorkingSet` 回收工作集；手动按钮 + 可配置自动间隔/阈值；结果写服务日志 |
| 托盘 | 显示主窗口 / 切换性能模式 / 悬浮窗 / 退出；关闭主窗口收进托盘；托盘图标窗口 `tray_icon_app` |
| 自启动 | HKCU `Run` 写入 `"<exe>" --tray`；登录后只显示托盘，主窗口延迟隐藏 |
| 整体占用 | 总览增加内存百分比；性能页 CPU/内存大数字与条形；`Snapshot` 增加总内存/可用内存 |
| 悬浮窗 | 独立 WebviewWindow，透明、置顶、跳过任务栏、鼠标穿透；显示 FPS/CPU/MEM/GPU/前台进程 |

## 2. 实测

### 2.1 电源计划

```text
["平衡"(active), "高性能", "节能"]
```

- 切到高性能：`active=8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c`
- 切回平衡：`active=381b4222-f694-41f0-9685-ff5bb260df2e`
- 系统电源方案实际变化，UI 高亮同步；托盘「切换性能模式」在两者间切换。

### 2.2 ProBalance

12 个隐藏 CPU 燃烧器，系统 CPU 76.8%：

- 12 个进程全部从 `normal` → `belowNormal`
- 账本新增 12 条 `source=probalance` 事件
- 击杀 11 个后系统回落到 10.3%，保留的进程恢复 `normal`，账本出现恢复事件

> 只动普通/高于正常优先级的后台进程；前台进程、系统关键、拒绝访问进程跳过。

### 2.3 内存整理

- 手动（阈值 100 MB）：`trimmed=23, failed=6, freed≈5030 MB`
- 再次手动（阈值 200 MB）：`trimmed=3, failed=2, freed≈1014 MB`
- 自动整理默认关闭；开启后按间隔执行并写 `svc.log`。

### 2.4 托盘、自启动、关闭行为

- `--tray` 启动：主窗口 `visible=False`，进程存活，托盘窗口存在。
- 对主窗口发 `WM_CLOSE`：窗口隐藏、进程不退出。
- 自启动注册表实测：

```text
Aequalis : "C:\Users\yaohui\AppData\Local\Aequalis\app\aequalis.exe" --tray
```

### 2.5 悬浮窗与 FPS

> 2027-01-01 后续更新：当前悬浮窗是 220×39 紧凑透明布局（FPS/CPU/MEM/GPU 一行、统一 9.5px 字体、进程名第二行，无背景/边框），支持“悬浮窗可拖动”开关与位置/显示状态持久化；GPU 已通过 PDH `GPU Engine` 计数器实现。下面保留 M4 当时的原始记录，尺寸/半透明胶囊/不可拖动描述为历史状态。

- 紧凑半透明胶囊：220 × 86 窗口、背景 `rgba(7,11,17,0.34)` + 轻微模糊，不再是整块黑底；置顶、跳过任务栏、鼠标穿透（`TRANSPARENT | LAYERED | TOPMOST | TOOLWINDOW`，样式 `0xC01B8` 实测）。
- **第一方 FPS**：`DxgKrnl Present_Info` ETW（Win11 事件 184 / provider `802EC45A…`；Win10 事件 42 / `CA11C036…`），用 QPC 原始时间戳维护 1 秒滚动窗口，按前台 PID 计数；不做 DLL 注入、不读游戏内存。
- 本机以普通用户启动服务，`StartTraceW` 返回 5（拒绝访问）：日志记录 `FPS: unavailable (… 需要管理员/SYSTEM)`，悬浮窗显示 `—`；**ETW 成功路径需要在管理员/SYSTEM 服务下验证**（见 [启用 FPS](enable-fps.md)）。
- 后续（2026-12-16）：安装 SYSTEM 服务后，服务日志显示 `ETW: active (Microsoft-Windows-Kernel-Process)` 与 `FPS: active (DxgKrnl Present_Info over ETW)`。这一步同时暴露并修复了 SYSTEM 服务默认管道 DACL 不允许普通权限 UI 连接的问题（见 [QA-M2](QA-M2.md) 与 [VERIFICATION](VERIFICATION.md)）。0.1.1 实测前台 Windows Terminal 时 `overlay_metrics.fps` 为约 1.9–5.5；Chrome 前台为 null，因为其 Present 事件来自 GPU 子进程，当前计数只绑定前台 PID。悬浮窗截图里的 120 来自 RTSS 合成测试。
- 另保留 RTSS 共享内存作为可选回退（不是依赖）：用**合成 RTSS 映射**写入 120 帧/秒，`overlay.metrics` 返回 `fps=120`，截图中的 120 即来自该回退测试。

![悬浮窗（M4 历史截图：半透明胶囊；120 FPS 为合成回退数据）](../design/overlay.png)

### 2.6 单测与开销

- 规则/存储单测仍通过（core 3、store 3）。
- 服务空闲（UI + 悬浮窗轮询）：**0.31% 单核**，内存 9.4 MB。

## 3. 关键实现

- 内存：`GlobalMemoryStatusEx` 每拍写入 `Snapshot.total_memory/available_memory`。
- ProBalance：服务采样线程内状态机（`hot` 计数 + `lowered` 原值），动作走 `set_priority`，账本来源 `probalance`。
- 整理：`OpenProcess(PROCESS_QUERY_INFORMATION|PROCESS_SET_QUOTA)` + `EmptyWorkingSet`，按快照的工作集阈值筛选。
- 托盘：Tauri `TrayIconBuilder` + 菜单事件；菜单「切换性能模式」通过 `tray-action` 事件交给前端调用服务。
- 自启动：`winreg` 写 HKCU Run，命令固定带 `--tray`。
- 悬浮窗：运行时创建 `WebviewWindow`，`WS_EX_TRANSPARENT|LAYERED|TOOLWINDOW|TOPMOST` + `SetWindowPos`，每次显示后重新应用样式。
- FPS：DxgKrnl `Present_Info` ETW 会话，QPC 原始时间戳 + 1 秒滚动窗口，按前台 PID 计数；不做注入、不读游戏内存。RTSS 只作为可选回退。

## 4. 指标

| 项 | 结果 |
| --- | --- |
| 服务 CPU（UI + 悬浮窗） | 0.31% 单核（15 s） |
| 服务内存 | 9.4 MB |
| 应用内存 | ~29 MB |
| 悬浮窗尺寸 | 2027-01-01 当前：220 × 39，透明背景、无可见边框；默认左上 (24,24)，可拖动并保存位置 |
| GPU 占用 | ✅ 2027-01-01 已实现：PDH `GPU Engine` 计数器，无需管理员 |
| 内存整理 | 单次可释放数百 MB–数 GB（取决于工作集） |

## 5. 已知边界

| 项 | 状态 | 说明 / 下一步 |
| --- | --- | --- |
| FPS | 第一方 ETW 已接；需管理员/SYSTEM 服务 | 普通用户服务 `StartTraceW=5`，显示 `—`；RTSS 仅可选回退 |
| GPU 占用 | ✅ 已实现（2027-01-01） | `GPU Engine(*)\Utilization Percentage` 经 PDH 采样，无需管理员 |
| 独占全屏 | 可能不显示 | 悬浮窗是普通置顶窗口，独占全屏游戏会盖住它；无边框窗口正常 |
| 悬浮窗位置 | 可拖动（设置开关） | 位置、开关与显示状态持久化；关闭开关为鼠标穿透固定 |
| ProBalance 粒度 | 全局开关 + 阈值 | 没有按应用排除/游戏白名单；前台已跳过 |
| 内存整理副作用 | 可能增加缺页 | 默认不自动；阈值与间隔可调，建议只对后台大户使用 |
| 自启动默认 | 关闭 | 需用户在设置里开启；不会静默写入启动项 |
| 安装包/签名 | 未做 | M6 |

## 6. 验收对照

| 目标 | 状态 |
| --- | --- |
| 性能模式/电源计划 | ✅ 高性能/平衡/节能可切换 |
| ProBalance | ✅ 高负载压制后台、回落恢复、写账本 |
| 智能内存整理 | ✅ 手动 + 可选自动 |
| 开机自启、仅托盘 | ✅ HKCU Run + `--tray`，关闭收托盘 |
| 整体 CPU/内存 | ✅ 总览、性能页、悬浮窗 |
| 帧率悬浮窗、鼠标穿透 | ✅ 半透明胶囊 + 穿透 + 第一方 ETW 计数；2026-12-16 SYSTEM 服务 ETW/FPS active；前台 Windows Terminal 实测约 1.9–5.5 FPS；Chrome 多进程 GPU 子进程事件不计入 |

