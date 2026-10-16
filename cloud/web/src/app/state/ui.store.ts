import { Injectable, signal } from "@angular/core";

/** What the New session dialog opens with: a machine (from a card) and a repo. */
export interface NewSessionSeed {
  machine?: string;
  repo?: string;
}

/** The shell's overlays: the Ctrl K palette and the New session dialog. */
@Injectable({ providedIn: "root" })
export class UiStore {
  readonly paletteOpen = signal(false);
  readonly newSession = signal<NewSessionSeed | null>(null);
  /** The top bar's breadcrumb: the page sets it (`Machines / cloud-orrery-1`). */
  readonly crumbs = signal<readonly string[]>([]);
  /** The open session, for the phone header (title, machine · agent, state). */
  readonly phoneSession = signal<{ id: string; sub: string; state: import("../lib/views").DotState; label: string } | null>(null);
  /** The phone header's "Session details" button: the session page opens the sheet. */
  readonly sessionInfo = signal(false);
  /** The changed-file lists' layout (the rail and the changes review), kept across sessions in this browser. */
  readonly fileListMode = signal<"tree" | "flat">(loadFileListMode());
  setFileListMode(m: "tree" | "flat"): void {
    this.fileListMode.set(m);
    try {
      localStorage.setItem(FILE_LIST_KEY, m);
    } catch {
      // storage blocked: the choice holds for this page only
    }
  }

  openPalette(): void {
    this.newSession.set(null);
    this.paletteOpen.set(true);
  }
  closePalette(): void {
    this.paletteOpen.set(false);
  }
  openNewSession(seed: NewSessionSeed = {}): void {
    this.paletteOpen.set(false);
    this.newSession.set(seed);
  }
  closeNewSession(): void {
    this.newSession.set(null);
  }
}

const FILE_LIST_KEY = "cw.fileListMode";

function loadFileListMode(): "tree" | "flat" {
  try {
    return globalThis.localStorage?.getItem(FILE_LIST_KEY) === "flat" ? "flat" : "tree";
  } catch {
    return "tree";
  }
}
