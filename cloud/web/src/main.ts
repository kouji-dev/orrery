import { isDevMode } from "@angular/core";
import { bootstrapApplication } from "@angular/platform-browser";
import { setMonacoWorker } from "@getorrery/ui";

import { AppComponent } from "./app/app.component";
import { appConfig } from "./app/app.config";
import { cacheLoaded, registerWorker } from "./app/state/pwa";

setMonacoWorker(() => new Worker(new URL("./monaco.worker", import.meta.url), { type: "module" }));
bootstrapApplication(AppComponent, appConfig).catch((err) => console.error(err));

// The PWA (platform plan 06): the shell is cached so the installed app opens
// to its boot screen without the network; the API and the relay are never
// cached (public/sw.js). Production builds only: on the dev server it would
// serve stale bundles.
if (!isDevMode() && "serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    registerWorker()
      .then(() => cacheLoaded())
      .catch(() => undefined);
  });
}
