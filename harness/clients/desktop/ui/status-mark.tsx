// A view's button state (board `#feedback-asks` 04): the one store of what views set with `desk.self.status` (the
// host checked it and keys it by the view), and the one mark that draws it, on the strip's tabs and the pane's view
// buttons. One signal per view, so one view's change redraws its own mark only; a timer only while one loads.
import { cleanup, effect, signal, untracked, Text, View, type Signal } from "nsh";
import { countText, ds, fs, palette, radius, tip } from "@getorrery/app/ui";
import { StateMark } from "app/catalog/state-mark.js";
import { call, on } from "app/orrery.js";
import { next, shownOf, statusOf, wakeAt, type Kept, type Shown } from "./pane-status.js";
import { motion } from "./shell.js";
import { followWorking, turn } from "./strip.js";

// By view key; an entry goes when the host says null (its view set none, or closed: `forget_views`), so the map is
// as large as the views that set a state, never more.
const kept = new Map<string, Signal<Kept | undefined>>();
const timers = new Map<string, ReturnType<typeof setTimeout>>();
/** Bumped when a view gets its first state or loses it: a mark of a view with none waits on this alone. */
const keys = signal(0);

function arm(key: string, now: number) {
  const s = kept.get(key);
  const at = wakeAt(s && untracked(s), now);
  if (at === undefined) return;
  timers.set(
    key,
    setTimeout(() => {
      timers.delete(key);
      const s = kept.get(key);
      if (!s) return;
      s.set({ ...untracked(s)! });
      arm(key, Date.now());
    }, at - now),
  );
}

/** The host's `view.status { key, status }`. */
function take(f: any) {
  const key = typeof f?.key === "string" ? f.key : "";
  if (!key) return;
  const now = Date.now();
  clearTimeout(timers.get(key));
  timers.delete(key);
  const s = kept.get(key);
  const k = next(s && untracked(s), statusOf(f.status), now);
  if (!k) {
    if (!s) return;
    s.set(undefined);
    kept.delete(key);
    keys.update((n) => n + 1);
    return;
  }
  if (s) s.set(k);
  else {
    kept.set(key, signal<Kept | undefined>(k));
    keys.update((n) => n + 1);
  }
  arm(key, now);
}
on("view.status", take);
// What views set before this shell started (a reload): the host kept it.
call<any[]>("viewStatus").then((all) => (all ?? []).forEach(take), () => undefined);

/** What view `key`'s button shows now; `shown`: the view is on screen. Reactive. */
export function statusShown(key: string, shown: boolean): Shown {
  const s = kept.get(key);
  if (!s) return (keys(), null);
  return shownOf(s(), Date.now(), shown);
}

/** The state as a menu row's right-hand word (the pane switcher): the count, `…` loading, `✗` failed. */
export function statusHint(key: string): string | undefined {
  const s = statusShown(key, false);
  if (!s) return undefined;
  return s.kind === "ring" ? "…" : s.kind === "failed" ? (s.n ? `✗ ${countText(s.n)}` : "✗") : countText(s.n);
}

/** The count's box (the kit's muted count): 16 high, at least 16 wide, so the ring in its place never moves the title. */
const box = { minWidth: 16, height: 16, paddingHorizontal: 5, borderRadius: radius.md, alignItems: "center", justifyContent: "center", flexShrink: 0 } as const;

/** View `view`'s button state after its title: a count, the ring (turning unless motion is reduced), or the failure. */
export function StatusMark(p: { view: string; shown: boolean }) {
  const s = () => statusShown(p.view, p.shown);
  const failed = () => { const v = s(); return v?.kind === "failed" ? v : undefined; };
  const count = () => { const v = s(); return v?.kind === "count" ? v.n : undefined; };
  const who = () => `status:${p.view}`;
  effect(() => {
    const ring = s()?.kind === "ring";
    const w = who();
    untracked(() => followWorking(w, ring));
  });
  cleanup(() => followWorking(who(), false));
  return (
    <>
      {s()?.kind === "ring" ? (
        <View accessibilityLabel="Loading" style={{ ...box, paddingHorizontal: 0, width: 16 }}>
          <StateMark state="working" angle={() => (motion() ? turn() : null)} />
        </View>
      ) : s()?.kind === "failed" ? (
        <View tooltip={tip(failed()!.why)} accessibilityLabel={`Failed: ${failed()!.why}`} style={{ ...box, backgroundColor: failed()!.n ? ds.hover : "transparent" }}>
          <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: palette.er }}>{failed()!.n ? countText(failed()!.n!) : "✗"}</Text>
        </View>
      ) : s()?.kind === "count" ? (
        <View accessibilityLabel={countText(count()!)} style={{ ...box, backgroundColor: ds.hover }}>
          <Text style={{ fontFamily: ds.mono, fontSize: fs.tag, color: palette.d2 }}>{countText(count()!)}</Text>
        </View>
      ) : null}
    </>
  );
}
