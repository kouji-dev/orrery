/**
 * `orrery-consent`: the permission card (Tier 1 `consent`, harness decision
 * 0041). The command, why it asks, three answers — Allow once, Always, Deny —
 * and their keys, `Y` `A` `N`, live whenever focus is not in a text field —
 * and, inside an `orrery-chat`, only while that chat holds the focus and is
 * shown (a hidden tab's prompt is never answered from elsewhere). When the
 * card becomes the one the keys answer in the chat the person is in, it takes
 * the focus so `Y` `A` `N` work at once, and gives it back when it goes.
 * Asked on every screen; the first answer wins and every screen shows it
 * settled, so after a click the card waits for the host's word rather than
 * deciding by itself.
 */

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  booleanAttribute,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
} from "@angular/core";
import { KjButtonComponent, KjKbdComponent } from "@kouji-ui/components";

import type { ConsentAnswer } from "./connection";
import { holdsFocus, shown } from "./focus";
import type { TranscriptItem } from "./transcript";

type ConsentItem = Extract<TranscriptItem, { kind: "consent" }>;

/** The keys, as the design draws them. */
export const CONSENT_KEYS: Record<string, ConsentAnswer> = { y: "allow-once", a: "allow-always", n: "deny" };

function editable(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || typeof el.tagName !== "string") return false;
  return el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName);
}

@Component({
  selector: "orrery-consent",
  standalone: true,
  imports: [KjButtonComponent, KjKbdComponent],
  changeDetection: ChangeDetectionStrategy.OnPush,
  host: {
    role: "region",
    "aria-label": "Permission request",
    "[attr.data-prompt]": "item().prompt.id",
    "[attr.aria-busy]": "item().answering",
    tabindex: "-1",
    "(document:keydown)": "onKey($event)",
  },
  template: `
    <div class="head">
      <span class="pulse" aria-hidden="true"></span>
      <span class="title">{{ item().title }}</span>
      <span class="meta">
        @if (secondsLeft() !== null) {
          <span class="left">{{ secondsLeft() }} s left</span>
        }
        @if (item().queued > 0) {
          <span class="queued">+{{ item().queued }} queued</span>
        }
        <span class="every">asked on every screen · first answer wins</span>
      </span>
    </div>
    <div class="body">
      <div class="cmd">
        <span class="line">{{ item().cmd }}</span>
        @if (item().detail !== item().cmd) {
          <div class="detail">{{ item().detail }}</div>
        }
      </div>
      <div class="actions">
        <kj-button kjVariant="default" kjSize="sm" [kjDisabled]="item().answering" [kjLoading]="item().answering && chosen() === 'allow-once'" (click)="choose('allow-once')">Allow once</kj-button>
        <kj-button kjVariant="outline" kjSize="sm" [kjDisabled]="item().answering" [kjLoading]="item().answering && chosen() === 'allow-always'" (click)="choose('allow-always')">{{ alwaysLabel() }}</kj-button>
        <kj-button kjVariant="destructive" kjSize="sm" [kjDisabled]="item().answering" [kjLoading]="item().answering && chosen() === 'deny'" (click)="choose('deny')">Deny</kj-button>
        @if (keys()) {
          <span class="keys" aria-label="Keys: Y allow once, A always, N deny">
            <kj-kbd kjSize="sm">Y</kj-kbd><kj-kbd kjSize="sm">A</kj-kbd><kj-kbd kjSize="sm">N</kj-kbd>
          </span>
        }
      </div>
      @if (item().answering) {
        <div class="wait" role="status">answered · waiting for the session to settle it</div>
      }
    </div>
  `,
  styles: [
    `
      :host { display: block; outline: none; border: 1px solid color-mix(in oklch, var(--oc-attn), transparent 55%); border-radius: var(--oc-r-md); background: var(--oc-panel); overflow: hidden; container-type: inline-size; }
      .head { display: flex; align-items: center; gap: 9px; padding: 8px 12px; background: color-mix(in oklch, var(--oc-attn), transparent 88%); border-bottom: 1px solid color-mix(in oklch, var(--oc-attn), transparent 70%); }
      .pulse { width: 8px; height: 8px; flex-shrink: 0; border-radius: 50%; background: var(--oc-attn); animation: oc-pulse 1.1s ease-in-out infinite; }
      .title { font-size: 13px; font-weight: 500; }
      .meta { margin-left: auto; display: flex; gap: 8px; align-items: baseline; font-size: 12px; color: var(--oc-ink-3); min-width: 0; }
      .left, .queued { font: 12px var(--oc-font-mono); color: var(--oc-ink-4); white-space: nowrap; }
      .every { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .body { padding: 12px; display: flex; flex-direction: column; gap: 12px; }
      .cmd { padding: 9px 11px; border-radius: var(--oc-r-sm); background: var(--oc-code-bg); border: 1px solid var(--oc-hair); font: 13px/18px var(--oc-font-mono); overflow-wrap: anywhere; }
      .detail { color: var(--oc-ink-4); font-size: 12px; }
      .actions { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; }
      .keys { margin-left: auto; display: flex; gap: 6px; }
      .wait { font: 12px var(--oc-font-mono); color: var(--oc-ink-3); }
      @keyframes oc-pulse { 0%, 100% { opacity: 1 } 50% { opacity: .55 } }
      /* A phone: the answers are full-width, 48 px tall, the keys hidden (no keyboard). */
      @container (max-width: 480px) {
        .every { display: none; }
        .actions { flex-direction: column; align-items: stretch; }
        .actions ::ng-deep .kj-button { width: 100%; min-height: 48px; justify-content: center; }
        .keys { display: none; }
      }
    `,
  ],
})
export class OrreryConsentComponent {
  readonly item = input.required<ConsentItem>();
  /** Whether the keys answer this card: only the first pending prompt's card listens. */
  readonly keys = input(true, { transform: booleanAttribute });
  /** The "Always" button's words: the scope the host would remember it for. */
  readonly alwaysLabel = input("Always");
  readonly answer = output<{ prompt: string; answer: ConsentAnswer }>();

  protected readonly chosen = signal<ConsentAnswer | null>(null);
  private readonly shownAt = Date.now();
  private readonly now = signal(Date.now());
  protected readonly secondsLeft = computed(() => {
    const d = this.item().prompt.deadline_ms;
    if (!d || d <= 0) return null;
    return Math.max(0, Math.ceil((d - (this.now() - this.shownAt)) / 1000));
  });

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  /** Where the focus was when the card took it, to give it back. */
  private returnTo: HTMLElement | null = null;

  constructor() {
    const destroy = inject(DestroyRef);
    if (typeof setInterval !== "undefined") {
      const id = setInterval(() => this.now.set(Date.now()), 1000);
      destroy.onDestroy(() => clearInterval(id));
    }
    // The keys moved to this card: take the focus if its chat holds it.
    effect(() => {
      if (!this.keys()) return;
      queueMicrotask(() => this.takeFocus());
    });
    destroy.onDestroy(() => this.giveFocusBack());
  }

  /** The chat this card is drawn in, if any. */
  private chat(): HTMLElement | null {
    return this.host.nativeElement.closest<HTMLElement>("orrery-chat");
  }

  private takeFocus(): void {
    const el = this.host.nativeElement;
    const chat = this.chat();
    if (!this.keys() || !chat || !holdsFocus(chat) || el.contains(document.activeElement)) return;
    this.returnTo = document.activeElement as HTMLElement;
    el.focus({ preventScroll: true });
  }

  private giveFocusBack(): void {
    const back = this.returnTo;
    this.returnTo = null;
    if (!back || !back.isConnected) return;
    const active = document.activeElement;
    if (active && active !== document.body && !this.host.nativeElement.contains(active)) return;
    back.focus({ preventScroll: true });
  }

  choose(answer: ConsentAnswer): void {
    if (this.item().answering) return;
    this.chosen.set(answer);
    this.answer.emit({ prompt: this.item().prompt.id, answer });
  }

  onKey(e: KeyboardEvent): void {
    if (!this.keys() || e.ctrlKey || e.metaKey || e.altKey || editable(e.target)) return;
    const a = CONSENT_KEYS[e.key.toLowerCase()];
    if (!a || !this.mine()) return;
    e.preventDefault();
    this.choose(a);
  }

  /** Whether a key on the page is for this card: its chat holds the focus and is shown. */
  private mine(): boolean {
    const chat = this.chat();
    return chat ? holdsFocus(chat) : shown(this.host.nativeElement);
  }
}
