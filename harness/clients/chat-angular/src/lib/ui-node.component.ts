/**
 * `orrery-ui-node`: one node of the UI document the host declares (harness
 * decision 0002), wherever it sits — the thread, the dock, the overlay, the
 * footer. The Tier 1 elements that arrive as `element` nodes (`trust`,
 * `toast`, `retry`, `update`, `exit`, `notify`, `mode`) are drawn from their
 * `@getorrery/cells` view models, the same props the terminal clients draw.
 *
 * A choice goes back as `ui.intent { node, action, value }` — `choose` with
 * the option's index for an element, the list's own action with the item's
 * value — exactly as the terminal clients send it.
 */

import { ChangeDetectionStrategy, Component, DestroyRef, computed, effect, inject, input, output, signal } from "@angular/core";
import { KjButtonComponent, KjKbdComponent, KjProgressBarComponent, KjToastComponent } from "@kouji-ui/components";
import { el, from } from "@getorrery/cells";
import { choosingLine } from "@getorrery/client";
import type { Node, UiDoc } from "@getorrery/protocol";

import { OrreryComponentComponent } from "./catalog.component";
import { OrreryExtensionsComponent } from "./extensions.component";
import { OWN_CONN, OrrerySurfaceComponent } from "./surface.component";
import { TIER1_ELEMENTS } from "./tier1";

/** An action on a node, for `ChatConnection.uiIntent`. */
export interface UiAction {
  node: string;
  action: string;
  value: unknown;
}

const MODE_LABEL: Record<string, string> = { default: "default", accept: "accept edits", plan: "plan", bypass: "bypass permissions" };
const MODES = ["default", "accept", "plan", "bypass"];

/** One of the host's notices (decision 0083 §2). */
export interface Notice {
  id: string;
  level: "info" | "warn" | "error";
  text: string;
  source: string;
}

/** How long a notice shows before this client lets it go; an error stays longer. */
const NOTICE_MS = 8_000;
const NOTICE_ERROR_MS = 20_000;

function isNotice(t: unknown): t is Notice {
  const n = t as Partial<Notice> | null;
  return !!n && typeof n.id === "string" && typeof n.level === "string" && typeof n.text === "string";
}

@Component({
  selector: "orrery-ui-node",
  standalone: true,
  imports: [OrrerySurfaceComponent, OrreryComponentComponent, OrreryExtensionsComponent, KjButtonComponent, KjKbdComponent, KjProgressBarComponent, KjToastComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    "[attr.data-type]": "node()?.type ?? null",
    "[attr.data-el]": "elName()",
  },
  template: `
    @if (node(); as n) {
      @switch (n.type) {
        @case ("surface") {
          <orrery-surface [surface]="surfaceOf(n)" (intent)="intent.emit($event)" />
        }
        @case ("component") {
          <!-- a catalog structure bound to its data, inline under its owner (plan 42 W4.2) -->
          <orrery-component [doc]="doc()" [id]="id()" [owner]="true" (act)="act$.emit($event)" />
        }
        @case ("list") {
          <div class="list" role="listbox" [attr.aria-label]="listTitle(n)">
            @for (it of listItems(n); track it.value) {
              <button type="button" role="option" class="row" [disabled]="it.disabled || !listAction(n)" [attr.aria-selected]="it.value === listSelected(n)" (click)="act(listAction(n), it.value)">
                <span class="label">{{ it.label }}</span>
                @if (it.detail) {
                  <span class="detail">{{ it.detail }}</span>
                }
              </button>
            } @empty {
              <div class="muted">nothing to choose</div>
            }
          </div>
        }
        @case ("button") {
          <kj-button kjVariant="default" kjSize="sm" (click)="act(buttonAction(n), null)">{{ buttonLabel(n) }}</kj-button>
        }
        @case ("command") {
          <div class="command">
            <div class="line"><span class="prompt">$</span> {{ commandLine(n) }}<span class="exit">{{ commandExit(n) }}</span></div>
            @if (commandOutput(n); as out) {
              <pre class="out">{{ out }}</pre>
            }
          </div>
        }
        @case ("collapsible") {
          <details class="coll" [open]="collOpen(n)">
            <summary>{{ collTitle(n) }}</summary>
            @for (c of n.children ?? []; track c) {
              <orrery-ui-node [doc]="doc()" [id]="c" (act)="act$.emit($event)" (intent)="intent.emit($event)" />
            }
          </details>
        }
        @case ("element") {
          @if (choosing(); as line) {
            <!-- a picker another connection opened (decision 0058 §5): drawn, read-only -->
            <div class="choosing" role="status">{{ line }}</div>
          }
          @switch (elName()) {
            @case ("firstrun") {
              <!-- L2·28 on an empty thread: a suggestion goes into the composer, as 1-3 do in the terminal. -->
              <section class="welcome" aria-label="Start the session">
                <div class="w-title">What should the agent do?</div>
                @if (p()["state"] === "scanning") {
                  <div class="muted">Reading the repo for suggestions…</div>
                } @else if (p()["state"] === "empty") {
                  <div class="muted">This folder is empty. Ask for a new project, or type <code>/</code> for commands.</div>
                } @else {
                  <div class="muted">Pick a start, or type your own below. <code>/</code> for commands.</div>
                  @if (suggestions().length > 0) {
                    <div class="sugs">
                      @for (s of suggestions(); track $index) {
                        <button type="button" class="sug" [attr.aria-label]="'Use: ' + s" (click)="fill.emit(s)">
                          <span class="sug-n">{{ $index + 1 }}</span><span class="sug-t">{{ s }}</span>
                        </button>
                      }
                    </div>
                  }
                }
                @if (p()["warn"]) {
                  <div class="warn">▲ {{ p()["warn"] }}</div>
                }
                @if (hintRuns().length > 0) {
                  <div class="muted w-hint">@for (r of hintRuns(); track $index) {@if (r[1] === "") {<code>{{ r[0] }}</code>} @else {{{ r[0] }}}}</div>
                }
              </section>
            }
            @case ("oauth") {
              <!-- L2·24: a login the person runs themselves; the command is the large thing. -->
              @if (p()["command"]) {
                <section class="card signin" [attr.data-state]="p()['state'] ?? 'waiting'" aria-label="Sign in">
                  <div class="title">{{ p()["title"] }}@if (p()["step"]) {<span class="muted signin-step"> {{ p()["step"] }}</span>}</div>
                  @if (p()["state"] === "approved") {
                    <div>✓ {{ p()["note"] }}</div>
                  } @else if (p()["state"] === "error") {
                    <div>✕ {{ p()["note"] }}</div>
                  }
                  @for (l of signInLead(); track $index) {
                    <p class="muted">{{ l }}</p>
                  }
                  @if (p()["state"] !== "approved" && p()["state"] !== "error") {
                    <p class="muted">Run this in any terminal, then come back:</p>
                    <code class="signin-command">{{ p()["command"] }}</code>
                    <div class="muted" role="status">{{ p()["note"] }}</div>
                  }
                  @if (p()["warn"]) {
                    <div class="warn">▲ {{ p()["warn"] }}</div>
                  }
                  @if (p()["foot"]) {
                    <p class="muted">{{ p()["foot"] }}</p>
                  }
                </section>
              }
            }
            @case ("trust") {
              <section class="card trust" aria-label="Trust this folder">
                <div class="title"><span class="warn">▲</span> Do you trust the files in this folder?</div>
                <div class="path">{{ p()["path"] }}</div>
                <p class="muted">{{ trustFound() }}</p>
                @for (f of trustLines(); track $index) {
                  <div class="mono">{{ f }}</div>
                }
                @if (p()["error"]) {
                  <div class="err">✗ {{ p()["error"] }}</div>
                }
                <div class="opts">
                  @for (o of trustOptions(); track $index) {
                    <kj-button [kjVariant]="$index === 0 ? 'default' : $index === trustOptions().length - 1 ? 'destructive' : 'outline'" kjSize="sm" [kjDisabled]="(!!p()['error'] && $index === 0) || choosing() !== null" (click)="choose($index)">{{ $index + 1 }}. {{ o }}</kj-button>
                  }
                </div>
              </section>
            }
            @case ("toast") {
              @if (notices().length > 0) {
                <!-- the host's notices (decision 0083 §2): \`<source> · <text>\`, newest first; × dismisses, the client's clock expires -->
                <div class="toasts notices">
                  @for (t of notices(); track t.id) {
                    <kj-toast class="notice" [variant]="t.level === 'error' ? 'destructive' : t.level === 'warn' ? 'warning' : 'default'" [attr.data-level]="t.level" [attr.data-id]="t.id">
                      <span class="g" aria-hidden="true">{{ t.level === "error" ? "✗" : t.level === "warn" ? "!" : "i" }}</span>
                      <span class="src">{{ t.source }}</span><span class="muted"> · </span><span class="ntext">{{ t.text }}</span>
                      <kj-button kjVariant="ghost" kjSize="xs" [kjAriaLabel]="'Dismiss: ' + t.text" (click)="dismiss(t.id)">×</kj-button>
                    </kj-toast>
                  }
                </div>
              }
              <div class="toasts" role="status">
                @for (t of toasts(); track $index) {
                  <div class="toast" [attr.data-kind]="t.kind"><span class="g">{{ t.kind === "info" ? "i" : t.kind === "warning" ? "▲" : "✓" }}</span>{{ t.text }}</div>
                }
              </div>
            }
            @case ("retry") {
              <div class="retry" role="status" [attr.data-state]="p()['state'] ?? 'waiting'">
                @if ((p()["state"] ?? "waiting") === "waiting") {
                  <span class="warn">▲</span> {{ p()["text"] }} <b>{{ p()["countdown"] }}</b>
                  <kj-progress-bar kjSize="xs" kjVariant="warning" [kjValue]="num('left')" [kjMax]="10" kjAriaLabel="Time until the retry" />
                  <kj-button kjVariant="outline" kjSize="sm" (click)="act('retry', null)">Retry now</kj-button>
                } @else if (p()["state"] === "retrying") {
                  <span class="live"></span> {{ p()["text"] }}
                } @else {
                  <span class="err">✗ {{ p()["text"] }}</span>
                }
              </div>
            }
            @case ("update") {
              <div class="update" [attr.data-state]="p()['state'] ?? 'available'">
                @switch (p()["state"] ?? "available") {
                  @case ("installing") { ↑ installing {{ p()["latest"] }} <kj-progress-bar kjSize="xs" [kjValue]="num('progress')" [kjMax]="100" kjAriaLabel="Installing the update" /> }
                  @case ("failed") { <span class="err">✗ {{ p()["error"] }}</span> }
                  @case ("managed") { ↑ {{ p()["latest"] }} available · updates are managed by your org }
                  @case ("done") { <span class="ok">✓</span> updated to {{ p()["latest"] }} · restart to apply }
                  @default { ↑ orrery {{ p()["latest"] }} available <span class="muted">(you have {{ p()["current"] }})</span> }
                }
              </div>
            }
            @case ("exit") {
              <section class="card exit" aria-label="Session ended">
                <div class="title">orrery <span class="muted">· {{ p()["harness"] ?? "" }} · session ended</span></div>
                @for (r of exitRows(); track $index) {
                  <div class="kv"><span class="muted">{{ r[0] }}</span><span>{{ r[1] }}</span></div>
                }
                @if (p()["error"]) {
                  <div class="err">✗ {{ p()["error"] }}</div>
                } @else if (p()["resume"]) {
                  <div class="kv"><span class="muted">resume</span><code>{{ p()["resume"] }}</code></div>
                }
              </section>
            }
            @case ("models") {
              <!-- \`/model\` (element L2·20): one group per provider, its models by name; a choice is the row's index across groups. -->
              <div class="models" role="listbox" aria-label="Models" (keydown)="moveRow($event)">
                @for (g of modelGroups(); track g.provider) {
                  <div class="mgroup">
                    <div class="mhead"><b>{{ g.provider }}</b> <span [class]="g.attention ? 'warn' : 'muted'">{{ g.status }}</span></div>
                    @if (g.empty) {
                      <div class="muted mempty">{{ g.provider }} lists no models</div>
                    }
                    @for (r of g.rows; track r.index) {
                      <button type="button" role="option" class="row" [disabled]="r.blocked || choosing() !== null" [attr.aria-selected]="r.index === modelsSelected()" (click)="choose(r.index)">
                        <span class="label">{{ r.id }}</span>
                        @if (r.price) {
                          <span class="detail mprice">{{ r.price }}</span>
                        }
                        @if (r.note) {
                          <span class="detail" [class.ok]="r.note === 'in use'">{{ r.note }}</span>
                        }
                      </button>
                    }
                  </div>
                } @empty {
                  <div class="muted">no providers set up · /providers to add one</div>
                }
              </div>
            }
            @case ("compact") {
              <!-- The marker (element L2·21, board ADE-18 §07): the original turns stay above it. -->
              <div class="marker" [attr.data-state]="compact().state ?? 'done'">
                @switch (compact().state ?? "done") {
                  @case ("running") {
                    <div class="mline" role="status"><span class="live"></span> <span class="muted">{{ compact().busy }}</span></div>
                  }
                  @case ("failed") {
                    <div class="err">✗ {{ compact().who ?? "compaction failed" }}</div>
                    <div class="muted">{{ compact().note }}</div>
                  }
                  @default {
                    <button type="button" class="mfold" [attr.aria-expanded]="open()" (click)="fold.emit()"><span aria-hidden="true">{{ open() ? "▾" : "▸" }}</span> {{ compactLine() }}</button>
                    @if (open()) {
                      <div class="msum">{{ compact().summary }}</div>
                    }
                    @for (d of compact().lines ?? []; track d.label) {
                      <div class="kv"><span class="muted">{{ d.label }}</span><span>{{ d.text }}</span></div>
                    }
                  }
                }
              </div>
            }
            @case ("context") {
              <!-- \`/context\` (element L2·18, board ADE-18 §07): each part named and sized, so no colour carries it alone. -->
              <section class="card" aria-label="Context">
                <div class="title">Context <span class="muted">{{ context().title }}</span></div>
                @if (context().state === "loading") {
                  <div class="muted" role="status">counting tokens…</div>
                } @else if (context().state === "error") {
                  <div class="err">✗ {{ context().error }}</div>
                } @else {
                  @for (x of context().parts; track x.label) {
                    <div class="part"><span class="swatch" [attr.data-c]="x.class" aria-hidden="true"></span><span>{{ x.label }}</span><span class="muted">{{ x.k.toFixed(1) }}k</span></div>
                  }
                  @for (d of context().details ?? []; track d.label) {
                    <div class="kv"><span class="muted">{{ d.label }}</span><span>{{ d.text }}</span></div>
                  }
                }
              </section>
            }
            @case ("skills") {
              <!-- \`/skills\` (element L2·26): the word at the right says what the model has of each. -->
              <div class="list" role="listbox" aria-label="Skills">
                @for (s of skills().items ?? []; track s.name) {
                  <button type="button" role="option" class="row skill" [disabled]="choosing() !== null" [attr.aria-selected]="$index === (skills().selected ?? 0)" (click)="choose($index)">
                    <span class="label">{{ s.name }}</span>
                    <span class="detail">{{ s.version }}</span>
                    <span class="detail" [class.ok]="s.state === 'loaded'">{{ s.state }}</span>
                  </button>
                } @empty {
                  <div class="muted mempty">no skills installed</div>
                }
                @if (skills().error) {
                  <div class="err mempty">✗ {{ skills().error }}</div>
                }
                @if (skills().note) {
                  <div class="muted mempty">{{ skills().note }}</div>
                }
              </div>
            }
            @case ("extensions") {
              <!-- \`/extensions\` (decision 0100 §1, 0101 §3): the one list, its processes, one row's details -->
              <orrery-extensions [props]="p()" (act)="act($event.action, $event.value)" />
            }
            @case ("notify") {
              <div class="notify" role="status">
                <b>{{ p()["title"] }}</b>
                @if (p()["body"]) { <span class="muted"> · {{ p()["body"] }}</span> }
                @if (p()["off"]) { <span class="muted"> · notifications off</span> }
              </div>
            }
            @case ("mode") {
              <div class="mode" [attr.data-mode]="modeNow()">
                @if (p()["state"] === "error") {
                  <span class="err">✗ {{ p()["note"] }}</span>
                } @else if (p()["state"] === "locked") {
                  <span class="muted">{{ p()["note"] }}</span>
                } @else if (p()["state"] === "all") {
                  @for (m of modes; track m) {
                    <div><span class="badge">{{ modeLabel(m) }}</span></div>
                  }
                } @else {
                  mode → <span class="badge">{{ modeLabel(modeNow()) }}</span>
                  <span class="muted"> · next: {{ modeLabel(modeNext()) }}</span>
                  <kj-kbd kjSize="sm">shift+tab</kj-kbd>
                }
              </div>
            }
            @default {
              <!-- A Tier 2 element (decision 0042 open question): drawn as its name and props, never dropped silently. -->
              <div class="tier2" [attr.data-el]="elName()">
                <span class="muted">{{ elName() }}</span>
                @if (choices() !== null) {
                  <div class="opts">
                    @for (i of range(choices()!); track i) {
                      <kj-button kjVariant="outline" kjSize="sm" [kjDisabled]="choosing() !== null" (click)="choose(i)">{{ i + 1 }}</kj-button>
                    }
                  </div>
                }
              </div>
            }
          }
        }
        @case ("status") {
          <div class="status" [attr.data-state]="statusState(n)">{{ statusTitle(n) }}</div>
        }
        @default {
          @for (c of n.children ?? []; track c) {
            <orrery-ui-node [doc]="doc()" [id]="c" (act)="act$.emit($event)" (intent)="intent.emit($event)" />
          }
        }
      }
    }
  `,
  styles: [
    `
      :host { display: block; font-size: 13px; }
      .muted { color: var(--ink-3); }
      .warn { color: var(--sem-attn); }
      .err { color: var(--sem-del); }
      .ok { color: var(--sem-add); }
      .mono, code { font: 12px var(--font-mono); }
      .card { border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel); padding: 12px; display: flex; flex-direction: column; gap: 8px; }
      .card.trust { border-color: color-mix(in oklch, var(--sem-attn), transparent 55%); }
      .title { font-weight: 500; }
      .path { font: 13px var(--font-mono); }
      p { margin: 0; }
      .opts { display: flex; flex-wrap: wrap; gap: 8px; }
      .list { display: flex; flex-direction: column; border: 1px solid var(--hair); border-radius: var(--r-md); overflow: hidden; }
      .row { all: unset; box-sizing: border-box; display: flex; flex-direction: column; gap: 2px; padding: 7px 11px; cursor: pointer; border-bottom: 1px solid var(--hair); }
      .row:last-child { border-bottom: 0; }
      .row:hover, .row:focus-visible, .row[aria-selected="true"] { background: color-mix(in oklch, var(--accent), transparent 88%); }
      .row:focus-visible { box-shadow: inset 0 0 0 2px var(--accent); }
      .row[disabled] { cursor: default; color: var(--ink-4); }
      .detail { font-size: 12px; color: var(--ink-3); }
      .command { font: 12px/18px var(--font-mono); background: var(--well); border: 1px solid var(--hair); border-radius: var(--r-sm); padding: 6px 10px; }
      .command .prompt { color: var(--ink-4); }
      .command .exit { float: right; color: var(--ink-4); }
      .out { margin: 4px 0 0; white-space: pre-wrap; color: var(--ink-2); }
      .coll summary { cursor: pointer; color: var(--ink-2); }
      .toasts { display: flex; flex-direction: column; align-items: flex-end; gap: 4px; }
      .toast { display: inline-flex; gap: 7px; padding: 4px 10px; border-radius: var(--r-pill); border: 1px solid var(--hair); background: var(--panel-2); font-size: 12px; }
      .toast .g { color: var(--sem-add); }
      .toast[data-kind="info"] .g { color: var(--sem-live); }
      .toast[data-kind="warning"] .g { color: var(--sem-attn); }
      .notices { align-items: stretch; }
      .notice { display: flex; align-items: center; gap: 7px; padding: 3px 4px 3px 10px; min-width: 0; border-radius: var(--r-sm); border: 1px solid var(--hair); background: var(--panel-2); color: var(--ink-2); font: 12px var(--font-mono); box-shadow: none; animation: none; }
      .notice .g { width: 10px; color: var(--sem-live); }
      .notice[data-level="warn"] { color: var(--sem-attn); }
      .notice[data-level="warn"] .g { color: var(--sem-attn); }
      .notice[data-level="error"] { color: var(--sem-del); }
      .notice[data-level="error"] .g { color: var(--sem-del); }
      .notice .src { color: var(--ink-3); }
      .notice .ntext { flex: 1 1 auto; min-width: 0; overflow-wrap: anywhere; }
      .retry, .update, .notify, .mode { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; font: 12px var(--font-mono); color: var(--ink-2); }
      .retry kj-progress-bar, .update kj-progress-bar { flex: 1 1 80px; }
      .live { width: 6px; height: 6px; border-radius: 50%; background: var(--sem-live); animation: oc-pulse 1.4s ease-in-out infinite; }
      .badge { padding: 1px 7px; border-radius: var(--r-pill); border: 1px solid color-mix(in oklch, var(--accent), transparent 55%); background: color-mix(in oklch, var(--accent), transparent 88%); color: var(--accent-ink); }
      .kv { display: grid; grid-template-columns: 90px minmax(0, 1fr); gap: 8px; font: 12px var(--font-mono); }
      .marker { display: flex; flex-direction: column; gap: 4px; padding: 4px 0; border-top: 1px solid var(--hair); font: 12px var(--font-mono); color: var(--ink-3); }
      .marker .mline { display: flex; align-items: center; gap: 8px; }
      .mfold { all: unset; cursor: pointer; }
      .mfold:focus-visible { box-shadow: 0 0 0 2px var(--accent); }
      .msum { padding-left: 12px; border-left: 1px solid var(--hair); font-style: italic; white-space: pre-wrap; }
      .part { display: grid; grid-template-columns: 12px minmax(0, 1fr) auto; align-items: center; gap: 8px; font: 12px var(--font-mono); }
      .swatch { width: 8px; height: 8px; border-radius: 2px; background: var(--ink-4); }
      .swatch[data-c="ac"] { background: var(--accent); }
      .swatch[data-c="ok"] { background: var(--sem-add); }
      .swatch[data-c="at"] { background: var(--sem-attn); }
      .swatch[data-c="lv"] { background: var(--sem-live); }
      .swatch[data-c="ch"] { background: var(--sem-change); }
      .swatch[data-c="d"] { background: var(--ink-3); }
      .swatch[data-c="i"] { background: var(--ink); }
      .row.skill { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 2fr) auto; align-items: center; gap: 8px; }
      .row.skill .detail.ok { color: var(--sem-add); }
      .models { display: flex; flex-direction: column; gap: 8px; }
      .mgroup { display: flex; flex-direction: column; border: 1px solid var(--hair); border-radius: var(--r-md); overflow: hidden; }
      .mhead { padding: 6px 11px; font: 12px var(--font-mono); border-bottom: 1px solid var(--hair); background: var(--panel-2); }
      .mempty { padding: 6px 11px; font-size: 12px; }
      .welcome { display: flex; flex-direction: column; gap: 8px; padding: 32px 0 8px; }
      .w-title { font-size: 16px; font-weight: 500; color: var(--ink); }
      .signin-command { display: block; width: fit-content; padding: 8px 12px; border: 1px solid var(--accent-ink); border-radius: 6px; font: 13px var(--font-mono); font-weight: 600; user-select: all; }
      .signin-step { font-weight: 400; }
      .welcome code { font: 12px var(--font-mono); }
      .sugs { display: flex; flex-direction: column; gap: 6px; margin-top: 6px; }
      .sug { all: unset; box-sizing: border-box; display: flex; align-items: baseline; gap: 10px; padding: 9px 12px; border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel); cursor: pointer; color: var(--ink-2); }
      .sug:hover { border-color: color-mix(in oklch, var(--accent), transparent 50%); color: var(--ink); }
      .sug:focus-visible { box-shadow: 0 0 0 2px var(--accent); }
      .sug-n { font: 12px var(--font-mono); color: var(--ink-4); }
      .sug-t { overflow-wrap: anywhere; }
      .tier2 { display: flex; flex-direction: column; gap: 6px; font: 12px var(--font-mono); }
      .status { font: 12px var(--font-mono); color: var(--ink-3); }
      .choosing { margin-bottom: 6px; font: 12px var(--font-mono); color: var(--ink-3); overflow-wrap: anywhere; }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
    `,
  ],
})
export class OrreryUiNodeComponent {
  /** A compaction marker's fold: the person's, kept in the transcript. */
  readonly open = input(false);
  /** The marker's line was clicked. */
  readonly fold = output<void>();
  readonly doc = input.required<UiDoc>();
  readonly id = input.required<string>();
  /** A choice made on this node or one under it. */
  readonly act$ = output<UiAction>({ alias: "act" });
  readonly intent = output<{ surface: string; value: unknown }>();
  /** Text for the composer, not sent: a welcome suggestion picked. */
  readonly fill = output<string>();

  protected readonly modes = MODES;
  /** L2·28's static line under the warning: runs of text and class; no class is the command. */
  protected readonly hintRuns = computed((): [string, string][] => {
    const h = this.p()["hint"];
    return Array.isArray(h) ? (h as [string, string][]) : [];
  });
  /** L2·24's paragraphs, for a login the person runs themselves. */
  protected readonly signInLead = computed((): string[] => {
    const l = this.p()["lead"];
    return Array.isArray(l) ? l.filter((x): x is string => typeof x === "string") : [];
  });
  protected readonly suggestions = computed(() => {
    const s = (this.p() as unknown as el.sessions.WelcomeView).suggestions;
    return Array.isArray(s) ? s.filter((x): x is string => typeof x === "string") : [];
  });
  protected readonly node = computed((): Node | undefined => this.doc().nodes[this.id()]);
  protected readonly elName = computed(() => {
    const n = this.node();
    return n?.type === "element" ? String((n as { el?: unknown }).el ?? "") : null;
  });
  /** The element's props (its `@getorrery/cells` view model). */
  protected readonly p = computed((): Record<string, unknown> => {
    const n = this.node() as { props?: unknown } | undefined;
    const props = n?.props;
    return props && typeof props === "object" && !Array.isArray(props) ? (props as Record<string, unknown>) : {};
  });
  protected readonly choices = computed(() => (this.elName() ? from.options(this.elName()!, this.p()) : null));
  protected readonly compact = computed(() => this.p() as unknown as el.context.CompactView);
  protected readonly context = computed(() => this.p() as unknown as el.context.ContextView);
  protected readonly skills = computed(() => this.p() as unknown as el.sessions.SkillsView);
  /** The marker's line: `history summarized · by you · 14 turns · 118k → 2.1k tok`. */
  protected readonly compactLine = computed(() => {
    const c = this.compact();
    return ["history summarized", c.who, c.stats].filter(Boolean).join(" · ");
  });
  /** `/model`'s groups, each model numbered by its place across groups (what `choose` sends). */
  protected readonly modelGroups = computed(() => {
    const groups = (this.p() as unknown as el.context.ModelsView).groups ?? [];
    let k = 0;
    return groups.map((g) => {
      const rows = (g.models ?? []).map((m) => ({ index: k++, id: m.id, note: m.note ?? null, price: m.price || null, blocked: m.blocked != null }));
      // The empty state: nothing to pick but the "add one" row.
      const empty = g.provider !== "+" && rows.every((r) => r.id.startsWith("+"));
      return { provider: g.provider, status: g.status, attention: g.attention === true, rows, empty };
    });
  });
  protected readonly modelsSelected = computed(() => {
    const s = this.p()["selected"];
    return typeof s === "number" ? s : 0;
  });
  private readonly own = inject(OWN_CONN, { optional: true });
  /** `"<client> is choosing…"` for an element another connection opened (decision 0058 §5): read-only, nothing sent. */
  protected readonly choosing = computed(() => (this.elName() !== null ? choosingLine(this.p()["requester"], this.own?.() ?? 0) : null));
  protected readonly tier1 = computed(() => this.elName() !== null && (TIER1_ELEMENTS as readonly string[]).includes(this.elName()!));

  protected readonly trustOptions = computed(() => {
    const o = (this.p() as unknown as el.sessions.TrustView).options ?? [];
    return o.length > 0 ? o : ["Yes, trust this folder", "Trust for this session only", "No, exit"];
  });
  protected readonly trustFound = computed(() => {
    const t = this.p() as unknown as el.sessions.TrustView;
    const files = t.files ?? [];
    const hooks = t.hooks ?? [];
    const mcp = t.mcp ?? [];
    const n = (k: number, one: string, many: string) => `${k} ${k === 1 ? one : many}`;
    if (files.length > 0) return `Orrery can read, edit and run files here. It found ${n(files.length, "file", "files")} that will load with your permissions:`;
    if (hooks.length === 0 && mcp.length === 0) return "Orrery can read, edit and run files here. It found no hooks or servers in .orrery/.";
    return `Orrery can read, edit and run files here. It found ${n(hooks.length, "hook", "hooks")} and ${n(mcp.length, "MCP server", "MCP servers")} in .orrery/ that will run with your permissions:`;
  });
  protected readonly trustLines = computed(() => {
    const t = this.p() as unknown as el.sessions.TrustView;
    if ((t.files ?? []).length > 0) return t.files!;
    const out: string[] = [];
    if ((t.hooks ?? []).length > 0) out.push(`hooks  ${t.hooks!.join(" · ")}`);
    if ((t.mcp ?? []).length > 0) out.push(`mcp    ${t.mcp!.join(" · ")}`);
    return out;
  });
  /** The cells toasts (`{kind, text}`); a host notice (`{id, level}`) is drawn by `notices`. */
  protected readonly toasts = computed(() => ((this.p() as unknown as el.feedback.ToastView).toasts ?? []).filter((t) => !isNotice(t)).slice(-2));
  /** Notices this client let expire on its own clock (decision 0083 §2: the host sends no op for it). */
  private readonly expired = signal<ReadonlySet<string>>(new Set());
  /** The host's notices, newest first, less the expired ones. */
  protected readonly notices = computed(() => {
    const gone = this.expired();
    return ((this.p()["toasts"] as unknown[] | undefined) ?? []).filter(isNotice).filter((t) => !gone.has(t.id));
  });
  protected readonly exitRows = computed(() => (this.p() as unknown as el.feedback.ExitView).rows ?? []);
  protected readonly modeNow = computed(() => String(this.p()["mode"] ?? "default"));
  protected readonly modeNext = computed(() => {
    const next = this.p()["next"];
    if (typeof next === "string") return next;
    return MODES[(Math.max(MODES.indexOf(this.modeNow()), 0) + 1) % MODES.length]!;
  });

  constructor() {
    const timers = new Map<string, ReturnType<typeof setTimeout>>();
    inject(DestroyRef).onDestroy(() => timers.forEach(clearTimeout));
    effect(() => {
      for (const t of this.notices()) {
        if (timers.has(t.id)) continue;
        timers.set(t.id, setTimeout(() => this.expired.set(new Set([...this.expired(), t.id])), t.level === "error" ? NOTICE_ERROR_MS : NOTICE_MS));
      }
    });
  }

  /** × on a notice: the host drops it for every screen. */
  protected dismiss(id: string): void {
    this.act("dismiss", id);
  }

  protected num(key: string): number {
    const v = this.p()[key];
    return typeof v === "number" ? v : 0;
  }

  protected modeLabel(m: string): string {
    return MODE_LABEL[m] ?? m;
  }

  protected range(n: number): number[] {
    return Array.from({ length: n }, (_, i) => i);
  }

  /** ↑↓ in a picker's list: the focus moves to the row above or below (Enter on a row chooses it). */
  protected moveRow(e: KeyboardEvent): void {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const list = e.currentTarget as HTMLElement;
    const rows = [...list.querySelectorAll<HTMLElement>("[role=option]:not([disabled])")];
    if (rows.length === 0) return;
    e.preventDefault();
    const at = rows.indexOf(document.activeElement as HTMLElement);
    const next = at < 0 ? 0 : (at + (e.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length;
    rows[next]!.focus();
  }

  protected choose(i: number): void {
    this.act("choose", i);
  }

  protected act(action: string | null | undefined, value: unknown): void {
    if (!action || this.choosing() !== null) return;
    this.act$.emit({ node: this.id(), action, value });
  }

  // Narrowing helpers: the template cannot narrow a union by `type`.
  protected surfaceOf(n: Node) {
    return (n as Extract<Node, { type: "surface" }>).surface;
  }
  protected listItems(n: Node) {
    return ((n as { items?: { label: string; value: string; detail?: string | null; disabled?: boolean }[] }).items ?? []);
  }
  protected listAction(n: Node): string | null {
    return ((n as { action?: string | null }).action ?? null);
  }
  protected listSelected(n: Node): string | null {
    return ((n as { selected?: string | null }).selected ?? null);
  }
  protected listTitle(n: Node): string {
    return String((n as { title?: unknown }).title ?? "Choices");
  }
  protected buttonAction(n: Node): string {
    return String((n as { action?: unknown }).action ?? "press");
  }
  protected buttonLabel(n: Node): string {
    return String((n as { label?: unknown }).label ?? "");
  }
  protected commandLine(n: Node): string {
    return String((n as { line?: unknown }).line ?? "");
  }
  protected commandExit(n: Node): string {
    const e = (n as { exit?: number | null }).exit;
    return e != null ? `exit ${e}` : "";
  }
  protected commandOutput(n: Node): string {
    return String((n as { output?: unknown }).output ?? "").trimEnd();
  }
  protected collOpen(n: Node): boolean {
    return (n as { open?: boolean }).open === true;
  }
  protected collTitle(n: Node): string {
    return String((n as { title?: unknown }).title ?? "");
  }
  protected statusState(n: Node): string {
    return String((n as { state?: unknown }).state ?? "idle");
  }
  protected statusTitle(n: Node): string {
    return String((n as { title?: unknown }).title ?? "");
  }
}
