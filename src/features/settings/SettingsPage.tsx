import * as React from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Page } from "@/app/shell/AppShell";
import { ToolbarSlot } from "@/app/shell/Toolbar";
import { useApp } from "@/app/appStore";
import { Card, CardHeader, Segmented } from "@/components/ui/misc";
import { Field, Input, Select, Switch } from "@/components/ui/field";
import { toast } from "@/components/ui/toast";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { TimeInput } from "@/components/ui/time-input";
import { applyAppearance } from "@/app/theme";
import type { Preferences, Settings, SettingsPatch, Theme } from "@/lib/ipc/types";
import { AvailabilityEditor } from "./AvailabilityEditor";
import { NumberField } from "./NumberField";
import { ConnectionsSection } from "@/features/connections/ConnectionsSection";
import { DataSection } from "@/features/backup/DataSection";
import { cn } from "@/lib/cn";

const SECTIONS = [
  { id: "general", label: "General" },
  { id: "appearance", label: "Appearance" },
  { id: "study", label: "Study style" },
  { id: "planning", label: "Planning" },
  { id: "mastery", label: "Mastery" },
  { id: "timer", label: "Timer" },
  { id: "connections", label: "Connections" },
  { id: "data", label: "Data & backup" },
] as const;

function useSaveSettings() {
  const qc = useQueryClient();
  const setSettings = useApp((s) => s.setSettings);
  const boot = useApp((s) => s.boot)!;
  return useMutation({
    mutationFn: (patch: SettingsPatch) => api.core.updateSettings(patch),
    onSuccess: (s) => {
      setSettings(s);
      qc.setQueryData(qk.settings, s);
      applyAppearance(s, boot.platform);
    },
    onError: (e) => toast.error(isIpcError(e) ? e.message : "Could not save settings."),
  });
}

function TimeField({ label, value, onCommit, help, allowEmpty }: { label: string; value: number | null; onCommit: (m: number | null) => void; help?: string; allowEmpty?: boolean }) {
  const id = React.useId();
  return (
    <Field label={label} htmlFor={id} help={help} optional={allowEmpty}>
      <TimeInput id={id} className="w-[136px]" value={value} allowEmpty={allowEmpty} onCommit={onCommit} />
    </Field>
  );
}

export function SettingsPage() {
  const settings = useApp((s) => s.settings)!;
  const boot = useApp((s) => s.boot)!;
  const save = useSaveSettings();
  const [active, setActive] = React.useState<string>("general");
  const p = settings.preferences;
  const setPrefs = (fn: (p: Preferences) => Preferences) => save.mutate({ preferences: fn(structuredClone(p)) });
  const zones = React.useMemo(() => {
    try {
      return (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.("timeZone") ?? [settings.timezone];
    } catch {
      return [settings.timezone];
    }
  }, [settings.timezone]);

  const scrollTo = (id: string) => {
    setActive(id);
    const el = document.getElementById(`settings-${id}`);
    el?.scrollIntoView({ block: "start" });
    // Move keyboard focus to the section so screen readers follow the jump.
    if (el) {
      el.setAttribute("tabindex", "-1");
      el.focus({ preventScroll: true });
    }
  };

  // Keep the section nav in sync while the user scrolls (Phase 5 note).
  React.useEffect(() => {
    if (typeof IntersectionObserver === "undefined") return;
    const visible = new Map<string, number>();
    const obs = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          const id = e.target.id.replace("settings-", "");
          if (e.isIntersecting) visible.set(id, e.boundingClientRect.top);
          else visible.delete(id);
        }
        const top = SECTIONS.map((s) => s.id).find((id) => visible.has(id));
        if (top) setActive(top);
      },
      { rootMargin: "0px 0px -60% 0px", threshold: 0 },
    );
    for (const s of SECTIONS) {
      const el = document.getElementById(`settings-${s.id}`);
      if (el) obs.observe(el);
    }
    return () => obs.disconnect();
  }, []);

  return (
    <Page width="wide">
      <ToolbarSlot title="Settings" />
      <div className="grid grid-cols-[180px_minmax(0,640px)] gap-10">
        <nav aria-label="Settings sections" className="sticky top-4 self-start">
          <ul className="flex flex-col gap-px">
            {SECTIONS.map((s) => (
              <li key={s.id}>
                <button
                  type="button"
                  onClick={() => scrollTo(s.id)}
                  aria-current={active === s.id ? "location" : undefined}
                  className={cn(
                    "flex h-[30px] w-full items-center rounded-sm px-2 text-left text-callout text-fg-secondary hover:bg-hover hover:text-fg focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus",
                    active === s.id && "bg-selected font-medium text-fg",
                  )}
                >
                  {s.label}
                </button>
              </li>
            ))}
          </ul>
        </nav>
        <div className="flex flex-col gap-6">
          <Card id="settings-general">
            <CardHeader title="General" />
            <div className="flex flex-col gap-4 p-5">
              <Field label="Name" htmlFor="set-name" optional>
                <Input id="set-name" defaultValue={settings.profileName ?? ""} onBlur={(e) => e.target.value !== (settings.profileName ?? "") && save.mutate({ profileName: e.target.value || null })} />
              </Field>
              <Field label="Time zone" htmlFor="set-tz" help="Used for deadlines, daily totals and the planner.">
                <Select id="set-tz" value={settings.timezone} onChange={(e) => save.mutate({ timezone: e.target.value })}>
                  {zones.map((z) => (
                    <option key={z} value={z}>
                      {z}
                    </option>
                  ))}
                </Select>
              </Field>
              <Field label="Week starts on" htmlFor="set-week">
                <Select id="set-week" value={settings.weekStart} onChange={(e) => save.mutate({ weekStart: Number(e.target.value) })}>
                  {["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"].map((d, i) => (
                    <option key={d} value={i + 1}>
                      {d}
                    </option>
                  ))}
                </Select>
              </Field>
              <Field label="Open StudySpace on" htmlFor="set-landing">
                <Select id="set-landing" value={settings.landingPage} onChange={(e) => save.mutate({ landingPage: e.target.value as Settings["landingPage"] })}>
                  <option value="overview">Overview</option>
                  <option value="courses">Course library</option>
                </Select>
              </Field>
            </div>
          </Card>

          <Card id="settings-appearance">
            <CardHeader title="Appearance" />
            <div className="flex flex-col gap-4 p-5">
              <Field label="Theme">
                <Segmented<Theme>
                  label="Theme"
                  value={settings.theme}
                  onChange={(t) => save.mutate({ theme: t })}
                  options={[
                    { value: "system", label: "System" },
                    { value: "light", label: "Light" },
                    { value: "dark", label: "Dark" },
                  ]}
                />
              </Field>
              <Field label="Density">
                <Segmented
                  label="Density"
                  value={p.appearance.density}
                  onChange={(d) => setPrefs((x) => ({ ...x, appearance: { ...x.appearance, density: d } }))}
                  options={[
                    { value: "comfortable", label: "Comfortable" },
                    { value: "compact", label: "Compact" },
                  ]}
                />
              </Field>
              <Field label="Text size">
                <Segmented
                  label="Text size"
                  value={String(p.appearance.textSize) as "15" | "16" | "18"}
                  onChange={(t) => setPrefs((x) => ({ ...x, appearance: { ...x.appearance, textSize: Number(t) as 15 | 16 | 18 } }))}
                  options={[
                    { value: "15", label: "Small" },
                    { value: "16", label: "Default" },
                    { value: "18", label: "Large" },
                  ]}
                />
              </Field>
              <Switch
                label="Reduce motion"
                description="Removes movement from transitions. StudySpace also follows your system setting."
                checked={p.appearance.reduceMotion}
                onChange={(v) => setPrefs((x) => ({ ...x, appearance: { ...x.appearance, reduceMotion: v } }))}
              />
            </div>
          </Card>

          <Card id="settings-study">
            <CardHeader title="Study style" />
            <div className="flex flex-col gap-4 p-5">
              <p className="text-callout text-fg-secondary">The tutor and examiner follow these preferences in every course.</p>
              <Switch label="Use simple language" checked={p.study.simpleLanguage} onChange={(v) => setPrefs((x) => ({ ...x, study: { ...x.study, simpleLanguage: v } }))} />
              <Switch label="Avoid tables in explanations" checked={p.study.noTables} onChange={(v) => setPrefs((x) => ({ ...x, study: { ...x.study, noTables: v } }))} />
              <Switch
                label="Put an example beneath every definition"
                checked={p.study.examplesBeneathDefinitions}
                onChange={(v) => setPrefs((x) => ({ ...x, study: { ...x.study, examplesBeneathDefinitions: v } }))}
              />
              <Field label="Other instructions" htmlFor="set-extra" optional help="E.g. “Explain with finance examples” or “Use British spelling”.">
                <Input id="set-extra" defaultValue={p.study.extraInstructions} onBlur={(e) => setPrefs((x) => ({ ...x, study: { ...x.study, extraInstructions: e.target.value } }))} />
              </Field>
            </div>
          </Card>

          <Card id="settings-planning">
            <CardHeader title="Planning" />
            <div className="flex flex-col gap-5 p-5">
              <div className="grid grid-cols-2 gap-4">
                <NumberField label="Maximum study per day" value={p.schedule.maxStudyMinutesPerDay} min={0} max={1440} suffix="minutes" onCommit={(n) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, maxStudyMinutesPerDay: n } }))} />
                <NumberField label="Break between blocks" value={p.schedule.breakMinutes} min={0} max={120} suffix="minutes" onCommit={(n) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, breakMinutes: n } }))} />
                <NumberField
                  label="Shortest block"
                  value={p.schedule.minBlockMinutes}
                  min={5}
                  max={480}
                  suffix="minutes"
                  crossValue={p.schedule.maxBlockMinutes}
                  validate={(n) => (n > p.schedule.maxBlockMinutes ? `Can't be longer than the longest block (${p.schedule.maxBlockMinutes} min).` : null)}
                  onCommit={(n) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, minBlockMinutes: n } }))} />
                <NumberField
                  label="Longest block"
                  value={p.schedule.maxBlockMinutes}
                  min={5}
                  max={480}
                  suffix="minutes"
                  crossValue={p.schedule.minBlockMinutes}
                  validate={(n) => (n < p.schedule.minBlockMinutes ? `Can't be shorter than the shortest block (${p.schedule.minBlockMinutes} min).` : null)}
                  onCommit={(n) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, maxBlockMinutes: n } }))} />
                <TimeField label="Preferred start" allowEmpty value={p.schedule.preferredStartMinute} onCommit={(m) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, preferredStartMinute: m } }))} help="Soft preference." />
                <TimeField label="Preferred end" allowEmpty value={p.schedule.preferredEndMinute} onCommit={(m) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, preferredEndMinute: m } }))} />
                <NumberField label="Planning horizon" value={p.schedule.horizonDays} min={1} max={120} suffix="days" onCommit={(n) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, horizonDays: n } }))} />
                <TimeField
                  label="Date-only deadlines are due at"
                  value={p.schedule.dateOnlyCutoffMinute}
                  onCommit={(m) => m !== null && setPrefs((x) => ({ ...x, schedule: { ...x.schedule, dateOnlyCutoffMinute: m } }))}
                  help="Used when you enter a deadline without a time. Shown explicitly on every deadline."
                />
              </div>
              <Switch
                label="Apply replans automatically"
                description="Only moves future, unlocked study blocks. Off by default: you review every change first."
                checked={p.schedule.autoReplan}
                onChange={(v) => setPrefs((x) => ({ ...x, schedule: { ...x.schedule, autoReplan: v } }))}
              />
              <div className="border-t border-line-subtle pt-5">
                <AvailabilityEditor />
              </div>
            </div>
          </Card>

          <Card id="settings-mastery">
            <CardHeader title="Mastery thresholds" />
            <div className="flex flex-col gap-4 p-5">
              <p className="text-callout text-fg-secondary">
                Status is based on independent answers only. Guided or hinted attempts never count toward mastery. These defaults are sensible starting points, not scientifically calibrated values.
              </p>
              <div className="grid grid-cols-3 gap-4">
                <NumberField label="Relearn below" value={Math.round(p.mastery.relearnBelow * 100)} min={1} max={99} suffix="%" onCommit={(n) => setPrefs((x) => ({ ...x, mastery: { ...x.mastery, relearnBelow: n / 100 } }))} />
                <NumberField label="Pass at" value={Math.round(p.mastery.passAt * 100)} min={2} max={100} suffix="%" onCommit={(n) => setPrefs((x) => ({ ...x, mastery: { ...x.mastery, passAt: n / 100 } }))} />
                <NumberField label="Second pass after" value={p.mastery.masteredMinGapHours} min={1} max={720} suffix="hours" onCommit={(n) => setPrefs((x) => ({ ...x, mastery: { ...x.mastery, masteredMinGapHours: n } }))} />
              </div>
            </div>
          </Card>

          <Card id="settings-timer">
            <CardHeader title="Timer" />
            <div className="flex flex-col gap-4 p-5">
              {boot.platform === "macos" ? (
                <p className="text-callout text-fg-secondary">
                  Closing the window keeps StudySpace and any running timer in the menu bar. Quitting with ⌘Q while a timer runs asks you first; the
                  timer is saved either way and can be recovered.
                </p>
              ) : (
                <Field label="When you close the window while a timer is running">
                  <Select
                    value={p.timer.closeToTray === null ? "ask" : p.timer.closeToTray ? "tray" : "quit"}
                    onChange={(e) => setPrefs((x) => ({ ...x, timer: { ...x.timer, closeToTray: e.target.value === "ask" ? null : e.target.value === "tray" } }))}
                  >
                    <option value="ask">Ask me</option>
                    <option value="tray">Keep running in the system tray</option>
                    <option value="quit">Quit StudySpace (the timer is saved and can be recovered)</option>
                  </Select>
                </Field>
              )}
            </div>
          </Card>

          <div id="settings-connections">
            <ConnectionsSection />
          </div>
          <div id="settings-data">
            <DataSection />
          </div>
          <p className="text-caption font-normal text-fg-tertiary">
            StudySpace {boot.appVersion} · schema v{boot.schemaVersion} · MIT License
          </p>
        </div>
      </div>
    </Page>
  );
}
