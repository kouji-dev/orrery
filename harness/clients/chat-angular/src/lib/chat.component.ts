/**
 * `orrery-chat`: a whole session, drawn the way the design draws it
 * (`design/cloud/cloud.dc.html#app`, the session view; the phone
 * prototype at 390 px). The same component in the desktop app and in the web app
 * (platform decision 0002): it attaches a [`ChatConnection`] — a live
 * `AguiSession` over any transport, or a fixture — and draws every Tier 1
 * node and element the host declares (harness decision 0042):
 *
 * | Tier 1 | Where |
 * |---|---|
 * | `layout` | this component; `data-layout` names the host's mode |
 * | `banner` | the header: mark, harness, workspace · branch, model, trust; or the host's own header (`[banner]="false"`, facts from `chatHead`) |
 * | `thread` | the transcript (`role="log"`), plus nodes the host puts in it |
 * | `message` | `orrery-transcript-item` user / assistant |
 * | `status` | the working line, with the mark in the host's state |
 * | `consent` | `orrery-consent`, keys `Y` `A` `N` |
 * | `overlay` | a panel over the thread while it has children |
 * | `dock` | above the input while it has children; its `band` as rows above the composer, three at most, then `+N more` |
 * | placed panes | `layout.left` / `layout.right`: a column beside the thread (25%); on the phone, a chip above the composer opens it as a sheet |
 * | `input` | `kj-prompt-input`: placeholder, label, hint, `/` commands; masked for a secret; drawn as the design's composer for the `variant` |
 * | `footer` | model · tokens · cost · context · mode, the views, the queue note |
 * | `trust` `toast` `retry` `update` `exit` `notify` `mode` | `orrery-ui-node`, wherever the host puts them |
 */

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  afterNextRender,
  afterRenderEffect,
  ElementRef,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  untracked,
  viewChild,
} from "@angular/core";
import {
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertTitleComponent,
  KjBadgeComponent,
  KjButtonComponent,
  KjOptionComponent,
  KjPasswordInputComponent,
  KjPromptInput,
  KjSelectComponent,
  KjSheetService,
} from "@kouji-ui/components";
import type { KjSlashCommand } from "@kouji-ui/core";
import { from } from "@getorrery/cells";
import { type ContentPart, MAX_FILE_BYTES, MAX_MESSAGE_BYTES, choosingLine, filePart } from "@getorrery/client";
import type { Node, UiDoc } from "@getorrery/protocol";
import { OrrIconComponent, OrrKbdComponent } from "@getorrery/ui";

import { ChatState } from "./chat-state";
import { type ChatConnection, type ConsentAnswer, refusalFix } from "./connection";
import { holdsFocus, shown } from "./focus";
import { boundCommand, boundHints, hintParts } from "./keys";
import { OrreryMarkComponent } from "./mark.component";
import { type ChatReview, OrreryReviewCardComponent } from "./review-card.component";
import { ANSWER_INPUT, OWN_CONN } from "./surface.component";
import { hasAttached } from "./attached.component";
import { CATALOG_DATA, CATALOG_TOUCH } from "./catalog.component";
import { OrreryPlacedComponent, OrreryPlacedSheetComponent, type PlacedSheetData, ownerLabel } from "./placed.component";
import { chatHead } from "./head";
import { footerNode } from "./rail";
import { type ChatTheme, TOKENS_CSS, animTheme, hostTheme, pageTheme } from "./theme";
import { type ChatVariant, type MessageAction, OrreryTranscriptItemComponent } from "./transcript-item.component";
import { OrreryUiNodeComponent, type UiAction } from "./ui-node.component";

type Banner = Extract<Node, { type: "banner" }>;

/** The band's rows before `+N more` (plan 41 W0.2). */
export const BAND_ROWS = 3;

/** A file waiting to go with the next message. */
interface AttachedFile {
  name: string;
  size: number;
  /** `12 KB`, as the chip shows it. */
  sizeText: string;
  part: ContentPart;
}

/** `6.2 MB`, `12 KB`, `40 B`: the kernel's words (`attach::size`). */
export function sizeText(bytes: number): string {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  if (bytes >= 1024) return `${Math.ceil(bytes / 1024)} KB`;
  return `${bytes} B`;
}

/** A file's bytes as base64, without a data-URL prefix. */
async function base64Of(file: Blob): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}
type InputNode = Extract<Node, { type: "input" }>;

function prefersDark(): boolean {
  return typeof matchMedia !== "function" || !matchMedia("(prefers-color-scheme: light)").matches;
}

/** A session id or an address (`uuid`, `machine/uuid`): not something to call the agent. */
export function looksLikeId(text: string): boolean {
  return /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/i.test(text);
}

@Component({
  selector: "orrery-chat",
  standalone: true,
  imports: [
    KjAlertComponent,
    KjAlertDescriptionComponent,
    KjAlertTitleComponent,
    KjBadgeComponent,
    KjButtonComponent,
    KjOptionComponent,
    KjPasswordInputComponent,
    KjPromptInput,
    KjSelectComponent,
    OrreryMarkComponent,
    OrreryTranscriptItemComponent,
    OrreryUiNodeComponent,
    OrreryPlacedComponent,
    OrreryReviewCardComponent,
    OrrIconComponent,
    OrrKbdComponent,
  ],
  // This client's connection, for every surface and node drawn under the chat (decision 0058).
  providers: [
    { provide: OWN_CONN, useFactory: () => inject(OrreryChatComponent).ownConn },
    // The ask's placeholder and `multiline` (decision 0083 §1), for the question it answers.
    { provide: ANSWER_INPUT, useFactory: () => inject(OrreryChatComponent).answerInput },
    // The components' data (`/data`, decision 0092 §4) and touch targets, for every component drawn under the chat.
    { provide: CATALOG_DATA, useFactory: () => inject(OrreryChatComponent).catalogData },
    { provide: CATALOG_TOUCH, useFactory: () => inject(OrreryChatComponent).catalogTouch },
  ],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    "[attr.data-theme]": "hostTheme(theme())",
    "[attr.data-layout]": "layoutMode()",
    "[attr.data-variant]": "look()",
    "[attr.aria-busy]": "!state()?.connected()",
  },
  template: `
    @if (state(); as s) {
      @if (showBanner()) {
      <header class="banner" aria-label="Session">
        <orrery-mark [def]="markDef()" [state]="bannerMark()" [theme]="markTheme()" [size]="22" [mono]="mono()" label="Orrery" />
        <div class="facts">
          <b class="name">{{ title() }}</b>
          @if (bannerDoc(); as b) {
            <span class="where">{{ b.workspace }}@if (b.branch) { · {{ b.branch }}}</span>
            @if (!b.trusted) {
              <span class="untrusted" title="This workspace's own configuration is not in force">untrusted</span>
            }
          }
        </div>
        <div class="chips">
          @if (machine()) {
            <kj-badge variant="secondary" size="sm">{{ machine() }}</kj-badge>
          }
          @if (model()) {
            <span class="agent-chip">{{ model() }}</span>
          }
          <span class="state" [attr.data-state]="agentState()">{{ stateLabel() }}</span>
          @if (look() !== "agent") {
            @for (side of paneSides(); track side.id) {
              <button type="button" class="o-composer__chip pane-toggle" [attr.aria-pressed]="!paneHidden()[side.id]" [title]="side.title" (click)="togglePane(side.id)">{{ side.label }}</button>
            }
          }
        </div>
        <span class="cost">{{ costLine() }}</span>
        @if (moveTargets().length > 0) {
          <!-- "Move to…" (platform decision 0014 §9): the host moves it; the stream follows. -->
          <kj-select class="move-to" aria-label="Move this session to another machine" placeholder="Move to…" [value]="null" (valueChange)="moveTo.emit($any($event))">
            @for (m of moveTargets(); track m.id) {
              <kj-option [value]="m.id" [kjLabel]="m.name">{{ m.name }}@if (m.presence) { · {{ m.presence }}}</kj-option>
            }
          </kj-select>
        }
        @if (s.live()) {
          <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Stop the turn (Esc)" (click)="stop()">■ Stop</kj-button>
        }
      </header>
      }
      @if (bannerError(); as e) {
        <div class="banner-error" role="alert">✗ {{ e }}</div>
      }

      <div class="body">
        @if (look() !== "phone" && paneLeft().length > 0 && !paneHidden().left && s.ui(); as doc) {
          <aside class="pane left" aria-label="Left pane">
            @if (paneLeft().length > 1) {
              <!-- several mods in one pane are tabs, each named after its mod; it reopens on the last tab used (decision 0124 §4) -->
              <div class="o-tabs" role="tablist" aria-label="Mods in pane.left" (keydown)="tabKey($event, 'left')">
                @for (id of paneLeft(); track id) {
                  <button type="button" class="o-tab" role="tab" [attr.aria-selected]="id === shownTab('left')" [attr.tabindex]="id === shownTab('left') ? 0 : -1" (click)="pickTab('left', id)">{{ chipLabel(doc, id) }}</button>
                }
              </div>
              <orrery-placed role="tabpanel" [doc]="doc" [id]="shownTab('left')!" (dismiss)="dismissPlaced($event)" (intent)="onIntent($event)" (act)="onAct($event)" />
            } @else {
              @for (id of paneLeft(); track id) {
                <orrery-placed [doc]="doc" [id]="id" (dismiss)="dismissPlaced($event)" (intent)="onIntent($event)" (act)="onAct($event)" />
              }
            }
          </aside>
        }
        <div class="main">
          <div class="thread" #thread role="log" tabindex="0" aria-label="Transcript" aria-live="off" [attr.data-empty]="s.items().length === 0" (scroll)="onScroll()">
            <div class="column">
              @if (!s.connected() && !s.error()) {
                <div class="state-note" role="status">connecting to {{ address() || "the session" }}…</div>
              } @else if (welcomeOnly() && !s.error() && noProvider()) {
                <div class="empty no-provider" role="note">
                  <div class="e-title">No provider yet</div>
                  <div class="e-sub">Type <code>/providers</code> to add one, or set one in Cloud.</div>
                  <div class="e-sub e-hint">Already use Claude Code? <code>orrery install claude-code</code> (experimental)</div>
                </div>
              } @else if (s.items().length === 0 && !s.error()) {
                <div class="empty" role="note">
                  <div class="e-title">Nothing here yet</div>
                  <div class="e-sub">@if (machine()) {{{ machine() }} is ready. }Type a message below; <code>/</code> for commands.</div>
                </div>
              }
              @for (it of s.items(); track it.key) {
                <orrery-transcript-item
                  [attr.data-key]="it.key"
                  [item]="it"
                  [doc]="it.kind === 'node' || (attaching() && (it.kind === 'tools' || it.kind === 'asst')) ? s.ui() : undefined"
                  [markDef]="markDef()"
                  [animTheme]="markTheme()"
                  [you]="you()"
                  [mono]="mono()"
                  [agent]="model()"
                  [consentKeys]="it.kind === 'consent' && it.prompt.id === firstPending()"
                  [variant]="look()"
                  [changesView]="changesView()"
                  [prompt]="it.kind === 'asst' ? (prompts().get(it.turn) ?? null) : null"
                  [openRows]="it.kind === 'tools' ? (rowsOpen().get(it.key) ?? noRows) : noRows"
                  (toggle)="s.toggle($event)"
                  (openChanges)="openChanges.emit($event)"
                  (message)="onMessage($event)"
                  (answer)="onAnswer($event)"
                  (intent)="onIntent($event)"
                  (act)="onAct($event)"
                  (fill)="onFill($event)"
                />
              }
              @if (s.refused(); as why) {
                <kj-alert class="refused" kjVariant="error" kjAlertMode="assertive" kjSize="sm">
                  <kj-alert-title>{{ machine() || "The machine" }} refused this connection.</kj-alert-title>
                  <kj-alert-description>
                    <span class="why">{{ why }}</span>
                    <span class="hint">{{ fix(why) }}</span>
                  </kj-alert-description>
                </kj-alert>
              } @else if (s.error(); as err) {
                <div class="failed" role="alert">
                  <b>The session stopped answering.</b> {{ err }}
                  <span class="hint">Check that the node is running, then reload to re-attach; nothing typed here is lost on the session.</span>
                </div>
              } @else if (s.ended()) {
                <div class="state-note">The session closed the stream.</div>
              }
            </div>
          </div>
          @if (!following() && s.items().length > 0) {
            <button type="button" class="jump" (click)="toBottom()">↓ new · end</button>
          }

          @if (look() === "phone" && s.live()) {
            <!-- PhoneApp-00: the working bar over the composer -->
            <div class="o-workbar" role="status">
              @if (s.queue().length > 0) {
                <span class="o-workbar__queued">{{ s.queue().length }} queued</span>
              }
              <span>The agent is working</span>
              <span class="o-composer__spacer"></span>
              <kj-button kjVariant="outline" kjSize="sm" kjAriaLabel="Stop the turn (Esc)" (click)="stop()"><orr-icon name="stop" [size]="15" />Stop</kj-button>
            </div>
          }
          <div class="dockwrap">
            <div class="column">
              @if (overlay().length > 0 && s.ui(); as doc) {
                <!-- the overlay (a picker): a popover docked above the composer, over the end of the thread -->
                <section class="overlay o-popover" aria-label="Overlay">
                  <div class="o-popover__body">
                    @for (id of overlay(); track id) {
                      <orrery-ui-node [doc]="doc" [id]="id" (act)="onAct($event)" (intent)="onIntent($event)" />
                    }
                  </div>
                  @if (!overlayForeign()) {
                    <div class="o-popover__foot overlay-keys">
                      @for (h of overlayKeys(); track $index) {
                        <span class="key-hint">@if (h.keys) {<orr-kbd [keys]="h.keys" [inline]="false" />}{{ h.text }}</span>
                      }
                    </div>
                  }
                </section>
              }
              @if (review(); as rv) {
                <orrery-review-card
                  [review]="rv"
                  (edit)="reviewEdit.emit($event)"
                  (remove)="reviewRemove.emit($event)"
                  (noteChange)="reviewNote.emit($event)"
                  (send)="reviewSend.emit($event)"
                  (discard)="reviewDiscard.emit()"
                />
              }
              @if (s.ui(); as doc) {
                @for (id of notices(); track id) {
                  <orrery-ui-node [doc]="doc" [id]="id" (act)="onAct($event)" (intent)="onIntent($event)" />
                }
                @for (id of dock(); track id) {
                  <orrery-ui-node class="dock" [doc]="doc" [id]="id" (act)="onAct($event)" (intent)="onIntent($event)" />
                }
                @if (band().length > 0) {
                  <!-- the band (decision 0087): one row per placed surface, in arrival order; three, then +N more -->
                  <section class="band" aria-label="Band">
                    @for (id of bandShown(); track id) {
                      <orrery-placed [doc]="doc" [id]="id" [row]="true" (dismiss)="dismissPlaced($event)" (intent)="onIntent($event)" (act)="onAct($event)" />
                    }
                    @if (bandMore() > 0) {
                      <button type="button" class="band-more" [attr.aria-expanded]="false" (click)="bandOpen.set(true)">+{{ bandMore() }} more</button>
                    }
                  </section>
                }
                @if (look() === "phone" && (paneLeft().length > 0 || paneRight().length > 0)) {
                  <!-- Phone-02: each pane folds into a chip; a tap opens it as a sheet -->
                  <div class="pane-chips" role="list" aria-label="Panes">
                    @for (id of paneLeft().concat(paneRight()); track id) {
                      <kj-button role="listitem" class="pane-chip" kjVariant="outline" kjSize="sm" [kjAriaLabel]="'Open ' + chipLabel(doc, id)" (click)="openPane(id)"><span aria-hidden="true">◧</span> {{ chipLabel(doc, id) }}</kj-button>
                    }
                  </div>
                }
              }
              @if (s.queue().length > 0) {
                <ul class="queue" aria-label="Queued messages">
                  @for (q of s.queue(); track $index) {
                    <li><span class="q">⎿ queued:</span> {{ q.text }} <button type="button" class="drop" [attr.aria-label]="'Drop queued message ' + ($index + 1)" (click)="s.dropQueued($index)">×</button></li>
                  }
                </ul>
              }
              @if (files().length > 0) {
                <div class="o-attachments" role="list" aria-label="Files to send">
                  @for (f of files(); track $index) {
                    <span class="o-filechip" role="listitem" [title]="f.name">{{ f.name }}<span class="o-filechip__stat">{{ f.sizeText }}</span><button type="button" class="o-filechip__x" [attr.aria-label]="'Remove ' + f.name" title="Remove" (click)="removeFile($index)">×</button></span>
                  }
                </div>
              }
              @if (attachError(); as err) {
                <div class="o-attach-error" role="alert">{{ err }}</div>
              }
              <div class="input" [attr.data-mode]="inputMode()">
                <input #filePick type="file" multiple hidden aria-hidden="true" tabindex="-1" (change)="onFiles($event)" />
                @if (inputLabel()) {
                  <span class="label-chip">{{ inputLabel() }} ›</span>
                }
                @if (inputMode() === "secret") {
                  <form class="secret" (submit)="$event.preventDefault(); sendSecret()">
                    <kj-password-input [(kjValue)]="secret" [kjPlaceholder]="placeholder()" kjAutocomplete="off" />
                    <kj-button kjVariant="default" kjSize="sm" kjType="submit">Send</kj-button>
                  </form>
                } @else if (look() === "agent") {
                  <!-- App-00: the textarea over the bar; Attach a file opens the picker (decision 0050) -->
                  <kj-prompt-input
                    class="o-composer--thread"
                    [(kjValue)]="draft"
                    [kjPlaceholder]="placeholder()"
                    kjLabel="Message"
                    [kjStreaming]="false"
                    [kjDisabled]="inputMode() === 'disabled' || s.refused() !== null"
                    [kjSlashCommands]="commands()"
                    (kjSend)="onSend($event)"
                  >
                    <span kjPromptAttachments class="bar">
                      <button type="button" class="o-composer__attach" title="Attach a file" aria-label="Attach a file" (click)="pickFiles()"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 15l6-6M10 7l1-1a4 4 0 016 6l-1 1M14 17l-1 1a4 4 0 01-6-6l1-1" /></svg></button>
                      <span class="o-composer__chip o-composer__agent" title="the agent behind this session"><orrery-mark class="badge" [def]="markDef()" [state]="agentState()" [theme]="markTheme()" [size]="13" [mono]="true" label="" />{{ agentLabel() }}</span>
                      @if (canPickModel()) {
                        <button type="button" class="o-composer__chip" title="Model for the next turn" (click)="pickModel()">
                          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v4m0 10v4m9-9h-4M7 12H3m12.5-5.5l-2 2m-5 5l-2 2m9 0l-2-2m-5-5l-2-2" /></svg>{{ model() ?? "model" }}<svg class="o-composer__chev" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
                        </button>
                      } @else if (model()) {
                        <span class="o-composer__chip" title="the model">
                          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v4m0 10v4m9-9h-4M7 12H3m12.5-5.5l-2 2m-5 5l-2 2m9 0l-2-2m-5-5l-2-2" /></svg>{{ model() }}
                        </span>
                      }
                      @if (metaParts().length > 0) {
                        <span class="o-composer__meta" title="running cost of this session">@for (p of metaParts(); track $index) {@if ($index > 0) {<i>·</i>}{{ p }}}</span>
                      }
                      @for (side of paneSides(); track side.id) {
                        <button type="button" class="o-composer__chip pane-toggle" [attr.aria-pressed]="!paneHidden()[side.id]" [title]="side.title" (click)="togglePane(side.id)">{{ side.label }}</button>
                      }
                      <span class="o-composer__spacer"></span>
                      @if (s.live()) {
                        <kj-button class="o-stop" kjVariant="outline" kjSize="sm" kjAriaLabel="Stop the turn (Esc)" title="Stop the turn · the session stays" (click)="stop()"><orr-icon name="stop" [size]="15" />Stop</kj-button>
                      }
                      <kj-button kjVariant="default" kjSize="sm" kjType="button" [kjDisabled]="!canSend()" (click)="sendNow()"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 10l-4 4 4 4M5 14h11a4 4 0 004-4V5" /></svg>Send</kj-button>
                    </span>
                  </kj-prompt-input>
                } @else if (look() === "phone") {
                  <!-- PhoneApp-00: / Commands · Steer the agent… · Send -->
                  <kj-prompt-input
                    class="o-composer--tap"
                    [(kjValue)]="draft"
                    [kjPlaceholder]="placeholder()"
                    kjLabel="Message"
                    [kjStreaming]="false"
                    [kjDisabled]="inputMode() === 'disabled' || s.refused() !== null"
                    (kjSend)="onSend($event)"
                  >
                    <kj-button kjPromptAttachments class="o-composer__lead slash" kjVariant="outline" kjSize="icon" kjAriaLabel="Commands" (click)="openCommands()">/</kj-button>
                    <button kjPromptAttachments type="button" class="o-composer__attach" title="Attach a file" aria-label="Attach a file" (click)="pickFiles()"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 15l6-6M10 7l1-1a4 4 0 016 6l-1 1M14 17l-1 1a4 4 0 01-6-6l1-1" /></svg></button>
                    <kj-button kjPromptAttachments class="o-composer__send" kjVariant="default" kjSize="icon" kjType="button" kjAriaLabel="Send" [kjDisabled]="!canSend()" (click)="sendNow()"><orr-icon name="arrow-right" size="lg" /></kj-button>
                  </kj-prompt-input>
                } @else {
                  <!-- CloudApp-00: the lg input and Send -->
                  <kj-prompt-input
                    class="o-composer--row"
                    [(kjValue)]="draft"
                    [kjPlaceholder]="placeholder()"
                    kjLabel="Message"
                    [kjStreaming]="false"
                    [kjDisabled]="inputMode() === 'disabled' || s.refused() !== null"
                    [kjSlashCommands]="commands()"
                    (kjSend)="onSend($event)"
                  >
                    <button kjPromptAttachments type="button" class="o-composer__attach" title="Attach a file" aria-label="Attach a file" (click)="pickFiles()"><svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 15l6-6M10 7l1-1a4 4 0 016 6l-1 1M14 17l-1 1a4 4 0 01-6-6l1-1" /></svg></button>
                    <kj-button kjPromptAttachments kjVariant="default" kjType="button" [kjDisabled]="!canSend()" (click)="sendNow()"><orr-icon name="arrow-right" />Send</kj-button>
                  </kj-prompt-input>
                }
              </div>
              @if (look() === "phone") {
                <div class="o-composer__foot">
                  @if (ctxPct() !== null) {<span>ctx {{ ctxPct() }}%</span>}
                  @if (tokLabel()) {<span>{{ tokLabel() }}</span>}
                  @if (costLabel()) {<span>{{ costLabel() }}</span>}
                  @if (alsoIn()) {<span class="o-composer__also">also in {{ alsoIn() }}</span>}
                  @if (extStatus().length > 0) {<span class="ext-status" [title]="extTitle()">@for (x of extStatus(); track x.ext + x.key) {<span>{{ x.ext }} · {{ x.text }}</span>}</span>}
                </div>
              } @else if (look() === "session" || views().length > 1 || (modeName() && modeName() !== "default") || extStatus().length > 0) {
              <div class="footer" role="contentinfo">
                <span class="badge" aria-hidden="true">✳</span>
                <span class="fmodel">{{ model() ?? "no model" }}</span>
                @if (footerFacts()) {
                  <span>· {{ footerFacts() }}</span>
                }
                @if (modeName() && modeName() !== "default") {
                  <span class="mode">· {{ modeName() }}</span>
                }
                @if (extStatus().length > 0) {
                  <!-- extensions' segments (decision 0083 §3): after the host's slots, dim, "<ext> · <text>" two spaces apart; whole segments drop from the right when narrow -->
                  <span aria-hidden="true">·</span>
                  <span class="ext-status" [title]="extTitle()">@for (x of extStatus(); track x.ext + x.key) {<span>{{ x.ext }} · {{ x.text }}</span>}</span>
                }
                @if (views().length > 1) {
                  <span class="views" role="tablist" aria-label="Views">
                    @for (v of views(); track v) {
                      <button type="button" role="tab" [attr.aria-selected]="v === currentView()" [attr.data-state]="viewState(v)" (click)="switchView(v)">{{ v }}</button>
                    }
                  </span>
                }
                <span class="note">{{ queueNote() }}</span>
                @if (!showBanner() && s.live() && look() === "session") {
                  <!-- the host draws the header: Stop sits with the composer -->
                  <kj-button class="fstop o-stop" kjVariant="outline" kjSize="xs" kjAriaLabel="Stop the turn (Esc)" (click)="stop()"><orr-icon name="stop" size="sm" />Stop</kj-button>
                }
              </div>
              }
              @if ((inputHint() || boundHints().length > 0) && overlay().length === 0 && !foreignChoosing()) {
                <div class="hint-row">
                  @for (h of hintParts(inputHint()); track $index) {
                    <span class="key-hint">@if (h.keys) {<orr-kbd [keys]="h.keys" [inline]="false" />}{{ h.text }}</span>
                  }
                  @for (h of boundHints(); track $index) {
                    <span class="key-hint bound">@if (h.keys) {<orr-kbd [keys]="h.keys" [inline]="false" />}{{ h.text }}</span>
                  }
                </div>
              }
            </div>
          </div>
        </div>
        @if (look() !== "phone" && paneRight().length > 0 && !paneHidden().right && s.ui(); as doc) {
          <aside class="pane right" aria-label="Right pane">
            @if (paneRight().length > 1) {
              <!-- several mods in one pane are tabs, each named after its mod; it reopens on the last tab used (decision 0124 §4) -->
              <div class="o-tabs" role="tablist" aria-label="Mods in pane.right" (keydown)="tabKey($event, 'right')">
                @for (id of paneRight(); track id) {
                  <button type="button" class="o-tab" role="tab" [attr.aria-selected]="id === shownTab('right')" [attr.tabindex]="id === shownTab('right') ? 0 : -1" (click)="pickTab('right', id)">{{ chipLabel(doc, id) }}</button>
                }
              </div>
              <orrery-placed role="tabpanel" [doc]="doc" [id]="shownTab('right')!" (dismiss)="dismissPlaced($event)" (intent)="onIntent($event)" (act)="onAct($event)" />
            } @else {
              @for (id of paneRight(); track id) {
                <orrery-placed [doc]="doc" [id]="id" (dismiss)="dismissPlaced($event)" (intent)="onIntent($event)" (act)="onAct($event)" />
              }
            }
          </aside>
        }
        <ng-content />
      </div>
    }
  `,
  styles: [
    TOKENS_CSS,
    `
      :host { display: flex; flex-direction: column; min-height: 0; height: 100%; background: var(--bg); container-type: inline-size; }
      .banner { display: flex; align-items: center; gap: 10px; min-height: 44px; flex-shrink: 0; padding: 0 20px; border-bottom: 1px solid var(--hair); background: var(--panel-2); flex-wrap: wrap; }
      .facts { display: flex; align-items: baseline; gap: 10px; min-width: 0; }
      .name { font-weight: 500; white-space: nowrap; }
      .where { font: 12px var(--font-mono); color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .untrusted { font-size: 12px; color: var(--sem-attn); }
      .chips { display: flex; align-items: center; gap: 8px; }
      .agent-chip { padding: 3px 8px; border-radius: var(--r-pill); border: 1px solid color-mix(in oklch, var(--accent), transparent 55%); background: color-mix(in oklch, var(--accent), transparent 88%); color: var(--accent-ink); font: 12px/12px var(--font-mono); }
      .state { font-size: 12px; color: var(--ink-3); }
      .state[data-state="thinking"], .state[data-state="executing"], .state[data-state="loading"] { color: var(--sem-live); }
      .state[data-state="waiting"] { color: var(--sem-attn); }
      .state[data-state="error"] { color: var(--sem-del); }
      .state[data-state="done"] { color: var(--sem-add); }
      .cost { margin-left: auto; font: 12px var(--font-mono); color: var(--ink-4); }
      .move-to { min-width: 120px; }
      .banner-error { padding: 6px 20px; font-size: 13px; color: var(--sem-del); border-bottom: 1px solid var(--hair); }
      .body { flex: 1; min-height: 0; display: flex; }
      .main { flex: 1; min-width: 0; display: flex; flex-direction: column; position: relative; }
      .pane { flex: 0 0 25%; min-width: 0; display: flex; flex-direction: column; overflow-y: auto; background: var(--panel); }
      .pane.left { border-right: 1px solid var(--hair); }
      .pane.right { border-left: 1px solid var(--hair); }
      .pane > orrery-placed + orrery-placed { border-top: 1px solid var(--hair); }
      .pane > .o-tabs { flex: 0 0 auto; padding: 0 8px; }
      .band { border: 1px solid var(--hair); border-radius: var(--r-md); background: var(--panel-2); overflow: hidden; }
      .band > * + * { border-top: 1px solid var(--hair); }
      .band-more { display: block; width: 100%; height: 30px; padding: 0 10px; border: 0; background: transparent; color: var(--ink-3); font: 12px var(--font-mono); text-align: left; cursor: pointer; }
      .band-more:hover { color: var(--ink); }
      .pane-toggle[aria-pressed="true"] { border-color: var(--accent); color: var(--ink); }
      .pane-chips { display: flex; gap: 6px; overflow-x: auto; }
      .thread { flex: 1; overflow: auto; padding: 18px 40px 24px; overscroll-behavior: contain; }
      .column { max-width: 768px; margin: 0 auto; display: flex; flex-direction: column; gap: 12px; }
      .state-note { padding: 24px 0; text-align: center; color: var(--ink-3); font-size: 13px; }
      .state-note code { font: 12px var(--font-mono); }
      .empty { padding: 32px 0 8px; display: flex; flex-direction: column; gap: 6px; }
      .e-title { font-size: 16px; font-weight: 500; color: var(--ink); }
      .e-sub { font-size: 13px; color: var(--ink-3); }
      .e-sub code { font: 12px var(--font-mono); }
      .no-provider .e-title { color: var(--sem-attn); }
      .failed { padding: 10px 12px; border: 1px solid color-mix(in oklch, var(--sem-del), transparent 60%); border-radius: var(--r-md); background: color-mix(in oklch, var(--sem-del), transparent 90%); font-size: 13px; display: flex; flex-direction: column; gap: 4px; }
      .failed .hint { color: var(--ink-3); font-size: 12px; }
      .refused kj-alert-description { display: flex; flex-direction: column; gap: 4px; overflow-wrap: anywhere; }
      .refused .hint { color: var(--ink-3); font-size: 12px; }
      .dockwrap .column { position: relative; }
      .overlay.o-popover { position: absolute; left: 0; right: 0; bottom: calc(100% + 10px); max-width: none; min-width: 0; z-index: 3; }
      .overlay .o-popover__body { max-height: min(420px, 55vh); gap: 8px; padding: 8px; }
      .overlay-keys, .hint-row { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; }
      .key-hint { display: inline-flex; align-items: center; gap: 6px; }
      .jump { position: absolute; left: 50%; transform: translateX(-50%); bottom: 132px; padding: 3px 10px; border-radius: var(--r-pill); border: 1px solid var(--hair); background: var(--panel-2); color: var(--ink-2); font: 12px var(--font-mono); cursor: pointer; }
      .dockwrap { flex-shrink: 0; padding: 10px 40px 12px; border-top: 1px solid var(--hair); background: var(--panel); }
      .dockwrap .column { gap: 8px; }
      .queue { list-style: none; margin: 0; padding: 0; font: 12px var(--font-mono); color: var(--ink-2); }
      .queue .q { color: var(--ink-4); }
      .drop { border: 0; background: transparent; color: var(--ink-4); cursor: pointer; font: inherit; }
      .input { display: flex; gap: 8px; align-items: center; }
      .input kj-prompt-input, .input .secret { flex: 1; min-width: 0; }
      .secret { display: flex; gap: 8px; align-items: center; }
      .label-chip { font: 12px var(--font-mono); color: var(--accent-ink); white-space: nowrap; }
      .footer { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font: 12px var(--font-mono); color: var(--ink-4); }
      /* a segment that does not fit wraps onto the hidden second line: whole segments drop from the right */
      .ext-status { display: inline-flex; flex-wrap: wrap; column-gap: 2ch; flex: 0 1 auto; min-width: 0; max-height: 1lh; overflow: hidden; white-space: nowrap; color: var(--ink-4); }
      .footer .badge { width: 14px; height: 14px; box-sizing: border-box; display: grid; place-items: center; border-radius: 4px; background: color-mix(in oklch, var(--tool-claude), transparent 84%); border: 1px solid color-mix(in oklch, var(--tool-claude), transparent 64%); color: var(--tool-claude); font-size: 8.7px; }
      .fmodel { color: var(--ink-3); }
      .mode { color: var(--sem-attn); }
      .views { display: inline-flex; gap: 4px; }
      .views button { border: 0; background: transparent; color: var(--ink-3); font: inherit; cursor: pointer; padding: 0 3px; border-radius: 3px; }
      .views button[aria-selected="true"] { background: var(--ink-2); color: var(--panel); }
      .views button[data-state="done"] { color: var(--sem-add); }
      .views button[data-state="failed"] { color: var(--sem-del); }
      .views button[data-state="stopped"] { color: var(--ink-4); }
      .note { margin-left: auto; }
      .hint-row { font: 12px var(--font-mono); color: var(--ink-4); container-type: inline-size; }
      /* an extension's key drops before the host's when narrow */
      @container (max-width: 360px) { .key-hint.bound { display: none; } }
      /* Agent mode (App-00): the thread at 16 px gutters, 6 px between items; the composer box */
      :host([data-variant="agent"]) .thread { padding: 10px 16px 14px; }
      :host([data-variant="agent"]) .thread .column { gap: 6px; }
      :host([data-variant="agent"]) .dockwrap { padding: 8px 12px 10px; }
      .bar { display: flex; align-items: center; gap: 7px; flex: 1 1 auto; min-width: 0; }
      .o-composer__chip .badge { width: 13px; height: 13px; display: grid; place-items: center; flex-shrink: 0; color: var(--accent-ink); }
      /* the phone (PhoneApp-00): 14 px gutters, the tap composer, the meta line */
      :host([data-variant="phone"]) .thread { padding: 14px 14px 18px; }
      :host([data-variant="phone"]) .dockwrap { padding: 8px 10px 22px; }
      :host([data-variant="phone"]) .dockwrap .column { gap: 6px; }
      /* A phone (360–430 px): no side gutters, the banner wraps, the rail is the host's to hide. */
      @container (max-width: 600px) {
        :host(:not([data-variant="phone"])) .thread { padding: 12px 16px 16px; }
        :host(:not([data-variant="phone"])) .dockwrap { padding: 8px 16px 10px; }
        .banner { padding: 6px 16px; }
        .cost, .where { display: none; }
        .note { margin-left: 0; flex-basis: 100%; }
      }
    `,
  ],
})
export class OrreryChatComponent {
  /** The session to draw. A new connection starts a new chat. */
  readonly connection = input<ChatConnection | null>(null);
  /** Or a state another component already holds (a chat and a rail sharing one). */
  readonly chatState = input<ChatState | null>(null);
  /** `[machine/]session`, for the connecting note. */
  readonly address = input<string | null>(null);
  /** The machine chip in the header, when the session is not local. */
  readonly machine = input<string | null>(null);
  readonly theme = input<ChatTheme>("inherit");
  /** The person using this client, by name: their avatar beside their messages shows its initial. */
  readonly you = input<string | null>(null);
  /** No colour: the mark draws its glyphs. */
  readonly mono = input(false, { transform: booleanAttribute });
  /**
   * Draw the Tier 1 banner as this component's header. A host with its own
   * header (the desktop app's deck) sets `false` and draws `chatHead(state)` there;
   * Stop then moves to the footer. Default `true`.
   */
  readonly banner = input(true, { transform: booleanAttribute });
  /**
   * Which design to draw: `agent` (App-00, Agent mode), `session` (CloudApp-00, the web session),
   * `phone` (PhoneApp-00). Unset: `session` with the banner, `agent` when the host draws the header.
   */
  readonly variant = input<ChatVariant | null>(null);
  /**
   * The host has a changes view: an edits card's "open changes →" and its files emit `openChanges`
   * instead of folding the diff open in the thread.
   */
  readonly changesView = input(false, { transform: booleanAttribute });
  /** Where else the session is open, for the phone's meta line (`also in my-desktop`). */
  readonly alsoIn = input<string | null>(null);
  /**
   * The host's review queue (Agent mode, App-00 `rv.has`): drawn as the review card above the composer
   * while it holds a comment. The chat keeps no queue; the host answers the five `review*` outputs.
   */
  readonly review = input<ChatReview | null>(null);
  /**
   * The machines the session can move to (platform decision 0014 §9): the
   * header's "Move to…" lists them; none, it is not drawn. The host moves it
   * (`moveTo`, a machine id) and the stream follows `orrery.moved`.
   */
  readonly moveTargets = input<readonly { id: string; name: string; presence?: string }[]>([]);
  /** "Move to…" picked a machine: its id. */
  readonly moveTo = output<string>();

  /** The state this chat draws, so a rail can share it. */
  readonly ready = output<ChatState>();
  /** A `notify` element arrived: the host app decides about an OS notification or a push. */
  readonly notified = output<{ title: string; body: string }>();
  /** An edits card asked for the changes view (`changesView`): a file's path, or null for all. */
  readonly openChanges = output<string | null>();
  /**
   * A per-message action, after the chat did its part: Copy put the text on the clipboard; Edit and
   * resend put it back in the composer; Retry sent the turn's message again.
   */
  readonly messageAction = output<MessageAction>();
  /** The review card: a comment's text was edited. */
  readonly reviewEdit = output<{ id: string; text: string }>();
  /** The review card: a comment was removed from the queue. */
  readonly reviewRemove = output<string>();
  /** The review card: the overall note was edited. */
  readonly reviewNote = output<string>();
  /** The review card: `Send review to <agent>`, with the overall note as typed. */
  readonly reviewSend = output<string>();
  /** The review card: `Discard`. */
  readonly reviewDiscard = output<void>();
  /** The phone's `/` button: the host shows the commands (a sheet); `pick` puts one in the composer. */
  readonly commandsRequest = output<{ commands: { name: string; summary: string }[]; pick: (name: string) => void }>();

  protected readonly draft = signal("");
  /** Files waiting to go with the next message (decision 0050). */
  protected readonly files = signal<readonly AttachedFile[]>([]);
  /** Why the last file could not be attached, in place, until the next pick or send. */
  protected readonly attachError = signal<string | null>(null);
  protected readonly canSend = computed(() => this.draft().trim() !== "" || this.files().length > 0);
  private readonly filePick = viewChild<ElementRef<HTMLInputElement>>("filePick");
  protected readonly secret = signal("");
  protected readonly following = signal(true);
  private readonly threadEl = viewChild<ElementRef<HTMLElement>>("thread");
  private owned: ChatState | null = null;
  private readonly _state = signal<ChatState | null>(null);
  protected readonly state = this._state.asReadonly();
  private notifiedIds = new Set<string>();

  protected readonly ui = computed((): UiDoc | undefined => this._state()?.ui());
  private readonly nodes = computed(() => this.ui()?.nodes ?? {});
  private readonly root = computed(() => {
    const doc = this.ui();
    return doc ? doc.nodes[doc.root] : undefined;
  });
  protected readonly layoutMode = computed(() => String((this.root() as { mode?: unknown } | undefined)?.mode ?? "fullscreen"));
  private byType<T extends Node["type"]>(type: T): [string, Extract<Node, { type: T }>] | null {
    for (const [id, n] of Object.entries(this.nodes())) if (n.type === type) return [id, n as Extract<Node, { type: T }>];
    return null;
  }
  protected readonly showBanner = computed(() => this.banner());
  protected readonly look = computed((): ChatVariant => this.variant() ?? (this.banner() ? "session" : "agent"));
  protected readonly noRows: ReadonlySet<string> = new Set();
  protected readonly bannerDoc = computed((): Banner | null => this.byType("banner")?.[1] ?? null);
  private readonly head = computed(() => {
    const s = this._state();
    return s ? chatHead(s, this.address()) : null;
  });
  private readonly inputNode = computed((): InputNode | null => this.byType("input")?.[1] ?? null);
  protected readonly overlay = computed(() => this.byType("overlay")?.[1].children ?? []);
  /** This client's connection (decision 0058): what `OWN_CONN` hands the surfaces and nodes. */
  readonly ownConn = computed(() => this._state()?.conn() ?? 0);
  /** `/data`, as `CATALOG_DATA` hands it to the components. */
  readonly catalogData = computed(() => this._state()?.data() ?? {});
  /** The phone: catalog controls take 44px targets. */
  readonly catalogTouch = computed(() => this.look() === "phone");
  /**
   * The overlay is a picker another connection opened (decision 0058 §5): drawn read-only, so
   * no key closes it and its key hints are not shown (the kernel would refuse `not_requester`).
   */
  protected readonly overlayForeign = computed(() =>
    this.overlay().some((id) => choosingLine((this.nodes()[id] as { props?: { requester?: unknown } } | undefined)?.props?.requester, this.ownConn()) !== null),
  );
  /**
   * "<client> is choosing…" while a question another connection asked is open (an overlay picker
   * or a turn's surface): the session's one input node says "choose above" with its keys to
   * everyone, so this client says who is choosing instead and draws no keys (decision 0058 §5).
   */
  protected readonly foreignChoosing = computed((): string | null => {
    const own = this.ownConn();
    for (const id of this.overlay()) {
      const line = choosingLine((this.nodes()[id] as { props?: { requester?: unknown } } | undefined)?.props?.requester, own);
      if (line) return line;
    }
    for (const t of this._state()?.state().turns ?? []) {
      if (t.settled) continue;
      for (const v of t.surfaces) {
        const line = choosingLine(v.requester, own);
        if (line) return line;
      }
    }
    return null;
  });
  protected readonly dock = computed(() => this.byType("dock")?.[1].children ?? []);
  /** Placed surfaces closed with ✕: gone for this session, nothing written (decision 0087). */
  private readonly dismissed = signal<ReadonlySet<string>>(new Set());
  private readonly live = (ids: string[] | undefined): string[] => (ids ?? []).filter((id) => !this.dismissed().has(id) && this.nodes()[id] !== undefined);
  /** Something is attached under tool rows or answers (decision 0124 §3): only then do those rows get the document. */
  protected readonly attaching = computed(() => hasAttached(this._state()?.ui()));
  protected readonly paneLeft = computed(() => this.live((this.root() as { left?: string[] } | undefined)?.left));
  protected readonly paneRight = computed(() => this.live((this.root() as { right?: string[] } | undefined)?.right));
  /** Panes this client hides for the session (plan 50, "show and hide each pane"): their mods keep running. */
  protected readonly paneHidden = signal<{ left: boolean; right: boolean }>({ left: false, right: false });
  /** A toggle per pane that holds a mod: `Left pane · 2`, pressed while it shows. */
  protected readonly paneSides = computed(() => {
    const doc = this.state()?.ui();
    const sides: { id: "left" | "right"; label: string; title: string }[] = [];
    for (const [id, ids] of [["left", this.paneLeft()], ["right", this.paneRight()]] as const) {
      if (ids.length === 0 || this.look() === "phone") continue;
      const names = doc ? ids.map((i) => this.chipLabel(doc, i)).join(" and ") : "";
      sides.push({ id, label: `${id === "left" ? "Left" : "Right"} pane · ${ids.length}`, title: `pane.${id} holds ${names}; hidden, its mods keep running` });
    }
    return sides;
  });

  protected togglePane(side: "left" | "right"): void {
    this.paneHidden.update((h) => ({ ...h, [side]: !h[side] }));
  }
  protected readonly band = computed(() => this.live(this.byType("dock")?.[1].band));
  /** `+N more` was pressed: every band row shows. */
  protected readonly bandOpen = signal(false);
  protected readonly bandShown = computed(() => (this.bandOpen() ? this.band() : this.band().slice(0, BAND_ROWS)));
  protected readonly bandMore = computed(() => this.band().length - this.bandShown().length);
  private readonly sheets = inject(KjSheetService);
  /** Root children no region claims: elements the host placed at the top level (an update notice, a toast). */
  protected readonly notices = computed(() => {
    const root = this.root();
    const regions = new Set(["banner", "thread", "input", "footer", "status", "overlay", "dock", "layout"]);
    return (root?.children ?? []).filter((id) => {
      const n = this.nodes()[id];
      return n !== undefined && !regions.has(n.type);
    });
  });
  protected readonly title = computed(() => this.head()?.title ?? this.address() ?? "Orrery");
  /** The composer's agent chip: the agent's name, never a session id (an address is not a name). */
  protected readonly agentLabel = computed(() => {
    const t = this.head()?.title?.trim();
    return t && !looksLikeId(t) ? t : "Orrery";
  });
  protected readonly fix = refusalFix;
  protected readonly bannerError = computed(() => this.bannerDoc()?.error ?? null);
  protected readonly markDef = computed(() => this._state()?.anims()["orrery"]);
  protected readonly agentState = computed(() => this.head()?.state ?? "idle");
  /** At rest the banner is the logo, in brand colours; grey `idle` is the status line's (decision 0113). */
  protected readonly bannerMark = computed(() => (this.agentState() === "idle" ? "static" : this.agentState()));
  protected readonly stateLabel = computed(() => this.head()?.stateLabel ?? "connecting");
  private readonly footer = computed(() => (this._state() ? footerNode(this._state()!.state()) : null));
  protected readonly model = computed(() => this.head()?.model ?? null);
  /** The session said who it is (its banner) and names no model: it has no provider (platform decision 0012 §7). */
  protected readonly noProvider = computed(() => !!this.bannerDoc() && !this.model());
  /** Nothing in the thread but the first-run welcome (or nothing at all). */
  protected readonly welcomeOnly = computed(() => {
    const s = this._state();
    if (!s) return true;
    const doc = s.ui();
    return s.items().every((it) => it.kind === "node" && (doc?.nodes[it.id] as { el?: unknown } | undefined)?.el === "firstrun");
  });
  protected readonly costLine = computed(() => this.head()?.cost ?? "");
  protected readonly footerFacts = computed(() => {
    const f = this.footer();
    const parts: string[] = [];
    if (f?.tokens != null) parts.push(`${from.kilo(f.tokens)} tok`);
    if (f?.micro_usd != null) parts.push(from.usd(f.micro_usd));
    if (f?.context && f.context.limit > 0) parts.push(`ctx ${Math.round((f.context.used / f.context.limit) * 100)}%`);
    const raw = this.footerRaw();
    if (typeof raw?.["agents"] === "number" && raw["agents"] > 0) parts.push(`${raw["agents"]} agent${raw["agents"] === 1 ? "" : "s"}`);
    if (typeof raw?.["tasks"] === "number" && raw["tasks"] > 0) parts.push(`${raw["tasks"]} background task${raw["tasks"] === 1 ? "" : "s"}`);
    return parts.join(" · ");
  });
  private readonly footerRaw = computed(() => this.footer() as unknown as Record<string, unknown> | null);
  protected readonly modeName = computed(() => (typeof this.footerRaw()?.["mode"] === "string" ? (this.footerRaw()!["mode"] as string) : null));
  protected readonly views = computed(() => this.footer()?.views ?? []);
  /** The footer's `ext_status` segments, in the order they were first set (decision 0083 §3). */
  protected readonly extStatus = computed(() => {
    const segs = this.footerRaw()?.["ext_status"];
    return Array.isArray(segs) ? (segs as { ext: string; key: string; text: string }[]).filter((x) => typeof x.text === "string" && x.text !== "") : [];
  });
  /** Every segment, for the tooltip when some are dropped. */
  protected readonly extTitle = computed(() => this.extStatus().map((x) => `${x.ext} · ${x.text}`).join("  "));
  protected readonly currentView = computed(() => (this.footerRaw()?.["view"] as string | undefined) ?? "main");
  protected readonly queueNote = computed(() => {
    const s = this._state();
    if (!s) return "";
    if (s.queue().length > 0) return `${s.queue().length} queued · they run after this turn`;
    return s.live() ? "queued messages run after this turn" : "Enter to send · / commands";
  });
  protected readonly inputMode = computed(() => this.inputNode()?.mode ?? "prompt");
  protected readonly inputLabel = computed(() => this.inputNode()?.label ?? null);
  protected readonly inputHint = computed(() => this.inputNode()?.hint ?? null);
  private readonly inputRaw = computed(() => this.inputNode() as unknown as Record<string, unknown> | null);
  /** While a question is open: the ask's placeholder and whether the answer spans lines (decision 0083 §1). */
  readonly answerInput = computed(() => {
    if (this.inputMode() !== "answer") return null;
    const p = this.inputRaw()?.["placeholder"];
    return { placeholder: typeof p === "string" ? p : null, multiline: this.inputRaw()?.["multiline"] === true };
  });
  protected readonly hintParts = hintParts;
  /** An extension's bound keys, after the host's hint, at an idle prompt only (decision 0083 §4). */
  protected readonly boundHints = computed(() =>
    this.inputMode() === "prompt" && !this._state()?.live() ? boundHints(this.inputRaw()?.["keys"]) : [],
  );
  /** The overlay's keys: the harness's hint for it, else Esc closes it. */
  protected readonly overlayKeys = computed(() => {
    const parts = hintParts(this.inputHint());
    return parts.some((p) => p.keys) ? parts : [{ keys: "Esc", text: "close" }];
  });
  /**
   * The host's placeholder; with none, the design's. The phone always says "Steer the agent…"
   * (PhoneApp-00) unless a flow is asking (the input has a label): the composer steers the run.
   */
  protected readonly placeholder = computed(() => {
    const choosing = this.foreignChoosing();
    if (choosing) return choosing;
    const host = this.inputNode()?.placeholder;
    if (this.look() === "phone") return this.inputLabel() && host ? host : "Steer the agent…";
    return host ?? (this.look() === "agent" ? `Message ${this.agentLabel()} · / command · ↵ send · ⇧↵ newline` : "Message…   / commands · Enter to send");
  });
  /** The host offers `/model`: the model chip opens its picker. */
  protected readonly canPickModel = computed(() => (this.inputNode()?.commands ?? []).some((c) => c.name === "/model"));
  protected readonly ctxPct = computed(() => this.head()?.ctxPct ?? null);
  protected readonly tokLabel = computed(() => {
    const t = this.footer()?.tokens;
    return t != null ? `${from.kilo(t)} tok` : null;
  });
  protected readonly costLabel = computed(() => {
    const c = this.footer()?.micro_usd;
    return c != null ? from.usd(c) : null;
  });
  /** App-00's `tok · $ · ctx n%` chip. */
  protected readonly metaParts = computed(() => [this.tokLabel(), this.costLabel(), this.ctxPct() !== null ? `ctx ${this.ctxPct()}%` : null].filter((x): x is string => x !== null));
  protected readonly commands = computed((): KjSlashCommand[] =>
    (this.inputNode()?.commands ?? []).map((c) => ({ name: c.name, label: c.name, description: [c.args, c.summary].filter(Boolean).join(" — ") })),
  );
  protected readonly firstPending = computed(() => this._state()?.pending()[0]?.id ?? null);
  protected readonly hostTheme = hostTheme;
  /** The page's theme above the chat (`data-theme`), followed as it changes: what `inherit` draws the mark in. */
  private readonly page = signal<string | null>(null);
  protected readonly markTheme = computed(() => animTheme(this.theme(), prefersDark(), this.page()));

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** The last `prompt.stage` put in the composer, by its `seq` (decision 0124 §7). */
  private stagedSeq = 0;

  constructor() {
    // Text an extension staged goes in the composer once; the person sends it.
    effect(() => {
      const staged = this.inputNode()?.staged;
      if (staged && staged.seq > this.stagedSeq) {
        this.stagedSeq = staged.seq;
        // Emptied under a question, a message being typed would lose its keys to it.
        untracked(() => {
          if (staged.text.trim() || !this.firstPending()) this.draft.set(staged.text);
        });
      }
    });
    const destroy = inject(DestroyRef);
    afterNextRender(() => {
      const read = () => this.page.set(pageTheme(this.host.nativeElement.parentElement));
      read();
      if (typeof MutationObserver !== "function") return;
      const watch = new MutationObserver(read);
      watch.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"], subtree: true });
      destroy.onDestroy(() => watch.disconnect());
    });
    destroy.onDestroy(() => this.owned?.stop());
    effect(() => {
      const shared = this.chatState();
      const conn = this.connection();
      untracked(() => this.attach(shared, conn));
    });
    // Follow the newest item unless the person scrolled up: measured once
    // after the render, written in the write phase (no read after a write).
    afterRenderEffect({
      earlyRead: () => {
        this._state()?.items();
        const el = this.threadEl()?.nativeElement;
        if (!el || !untracked(this.following)) return null;
        return el.scrollHeight - el.clientHeight - el.scrollTop > 1 ? el.scrollHeight : null;
      },
      write: (to) => {
        const v = to();
        const el = this.threadEl()?.nativeElement;
        if (el && v !== null) el.scrollTop = v;
      },
    });
    // A picker opens with its row under the cursor focused (↑↓ move, Enter
    // chooses, Esc closes) — when this chat is the one the person is in.
    let open = false;
    afterRenderEffect(() => {
      const now = this.overlay().length > 0;
      if (now === open || !this.host.nativeElement.isConnected) return;
      open = now;
      if (!now) return;
      const active = document.activeElement;
      const host = this.host.nativeElement;
      if (active && active !== document.body && !host.contains(active)) return;
      const row = host.querySelector<HTMLElement>(".overlay [role=option][aria-selected='true']:not([disabled])") ?? host.querySelector<HTMLElement>(".overlay [aria-selected='true']:not([disabled])") ?? host.querySelector<HTMLElement>(".overlay button:not([disabled])");
      row?.focus();
    });
    // The rail asked for a file's diff: bring its edits into view.
    effect(() => {
      const f = this._state()?.focus();
      if (!f) return;
      this.following.set(false);
      queueMicrotask(() => {
        const items = this.threadEl()?.nativeElement.querySelectorAll<HTMLElement>("orrery-transcript-item") ?? [];
        const el = [...items].find((x) => x.dataset["key"] === f.key);
        if (el && typeof el.scrollIntoView === "function") el.scrollIntoView({ block: "start", behavior: "smooth" });
      });
    });
    // Tell the host app about each notify element once.
    effect(() => {
      for (const [id, n] of Object.entries(this.nodes())) {
        if (n.type !== "element" || (n as { el?: unknown }).el !== "notify" || this.notifiedIds.has(id)) continue;
        this.notifiedIds.add(id);
        const p = ((n as { props?: Record<string, unknown> }).props ?? {}) as { title?: string; body?: string; off?: boolean };
        if (!p.off) untracked(() => this.notified.emit({ title: p.title ?? "Orrery", body: p.body ?? "" }));
      }
    });
    if (typeof document !== "undefined") {
      const onKey = (e: KeyboardEvent) => this.onKey(e);
      document.addEventListener("keydown", onKey);
      destroy.onDestroy(() => document.removeEventListener("keydown", onKey));
    }
  }

  private attach(shared: ChatState | null, conn: ChatConnection | null): void {
    this.owned?.stop();
    this.owned = null;
    this.notifiedIds = new Set();
    if (shared) {
      this._state.set(shared);
    } else if (conn) {
      const s = new ChatState(conn);
      this.owned = s;
      this._state.set(s);
      void s.run();
    } else {
      this._state.set(null);
      return;
    }
    this.ready.emit(this._state()!);
  }

  protected onSend(text: string): void {
    const s = this._state();
    if (!s) return;
    const parts = this.files().map((f) => f.part);
    void s.send(text, parts);
    this.draft.set("");
    this.files.set([]);
    this.attachError.set(null);
    this.following.set(true);
  }

  /** Send: what is typed, with the files; files alone are a message too. */
  protected sendNow(): void {
    if (!this.canSend()) return;
    this.onSend(this.draft());
  }

  /** Open the system file picker. */
  protected pickFiles(): void {
    this.filePick()?.nativeElement.click();
  }

  protected onFiles(e: Event): void {
    const el = e.target as HTMLInputElement;
    const picked = [...(el.files ?? [])];
    el.value = "";
    void this.attachFiles(picked);
  }

  protected removeFile(index: number): void {
    this.files.set(this.files().filter((_, i) => i !== index));
    this.attachError.set(null);
  }

  /**
   * Add files to the next message (the picker, a paste, a drop). One over
   * the limit is not added, and the composer says why in place.
   */
  async attachFiles(picked: readonly File[]): Promise<void> {
    this.attachError.set(null);
    let total = this.files().reduce((n, f) => n + f.size, 0);
    const added: AttachedFile[] = [];
    for (const file of picked) {
      if (file.size > MAX_FILE_BYTES) {
        this.attachError.set(`${file.name} is ${sizeText(file.size)}: files up to ${sizeText(MAX_FILE_BYTES)} can be attached`);
        continue;
      }
      if (total + file.size > MAX_MESSAGE_BYTES) {
        this.attachError.set(
          `${file.name} would make this message ${sizeText(total + file.size)}: one message takes up to ${sizeText(MAX_MESSAGE_BYTES)}; send it in the next one`,
        );
        continue;
      }
      total += file.size;
      const base64 = await base64Of(file);
      added.push({ name: file.name, size: file.size, sizeText: sizeText(file.size), part: filePart(file.name, file.type || "application/octet-stream", base64) });
    }
    if (added.length > 0) this.files.set([...this.files(), ...added]);
  }

  protected sendSecret(): void {
    const v = this.secret();
    if (!v) return;
    // A secret goes as typed and is never kept: not echoed, not queued.
    void this._state()?.connection.submit(v);
    this.secret.set("");
  }

  /** The message that started each turn: what Retry sends again. */
  protected readonly prompts = computed(() => {
    const out = new Map<string, string>();
    for (const i of this._state()?.items() ?? []) if (i.kind === "user" && !i.steer && !out.has(i.turn)) out.set(i.turn, i.text);
    return out;
  });

  /** Tool rows a person opened, by card key (App-00 rows fold one by one); one set per card, kept while it holds. */
  private openSets = new Map<string, ReadonlySet<string>>();
  protected readonly rowsOpen = computed(() => {
    const s = this._state();
    const t = s?.toggled() ?? new Set<string>();
    const grouped = new Map<string, Set<string>>();
    if (s && t.size > 0) {
      for (const it of s.items()) {
        if (it.kind !== "tools") continue;
        const rows = new Set<string>();
        for (const k of t) if (k.startsWith(`${it.key}#`)) rows.add(k.slice(it.key.length + 1));
        if (rows.size > 0) grouped.set(it.key, rows);
      }
    }
    const out = new Map<string, ReadonlySet<string>>();
    for (const [card, rows] of grouped) {
      const was = this.openSets.get(card);
      out.set(card, was && was.size === rows.size && [...rows].every((r) => was.has(r)) ? was : rows);
    }
    this.openSets = out;
    return out;
  });

  protected onMessage(m: MessageAction): void {
    if (m.action === "copy") {
      if (typeof navigator !== "undefined" && navigator.clipboard) void navigator.clipboard.writeText(m.text).catch(() => undefined);
    } else if (m.action === "edit") {
      this.draft.set(m.text);
      this.focusComposer();
    } else {
      void this._state()?.send(m.text);
      this.following.set(true);
    }
    this.messageAction.emit(m);
  }

  /** `/model`, as if typed: the host opens its model picker. */
  /** The model chip opens `/model`'s picker; pressed while it is open, it closes it. */
  protected pickModel(): void {
    if (this.overlay().length > 0) return this.closeOverlay();
    this.onSend("/model");
  }

  /** Close what the overlay shows (decision 0005): `close` on its node; the flow that put it up ends. */
  private closeOverlay(): void {
    const id = this.overlay()[0];
    if (id && !this.overlayForeign()) void this._state()?.uiIntent(id, "close", null);
  }

  protected openCommands(): void {
    const commands = (this.inputNode()?.commands ?? []).map((c) => ({ name: c.name, summary: c.summary ?? "" }));
    this.commandsRequest.emit({
      commands,
      pick: (name) => {
        this.draft.set(`${name} `);
        this.focusComposer();
      },
    });
  }

  private focusComposer(): void {
    queueMicrotask(() => this.host.nativeElement.querySelector<HTMLTextAreaElement>(".dockwrap textarea")?.focus());
  }

  protected onAnswer(e: { prompt: string; answer: ConsentAnswer }): void {
    void this._state()?.answer(e.prompt, e.answer);
  }

  protected onIntent(e: { surface: string; value: unknown }): void {
    void this._state()?.intent(e.surface, e.value);
  }

  protected dismissPlaced(id: string): void {
    this.dismissed.set(new Set([...this.dismissed(), id]));
  }

  /** A phone pane chip's words: the pane's title, else who placed it. */
  /** The tab picked in each pane, by side: kept while it is there, so a pane reopens on it. */
  private readonly paneTab = signal<{ left: string | null; right: string | null }>({ left: null, right: null });

  /** The surface a pane of tabs shows: the one picked, else the first. */
  protected shownTab(side: "left" | "right"): string | null {
    const ids = side === "left" ? this.paneLeft() : this.paneRight();
    const picked = this.paneTab()[side];
    return picked !== null && ids.includes(picked) ? picked : (ids[0] ?? null);
  }

  protected pickTab(side: "left" | "right", id: string): void {
    this.paneTab.update((t) => ({ ...t, [side]: id }));
  }

  /** ← → (and Home, End) move between a pane's tabs, as the design's tablist does. */
  protected tabKey(e: KeyboardEvent, side: "left" | "right"): void {
    const ids = side === "left" ? this.paneLeft() : this.paneRight();
    const at = ids.indexOf(this.shownTab(side) ?? "");
    const to = e.key === "ArrowRight" ? (at + 1) % ids.length : e.key === "ArrowLeft" ? (at - 1 + ids.length) % ids.length : e.key === "Home" ? 0 : e.key === "End" ? ids.length - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    this.pickTab(side, ids[to]!);
    const tabs = (e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('[role="tab"]');
    queueMicrotask(() => tabs[to]?.focus());
  }

  protected chipLabel(doc: UiDoc, id: string): string {
    const p = doc.placed?.[id];
    return p?.title || (p ? ownerLabel(p.owner) : id);
  }

  /** The phone: a pane opens as a bottom sheet over the chat; it follows the live document. */
  protected openPane(id: string): void {
    const data: PlacedSheetData = { doc: this.ui, id, theme: hostTheme(this.theme()), intent: (e) => this.onIntent(e), act: (e) => this.onAct(e), data: this.catalogData };
    this.sheets.open(OrreryPlacedSheetComponent, { data, detent: "half", ariaLabel: this.chipLabel(this.ui()!, id) });
  }

  /** A welcome suggestion: into the composer, to edit or send. */
  protected onFill(text: string): void {
    this.draft.set(text);
    this.focusComposer();
  }

  protected onAct(e: UiAction): void {
    void this._state()?.uiIntent(e.node, e.action, e.value);
  }

  protected stop(): void {
    void this._state()?.cancel();
  }

  protected viewState(v: string): string {
    return this.footer()?.view_states?.[v] ?? "running";
  }

  protected switchView(v: string): void {
    void this._state()?.uiIntent("tasks", "view.switch", v === "main" ? { agent: null } : { agent: v });
  }

  protected onScroll(): void {
    const el = this.threadEl()?.nativeElement;
    if (!el) return;
    this.following.set(el.scrollHeight - el.scrollTop - el.clientHeight < 48);
  }

  protected toBottom(): void {
    const el = this.threadEl()?.nativeElement;
    if (el) el.scrollTop = el.scrollHeight;
    this.following.set(true);
  }

  /**
   * Esc stops a turn in flight, or closes the overlay (decision 0005) — in
   * the chat the person is in: its composer or transcript holds the focus,
   * and it is on screen. A host app embeds several chats (one per tab); Esc
   * elsewhere in the app, or in another chat, leaves this one running.
   */
  private onKey(e: KeyboardEvent): void {
    const s = this._state();
    if (!s) return;
    if (e.ctrlKey && e.key === "o" && this.ownsFocus() && s.toggleMarker()) {
      e.preventDefault();
      return;
    }
    if (e.key !== "Escape") {
      // A key an extension bound (decision 0083 §4) runs its command, in the chat the person is in.
      const command = this.ownsFocus() ? boundCommand(this.inputRaw()?.["keys"], e) : null;
      if (command) {
        e.preventDefault();
        void s.send(`/${command}`);
      }
      return;
    }
    // An open overlay takes Esc while this chat holds the focus, or while
    // nothing does (a click on the page) and this chat is on screen.
    const loose = document.activeElement === null || document.activeElement === document.body;
    if (this.overlay().length > 0 && (this.ownsFocus() || (loose && shown(this.host.nativeElement)))) {
      e.preventDefault();
      this.closeOverlay();
      return;
    }
    if (!this.ownsFocus()) return;
    // Esc on an empty, idle prompt dismisses the newest notice on screen (decision 0083 §2).
    const notice = this.host.nativeElement.querySelector<HTMLElement>(".notice[data-id]")?.dataset["id"];
    if (!s.live() && this.draft() === "" && notice) {
      e.preventDefault();
      void s.uiIntent("notices", "dismiss", notice);
      return;
    }
    // A question another connection asked is its to close (decision 0058 §5): the kernel refuses this Esc.
    if (s.live() && !this.foreignChoosing()) void s.cancel();
  }

  /** Whether the focus is inside this chat and the chat is shown. */
  private ownsFocus(): boolean {
    return holdsFocus(this.host.nativeElement);
  }
}
