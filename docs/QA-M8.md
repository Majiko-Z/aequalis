# 衡境 · Aequalis — M8 CPU Sets 与保持唤醒

| 项目 | 内容 |
| --- | --- |
| 日期 | 2026-12-16 |
| 范围 | CPU Sets（软亲和）读回/手动/规则/账本撤销/UI；保持唤醒（Keep Awake） |
| 结论 | CPU Sets 全链路已落地并验证；Keep Awake 已接入配置与服务/应用线程，系统睡眠请求的最终效果需管理员用 `powercfg /requests` 查看 |
| 关联 | [M7 QA](QA-M7.md) · [差距清单](06-gap-vs-processlasso.md) |

---

## 1. CPU Sets（软亲和）

| 环节 | 实现 |
| --- | --- |
| 读回 | 采样器对每个可访问进程调用 `GetProcessDefaultCpuSets`，`ProcInfo.cpuSets` 返回 CPU Set ID 列表 |
| 拓扑映射 | 沿用 `topology.cpus[].id`（来自 `GetSystemCpuSetInformation`），UI 用逻辑 CPU 索引展示 |
| 手动设置 | 检查器新增 CPU Sets 区，多选 CPU 瓦片后应用/清除；`SetProcessDefaultCpuSets` |
| 规则 | 规则新增 `cpuSets`，支持全部/P 核/E 核预设；启动扫描/新进程应用，条件失效回滚，冲突比较 |
| 账本/撤销 | 动作 `cpu_sets`；当前值冲突检查；撤销恢复原集合（`default` 表示空） |
| 存储/迁移 | 规则新增 `cpu_sets TEXT`（JSON）；旧库自动 ALTER |
| 冲突/导入导出 | 冲突检测比较 CPU Sets；规则 JSON 包含 `cpuSets` |

实测：

- 通过 API 对 `cmd.exe` 设置 `[256,257,258,259]`：返回“CPU Sets 默认 → 256,257,258,259”，2 秒后快照回读一致；清除后回读 `[]`。
- 撤销：`已撤销：CPU Sets 默认 → 256,257`，回读 `[]`。
- 规则：`ping.exe` 规则只含 `cpuSets=[256,257]`，新 ping 快照回读 `[256,257]`。
- UI：用 PID 搜索定位目标 cmd，点击第 2、3 个 CPU 瓦片后“应用 CPU Sets”，快照回读 `[258,259]`；截图见 [检查器](../design/app-inspector-m8.png)。
- 规则页 [截图](../design/app-rules.png) 已包含 CPU Sets 预设选择。

### 语义

CPU Sets 是**推荐集**，不是硬隔离；调度器仍可能在空闲时使用其他核。要硬隔离继续使用亲和性掩码。UI 已提示两者区别。

## 2. 保持唤醒（Keep Awake）

- `ServiceConfig.keepAwake` 持久化；
- 服务采样线程每秒调用 `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`，关闭时调用 `ES_CONTINUOUS`；
- 应用侧增加长驻线程与 `set_keep_awake` Tauri 命令，按配置保持用户会话请求，避免仅服务线程生效；
- 性能页“保持唤醒”开关，配置变更即时生效；
- 只阻止系统睡眠，不阻止关闭显示器。

验证：配置 `keepAwake=true` 写入/读回成功；`set_keep_awake` 命令调用成功；测试结束已恢复 `false`。

后续验证（2026-12-16）：用管理员 `powercfg /requests` 实测：
- 开启“保持唤醒”后，`SYSTEM:` 段显示 `aequalis-svc.exe` 与 `aequalis.exe` 两个进程请求；
- 关闭并等待线程刷新后，`SYSTEM:` 段恢复为“无”；
- 配置与 UI 最终恢复 `keepAwake=false`。

单元测试：core 3、store 3 通过；前端 `tsc --noEmit` + Vite 构建通过。

## 3. 验收

- [x] CPU Sets 读回进入快照
- [x] 手动设置/清除回读
- [x] 规则动作、条件回滚、冲突、导入导出、存储迁移
- [x] 账本与撤销
- [x] 检查器/规则 UI
- [x] Keep Awake 配置、服务/应用线程、UI 开关
- [x] Keep Awake 系统级请求通过 `powercfg /requests` 管理员验证（2026-12-16）

## 4. 边界

| 项 | 说明 |
| --- | --- |
| CPU Sets 粒度 | 进程默认 CPU Sets；线程级 CPU Sets 未做 |
| 处理器组 | CPU Set ID 读取已支持；UI 仍按逻辑索引展示，跨组复杂布局未专门验证 |
| CPU Sets + 硬亲和 | 两者独立；硬掩码仍会限制实际可用核 |
| 保持唤醒 | 只阻断睡眠，不阻止关屏；服务/应用退出后请求消失 |
| 定时器精度 | `NtSetTimerResolution` 未做 |
| 其他剩余差距 | GPU 优先级、挂起/恢复、Thread 级调度、PowerSaver/IdleSaver、历史曲线/安装器等仍未做 |
