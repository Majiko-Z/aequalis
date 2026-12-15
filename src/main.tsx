import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import App from "./App";
import Overlay from "./Overlay";
import "./styles.css";

const isOverlay =
  typeof window !== "undefined" &&
  "__TAURI_INTERNALS__" in window &&
  getCurrentWebviewWindow().label === "overlay";

if (isOverlay) {
  document.documentElement.classList.add("overlay-mode");
}

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isOverlay ? <Overlay /> : <App />}</React.StrictMode>,
);
