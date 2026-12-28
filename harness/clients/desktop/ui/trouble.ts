// config-ade.toml that does not read (decision 0200), as a state of the window: while it lasts nothing is saved and no
// session is made, since the window shows the last good setup and the file holds another. `config-sync.ts` sets it.
import { signal, untracked } from "nsh";
import { call, explain } from "app/orrery.js";
import { say } from "app/state.js";
import { backLine, type Trouble } from "./notices.js";

export const trouble = signal<Trouble | null>(null);
/** The footer's line dismissed: hidden until the file changes again. */
export const troubleHidden = signal(false);
/** The tabs are not saved: until the host said how the file is, during a trouble, and until the file was read again after it. */
export const held = signal(true);

/** Why nothing can be saved now, with what to do; null: it can. A workspace's bad file is only skipped: yours takes a save. */
export const saveRefusal = (): string | null =>
  untracked(trouble)?.yours ? "config-ade.toml is not read, so nothing can be saved in it: fix the file, or press Use that setup in the footer when it is there, then try again." : null;

export const openFile = () => void call("openConfig").catch((e) => say(`✗ ${explain(e)}`));

let putting = false;
/** The person's press: the last good setup goes back into the file, the bad one is kept beside it. `then` reads it all again. */
export function useKept(then: () => void) {
  const t = untracked(trouble);
  if (!t || putting) return;
  putting = true;
  call<{ aside?: string; off?: string[] }>("configPutBack")
    .then(
      (a) => say(backLine(t, a?.aside ?? "", Date.now(), a?.off)),
      (e) => say(`✗ Your setup is not back: ${explain(e)}`),
    )
    .then(() => {
      putting = false;
      then();
    });
}
