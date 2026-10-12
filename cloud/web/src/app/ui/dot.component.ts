import { ChangeDetectionStrategy, Component, input } from "@angular/core";

import type { DotState } from "../lib/views";

/**
 * The status dot (design/Cloud-02): a presence or session state drawn as an
 * 8 px dot with a soft halo; hollow when offline or idle; pulsing when it
 * needs you or is running. Hues alias the semantic tokens (design/Cloud-01 §02).
 */
@Component({
  selector: "cw-dot",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "status-dot", "[attr.data-state]": "state()", "aria-hidden": "true" },
  template: `<i class="halo"></i>`,
})
export class DotComponent {
  readonly state = input.required<DotState>();
}

/** The `✳` claude mark the prototype puts before an agent's name. */
@Component({
  selector: "cw-claude",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { class: "claude-mark", "aria-hidden": "true" },
  template: `✳`,
})
export class ClaudeMarkComponent {}
