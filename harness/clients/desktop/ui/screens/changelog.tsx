// What's new (`orrery.update { op: "changelog" }`), drawn as the old ADE's What's new modal (whats-new-modal.component.ts):
// a head ("What's new in Orrery", its sub: Updated / Update available / Release notes), the version line, then one
// section a release (tag, date, summary, its commits features first, each behind its type chip), and the footer
// (View full changelog, Continue). Which releases: after an update, those crossed since the version seen before;
// otherwise those newer than this one, or the newest when none is. The full history is the releases page.
// It is the `whats-new` screen.
import * as nsh from "nsh";
import { signal, Text, untracked, View, Scroll } from "nsh";
import { Button, Icon, IconButton, Modal, Muted, Notice, ds, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { say, screen } from "app/state.js";
import { installUpdate, installed, updateState } from "../update.js";
import { cmpVersion } from "./notes.js";
import { Notes, RELEASES, markSeen, seen } from "./whats-new.js";

interface Commit {
  type: string;
  scope?: string;
  msg: string;
}
interface Release {
  tag: string;
  channel?: string;
  date?: string;
  summary?: string;
  commits?: Commit[];
}
interface Feed {
  current: string;
  releases: Release[];
}

const feed = signal<Feed | null>(null);
const failed = signal<string | null>(null);
/** After an update: the versions crossed (`from` "" when the one before is not known). */
const crossed = signal<{ from: string; to: string } | null>(null);
/** How many releases older than the ones shown first are listed too: Load older adds 10. */
const older = signal(0);

function load() {
  older.set(0);
  feed.set(null);
  failed.set(null);
  call<Feed>("update", { op: "changelog" }).then(
    (f) => (f && Array.isArray(f.releases) ? feed.set(f) : failed.set("The changelog came back empty. Try again in a moment.")),
    (e) => failed.set(explain(e)),
  );
}

/** Opens What's new. It shows what the updater knows (an update out: what it brings and Install and restart),
 *  whichever entry opened it, as the old modal did; the argument is the caller's, kept for them. */
export function openChangelog(_from?: "update" | "all") {
  crossed.set(null);
  screen.set("whats-new");
}

/** What's new after an update: the releases crossed since the version seen before. */
export function openNews() {
  const to = installed()?.version;
  if (!to) return;
  openChangelog();
  crossed.set({ from: seen() ?? "", to });
}

function close() {
  if (crossed()) markSeen();
  crossed.set(null);
  screen.set(null);
}

function openReleases() {
  const open = (nsh as any).openUrl as ((u: string) => Promise<unknown>) | undefined;
  if (!open) return say(`✗ No browser can open from here: the releases are at ${RELEASES}`);
  open(RELEASES).catch((e: unknown) => say(`✗ The browser did not open (${explain(e)}): the releases are at ${RELEASES}`));
}

// Features first within a release (the old ORDER).
const ORDER: Record<string, number> = { feat: 0, fix: 1, perf: 2, refactor: 3, chore: 4 };
const sorted = (c: Commit[] = []) => [...c].sort((a, b) => (ORDER[a.type] ?? 9) - (ORDER[b.type] ?? 9));

/** `.o-badge` tones: the colour, and its fill at 12% (`color-mix(.., transparent 88%)`); accent and neutral as the kit draws them. */
const TONE = {
  change: () => [palette.ch, palette.ch + "1f", undefined],
  add: () => [palette.ok, palette.ok + "1f", undefined],
  live: () => [palette.lv, palette.lv + "1f", undefined],
  attn: () => [palette.at, palette.at + "1f", undefined],
  accent: () => [palette.ac, palette.sel, undefined],
  neutral: () => [palette.d2, palette.bar, ds.hair],
} as const;
type Tone = keyof typeof TONE;
const typeTone = (t: string): Tone => (({ feat: "change", fix: "add", perf: "live", refactor: "accent" }) as Record<string, Tone>)[t] ?? "neutral";
const channelWord = (c: string) => (c === "beta" ? "BETA" : c === "stable" ? "STABLE" : "DEV");

/** `orr-badge` (`.o-badge`, `square`: 4 corners): 18 high, 6 aside, 12 medium. */
function Chip(p: { text: string; tone: Tone; square?: boolean }) {
  const c = () => TONE[p.tone]();
  return (
    <View style={{ height: 18, minWidth: 18, flexShrink: 0, flexDirection: "row", alignItems: "center", justifyContent: "center", paddingHorizontal: 6, borderRadius: p.square ? 4 : 9, backgroundColor: c()[1], borderWidth: c()[2] ? 1 : 0, borderColor: c()[2] }}>
      <Text style={{ numberOfLines: 1, fontSize: 12, fontWeight: "500", color: c()[0] }}>{p.text}</Text>
    </View>
  );
}

/** `.wn-rel`: the head (tag, channel, date at the right), the summary, then a row a commit with a rule between. */
function ReleaseBlock(p: { r: Release; first: boolean }) {
  const commits = () => sorted(p.r.commits);
  return (
    <View style={{ borderTopWidth: p.first ? 0 : 1, borderColor: ds.hair }}>
      <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6, paddingTop: 10, paddingBottom: 6 }}>
        <Text style={{ fontFamily: ds.brand, fontSize: 18, fontWeight: "600", color: palette.ink }}>{p.r.tag}</Text>
        {p.r.channel ? <Chip text={channelWord(p.r.channel)} tone="attn" /> : null}
        <View style={{ flexGrow: 1 }} />
        {p.r.date ? <Text style={{ fontSize: 13, color: palette.dd }}>{p.r.date.slice(0, 10)}</Text> : null}
      </View>
      {p.r.summary ? <Text style={{ lineHeight: 22, color: palette.d2, paddingBottom: 6 }}>{p.r.summary}</Text> : null}
      {commits().map((c, i) => (
        <View style={{ flexDirection: "row", alignItems: "flex-start", gap: 8, paddingVertical: 6, borderBottomWidth: i < commits().length - 1 ? 1 : 0, borderColor: ds.hair + "a6" }}>
          <Chip text={c.type.toUpperCase()} tone={typeTone(c.type)} square />
          {c.scope ? <Text style={{ flexShrink: 0, lineHeight: 21, color: palette.ac }}>{`${c.scope}:`}</Text> : null}
          <Text style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, lineHeight: 21, color: palette.ink }}>{c.msg}</Text>
        </View>
      ))}
    </View>
  );
}

export function Changelog() {
  untracked(load);
  const u = () => updateState();
  const current = () => feed()?.current ?? u().current ?? "";
  const all = () => feed()?.releases ?? [];
  // Update known and not just installed: the footer installs it (the old toast's Install, here where the chip leads).
  // A check that failed has no version: nothing to install, so the dialog stays the plain release notes.
  const offered = () => !crossed() && u().state !== "none" && !(u().state === "failed" && !u().version);
  const releases = () => {
    const rels = all();
    const c = crossed();
    const out = c
      ? rels.filter((r) => (!c.from || cmpVersion(r.tag, c.from) > 0) && cmpVersion(r.tag, c.to) <= 0)
      : current()
      ? rels.filter((r) => cmpVersion(r.tag, current()) > 0)
      : rels;
    return out.length ? out : rels.slice(0, 1);
  };
  // The releases before the ones shown first, listed 10 at a time under them.
  const rest = () => all().slice(all().indexOf(releases()[releases().length - 1]) + 1);
  const sub = () => (crossed() ? "Updated" : offered() ? "Update available" : "Release notes");
  const head = () => releases()[0]?.tag ?? `v${current() || "—"}`;
  const from = () => crossed()?.from || current() || "—";
  const suffix = () => (releases().length > 1 ? ` · ${releases().length} releases` : releases()[0]?.date ? ` · ${releases()[0].date!.slice(0, 10)}` : "");
  const busy = () => u().state === "downloading" || u().state === "ready";
  // After an update, a changelog out of reach falls back to the notes the updater had.
  const fallback = () => (crossed() && installed()?.notes?.trim() ? installed()!.notes! : null);
  return (
    <Modal bare title="What's new in Orrery" width={600} onClose={close}>
      {/* .o-dialog__head: 14 18, 9 between: the icon plate, the title over its sub, the close. */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 9, paddingVertical: 14, paddingHorizontal: 18, flexShrink: 0 }}>
        <View style={{ width: 26, height: 26, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: palette.sel, borderWidth: 1, borderColor: ds.onRing }}>
          <Icon name="spark" size={14} color={palette.ac} />
        </View>
        <View style={{ flexGrow: 1, flexShrink: 1, minWidth: 0 }}>
          <Text style={{ numberOfLines: 1, fontSize: 16, fontWeight: "600", color: palette.ink }}>What's new in Orrery</Text>
          <Text style={{ fontSize: 13, color: palette.dd }}>{sub()}</Text>
        </View>
        <IconButton icon="close" size={24} title="Close" onPress={close} />
      </View>
      {/* .o-dialog__body: 0 18 14, 14 between. */}
      <Scroll style={{ flexShrink: 1, minHeight: 0 }}>
        <View style={{ paddingHorizontal: 18, paddingBottom: 14, gap: 14 }}>
          {/* .wn-verline */}
          <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6 }}>
            <Text style={{ fontFamily: ds.brand, fontSize: 18, fontWeight: "500", color: palette.ac }}>{head()}</Text>
            {releases()[0]?.channel ? <Chip text={channelWord(releases()[0].channel!)} tone="attn" /> : null}
            <Text style={{ fontSize: 12, color: palette.dd }}>{`from v${from().replace(/^v/, "")}${suffix()}`}</Text>
          </View>
          {offered() && u().state === "failed" ? <Notice kind="er" text={u().error ?? "The update could not be installed. Try again."} /> : null}
          {failed() !== null ? (
            fallback() ? (
              <Notes notes={fallback()!} />
            ) : (
              <View style={{ gap: 10 }}>
                <Text style={{ fontSize: 13, lineHeight: 21, color: palette.dd }}>
                  {`Couldn't load the changelog: ${failed()} Open the full changelog for the complete release history.`}
                </Text>
                <View style={{ flexDirection: "row" }}>
                  <Button text="Retry" onPress={load} />
                </View>
              </View>
            )
          ) : !feed() ? (
            <Muted>Reading the changelog…</Muted>
          ) : !releases().length ? (
            offered() && u().notes?.trim() ? <Notes notes={u().notes!} /> : <Text style={{ fontSize: 13, color: palette.dd }}>No releases to show yet.</Text>
          ) : (
            <View>
              {[...releases(), ...rest().slice(0, older())].map((r, i) => (
                <ReleaseBlock r={r} first={i === 0} />
              ))}
              {rest().length > older() ? (
                <View style={{ flexDirection: "row", justifyContent: "center", paddingTop: 14 }}>
                  <Button kind="ghost" size="sm" text={`Load older releases · ${rest().length - older()} more`} onPress={() => older.update((n) => n + 10)} />
                </View>
              ) : null}
            </View>
          )}
        </View>
      </Scroll>
      {/* .o-dialog__foot: 12 18 18, 8 between; the link at the left. */}
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, gap: 8, paddingTop: 12, paddingHorizontal: 18, paddingBottom: 18 }}>
        <View style={{ flexGrow: 1, flexDirection: "row" }}>
          <Button kind="ghost" size="sm" icon="file" text="View full changelog ↗" onPress={openReleases} />
        </View>
        {offered() ? (
          <>
            <Button text="Continue" onPress={close} />
            <Button text={u().state === "ready" ? "Restarting…" : busy() ? "Downloading…" : "Install and restart"} icon="stage" kind="primary" disabled={busy()} onPress={() => void installUpdate()} />
          </>
        ) : (
          <Button text="Continue" icon="check" kind="primary" onPress={close} />
        )}
      </View>
    </Modal>
  );
}
