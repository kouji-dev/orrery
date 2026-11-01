import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["test/**/*.test.tsx"],
    environment: "node",
    // The WebAssembly binder (decision 0095) loads once, before any test binds.
    setupFiles: ["test/setup.ts"],
    // Ink drives a real (fake) terminal and the smoke test drives a loopback
    // HTTP server; both are timers, neither is a model call.
    testTimeout: 20_000,
    // The fullscreen palette, fixed: a developer's NO_COLOR must not turn the
    // design's marks into mono words under test.
    // `stream` times are local: held in UTC so the ratatui snapshots match.
    env: { ORRERY_THEME: "graphite", TZ: "UTC" },
  },
});
