// Add-ons' batches (board: Add-ons §04, §05, §08): one consent for every ticked extension, the installs run one at a
// time with each one's steps, and the remove that keeps an extension's configuration unless asked.
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Check, Chip, Modal, Muted, ds, palette, fs, radius } from "@getorrery/app/ui";
import { call, explain, on } from "app/orrery.js";
import { AGENT, WORKSPACE, asksLines, type Row as Ext } from "app/extensions.js";
import { say } from "app/state.js";
import { takeKeys } from "../bits.js";

declare function clearInterval(id: number | undefined): void;

/**
 * The installs running, by id: the step the CLI last said (`install.progress { id, step, n, of }`, n 1 download,
 * 2 verify, 3 install; 0 before the first). Shared by Add-ons and Welcome.
 */
export const progress = signal<Record<string, number>>({});
on("install.progress", (p: any) => {
  if (p?.id && progress()[p.id] !== undefined) progress.update((s) => ({ ...s, [p.id]: Number(p.n) || 0 }));
});

/** `orrery.install { id }`, its steps heard on the way. */
export function installing(id: string): Promise<unknown> {
  progress.update((s) => ({ ...s, [id]: 0 }));
  const done = () =>
    progress.update((s) => {
      const { [id]: _, ...rest } = s;
      return rest;
    });
  return call("install", { id }).finally(done);
}

const STEPS = [
  ["download", "Downloading…"],
  ["verify", "Checking…"],
  ["install", "Installing…"],
] as const;

/** What a running install is doing, in a word: "Downloading…", "Checking…", "Installing…". */
export function stepLabel(id: string): string {
  const n = progress()[id] ?? 0;
  return n ? STEPS[n - 1][1] : "Starting…";
}

/** A running install under its extension: a thin bar (step n of 3), then each step ✓ done, ⠋ now or dim to come; the seconds after 3. */
export function InstallSteps(p: { id: string }) {
  const since = Date.now();
  const now = signal(since);
  const t = setInterval(() => now.set(Date.now()), 1000);
  cleanup(() => clearInterval(t));
  const n = () => progress()[p.id] ?? 0;
  const secs = () => Math.floor((now() - since) / 1000);
  return (
    <View accessibilityLabel={`Install progress ${n()} of 3`} style={{ gap: 3, paddingTop: 4 }}>
      <View style={{ height: 3, flexDirection: "row", borderRadius: radius.pill, backgroundColor: palette.chip, overflow: "hidden" }}>
        <View style={{ flexGrow: n(), flexBasis: 0, backgroundColor: palette.ac }} />
        <View style={{ flexGrow: 3 - n(), flexBasis: 0 }} />
      </View>
      {STEPS.map(([name], i) => {
        const state = () => (i + 1 < n() ? "done" : i + 1 === n() ? "now" : "next");
        return (
          <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: state() === "done" ? palette.ok : state() === "now" ? palette.ink : palette.d }}>
            {`${state() === "done" ? "✓" : state() === "now" ? "⠋" : " "} ${name}${state() === "now" && secs() >= 3 ? `  ${secs()} s` : ""}`}
          </Text>
        );
      })}
    </View>
  );
}

export type Act = "install" | "update" | "remove";
export interface Job {
  key: number;
  r: Ext;
  act: Act;
  /** A remove that also deletes `[extensions.<id>]` (`orrery remove --purge-config`). */
  purge: boolean;
  state: "waiting" | "running" | "done" | "failed";
  why?: string;
}

/** The batch: every job asked for, in order; one runs at a time. Kept while the dialog is hidden or Add-ons is closed. */
export const jobs = signal<Job[]>([]);
/** The progress dialog (§05) is shown; hiding it leaves the jobs running. */
export const progressShown = signal(false);
let next = 1;
let after: () => void = () => {};

/** A row's job now, if it has one waiting or running: the list draws a spinner in place of its marker. */
export function jobOf(id: string): Job | undefined {
  return jobs().find((j) => j.r.id === id && (j.state === "waiting" || j.state === "running"));
}

const busy = () => jobs().some((j) => j.state === "waiting" || j.state === "running");

/**
 * Queue `list` and run it one at a time; `reload` reads the list again after each. A new batch replaces a finished one
 * and joins a running one. The dialog opens, but for a lone remove that goes well (said in the status line instead).
 */
export function run(list: { r: Ext; act: Act; purge?: boolean }[], reload: () => void) {
  if (!list.length) return;
  after = reload;
  const added = list.map((x): Job => ({ key: next++, r: x.r, act: x.act, purge: !!x.purge, state: "waiting" }));
  jobs.set(busy() ? [...jobs(), ...added] : added);
  if (!(list.length === 1 && list[0].act === "remove")) progressShown.set(true);
  pump();
}

function set(key: number, change: Partial<Job>) {
  jobs.update((l) => l.map((j) => (j.key === key ? { ...j, ...change } : j)));
}

function pump() {
  if (jobs().some((j) => j.state === "running")) return;
  const job = jobs().find((j) => j.state === "waiting");
  if (!job) return finished();
  set(job.key, { state: "running" });
  const go = job.act === "remove" ? call("remove", { id: job.r.id, purge: job.purge }) : installing(job.r.id);
  go.then(
    () => set(job.key, { state: "done" }),
    (e) => set(job.key, { state: "failed", why: job.act === "remove" ? `${explain(e)} To remove it now, run: orrery remove ${job.r.id}${job.purge ? " --purge-config" : ""}` : explain(e) }),
  ).finally(() => {
    after();
    pump();
  });
}

/** The batch ended: one that went well says so in the status line; a failure keeps (or opens) the dialog. */
function finished() {
  const all = jobs();
  if (all.some((j) => j.state === "failed")) return progressShown.set(true);
  if (all.length === 1) {
    const j = all[0];
    // A lone job that went well needs no summary: the status line says it.
    progressShown.set(false);
    jobs.set([]);
    say(j.act === "remove" ? `✓ ${j.r.title} removed. ${keptLine(j.r, j.purge)}` : `✓ ${j.r.title} ${j.act === "update" ? "updated" : "installed"}.`);
  }
}

/** What happened to a removed extension's configuration, in a sentence. */
export function keptLine(r: Ext, purge: boolean): string {
  return purge ? "Its configuration went too." : `Its configuration [extensions.${r.id}] is kept: installing it again picks it back up.`;
}

/** "Installing 3, updating 1", from the acts in `list`. */
function doing(list: { act: Act }[], words: Record<Act, string>): string {
  const n = (a: Act) => list.filter((j) => j.act === a).length;
  const parts = (["install", "update", "remove"] as const).filter((a) => n(a)).map((a) => `${words[a]} ${n(a)}`);
  const s = parts.join(", ");
  return s.charAt(0).toUpperCase() + s.slice(1);
}

const VERSION = (r: Ext, act: Act) => (act === "update" && r.current && r.current !== r.version ? `${r.current} → ${r.version}` : act === "remove" ? r.current || r.version : r.version);

/** §05: one block per extension with its steps, closable (it goes on), a summary at the end. */
export function Progress() {
  const hide = () => {
    progressShown.set(false);
    if (!busy()) jobs.set([]);
  };
  const running = () => jobs().filter((j) => j.state === "waiting" || j.state === "running").length;
  const failed = () => jobs().filter((j) => j.state === "failed");
  const done = () => jobs().filter((j) => j.state === "done").length;
  const summary = () => {
    const f = failed();
    if (!f.length) return `${done()} done.`;
    const why = f.length === 1 ? `${f[0].r.title}: ${f[0].why}` : `${f.map((j) => j.r.title).join(", ")}. See each reason above.`;
    return `${done()} done, ${f.length} failed: ${why}`;
  };
  const retry = () => run(failed().map((j) => ({ r: j.r, act: j.act, purge: j.purge })), after);
  return (
    <Modal
      title={doing(jobs(), { install: "installing", update: "updating", remove: "removing" })}
      size="md"
      onClose={hide}
      footer={
        running()
          ? [<Muted style={{ flexGrow: 1, flexBasis: 0, fontSize: fs.meta }}>{`${running()} of ${jobs().length} still running`}</Muted>, <Button text="Hide" onPress={hide} />]
          : [
              <Text style={{ flexGrow: 1, flexBasis: 0, numberOfLines: 3, fontSize: fs.meta, color: failed().length ? palette.er : palette.d2 }}>{summary()}</Text>,
              failed().length ? <Button text={failed().length === 1 ? `Retry ${failed()[0].r.title}` : `Retry ${failed().length}`} icon="refresh" onPress={retry} /> : null,
              <Button text="Done" icon="check" kind="primary" onPress={hide} />,
            ]
      }
    >
      <Muted>You can close this; it goes on, and the list shows each row's state</Muted>
      <Each of={jobs()}>
        {(j: () => Job) => {
          const word = () =>
            j().state === "waiting"
              ? "waiting"
              : j().state === "failed"
                ? "failed"
                : j().state === "running"
                  ? { install: "installing", update: "updating", remove: "removing" }[j().act]
                  : { install: "installed", update: "updated", remove: "removed" }[j().act];
          const tint = () => (j().state === "failed" ? palette.er : j().state === "done" ? palette.ok : j().state === "running" ? palette.ac : palette.d);
          return (
            <View style={{ gap: 3, paddingVertical: 6, borderTopWidth: 1, borderColor: ds.hair }}>
              <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
                <Text style={{ numberOfLines: 1, flexShrink: 1, fontWeight: "500", color: palette.ink }}>{j().r.title}</Text>
                <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{VERSION(j().r, j().act)}</Text>
                <View style={{ flexGrow: 1 }} />
                <Text style={{ fontSize: 12, color: tint() }}>{word()}</Text>
              </View>
              {j().state === "running" && j().act !== "remove" ? <InstallSteps id={j().r.id} /> : null}
              {j().state === "done" ? (
                <Text style={{ numberOfLines: 2, fontFamily: ds.mono, fontSize: 12, color: palette.ok }}>
                  {j().act === "remove" ? `✓ done  ${keptLine(j().r, j().purge)}` : "✓ done"}
                </Text>
              ) : null}
              {j().state === "failed" ? <Text style={{ numberOfLines: 4, fontSize: 12, color: palette.er }}>{`✗ ${j().why}`}</Text> : null}
            </View>
          );
        }}
      </Each>
    </Modal>
  );
}

/** A group an extension is in, with its fixed sentence (decision 0144 §2). */
export function GroupLine(p: { name: string; sentence: string }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
      <Chip text={p.name} on />
      <Text style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, color: palette.d2 }}>{p.sentence}</Text>
    </View>
  );
}

/** What it may do: `[requires]` line by line when known, else the keys the list names, else that the install lists them. */
export function Grants(p: { r: Ext }) {
  const lines = asksLines(p.r.requires);
  if (lines.length)
    return (
      <View style={{ gap: 6 }}>
        {lines.map(([verb, what]) => (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
            <Badge text={verb} tint="at" panel />
            <Text style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{what}</Text>
          </View>
        ))}
      </View>
    );
  if (p.r.capabilities.length)
    return (
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 6 }}>
        {p.r.capabilities.map((c) => (
          <Badge text={c} tint="at" panel />
        ))}
        <Muted style={{ fontSize: 12 }}>each one's scope is listed again by the install</Muted>
      </View>
    );
  return <Muted>what its orrery.toml asks for, listed again by the install</Muted>;
}

/**
 * §04: one consent for the batch, each extension with its groups and what it asks for; untick any to leave it out, and
 * the title and the button count again. A single install is a batch of one, with no box to untick.
 */
export function Consent(p: { list: { r: Ext; act: Act }[]; cancel: () => void; allow: (list: { r: Ext; act: Act }[]) => void }) {
  const off = signal<string[]>([]);
  const cursor = signal(0);
  const one = p.list.length === 1;
  const kept = () => p.list.filter((x) => !off().includes(x.r.id));
  const flip = (id: string) => off.update((o) => (o.includes(id) ? o.filter((x) => x !== id) : [...o, id]));
  const go = () => (kept().length ? p.allow(kept()) : undefined);
  const verb = () => doing(kept(), { install: "install", update: "update", remove: "remove" });
  const keys: Record<string, () => void> = {
    up: () => cursor.update((i) => Math.max(0, i - 1)),
    down: () => cursor.update((i) => Math.min(p.list.length - 1, i + 1)),
    space: () => (one ? undefined : flip(p.list[cursor()].r.id)),
    enter: go,
  };
  // The dialog has no field; the terminal behind it keeps the focus, and the arrows and Enter (`takeKeys`).
  cleanup(keymap.bind(keys, { when: "always" }));
  cleanup(takeKeys((k) => keys[k]?.()));
  const first = p.list[0];
  const title = () =>
    one ? `${first.act === "update" ? "Update" : "Install"} ${first.r.title} ${first.r.version}` : kept().length ? `${verb()} extension${kept().length === 1 ? "" : "s"}?` : "Nothing ticked";
  return (
    <Modal
      title={title()}
      size="md"
      onClose={p.cancel}
      footer={[
        <Muted style={{ flexGrow: 1, flexBasis: 0, fontSize: 12 }}>{one ? "Enter install · Esc cancel" : "Space untick · Enter install · Esc cancel"}</Muted>,
        <Button text="Cancel" onPress={p.cancel} />,
        <Button text={one ? "Allow and install" : kept().length ? verb() : "Install"} icon={p.list.every((x) => x.act === "update") ? "arrow-up" : "download"} kind="primary" disabled={!kept().length} onPress={go} />,
      ]}
    >
      <Muted>Nothing is downloaded or run until you say yes · asked by Orrery</Muted>
      {p.list.map((x, i) => {
        const r = x.r;
        const on = () => !off().includes(r.id);
        const what = [r.runtime, r.kinds.join(", "), r.author ? `by ${r.author}` : "", r.npm ? "npm" : ""].filter(Boolean).join(" · ");
        return (
          <View
            accessibilityLabel={`Consent ${r.title}`}
            style={{ flexDirection: "row", gap: 10, paddingVertical: 8, paddingLeft: 6, borderTopWidth: i ? 1 : 0, borderLeftWidth: 2, borderColor: ds.hair, borderLeftColor: !one && cursor() === i ? ds.ind : "transparent" }}
          >
            {one ? null : <Check checked={on()} name={`Install ${r.title}`} onChange={() => flip(r.id)} />}
            <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 7, opacity: on() ? 1 : 0.55 }}>
              <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                <Text style={{ fontWeight: "500", color: palette.ink }}>{`${r.title} ${VERSION(r, x.act)}`}</Text>
                {what ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{what}</Text> : null}
              </View>
              {on() ? (
                <View style={{ gap: 7 }}>
                  {r.workspace ? <GroupLine name="Workspace" sentence={WORKSPACE} /> : null}
                  {r.agent ? <GroupLine name="Orrery agent" sentence={AGENT} /> : null}
                  {one ? <Muted>It will be able to</Muted> : null}
                  <Grants r={r} />
                  {r.workspace ? <Text style={{ color: palette.d2 }}>It adds a view beside your agents.</Text> : null}
                </View>
              ) : (
                <Muted>{`Unticked: not ${x.act === "update" ? "updated" : "installed"} with the others.`}</Muted>
              )}
            </View>
          </View>
        );
      })}
      <Muted>It cannot use anything else it did not ask for.</Muted>
    </Modal>
  );
}

/** §08: the folder it deletes, and its configuration kept unless ticked. One dialog for a batch. */
export function Remove(p: { list: Ext[]; cancel: () => void; remove: (purge: boolean) => void }) {
  const purge = signal(false);
  const one = p.list.length === 1;
  const r = p.list[0];
  const name = one ? r.title : "them";
  // Enter cancels: the red button is never the default.
  cleanup(keymap.bind({ enter: p.cancel }, { when: "always" }));
  cleanup(takeKeys((k) => (k === "enter" ? p.cancel() : undefined)));
  return (
    <Modal
      title={one ? `Remove ${r.title} ${r.current || r.version}?` : `Remove ${p.list.length} extensions?`}
      size="sm"
      onClose={p.cancel}
      footer={[<Button text="Cancel" onPress={p.cancel} />, <Button text="Remove" icon="trash" kind="danger" onPress={() => p.remove(purge())} />]}
    >
      {p.list.map((x) => (
        <Text style={{ numberOfLines: 2, color: palette.d2 }}>{x.dir ? `Deletes ${x.dir}.` : `Deletes ${x.title}'s folder from your extensions.`}</Text>
      ))}
      <Text style={{ color: palette.d2 }}>Its views close and Orrery agents drop its tools.</Text>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
        <Check checked={purge()} label="Also remove its configuration" onChange={(on) => purge.set(on)} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{one ? `[extensions.${r.id}] in your config.toml` : "[extensions.<id>] of each, in your config.toml"}</Text>
      </View>
      <Muted>{purge() ? `Its configuration goes too: installing ${name} again starts from its defaults.` : `Kept unless ticked: installing ${name} again picks it back up.`}</Muted>
    </Modal>
  );
}
