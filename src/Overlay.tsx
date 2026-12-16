import { useEffect, useState } from "react";
import { api } from "./bridge";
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

  return (
    <div className="overlay-root" data-lang={language}>
      <div className="ov-fps">
        <b>{metrics?.fps ? metrics.fps.toFixed(0) : "—"}</b>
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
          <b>{metrics?.gpu ? `${metrics.gpu.toFixed(0)}%` : "—"}</b>
        </div>
      </div>
      <div className="ov-name">{metrics?.foreground ?? t("等待前台窗口")}</div>
    </div>
  );
}
