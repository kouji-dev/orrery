import { computed, inject, Injectable, InjectionToken, signal } from "@angular/core";
import { Channel, invoke } from "@tauri-apps/api/core";

import { HarnessMissingService } from "./harness-missing";

/**
 * Install and update Orrery Harness from the ADE (platform plan 09 F, decision
 * 0011 §7). The Rust half is `src-tauri/src/harness/install.rs`: it downloads
 * the release asset, checks its SHA-256 and swaps it into `~/.orrery/bin`.
 */

/** `harness_version_check`: the installed harness against the range this ADE supports. */
export interface HarnessVersionCheck {
  installed: boolean;
  version: string | null;
  /** The semver range the ADE works with. */
  supported: string;
  /** The lowest supported version: what `update` moves to. */
  min: string;
  verdict: "ok" | "update" | "ade_too_old" | "missing";
}

export type InstallEvent = { t: "phase"; phase: string } | { t: "progress"; done: number; total: number | null };

export interface HarnessInstallBackend {
  versionCheck(): Promise<HarnessVersionCheck>;
  /** Download, verify, install. Rejects with `cancelled` after {@link cancel}. */
  install(version: string | null, onEvent: (e: InstallEvent) => void): Promise<{ version: string; path: string }>;
  cancel(): Promise<void>;
}

class TauriInstallBackend implements HarnessInstallBackend {
  versionCheck(): Promise<HarnessVersionCheck> {
    return invoke<HarnessVersionCheck>("harness_version_check");
  }
  install(version: string | null, onEvent: (e: InstallEvent) => void): Promise<{ version: string; path: string }> {
    const ch = new Channel<InstallEvent>();
    ch.onmessage = onEvent;
    return invoke("harness_install", { version, onEvent: ch });
  }
  async cancel(): Promise<void> {
    await invoke("harness_install_cancel");
  }
}

export const HARNESS_INSTALL_BACKEND = new InjectionToken<HarnessInstallBackend>("HARNESS_INSTALL_BACKEND", {
  providedIn: "root",
  factory: () => new TauriInstallBackend(),
});

export type InstallPhase = "idle" | "resolving" | "downloading" | "verifying" | "installing";

export const PHASE_LABEL: Record<InstallPhase, string> = {
  idle: "",
  resolving: "Finding the latest release…",
  downloading: "Downloading…",
  verifying: "Verifying the download…",
  installing: "Installing…",
};

/** What a rejected `invoke` carries: a string from Rust, an Error elsewhere. */
function why(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return e && typeof e === "object" && "message" in e ? String((e as { message: unknown }).message) : String(e);
}

@Injectable({ providedIn: "root" })
export class HarnessInstallService {
  private readonly backend = inject(HARNESS_INSTALL_BACKEND);
  private readonly missing = inject(HarnessMissingService);

  readonly phase = signal<InstallPhase>("idle");
  readonly done = signal(0);
  readonly total = signal<number | null>(null);
  /** The last install's failure, in words that say what to do; null when none. */
  readonly error = signal<string | null>(null);
  readonly cancelled = signal(false);
  readonly check = signal<HarnessVersionCheck | null>(null);
  private readonly dismissed = signal(false);

  readonly busy = computed(() => this.phase() !== "idle");
  /** 0..100 while downloading with a known size; null when it cannot be said. */
  readonly pct = computed(() => {
    const t = this.total();
    return this.phase() === "downloading" && t ? Math.min(100, Math.round((this.done() / t) * 100)) : null;
  });

  /** The non-blocking offer for the installed harness: update, or "this ADE is too old". */
  readonly banner = computed(() => {
    const c = this.check();
    if (!c || this.dismissed()) return null;
    if (c.verdict === "update") return { kind: "update" as const, text: `Update Orrery Harness (${c.version} → ${c.min})` };
    if (c.verdict === "ade_too_old") return { kind: "ade_too_old" as const, text: `This ADE is too old for Orrery Harness ${c.version}; update Orrery` };
    return null;
  });

  /** Ask the Rust side what is installed; a missing harness raises the install offer. */
  async verify(): Promise<HarnessVersionCheck | null> {
    try {
      const c = await this.backend.versionCheck();
      this.check.set(c);
      if (c.verdict === "missing") this.missing.harnessMissing("no harness `orrery` found");
      else this.missing.found();
      return c;
    } catch {
      return null; // no backend (plain `ng serve`): nothing to offer
    }
  }

  /** Install (or update to) the latest release, then check again and carry on. */
  async install(version: string | null = null): Promise<boolean> {
    if (this.busy()) return false;
    this.error.set(null);
    this.cancelled.set(false);
    this.done.set(0);
    this.total.set(null);
    this.phase.set("resolving");
    try {
      await this.backend.install(version, (e) => {
        if (e.t === "phase") this.phase.set(e.phase as InstallPhase);
        else {
          this.done.set(e.done);
          this.total.set(e.total);
        }
      });
    } catch (e) {
      const text = why(e);
      if (text === "cancelled") this.cancelled.set(true);
      else this.error.set(text);
      this.phase.set("idle");
      return false;
    }
    this.phase.set("idle");
    const c = await this.verify();
    if (c && c.verdict === "missing") {
      this.error.set("Installed, but the new orrery did not answer. Set harness.bin in Settings, or restart Orrery.");
      return false;
    }
    return true;
  }

  async cancel(): Promise<void> {
    if (!this.busy()) return;
    await this.backend.cancel().catch(() => undefined);
  }

  dismissBanner(): void {
    this.dismissed.set(true);
  }
}
