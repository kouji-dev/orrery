// Add-ons (board: Add-ons): one list of extensions in its two groups, said on screen, with the consent to an
// install drawn here, never by the extension. The list, its groups and the install are the app's (`app/extensions.js`).
import { cleanup, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Chip, Close, Field, Icon, Modal, Muted, Notice, OnOff, Pick, Scroll, Tab, Tabs, ds, palette } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { question } from "../bits.js";
import { AGENT, WORKSPACE, asksLines, grouped, kindsOf, loadExtensions, onlyFiller, rolesOf, sortRows, switchable, tagsOf, updateLabel, type ExtFilter, type Role, type ExtSort, type Row as Ext } from "app/extensions.js";
import { say, screen } from "app/state.js";

/**
 * The boards' settings-like dialog (Settings, Add-ons, Machines) over a dimmed window: a nav column, then a head with
 * a close, a body and a foot bar. The board's size, shrinking with a small window; the body scrolls inside.
 */
export function Frame(p: { icon: string; title: string; sub: string; nav?: any; head: string; headSub?: string; right?: any; foot?: any; children?: any }) {
  return (
    <Modal bare title={p.title} width={900} height={640} onClose={() => screen.set(null)}>
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row", backgroundColor: ds.panel }}>
      <View style={{ width: 204, flexShrink: 0, flexDirection: "column", gap: 0, paddingVertical: 13, paddingHorizontal: 11, backgroundColor: palette.bar, borderRightWidth: 1, borderColor: ds.hair }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 9, paddingTop: 5, paddingHorizontal: 8, paddingBottom: 12 }}>
          <View style={{ width: 26, height: 26, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: palette.bgAc, flexShrink: 0 }}>
            <Icon name={p.icon} size={15} tone="ac" />
          </View>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
            <Text style={{ numberOfLines: 1, fontWeight: "600", color: palette.ink }}>{p.title}</Text>
            <Text style={{ numberOfLines: 2, fontSize: 12, color: palette.dd }}>{p.sub}</Text>
          </View>
        </View>
        <View style={{ gap: 2 }}>{p.nav ?? null}</View>
      </View>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 9, paddingHorizontal: 18, paddingVertical: 14, flexShrink: 0 }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
            <Text style={{ numberOfLines: 1, fontSize: 15, fontWeight: "600", color: palette.ink }}>{p.head}</Text>
            {p.headSub ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.dd }}>{p.headSub}</Text> : null}
          </View>
          {p.right ?? null}
          <Close onPress={() => screen.set(null)} />
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column", paddingHorizontal: 18, paddingBottom: 14, gap: 8 }}>{p.children}</View>
        {p.foot ? (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 18, paddingTop: 12, paddingBottom: 14, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0 }}>{p.foot}</View>
        ) : null}
      </View>
    </View>
    </Modal>
  );
}

/** One entry of a Frame's nav column. */
export function NavItem(p: { icon: string; text: string; on?: boolean; onPress?: () => void }) {
  return (
    <View
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: ds.hover }}
      style={{ height: 30, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: 6, backgroundColor: p.on ? palette.chip : undefined, cursor: "pointer" }}
    >
      <Icon name={p.icon} size={14} tone={p.on ? "ac" : "d"} />
      <Text style={{ numberOfLines: 1, color: p.on ? palette.ink : palette.d2, fontWeight: p.on ? "500" : "400" }}>{p.text}</Text>
    </View>
  );
}

const GROUP = { workspace: ["Workspace", WORKSPACE], agent: ["Orrery agent", AGENT], other: ["Other", "Listed without a group."] } as const;

export function Addons() {
  const rows = signal<Ext[] | null>(null);
  const failed = signal<string | null>(null);
  const filter = signal<ExtFilter>("all");
  const query = signal("");
  // "" is every kind, every tag.
  const kind = signal("");
  const tag = signal("");
  const sort = signal<ExtSort>("installed");
  const consent = signal<Ext | null>(null);
  const busy = signal<string | null>(null);
  const actionFailed = signal<string | null>(null);
  const load = () => loadExtensions(rows, failed);
  load();
  const all = () => rows() ?? [];
  const visible = () => {
    const q = query().trim().toLowerCase();
    const keep = sortRows(all(), sort()).filter((r) => (!kind() || r.kinds.includes(kind())) && (!tag() || r.keywords.includes(tag())));
    return grouped(keep, filter()).filter(({ r }) => !q || `${r.id} ${r.title} ${r.description} ${r.keywords.join(" ")}`.toLowerCase().includes(q));
  };
  const SORTS = [
    { value: "installed", label: "Installed first" },
    { value: "name", label: "Name (A–Z)" },
    { value: "updated", label: "Recently updated" },
    { value: "added", label: "Recently added" },
  ];
  const install = (r: Ext) => {
    busy.set(r.id);
    actionFailed.set(null);
    call("install", { id: r.id }).then(
      () => {
        busy.set(null);
        consent.set(null);
        say(`✓ ${r.title} ${r.update ? "updated" : "installed"}.`);
        load();
      },
      (e) => {
        busy.set(null);
        actionFailed.set(explain(e));
      },
    );
  };
  // Removing asks first: the extension's views close and its settings stay in config.toml.
  const remove = (r: Ext) =>
    question.set({
      title: `Remove ${r.title}?`,
      text: `Its views close and it leaves New agent and the palette. Its settings stay in your config; install it again from this screen.`,
      yes: "Remove",
      act: () => removeNow(r),
    });
  const removeNow = (r: Ext) => {
    busy.set(r.id);
    actionFailed.set(null);
    call("remove", { id: r.id }).then(
      () => {
        busy.set(null);
        say(`✓ ${r.title} removed.`);
        load();
      },
      (e) => {
        busy.set(null);
        actionFailed.set(`${explain(e)} To remove it now, run: orrery remove ${r.id}`);
      },
    );
  };
  // The Loaded switch writes `[extensions.<id>] enabled` in the home's config.toml; the last of a role asks first.
  const switched = signal(false);
  const setLoaded = (r: Ext, on: boolean) => {
    const role = on ? undefined : onlyFiller(all(), r);
    if (!role) return setLoadedNow(r, on);
    question.set({
      title: `Turn off ${r.title}?`,
      text: `It is the only ${role.title} installed and loaded: Orrery's agent has none until you turn it on again or install another.`,
      yes: "Turn off",
      act: () => setLoadedNow(r, false),
    });
  };
  const setLoadedNow = (r: Ext, on: boolean) => {
    busy.set(r.id);
    actionFailed.set(null);
    call("extEnabled", { id: r.id, enabled: on }).then(
      () => {
        busy.set(null);
        switched.set(true);
        load();
      },
      (e) => {
        busy.set(null);
        actionFailed.set(explain(e));
      },
    );
  };
  const FILTERS: ExtFilter[] = ["all", "workspace", "agent", "installed", "updates"];
  const stop = keymap.bind(
    {
      escape: () => (consent() ? consent.set(null) : screen.set(null)),
      tab: () => filter.set(FILTERS[(FILTERS.indexOf(filter()) + 1) % FILTERS.length]),
      "shift+tab": () => filter.set(FILTERS[(FILTERS.indexOf(filter()) + FILTERS.length - 1) % FILTERS.length]),
    },
    // Esc leaves from inside the search too.
    { when: "always" },
  );
  cleanup(stop);
  const count = (f: ExtFilter) => grouped(all(), f).filter((x, i, l) => l.findIndex((y) => y.r.id === x.r.id) === i).length;
  const tab = (f: ExtFilter, title: string) => <Tab title={`${title}  ${count(f)}`} on={filter() === f} onPress={() => filter.set(f)} />;
  return (
    <View style={{ flexGrow: 1 }}>
      <Frame
        icon="extensions"
        title="Add-ons"
        sub="Extensions for your workspace and for Orrery's agent"
        nav={<NavItem icon="extensions" text="Extensions" on />}
        head="Extensions"
        headSub="The list and what is installed: install, update, remove"
        foot={[
          <Muted style={{ flexGrow: 1, fontSize: 12.5 }}>list · extensions.json</Muted>,
          <Button text="Refresh" onPress={load} />,
          <Button text="Done" kind="primary" onPress={() => screen.set(null)} />,
        ]}
      >
        <Tabs>
          {tab("all", "All")}
          {tab("workspace", "Workspace")}
          {tab("agent", "Orrery agent")}
          {tab("installed", "Installed")}
          {tab("updates", "Updates")}
        </Tabs>
        <Field value={query()} onChange={({ value }: any) => query.set(value)} placeholder="⌕  Search extensions…" accessibilityLabel="Search extensions" />
        {/* Kind and tag only when the list names some (an offline or old list does not); the sort always. */}
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexShrink: 0, flexWrap: "wrap" }}>
          {kindsOf(all()).length ? <Pick width={20} value={kind()} onChange={(v) => kind.set(v)} options={[{ value: "", label: "All kinds" }, ...kindsOf(all())]} /> : null}
          {tagsOf(all()).length ? <Pick width={18} value={tag()} onChange={(v) => tag.set(v)} options={[{ value: "", label: "All tags" }, ...tagsOf(all())]} /> : null}
          <Pick width={22} value={sort()} onChange={(v) => sort.set(v as ExtSort)} options={SORTS} />
        </View>
        {/* The roles an agent needs (board: Required roles), once the list says what each extension is. */}
        {kindsOf(all()).length ? (
          <View accessibilityLabel="Required roles" style={{ flexDirection: "row", gap: 6, flexShrink: 0 }}>
            {rolesOf(all()).map((role) => (
              <RoleCard role={role} onPress={role.by ? undefined : () => (filter.set("all"), kind.set(role.kind))} />
            ))}
          </View>
        ) : null}
        {failed() ? (
          <View style={{ gap: 6, flexShrink: 0 }}>
            <Notice kind="er" text={`Could not reach the extensions list: ${failed()}`} />
            <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
              <Muted style={{ flexGrow: 1, flexBasis: 0 }}>Installed extensions keep working. To install one from a folder, run: orrery install ./my-extension</Muted>
              <Button text="Try again" kind="primary" onPress={load} />
            </View>
          </View>
        ) : null}
        {actionFailed() ? <Notice kind="er" text={actionFailed()!} /> : null}
        {rows() === null ? (
          <Muted style={{ padding: 12 }}>⠋ Loading the list…</Muted>
        ) : visible().length === 0 ? (
          <View style={{ padding: 24, alignItems: "center", gap: 6 }}>
            <Text style={{ color: palette.d2 }}>{query().trim() ? `No extension matches “${query().trim()}”.` : kind() || tag() ? "No extension of this kind or tag here." : filter() === "updates" ? "Everything is up to date." : "No extension here yet."}</Text>
            <Muted>{query().trim() ? "Try another word, or All." : kind() || tag() ? "Pick All kinds or All tags." : "Install one from the All tab, or run: orrery install <id>"}</Muted>
          </View>
        ) : (
          <Scroll style={{ flexGrow: 1, flexBasis: 0, borderWidth: 1, borderColor: ds.hair, borderRadius: 8, backgroundColor: ds.panel }}>
            <Each of={visible()}>
              {(item: () => { r: Ext; group: "workspace" | "agent" | "other" }, i: () => number) => (
                <View>
                  {i() === 0 || visible()[i() - 1].group !== item().group ? (
                    <View style={{ height: 30, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 12, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair }}>
                      <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d2 }}>{GROUP[item().group][0]}</Text>
                      <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontSize: 12, color: palette.d }}>{GROUP[item().group][1]}</Text>
                    </View>
                  ) : null}
                  <ExtRow r={item().r} busy={busy() === item().r.id} offer={() => consent.set(item().r)} remove={() => remove(item().r)} load={(on) => setLoaded(item().r, on)} />
                </View>
              )}
            </Each>
          </Scroll>
        )}
        {switched() ? (
          <Muted style={{ flexShrink: 0, fontSize: 12.5 }}>
            Saved in your config.toml. Orrery agents drop a turned-off extension's tools within seconds and load one turned on when they start; other agents and this app's views are not changed.
          </Muted>
        ) : null}
      </Frame>
      {consent() ? <Consent r={consent()!} busy={busy() === consent()!.id} failed={actionFailed()} cancel={() => consent.set(null)} allow={() => install(consent()!)} /> : null}
    </View>
  );
}

/** A role's card (`.role`): its mark and name, what fills it; missing: amber, the command, and a press lists the candidates. */
function RoleCard(p: { role: Role; onPress?: () => void }) {
  const r = p.role;
  const miss = !r.by;
  const sub = miss ? `orrery install <${r.kind}>` : r.fills.length > 1 ? `${r.fills.length} installed` : "";
  return (
    <View
      onPress={p.onPress}
      tooltip={miss ? `Nothing fills ${r.title}: show the extensions that would` : undefined}
      style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2, paddingVertical: 6, paddingHorizontal: 10, borderWidth: 1, borderRadius: 6, borderColor: miss ? palette.at + "6b" : ds.hair, backgroundColor: miss ? palette.at + "1f" : undefined, cursor: miss ? "pointer" : "default" }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", gap: 5 }}>
        <Text style={{ fontSize: 11.5, color: miss ? palette.at : palette.ok }}>{miss ? "✗" : "●"}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 11.5, color: palette.d }}>{r.title}</Text>
      </View>
      <Text style={{ numberOfLines: 1, fontSize: 12.5, fontWeight: "500", color: miss ? palette.at : palette.ink }}>{r.by ?? "missing"}</Text>
      {sub ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{sub}</Text> : null}
    </View>
  );
}

/** A row: marker, title (version), its badges and action; then its groups and description. */
function ExtRow(p: { r: Ext; busy: boolean; offer: () => void; remove: () => void; load: (on: boolean) => void }) {
  const r = p.r;
  const mark = r.update ? ["↑", palette.ac] : r.installed ? ["●", palette.ok] : ["○", palette.d];
  // The board's second line: kinds · by author · description; the groups when the list names no kind.
  const what = r.kinds.length ? r.kinds.join(", ") : [r.workspace ? "Workspace" : "", r.agent ? "Orrery agent" : "", r.adds].filter(Boolean).join(" · ");
  const kinds = [what, r.author ? `by ${r.author}` : ""].filter(Boolean).join(" · ");
  // Turned off in config: dimmed, and said in words, never by colour alone.
  const off = r.installed && r.loaded === false;
  return (
    <View hoverStyle={{ backgroundColor: palette.chip }} style={{ minHeight: 51, flexDirection: "row", alignItems: "center", gap: 10, paddingHorizontal: 10, paddingVertical: 6, borderBottomWidth: 1, borderColor: ds.hair, opacity: off ? 0.6 : 1 }}>
      <Text style={{ width: 14, textAlign: "center", fontFamily: ds.mono, fontSize: 13, fontWeight: "600", color: mark[1] }}>{mark[0]}</Text>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          <Text style={{ numberOfLines: 1, flexShrink: 1, fontWeight: "600", color: palette.ink }}>{r.title}</Text>
          {r.version ? <Text style={{ fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`(${r.version})`}</Text> : null}
          {r.dev ? <Badge text="dev" tint="at" /> : null}
          {r.builtin ? <Badge text="Comes with Orrery" /> : null}
        </View>
        <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{kinds ? `${kinds} · ${r.description}` : r.description}</Text>
      </View>
      {/* A switch where it can be turned off; the terminal client keeps the badge. */}
      {switchable(r) ? (
        <View accessibilityLabel={`Load ${r.title}`}>
          <OnOff on={!!r.loaded} label={r.loaded ? "Loaded" : "Unloaded"} disabled={p.busy} onChange={p.load} />
        </View>
      ) : r.installed && r.loaded !== null ? (
        <Badge text={r.loaded ? "Loaded" : "Unloaded"} tint={r.loaded ? "ok" : "d"} />
      ) : null}
      {p.busy ? (
        <Muted>⠋ Working…</Muted>
      ) : r.update && (!r.builtin || r.dev) ? (
        <Button text={updateLabel(r)} onPress={p.offer} />
      ) : r.installed ? (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
          <Badge text="✓ installed" tint="ok" />
          {r.dev || r.builtin ? null : <Button text="Remove" kind="ghost" onPress={p.remove} />}
        </View>
      ) : (
        <Button text="Install" onPress={p.offer} />
      )}
    </View>
  );
}

/** What it will be able to do, asked before it is installed: its groups' sentences and every line of `[requires]`. */
function Consent(p: { r: Ext; busy: boolean; failed: string | null; cancel: () => void; allow: () => void }) {
  const lines = asksLines(p.r.requires);
  return (
    <Modal
      title={`${p.r.update ? "Update" : "Install"} ${p.r.title} ${p.r.version}`}
      width={540}
      onClose={p.cancel}
      footer={[
        <Button text="Cancel" onPress={p.cancel} />,
        <Button text={p.busy ? "Installing…" : "Allow and install"} kind="primary" disabled={p.busy} onPress={p.allow} />,
      ]}
    >
      {p.r.workspace ? <GroupLine name="Workspace" sentence={WORKSPACE} /> : null}
      {p.r.agent ? <GroupLine name="Orrery agent" sentence={AGENT} /> : null}
      <Muted>It will be able to</Muted>
      {lines.length ? (
        <View style={{ gap: 6 }}>
          {lines.map(([verb, what]) => (
            <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
              <Badge text={verb} tint="at" panel />
              <Text style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{what}</Text>
            </View>
          ))}
        </View>
      ) : (
        <Muted>what its orrery.toml asks for, listed again by the install</Muted>
      )}
      <Muted>It cannot use anything else it did not ask for.</Muted>
      {p.r.workspace ? <Text style={{ color: palette.d2 }}>It adds a view beside your agents.</Text> : null}
      {p.failed ? <Notice kind="er" panel text={p.failed} /> : null}
    </Modal>
  );
}

function GroupLine(p: { name: string; sentence: string }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
      <Chip text={p.name} on />
      <Text style={{ numberOfLines: 2, flexGrow: 1, flexBasis: 0, color: palette.d2 }}>{p.sentence}</Text>
    </View>
  );
}
