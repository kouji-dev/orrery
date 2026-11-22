// The extensions screen (decision 0144, design: extensions, extension-consent,
// extensions-installed): one list in two groups with their fixed sentences,
// and the consent to an install drawn by the app, never by the extension.
import { cleanup, keymap, signal, Text, View } from "nsh";
import { call, explain } from "./orrery.js";
import { CH, clip, cols, label, mono, screen, say, spread } from "./state.js";
import { Panel } from "./panels.js";

const muted = mono ? undefined : "#8b949e";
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
  const k = kinds(e.kinds);
  return {
    ...k,
    id: e.id ?? e.name,
    title: e.title ?? e.name ?? e.id,
    description: e.description ?? "",
    version: e.version ?? e.latest ?? "",
    installed: e.state === "installed" || e.installed === true,
    update: e.state === "update",
    dev: false,
    adds: k.workspace ? "view" : "agent tools",
    requires: e.requires ?? [],
  };
}

/** `spawn = ["git"]` -> `run    git`. */
function asks(r: Row): string[] {
  return asksLines(r.requires);
}

/** What `[requires]` lets an extension do, a line each (also the consent asked again). */
export function asksLines(requires: { aspect: string; scope: unknown }[]): string[] {
  return requires.map(({ aspect, scope }) => {
    const what = scope === true ? "anything" : Array.isArray(scope) ? scope.join(", ") : String(scope);
    const verb = aspect === "spawn" ? "run" : aspect === "read" ? "read" : aspect === "write" ? "write" : aspect === "net" ? "reach" : aspect;
    return `  ${verb.padEnd(6)} ${what}`;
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
          rows.set([...mine, ...listed.filter((r) => !ids.has(r.id))]);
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
    return [
      ...keep.filter((r) => r.workspace).map((r) => ({ r, group: "workspace" as const })),
      ...keep.filter((r) => r.agent).map((r) => ({ r, group: "agent" as const })),
    ];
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
      i: () => {
        const r = visible()[pick()]?.r;
        if (r && !r.installed) consent.set(r);
      },
      enter: () => (consent() ? install(consent()!) : undefined),
      r: load,
      escape: () => (consent() ? consent.set(null) : screen.set(null)),
    },
    { when: "notEditing" },
  );
  cleanup(stop);
  const w = () => cols();
  const tab = (id: "all" | "workspace" | "agent" | "installed", text: string) => (
    <Text onPress={() => filter.set(id)} style={{ fontWeight: filter() === id ? "700" : "400" }}>
      {text}
      {"   "}
    </Text>
  );
  const installedCount = () => (rows() ?? []).filter((r) => r.installed).length;
  const updates = () => (rows() ?? []).filter((r) => r.update).length;
  return (
    <View style={{ flexGrow: 1 }}>
      <View style={{ height: CH, flexDirection: "row" }}>
        <Text style={{ fontWeight: "700" }}>{" Extensions     "}</Text>
        {tab("all", "All")}
        {tab("workspace", "Workspace")}
        {tab("agent", "Orrery agent")}
        {tab("installed", `Installed ${installedCount()}`)}
        <Text style={{ color: muted }}>{`Updates ${updates()}`}</Text>
      </View>
      <Text style={{ color: muted }}>{"─".repeat(w())}</Text>
      {consent() ? (
        <Panel title={`Install ${consent()!.title} ${consent()!.version}`} hint="esc" width={70}>
          <Text>{` ${consent()!.workspace ? `Workspace   ${WORKSPACE}` : `Orrery agent   ${AGENT}`}`}</Text>
          <Text style={{ fontWeight: "700" }}> It will be able to</Text>
          {asks(consent()!).length ? (
            <Each of={asks(consent()!)}>{(line: () => string) => <Text>{line()}</Text>}</Each>
          ) : (
            <Text style={{ color: muted }}>  what its orrery.toml asks for, listed again by the install</Text>
          )}
          <Text style={{ color: muted }}> It cannot use anything else it did not ask for.</Text>
          {consent()!.workspace ? <Text> It adds a view beside your agents.</Text> : null}
          {failed() ? <Text numberOfLines={3} style={{ color: mono ? undefined : "#f85149" }}>{` ✗ ${failed()}`}</Text> : null}
          <View style={{ height: CH, flexDirection: "row", justifyContent: "flex-end" }}>
            <Text onPress={() => consent.set(null)}>{label("Cancel")}   </Text>
            <Text onPress={() => install(consent()!)} style={{ fontWeight: "700" }}>
              {busy() ? "Installing…" : label("Allow and install")}
            </Text>
          </View>
        </Panel>
      ) : rows() === null ? (
        <Text style={{ color: muted }}>   ⠋ Loading the list…</Text>
      ) : (
        <View>
          {failed() ? (
            <View>
              <Text style={{ color: mono ? undefined : "#f85149" }}>    ✗ Could not reach the extensions list</Text>
              <Text numberOfLines={2} style={{ color: muted }}>{`   ${clip(failed()!, w() * 2 - 6)}`}</Text>
              <Text>   Installed extensions keep working. To install one from a folder:  orrery install ./my-extension</Text>
              <Text onPress={load}>{`    ${label("Try again")}`}</Text>
            </View>
          ) : null}
          <Each of={visible()}>
            {(item: () => { r: Row; group: "workspace" | "agent" }, i: () => number) => (
              <View>
                {i() === 0 || visible()[i() - 1].group !== item().group ? (
                  <Text style={{ color: muted, fontWeight: "700" }} numberOfLines={1}>
                    {item().group === "workspace" ? `   WORKSPACE   ${WORKSPACE}` : `   ORRERY AGENT   ${AGENT}`}
                  </Text>
                ) : null}
                <Text onPress={() => pick.set(i())} numberOfLines={1} style={{ fontWeight: pick() === i() ? "700" : "400" }}>
                  {spread(
                    `${pick() === i() ? " ▌ " : "   "}${item().r.title.padEnd(20)}${clip(item().r.description, Math.max(10, w() - 50)).padEnd(Math.max(10, w() - 50))}`,
                    `${item().r.dev ? "dev  " : ""}${item().r.adds.padStart(11)}   ${item().r.installed ? (item().r.update ? label("Update") : "installed") : label("Install")} `,
                    w(),
                  )}
                </Text>
              </View>
            )}
          </Each>
        </View>
      )}
    </View>
  );
}

