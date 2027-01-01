import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import { setLanguage, t, useLanguage } from "./i18n";
import { api } from "./bridge";
import "./settings.css";
import type { ServiceStatus } from "./types";

export default function SettingsPage({
  autostart,
  overlay,
  overlayInteractive,
  serviceStatus,
  onAutostart,
  onOverlay,
  onOverlayInteractive,
  onInstallService,
}: {
  autostart: boolean;
  overlay: boolean;
  overlayInteractive: boolean;
  serviceStatus: ServiceStatus | null;
  onAutostart: (enabled: boolean) => void;
  onOverlay: (visible: boolean) => void;
  onOverlayInteractive: (interactive: boolean) => void;
  onInstallService: () => void;
}) {
  const system = serviceStatus?.system ?? false;
  const elevated = serviceStatus?.elevated ?? false;
  const language = useLanguage();
  const [version, setVersion] = useState("0.1.2");
  const [update, setUpdate] = useState<Update | null>(null);
  const [updateState, setUpdateState] = useState(() => t("尚未检查"));
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [updateFailed, setUpdateFailed] = useState(false);

  useEffect(() => {
    void getVersion()
      .then(setVersion)
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    setUpdateState(t("尚未检查"));
    setUpdateFailed(false);
  }, [language]);

  const checkUpdate = async () => {
    setChecking(true);
    setUpdateFailed(false);
    setUpdateState(t("正在检查…"));
    try {
      const found = await check();
      setUpdate(found);
      setUpdateState(
        found
          ? t(
              `发现新版本 ${found.version}（当前 ${found.currentVersion}）`,
              `Update ${found.version} available (current ${found.currentVersion})`,
            )
          : t("当前已是最新版本"),
      );
    } catch (cause) {
      console.error("Update check failed", cause);
      setUpdate(null);
      setUpdateFailed(true);
      setUpdateState(t("检查更新失败。", "Update check failed."));
    } finally {
      setChecking(false);
    }
  };

  const installUpdate = async () => {
    if (!update) return;
    setInstalling(true);
    setUpdateFailed(false);
    setUpdateState(t(`正在下载 ${update.version}…`, `Downloading ${update.version}…`));
    try {
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          setUpdateState(t(`开始下载 ${update.version}…`, `Starting download ${update.version}…`));
        } else if (event.event === "Progress") {
          const done = event.data.chunkLength ?? 0;
          setUpdateState(
            t(
              `正在下载 ${update.version}… 已下载 ${done} 字节`,
              `Downloading ${update.version}… ${done} bytes`,
            ),
          );
        } else if (event.event === "Finished") {
          setUpdateState(t("下载完成，准备安装…", "Download complete, installing…"));
        }
      });
      setUpdateState(t("安装完成，正在重启…", "Update installed, restarting…"));
      await relaunch();
    } catch (cause) {
      console.error("Update install failed", cause);
      setUpdateFailed(true);
      setUpdateState(
        t("下载或安装更新失败。", "Downloading or installing the update failed."),
      );
      setInstalling(false);
    }
  };
  const serviceLabel = !serviceStatus?.connected
    ? "服务未连接"
    : system
      ? "系统服务"
      : elevated
        ? "管理员进程"
        : "普通用户";

  return (
    <section className="page settings-page">
      <div className="eyebrow">— {t("工作台 / 设置")}</div>
      <div className="page-head">
        <div>
          <div className="page-title">
            <h1>{t("设置")}</h1>
          </div>
          <p className="page-sub">{t("启动方式、托盘与悬浮窗。")}</p>
        </div>
      </div>

      <div className="settings-list">
        <div className="setting-row">
          <div>
            <b>{t("界面语言")}</b>
            <p>{t("中文 / English（界面语言设置保存在本机）")}</p>
          </div>
          <div className="setting-actions">
            <button
              className={`btn small ${language === "zh" ? "primary" : ""}`}
              onClick={() => setLanguage("zh")}
            >
              {t("中文")}
            </button>
            <button
              className={`btn small ${language === "en" ? "primary" : ""}`}
              onClick={() => setLanguage("en")}
            >
              {t("English", "English")}
            </button>
          </div>
        </div>

        <div className="setting-row">
          <div>
            <b>{t("后台服务身份")}</b>
            <p>
              {t("FPS 使用内核 ETW 的 Present 事件，Windows 只允许管理员/SYSTEM 启动这类会话。安装为系统服务后会自动获得权限，应用无需以管理员运行。")}
            </p>
          </div>
          <div className="setting-actions">
            <span
              className={`setting-pill ${
                system || elevated ? "is-ok" : "is-warn"
              }`}
            >
              {t(serviceLabel)}
              {system || elevated ? ` · ${t("FPS 可用", "FPS available")}` : ` · ${t("FPS 不可用", "FPS unavailable")}`}
            </span>
            {!system && !elevated ? (
              <button className="btn small" onClick={onInstallService}>
                {t("安装为系统服务")}
              </button>
            ) : null}
          </div>
        </div>

        <div className="setting-row">
          <div>
            <b>{t("开机自启动")}</b>
            <p>{t("写入当前用户的启动项，登录后以「仅托盘」方式启动，不弹出主窗口。")}</p>
          </div>
          <button
            className={`toggle ${autostart ? "on" : ""}`}
            onClick={() => onAutostart(!autostart)}
            aria-pressed={autostart}
            aria-label={t("切换开机自启动")}
          >
            <i />
          </button>
        </div>

        <div className="setting-row">
          <div>
            <b>{t("帧率 / 占用悬浮窗")}</b>
            <p>
              {t("透明、置顶、鼠标穿透的小窗，显示 CPU、内存与帧率；点击不会挡住游戏。左上角固定位置，可从托盘菜单或这里开关。FPS 由服务通过 ETW 统计（需管理员/SYSTEM 运行服务）；未启用时显示 —。")}
            </p>
          </div>
          <button
            className={`toggle ${overlay ? "on" : ""}`}
            onClick={() => onOverlay(!overlay)}
            aria-pressed={overlay}
            aria-label={t("切换悬浮窗")}
          >
            <i />
          </button>
        </div>

        <div className="setting-row">
          <div>
            <b>{t("关闭主窗口 = 收进托盘")}</b>
            <p>
              {t("右上角关闭不再退出进程；从托盘菜单「显示主窗口」恢复，托盘菜单「退出」才真正退出。")}
            </p>
          </div>
          <span className="setting-state">{t("已启用")}</span>
        </div>

        <div className="setting-row">
          <div>
            <b>{t("悬浮窗可拖动")}</b>
            <p>
              {t(
                "开启后按住悬浮窗可拖动，松开自动保存位置；关闭后鼠标穿透、不可操作，点击会落到下面的游戏/窗口。位置和开关状态会在下次启动时恢复。",
                "On: drag the overlay, and its position is saved. Off: mouse click-through, so input reaches the game/window below. Position and on/off state are restored on the next launch.",
              )}
            </p>
          </div>
          <button
            className={`toggle ${overlayInteractive ? "on" : ""}`}
            onClick={() => onOverlayInteractive(!overlayInteractive)}
            aria-pressed={overlayInteractive}
            aria-label={t("切换悬浮窗可拖动")}
          >
            <i />
          </button>
        </div>
      </div>

      <div className="panel muted-panel">
        <div className="panel-head">{t("软件更新")}</div>
        <p className="panel-text">
          {t("当前版本")} <span className="mono">v{version}</span>. {t("更新源：")}
          <span className="mono">github.com/Majiko-Z/aequalis/releases</span>.{" "}
          {t("更新包使用 Tauri 签名校验；下载与安装需要服务/应用权限。")}
          {system
            ? ` ${t("检测到系统服务：自动更新前请确保安装器获得管理员权限，必要时先停止 AequalisSvc。")}`
            : ""}
        </p>
        <div className="update-actions">
          <button className="btn small" onClick={() => void checkUpdate()} disabled={checking || installing}>
            {checking ? t("检查中…") : t("检查更新")}
          </button>
          {update ? (
            <button className="btn small primary" onClick={() => void installUpdate()} disabled={installing}>
              {installing
                ? t("安装中…")
                : t(`安装 ${update.version} 并重启`, `Install ${update.version} and restart`)}
            </button>
          ) : null}
        </div>
        <p className="panel-text">{updateState}</p>
        {updateFailed ? (
          <>
            <p className="panel-text">
              {t(
                "可能是网络原因。建议直接打开 GitHub 下载页，手动下载安装包进行安装。",
                "This may be a network issue. Open the GitHub downloads page and install the package manually.",
              )}
            </p>
            <div className="update-actions">
              <button
                className="btn small primary"
                onClick={() => void api.openReleasePage()}
              >
                {t("打开 GitHub 下载页", "Open GitHub downloads")}
              </button>
            </div>
          </>
        ) : null}
      </div>

      <div className="panel muted-panel">
        <div className="panel-head">{t("托盘菜单")}</div>
        <p className="panel-text">
          {t("显示主窗口 · 切换性能模式 · 显示/隐藏悬浮窗 · 退出。自动启动时使用")}
          <span className="mono"> --tray</span> {t("参数，只显示托盘图标。")}
        </p>
      </div>
    </section>
  );
}
