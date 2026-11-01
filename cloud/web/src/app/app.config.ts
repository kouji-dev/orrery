import {
  type ApplicationConfig,
  provideBrowserGlobalErrorListeners,
  provideZonelessChangeDetection,
  inject,
  provideAppInitializer,
} from "@angular/core";
import { provideRouter, withComponentInputBinding, withInMemoryScrolling } from "@angular/router";
import { KJ_BUTTON_DEFAULTS, provideKjButton } from "@kouji-ui/core";

import { routes } from "./app.routes";
import { Pwa } from "./state/pwa";
import { RelayToken } from "./state/relay-token";
import { ThemeService } from "./state/theme";
import { provideOrreryIcons } from "@getorrery/ui";

export const appConfig: ApplicationConfig = {
  providers: [
    provideBrowserGlobalErrorListeners(),
    provideZonelessChangeDetection(),
    provideRouter(routes, withComponentInputBinding(), withInMemoryScrolling({ anchorScrolling: "enabled" })),
    // The ADE's button vocabulary (kouji-dev/orrery-ade src/app/app.config.ts) plus Cloud's:
    // `quiet` (only its label), `danger-soft` (the design's Destroy / Deny:
    // red ink on a red-tinted ground), `field` (the top bar's search),
    // `attn` (the needs-you pill), `pill` (an action-pill segment) and
    // `avatar` (the account button).
    provideKjButton({
      variants: [...KJ_BUTTON_DEFAULTS.variants, "danger-soft", "field", "attn", "pill", "warning"],
      sizes: KJ_BUTTON_DEFAULTS.sizes,
      defaults: { variant: "ghost", size: "sm" },
    }),
    provideOrreryIcons(),
    provideAppInitializer(() => {
      inject(ThemeService);
      // Early, so the browser's install prompt is caught when it fires.
      inject(Pwa);
      // Drop (and revoke) the account-wide relay token older versions kept in localStorage.
      void inject(RelayToken).migrate();
    }),
  ],
};
