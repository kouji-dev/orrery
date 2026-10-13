import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { Router } from "@angular/router";
import {
  KjButtonComponent,
  KjRadioComponent,
  KjRadioGroupComponent,
  KjDialogComponent,
  KjDialogRef,
  KjDialogService,
  KjKbdComponent,
  KjOptionComponent,
  KjSelectComponent,
  KjTextareaComponent,
} from "@kouji-ui/components";
import { KjIconDirective, KjInput } from "@kouji-ui/core";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";
import { DEFAULT_AGENT } from "../lib/catalog";
import { agents, keyMap } from "../lib/config";
import { CloudStore } from "../state/cloud.store";
import { Toasts } from "../state/toasts";
import { UiStore } from "../state/ui.store";

export interface RunOnChoice {
  id: string;
  label: string;
  sub: string;
  note: string;
  hasRepo: boolean;
  isInstance: boolean;
}

/**
 * New session (design/CloudApp-15): the repo first, then where it runs — the
 * online machines, a dot where the repo is already checked out, the cloud
 * glyph on an instance — the environment note, the agent and the first
 * message. Ctrl Enter starts it.
 */
@Component({
  selector: "cw-new-session-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjDialogComponent, KjButtonComponent, KjKbdComponent, KjSelectComponent, KjOptionComponent, KjTextareaComponent, KjRadioGroupComponent, KjRadioComponent, KjIconDirective, KjInput],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "New session", "(keydown)": "onKey($event)" },
  template: `
    <kj-dialog-shell>
      <div class="kj-dialog new-session">
        <div class="ns-head">
          <span class="ns-ico"><i kjIcon="plus" class="ico-15"></i></span>
          <div class="ns-title">
            <b>New session</b>
            <span>Pick a repo, then where it runs. Visible on every screen you open.</span>
          </div>
          <kj-button class="ns-close" kjVariant="ghost" kjSize="icon" kjAriaLabel="Close" (click)="close()"><i kjIcon="x" class="ico-14"></i></kj-button>
        </div>

        <div class="ns-grid">
          <div>
            <label class="field-label" for="ns-repo">Repository</label>
            <input
              kjInput
              id="ns-repo"
              class="cw-field mono"
              list="ns-repos"
              autocomplete="off"
              spellcheck="false"
              placeholder="https://github.com/you/repo.git, or a path on the machine"
              [value]="repo()"
              (input)="repo.set($any($event.target).value)"
            />
            <datalist id="ns-repos">
              @for (r of repoChoices(); track r) { <option [value]="r"></option> }
            </datalist>
            @if (repoChoices().length === 0) {
              <span class="ns-none">A git URL is cloned on the machine; a path is used where it is.</span>
            }
          </div>
          <div>
            <label class="field-label" id="ns-agent-l">Agent</label>
            <kj-select aria-labelledby="ns-agent-l" [value]="agent()" (valueChange)="agent.set($any($event))">
              @for (a of agentChoices(); track a) {
                <kj-option [value]="a" [kjLabel]="a">{{ a }}</kj-option>
              }
            </kj-select>
          </div>
        </div>

        <div class="ns-where">
          <span class="field-label">Run on</span>
          <kj-radio-group class="ns-choices card-radios" ariaLabel="Run on" orientation="horizontal" [value]="where()" (valueChange)="where.set($any($event))">
            @for (w of whereChoices(); track w.id) {
              <kj-radio class="ns-choice" [value]="w.id">
                @if (w.isInstance) { <i kjIcon="cloud" class="ico-15 accent"></i> }
                @if (w.hasRepo) { <span class="repo-dot" title="repo already there"></span> }
                <span class="ns-choice-text">
                  <b>{{ w.label }}</b>
                  <span>{{ w.sub }} · {{ w.note }}</span>
                </span>
              </kj-radio>
            } @empty {
              <span class="ns-none">No machine is online. Start <code class="cw-code">orrery node up</code> on one, or create an instance.</span>
            }
          </kj-radio-group>
          <span class="ns-env">{{ envNote() }}</span>
        </div>

        <div>
          <label class="field-label" for="ns-branch">Branch <span class="faint">· optional</span></label>
          <input kjInput id="ns-branch" class="cw-field mono" autocomplete="off" spellcheck="false" placeholder="the repo's default" [value]="branch()" (input)="branch.set($any($event.target).value)" />
        </div>
        <div>
          <label class="field-label" id="ns-msg-l">First message</label>
          <kj-textarea
            class="ns-msg"
            aria-labelledby="ns-msg-l"
            [kjRows]="3"
            kjResize="none"
            kjPlaceholder="What should the agent do?"
            [kjValue]="prompt()"
            (input)="prompt.set($any($event.target).value)"
          />
        </div>

        @if (error(); as e) {
          <div class="ns-error" role="alert">{{ e }}</div>
        }

        <div class="ns-foot">
          <span class="ns-hint"><kj-kbd kjSize="xs">Ctrl Enter</kj-kbd> start</span>
          <kj-button kjVariant="ghost" (click)="close()">Cancel</kj-button>
          <kj-button kjVariant="default" [kjDisabled]="!canStart()" [kjLoading]="busy()" (click)="start()"><i kjIcon="play" class="ico-13"></i>Start session</kj-button>
        </div>
      </div>
    </kj-dialog-shell>
  `,
})
export class NewSessionDialogComponent {
  private readonly store = inject(CloudStore);
  private readonly ui = inject(UiStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  private readonly ref = inject(KjDialogRef, { optional: true });

  private readonly seed = this.ui.newSession() ?? {};

  protected readonly repoChoices = computed(() => {
    const set = new Set<string>();
    for (const m of this.store.machines()) for (const r of m.repos) set.add(r);
    for (const s of this.store.sessions()) if (s.repo !== "—") set.add(s.repo);
    return [...set].sort();
  });
  protected readonly repo = signal<string>(this.seed.repo ?? "");
  protected readonly where = signal<string>(this.seed.machine ?? "");
  protected readonly agent = signal<string>(DEFAULT_AGENT);
  protected readonly prompt = signal<string>("");
  protected readonly branch = signal<string>("");
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected readonly agentChoices = computed(() => agents(keyMap(this.store.userConfig())).map((a) => a.name));

  protected readonly whereChoices = computed<RunOnChoice[]>(() =>
    runOnChoices(
      this.store.machines().filter((m) => m.presence !== "offline"),
      this.repo(),
    ),
  );

  protected readonly envNote = computed(() => {
    const w = this.whereChoices().find((c) => c.id === this.where());
    if (!w) return "";
    return w.isInstance
      ? "Container from orrery-universal · env from lockfiles (node · pnpm · rust) · cached for this repo"
      : `Runs in a worktree on ${w.label}, as from the TUI`;
  });

  protected readonly canStart = computed(() => !!this.repo().trim() && !!this.where() && !!this.prompt().trim() && !this.busy());

  constructor() {
    // Defaults once the lists exist: the first repo, then a machine that has it.
    effect(() => {
      const repos = this.repoChoices();
      const choices = this.whereChoices();
      untracked(() => {
        if (!this.repo() && repos.length > 0) this.repo.set(repos[0]!);
        if (!choices.some((c) => c.id === this.where())) {
          const pick = choices.find((c) => c.hasRepo) ?? choices[0];
          if (pick) this.where.set(pick.id);
        }
      });
    });
  }

  protected onKey(e: KeyboardEvent): void {
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
      e.preventDefault();
      void this.start();
    }
  }

  protected close(): void {
    this.ref?.close();
    this.ui.closeNewSession();
  }

  async start(): Promise<void> {
    if (!this.canStart()) return;
    this.busy.set(true);
    this.error.set(null);
    const machine = this.where();
    try {
      const branch = this.branch().trim();
      const started = await this.api.startSession({
        machine_id: machine,
        repo: this.repo().trim(),
        agent: this.agent(),
        prompt: this.prompt().trim(),
        ...(branch ? { branch } : {}),
      });
      const name = this.store.machines().find((m) => m.id === machine)?.name ?? machine;
      this.close();
      this.toasts.ok(started.woken ? `Started ${started.id} on ${name}` : `${started.id} queued on ${name} · it starts at the node's next heartbeat`);
      await this.store.refreshSessions().catch(() => undefined);
      await this.router.navigate(["/sessions", started.machine_id ?? machine, started.id]);
    } catch (e) {
      this.error.set(
        e instanceof ApiError && e.code === "machine_offline"
          ? `${this.store.machines().find((m) => m.id === machine)?.name ?? "That machine"} went offline. ${e.message}`
          : errorText(e),
      );
    } finally {
      this.busy.set(false);
    }
  }
}

/** Where a repo can run: online machines, a dot where it is already there (design/CloudApp-00 `whereChoices`). */
export function runOnChoices(
  machines: readonly { id: string; name: string; isInstance: boolean; size: string; price: string; os: string; where: string; repos: string[] }[],
  repo: string,
): RunOnChoice[] {
  return machines.map((m) => {
    const hasRepo = m.repos.includes(repo);
    return {
      id: m.id,
      label: m.name,
      sub: m.isInstance ? `instance · ${m.size.split(" · ")[0]} · ${m.price}` : `${m.os} · ${m.where}`,
      note: hasRepo ? "repo already there" : "will clone it",
      hasRepo,
      isInstance: m.isInstance,
    };
  });
}

/** Mirrors `UiStore.newSession` onto a kouji dialog (one-way open; either side closes). */
@Component({
  selector: "cw-new-session",
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: ``,
})
export class NewSessionComponent {
  private readonly ui = inject(UiStore);
  private readonly dialog = inject(KjDialogService);

  constructor() {
    let ref: KjDialogRef<NewSessionDialogComponent> | null = null;
    effect(() => {
      const open = this.ui.newSession() !== null;
      untracked(() => {
        if (open && !ref) {
          ref = this.dialog.open(NewSessionDialogComponent);
          const mine = ref;
          mine.afterClosed$.subscribe(() => {
            if (ref === mine) ref = null;
            this.ui.closeNewSession();
          });
        } else if (!open && ref) {
          const closing = ref;
          ref = null;
          closing.close();
        }
      });
    });
    inject(DestroyRef).onDestroy(() => ref?.close());
  }
}
