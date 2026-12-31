// The Backlog tab on the desktop: the workspace's tickets under To do, Doing and Done tabs, a tag filter row above
// them. Pressing a ticket (or enter) opens its page in place: title, state, tags, notes as Markdown, dates, Send to
// <session> (the ticket typed into the view's session), Start in a new session, Copy prompt and Delete (asked first);
// Back or escape returns to the board. Add ticket and e open a dialog. The board reads the file again when it changes.
// Comment, on a ticket's page, opens the app's box on that ticket (`threads`, decision 0217): the thread belongs to the view's
// session, and its circle is on the ticket's row and page until it is resolved. An app with no threads has no Comment.
// Same logic and keys as the terminal's (`./state`, `./backlog`).

import { sessionLabel } from "@getorrery/app";
// By namespace: an app before decision 0217 has no `ThreadMark`, and naming it would stop Backlog from loading there.
import * as kit from "@getorrery/app/ui";
import { Button, Chip, cleanup, computed, ds, Empty, Field, focusRing, Icon, IconButton, keymap, Loading, Markdown, Modal, Muted, Notice, palette, Scroll, signal, Tab, Tabs, Text, Toggle, View, ViewBar } from "@getorrery/app/ui";
import { fileOf, ICON, sendLabel, STATES, step, takeTags, type State, type Ticket } from "./backlog";
import { commentOn, threads, threadsOn } from "./comment";
import { useBacklog } from "./state";

const titleOf = (s: State) => STATES.find((x) => x.state === s)!.title;
const date = (t: number) => (t ? new Date(t).toISOString().slice(0, 10) : "");
const label = { fontSize: 12, fontWeight: "500", letterSpacing: 1.44, color: palette.d } as const;

export default function DesktopBacklog() {
  const b = useBacklog();
  const shown = signal<State>("todo");
  const selected = signal<string | undefined>(undefined);
  const form = signal<{ editing?: string } | undefined>(undefined);
  const title = signal("");
  const notes = signal("");
  const formTags = signal<string[]>([]);
  const tagTyped = signal("");
  const asking = signal<string | undefined>(undefined);
  /** The ticket whose page is open, by id; undefined: the board. */
  const page = signal<string | undefined>(undefined);
  const pageTitle = signal("");
  const pageNotes = signal<string | undefined>(undefined);
  const list = () => b.of(shown());
  const opened = () => (page() ? b.tickets().find((t) => t.id === page()) : undefined);
  // Booleans, so a keystroke or a reload does not rebuild the page and take the field's focus.
  const onPage = computed(() => !!opened());
  const editingNotes = computed(() => pageNotes() !== undefined);
  const current = () => opened() ?? list().find((t) => t.id === selected()) ?? list()[0];
  const show = (s: State) => {
    shown.set(s);
    selected.set(undefined);
    asking.set(undefined);
  };
  const open = (t?: Ticket) => {
    title.set(t?.title ?? "");
    notes.set(t?.notes ?? "");
    formTags.set(t?.tags ?? []);
    tagTyped.set("");
    form.set({ editing: t?.id });
  };
  const submit = async () => {
    const t = takeTags(formTags(), tagTyped(), true);
    if (await b.save(form()?.editing, title(), notes(), t.tags)) form.set(undefined);
  };
  const openPage = (t: Ticket) => {
    selected.set(t.id);
    asking.set(undefined);
    pageTitle.set(t.title);
    pageNotes.set(undefined);
    tagTyped.set("");
    page.set(t.id);
  };
  const back = () => {
    page.set(undefined);
    asking.set(undefined);
  };
  /** A tag field's text: what is before a comma (or all of it on enter) becomes tags; `put` keeps them. */
  const typeTags = (have: string[], typed: string, all: boolean, put: (tags: string[]) => void) => {
    const r = takeTags(have, typed, all);
    tagTyped.set(r.rest);
    if (r.problem) b.problem.set({ why: r.problem, fix: "" });
    if (r.tags.length !== have.length) put(r.tags);
  };
  const by = (d: -1 | 1) => {
    const i = list().findIndex((t) => t.id === current()?.id);
    const t = list()[Math.max(0, Math.min(list().length - 1, i + d))];
    if (t) selected.set(t.id);
  };

  /** The circles of a ticket's open threads: a press opens its card. */
  const circles = (t: Ticket) =>
    threadsOn(t, b.agent()?.id).map((m) => <kit.ThreadMark of={m} size={17} onPress={(e) => void threads!.open(m.thread, e, b.agent()?.id)} />);

  cleanup(
    keymap.bind(
      {
        left: () => page() || show(step(shown(), -1) ?? shown()),
        right: () => page() || show(step(shown(), 1) ?? shown()),
        up: () => page() || by(-1),
        down: () => page() || by(1),
        enter: () => !page() && current() && openPage(current()!),
        a: () => open(),
        e: () => current() && open(current()),
        "[": () => current() && void b.move(current()!, -1),
        "]": () => current() && void b.move(current()!, 1),
        d: () => current() && (page() || openPage(current()!), asking.set(current()!.id)),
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
        if (form()) return;
        if (asking()) return asking.set(undefined);
        if (editingNotes()) return pageNotes.set(undefined);
        back();
      },
      { when: "always" },
    ),
  );

  return (
    <View style={{ flexGrow: 1, flexDirection: "column", minWidth: 0, backgroundColor: ds.panel, fontFamily: ds.ui, fontSize: 13 }}>
      <ViewBar>
        <Icon name={ICON} size={14} color={palette.d} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, fontWeight: "600", color: palette.ink }}>Backlog</Text>
        {b.loaded()?.ok ? <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{String(b.tickets().length)}</Text> : null}
        <Muted numberOfLines={1} style={{ flexShrink: 1000, minWidth: 0, fontSize: 12 }}>{sessionLabel(b.agent())}</Muted>
        <View style={{ flexGrow: 1 }} />
        <Button size="sm" icon="plus" text="Add ticket" disabled={!b.loaded()?.ok} onPress={() => open()} />
        <IconButton icon="refresh" size="sm" title="Read again (r)" onPress={() => void b.load()} />
      </ViewBar>
      {b.problem() ? (
        <View style={{ padding: 8 }}>
          <Notice kind="er" text={`${b.problem()!.why} ${b.problem()!.fix}`.trim()} />
        </View>
      ) : null}
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>{onPage() ? ticketPage() : board()}</View>
      {asking() && opened() ? deleteModal(opened()!) : null}
      {form() ? (
        <Modal
          title={form()!.editing ? "Edit the ticket" : "Add a ticket"}
          size="sm"
          onClose={() => form.set(undefined)}
          footer={
            <View style={{ flexDirection: "row", gap: 8 }}>
              <Button kind="ghost" text="Cancel" onPress={() => form.set(undefined)} />
              <Button kind="primary" text={b.busy() ? "Saving…" : "Save"} disabled={b.busy()} onPress={() => void submit()} />
            </View>
          }
        >
          <Field label="Title" value={title()} onChange={({ value }: { value: string }) => title.set(value)} onSubmit={submit} submitBehavior="submit" placeholder="Fix the login redirect" autoFocus />
          <Field label="Notes (Markdown; the agent reads them after the title)" value={notes()} onChange={({ value }: { value: string }) => notes.set(value)} placeholder="What done looks like, where to look" multiline style={{ height: 96, paddingVertical: 8 }} />
          <View style={{ flexDirection: "column" }}>{tagChips(formTags(), (g) => formTags.update((ts) => ts.filter((x) => x !== g)))}</View>
          <Field
            label="Tags (comma or enter adds)"
            value={tagTyped()}
            onChange={({ value }: { value: string }) => typeTags(formTags(), value, false, (ts) => formTags.set(ts))}
            onSubmit={() => typeTags(formTags(), tagTyped(), true, (ts) => formTags.set(ts))}
            submitBehavior="submit"
            placeholder="ui, bug"
          />
        </Modal>
      ) : null}
    </View>
  );

  /** Delete's question, as every confirm: Cancel first, the red button last. */
  function deleteModal(t: Ticket) {
    const close = () => asking.set(undefined);
    return (
      <Modal
        title="Delete the ticket"
        size="sm"
        onClose={close}
        footer={[
          <Button kind="ghost" text="Cancel" onPress={close} />,
          <Button kind="danger" text="Delete" disabled={b.busy()} onPress={() => (close(), void b.remove(t).then((ok) => ok && back()))} />,
        ]}
      >
        <Text style={{ fontSize: 14, color: palette.d2 }}>{`"${t.title}" is deleted. It cannot be undone.`}</Text>
      </Modal>
    );
  }

  /** Removable tag chips (`tag ×`), or nothing. */
  function tagChips(tags: string[], remove: (g: string) => void) {
    if (!tags.length) return null;
    return (
      <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 4 }}>
        {tags.map((g) => (
          <Chip text={`${g} ×`} on onPress={() => remove(g)} />
        ))}
      </View>
    );
  }

  function board() {
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        {b.loaded()?.ok && b.tags().length ? filterRow() : null}
        {b.loaded()?.ok ? (
          <Tabs>
            {STATES.map((s) => (
              <Tab title={`${s.title} ${b.of(s.state).length}`} on={shown() === s.state} onPress={() => show(s.state)} />
            ))}
          </Tabs>
        ) : null}
        <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>{body()}</Scroll>
      </View>
    );
  }

  /** Every tag with its count; pressing one shows only its tickets, several: any of them. */
  function filterRow() {
    const on = b.filter();
    return (
      <View style={{ flexDirection: "row", flexWrap: "wrap", alignItems: "center", gap: 4, paddingHorizontal: 12, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
        <Text style={{ fontSize: 12, color: palette.d, marginRight: 4 }}>Tags</Text>
        {b.tags().map((x) => (
          <Chip text={`${x.tag} ${x.count}`} on={on.includes(x.tag)} onPress={() => b.toggleTag(x.tag)} />
        ))}
        {on.length ? <Button kind="ghost" size="sm" text="Clear" onPress={b.clearTags} /> : null}
      </View>
    );
  }

  function body() {
    if (!b.folder()) return <Empty icon={ICON} text="No session open" body="Open a session in a folder to see its backlog." />;
    const l = b.loaded();
    if (!l) return <View style={{ padding: 12 }}><Loading text="Reading the backlog…" rows={3} /></View>;
    if (!l.ok) return <Empty tone="error" text={l.why} body={l.fix} action={<Button text="Try again" icon="refresh" onPress={() => void b.load()} />} />;
    if (!l.tickets.length)
      return <Empty icon={ICON} text="No tickets yet" body={`Add one; they are kept in ${fileOf(b.folder()!)}.`} action={<Button kind="primary" icon="plus" text="Add ticket" onPress={() => open()} />} />;
    if (!list().length)
      return b.filter().length ? (
        <Empty icon="check" text={`No ${titleOf(shown()).toLowerCase()} ticket has these tags`} action={<Button text="Clear the filter" onPress={b.clearTags} />} />
      ) : (
        <Empty icon="check" text={`Nothing in ${titleOf(shown()).toLowerCase()}`} />
      );
    return (
      <View style={{ flexDirection: "column", paddingBottom: 8 }}>
        <Each of={list()} key={(t: Ticket) => t.id}>
          {(t: () => Ticket) => row(t())}
        </Each>
      </View>
    );
  }

  function row(t: Ticket) {
    const sel = current()?.id === t.id;
    return (
      <View
        onPress={() => openPage(t)}
        focusVisibleStyle={focusRing()}
        hoverStyle={{ backgroundColor: sel ? palette.sel : palette.chip }}
        style={{
          flexDirection: "column",
          gap: 4,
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
          <View style={{ flexDirection: "row", flexShrink: 0, gap: 4 }}>{circles(t)}</View>
          <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{date(t.updated)}</Text>
        </View>
        {t.notes ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{t.notes.split("\n")[0]}</Text> : null}
        {t.tags.length ? (
          <View style={{ flexDirection: "row", flexWrap: "wrap", gap: 4 }}>
            {t.tags.map((g) => (
              <Chip text={g} on={b.filter().includes(g)} />
            ))}
          </View>
        ) : null}
      </View>
    );
  }

  /** The open ticket, in place of the board. Each changing part sits in its own box: a field's siblings stay put. */
  function ticketPage() {
    const t = () => opened()!;
    const saveTitle = () => pageTitle() !== t().title && void b.update(t(), { title: pageTitle() });
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
        <View style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap", gap: 6, paddingHorizontal: 8, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Button kind="ghost" size="sm" icon="arrow-left" text="Back" onPress={back} />
          <View style={{ flexGrow: 1 }} />
          <View>{t().state !== "done" ? <Button kind="primary" size="sm" icon="play" text={sendLabel(b.agent())} disabled={b.busy()} onPress={() => void b.start(t())} /> : null}</View>
          <View>{t().state !== "done" ? <Button kind="ghost" size="sm" icon="plus" text="Start in a new session" disabled={b.busy()} onPress={() => void b.startNewSession(t())} /> : null}</View>
          <View style={{ flexDirection: "row", flexShrink: 0, gap: 4 }}>{circles(t())}</View>
          {threads ? <IconButton icon="feedback" size="sm" title="Comment on this ticket" label="Comment on this ticket" onPress={(e) => void commentOn(t(), e, b.agent()?.id)} /> : null}
          <Button kind="ghost" size="sm" icon="copy" text="Copy prompt" onPress={() => void b.copy(t())} />
          <Button kind="ghost" size="sm" icon="trash" text="Delete" onPress={() => asking.set(t().id)} />
        </View>
        <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
          <View style={{ flexDirection: "column", gap: 14, padding: 16, maxWidth: 760 }}>
            <View style={{ flexDirection: "row", alignItems: "flex-end", gap: 6 }}>
              <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
                <Field label="Title" value={pageTitle()} onChange={({ value }: { value: string }) => pageTitle.set(value)} onSubmit={saveTitle} submitBehavior="submit" />
              </View>
              <Button size="sm" text="Save" disabled={b.busy() || pageTitle() === t().title} onPress={saveTitle} />
            </View>
            <View style={{ flexDirection: "column", gap: 4 }}>
              <Text style={label}>STATE</Text>
              <View style={{ flexDirection: "row" }}>
                <Toggle options={STATES.map((s) => s.title)} value={titleOf(t().state)} onChange={(v: string) => void b.update(t(), { state: STATES.find((s) => s.title === v)!.state })} />
              </View>
            </View>
            <View style={{ flexDirection: "column", gap: 4 }}>
              <Text style={label}>TAGS</Text>
              <View>{t().tags.length ? tagChips(t().tags, (g) => void b.update(t(), { tags: t().tags.filter((x) => x !== g) })) : <Text style={{ fontSize: 12, color: palette.d }}>No tags</Text>}</View>
              <Field
                value={tagTyped()}
                onChange={({ value }: { value: string }) => typeTags(t().tags, value, false, (ts) => void b.update(t(), { tags: ts }))}
                onSubmit={() => typeTags(t().tags, tagTyped(), true, (ts) => void b.update(t(), { tags: ts }))}
                submitBehavior="submit"
                placeholder="Add a tag: comma or enter adds"
              />
            </View>
            <View style={{ flexDirection: "column", gap: 6 }}>
              <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
                <Text style={{ ...label, flexGrow: 1 }}>NOTES</Text>
                <Button size="sm" icon="edit" text="Edit" disabled={editingNotes()} onPress={() => pageNotes.set(t().notes)} />
              </View>
              <View style={{ flexDirection: "column" }}>{editingNotes() ? notesEditor() : notesShown()}</View>
            </View>
            <Text style={{ fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{`Created ${date(t().created) || "unknown"} · updated ${date(t().updated) || "unknown"}`}</Text>
          </View>
        </Scroll>
      </View>
    );

    function notesShown() {
      return t().notes ? <Markdown markdown={t().notes} selectable /> : <Text style={{ fontSize: 13, color: palette.d }}>No notes. Press Edit to write what done looks like.</Text>;
    }

    function notesEditor() {
      const done = async () => {
        if (await b.update(t(), { notes: pageNotes() ?? "" })) pageNotes.set(undefined);
      };
      return (
        <View style={{ flexDirection: "column", gap: 6 }}>
          <Field value={pageNotes() ?? ""} onChange={({ value }: { value: string }) => pageNotes.set(value)} multiline autoFocus placeholder="Markdown: what done looks like, where to look" style={{ height: 160, paddingVertical: 8 }} />
          <View style={{ flexDirection: "row", gap: 6 }}>
            <Button kind="primary" size="sm" text={b.busy() ? "Saving…" : "Save notes"} disabled={b.busy()} onPress={() => void done()} />
            <Button kind="ghost" size="sm" text="Cancel" onPress={() => pageNotes.set(undefined)} />
          </View>
        </View>
      );
    }
  }
}
