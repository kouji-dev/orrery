import { Injectable, signal } from "@angular/core";

/**
 * "There is no Orrery Harness on this machine" (platform decision 0011 §7):
 * one signal, raised wherever a harness call finds no `orrery`. The install
 * offer (plan 09 F) listens to it; nothing here installs anything.
 */
@Injectable({ providedIn: "root" })
export class HarnessMissingService {
  /** Why the last harness call found none (the Rust side's words), or null. */
  readonly missing = signal<string | null>(null);

  /** Say the harness is missing: the one call every caller makes. */
  harnessMissing(reason: string): void {
    this.missing.set(reason.replace(/^harness_missing:\s*/, ""));
  }

  /** The harness answered after all (installed, or `harness.bin` set). */
  found(): void {
    this.missing.set(null);
  }
}

/** Whether an error says there is no harness binary (`harness_bin` on the Tauri side). */
export function isHarnessMissing(text: string): boolean {
  return text.startsWith("harness_missing:") || text.includes("no harness `orrery` found") || /(ORRERY_HARNESS_BIN|harness\.bin) names .*, which is not a file/.test(text);
}
