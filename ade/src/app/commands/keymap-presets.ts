/**
 * The two keymap presets of design ADE-10 ("One registry, two presets").
 *
 * The registry's own `kbd` / `kbdAlt` ARE the VS Code preset — the table the
 * spec draws. IntelliJ replaces a few of them; a user's own binding (Settings
 * → Keymap) replaces either. Every clash a binding has with a focused
 * terminal, or with another binding, is listed in `ade/docs/keys.md`.
 */
export type KeymapPreset = "vscode" | "intellij";

export interface Binding {
  kbd?: string;
  kbdAlt?: string;
}

export const PRESET_LABEL: Record<KeymapPreset, string> = {
  vscode: "VS Code",
  intellij: "IntelliJ",
};

/** What IntelliJ changes from the default (VS Code) table. */
export const INTELLIJ: Readonly<Record<string, Binding>> = {
  "palette.open": { kbd: "Ctrl+Shift+a" },
  // IntelliJ: Search Everywhere is double Shift only (its Ctrl+K is Commit).
  "search.everywhere": { kbd: "Shift Shift" },
  "goto.line": { kbd: "Ctrl+g" },
  "goto.symbol": { kbd: "Ctrl+Alt+Shift+n" },
  "git.commit": { kbd: "Ctrl+k" },
  "git.graph": { kbd: "Alt+9", kbdAlt: "Ctrl+Shift+g" },
  "tab.close": { kbd: "Ctrl+F4" },
  "ws.sidebar": { kbd: "Alt+1" },
};

/**
 * The binding a command ends up with: the user's override, else the preset's,
 * else its own. A user override drops the alt binding too (a stale alt could
 * shadow another command's new key).
 */
export function resolveBinding(id: string, own: Binding, preset: KeymapPreset, user: Readonly<Record<string, string>>): Binding {
  const mine = user[id];
  if (mine) return { kbd: mine };
  if (preset === "intellij" && INTELLIJ[id]) {
    const p = INTELLIJ[id]!;
    return { kbd: p.kbd ?? own.kbd, kbdAlt: p.kbdAlt };
  }
  return { kbd: own.kbd, kbdAlt: own.kbdAlt };
}

/** Bindings two commands share, as `binding → [ids]` (Settings flags them; a spec checks there are none by default). */
export function clashes(cmds: readonly { id: string; kbd?: string; kbdAlt?: string; scope?: string }[]): Map<string, string[]> {
  const seen = new Map<string, string[]>();
  for (const c of cmds) {
    for (const k of [c.kbd, c.kbdAlt]) {
      if (!k) continue;
      const key = `${c.scope ?? "*"}|${k.toLowerCase()}`;
      seen.set(key, [...(seen.get(key) ?? []), c.id]);
    }
  }
  return new Map([...seen].filter(([, ids]) => ids.length > 1));
}
