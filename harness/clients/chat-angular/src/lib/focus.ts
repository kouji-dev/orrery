/**
 * Which chat the person is in. A host app embeds several chats (one per tab,
 * some hidden); a key handler on `document` acts only for the chat whose
 * subtree holds the focus and that is on screen — never a hidden one.
 */

/** Whether `el` is attached and drawn: not inside `hidden`, `inert` or `aria-hidden`. */
export function shown(el: HTMLElement): boolean {
  if (!el.isConnected || el.closest("[hidden], [inert], [aria-hidden='true']")) return false;
  return typeof el.checkVisibility !== "function" || el.checkVisibility();
}

/** Whether the focus is inside `root` (not on the page body) and `root` is shown. */
export function holdsFocus(root: HTMLElement): boolean {
  const active = typeof document === "undefined" ? null : document.activeElement;
  if (!active || active === document.body || !root.contains(active)) return false;
  return shown(root);
}
