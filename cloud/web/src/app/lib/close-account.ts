/** Closing the account (`DELETE /api/v1/account`): what the dialog lists, checks and says after. */
import type { Account, CloseAccountResult } from "../api/types";

/** What the person must type: the account's email, or the GitHub login when it has none. */
export function confirmWord(a: Account | null | undefined): string {
  return (a?.email ?? a?.github_login ?? "").trim();
}

/** Typed right: the same as the server checks it (trimmed, any case). */
export function confirmMatches(typed: string, a: Account | null | undefined): boolean {
  const want = confirmWord(a).toLowerCase();
  return want !== "" && typed.trim().toLowerCase() === want;
}

function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** The lines "this destroys": counts of what the account holds right now. */
export function closeSummary(h: { instances: number; computers: number; sessions: number; screens: number; sshKeys: number }): string[] {
  const lines: string[] = [];
  if (h.instances > 0) lines.push(`${plural(h.instances, "instance")}: servers and disks deleted, billing stopped`);
  if (h.computers > 0) lines.push(`${plural(h.computers, "computer")} unpaired (their files stay where they are)`);
  if (h.sessions > 0) lines.push(`${plural(h.sessions, "session summary", "session summaries")} and their logs`);
  if (h.screens > 0) lines.push(`${plural(h.screens, "signed-in screen")}, this one included, signed out`);
  if (h.sshKeys > 0) lines.push(plural(h.sshKeys, "SSH key"));
  lines.push("Your settings, vaulted provider keys and notification subscriptions");
  return lines;
}

/** After the close: nothing for a clean one, else what stayed, to do by hand or ask support about. */
export function failureLine(r: CloseAccountResult): string | null {
  if (!r.failures.length) return null;
  const what = r.failures.map((f) => (f.what === "instance" ? `instance ${f.name ?? f.id}` : `subscription ${f.id}`)).join(", ");
  return `The account is closed, but ${what} could not be removed: ${r.failures[0].error}. Support has the details in the server log.`;
}
