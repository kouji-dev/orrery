import { ChangeDetectionStrategy, Component, computed, input } from "@angular/core";
import { AgentStatus } from "../models";

@Component({
  selector: "app-status-dot",
  changeDetection: ChangeDetectionStrategy.OnPush,
  // An inline host would leave the dot an empty inline span (no width): the
  // host is a flex box so the dot keeps its size in any parent, grid or flex.
  host: { style: "display:inline-flex;flex:none;align-items:center" },
  template: `<span [class]="cls()"></span>`,
})
export class StatusDotComponent {
  readonly status = input.required<AgentStatus>();
  readonly cls = computed(() => "dot " + this.status());
}
