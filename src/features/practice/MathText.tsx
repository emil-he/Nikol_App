import * as React from "react";
import katex from "katex";
import { splitMath } from "./practiceState";

/**
 * Plain text with inline `$…$` math rendered by KaTeX. Text segments are
 * rendered as React text (escaped); KaTeX output is generated locally with
 * `trust: false`, so no links, styles or scripts from the source survive.
 */
export function MathText({ text, className }: { text: string; className?: string }) {
  const parts = React.useMemo(() => splitMath(text), [text]);
  return (
    <span className={className}>
      {parts.map((p, i) =>
        p.math ? (
          <span
            key={i}
            // eslint-disable-next-line react/no-danger
            dangerouslySetInnerHTML={{ __html: katex.renderToString(p.text, { throwOnError: false, trust: false, output: "htmlAndMathml" }) }}
          />
        ) : (
          <React.Fragment key={i}>{p.text}</React.Fragment>
        ),
      )}
    </span>
  );
}

/** Multi-paragraph variant: blank lines separate paragraphs, single newlines are kept. */
export function MathParagraphs({ text, className }: { text: string; className?: string }) {
  const paras = text.split(/\n{2,}/).filter((p) => p.trim());
  return (
    <div className={className}>
      {paras.map((p, i) => (
        <p key={i} className="whitespace-pre-line [&+&]:mt-3">
          <MathText text={p} />
        </p>
      ))}
    </div>
  );
}
