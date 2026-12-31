// Settings › Cost (decision 0214, board `#settings-cost`): what Orrery asked the person's agent,
// from the record on this computer. It reads when the page opens and when a question ends; the words are `cost.ts`'s.
import { cleanup, computed, signal, Text, View } from "nsh";
import { Bar, Grid, Plot, PlotAxis } from "nsh/base/plot";
import { Button, Empty, Muted, Pick, Ring, Seg, ds, focusRing, palette, radius, tip } from "@getorrery/app/ui";
import { call, explain, on } from "app/orrery.js";
import { RANGES, SPLITS, PAGE, atMostEvery, barRows, barTip, chartSentence, chartTitle, foot, lastOnly, legend, nameOf, noBars, pageText, rowOf, short, spanText, ticks, tiles, tipSentence, under, whole, type Range, type Row, type Split, type Usage } from "../cost.js";
import { W } from "../shell.js";

/** How wide Settings' page is: its dialog (880 at most, 16 around it) less the nav, the padding and the border. */
export const bodyWidth = computed(() => Math.min(880, W() - 32) - 250);
/** Under this the pages put side by side one over the other. */
export const narrow = computed(() => bodyWidth() < 480);

/** The plot's height; 44 on its left and 18 under it hold the axes' words. */
const PLOT = 150;
/** Four callers with a colour, and the others. */
const PARTS = [0, 1, 2, 3, 4];
/** An answer with what it was asked: the page keeps showing it until the next one is here. */
interface Got {
  u: Usage;
  range: Range;
  split: Split;
  page: number;
}

export function Cost(p: { toAgent: () => void }) {
  const range = signal<Range>("week");
  const split = signal<Split>("who");
  const who = signal("");
  const page = signal(0);
  const got = signal<Got | null>(null);
  const failed = signal<string | null>(null);
  const waits = signal(false);

  const wait = setTimeout(() => waits.set(true), 150);
  const answers = lastOnly<Got & { keep: boolean }>(
    ({ keep, ...a }) => {
      failed.set(null);
      // The caller chosen has nothing in this range, or the page is past the end: the whole list instead.
      if ((who() && !a.u.asked.some((x) => x.id === who())) || (a.page > 0 && !a.u.rows.length)) {
        who.set("");
        page.set(0);
        return read();
      }
      const was = got();
      got.set(keep && was ? { ...a, u: { ...a.u, rows: was.u.rows } } : a);
    },
    (e) => failed.set(explain(e)),
  );
  /** `keep`: the rows stay where they are, so none slides away under the eye. */
  const read = (keep = false) => {
    const [r, s, n] = [range(), split(), page()];
    answers.ask(call<Usage>("ask.usage", { range: r, by: s, who: who() || undefined, page: n }).then((u) => ({ u, range: r, split: s, page: n, keep })));
  };
  const events = atMostEvery(2000, () => read(page() > 0), { set: setTimeout, clear: clearTimeout });
  const off = on("ask.recorded", events.call);
  read();
  cleanup(() => {
    off();
    events.stop();
    answers.drop();
    clearTimeout(wait);
    // The host lets go of the record it keeps in memory for this page.
    call("ask.usage", { done: true }).catch(() => undefined);
  });

  const first = (set: () => void) => {
    set();
    page.set(0);
    read();
  };
  const turn = (by: number) => {
    page.set(page() + by);
    read();
  };
  const state = computed(() => (failed() ? "failed" : !got() ? "waits" : got()!.u.series.length ? "shown" : "never"));
  return (
    <View>
      {state() === "never" ? null : (
        <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", justifyContent: "space-between", gap: 8, paddingTop: 8, paddingBottom: 10 }}>
          <Seg label="Range" options={RANGES} value={range()} onChange={(v) => first(() => range.set(v as Range))} />
          <Muted style={{ fontSize: 12 }}>{got() ? spanText(got()!.range, got()!.u) : ""}</Muted>
        </View>
      )}
      {state() === "shown" ? (
        <Shown got={() => got()!} who={who()} onSplit={(v) => (split.set(v), read())} onWho={(v) => first(() => who.set(v))} onTurn={turn} />
      ) : state() === "never" ? (
        <View style={{ paddingTop: 80 }}>
          <Empty icon="timeline" text={got()!.u.skipped ? "No question can be read" : "Nothing asked yet"} body={got()!.u.skipped ? foot(got()!.u).at(-1)! : "When Orrery asks your agent something, it stands here with its tokens and price."} action={<Button text="Your agent" size="sm" onPress={p.toAgent} />} />
        </View>
      ) : state() === "failed" ? (
        <View style={{ paddingTop: 80 }}>
          <Empty tone="error" icon="alert" text="The questions cannot be read" body={failed() ?? ""} action={<Button text="Try again" size="sm" onPress={() => read()} />} />
        </View>
      ) : waits() ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 10 }}>
          <Ring />
          <Muted style={{ fontSize: 13 }}>Loading…</Muted>
        </View>
      ) : null}
    </View>
  );
}

function Shown(p: { got: () => Got; who: string; onSplit: (v: Split) => void; onWho: (v: string) => void; onTurn: (by: number) => void }) {
  const u = () => p.got().u;
  return (
    <View>
      <Tiles u={u} />
      <Chart got={p.got} onSplit={p.onSplit} />
      {u().rowsTotal ? <List got={p.got} who={p.who} onWho={p.onWho} onTurn={p.onTurn} /> : null}
      <View style={{ gap: 4, paddingTop: 8, paddingBottom: 4 }}>
        {foot(u()).map((line) => (
          <Muted style={{ fontSize: 12, lineHeight: 18 }}>{line}</Muted>
        ))}
      </View>
    </View>
  );
}

/** Their widths, in shares of the row; under 620 points two to a row, the price alone on the last. */
const TILE = [160, 80, 114, 80, 164];
const pairs = computed(() => bodyWidth() < 620);
function Tiles(p: { u: () => Usage }) {
  return (
    <View style={{ flexDirection: "row", flexWrap: pairs() ? "wrap" : "nowrap", gap: 8 }}>
      {tiles(p.u()).map((t, i) => (
        <View
          accessibilityLabel={t.spoken}
          tooltip={tip([t.full ? `${t.label}: ${t.full}` : t.label, t.sub].filter(Boolean).join(" · "))}
          style={{ flexGrow: pairs() ? 1 : TILE[i], flexShrink: 1, flexBasis: pairs() ? (i === 4 ? "100%" : "40%") : 0, minWidth: 0, height: 72, justifyContent: "center", gap: 1, paddingHorizontal: 8, borderWidth: 1, borderColor: ds.hair, borderRadius: radius.md, backgroundColor: palette.bar }}
        >
          <Text style={{ numberOfLines: 1, fontSize: 12, lineHeight: 16, color: palette.d }}>{t.label}</Text>
          <Text style={{ numberOfLines: 1, fontSize: 18, lineHeight: 24, fontWeight: "600", color: palette.ink }}>{t.value}</Text>
          <Text style={{ numberOfLines: 1, fontSize: 12, lineHeight: 16, color: palette.d }}>{t.sub || " "}</Text>
        </View>
      ))}
    </View>
  );
}

const Swatch = (p: { color: string }) => <View style={{ width: 9, height: 9, flexShrink: 0, borderRadius: 2, backgroundColor: p.color }} />;

function Chart(p: { got: () => Got; onSplit: (v: Split) => void }) {
  const g = p.got;
  const over = signal<number | null>(null);
  const none = computed(() => noBars(g().range, g().u));
  const steps = computed(() => ticks(g().u));
  const words = computed(() => under(g().range, g().u, narrow()));
  const shown = () => (over() === null || none() ? null : barTip(g().range, g().u, over()!));
  // By its place, so a caller keeps its colour; the ones past the four are grey.
  const color = (i: number) => (g().u.series[i]?.id === "" ? palette.d : (ds.series[i] ?? palette.d));
  const axis = { fontSize: 11, color: palette.d };
  return (
    <View style={{ marginTop: 8, paddingTop: 8, paddingHorizontal: 12, paddingBottom: 10, borderWidth: 1, borderColor: ds.hair, borderRadius: radius.md }}>
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 8, minHeight: 26 }}>
        <Text style={{ flexGrow: 1, flexBasis: narrow() ? "100%" : undefined, fontSize: 13, fontWeight: "500", color: palette.ink }}>{chartTitle(g().range)}</Text>
        <Muted style={{ fontSize: 12 }}>split by</Muted>
        <Seg label="Split by" options={SPLITS} value={g().split} onChange={(v) => p.onSplit(v as Split)} />
      </View>
      <View style={{ marginTop: 10, paddingLeft: 44, paddingBottom: 18 }}>
        <Plot
          testID="cost-plot"
          data={barRows(g().u, PLOT)}
          xScale={{ type: "band", paddingInner: 0.2, maxBandWidth: 24 }}
          yScale={{ type: "linear", domain: [0, steps()[2]] }}
          interactive={!none()}
          accessibilityLabel={chartSentence(g().range, g().split, g().u)}
          accessibilityValue={{ text: shown() ? tipSentence(shown()!) : undefined }}
          crossLineStyle={{ width: "100%", backgroundColor: `${palette.ink}0d` }}
          tooltipContent={<TipBox tip={shown} color={color} />}
          tooltipPlacement="pointer"
          tooltipOffset={16}
          onHoverChange={(e: { index: number | null }) => over.set(e.index)}
          focusVisibleStyle={focusRing()}
          style={{ height: PLOT, borderRadius: radius.sm }}
        >
          <Grid y={steps().slice(1)} style={{ stroke: ds.hair, strokeWidth: 1 }} />
          <Grid y={[0]} style={{ stroke: ds.hair2, strokeWidth: 1 }} />
          {PARTS.flatMap((i) => [
            <Bar value={`s${i}`} stack="all" style={{ fill: color(i) }} />,
            <Bar value={`g${i}`} stack="all" style={{ fill: "none" }} />,
            <Bar value={`t${i}`} stack="all" cornerRadii={{ topLeft: 4, topRight: 4 }} style={{ fill: color(i) }} />,
          ])}
          <PlotAxis placement="left" tickValues={none() ? [0] : steps()} format={(v: number) => short(v)} labelStyle={{ ...axis, paddingRight: 8 }} />
          <PlotAxis placement="bottom" tickValues={words().map((w) => w.at)} format={(v: number) => words().find((w) => w.at === v)?.text ?? ""} labelStyle={{ ...axis, fontSize: narrow() ? 10.5 : 11, paddingTop: 4 }} />
        </Plot>
        {none() ? (
          <View style={{ position: "absolute", left: 44, right: 0, top: 0, height: PLOT, alignItems: "center", justifyContent: "center", pointerEvents: "none" }}>
            <Text style={{ paddingHorizontal: 10, fontSize: 13, color: palette.d, backgroundColor: ds.panel }}>{none()}</Text>
          </View>
        ) : null}
      </View>
      {none() ? null : (
        <View style={{ flexDirection: "row", flexWrap: "wrap", columnGap: 16, rowGap: 4, marginTop: 10 }}>
          {legend(g().u).map((l) => (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 1, minWidth: 0 }}>
              <Swatch color={color(l.at)} />
              <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>{l.name}</Text>
              <Text style={{ fontSize: 12, fontWeight: "500", color: palette.ink }}>{l.tokens}</Text>
              <Text style={{ fontSize: 12, color: palette.d }}>{l.cost}</Text>
            </View>
          ))}
        </View>
      )}
    </View>
  );
}

/** The hovered bar in words, in the kit's raised box. */
function TipBox(p: { tip: () => ReturnType<typeof barTip>; color: (i: number) => string }) {
  return (
    <View style={{ minWidth: 170, maxWidth: 260, gap: 3, paddingVertical: 8, paddingHorizontal: 10, borderWidth: 1, borderColor: ds.hair2, borderRadius: radius.md, backgroundColor: ds.elev, boxShadow: ds.shadow }}>
      <Text style={{ fontSize: 12, fontWeight: "500", color: palette.ink }}>{p.tip()?.title ?? ""}</Text>
      {(p.tip()?.parts ?? []).map((part) => (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 7 }}>
          <Swatch color={p.color(part.at)} />
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d2 }}>{part.name}</Text>
          <Text style={{ paddingLeft: 16, fontSize: 12, color: palette.ink }}>{part.tokens}</Text>
        </View>
      ))}
      <Text style={{ fontSize: 12, color: palette.d }}>{p.tip()?.foot ?? ""}</Text>
    </View>
  );
}

/** In, Cache, Out and Price: their widths, 8 between. */
const COLS = { in: 60, cache: 60, out: 60, price: 64 };
function List(p: { got: () => Got; who: string; onWho: (v: string) => void; onTurn: (by: number) => void }) {
  const u = () => p.got().u;
  const page = () => p.got().page;
  const cell = (width: number, text: string, color = palette.d2, size = 13) => <Text style={{ numberOfLines: 1, width, flexShrink: 0, textAlign: "right", fontVariant: "tabular-nums", fontSize: size, color }}>{text}</Text>;
  const head = (width: number, text: string) => cell(width, text, palette.d, 12);
  return (
    <View>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingTop: 14, paddingBottom: 6 }}>
        <Text style={{ fontWeight: "500", color: palette.ink }}>Questions</Text>
        <Muted style={{ fontSize: 12, flexGrow: 1 }}>{whole(u().rowsTotal)}</Muted>
        <Pick label="Who asked" width={narrow() ? 18 : 22} options={[{ value: "", label: "All who asked" }, ...u().asked.map((a) => ({ value: a.id, label: nameOf(a) }))]} value={p.who} onChange={p.onWho} />
      </View>
      {narrow() ? null : (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, height: 26 }}>
          <Text style={{ width: 104, flexShrink: 0, fontSize: 12, color: palette.d }}>When</Text>
          <Text style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d }}>Asked</Text>
          {head(COLS.in, "In")}
          {head(COLS.cache, "Cache")}
          {head(COLS.out, "Out")}
          {head(COLS.price, "Price")}
        </View>
      )}
      {u().rows.map((q) => {
        const r = rowOf(q, u().to);
        return narrow() ? (
          <View accessibilityLabel={heard(r)} style={{ gap: 2, paddingVertical: 6, borderTopWidth: 1, borderColor: ds.hair }}>
            <View style={{ flexDirection: "row", gap: 8 }}>
              <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 13, fontWeight: "500", color: palette.ink }}>{r.who}</Text>
              <Text style={{ fontSize: 13, color: palette.d2 }}>{r.price}</Text>
            </View>
            <Kind row={r} />
            <View style={{ flexDirection: "row", gap: 8 }}>
              <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d }}>{`${r.in} in, ${r.cache} cache, ${r.out} out`}</Text>
              <Text style={{ fontSize: 12, color: palette.d }}>{r.when}</Text>
            </View>
          </View>
        ) : (
          <View accessibilityLabel={heard(r)} style={{ flexDirection: "row", alignItems: "center", gap: 8, minHeight: 44, borderTopWidth: 1, borderColor: ds.hair }}>
            <Text style={{ numberOfLines: 1, width: 104, flexShrink: 0, fontSize: 12, color: palette.d }}>{r.when}</Text>
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
              <Text style={{ numberOfLines: 1, fontSize: 13, fontWeight: "500", color: palette.ink }}>{r.who}</Text>
              <Kind row={r} />
            </View>
            {cell(COLS.in, r.in)}
            {cell(COLS.cache, r.cache)}
            {cell(COLS.out, r.out)}
            {cell(COLS.price, r.price)}
          </View>
        );
      })}
      {pageText(page(), u().rowsTotal) ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 8, borderTopWidth: 1, borderColor: ds.hair }}>
          <Muted style={{ fontSize: 12, flexGrow: 1 }}>{pageText(page(), u().rowsTotal)}</Muted>
          <Button text="Newer" size="sm" disabled={page() === 0} onPress={() => p.onTurn(-1)} />
          <Button text="Older" size="sm" disabled={(page() + 1) * PAGE >= u().rowsTotal} onPress={() => p.onTurn(1)} />
        </View>
      ) : null}
    </View>
  );
}

/** What kind of question and which model; how it failed first, in its colour and with its mark. */
const Kind = (p: { row: Row }) => (
  <View tooltip={tip(p.row.kind)} style={{ flexDirection: "row", minWidth: 0 }}>
    {p.row.bad ? <Text style={{ flexShrink: 0, fontSize: 12, color: palette.er }}>{`✕ ${p.row.bad}`}</Text> : null}
    <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>{`${p.row.bad && p.row.kind ? " · " : ""}${p.row.kind}`}</Text>
  </View>
);
/** A row for a screen reader. */
const heard = (r: Row) => [r.when, r.who, r.bad, r.kind, `${r.in} in`, `${r.cache} from the cache`, `${r.out} out`, r.price].filter(Boolean).join(", ").replace(/≈/g, "about ").replace(/–/g, "not reported");
