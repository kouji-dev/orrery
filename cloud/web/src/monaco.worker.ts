/// <reference lib="webworker" />
// Monaco's base editor worker (diffs, word services). It lives in the app because Angular only
// bundles a worker written in the app's own source. No language-service workers are shipped:
// highlighting is Monarch-only.
import "monaco-editor/esm/vs/editor/editor.worker.js";
