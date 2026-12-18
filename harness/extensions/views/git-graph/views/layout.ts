// The diff's Unified / Side by side switch, kept in `[extensions.git-graph] diff` (the same key and words as Changes' and Review's).

import { notify, settings } from "@getorrery/app";
import { saveSetting, signal } from "@getorrery/app/ui";

export type DiffLayout = "unified" | "split";
/** Unified unless the setting says split. */
export const layoutOf = (s: Readonly<Record<string, unknown>>): DiffLayout => (s.diff === "split" ? "split" : "unified");

/** The setting until the person picks, which shows at once and saves it (a refusal is said, the pick still holds for the run). */
export function diffLayout() {
  const picked = signal<DiffLayout | undefined>(undefined);
  const form = (): DiffLayout => picked() ?? layoutOf(settings());
  const pick = (v: DiffLayout) => {
    if (v === form()) return;
    picked.set(v);
    void saveSetting("diff", v).then((r) => {
      if (!r.ok) notify(`${v === "split" ? "Side by side" : "Unified"} holds until Git graph closes, but was not saved: ${r.why}`);
    });
  };
  return { form, pick };
}
