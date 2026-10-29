import { Injectable, effect, inject, isDevMode } from "@angular/core";

import { SettingsStore } from "../settings/settings.store";
import { VersionService } from "../shared/version.service";
import { cmpVer } from "./changelog.service";

const LAST_SEEN_KEY = "orrery.lastSeenVersion";

/** The version to digest from, when `current` is newer than the one last run (`null` otherwise). */
export function digestFrom(lastSeen: string | null, current: string): string | null {
  if (!lastSeen || !current) return null;
  return cmpVer(current, lastSeen) > 0 ? lastSeen : null;
}

/**
 * After an update the app comes back on the new build and opens the digest of
 * every release the person skipped (design ADE-12). The version last run is
 * remembered per machine; a first run, a downgrade or a dev build opens
 * nothing.
 */
@Injectable({ providedIn: "root" })
export class UpdateDigestService {
  private readonly version = inject(VersionService);
  private readonly settings = inject(SettingsStore);
  private started = false;

  start(): void {
    if (this.started) return;
    this.started = true;
    const ref = effect(() => {
      const current = this.version.version();
      if (!current) return;
      ref.destroy();
      let last: string | null = null;
      try {
        last = globalThis.localStorage?.getItem(LAST_SEEN_KEY) ?? null;
        globalThis.localStorage?.setItem(LAST_SEEN_KEY, current);
      } catch {
        return;
      }
      const from = digestFrom(last, current);
      if (from && !isDevMode()) this.settings.openDigestSince(from);
    });
  }
}
