// How config-ade.toml reads (decision 0200) and a hand edit to it reaching the open window (UX A30): the host is asked
// at start, watches the files and says `config.changed`; each setting the shell holds is read again. No view is
// reloaded or placed again.
import { untracked } from "nsh";
import { lookName, setLook } from "@getorrery/app/ui";
import { call, explain, on } from "app/orrery.js";
import { say } from "app/state.js";
import { loadKeys } from "./keybind.js";
import { troubleOf, unknownLine, type ConfigState } from "./notices.js";
import { loadFileLayout } from "./panes.js";
import { syncRail } from "./rail.js";
import { takeWrites } from "./session-menu.js";
import { loadMode } from "./shell.js";
import { syncFolded } from "./sidebar.js";
import { loadAbout } from "./screens/settings.js";
import { readAgain } from "./tabs.js";
import { held, trouble, troubleHidden } from "./trouble.js";
import { takeOpen } from "./viewing.js";

/** The file was in trouble since the sessions and tabs were last read: they are read again before a tab is saved. */
let stale = false;
/** Rises at each answer: an older one's reading, still on its way, releases nothing. */
let turn = 0;
let unknownSaid: string | null = null;

/** Takes the host's word. True: the file is the person's and does not read, so what the window shows stays. */
function take(s: ConfigState | null): boolean {
  const mine = ++turn;
  const t = troubleOf(s);
  // The app's own writes come here too: the same keys are said once.
  const line = unknownLine(s?.unknown ?? []);
  if (line && line !== unknownSaid) say(line);
  unknownSaid = line;
  trouble.set(t);
  troubleHidden.set(false);
  if (t) {
    // A workspace's bad file too: the sessions it had are not listed, and their tabs would leave the person's file.
    stale = true;
    held.set(true);
    return t.yours;
  }
  if (!stale) held.set(false);
  else
    void readAgain().then(
      () => {
        if (mine !== turn) return;
        stale = false;
        held.set(false);
      },
      (e) => mine === turn && say(`✗ Your folders, sessions and tabs could not be read again: ${explain(e)}. The open tabs are not saved: reopen the window.`),
    );
  return false;
}

/** The settings the shell holds, read again. */
function sync() {
  void loadKeys();
  void loadFileLayout();
  void loadMode(true);
  void syncFolded();
  void syncRail();
  void loadAbout();
  // `system` follows the computer and is resolved by the host at start: only a named theme is taken here.
  void call<{ look?: { theme?: string }; layout?: { open?: unknown }; writes?: unknown }>("about").then((a) => {
    takeOpen(a?.layout?.open);
    takeWrites(a?.writes);
    const t = a?.look?.theme;
    if ((t === "dark" || t === "light") && t !== lookName()) setLook(t);
  }, () => undefined);
}

/** Asks how the file reads, and takes it as a change (after Use that setup, before the watch says it). */
export function checkConfig() {
  call<ConfigState>("configState").then((s) => take(s) || sync(), () => undefined);
}

// shortcut: the app's own writes come back here too and are read again (idempotent); a setting toggled twice within
// the host's quiet period can flip once before it settles. Mark own writes in the host if that is ever seen.
export function watchConfig() {
  on("config.changed", (s: ConfigState | null) => void (take(s) || sync()));
  // A change said before the answer is newer than it. A host that cannot say: as before, the tabs are saved.
  call<ConfigState>("configState").then(
    (s) => void (turn === 0 && take(s)),
    () => untracked(trouble) || held.set(false),
  );
}
