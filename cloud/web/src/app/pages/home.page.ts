import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { NgTemplateOutlet } from "@angular/common";
import { RouterLink } from "@angular/router";
import {
  KjAlertActionsComponent,
  KjAlertComponent,
  KjAlertDescriptionComponent,
  KjAlertTitleComponent,
  KjButtonComponent,
  KjSkeletonComponent,
} from "@kouji-ui/components";
import { KjIconDirective } from "@kouji-ui/core";

import type { SessionView } from "../lib/views";
import { CloudStore } from "../state/cloud.store";
import { LayoutService } from "../state/layout";
import { UiStore } from "../state/ui.store";
import { DotComponent } from "../ui/dot.component";

/** Active first (anything not done or failed), then Earlier (design/PhoneApp-02). */
export function splitSessions(list: readonly SessionView[]): { active: SessionView[]; earlier: SessionView[] } {
  const done = (s: SessionView) => s.state === "done" || s.state === "failed";
  return { active: list.filter((s) => !done(s)), earlier: list.filter(done) };
}

/**
 * Sessions (`/sessions`): every session, the ones waiting for you first. The
 * phone's Home (design/PhoneApp-02). On a desktop no artboard draws the list
 * (the prototype's Sessions opens the first session), so it takes the
 * Machines page's recipes: the needs-you banner and the sessions table
 * (design/CloudApp-01), at desktop density.
 */
@Component({
  selector: "cw-home-page",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [NgTemplateOutlet, RouterLink, KjAlertComponent, KjAlertTitleComponent, KjAlertDescriptionComponent, KjAlertActionsComponent, KjButtonComponent, KjSkeletonComponent, KjIconDirective, DotComponent],
  host: { class: "page home-page" },
  template: `
    <ng-template #failedTpl>
      <kj-alert class="load-error" kjVariant="error" kjSize="sm" kjAlertRole="alert">
        <kj-alert-title>Could not load your sessions.</kj-alert-title>
        <kj-alert-description>{{ store.error() }}</kj-alert-description>
        <kj-alert-actions><kj-button kjVariant="outline" (click)="store.refresh()">Try again</kj-button></kj-alert-actions>
      </kj-alert>
    </ng-template>
    @if (!layout.phone()) {
      <div class="page-head">
        <div class="head-text">
          <h1>Sessions</h1>
          <p>Every session on every machine. Open one to follow it and answer it from here.</p>
        </div>
        <div class="head-actions">
          <kj-button kjVariant="default" (click)="ui.openNewSession()"><i kjIcon="plus" class="ico-13"></i>New session</kj-button>
        </div>
      </div>
      <div class="cw-scroll content-col">
        @if (store.load() === 'failed') { <ng-container [ngTemplateOutlet]="failedTpl" /> }
        @for (s of store.needs(); track s.key) {
          <a class="needs-banner" [routerLink]="['/sessions', s.machine, s.id]" [queryParams]="{ review: 1 }">
            <span class="attn-dot big"></span>
            <span class="eyebrow attn">Needs you</span>
            <span class="nb-text"><b>{{ s.id }}</b> on {{ s.machineName }} is waiting for your answer</span>
            <span class="nb-also">also on your phone and in the ADE</span>
            <span class="btn-look primary">Review</span>
          </a>
        }
        <section class="cw-card table-card" aria-label="Sessions">
          <div class="tc-head">
            <span class="eyebrow small">Sessions</span>
            <span class="cw-count mono">{{ store.sessions().length }}</span>
          </div>
          <div class="tc-row tc-cols">
            <span>Session</span><span>Repo · branch</span><span>Runs on</span><span>Agent</span><span>State</span><span>Open in</span><span class="r">Last</span>
          </div>
          @if (store.load() === 'loading' || store.load() === 'idle') {
            <div class="tc-skel" aria-busy="true" aria-label="Loading sessions"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="3" /></div>
          }
          @for (x of store.sessions(); track x.key) {
            <a class="tc-row tc-item" [routerLink]="['/sessions', x.machine, x.id]">
              <span class="tc-id"><cw-dot [state]="x.state" />{{ x.id }}</span>
              <span class="mono trunc">{{ x.repo }}{{ x.branch ? ' · ' + x.branch : '' }}</span>
              <span class="tc-on trunc">{{ x.machineName }}@if (x.onInstance) {<span class="inst">instance</span>}</span>
              <span class="mono">{{ x.agent }}</span>
              <span class="st" [attr.data-state]="x.state">{{ x.label }}</span>
              <span class="dim trunc">{{ x.openIn.length ? x.openIn.join(' · ') : '—' }}</span>
              <span class="r mono faint">{{ x.last }}</span>
            </a>
          } @empty {
            @if (store.load() === 'ready') {
              <div class="tc-empty">No sessions yet. Start one with <b>New session</b>, or run <code class="cw-code">orrery</code> on a machine.</div>
            }
          }
        </section>
      </div>
    } @else {
    <div class="cw-scroll phone-list">
      @if (store.load() === 'failed') {
        <div class="m16"><ng-container [ngTemplateOutlet]="failedTpl" /></div>
      }
      @for (s of store.needs(); track s.key) {
        <a class="needs-card" [routerLink]="['/sessions', s.machine, s.id]" [queryParams]="{ review: 1 }">
          <span class="nc-top"><span class="attn-dot big"></span><span class="eyebrow attn">Needs you</span><span class="push mono small muted">{{ s.last }}</span></span>
          <span class="lh"><b class="w500">{{ s.id }}</b> on {{ s.machineName }} is waiting for your answer</span>
          <span class="btn-look primary big">Review</span>
        </a>
      }
      @if (store.load() === 'loading') {
        <div aria-busy="true" aria-label="Loading sessions">
          @for (i of [1, 2, 3]; track i) { <div class="s-row skel-row"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="3" /></div> }
        </div>
      } @else if (store.sessions().length === 0 && store.load() === 'ready') {
        <p class="p-empty">No sessions yet. Start one below, or run <code class="cw-code">orrery</code> on any of your machines.</p>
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
      <div class="p-pad"><kj-button kjVariant="outline" class="full big" (click)="ui.openNewSession()">+ New session</kj-button></div>
    </div>
    }
  `,
})
export class HomePage {
  protected readonly store = inject(CloudStore);
  protected readonly ui = inject(UiStore);
  protected readonly layout = inject(LayoutService);
  protected readonly groups = computed(() => splitSessions(this.store.sessions()));

  constructor() {
    this.ui.crumbs.set(["Sessions"]);
  }

  protected short(repo: string): string {
    return repo.split("/").pop() ?? repo;
  }
}
