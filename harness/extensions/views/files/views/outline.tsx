// A Markdown preview's outline (board `files-markdown-outline`): a column of ticks over the text's left margin, one per
// heading, that opens on the pointer into a list of names. Resting and open are one element: one progress `k`
// (0..1) drives every number (`outlineFrame`), tweened towards 1 on enter and towards 0 on leave from wherever it is,
// so closing is opening played back.
//
// The keyboard route: `ctrl+shift+o` opens the list with the keys; up and down move the row, enter goes to the heading
// and closes, typing narrows the list, esc closes. The typed text goes to a hidden field the list takes the focus with.
//
// Limits:
// - Keyboard: a list opened by the keys stays open until esc or enter, even when the pointer leaves it; a list opened
//   by the pointer closes when it leaves, as before. Typing narrows by name (a substring, any case, blank = all); the
//   text typed is drawn nowhere, an empty result says what it was ("No heading matches ...").
// - Keyboard, Both: the Source editor has the focus there; the list takes it while open, and after esc the focus is
//   off the text until a click (a Preview shown alone gives the focus back to its page keys).
// - Shown over the Preview only, not in Source. Needs two headings or more.
// - ATX headings only; over 40 headings only the first two depths. Fewer than 2: nothing drawn.
// - The panel's shadow switches on with the first step of opening; it has no alpha of its own.
// - The name's slide is its left margin moving (the kit has no transform). The full name is a tooltip on every row,
//   not only on a cut one: the kit does not say when a name is cut.

import { cleanup, computed, desktop, ds, effect, focusRing, Input, keymap, Muted, palette, radius, signal, Scroll, Text, untracked, View } from "@getorrery/app/ui";
import * as ui from "@getorrery/app/ui";
import { currentHeading, easeOut, filterHeadings, OUTLINE_MAX, OUTLINE_MS, outlineFrame, stepSel, type Heading } from "./markdown";

/** `from` to `to` over `ms`, eased out, each step given to `set`; returns what stops it. Reduced motion: at once. */
function tween(from: number, to: number, ms: number, set: (v: number) => void): () => void {
  const reduced = Boolean((ui as any).reduceMotion?.());
  if (reduced || from === to) {
    set(to);
    return () => undefined;
  }
  let timer: any;
  const t0 = Date.now();
  const step = () => {
    const t = Math.min(1, (Date.now() - t0) / ms);
    set(t >= 1 ? to : from + (to - from) * easeOut(t));
    if (t < 1) timer = setTimeout(step, 16);
  };
  step();
  return () => clearTimeout(timer);
}

const hex = (a: number) => Math.round(Math.max(0, Math.min(1, a)) * 255).toString(16).padStart(2, "0");
const TICK = [14, 10, 6];
const INDENT = [0, 10, 22];
const SET = [0, 4, 8];
/** One row's height when open (`outlineFrame` at k 1): what a keyboard move scrolls by. */
const ROW = outlineFrame(1, 0, 0).row;

export function Outline(p: {
  headings: () => Heading[];
  /** Each heading's top in the preview's content (points), by key. */
  tops: () => Map<string, number>;
  /** The preview's scroll offset and its height. */
  y: () => number;
  size: () => number;
  width: () => number;
  /** Scroll the preview so `top` is at its top. */
  onGo: (top: number) => void;
  /** The keyboard route: on while the list has the keys, so the page keys stand down. Off when the outline unmounts. */
  kbd: { (): boolean; set(v: boolean): void };
}) {
  const shown = computed(() => {
    const all = p.headings();
    return all.length < 2 ? [] : all.length > OUTLINE_MAX ? all.filter((h) => h.depth <= 2) : all;
  });
  const k = signal(0);
  const over = signal(false);
  const hov = signal(-1);
  /** The typed text (the filter) and the row the keys are on, by index in `visible` (-1: none). */
  const filter = signal("");
  const sel = signal(-1);
  /** The rows listed: `shown` narrowed by the typed text. */
  const visible = computed(() => filterHeadings(shown(), filter()));
  /** The heading last pressed (its key), current until the reader scrolls on by themselves. */
  const forced = signal<string | null>(null);
  let pressedAt = 0;
  let stop = () => undefined as void;
  let leave: ReturnType<typeof setTimeout> | undefined;
  let chase: ReturnType<typeof setInterval> | undefined;
  let focusing: ReturnType<typeof setTimeout>[] = [];
  let sink: any;
  let sv: any;
  const view = { y: 0, size: 0 };
  cleanup(() => (stop(), clearTimeout(leave), clearInterval(chase), focusing.forEach(clearTimeout), p.kbd.set(false)));
  // A heading far down has no top yet: the preview lays its blocks out as they come near. Scroll to the end of what
  // is laid out until its top is known (3.6 s at most), then to it.
  const go = (key: string) => {
    clearInterval(chase);
    let tries = 0;
    const step = () => {
      pressedAt = Date.now();
      const top = untracked(p.tops).get(key);
      p.onGo(top ?? Number.MAX_SAFE_INTEGER);
      return top !== undefined || ++tries > 30;
    };
    if (!step()) chase = setInterval(() => step() && clearInterval(chase), 120);
  };
  const press = (h: Heading) => {
    forced.set(h.key);
    go(h.key);
  };
  /** Closes the list (the pointer's and the keys'): the keys go back to the text, the typed text is dropped. */
  const shut = () => {
    over.set(false);
    filter.set("");
    sel.set(-1);
    if (untracked(() => p.kbd())) {
      p.kbd.set(false);
      sink?.blur?.();
    }
  };
  /** Opens the list with the keys: the current row picked, the field given the focus. */
  const open = () => {
    if (untracked(() => shown().length) < 2) return;
    const list = untracked(shown);
    const at = untracked(curKey);
    filter.set("");
    sel.set(Math.max(0, list.findIndex((h) => h.key === at)));
    over.set(true);
    p.kbd.set(true);
    // Asked again after the next layouts: nsh drops a focus asked for before the field is laid out (as `Preview`'s).
    focusing = [0, 50, 200].map((ms) => setTimeout(() => sink?.focus?.(), ms));
  };
  // Scrolls the list so row `i` is in view (the keys' rows; the list is taller than its panel past a few rows).
  const reveal = (i: number) => {
    if (!view.size || i < 0) return;
    const top = i * ROW;
    if (top < view.y) sv?.scrollTo({ y: top, animated: false });
    else if (top + ROW > view.y + view.size) sv?.scrollTo({ y: top + ROW - view.size, animated: false });
  };
  const choose = () => {
    const h = visible()[sel()];
    if (!h) return;
    press(h);
    shut();
  };
  cleanup(keymap.bind("ctrl+shift+o", open, { when: "always" }));
  effect(() => {
    const to = over() ? 1 : 0;
    untracked(() => {
      stop();
      stop = tween(k(), to, OUTLINE_MS, (v) => k.set(v));
    });
  });
  effect(() => {
    if (over()) cleanup(keymap.bind("escape", shut, { when: "always" }));
  });
  effect(() => {
    if (!p.kbd()) return;
    const move = (d: number) => {
      sel.set(stepSel(sel(), visible().length, d));
      reveal(sel());
    };
    cleanup(keymap.bind({ up: () => move(-1), down: () => move(1), enter: choose, escape: shut }, { when: "always" }));
  });
  effect(() => {
    p.y();
    if (forced() !== null && Date.now() - pressedAt > 450) forced.set(null);
  });
  /** The heading the reader is at (its key): the one pressed, else the last heading above the top quarter. */
  const curKey = computed(() => {
    const list = shown();
    return forced() ?? list[currentHeading(list.map((h) => p.tops().get(h.key) ?? Infinity), p.y(), p.size())]?.key ?? null;
  });
  const f = computed(() => outlineFrame(k(), shown().length, p.width()));
  const row = (h: () => Heading, i: () => number) => {
    const cur = () => h().key === curKey();
    const lit = () => hov() === i() || (p.kbd() && sel() === i());
    return (
      <View
        onMouseEnter={() => hov.set(i())}
        onMouseLeave={() => hov() === i() && hov.set(-1)}
        onPress={() => {
          pressedAt = Date.now();
          press(h());
        }}
        focusVisibleStyle={focusRing()}
        accessibilityLabel={h().title}
        tooltip={h().title}
        style={{
          height: f().row,
          flexShrink: 0,
          flexDirection: "row",
          alignItems: "center",
          paddingHorizontal: 4,
          borderRadius: radius.sm,
          backgroundColor: k() > 0.9 && lit() ? palette.chip : "transparent",
        }}
      >
        <View style={{ flexShrink: 0, width: TICK[h().depth - 1], height: cur() ? 3 : 2, marginLeft: SET[h().depth - 1], borderRadius: radius.pill, backgroundColor: cur() ? palette.ink : palette.dd }} />
        <Text
          style={{
            numberOfLines: 1,
            flexShrink: 1,
            minWidth: 0,
            marginLeft: 9 + INDENT[h().depth - 1] + f().slide,
            opacity: f().name,
            fontSize: h().depth === 3 ? 12 : 12.5,
            fontWeight: h().depth === 1 ? "600" : cur() ? "500" : "400",
            color: cur() || lit() ? palette.ink : h().depth === 3 ? palette.d : h().depth === 1 ? palette.d2 : palette.d,
          }}
        >
          {h().title}
        </Text>
      </View>
    );
  };
  if (!desktop) return null;
  return (
    // Over the preview's left edge, centred on its height, never in the pointer's way outside the panel.
    <View style={{ position: "absolute", left: 6, top: 0, bottom: 0, flexDirection: "column", justifyContent: "center", alignItems: "flex-start", pointerEvents: "box-none" }}>
      {/* The keys' field: unseen and out of the pointer's way; what is typed in it is the filter. */}
      <Input
        ref={(r: any) => (sink = r)}
        value={filter()}
        onChange={(v: string) => {
          filter.set(v);
          sel.set(filterHeadings(shown(), v).length ? 0 : -1);
        }}
        accessibilityLabel="Heading outline: type to filter"
        style={{ position: "absolute", left: 0, top: 0, width: 1, height: 1, opacity: 0, pointerEvents: "none" }}
      />
      {shown().length < 2 ? null : (
        <View
          onMouseEnter={() => (clearTimeout(leave), over.set(true))}
          // A list the keys opened stays until esc or enter: a pointer that leaves it does not close it.
          onMouseLeave={() => (clearTimeout(leave), (leave = setTimeout(() => untracked(() => p.kbd()) || over.set(false), 120)))}
          style={{
            width: f().width,
            maxHeight: Math.max(60, p.size() - 32),
            padding: 6,
            borderWidth: 1,
            borderRadius: radius.md,
            borderColor: `${ds.hair2}${hex(f().panel)}`,
            backgroundColor: `${ds.elev}${hex(f().panel)}`,
            boxShadow: k() > 0 ? ds.shadow : "none",
            overflow: "hidden",
          }}
        >
          <Scroll
            // Only once it answers, as the preview's: a ref nsh made and dropped never does.
            ref={(r: any) => void r?.measure?.().then(() => (sv = r), () => {})}
            onLayout={(e: { bounds?: { size?: { height: number } } }) => (view.size = e?.bounds?.size?.height ?? view.size)}
            onScroll={(e: { offset?: { y: number } }) => (view.y = e?.offset?.y ?? view.y)}
            style={{ flexShrink: 1, minHeight: 0 }}
          >
            <Each of={visible()} key={(h: Heading) => h.key}>
              {(h: () => Heading, i: () => number) => row(h, i)}
            </Each>
            {visible().length || !filter().trim() ? null : <Muted>{`No heading matches "${filter().trim()}"`}</Muted>}
          </Scroll>
        </View>
      )}
    </View>
  );
}
