import {
  afterNextRender,
  ChangeDetectionStrategy,
  Component,
  computed,
  DestroyRef,
  effect,
  inject,
  signal,
  viewChild,
} from "@angular/core";
import { OrrDialogFootDirective, OrrDialogShellComponent, OrrIconComponent, OrrSegComponent } from "@orrery/ui";
import { PROJECT_COLORS, PROJECT_ICONS } from "../data";
import { ProjectActionsService } from "../projects/project-actions.service";
import { UiStore } from "../ui/ui.store";
import { ProjectsStore } from "../stores/projects.store";
import { SettingsStore } from "../settings/settings.store";
import { KjButtonComponent, KjCheckboxComponent, KjInputComponent } from "@kouji-ui/components";

/**
 * Opened through `KjDialog` by the shell; the panel is `orr-dialog-shell`
 * (`.o-dialog--sm`, head icon = the picked project icon).
 */
@Component({
  selector: "app-add-project-modal",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [OrrIconComponent, OrrSegComponent, OrrDialogShellComponent, OrrDialogFootDirective, KjButtonComponent, KjCheckboxComponent, KjInputComponent],
  host: { role: "dialog", "aria-modal": "true", "aria-label": "Add project" },
  template: `
    <orr-dialog-shell heading="Add project" [icon]="icon()" size="sm" (closed)="ui.closeAddProject()">
      <!-- source: local folder vs remote clone -->
      <orr-seg label="Project source" [options]="sources" [value]="source()" (valueChange)="source.set($any($event))" />

      @if (source() === 'git') {
        <div class="o-field">
          <span class="o-label">Repository URL</span>
          <kj-input #urlEl [value]="url()" (input)="url.set($any($event.target).value)" placeholder="https://github.com/user/repo.git" />
        </div>

        <div class="o-field">
          <span class="o-label">Clone into</span>
          <span class="dlg-row">
            <kj-input class="grow" [value]="dir()" (input)="dir.set($any($event.target).value)" placeholder="~/code" />
            <kj-button kjVariant="outline" (click)="browse()"><orr-icon name="folderOpen" size="sm" />Browse…</kj-button>
          </span>
          @if (destination()) {
            <small class="o-hint">clones to → <code>{{ destination() }}</code></small>
          }
        </div>

        <!-- how the path is used: one choice out of two -->
        <div class="dlg-stack" role="radiogroup" aria-label="Clone mode">
          @for (m of cloneModes; track m.key) {
            <button type="button" class="dlg-choice" role="radio" [attr.aria-checked]="cloneMode() === m.key" (click)="cloneMode.set(m.key)">
              <span class="dlg-radio"></span>
              <span class="tx">
                <span class="lb">{{ m.label }}</span>
                <small class="o-hint">{{ m.hint }}</small>
              </span>
            </button>
          }
        </div>

        <div class="dlg-choice" (click)="shallow.set(!shallow())">
          <kj-checkbox size="sm" [checked]="shallow()" (checkedChange)="shallow.set($event)" (click)="$event.stopPropagation()">
            <span class="lb">Shallow clone (depth 1)</span>
            <small class="o-hint">fetches only the default branch at its tip — fastest</small>
          </kj-checkbox>
        </div>
      } @else {
        <div class="o-field">
          <span class="o-label">Working directory</span>
          <span class="dlg-row">
            <kj-input #dirEl class="grow" [value]="dir()" (input)="dir.set($any($event.target).value)" placeholder="~/code/my-repo" />
            <kj-button kjVariant="outline" (click)="browse()"><orr-icon name="folderOpen" size="sm" />Browse…</kj-button>
          </span>
          @if (name()) {
            <small class="o-hint">project name → <span class="dlg-strong">{{ name() }}</span></small>
          }
        </div>

        <!-- git: detected → static success line, otherwise → init toggle -->
        @if (detectedGit()) {
          <div class="dlg-choice ok">
            <orr-icon name="check" size="sm" />
            <span class="tx">
              <span class="lb">Git repository already exists</span>
              <small class="o-hint">agents can branch + commit right away</small>
            </span>
          </div>
        } @else {
          <div class="dlg-choice" (click)="gitInit.set(!gitInit())">
            <kj-checkbox size="sm" [checked]="gitInit()" (checkedChange)="gitInit.set($event)" (click)="$event.stopPropagation()">
              <span class="lb">Run git init (no .git found)</span>
              <small class="o-hint">initializes a repo so agents can branch + commit</small>
            </kj-checkbox>
          </div>
        }
      }

      <!-- icon: a radio group of tiles (role=radio, arrows move the choice) -->
      <div class="o-field">
        <span class="o-label">Icon</span>
        <div class="ap-picker" role="radiogroup" aria-label="Project icon" (keydown)="pickKey($event, icons, icon)">
          @for (ic of icons; track ic) {
            <button type="button" class="ap-tile" role="radio" [attr.aria-checked]="icon() === ic" [attr.aria-label]="ic"
              [tabindex]="icon() === ic ? 0 : -1" (click)="icon.set(ic)">
              <orr-icon [name]="ic" [color]="icon() === ic ? color() : 'var(--ink-3)'" />
            </button>
          }
        </div>
      </div>

      <!-- colour: bare swatches, same radio semantics -->
      <div class="o-field">
        <span class="o-label">Color</span>
        <div class="ap-picker ap-swatches" role="radiogroup" aria-label="Project colour" (keydown)="pickKey($event, colors, color)">
          @for (c of colors; track c) {
            <button type="button" class="ap-swatch" role="radio" [attr.aria-checked]="color() === c" [attr.aria-label]="c"
              [tabindex]="color() === c ? 0 : -1" [style.--ap-swatch]="c" (click)="color.set(c)"></button>
          }
        </div>
      </div>

      <kj-button orrDialogFoot kjVariant="outline" (click)="ui.closeAddProject()">Cancel</kj-button>
      <kj-button orrDialogFoot kjVariant="default" [kjDisabled]="!canSubmit()" (click)="submit()"><orr-icon name="plus" size="sm" />Add project</kj-button>
    </orr-dialog-shell>
  `,
  styles: [
    `
      /* Icon / colour pickers: radio tiles (@orrery/styles has no radio).
         Metrics from design/app.html:12917-12930. */
      .ap-picker { display: flex; flex-wrap: wrap; gap: var(--sp-3); }
      .ap-tile {
        display: grid; place-items: center; padding: var(--sp-4);
        border-radius: var(--r-md); border: 1px solid var(--hair); background: var(--panel-2);
        cursor: pointer; transition: background var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease);
      }
      .ap-tile:hover { border-color: var(--hair-2); }
      .ap-tile[aria-checked="true"] { border-color: var(--ui-focus); background: var(--ui-sel); }
      .ap-tile:focus-visible, .ap-swatch:focus-visible { outline: none; box-shadow: var(--ui-ring); }
      .ap-swatches { gap: var(--sp-4); }
      .ap-swatch {
        width: round(calc(26px * var(--density)), 1px); height: round(calc(26px * var(--density)), 1px);
        padding: 0; border-radius: 50%; border: 2px solid transparent; background: var(--ap-swatch); cursor: pointer;
      }
      .ap-swatch[aria-checked="true"] { border-color: var(--ink); box-shadow: 0 0 0 2px var(--panel), 0 0 12px -2px var(--ap-swatch); }
    `,
  ],
})
export class AddProjectModalComponent {
  readonly ui = inject(UiStore);
  private projectActions = inject(ProjectActionsService);
  private projects = inject(ProjectsStore);
  private settings = inject(SettingsStore);
  readonly icons = PROJECT_ICONS;
  readonly colors = PROJECT_COLORS;

  readonly sources = [
    { value: "local", label: "Local folder", icon: "folder" },
    { value: "git", label: "From Git URL", icon: "git" },
  ];
  readonly cloneModes = [
    {
      key: "root" as const,
      label: "Use path as root",
      hint: "the clone lands in a repo-named subfolder",
    },
    {
      key: "project" as const,
      label: "Use path as the project",
      hint: 'repo content lands directly in this folder (clone into ".")',
    },
  ];

  readonly dir = signal("");
  readonly icon = signal(PROJECT_ICONS[0]);
  readonly color = signal(PROJECT_COLORS[0]);
  readonly gitInit = signal(true);
  readonly source = signal<"local" | "git">("local");
  readonly url = signal("");
  readonly cloneMode = signal<"root" | "project">("root");
  readonly shallow = signal(true);

  /** Last URL path segment, ".git" stripped — mirrors the backend derivation. */
  readonly repoName = computed(() => {
    const u = this.url().trim().replace(/\/+$/, "");
    const last = u.split(/[/:]/).pop() || "";
    return last.replace(/\.git$/, "");
  });
  private readonly dirName = computed(() => {
    const d = this.dir().replace(/[/\\]+$/, "");
    return d ? d.split(/[/\\]/).pop() || "" : "";
  });
  readonly name = computed(() =>
    this.source() === "git" && this.cloneMode() === "root" ? this.repoName() : this.dirName(),
  );
  /** Where the repo content will land, previewed under the destination field. */
  readonly destination = computed(() => {
    const d = this.dir().trim().replace(/[/\\]+$/, "");
    if (!d) return "";
    if (this.cloneMode() === "project") return d;
    const sep = d.includes("\\") ? "\\" : "/";
    return this.repoName() ? d + sep + this.repoName() : "";
  });
  readonly canSubmit = computed(() =>
    this.source() === "git"
      ? !!this.url().trim() && !!this.destination()
      : !!this.dir().trim(),
  );
  readonly detectedGit = signal(false);

  private dirEl = viewChild<KjInputComponent>("dirEl");

  constructor() {
    // Esc / outside-click close the overlay, not the store — clear the flag on
    // teardown so the two can never drift.
    inject(DestroyRef).onDestroy(() => this.ui.closeAddProject());
    // Focus the directory field once the view exists. The rAF matters: the
    // dialog runs a focus trap that pulls focus to the first tabbable element
    // on open, and since the source picker became a tab strip that element is
    // now a TAB — so focusing in the same frame gets overridden and the user
    // lands on the picker instead of the field they came here to fill in.
    afterNextRender(() => requestAnimationFrame(() => this.dirEl()?.focus()));
    effect(() => {
      const d = this.dir().trim();
      if (!d || this.source() !== "local") {
        this.detectedGit.set(false);
        this.gitInit.set(true);
        return;
      }
      void this.projects.detectGit(d).then((found) => {
        this.detectedGit.set(found);
        this.gitInit.set(!found);
      });
    });
  }

  /** Arrow keys move a radio group's choice (and focus) — the radio pattern. */
  pickKey(e: KeyboardEvent, list: readonly string[], sig: { (): string; set(v: string): void }): void {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    e.preventDefault();
    sig.set(list[(list.indexOf(sig()) + step + list.length) % list.length]);
    const group = e.currentTarget as HTMLElement;
    requestAnimationFrame(() => group.querySelector<HTMLElement>('[aria-checked="true"]')?.focus());
  }

  async browse() {
    // Start where the user already is (typed/picked dir), else the configured
    // projects folder, else the OS default.
    const start = this.dir().trim() || this.settings.settings().projectsRoot || undefined;
    const dir = await this.projects.pickDirectory(start);
    if (dir) this.dir.set(dir);
  }

  submit() {
    if (!this.canSubmit()) return;
    const git = this.source() === "git";
    this.projectActions.addProject({
      path: this.dir().trim(),
      name: this.name(),
      icon: this.icon(),
      color: this.color(),
      gitInit: this.gitInit(),
      // clone params ride along; the backend decides what to do with them
      sourceUrl: git ? this.url().trim() : undefined,
      sourceMode: git ? this.cloneMode() : undefined,
      depth: git && this.shallow() ? 1 : undefined,
    });
  }
}
