import { Injectable, TemplateRef, inject, signal } from "@angular/core";
import { KjToastService } from "@kouji-ui/core";

export type ToastTone = "ok" | "error";

export interface ToastData {
  tone: ToastTone;
}

/** How long a toast stays (design/CloudApp-00 `flash`: 2.6 s). */
export const TOAST_MS = 2600;

/**
 * Toasts on kouji's `KjToastService`: the shell registers the one template
 * (design/CloudApp-00's toast: check mark + one line, bottom right) and every
 * page calls `ok()` / `error()`.
 */
@Injectable({ providedIn: "root" })
export class Toasts {
  private readonly kj = inject(KjToastService);
  private template: TemplateRef<never> | null = null;
  /** The last message, for specs and for a screen reader's live region. */
  readonly last = signal<string>("");

  register(template: TemplateRef<unknown>): void {
    this.template = template as TemplateRef<never>;
  }

  ok(message: string): void {
    this.show(message, "ok");
  }

  error(message: string): void {
    this.show(message, "error", 6000);
  }

  private show(message: string, tone: ToastTone, duration = TOAST_MS): void {
    this.last.set(message);
    if (!this.template) return;
    this.kj.show(this.template, { message, duration, variant: "default", data: { tone } satisfies ToastData });
  }
}
