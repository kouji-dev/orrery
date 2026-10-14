import { ChangeDetectionStrategy, Component, computed, DestroyRef, inject, signal } from "@angular/core";
import { KjButtonComponent, KjDialogComponent } from "@kouji-ui/components";
import { IconComponent } from "../shared/icon.component";
import { RichEditorComponent } from "../shared/rich-editor/rich-editor.component";
import { SelectComponent } from "../shared/select.component";
import { VersionService } from "../shared/version.service";
import { UiStore } from "../ui/ui.store";
import { buildFeedbackMailto, FEEDBACK_KINDS, type FeedbackKind, htmlToPlainText, MAILTO_MAX } from "./feedback-mail";

/**
 * "Send feedback" — opened from the status bar. Hands a prefilled `mailto:` to
 * the user's own mail app (see feedback-mail.ts): no server, plain text only,
 * images are not supported.
 */
@Component({
  selector: "app-feedback-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [IconComponent, KjButtonComponent, KjDialogComponent, RichEditorComponent, SelectComponent],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Send feedback" },
  template: `
    <kj-dialog-shell>
      <div class="kj-dialog rise">
        <div class="pane-head" style="padding:var(--sp-6) var(--sp-7)">
          <app-icon name="chat" size="sm" color="var(--ink-3)" />
          <h1 style="white-space:nowrap">Send feedback</h1>
        </div>

        <div style="padding:var(--sp-7);display:flex;flex-direction:column;gap:var(--sp-5)">
          <div>
            <label class="field-label">Type</label>
            <app-select class="fb-kind" [value]="kind()" [options]="kinds" placeholder="Select a type…"
              (valueChange)="kind.set($any($event))" />
          </div>
          <div>
            <label class="field-label">Message</label>
            <app-rich-editor class="fb-editor" [value]="html()" (valueChange)="html.set($event)"
              placeholder="What would you like to tell us? Links are welcome; images aren't supported."
              [compact]="true" [minHeight]="140" />
          </div>
          <div class="fb-note">
            Opens your email app with this message addressed to the Orrery team — you send it from there.
            @if (tooLong()) {
              <span class="fb-err">Too long for an email link — shorten it a little.</span>
            }
          </div>
        </div>

        <div style="padding:var(--sp-6) var(--sp-7);border-top:1px solid var(--hair);display:flex;justify-content:flex-end;gap:var(--sp-4)">
          <kj-button kjVariant="outline" (click)="ui.feedbackOpen.set(false)">Cancel</kj-button>
          <kj-button class="fb-send" kjVariant="default" [kjDisabled]="!canSend()" (click)="send()">
            <app-icon name="ext" size="sm" />Open in email app
          </kj-button>
        </div>
      </div>
    </kj-dialog-shell>
  `,
  styles: [
    `
      .kj-dialog {
        width: round(calc(520px * var(--density)), 1px);
      }
      .fb-note {
        font-size: var(--fs-meta);
        color: var(--ink-3);
        line-height: 1.5;
        display: flex;
        flex-direction: column;
        gap: var(--sp-2);
      }
      .fb-err {
        color: var(--st-blocked);
      }
    `,
  ],
})
export class FeedbackModalComponent {
  readonly ui = inject(UiStore);
  private readonly version = inject(VersionService);

  readonly kinds = FEEDBACK_KINDS.map((k) => ({ value: k.value, label: k.label }));
  readonly kind = signal<FeedbackKind | "">("");
  readonly html = signal("");

  private readonly mailto = computed(() => {
    const kind = this.kind();
    return kind ? buildFeedbackMailto(kind, this.html(), this.version.version()) : "";
  });
  readonly tooLong = computed(() => this.mailto().length > MAILTO_MAX);
  readonly canSend = computed(() => !!this.kind() && htmlToPlainText(this.html()).length > 0 && !this.tooLong());

  constructor() {
    // Esc / outside-click close the overlay, not the store — keep them in step.
    inject(DestroyRef).onDestroy(() => this.ui.feedbackOpen.set(false));
  }

  send(): void {
    const url = this.mailto();
    if (!this.canSend()) return;
    // window.open is blocked in the Tauri webview — route through the opener plugin.
    import("@tauri-apps/plugin-opener")
      .then((m) => m.openUrl(url))
      .catch(() => window.open(url, "_blank"));
    this.ui.feedbackOpen.set(false);
    this.ui.flash("opened your email app");
  }
}
