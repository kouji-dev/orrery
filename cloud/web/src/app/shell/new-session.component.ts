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
  KjDialogRef,
  KjDialogService,
  KjOptionComponent,
  KjSheetRef,
  KjSheetService,
  KjSelectComponent,
  KjTextareaComponent,
} from "@kouji-ui/components";
import { KjInput } from "@kouji-ui/core";
import { NgTemplateOutlet } from "@angular/common";
import { OrrChoiceComponent, OrrChoicesComponent, OrrDialogFootDirective, OrrDialogShellComponent, OrrDotComponent, OrrIconComponent, OrrKbdComponent, OrrSegComponent, OrrSheetShellComponent } from "@getorrery/ui";

import { ApiError, CloudApi, errorText } from "../api/cloud-api";
import { DEFAULT_AGENT } from "../lib/catalog";
import { DEFAULT_PROFILE, agents, keyMap, machineHasProvider, profiles } from "../lib/config";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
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
 * glyph on an instance — the environment note, the agent, the profile
 * (platform decision 0017 §3) and the first message. Ctrl Enter starts it.
 */
@Component({
  selector: "cw-new-session-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    OrrDialogShellComponent,
    OrrDialogFootDirective,
    OrrDotComponent,
    OrrIconComponent,
    OrrKbdComponent,
    OrrSegComponent,
    OrrSheetShellComponent,
    NgTemplateOutlet,
    KjButtonComponent,
    KjSelectComponent,
    KjOptionComponent,
    KjTextareaComponent,
    OrrChoicesComponent,
    OrrChoiceComponent,
    KjInput,
  ],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "New session", "(keydown)": "onKey($event)" },
  template: `
    <ng-template #message>
      <div class="o-field">
        <label class="o-label" id="ns-msg-l">First message</label>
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
        <div class="o-banner o-banner--error ns-error" role="alert">{{ e }}</div>
      }
    </ng-template>

    @if (layout.phone()) {
      <!-- design/PhoneApp-00 "New session": a bottom sheet of chips, at thumb reach. -->
      <orr-sheet-shell heading="New session">
        <div class="o-field">
          <span class="o-label" id="ns-repo-l">Repository</span>
          @if (repoChoices().length > 0) {
            <div class="ns-chips" role="radiogroup" aria-labelledby="ns-repo-l">
              @for (r of repoChoices(); track r) {
                <button type="button" class="o-chip ns-chip" role="radio" [attr.aria-checked]="repo() === r" [attr.aria-selected]="repo() === r" (click)="repo.set(r)"><orr-icon name="repo" size="xs" />{{ short(r) }}</button>
              }
            </div>
          } @else {
            <input kjInput id="ns-repo" class="o-input o-input--tap" aria-labelledby="ns-repo-l" autocomplete="off" spellcheck="false" placeholder="https://github.com/you/repo.git" [value]="repo()" (input)="repo.set($any($event.target).value)" />
          }
        </div>
        <div class="o-field">
          <span class="o-label" id="ns-where-l">Run on</span>
          <div class="ns-chips" role="radiogroup" aria-labelledby="ns-where-l">
            @for (w of whereChoices(); track w.id) {
              <button type="button" class="o-chip ns-chip" role="radio" [attr.aria-checked]="where() === w.id" [attr.aria-selected]="where() === w.id" [attr.title]="w.sub + ' · ' + w.note" (click)="where.set(w.id)">
                @if (w.isInstance) { <orr-icon name="cloud" size="xs" /> }
                <orr-dot [state]="w.hasRepo ? 'done' : 'idle'" size="sm" />{{ w.label }}
              </button>
            } @empty {
              <span class="o-hint">No machine is online. Start <code>orrery node up</code> on one, or create an instance.</span>
            }
          </div>
          <span class="o-hint">{{ envNote() }}</span>
          @if (noProvider(); as name) {
            <div class="o-banner o-banner--attn ns-noprov" role="alert"><orr-icon name="alert" size="sm" /><span class="o-banner__body"><b>{{ name }} has no provider yet.</b> The session starts, but cannot answer until one is set: type <code>/providers</code> in it, or set one in Cloud.</span><kj-button kjVariant="outline" kjSize="sm" (click)="toProviders()">Set up a provider</kj-button></div>
          }
        </div>
        <div class="o-field">
          <span class="o-label">Agent</span>
          <orr-seg class="ns-seg" label="Agent" [options]="agentOptions()" [value]="agent()" (valueChange)="agent.set($event)" />
        </div>
        <div class="o-field">
          <span class="o-label">Profile</span>
          <orr-seg class="ns-seg" label="Profile" [options]="profileOptions()" [value]="profile()" (valueChange)="profile.set($event)" />
        </div>
        <ng-container [ngTemplateOutlet]="message" />
        <button orrDialogFoot type="button" class="o-btn o-btn--default o-btn--tap o-btn--block" [disabled]="!canStart()" [attr.aria-busy]="busy() || null" (click)="start()">Start session</button>
      </orr-sheet-shell>
    } @else {
      <orr-dialog-shell heading="New session" sub="Pick a repo, then where it runs. Visible on every screen you open." icon="plus" size="md" (closed)="ui.closeNewSession()">
        <div class="ns-grid">
          <div class="o-field">
            <label class="o-label" for="ns-repo">Repository</label>
            <input
              kjInput
              id="ns-repo"
              class="o-input"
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
              <span class="o-hint">A git URL is cloned on the machine; a path is used where it is.</span>
            }
          </div>
          <div class="o-field">
            <label class="o-label" id="ns-agent-l">Agent</label>
            <kj-select aria-labelledby="ns-agent-l" [value]="agent()" (valueChange)="agent.set($any($event))">
              @for (a of agentChoices(); track a) {
                <kj-option [value]="a" [kjLabel]="a">{{ a }}</kj-option>
              }
            </kj-select>
          </div>
        </div>

        <div class="o-field">
          <span class="o-label">Run on</span>
          <orr-choices class="ns-choices" label="Run on" [value]="where()" (valueChange)="where.set($any($event))">
            @for (w of whereChoices(); track w.id) {
              <orr-choice [value]="w.id">
                @if (w.isInstance) { <orr-icon name="cloud" color="var(--ui-ink)" /> }
                @if (w.hasRepo) { <orr-dot state="done" size="sm" label="repo already there" /> }
                <span class="o-choice__text">
                  <b class="o-choice__title">{{ w.label }}</b>
                  <span class="o-choice__sub">{{ w.sub }} · {{ w.note }}</span>
                </span>
              </orr-choice>
            } @empty {
              <span class="o-hint">No machine is online. Start <code>orrery node up</code> on one, or create an instance.</span>
            }
          </orr-choices>
          <span class="o-hint">{{ envNote() }}</span>
          @if (noProvider(); as name) {
            <div class="o-banner o-banner--attn ns-noprov" role="alert"><orr-icon name="alert" size="sm" /><span class="o-banner__body"><b>{{ name }} has no provider yet.</b> The session starts, but cannot answer until one is set: type <code>/providers</code> in it, or set one in Cloud.</span><kj-button kjVariant="outline" kjSize="sm" (click)="toProviders()">Set up a provider</kj-button></div>
          }
        </div>

        <div class="ns-grid">
          <div class="o-field">
            <label class="o-label" for="ns-branch">Branch <span class="faint">· optional</span></label>
            <input kjInput id="ns-branch" class="o-input o-input--mono" autocomplete="off" spellcheck="false" placeholder="the repo's default" [value]="branch()" (input)="branch.set($any($event.target).value)" />
          </div>
          <div class="o-field">
            <label class="o-label" id="ns-profile-l">Profile</label>
            <kj-select aria-labelledby="ns-profile-l" [value]="profile()" (valueChange)="profile.set($any($event))">
              @for (p of profileChoices(); track p) {
                <kj-option [value]="p" [kjLabel]="p">{{ p }}</kj-option>
              }
            </kj-select>
          </div>
        </div>
        <ng-container [ngTemplateOutlet]="message" />

        <span orrDialogFoot class="meta ns-hint"><orr-kbd keys="Ctrl Enter" [inline]="true" /> start</span>
        <kj-button orrDialogFoot kjVariant="outline" (click)="close()">Cancel</kj-button>
        <kj-button orrDialogFoot kjVariant="default" [kjDisabled]="!canStart()" [kjLoading]="busy()" (click)="start()"><orr-icon name="play" size="sm" />Start session</kj-button>
      </orr-dialog-shell>
    }
  `,
})
export class NewSessionDialogComponent {
  private readonly store = inject(CloudStore);
  protected readonly ui = inject(UiStore);
  private readonly api = inject(CloudApi);
  private readonly toasts = inject(Toasts);
  private readonly router = inject(Router);
  private readonly ref = inject(KjDialogRef, { optional: true });
  private readonly sheetRef = inject(KjSheetRef, { optional: true });
  protected readonly layout = inject(LayoutService);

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
  protected readonly profile = signal<string>(DEFAULT_PROFILE);
  protected readonly prompt = signal<string>("");
  protected readonly branch = signal<string>("");
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected readonly agentChoices = computed(() => agents(keyMap(this.store.userConfig())).map((a) => a.name));
  protected readonly agentOptions = computed(() => this.agentChoices().map((a) => ({ value: a, label: a })));
  protected readonly profileChoices = computed(() => profiles(keyMap(this.store.userConfig())));
  protected readonly profileOptions = computed(() => this.profileChoices().map((p) => ({ value: p, label: p })));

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

  /** The chosen machine's name when it has no provider in effect (platform decision 0012 §7), else null. */
  protected readonly noProvider = computed(() => {
    const id = this.where();
    const m = this.store.machinesRaw().find((x) => x.id === id);
    if (!m) return null;
    const layer = this.store.machineConfigs()[id];
    // Not loaded yet, and the node did not say: no warning on a guess.
    if (m.provider === undefined && !layer) return null;
    return machineHasProvider(m, this.store.userConfig(), layer, this.store.changes()[id] ?? []) ? null : m.name;
  });

  protected toProviders(): void {
    const machine = this.where();
    this.close();
    void this.router.navigate(["/extensions"], { queryParams: { machine, tab: "providers" } });
  }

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
    this.sheetRef?.close();
    this.ui.closeNewSession();
  }

  /** `kouji-dev/orrery` → `orrery` (the phone's repo chips). */
  protected short(repo: string): string {
    return repo.split("/").pop() || repo;
  }

  async start(): Promise<void> {
    if (!this.canStart()) return;
    this.busy.set(true);
    this.error.set(null);
    const machine = this.where();
    try {
      const branch = this.branch().trim();
      const profile = this.profile();
      const started = await this.api.startSession({
        machine_id: machine,
        repo: this.repo().trim(),
        agent: this.agent(),
        prompt: this.prompt().trim(),
        ...(branch ? { branch } : {}),
        ...(profile !== DEFAULT_PROFILE ? { profile } : {}),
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
  private readonly sheets = inject(KjSheetService);
  private readonly layout = inject(LayoutService);

  constructor() {
    let ref: { close(): void; afterClosed$: { subscribe(f: () => void): unknown } } | null = null;
    effect(() => {
      const open = this.ui.newSession() !== null;
      untracked(() => {
        if (open && !ref) {
          ref = this.layout.phone() ? this.sheets.open(NewSessionDialogComponent, { ariaLabel: "New session" }) : this.dialog.open(NewSessionDialogComponent);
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
