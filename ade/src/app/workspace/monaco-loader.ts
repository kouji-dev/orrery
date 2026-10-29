import { codeMetrics } from "../ui/density";

// The loader, theme and languages are shared with Cloud (@orrery/ui); density stays the ADE's.
export {
  type MonacoApi,
  applyMonacoTheme,
  diffOverviewRulerOptions,
  loadMonaco,
  monacoLanguage,
  monacoScrollbarOptions,
} from "@orrery/ui";

/** The editor options that carry density. Monaco reads these once at create()
 *  and never re-reads them, so a density switch must push them back in. */
export function monacoDensityOptions(): { fontSize: number; lineHeight: number } {
  return codeMetrics();
}

/**
 * Re-apply the current density's code metrics to a live editor (plain or diff).
 * Safe to call with null — the surfaces call it from an effect that may run
 * before, or after, the editor exists.
 */
export function applyMonacoDensity(
  editor: { updateOptions(o: { fontSize: number; lineHeight: number }): void } | null,
): void {
  editor?.updateOptions(monacoDensityOptions());
}
