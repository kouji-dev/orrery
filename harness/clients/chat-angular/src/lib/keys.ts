/**
 * Key hints as the design draws them: the key in a cap (`orr-kbd`, `.o-kbd`),
 * then what it does. The harness says its hints as words —
 * `↑↓ move · enter choose · esc cancel` — and every client draws them; this
 * splits one into its parts so the key is a cap and never repeated in words.
 */

/** One part of a hint: the key(s) to press, if it leads with one, and what it does. */
export interface HintPart {
  keys: string | null;
  text: string;
}

const NAMED: Record<string, string> = {
  esc: "Esc",
  escape: "Esc",
  enter: "Enter",
  return: "Enter",
  tab: "Tab",
  space: "Space",
  ctrl: "Ctrl",
  shift: "Shift",
  alt: "Alt",
  pgup: "PgUp",
  pgdn: "PgDn",
  home: "Home",
  end: "End",
};

/** A token that names a key: a named key, an arrow or symbol, or a chord of them (`ctrl+k`, `⇧↵`). */
function keyOf(token: string): string | null {
  const parts = token.split("+");
  const caps: string[] = [];
  for (const p of parts) {
    const low = p.toLowerCase();
    if (NAMED[low]) caps.push(NAMED[low]);
    else if (/^[↑↓←→↵⇧⏎⌫/]+$/.test(p)) caps.push(p);
    else if (parts.length > 1 && /^[a-z0-9]$/i.test(p)) caps.push(p.toUpperCase());
    else return null;
  }
  return caps.join("+");
}

/** `↑↓ move · enter choose · esc cancel` → `[{keys:"↑↓",text:"move"}, …]`; a part without a key is text alone. */
export function hintParts(hint: string | null | undefined): HintPart[] {
  if (!hint) return [];
  return hint
    .split(/\s+·\s+/)
    .map((part) => part.trim())
    .filter(Boolean)
    .map((part) => {
      const [first, ...rest] = part.split(/\s+/);
      const keys = keyOf(first!);
      return keys && rest.length > 0 ? { keys, text: rest.join(" ") } : { keys: null, text: part };
    });
}

/** The keys only the host binds (harness decision 0083 §4): never overridden by an extension's. */
const RESERVED = new Set(["esc", "ctrl+c", "ctrl+d", "enter", "tab"]);

/** A key as written (`Ctrl-G`, `^g`, `alt+R`, `F5`), spelled one way: `ctrl+g`. */
export function normalKey(key: string): string {
  let k = key.trim().toLowerCase().replace(/[- ]/g, "+");
  if (k.startsWith("^")) k = `ctrl+${k.slice(1)}`;
  k = k.replace("control+", "ctrl+").replace("option+", "alt+");
  return k === "escape" ? "esc" : k === "return" ? "enter" : k;
}

/** A keyboard event, spelled as `normalKey` spells a binding: modifiers in ctrl, alt, shift, meta order. */
export function eventKey(e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string {
  const name = e.key === "Escape" ? "esc" : e.key.toLowerCase();
  const mods = [e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && e.key.length > 1 && "shift", e.metaKey && "meta"].filter(Boolean);
  return [...mods, name].join("+");
}

/** The input's bound keys as hints (decision 0083 §4): `ctrl+g` → `git.commit` reads `Ctrl+G git: commit`; reserved ones never show. */
export function boundHints(keys: unknown): HintPart[] {
  if (!Array.isArray(keys)) return [];
  return (keys as { key?: unknown; command?: unknown }[])
    .filter((b) => typeof b?.key === "string" && typeof b.command === "string" && b.command !== "" && !RESERVED.has(normalKey(b.key)))
    .flatMap((b) => hintParts(`${normalKey(b.key as string)} ${(b.command as string).replace(".", ": ")}`));
}

/**
 * The command the input's `keys` bind to this key press (decision 0083 §4), or null.
 * Esc, Ctrl+C, Ctrl+D, Enter and Tab stay the host's whatever a binding says.
 */
export function boundCommand(keys: unknown, e: Pick<KeyboardEvent, "key" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | null {
  if (!Array.isArray(keys)) return null;
  const pressed = eventKey(e);
  if (RESERVED.has(pressed)) return null;
  for (const b of keys as { key?: unknown; command?: unknown }[]) {
    if (typeof b?.key !== "string" || typeof b.command !== "string" || b.command === "") continue;
    const k = normalKey(b.key);
    if (!RESERVED.has(k) && k === pressed) return b.command;
  }
  return null;
}
