import { ChangeDetectionStrategy, Component, ElementRef, booleanAttribute, computed, inject, input, model, output, signal } from "@angular/core";

import { OrrSegComponent, type SegOption } from "../controls/controls.components";
import { OrrIconComponent } from "../icon/icon.component";
import { OrrAddDelComponent, VCS_STATE_NAMES } from "../status/status.components";
import { type ChangedFile, type FileListMode, type FileRow, fileRows, sameChangedFiles, sameRows, treeKey } from "./file-tree";

const MODES: SegOption[] = [
  { value: "tree", label: "", icon: "git-branch", title: "Tree view" },
  { value: "flat", label: "", icon: "menu", title: "Flat view" },
];

/**
 * `<orr-filetree [files]="files" [(selected)]="path" [(mode)]="mode" />`: the changed-file list
 * (`.o-changes`, the desktop app's diff-file-list). Head: `heading · N`, the ±total, the Tree / Flat switch.
 * Rows are the file tree's (`.o-tree__row`, as `<ds-filetree>` draws them): a folder or file icon, the name in the
 * UI face coloured by its state (`--vcs-*`; flat: + its folder, or `← from` for a rename), ±counts, the VCS letter.
 * Folders collapse and carry no totals. Keys inside the list: ↑ ↓ Home End move, ← → fold, Enter / Space open.
 */
@Component({
  selector: "orr-filetree",
  standalone: true,
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrAddDelComponent, OrrSegComponent],
  host: { class: "o-changes" },
  template: `
    @if (head()) {
      <div class="o-changes__head">
        <span class="o-changes__title">{{ heading() }} · {{ list().length }}</span>
        <orr-addel [add]="totalAdd()" [del]="totalDel()" />
        @if (toggle()) {
          <orr-seg style="margin-left:auto" size="xs" label="File list layout" [options]="modes" [value]="mode()" (valueChange)="setMode($any($event))" />
        }
        <ng-content select="[orrTreeActions]" />
      </div>
    }
    <div class="o-tree o-changes__list" role="tree" tabindex="0" [attr.aria-label]="label()" (keydown)="onKey($event)">
      @for (r of rows(); track r.path) {
        @if (r.kind === 'dir') {
          <div class="o-tree__row o-tree__dir" role="treeitem" [attr.aria-expanded]="!collapsed().has(r.path)" [attr.aria-level]="r.depth + 1"
            [attr.data-path]="r.path" [attr.data-focus]="r.path === focusPath() ? '' : null" [style.--indent]="r.depth" (click)="toggleDir(r.path)">
            <orr-icon class="o-tree__chev" name="chevron-down" size="sm" />
            <orr-icon class="o-tree__ico" name="folder" size="sm" />
            <span class="o-tree__name" [attr.title]="r.path">{{ r.name }}</span>
          </div>
        } @else {
          <div class="o-tree__row" role="treeitem" [attr.aria-selected]="r.path === selected()" [attr.aria-level]="r.depth + 1"
            [attr.data-path]="r.path" [attr.data-status]="r.state" [attr.data-focus]="r.path === focusPath() ? '' : null"
            [style.--indent]="r.depth" (click)="open(r.path)">
            <span style="width:12px;flex-shrink:0"></span>
            <orr-icon class="o-tree__ico" name="file" size="sm" />
            <span class="o-tree__name" [attr.title]="r.state ? r.path + ' · ' + stateName(r.state) : r.path">{{ mode() !== 'flat' && r.file?.from ? r.file.from + ' → ' + r.name : r.name }}</span>
            @if (mode() === 'flat') {
              @if (r.state === 'R' && r.file?.from) {
                <span class="o-tree__path">← {{ r.file.from }}</span>
              } @else if (r.dir) {
                <span class="o-tree__path">{{ r.dir }}</span>
              }
            }
            @if (r.add > 0) { <span class="o-tree__add">+{{ r.add }}</span> }
            @if (r.del > 0) { <span class="o-tree__del">−{{ r.del }}</span> }
            <span class="o-tree__status" [attr.data-status]="r.state">{{ r.state }}</span>
          </div>
        }
      } @empty {
        <div class="o-tree__empty">{{ emptyText() }}</div>
      }
    </div>
  `,
})
export class OrrFileTreeComponent {
  readonly files = input<readonly ChangedFile[]>([]);
  /** The open file. Two-way: a click, Enter or Space sets it. */
  readonly selected = model<string | null>(null);
  readonly mode = model<FileListMode>("tree");
  readonly heading = input("Changed");
  readonly label = input("Changed files");
  readonly emptyText = input("No changes");
  /** Show the head row (title, totals, switch). */
  readonly head = input(true, { transform: booleanAttribute });
  /** Show the Tree / Flat switch in the head. */
  readonly toggle = input(true, { transform: booleanAttribute });
  /** A file was opened (click, Enter, Space), also when it already was the selected one. */
  readonly fileOpen = output<string>();

  protected readonly modes = MODES;
  readonly collapsed = signal<ReadonlySet<string>>(new Set());
  private readonly focus = signal<string | null>(null);
  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;

  /** `files`, held while a new array carries the same rows: a host's poll or stream frame re-renders nothing. */
  protected readonly list = computed(() => this.files(), { equal: sameChangedFiles });
  readonly rows = computed<FileRow[]>(() => fileRows(this.list(), this.mode(), this.collapsed()), { equal: sameRows });
  readonly totalAdd = computed(() => this.list().reduce((t, f) => t + (f.add ?? 0), 0));
  readonly totalDel = computed(() => this.list().reduce((t, f) => t + (f.del ?? 0), 0));
  /** The keyboard focus row: the last one moved to, else the selection, else the first row. */
  readonly focusPath = computed(() => {
    const rows = this.rows();
    const f = this.focus();
    if (f !== null && rows.some((r) => r.path === f)) return f;
    const s = this.selected();
    if (s !== null && rows.some((r) => r.path === s)) return s;
    return rows[0]?.path ?? null;
  });

  protected stateName(s: string): string {
    return VCS_STATE_NAMES[s] ?? s;
  }

  setMode(m: FileListMode): void {
    this.mode.set(m);
  }

  toggleDir(path: string): void {
    this.focus.set(path);
    const next = new Set(this.collapsed());
    if (next.has(path)) next.delete(path);
    else next.add(path);
    this.collapsed.set(next);
  }

  open(path: string): void {
    this.focus.set(path);
    this.selected.set(path);
    this.fileOpen.emit(path);
  }

  onKey(e: KeyboardEvent): void {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const move = treeKey(this.rows(), this.focusPath(), e.key, this.collapsed());
    if (!move) return;
    e.preventDefault();
    e.stopPropagation();
    if ("focus" in move) {
      this.focus.set(move.focus);
      queueMicrotask(() => this.host.querySelector("[data-focus]")?.scrollIntoView?.({ block: "nearest" }));
    } else if ("toggle" in move) this.toggleDir(move.toggle);
    else this.open(move.open);
  }
}
