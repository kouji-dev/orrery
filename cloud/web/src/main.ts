import { isDevMode } from "@angular/core";
import { bootstrapApplication } from "@angular/platform-browser";

import { AppComponent } from "./app/app.component";
import { appConfig } from "./app/app.config";

bootstrapApplication(AppComponent, appConfig).catch((err) => console.error(err));

// The PWA (platform plan 06): the shell is cached so the installed app opens
// to its boot screen without the network; the API and the relay are never
// cached (public/sw.js). Production builds only: on the dev server it would
// serve stale bundles.
if (!isDevMode() && "serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => undefined);
  });
}
