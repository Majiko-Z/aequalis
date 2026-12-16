import { useSyncExternalStore } from "react";

export type Language = "zh" | "en";

const STORAGE_KEY = "aequalis.language";

const translations: Record<string, string> = {
  // Shell / navigation
  "总览": "Overview",
  "进程": "Processes",
  "规则": "Rules",
  "自动化": "Automation",
  "性能": "Performance",
  "事件": "Events",
  "设置": "Settings",
  "快速视图": "Quick views",
  "场景预设": "Scenarios",
  "受管": "Managed",
  "高占用": "High CPU",
  "系统关键": "Critical",
  "拒绝访问": "Access denied",
  "游戏 · 只用 P 核": "Gaming · P-cores only",
  "创作 · 编译限核": "Creation · compile affinity",
  "服务已连接": "Service connected",
  "预览模式": "Preview mode",
  "本地采样": "Local sampling",
  "本地账户": "Local account",
  "采样 1 Hz": "Sampling 1 Hz",
  "服务运行中": "Service running",
  "搜索进程、路径或 PID…": "Search process, path, or PID…",
  "全部": "All",
  "新建规则": "New rule",
  "内存": "Memory",
  "状态": "Status",
  "无法读取路径": "path unavailable",
  "外部修改": "Externally modified",
  "可管理": "Manageable",
  "没有匹配的进程": "No matching processes",
  "换个关键词，或切回「全部」。": "Try another keyword, or switch back to All.",
  "选一个进程": "Select a process",
  "右侧会显示它的实时曲线、调度属性与可执行的操作。": "Its live chart, scheduling attributes and available actions will appear here.",
  "选择 ·": "select ·",
  "清除搜索": "clear search",
  "句柄可打开": "Handle available",
  "路径不可读": "Path unavailable",
  "关闭检查器": "Close inspector",
  "线程": "Threads",
  "句柄": "Handles",
  "会话": "Session",
  "调度": "Scheduling",
  "应用中…": "Applying…",
  "即时生效": "Applies immediately",
  "实时": "Realtime",
  "P 核": "P-cores",
  "E 核": "E-cores",
  "逻辑处理器": "Logical processors",
  "应用亲和性": "Apply affinity",
  "锁定核心会覆盖 Thread Director 的能效调度；想要「偏好」而不是「锁定」，后续版本改用 CPU 集。": "Pinning cores overrides Thread Director efficiency decisions; use CPU Sets for preference instead of a hard lock.",
  "钉住为规则": "Pin as rule",
  "刷新线程": "Refresh threads",
  "CPU 上限": "CPU limit",
  "Job 硬上限": "Job hard cap",
  "应用": "Apply",
  "移除": "Remove",
  "按整机 CPU 百分比限制；部分反作弊或已在不可嵌套 Job 中的进程会拒绝。": "Limits CPU as a percentage of the whole machine. Some anti-cheat or non-nestable Job processes may reject it.",
  "更多调度": "More scheduling",
  "开": "On",
  "关": "Off",
  "Efficiency Mode 会让进程使用低功耗调度（EcoQoS）；I/O 与内存优先级会立即写入账本，可在事件页撤销。": "Efficiency Mode uses low-power scheduling (EcoQoS). I/O and memory priority changes are written to the ledger and can be undone.",
  "适配器偏好": "Adapter preference",
  "跟随系统": "System default",
  "省电 GPU": "Power-saving GPU",
  "高性能 GPU": "High-performance GPU",
  "GPU 优先级通过 D3DKMT 设置；“适配器偏好”写入当前用户 UserGpuPreferences，目标进程需重启后生效。": "GPU priority uses D3DKMT. Adapter preference is stored in the current user's UserGpuPreferences and applies after the target restarts.",
  "软亲和，不替代硬掩码": "Soft affinity, not a replacement for the hard mask",
  "清除": "Clear",
  "等待 CPU 拓扑。": "Waiting for CPU topology.",
  "CPU Sets 是推荐集，调度器仍可在空闲时使用其他核；要硬隔离请用上面的亲和性掩码。": "CPU Sets are a recommendation; the scheduler may still use other cores when idle. Use the affinity mask above for a hard restriction.",
  "读取中…": "Loading…",
  "没有可读取的线程。": "No threads available.",
  "线程亲和性掩码（十六进制）": "Thread affinity mask (hex)",
  "优先级与提升开关作用于单个线程；亲和性输入十六进制掩码并失焦生效。系统关键进程拒绝修改。": "Priority and the boost switch apply per thread. Enter a hex affinity mask and blur to apply. Critical processes reject changes.",
  "进程控制": "Process control",
  "挂起 / 恢复": "Suspend / Resume",
  "已挂起": "Suspended",
  "运行中": "Running",
  "恢复进程": "Resume process",
  "挂起进程": "Suspend process",
  "挂起会暂停目标的全部线程；挂起后仍可在本检查器里恢复。系统关键/无权限进程不可操作。": "Suspending pauses all threads of the target. You can resume it from this inspector. Critical or inaccessible processes cannot be changed.",
  "详情": "Details",
  "父进程": "Parent process",
  "启动时间": "Start time",
  "CPU 时间": "CPU time",
  "私有内存": "Private memory",
  "I/O 读 / 写": "I/O read / write",
  "恢复系统默认": "Restore defaults",
  "结束进程树": "End process tree",
  "写入通过 aequalis-svc 执行（本地模式下直接调用 Win32）。每次改动都会回执。": "Writes go through aequalis-svc (or directly via Win32 in local mode). Every change is acknowledged.",
  "该进程受保护或权限不足，当前无法调整。": "This process is protected or access is denied, so it cannot be changed.",
  "切换线程优先级提升": "Toggle thread priority boost",
  "导出规则": "Export rules",
  "导入规则": "Import rules",
  "等待快照": "Waiting for snapshot",
  "名称": "Name",
  "匹配方式": "Match by",
  "匹配模式": "Pattern",
  "保存中…": "Saving…",
  "保存规则": "Save rule",
  "仅当前台时应用": "Apply only when foreground",
  "电源条件": "Power source",
  "不限": "Any",
  "仅交流电": "AC only",
  "仅电池": "Battery only",
  "最多实例": "Max instances",
  "条件不满足时跳过；条件失效会恢复原值": "Skipped when unmet; original values are restored when the condition turns false",
  "退出后重启（应用在线时）": "Restart on exit (while app is online)",
  "不启用": "Disabled",
  "持续": "Duration",
  "秒": "s",
  "动作": "Action",
  "降低优先级": "Lower priority",
  "终止进程": "Terminate process",
  "仅记录": "Log only",
  "不设置": "Not set",
  "不改变优先级": "Leave priority",
  "不改变亲和性": "Leave affinity",
  "开启": "On",
  "关闭": "Off",
  "全部逻辑核": "All logical processors",
  "仅 P 核": "P-cores only",
  "仅 E 核": "E-cores only",
  "CPU Sets（软亲和）": "CPU Sets (soft affinity)",
  "GPU 优先级": "GPU priority",
  "I/O 优先级": "I/O priority",
  "内存优先级": "Memory priority",
  "输入匹配模式后显示影响面。": "Enter a pattern to preview its impact.",
  "至少选择一个动作（优先级、亲和性、实例上限、Watchdog、保活或 CPU 上限）。": "Choose at least one action (priority, affinity, instance limit, Watchdog, keep-running or CPU limit).",
  "当前匹配": "Matched",
  "个进程": "processes",
  "等": "",
  "规则冲突": "Rule conflicts",
  "（另有": "(+",
  "条）": "more)",
  "匹配": "Match",
  "命中": "Hits",
  "还没有规则": "No rules yet",
  "在上方创建，或在进程检查器里点「钉住为规则」。": "Create one above, or use Pin as rule in the process inspector.",
  "进程名": "Process name",
  "路径": "Path",
  "前台": "Foreground",
  "交流电": "AC",
  "电池": "Battery",
  "最多": "Max",
  "保活": "Keep running",
  "看门狗": "Watchdog",
  "停用规则": "Disable rule",
  "启用规则": "Enable rule",
  "立即应用": "Apply now",
  "删除": "Delete",
  "规则如何生效": "How rules are applied",
  "新出现": "new",
  "的进程执行；每次调整都写入账本，来源标为": " processes. Every adjustment is written to the ledger with source",
  "。停用规则不会回滚已生效的调整，可在事件页撤销。": ". Disabling a rule does not roll back adjustments already applied; undo them from Events.",
  "个逻辑处理器": "logical processors",
  "当前生效": "Active",
  "服务不可用": "Service unavailable",
  "读取电源计划需要后台服务。": "Power plans require the backend service.",
  "「性能模式」即切换到高性能计划；也可直接选择平衡/节能。写入系统当前电源方案，不修改计划内容。": "Performance mode switches to the High performance plan; Balanced and Power saver are also available. It changes the active plan only.",
  "性能叠加": "Performance overlay",
  "最大性能": "Maximum performance",
  "使用 Windows 电源模式叠加（Power Overlay），不改写用户当前电源计划。": "Uses the Windows power overlay without changing the active power plan.",
  "保持唤醒": "Keep awake",
  "阻止睡眠": "Prevent sleep",
  "使用 SetThreadExecutionState 阻止系统睡眠；屏幕仍可关闭。": "Uses SetThreadExecutionState to prevent system sleep; the display can still turn off.",
  "高精度定时器": "High-resolution timer",
  "系统默认": "System default",
  "请求 NtSetTimerResolution(5000)；Windows 10/11 的计时器分辨率行为可能按进程生效。": "Requests NtSetTimerResolution(5000). Timer resolution behavior on Windows 10/11 may be per process.",
  "高负载时把连续 3 秒占用超过 2% 的后台进程降到「低于正常」，负载回落后恢复原优先级；前台进程不动，系统关键进程不动。": "When system load is high, background processes using over 2% CPU for 3 seconds are lowered to Below normal and restored when load drops. Foreground and critical processes are left alone.",
  "触发阈值": "Trigger threshold",
  "最多压制": "Max restrained",
  "个": "count",
  "系统 CPU": "System CPU",
  "切换性能叠加": "Toggle performance overlay",
  "切换保持唤醒": "Toggle keep awake",
  "切换高精度定时器": "Toggle high-resolution timer",
  "切换 ProBalance": "Toggle ProBalance",
  "切换自动内存整理": "Toggle auto memory trim",
  "切换游戏模式": "Toggle gaming mode",
  "支持": "Supports",
  "最长保持": "Max hold",
  "最久保持": "Max hold",
  "排除名单": "Exclusions",
  "自动调整写入账本，来源标记为": "Automatic adjustments are written to the ledger with source",
  "服务与前台子进程不会被压制。": "Services and foreground child processes are not restrained.",
  "智能内存整理": "Smart memory trim",
  "对工作集超过阈值的可管理进程回收工作集。前台正在使用的程序不会被强制整理。": "Trims the working set of manageable processes above the threshold. The foreground process is not trimmed.",
  "立即整理": "Trim now",
  "阈值": "Threshold",
  "自动整理": "Auto trim",
  "每": "Every",
  "分钟": "minutes",
  "整理阈值": "Trim threshold",
  "自动整理默认关闭，只对工作集超过阈值的进程执行；结果写入服务日志。": "Auto trim is off by default and only trims processes above the threshold; results go to the service log.",
  "默认动作": "Default actions",
  "仅新进程": "New processes only",
  "没有规则命中时，新出现的进程使用这里的默认值；不会覆盖已有进程，也不影响手动调整。": "New processes use these defaults when no rule matches. Existing processes and manual changes are untouched.",
  "默认优先级": "Default priority",
  "默认亲和性": "Default affinity",
  "自定义（保留）": "Custom (keep)",
  "默认动作来源标记为": "Default actions are tagged with source",
  "可在事件页撤销。": "and can be undone from Events.",
  "游戏模式": "Gaming mode",
  "前台触发": "Foreground triggered",
  "前台进程匹配列表时切到「最大性能」叠加；匹配消失后恢复。只改叠加，不切换用户电源计划。": "Switches to Maximum performance overlay when the foreground process matches the list, and restores when it leaves. Only the overlay changes.",
  "启用": "Enabled",
  "游戏列表": "Game list",
  "通配；": "wildcards;",
  "依赖服务取到前台进程（SYSTEM 服务时由 UI 传入）。": "Uses the service foreground PID (the UI passes it when the service runs as SYSTEM).",
  "当前状态": "Current status",
  "服务": "Service",
  "采样": "Sampling",
  "内存占用": "Memory usage",
  "服务说明": "Service notes",
  "性能叠加已开启": "Performance overlay enabled",
  "性能叠加已关闭": "Performance overlay disabled",
  "不改写当前电源计划": "does not change the active power plan",
  "切换性能叠加失败": "Failed to toggle performance overlay",
  "谁在吃 CPU": "Top CPU users",
  "近 1 秒 · 前 5": "last second · top 5",
  "进程表、规则、ProBalance、电源计划、内存整理与悬浮窗已打通；历史曲线与诊断包按里程碑接入。": "Process table, rules, ProBalance, power plans, memory trimming and the overlay are connected; history charts and diagnostics are scheduled for later milestones.",
  "按里程碑接入；当前版本先打通「进程 → 调度 → 回执」这条垂直切片。": "Connected by milestone; this version completes the process → scheduling → acknowledgement vertical slice.",
  "按路径、发布者或哈希匹配，一个应用一条规则；支持模拟、冲突检测与导入导出。": "Match by path, publisher or hash; one rule per app, with simulation, conflict detection and import/export.",
  "ProBalance、电源与性能模式、空闲省电。每条自动决策都会带原因、数值与撤销入口。": "ProBalance, power and performance modes, idle power saving. Every automated decision includes a reason, values and an undo entry.",
  "5 分钟到 7 天的 CPU、内存、响应性曲线，以及自动化事件标记。": "CPU, memory and responsiveness charts from 5 minutes to 7 days, with automation event markers.",
  "服务安装、采样频率、快捷键、外观与诊断包。": "Service installation, sampling rate, shortcuts, appearance and diagnostics.",
  "本地/预览模式没有服务账本；启动 aequalis-svc 后这里会记录每次写入。": "Local/preview mode has no service ledger. Start aequalis-svc to record every write here.",
  "时间": "Time",
  "类型": "Type",
  "变化": "Change",
  "结果": "Result",
  "还没有事件": "No events yet",
  "在进程页改一次优先级，这里就会出现一条带前值的记录。": "Change a priority on the Processes page and a record with the previous value will appear here.",
  "调整": "Adjustment",
  "已生效": "Applied",
  "已撤销": "Undone",
  "冲突": "Conflict",
  "失败": "Failed",
  "账本规则": "Ledger rules",
  "每次写入先记账再执行；撤销会校验当前值是否仍等于账本里的「后值」，不一致就拒绝并提示冲突，而不是盲目写回。记录保存在": "Each write is recorded before execution. Undo checks that the current value still equals the ledger's after-value and otherwise reports a conflict instead of writing blindly. Records are stored in",
  "默认": "Default",
  "性能页已就绪": "Performance page ready",
  "电源计划、ProBalance 与内存整理均由后台服务执行": "Power plans, ProBalance and memory trimming are executed by the backend service",
  "当前范围": "Current scope",
  "导出快照": "Export snapshot",
  "服务未连接": "Service unavailable",

  // Settings
  "工作台 / 设置": "Workbench / Settings",
  "启动方式、托盘与悬浮窗。": "Startup, tray and overlay.",
  "后台服务身份": "Backend service identity",
  "系统服务": "System service",
  "管理员进程": "Elevated process",
  "普通用户": "Standard user",
  "不可用": "Unavailable",
  "可用": "Available",
  "安装为系统服务": "Install as a Windows service",
  "FPS 使用内核 ETW 的 Present 事件，Windows 只允许管理员/SYSTEM 启动这类会话。安装为系统服务后会自动获得权限，应用无需以管理员运行。": "FPS uses the kernel ETW Present event. Windows only allows administrators/SYSTEM to start this session. Installing the service grants the required access without running the UI elevated.",
  "开机自启动": "Start with Windows",
  "写入当前用户的启动项，登录后以「仅托盘」方式启动，不弹出主窗口。": "Writes the current user's Run entry. On sign-in the app starts tray-only, without opening the main window.",
  "切换开机自启动": "Toggle start with Windows",
  "帧率 / 占用悬浮窗": "FPS / usage overlay",
  "透明、置顶、鼠标穿透的小窗，显示 CPU、内存与帧率；点击不会挡住游戏。左上角固定位置，可从托盘菜单或这里开关。FPS 由服务通过 ETW 统计（需管理员/SYSTEM 运行服务）；未启用时显示 —。": "A transparent, topmost, click-through overlay showing CPU, memory and FPS. Clicking never blocks the game. It is fixed at the top-left and can be toggled from the tray or here. FPS is counted by the service over ETW (requires admin/SYSTEM); without it the value shows —.",
  "切换悬浮窗": "Toggle overlay",
  "关闭主窗口 = 收进托盘": "Close main window = minimize to tray",
  "右上角关闭不再退出进程；从托盘菜单「显示主窗口」恢复，托盘菜单「退出」才真正退出。": "Closing no longer exits the process. Use Show main window from the tray to restore, or Quit to actually exit.",
  "已启用": "Enabled",
  "悬浮窗鼠标穿透": "Overlay click-through",
  "悬浮窗启用 WS_EX_TRANSPARENT，点击直接落到下面的游戏/窗口，不会有交互。": "The overlay uses WS_EX_TRANSPARENT so clicks pass through to the game/window beneath.",
  "软件更新": "Software update",
  "当前版本": "Current version",
  "检查更新": "Check for updates",
  "检查中…": "Checking…",
  "尚未检查": "Not checked yet",
  "当前已是最新版本": "Already up to date",
  "安装中…": "Installing…",
  "更新源：": "Update source:",
  "更新包使用 Tauri 签名校验；下载与安装需要服务/应用权限。": "Update packages are verified with Tauri signatures. Download and install need service/app permission.",
  "托盘菜单": "Tray menu",
  "显示主窗口 · 切换性能模式 · 显示/隐藏悬浮窗 · 退出。自动启动时使用": "Show main window · Toggle performance mode · Show/hide overlay · Quit. At sign-in it uses",
  "参数，只显示托盘图标。": "to start tray-only.",
  "界面语言": "Interface language",
  "中文": "简体中文",
  "English": "English",
  "中文 / English（界面语言设置保存在本机）": "Chinese / English (stored locally)",
  "检测到系统服务：自动更新前请确保安装器获得管理员权限，必要时先停止 AequalisSvc。": "System service detected: make sure the installer is elevated for updates and stop AequalisSvc if necessary.",
  "等待前台窗口": "Waiting for foreground window",
  "最近：": "Latest:",
  "最后更新": "Last update",
  "撤销": "Undo",
  "优先级": "Priority",
  "亲和性": "Affinity",
  "挂起": "Suspend",
  "恢复": "Resume",
  "进程名（支持 * ?）": "Process name (supports * ?)",
  "完整路径": "Full path",
  "命令行": "Command line",
  "发布者（公司名）": "Publisher (company)",
  "电源计划": "Power plan",
  "平衡": "Balanced",
  "高性能": "High performance",
  "节能": "Power saver",
  "逻辑核": "Logical CPUs",
  "暂无最近操作": "No recent operations",
  "核": "cores",
  "未命名规则": "Untitled rule",
  "保存规则失败": "Failed to save rule",
  "切换规则失败": "Failed to toggle rule",
  "应用规则失败": "Failed to apply rule",
  "删除规则失败": "Failed to delete rule",
  "规则已导出": "Rules exported",
  "导出规则失败": "Failed to export rules",
  "导入规则失败": "Failed to import rules",
  "撤销失败": "Undo failed",
  "创建规则失败": "Failed to create rule",
  "保存设置失败": "Failed to save settings",
  "设置 CPU 上限失败": "Failed to set CPU limit",
  "设置 Efficiency Mode 失败": "Failed to set Efficiency Mode",
  "设置 I/O 优先级失败": "Failed to set I/O priority",
  "设置内存优先级失败": "Failed to set memory priority",
  "设置 CPU Sets 失败": "Failed to set CPU Sets",
  "挂起/恢复失败": "Failed to suspend/resume",
  "设置 GPU 优先级失败": "Failed to set GPU priority",
  "GPU 适配器偏好已保存": "GPU adapter preference saved",
  "对之后启动/重新初始化的进程生效；必要时重启目标进程": "Applies to subsequently launched/reinitialized processes; restart the target if necessary",
  "设置 GPU 适配器偏好失败": "Failed to save GPU adapter preference",
  "内存整理完成": "Memory trim complete",
  "内存整理失败": "Memory trim failed",
  "已开启开机自启动": "Start with Windows enabled",
  "已关闭开机自启动": "Start with Windows disabled",
  "登录后以托盘模式启动": "Starts tray-only after sign-in",
  "悬浮窗已显示": "Overlay shown",
  "悬浮窗已隐藏": "Overlay hidden",
  "鼠标穿透，不挡操作": "Click-through, never blocks input",
  "切换悬浮窗失败": "Failed to toggle overlay",
  "已请求管理员权限": "Administrator permission requested",
  "安装系统服务失败": "Failed to install system service",
  "更新自启动失败": "Failed to update autostart",
  "切换电源计划失败": "Failed to switch power plan",
  "系统电源计划已更新": "System power plan updated",
  "已记入事件账本": "written to the event ledger",
  "账本已更新": "ledger updated",
  "规则在服务启动时对现有进程执行一次，之后只对": "Rules run once against existing processes at service start, then only against ",
  "低": "Low",
  "很低": "Very low",
  "中": "Medium",
  "最低": "Lowest",
  "最高": "Highest",
  "正常": "Normal",
  "高于正常": "Above normal",
  "低于正常": "Below normal",
  "空闲": "Idle",
  "高": "High",
  "关键": "Critical",
  "浏览器预览": "Browser preview",
  "工作台 / 规则": "Workbench / Rules",
  "一个应用一条规则：匹配后自动设置优先级与亲和性；进程启动时应用，写入账本。": "One rule per app: automatically apply priority and affinity on launch; every change is written to the ledger.",
  "工作台 / 性能": "Workbench / Performance",
  "整体占用、电源计划、ProBalance 与内存整理。": "System usage, power plans, ProBalance and memory trimming.",
  "工作台 / 进程": "Workbench / Processes",
  "按名字、路径或 PID 找到它；改优先级、绑核心。每一次改动都由服务执行并回执。": "Find a process by name, path or PID, then adjust priority or core affinity. Every change is executed and acknowledged by the service.",
  "工作台 / 总览": "Workbench / Overview",
  "系统现在怎么样，谁在吃 CPU，服务是否在跑。": "How the system is doing, who is using CPU, and whether the service is running.",
  "工作台 / 事件": "Workbench / Events",
  "操作账本：谁在什么时候把什么从什么改成了什么，以及能不能撤回。": "Operation ledger: who changed what, when, from what to what, and whether it can be undone.",
};

let language: Language = "zh";
if (typeof window !== "undefined") {
  const stored = window.localStorage.getItem(STORAGE_KEY);
  if (stored === "en" || stored === "zh") language = stored;
  document.documentElement.lang = language === "zh" ? "zh-CN" : "en";
}

const listeners = new Set<() => void>();

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function getLanguage(): Language {
  return language;
}

export function setLanguage(next: Language) {
  language = next;
  if (typeof window !== "undefined") {
    window.localStorage.setItem(STORAGE_KEY, next);
    document.documentElement.lang = next === "zh" ? "zh-CN" : "en";
  }
  listeners.forEach((listener) => listener());
}

export function useLanguage(): Language {
  return useSyncExternalStore(subscribe, getLanguage, getLanguage);
}

export function t(zh: string, en?: string): string {
  if (language === "zh") return zh;
  return en ?? translations[zh] ?? zh;
}

/**
 * The service emits result messages in Chinese. Keep those messages stable for
 * the Chinese UI and translate the common shapes at the UI boundary.
 */
export function localizeServiceMessage(text: string): string {
  if (language === "zh") return text;
  let s = text;
  s = s
    .replace(/已是目标优先级/g, "Already at target priority")
    .replace(/已是目标 GPU 优先级/g, "Already at target GPU priority")
    .replace(/已是目标 CPU Sets/g, "Already at target CPU Sets")
    .replace(/已是目标 Efficiency Mode/g, "Already at target Efficiency Mode")
    .replace(/已是目标 I\/O 优先级/g, "Already at target I/O priority")
    .replace(/已是目标内存优先级/g, "Already at target memory priority")
    .replace(/已是目标线程优先级/g, "Already at target thread priority")
    .replace(/进程已挂起/g, "Process suspended")
    .replace(/进程已恢复/g, "Process resumed")
    .replace(/Efficiency Mode 已开启/g, "Efficiency Mode enabled")
    .replace(/Efficiency Mode 已关闭/g, "Efficiency Mode disabled")
    .replace(/线程优先级提升已开启/g, "Thread priority boost enabled")
    .replace(/线程优先级提升已关闭/g, "Thread priority boost disabled")
    .replace(/条件规则将在下一采样周期按条件应用/g, "Conditional rule will be applied on the next sample")
    .replace(/CPU 上限已设为 (\d+)%/g, "CPU limit set to $1%")
    .replace(/匹配 (\d+) 个进程，调整 (\d+) 个/g, "Matched $1 processes, adjusted $2")
    .replace(/ProBalance 恢复: /g, "ProBalance restored: ")
    .replace(/撤销 /g, "Undo ")
    .replace(/已撤销：/g, "Undone: ")
    .replace(/默认优先级: /g, "Default priority: ")
    .replace(/默认亲和性: /g, "Default affinity: ")
    .replace(/规则「(.*?)」条件失效，恢复原/g, 'Rule "$1" condition expired; restored ')
    .replace(/规则「(.*?)」: /g, 'Rule "$1": ')
    .replace(/线程 (\d+): /g, "Thread $1: ")
    .replace(/线程 (\d+) 亲和性/g, "Thread $1 affinity")
    .replace(/亲和性/g, "Affinity")
    .replace(/未知/g, "Unknown")
    .replace(/不支持撤销的动作/g, "Unsupported undo action")
    .replace(/低于正常/g, "below normal")
    .replace(/高于正常/g, "above normal")
    .replace(/很低/g, "very low")
    .replace(/空闲/g, "idle")
    .replace(/实时/g, "realtime")
    .replace(/关键/g, "critical")
    .replace(/正常/g, "normal")
    .replace(/全部/g, "all")
    .replace(/默认/g, "default")
    .replace(/「/g, '"')
    .replace(/」/g, '"');
  return s;
}

if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    if (event.key === STORAGE_KEY && (event.newValue === "en" || event.newValue === "zh")) {
      language = event.newValue;
      document.documentElement.lang = language === "zh" ? "zh-CN" : "en";
      listeners.forEach((listener) => listener());
    }
  });
}
