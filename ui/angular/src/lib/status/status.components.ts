import { ChangeDetectionStrategy, Component, booleanAttribute, computed, input, numberAttribute, output } from "@angular/core";

import { OrrIconComponent } from "../icon/icon.component";
import { MARK_PATH } from "./mark-path";

/** Session / agent / machine states. `queued` (ADE) draws as idle. */
export type DotState = "running" | "waiting" | "blocked" | "done" | "idle" | "online" | "offline" | "queued";

const DOT_CLASS: Record<DotState, string> = {
  running: "running", waiting: "waiting", blocked: "blocked", done: "done", idle: "idle", online: "online", offline: "offline", queued: "idle",
};

/** `<orr-dot state="running" pulse />`: the 8 px state dot (`.o-dot`); `size="sm"` is 6 px. */
@Component({
  selector: "orr-dot",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "img", "[class]": "cls()", "[attr.aria-label]": "label() || state()" },
  template: "",
})
export class OrrDotComponent {
  readonly state = input<DotState>("idle");
  readonly pulse = input(false, { transform: booleanAttribute });
  readonly size = input<"sm" | "md">("md");
  readonly label = input("");
  readonly cls = computed(
    () => `o-dot o-dot--${DOT_CLASS[this.state()] ?? "idle"}${this.pulse() ? " o-dot--pulse" : ""}${this.size() === "sm" ? " o-dot--sm" : ""}`,
  );
}

/** `<orr-pill state="waiting">Needs you</orr-pill>`: dot + word (`.o-pill`). Empty content shows the state. */
@Component({
  selector: "orr-pill",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[class]": "cls()" },
  template: `<ng-content>{{ state() }}</ng-content>`,
})
export class OrrPillComponent {
  readonly state = input<DotState>("idle");
  readonly nodot = input(false, { transform: booleanAttribute });
  readonly cls = computed(() => `o-pill o-pill--${DOT_CLASS[this.state()] ?? "idle"}${this.nodot() ? " o-pill--nodot" : ""}`);
}

export type BadgeTone = "neutral" | "add" | "del" | "attn" | "change" | "live" | "accent";

/** `<orr-badge tone="add">+128</orr-badge>`: quiet count / tag (`.o-badge`). */
@Component({
  selector: "orr-badge",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { "[class]": "cls()" },
  template: `<ng-content />`,
})
export class OrrBadgeComponent {
  readonly tone = input<BadgeTone>("neutral");
  readonly solid = input(false, { transform: booleanAttribute });
  readonly square = input(false, { transform: booleanAttribute });
  readonly mono = input(false, { transform: booleanAttribute });
  readonly cls = computed(
    () =>
      `o-badge o-badge--${this.tone()}${this.solid() ? " o-badge--solid" : ""}${this.square() ? " o-badge--square" : ""}${this.mono() ? " o-badge--mono" : ""}`,
  );
}

/** `<orr-chip removable (remove)="…">plan.md</orr-chip>`: a removable token (`.o-chip`). */
@Component({
  selector: "orr-chip",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent],
  host: { class: "o-chip", "[attr.aria-selected]": "selected() ? 'true' : null" },
  template: `
    @if (icon(); as i) { <orr-icon [name]="i" size="xs" /> }
    <ng-content />
    @if (removable()) {
      <button type="button" class="o-chip__x" [attr.aria-label]="removeLabel()" (click)="$event.stopPropagation(); remove.emit()">
        <orr-icon name="x" size="xs" />
      </button>
    }
  `,
})
export class OrrChipComponent {
  readonly icon = input<string | null>(null);
  readonly removable = input(false, { transform: booleanAttribute });
  readonly selected = input(false, { transform: booleanAttribute });
  readonly removeLabel = input("Remove");
  readonly remove = output<void>();
}

/** Initials of a name: first letters of the first two words. */
export function initials(name: string): string {
  return (
    name
      .split(/[\s._-]+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((p) => p[0])
      .join("") || "?"
  );
}

/** A stable identity tone (1–7, `--id-*`) for a name. */
export function nameTone(name: string): number {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return (h % 7) + 1;
}

/** `<orr-avatar name="Driss Najih" />`: initials on an identity tone (`.o-avatar`). */
@Component({
  selector: "orr-avatar",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "img", "[class]": "cls()", "[attr.aria-label]": "name()" },
  template: `{{ text() }}`,
})
export class OrrAvatarComponent {
  readonly name = input("?");
  /** 1–7; hashed from the name when absent. */
  readonly tone = input<number | null>(null);
  readonly size = input<"sm" | "md" | "lg">("md");
  readonly square = input(false, { transform: booleanAttribute });
  readonly text = computed(() => initials(this.name()));
  readonly cls = computed(() => {
    const t = this.tone();
    const tone = t !== null && t >= 1 && t <= 7 ? t : nameTone(this.name());
    const s = this.size();
    return `o-avatar o-avatar--${tone}${s !== "md" ? " o-avatar--" + s : ""}${this.square() ? " o-avatar--sq" : ""}`;
  });
}

let markSeq = 0;

/**
 * `<orr-mark size="32" plate wordmark />`: the static Orrery mark (`.o-mark`); `plate` is the app-icon
 * form on `--brand-plate`. The animated mark the harness sends stays `@orrery/chat`'s `orrery-mark`.
 */
@Component({
  selector: "orr-mark",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { style: "display:inline-flex;align-items:center;gap:8px;vertical-align:middle" },
  template: `
    <span class="o-mark" [class.o-mark--plate]="plate()" [style.width.px]="size()" [style.height.px]="size()">
      <svg [attr.width]="size()" [attr.height]="size()" viewBox="0 0 100 100" fill="none" role="img" [attr.aria-label]="label()">
        @if (plate()) { <rect width="100" height="100" rx="22" fill="var(--brand-plate)" /> }
        <defs>
          <linearGradient [attr.id]="uid + 'r'" x1="0" y1="0" x2="1" y2="1">
            <stop offset="0" stop-color="var(--brand-1)" /><stop offset="0.5" stop-color="var(--brand-2)" /><stop offset="1" stop-color="var(--brand-3)" />
          </linearGradient>
          <radialGradient [attr.id]="uid + 'c'" cx="50%" cy="50%">
            <stop offset="0" stop-color="var(--brand-core)" stop-opacity="0.95" /><stop offset="0.4" stop-color="var(--brand-2)" />
            <stop offset="1" stop-color="var(--brand-2)" stop-opacity="0.2" />
          </radialGradient>
        </defs>
        <path [attr.d]="d" fill="none" [attr.stroke]="'url(#' + uid + 'r)'" stroke-width="4.6" stroke-linejoin="round" />
        <circle cx="50" cy="50" r="12" [attr.fill]="'url(#' + uid + 'c)'" />
      </svg>
    </span>
    @if (wordmark()) { <span class="o-wordmark">Orrery</span> }
  `,
})
export class OrrMarkComponent {
  readonly size = input(24, { transform: numberAttribute });
  readonly plate = input(false, { transform: booleanAttribute });
  readonly wordmark = input(false, { transform: booleanAttribute });
  readonly label = input("Orrery");
  protected readonly d = MARK_PATH;
  protected readonly uid = `orr-mark-${(markSeq += 1)}`;
}

export type MeterTone = "ok" | "attn" | "danger";

/** The tone a meter takes on its own: attn from 75 %, danger from 90 %. */
export function meterTone(pct: number): MeterTone | null {
  return pct >= 90 ? "danger" : pct >= 75 ? "attn" : null;
}

/** `<orr-meter [value]="82" />`: a thin bar (`.o-meter`); the tone follows the fill unless set. */
@Component({
  selector: "orr-meter",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    role: "meter",
    "[class]": "cls()",
    "[style.--v]": "pct() + '%'",
    "aria-valuemin": "0",
    "[attr.aria-valuemax]": "max()",
    "[attr.aria-valuenow]": "value()",
    "[attr.aria-label]": "label() || null",
  },
  template: "",
})
export class OrrMeterComponent {
  readonly value = input(0, { transform: numberAttribute });
  readonly max = input(100, { transform: numberAttribute });
  readonly tone = input<MeterTone | null>(null);
  readonly size = input<"md" | "lg">("md");
  readonly label = input("");
  readonly pct = computed(() => Math.max(0, Math.min(100, (this.value() / (this.max() || 100)) * 100)).toFixed(2));
  readonly cls = computed(() => {
    const t = this.tone() ?? meterTone(Number(this.pct()));
    return `o-meter${t ? " o-meter--" + t : ""}${this.size() === "lg" ? " o-meter--lg" : ""}`;
  });
}

/** `<orr-ring [value]="0.4" />`: circular progress, 0..1 (from the ADE's `app-ring`). */
@Component({
  selector: "orr-ring",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "[attr.aria-valuenow]": "round()", style: "display:inline-flex" },
  template: `
    <svg [attr.width]="size()" [attr.height]="size()" style="transform:rotate(-90deg);display:block">
      <circle [attr.cx]="c()" [attr.cy]="c()" [attr.r]="r()" fill="none" stroke="var(--hair)" [attr.stroke-width]="stroke()" />
      <circle [attr.cx]="c()" [attr.cy]="c()" [attr.r]="r()" fill="none" [attr.stroke]="color() || 'var(--ui-ink)'" [attr.stroke-width]="stroke()"
        stroke-linecap="round" [attr.stroke-dasharray]="circ()" [attr.stroke-dashoffset]="offset()" style="transition:stroke-dashoffset var(--dur-slow) var(--ease)" />
    </svg>
  `,
})
export class OrrRingComponent {
  readonly value = input(0, { transform: numberAttribute });
  readonly size = input(30, { transform: numberAttribute });
  readonly stroke = input(3, { transform: numberAttribute });
  readonly color = input<string | null>(null);
  readonly r = computed(() => (this.size() - this.stroke()) / 2);
  readonly c = computed(() => this.size() / 2);
  readonly circ = computed(() => 2 * Math.PI * this.r());
  readonly offset = computed(() => this.circ() * (1 - Math.max(0, Math.min(1, this.value()))));
  readonly round = computed(() => Math.round(Math.max(0, Math.min(1, this.value())) * 100));
}

/** The VCS letters every changes list uses, with their names. */
export const VCS_STATE_NAMES: Readonly<Record<string, string>> = {
  A: "Added", M: "Modified", D: "Deleted", R: "Renamed", C: "Conflicted", U: "Unmerged", "?": "Untracked", "!": "Ignored",
};

/** `<orr-state state="A" />`: the file-state letter square (`.o-state`), coloured by `--vcs-*`. */
@Component({
  selector: "orr-state",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "o-state", "[attr.data-state]": "state()", "[attr.title]": "title()" },
  template: `{{ state() }}`,
})
export class OrrStateComponent {
  readonly state = input.required<string>();
  readonly title = computed(() => VCS_STATE_NAMES[this.state()] ?? this.state());
}

/** `<orr-addel [add]="3" [del]="1" />`: `+N −N`, only the non-zero counts (`.o-addel`). */
@Component({
  selector: "orr-addel",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "o-addel" },
  template: `@if (add() > 0) {<span class="o-addel__add">+{{ add() }}</span>}@if (del() > 0) {<span class="o-addel__del">−{{ del() }}</span>}`,
})
export class OrrAddDelComponent {
  readonly add = input(0, { transform: numberAttribute });
  readonly del = input(0, { transform: numberAttribute });
}
