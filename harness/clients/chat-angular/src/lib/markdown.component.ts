/**
 * `orrery-markdown`: a message body, through kouji-ui's `renderMarkdown`
 * (raw HTML escaped at parse; Angular sanitises the prose again on bind).
 * A half-open fence while streaming stays one code block.
 */

import { ChangeDetectionStrategy, Component, booleanAttribute, computed, input } from "@angular/core";
import { renderMarkdown } from "@kouji-ui/components";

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
      .prose code { padding: 1px 5px; background: var(--oc-panel-2); border-radius: 4px; color: var(--oc-ink-2); font: 12.5px var(--oc-font-mono); }
      .prose a { color: var(--oc-accent-ink); }
      .code { margin: 6px 0; padding: 9px 11px; border-radius: var(--oc-r-sm); background: var(--oc-code-bg); border: 1px solid var(--oc-hair); font: 12.5px/18px var(--oc-font-mono); overflow-x: auto; white-space: pre; }
      .caret { color: var(--oc-accent-ink); animation: oc-blink 1s steps(1) infinite; }
      @keyframes oc-blink { 50% { opacity: 0 } }
    `,
  ],
})
export class OrreryMarkdownComponent {
  readonly source = input.required<string>();
  readonly streaming = input(false, { transform: booleanAttribute });
  protected readonly blocks = computed(() => renderMarkdown(this.source()));
}
