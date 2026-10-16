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
