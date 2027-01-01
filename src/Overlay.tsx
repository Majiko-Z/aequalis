import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PhysicalPosition } from "@tauri-apps/api/dpi";
import { api, isTauri } from "./bridge";
import { t, useLanguage } from "./i18n";
import type { OverlayMetrics } from "./types";
import "./overlay.css";

export default function Overlay() {
  const [metrics, setMetrics] = useState<OverlayMetrics | null>(null);
  const language = useLanguage();

  useEffect(() => {
    let alive = true;
    const tick = () => {
      void api
        .overlayMetrics()
        .then((value) => {
          if (alive) setMetrics(value);
        })
        .catch(() => undefined);
    };
    tick();
    const timer = window.setInterval(tick, 1000);
    return () => {
      alive = false;
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    if (!isTauri) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void (async () => {
      try {
        const win = getCurrentWindow();
        const saved = localStorage.getItem("aequalis.overlayPosition");
        if (saved) {
          const position = JSON.parse(saved) as { x?: unknown; y?: unknown };
          if (typeof position.x === "number" && typeof position.y === "number") {
            await win.setPosition(new PhysicalPosition(position.x, position.y));
          }
        }
        const off = await win.onMoved(({ payload }) => {
          if (!disposed) {
            localStorage.setItem(
              "aequalis.overlayPosition",
              JSON.stringify({ x: payload.x, y: payload.y }),
            );
          }
        });
        if (disposed) off();
        else unlisten = off;
      } catch {
        // Position persistence is best-effort; the overlay still works without it.
      }
    })();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    <div
      className="overlay-root"
      data-lang={language}
      data-tauri-drag-region="deep"
      onMouseDown={(event) => {
        if (event.detail === 2) event.stopPropagation();
      }}
    >
      <div className="ov-line">
        <div className="ov-fps">
          <b className={metrics?.fps == null ? "ov-fps-missing" : undefined}>
            {metrics?.fps == null ? (
              <i className="ov-missing-bar" />
            ) : (
              metrics.fps.toFixed(0)
            )}
          </b>
          <span>FPS</span>
        </div>
        <div className="ov-stats">
          <div>
            <span>CPU</span>
            <b>{metrics ? `${metrics.cpu.toFixed(0)}%` : "—"}</b>
          </div>
          <div>
            <span>MEM</span>
            <b>{metrics ? `${metrics.memoryPercent.toFixed(0)}%` : "—"}</b>
          </div>
          <div>
            <span>GPU</span>
            <b>
              {metrics?.gpu != null ? (
                `${metrics.gpu.toFixed(0)}%`
              ) : (
                <i className="ov-missing-bar" />
              )}
            </b>
          </div>
        </div>
      </div>
      <div className="ov-name">{metrics?.foreground ?? t("等待前台窗口")}</div>
    </div>
  );
}
