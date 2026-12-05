// The Backlog tab on the desktop: the workspace's tickets under To do, Doing and Done tabs. A row's press selects
// it; under it Start an agent, Edit, the moves, and Delete (asked first) act on it. Add ticket and Edit open a dialog.
// Same logic and keys as the terminal's (`./state`, `./backlog`).

import { Button, cleanup, ds, Empty, Field, Icon, IconButton, keymap, Loading, Modal, Notice, palette, Scroll, signal, Tab, Tabs, Text, View } from "@getorrery/app/ui";
import { fileOf, ICON, STATES, step, type State, type Ticket } from "./backlog";
import { useBacklog } from "./state";

const titleOf = (s: State) => STATES.find((x) => x.state === s)!.title;
const date = (t: number) => (t ? new Date(t).toISOString().slice(0, 10) : "");

export default function DesktopBacklog() {
  const b = useBacklog();
  const shown = signal<State>("todo");
  const selected = signal<string | undefined>(undefined);
  const form = signal<{ editing?: string } | undefined>(undefined);
  const title = signal("");
  const notes = signal("");
  const asking = signal<string | undefined>(undefined);
  const list = () => b.of(shown());
  const current = () => list().find((t) => t.id === selected()) ?? list()[0];
  const show = (s: State) => {
    shown.set(s);
    selected.set(undefined);
    asking.set(undefined);
  };
  const open = (t?: Ticket) => {
    title.set(t?.title ?? "");
    notes.set(t?.notes ?? "");
    form.set({ editing: t?.id });
  };
  const submit = async () => {
    if (await b.save(form()?.editing, title(), notes())) form.set(undefined);
  };
  const by = (d: -1 | 1) => {
    const i = list().findIndex((t) => t.id === current()?.id);
    const t = list()[Math.max(0, Math.min(list().length - 1, i + d))];
    if (t) selected.set(t.id);
  };

  cleanup(
    keymap.bind(
      {
        left: () => show(step(shown(), -1) ?? shown()),
        right: () => show(step(shown(), 1) ?? shown()),
        up: () => by(-1),
        down: () => by(1),
        a: () => open(),
        e: () => current() && open(current()),
        "[": () => current() && void b.move(current()!, -1),
        "]": () => current() && void b.move(current()!, 1),
        d: () => current() && asking.set(current()!.id),
        s: () => current() && void b.start(current()!),
        r: () => void b.load(),
      },
      { when: "notEditing" },
    ),
  );
  cleanup(keymap.bind("escape", () => asking.set(undefined), { when: "always" }));

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <View style={{ flexDirection: "row", alignItems: "center", height: 36, gap: 6, paddingLeft: 12, paddingRight: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Icon name={ICON} size={14} color={palette.d} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>Backlog</Text>
        {b.loaded()?.ok ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{String(b.tickets().length)}</Text> : null}
        <View style={{ flexGrow: 1 }} />
        <Button size="sm" icon="plus" text="Add ticket" disabled={!b.loaded()?.ok} onPress={() => open()} />
        <IconButton icon="refresh" size={24} title="Read again (r)" onPress={() => void b.load()} />
      </View>
      {b.loaded()?.ok ? (
        <Tabs>
          {STATES.map((s) => (
            <Tab title={`${s.title} ${b.of(s.state).length}`} on={shown() === s.state} onPress={() => show(s.state)} />
          ))}
        </Tabs>
      ) : null}
      {b.problem() ? (
        <View style={{ padding: 8 }}>
          <Notice kind="er" text={`${b.problem()!.why} ${b.problem()!.fix}`} />
        </View>
      ) : null}
      <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{body()}</Scroll>
      {form() ? (
        <Modal
          title={form()!.editing ? "Edit the ticket" : "Add a ticket"}
          width={460}
          onClose={() => form.set(undefined)}
          footer={
            <View style={{ flexDirection: "row", gap: 8 }}>
              <Button kind="ghost" text="Cancel" onPress={() => form.set(undefined)} />
              <Button kind="primary" text={b.busy() ? "Saving…" : "Save"} disabled={b.busy()} onPress={() => void submit()} />
            </View>
          }
        >
          <Field label="Title" value={title()} onChange={({ value }: { value: string }) => title.set(value)} onSubmit={submit} submitBehavior="submit" placeholder="Fix the login redirect" autoFocus />
          <Field label="Notes (the agent reads them after the title)" value={notes()} onChange={({ value }: { value: string }) => notes.set(value)} placeholder="What done looks like, where to look" multiline style={{ height: 96, paddingVertical: 8 }} />
        </Modal>
      ) : null}
    </View>
  );

  function body() {
    if (!b.folder()) return <Empty icon={ICON} text="No agent open" body="Open an agent in a project to see its backlog." />;
    const l = b.loaded();
    if (!l) return <View style={{ padding: 12 }}><Loading text="Reading the backlog…" rows={3} /></View>;
    if (!l.ok) return <Empty icon="warning" text={l.why} body={l.fix} action={<Button text="Read again" icon="refresh" onPress={() => void b.load()} />} />;
    if (!l.tickets.length)
      return <Empty icon={ICON} text="No tickets yet" body={`Add one; they are kept in ${fileOf(b.folder()!)}.`} action={<Button kind="primary" icon="plus" text="Add ticket" onPress={() => open()} />} />;
    if (!list().length) return <Empty icon="check" text={`Nothing in ${titleOf(shown()).toLowerCase()}`} />;
    return (
      <View style={{ flexDirection: "column", paddingBottom: 8 }}>
        <Each of={list()} key={(t: Ticket) => t.id}>
          {(t: () => Ticket) => (
            <View style={{ flexDirection: "column" }}>
              {row(t())}
              {current()?.id === t().id ? actions(t()) : null}
            </View>
          )}
        </Each>
      </View>
    );
  }

  function row(t: Ticket) {
    const sel = current()?.id === t.id;
    return (
      <View
        onPress={() => {
          asking.set(undefined);
          selected.set(t.id);
        }}
        hoverStyle={{ backgroundColor: sel ? palette.sel : palette.chip }}
        style={{
          flexDirection: "column",
          gap: 2,
          paddingVertical: 7,
          paddingLeft: 10,
          paddingRight: 12,
          borderLeftWidth: 2,
          borderLeftColor: sel ? palette.pri : "transparent",
          borderBottomWidth: 1,
          borderBottomColor: ds.hair,
          backgroundColor: sel ? palette.sel : "transparent",
          cursor: "pointer",
        }}
      >
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 14, fontWeight: "500", color: sel ? palette.ink : palette.d2 }}>{t.title}</Text>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{date(t.updated)}</Text>
        </View>
        {t.notes ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{t.notes.split("\n")[0]}</Text> : null}
      </View>
    );
  }

  /** Under the selected ticket: start, edit, the moves and delete; or delete's question. */
  function actions(t: Ticket) {
    const pad = { flexDirection: "row" as const, alignItems: "center" as const, flexWrap: "wrap" as const, gap: 6, paddingLeft: 12, paddingRight: 12, paddingVertical: 6, backgroundColor: palette.sel, borderBottomWidth: 1, borderColor: ds.hair };
    if (asking() === t.id)
      return (
        <View style={pad}>
          <Text style={{ flexShrink: 1, minWidth: 0, fontSize: 13, color: palette.ink }}>{`Delete "${t.title}"? It cannot be undone.`}</Text>
          <Button kind="danger" size="sm" text="Delete" disabled={b.busy()} onPress={() => (asking.set(undefined), void b.remove(t))} />
          <Button size="sm" text="Keep" onPress={() => asking.set(undefined)} />
        </View>
      );
    const back = step(t.state, -1);
    const on = step(t.state, 1);
    return (
      <View style={pad}>
        {t.state !== "done" ? <Button kind="primary" size="sm" icon="play" text="Start an agent" disabled={b.busy()} onPress={() => void b.start(t)} /> : null}
        <Button size="sm" icon="edit" text="Edit" onPress={() => open(t)} />
        {back ? <Button kind="ghost" size="sm" icon="arrow-left" text={titleOf(back)} disabled={b.busy()} onPress={() => void b.move(t, -1)} /> : null}
        {on ? <Button kind="ghost" size="sm" icon="arrow-right" text={titleOf(on)} disabled={b.busy()} onPress={() => void b.move(t, 1)} /> : null}
        <Button kind="ghost" size="sm" icon="trash" text="Delete" onPress={() => asking.set(t.id)} />
      </View>
    );
  }
}
