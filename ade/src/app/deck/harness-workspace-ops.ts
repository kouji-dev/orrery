import type { Signal } from "@angular/core";

/** A changed file of a harness session (`orrery.session.changes`), as the dialogs list it. */
export interface HarnessChange {
  path: string;
  /** `A`, `M` or `D`. */
  state: "A" | "M" | "D";
  add: number;
  del: number;
}

/**
 * What the Open file / Commit / Push dialogs need from a harness session
 * (decision 0051): its live changes and the node's three requests. Plain
 * types, no `@orrery/client`: the dialogs are loaded eagerly, the transport is not.
 * Every method rejects with an `Error` whose message says what to do.
 */
export interface HarnessWorkspaceOps {
  /** The session's name (the commit dialog's hint, the open-file comment label). */
  name: string;
  /** Where the session works, when the card knows it. */
  branch: string | null;
  /** The session's folder or repository, the open-file dialog's sub-title. */
  workspace: string;
  /** The live changes, kept up to date while the dialog is open. */
  changes: Signal<readonly HarnessChange[]>;
  /** `workspace.read`: the file's text. */
  read(path: string): Promise<string>;
  /** `workspace.commit`: the new commit's sha. `paths` absent: every change. */
  commit(message: string, paths?: string[]): Promise<string>;
  /** `workspace.push`: `ok: false` is the remote's refusal, in git's words. */
  push(): Promise<{ ok: boolean; output: string }>;
}
