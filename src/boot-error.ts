/**
 * Imported first by main.tsx so it evaluates before any other module. If the
 * app fails to start (a module throws during load, or bootstrap rejects before
 * React mounts), show a readable message instead of a blank window.
 */
function show(message: string) {
  const root = document.getElementById("root");
  if (!root || root.childElementCount > 0) return;
  const box = document.createElement("div");
  box.setAttribute("role", "alert");
  box.style.cssText =
    "font:14px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',system-ui,sans-serif;max-width:560px;margin:15vh auto;padding:0 24px;color:#5A564F";
  const h = document.createElement("h1");
  h.textContent = "StudySpace couldn't start";
  h.style.cssText = "font-size:19px;font-weight:600;color:#1D1C1A;margin:0 0 8px";
  const p = document.createElement("p");
  p.textContent = "Your data is safe. Please restart StudySpace; if this keeps happening, copy the details below into a bug report.";
  const pre = document.createElement("pre");
  pre.textContent = message;
  pre.style.cssText = "white-space:pre-wrap;font:12px ui-monospace,Menlo,Consolas,monospace;background:rgba(29,28,26,.05);padding:12px;border-radius:8px;margin-top:12px";
  box.append(h, p, pre);
  root.append(box);
}

window.addEventListener("error", (e) => show(`${e.message}\n${e.filename ?? ""}:${e.lineno ?? ""}`));
window.addEventListener("unhandledrejection", (e) => {
  const r = e.reason as { message?: string; stack?: string } | string | undefined;
  show(typeof r === "string" ? r : `${r?.message ?? "Unknown error"}\n${r?.stack ?? ""}`);
});

export {};
