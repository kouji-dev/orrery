import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  ElementRef,
  inject,
  signal,
  viewChild,
} from "@angular/core";
import { OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent, OrrSelectComponent, SelectGroup, SelectOption } from "@orrery/ui";
import { AGENT_TOOLS, defaultEffortFor, effortLevelsFor } from "../data";
import { AgentTool, Project, Ticket } from "../models";
import { AgentActionsService } from "../agents/agent-actions.service";
import { AgentRuntimeService } from "../agents/agent-runtime.service";
import { ModelCatalogService } from "../agents/model-catalog.service";
import { ProjectActionsService } from "../projects/project-actions.service";
import { effectiveModel, SettingsStore, worktreeRootLabel } from "../settings/settings.store";
import { TicketsStore } from "../stores/tickets.store";
import { UiStore } from "../ui/ui.store";
import {
  AgentToolControlsComponent,
  discoveryHintFor,
  modelChoicesFor,
  orderedTools,
} from "../shared/agent-tool-controls.component";
import {
  KjButtonComponent,
  KjInputComponent,
  KjInputGroupAddonComponent,
  KjInputGroupComponent,
  KjTextareaComponent,
} from "@kouji-ui/components";

/** Strip HTML tags to plain text (no DOM dependency — regex-based). */
function stripHtml(html: string): string {
  return html
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/p>/gi, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/&amp;/g, "&")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&nbsp;/g, " ")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

/**
 * The value carried by the Ticket picker's "None" row.
 *
 * `""` cannot be it: kouji reads an empty value as "nothing selected" and
 * paints the placeholder over the row's own label, so the option would read
 * "Select…" instead of "None — start from scratch". The component keeps using
 * `""` internally for "no ticket"; this sentinel only ever exists between
 * `ticketSelection()` and `selectTicket()`.
 */
const NO_TICKET = "__none__";

/** Convert a title to a slug (mirrors the backend worktree slug logic). */
function slugName(title: string): string {
  return title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 50);
}

/**
 * Opened through `KjDialog` by the shell; the panel is `orr-dialog-shell`
 * (`.o-dialog--md`): the overlay gives the scrim, focus trap, Esc and
 * outside-click, the shell the head (× far right), body and foot.
 */
@Component({
  selector: "app-spawn-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    OrrIconComponent,
    OrrSelectComponent,
    OrrDialogShellComponent,
    OrrDialogFootDirective,
    AgentToolControlsComponent,
    KjButtonComponent,
    KjInputComponent,
    KjInputGroupAddonComponent,
    KjInputGroupComponent,
    KjTextareaComponent,
  ],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Spawn agent" },
  template: `
    @let proj = project();
    @let linked = !!ticketId();
    <orr-dialog-shell heading="Spawn agent" icon="agent" size="md" (closed)="ui.closeSpawn()">
      <!-- project + branch. min-width:0 on both columns: a flex item defaults
           to min-width:auto, so a long branch name would widen the column past
           the card instead of being clipped. -->
      <div class="dlg-pair spawn-split">
        <div class="o-field">
          <span class="o-label">Project</span>
          <orr-select [value]="projectId()" [options]="projectOptions()" (valueChange)="setProject($event)" />
          <span class="o-hint trunc">{{ proj.path }}</span>
        </div>
        <div class="o-field">
          <span class="dlg-label-row">
            <span class="o-label">Source branch</span>
            <kj-button kjVariant="ghost" kjSize="icon" title="Refresh branches from disk" kjAriaLabel="Refresh branches from disk"
              [kjDisabled]="branchesBusy()" (click)="refreshBranches()"><orr-icon name="refresh" size="sm" /></kj-button>
          </span>
          <orr-select [value]="branch()" [options]="proj.branches ?? []" (valueChange)="branch.set($event)" />
          @if (!proj.branches?.length) {
            <span class="o-error">no branch found — project git is not initialized</span>
          } @else {
            <span class="o-hint trunc">base · {{ proj.head }}</span>
          }
        </div>
      </div>

      <!-- ticket + name — paired because picking the ticket IS what fills the
           name: the prefill and the "Name linked" line cross between these two. -->
      <div class="dlg-pair spawn-split">
        <div class="o-field">
          <span class="o-label">Ticket</span>
          <orr-select [value]="ticketSelection()" [options]="ticketOptions()" (valueChange)="selectTicket($event)" />
          @if (linked) {
            <span class="o-hint dlg-linked spawn-linked"><orr-icon name="link" size="sm" />Name linked · the ticket is prepended to the prompt on spawn</span>
          }
        </div>
        <div class="o-field">
          <span class="o-label">Name</span>
          <kj-input-group class="dlg-name spawn-name" [class.linked]="linked">
            <kj-input-group-addon><orr-icon name="agent" size="sm" /></kj-input-group-addon>
            <kj-input [value]="name()" (input)="onNameInput($any($event.target).value)" placeholder="e.g. fix-login-bug" />
          </kj-input-group>
        </div>
      </div>

      <!-- agent tool + model + reasoning effort: the shared control group the
           edit-agent dialog renders too. -->
      <app-agent-tool-controls
        [tool]="toolId()"
        [model]="model()"
        [effort]="effort()"
        (toolChange)="setTool($event)"
        (modelChange)="setModel($event)"
        (effortChange)="effort.set($event)"
      />

      <!-- initial prompt — NOT prefilled from the ticket; a linked ticket is
           prepended ("Implement …") at spawn time (see composePrompt). -->
      <div class="o-field">
        <span class="o-label">Initial prompt</span>
        <kj-textarea
          #promptEl
          class="spawn-textarea"
          [kjValue]="prompt()"
          (input)="onPromptInput($any($event.target).value)"
          kjRows="3"
          kjResize="none"

          [kjPlaceholder]="linked ? 'Add extra instructions — the ticket is included automatically…' : 'Describe what this agent should do…'"
        />
      </div>

      <span orrDialogFoot class="o-hint dlg-dest" [title]="worktreeDest()">→ {{ worktreeDest() }}</span>
      <kj-button orrDialogFoot kjVariant="outline" (click)="ui.closeSpawn()">Cancel</kj-button>
      <kj-button orrDialogFoot kjVariant="outline" [kjDisabled]="!name().trim() || !branch()" (click)="submit(false)"><orr-icon name="plus" size="sm" />Create</kj-button>
      <kj-button orrDialogFoot kjVariant="default" [kjDisabled]="!name().trim() || !branch()" (click)="submit(true)"><orr-icon name="bolt" size="sm" />Spawn</kj-button>
    </orr-dialog-shell>
  `,
})
export class SpawnModalComponent {
  readonly ui = inject(UiStore);
  readonly projects = inject(ProjectActionsService);
  readonly runtime = inject(AgentRuntimeService);
  readonly agentActions = inject(AgentActionsService);
  private readonly settingsStore = inject(SettingsStore);
  private readonly catalog = inject(ModelCatalogService);
  private readonly ticketsStore = inject(TicketsStore);

  private defaultProject = this.ui.spawning()?.project ?? null;

  readonly projectId = signal<string>(this.defaultProject || this.projects.all()[0].id);
  readonly toolId = signal<AgentTool["id"]>(this.initialTool());
  readonly name = signal("");
  readonly prompt = signal("");

  /** "" = None (no ticket linked) */
  readonly ticketId = signal<string>("");

  /** Track whether the user has manually typed in the Name field, so a ticket
   *  selection won't overwrite a name they've already customized. */
  private nameUserEdited = false;

  /** Tile order (runnable agents first) as the shared control group renders
   *  it. Kept on the component so the dialog's own prefill and the spec can
   *  read the same list the tiles do. */
  readonly tools = computed<AgentTool[]>(() => orderedTools(this.runtime));

  readonly currentTool = computed(() => AGENT_TOOLS.find((t) => t.id === this.toolId())!);
  readonly project = computed(
    () => this.projects.all().find((p) => p.id === this.projectId()) || this.projects.all()[0],
  );
  /** Projects as orr-select options (id → display name). */
  readonly projectOptions = computed(() => this.projects.all().map((p) => ({ value: p.id, label: p.name })));
  // mirror the backend slug so the user sees the worktree name they'll get
  readonly worktreePreview = computed(
    () => this.name().toLowerCase().replace(/[^a-z0-9]+/g, "_").replace(/^_+|_+$/g, "") || "—",
  );
  /** Full destination path preview: effective root (settings) + name slug —
   *  mirrors the backend's flat `<root>/<slug>` layout. */
  readonly worktreeDest = computed(
    () => `${worktreeRootLabel(this.settingsStore.settings())}/${this.worktreePreview()}`,
  );

  readonly model = signal<string>(this.prefillModel(this.currentTool()));
  readonly effort = signal<string | null>(this.prefillEffort(this.currentTool()));
  /** Raw probe output for the current tool (pi `--list-models`, `cursor-agent
   *  models`) — the ids exactly as its `--model` flag takes them. Empty until
   *  the probe lands, and legitimately empty when the CLI is absent, signed out
   *  or has no API keys. */
  readonly discoveredModels = computed(() =>
    this.currentTool().dynamicModels ? this.catalog.models(this.toolId()) : [],
  );
  /** What the picker actually offers for the selected tool: the PROBE when it
   *  reported anything, else the curated catalog. Same resolution the control
   *  group renders — the prefill below has to agree with it. */
  readonly modelChoices = computed(() => modelChoicesFor(this.currentTool(), this.catalog));
  /** Why the dynamic picker has nothing to offer — shared with Settings and the
   *  edit dialog so the three can't drift into different stories about one probe. */
  readonly discoveryHint = computed(() =>
    discoveryHintFor(this.currentTool(), this.catalog, this.runtime),
  );
  /** Effort levels the PICKED model accepts (per model: Haiku none, Opus 4.6
   *  no `xhigh`); false hides the tray. */
  readonly effortLevels = computed(() => effortLevelsFor(this.currentTool(), this.model()));
  // Pre-select the repo's default branch (origin/HEAD → main/master → HEAD);
  // fall back to the first branch in the list when no default resolves.
  readonly branch = signal<string>(this.defaultBranchFor(this.project()));

  /** A branch refresh is in flight (opening the dialog runs one too). */
  readonly branchesBusy = signal(false);

  /** Re-read the projects from disk so the branch list reflects branches
   *  created since the last load; keeps the selection when it still exists. */
  async refreshBranches(): Promise<void> {
    if (this.branchesBusy()) return;
    this.branchesBusy.set(true);
    try {
      await this.projects.refresh();
      const proj = this.project();
      if (!proj.branches?.includes(this.branch())) {
        this.branch.set(this.defaultBranchFor(proj));
      }
    } catch {
      /* backend unavailable — keep the stale list */
    } finally {
      this.branchesBusy.set(false);
    }
  }

  /** Open tickets (todo + inprogress), same-project first, then rest. */
  private readonly openTickets = computed<Ticket[]>(() => {
    const all = this.ticketsStore.all();
    const open = all.filter((t) => t.status === "todo" || t.status === "inprogress");
    const pid = this.projectId();
    const sameProject = open.filter((t) => t.projectId === pid);
    const others = open.filter((t) => t.projectId !== pid);
    return [...sameProject, ...others];
  });

  readonly openTicketsTodo = computed<Ticket[]>(() =>
    this.openTickets().filter((t) => t.status === "todo"),
  );
  readonly openTicketsInProgress = computed<Ticket[]>(() =>
    this.openTickets().filter((t) => t.status === "inprogress"),
  );

  /** Tickets as orr-select options: the "None" escape hatch loose at the top,
   *  then one group per open status. An empty status contributes no group, so
   *  the listbox never shows a heading with nothing under it. */
  readonly ticketOptions = computed<(SelectOption | SelectGroup)[]>(() => {
    const opts: (SelectOption | SelectGroup)[] = [
      { value: NO_TICKET, label: "None — start from scratch" },
    ];
    const todo = this.openTicketsTodo();
    if (todo.length) {
      opts.push({ label: "To do", options: todo.map((t) => ({ value: t.id, label: t.title })) });
    }
    const inProgress = this.openTicketsInProgress();
    if (inProgress.length) {
      opts.push({
        label: "In progress",
        options: inProgress.map((t) => ({ value: t.id, label: t.title })),
      });
    }
    return opts;
  });

  // ---- settings prefill (defaultTool / toolModel / toolEffort) ----
  /** The settings defaultTool when it names a DETECTED tool; the hardcoded
   *  default ("claude") otherwise — "" means nothing was ever saved. */
  private initialTool(): AgentTool["id"] {
    const id = this.settingsStore.settings().defaultTool;
    const known = AGENT_TOOLS.some((t) => t.id === id);
    return known && this.runtime.toolAvailable(id) ? (id as AgentTool["id"]) : "claude";
  }
  /** Per-tool settings model override while it's still in the curated list
   *  (a stale persisted id must not produce an unselectable <option>);
   *  otherwise the tool's first curated model — the old hardcoded default. */
  private prefillModel(tool: AgentTool): string {
    const s = this.settingsStore.settings();
    const choices = modelChoicesFor(tool, this.catalog);
    // An EXPLICIT per-tool override (not `effectiveModel`, which already folds
    // in the curated default) survives even when it is in neither the probe nor
    // the curated list — a probe-backed picker is free-text, so a BYOK id the
    // user typed must not be silently rewritten.
    const stored = s.toolModel[tool.id];
    if (stored && (tool.dynamicModels || choices.some((c) => c.id === stored))) return stored;
    const eff = effectiveModel(s, tool.id);
    if (choices.some((c) => c.id === eff)) return eff;
    // else the first id actually on offer (the probe's, or the curated list's);
    // a probe-backed tool with nothing at all launches on the CLI's own default.
    return choices[0]?.id ?? (tool.dynamicModels ? "" : tool.models[0].id);
  }
  /** The user's explicit settings effort when the prefilled MODEL accepts it,
   *  else that model's own default; null when it takes no effort (Haiku). The
   *  raw override, not `effectiveEffort`: that resolves against the SETTINGS
   *  model, which may be a custom id the dialog just fell back from. */
  private prefillEffort(tool: AgentTool): string | null {
    const model = this.prefillModel(tool);
    const levels = effortLevelsFor(tool, model);
    if (!levels) return null;
    const override = this.settingsStore.settings().toolEffort[tool.id];
    return override && levels.includes(override) ? override : defaultEffortFor(tool, model);
  }
  /** Picking a model re-validates the effort against what IT accepts: keep
   *  the level when offered, else fall to the model's default (or none). */
  setModel(id: string) {
    this.model.set(id);
    const tool = this.currentTool();
    const levels = effortLevelsFor(tool, id);
    const cur = this.effort();
    this.effort.set(!levels ? null : cur && levels.includes(cur) ? cur : defaultEffortFor(tool, id));
  }

  private promptEl = viewChild("promptEl", { read: ElementRef });

  constructor() {
    // Esc / outside-click close the overlay, not the store — clear the flag on
    // teardown so the two can never drift.
    inject(DestroyRef).onDestroy(() => this.ui.closeSpawn());

    // The detection sweep and the per-CLI model re-probe are demanded by
    // app-agent-tool-controls, which is the only thing here that reads either —
    // asking for them again from this constructor would double every probe.

    // Opening the dialog refreshes the branch lists — branches created since
    // the last project load (by agents, or outside the app) must be offerable.
    void this.refreshBranches();

    // Consume the dispatch ticket id (set by ui.dispatchTicket) and clear it
    // so it doesn't leak into subsequent manual spawns.
    const dispatched = this.ui.spawnTicketId();
    if (dispatched) {
      this.ui.clearSpawnTicket();
      this.applyTicket(dispatched);
    }

    // The Initial prompt starts empty (even when a ticket is linked), so focus
    // it so the user can add instructions immediately (focus-only, no hook).
    afterNextRender(() => {
      (this.promptEl()?.nativeElement as HTMLElement | undefined)?.querySelector("textarea")?.focus();
    });
  }

  /** Called when the user manually edits the Name field. */
  onNameInput(value: string) {
    this.nameUserEdited = true;
    this.name.set(value);
  }

  /** Called when the user manually edits the Initial prompt field. */
  onPromptInput(value: string) {
    this.prompt.set(value);
  }

  /**
   * Apply a ticket selection: prefill the Name (unless the user already typed
   * one) and update the linked ticket id. The Initial prompt is intentionally
   * left untouched — the ticket's content is composed into the effective prompt
   * only at spawn time (see composePrompt). Passing "" clears the selection.
   */
  /** The Ticket picker's bound value: the linked id, or the None sentinel. */
  readonly ticketSelection = computed(() => this.ticketId() || NO_TICKET);

  /** Ticket picker -> component: unwrap the None sentinel back to "". */
  selectTicket(value: string) {
    this.applyTicket(value === NO_TICKET ? "" : value);
  }

  applyTicket(id: string) {
    this.ticketId.set(id);
    if (!id) return;

    const tk = this.ticketsStore.byId(id);
    if (!tk) return;

    // Switch to the ticket's project if it has one
    if (tk.projectId) {
      this.projectId.set(tk.projectId);
      this.branch.set(this.defaultBranchFor(this.project()));
    }

    // Prefill name only if the user hasn't manually typed anything
    if (!this.nameUserEdited || !this.name().trim()) {
      this.name.set(slugName(tk.title));
      this.nameUserEdited = false; // reset so next ticket selection can prefill again
    }
  }

  setProject(id: string) {
    this.projectId.set(id);
    this.branch.set(this.defaultBranchFor(this.project()));
  }

  /** The pre-selected source branch for a project: its resolved default branch,
   *  else the first branch in the list, else "" (non-git project). */
  private defaultBranchFor(project: Project): string {
    return project.defaultBranch ?? project.branches?.[0] ?? "";
  }
  setTool(id: AgentTool["id"]) {
    this.toolId.set(id);
    const tool = this.currentTool();
    // a tool that owns its model list: ask its CLI (cached per session)
    if (tool.dynamicModels) this.catalog.load(tool.id);
    // switching tool applies THAT tool's settings defaults (or the curated ones)
    this.model.set(this.prefillModel(tool));
    this.effort.set(this.prefillEffort(tool));
  }
  submit(start: boolean) {
    if (!this.name().trim() || !this.branch()) return;
    this.agentActions.spawn({
      projectId: this.projectId(),
      branch: this.branch(),
      toolId: this.toolId(),
      model: this.model(),
      effort: this.effort(),
      name: this.name().trim(),
      prompt: this.composePrompt(),
      ticketId: this.ticketId() || undefined,
      start,
    });
  }

  /**
   * The agent's effective initial prompt. With a linked ticket the ticket's
   * content leads — `Implement <ticket title + notes>` — and the user's own
   * prompt (if any) is appended after it: `Implement <ticket>, <user prompt>`.
   * Without a ticket it's just the user's prompt.
   */
  private composePrompt(): string {
    const userPrompt = this.prompt().trim();
    const id = this.ticketId();
    const tk = id ? this.ticketsStore.byId(id) : undefined;
    if (!tk) return userPrompt;
    const plain = stripHtml(tk.notes ?? "");
    const ticketPrompt = tk.title + (plain ? "\n\n" + plain : "");
    return userPrompt ? `Implement ${ticketPrompt}, ${userPrompt}` : `Implement ${ticketPrompt}`;
  }
}
