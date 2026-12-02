import * as React from "react";
import { cn } from "@/lib/cn";
import { Input } from "./field";

/**
 * Typed time-of-day input (design v1.1 §6.4). Replaces native `type="time"`,
 * which renders "--:-- --" when empty, truncates in 12-hour locales and is an
 * unstyled segmented control in macOS 12 WebKit.
 *
 * Accepts "9", "930", "9:30", "9.30", "09:30", "21:30", "9pm", "9:30 pm",
 * "12 am", "24:00". Displays in the OS locale's 12/24-hour style.
 */

/** Minutes after midnight (0–1440), or null if the text is not a time. */
export function parseTimeInput(raw: string): number | null {
  const s = raw.trim().toLowerCase().replace(/\s+/g, " ");
  if (!s) return null;
  const m = /^(\d{1,2})(?:[:.h ]?(\d{2}))?\s*(a|am|a\.m\.|p|pm|p\.m\.)?$/.exec(s);
  if (!m) return null;
  let h = Number(m[1]);
  const min = m[2] === undefined ? 0 : Number(m[2]);
  const suffix = m[3]?.[0];
  if (min > 59) return null;
  if (suffix) {
    if (h < 1 || h > 12) return null;
    if (suffix === "a") h = h === 12 ? 0 : h;
    else h = h === 12 ? 12 : h + 12;
  } else if (h > 24 || (h === 24 && min > 0)) {
    return null;
  }
  return h * 60 + min;
}

/** Locale-formatted time for minutes after midnight (1440 displays as midnight). */
export function formatTimeOfDay(minutes: number): string {
  const m = ((minutes % 1440) + 1440) % 1440;
  return new Intl.DateTimeFormat(undefined, { timeZone: "UTC", hour: "numeric", minute: "2-digit" }).format(new Date(Date.UTC(2000, 0, 1, Math.floor(m / 60), m % 60)));
}

export interface TimeInputProps {
  value: number | null;
  /** Called with the parsed value (or null when cleared and `allowEmpty`). */
  onCommit: (minutes: number | null) => void;
  allowEmpty?: boolean;
  /** Treat "0:00"/"12 am" as end of day (1440) — for window end times. */
  endOfDay?: boolean;
  id?: string;
  "aria-label"?: string;
  "aria-describedby"?: string;
  placeholder?: string;
  disabled?: boolean;
  inputSize?: "sm" | "md";
  className?: string;
}

export const TimeInput = React.forwardRef<HTMLInputElement, TimeInputProps>(function TimeInput(
  { value, onCommit, allowEmpty, endOfDay, id, placeholder, disabled, inputSize = "md", className, ...aria },
  ref,
) {
  const shown = value === null ? "" : formatTimeOfDay(value);
  const [text, setText] = React.useState(shown);
  const [invalid, setInvalid] = React.useState(false);
  React.useEffect(() => {
    setText(shown);
    setInvalid(false);
  }, [shown]);
  const errId = React.useId();
  const commit = () => {
    const t = text.trim();
    if (!t) {
      if (allowEmpty) {
        setInvalid(false);
        if (value !== null) onCommit(null);
      } else {
        setText(shown);
      }
      return;
    }
    let m = parseTimeInput(t);
    if (m === null) {
      setInvalid(true);
      return;
    }
    if (endOfDay && m === 0) m = 1440;
    if (!endOfDay && m === 1440) m = 1439;
    setInvalid(false);
    setText(formatTimeOfDay(m));
    if (m !== value) onCommit(m);
  };
  return (
    <>
      <Input
        ref={ref}
        id={id}
        inputMode="text"
        autoComplete="off"
        spellCheck={false}
        inputSize={inputSize}
        disabled={disabled}
        placeholder={placeholder ?? (allowEmpty ? "Any time" : "9:00")}
        className={cn("w-[112px] tabular-nums", className)}
        value={text}
        aria-invalid={invalid || undefined}
        aria-describedby={[aria["aria-describedby"], invalid ? errId : null].filter(Boolean).join(" ") || undefined}
        aria-label={aria["aria-label"]}
        title={invalid ? "Enter a time such as 9:30 or 2 pm" : undefined}
        onChange={(e) => setText(e.target.value)}
        onBlur={commit}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            commit();
          } else if (e.key === "Escape" && invalid) {
            e.stopPropagation();
            setText(shown);
            setInvalid(false);
          }
        }}
      />
      {invalid && (
        <span id={errId} className="sr-only" aria-live="polite">
          Not a valid time. Enter a time such as 9:30 or 2 pm.
        </span>
      )}
    </>
  );
});
