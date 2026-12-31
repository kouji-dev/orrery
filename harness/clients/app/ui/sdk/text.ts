// Text the kit shows the same way everywhere, with no drawing and no imports (node runs it as it is, `text.test.ts`).

/**
 * A path or a long name cut in the middle to `max` characters, so its distinctive end shows
 * (`C:/Users/me/…/shop/src/main.ts`): the head keeps its first part, the tail the rest. Show the whole one in a
 * tooltip when it was cut (`cut(s, n) !== s`).
 * shortcut: counts characters, not points; a label narrower than `max` characters is still cut at its end by its
 * `numberOfLines`. Upgrade when nsh measures text.
 */
export function cutMiddle(text: string, max: number): string {
  if (max < 3 || text.length <= max) return text;
  const keep = max - 1; // one for the ellipsis
  const head = Math.ceil(keep / 3);
  return `${text.slice(0, head)}…${text.slice(text.length - (keep - head))}`;
}

/** `14:32` today, else `2026-12-27 14:32`, in the person's own time; both in milliseconds since 1970. */
export function clockText(at: number, now: number): string {
  const two = (n: number) => String(n).padStart(2, "0");
  const day = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  const d = new Date(at);
  const time = `${two(d.getHours())}:${two(d.getMinutes())}`;
  return day(d) === day(new Date(now)) ? time : `${day(d)} ${time}`;
}

const NAMED: Record<string, string> = {
  ctrl: "Ctrl", control: "Ctrl", alt: "Alt", option: "Alt", shift: "Shift", meta: "Meta", cmd: "Cmd", super: "Super", win: "Win",
  enter: "Enter", return: "Enter", esc: "Esc", escape: "Esc", space: "Space", tab: "Tab", backspace: "Backspace", delete: "Del", del: "Del",
  insert: "Ins", home: "Home", end: "End", pageup: "PageUp", pagedown: "PageDown", up: "↑", down: "↓", left: "←", right: "→",
};

/** macOS's own key signs (UX C25): Control ⌃, Option ⌥, Shift ⇧, Command ⌘, and the keys that have one. */
const MAC: Record<string, string> = {
  Ctrl: "⌃", Alt: "⌥", Shift: "⇧", Meta: "⌘", Cmd: "⌘", Super: "⌘", Win: "⌘",
  Enter: "↩", Esc: "⎋", Backspace: "⌫", Del: "⌦", Tab: "⇥",
};

/**
 * A key or a chord as every key hint shows it (UX C23): `ctrl+shift+p` → `Ctrl+Shift+P`, `ctrl+alt+pagedown` →
 * `Ctrl+Alt+PageDown`, `f2` → `F2`; a sequence by its keys (`ctrl+space t` → `Ctrl+Space T`). What is not a
 * chord (`↑↓`, an extension's name, empty) comes back as it was. `mac`: macOS's signs, no `+` (`ctrl+shift+p` →
 * `⌃⇧P`, `meta+k` → `⌘K`). `ctrl` stays Control there: the app binds what the key is, not ⌘ in its place.
 */
export function keyText(chord: string, mac = false): string {
  if (!chord) return chord;
  if (/\s/.test(chord.trim())) return chord.split(/(\s+)/).map((x) => (/^\s*$/.test(x) ? x : keyText(x, mac))).join("");
  const parts = chord.trim().split("+");
  // A bare `+` key: `ctrl++` splits to ["ctrl", "", ""].
  const keys = parts.length > 1 && parts[parts.length - 1] === "" ? [...parts.slice(0, -2), "+"] : parts;
  if (keys.some((k) => !k)) return chord;
  const named = keys.map((k) => NAMED[k.toLowerCase()] ?? (k.length === 1 ? k.toUpperCase() : /^f\d{1,2}$/i.test(k) ? k.toUpperCase() : k));
  return mac ? named.map((k) => MAC[k] ?? k).join("") : named.join("+");
}
