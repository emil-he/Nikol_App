import { TryExampleCourse } from "@/features/courses/ExampleCourse";
import * as React from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { ArrowLeft, ArrowRight, Check, HardDrive, Lock, ShieldCheck, Wallet } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Select } from "@/components/ui/field";
import { useApp } from "@/app/appStore";
import { api } from "@/lib/ipc/api";
import { isIpcError } from "@/lib/ipc/client";
import { qk } from "@/lib/query";
import { CourseForm } from "@/features/courses/CourseForm";
import { AvailabilityEditor } from "@/features/settings/AvailabilityEditor";
import { ConnectionsOnboarding } from "@/features/connections/ConnectionsOnboarding";
import { cn } from "@/lib/cn";
import { Segmented } from "@/components/ui/misc";
import type { Theme } from "@/lib/ipc/types";

const STEPS = ["Welcome", "Your week", "First course", "Connections", "Your data"] as const;

/** First-run setup. Every step can be skipped; nothing external is required (spec §3.2). */
export function Onboarding() {
  const qc = useQueryClient();
  const boot = useApp((s) => s.boot)!;
  const settings = useApp((s) => s.settings)!;
  const setSettings = useApp((s) => s.setSettings);
  const [step, setStep] = React.useState(0);
  const [name, setName] = React.useState(settings.profileName ?? "");
  const [theme, setTheme] = React.useState<Theme>(settings.theme);
  const [courseCreated, setCourseCreated] = React.useState(false);
  const [error, setError] = React.useState<string | null>(null);
  const zones = React.useMemo(() => {
    try {
      return (Intl as unknown as { supportedValuesOf?: (k: string) => string[] }).supportedValuesOf?.("timeZone") ?? [settings.timezone];
    } catch {
      return [settings.timezone];
    }
  }, [settings.timezone]);
  const [tz, setTz] = React.useState(settings.timezone);

  const saveProfile = useMutation({
    mutationFn: () => api.core.updateSettings({ profileName: name.trim() || null, theme, timezone: tz }),
    onSuccess: (s) => {
      setSettings(s);
      setStep(1);
    },
    onError: (e) => setError(isIpcError(e) ? e.message : String(e)),
  });
  const finish = useMutation({
    mutationFn: api.core.completeOnboarding,
    onSuccess: (s) => {
      setSettings(s);
      qc.setQueryData(qk.settings, s);
    },
  });

  return (
    <div className="flex h-full flex-col bg-window">
      <div data-tauri-drag-region className="h-[var(--toolbar-height)] shrink-0" />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-[640px] px-6 pb-16">
          <ol className="mb-8 flex items-center gap-2" aria-label="Setup steps">
            {STEPS.map((s, i) => (
              <li key={s} className="flex items-center gap-2" aria-current={i === step ? "step" : undefined}>
                <span
                  className={cn(
                    "flex size-5 items-center justify-center rounded-pill text-micro",
                    i < step ? "bg-accent text-accent-fg" : i === step ? "border border-accent text-accent-text" : "border border-line text-fg-tertiary",
                  )}
                >
                  {i < step ? <Check className="size-3" aria-hidden /> : i + 1}
                </span>
                <span className={cn("text-caption", i === step ? "text-fg" : "text-fg-tertiary")}>{s}</span>
                {i < STEPS.length - 1 && <span className="h-px w-6 bg-line" aria-hidden />}
              </li>
            ))}
          </ol>

          {step === 0 && (
            <section>
              <h1 className="font-display text-display text-fg">Welcome to StudySpace</h1>
              <p className="mt-2 text-body-lg text-fg-secondary">
                A quiet place for your courses, practice, revision and study time. Everything stays on this computer — no account needed.
              </p>
              <div className="mt-8 flex flex-col gap-4">
                <Field label="What should we call you?" htmlFor="ob-name" optional>
                  <Input id="ob-name" value={name} onChange={(e) => setName(e.target.value)} autoFocus />
                </Field>
                <Field label="Time zone" htmlFor="ob-tz" help="Detected from your computer. Deadlines and study hours use this zone.">
                  <Select id="ob-tz" value={tz} onChange={(e) => setTz(e.target.value)}>
                    {zones.map((z) => (
                      <option key={z} value={z}>
                        {z}
                      </option>
                    ))}
                  </Select>
                </Field>
                <Field label="Appearance">
                  <Segmented<Theme>
                    label="Appearance"
                    value={theme}
                    onChange={setTheme}
                    options={[
                      { value: "light", label: "Light" },
                      { value: "dark", label: "Dark" },
                      { value: "system", label: "Match system" },
                    ]}
                  />
                </Field>
                {error && <p className="text-caption text-danger-fg">{error}</p>}
              </div>
            </section>
          )}

          {step === 1 && (
            <section>
              <h1 className="font-display text-title-1 text-fg">Your week</h1>
              <p className="mt-2 text-body text-fg-secondary">
                Tell the planner when you can study and which time is protected. You can change this any time in Settings.
              </p>
              <div className="mt-6 rounded-lg border border-line bg-surface p-5">
                <AvailabilityEditor />
              </div>
            </section>
          )}

          {step === 2 && (
            <section>
              <h1 className="font-display text-title-1 text-fg">Add your first course</h1>
              <p className="mt-2 text-body text-fg-secondary">Each course gets its own workspace for materials, practice, revision and cheat sheets.</p>
              <div className="mt-6 rounded-lg border border-line bg-surface p-5">
                {courseCreated ? (
                  <p className="flex items-center gap-2 text-body text-fg">
                    <Check className="size-4 text-success-fg" aria-hidden /> Course created. You can add more from the Courses page.
                  </p>
                ) : (
                  <>
                    <CourseForm submitLabel="Create course" onDone={() => setCourseCreated(true)} />
                    <div className="mt-4 border-t border-line-subtle pt-4">
                      <TryExampleCourse stay onCreated={() => setCourseCreated(true)} />
                    </div>
                  </>
                )}
              </div>
            </section>
          )}

          {step === 3 && (
            <section>
              <h1 className="font-display text-title-1 text-fg">Connections</h1>
              <p className="mt-2 text-body text-fg-secondary">Both are optional. StudySpace works fully without them, and you can connect later in Settings.</p>
              <div className="mt-6">
                <ConnectionsOnboarding />
              </div>
            </section>
          )}

          {step === 4 && (
            <section>
              <h1 className="font-display text-title-1 text-fg">Your data</h1>
              <ul className="mt-6 flex flex-col gap-4">
                {[
                  { Icon: HardDrive, title: "Stored on this computer", body: <>Your courses, files and history live in <code className="break-all font-mono text-caption">{boot.dataDir}</code>. There is no StudySpace cloud.</> },
                  { Icon: ShieldCheck, title: "What leaves your computer", body: "Only when you use AI features: the question, your answer and the relevant excerpts from the selected course are sent to OpenAI. Calendar sync reads your Google Calendar; StudySpace never edits your events." },
                  { Icon: Wallet, title: "Costs and limits", body: "StudySpace is free. AI uses your ChatGPT plan's allowance — there is no separate billing, and nothing switches to a paid API without your explicit approval." },
                  { Icon: Lock, title: "Sign-ins and backups", body: "Sign-in tokens are kept in your system keychain. Back up everything from Settings › Data; backups never include passwords or tokens." },
                ].map(({ Icon, title, body }) => (
                  <li key={title} className="flex gap-3">
                    <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-line-subtle bg-inset">
                      <Icon className="size-4 text-fg-secondary" aria-hidden />
                    </div>
                    <div>
                      <p className="text-body font-medium text-fg">{title}</p>
                      <p className="text-callout text-fg-secondary">{body}</p>
                    </div>
                  </li>
                ))}
              </ul>
            </section>
          )}

          <div className="mt-10 flex items-center justify-between">
            {step > 0 ? (
              <Button variant="ghost" icon={<ArrowLeft />} onClick={() => setStep(step - 1)}>
                Back
              </Button>
            ) : (
              <span />
            )}
            <div className="flex gap-2">
              {step > 0 && step < STEPS.length - 1 && (
                <Button variant="ghost" onClick={() => setStep(step + 1)}>
                  Skip
                </Button>
              )}
              {step === 0 ? (
                <Button variant="primary" icon={<ArrowRight />} iconPosition="end" loading={saveProfile.isPending} onClick={() => saveProfile.mutate()}>
                  Continue
                </Button>
              ) : step < STEPS.length - 1 ? (
                <Button variant="primary" icon={<ArrowRight />} iconPosition="end" onClick={() => setStep(step + 1)}>
                  Continue
                </Button>
              ) : (
                <Button variant="primary" loading={finish.isPending} onClick={() => finish.mutate()}>
                  Start using StudySpace
                </Button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
