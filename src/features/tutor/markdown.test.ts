import { describe, expect, it } from "vitest";
import { renderMarkdown } from "./markdown";

describe("renderMarkdown", () => {
  it("escapes raw HTML from model output", () => {
    const html = renderMarkdown('Hello <img src=x onerror="alert(1)"><script>alert(2)</script>');
    expect(html).not.toContain("<img");
    expect(html).not.toContain("<script");
    expect(html).toContain("&lt;img");
  });

  it("does not render links", () => {
    const html = renderMarkdown("[click](javascript:alert(1)) and https://evil.example");
    expect(html).not.toContain("<a");
    expect(html).not.toContain("href");
  });

  it("renders lists, emphasis and citations", () => {
    const html = renderMarkdown("**WACC** blends costs [S1].\n\n- debt\n- equity\n\n1. one\n2. two");
    expect(html).toContain("<strong>WACC</strong>");
    expect(html).toContain('<span class="cite" data-cite="S1">S1</span>');
    expect(html).toContain("<ul><li>debt</li><li>equity</li></ul>");
    expect(html).toContain("<ol><li>one</li><li>two</li></ol>");
  });

  it("keeps paragraphs and line breaks", () => {
    expect(renderMarkdown("a\nb\n\nc")).toBe("<p>a<br>b</p><p>c</p>");
  });
});
