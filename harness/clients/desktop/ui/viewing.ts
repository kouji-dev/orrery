// A file shown by Files or by a viewer (decision 0212): what `viewers.ts` is asked with (the kinds, the person's
// choice, the presses, the copies that could not start), and what a press on the switch does. The switch is drawn by
// `ext-pane.tsx` and the choice is `[layout.open]` of config-ade.toml.
//
// Limits: a viewer that throws or loops while it runs keeps the state `ready`, so nothing here falls back by itself:
// Text is one press away, whatever it does. "First time" of the footer's line is once a run.
import { batch, computed, effect, signal, untracked } from "nsh";
import { call, explain } from "app/orrery.js";
import { desktopCommands, say, views } from "app/state.js";
import type { Item, Pane } from "./arrange.js";
import { word } from "./left.js";
import { plainLine } from "./lines.js";
import { deskTabs, focusedPane, kindOf, kindsKnown, paneKinds, shownTab, updateExtItem } from "./tabs.js";
import { saveRefusal } from "./trouble.js";
import { FILES, TEXT, drawnBy, endingOf, nextWay, onceKey, pathOf, viewerKey, viewersIn, viewersOf, whyOf, type Held, type Kind, type Once } from "./viewers.js";

// ── What is known ───────────────────────────────────────────────────────────────────────────────────────────────

/** `[layout.open]` as the file has it; null until it was read: nobody but Files draws before. */
const fileOpen = signal<Record<string, string> | null>(null);
/** What was pressed and the file does not hold (yet, or it could not be written): it counts for the run. */
const pressed = signal<Record<string, string>>({});
const once = signal<Record<string, Once>>({});
const failed = signal<string[]>([]);
/** Writes on their way: the file read meanwhile is not a hand edit. */
let writing = 0;

const without = <V>(r: Record<string, V>, key: string) => Object.fromEntries(Object.entries(r).filter(([k]) => k !== key));
const open = () => ({ ...fileOpen(), ...pressed() });
/** Made once a change: it is asked for each item of each pane. */
const held = computed<Held | null>(() => (kindsKnown() && kindOf(FILES) && fileOpen() ? { kinds: paneKinds(), open: open(), once: once(), failed: failed() } : null));
/** A file's name, a viewer's or its extension's, or why it stopped, inside the app's own sentence: on one line, cut, and between “ ” when it is more than a word. */
const named = (text: string) => word(plainLine(text));

/** The viewer that draws `item` in `p`; null: Files' own copy, or `p` is another extension's pane. */
export function viewerOf(p: Pane, item: Item | undefined = p.items?.find((i) => i.id === p.item)): string | null {
  if (p.kind !== FILES) return null;
  const h = held();
  return h && drawnBy(p, item, h);
}
/** The viewers that need a copy in `p`. */
export function viewersFor(p: Pane): string[] {
  if (p.kind !== FILES) return [];
  const h = held();
  return h ? viewersIn(p, h) : [];
}
/** The key of the copy that draws in `p`. */
export const drawKey = (p: Pane) => viewerKey(viewerOf(p) ?? p.kind!, p.id);

/** `[layout.open]` as `about` answers it. A choice changed in the file by hand takes over from a press it did not keep. */
export function takeOpen(v: unknown) {
  const next = Object.fromEntries(Object.entries(v && typeof v === "object" ? v : {}).filter((e): e is [string, string] => typeof e[1] === "string"));
  const was = untracked(fileOpen) ?? {};
  batch(() => {
    fileOpen.set(next);
    if (!writing) pressed.update((p) => Object.fromEntries(Object.entries(p).filter(([e]) => was[e] === next[e])));
  });
}

// ── A press ─────────────────────────────────────────────────────────────────────────────────────────────────────

const itemNow = (pane: string, item: string) => untracked(deskTabs).flatMap((t) => t.panes).find((p) => p.id === pane)?.items?.find((i) => i.id === item);

/** `way` for every file of `ending`: drawn from now, then written. */
function remember(ending: string, way: string, title: string) {
  pressed.update((p) => ({ ...p, [ending]: way }));
  const kept = () => untracked(pressed)[ending] === way && pressed.update((p) => without(p, ending));
  if (untracked(fileOpen)?.[ending] === way) return void kept();
  const no = saveRefusal();
  if (no) return say(`✗ Shown as ${title}, not saved: ${no}`);
  writing++;
  call("setting", { key: ["layout", "open", ending], value: way }).then(
    () => {
      writing--;
      batch(() => (fileOpen.update((o) => ({ ...o, [ending]: way })), kept()));
      say(`✓ .${ending} files open as ${title} from now on`);
    },
    (e) => (writing--, say(`✗ Shown as ${title}, not saved: ${explain(e)}`)),
  );
}

/** `file` of `pane` shown as `way` (`text`, or a viewer's kind), for this file now and for its ending from now on; a folder's viewer, and Text pressed to leave one, for this file alone. */
export function showAs(pane: Pane, file: Item, way: string) {
  const item = itemNow(pane.id, file.id) ?? file;
  const ending = endingOf(pathOf(item));
  if (ending === null) return;
  const key = onceKey(pane.id, item.id);
  if (way === TEXT) {
    const now = untracked(() => viewerOf(pane, item));
    if (now && untracked(() => kindOf(now))?.workspace) return once.update((o) => ({ ...o, [key]: { way: TEXT } }));
    return batch(() => (once.update((o) => without(o, key)), remember(ending, TEXT, "Text")));
  }
  const viewer = untracked(() => kindOf(way));
  if (!viewer) return;
  if (item.dirty) return say(`✗ Save ${named(item.title)} first (ctrl+s): ${named(viewer.title)} shows the file on disk`, "mistake");
  batch(() => {
    failed.update((f) => f.filter((k) => k !== viewerKey(way, pane.id)));
    if (item.props?.form) updateExtItem(pane.id, item.id, { props: without(item.props, "form") });
    if (viewer.workspace) {
      once.update((o) => ({ ...o, [key]: { way, folder: true } }));
      return say(`✓ ${named(viewer.title)} is this folder's own: shown for this file, not remembered`);
    }
    once.update((o) => without(o, key));
    remember(ending, way, named(viewer.title));
  });
}

/** Commands' "Show the file in front another way": the next way of the file in front, around. */
export function openAs() {
  untracked(() => {
    const panes = deskTabs().find((t) => t.id === shownTab())?.panes ?? [];
    const p = panes.find((x) => x.id === focusedPane() && x.kind === FILES) ?? panes.find((x) => x.kind === FILES);
    const item = p?.items?.find((i) => i.id === p.item);
    if (!p || !item) return say("✗ No file is in front: open one, then try again.", "mistake");
    const ways = viewersOf(item, paneKinds()).map((k) => k.kind);
    const ending = endingOf(pathOf(item));
    if (!ways.length) return say(`✗ Nothing else opens ${ending ? `.${named(ending)} files` : named(item.title)} here.`, "mistake");
    showAs(p, item, nextWay([...ways, TEXT], viewerOf(p, item) ?? TEXT));
  });
}

// ── What is followed ────────────────────────────────────────────────────────────────────────────────────────────

/** Starts, once, after the panes' own wire (`watchExtPanes`). */
export function watchViewing() {
  call<{ layout?: { open?: unknown } }>("about").then(
    (a) => takeOpen(a?.layout?.open),
    () => untracked(fileOpen) ?? takeOpen({}),
  );
  // An extension installed, updated, or turned off and on (the host sends the kinds when they change): its viewer may start again.
  effect(() => {
    paneKinds();
    untracked(() => failed().length && failed.set([]));
  });
  effect(() => {
    const panes = deskTabs().flatMap((t) => t.panes).filter((p) => p.kind === FILES);
    const kinds = paneKinds();
    untracked(() =>
      batch(() => {
        const files = new Set(panes.flatMap((p) => (p.items ?? []).map((i) => onceKey(p.id, i.id))));
        if (Object.keys(once()).some((k) => !files.has(k))) once.set(Object.fromEntries(Object.entries(once()).filter(([k]) => files.has(k))));
        if (failed().some((k) => !panes.some((p) => k.endsWith(`@${p.id}`)))) failed.update((f) => f.filter((k) => panes.some((p) => k.endsWith(`@${p.id}`))));
        // Edited here: it stays Text after its save (an autosave would put a viewer over the words being typed), until a press.
        for (const p of panes)
          for (const i of p.items ?? []) {
            const key = onceKey(p.id, i.id);
            if (i.dirty && once()[key]?.way !== TEXT && viewersOf(i, kinds).length) once.update((o) => ({ ...o, [key]: { way: TEXT } }));
          }
      }),
    );
  });
  // A viewer that could not start gives Text, and is kept from starting again: its copy, unused, leaves the host's list and its state with it.
  effect(() => {
    for (const p of deskTabs().flatMap((t) => t.panes))
      for (const kind of viewersFor(p)) {
        const v = views().find((x) => x.key === viewerKey(kind, p.id));
        // One being written (`dev`) says why in its place, with Reload; `outside` is retried by the host once a session is there.
        if (!v || v.dev || ["ready", "stale", "building"].includes(v.state) || v.detail?.outside) continue;
        untracked(() => {
          const k: Kind = kindOf(kind)!;
          const shown = viewerOf(p) === kind ? p.items?.find((i) => i.id === p.item) : p.items?.find((i) => viewerOf(p, i) === kind);
          failed.update((f) => [...f, v.key]);
          say(`✗ ${named(k.extTitle ?? k.ext)} stopped: ${named(whyOf(v))}. ${named(shown!.title)} is shown as Text; press ${named(k.title)} to try again.`);
        });
      }
  });
  // The first time an ending opens in a viewer nobody chose: said, with the way back.
  const told = new Set<string>();
  effect(() => {
    for (const p of deskTabs().find((t) => t.id === shownTab())?.panes ?? []) {
      const kind = viewerOf(p);
      const item = kind ? p.items!.find((i) => i.id === p.item)! : undefined;
      if (!kind || !item || views().find((x) => x.key === viewerKey(kind, p.id))?.state !== "ready") continue;
      const ending = endingOf(pathOf(item))!;
      if (told.has(ending) || open()[ending] === kind || once()[onceKey(p.id, item.id)]) continue;
      told.add(ending);
      untracked(() => {
        const k: Kind = kindOf(kind)!;
        desktopCommands.offer?.(`${named(item.title)} opened with ${named(k.extTitle ?? k.ext)}.`, "Text", () => showAs(p, item, TEXT));
      });
    }
  });
}
