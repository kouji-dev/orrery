import { ChangeDetectionStrategy, Component, input } from "@angular/core";

@Component({
  selector: "app-stat-block",
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div style="display:flex;flex-direction:column;gap:var(--sp-1);padding-right:var(--sp-8)">
      <div style="display:flex;align-items:baseline;gap:var(--sp-3)">
        <span class="tnum" [style.color]="color() || 'var(--ink)'" style="font-family:var(--font-mono);font-size:var(--fs-xl);font-weight:var(--fw-strong);line-height:var(--fs-xl);letter-spacing:-0.02em">{{ n() }}</span>
        @if (pulse()) {
          <span class="o-dot o-dot--running o-dot--pulse" [style.background]="color()"></span>
        }
      </div>
      <span style="color:var(--ink-3);white-space:nowrap;font-size:var(--fs-micro);letter-spacing:0.12em;text-transform:uppercase">{{ label() }}</span>
    </div>
  `,
})
export class StatBlockComponent {
  readonly n = input.required<number>();
  readonly label = input.required<string>();
  readonly color = input<string | null>(null);
  readonly pulse = input<boolean>(false);
}
