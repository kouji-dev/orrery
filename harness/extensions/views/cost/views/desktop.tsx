// The Cost pane on the desktop: three totals (today, 7, 30 days), a bar per day of the chosen range, the range's
// sessions (project, model, tokens in / out / cache, cost) and its projects. Same logic and keys as the
// terminal's (`./cost`).

import { Button, cleanup, computed, ds, effect, Empty, Icon, IconButton, keymap, Loading, palette, Scroll, signal, TableView, Text, Toggle, View } from "@getorrery/app/ui";
import { costText, count, dayKey, RANGES, scan, scanNote, sentSettings, shortModel, shown, summarize, toRead, tokens, type DayRow, type Range, type Scan, type Sum } from "./cost";
import { PRICES_WRITTEN } from "./prices";

const when = (t: number) => {
  const d = new Date(t);
  return `${dayKey(t).slice(5)} ${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
};

export default function DesktopCost() {
  const scanned = signal<Scan | undefined>(undefined);
  const range = signal<Range>(7);
  // The settings arrive with the first state answer, after the view starts: read them live.
  const sent = sentSettings();
  const what = computed(() => shown(sent()));
  const report = computed(() => {
    const s = scanned();
    return s?.ok ? summarize(s.entries, Date.now(), range()) : undefined;
  });
  let dir: string | undefined;
  const load = async () => {
    const d = dir;
    if (!d) return;
    scanned.set(undefined);
    const got = await scan(d);
    if (d === dir) scanned.set(got); // a folder changed meanwhile: its own read lands instead
  };
  effect(() => {
    const d = toRead(dir, what());
    if (d) {
      dir = d;
      void load();
    }
  });
  cleanup(
    keymap.bind(
      {
        t: () => range.update((r) => RANGES[(RANGES.findIndex((x) => x.days === r) + 1) % RANGES.length].days),
        r: () => void load(),
      },
      { when: "notEditing" },
    ),
  );
  const label = () => RANGES.find((x) => x.days === range())!.label;

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 6, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Icon name="bolt" size={14} color={palette.d} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>Cost</Text>
        <View style={{ flexGrow: 1 }} />
        <IconButton icon="refresh" size={24} title="Read again (r)" onPress={() => void load()} />
      </View>
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{body()}</Scroll>
    </View>
  );

  function body() {
    const w = what();
    if (w.kind === "unset") return <Empty icon="settings" text={w.why} body={w.fix} />;
    const s = scanned();
    if (!s) return <View style={{ padding: 12 }}><Loading text="Reading Claude Code's session files…" rows={4} /></View>;
    if (!s.ok) return <Empty icon="warning" text={s.why} body={s.fix} action={<Button text="Read again" icon="refresh" onPress={() => void load()} />} />;
    if (s.files === 0) return <Empty icon="bolt" text="No Claude Code sessions yet" body="Run Claude Code once; its sessions show here with what they cost." action={<Button text="Read again" icon="refresh" onPress={() => void load()} />} />;
    const r = report()!;
    return (
      <View style={{ flexDirection: "column", gap: 12, padding: 12 }}>
        <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 8 }}>
          {tile("Today", r.today)}
          {tile("7 days", r.week)}
          {tile("30 days", r.month)}
        </View>
        <Toggle options={RANGES.map((x) => x.label)} value={label()} onChange={(v: string) => range.set(RANGES.find((x) => x.label === v)!.days)} />
        {chart(r.days)}
        {heading(`Sessions · ${label()}`, String(r.sessions.length))}
        {r.sessions.length ? (
          <View style={{ flexDirection: "column", borderTopWidth: 1, borderColor: ds.hair }}>
            {r.sessions.slice(0, 100).map((x) => (
              <View style={{ flexDirection: "column", gap: 2, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
                <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
                  <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 13, fontWeight: "500", color: palette.ink }}>{x.project}</Text>
                  <Text style={{ fontFamily: ds.mono, fontSize: 12, color: x.unpriced ? palette.at : palette.d2 }}>{costText(x)}</Text>
                </View>
                <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>
                  {`${shortModel(x.model)} · ${when(x.last)} · in ${count(x.in)} · out ${count(x.out)} · cache ${count(x.cacheWrite + x.cacheRead)}`}
                </Text>
              </View>
            ))}
          </View>
        ) : (
          <Text style={{ fontSize: 13, color: palette.d }}>No session in this range.</Text>
        )}
        {heading(`Projects · ${label()}`, String(r.projects.length))}
        <TableView
          columns={[
            { key: "project", title: "Project" },
            { key: "tokens", title: "Tokens", width: 8, align: "right", mono: true },
            { key: "cost", title: "Cost", width: 11, align: "right", mono: true },
          ]}
          rows={r.projects.map((p) => ({ project: p.project, tokens: count(tokens(p)), cost: costText(p) }))}
          empty="No project in this range."
        />
        {scanNote(s) ? <Text style={{ fontSize: 12, color: palette.at }}>{scanNote(s)}</Text> : null}
        <Text style={{ fontSize: 12, color: palette.dd }}>{`What the tokens cost at Anthropic's API list prices of ${PRICES_WRITTEN}; a model without a price says unknown. Claude Code's sessions only.`}</Text>
      </View>
    );
  }

  function heading(text: string, n: string) {
    return (
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 12, fontWeight: "600", color: palette.d }}>{text}</Text>
        <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{n}</Text>
      </View>
    );
  }

  function tile(title: string, s: Sum) {
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 76, flexDirection: "column", gap: 2, padding: 8, borderRadius: 8, borderWidth: 1, borderColor: ds.hair, backgroundColor: ds.well }}>
        <Text style={{ numberOfLines: 1, fontSize: 11, color: palette.d }}>{title}</Text>
        <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 15, fontWeight: "600", color: s.unpriced === s.entries && s.entries ? palette.at : palette.ink }}>{costText(s)}</Text>
        <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{`${count(tokens(s))} tokens`}</Text>
      </View>
    );
  }

  /** A bar per day, by cost (by tokens when nothing in the range has a price); the day's cost under the tallest. */
  function chart(days: DayRow[]) {
    const max = Math.max(...days.map((d) => d.cost), 0);
    const maxTok = Math.max(...days.map(tokens), 1);
    const h = (d: DayRow) => Math.max(d.entries ? 2 : 0, Math.round(((max ? d.cost / max : tokens(d) / maxTok) || 0) * 56));
    return (
      <View style={{ flexDirection: "column", gap: 4 }}>
        <View style={{ flexDirection: "row", alignItems: "flex-end", height: 56, gap: days.length > 14 ? 1 : 3 }}>
          {days.map((d) => (
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, height: h(d), borderRadius: 2, backgroundColor: d.unpriced ? palette.at : palette.pri }} />
          ))}
        </View>
        <View style={{ flexDirection: "row" }}>
          <Text style={{ flexGrow: 1, fontFamily: ds.mono, fontSize: 10, color: palette.dd }}>{days[0]?.day.slice(5) ?? ""}</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 10, color: palette.dd }}>{days.at(-1)?.day.slice(5) ?? ""}</Text>
        </View>
      </View>
    );
  }
}
