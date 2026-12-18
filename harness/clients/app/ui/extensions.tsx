// The extensions screen (decision 0144, design: extensions, extension-consent,
// extensions-installed): one list in two groups with their fixed sentences,
// and the consent to an install drawn by the app, never by the extension.
import { cleanup, keymap, signal, Text, View, type Signal } from "nsh";
import { call, explain } from "./orrery.js";
import { C, CH, CW, clip, cols, mono, screen, say } from "./state.js";
import { Buttons, Gap, Panel } from "./panels.js";
import { Badge, Button, Kbd, Loading, clamp, desktop } from "./sdk/ui.js";

/** Decision 0144 §2, word for word. */
export const WORKSPACE = "Works with every agent";
export const AGENT = "Only for Orrery's own agent. Does nothing for the other agents in your tabs.";

export interface Row {
  id: string;
  title: string;
  description: string;
  version: string;
  workspace: boolean;
  agent: boolean;
  installed: boolean;
  update: boolean;
  dev: boolean;
  adds: string;
  requires: { aspect: string; scope: unknown }[];
  /** The installed version (`version` is the list's newer one when there is an update). */
  current: string;
  /** What it is, as the list spells it (`tools`, `provider`, `session-store`…); empty when the list does not say. */
  kinds: string[];
  /** The list's search words. */
  keywords: string[];
  author: string;
  /** `YYYY-MM-DD` the list gives, else "". */
  updated: string;
  added: string;
  /** Installed and not turned off (`[extensions.<id>] enabled = false`); `null` when the list does not say. */
  loaded: boolean | null;
  /** Comes with Orrery: updated and removed with Orrery only. */
  builtin: boolean;
  /** Its folder, when installed and scanned (the remove dialog names it); else "". */
  dir: string;
  /** How it runs (`node`, `wasm`, `native`…), when installed; else "". */
  runtime: string;
  /** What `orrery install` takes for it (`github:owner/repo`), when listed; else "". */
  source: string;
  /** The npm package the list names for it, else "": `orrery install npm:<it>`. */
  npm: string;
  /** The `[requires]` keys the list says it asks for (`net`, `spawn`), when `requires` is not known. */
  capabilities: string[];
}

function kinds(k: any): { workspace: boolean; agent: boolean } {
  if (Array.isArray(k)) return { workspace: k.includes("workspace"), agent: k.includes("agent") };
  return { workspace: !!k?.workspace, agent: !!k?.agent };
}

function fromInstalled(e: any): Row {
  const k = kinds(e.kinds);
  const adds = e.views?.length ? "view" : e.launchers?.length ? "agent" : k.agent ? "agent tools" : "";
  return { ...k, id: e.id, title: e.title, description: e.description, version: e.version, installed: true, update: false, dev: e.dev, adds, requires: e.requires ?? [], current: e.version, kinds: [], keywords: [], author: "", updated: "", added: "", loaded: null, builtin: false, dir: e.dir ?? "", runtime: e.runtime ?? "", source: "", npm: "", capabilities: [] };
}

function fromList(e: any): Row {
  // A `browse` row's groups are `groups` (decision 0150 §2); its `kinds` are words like "tools".
  const k = kinds(e.groups);
  return {
    ...k,
    id: e.id,
    title: e.name || e.id,
    description: e.description ?? "",
    version: e.update ?? e.version ?? "",
    installed: !!e.installed,
    update: !!e.update,
    dev: false,
    adds: k.workspace ? "view" : k.agent ? "agent tools" : "",
    requires: e.requires ?? [],
    current: e.version ?? "",
    kinds: Array.isArray(e.kinds) ? e.kinds.map(String) : [],
    keywords: Array.isArray(e.keywords) ? e.keywords.map(String) : [],
    author: e.author ?? "",
    updated: e.updated ?? "",
    added: e.added ?? "",
    loaded: e.installed && typeof e.loaded === "boolean" ? e.loaded : null,
    builtin: !!e.builtin,
    dir: "",
    runtime: "",
    source: e.source ?? "",
    npm: e.npm ?? "",
    capabilities: Array.isArray(e.capabilities) ? e.capabilities.map(String) : [],
  };
}

/** What only the list knows of an installed extension, put on its row: kinds, dates, author, loaded, built in. */
function withListed(r: Row, l: Row | undefined): Row {
  if (!l) return r;
  const { kinds, keywords, author, updated, added, loaded, builtin, source, npm, capabilities } = l;
  return { ...r, kinds, keywords, author, updated, added, loaded, builtin, source, npm, capabilities, ...(l.update ? { update: true, version: l.version } : {}) };
}

/** Every kind the rows name, A–Z: the Kind pick's choices. */
export function kindsOf(rows: Row[]): string[] {
  return [...new Set(rows.flatMap((r) => r.kinds))].sort();
}
/** Every search word the rows name, A–Z: the Tag pick's choices (none when the list gives none). */
export function tagsOf(rows: Row[]): string[] {
  return [...new Set(rows.flatMap((r) => r.keywords))].sort();
}

/** A role an agent needs (`browse.rs` `roles`): its kind, its words, and the extensions installed and not turned off that fill it. */
export interface Role {
  kind: "session-store" | "provider" | "client";
  title: string;
  fills: Row[];
  /** What fills it: the first filler's id (as the board names it), or the app itself for `client`; null when nothing does. */
  by: string | null;
}
/** The required roles and what fills each; this app is always a client. */
export function rolesOf(rows: Row[]): Role[] {
  return (["session-store", "provider", "client"] as const).map((kind) => {
    const fills = rows.filter((r) => r.installed && r.loaded !== false && r.kinds.includes(kind));
    const by = kind === "client" ? "this app" : (fills[0]?.id ?? null);
    return { kind, title: kind.replace("-", " "), fills, by };
  });
}

/** What stays on whatever the switch says (the host refuses it too, `enabled.rs`): the terminal client. */
export const STAYS_ON = ["ratatui"];
/** Whether a row gets the Loaded switch: installed, its state known, and not one that stays on. */
export function switchable(r: Row): boolean {
  return r.installed && r.loaded !== null && !STAYS_ON.includes(r.id);
}
/** The role `r` alone fills (session store or provider): turning it off leaves that role missing. */
export function onlyFiller(rows: Row[], r: Row): Role | undefined {
  return rolesOf(rows).find((role) => role.kind !== "client" && role.fills.length === 1 && role.fills[0].id === r.id);
}

export type ExtSort ="installed" | "name" | "updated" | "added";
/** The rows in `by`'s order: installed first (then A–Z), A–Z, or the newest `updated` / `added` first, undated last. */
export function sortRows(rows: Row[], by: ExtSort): Row[] {
  const name = (a: Row, b: Row) => a.title.localeCompare(b.title);
  const date = (k: "updated" | "added") => (a: Row, b: Row) => (b[k] || "").localeCompare(a[k] || "") || name(a, b);
  const cmp = by === "name" ? name : by === "updated" ? date("updated") : by === "added" ? date("added") : (a: Row, b: Row) => Number(b.installed) - Number(a.installed) || name(a, b);
  return [...rows].sort(cmp);
}

/** An update's button: a linked folder's newer build keeps its version, so it does not say "to" the same one. */
export function updateLabel(r: Row): string {
  return r.version === r.current ? "↑ Update (newer build)" : `↑ Update to ${r.version}`;
}

/** What `[requires]` lets an extension do, `[verb, what]` a line (also the consent asked again): `spawn = ["git"]` -> `run`, `git`. */
export function asksLines(requires: { aspect: string; scope: unknown }[]): [string, string][] {
  return requires.flatMap(({ aspect, scope }): [string, string][] => {
    // `ui = ["links"]` opens the browser, `ui = ["run:<name>"]` runs another extension's command: each its own
    // line, in words, as `orrery install` says it.
    if (aspect === "ui" && Array.isArray(scope)) {
      const said = (s: unknown): [string, string] | null =>
        s === "links"
          ? ["open", "web and mail links in your browser or mail app"]
          : typeof s === "string" && s.startsWith("run:")
            ? ["run", `${s.slice(4)}, a command of another extension`]
            : null;
      const lines = scope.map(said).filter((l): l is [string, string] => l !== null);
      const rest = scope.filter((s) => said(s) === null);
      if (lines.length) return rest.length ? [["ui", rest.map(String).join(", ")], ...lines] : lines;
    }
    // `read = ["processes"]` is no path (decision 0160 §9): said in words, as `orrery install` says it.
    const name = (s: unknown) => (aspect === "read" && s === "processes" ? "the list of Orrery's processes" : String(s));
    const what = scope === true ? "anything" : Array.isArray(scope) ? scope.map(name).join(", ") : String(scope);
    const verb = aspect === "spawn" ? "run" : aspect === "read" ? "read" : aspect === "write" ? "write" : aspect === "net" ? "reach" : aspect;
    return [[verb, what]];
  });
}

/** Where the list came from (`ext browse --json`'s `list`): its address, its age, and why it did not refresh. */
export interface ListMeta {
  source?: string;
  age_secs?: number | null;
  offline?: boolean;
  failed?: string | null;
}

/**
 * The installed list at once, then the published list merged in (its updates too); `failed` says why the list could not be
 * read; `meta` (optional) is `null` while the list is read, then where it came from.
 */
export function loadExtensions(rows: Signal<Row[] | null>, failed: Signal<string | null>, meta?: Signal<ListMeta | null>) {
  failed.set(null);
  meta?.set(null);
  call<any>("extensions").then((own) => {
    const mine: Row[] = (own.installed ?? []).map(fromInstalled);
    rows.set(mine);
    call<any>("browse").then(
      (list) => {
        const listed: Row[] = (Array.isArray(list) ? list : list?.extensions ?? list?.rows ?? []).map(fromList);
        meta?.set(Array.isArray(list) ? {} : (list?.list ?? {}));
        const ids = new Set(mine.map((r) => r.id));
        const byId = new Map(listed.map((r) => [r.id, r]));
        // Only the list knows of a newer version, the kinds and dates: an installed row takes them from there.
        const withUpdates = mine.map((r) => withListed(r, byId.get(r.id)));
        rows.set([...withUpdates, ...listed.filter((r) => !ids.has(r.id))]);
      },
      (e) => failed.set(explain(e)),
    );
  }, (e) => failed.set(explain(e)));
}

export type ExtFilter = "all" | "workspace" | "agent" | "installed" | "updates";
/** The rows `f` keeps, under their group (an extension in both groups is listed in each). */
export function grouped(all: Row[], f: ExtFilter): { r: Row; group: "workspace" | "agent" | "other" }[] {
  const keep = all.filter((r) => (f === "installed" ? r.installed : f === "updates" ? r.update : f === "workspace" ? r.workspace : f === "agent" ? r.agent : true));
  // A group's own filter shows that group alone: an extension in both was listed twice under either.
  return [
    ...(f === "agent" ? [] : keep.filter((r) => r.workspace).map((r) => ({ r, group: "workspace" as const }))),
    ...(f === "workspace" ? [] : keep.filter((r) => r.agent).map((r) => ({ r, group: "agent" as const }))),
    // An old list without `groups` (decision 0150 §3).
    ...keep.filter((r) => !r.workspace && !r.agent).map((r) => ({ r, group: "other" as const })),
  ];
}

export function Extensions() {
  const rows = signal<Row[] | null>(null);
  const failed = signal<string | null>(null);
  const filter = signal<"all" | "workspace" | "agent" | "installed">("all");
  const pick = signal(0);
  const consent = signal<Row | null>(null);
  const busy = signal(false);
  const load = () => loadExtensions(rows, failed);
  load();
  const visible = () => grouped(rows() ?? [], filter());
  const FILTERS = ["all", "workspace", "agent", "installed"] as const;
  const step = (by: number) => {
    filter.set(FILTERS[(FILTERS.indexOf(filter()) + by + FILTERS.length) % FILTERS.length]);
    pick.set(0);
  };
  const offer = (r: Row | undefined) => {
    if (r && (!r.installed || r.update)) consent.set(r);
  };
  const install = (r: Row) => {
    busy.set(true);
    call("install", { id: r.id }).then(
      () => {
        busy.set(false);
        consent.set(null);
        say(`✓ ${r.title} installed.`);
        load();
      },
      (e) => {
        busy.set(false);
        failed.set(explain(e));
      },
    );
  };
  const stop = keymap.bind(
    {
      up: () => pick.update((i) => Math.max(0, i - 1)),
      down: () => pick.update((i) => Math.min(visible().length - 1, i + 1)),
      i: () => offer(visible()[pick()]?.r),
      // The filter tabs' keys, as ratatui's list (decision 0146 §3).
      tab: () => step(1),
      "shift+tab": () => step(-1),
      enter: () => (consent() ? install(consent()!) : undefined),
      r: load,
      escape: () => (consent() ? consent.set(null) : screen.set(null)),
    },
    { when: "notEditing" },
  );
  cleanup(stop);
  const w = () => cols();
  // The filter shown is tinted (`.sel`); without colour it is bold.
  const tab = (id: "all" | "workspace" | "agent" | "installed", text: string) => (
    <View style={{ height: CH, flexDirection: "row" }}>
      <Text
        onPress={() => filter.set(id)}
        style={{ fontWeight: filter() === id ? "700" : "400", color: filter() === id ? undefined : C.d, backgroundColor: filter() === id ? C.sel : undefined }}
      >
        {` ${text} `}
      </Text>
      <Gap />
    </View>
  );
  const groupLine = (name: string, sentence: string) => (
    <View style={{ height: CH, flexDirection: "row" }}>
      <Text> </Text>
      <Kbd k={name} />
      <Text style={{ ...clamp(1), color: C.d }}>{`  ${sentence}`}</Text>
    </View>
  );
  const installedCount =() => (rows() ?? []).filter((r) => r.installed).length;
  const updates = () => (rows() ?? []).filter((r) => r.update).length;
  return (
    <View style={{ flexGrow: 1 }}>
      <View style={{ height: CH, flexDirection: "row" }}>
        <Text style={{ fontWeight: "700" }}>{" Extensions    "}</Text>
        {tab("all", "All")}
        {tab("workspace", "Workspace")}
        {tab("agent", "Orrery agent")}
        {tab("installed", `Installed ${installedCount()}`)}
        <Text style={{ color: C.d }}>{` Updates ${updates()} `}</Text>
      </View>
      <Text style={{ color: C.dd }}>{"─".repeat(w())}</Text>
      {consent() ? (
        <Panel title={`Install ${consent()!.title} ${consent()!.version}`} hint="esc" width={70}>
          {/* Every group it is in, each with its fixed sentence (decisions 0144 §2, 0149 §2). */}
          {consent()!.workspace ? groupLine("Workspace", WORKSPACE) : null}
          {consent()!.agent ? groupLine("Orrery agent", AGENT) : null}
          <Text style={{ color: C.d }}> It will be able to</Text>
          {asksLines(consent()!.requires).length ? (
            <Each of={asksLines(consent()!.requires)}>
              {(line: () => [string, string]) => (
                <View style={{ height: CH, flexDirection: "row" }}>
                  <Text> </Text>
                  <Badge text={line()[0]} fg={C.at} bg={C.bgAtP} />
                  <Text style={{ ...clamp(1) }}>{`  ${line()[1]}`}</Text>
                </View>
              )}
            </Each>
          ) : (
            <Text style={{ color: C.d }}>  what its orrery.toml asks for, listed again by the install</Text>
          )}
          <Text style={{ color: C.d }}> It cannot use anything else it did not ask for.</Text>
          {consent()!.workspace ? <Text> It adds a view beside your agents.</Text> : null}
          {failed() ? <Text style={{ ...clamp(3), color: C.er }}>{` ✗ ${failed()}`}</Text> : null}
          <Buttons>
            <Button text="Cancel" onPress={() => consent.set(null)} />
            <Gap />
            <Button text={busy() ? "Installing…" : "Allow and install"} kind="primary" onPress={() => install(consent()!)} />
            <Gap />
          </Buttons>
        </Panel>
      ) : rows() === null ? (
        // The desktop's one loading piece (UX C20); the terminal keeps its line (its snapshots).
        desktop ? <Loading text="Loading the list…" /> : <View style={{ height: CH, flexDirection: "row" }}>
          <Text style={{ color: C.ac }}>   ⠋ </Text>
          <Text style={{ color: C.d }}>Loading the list…</Text>
        </View>
      ) : (
        <View>
          {failed() ? (
            <View>
              <View style={{ height: CH, flexDirection: "row" }}>
                <Text>   </Text>
                <Badge text="✗ Could not reach the extensions list" fg={C.er} bg={C.bgEr} />
              </View>
              <Text style={{ ...clamp(2), color: C.d }}>{`   ${clip(failed()!, w() * 2 - 6)}`}</Text>
              <View style={{ height: CH, flexDirection: "row" }}>
                <Text style={{ color: C.d }}>   Installed extensions keep working. To install one from a folder:  </Text>
                <Text style={{ color: C.ac, backgroundColor: C.chip }}>orrery install ./my-extension</Text>
              </View>
              <View style={{ height: CH, flexDirection: "row" }}>
                <Text>   </Text>
                <Button text="Try again" kind="primary" onPress={load} />
              </View>
            </View>
          ) : null}
          <Each of={visible()}>
            {(item: () => { r: Row; group: "workspace" | "agent" | "other" }, i: () => number) => {
              const on = () => pick() === i();
              const r = () => item().r;
              const room = () => Math.max(10, w() - 50);
              return (
                <View>
                  {i() === 0 || visible()[i() - 1].group !== item().group ? (
                    <View style={{ height: CH, flexDirection: "row" }}>
                      <Text style={{ fontWeight: "700" }}>{item().group === "workspace" ? "   WORKSPACE" : item().group === "agent" ? "   ORRERY AGENT" : "   OTHER"}</Text>
                      <Text style={{ ...clamp(1), color: C.d }}>{`   ${item().group === "workspace" ? WORKSPACE : item().group === "agent" ? AGENT : ""}`}</Text>
                    </View>
                  ) : null}
                  <View style={{ height: CH, flexDirection: "row", width: w() * CW, backgroundColor: on() ? C.sel : undefined }}>
                    <Text onPress={() => pick.set(i())} style={{ color: C.ac }}>
                      {on() ? " ▌ " : "   "}
                    </Text>
                    <Text onPress={() => pick.set(i())} style={{ ...clamp(1), fontWeight: mono && !on() ? "400" : "700" }}>
                      {clip(r().title, 19).padEnd(20)}
                    </Text>
                    <Text style={{ ...clamp(1), flexGrow: 1, color: C.d2 }}>
                      {clip(r().description, room())}
                    </Text>
                    {r().dev ? <Text style={{ color: C.d }}>dev  </Text> : null}
                    {r().adds ? <Kbd k={r().adds} /> : null}
                    <Text>  </Text>
                    {r().installed && !r().update ? (
                      <Text style={{ color: C.d }}>installed</Text>
                    ) : (
                      <Button
                        text={r().update ? "Update" : "Install"}
                        kind={on() ? "primary" : "secondary"}
                        onPress={() => {
                          pick.set(i());
                          offer(r());
                        }}
                      />
                    )}
                    <Gap />
                  </View>
                </View>
              );
            }}
          </Each>
        </View>
      )}
    </View>
  );
}
