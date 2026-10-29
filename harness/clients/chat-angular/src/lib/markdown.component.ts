/**
 * `orrery-markdown`: a message body, through kouji-ui's `renderMarkdown`
 * (raw HTML escaped at parse; Angular sanitises the prose again on bind).
 * A half-open fence while streaming stays one code block.
 *
 * While an answer streams, only its last chunk is parsed again: the body is
 * cut where markdown cannot reach back across (`chunks`), and a chunk already
 * parsed keeps its blocks — the same objects, so the DOM under them is not
 * touched either.
 */

import { ChangeDetectionStrategy, Component, booleanAttribute, computed, input } from "@angular/core";
import { renderMarkdown } from "@kouji-ui/components";

export type MarkdownBlock = ReturnType<typeof renderMarkdown>[number];

const FENCE = /^ {0,3}(`{3,}|~{3,})/;
/** A line that ends what came before it when it follows a blank line: column 0, not a list item, not a fence. */
const FRESH = /^(?![-*+](?:[ \t]|$)|\d{1,9}[.)](?:[ \t]|$)|`{3}|~{3})\S/;
/** A link reference definition reaches the whole body: such a body is parsed whole. */
const REFDEF = /^ {0,3}\[[^\]]+\]:/m;

/**
 * The body cut into chunks that parse the same alone as together: a cut sits
 * on a blank line outside a fence, before a line at column 0 that is neither
 * a list item nor indented (so no list, quote, paragraph or code block spans
 * it). Joined back, the chunks are the body.
 */
export function chunks(src: string): string[] {
  if (REFDEF.test(src)) return [src];
  const lines = src.split("\n");
  const out: string[] = [];
  let start = 0;
  let fence: string | null = null;
  let blank = false;
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i]!;
    const f = FENCE.exec(line);
    if (fence === null && blank && i > start && FRESH.test(line)) {
      out.push(lines.slice(start, i).join("\n") + "\n");
      start = i;
    }
    if (f) {
      if (fence === null) fence = f[1]!;
      else if (f[1]!.startsWith(fence[0]!) && f[1]!.length >= fence.length && line.trim() === f[1]) fence = null;
    }
    blank = fence === null && line.trim() === "";
  }
  out.push(lines.slice(start).join("\n"));
  return out;
}

/** Parses a body chunk by chunk, keeping the blocks of the chunks it saw last time. */
export class MarkdownBlocks {
  private seen = new Map<string, MarkdownBlock[]>();

  render(src: string): MarkdownBlock[] {
    const next = new Map<string, MarkdownBlock[]>();
    const out: MarkdownBlock[] = [];
    for (const c of chunks(src)) {
      // A chunk's trailing blank lines parse to an empty prose block: drop it,
      // as the whole body would have folded them into the next block.
      const blocks = next.get(c) ?? this.seen.get(c) ?? renderMarkdown(c).filter((b) => b.kind !== "prose" || b.html.trim() !== "");
      next.set(c, blocks);
      out.push(...blocks);
    }
    this.seen = next;
    return out;
  }
}

@Component({
  selector: "orrery-markdown",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @for (b of blocks(); track $index) {
      @if (b.kind === "code") {
        <pre class="code" [attr.data-lang]="b.lang || null"><code>{{ b.code }}</code></pre>
      } @else {
        <div class="prose" [innerHTML]="b.html"></div>
      }
    }
    @if (streaming()) {
      <span class="caret" aria-hidden="true">▋</span>
    }
  `,
  styles: [
    `
      :host { display: block; line-height: 21.7px; overflow-wrap: anywhere; }
      .prose :is(p, ul, ol) { margin: 0 0 6px; }
      .prose :is(p, ul, ol):last-child { margin-bottom: 0; }
      .prose + .prose { margin-top: 6px; }
      .prose code { padding: 1px 5px; background: var(--panel-2); border-radius: 4px; color: var(--ink-2); font: 12.5px var(--font-mono); }
      .prose a { color: var(--accent-ink); }
      .code { margin: 6px 0; padding: 9px 11px; border-radius: var(--r-sm); background: var(--well); border: 1px solid var(--hair); font: 12.5px/18px var(--font-mono); overflow-x: auto; white-space: pre; }
      .caret { color: var(--accent-ink); animation: oc-blink 1s steps(1) infinite; }
      @keyframes oc-blink { 50% { opacity: 0 } }
    `,
  ],
})
export class OrreryMarkdownComponent {
  readonly source = input.required<string>();
  readonly streaming = input(false, { transform: booleanAttribute });
  private readonly parsed = new MarkdownBlocks();
  protected readonly blocks = computed(() => this.parsed.render(this.source()));
}
