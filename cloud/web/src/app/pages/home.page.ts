import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { RouterLink } from "@angular/router";
import { KjButtonComponent } from "@kouji-ui/components";
import { KjIconDirective } from "@kouji-ui/core";

import type { SessionView } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { UiStore } from "../state/ui.store";
import { DotComponent } from "../ui/dot.component";

/** Active first (anything not done or failed), then Earlier (design/PhoneApp-02). */
export function splitSessions(list: readonly SessionView[]): { active: SessionView[]; earlier: SessionView[] } {
  const done = (s: SessionView) => s.state === "done" || s.state === "failed";
  return { active: list.filter((s) => !done(s)), earlier: list.filter(done) };
}

/**
 * Sessions (`/sessions`): every session, the ones waiting for you first. The
 * phone's Home (design/PhoneApp-02); on a desktop the same list sits behind
 * the Sessions nav when no session is open.
 */
@Component({
  selector: "cw-home-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [RouterLink, KjButtonComponent, KjIconDirective, DotComponent],
  host: { class: "page home-page" },
  template: `
    <div class="page-head desk-only">
      <div class="head-text">
        <h1>Sessions</h1>
        <p>Every session on every machine. Open one to follow it and answer it from here.</p>
      </div>
      <div class="head-actions">
        <kj-button kjVariant="default" (click)="ui.openNewSession()"><i kjIcon="plus" class="ico-13"></i>New session</kj-button>
      </div>
    </div>
    <div class="cw-scroll phone-list">
      @if (store.load() === 'failed') {
        <div class="state-card m16" role="alert"><b>Could not load your sessions.</b><span>{{ store.error() }}</span>
          <kj-button kjVariant="outline" (click)="store.refresh()">Try again</kj-button></div>
      }
      @for (s of store.needs(); track s.key) {
        <a class="needs-card" [routerLink]="['/sessions', s.machine, s.id]" [queryParams]="{ review: 1 }">
          <span class="nc-top"><span class="attn-dot big"></span><span class="eyebrow attn">Needs you</span><span class="push mono small muted">{{ s.last }}</span></span>
          <span class="lh"><b class="w500">{{ s.id }}</b> on {{ s.machineName }} is waiting for your answer</span>
          <span class="btn-look primary big">Review</span>
        </a>
      }
      @if (store.load() === 'loading') {
        @for (i of [1, 2, 3]; track i) { <div class="s-row skeleton"></div> }
      } @else if (store.sessions().length === 0 && store.load() === 'ready') {
        <div class="state-card m16"><b>No sessions yet.</b><span>Start one here, or run <code class="cw-code">orrery</code> on any of your machines: it shows up in this list.</span></div>
      } @else {
        @if (groups().active.length > 0) {
          <div class="p-eyebrow">Active</div>
          @for (x of groups().active; track x.key) {
            <a class="s-row" [routerLink]="['/sessions', x.machine, x.id]">
              <cw-dot [state]="x.state" />
              <span class="s-text">
                <span class="s-top"><b class="w500">{{ x.id }}</b><span class="st small" [attr.data-state]="x.state">{{ x.label }}</span></span>
                <span class="s-prev">{{ x.title }}</span>
                <span class="mono small faint">{{ short(x.repo) }} · {{ x.machineName }} · {{ x.agent }}</span>
              </span>
              <span class="mono small faint">{{ x.last }}</span>
              <i kjIcon="chevron-right" class="ico-15 faint"></i>
            </a>
          }
        }
        @if (groups().earlier.length > 0) {
          <div class="p-eyebrow">Earlier</div>
          @for (x of groups().earlier; track x.key) {
            <a class="s-row" [routerLink]="['/sessions', x.machine, x.id]">
              <cw-dot [state]="x.state" />
              <span class="s-text">
                <span class="s-top"><b class="w500">{{ x.id }}</b><span class="st small" [attr.data-state]="x.state">{{ x.label }}</span></span>
                <span class="s-prev">{{ x.title }}</span>
                <span class="mono small faint">{{ short(x.repo) }} · {{ x.machineName }} · {{ x.agent }}</span>
              </span>
              <span class="mono small faint">{{ x.last }}</span>
              <i kjIcon="chevron-right" class="ico-15 faint"></i>
            </a>
          }
        }
      }
      <div class="p-pad phone-only"><kj-button kjVariant="outline" class="full big" (click)="ui.openNewSession()">+ New session</kj-button></div>
    </div>
  `,
})
export class HomePage {
  protected readonly store = inject(CloudStore);
  protected readonly ui = inject(UiStore);
  protected readonly groups = computed(() => splitSessions(this.store.sessions()));

  constructor() {
    this.ui.crumbs.set(["Sessions"]);
  }

  protected short(repo: string): string {
    return repo.split("/").pop() ?? repo;
  }
}
