import {
  ChangeDetectionStrategy,
  Component,
  computed,
  ElementRef,
  inject,
  input,
  output,
  signal,
} from "@angular/core";
import { Agent } from "../../models";
import { fileName, revealLabelFor } from "../../utils";
import { MenuPanelComponent } from "../../context-menu/menu-panel.component";
import { BRIDGE, Commands } from "../../data-source/bridge";
import { EditsStore } from "../../stores/edits.store";
import { UiStore } from "../../ui/ui.store";
import { ScrollStateService } from "../scroll-state.service";
import { type ChangedFile, OrrFileTreeComponent, OrrIconComponent } from "@orrery/ui";

/** The minimum a list row needs. `AgentFile`, `CommitFile` and `CommitsFile`
 *  all satisfy it, which is what lets the three surfaces share one list. */
export interface DiffEntry {
  path: string;
  state: string;
  add: number;
  del: number;
  /** R only: the pre-move path. */
  oldPath?: string;
}
import {
  KjButtonComponent,
  KjConfirmPopupActionComponent,
  KjConfirmPopupActionsComponent,
  KjConfirmPopupCancelComponent,
  KjConfirmPopupComponent,
  KjConfirmPopupContentComponent,
  KjConfirmPopupMessageComponent,
  KjDividerComponent,
} from "@kouji-ui/components";
import { KjConfirmPopupTrigger } from "@kouji-ui/core";

function msgOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** Worktree paths travel with forward slashes; the backend joins them itself. */
const norm = (p: string): string => p.replace(/\\/g, "/");

/** What the row context menu acts on: a changed file, a folder row (a real
 *  worktree folder, even though the tree synthesises the path segment), or
 *  null for the empty space below the rows (the worktree root). */
interface MenuTarget {
  path: string;
  name: string;
  isDir: boolean;
  /** The git state of a file row; null for folders (nothing to hand the OS). */
  state: string | null;
}

/**
 * THE changed-file list. One component behind every diff surface — the agent's
 * working-tree changes, a single commit's files, and a multi-commit compare —
 * so all three collapse, resize, sort and read identically. They used to ship
 * two lists: the compare's had no collapsible folders, no folder aggregates
 * and a fixed 232px column, which is exactly how it drifted from the panel it
 * is supposed to mirror.
 *
 * Tree/Flat and the collapsed folders come from UiStore (persisted with the
 * workspace, keyed by agent), so a tab switch or a relaunch never resets them.
 *
 * `allowCreate` is the one real difference between the surfaces: a worktree
 * list can create files and folders (and scopes a create to where the user
 * right-clicked), while a commit's file list is history — nothing to create,
 * so right-clicking anywhere but a file row opens nothing there.
 */
@Component({
  selector: "app-diff-file-list",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    OrrIconComponent,
    MenuPanelComponent,
    OrrFileTreeComponent,
    KjButtonComponent,
    KjDividerComponent,
    KjConfirmPopupComponent,
    KjConfirmPopupTrigger,
    KjConfirmPopupContentComponent,
    KjConfirmPopupMessageComponent,
    KjConfirmPopupActionsComponent,
    KjConfirmPopupActionComponent,
    KjConfirmPopupCancelComponent,
  ],
  template: `
    <!-- One changed-file list (@orrery/ui orr-filetree): VCS letters, ±counts,
         Tree / Flat. Right-click is delegated by row (data-path), so the menu
         keeps its file / folder / root targets. -->
    <orr-filetree
      class="dfl-tree"
      [files]="changed()"
      [selected]="selPath() ?? null"
      [mode]="treeMode() ? 'tree' : 'flat'"
      (modeChange)="setTreeMode($event === 'tree')"
      [heading]="title() || 'Changed'"
      [emptyText]="emptyLabel()"
      (fileOpen)="select.emit($event)"
      (contextmenu)="onContext($event)"
    >
      @if (canRefresh()) {
        <kj-button orrTreeActions kjSize="icon" kjVariant="ghost" (click)="refresh.emit()" title="Rescan changes"><orr-icon size="sm" name="refresh" /></kj-button>
      }
    </orr-filetree>

    <!-- context menu: file/folder CRUD + the OS hand-offs. A deleted file has
         nothing left on disk to open or show, so both hand-offs disable. -->
    @if (menu(); as m) {
      <app-menu-panel [x]="m.x" [y]="m.y" (closed)="closeMenu()">
        @switch (menuMode()) {
          @case ("actions") {
            @if (allowCreate()) {
              <kj-button kjVariant="ghost" [kjFullWidth]="true" class="menu-item" (click)="startInput('create-file')"><orr-icon size="md" name="file" />New File…</kj-button>
              <kj-button kjVariant="ghost" [kjFullWidth]="true" class="menu-item" (click)="startInput('create-dir')"><orr-icon size="md" name="folder" />New Folder…</kj-button>
            }
            @if (m.target; as t) {
              <kj-button kjVariant="ghost" [kjFullWidth]="true" class="menu-item" (click)="startRename()"><orr-icon size="md" name="rename" />Rename…</kj-button>
              <kj-divider />
              <kj-button kjVariant="ghost" [kjFullWidth]="true" class="menu-item" [kjDisabled]="t.state === 'D'" (click)="openExternal(t)"><orr-icon size="md" name="ext" />Open in Default App</kj-button>
              <kj-button kjVariant="ghost" [kjFullWidth]="true" class="menu-item" [kjDisabled]="t.state === 'D'" (click)="reveal(t)"><orr-icon size="md" name="folderOpen" />{{ revealLabel }}</kj-button>
              <kj-divider />
              <kj-confirm-popup [kjDestructive]="true" (kjConfirmed)="confirmDelete()">
                <kj-button kjConfirmPopupTrigger #delTrig="kjConfirmPopupTrigger" kjVariant="danger" [kjFullWidth]="true" class="menu-item"><orr-icon size="md" name="trash" />Delete</kj-button>
                <kj-confirm-popup-content [kjFor]="delTrig">
                  <kj-confirm-popup-message>Delete <b>{{ t.name }}</b>{{ t.isDir ? ' and its contents' : '' }}?</kj-confirm-popup-message>
                  <kj-confirm-popup-actions>
                    <kj-confirm-popup-cancel><kj-button kjVariant="outline">Cancel</kj-button></kj-confirm-popup-cancel>
                    <kj-confirm-popup-action><kj-button kjVariant="danger">Delete</kj-button></kj-confirm-popup-action>
                  </kj-confirm-popup-actions>
                </kj-confirm-popup-content>
              </kj-confirm-popup>
            }
          }
          @default {
            <div class="menu-label">{{ inputLabel() }}</div>
            <input
              class="menu-input"
              [value]="nameInput()"
              (input)="nameInput.set($any($event.target).value)"
              (keydown.enter)="commit()"
              (keydown.escape)="closeMenu()"
              spellcheck="false"
            />
            <div class="menu-row">
              <kj-button kjVariant="outline" (click)="closeMenu()">Cancel</kj-button>
              <kj-button kjVariant="default" [kjDisabled]="!nameInput().trim()" (click)="commit()">OK</kj-button>
            </div>
          }
        }
      </app-menu-panel>
    }
  `,
})
export class DiffFileListComponent {
  private readonly bridge = inject(BRIDGE);
  private readonly ui = inject(UiStore);
  private readonly edits = inject(EditsStore);
  private readonly scroll = inject(ScrollStateService);
  private readonly host = inject(ElementRef<HTMLElement>);

  readonly agent = input.required<Agent>();
  readonly files = input<readonly DiffEntry[]>([]);
  readonly selPath = input<string | null | undefined>(null);
  readonly title = input<string>("");
  /** Worktree lists can create; a commit's file list is history. Also gates
   *  the folder-row and empty-space menus — there is nothing else to do to a
   *  folder in a read-only listing. */
  readonly allowCreate = input(false);
  /** Shows the rescan button; the host owns the reload. */
  readonly canRefresh = input(false);
  readonly emptyLabel = input("no changes");

  readonly select = output<string>();
  readonly refresh = output<void>();
  /** A worktree write landed (create / rename / delete) — the host re-scans
   *  whatever feeds it. */
  readonly mutated = output<void>();

  // Tree/Flat and the collapsed folders are workspace preferences, not view
  // state: this component is destroyed on every tab switch.
  readonly treeMode = computed(() => this.ui.diffTreeMode());
  setTreeMode(on: boolean): void {
    this.ui.diffTreeMode.set(on);
  }

  private readonly agentId = computed(() => this.agent().id);

  /** The rows as @orrery/ui reads them (status / from). */
  readonly changed = computed<ChangedFile[]>(() =>
    this.files().map((f) => ({ path: f.path, status: f.state, add: f.add, del: f.del, from: f.oldPath })),
  );

  // ----- row context menu: file/folder CRUD + the OS hand-offs -----
  readonly menu = signal<{ x: number; y: number; target: MenuTarget | null } | null>(null);
  readonly menuMode = signal<"actions" | "create-file" | "create-dir" | "rename">("actions");
  readonly nameInput = signal("");
  readonly revealLabel = revealLabelFor(navigator.userAgent);

  readonly inputLabel = computed(() => {
    const t = this.menu()?.target ?? null;
    switch (this.menuMode()) {
      case "create-file":
        return `New file in ${this.scopeDir(t) || "worktree root"}`;
      case "create-dir":
        return `New folder in ${this.scopeDir(t) || "worktree root"}`;
      case "rename":
        return `Rename ${t?.name ?? ""}`;
      default:
        return "";
    }
  });

  private open(e: MouseEvent, target: MenuTarget | null): void {
    e.preventDefault();
    e.stopPropagation();
    this.menu.set({ x: e.clientX, y: e.clientY, target });
    this.menuMode.set("actions");
    this.nameInput.set("");
  }
  /** Right-click inside the list: a file row, a folder row (worktree lists
   *  only), or the empty space below them (the worktree root, creates only). */
  onContext(e: MouseEvent): void {
    const row = (e.target as HTMLElement | null)?.closest?.(".o-changes__row") as HTMLElement | null;
    const path = row?.dataset["path"];
    if (row && path) {
      const file = this.files().find((f) => f.path === path);
      if (file) {
        this.open(e, { path: file.path, name: fileName(file.path), isDir: false, state: file.state });
        return;
      }
      if (!this.allowCreate()) return;
      this.open(e, { path, name: fileName(path), isDir: true, state: null });
      return;
    }
    if (!this.allowCreate()) return;
    this.open(e, null);
  }
  closeMenu(): void {
    this.menu.set(null);
  }

  startInput(mode: "create-file" | "create-dir"): void {
    this.menuMode.set(mode);
    this.nameInput.set("");
    this.focusInput();
  }
  startRename(): void {
    this.menuMode.set("rename");
    this.nameInput.set(this.menu()?.target?.name ?? "");
    this.focusInput();
  }
  private focusInput(): void {
    queueMicrotask(() => {
      const el = this.host.nativeElement.querySelector(".menu-input") as HTMLInputElement | null;
      el?.focus();
      el?.select();
    });
  }

  /** Directory a create scopes to: the row itself (folder), its parent (file),
   *  or "" for the worktree root. */
  private scopeDir(t: MenuTarget | null): string {
    if (!t) return "";
    const p = norm(t.path);
    if (t.isDir) return p;
    const i = p.lastIndexOf("/");
    return i === -1 ? "" : p.slice(0, i);
  }

  async commit(): Promise<void> {
    const m = this.menu();
    const name = this.nameInput().trim();
    if (!m || !name) return;
    const mode = this.menuMode();
    const id = this.agentId();
    try {
      if (mode === "rename") {
        const from = norm(m.target!.path);
        // the parent of the row, folder and file alike
        const dir = this.scopeDir({ ...m.target!, isDir: false });
        const to = dir ? `${dir}/${name}` : name;
        await this.bridge.invoke(Commands.FileRename, { id, from, to });
        this.edits.close(id, from); // stale buffer under the old path
        this.scroll.clear(id, from);
      } else {
        const base = this.scopeDir(m.target);
        const path = base ? `${base}/${name}` : name;
        const cmd = mode === "create-dir" ? Commands.DirCreate : Commands.FileCreate;
        await this.bridge.invoke(cmd, { id, path });
        if (mode === "create-file") this.ui.openFileInWorkspace(id, path);
      }
      this.closeMenu();
      this.mutated.emit();
    } catch (e) {
      this.ui.flash(msgOf(e));
    }
  }

  openExternal(t: MenuTarget): void {
    this.toOs(Commands.FileOpenExternal, t.path, "couldn't open");
  }
  reveal(t: MenuTarget): void {
    this.toOs(Commands.FileReveal, t.path, "couldn't reveal");
  }
  /** Dismiss first, then hand the worktree-relative path to the OS; a failure
   *  reports through the flash rather than by leaving the menu hanging open. */
  private toOs(command: string, raw: string, failed: string): void {
    const path = norm(raw);
    this.closeMenu();
    void this.bridge
      .invoke(command, { id: this.agentId(), path })
      .catch((e: unknown) => this.ui.flash(`${failed} ${fileName(path)}: ${msgOf(e)}`));
  }

  async confirmDelete(): Promise<void> {
    const t = this.menu()?.target;
    if (!t) return;
    const id = this.agentId();
    const path = norm(t.path);
    // dismiss first, like every other row action: the confirmation has already
    // been given, and a failure reports through the flash rather than by
    // leaving the menu hanging open.
    this.closeMenu();
    try {
      await this.bridge.invoke(Commands.FileDelete, { id, path });
      this.edits.close(id, path);
      this.scroll.clear(id, path);
      this.mutated.emit();
    } catch (e) {
      this.ui.flash(msgOf(e));
    }
  }

}
