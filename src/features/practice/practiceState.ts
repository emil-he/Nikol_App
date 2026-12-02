import type { AttemptView, ItemBrief, ItemState, PresentedQuestion, RoundSummary } from "@/lib/ipc/practice";

/** States in which the answer can still be edited. */
export function isEditable(state: ItemState): boolean {
  return state === "not_started" || state === "presenting" || state === "draft_answer" || state === "submitted";
}

export function canSubmit(q: Pick<PresentedQuestion, "qtype" | "state">, answer: string, choiceIds: string[]): boolean {
  if (!isEditable(q.state)) return false;
  return q.qtype === "mcq" ? choiceIds.length > 0 : answer.trim().length > 0;
}

/** Score shown to the student: the corrected score when a correction exists. */
export function effectiveScore(a: Pick<AttemptView, "score" | "correctedScore">): number | null {
  return a.correctedScore ?? a.score;
}

/** "3 / 5", "2.5 / 4" — tabular, no rounding beyond half points. */
export function formatPoints(n: number): string {
  return Number.isInteger(n) ? String(n) : (Math.round(n * 10) / 10).toString();
}

export type Segment = { questionId: string; kind: "done" | "current" | "todo" | "skipped"; label: string };

/** Progress strip for primary questions (follow-ups excluded). */
export function progressSegments(items: ItemBrief[], currentId: string | null, currentFollowUpOf: string | null): Segment[] {
  const anchor = currentFollowUpOf ?? currentId;
  return items
    .filter((i) => i.followUpOf === null)
    .map((i) => {
      const kind: Segment["kind"] =
        i.questionId === anchor ? "current" : i.state === "skipped" ? "skipped" : i.state === "evaluated" || i.state === "complete" ? "done" : "todo";
      const label = `Question ${i.position}: ${kind === "current" ? "current" : kind === "done" ? "answered" : kind === "skipped" ? "skipped" : "not answered yet"}`;
      return { questionId: i.questionId, kind, label };
    });
}

/** "Attempted 3 · Independent 3" line under the strip. */
export function roundProgressText(r: Pick<RoundSummary, "attempted" | "independent" | "total" | "skipped">): string {
  const parts = [`Attempted ${r.attempted}`, `Independent ${r.independent}`];
  if (r.skipped) parts.push(`Skipped ${r.skipped}`);
  return parts.join(" · ");
}

export function percent(ratio: number | null | undefined): string {
  return ratio == null ? "N/A" : `${Math.round(ratio * 100)}%`;
}

/** Split "text $x^2$ more" into text / math segments. `\$` is a literal dollar. */
export function splitMath(src: string): { math: boolean; text: string }[] {
  const out: { math: boolean; text: string }[] = [];
  let buf = "";
  let inMath = false;
  for (let i = 0; i < src.length; i++) {
    const c = src[i]!;
    if (c === "\\" && src[i + 1] === "$") {
      buf += "$";
      i++;
      continue;
    }
    if (c === "$") {
      // A lone "$" followed by a digit or space is currency, not math.
      if (!inMath && (src[i + 1] === undefined || /[\s\d]/.test(src[i + 1]!) || !src.slice(i + 1).includes("$"))) {
        buf += c;
        continue;
      }
      if (buf) out.push({ math: inMath, text: buf });
      buf = "";
      inMath = !inMath;
      continue;
    }
    buf += c;
  }
  if (buf) out.push({ math: false, text: inMath ? `$${buf}` : buf });
  return out;
}

/** Keyboard selection for MCQ: A–F or 1–6 → choice index. */
export function choiceIndexForKey(key: string, count: number): number | null {
  const k = key.toUpperCase();
  let idx = -1;
  if (/^[A-F]$/.test(k)) idx = k.charCodeAt(0) - 65;
  else if (/^[1-6]$/.test(k)) idx = Number(k) - 1;
  return idx >= 0 && idx < count ? idx : null;
}

/** Plain-language copy for a grading failure, by IPC error code (design review P1-3). */
export function gradingErrorCopy(code: string | null | undefined, fallback?: string | null): { text: string; connect: boolean } {
  switch (code) {
    case "auth_required":
      return { text: "Sign in to ChatGPT again to grade this answer.", connect: true };
    case "permission_denied":
    case "not_eligible":
      return { text: "ChatGPT plan usage isn't available for this account, so this answer couldn't be graded.", connect: true };
    case "offline":
      return { text: "You seem to be offline. Grading needs a connection to ChatGPT.", connect: false };
    case "quota_exhausted":
      return { text: "Your ChatGPT usage limit has been reached. Try again later.", connect: false };
    case "cancelled":
      return { text: "Grading was cancelled.", connect: false };
    case "provider_error":
      return { text: fallback || "The grader returned something StudySpace couldn't use.", connect: false };
    default:
      return { text: fallback || "Something went wrong while grading.", connect: false };
  }
}

export function wordCount(s: string): number {
  const t = s.trim();
  return t ? t.split(/\s+/).length : 0;
}
