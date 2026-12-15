# 衡境 · Aequalis — 系统架构

| 项目 | 内容 |
| --- | --- |
| 文档版本 | v0.1 |
| 日期 | 2026-11-26 |
| 状态 | 规划基线；M0 后以实测修订 |
| 关联 | [PRD](00-product-brief.md) · [技术选型](01-technology-selection.md) · [UI](03-ui-design.md) · [竞品解剖](05-competitive-teardown.md) · [ADR](adr/) |

> **一句话**：UI 只读、服务只写。所有对系统的修改都必须经过一个以 SYSTEM 运行、命令面极小、每一步都写账本的后台服务。

---

## 1. 质量属性（按优先级）

| 属性 | 目标 | 设计手段 |
| --- | --- | --- |
| **安全** | 服务不能被本机普通进程滥用提权 | 管道 ACL + 客户端校验 + 目标进程所有权校验 + 命令白名单 + 审计 |
| **不添乱** | 任何自动行为都可撤销，绝不静默改关键进程 | 关键进程硬名单；ProBalance 只降不升；写前账本 |
| **可解释** | 每次干预都有原因与数值 | 结构化事件 + 决策快照 |
| **低开销** | 服务 p95 < 1% 单核；RSS < 100 MB | 固定节拍采样、零拷贝快照、增量 IPC |
| **低延迟** | 进程创建 → 规则生效 p95 < 300 ms | ETW 进程事件 + 即时应用；轮询兜底 |
| **可恢复** | 服务/UI 崩溃都不留脏状态 | 预写账本 + 启动对账 + 宿主重启 |
| **可维护** | 单人可长期维护 | 三层 crate 边界；纯函数规则引擎；契约测试 |

---

## 2. 系统上下文

```mermaid
flowchart LR
  subgraph User["用户会话（中完整性）"]
    UI["Aequalis UI<br/>Tauri + React"]
  end
  subgraph System["SYSTEM（高完整性）"]
    HOST["aequalis-host.exe<br/>服务宿主"]
    SVC["aequalis-svc.exe<br/>核心引擎"]
  end
  WIN["Windows 内核<br/>进程/线程调度"]
  DB[("SQLite<br/>ProgramData")]
  ETW["ETW<br/>Kernel-Process"]

  UI -- "命名管道<br/>(查询/命令/订阅)" --> SVC
  HOST -- "创建 + 守护<br/>退出事件" --> SVC
  SVC -- "NtQuerySystemInformation\nOpenProcess / SetProcess*" --> WIN
  ETW -- "进程创建/退出事件" --> SVC
  SVC <--> DB
  UI -. "只读快照" .-> DB
```

### 2.1 运行实体

| 实体 | 身份 | 职责 | 生命周期 |
| --- | --- | --- | --- |
| `aequalis-ui.exe` | 当前用户，中完整性 | 渲染、交互、本地偏好、命令面板；**不直接改系统** | 用户启动；可关闭到托盘 |
| `aequalis-host.exe` | LocalSystem | 服务入口：创建/守护 svc、处理 SCM 控制、崩溃重启、退出事件 | 随系统启动 |
| `aequalis-svc.exe` | LocalSystem | 采样、规则引擎、调度干预、事件账本、IPC 服务端、数据库唯一写者 | 由 host 拉起；可 `/manual` 调试 |
| `aequalis-elevate.exe` | 按需提权 | 仅两件事：安装/卸载服务、以管理员身份重启服务 | 用户显式触发 |

> **为什么服务拆成 host + svc**：`host` 只做 SCM 交互与监督，几乎不会崩溃；`svc` 是复杂业务，崩溃后由 host 在 2s/5s/15s 退避重启。业务进程也能手动运行（`/manual`），便于开发与排障——这一点借鉴了竞品的 `srvstub` 模式（见[解剖 §1.2](05-competitive-teardown.md)），但补上了 IPC 认证与退出清理。

---

## 3. 线程模型（服务侧）

| 线程 | 周期 | 职责 | 纪律 |
| --- | --- | --- | --- |
| **采样线程** | 1 Hz（可配 500ms–2s） | `NtQuerySystemInformation(SystemProcessInformation)` 取全量快照与 CPU 时间差；更新内存注册表 | 不分配大对象；快照复用缓冲 |
| **ETW 线程** | 事件驱动 | 消费 `Microsoft-Windows-Kernel-Process` 的进程开始/结束 | 只入队，不做事 |
| **决策线程** | 3 s（可配） | ProBalance 评估、规则对账、漂移检测 | 纯内存计算；写操作走队列 |
| **执行线程** | 队列驱动 | 串行执行所有写操作（`OpenProcess` → 设置 → 记账） | **单线程串行**，避免并发改同一进程 |
| **IPC 线程池** | 连接驱动 | 命名管道收发、鉴权、查询 | 每连接 1 线程，上限 8 |
| **维护线程** | 60 s | 历史降采样、保留策略、VACUUM、日志滚动 | 低优先级 |
| **响应性探针** | 5 Hz | 高精度定时器唤醒延迟测量 | `THREAD_PRIORITY_NORMAL`，独立核亲和可选 |

**关键约束**：所有对目标进程的写操作只发生在**执行线程**；它持有 `HashMap<(pid, start_time), ManagedState>` 的唯一可变访问权。这样"读到的状态"与"写下的状态"不会打架。

---

## 4. 代码结构

```text
aequalis/
├─ crates/
│  ├─ aequalis-core/        # 纯逻辑：规则匹配、优先级映射、状态机、撤销模型（无 Win32，可单测）
│  ├─ aequalis-win/         # Win32/NT 封装：进程枚举、句柄、亲和性、CPU Sets、Job、电源、ETW、探针
│  ├─ aequalis-ipc/         # 帧协议、消息 schema、错误码、版本协商（服务端与客户端共用）
│  ├─ aequalis-store/       # SQLite schema、迁移、查询、账本
│  ├─ aequalis-svc/         # 服务主程序：编排上面四层
│  └─ aequalis-host/        # 服务宿主
├─ src/                     # 前端（React）
│  ├─ app/                  # 壳、路由、命令面板
│  ├─ features/             # processes / rules / automation / performance / events / settings
│  ├─ components/           # 表格、检查器、图表、开关、芯片
│  └─ bridge/               # IPC 客户端 + Zod 校验 + store
├─ src-tauri/               # Tauri 壳：窗口、托盘、热键、单实例、自动更新
├─ design/                  # tokens.css、ui-concept.html、logo
└─ docs/
```

**依赖方向**：`ui → ipc → svc → {core, win, store}`；`core` 不依赖 `win`（保证可测）；`win` 不依赖 `store`。

---

## 5. 进程模型与身份

### 5.1 身份键

```rust
struct ProcKey { pid: u32, start_time: u64 }   // start_time = 创建时间 FILETIME
```

PID 会复用，**任何跨时间的引用都必须带 start_time**；UI 发来的目标也必须是 `(pid, start_time)`，服务端校验不一致则拒绝（`STALE_TARGET`）。

### 5.2 进程档案

| 字段 | 来源 | 获取成本 |
| --- | --- | --- |
| pid / ppid / 线程数 / 句柄数 / 会话 | `NtQuerySystemInformation` | 低（批量） |
| CPU 时间、I/O 计数 | 同上 / `GetProcessIoCounters` | 低 |
| 镜像路径、命令行 | `QueryFullProcessImageNameW` / PEB 读取 | 中（按需） |
| 用户 SID、完整性级别 | `OpenProcessToken` + `GetTokenInformation` | 中（缓存） |
| 签名者、发布者 | `WinVerifyTrust` + 目录缓存 | 高（按需 + 缓存 path+mtime） |
| 保护级别（PPL） | `GetProcessInformation(ProcessProtectionLevelInfo)` | 低 |
| 是否服务、是否反作弊 | 服务表匹配 + 签名/路径启发式 | 低 |

**策略**：列表页只取"轻字段"（每进程 ~120 B）；检查器打开时才拉"重字段"，签名结果按 `(path, mtime)` 缓存 24h。

### 5.3 托管状态机

```text
        ┌──────────┐   规则命中/手动     ┌───────────┐
        │ UNMANAGED├────────────────────▶│  APPLYING │
        └──────────┘                     └─────┬─────┘
              ▲                                │ 成功
              │ 恢复完成                        ▼
        ┌─────┴─────┐   外部修改/失败      ┌───────────┐
        │ REVERTING │◀───────────────────│  MANAGED  │
        └───────────┘                     └─────┬─────┘
              ▲                                │ 进程退出
              │                                ▼
        ┌─────┴─────┐                     ┌───────────┐
        │  FAILED   │◀─── 无法打开进程 ───│  EXITED   │
        └───────────┘                     └───────────┘
```

每个状态都记录：`desired`（规则要求的值）、`actual`（上次读到的值）、`original`（第一次修改前的值）、`source`（manual/rule/probalance）、`reason`、`adjustment_id`。

---

## 6. 数据模型（SQLite）

位置：`%ProgramData%\Aequalis\aequalis.db`（服务独占写；UI 通过 IPC 读）。
WAL 模式、`synchronous=NORMAL`、`foreign_keys=ON`、页面 4 KB。

```sql
-- 规则：对象化，一个应用一条规则
CREATE TABLE rules (
  id            TEXT PRIMARY KEY,          -- uuid
  name          TEXT NOT NULL,
  enabled       INTEGER NOT NULL DEFAULT 1,
  priority_rank INTEGER NOT NULL,          -- 冲突时的优先级，小的先应用
  match_json    TEXT NOT NULL,             -- {kind, pattern, publisher, hash, parent, session, user}
  actions_json  TEXT NOT NULL,             -- [{type, value}, ...]
  guards_json   TEXT,                      -- {foreground_only, power_source, time_window}
  note          TEXT,
  created_at    INTEGER NOT NULL,
  updated_at    INTEGER NOT NULL,
  last_hit_at   INTEGER,
  hit_count     INTEGER NOT NULL DEFAULT 0,
  fail_count    INTEGER NOT NULL DEFAULT 0,
  schema_version INTEGER NOT NULL DEFAULT 1
);
CREATE UNIQUE INDEX idx_rules_name ON rules(name);
CREATE INDEX idx_rules_enabled_rank ON rules(enabled, priority_rank);

-- 事件账本：追加写；用户可见的"为什么"
CREATE TABLE events (
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  ts_ms        INTEGER NOT NULL,
  kind         TEXT NOT NULL,     -- proc.start / adjust.apply / adjust.revert / rule.hit / rule.miss / proBalance / power / service
  severity     TEXT NOT NULL,     -- info / success / warning / error
  pid          INTEGER,
  start_time   INTEGER,
  image        TEXT,
  rule_id      TEXT,
  action       TEXT,
  before_json  TEXT,
  after_json   TEXT,
  reason_json  TEXT,              -- {trigger, observed, threshold, decision}
  result       TEXT,              -- applied / denied / unsupported / drifted / failed
  error_code   INTEGER,
  undo_token   TEXT,
  session_id   TEXT
);
CREATE INDEX idx_events_ts ON events(ts_ms DESC);
CREATE INDEX idx_events_pid ON events(pid, ts_ms DESC);
CREATE INDEX idx_events_kind ON events(kind, ts_ms DESC);

-- 活动调整：撤销与崩溃恢复的依据（预写）
CREATE TABLE adjustments (
  id           TEXT PRIMARY KEY,
  ts_ms        INTEGER NOT NULL,
  pid          INTEGER NOT NULL,
  start_time   INTEGER NOT NULL,
  image        TEXT NOT NULL,
  action       TEXT NOT NULL,     -- priority / affinity / cpuset / eco / io / memory
  before_json  TEXT NOT NULL,
  after_json   TEXT NOT NULL,
  source       TEXT NOT NULL,     -- manual / rule:<id> / proBalance
  state        TEXT NOT NULL,     -- pending / applied / reverted / failed / drifted
  reverted_at  INTEGER
);
CREATE INDEX idx_adjust_active ON adjustments(state, pid, start_time);

-- 系统级采样（10s 一条，保留 7 天）
CREATE TABLE samples (
  ts_ms        INTEGER PRIMARY KEY,
  cpu_total    REAL,
  mem_used_mb  INTEGER,
  responsiveness_p95_ms REAL,
  proc_count   INTEGER
);

-- 用户可见设置（服务侧）
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL, updated_at INTEGER NOT NULL);
CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
```

**保留策略**：事件 30 天或 20 万条（先到为准）；采样 7 天；活动调整永久直到撤销；每周 `VACUUM` 一次（仅在空闲时）。

**为什么不用 INI**：竞品的按动作分表模型无法表达多动作与条件（见[解剖 §2](05-competitive-teardown.md)）；JSON 列 + schema 校验 + 迁移，是"可解释规则"的最小代价。

---

## 7. 采样、响应性与 ProBalance

### 7.1 采样

- **主源**：`NtQuerySystemInformation(SystemProcessInformation)`，1 Hz；一次调用可拿到所有进程/线程的 CPU 时间、内存、句柄、I/O。
- **加速器**：ETW `Microsoft-Windows-Kernel-Process`（需要管理员，服务天然满足），用于把"进程创建 → 应用规则"的延迟从 ~1s 压到 ~100ms。
- **兜底**：ETW 不可用时，PID 差分 + 500ms 轮询；UI 显示"降级模式"。
- **按需加深**：检查器打开时，对该进程以 5 Hz 采线程级数据 60s，关闭即停。

CPU 归一化：`进程 CPU% = Δ(内核+用户时间) / (Δ墙钟 × 逻辑核数) × 100`，再按 `GetActiveProcessorCount` 归一，避免大小核机器上百分比失真。

### 7.2 响应性指标（自研，不依赖第三方）

目标：给"系统现在卡不卡"一个可比较的数。

```text
每 200ms：
  t0 = QPC
  SetWaitableTimerEx(high_resolution, 1ms) → WaitForSingleObject
  latency = QPC_now - t0 - 1ms
滑动窗口 5s，输出 p50 / p95 / p99（毫秒）
基线 = 启动后 60 秒空闲期的最小 p95（下限 2ms）
压力分 = p95 / 基线
```

- 用**高精度可等待定时器**（Win10 1803+）而不是 `timeBeginPeriod(1)`，避免全局计时器精度被永久提高、影响续航。
- 该值同时用于：总览曲线、ProBalance 的第二判据、UI 的"刚才那次调整有没有用"。

### 7.3 ProBalance v1（只降不升）

> **实现状态（2026-11-27）**：已落地固定阈值版——系统 CPU ≥ 70% 时，连续 3 拍单进程 > 2% 的 Normal/AboveNormal 后台进程降到 BelowNormal；系统回落到 60% 以下恢复。前台、系统关键、无权限进程跳过；每次动作写账本，来源 `probalance`。
> EWMA、每进程 60 秒上限、压制配额、响应性判据尚未实现；实测见 [M4 QA](QA-M4.md)。

```text
每 3s：
  stress = (总CPU > 70%) || (响应性p95 > 基线 × 2.5)
  若 !stress → 只做恢复检查
  对每个进程 p：
    ewma = 0.7 * ewma + 0.3 * cpu_now
    若 ewma > 14% 持续 ≥ 3 个周期
       且 p 不是前台、不是前台子进程、不是服务、不在保护名单
       且 p 的优先级 == Normal（默认只动 Normal）
       且 当前被压制数 < 8
    → 记录 before，降一档（Normal → BelowNormal），记 adjustment
  恢复条件：ewma < 3% 或 已被压制 > 60s 或 stress 消失
  → 还原 before（若当前值仍等于我们设置的值；否则标记 drifted）
```

**竞品对照**：竞品用 `总CPU>70% + 单进程>14% 持续 2700ms + 最少保持 2100ms`（见[解剖 §3](05-competitive-teardown.md)）。我们保留配额+迟滞骨架，增加响应性判据与硬上限，并把每次决策的数值写进事件——这是"可解释"的核心差异。

**保护名单（硬编码 + 用户不可移除）**：`System`、`Idle`、`csrss`、`wininit`、`winlogon`、`services`、`lsass`、`smss`、`dwm`、`audiodg`、`MsMpEng`、`SecurityHealthService`、`Registry`、`MemCompression`。UI 中对这些进程隐藏"优先级/亲和性"编辑入口并说明原因。

---

## 8. 规则引擎

> **实现状态（2026-11-27）**：已落地 `name` / `path` 通配、优先级 + 亲和性动作、服务启动扫描、新进程检测、影响面预览与启停。
> `publisher` / `sha256` / 守卫 / `priority_rank`、导入导出、冲突矩阵与 `reapply` 仍是计划；当前命中规则按创建顺序线性执行，同一字段后者覆盖前者。
> 实测与差距见 [M3 QA](QA-M3.md)。

### 8.1 规则形态

```json
{
  "name": "游戏：只用 P 核",
  "match": { "kind": "path", "pattern": "D:\\Games\\**\\game.exe", "publisher": "Example Studio" },
  "actions": [
    { "type": "priority", "value": "aboveNormal" },
    { "type": "affinity", "value": { "mode": "pcoreOnly" } },
    { "type": "eco", "value": false }
  ],
  "guards": { "foreground_only": false, "power_source": "any" },
  "priority_rank": 10
}
```

匹配种类（1.0）：`name`（通配）、`path`（通配）、`publisher`（签名主体）、`sha256`、`parentName`、`user`、`session`。组合为 AND；同一字段多值为 OR。

### 8.2 求值

1. **候选集**：进程启动时，用"名称/路径"两棵前缀索引筛出候选规则，再逐条做完整匹配（避免每进程遍历全部规则）。
2. **排序**：命中的规则按 `priority_rank` 升序；同一动作类型**后者覆盖前者**。
3. **守卫**：前台条件、电源条件、时间窗；不满足则记 `rule.miss`（带原因），**不重试**直到条件变化。
4. **冲突检测**（保存时）：若两条启用规则可匹配同一 exe 且同一动作值不同 → 警告并要求排序；UI 显示"当前会命中 N 个运行中进程"。

### 8.3 应用时机

| 时机 | 动作 |
| --- | --- |
| 进程创建（ETW） | 立即匹配并应用；p95 < 300ms |
| 服务启动 | 扫描现有进程，应用一次（"接管"） |
| 规则变更 | 全量对账：新规则补应用，删除的规则触发还原 |
| 每 5s 对账 | 检测外部修改（drift）；默认**不夺回**，只标记并通知（可配"强制"） |
| 进程退出 | 清理状态，写 `proc.exit` |

### 8.4 漂移处理

- 每 5s 对受管进程读回实际值：若 `actual != after`，标记 `drifted`，写事件（含"被谁改的"——通常无法知道，只能记录时间与差异）。
- 策略三选一：`observe`（默认，只记录）、`reapply`（重新应用）、`release`（放弃托管）。
- 这解决竞品的一个真实痛点：用户手动改回后，工具又悄悄改掉。

---

## 9. 撤销与崩溃恢复

### 9.1 预写账本

任何写操作严格三步：

```text
1) INSERT adjustments(state='pending', before=..., after=...)
2) 调 Win32 应用
3) UPDATE state='applied' + INSERT event
```

崩溃发生在 2 与 3 之间时，启动对账看到 `pending`：读当前值，等于 `after` 则补记为 `applied`，等于 `before` 则标记 `aborted`，其他则 `drifted`。

### 9.2 撤销语义

- `undo(adjustment_id)`：若当前值 == `after` → 写回 `before`；否则返回 `CONFLICT`，UI 让用户选择"仍然写回"或"只记录"。
- `restore_all(scope)`：`session`（本次运行的手动调整）/ `all`（含规则）/ `rules_only`；逆序撤销；逐条报告成功/失败。
- `restore_on_stop`（默认 true）：正常停止服务时还原所有活动调整；崩溃不还原（避免风暴），由下次启动对账处理。
- `restore_on_uninstall`：卸载前必须还原，失败也要写入日志并提示。

### 9.3 启动顺序

```text
host 启动 → 创建退出事件 → 拉起 svc
svc 启动 → 打开 DB → 迁移 → 加载规则 → 打开管道 → 订阅 ETW
        → 读 activities(pending) 对账 → 扫描现有进程应用规则 → 开始采样
UI 启动  → 连接管道（失败则进入"服务未运行"降级页，提供安装/启动服务）
```

---

## 10. IPC 契约

### 10.1 传输

- 管道名：`\\.\pipe\aequalis.svc.v1`
- 安全描述符：`D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;<Interactive Users>)`；连接后**二次鉴权**（见 §11）。
- 帧格式：`u32 length (LE, ≤ 1 MiB)` + MessagePack；每帧带 `v`（协议版本）、`id`（请求）、`cmd`。
- 超时：连接 5s、请求 10s、心跳 15s；服务端限流 200 req/s/连接。

### 10.2 命令（白名单，1.0）

| 命令 | 方向 | 说明 |
| --- | --- | --- |
| `svc.status` | UI→SVC | 版本、采样状态、ETW 状态、开销自报 |
| `proc.snapshot` | UI→SVC | 全量轻字段（分页/增量） |
| `proc.subscribe` | UI→SVC | 订阅 1 Hz 增量（`proc.delta`） |
| `proc.detail` | UI→SVC | 单进程重字段 + 线程列表 |
| `proc.set_priority` / `set_affinity` / `set_cpuset` / `set_eco` / `set_io` / `set_memory` | UI→SVC | 带 `(pid, start_time)`、`expected_current`（乐观锁）、`reason` |
| `proc.revert` | UI→SVC | 按 `adjustment_id` 撤销 |
| `proc.restore_all` | UI→SVC | scope |
| `rule.list` / `rule.upsert` / `rule.delete` / `rule.test` / `rule.import` / `rule.export` | UI→SVC | `rule.test` 为 dry-run |
| `automation.get` / `automation.set` | UI→SVC | ProBalance、电源、空闲、唤醒 |
| `event.query` | UI→SVC | 过滤 + 游标分页 |
| `diag.collect` | UI→SVC | 生成诊断包（本地） |
| `power.plan.list` / `power.plan.set` | UI→SVC | 读/切电源计划（overlay 优先） |

**没有**：`run_command`、`open_path`、`eval`、任意文件读写、按 PID 直接结束进程。结束进程是独立命令 `proc.terminate`，需前端确认令牌、关键进程名单校验与审计。

### 10.3 事件推送

```json
{ "v":1, "seq": 88421, "type":"adjust.apply",
  "ts": 1790000000123, "pid": 4412, "startTime": 133400000000000000,
  "image": "chrome.exe", "action":"priority",
  "before":"normal", "after":"belowNormal",
  "reason": {"kind":"proBalance","observed":{"cpu":31.4,"totalCpu":82.1,"p95":61}},
  "undoToken":"a1b2…" }
```

### 10.4 错误模型

```rust
enum ErrorCode {
  Unauthorized, StaleTarget, NotFound, AccessDenied, ProtectedProcess,
  Unsupported, Conflict, RateLimited, Busy, Internal,
}
```

UI 把 `AccessDenied` 映射为"需要管理员权限或后台服务未运行"，把 `ProtectedProcess` 映射为"系统保护进程，无法调整"，绝不显示裸 `0x5`。

---

## 11. 权限与安全

### 11.1 服务最小权限

- 以 `LocalSystem` 运行（必需）；启动后**只保留**：`SeDebugPrivilege`、`SeIncreaseBasePriorityPrivilege`、`SeChangeNotifyPrivilege`；显式禁用其余可禁用特权。
- 进程缓解策略：DEP、ASLR、CFG、`ProcessSignaturePolicy`（仅 Microsoft/自有签名）、`ProcessMitigationOptions` 禁止动态代码（Rust 无 JIT，可开 ACG）。
- 服务二进制放在 `Program Files`，ACL 仅管理员可写；服务配置 `SERVICE_CONFIG_FAILURE_ACTIONS` 三次重启。

### 11.2 连接鉴权（每次连接与每次写操作）

1. `GetNamedPipeClientProcessId` → 打开客户端进程 → 校验镜像路径与签名者（必须是我们签名的 `aequalis-ui.exe`）。
2. `ImpersonateNamedPipeClient` 取客户端 SID；写操作时取**目标进程所有者 SID**，要求相同，除非客户端属于 Administrators。
3. 会话校验：不同会话默认只能操作本会话进程（可配置）。
4. 失败一律 `Unauthorized`，并写审计事件（含客户端 PID/路径）。

> 仅靠管道 ACL 不够：任何以该用户身份运行的恶意程序都能连上管道。**签名 + 所有权校验**才是真正的边界。

### 11.3 危险操作清单

| 操作 | 额外要求 |
| --- | --- |
| 设为"实时"优先级 | 二次确认 + 说明"可能导致系统无响应"；服务记录；10 分钟后提示仍未降级 |
| 结束进程 | 独立命令 + 前端确认 + 关键进程名单拒绝 + 记录 |
| 禁止运行（Disallowed） | 需输入进程名确认；仅对之后启动生效；可随时撤销 |
| CPU 限速（Job） | 默认关闭；检测到反作弊/启动器/服务时拒绝；明确"可能影响子进程" |
| 切换电源计划 | 记录原计划；提供"恢复原计划" |

### 11.4 隐私

- 默认零网络请求；更新检查可关。
- 诊断包列出内容清单（进程列表、规则、事件、日志、系统信息），**不包含**命令行、用户名、文件内容；导出前预览。
- 事件库不记录命令行（可配），不记录窗口标题。

---

## 12. 性能预算

| 指标 | 预算 | 测量点 |
| --- | --- | --- |
| 服务 CPU（8 核 / 500 进程 / 1 Hz） | p95 < 1.0% 单核 | 服务自报 + ETW |
| 服务 RSS | < 100 MB | 自报 |
| UI CPU（可见，1 Hz 刷新） | < 2% 单核 | 任务管理器对照 |
| UI RSS | < 250 MB（WebView 含） | 同上 |
| 进程创建 → 规则生效 | p95 < 300 ms | 集成测试（ETW 打点） |
| IPC 快照带宽 | < 120 KB/s | 帧计数 |
| 事件写入 | p99 < 5 ms | 计时 |
| 冷启动到可交互 | < 1.2 s | 启动打点 |
| 72h RSS 漂移 | < 5% | 浸泡测试 |

---

## 13. 测试策略

| 层 | 内容 | 工具 |
| --- | --- | --- |
| 单元 | 规则匹配真值表、掩码运算（含 >64 核）、优先级映射、状态机、撤销冲突 | `cargo test` + `proptest` |
| 契约 | IPC 消息 schema 双向兼容、版本协商、错误码 | `insta` 快照 |
| 集成 | 合成进程：CPU 燃烧器、子进程树、Job 嵌套、被挂起进程、受保护进程 | 自建 `testkit` |
| 故障注入 | 杀服务、断管道、DB 锁、ETW 失败、权限拒绝、进程在应用中途退出 | 脚本 + 注入点 |
| 浸泡 | 72h × 3 场景（游戏+直播 / 编译 / 办公） | 自动化 + 指标快照 |
| 安全 | 管道 fuzz、越权 PID、伪造客户端、路径穿越、超大帧 | `cargo-fuzz` + 手工用例 |
| UI | 视觉回归（1600×1000 / 1440×900 / 200% 缩放）、键盘全流程、空/错/载入态 | Playwright + Edge |
| 真机 | Win10 22H2 / Win11 23H2/24H2/25H2；混合架构；双 CCD；≥64 逻辑核 | 手工清单 |

**确定性**：ProBalance 与规则对账接受注入的 `Clock` 与 `SystemProbe` trait，用录制的轨迹做回放测试（避免"跑一次看运气"）。

---

## 14. 部署与目录

```text
C:\Program Files\Aequalis\
├─ aequalis-ui.exe
├─ aequalis-host.exe
├─ aequalis-svc.exe
├─ aequalis-elevate.exe
└─ resources\…

C:\ProgramData\Aequalis\
├─ aequalis.db
├─ logs\svc-YYYYMMDD.jsonl
├─ diag\            （用户导出的诊断包）
└─ crash\           （本地崩溃转储，可关）

%LocalAppData%\Aequalis\
├─ ui-prefs.json    （窗口位置、主题、列宽）
└─ cache\           （签名缓存、图标）
```

便携模式（未安装服务）：数据库退到 `%LocalAppData%\Aequalis\portable.db`，只能管理当前用户进程，功能降级并在 UI 顶部常驻说明。

---

## 15. 待验证与开放问题

1. ETW 消费者在 500 进程/秒创建风暴下的丢事件率（M0 实测）。
2. `SetProcessInformation(ProcessPowerThrottling)` 在 Win10 22H2 上的实际可观察效果。
3. I/O 优先级的未文档化路径是否稳定（需 ADR 特批）；失败时的 UI 表达。
4. 处理器组 > 64 逻辑核时，亲和性 UI 的交互模型（按组编辑 vs 组内掩码）。
5. 反作弊对 `OpenProcess(PROCESS_SET_INFORMATION)` 的容忍度（M0 起持续测试）。
6. 服务升级时数据库迁移的原子性（失败回滚策略）。
7. 是否需要"规则模板市场"（1.x，涉及内容审核与签名）。
