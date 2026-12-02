import * as React from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Moon, Plus, Trash2 } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Input, Select } from "@/components/ui/field";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { TimeInput } from "@/components/ui/time-input";
import { Tooltip } from "@/components/ui/overlay";
import type { AvailabilityKind, AvailabilityRule, AvailabilityRuleInput } from "@/lib/ipc/types";
import { useTimezone } from "@/app/appStore";

export const KIND_LABELS: Record<AvailabilityKind, string> = {
  study_window: "Study window",
  sleep: "Sleep",
  commute: "Commute",
  work: "Work",
  class: "Class",
  gym: "Gym / sport",
  break: "Break",
  other_busy: "Other commitment",
};
const DAYS = ["M", "T", "W", "T", "F", "S", "S"];
const DAY_NAMES = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

export const availabilityKey = ["availability"] as const;

function WeekdayToggles({ value, onChange }: { value: number; onChange: (v: number) => void }) {
  return (
    <div className="flex gap-0.5" role="group" aria-label="Weekdays">
      {DAYS.map((d, i) => {
        const on = (value & (1 << i)) !== 0;
        return (
          <Tooltip key={i} content={DAY_NAMES[i]!} side="top">
          <button
            type="button"
            aria-pressed={on}
            aria-label={DAY_NAMES[i]}
            onClick={() => {
              const next = value ^ (1 << i);
              if (next !== 0) onChange(next);
            }}
            className={cn(
              "size-6 rounded-xs text-caption focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus",
              on ? "bg-accent text-accent-fg" : "bg-inset text-fg-secondary hover:text-fg",
            )}
          >
            {d}
          </button>
          </Tooltip>
        );
      })}
    </div>
  );
}

function RuleRow({ rule, onSave, onDelete }: { rule: AvailabilityRuleInput & { id?: string }; onSave: (r: AvailabilityRuleInput) => void; onDelete?: () => void }) {
  const [r, setR] = React.useState(rule);
  React.useEffect(() => setR(rule), [rule]);
  const commit = (next: typeof r) => {
    setR(next);
    onSave(next);
  };
  const crosses = r.endMinute <= r.startMinute;
  const ruleName = (r.label ?? "").trim() || KIND_LABELS[r.kind];
  return (
    <li className="flex flex-wrap items-center gap-2 py-2">
      <Select inputSize="sm" value={r.kind} onChange={(e) => commit({ ...r, kind: e.target.value as AvailabilityKind })} className="w-40" aria-label="Type">
        {Object.entries(KIND_LABELS).map(([k, v]) => (
          <option key={k} value={k}>
            {v}
          </option>
        ))}
      </Select>
      <WeekdayToggles value={r.weekdays} onChange={(w) => commit({ ...r, weekdays: w })} />
      <TimeInput
        inputSize="sm"
        aria-label={`${ruleName} start time`}
        value={r.startMinute}
        onCommit={(m) => m !== null && m < 1440 && commit({ ...r, startMinute: m })}
      />
      <span className="text-caption text-fg-tertiary">to</span>
      <TimeInput
        inputSize="sm"
        endOfDay
        aria-label={`${ruleName} end time`}
        value={r.endMinute}
        onCommit={(m) => m !== null && commit({ ...r, endMinute: m === 0 ? 1440 : m })}
      />
      {crosses && (
        <span className="flex items-center gap-1 text-caption text-fg-tertiary">
          <Moon className="size-3" aria-hidden /> next day
        </span>
      )}
      <Input inputSize="sm" value={r.label ?? ""} onChange={(e) => setR({ ...r, label: e.target.value })} onBlur={() => onSave(r)} placeholder="Label (optional)" aria-label="Label" className="w-40" />
      {onDelete && (
        <Button size="icon-sm" variant="ghost" aria-label={`Remove ${ruleName}${r.label?.trim() ? ` (${KIND_LABELS[r.kind].toLowerCase()})` : ""}`} onClick={onDelete} className="ml-auto">
          <Trash2 />
        </Button>
      )}
    </li>
  );
}

/** Recurring availability editor, shared by onboarding and Settings › Planning. */
export function AvailabilityEditor() {
  const qc = useQueryClient();
  const tz = useTimezone();
  const rules = useQuery({ queryKey: availabilityKey, queryFn: api.availability.list });
  const onErr = (e: unknown) => toast.error(isIpcError(e) ? e.message : "Could not save availability.");
  const invalidate = () => qc.invalidateQueries({ queryKey: availabilityKey });
  const create = useMutation({ mutationFn: (i: AvailabilityRuleInput) => api.availability.create(i), onSuccess: invalidate, onError: onErr });
  const update = useMutation({ mutationFn: ({ id, i }: { id: string; i: AvailabilityRuleInput }) => api.availability.update(id, i), onSuccess: invalidate, onError: onErr });
  const remove = useMutation({ mutationFn: (id: string) => api.availability.remove(id), onSuccess: invalidate, onError: onErr });

  const list = rules.data ?? [];
  const windows = list.filter((r) => r.kind === "study_window");
  const protectedTime = list.filter((r) => r.kind !== "study_window");
  const toInput = (r: AvailabilityRule): AvailabilityRuleInput => ({ ...r });
  const add = (kind: AvailabilityKind) =>
    create.mutate(
      kind === "study_window"
        ? { kind, weekdays: 0b0011111, startMinute: 9 * 60, endMinute: 17 * 60, timezone: tz, validFrom: null, validUntil: null, label: "" }
        : kind === "sleep"
          ? { kind, weekdays: 127, startMinute: 23 * 60, endMinute: 7 * 60, timezone: tz, validFrom: null, validUntil: null, label: "" }
          : { kind, weekdays: 0b0011111, startMinute: 8 * 60, endMinute: 8 * 60 + 30, timezone: tz, validFrom: null, validUntil: null, label: "" },
    );

  return (
    <div className="flex flex-col gap-5">
      <section>
        <h3 className="text-callout font-semibold text-fg">When you can study</h3>
        <p className="text-caption font-normal text-fg-tertiary">The planner only schedules inside these windows. Times are in {tz}.</p>
        <ul className="divide-y divide-line-subtle">
          {windows.map((r) => (
            <RuleRow key={r.id} rule={r} onSave={(i) => update.mutate({ id: r.id, i })} onDelete={() => remove.mutate(r.id)} />
          ))}
        </ul>
        {windows.length === 0 && <p className="py-2 text-callout text-fg-secondary">No study windows yet — the planner can't schedule anything without one.</p>}
        <Button size="sm" variant="secondary" icon={<Plus />} onClick={() => add("study_window")} className="mt-1">
          Add study window
        </Button>
      </section>
      <section>
        <h3 className="text-callout font-semibold text-fg">Protected time</h3>
        <p className="text-caption font-normal text-fg-tertiary">Sleep, commuting, work, classes and breaks are never scheduled over.</p>
        <ul className="divide-y divide-line-subtle">
          {protectedTime.map((r) => (
            <RuleRow key={r.id} rule={toInput(r)} onSave={(i) => update.mutate({ id: r.id, i })} onDelete={() => remove.mutate(r.id)} />
          ))}
        </ul>
        <div className="mt-1 flex gap-2">
          {!protectedTime.some((r) => r.kind === "sleep") && (
            <Button size="sm" variant="secondary" icon={<Moon />} onClick={() => add("sleep")}>
              Add sleep
            </Button>
          )}
          <Button size="sm" variant="secondary" icon={<Plus />} onClick={() => add("other_busy")}>
            Add commitment
          </Button>
        </div>
      </section>
    </div>
  );
}
