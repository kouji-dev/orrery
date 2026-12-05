// A Markdown file's preview, apart from drawing (nsh's TextView draws it): which files have one, the three forms,
// and the text it is given, with every image left out for its alt text (nothing is fetched).

export type MdMode = "source" | "preview" | "both";

export const MD_LABEL: Record<MdMode, string> = { source: "Source", preview: "Preview", both: "Both" };

export function isMarkdown(path: string): boolean {
  return /\.(md|markdown|mdown|mkdn?|mdx)$/i.test(path);
}

/** The form after `m`, as alt+p goes: source, preview, both, source. */
export function nextMd(m: MdMode): MdMode {
  return m === "source" ? "preview" : m === "preview" ? "both" : "source";
}

const alt = (text: string) => `_[image${text.trim() ? `: ${text.trim()}` : ""}]_`;

/**
 * `md` with each image (`![alt](src)`, `![alt][ref]`, `<img alt="…">`) as `_[image: alt]_`; code blocks as they are.
 * shortcut: an image written inside inline code (`` `![a](b)` ``) is replaced too; rare in prose, fix with a real parse.
 */
export function forPreview(md: string): string {
  let fence: string | null = null;
  return md
    .split("\n")
    .map((line) => {
      const f = line.match(/^\s{0,3}(`{3,}|~{3,})/);
      if (f) {
        if (fence === null) fence = f[1][0];
        else if (f[1][0] === fence) fence = null;
        return line;
      }
      if (fence !== null) return line;
      return line
        .replace(/!\[([^\]]*)\]\((?:[^()\s]|\([^)]*\))*(?:\s+"[^"]*")?\)/g, (_, a: string) => alt(a))
        .replace(/!\[([^\]]*)\]\[[^\]]*\]/g, (_, a: string) => alt(a))
        .replace(/<img\b[^>]*>/gi, (tag) => alt(tag.match(/\balt\s*=\s*["']([^"']*)["']/i)?.[1] ?? ""));
    })
    .join("\n");
}

/** A link a press can open outside the app: one with a scheme (`https:`, `mailto:`); not `#anchor` or `docs/a.md`. */
export function isOutsideLink(url: string): boolean {
  return /^[a-z][a-z0-9+.-]*:/i.test(url) && !/^[a-z]:[\\/]/i.test(url);
}
