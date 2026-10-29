import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent } from "@orrery/ui";
import { KjButtonComponent } from "@kouji-ui/components";
import { ProjectActionsService } from "../projects/project-actions.service";
import { TicketsStore } from "../stores/tickets.store";
import { UiStore } from "../ui/ui.store";

/**
 * "New ticket" dialog (T00 `dlgTicket`): Title, Notes, Project; Cancel / Create ticket.
 * Opened through `KjDialog` by the shell. The ticket page (`ticket:draft`) stays for the
 * full editor (tags, rich notes); this is the quick path from the Backlog.
 */
@Component({
  selector: "app-new-ticket-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrDialogShellComponent, OrrDialogFootDirective, KjButtonComponent],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "New ticket" },
  template: `
    <orr-dialog-shell heading="New ticket" icon="layers" size="sm" (closed)="ui.closeNewTicket()">
      <div class="o-field">
        <span class="o-label">Title</span>
        <input class="o-input" aria-label="Title" [value]="title()" (input)="title.set($any($event.target).value)" (keydown.enter)="submit()" />
      </div>
      <div class="o-field">
        <span class="o-label">Notes</span>
        <textarea class="o-textarea" rows="4" aria-label="Notes" style="resize:none" [value]="notes()" (input)="notes.set($any($event.target).value)"></textarea>
      </div>
      <div class="o-field">
        <span class="o-label">Project</span>
        <select class="o-select" aria-label="Project" (change)="projectId.set($any($event.target).value)">
          @for (p of options(); track p.id) {
            <option [value]="p.id" [selected]="p.id === selectedProject()">{{ p.name }}</option>
          }
        </select>
      </div>

      <kj-button orrDialogFoot kjVariant="outline" (click)="ui.closeNewTicket()">Cancel</kj-button>
      <kj-button orrDialogFoot kjVariant="default" [kjDisabled]="!canSubmit()" (click)="submit()"><orr-icon name="plus" size="sm" />Create ticket</kj-button>
    </orr-dialog-shell>
  `,
})
export class NewTicketModalComponent {
  readonly ui = inject(UiStore);
  private readonly tickets = inject(TicketsStore);
  private readonly projects = inject(ProjectActionsService);

  readonly title = signal("");
  readonly notes = signal("");
  readonly projectId = signal<string | null>(null);

  readonly options = computed(() => {
    const all = this.projects.all().map((p) => ({ id: p.id, name: p.name }));
    return all.length ? all : [{ id: "", name: "No project" }];
  });
  readonly selectedProject = computed(() => this.projectId() ?? this.options()[0].id);
  readonly canSubmit = computed(() => this.title().trim().length > 0);

  async submit(): Promise<void> {
    if (!this.canSubmit()) return;
    try {
      await this.tickets.create({
        title: this.title().trim(),
        notes: this.notes().trim() || undefined,
        projectId: this.selectedProject() || null,
      });
    } catch {
      /* backend unavailable — the dialog stays so nothing typed is lost */
      return;
    }
    this.ui.closeNewTicket();
  }
}
