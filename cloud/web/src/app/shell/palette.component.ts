import { ChangeDetectionStrategy, Component, computed, inject, signal } from "@angular/core";
import { Router } from "@angular/router";
import { KjCommandItemComponent, KjCommandPaletteComponent, KjCommandPaletteFooter } from "@kouji-ui/components";
import { OrrKbdComponent } from "@getorrery/ui";

import { type PaletteItem, filterPalette, paletteItems } from "../lib/palette";
import { CloudStore } from "../state/cloud.store";
import { UiStore } from "../state/ui.store";

/**
 * Ctrl K (design/CloudApp-14): machines, sessions and commands on kouji's
 * `<kj-command-palette>` — kj owns the dialog, the combobox/listbox tree and
 * the keys (↑ ↓ Home End Enter Esc); the rows and the filter are ours
 * (`lib/palette.ts`), hence `kjShouldFilter=false`.
 */
@Component({
  selector: "cw-palette",
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [KjCommandPaletteComponent, KjCommandItemComponent, KjCommandPaletteFooter, OrrKbdComponent],
  host: { "(document:keydown.escape)": "ui.paletteOpen() && close()" },
  template: `
    @if (ui.paletteOpen()) {
      <kj-command-palette
        class="cw-palette"
        kjAriaLabel="Search"
        kjPlaceholder="Search repos, sessions, machines and commands"
        [kjOpen]="true"
        (kjOpenChange)="$event || ui.closePalette()"
        [kjShouldFilter]="false"
        [kjEscBadge]="false"
        [kjAutoCloseOnActivate]="false"
        [(kjQuery)]="query"
        (kjActivate)="pick($event.value)"
      >
        @for (r of rows(); track r.value) {
          <kj-command-item [kjValue]="r.value">
            <span class="o-palette__group">{{ r.group }}</span>
            <span class="o-palette__label">{{ r.label }}</span>
            <span class="o-palette__sub">{{ r.sub }}</span>
          </kj-command-item>
        }
        <div kjCommandPaletteFooter class="o-palette__foot">
          <span><orr-kbd keys="↑" [inline]="false" /> <orr-kbd keys="↓" [inline]="false" /> move</span>
          <span><orr-kbd keys="Enter" [inline]="false" /> open</span>
          <span><orr-kbd keys="Ctrl N" [inline]="false" /> new session</span>
        </div>
      </kj-command-palette>
    }
  `,
})
export class PaletteComponent {
  protected readonly ui = inject(UiStore);
  private readonly store = inject(CloudStore);
  private readonly router = inject(Router);

  protected readonly query = signal("");
  private readonly items = computed(() => paletteItems(this.store.machines(), this.store.sessions()));
  protected readonly rows = computed(() => filterPalette(this.items(), this.query()));

  protected close(): void {
    this.query.set("");
    this.ui.closePalette();
  }

  protected pick(value: unknown): void {
    const item: PaletteItem | undefined = this.items().find((i) => i.value === value);
    if (!item) return;
    this.query.set("");
    const a = item.action;
    if (a.kind === "new-session") {
      this.ui.openNewSession();
      return;
    }
    this.ui.closePalette();
    if (a.kind === "machine") void this.router.navigate(["/machines", a.id]);
    else if (a.kind === "session") void this.router.navigate(["/sessions", a.machine, a.id]);
    else void this.router.navigate(["/add"]);
  }
}
