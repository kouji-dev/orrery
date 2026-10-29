import { OrrIconComponent, OrrDotComponent } from "@orrery/ui";
import { ChangeDetectionStrategy, Component, computed, inject, input, output } from "@angular/core";
import { KjButtonComponent, KjSkeletonComponent } from "@kouji-ui/components";

import type { CloudMachine, CloudSession } from "../harness-chat/harness-backend";
import type { AgentStatus } from "../models";
import { CloudSignInComponent } from "./cloud-sign-in.component";
import { CloudService } from "./cloud.service";

/** A relayed session the person picked. */
export interface PickedRemote {
  machine: CloudMachine;
  session: CloudSession;
}

/**
 * The account's machines and their sessions (`GET /machines`, `/sessions`),
 * for attaching through the relay and starting a session on one. Every state
 * says what to do: not signed in (sign in here), the token refused (sign in
 * again), the cloud unreachable (check the address, retry), a machine offline
 * (`orrery node up` there), none yet (`orrery node join <relay>` there).
 */
@Component({
  selector: "app-cloud-machines",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrDotComponent, KjButtonComponent, KjSkeletonComponent, CloudSignInComponent],
  host: { class: "cm", "data-testid": "cloud-machines" },
  template: `
    @let err = cloud.error();
    @if (!cloud.status()) {
      <div class="cm-wait" aria-live="polite" aria-busy="true" aria-label="Looking for your sign-in"><kj-skeleton kjSkeletonShape="text-block" [kjLines]="2" /></div>
    } @else if (!cloud.signedIn() || err?.code === 'not_signed_in') {
      <p class="cm-note">Sign in to Orrery Cloud to reach the sessions on your other machines.</p>
      <app-cloud-sign-in [showSignOut]="false" />
    } @else if (err?.code === 'unauthorized') {
      <p class="cm-error" role="alert" data-testid="cloud-unauthorized">{{ err.message }}</p>
      <app-cloud-sign-in [showSignOut]="false" />
      <kj-button kjVariant="outline" kjSize="sm" (click)="cloud.signOut()">Sign in again</kj-button>
    } @else if (err) {
      <p class="cm-error" role="alert" data-testid="cloud-unreachable">{{ err.message }}</p>
      <kj-button kjVariant="outline" kjSize="sm" (click)="cloud.refresh()">Retry</kj-button>
    } @else if (!cloud.machines().length) {
      <p class="cm-note">No machines on your account yet. Run <code>orrery node join &lt;relay&gt;</code> on one.</p>
    } @else {
      <ul class="cm-list" aria-label="Your machines">
        @for (m of cloud.machines(); track m.id) {
          @let off = m.presence === 'offline';
          <li class="cm-machine" data-testid="cloud-machine" [attr.data-presence]="m.presence">
            <div class="cm-head">
              <orr-dot [state]="dot(m)" [pulse]="(dot(m)) === 'running'" />
              <b>{{ m.name }}</b>
              <span class="cm-sub">{{ m.os || m.kind || '' }} · {{ off ? 'offline' : m.presence === 'needs' ? 'needs you' : 'online' }}</span>
              @if (attachable() && !off) {
                <kj-button kjVariant="ghost" kjSize="sm" class="cm-new" data-testid="cloud-new-session" (click)="newOn.emit(m)">
                  <orr-icon name="plus" size="sm" /> New session
                </kj-button>
              }
            </div>
            @if (off) {
              <p class="cm-note cm-indent">Offline: start Orrery on {{ m.name }} with <code>orrery node up</code>. Its sessions open as Orrery Cloud keeps them.</p>
            }
            @let rows = sessionsOf(m.id);
            @if (rows.length) {
              <ul class="cm-sessions">
                @for (s of rows; track s.id) {
                  <li>
                    <button type="button" class="cm-session" data-testid="cloud-session" [disabled]="!attachable()" [title]="off ? 'Its machine is offline: opens the session as Orrery Cloud keeps it' : ''" (click)="attach.emit({ machine: m, session: s })">
                      <orr-dot [state]="sessionDot(s)" [pulse]="(sessionDot(s)) === 'running'" />
                      <span class="cm-sid">{{ s.id }}</span>
                      <span class="cm-sub" [title]="s.repo || ''">{{ s.title || s.repo || '—' }}</span>
                      <span class="cm-sub">{{ s.needs_you ? 'needs you' : s.state }}</span>
                    </button>
                  </li>
                }
              </ul>
            } @else if (!off) {
              <p class="cm-note cm-indent">No sessions yet.</p>
            }
          </li>
        }
      </ul>
    }
  `,
  styles: [
    `
      :host { display: flex; flex-direction: column; gap: var(--sp-4); min-width: 0; }
      .cm-note { margin: 0; color: var(--ink-3); display: flex; gap: var(--sp-3); align-items: center; flex-wrap: wrap; }
      .cm-wait { min-width: 0; }
      .cm-error { margin: 0; color: var(--sem-del); overflow-wrap: anywhere; }
      .cm-list, .cm-sessions { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: var(--sp-2); }
      .cm-head { display: flex; align-items: center; gap: var(--sp-4); min-width: 0; }
      .cm-new { margin-left: auto; }
      .cm-sub { color: var(--ink-3); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .cm-indent { padding-left: var(--sp-8); }
      .cm-sessions { padding-left: var(--sp-6); }
      .cm-session { all: unset; box-sizing: border-box; display: grid; grid-template-columns: auto minmax(0, 1fr) minmax(0, 1fr) auto; gap: var(--sp-4); align-items: center; width: 100%; padding: var(--sp-3) var(--sp-4); border-radius: var(--r-md); cursor: pointer; }
      .cm-session { transition: background-color 120ms ease; }
      .cm-session:hover:not([disabled]), .cm-session:focus-visible { background: var(--panel-3); }
      .cm-session:focus-visible { outline: 2px solid var(--ui-focus); outline-offset: -2px; }
      .cm-session[disabled] { cursor: default; opacity: 0.6; }
      .cm-sid { font-family: var(--font-mono); color: var(--ink); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    `,
  ],
})
export class CloudMachinesComponent {
  readonly cloud = inject(CloudService);
  /** In the picker sessions attach and machines take a new session; in Settings they are a list. */
  readonly attachable = input(true);
  readonly attach = output<PickedRemote>();
  readonly newOn = output<CloudMachine>();

  private readonly byMachine = computed(() => {
    const m = new Map<string, CloudSession[]>();
    for (const s of this.cloud.sessions()) m.set(s.machine_id, [...(m.get(s.machine_id) ?? []), s]);
    return m;
  });

  constructor() {
    void this.cloud.refresh();
  }

  sessionsOf(id: string): CloudSession[] {
    return this.byMachine().get(id) ?? [];
  }

  dot(m: CloudMachine): AgentStatus {
    return m.presence === "offline" ? "idle" : m.presence === "needs" ? "blocked" : "running";
  }

  sessionDot(s: CloudSession): AgentStatus {
    if (s.needs_you) return "blocked";
    return s.state === "running" ? "running" : s.state === "waiting" ? "waiting" : s.state === "done" ? "done" : "idle";
  }
}
