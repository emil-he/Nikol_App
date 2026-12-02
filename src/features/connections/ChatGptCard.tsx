import * as React from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Bot, CircleCheck, ExternalLink, RefreshCw, TriangleAlert, Unplug } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Field, Select } from "@/components/ui/field";
import { Dialog, DialogContent } from "@/components/ui/overlay";
import { ProvenanceChip } from "@/components/ui/status";
import { toast } from "@/components/ui/toast";
import { aiApi, aiKeys, MANAGE_USAGE_URL, type AiStatus } from "@/lib/ipc/ai";
import { isIpcError } from "@/lib/ipc/client";
import { useAiStatus } from "./useAiStatus";

function errMsg(e: unknown) {
  return isIpcError(e) ? e.message : String(e);
}

/** One-time notice after the first plan-usage sign-in (OpenAI UI guidance). */
export function PlanWelcome() {
  const qc = useQueryClient();
  const { data } = useAiStatus();
  const show = !!data && data.status === "connected" && data.planUsageEnabled && !data.welcomeShown;
  const done = useMutation({
    mutationFn: aiApi.markWelcomeShown,
    onSettled: () => qc.invalidateQueries({ queryKey: aiKeys.status }),
  });
  return (
    <Dialog open={show} onOpenChange={(o) => !o && done.mutate()}>
      <DialogContent
        title="You’re using your ChatGPT plan"
        description="StudySpace's tutor, question generation and grading now run on your ChatGPT plan's allowance. There's no separate billing; usage limits are managed in your ChatGPT settings."
        footer={
          <>
            <Button variant="ghost" icon={<ExternalLink />} onClick={() => openUrl(MANAGE_USAGE_URL).catch(() => {})}>
              Manage usage
            </Button>
            <Button variant="primary" onClick={() => done.mutate()} autoFocus>
              Got it
            </Button>
          </>
        }
      />
    </Dialog>
  );
}

function Connected({ s }: { s: AiStatus }) {
  const qc = useQueryClient();
  const set = (next: AiStatus) => qc.setQueryData(aiKeys.status, next);
  const models = useMutation({ mutationFn: aiApi.refreshModels, onSuccess: set, onError: (e) => toast.error(errMsg(e)) });
  const model = useMutation({ mutationFn: (slug: string) => aiApi.setModel(slug), onSuccess: set, onError: (e) => toast.error(errMsg(e)) });
  const disconnect = useMutation({
    mutationFn: aiApi.disconnect,
    onSuccess: (next) => {
      set(next);
      toast.success("Disconnected from ChatGPT");
    },
    onError: (e) => toast.error(errMsg(e)),
  });
  return (
    <div className="flex flex-col gap-4">
      <p className="flex items-center gap-2 text-body text-fg">
        <CircleCheck className="size-4 text-success-fg" aria-hidden />
        Signed in{s.email ? ` as ${s.email}` : ""} · using your ChatGPT plan
      </p>
      <Field label="Model" htmlFor="ai-model" help="Models offered for your account. Faster models answer sooner; larger ones explain more carefully.">
        <div className="flex gap-2">
          <Select id="ai-model" value={s.model ?? ""} onChange={(e) => model.mutate(e.target.value)} disabled={s.models.length === 0}>
            {s.models.length === 0 && <option value="">No models loaded</option>}
            {s.models.map((m) => (
              <option key={m.slug} value={m.slug}>
                {m.displayName}
              </option>
            ))}
          </Select>
          <Button variant="secondary" size="icon" aria-label="Refresh model list" loading={models.isPending} onClick={() => models.mutate()}>
            <RefreshCw />
          </Button>
        </div>
      </Field>
      <div className="flex flex-wrap gap-2">
        <Button variant="secondary" icon={<ExternalLink />} onClick={() => openUrl(MANAGE_USAGE_URL).catch(() => {})}>
          Manage usage
        </Button>
        <Button variant="ghost" icon={<Unplug />} loading={disconnect.isPending} onClick={() => disconnect.mutate()}>
          Disconnect
        </Button>
      </div>
    </div>
  );
}

/** ChatGPT connection card for Settings › Connections and onboarding. */
export function ChatGptCard({ compact }: { compact?: boolean }) {
  const qc = useQueryClient();
  const { data: s } = useAiStatus();
  const [waiting, setWaiting] = React.useState(false);
  const connect = useMutation({
    mutationFn: async () => {
      setWaiting(true);
      try {
        return await aiApi.connect();
      } finally {
        setWaiting(false);
      }
    },
    onSuccess: (next) => {
      qc.setQueryData(aiKeys.status, next);
      if (next.planUsageEnabled) toast.success("ChatGPT connected");
    },
    onError: (e) => {
      if (!isIpcError(e) || e.code !== "cancelled") toast.error(errMsg(e));
    },
  });
  if (!s) return null;
  const connected = s.status !== "not_connected";
  const connectButton = (label: string) =>
    waiting ? (
      <div className="flex items-center gap-3">
        <p className="text-callout text-fg-secondary">Finish signing in in your browser…</p>
        <Button variant="ghost" onClick={() => aiApi.cancelConnect()}>
          Cancel
        </Button>
      </div>
    ) : (
      <Button variant="primary" loading={connect.isPending} onClick={() => connect.mutate()}>
        {label}
      </Button>
    );

  return (
    <div className={compact ? "flex flex-col gap-3" : "flex flex-col gap-4"}>
      {!compact && (
        <div className="flex items-start gap-3">
          <div className="flex size-8 shrink-0 items-center justify-center rounded-md border border-line-subtle bg-inset">
            <Bot className="size-4 text-fg-secondary" aria-hidden />
          </div>
          <div>
            <p className="text-body font-medium text-fg">ChatGPT</p>
            <p className="text-callout text-fg-secondary">If your ChatGPT plan is eligible, StudySpace can use it for the tutor, topic suggestions, question generation and grading, with no API key or separate billing. Eligibility is checked after you sign in.</p>
          </div>
        </div>
      )}
      {s.status === "connected" && s.planUsageEnabled && <Connected s={s} />}
      {s.status === "connected" && !s.planUsageEnabled && (
        <div className="flex flex-col gap-3">
          <p className="flex items-start gap-2 text-callout text-fg">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning-fg" aria-hidden /> Signed in, but StudySpace wasn't allowed to use your ChatGPT plan. Reconnect and approve plan usage.
          </p>
          {connectButton("Continue with ChatGPT")}
        </div>
      )}
      {s.status === "needs_reauth" && (
        <div className="flex flex-col gap-3">
          <p className="flex items-start gap-2 text-callout text-fg">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning-fg" aria-hidden /> {s.statusDetail ?? "Your ChatGPT sign-in expired."} AI features are paused; everything else works.
          </p>
          {connectButton("Sign in with ChatGPT")}
        </div>
      )}
      {s.status === "usage_limited" && (
        <div className="flex flex-col gap-3">
          <p className="flex items-start gap-2 text-callout text-fg">
            <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning-fg" aria-hidden /> Your ChatGPT plan's usage limit for StudySpace has been reached. StudySpace won't switch to paid usage.
          </p>
          <div className="flex gap-2">
            <Button variant="primary" icon={<ExternalLink />} onClick={() => openUrl(MANAGE_USAGE_URL).catch(() => {})}>
              Manage usage
            </Button>
          </div>
          <Connected s={s} />
        </div>
      )}
      {s.status === "not_eligible" && (
        <p className="flex items-start gap-2 text-callout text-fg">
          <TriangleAlert className="mt-0.5 size-4 shrink-0 text-warning-fg" aria-hidden /> {s.statusDetail ?? "This ChatGPT account can't use its plan in StudySpace."} Demo mode stays available.
        </p>
      )}
      {!connected && (
        <div className="flex flex-col gap-3">
          {s.statusDetail && <p className="text-callout text-fg-secondary">{s.statusDetail}</p>}
          <div className="flex flex-wrap items-center gap-3">
            {connectButton("Continue with ChatGPT")}
            {!waiting && <ProvenanceChip kind="demo" label="Demo mode until connected" />}
          </div>
          {!compact && (
            <p className="text-caption font-normal text-fg-tertiary">
              Sign-in happens in your browser on openai.com; StudySpace never sees your password. When you use AI features, the question and the relevant excerpts from that course are sent to OpenAI. Sign-in tokens stay in your system keychain.
            </p>
          )}
        </div>
      )}
    </div>
  );
}
