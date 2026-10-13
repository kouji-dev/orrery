import { computed, signal } from "@angular/core";

import { type DiffLine, changeStarts } from "../diff/diff-model";
import { type ChangedFile, type FileListMode, fileOrder } from "./file-tree";

/** A changed file with its diff: ideally every line of the file (`fileLines`), so a review can show it whole. */
export interface ReviewFile extends ChangedFile {
  lines: readonly DiffLine[];
}

/**
 * Where a review stands: which file, which change in it. Next / previous change walks across files
 * (past the last change of a file to the first of the next, wrapping); next / previous file wraps.
 * Files are walked in the order the list shows them.
 */
export class ChangesReview {
  readonly files = signal<readonly ReviewFile[]>([]);
  readonly mode = signal<FileListMode>("tree");
  readonly fileIndex = signal(0);
  readonly changeIndex = signal(0);

  /** The files in list order. */
  readonly ordered = computed<ReviewFile[]>(() => {
    const byPath = new Map(this.files().map((f) => [f.path, f]));
    return fileOrder(this.files(), this.mode()).map((p) => byPath.get(p)!);
  });
  readonly current = computed<ReviewFile | null>(() => this.ordered()[Math.min(this.fileIndex(), this.ordered().length - 1)] ?? null);
  readonly starts = computed(() => changeStarts(this.current()?.lines ?? []));
  /** The current change's first line index in the current file, -1 when it has none. */
  readonly currentLine = computed(() => this.starts()[Math.min(this.changeIndex(), this.starts().length - 1)] ?? -1);
  /** `file 2 of 5 · change 1 of 3`. */
  readonly position = computed(() => {
    const n = this.ordered().length;
    if (!n) return "";
    const m = this.starts().length;
    return `file ${this.fileIndex() + 1} of ${n}` + (m ? ` · change ${Math.min(this.changeIndex(), m - 1) + 1} of ${m}` : " · no line changes");
  });

  constructor(files: readonly ReviewFile[] = [], mode: FileListMode = "tree", path: string | null = null) {
    this.files.set(files);
    this.mode.set(mode);
    if (path) this.select(path);
  }

  /** Opens `path` at its first change. */
  select(path: string): void {
    const i = this.ordered().findIndex((f) => f.path === path);
    if (i < 0) return;
    this.fileIndex.set(i);
    this.changeIndex.set(0);
  }

  stepFile(dir: 1 | -1): void {
    const n = this.ordered().length;
    if (!n) return;
    this.fileIndex.set((this.fileIndex() + dir + n) % n);
    this.changeIndex.set(0);
  }

  stepChange(dir: 1 | -1): void {
    const fs = this.ordered();
    const n = fs.length;
    if (!n) return;
    const count = (i: number) => changeStarts(fs[i]!.lines).length;
    const c = this.changeIndex() + dir;
    if (c >= 0 && c < count(this.fileIndex())) {
      this.changeIndex.set(c);
      return;
    }
    // the next / previous file that has a change (the current one again after a full turn)
    for (let k = 1; k <= n; k++) {
      const i = (this.fileIndex() + dir * k + n * k) % n;
      const m = count(i);
      if (m) {
        this.fileIndex.set(i);
        this.changeIndex.set(dir > 0 ? 0 : m - 1);
        return;
      }
    }
  }
}
