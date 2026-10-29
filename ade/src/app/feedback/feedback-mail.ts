// Feedback goes out as a `mailto:` link: the user's own mail app sends it, so
// there is no server and no key. The cost is plain text only — the rich editor's
// formatting is flattened (links kept as "text (url)"), images are dropped — and
// a URL length ceiling, since Windows hands mailto: to the mail app through a
// ~2 KB command line.

import { FEEDBACK_EMAIL } from "../shared/links";

export type FeedbackKind = "feature" | "bug" | "other";

export const FEEDBACK_KINDS: ReadonlyArray<{ value: FeedbackKind; label: string }> = [
  { value: "feature", label: "Feature request" },
  { value: "bug", label: "Bug report" },
  { value: "other", label: "Other" },
];

/** Longest mailto: URL we hand to the OS. */
export const MAILTO_MAX = 1900;

const BLOCKS = new Set(["P", "DIV", "H1", "H2", "H3", "H4", "H5", "H6", "PRE", "BLOCKQUOTE"]);

function walk(node: Node): string {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? "";
  if (!(node instanceof Element)) return "";
  const tag = node.tagName;
  if (tag === "IMG" || tag === "SCRIPT" || tag === "STYLE") return "";
  if (tag === "BR") return "\n";
  const inner = Array.from(node.childNodes, walk).join("");
  if (tag === "A") {
    const href = node.getAttribute("href") ?? "";
    return href && href !== inner.trim() ? `${inner} (${href})` : inner;
  }
  if (tag === "LI") {
    const parent = node.parentElement;
    const nested = inner.replace(/\n+$/, "").replace(/\n/g, "\n  ");
    if (parent?.tagName === "OL") {
      const n = Array.from(parent.children).indexOf(node) + 1;
      return `${n}. ${nested}\n`;
    }
    return `- ${nested}\n`;
  }
  if (tag === "UL" || tag === "OL") return `${inner}\n`;
  if (tag === "BLOCKQUOTE") return `${inner.trim().replace(/^/gm, "> ")}\n\n`;
  if (BLOCKS.has(tag)) return `${inner}\n\n`;
  return inner;
}

/** Flatten editor HTML to readable plain text for a mail body. */
export function htmlToPlainText(html: string): string {
  const doc = new DOMParser().parseFromString(html || "", "text/html");
  return walk(doc.body)
    .replace(/[ \t]+\n/g, "\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

export function kindLabel(kind: FeedbackKind): string {
  return FEEDBACK_KINDS.find((k) => k.value === kind)?.label ?? "Feedback";
}

/** `mailto:` URL for a submission. `version` may be empty (browser dev build). */
export function buildFeedbackMailto(kind: FeedbackKind, html: string, version: string): string {
  const subject = `[Orrery] ${kindLabel(kind)}`;
  const footer = `\n\n--\nOrrery${version ? ` ${version}` : ""} · ${navigator.platform || "unknown OS"}`;
  const body = htmlToPlainText(html) + footer;
  return `mailto:${FEEDBACK_EMAIL}?subject=${encodeURIComponent(subject)}&body=${encodeURIComponent(body)}`;
}
