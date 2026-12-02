import "./boot-error";
import React from "react";
import ReactDOM from "react-dom/client";
import "./styles/index.css";
import { App } from "./app/App";

// App chrome should not show the web page context menu (design review #1, P2-9).
window.addEventListener("contextmenu", (e) => {
  const t = e.target as HTMLElement | null;
  const editable = t?.closest("input, textarea, [contenteditable='true'], .allow-context-menu");
  const hasSelection = (window.getSelection()?.toString() ?? "").length > 0;
  if (!editable && !hasSelection) e.preventDefault();
});

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
