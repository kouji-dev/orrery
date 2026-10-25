import { Injectable, computed, effect, inject, signal, untracked } from "@angular/core";

import { HARNESS_BACKEND, cloudError } from "../harness-chat/harness-backend";
import { SettingsStore } from "../settings/settings.store";
import { CloudService } from "./cloud.service";

/**
 * "Use this computer as a machine in Cloud" (platform decision 0023 §1, plan 14 step 2).
 *
 * After the Cloud sign-in the ADE asks once; the answer is the
 * `cloudUseThisComputer` setting (Settings → Orrery Cloud has the same switch).
 * Yes: the Rust side gets a one-time join token on the ADE's sign-in, runs
 * `orrery node join --env-file` on the node home it starts and restarts that
 * node. A dev build says yes without asking. Already joined to this Cloud:
 * nothing happens. A failed join is said, and tried again only when asked.
 */
@Injectable({ providedIn: "root" })
export class CloudJoinService {
  private readonly cloud = inject(CloudService);
  private readonly settings = inject(SettingsStore);
  private readonly backend = inject(HARNESS_BACKEND);

  readonly joining = signal(false);
  readonly error = signal<string | null>(null);
  /** The settings are read: no prompt flashes before a stored answer is known. */
  private readonly ready = signal(false);
  /** The cloud a join was tried against this launch: one try each, unless asked again. */
  private triedFor: string | null = null;

  /** The answer, `null` while not asked. */
  readonly answer = computed(() => this.settings.settings().cloudUseThisComputer);

  /** Whether to ask now: signed in, this node not joined, never answered, and not a dev build. */
  readonly ask = computed(() => {
    const st = this.cloud.status();
    return this.ready() && !!this.backend.cloudJoinThisComputer && !!st?.signedIn && !st.joined && !st.devBuild && this.answer() === null;
  });

  /** This computer is a machine in Cloud. */
  readonly joined = computed(() => !!this.cloud.status()?.joined);

  constructor() {
    void this.settings.ready().then(() => this.ready.set(true));
    effect(() => {
      const st = this.cloud.status();
      const yes = st?.devBuild || this.answer() === true;
      if (!this.ready() || !st?.signedIn || st.joined || !yes) return;
      const cloud = st.cloudUrl ?? "";
      if (this.triedFor === cloud) return;
      this.triedFor = cloud;
      untracked(() => void this.join());
    });
  }

  /** The person's answer: remembered, and a yes joins at once. */
  choose(yes: boolean): void {
    this.settings.set({ cloudUseThisComputer: yes });
    if (yes) void this.join();
  }

  /** Join now (the prompt's yes, the switch, Retry). */
  async join(): Promise<void> {
    if (this.joining() || !this.backend.cloudJoinThisComputer) return;
    this.joining.set(true);
    this.error.set(null);
    try {
      await this.backend.cloudJoinThisComputer();
      await this.cloud.refresh();
    } catch (e) {
      this.error.set(cloudError(e).message);
    } finally {
      this.joining.set(false);
    }
  }
}
