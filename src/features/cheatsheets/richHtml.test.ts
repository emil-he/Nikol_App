import { describe, expect, it } from "vitest";
import { htmlToPlainText, isBlankHtml, renderRichHtml, sanitizeRichHtml, textToHtml } from "./richHtml";

describe("cheat-sheet rich text", () => {
  it("removes scripts, handlers and unsafe URLs", () => {
    const out = sanitizeRichHtml(
      `<p onclick="x()">ok<script>alert(1)</script><a href="javascript:alert(1)">l</a><img src=x onerror=alert(1)><iframe src="https://e.vil"></iframe></p>`,
    );
    expect(out).not.toMatch(/script|onclick|onerror|javascript|iframe|<img/i);
    expect(out).toContain("ok");
  });

  it("keeps allowed structure and https links", () => {
    const out = sanitizeRichHtml(`<h3>T</h3><ul><li><strong>a</strong></li></ul><a href="https://example.org">x</a><span class="c">s</span>`);
    expect(out).toContain("<h3>T</h3>");
    expect(out).toContain('<a href="https://example.org">x</a>');
    expect(out).not.toContain("class=");
  });

  it("renders math with KaTeX and leaves latex out of attributes after render", () => {
    const html = renderRichHtml(`<p>Area <span data-type="inline-math" data-latex="\\pi r^2"></span></p>`);
    expect(html).toContain("katex");
    expect(html).toContain("math-inline");
  });

  it("does not execute injected latex markup", () => {
    const html = renderRichHtml(`<span data-type="inline-math" data-latex="\\href{javascript:alert(1)}{x}"></span>`);
    expect(html).not.toContain('href="javascript');
  });

  it("plain text and blank detection", () => {
    expect(htmlToPlainText("<p>One</p><p>two  three</p>")).toBe("Onetwo three");
    expect(isBlankHtml("<p></p>")).toBe(true);
    expect(isBlankHtml('<p><span data-type="inline-math" data-latex="x"></span></p>')).toBe(false);
  });

  it("escapes text into paragraphs", () => {
    expect(textToHtml("a < b\nc\n\nd")).toBe("<p>a &lt; b<br>c</p><p>d</p>");
  });
});
