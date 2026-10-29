import { Injectable, signal } from "@angular/core";

/** Below this width the app is the phone layout (design/PhoneApp-00, 390 px). */
export const PHONE_QUERY = "(max-width: 640px)";

/**
 * Desktop or phone. One app, two layouts: the phone is this web app installed
 * as a PWA (platform decision 0002, plan 06), not a second app.
 */
@Injectable({ providedIn: "root" })
export class LayoutService {
  private readonly media = typeof matchMedia === "function" ? matchMedia(PHONE_QUERY) : null;
  readonly phone = signal<boolean>(!!this.media?.matches);
  /** Running installed (home screen), not in a browser tab. */
  readonly standalone = signal<boolean>(typeof matchMedia === "function" && matchMedia("(display-mode: standalone)").matches);

  constructor() {
    this.media?.addEventListener?.("change", (e) => this.phone.set(e.matches));
  }
}
