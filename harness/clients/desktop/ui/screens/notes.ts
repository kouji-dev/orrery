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
}
