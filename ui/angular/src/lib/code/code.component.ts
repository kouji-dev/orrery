import { ChangeDetectionStrategy, Component, booleanAttribute, computed, input, numberAttribute } from "@angular/core";
import { type SyntaxToken, lang as synLang, tokenize } from "@getorrery/styles/syntax";

/** `"3,5-7"` (or numbers) → the set of line numbers. */
export function lineSet(spec: string | readonly number[]): Set<number> {
  if (Array.isArray(spec)) return new Set(spec);
  const out = new Set<number>();
  for (const p of String(spec).split(",")) {
    const m = /^(\d+)(?:-(\d+))?$/.exec(p.trim());
    if (m) for (let i = +m[1]!; i <= +(m[2] ?? m[1]!); i++) out.add(i);
  }
  return out;
}

/**
 * `<orr-code [text]="src" lang="ts" highlight="3,5-7" />`: a read-only file (`.o-code`) with line
 * numbers and syntax colours (`@getorrery/styles/syntax`); `flat` drops the well's frame.
 */
@Component({
  selector: "orr-code",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    class: "o-code",
    "[class.o-code--flat]": "flat()",
    role: "region",
    tabindex: "0",
    "[attr.aria-label]": "(lang() || 'code') + ' file'",
    "[attr.data-lang]": "language()",
  },
  template: `
    @for (l of rows(); track $index) {
      <div class="o-code__line" [attr.data-current]="marked().has(start() + $index) ? '1' : null">@if (!nonum()) {<span class="o-code__num">{{ start() + $index }}</span>}<span style="padding-left:12px">@if (l.length) {@for (t of l; track $index) {@if (t.kind) {<span class="tk-{{ t.kind }}">{{ t.text }}</span>} @else {<ng-container>{{ t.text }}</ng-container>}}} @else {<ng-container>{{ ' ' }}</ng-container>}</span></div>
    }
  `,
})
export class OrrCodeComponent {
  readonly text = input("");
  /** A language id, extension or file name. */
  readonly lang = input("");
  /** The first line's number. */
  readonly start = input(1, { transform: numberAttribute });
  /** Lines to mark: `"3,5-7"` or numbers. */
  readonly highlight = input<string | readonly number[]>("");
  readonly nonum = input(false, { transform: booleanAttribute });
  readonly flat = input(false, { transform: booleanAttribute });

  readonly language = computed(() => synLang(this.lang()));
  readonly marked = computed(() => lineSet(this.highlight()));
  readonly rows = computed<SyntaxToken[][]>(() => {
    const src = this.text().replace(/\r/g, "").replace(/^\n/, "").replace(/\n\s*$/, "");
    const l = this.language();
    return l ? tokenize(src, l) : src.split("\n").map((x) => (x ? [{ text: x, kind: null }] : []));
  });
}
