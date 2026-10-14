import {
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  effect,
  inject,
  signal,
} from "@angular/core";
import { OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent } from "@orrery/ui";
import { AgentActionsService } from "../agents/agent-actions.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { UiStore } from "../ui/ui.store";
import { KjButtonComponent, KjCheckboxComponent } from "@kouji-ui/components";

/**
 * Confirmation gate for "Delete worktree" — the one destructive, disk-touching
 * action in the agent menu. Explains the full blast radius (tabs close, a
 * running agent is stopped) before
 * {@link AgentActionsService.confirmRemoveAgent} runs it.
 *
 * Opened through `KjDialog` by the shell; the panel is `orr-dialog-shell`
 * (`.o-dialog--sm`, danger tone): the overlay gives the scrim, focus trap,
 * Esc and outside-click, the shell the head with × far right.
 *
 * The blast radius is not fixed: the "Hard delete" checkbox decides whether the
 * worktree FOLDER goes too. It defaults to off, and the body copy plus the
 * confirm button both restate which of the two deletes is about to happen — the
 * modal must never describe a deletion it is not going to perform.
 */
@Component({
  selector: "app-delete-worktree-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Delete worktree?" },
  imports: [OrrIconComponent, OrrDialogShellComponent, OrrDialogFootDirective, KjButtonComponent, KjCheckboxComponent],
  template: `
    <orr-dialog-shell heading="Delete worktree?" icon="trash" tone="danger" size="sm" (closed)="ui.closeDeleteWorktree()">
      @if (agent(); as ag) {
        <div class="dlg-target">
          <orr-icon name="branch" size="sm" />
          <span class="nm">{{ ag.name }}</span>
          <code>{{ ag.branch }}</code>
        </div>
        <p class="dlg-copy">
          This closes the worktree's tabs,
          @if (ag.status === "running") { stops the <b>running</b> agent, }
          and removes the agent.
          @if (hard()) {
            Its folder is <b>deleted from disk</b>, including any <b>uncommitted changes</b>.
          } @else {
            Its folder stays on disk — you can delete it yourself later.
          }
        </p>

        <div class="dlg-choice" [class.danger]="hard()" (click)="hard.set(!hard())">
          <kj-checkbox size="sm" [checked]="hard()" (checkedChange)="hard.set($event)" (click)="$event.stopPropagation()">
            <span class="lb">Hard delete</span>
            <span class="o-hint">Also delete the worktree folder from disk. This cannot be undone.</span>
          </kj-checkbox>
        </div>
      }
      <kj-button orrDialogFoot kjVariant="outline" (click)="ui.closeDeleteWorktree()">Cancel</kj-button>
      <kj-button orrDialogFoot kjVariant="danger" (click)="confirm()">
        <orr-icon name="trash" size="sm" />{{ hard() ? "Delete worktree + folder" : "Delete worktree" }}
      </kj-button>
    </orr-dialog-shell>
  `,
})
export class DeleteWorktreeModalComponent {
  readonly ui = inject(UiStore);
  private readonly actions = inject(AgentActionsService);
  private readonly runtime = inject(AgentRuntimeService);

  /** The store owns which worktree is up for deletion — the overlay carries no
   *  input, so read it straight off the signal that opened this dialog. */
  readonly agentId = computed(() => this.ui.deletingWorktree());
  readonly agent = computed(() => this.runtime.agents().find((a) => a.id === this.agentId()) ?? null);

  /** "Also delete the folder". Off by default — the destructive half of a
   *  destructive action is always an explicit second choice. */
  readonly hard = signal(false);

  constructor() {
    // Esc / outside-click close the overlay, not the store — clear the flag on
    // teardown so the two can never drift.
    inject(DestroyRef).onDestroy(() => this.ui.closeDeleteWorktree());
    // The agent can vanish while the modal is up (removed elsewhere, backend
    // event) — a confirm for a gone agent is meaningless, so self-close.
    effect(() => {
      if (!this.agent()) this.ui.closeDeleteWorktree();
    });
    // Close-then-reopen inside a single change-detection pass leaves the @if
    // view — and this component instance — alive, with only agentId changing.
    // Without this, an armed checkbox would carry into the NEXT agent's dialog
    // and hard-delete a worktree nobody asked to erase. Re-arm per target.
    effect(() => {
      this.agentId();
      this.hard.set(false);
    });
  }

  confirm() {
    const id = this.agentId();
    if (id) void this.actions.confirmRemoveAgent(id, this.hard());
  }
}
