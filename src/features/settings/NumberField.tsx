import * as React from "react";
import { OctagonAlert } from "lucide-react";
import { Input } from "@/components/ui/field";

/**
 * Integer setting with inline validation. Invalid input is kept so the user can
 * correct it, and explained (with the still-saved value) instead of silently
 * reverting. `validate` adds cross-field rules (e.g. shortest ≤ longest block);
 * pass the partner value as `crossValue` so an error re-checks when it changes.
 */
export function NumberField({
  label,
  value,
  onCommit,
  min,
  max,
  suffix,
  help,
  validate,
  crossValue,
}: {
  label: string;
  value: number;
  onCommit: (n: number) => void;
  min: number;
  max: number;
  suffix: string;
  help?: string;
  validate?: (n: number) => string | null;
  crossValue?: unknown;
}) {
  const [v, setV] = React.useState(String(value));
  const [error, setError] = React.useState<string | null>(null);
  React.useEffect(() => {
    setV(String(value));
    setError(null);
  }, [value]);
  const id = React.useId();
  const msgId = `${id}-msg`;

  const check = React.useCallback(
    (text: string): { n: number | null; error: string | null } => {
      const trimmed = text.trim();
      const n = Number(trimmed);
      if (trimmed === "" || !Number.isFinite(n)) return { n: null, error: `Enter a number between ${min} and ${max}.` };
      if (n < min || n > max) return { n: null, error: `Must be between ${min} and ${max} ${suffix}.` };
      const cross = validate?.(Math.round(n)) ?? null;
      return cross ? { n: null, error: cross } : { n: Math.round(n), error: null };
    },
    [min, max, suffix, validate],
  );

  const commit = () => {
    const r = check(v);
    setError(r.error);
    if (r.n !== null && r.n !== value) onCommit(r.n);
  };

  // When the partner field changes, an existing cross-field error may now be resolved.
  React.useEffect(() => {
    if (!error) return;
    const r = check(v);
    setError(r.error);
    if (r.n !== null && r.n !== value) onCommit(r.n);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [crossValue]);

  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={id} className="text-callout font-medium text-fg">
        {label}
      </label>
      <div className="flex items-center gap-2">
        <Input
          id={id}
          inputMode="numeric"
          className="w-24 tabular-nums"
          value={v}
          aria-invalid={error ? true : undefined}
          aria-describedby={error || help ? msgId : undefined}
          onChange={(e) => setV(e.target.value)}
          onBlur={commit}
          onKeyDown={(e) => {
            if (e.key === "Enter") commit();
            if (e.key === "Escape") {
              setV(String(value));
              setError(null);
            }
          }}
        />
        <span className="text-callout text-fg-secondary">{suffix}</span>
      </div>
      {/* Persistent polite live region: announces only when the message text changes. */}
      <div id={msgId} aria-live="polite" className="min-h-0">
        {error ? (
          <p className="flex items-start gap-1 text-caption text-danger-fg">
            <OctagonAlert className="mt-0.5 size-3 shrink-0" aria-hidden />
            <span>
              {error} Not saved. <span className="font-normal text-fg-tertiary">Saved: {value} {suffix}.</span>
            </span>
          </p>
        ) : help ? (
          <p className="text-caption font-normal text-fg-tertiary">{help}</p>
        ) : null}
      </div>
    </div>
  );
}
