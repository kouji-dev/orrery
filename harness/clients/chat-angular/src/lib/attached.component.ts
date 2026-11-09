/**
 * `orrery-attached`: the surfaces a mod attaches under a host part (decision
 * 0124 §3, board genui `.o-attached`). `after.tool` under each finished tool row
 * its `match` names, `after.message` under each settled answer, each bound with
 * that part's `/site` laid over its data. One line per surface: its mod's
 * badge, then the surface, shortened rather than wrapped (as the TUI's `⎿`
 * line), so nothing above it moves. The row it hangs under is drawn as always.
 */

import { ChangeDetectionStrategy, Component, computed, input, output } from "@angular/core";
import { from } from "@getorrery/cells";
import type { UiDoc } from "@getorrery/protocol";

import { OrreryComponentComponent, componentOwner } from "./catalog.component";
import type { UiAction } from "./ui-node.component";

/** The ids of the surfaces attached at `place` that this `site` takes, in the order they were placed. */
export function attachedIds(doc: UiDoc, place: "after.tool" | "after.message", site: Record<string, unknown>): string[] {
  const tool = typeof site["tool"] === "string" ? site["tool"] : "";
  return Object.entries(doc.placed ?? {})
    .filter(([id, p]) => p.placement === place && doc.nodes[id]?.type === "component" && (place !== "after.tool" || p.match == null || from.toolMatches(p.match, tool)))
    .map(([id]) => id);
}

/** Whether anything is attached at all: the transcript passes the document to its rows only then. */
export function hasAttached(doc: UiDoc | undefined): boolean {
  return Object.values(doc?.placed ?? {}).some((p) => p.placement === "after.tool" || p.placement === "after.message");
}

@Component({
  selector: "orrery-attached",
  standalone: true,
  imports: [OrreryComponentComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    @for (id of ids(); track id) {
      <div class="o-attached" role="note" [attr.aria-label]="label(id)" [attr.data-place]="place()">
        <span class="o-badge o-badge--accent">{{ label(id) }}</span>
        <orrery-component class="body" [doc]="doc()" [id]="id" [row]="true" [site]="site()" (act)="act.emit($event)" />
      </div>
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; min-width: 0; }
      .o-attached { min-width: 0; }
      .body { flex: 1 1 auto; min-width: 0; overflow: hidden; }
    `,
  ],
})
export class OrreryAttachedComponent {
  readonly doc = input.required<UiDoc>();
  readonly place = input.required<"after.tool" | "after.message">();
  readonly site = input.required<Record<string, unknown>>();
  /** A press in an attached surface, for `ChatConnection.uiIntent`. */
  readonly act = output<UiAction>();

  protected readonly ids = computed(() => attachedIds(this.doc(), this.place(), this.site()));

  /** Its mod's title, else who placed it. */
  protected label(id: string): string {
    const n = this.doc().nodes[id] as { component?: string } | undefined;
    return this.doc().placed?.[id]?.title ?? componentOwner(n?.component ?? id);
  }
}
