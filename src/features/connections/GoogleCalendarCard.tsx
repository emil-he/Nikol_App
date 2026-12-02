import * as React from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate } from "react-router-dom";
import { openUrl } from "@tauri-apps/plugin-opener";
import { CalendarDays, Check, ChevronRight, CircleCheck, Copy, ExternalLink, KeyRound, Lock, MoreHorizontal, RefreshCw, TriangleAlert, Unplug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Input, Switch } from "@/components/ui/field";
import { Dialog, DialogClose, DialogContent, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Tooltip } from "@/components/ui/overlay";
import { Badge, Banner } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { cn } from "@/lib/cn";
import { calendarApi, calendarKeys, calendarStatusLine, type CalendarAccount, type CalendarDto, type CalendarStatus } from "@/lib/ipc/calendar";
import { isIpcError } from "@/lib/ipc/client";
import { formatDate, formatDateTime, formatTime, localDateKey, plural } from "@/lib/format";
import { useNow } from "@/lib/useNow";
import { useTimezone } from "@/app/appStore";
import { useCalendarStatus } from "./useCalendarStatus";

const errMsg = (e: unknown) => (isIpcError(e) ? e.message : e instanceof Error ? e.message : String(e));
const CLIENT_ID_RE = /^[^\s]+\.apps\.googleusercontent\.com$/;
const SCOPES = ["https://www.googleapis.com/auth/calendar.calendarlist.readonly", "https://www.googleapis.com/auth/calendar.events.readonly"];

/** "11:28 p.m." today, otherwise "Tue 1 Dec 8:30 p.m.". */
function whenText(ms: number, now: number, tz: string) {
  return localDateKey(ms, tz) === localDateKey(now, tz) ? formatTime(ms, tz) : formatDateTime(ms, tz);
}

function CopyButton({ text, label }: { text: string; label: string }) {
  const [copied, setCopied] = React.useState(false);
  return (
    <Tooltip content={copied ? "Copied" : `Copy ${label}`}>
      <Button
        variant="ghost"
        size="icon-sm"
        aria-label={`Copy ${label}`}
        onClick={() => {
          navigator.clipboard?.writeText(text).then(() => {
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
          });
        }}
      >
        {copied ? <Check /> : <Copy />}
      </Button>
    </Tooltip>
  );
}

/** Owner setup steps (mirrors docs/CALENDAR_SYNC.md §4). */
function SetupSteps() {
  return (
    <ol className="mt-2 flex list-decimal flex-col gap-1.5 pl-5 text-callout text-fg-secondary marker:text-fg-tertiary">
      <li>
        Open{" "}
        <button
          type="button"
          onClick={() => openUrl("https://console.cloud.google.com/").catch(() => {})}
          className="inline-flex items-center gap-1 font-medium text-accent-text hover:underline [cursor:pointer]"
        >
          console.cloud.google.com
          <ExternalLink className="size-3" aria-hidden />
        </button>{" "}
        and create a project (for example “StudySpace personal”).
      </li>
      <li>
        In <span className="font-medium text-fg">APIs & Services › Library</span>, enable the <span className="font-medium text-fg">Google Calendar API</span>.
      </li>
      <li>
        Configure the <span className="font-medium text-fg">OAuth consent screen</span> (newer consoles call it Google Auth Platform): user type <em>External</em>, publishing status{" "}
        <em>Testing</em>, and add your own Google account under <span className="font-medium text-fg">Test users</span>.
      </li>
      <li>
        Under <span className="font-medium text-fg">Data access</span>, add these two read-only scopes:
        <ul className="mt-1 flex flex-col gap-0.5">
          {SCOPES.map((s) => (
            <li key={s} className="flex items-center gap-1">
              <code className="min-w-0 truncate font-mono text-caption text-fg">{s}</code>
              <CopyButton text={s} label="scope" />
            </li>
          ))}
        </ul>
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
  const [serverError, setServerError] = React.useState<string | null>(null);
  const trimmed = id.trim();
  const formatError = trimmed && !CLIENT_ID_RE.test(trimmed) ? "A client ID ends with “.apps.googleusercontent.com” — check you copied the client ID, not the project ID." : null;
  const save = useMutation({
    mutationFn: () => calendarApi.setClient(trimmed, secret.trim() || null),
    onSuccess: (s) => {
      qc.setQueryData(calendarKeys.status, s);
      setId("");
      setSecret("");
      setServerError(null);
      onDone?.();
    },
    onError: (e) => setServerError(errMsg(e)),
  });
  return (
    <form
      className="mt-3 flex flex-col gap-3"
      onSubmit={(e) => {
        e.preventDefault();
        if (!formatError && trimmed) save.mutate();
      }}
    >
      <Field label="OAuth client ID" htmlFor="gc-client-id" error={formatError ?? serverError} help="Stored in your system keychain, never in StudySpace's files or backups.">
        <Input id="gc-client-id" value={id} onChange={(e) => setId(e.target.value)} placeholder="1234567890-abc….apps.googleusercontent.com" autoComplete="off" spellCheck={false} />
      </Field>
      <Field label="Client secret" htmlFor="gc-client-secret" optional help="Stored in your system keychain, like the client ID. Google treats Desktop secrets as non-confidential.">
        <Input id="gc-client-secret" type="password" value={secret} onChange={(e) => setSecret(e.target.value)} autoComplete="off" spellCheck={false} />
      </Field>
      <div className="flex justify-end gap-2">
        {status.configured && onDone && (
          <Button variant="ghost" onClick={onDone}>
            Cancel
          </Button>
        )}
        <Button type="submit" variant="secondary" disabled={!trimmed || !!formatError} loading={save.isPending}>
          Save client ID
        </Button>
      </div>
    </form>
  );
}

function policySummary(c: CalendarDto) {
  return [c.tentativeBusy ? "Tentative = busy" : "Tentative ignored", c.allDayBusy ? "All-day = busy" : "All-day ignored", c.privacyGeneric ? "Titles hidden" : "Titles kept"].join(" · ");
}

function CalendarRow({ cal, compact }: { cal: CalendarDto; compact?: boolean }) {
  const qc = useQueryClient();
  const [open, setOpen] = React.useState(false);
  const onErr = (e: unknown) => toast.error(errMsg(e));
  const sel = useMutation({
    mutationFn: (v: boolean) => calendarApi.setSelected(cal.id, v),
    onSuccess: (s, v) => {
      qc.setQueryData(calendarKeys.status, s);
      if (v) setOpen(true); // first enable: show what counts as busy
    },
    onError: onErr,
  });
  const pol = useMutation({
    mutationFn: (p: { tentativeBusy: boolean; allDayBusy: boolean; privacyGeneric: boolean }) => calendarApi.setPolicy(cal.id, p),
    onSuccess: (s) => qc.setQueryData(calendarKeys.status, s),
    onError: onErr,
  });
  const policy = { tentativeBusy: cal.tentativeBusy, allDayBusy: cal.allDayBusy, privacyGeneric: cal.privacyGeneric };
  const panelId = `cal-policy-${cal.id}`;
  return (
    <li className="py-2">
      <div className="flex min-h-7 items-center gap-2">
        <input
          id={`cal-${cal.id}`}
          type="checkbox"
          checked={cal.selected}
          disabled={cal.removed}
          onChange={(e) => sel.mutate(e.target.checked)}
          className="size-4 shrink-0 accent-[var(--accent)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
        />
        <label htmlFor={`cal-${cal.id}`} className={cn("flex min-w-0 items-center gap-2 text-body", cal.removed ? "text-fg-tertiary" : "text-fg")}>
          <span className="truncate">{cal.summary || "Untitled calendar"}</span>
          {cal.primary && <Badge>Primary</Badge>}
        </label>
        {cal.selected && !compact && (
          <>
            <span className="ml-auto min-w-0 truncate text-caption font-normal text-fg-tertiary">{policySummary(cal)}</span>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-expanded={open}
              aria-controls={panelId}
              aria-label={`Busy-time settings for ${cal.summary}`}
              onClick={() => setOpen((o) => !o)}
              className="shrink-0"
            >
              <ChevronRight className={cn("transition-transform", open && "rotate-90")} />
            </Button>
          </>
        )}
      </div>
      {cal.removed && <p className="ml-6 text-caption font-normal text-fg-tertiary">No longer in your Google calendar list — not synced.</p>}
      {cal.selected && cal.syncStatus === "error" && (
        <p className="ml-6 flex items-center gap-1 text-caption text-warning-fg">
          <TriangleAlert className="size-3 shrink-0" aria-hidden />
          {cal.error ?? "This calendar couldn't be synced."}
        </p>
      )}
      {cal.selected && !compact && open && (
        <div id={panelId} className="ml-6 mt-2 flex flex-col gap-2 rounded-md bg-inset px-3 py-2">
          <Switch label="Tentative events count as busy" checked={cal.tentativeBusy} onChange={(v) => pol.mutate({ ...policy, tentativeBusy: v })} />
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
              {purge ? "Disconnect and delete" : "Disconnect"}
            </Button>
          </>
        }
      >
        <fieldset className="flex flex-col gap-2">
          <legend className="sr-only">Cached events</legend>
          {[
            { v: false, title: "Keep cached events", body: "Kept for when you reconnect. The planner ignores them until then." },
            { v: true, title: "Delete cached events from this computer", body: "Removes the calendars and event times StudySpace stored." },
          ].map((o) => (
            <label key={String(o.v)} className={cn("flex gap-2.5 rounded-md border p-3", purge === o.v ? "border-accent bg-accent-soft" : "border-line")}>
              <input type="radio" name="purge" checked={purge === o.v} onChange={() => setPurge(o.v)} className="mt-1 accent-[var(--accent)]" />
              <span>
                <span className="block text-body font-medium text-fg">{o.title}</span>
                <span className="block text-callout text-fg-secondary">{o.body}</span>
              </span>
            </label>
          ))}
        </fieldset>
        <p className="mt-3 text-caption font-normal text-fg-tertiary">Your current plan isn't changed. The next plan will no longer avoid these busy times.</p>
      </DialogContent>
    </Dialog>
  );
}

function ErrorBanner({ status, onSync, syncing }: { status: CalendarStatus; onSync: () => void; syncing: boolean }) {
  const action = (
    <Button size="sm" variant="secondary" loading={syncing} onClick={onSync}>
      Sync now
    </Button>
  );
  if (status.errorKind === "offline")
    return (
      <Banner tone="warning" title="Offline — using cached busy times" actions={action}>
        StudySpace couldn't reach Google. It keeps planning with the last synced busy times and retries automatically.
      </Banner>
    );
  if (status.errorKind === "rate_limited")
    return (
      <Banner tone="warning" title="Google asked StudySpace to slow down" actions={action}>
        Syncing resumes automatically in a few minutes. Cached busy times are still used.
      </Banner>
    );
  return (
    <Banner tone="warning" title="Google Calendar had a problem — retrying automatically" actions={action}>
      {status.lastError}
    </Banner>
  );
}

/**
 * Google Calendar (read-only) connection: setup, connect, account, calendars and
 * policies. Renders as divider-row content (no outer card border) so it slots into
 * Settings › Connections and onboarding.
 */
export function GoogleCalendarCard({ compact }: { compact?: boolean }) {
  const qc = useQueryClient();
  const tz = useTimezone();
  const now = useNow(30_000);
  const { data: status, isLoading } = useCalendarStatus();
  const [editingClient, setEditingClient] = React.useState(false);
  const [showSteps, setShowSteps] = React.useState(false);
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

  const waiting = connect.isPending && (
    <div className="flex items-center gap-3 rounded-md bg-inset px-3 py-2.5" role="status">
      <p className="flex-1 text-callout text-fg-secondary">Waiting for your browser… Finish signing in to Google; StudySpace asks only for read-only access.</p>
      <Button size="sm" variant="ghost" onClick={() => calendarApi.cancelConnect()}>
        Cancel
      </Button>
    </div>
  );

  // Not configured: the owner creates their own free Desktop OAuth client.
  if (!status.configured && !account) {
    return (
      <div>
        {header}
        <div className="ml-7 mt-3">
          <p className="text-callout text-fg-secondary">
            Google requires each app to identify itself with an OAuth client. StudySpace has no shared client or server, so you create your own free one in Google Cloud.
          </p>
          <details className="group mt-2">
            <summary className="flex list-none items-center gap-1 text-callout font-medium text-accent-text [&::-webkit-details-marker]:hidden">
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

  const connected = account?.status === "connected";
  const needsReauth = account?.status === "needs_reauth";
  const errorShown = connected && status.state === "error" && !!status.lastError;
  const syncedLine = status.lastSuccessAt ? whenText(status.lastSuccessAt, now, tz) : null;

  return (
    <div>
      {header}
      <div className="ml-7 mt-3 flex flex-col gap-3">
        {needsReauth && (
          <Banner
            tone="warning"
            icon={KeyRound}
            title="Google sign-in expired — reconnect to keep busy times up to date"
            actions={
              <Button size="sm" variant="primary" loading={connect.isPending} onClick={() => connect.mutate()}>
                Reconnect
              </Button>
            }
          >
            {account?.lastError ?? "Google ends sign-ins after 7 days while your OAuth app is in Testing mode. Cached busy times are still used."}
          </Banner>
        )}
        {errorShown && <ErrorBanner status={status} onSync={() => sync.mutate()} syncing={sync.isPending} />}
        {waiting}

        {account ? (
          <div className="flex items-start gap-2">
            <div className="min-w-0 flex-1">
              <p className="truncate text-body font-medium text-fg">{account.email ?? "Google account"}</p>
              {errorShown || needsReauth ? (
                <p className="text-caption font-normal text-fg-tertiary">{syncedLine ? `Last synced ${syncedLine}` : "Not synced yet"}</p>
              ) : (
                <p className={cn("flex items-center gap-1 text-caption", line.tone === "warn" ? "text-warning-fg" : "text-fg-tertiary")}>
                  {line.tone === "ok" ? <CircleCheck className="size-3 text-success-fg" aria-hidden /> : line.tone === "warn" ? <TriangleAlert className="size-3" aria-hidden /> : <Unplug className="size-3" aria-hidden />}
                  <span className="tabular-nums">{status.lastSuccessAt ? `Synced ${line.text.replace(/^Synced /, "")} · ${syncedLine}` : line.text}</span>
                </p>
              )}
            </div>
            {connected && !errorShown && (
              <Button size="sm" variant="ghost" icon={<RefreshCw className={cn(status.syncing && "animate-spin motion-reduce:animate-none")} />} loading={sync.isPending} onClick={() => sync.mutate()}>
                Sync now
              </Button>
            )}
            <Menu>
              <MenuTrigger asChild>
                <Button variant="ghost" size="icon-sm" aria-label="Google Calendar options">
                  <MoreHorizontal />
                </Button>
              </MenuTrigger>
              <MenuContent>
                <MenuItem onSelect={() => setEditingClient(true)}>Change OAuth client…</MenuItem>
                <MenuItem onSelect={() => setShowSteps((v) => !v)}>{showSteps ? "Hide setup steps" : "Setup steps"}</MenuItem>
                <MenuSeparator />
                <MenuItem destructive onSelect={() => setDisconnecting(account)}>
                  Disconnect…
                </MenuItem>
              </MenuContent>
            </Menu>
          </div>
        ) : (
          !connect.isPending && (
            <div className="flex flex-wrap items-center gap-3">
              <Button variant="primary" icon={<CalendarDays />} onClick={() => connect.mutate()}>
                Connect Google Calendar
              </Button>
              <span className="flex items-center gap-1 text-caption font-normal text-fg-tertiary">
                <Lock className="size-3" aria-hidden />
                Opens your browser · read-only access
              </span>
              <Button variant="link" size="sm" className="ml-auto" onClick={() => setEditingClient(true)}>
                Change OAuth client
              </Button>
            </div>
          )
        )}

        {editingClient && <ClientForm status={status} onDone={() => setEditingClient(false)} />}
        {showSteps && <SetupSteps />}

        {account && account.calendars.length > 0 && (
          <section aria-label="Calendars">
            <p className="text-callout font-medium text-fg">Calendars that block study time</p>
            <ul className="divide-y divide-line-subtle">
              {account.calendars.map((c) => (
                <CalendarRow key={c.id} cal={c} compact={compact} />
              ))}
            </ul>
            {connected && status.calendarsSynced > 0 && (
              <p className="mt-1 text-caption font-normal tabular-nums text-fg-tertiary">
                {plural(status.eventsCached, "event")} from {plural(status.calendarsSynced, "calendar")}
                {status.windowEndAt ? `, busy times through ${formatDate(status.windowEndAt, tz)}` : ""}
              </p>
            )}
          </section>
        )}
      </div>
      {disconnecting && <DisconnectDialog account={disconnecting} open onOpenChange={(v) => !v && setDisconnecting(null)} />}
    </div>
  );
}

/** Planner banner when calendar busy times may be out of date (offline/stale/needs sign-in). */
export function CalendarStaleBanner() {
  const tz = useTimezone();
  const now = useNow(60_000);
  const navigate = useNavigate();
  const { data: s } = useCalendarStatus();
  const sync = useMutation({ mutationFn: calendarApi.syncNow });
  if (!s || !s.accounts.some((a) => a.status !== "disconnected")) return null;
  if (s.state === "needs_reauth") {
    return (
      <Banner
        tone="warning"
        icon={KeyRound}
        title="Google sign-in expired — busy times may be out of date"
        actions={
          <Button size="sm" variant="secondary" onClick={() => navigate("/settings")}>
            Reconnect
          </Button>
        }
      >
        Planning keeps using the busy times from the last successful sync.
      </Banner>
    );
  }
  if (!s.stale && !s.offline) return null;
  const when = s.lastSuccessAt ? whenText(s.lastSuccessAt, now, tz) : null;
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
