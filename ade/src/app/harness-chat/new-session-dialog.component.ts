import { ChangeDetectionStrategy, Component, ElementRef, afterRenderEffect, effect, inject, untracked } from "@angular/core";
import { KjButtonComponent, KjDialogRef, KjSpinnerComponent } from "@kouji-ui/components";
import {
  OrrChoiceComponent,
  OrrChoicesComponent,
  OrrDialogFootDirective,
  OrrDialogShellComponent,
  OrrIconComponent,
  OrrKbdComponent,
  OrrSegComponent,
  OrrSpinnerComponent,
} from "@orrery/ui";

import { LOCAL, NewSessionFlow, type NewSessionStep, REASONING_LEVELS } from "./new-session-flow";

const STEP_LABEL: Record<NewSessionStep, string> = { machine: "Machine", repo: "Repository", provider: "Provider", prompt: "First message" };

/**
 * Agent mode's New session dialog (platform plan 09 B): machine → repository
 * → provider (this machine, until it has one) → first message. Opened over
 * Agent mode and never leaves it: the session it starts opens in Agent mode's
 * chat. Enter goes on, Esc closes, each step focuses its first field.
 */
@Component({
  selector: "app-new-session-dialog",
  changeDetection: ChangeDetectionStrategy.OnPush,
  providers: [NewSessionFlow],
  imports: [
    OrrSpinnerComponent,
    OrrDialogShellComponent,
    OrrDialogFootDirective,
    OrrChoicesComponent,
    OrrChoiceComponent,
    OrrIconComponent,
    OrrKbdComponent,
    OrrSegComponent,
    KjButtonComponent,
    KjSpinnerComponent,
  ],
  host: { "data-testid": "new-session-dialog", "(keydown)": "onKey($event)" },
  template: `
    <orr-dialog-shell heading="New session" icon="plus" size="md" [sub]="sub()">
      <ol class="ns-steps" aria-label="Steps">
        @for (s of f.steps(); track s; let i = $index) {
          <li [attr.aria-current]="s === f.step() ? 'step' : null" [attr.data-done]="i < stepIndex() ? '' : null">{{ i + 1 }} · {{ label[s] }}</li>
        }
      </ol>

      <div class="ns-body" data-testid="ns-step" [attr.data-step]="f.step()">
        @switch (f.step()) {
          @case ("machine") {
            <span class="o-label">Where it runs</span>
            <orr-choices label="Where it runs" [columns]="1" [value]="f.machine()" (valueChange)="f.pickMachine($any($event))">
              @for (m of f.machines(); track m.id) {
                <orr-choice [value]="m.id" [disabled]="!!m.off" [attr.title]="m.off" data-testid="ns-machine">
                  <orr-icon [name]="m.icon" size="sm" />
                  <span class="o-choice__text"><span class="o-choice__title">{{ m.name }}</span><span class="o-choice__sub">{{ m.sub }}</span></span>
                </orr-choice>
              }
            </orr-choices>
            @if (f.machinesLoading()) {
              <p class="o-hint ns-wait" aria-live="polite"><orr-spinner size="sm" /> Looking for your other machines…</p>
            } @else if (f.machinesNote(); as n) {
              <p class="o-hint" data-testid="ns-machines-note">{{ n }}</p>
            }
            @if (f.missing(); as why) {
              <p class="ns-error" role="alert" data-testid="ns-missing">The Orrery Harness is not installed on this machine ({{ why }}).</p>
            }
          }
          @case ("repo") {
            <span class="o-label">Repository on {{ f.machineName() }}</span>
            <orr-choices label="Repository" [columns]="1" [value]="f.repo()" (valueChange)="f.pickRepo($any($event))">
              @for (r of f.repoOptions(); track r.value) {
                <orr-choice [value]="r.value" data-testid="ns-repo">
                  <orr-icon [name]="r.value ? 'repo' : 'folder'" size="sm" />
                  <span class="o-choice__text"><span class="o-choice__title">{{ r.label }}</span><span class="o-choice__sub">{{ r.sub }}</span></span>
                </orr-choice>
              }
            </orr-choices>
            @if (f.isLocal()) {
              <div><kj-button kjVariant="outline" kjSize="sm" data-testid="ns-browse" (click)="f.browse()"><orr-icon name="folderOpen" size="sm" />Browse folder…</kj-button></div>
            } @else {
              <label class="o-field">
                <span class="o-label">Or a git URL</span>
                <input class="o-input" data-testid="ns-git-url" placeholder="https://github.com/you/repo.git" [value]="f.gitUrl()" (input)="f.gitUrl.set($any($event.target).value)" />
              </label>
            }
          }
          @case ("provider") {
            @if (f.providersLoading()) {
              <p class="o-hint ns-wait" aria-live="polite"><orr-spinner size="sm" /> Reading this machine's providers (<code>orrery providers</code>)…</p>
            } @else if (f.providersError(); as e) {
              <p class="ns-error" role="alert">{{ e }}</p>
            } @else if (!f.kinds().length) {
              <p class="ns-error" role="alert" data-testid="ns-no-kinds">This Orrery Harness has no provider installed. Point Settings → <code>harness.bin</code> at a release build, or install one with <code>orrery install &lt;source&gt;</code> (from a checkout: <code>cargo xtask dev-extensions --shipped</code>).</p>
            } @else {
              <p class="o-hint">This machine has no provider yet. It is saved to your user config (<code>~/.orrery/config.toml</code>): the same keys <code>orrery providers add</code> writes.</p>
              <span class="o-label">Provider</span>
              <orr-choices label="Provider" [columns]="2" [value]="f.kind()" (valueChange)="f.kind.set($any($event))">
                @for (k of f.kinds(); track k.id) {
                  <orr-choice [value]="k.id" data-testid="ns-kind">
                    <span class="o-choice__text"><span class="o-choice__title">{{ k.label }}</span><span class="o-choice__sub">{{ k.id }}</span></span>
                  </orr-choice>
                }
              </orr-choices>
              @if (f.picked(); as k) {
                @if (f.endpoint(); as ep) {
                  <label class="o-field">
                    <span class="o-label">Endpoint{{ ep === 'optional' ? ' (optional)' : '' }} <code class="ns-key">baseUrl</code></span>
                    <input class="o-input o-input--mono" data-testid="ns-base-url" [placeholder]="f.endpointPlaceholder()" [value]="f.baseUrl()" (input)="f.baseUrl.set($any($event.target).value)" />
                  </label>
                }
                @if (f.needsKey()) {
                  <label class="o-field">
                    <span class="o-label">API key <code class="ns-key">apiKey</code></span>
                    <input class="o-input o-input--mono" type="password" autocomplete="off" data-testid="ns-key" [placeholder]="f.keyPlaceholder()" [value]="f.apiKey()" (input)="f.apiKey.set($any($event.target).value)" />
                    <small class="o-hint">A <code>$VAR</code> keeps the key out of the file: it holds only the variable's name.</small>
                  </label>
                }
                <label class="o-field">
                  <span class="o-label">Model <code class="ns-key">model</code></span>
                  <input class="o-input o-input--mono" data-testid="ns-model" [placeholder]="f.modelPlaceholder()" [value]="f.model()" (input)="f.model.set($any($event.target).value)" />
                </label>
                @if (f.hasReasoning()) {
                  <div class="o-field">
                    <span class="o-label">Reasoning <code class="ns-key">reasoning</code></span>
                    <orr-seg label="Reasoning" [options]="reasoningOptions" [value]="f.reasoning()" (valueChange)="f.reasoning.set($any($event))" />
                  </div>
                }
              }
              @if (f.providerError(); as e) {
                <p class="ns-error" role="alert" data-testid="ns-provider-error">{{ e }}</p>
                @if (f.canSaveUnchecked()) {
                  <div><kj-button kjVariant="outline" kjSize="sm" data-testid="ns-save-unchecked" (click)="saveUnchecked()">Save without checking</kj-button></div>
                }
              }
            }
          }
          @case ("prompt") {
            <dl class="ns-sum">
              <dt>Machine</dt><dd>{{ f.machineName() }}</dd>
              <dt>Repository</dt><dd class="ns-mono">{{ f.repoAsk() || "the node's workspace" }}</dd>
              @if (f.providerLine(); as p) { <dt>Provider</dt><dd class="ns-mono" data-testid="ns-provider-line">{{ p }}</dd> }
            </dl>
            @if (f.saved(); as s) {
              <p class="o-hint" data-testid="ns-saved">Saved to <code>{{ s.file }}</code>: <code>providers.default = "{{ s.default }}"</code>.</p>
            }
            @if (f.remoteProviderNote(); as note) {
              <p class="o-hint ns-remote" data-testid="ns-remote-providers" [attr.role]="f.remoteProvider() === false ? 'alert' : null">
                {{ note }}
                @if (f.cloudLink(); as link) {
                  <kj-button kjVariant="ghost" kjSize="sm" data-testid="ns-open-cloud" (click)="f.openAgentDefaults()"><orr-icon name="globe" size="sm" />{{ link.label }}</kj-button>
                }
              </p>
            }
            <label class="o-field">
              <span class="o-label">First message (optional)</span>
              <textarea class="o-input ns-prompt" rows="4" data-testid="ns-prompt" placeholder="What should the agent do?" [value]="f.prompt()" (input)="f.prompt.set($any($event.target).value)"></textarea>
            </label>
            @if (f.startError(); as e) {
              <p class="ns-error" role="alert" data-testid="ns-start-error">{{ e }}</p>
            }
          }
        }
      </div>

      <span orrDialogFoot class="ns-hint"><orr-kbd keys="Enter" /> {{ f.step() === 'prompt' ? 'start' : 'next' }} · <orr-kbd keys="Esc" /> close</span>
      @if (stepIndex() > 0) {
        <kj-button orrDialogFoot kjVariant="ghost" data-testid="ns-back" (click)="f.back()">Back</kj-button>
      }
      <kj-button orrDialogFoot data-testid="ns-next" [kjDisabled]="!f.canAdvance() || f.saving() || f.starting()" (click)="f.advance()">
        @if (f.saving() || f.starting()) { <kj-spinner kjSize="sm" /> }
        {{ nextLabel() }}
      </kj-button>
    </orr-dialog-shell>
  `,
  styles: [
    `
      .ns-steps { display: flex; gap: var(--sp-5); margin: 0 0 var(--sp-5); padding: 0; list-style: none; color: var(--ink-4); font-size: var(--fs-badge); }
      .ns-steps li[aria-current="step"] { color: var(--ink); font-weight: var(--fw-medium); }
      .ns-steps li[data-done] { color: var(--ink-3); }
      .ns-body { display: flex; flex-direction: column; gap: var(--sp-5); min-height: round(calc(220px * var(--density)), 1px); }
      .ns-wait { display: flex; gap: var(--sp-3); align-items: center; margin: 0; }
      .ns-error { color: var(--sem-del); margin: 0; overflow-wrap: anywhere; }
      .ns-key { color: var(--ink-4); font-size: var(--fs-micro); margin-left: var(--sp-2); }
      .ns-sum { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: var(--sp-2) var(--sp-6); margin: 0; color: var(--ink-3); font-size: var(--fs-meta); }
      .ns-sum dd { margin: 0; color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .ns-mono { font-family: var(--font-mono); }
      .ns-remote { display: flex; align-items: center; flex-wrap: wrap; gap: var(--sp-3); margin: 0; }
      .ns-prompt { resize: vertical; min-height: round(calc(84px * var(--density)), 1px); font: inherit; }
      .ns-hint { margin-right: auto; color: var(--ink-4); font-size: var(--fs-badge); display: inline-flex; align-items: center; gap: var(--sp-2); }
    `,
  ],
})
export class NewSessionDialogComponent {
  readonly f = inject(NewSessionFlow);
  private readonly ref = inject(KjDialogRef, { optional: true });
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  readonly label = STEP_LABEL;
  readonly reasoningOptions = [{ value: "", label: "default" }, ...REASONING_LEVELS.map((l) => ({ value: l, label: l }))];

  constructor() {
    void this.f.load();
    // Each step: its first field has the focus as soon as it is drawn, so a quick second Enter
    // still lands in the dialog. The first step waits a frame for kouji's focus trap, which takes
    // the first tabbable when the dialog opens.
    let opening = true;
    afterRenderEffect(() => {
      this.f.step();
      untracked(() => {
        if (!opening) return this.focusFirst();
        opening = false;
        requestAnimationFrame(() => this.focusFirst());
      });
    });
    // Started: the dialog closes; the session opens in Agent mode's chat (the flow selects it).
    effect(() => {
      if (this.f.started()) untracked(() => this.ref?.close());
    });
  }

  stepIndex(): number {
    return this.f.steps().indexOf(this.f.step());
  }

  sub(): string {
    return this.f.machine() === LOCAL ? "An Orrery harness session, opened here in Agent mode" : `On ${this.f.machineName()}, through the relay`;
  }

  nextLabel(): string {
    const s = this.f.step();
    if (s === "prompt") return this.f.starting() ? "Starting…" : "Start session";
    if (s === "provider" && !this.f.saved()) return this.f.saving() ? "Saving…" : "Save and continue";
    return "Next";
  }

  saveUnchecked(): void {
    void this.f.saveProvider(false).then((ok) => {
      if (ok) void this.f.advance();
    });
  }

  /** Enter goes on (Shift+Enter is a new line in the first message); a focused button keeps its own Enter. */
  onKey(e: KeyboardEvent): void {
    if (e.key !== "Enter" || e.shiftKey || e.isComposing) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest("button, kj-button, kj-select, orr-seg, [role=tab], [role=listbox]")) return;
    e.preventDefault();
    void this.f.advance();
  }

  private focusFirst(): void {
    const body = this.host.querySelector<HTMLElement>("[data-testid=ns-step]");
    if (!body) return;
    const target =
      body.querySelector<HTMLElement>(".o-choice[tabindex='0']") ??
      body.querySelector<HTMLElement>("textarea, input:not([disabled])") ??
      body.querySelector<HTMLElement>("button:not([disabled])");
    target?.focus();
  }
}
