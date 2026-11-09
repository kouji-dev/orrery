/**
 * The elements Ink draws (decision 0040 §5): what it declares when it attaches
 * over HTTP, where it has no manifest to be read from. `test/draws.test.tsx`
 * holds this equal to `draws` in `orrery.toml`.
 */
export const DRAWS: readonly string[] = [
  "layout", "banner", "thread", "message", "dock", "input", "footer", "status", "fullscreen", "overlay",
  "consent", "trust", "exit", "toast", "notify", "retry", "update", "mode",
  // The catalog `orrery/1`, rows 1–30 (plan 42 W4.1).
  "button", "list", "command", "collapsible", "row", "column", "box", "divider", "tabs", "heading", "text",
  "badge", "callout", "kv", "link", "code", "markdown", "table", "tree", "stream", "stat", "files", "form",
  "textfield", "checkbox", "choicepicker", "question", "progress", "task", "chart", "image", "raster", "diff", "custom",
];
