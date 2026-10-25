import { OrrIconComponent, OrrDotComponent, OrrSelectComponent, OrrSpinnerComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, DestroyRef, computed, inject, output, signal } from "@angular/core";
import {
  KjButtonComponent,
  KjFieldComponent,
  KjFieldLabelComponent,
  KjKbdComponent,
  KjSpinnerComponent,
  KjTextareaComponent,
} from "@kouji-ui/components";

import { CloudMachinesComponent, type PickedRemote } from "../cloud/cloud-machines.component";
import { CloudService } from "../cloud/cloud.service";
import type { CloudMachine } from "./harness-backend";

import type { ChatTabTarget } from "../models";
import type { AgentStatus } from "../models";
import { ProjectsStore } from "../stores/projects.store";
import { HarnessChatService, message } from "./harness-chat.service";
import { HarnessMissingService, isHarnessMissing } from "./harness-missing";

/** What the picker hands the panel: the session, and a first message for a new one. */
export interface PickedSession {
  target: ChatTabTarget;
  firstMessage?: string;
}

/**
 * The chat's session picker (platform plan 05): a session on this machine's
 * node, a `machine/session` through the relay, or a new session, repository
 * first (design/CloudApp-00-Prototype, "New session").
 *
 * Opening the picker starts the local node when none runs (`orrery node up`
 * through the Tauri side); the picker says so while it waits, and says what to
 * do when it fails.
 */
@Component({
  selector: "app-harness-session-picker",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    OrrSpinnerComponent,
    OrrIconComponent,
    OrrSelectComponent,
    OrrDotComponent,
    KjButtonComponent,
    KjFieldComponent,
    KjFieldLabelComponent,
    KjKbdComponent,
    KjSpinnerComponent,
    KjTextareaComponent,
    CloudMachinesComponent,
  ],
  host: { class: "hc-picker", role: "region", "aria-label": "Pick a session" },
  template: `
    <header class="hc-head">
      <orr-icon name="chat" />
      <div>
        <b>Chat on the harness</b>
        <span>Pick a session, or start one. A session on another machine looks the same as one here.</span>
      </div>
    </header>

    @if (newOpen()) {
      <section class="hc-card hc-new" role="dialog" aria-label="New session" (keydown)="onNewKey($event)">
        <div class="hc-card-head">
          <orr-icon name="plus" />
          <b>New session</b>
          <span>Pick a repository, then where it runs.</span>
        </div>
        <kj-field>
          <kj-field-label>Repository</kj-field-label>
          <orr-select data-testid="hc-repo" [value]="repo()" [options]="repoOptions()" [placeholder]="repoPlaceholder()" (valueChange)="repo.set($event)" />
        </kj-field>
        <div class="hc-where" role="radiogroup" aria-label="Run on">
          <span class="hc-label">Run on</span>
          <button type="button" role="radio" class="hc-where-opt" data-testid="hc-where-local" [attr.aria-checked]="where() === 'local'" (click)="runOn('local')">
            <orr-icon name="cpu" />
            <span><b>This machine</b><small>{{ nodeLine() }}</small></span>
          </button>
          @for (m of onlineMachines(); track m.id) {
            <button type="button" role="radio" class="hc-where-opt" data-testid="hc-where-machine" [attr.aria-checked]="where() === m.id" (click)="runOn(m.id)">
              <orr-icon name="globe" />
              <span><b>{{ m.name }}</b><small>through the relay · {{ m.os || m.kind || 'machine' }}</small></span>
            </button>
          }
          @if (!cloud.signedIn()) {
            <button type="button" role="radio" class="hc-where-opt" disabled title="Sign in to Orrery Cloud to start sessions on your other machines">
              <orr-icon name="globe" />
              <span><b>Another machine</b><small>sign in to Orrery Cloud to reach your other machines</small></span>
            </button>
          }
        </div>
        <kj-field>
          <kj-field-label>First message</kj-field-label>
          <kj-textarea data-testid="hc-first" [kjValue]="first()" (input)="first.set($any($event.target).value)" placeholder="What should the agent do?" />
        </kj-field>
        <div class="hc-actions">
          <span class="hc-hint"><kj-kbd>Ctrl</kj-kbd><kj-kbd>Enter</kj-kbd> start</span>
          <kj-button kjVariant="ghost" (click)="newOpen.set(false)">Cancel</kj-button>
          <kj-button data-testid="hc-start" [kjDisabled]="starting()" (click)="startNew()">
            @if (starting()) { <kj-spinner kjSize="sm" /> } @else { <orr-icon name="play" size="sm" /> }
            Start session
          </kj-button>
        </div>
        @if (newError(); as e) { <p class="hc-error" role="alert">{{ e }}</p> }
      </section>
    } @else {
      <div class="hc-cols">
        <section class="hc-card" aria-label="This machine" data-testid="hc-local">
          <div class="hc-card-head">
            <orr-dot [state]="dot()" [pulse]="(dot()) === 'running'" />
            <b>This machine</b>
            <span>{{ nodeLine() }}</span>
          </div>
          @switch (harness.nodeState()) {
            @case ("starting") {
              <p class="hc-wait" aria-live="polite"><orr-spinner size="sm" /> Starting the local node (<code>orrery node up</code>)…</p>
            }
            @case ("error") {
              <p class="hc-error" role="alert">{{ harness.nodeError() }}</p>
              <kj-button kjVariant="outline" (click)="retry()">Retry</kj-button>
            }
            @case ("ready") {
              @if (harness.sessions().length === 0) {
                <p class="hc-empty">No sessions on this node yet.</p>
              } @else {
                <ul class="hc-sessions" aria-label="Sessions on this machine">
                  @for (s of harness.sessions(); track s.id) {
                    <li>
                      <button type="button" class="hc-session" data-testid="hc-session" (click)="attachLocal(s.id)">
                        <span class="hc-sid">{{ s.id }}</span>
                        <span class="hc-sub">{{ s.label || "—" }}</span>
                        <span class="hc-sub tnum">{{ s.clients === 1 ? "1 client" : s.clients + " clients" }}</span>
                      </button>
                    </li>
                  }
                </ul>
              }
            }
          }
          <div class="hc-actions">
            <kj-button data-testid="hc-new" [kjDisabled]="harness.nodeState() === 'starting'" (click)="openNew()">
              <orr-icon name="plus" size="sm" /> New session
            </kj-button>
          </div>
        </section>

        <section class="hc-card" aria-label="Through the relay" data-testid="hc-relay">
          <div class="hc-card-head">
            <orr-icon name="globe" />
            <b>Another machine</b>
            <span>through the relay</span>
          </div>
          <app-cloud-machines (attach)="attachRelay($event)" (newOn)="openNew($event)" />
          @if (relayError(); as e) { <p class="hc-error" role="alert">{{ e }}</p> }
        </section>
      </div>
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; gap: var(--sp-8); padding: var(--sp-10); overflow: auto; min-height: 0; animation: rise 320ms cubic-bezier(0.2, 0.7, 0.2, 1) both; }
      .hc-head { display: flex; gap: var(--sp-5); align-items: flex-start; color: var(--ink-2); }
      .hc-head b { display: block; color: var(--ink); font-size: var(--fs-sm); }
      .hc-head span { color: var(--ink-3); }
      .hc-cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: var(--sp-8); }
      .hc-card { display: flex; flex-direction: column; gap: var(--sp-5); padding: var(--sp-8); border: 1px solid var(--hair); border-radius: var(--r-lg); background: var(--panel); min-width: 0; }
      .hc-new { max-width: round(calc(600px * var(--density)), 1px); }
      .hc-card-head { display: flex; gap: var(--sp-4); align-items: center; }
      .hc-card-head span { color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .hc-sessions { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-1); }
      .hc-session { all: unset; box-sizing: border-box; display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) auto; gap: var(--sp-4); width: 100%; padding: var(--sp-3) var(--sp-4); border-radius: var(--r-md); cursor: pointer; }
      .hc-session { transition: background-color 120ms ease; }
      .hc-session:hover, .hc-session:focus-visible { background: var(--panel-3); }
      .hc-session:focus-visible { outline: 2px solid var(--ui-focus); outline-offset: -2px; }
      .hc-sid { font-family: var(--font-mono); color: var(--ink); overflow: hidden; text-overflow: ellipsis; }
      .hc-sub { color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .hc-actions { display: flex; gap: var(--sp-4); align-items: center; justify-content: flex-end; margin-top: auto; }
      .hc-hint { margin-right: auto; color: var(--ink-3); display: flex; gap: var(--sp-1); align-items: center; }
      .hc-where { display: flex; flex-direction: column; gap: var(--sp-2); }
      .hc-label { color: var(--ink-3); }
      .hc-where-opt { all: unset; box-sizing: border-box; display: flex; gap: var(--sp-4); align-items: center; padding: var(--sp-4); border: 1px solid var(--hair); border-radius: var(--r-md); cursor: pointer; }
      .hc-where-opt[aria-checked="true"] { border-color: var(--ui-focus); background: var(--ui-sel); }
      .hc-where-opt[disabled] { opacity: .55; cursor: not-allowed; }
      .hc-where-opt small { display: block; color: var(--ink-3); }
      .hc-wait, .hc-empty { color: var(--ink-3); display: flex; gap: var(--sp-3); align-items: center; margin: 0; }
      .hc-error { color: var(--sem-del); margin: 0; overflow-wrap: anywhere; }
    `,
  ],
})
export class HarnessSessionPickerComponent {
  protected readonly harness = inject(HarnessChatService);
  private readonly projects = inject(ProjectsStore);

  readonly picked = output<PickedSession>();

  protected readonly cloud = inject(CloudService);

  protected readonly newOpen = signal(false);
  protected readonly repo = signal<string>("");
  /** `local`, or the id of the machine the new session runs on. */
  protected readonly where = signal<string>("local");
  protected readonly first = signal("");
  protected readonly starting = signal(false);
  protected readonly newError = signal<string | null>(null);
  protected readonly relayError = signal<string | null>(null);

  /**
   * The repositories offered where the session runs: this machine's projects
   * here; on another machine, the repositories its sessions already use (a
   * path on THIS machine means nothing there — sent to a node that shares the
   * disk, it made a worktree of the local project). Empty = that machine's
   * own workspace.
   */
  protected readonly repoOptions = computed(() => {
    const where = this.where();
    if (where === "local") return this.projects.all().map((p) => ({ value: p.path, label: p.name }));
    const seen = new Set<string>();
    for (const s of this.cloud.sessions()) if (s.machine_id === where && s.repo) seen.add(s.repo);
    return [...seen].sort().map((r) => ({ value: r, label: r }));
  });
  protected readonly repoPlaceholder = computed(() => {
    const where = this.where();
    if (where === "local") return "This machine's workspace";
    return `${this.cloud.machineById().get(where)?.name ?? where}'s workspace`;
  });
  protected readonly onlineMachines = computed(() => (this.cloud.signedIn() ? this.cloud.machines().filter((m) => m.presence !== "offline") : []));
  /** The node's state as the shared status dot draws it (ADE-08). */
  protected readonly dot = computed<AgentStatus>(() => {
    const map: Record<string, AgentStatus> = { idle: "idle", starting: "waiting", ready: "running", error: "blocked" };
    return map[this.harness.nodeState()] ?? "idle";
  });
  protected readonly nodeLine = computed(() => {
    const n = this.harness.node();
    switch (this.harness.nodeState()) {
      case "starting":
        return "starting the node…";
      case "error":
        return "the node did not start";
      case "ready":
        return n ? `node ${n.fingerprint.slice(0, 8)} · v${n.version}${n.started ? " · started now" : ""}` : "";
      default:
        return "local node";
    }
  });

  private readonly missing = inject(HarnessMissingService);

  constructor() {
    void this.ensure();
    // This node's list follows Cloud's events (a session started or ended anywhere), not only the open.
    const off = this.cloud.onEvent((e) => {
      if (e.kind === "session" || e.kind === "reset") void this.harness.refreshSessions();
    });
    inject(DestroyRef).onDestroy(off);
  }

  /** The local node; no harness at all is said once, to whoever offers the install. */
  private async ensure(): Promise<void> {
    const node = await this.harness.ensureLocal(this.defaultWorkspace());
    const why = this.harness.nodeError();
    if (!node && why && isHarnessMissing(why)) this.missing.harnessMissing(why);
  }

  private defaultWorkspace(): string | null {
    return this.projects.all()[0]?.path ?? null;
  }

  protected retry(): void {
    this.harness.resetLocal();
    void this.ensure();
  }

  protected attachLocal(id: string): void {
    this.picked.emit({ target: { via: "local", address: id } });
  }

  /** The New session dialog, on this machine or on `machine`. */
  protected openNew(machine?: CloudMachine): void {
    this.newError.set(null);
    this.runOn(machine?.id ?? "local");
    this.newOpen.set(true);
  }

  /** Where the new session runs; a repository the new place does not offer is dropped. */
  protected runOn(where: string): void {
    this.where.set(where);
    const offered = this.repoOptions().map((o) => o.value);
    if (where === "local") {
      if (!offered.includes(this.repo())) this.repo.set(this.defaultWorkspace() ?? "");
    } else if (!offered.includes(this.repo())) {
      this.repo.set("");
    }
  }

  protected onNewKey(e: KeyboardEvent): void {
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void this.startNew();
    } else if (e.key === "Escape") {
      e.stopPropagation();
      this.newOpen.set(false);
    }
  }

  protected async startNew(): Promise<void> {
    if (this.starting()) return;
    this.starting.set(true);
    this.newError.set(null);
    try {
      const repo = this.repo() || null;
      const text = this.first().trim();
      const where = this.where();
      const ask = { repo, prompt: text || null };
      // A node that took `sessions.new` starts the turn with the prompt itself;
      // the list-diff fallback (an older node) answers the id only, and the chat
      // sends the first message once attached.
      if (where === "local") {
        const made = await this.harness.startLocalSession(ask);
        const fallback = !made.prompted;
        const r = made.repo ?? repo;
        this.picked.emit({
          target: { via: "local", address: made.id, ...(r ? { repo: r } : {}), ...(made.branch ? { branch: made.branch } : {}) },
          ...(text && fallback ? { firstMessage: text } : {}),
        });
      } else {
        const m = this.cloud.machineById().get(where);
        const made = await this.harness.startRelaySession(where, ask);
        const fallback = !made.prompted;
        const r = made.repo ?? repo;
        this.picked.emit({
          target: { via: "relay", address: `${where}/${made.id}`, machineName: m?.name ?? where, ...(r ? { repo: r } : {}), ...(made.branch ? { branch: made.branch } : {}) },
          ...(text && fallback ? { firstMessage: text } : {}),
        });
        void this.cloud.refresh();
      }
      this.newOpen.set(false);
      this.first.set("");
    } catch (e) {
      this.newError.set(message(e));
    } finally {
      this.starting.set(false);
    }
  }

  protected attachRelay(p: PickedRemote): void {
    this.relayError.set(null);
    this.picked.emit({ target: { via: "relay", address: `${p.machine.id}/${p.session.id}`, machineName: p.machine.name, ...(p.session.repo ? { repo: p.session.repo } : {}) } });
  }
}
