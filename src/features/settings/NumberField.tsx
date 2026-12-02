import * as React from "react";
import { OctagonAlert } from "lucide-react";
import { Input } from "@/components/ui/field";

/**
 * Integer setting with inline validation. Out-of-range or non-numeric input is
 * kept (so the user can correct it) and explained in an announced error line,
 * instead of silently reverting (Phase 9 a11y/usability fix).
 */
export function NumberField({
  label,
  value,
  onCommit,
  min,
  max,
  suffix,
  help,
}: {
  label: string;
  value: number;
  onCommit: (n: number) => void;
  min: number;
  max: number;
  suffix: string;
  help?: string;
}) {
  const [v, setV] = React.useState(String(value));
  const [error, setError] = React.useState<string | null>(null);
  React.useEffect(() => {
    setV(String(value));
    setError(null);
  }, [value]);
  const id = React.useId();
  const msgId = `${id}-msg`;
  const commit = () => {
    const trimmed = v.trim();
    const n = Number(trimmed);
    if (trimmed === "" || !Number.isFinite(n)) {
      setError(`Enter a number between ${min} and ${max}.`);
      return;
    }
    if (n < min || n > max) {
      setError(`Must be between ${min} and ${max} ${suffix}.`);
      return;
    }
    setError(null);
    if (Math.round(n) !== value) onCommit(Math.round(n));
  };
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
      {error ? (
        <p id={msgId} role="alert" className="flex items-center gap-1 text-caption text-danger-fg">
          <OctagonAlert className="size-3" aria-hidden />
          {error}
        </p>
      ) : help ? (
        <p id={msgId} className="text-caption font-normal text-fg-tertiary">
          {help}
        </p>
      ) : null}
    </div>
  );
}
