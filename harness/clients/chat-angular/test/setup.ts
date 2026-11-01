// The JIT compiler, for TestBed and for kouji-ui's partially compiled
// declarations; the AOT build (ng-packagr) does not use this path.
import "@angular/compiler";

import { getTestBed } from "@angular/core/testing";
import { ready } from "@getorrery/bind";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";

getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());

// jsdom has no matchMedia; the components ask it about motion and colour.
if (typeof window !== "undefined" && typeof window.matchMedia !== "function") {
  Object.defineProperty(window, "matchMedia", {
    value: (query: string) => ({ matches: false, media: query, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {}, onchange: null, dispatchEvent: () => false }),
  });
}

// The WebAssembly binder (decision 0095): loaded once, before any spec draws a
// component, as a client does before its first bind (`ready()`).
await ready();
