// A comment on a ticket, kept by the app (`threads`, decision 0217): the place names the ticket and quotes its notes.

// By namespace: an app before decision 0217 has no `threads`, and naming it would stop Backlog from loading there.
import * as app from "@getorrery/app";
import type { Mark, PressAt } from "@getorrery/app";
import type { Ticket } from "./backlog";

/** The app's comments; undefined in an older app, where a ticket shows no Comment. */
export const threads = (app as { threads?: typeof app.threads }).threads;

/** Open the app's box on `t`, for `session`; a refusal or a failure is said. */
export async function commentOn(t: Ticket, at?: PressAt, session?: string): Promise<void> {
  const r = await threads?.write({ at: t.id, label: `Ticket · ${t.title}`, ...(t.notes ? { quote: t.notes } : {}) }, at, session);
  if (r && !r.ok) app.notify("refused" in r ? `${r.refused.why}: ${r.refused.fix}` : `The comment box did not open: ${r.error}`);
}

/** The session's open threads on `t`. */
export const threadsOn = (t: Ticket, session?: string): Mark[] =>
  (threads?.of(session) ?? []).filter((m) => m.state === "open" && "at" in m.place && m.place.at === t.id);
