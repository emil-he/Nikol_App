import DOMPurify from "dompurify";

/**
 * Minimal, safe Markdown → HTML for tutor answers. Model output is untrusted:
 * the text is HTML-escaped *first*, only a small set of constructs is turned
 * into markup, and the result is sanitized with an allow-list. Links are not
 * rendered (no external navigation from model output). Citations like [S2]
 * become `<span class="cite" data-cite="S2">`.
 */
const ALLOWED_TAGS = ["p", "ul", "ol", "li", "strong", "em", "code", "h3", "h4", "br", "span", "blockquote"];

function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
}

function inline(s: string): string {
  return s
    .replace(/`([^`\n]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*\n]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[\s(])\*([^*\n]+)\*(?=[\s).,;:!?]|$)/g, "$1<em>$2</em>")
    .replace(/\[(S\d{1,3})\]/g, '<span class="cite" data-cite="$1">$1</span>');
}

export function renderMarkdown(src: string): string {
  const lines = escapeHtml(src.replace(/\r\n/g, "\n")).split("\n");
  const out: string[] = [];
  let para: string[] = [];
  let list: { kind: "ul" | "ol"; items: string[] } | null = null;
  const flushPara = () => {
    if (para.length) out.push(`<p>${inline(para.join("<br>"))}</p>`);
    para = [];
  };
  const flushList = () => {
    if (list) out.push(`<${list.kind}>${list.items.map((i) => `<li>${inline(i)}</li>`).join("")}</${list.kind}>`);
    list = null;
  };
  for (const raw of lines) {
    const line = raw.trimEnd();
    const bullet = /^\s*[-*•]\s+(.*)$/.exec(line);
    const numbered = /^\s*\d{1,3}[.)]\s+(.*)$/.exec(line);
    const heading = /^(#{1,4})\s+(.*)$/.exec(line);
    const quote = /^&gt;\s?(.*)$/.exec(line);
    if (bullet || numbered) {
      flushPara();
      const kind = bullet ? "ul" : "ol";
      if (!list || list.kind !== kind) {
        flushList();
        list = { kind, items: [] };
      }
      list.items.push((bullet ?? numbered)![1]!);
    } else if (heading) {
      flushPara();
      flushList();
      out.push(`<${heading[1]!.length <= 2 ? "h3" : "h4"}>${inline(heading[2]!)}</${heading[1]!.length <= 2 ? "h3" : "h4"}>`);
    } else if (quote) {
      flushPara();
      flushList();
      out.push(`<blockquote>${inline(quote[1]!)}</blockquote>`);
    } else if (line.trim() === "") {
      flushPara();
      flushList();
    } else {
      flushList();
      para.push(line);
    }
  }
  flushPara();
  flushList();
  return DOMPurify.sanitize(out.join(""), { ALLOWED_TAGS, ALLOWED_ATTR: ["class", "data-cite"] });
}
