import "./settings.css";
import type { ServiceStatus } from "./types";

export default function SettingsPage({
  autostart,
  overlay,
  serviceStatus,
  onAutostart,
  onOverlay,
  onInstallService,
}: {
  autostart: boolean;
  overlay: boolean;
  serviceStatus: ServiceStatus | null;
  onAutostart: (enabled: boolean) => void;
  onOverlay: (visible: boolean) => void;
  onInstallService: () => void;
}) {
  const system = serviceStatus?.system ?? false;
  const elevated = serviceStatus?.elevated ?? false;
  const serviceLabel = !serviceStatus?.connected
    ? "服务未连接"
    : system
      ? "系统服务"
      : elevated
        ? "管理员进程"
        : "普通用户";

  return (
    <section className="page settings-page">
      <div className="eyebrow">— 工作台 / 设置</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>设置</h1>
          </div>
          <p className="page-sub">启动方式、托盘与悬浮窗。</p>
        </div>
      </div>

      <div className="settings-list">
        <div className="setting-row">
          <div>
            <b>后台服务身份</b>
            <p>
              FPS 使用内核 ETW 的 Present 事件，Windows 只允许管理员/SYSTEM
              启动这类会话。安装为系统服务后会自动获得权限，应用无需以管理员运行。
            </p>
          </div>
          <div className="setting-actions">
            <span
              className={`setting-pill ${
                system || elevated ? "is-ok" : "is-warn"
              }`}
            >
              {serviceLabel}
              {system || elevated ? " · FPS 可用" : " · FPS 不可用"}
            </span>
            {!system && !elevated ? (
              <button className="btn small" onClick={onInstallService}>
                安装为系统服务
              </button>
            ) : null}
          </div>
        </div>

        <div className="setting-row">
          <div>
            <b>开机自启动</b>
            <p>写入当前用户的启动项，登录后以「仅托盘」方式启动，不弹出主窗口。</p>
          </div>
          <button
            className={`toggle ${autostart ? "on" : ""}`}
            onClick={() => onAutostart(!autostart)}
            aria-pressed={autostart}
            aria-label="切换开机自启动"
          >
            <i />
          </button>
        </div>

        <div className="setting-row">
          <div>
            <b>帧率 / 占用悬浮窗</b>
            <p>
              透明、置顶、鼠标穿透的小窗，显示 CPU、内存与帧率；点击不会挡住游戏。
              左上角固定位置，可从托盘菜单或这里开关。FPS 由服务通过 ETW 统计
              （需管理员/SYSTEM 运行服务）；未启用时显示 `—`。
            </p>
          </div>
          <button
            className={`toggle ${overlay ? "on" : ""}`}
            onClick={() => onOverlay(!overlay)}
            aria-pressed={overlay}
            aria-label="切换悬浮窗"
          >
            <i />
          </button>
        </div>

        <div className="setting-row">
          <div>
            <b>关闭主窗口 = 收进托盘</b>
            <p>
              右上角关闭不再退出进程；从托盘菜单「显示主窗口」恢复，托盘菜单「退出」才真正退出。
            </p>
          </div>
          <span className="setting-state">已启用</span>
        </div>

        <div className="setting-row">
          <div>
            <b>悬浮窗鼠标穿透</b>
            <p>悬浮窗启用 WS_EX_TRANSPARENT，点击直接落到下面的游戏/窗口，不会有交互。</p>
          </div>
          <span className="setting-state">已启用</span>
        </div>
      </div>

      <div className="panel muted-panel">
        <div className="panel-head">托盘菜单</div>
        <p className="panel-text">
          显示主窗口 · 切换性能模式 · 显示/隐藏悬浮窗 · 退出。自动启动时使用
          <span className="mono"> --tray</span> 参数，只显示托盘图标。
        </p>
      </div>
    </section>
  );
}
