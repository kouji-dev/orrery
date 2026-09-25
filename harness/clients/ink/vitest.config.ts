import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    include: ["test/**/*.test.tsx"],
    environment: "node",
    // Ink drives a real (fake) terminal and the smoke test drives a loopback
    // HTTP server; both are timers, neither is a model call.
    testTimeout: 20_000,
    // The fullscreen palette, fixed: a developer's NO_COLOR must not turn the
    // design's marks into mono words under test.
    env: { ORRERY_THEME: "graphite" },
  },
});
