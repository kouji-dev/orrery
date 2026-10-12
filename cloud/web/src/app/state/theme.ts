import { Injectable, signal } from "@angular/core";

export type ThemePref = "graphite" | "paper" | "system";

const KEY = "orrery.cloud.theme";

/** The kouji theme name for a resolved theme (ade/src/themes). */
export function themeAttr(pref: ThemePref, prefersLight: boolean): "orrery" | "orrery-light" {
  const light = pref === "paper" || (pref === "system" && prefersLight);
  return light ? "orrery-light" : "orrery";
}

/**
 * Graphite or paper (design/PhoneApp-14 "Theme"). A per-device display
 * preference, like the browser's own colour scheme: it is kept in this
 * browser, not in `config.toml` — no machine runs differently because of it.
 */
@Injectable({ providedIn: "root" })
export class ThemeService {
  readonly pref = signal<ThemePref>(read());
  private readonly media = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: light)") : null;

  constructor() {
    this.apply();
    this.media?.addEventListener?.("change", () => this.apply());
  }

  set(pref: ThemePref): void {
    this.pref.set(pref);
    try {
      localStorage.setItem(KEY, pref);
    } catch {
      /* private mode: the choice lasts this visit */
    }
    this.apply();
  }

  private apply(): void {
    if (typeof document === "undefined") return;
    const attr = themeAttr(this.pref(), !!this.media?.matches);
    document.documentElement.setAttribute("data-theme", attr);
    document.body?.setAttribute("data-orrery-theme", attr === "orrery" ? "graphite" : "paper");
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", attr === "orrery" ? "#17181a" : "#e8e8e8");
  }
}

function read(): ThemePref {
  try {
    const v = localStorage.getItem(KEY);
    if (v === "graphite" || v === "paper" || v === "system") return v;
  } catch {
    /* no storage */
  }
  // Graphite is the design's default (design/PhoneApp-00 `theme: 'graphite'`); paper is a choice.
  return "graphite";
}
