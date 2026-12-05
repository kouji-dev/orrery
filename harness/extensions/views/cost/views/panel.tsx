// The Cost pane: today, 7 and 30 days at the top, then the chosen range's days as bars, its sessions and its
// projects. t changes the range, r reads the session files again.

import { cleanup, clamp, computed, desktop, effect, keymap, Muted, Scroll, signal, Text, Toggle, View } from "@getorrery/app/ui";
import { costText, count, RANGES, scan, sentSettings, shown, toRead, scanNote, shortModel, summarize, tokens, type Range, type Scan } from "./cost";
import { PRICES_WRITTEN } from "./prices";
import DesktopCost from "./desktop";

export default function Cost() {
  if (desktop) return <DesktopCost />;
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

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  function body() {
    const w = what();
    if (w.kind === "unset")
      return (
        <View style={{ flexDirection: "column" }}>
          <Text>{`${w.why}:`}</Text>
          <Muted>{`  ${w.fix}`}</Muted>
        </View>
      );
    const s = scanned();
    if (!s) return <Text>{`Reading Claude Code's session files…`}</Text>;
    if (!s.ok)
      return (
        <View style={{ flexDirection: "column" }}>
          <Text>{`✗ ${s.why}`}</Text>
          <Text>{s.fix}</Text>
        </View>
      );
    const r = report()!;
    const label = RANGES.find((x) => x.days === range())!.label;
    const max = Math.max(...r.days.map((d) => d.cost), 0);
    const maxTok = Math.max(...r.days.map(tokens), 1);
    return (
      <View style={{ flexDirection: "column" }}>
        <Text style={clamp(1)}>{`Today ${costText(r.today)} · 7 days ${costText(r.week)} · 30 days ${costText(r.month)}`}</Text>
        <Toggle options={RANGES.map((x) => x.label)} value={label} onChange={(v: string) => range.set(RANGES.find((x) => x.label === v)!.days)} />
        {s.files === 0 ? <Muted>No Claude Code session files yet.</Muted> : null}
        <Text style={{ fontWeight: "700" }}>By day</Text>
        {r.days.slice(-7).map((d) => (
          <Text style={clamp(1)}>{`${d.day.slice(5)} ${"█".repeat(Math.round(((max ? d.cost / max : tokens(d) / maxTok) || 0) * 12)).padEnd(12, "·")} ${d.entries ? costText(d) : "–"}`}</Text>
        ))}
        <Text style={{ fontWeight: "700" }}>{`Sessions · ${label}`}</Text>
        {r.sessions.length ? null : <Muted>  None in this range.</Muted>}
        {r.sessions.slice(0, 50).map((x) => (
          <View style={{ flexDirection: "column" }}>
            <Text style={clamp(1)}>{`  ${x.project} · ${shortModel(x.model)} · ${costText(x)}`}</Text>
            <Muted>{`    in ${count(x.in)} · out ${count(x.out)} · cache ${count(x.cacheWrite + x.cacheRead)}`}</Muted>
          </View>
        ))}
        <Text style={{ fontWeight: "700" }}>{`Projects · ${label}`}</Text>
        {r.projects.map((p) => (
          <Text style={clamp(1)}>{`  ${p.project} · ${count(tokens(p))} tokens · ${costText(p)}`}</Text>
        ))}
        {scanNote(s) ? <Muted>{scanNote(s)}</Muted> : null}
        <Muted>{`API list prices of ${PRICES_WRITTEN}; Claude Code's sessions only.`}</Muted>
        <Text>t range · r read again</Text>
      </View>
    );
  }
}
