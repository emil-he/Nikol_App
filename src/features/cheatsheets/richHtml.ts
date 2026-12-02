import DOMPurify from "dompurify";
import katex from "katex";

/**
 * Display-side handling of cheat-sheet rich text. The backend already
 * sanitizes on write (src-tauri/src/domain/rich_text.rs); DOMPurify runs again
 * on render with the same allowlist (defence in depth). Math nodes are stored
 * as `<span data-type="inline-math" data-latex="…">` / `<div data-type="block-math">`
 * (TipTap Mathematics) and rendered with KaTeX here.
 */
const ALLOWED_TAGS = ["p", "br", "strong", "b", "em", "i", "u", "s", "code", "pre", "blockquote", "ul", "ol", "li", "h2", "h3", "h4", "a", "span", "div", "hr"];
const ALLOWED_ATTR = ["href", "data-type", "data-latex", "rel", "target"];

// Private instance so this hook never affects other DOMPurify users (e.g. the tutor).
let purifier: ReturnType<typeof DOMPurify> | null = null;
function getPurifier() {
  if (!purifier) {
    purifier = DOMPurify(window);
    purifier.addHook("uponSanitizeAttribute", (_node, data) => {
      if (data.attrName.startsWith("data-") && data.attrName !== "data-type" && data.attrName !== "data-latex") data.keepAttr = false;
      if (data.attrName === "data-type" && data.attrValue !== "inline-math" && data.attrValue !== "block-math") data.keepAttr = false;
    });
  }
  return purifier;
}

export function sanitizeRichHtml(html: string): string {
  const clean = getPurifier().sanitize(html, {
    ALLOWED_TAGS,
    ALLOWED_ATTR,
    ALLOW_DATA_ATTR: true,
    ALLOWED_URI_REGEXP: /^(?:https?:|mailto:)/i,
  });
  return typeof clean === "string" ? clean : String(clean);
}

/** Sanitize, then render math nodes with KaTeX (trusted output, errors shown inline). */
export function renderRichHtml(html: string): string {
  const tpl = document.createElement("template");
  tpl.innerHTML = sanitizeRichHtml(html);
  tpl.content.querySelectorAll<HTMLElement>('[data-type="inline-math"], [data-type="block-math"]').forEach((el) => {
    const latex = el.getAttribute("data-latex") ?? "";
    const displayMode = el.getAttribute("data-type") === "block-math";
    try {
      el.innerHTML = katex.renderToString(latex, { throwOnError: false, displayMode, output: "html", strict: "ignore", trust: false });
    } catch {
      el.textContent = latex;
    }
    el.classList.add(displayMode ? "math-block" : "math-inline");
  });
  tpl.content.querySelectorAll("a[href]").forEach((a) => {
    a.setAttribute("rel", "noopener noreferrer");
    a.setAttribute("target", "_blank");
  });
  return tpl.innerHTML;
}

export function htmlToPlainText(html: string): string {
  const tpl = document.createElement("template");
  tpl.innerHTML = sanitizeRichHtml(html);
  return (tpl.content.textContent ?? "").replace(/\s+/g, " ").trim();
}

export function isBlankHtml(html: string): boolean {
  return htmlToPlainText(html).length === 0 && !/data-latex/.test(html);
}

/** Escape plain text into paragraphs (used when seeding the editor from chat text). */
export function textToHtml(text: string): string {
  const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  return text
    .split(/\n{2,}/)
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => `<p>${p.split("\n").map(esc).join("<br>")}</p>`)
    .join("");
}
