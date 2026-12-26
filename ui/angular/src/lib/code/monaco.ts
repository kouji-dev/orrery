/// <reference path="./monaco-edcore.d.ts" />
/**
 * Monaco for every Orrery front end (the desktop app's IDE mode, the changes view in Agent mode and Cloud):
 * one loader, one token-matched theme, one path → language map. Moved from the desktop app so a diff reads
 * the same everywhere. The app ships Monaco's stylesheet as a non-injected `monaco` style bundle.
 */
import type * as monacoApi from "monaco-editor";

/**
 * Lazy loader for Monaco (B1.1 editor migration). Unlike the CodeMirror setup
 * in `code-lang.ts` (esm.sh at runtime), Monaco is BUNDLED: `edcore.main.js`
 * — the editor plus every editor contribution (find widget, folding, bracket
 * matching, multi-cursor, diff editor) but NONE of the language services — is
 * pulled in through a dynamic import, so it lands in its own lazy chunk that
 * loads the first time an editor mounts. Highlighting is Monarch-only via the
 * per-language `basic-languages` contributions, themselves lazy chunks.
 */
export type MonacoApi = typeof monacoApi;

let corePromise: Promise<MonacoApi> | null = null;
let cssAttached = false;
let makeWorker: (() => Worker) | null = null;

/**
 * Hand Monaco the app's worker, once, before the first editor. The app must own it: Angular only
 * bundles a `new Worker(new URL(...))` written in the app's own source, never one inside a package,
 * so a worker here would 404 and every diff would stay uncoloured.
 * `setMonacoWorker(() => new Worker(new URL("./monaco.worker", import.meta.url), { type: "module" }))`
 */
export function setMonacoWorker(make: () => Worker): void {
  makeWorker = make;
}

/** Attach (once) the complete Monaco stylesheet — built as the non-injected
 *  "monaco" style bundle in angular.json, so it loads with the first editor
 *  rather than with the app shell. */
function attachMonacoCss(): void {
  if (cssAttached) return;
  cssAttached = true;
  const link = document.createElement("link");
  link.rel = "stylesheet";
  link.href = "monaco.css";
  document.head.appendChild(link);
}

/** Load (once) the Monaco editor core; retries are possible after a failure. */
export function loadMonaco(): Promise<MonacoApi> {
  if (!corePromise) {
    attachMonacoCss();
    // Must be in place before the first editor module executes.
    (self as unknown as { MonacoEnvironment?: unknown }).MonacoEnvironment = {
      getWorker: () => {
        if (!makeWorker) throw new Error("Monaco has no worker: call setMonacoWorker() in the app's main.ts.");
        return makeWorker();
      },
    };
    corePromise = import(
      "monaco-editor/esm/vs/editor/edcore.main.js"
    ) as unknown as Promise<MonacoApi>;
    corePromise.catch(() => (corePromise = null));
  }
  return corePromise;
}

// ---------------------------------------------------------------- themes ----

/** Resolve a CSS design token to a Monaco-safe #rrggbb(aa) hex, or undefined. */
export function tokenHex(styles: CSSStyleDeclaration, name: string): string | undefined {
  let raw = styles.getPropertyValue(name).trim();
  if (!raw) return undefined;
  if (raw.startsWith("#")) return raw;
  // color-mix() / oklch(): a canvas normalises any CSS colour to #rrggbb or rgba().
  if (!/^rgba?\(/.test(raw) && typeof document !== "undefined") {
    const ctx = document.createElement("canvas").getContext("2d");
    if (!ctx) return undefined;
    ctx.fillStyle = "#000";
    ctx.fillStyle = raw;
    raw = String(ctx.fillStyle);
    if (raw.startsWith("#")) return raw;
  }
  const m = raw.match(/^rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)(?:[,\s/]+([\d.]+))?\s*\)$/);
  if (!m) return undefined;
  const hex = (n: number): string => Math.round(n).toString(16).padStart(2, "0");
  const alpha = m[4] === undefined ? "" : hex(Number(m[4]) * 255);
  return `#${hex(+m[1])}${hex(+m[2])}${hex(+m[3])}${alpha}`;
}

/**
 * (Re)define + activate the app-matched Monaco theme. Monaco needs concrete
 * hex values, so the app's CSS tokens are resolved from the `[data-theme]`
 * root at call time — call again whenever `ui.tweaks().theme` changes (theme
 * state is global in Monaco: one call restyles every live editor).
 */
export function applyMonacoTheme(monaco: MonacoApi, appTheme: "dark" | "light"): void {
  const root = document.querySelector("[data-theme]") ?? document.documentElement;
  const styles = getComputedStyle(root);
  const colors: Record<string, string> = {};
  const put = (key: string, token: string): void => {
    const v = tokenHex(styles, token);
    if (v) colors[key] = v;
  };
  // T00 / decision 0010: code (editor and diff) sits on the darker --well ground.
  put("editor.background", "--well");
  put("editor.foreground", "--ink");
  put("editorGutter.background", "--well");
  put("editorLineNumber.foreground", "--ink-4");
  put("editorLineNumber.activeForeground", "--ink-2");
  put("diffEditor.insertedTextBackground", "--code-add-bg");
  put("diffEditor.removedTextBackground", "--code-del-bg");
  // whole rows too (Monaco's default is a faint tint); a changed word then layers over its row, darker
  put("diffEditor.insertedLineBackground", "--code-add-bg");
  put("diffEditor.removedLineBackground", "--code-del-bg");
  // Anchor marks in the diff overview ruler (the strip beside the vertical
  // scrollbar). Monaco would otherwise derive them from the *TextBackground
  // pair above, which is a ~90%-transparent row tint and all but invisible as
  // a 15px-wide mark — so they get the solid diff INK tokens instead, the same
  // green/red the rest of the app uses for added/removed.
  put("diffEditorOverview.insertedForeground", "--code-add-ink");
  put("diffEditorOverview.removedForeground", "--code-del-ink");
  // The slider and the diff ruler's viewport box both paint these colours OVER the change marks,
  // so they stay translucent: the marks must read without scrolling. Hex alpha on a solid token.
  const slider = (key: string, alpha: string): void => {
    const v = tokenHex(styles, "--ink-4");
    if (v) colors[key] = v.slice(0, 7) + alpha;
  };
  slider("scrollbarSlider.background", "40");
  slider("scrollbarSlider.hoverBackground", "66");
  slider("scrollbarSlider.activeBackground", "80");
  // Belt and braces with monacoScrollbarOptions()' overviewRulerBorder:false —
  // any surface that leaves the rule on gets the app hairline rather than
  // Monaco's default, which is a hard seam against --panel.
  put("editorOverviewRuler.border", "--hair-2");
  // Syntax colours come from the shared --syn-* tokens (@getorrery/styles), the same
  // ones orr-code / orr-diff paint with, so every code surface reads alike.
  const rules: { token: string; foreground: string }[] = [];
  const syn = (tokens: string[], token: string): void => {
    const v = tokenHex(styles, token);
    if (v) for (const t of tokens) rules.push({ token: t, foreground: v.slice(1, 7) });
  };
  syn(["keyword", "keyword.control", "storage", "storage.type"], "--syn-kw");
  syn(["string", "string.escape", "attribute.value"], "--syn-str");
  syn(["number", "number.hex", "number.float"], "--syn-num");
  syn(["comment", "comment.doc"], "--syn-com");
  syn(["type", "type.identifier", "entity.name.type"], "--syn-type");
  const name = `orrery-${appTheme}`;
  monaco.editor.defineTheme(name, {
    base: appTheme === "dark" ? "vs-dark" : "vs",
    inherit: true,
    rules,
    colors,
  });
  monaco.editor.setTheme(name);
}

/**
 * Diff-surface options that turn on Monaco's OWN diff overview ruler: a strip
 * beside the vertical scrollbar carrying one mark per changed region (removed
 * on the original lane, inserted on the modified lane), so a long file shows
 * where its changes are at a glance and the strip can be clicked/dragged to
 * scroll straight to one. Monaco owns the marks — nothing here hand-rolls a
 * scrollbar overlay. Their colours are the two `diffEditorOverview.*` theme
 * keys applyMonacoTheme() resolves from --code-add-ink / --code-del-ink, which
 * is what keeps them correct in both the light and the dark theme.
 *
 * `overviewRulerBorder: false` drops the inner editors' own 1px ruler rule,
 * which would otherwise draw a second vertical line right next to the strip.
 */
export function diffOverviewRulerOptions(): {
  renderOverviewRuler: boolean;
  overviewRulerBorder: boolean;
} {
  return { renderOverviewRuler: true, overviewRulerBorder: false };
}

/**
 * Scrollbar geometry that matches the app's own bars (styles.css
 * `::-webkit-scrollbar`, 9px lane / 5px visible thumb). Monaco's defaults are
 * 14px vertical and 12px horizontal with the slider filling the whole lane,
 * which next to a native bar reads as a different widget entirely.
 *
 * The app fakes its 5px thumb with a 2px transparent border + background-clip;
 * Monaco can't do that, but VerticalScrollbar centres the slider in the lane
 * ((scrollbarSize - sliderSize) / 2), so a 9/5 pair lands in the same place.
 * Slider size has to be given explicitly — it defaults to the scrollbar size,
 * not to a padded fraction of it.
 *
 * `useShadows` kills the drop shadow Monaco casts over scrolled-away content,
 * which the app has nowhere else and which dirties --panel. The slider colours
 * come from the `scrollbarSlider.*` theme keys applyMonacoTheme() resolves.
 */
export function monacoScrollbarOptions(): {
  scrollbar: {
    verticalScrollbarSize: number;
    horizontalScrollbarSize: number;
    verticalSliderSize: number;
    horizontalSliderSize: number;
    useShadows: boolean;
  };
  overviewRulerBorder: boolean;
} {
  return {
    scrollbar: {
      verticalScrollbarSize: 9,
      horizontalScrollbarSize: 9,
      verticalSliderSize: 5,
      horizontalSliderSize: 5,
      useShadows: false,
    },
    overviewRulerBorder: false,
  };
}

// ------------------------------------------------------------- languages ----

/**
 * langId() canonical tag → Monaco language. `load` imports the Monarch
 * contribution (static specifiers so each becomes a bundled lazy chunk); `id`
 * is the Monaco language id the model should be set to. Tags with no Monarch
 * grammar in `basic-languages` (haskell, erlang, nginx, wast, diff) render
 * plain — same graceful degradation as the CM loader.
 */
interface MonacoLang {
  id: string;
  load: () => Promise<unknown>;
}

const ML = (id: string, load: () => Promise<unknown>): MonacoLang => ({ id, load });

const LANGS: Record<string, MonacoLang> = {
  // TS tokenizer covers JS; langId collapses js/ts/jsx/tsx into one tag.
  javascript: ML("typescript", () =>
    import("monaco-editor/esm/vs/basic-languages/typescript/typescript.contribution.js")),
  // no Monarch json grammar without the json language service — the TS
  // tokenizer highlights strings/numbers/braces correctly for JSON.
  json: ML("typescript", () =>
    import("monaco-editor/esm/vs/basic-languages/typescript/typescript.contribution.js")),
  css: ML("css", () => import("monaco-editor/esm/vs/basic-languages/css/css.contribution.js")),
  sass: ML("scss", () => import("monaco-editor/esm/vs/basic-languages/scss/scss.contribution.js")),
  less: ML("less", () => import("monaco-editor/esm/vs/basic-languages/less/less.contribution.js")),
  html: ML("html", () => import("monaco-editor/esm/vs/basic-languages/html/html.contribution.js")),
  vue: ML("html", () => import("monaco-editor/esm/vs/basic-languages/html/html.contribution.js")),
  angular: ML("html", () => import("monaco-editor/esm/vs/basic-languages/html/html.contribution.js")),
  xml: ML("xml", () => import("monaco-editor/esm/vs/basic-languages/xml/xml.contribution.js")),
  markdown: ML("markdown", () =>
    import("monaco-editor/esm/vs/basic-languages/markdown/markdown.contribution.js")),
  rust: ML("rust", () => import("monaco-editor/esm/vs/basic-languages/rust/rust.contribution.js")),
  python: ML("python", () =>
    import("monaco-editor/esm/vs/basic-languages/python/python.contribution.js")),
  java: ML("java", () => import("monaco-editor/esm/vs/basic-languages/java/java.contribution.js")),
  groovy: ML("java", () => import("monaco-editor/esm/vs/basic-languages/java/java.contribution.js")),
  yaml: ML("yaml", () => import("monaco-editor/esm/vs/basic-languages/yaml/yaml.contribution.js")),
  sql: ML("sql", () => import("monaco-editor/esm/vs/basic-languages/sql/sql.contribution.js")),
  cpp: ML("cpp", () => import("monaco-editor/esm/vs/basic-languages/cpp/cpp.contribution.js")),
  php: ML("php", () => import("monaco-editor/esm/vs/basic-languages/php/php.contribution.js")),
  go: ML("go", () => import("monaco-editor/esm/vs/basic-languages/go/go.contribution.js")),
  shell: ML("shell", () =>
    import("monaco-editor/esm/vs/basic-languages/shell/shell.contribution.js")),
  toml: ML("ini", () => import("monaco-editor/esm/vs/basic-languages/ini/ini.contribution.js")),
  properties: ML("ini", () => import("monaco-editor/esm/vs/basic-languages/ini/ini.contribution.js")),
  ruby: ML("ruby", () => import("monaco-editor/esm/vs/basic-languages/ruby/ruby.contribution.js")),
  csharp: ML("csharp", () =>
    import("monaco-editor/esm/vs/basic-languages/csharp/csharp.contribution.js")),
  kotlin: ML("kotlin", () =>
    import("monaco-editor/esm/vs/basic-languages/kotlin/kotlin.contribution.js")),
  scala: ML("scala", () =>
    import("monaco-editor/esm/vs/basic-languages/scala/scala.contribution.js")),
  dart: ML("dart", () => import("monaco-editor/esm/vs/basic-languages/dart/dart.contribution.js")),
  objectivec: ML("objective-c", () =>
    import("monaco-editor/esm/vs/basic-languages/objective-c/objective-c.contribution.js")),
  swift: ML("swift", () =>
    import("monaco-editor/esm/vs/basic-languages/swift/swift.contribution.js")),
  lua: ML("lua", () => import("monaco-editor/esm/vs/basic-languages/lua/lua.contribution.js")),
  perl: ML("perl", () => import("monaco-editor/esm/vs/basic-languages/perl/perl.contribution.js")),
  r: ML("r", () => import("monaco-editor/esm/vs/basic-languages/r/r.contribution.js")),
  clojure: ML("clojure", () =>
    import("monaco-editor/esm/vs/basic-languages/clojure/clojure.contribution.js")),
  julia: ML("julia", () =>
    import("monaco-editor/esm/vs/basic-languages/julia/julia.contribution.js")),
  powershell: ML("powershell", () =>
    import("monaco-editor/esm/vs/basic-languages/powershell/powershell.contribution.js")),
  dockerfile: ML("dockerfile", () =>
    import("monaco-editor/esm/vs/basic-languages/dockerfile/dockerfile.contribution.js")),
};

const loadedLangs = new Set<string>();

/**
 * Resolve a `langId()` tag to a registered Monaco language id, loading its
 * Monarch contribution on first use. Unknown tags (or a failed grammar chunk)
 * resolve to "plaintext" — the file still renders, just untokenized.
 */
export async function monacoLanguage(lang: string): Promise<string> {
  const def = LANGS[lang];
  if (!def) return "plaintext";
  if (!loadedLangs.has(def.id)) {
    try {
      await def.load();
      loadedLangs.add(def.id);
    } catch (e) {
      console.warn("[monaco-loader] grammar load failed for", lang, e);
      return "plaintext";
    }
  }
  return def.id;
}

// extension → the canonical grammar tag understood by code-lang's `loadLangExt`
// (a key in its LANGS map). Distinct from LANG_LABELS, which is display-only.
const LANG_ID: Record<string, string> = {
  ts: "javascript", mts: "javascript", cts: "javascript", tsx: "javascript",
  js: "javascript", mjs: "javascript", cjs: "javascript", jsx: "javascript",
  json: "json", jsonc: "json", json5: "json",
  css: "css", scss: "sass", sass: "sass", less: "less",
  html: "html", htm: "html", xhtml: "html",
  xml: "xml", svg: "xml", xsd: "xml", xsl: "xml", plist: "xml", wsdl: "xml",
  md: "markdown", markdown: "markdown", mdx: "markdown",
  rs: "rust", py: "python", pyw: "python", pyi: "python",
  java: "java", yaml: "yaml", yml: "yaml", toml: "toml", sql: "sql",
  c: "cpp", h: "cpp", cpp: "cpp", cc: "cpp", cxx: "cpp", hpp: "cpp", hh: "cpp", hxx: "cpp",
  php: "php", go: "go", vue: "vue", wat: "wast", wast: "wast",
  rb: "ruby", gemspec: "ruby", rake: "ruby",
  cs: "csharp", kt: "kotlin", kts: "kotlin", scala: "scala", sc: "scala",
  dart: "dart", swift: "swift", lua: "lua", pl: "perl", pm: "perl",
  r: "r", clj: "clojure", cljs: "clojure", cljc: "clojure", edn: "clojure",
  hs: "haskell", jl: "julia", erl: "erlang", hrl: "erlang",
  ps1: "powershell", psm1: "powershell", groovy: "groovy", gradle: "groovy",
  diff: "diff", patch: "diff",
  properties: "properties", ini: "properties", env: "properties", cfg: "properties", conf: "properties",
  sh: "shell", bash: "shell", zsh: "shell",
};

/** Canonical CodeMirror grammar tag for a path (""=no grammar / plain text). */
export function langId(path: string): string {
  const name = path.replace(/\/$/, "").split("/").pop() ?? "";
  if (/^dockerfile$/i.test(name) || /\.dockerfile$/i.test(name)) return "dockerfile";
  // Angular CLI template convention → the Angular grammar (html + bindings)
  if (/\.component\.html$/i.test(name)) return "angular";
  const dot = name.lastIndexOf(".");
  if (dot < 0) return "";
  return LANG_ID[name.slice(dot + 1).toLowerCase()] ?? "";
}

/** The Monaco language for a path, its grammar loaded: "plaintext" when there is none. */
export function monacoLanguageFor(path: string): Promise<string> {
  return monacoLanguage(langId(path));
}
