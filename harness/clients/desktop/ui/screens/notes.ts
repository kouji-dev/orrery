// Release notes as What's new draws them, with no drawing and no imports (node runs it as it is, `notes.test.ts`).
export type Block = { kind: "para" | "head" | "bullet"; text: string };

/** Markdown-ish notes -> paragraphs, headings and bullet lines; marks (`**`, backticks, links) become plain text. */
export function blocks(notes: string): Block[] {
  const plain = (s: string) =>
    s
      .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(/\*\*|__|`/g, "")
      .trim();
  const out: Block[] = [];
  let para: string[] = [];
  const flush = () => {
    if (para.length) out.push({ kind: "para", text: para.join(" ") });
    para = [];
  };
  for (const raw of notes.replace(/\r/g, "").split("\n")) {
    const line = raw.trim();
    const bullet = /^([-*+]|\d+[.)])\s+(.*)$/.exec(line);
    if (!line) flush();
    else if (line.startsWith("#")) (flush(), out.push({ kind: "head", text: plain(line.replace(/^#+/, "")) }));
    else if (bullet) (flush(), out.push({ kind: "bullet", text: plain(bullet[2]) }));
    else para.push(plain(line));
  }
  flush();
  return out.filter((b) => b.text);
}

/** -1, 0 or 1 as version `a` is older, the same or newer than `b` (`v0.30.3`, `0.31.0-beta.1`); a pre-release comes
 * before its release. */
export function cmpVersion(a: string, b: string): number {
  const split = (v: string) => {
    const [core, pre] = v.trim().replace(/^v/i, "").split("-", 2);
    return { nums: core.split(".").map((n) => parseInt(n, 10) || 0), pre: pre ?? "" };
  };
  const x = split(a);
  const y = split(b);
  for (let i = 0; i < Math.max(x.nums.length, y.nums.length); i++) {
    const d = (x.nums[i] ?? 0) - (y.nums[i] ?? 0);
    if (d) return Math.sign(d);
  }
  if (x.pre === y.pre) return 0;
  if (!x.pre || !y.pre) return x.pre ? -1 : 1;
  return x.pre.localeCompare(y.pre, "en", { numeric: true }) < 0 ? -1 : 1;
}

export function selfCheck() {
  const eq = (a: unknown, b: unknown) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${JSON.stringify(a)} != ${JSON.stringify(b)}`);
  };
  eq(blocks(""), []);
  eq(blocks("## 0.30.0\r\nFaster **start**.\nAnd `less` memory.\n\n- one\n* [two](http://x)\n1. three\n"), [
    { kind: "head", text: "0.30.0" },
    { kind: "para", text: "Faster start. And less memory." },
    { kind: "bullet", text: "one" },
    { kind: "bullet", text: "two" },
    { kind: "bullet", text: "three" },
  ]);
  eq(blocks("#\n-  \n"), [{ kind: "para", text: "-" }]);
  eq([cmpVersion("v0.30.3", "0.30.3"), cmpVersion("v0.30.10", "0.30.9"), cmpVersion("0.30.2", "v0.30.3"), cmpVersion("1.0.0", "0.99.9")], [0, 1, -1, 1]);
  eq([cmpVersion("0.31.0-beta.1", "0.31.0"), cmpVersion("0.31.0", "0.31.0-beta.2"), cmpVersion("0.31.0-beta.10", "0.31.0-beta.2")], [-1, 1, 1]);
}
