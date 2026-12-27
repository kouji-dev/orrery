// Extensions update themselves at a start (`[updates] extensions`, on unless set to false): the boot screen's last
// step. The rule is pure (`autoUpdatable`, in `boot-lines.ts`), so `boot.test.ts` runs it under node; `updateExtensions` does the calls.
//
// Limits:
// - Only a newer version in the list, of an extension installed from it: a linked folder, a built-in and a "newer
//   build" of the same version are left to Add-ons.
// - Never one that asks for a permission it does not have: that waits for the consent in Add-ons. A wider scope of a
//   permission it already has is not seen (the list names the permissions, not their scopes).
// - The list gets `CHECK_MS` to answer; offline or slow, this start updates nothing and says nothing.
// - A failed update is said once the window is up; the extension stays as it was.
import { effect, signal, untracked } from "nsh";
import { call, explain } from "app/orrery.js";
import { say } from "app/state.js";
import { loadExtensions, type ListMeta, type Row } from "app/extensions.js";
import { autoUpdatable } from "./boot-lines.js";

/** How long the list has to answer before the start goes on without updating. */
export const CHECK_MS = 4000;

/** Where the step is: `total` unknown while the list is read. */
export interface ExtStep {
  done?: number;
  total?: number;
  name?: string;
}

/** The list with its updates, or none when it fails or takes over `CHECK_MS`. */
function listed(): Promise<Row[]> {
  return new Promise((done) => {
    const rows = signal<Row[] | null>(null);
    const failed = signal<string | null>(null);
    const meta = signal<ListMeta | null>(null);
    setTimeout(() => done([]), CHECK_MS);
    loadExtensions(rows, failed, meta);
    effect(() => {
      if (failed() !== null) done([]);
      // A turn later: the rows are set right after `meta`.
      else if (meta() !== null) setTimeout(() => done(untracked(rows) ?? []), 0);
    });
  });
}

/** Updates what `autoUpdatable` names, one at a time, telling `step` on the way; resolves when the start may go on. */
export async function updateExtensions(step: (s: ExtStep) => void): Promise<void> {
  // Asked again before each install: a no can come meanwhile. No answer is not a yes.
  const allowed = () => call<{ updates?: { extensions?: boolean } }>("about").then((a) => a?.updates?.extensions === true, () => false);
  if (!(await allowed())) return;
  const list = autoUpdatable(await listed());
  for (const [i, r] of list.entries()) {
    if (!(await allowed())) return;
    step({ done: i, total: list.length, name: `${r.title} ${r.version}` });
    await call("install", { id: r.id }).catch((e) => say(`✗ ${r.title} was not updated: ${explain(e)}`));
  }
}
