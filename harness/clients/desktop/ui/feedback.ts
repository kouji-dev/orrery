// Send feedback's pure state (decision 0170, board `design/desktop/desktop.dc.html#feedback-footer`): what Send does in each
// state, what is sent and what is copied. Drawn by `feedback.tsx`; sent by the host (`orrery.feedback`, `src/feedback.rs`).

export const KINDS = ["Bug report", "Feature request", "Other"] as const;
/** The most a message holds, in characters; the counter shows from `COUNT_FROM` (the host refuses past `MAX` too). */
export const MAX = 5000;
export const COUNT_FROM = 4500;
/** How long the sent state shows before the dialog closes by itself. */
export const SENT_MS = 2000;

export type Phase = "editing" | "sending" | "sent" | "failed" | "offline";
export interface Draft {
  kind: string;
  message: string;
  email: string;
}
export const emptyDraft = (): Draft => ({ kind: "", message: "", email: "" });

/** `orrery.feedback`'s answer to a send. */
export type Answer = { ok: true } | { ok: false; why: string; fix: string; offline?: boolean };
export interface Failure {
  why: string;
  fix: string;
}

const count = (s: string) => [...s.trim()].length;
/** `something@something`, no space: the only check an email gets. */
export const emailOk = (e: string) => /^[^\s@]+@[^\s@]+$/.test(e.trim());

/** Why Send is off, in the words of its tooltip; null when it is on. */
export function missing(d: Draft): string | null {
  const kind = KINDS.includes(d.kind as (typeof KINDS)[number]);
  const text = count(d.message) > 0;
  if (!kind && !text) return "Pick a kind and write a message";
  if (!kind) return "Pick a kind";
  if (!text) return "Write a message";
  if (count(d.message) > MAX) return `Shorten the message to ${MAX.toLocaleString("en-US")} characters`;
  if (d.email.trim() && !emailOk(d.email)) return "Write the email as name@example.com, or leave it empty";
  return null;
}

/** What Send (the button or Ctrl+Enter) does now: send, or nothing (off, or already sending or sent). */
export function onSend(d: Draft, phase: Phase): "send" | "none" {
  if (phase === "sending" || phase === "sent") return "none";
  return missing(d) ? "none" : "send";
}

/** The count near the limit only (`4,612 / 5,000`), else null. */
export function counter(message: string): string | null {
  const n = count(message);
  return n >= COUNT_FROM ? `${n.toLocaleString("en-US")} / ${MAX.toLocaleString("en-US")}` : null;
}

/** What the host is asked to send: the kind, the text, the email when given. Version and system are the host's. */
export function request(d: Draft): { op: "send"; kind: string; message: string; email?: string } {
  const email = d.email.trim();
  return { op: "send", kind: d.kind, message: d.message.trim(), ...(email ? { email } : {}) };
}

/** The state an answer leads to; a missing answer (an older host) is a failure that says so. */
export function after(a: Answer | null | undefined): { phase: Phase; failure: Failure | null } {
  if (a && a.ok === true) return { phase: "sent", failure: null };
  if (!a) return { phase: "failed", failure: { why: "This Orrery cannot send feedback.", fix: "Copy the message, or open your mail app instead." } };
  return { phase: a.offline ? "offline" : "failed", failure: { why: a.why, fix: a.fix } };
}

/** "Copy the message": the kind, the text and the version line, ready to paste. */
export function plain(d: Draft, version: string, system: string): string {
  return `[Orrery] ${d.kind || "Feedback"}\n\n${d.message.trim()}\n\n--\nOrrery ${version} · ${system}`;
}

/** "Open your mail app instead": the same, as a mail to `to`. */
export function mailto(to: string, d: Draft, version: string, system: string): string {
  const body = `${d.message.trim()}\n\n--\nOrrery ${version} · ${system}`;
  return `mailto:${to}?subject=${encodeURIComponent(`[Orrery] ${d.kind || "Feedback"}`)}&body=${encodeURIComponent(body)}`;
}
