// The Backlog tab: the focused agent's workspace's tickets, one state at a time (to do, doing, done). ←/→ changes
// the state shown, ↑/↓ the ticket; a adds, e edits, [ and ] move it back or on, d deletes (asked first), s sends it
// to the session (asked first), o starts it in a new session, c copies it, r reads the file again. Tags show after a title (`#ui`); the form takes them comma separated. No tag
// filter or ticket page here: the desktop has them.

import { cleanup, clamp, desktop, Input, keymap, Muted, Scroll, signal, Text, Toggle, View } from "@getorrery/app/ui";
import { fileOf, STATES, takeTags, type State, type Ticket } from "./backlog";
import { useBacklog } from "./state";
import DesktopBacklog from "./desktop";
import { registerActions } from "./actions";

export default function Backlog() {
  registerActions(); // before the desktop branch: an agent's commands are the same in both drawings
  if (desktop) return <DesktopBacklog />;
  const b = useBacklog();
  const shown = signal<State>("todo");
  const selected = signal(0);
  const form = signal<{ editing?: string } | undefined>(undefined);
  const title = signal("");
  const notes = signal("");
  const tags = signal("");
  const asking = signal(false);
  const list = () => b.of(shown());
  const current = () => list()[Math.min(selected(), list().length - 1)];
  const cycle = (by: -1 | 1) => {
    const i = STATES.findIndex((s) => s.state === shown());
    shown.set(STATES[(i + by + STATES.length) % STATES.length].state);
    selected.set(0);
    asking.set(false);
  };
  const open = (t?: Ticket) => {
    title.set(t?.title ?? "");
    notes.set(t?.notes ?? "");
    tags.set(t?.tags.join(", ") ?? "");
    form.set({ editing: t?.id });
  };
  const submit = async () => {
    if (await b.save(form()?.editing, title(), notes(), takeTags([], tags(), true).tags)) form.set(undefined);
  };

  cleanup(
    keymap.bind(
      {
        left: () => cycle(-1),
        right: () => cycle(1),
        up: () => selected.update((i) => Math.max(0, i - 1)),
        down: () => selected.update((i) => Math.min(list().length - 1, i + 1)),
        a: () => open(),
        e: () => current() && open(current()),
        "[": () => current() && void b.move(current()!, -1),
        "]": () => current() && void b.move(current()!, 1),
        d: () => current() && asking.set(true),
        y: () => {
          if (asking() && current()) void b.remove(current()!);
          asking.set(false);
        },
        n: () => asking.set(false),
        s: () => current() && void b.start(current()!),
        o: () => current() && void b.startNewSession(current()!),
        c: () => current() && void b.copy(current()!),
        r: () => void b.load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(
    keymap.bind(
      "escape",
      () => {
        form.set(undefined);
        asking.set(false);
      },
      { when: "always" },
    ),
  );

  return <Scroll style={{ flexGrow: 1 }}>{body()}</Scroll>;

  function body() {
    if (!b.folder()) return <Text>Open an agent to see its workspace's backlog.</Text>;
    const l = b.loaded();
    if (!l) return <Text>Reading the backlog…</Text>;
    if (!l.ok)
      return (
        <View style={{ flexDirection: "column" }}>
          <Text>{`✗ ${l.why}`}</Text>
          <Text>{l.fix}</Text>
        </View>
      );
    const title0 = STATES.find((s) => s.state === shown())!.title;
    return (
      <View style={{ flexDirection: "column" }}>
        <Toggle options={STATES.map((s) => s.title)} value={title0} onChange={(v: string) => (shown.set(STATES.find((s) => s.title === v)!.state), selected.set(0))} />
        <Muted style={clamp(1)}>{`${STATES.map((s) => `${s.title} ${b.of(s.state).length}`).join(" · ")} · ${fileOf(b.folder()!)}`}</Muted>
        {list().length ? null : <Muted>{l.tickets.length ? `  Nothing in ${title0.toLowerCase()}.` : "  No tickets yet: press a to add one."}</Muted>}
        <Each of={list()} key={(t: Ticket) => t.id}>
          {(t: () => Ticket, i: () => number) => (
            <View style={{ flexDirection: "column" }}>
              <Text style={clamp(1)}>{`${i() === selected() ? "›" : " "} ${t().title}${t().tags.map((g) => `  #${g}`).join("")}`}</Text>
              {t().notes ? <Muted style={clamp(1)}>{`    ${t().notes.split("\n")[0]}`}</Muted> : null}
            </View>
          )}
        </Each>
        {form() ? (
          <View style={{ flexDirection: "column" }}>
            <Text>{form()!.editing ? "Edit the ticket:" : "New ticket:"}</Text>
            <Input value={title()} onChange={({ value }: { value: string }) => title.set(value)} onSubmit={submit} placeholder="Title" autoFocus />
            <Input value={notes()} onChange={({ value }: { value: string }) => notes.set(value)} onSubmit={submit} placeholder="Notes (optional)" />
            <Input value={tags()} onChange={({ value }: { value: string }) => tags.set(value)} onSubmit={submit} placeholder="Tags, comma separated (optional)" />
          </View>
        ) : null}
        {asking() && current() ? <Text>{`Delete "${current()!.title}"? y delete · n keep`}</Text> : null}
        {b.problem() ? <Text>{`✗ ${b.problem()!.why} ${b.problem()!.fix}`}</Text> : null}
        <Text>{form() ? "enter save · tab next field · escape cancel" : "←→ state · ↑↓ move · a add · e edit · [ ] move · d delete · s send · o new session · c copy · r refresh"}</Text>
      </View>
    );
  }
}
