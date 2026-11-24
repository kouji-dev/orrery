// The extensions screen (decision 0144, design: extensions, extension-consent,
// extensions-installed): one list in two groups with their fixed sentences,
// and the consent to an install drawn by the app, never by the extension.
import { cleanup, keymap, signal, Text, View } from "nsh";
import { call, explain } from "./orrery.js";
import { C, CH, CW, clip, cols, mono, screen, say } from "./state.js";
import { Buttons, Gap, Panel } from "./panels.js";
import { Badge, Button, Kbd } from "./sdk/ui.js";

/** Decision 0144 §2, word for word. */
const WORKSPACE = "Works with every agent";
const AGENT = "Only for Orrery's own agent. Does nothing for the other agents in your tabs.";

interface Row {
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
}

function kinds(k: any): { workspace: boolean; agent: boolean } {
  if (Array.isArray(k)) return { workspace: k.includes("workspace"), agent: k.includes("agent") };
  return { workspace: !!k?.workspace, agent: !!k?.agent };
}

function fromInstalled(e: any): Row {
  const k = kinds(e.kinds);
  const adds = e.views?.length ? "view" : e.launchers?.length ? "agent" : k.agent ? "agent tools" : "";
  return { ...k, id: e.id, title: e.title, description: e.description, version: e.version, installed: true, update: false, dev: e.dev, adds, requires: e.requires ?? [] };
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
  };
}

/** What `[requires]` lets an extension do, `[verb, what]` a line (also the consent asked again): `spawn = ["git"]` -> `run`, `git`. */
export function asksLines(requires: { aspect: string; scope: unknown }[]): [string, string][] {
  return requires.map(({ aspect, scope }) => {
    // `read = ["processes"]` is no path (decision 0160 §9): said in words, as `orrery install` says it.
    const name = (s: unknown) => (aspect === "read" && s === "processes" ? "the list of Orrery's processes" : String(s));
    const what = scope === true ? "anything" : Array.isArray(scope) ? scope.map(name).join(", ") : String(scope);
    const verb = aspect === "spawn" ? "run" : aspect === "read" ? "read" : aspect === "write" ? "write" : aspect === "net" ? "reach" : aspect;
    return [verb, what];
  });
}

export function Extensions() {
  const rows = signal<Row[] | null>(null);
  const failed = signal<string | null>(null);
  const filter = signal<"all" | "workspace" | "agent" | "installed">("all");
  const pick = signal(0);
  const consent = signal<Row | null>(null);
  const busy = signal(false);
  const load = () => {
    failed.set(null);
    call<any>("extensions").then((own) => {
      const mine: Row[] = (own.installed ?? []).map(fromInstalled);
      rows.set(mine);
      call<any>("browse").then(
        (list) => {
          const listed: Row[] = (Array.isArray(list) ? list : list?.extensions ?? list?.rows ?? []).map(fromList);
          const ids = new Set(mine.map((r) => r.id));
          const byId = new Map(listed.map((r) => [r.id, r]));
          // Only the list knows of a newer version: an installed row takes it from there.
          const withUpdates = mine.map((r) => (byId.get(r.id)?.update ? { ...r, update: true, version: byId.get(r.id)!.version } : r));
          rows.set([...withUpdates, ...listed.filter((r) => !ids.has(r.id))]);
        },
        (e) => failed.set(explain(e)),
      );
    }, (e) => failed.set(explain(e)));
  };
  load();
  const visible = () => {
    const all = rows() ?? [];
    const f = filter();
    const keep = all.filter((r) => (f === "installed" ? r.installed : f === "workspace" ? r.workspace : f === "agent" ? r.agent : true));
    // A group's own filter shows that group alone: an extension in both was listed twice under either.
    return [
      ...(f === "agent" ? [] : keep.filter((r) => r.workspace).map((r) => ({ r, group: "workspace" as const }))),
      ...(f === "workspace" ? [] : keep.filter((r) => r.agent).map((r) => ({ r, group: "agent" as const }))),
      // An old list without `groups` (decision 0150 §3).
      ...keep.filter((r) => !r.workspace && !r.agent).map((r) => ({ r, group: "other" as const })),
    ];
  };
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
      <Text numberOfLines={1} style={{ color: C.d }}>{`  ${sentence}`}</Text>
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
                  <Text numberOfLines={1}>{`  ${line()[1]}`}</Text>
                </View>
              )}
            </Each>
          ) : (
            <Text style={{ color: C.d }}>  what its orrery.toml asks for, listed again by the install</Text>
          )}
          <Text style={{ color: C.d }}> It cannot use anything else it did not ask for.</Text>
          {consent()!.workspace ? <Text> It adds a view beside your agents.</Text> : null}
          {failed() ? <Text numberOfLines={3} style={{ color: C.er }}>{` ✗ ${failed()}`}</Text> : null}
          <Buttons>
            <Button text="Cancel" onPress={() => consent.set(null)} />
            <Gap />
            <Button text={busy() ? "Installing…" : "Allow and install"} kind="primary" onPress={() => install(consent()!)} />
            <Gap />
          </Buttons>
        </Panel>
      ) : rows() === null ? (
        <View style={{ height: CH, flexDirection: "row" }}>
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
              <Text numberOfLines={2} style={{ color: C.d }}>{`   ${clip(failed()!, w() * 2 - 6)}`}</Text>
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
                      <Text numberOfLines={1} style={{ color: C.d }}>{`   ${item().group === "workspace" ? WORKSPACE : item().group === "agent" ? AGENT : ""}`}</Text>
                    </View>
                  ) : null}
                  <View style={{ height: CH, flexDirection: "row", width: w() * CW, backgroundColor: on() ? C.sel : undefined }}>
                    <Text onPress={() => pick.set(i())} style={{ color: C.ac }}>
                      {on() ? " ▌ " : "   "}
                    </Text>
                    <Text onPress={() => pick.set(i())} numberOfLines={1} style={{ fontWeight: mono && !on() ? "400" : "700" }}>
                      {clip(r().title, 19).padEnd(20)}
                    </Text>
                    <Text numberOfLines={1} style={{ flexGrow: 1, color: C.d2 }}>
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
