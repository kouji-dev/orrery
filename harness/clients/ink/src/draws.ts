/**
 * The elements Ink draws (decision 0040 §5): what it declares when it attaches
 * over HTTP, where it has no manifest to be read from. `test/draws.test.tsx`
 * holds this equal to `draws` in `orrery.toml`.
 */
export const DRAWS: readonly string[] = [
  "layout", "banner", "thread", "message", "dock", "input", "footer", "status", "fullscreen", "overlay",
  "consent", "trust", "exit", "toast", "notify", "retry", "update", "mode",
];
