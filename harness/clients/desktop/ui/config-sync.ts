// A hand edit to config-ade.toml reaches the open window (UX A30): the host watches the files and says
// `config.changed`; each setting the shell holds is read again. No view is reloaded or placed again.
import { lookName, setLook } from "@getorrery/app/ui";
import { call, on } from "app/orrery.js";
import { say } from "app/state.js";
import { loadKeys } from "./keybind.js";
import { loadFileLayout } from "./panes.js";
import { syncRail } from "./rail.js";
import { loadMode } from "./shell.js";
import { syncFolded } from "./sidebar.js";
import { loadAbout } from "./screens/settings.js";

/** What to say for a `config.changed`: the problem with its fix, or nothing (a file that reads is applied silently). */
export const problemLine = (p: { problem?: string } | null): string | null =>
  p?.problem ? `✗ config-ade.toml is not applied: ${p.problem}. The setup before stays; fix the line and save again.` : null;

// shortcut: the app's own writes come back here too and are read again (idempotent); a setting toggled twice within
// the host's quiet period can flip once before it settles. Mark own writes in the host if that is ever seen.
export function watchConfig() {
  on("config.changed", (p: { problem?: string } | null) => {
    const bad = problemLine(p);
    if (bad) return say(bad);
    void loadKeys();
    void loadFileLayout();
    void loadMode(true);
    void syncFolded();
    void syncRail();
    void loadAbout();
    // `system` follows the computer and is resolved by the host at start: only a named theme is taken here.
    void call<{ look?: { theme?: string } }>("about").then((a) => {
      const t = a?.look?.theme;
      if ((t === "dark" || t === "light") && t !== lookName()) setLook(t);
    }, () => undefined);
  });
}
