import * as React from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CalendarDays, ChevronRight, CircleCheck, Lock, RefreshCw, TriangleAlert, Unplug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Checkbox, Field, Input, Switch } from "@/components/ui/field";
import { Dialog, DialogClose, DialogContent } from "@/components/ui/overlay";
import { Badge, Banner } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { calendarApi, calendarKeys, calendarStatusLine, type CalendarAccount, type CalendarDto, type CalendarStatus } from "@/lib/ipc/calendar";
import { isIpcError } from "@/lib/ipc/client";
import { formatDateTime } from "@/lib/format";
import { useNow } from "@/lib/useNow";
import { useTimezone } from "@/app/appStore";
import { useCalendarStatus } from "./useCalendarStatus";

const errMsg = (e: unknown) => (isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e));

/** Owner setup steps (mirrors docs/CALENDAR_SYNC.md §4). */
function SetupSteps() {
  return (
    <ol className="mt-2 flex list-decimal flex-col gap-1.5 pl-5 text-callout text-fg-secondary marker:text-fg-tertiary">
      <li>
        Open <span className="font-medium text-fg">console.cloud.google.com</span> and create a project (for example “StudySpace personal”).
      </li>
      <li>
        In <span className="font-medium text-fg">APIs & Services › Library</span>, enable the <span className="font-medium text-fg">Google Calendar API</span>.
      </li>
      <li>
        Configure the <span className="font-medium text-fg">OAuth consent screen</span> (newer consoles call it Google Auth Platform): user type <em>External</em>, publishing status{" "}
        <em>Testing</em>, and add your own Google account under <span className="font-medium text-fg">Test users</span>.
      </li>
      <li>
        Under <span className="font-medium text-fg">Data access</span>, add the two read-only scopes:{" "}
        <code className="font-mono text-caption">calendar.calendarlist.readonly</code> and <code className="font-mono text-caption">calendar.events.readonly</code>.
      </li>
      <li>
        Create an OAuth client of type <span className="font-medium text-fg">Desktop app</span> and copy its client ID (and secret, if shown) into the fields below.
      </li>
      <li>While the app is in Testing mode, Google ends sign-ins after 7 days and you'll be asked to reconnect. Publishing the app removes that limit.</li>
    </ol>
  );
}

function ClientForm({ status, onDone }: { status: CalendarStatus; onDone?: () => void }) {
  const qc = useQueryClient();
  const [id, setId] = React.useState("");
  const [secret, setSecret] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  const save = useMutation({
    mutationFn: () => calendarApi.setClient(id, secret.trim() || null),
    onSuccess: (s) => {
      qc.setQueryData(calendarKeys.status, s);
      setId("");
      setSecret("");
      setError(null);
      onDone?.();
    },
    onError: (e) => setError(errMsg(e)),
  });
  return (
    <form
      className="mt-3 flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        save.mutate();
      }}
    >
      <Field label="OAuth client ID" htmlFor="gc-client-id" error={error} help="Stored in your system keychain, never in StudySpace's files or backups.">
        <Input id="gc-client-id" value={id} onChange={(e) => setId(e.target.value)} placeholder="1234567890-abc….apps.googleusercontent.com" autoComplete="off" spellCheck={false} />
      </Field>
      <Field label="Client secret" htmlFor="gc-client-secret" optional help="Desktop clients may show one; Google treats it as non-confidential.">
        <Input id="gc-client-secret" type="password" value={secret} onChange={(e) => setSecret(e.target.value)} autoComplete="off" spellCheck={false} />
      </Field>
      <div className="flex justify-end gap-2">
        {status.configured && onDone && (
          <Button variant="ghost" onClick={onDone}>
            Cancel
          </Button>
        )}
        <Button type="submit" variant="secondary" disabled={!id.trim()} loading={save.isPending}>
          Save client ID
        </Button>
      </div>
    </form>
  );
}

function CalendarRow({ cal, compact }: { cal: CalendarDto; compact?: boolean }) {
  const qc = useQueryClient();
  const onErr = (e: unknown) => toast.error(errMsg(e));
  const sel = useMutation({ mutationFn: (v: boolean) => calendarApi.setSelected(cal.id, v), onSuccess: (s) => qc.setQueryData(calendarKeys.status, s), onError: onErr });
  const pol = useMutation({
    mutationFn: (p: { tentativeBusy: boolean; allDayBusy: boolean; privacyGeneric: boolean }) => calendarApi.setPolicy(cal.id, p),
    onSuccess: (s) => qc.setQueryData(calendarKeys.status, s),
    onError: onErr,
  });
  const policy = { tentativeBusy: cal.tentativeBusy, allDayBusy: cal.allDayBusy, privacyGeneric: cal.privacyGeneric };
  return (
    <li className="py-2.5">
      <div className="flex items-center gap-2">
        <Checkbox
          checked={cal.selected}
          disabled={cal.removed}
          onChange={(v) => sel.mutate(v)}
          label={
            <span className="flex items-center gap-2">
              <span className={cn(cal.removed && "text-fg-tertiary line-through")}>{cal.summary || "Untitled calendar"}</span>
              {cal.primary && <Badge>Primary</Badge>}
              {cal.removed && <Badge>No longer in your Google list</Badge>}
            </span>
          }
        />
        {cal.selected && cal.syncStatus === "error" && (
          <span className="ml-auto flex items-center gap-1 text-caption text-warning-fg" title={cal.error ?? undefined}>
            <TriangleAlert className="size-3" aria-hidden /> Sync problem
          </span>
        )}
      </div>
      {cal.selected && !compact && (
        <div className="ml-6 mt-2 flex flex-col gap-2 rounded-md bg-inset px-3 py-2.5">
          <Switch
            label="Tentative events count as busy"
            checked={cal.tentativeBusy}
            onChange={(v) => pol.mutate({ ...policy, tentativeBusy: v })}
          />
          <Switch
            label="All-day events count as busy"
            description="Off by default: all-day entries are often reminders, not commitments."
            checked={cal.allDayBusy}
            onChange={(v) => pol.mutate({ ...policy, allDayBusy: v })}
          />
          <Switch
            label="Show events as “Busy” only"
            description="Event titles are not stored on this computer."
            checked={cal.privacyGeneric}
            onChange={(v) => pol.mutate({ ...policy, privacyGeneric: v })}
          />
        </div>
      )}
    </li>
  );
}

function DisconnectDialog({ account, open, onOpenChange }: { account: CalendarAccount; open: boolean; onOpenChange: (v: boolean) => void }) {
  const qc = useQueryClient();
  const [purge, setPurge] = React.useState(false);
  const run = useMutation({
    mutationFn: () => calendarApi.disconnect(account.id, purge),
    onSuccess: (s) => {
      qc.setQueryData(calendarKeys.status, s);
      onOpenChange(false);
      toast.success(purge ? "Google Calendar disconnected and cached events deleted" : "Google Calendar disconnected");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  React.useEffect(() => {
    if (open) setPurge(false);
  }, [open]);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title="Disconnect Google Calendar?"
        description="StudySpace stops syncing and removes its sign-in from your keychain. Nothing in your Google Calendar is changed."
        footer={
          <>
            <DialogClose asChild>
              <Button variant="secondary">Cancel</Button>
            </DialogClose>
            <Button variant={purge ? "destructive" : "primary"} loading={run.isPending} onClick={() => run.mutate()}>
              {purge ? "Disconnect and delete cached events" : "Disconnect"}
            </Button>
          </>
        }
      >
        <fieldset className="flex flex-col gap-2">
          <legend className="sr-only">Cached events</legend>
          {[
            { v: false, title: "Keep cached events", body: "They stop counting as busy time; reconnecting resumes from them." },
            { v: true, title: "Delete cached events from this computer", body: "Removes calendars and event times StudySpace stored." },
          ].map((o) => (
            <label key={String(o.v)} className={cn("flex cursor-default gap-2.5 rounded-md border p-3", purge === o.v ? "border-accent bg-accent-soft" : "border-line")}>
              <input type="radio" name="purge" checked={purge === o.v} onChange={() => setPurge(o.v)} className="mt-1 accent-[var(--accent)]" />
              <span>
                <span className="block text-body font-medium text-fg">{o.title}</span>
                <span className="block text-callout text-fg-secondary">{o.body}</span>
              </span>
            </label>
          ))}
        </fieldset>
      </DialogContent>
    </Dialog>
  );
}

/** Settings › Connections and onboarding card for Google Calendar (read-only). */
export function GoogleCalendarCard({ compact }: { compact?: boolean }) {
  const qc = useQueryClient();
  const tz = useTimezone();
  const now = useNow(30_000);
  const { data: status, isLoading } = useCalendarStatus();
  const [editingClient, setEditingClient] = React.useState(false);
  const [disconnecting, setDisconnecting] = React.useState<CalendarAccount | null>(null);
  const connect = useMutation({
    mutationFn: calendarApi.connect,
    onSuccess: (s) => {
      qc.setQueryData(calendarKeys.status, s);
      toast.success("Google Calendar connected");
    },
    onError: (e) => {
      if (!(isIpcError(e) && e.code === "cancelled")) toast.error(errMsg(e));
    },
  });
  const sync = useMutation({
    mutationFn: calendarApi.syncNow,
    onSuccess: () => qc.invalidateQueries({ queryKey: calendarKeys.status }),
    onError: (e) => toast.error(errMsg(e)),
  });

  const header = (
    <div className="flex items-start gap-3">
      <CalendarDays className="mt-0.5 size-4 shrink-0 text-fg-secondary" aria-hidden />
      <div className="min-w-0 flex-1">
        <p className="text-body font-medium text-fg">Google Calendar</p>
        <p className="text-callout text-fg-secondary">Reads your busy times so study blocks never clash with classes or meetings. Read-only: StudySpace never edits your events.</p>
      </div>
    </div>
  );

  if (isLoading || !status) return <div className="min-h-16">{header}</div>;
  const account = status.accounts[0];
  const line = calendarStatusLine(status, now);

  // --- Not configured: owner must create their own Desktop OAuth client.
  if (!status.configured && !account) {
    return (
      <div>
        {header}
        <div className="ml-7 mt-3">
          <p className="text-callout text-fg-secondary">
            Google requires each app to identify itself with an OAuth client. StudySpace has no shared client or server, so you create your own free one in Google Cloud.
          </p>
          <details className="group mt-2">
            <summary className="flex cursor-default list-none items-center gap-1 text-callout font-medium text-accent-text [&::-webkit-details-marker]:hidden">
              <ChevronRight className="size-3.5 transition-transform group-open:rotate-90" aria-hidden />
              How to set this up (about 5 minutes)
            </summary>
            <SetupSteps />
          </details>
          <ClientForm status={status} />
        </div>
      </div>
    );
  }

  const connected = account && account.status === "connected";
  return (
    <div>
      {header}
      <div className="ml-7 mt-3 flex flex-col gap-3">
        {account?.status === "needs_reauth" && (
          <Banner
            tone="warning"
            title="Reconnect Google Calendar"
            actions={
              <Button size="sm" variant="secondary" loading={connect.isPending} onClick={() => connect.mutate()}>
                Reconnect
              </Button>
            }
          >
            {account.lastError ?? "Google sign-in expired. Cached busy times are kept until you reconnect."}
          </Banner>
        )}
        {connected && status.state === "error" && status.lastError && (
          <Banner
            tone="warning"
            title={status.offline ? "Offline — showing cached busy times" : "The last sync didn't finish"}
            actions={
              <Button size="sm" variant="secondary" loading={sync.isPending} onClick={() => sync.mutate()}>
                Try again
              </Button>
            }
          >
            {status.lastError}
          </Banner>
        )}

        {account ? (
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span className="text-body text-fg">{account.email ?? "Google account"}</span>
            <span className={cn("flex items-center gap-1 text-caption", line.tone === "warn" ? "text-warning-fg" : "text-fg-tertiary")}>
              {line.tone === "ok" ? <CircleCheck className="size-3 text-success-fg" aria-hidden /> : line.tone === "warn" ? <TriangleAlert className="size-3" aria-hidden /> : <Unplug className="size-3" aria-hidden />}
              {line.text}
            </span>
            {status.lastSuccessAt && <span className="text-caption font-normal text-fg-tertiary">({formatDateTime(status.lastSuccessAt, tz)})</span>}
            <div className="ml-auto flex gap-1.5">
              {connected && (
                <Button size="sm" variant="ghost" icon={<RefreshCw className={cn(status.syncing && "animate-spin motion-reduce:animate-none")} />} loading={sync.isPending} onClick={() => sync.mutate()}>
                  Refresh now
                </Button>
              )}
              <Button size="sm" variant="destructive-ghost" onClick={() => setDisconnecting(account)}>
                Disconnect…
              </Button>
            </div>
          </div>
        ) : connect.isPending ? (
          <div className="flex items-center gap-3 rounded-md bg-inset px-3 py-2.5">
            <p className="flex-1 text-callout text-fg-secondary">Finish signing in to Google in your browser. StudySpace asks only for read-only access.</p>
            <Button size="sm" variant="ghost" onClick={() => calendarApi.cancelConnect()}>
              Cancel
            </Button>
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-3">
            <Button variant="primary" icon={<CalendarDays />} onClick={() => connect.mutate()}>
              Connect Google Calendar
            </Button>
            <span className="flex items-center gap-1 text-caption font-normal text-fg-tertiary">
              <Lock className="size-3" aria-hidden />
              Opens your browser · read-only access
            </span>
          </div>
        )}

        {account && account.calendars.length > 0 && (
          <section aria-label="Calendars">
            <p className="text-callout font-medium text-fg">Calendars that block study time</p>
            <ul className="divide-y divide-line-subtle">
              {account.calendars.map((c) => (
                <CalendarRow key={c.id} cal={c} compact={compact} />
              ))}
            </ul>
          </section>
        )}

        {!compact && (
          <div className="border-t border-line-subtle pt-3">
            {editingClient ? (
              <ClientForm status={status} onDone={() => setEditingClient(false)} />
            ) : (
              <p className="flex flex-wrap items-center gap-2 text-caption font-normal text-fg-tertiary">
                OAuth client {status.clientIdHint ?? "not set"}
                {status.hasClientSecret ? " · with secret" : ""}
                <Button variant="link" size="sm" onClick={() => setEditingClient(true)}>
                  Change
                </Button>
              </p>
            )}
            <details className="group mt-1">
              <summary className="flex cursor-default list-none items-center gap-1 text-caption font-medium text-accent-text [&::-webkit-details-marker]:hidden">
                <ChevronRight className="size-3 transition-transform group-open:rotate-90" aria-hidden />
                Setup steps
              </summary>
              <SetupSteps />
            </details>
          </div>
        )}
      </div>
      {disconnecting && <DisconnectDialog account={disconnecting} open onOpenChange={(v) => !v && setDisconnecting(null)} />}
    </div>
  );
}

/** Planner banner when calendar busy times may be out of date (offline/stale/needs sign-in). */
export function CalendarStaleBanner() {
  const tz = useTimezone();
  const { data: s } = useCalendarStatus();
  const sync = useMutation({ mutationFn: calendarApi.syncNow });
  if (!s || !s.accounts.some((a) => a.status !== "disconnected")) return null;
  if (s.state === "needs_reauth") {
    return (
      <Banner tone="warning" title="Google Calendar needs you to sign in again">
        Busy times from the last successful sync are still used for planning. Reconnect in Settings › Connections.
      </Banner>
    );
  }
  if (!s.stale && !s.offline) return null;
  const when = s.lastSuccessAt ? formatDateTime(s.lastSuccessAt, tz) : null;
  return (
    <Banner
      tone="warning"
      title={when ? `Calendar last synced ${when} — busy times may be out of date` : "Calendar hasn't synced yet — busy times may be missing"}
      actions={
        <Button size="sm" variant="secondary" loading={sync.isPending} onClick={() => sync.mutate()}>
          Sync now
        </Button>
      }
    >
      {s.offline ? "StudySpace couldn't reach Google. It keeps using the cached busy times." : null}
    </Banner>
  );
}
