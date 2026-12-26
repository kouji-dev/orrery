// Add-ons (board: Add-ons): one list of extensions in its two groups, said on screen, with the consent to an
// install drawn here, never by the extension. The list, its groups and the install are the app's (`app/extensions.js`);
// the batches, their consent and progress are `addons-run.tsx`, the details `addons-details.tsx`.
import { cleanup, effect, keymap, signal, Text, View } from "nsh";
import { Badge, Button, Check, Close, Field, Icon, Loading, Modal, Muted, Notice, OnOff, Pick, Scroll, Tab, Tabs, ds, focusRing, palette, tip, fs, radius } from "@getorrery/app/ui";
import { call, explain } from "app/orrery.js";
import { SmallIcon, takeKeys } from "../bits.js";
import { confirm } from "../lifecycle.js";
import { AGENT, WORKSPACE, grouped, kindsOf, loadExtensions, onlyFiller, rolesOf, sortRows, switchable, tagsOf, updateLabel, type ExtFilter, type ListMeta, type Role, type ExtSort, type Row as Ext } from "app/extensions.js";
import { screen } from "app/state.js";
import { Consent, Progress, Remove, jobOf, progress, progressShown, run, stepLabel, type Act } from "./addons-run.js";
import { Details } from "./addons-details.js";

export { InstallSteps, installing, progress, stepLabel } from "./addons-run.js";

/**
 * The boards' settings-like dialog (Settings, Add-ons, Machines) over a dimmed window: a nav column, then a head with
 * a close, a body and a foot bar. The board's size, shrinking with a small window; the body scrolls inside.
 */
export function Frame(p: { icon: string; title: string; sub: string; nav?: any; navWidth?: number; navFoot?: string; navFootTip?: string; height?: number; head: string; headSub?: string; right?: any; foot?: any; footTint?: boolean; onClose?: () => void; children?: any }) {
  return (
    <Modal bare title={p.title} size="lg" height={p.height ?? 640} onClose={p.onClose ?? (() => screen.set(null))}>
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "row", backgroundColor: ds.panel }}>
      <View style={{ width: p.navWidth ?? 204, flexShrink: 0, flexDirection: "column", gap: 0, paddingVertical: 13, paddingHorizontal: 11, backgroundColor: palette.bar, borderRightWidth: 1, borderColor: ds.hair }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 9, paddingTop: 5, paddingHorizontal: 8, paddingBottom: 12 }}>
          <View style={{ width: 26, height: 26, borderRadius: 8, alignItems: "center", justifyContent: "center", backgroundColor: palette.bgAc, flexShrink: 0 }}>
            <Icon name={p.icon} size={15} tone="ac" />
          </View>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
            <Text style={{ numberOfLines: 1, fontWeight: "600", color: palette.ink }}>{p.title}</Text>
            <Text style={{ numberOfLines: 2, fontSize: 12, color: palette.d }}>{p.sub}</Text>
          </View>
        </View>
        <View style={{ gap: 2 }}>{p.nav ?? null}</View>
        {p.navFoot ? <View style={{ flexGrow: 1 }} /> : null}
        {/* `.ad-foot`: a rule above, the machine's icon, dim 12. */}
        {p.navFoot ? (
          <View tooltip={tip(p.navFootTip)} style={{ flexDirection: "row", alignItems: "center", gap: 7, paddingTop: 10, paddingHorizontal: 9, paddingBottom: 4, borderTopWidth: 1, borderColor: ds.hair }}>
            <Icon name="server" size={13} tone="dd" />
            <Text style={{ numberOfLines: 2, flexShrink: 1, minWidth: 0, fontSize: 12, color: palette.d }}>{p.navFoot}</Text>
          </View>
        ) : null}
      </View>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 9, paddingHorizontal: 18, paddingVertical: 14, flexShrink: 0 }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2 }}>
            <Text style={{ numberOfLines: 1, fontSize: 14, fontWeight: "600", color: palette.ink }}>{p.head}</Text>
            {p.headSub ? <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{p.headSub}</Text> : null}
          </View>
          {p.right ?? null}
          <Close onPress={() => screen.set(null)} />
        </View>
        <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column", paddingHorizontal: 18, paddingBottom: 14, gap: 8 }}>{p.children}</View>
        {p.foot ? (
          <View style={{ flexDirection: "row", alignItems: "center", gap: 12, paddingHorizontal: 18, paddingTop: 12, paddingBottom: 14, borderTopWidth: 1, borderColor: ds.hair, flexShrink: 0, backgroundColor: p.footTint ? palette.bar : undefined }}>{p.foot}</View>
        ) : null}
      </View>
    </View>
    </Modal>
  );
}

/** One entry of a Frame's nav column. */
export function NavItem(p: { icon: string; text: string; on?: boolean; onPress?: () => void }) {
  return (
    <View focusVisibleStyle={focusRing()}
      onPress={p.onPress}
      hoverStyle={{ backgroundColor: ds.hover }}
      style={{ minHeight: 32, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 8, borderRadius: radius.sm, backgroundColor: p.on ? palette.chip : undefined, cursor: "pointer" }}
    >
      <Icon name={p.icon} size={14} tone={p.on ? "ac" : "d"} />
      <Text style={{ numberOfLines: 1, fontSize: 13, color: p.on ? palette.ink : palette.d2, fontWeight: p.on ? "500" : "400" }}>{p.text}</Text>
    </View>
  );
}

const GROUP = { workspace: ["Workspace", WORKSPACE], agent: ["Orrery agent", AGENT], other: ["Other", "Listed without a group."] } as const;

/** The head per filter (§01, §02): its name and what it shows. */
const HEADS: Record<ExtFilter, [string, string]> = {
  all: ["Extensions", "The list and what is installed: install, update, remove"],
  workspace: ["Workspace", WORKSPACE],
  agent: ["Orrery agent", AGENT],
  installed: ["Installed", "Extensions the harness runs: load, unload, update, remove"],
  updates: ["Updates", ""],
};

/** How old the list is, in words: "just now", "2 min ago", "3 h ago", "2 d ago". */
export function ago(secs: number): string {
  return secs < 60 ? "just now" : secs < 3600 ? `${Math.floor(secs / 60)} min ago` : secs < 86400 ? `${Math.floor(secs / 3600)} h ago` : `${Math.floor(secs / 86400)} d ago`;
}

/** What each act of the batch bar takes from the rows: install the ○, update the ↑ (never a built-in's), remove yours. */
const canInstall = (r: Ext) => !r.installed;
const canUpdate = (r: Ext) => r.update && (!r.builtin || r.dev);
const canRemove = (r: Ext) => r.installed && !r.builtin && !r.dev;

export function Addons() {
  const rows = signal<Ext[] | null>(null);
  const failed = signal<string | null>(null);
  const meta = signal<ListMeta | null>(null);
  const filter = signal<ExtFilter>("all");
  const query = signal("");
  // "" is every kind, every tag.
  const kind = signal("");
  const tag = signal("");
  const sort = signal<ExtSort>("installed");
  // The batch asked for (§04) and the extensions a remove asks about (§08).
  const consent = signal<{ r: Ext; act: Act }[] | null>(null);
  const removing = signal<Ext[] | null>(null);
  const busy = signal<string | null>(null);
  const actionFailed = signal<string | null>(null);
  // The row under the cursor (its left bar), the ticked ids, and the extension whose details are open.
  const cursor = signal(0);
  const sel = signal<string[]>([]);
  const detail = signal<string | null>(null);
  const load = () => loadExtensions(rows, failed, meta);
  load();
  const all = () => rows() ?? [];
  const byId = (id: string) => all().find((r) => r.id === id);
  const matches = (r: Ext, q: string) => !q || `${r.id} ${r.title} ${r.description} ${r.author} ${r.keywords.join(" ")} ${r.kinds.join(" ")}`.toLowerCase().includes(q);
  const visible = () => {
    const q = query().trim().toLowerCase();
    const keep = sortRows(all(), sort()).filter((r) => (!kind() || r.kinds.includes(kind())) && (!tag() || r.keywords.includes(tag())));
    return grouped(keep, filter()).filter(({ r }) => matches(r, q));
  };
  const unique = (l: { r: Ext }[]) => l.filter((x, i) => l.findIndex((y) => y.r.id === x.r.id) === i);
  const SORTS = [
    { value: "installed", label: "Installed first" },
    { value: "name", label: "Name (A–Z)" },
    { value: "updated", label: "Recently updated" },
    { value: "added", label: "Recently added" },
  ];
  // What the keys and the batch bar act on: the ticked rows, else the one under the cursor.
  const chosen = (): Ext[] => (sel().length ? sel().map(byId).filter((r): r is Ext => !!r) : [visible()[cursor()]?.r].filter((r): r is Ext => !!r));
  const ask = (list: { r: Ext; act: Act }[]) => (list.length ? consent.set(list) : undefined);
  const offerInstall = (list: Ext[]) => ask(list.filter(canInstall).map((r) => ({ r, act: "install" as const })));
  const offerUpdate = (list: Ext[]) => ask(list.filter(canUpdate).map((r) => ({ r, act: "update" as const })));
  const askRemove = (list: Ext[]) => (list.filter(canRemove).length ? removing.set(list.filter(canRemove)) : undefined);
  const allow = (list: { r: Ext; act: Act }[]) => {
    consent.set(null);
    sel.set([]);
    actionFailed.set(null);
    run(list, load);
  };
  const removeNow = (purge: boolean) => {
    const list = removing() ?? [];
    removing.set(null);
    sel.set([]);
    run(list.map((r) => ({ r, act: "remove" as const, purge })), load);
  };
  // The Loaded switch writes `[extensions.<id>] enabled` in the home's config.toml; the last of a role asks first.
  const switched = signal(false);
  const setLoaded = (r: Ext, on: boolean) => {
    const role = on ? undefined : onlyFiller(all(), r);
    if (!role) return setLoadedNow(r, on);
    confirm({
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
  const toggleLoaded = (list: Ext[]) => list.filter(switchable).forEach((r) => setLoaded(r, !r.loaded));
  const tick = (id: string) => sel.update((s) => (s.includes(id) ? s.filter((x) => x !== id) : [...s, id]));
  const FILTERS: ExtFilter[] = ["all", "workspace", "agent", "installed", "updates"];
  const step = (by: number) => {
    filter.set(FILTERS[(FILTERS.indexOf(filter()) + by + FILTERS.length) % FILTERS.length]);
    cursor.set(0);
  };
  const move = (by: number) => cursor.update((i) => Math.max(0, Math.min(visible().length - 1, i + by)));
  const updatable = () => all().filter(canUpdate);
  // Esc closes the innermost: the details, then the selection, then the screen (a dialog's own Esc comes first); the
  // Frame's dialog takes Esc, and a terminal that kept the keys hands it to it too (`keptBehind`).
  const back = () => (detail() ? detail.set(null) : sel().length ? sel.set([]) : screen.set(null));
  // The list's keys (§01), bound while the search box is not typed in (`always`: the agent's terminal behind the
  // screen keeps the keyboard focus). That terminal keeps the arrows, Enter and Tab from the keymap: they come
  // through `takeKeys` instead.
  const KEYS: Record<string, () => void> = {
    tab: () => step(1),
    "shift+tab": () => step(-1),
    left: () => step(-1),
    right: () => step(1),
    up: () => move(-1),
    down: () => move(1),
    space: () => (visible()[cursor()] ? tick(visible()[cursor()].r.id) : undefined),
    enter: () => (visible()[cursor()] ? detail.set(visible()[cursor()].r.id) : undefined),
    i: () => offerInstall(chosen()),
    u: () => offerUpdate(chosen()),
    x: () => askRemove(chosen()),
    l: () => toggleLoaded(chosen()),
    "shift+u": () => offerUpdate(updatable()),
  };
  cleanup(takeKeys((k) => KEYS[k]?.()));
  const inSearch = signal(false);
  effect(() => {
    if (inSearch()) return;
    cleanup(keymap.bind(KEYS, { when: "always" }));
  });
  const count = (f: ExtFilter) => unique(grouped(all(), f)).length;
  const tab = (f: ExtFilter, title: string) => <Tab title={`${title}  ${count(f)}`} on={filter() === f} onPress={() => (filter.set(f), cursor.set(0))} />;
  const headSub = () => {
    const q = query().trim();
    if (q) return `${unique(visible()).length} of ${count("all")} match “${q}”`;
    if (filter() === "updates") {
      const n = count("updates");
      return `${n} extension${n === 1 ? " has" : "s have"} a newer version in the list`;
    }
    return HEADS[filter()][1];
  };
  // The footer's list line (§01, §11): where the list came from and how old it is.
  const listLine = () => {
    const m = meta();
    if (failed()) return { dot: palette.er, text: "list · none" };
    if (!m) return { dot: palette.d, text: rows() === null ? "list · loading" : "list · refreshing" };
    const name = (m.source ?? "").split(/[\\/]/).pop() || "extensions.json";
    const age = typeof m.age_secs === "number" ? (m.offline || m.failed ? ` · copy from ${ago(m.age_secs)}` : ` · updated ${ago(m.age_secs)}`) : "";
    return { dot: m.offline || m.failed ? palette.at : palette.ok, text: `list · ${name}${age}` };
  };
  const picked = () => chosen();
  const n = (f: (r: Ext) => boolean) => (sel().length ? picked().filter(f).length : 0);
  const shown = () => (detail() ? byId(detail()!) : undefined);
  const onlyBuiltins = () => filter() === "installed" && visible().length > 0 && visible().every(({ r }) => r.builtin);
  const foot = () => {
    const d = shown();
    if (d)
      return [
        <Button text="← All" kind="ghost" size="sm" onPress={() => detail.set(null)} />,
        <View style={{ flexGrow: 1 }} />,
        d.builtin && !d.dev ? <Muted style={{ fontSize: 12 }}>{`Updates with Orrery: ${d.current || d.version} ships with this Orrery`}</Muted> : null,
        <Loaded r={d} busy={busy() === d.id} load={(on) => setLoaded(d, on)} />,
        jobOf(d.id) ? (
          <Muted>{`⠋ ${progress()[d.id] !== undefined ? stepLabel(d.id) : "Working…"}`}</Muted>
        ) : canUpdate(d) ? (
          <Button text={updateLabel(d).replace("↑ ", "")} icon="arrow-up" kind="primary" size="sm" onPress={() => offerUpdate([d])} />
        ) : !d.installed ? (
          <Button text="Install" icon="download" kind="primary" size="sm" onPress={() => offerInstall([d])} />
        ) : null,
        !jobOf(d.id) && canRemove(d) ? <SmallIcon ghost icon="trash" label="Remove" tip={`Remove ${d.title}`} onPress={() => askRemove([d])} /> : null,
      ];
    if (sel().length)
      return [
          <Text style={{ fontWeight: "500", color: palette.ink }}>{`${sel().length} selected`}</Text>,
          <Muted style={{ flexGrow: 1, fontSize: fs.meta }}>Esc clears</Muted>,
          n(canRemove) ? <Button text={`Remove ${n(canRemove)}`} icon="trash" onPress={() => askRemove(picked())} /> : null,
          n(canUpdate) ? <Button text={`Update ${n(canUpdate)}`} icon="arrow-up" onPress={() => offerUpdate(picked())} /> : null,
          n(canInstall) ? <Button text={`Install ${n(canInstall)}`} icon="download" kind="primary" onPress={() => offerInstall(picked())} /> : null,
        ];
    return [
      <View style={{ width: 7, height: 7, borderRadius: 4, flexShrink: 0, backgroundColor: listLine().dot }} />,
      <Muted style={{ flexGrow: 1, fontSize: fs.meta }}>{listLine().text}</Muted>,
      <Button text="Refresh" icon="refresh" kind="ghost" onPress={load} />,
      filter() === "updates" && updatable().length ? (
        <Button text={`Update all ${updatable().length}`} icon="arrow-up" kind="primary" onPress={() => offerUpdate(updatable())} />
      ) : (
        <Button text="Done" icon="check" kind="primary" onPress={() => screen.set(null)} />
      ),
    ];
  };
  return (
    <View style={{ flexGrow: 1 }}>
      <Frame
        icon="extensions"
        title="Add-ons"
        sub="Extensions for your workspace and for Orrery's agent"
        nav={<NavItem icon="extensions" text="Extensions" on />}
        navFoot="via the harness · this machine"
        navFootTip="The desktop app asks the harness; it never installs an extension itself"
        height={600}
        head={shown() ? `${shown()!.title} ${shown()!.version}` : HEADS[filter()][0]}
        headSub={shown() ? shown()!.description : headSub()}
        foot={foot()}
        footTint={!shown() && sel().length > 0}
        onClose={back}
      >
        {shown() ? (
          <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
            <Details r={shown()!} />
          </Scroll>
        ) : (
          <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, gap: 8 }}>
            <Tabs>
              {tab("all", "All")}
              {tab("workspace", "Workspace")}
              {tab("agent", "Orrery agent")}
              {tab("installed", "Installed")}
              {tab("updates", "Updates")}
            </Tabs>
            <View style={{ flexShrink: 0 }}>
              <Field value={query()} onChange={({ value }: any) => (query.set(value), cursor.set(0))} placeholder="Search extensions…" accessibilityLabel="Search extensions" onFocus={() => inSearch.set(true)} onBlur={() => inSearch.set(false)} style={{ paddingLeft: 32 }} />
              <View style={{ position: "absolute", left: 10, top: 7.5 }}>
                <Icon name="search" size={13} tone="d" />
              </View>
            </View>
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
                <Notice kind="er" text={`No list yet: ${failed()}`} />
                <View style={{ flexDirection: "row", alignItems: "center", gap: 8 }}>
                  <Muted style={{ flexGrow: 1, flexBasis: 0 }}>{"Installed extensions keep working. Installing from a source works without it: orrery install github:<owner>/<repo>, or a folder: orrery install ./my-extension"}</Muted>
                  <Button text="Try again" kind="primary" onPress={load} />
                </View>
              </View>
            ) : meta()?.failed ? (
              <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexShrink: 0 }}>
                <View style={{ flexGrow: 1, flexBasis: 0 }}>
                  <Notice
                    kind="at"
                    text={`The list did not refresh: ${meta()!.failed}. Showing the copy${typeof meta()!.age_secs === "number" ? ` from ${ago(meta()!.age_secs!)}` : " kept"}; versions may be old.`}
                  />
                </View>
                <Button text="Try again" onPress={load} />
              </View>
            ) : null}
            {actionFailed() ? <Notice kind="er" text={actionFailed()!} /> : null}
            {rows() === null ? (
              <View style={{ padding: 12 }}><Loading text="Loading the list…" /></View>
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
                        <View style={{ flexDirection: "row", alignItems: "center", gap: 8, paddingVertical: 7, paddingHorizontal: 12, backgroundColor: ds.panel, borderBottomWidth: 1, borderColor: ds.hair }}>
                          <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d2 }}>{GROUP[item().group][0]}</Text>
                          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontSize: 12, color: palette.d }}>{GROUP[item().group][1]}</Text>
                        </View>
                      ) : null}
                      <ExtRow
                        r={item().r}
                        cur={cursor() === i()}
                        ticked={sel().includes(item().r.id)}
                        busy={busy() === item().r.id}
                        job={jobOf(item().r.id)?.state}
                        open={() => (cursor.set(i()), detail.set(item().r.id))}
                        tick={() => (cursor.set(i()), tick(item().r.id))}
                        offer={() => (item().r.installed ? offerUpdate([item().r]) : offerInstall([item().r]))}
                        remove={() => askRemove([item().r])}
                        load={(on) => setLoaded(item().r, on)}
                      />
                    </View>
                  )}
                </Each>
              </Scroll>
            )}
            {filter() === "updates" && visible().length ? <Muted style={{ flexShrink: 0, fontSize: fs.meta }}>Built-ins are not here: they update with Orrery.</Muted> : null}
            {onlyBuiltins() ? <Muted style={{ flexShrink: 0, fontSize: fs.meta }}>{"Only what comes with Orrery. Filter All, or orrery install <source>."}</Muted> : null}
            {switched() ? (
              <Muted style={{ flexShrink: 0, fontSize: fs.meta }}>
                Saved in your config.toml. Orrery agents drop a turned-off extension's tools within seconds and load one turned on when they start; this app's views and panes follow at once; other agents are not changed.
              </Muted>
            ) : null}
          </View>
        )}
      </Frame>
      {consent() ? <Consent list={consent()!} cancel={() => consent.set(null)} allow={allow} /> : null}
      {removing() ? <Remove list={removing()!} cancel={() => removing.set(null)} remove={removeNow} /> : null}
      {progressShown() ? <Progress /> : null}
    </View>
  );
}

/** A role's card (`.role`): its mark and name, what fills it; missing: amber, the command, and a press lists the candidates. */
function RoleCard(p: { role: Role; onPress?: () => void }) {
  const r = p.role;
  const miss = !r.by;
  const sub = miss ? `orrery install <${r.kind}>` : r.fills.length > 1 ? `${r.fills.length} installed` : "";
  return (
    <View focusVisibleStyle={focusRing()}
      onPress={p.onPress}
      tooltip={tip(miss ? `Nothing fills ${r.title}: show the extensions that would` : undefined)}
      style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2, paddingVertical: 6, paddingHorizontal: 10, borderWidth: 1, borderRadius: 8, borderColor: miss ? palette.at + "6b" : ds.hair, backgroundColor: miss ? palette.at + "1f" : undefined, cursor: miss ? "pointer" : "default" }}
    >
      <View style={{ flexDirection: "row", alignItems: "center", gap: 5 }}>
        <Text style={{ fontSize: fs.badge, color: miss ? palette.at : palette.ok }}>{miss ? "✗" : "●"}</Text>
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: fs.badge, color: palette.d }}>{r.title}</Text>
      </View>
      <Text style={{ numberOfLines: 1, fontSize: fs.meta, fontWeight: "500", color: miss ? palette.at : palette.ink }}>{r.by ?? "missing"}</Text>
      {sub ? <Text style={{ numberOfLines: 1, fontFamily: ds.mono, fontSize: 11, color: palette.d2 }}>{sub}</Text> : null}
    </View>
  );
}

/**
 * A row (`.xr`): its box, marker, title (version), its badges and action; then its kinds, author and description. The
 * cursor's row has the accent bar at its left; a ticked one is tinted; a press opens the details.
 */
function ExtRow(p: {
  r: Ext;
  cur: boolean;
  ticked: boolean;
  busy: boolean;
  job?: "waiting" | "running" | "done" | "failed";
  open: () => void;
  tick: () => void;
  offer: () => void;
  remove: () => void;
  load: (on: boolean) => void;
}) {
  const r = p.r;
  const working = p.job === "running" || p.job === "waiting";
  // A running one shows a spinner in place of its marker (§05).
  const mark = working ? ["⠋", palette.ac] : r.update ? ["↑", palette.ac] : r.installed ? ["●", palette.ok] : ["○", palette.d];
  // The board's second line: kinds · by author · description; the groups when the list names no kind.
  const what = r.kinds.length ? r.kinds.join(", ") : [r.workspace ? "Workspace" : "", r.agent ? "Orrery agent" : "", r.adds].filter(Boolean).join(" · ");
  const kinds = [what, r.author ? `by ${r.author}` : ""].filter(Boolean).join(" · ");
  // Turned off in config: dimmed, and said in words, never by colour alone.
  const off = r.installed && r.loaded === false;
  return (
    <View focusVisibleStyle={focusRing()}
      accessibilityLabel={`Extension ${r.title}`}
      accessibilityState={{ selected: p.ticked }}
      onPress={p.open}
      hoverStyle={{ backgroundColor: palette.chip }}
      style={{
        minHeight: 48,
        flexDirection: "row",
        alignItems: "center",
        gap: 10,
        paddingRight: 10,
        paddingLeft: 8,
        paddingVertical: 6,
        borderBottomWidth: 1,
        borderLeftWidth: 2,
        borderColor: ds.hair,
        borderLeftColor: p.cur ? ds.ind : "transparent",
        backgroundColor: p.ticked ? palette.sel : undefined,
        cursor: "pointer",
      }}
    >
      <Check checked={p.ticked} name={`Select ${r.title}`} onChange={p.tick} />
      <Text style={{ width: 14, textAlign: "center", fontFamily: ds.mono, fontSize: 13, fontWeight: "600", color: mark[1], opacity: off ? 0.55 : 1 }}>{mark[0]}</Text>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, gap: 2, opacity: off ? 0.55 : 1 }}>
        <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
          {/* `.xr-n`: the badges never shrink; the version is cut first, then the title. */}
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 40, fontSize: 13, fontWeight: "500", color: palette.ink }}>{r.title}</Text>
          {r.version ? <Text style={{ numberOfLines: 1, flexShrink: 100, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{`(${r.update && r.current ? r.current : r.version})`}</Text> : null}
          {r.dev ? <View style={{ flexShrink: 0 }}><Badge text="dev" tint="at" /></View> : null}
          {r.builtin ? <View style={{ flexShrink: 0 }}><Badge text="Comes with Orrery" tint="ac" /></View> : null}
        </View>
        <Text style={{ numberOfLines: 1, fontSize: 12, color: palette.d }}>{kinds ? `${kinds} · ${r.description}` : r.description}</Text>
      </View>
      {/* `.xr-a`: the switch, then the act; an act is an icon (its name in the tooltip and for a screen reader). */}
      <View style={{ flexDirection: "row", alignItems: "center", gap: 6, flexShrink: 0 }}>
        <Loaded r={r} busy={p.busy} load={p.load} />
        {p.job === "waiting" ? (
          <Muted>waiting</Muted>
        ) : p.job === "running" ? (
          <Muted>{progress()[r.id] !== undefined ? `⠋ ${stepLabel(r.id)}` : "⠋ Working…"}</Muted>
        ) : p.busy ? (
          <Muted>⠋ Working…</Muted>
        ) : r.update && (!r.builtin || r.dev) ? (
          [
            <Text style={{ fontFamily: ds.mono, fontSize: 12, fontWeight: "500", color: palette.ac }}>{r.version === r.current ? "↑ newer build" : `↑ ${r.version}`}</Text>,
            <SmallIcon icon="arrow-up" label="Update" tip={updateLabel(r).replace("↑ ", "")} onPress={p.offer} />,
          ]
        ) : r.installed ? (
          [<Badge text="✓ installed" tint="ok" />, r.dev || r.builtin ? null : <SmallIcon ghost icon="trash" label="Remove" tip={`Remove ${r.title}`} onPress={p.remove} />]
        ) : (
          <SmallIcon icon="download" label="Install" tip={`Install ${r.title} ${r.version}`} onPress={p.offer} />
        )}
      </View>
    </View>
  );
}

/** The Loaded switch where it can be turned off (found by `Load <title>`), else the badge; nothing when not installed. */
function Loaded(p: { r: Ext; busy: boolean; load: (on: boolean) => void }) {
  const r = p.r;
  return switchable(r) ? (
    <View accessibilityLabel={`Load ${r.title}`}>
      <OnOff on={!!r.loaded} label={r.loaded ? "Loaded" : "Unloaded"} disabled={p.busy} onChange={p.load} />
    </View>
  ) : r.installed && r.loaded !== null ? (
    <Badge text={r.loaded ? "Loaded" : "Unloaded"} tint={r.loaded ? "ok" : "d"} />
  ) : null;
}
