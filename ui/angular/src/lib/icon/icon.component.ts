import { ChangeDetectionStrategy, Component, ElementRef, computed, effect, inject, input } from "@angular/core";
import type { EnvironmentProviders } from "@angular/core";
import { provideIcons } from "@kouji-ui/core";

import { ICONS } from "./icons";

/**
 * The names the desktop app (`app-icon`) and Cloud (`kjIcon`) used before the merge, mapped onto the one
 * set. A call site keeps its old name; new code uses the canonical one. ADE `columns` meant three
 * columns: use `columns-3` (canonical `columns` is two, the design's).
 */
export const ICON_ALIASES: Readonly<Record<string, string>> = {
  agent: "bot", branch: "git-branch", diff: "file-diff", chat: "message", git: "git-graph", commit: "git-commit",
  chevron: "chevron-right", chevronD: "chevron-down", chevsUp: "chevrons-up", chevsDown: "chevrons-down",
  bolt: "zap", merge: "git-merge", grid: "layout-grid", timeline: "chart-gantt", graph: "network", dots: "more",
  spark: "sparkle", cube: "box", rename: "edit", dup: "copy", ext: "external", push: "arrow-up-from-line",
  pr: "git-pull-request", stage: "arrow-down-to-line", discard: "rotate-ccw", dotsV: "more-vertical",
  folderOpen: "folder-open", enter: "corner-down-left", question: "help", splitCol: "columns", splitRow: "rows-2",
  panelLeft: "panel-left", swap: "arrow-left-right", warn: "alert", volume: "volume-2", method: "square-function",
  field: "variable", enum: "list-ordered",
  // Cloud
  gear: "settings", "alert-triangle": "alert",
};

/** The canonical name for `name` (an alias resolves), or null when the set has no such glyph. */
export function iconName(name: string): string | null {
  if (ICONS[name] !== undefined) return name;
  const alias = ICON_ALIASES[name];
  return alias !== undefined && ICONS[alias] !== undefined ? alias : null;
}

/** Every name `<orr-icon>` accepts, aliases included. */
export function iconNames(): string[] {
  return [...Object.keys(ICONS), ...Object.keys(ICON_ALIASES)].sort();
}

export type IconSize = "xs" | "sm" | "md" | "lg" | "xl";
const ICON_PX: Record<IconSize, number> = { xs: 12, sm: 14, md: 16, lg: 20, xl: 24 };

/** The whole SVG for `name` (stroke 1.75, currentColor). Unknown names draw `square`. */
export function iconSvg(name: string, px = 16): string {
  const body = ICONS[iconName(name) ?? "square"];
  return (
    `<svg width="${px}" height="${px}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" ` +
    `stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`
  );
}

const warned = new Set<string>();

/**
 * `<orr-icon name="terminal" size="sm" />`: one glyph of the merged set (`.o-icon`), drawn in
 * `currentColor`. `size` is xs 12 · sm 14 · md 16 · lg 20 · xl 24 or a pixel number. An unknown
 * name draws a square and warns once, listing the known names.
 */
@Component({
  selector: "orr-icon",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    class: "o-icon",
    "[class.o-icon--sm]": "size() === 'sm'",
    "[class.o-icon--lg]": "size() === 'lg'",
    "[style.width.px]": "px()",
    "[style.height.px]": "px()",
    "[style.color]": "color() || null",
    "[attr.role]": "label() ? 'img' : null",
    "[attr.aria-label]": "label() || null",
    "[attr.aria-hidden]": "label() ? null : 'true'",
    "[attr.data-icon]": "resolved()",
  },
  template: "",
})
export class OrrIconComponent {
  readonly name = input.required<string>();
  readonly size = input<IconSize | number>("md");
  readonly color = input<string | null>(null);
  /** Accessible name; without it the icon is decorative (`aria-hidden`). */
  readonly label = input<string>("");

  readonly px = computed(() => {
    const s = this.size();
    return typeof s === "number" ? s : ICON_PX[s] ?? 16;
  });
  readonly resolved = computed(() => iconName(this.name()) ?? "square");

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    effect(() => {
      const name = this.name();
      if (iconName(name) === null && name && !warned.has(name)) {
        warned.add(name);
        console.warn(`[orr-icon] unknown icon "${name}". Known: ${iconNames().join(", ")}`);
      }
      host.innerHTML = iconSvg(name, this.px());
    });
  }
}

/**
 * Registers the merged set (aliases included) with kouji-ui's icon registry, so `[kjIcon]` and
 * kouji's own components (select caret, toast, alert) draw the same glyphs as `<orr-icon>`.
 */
export function provideOrreryIcons(): EnvironmentProviders {
  const map: Record<string, string> = {};
  for (const name of iconNames()) {
    const svg = iconSvg(name, 24).replace('stroke="currentColor"', 'stroke="black"').replace(' aria-hidden="true"', ' xmlns="http://www.w3.org/2000/svg"');
    map[name] = `url("data:image/svg+xml;utf8,${encodeURIComponent(svg)}")`;
  }
  return provideIcons(map);
}
