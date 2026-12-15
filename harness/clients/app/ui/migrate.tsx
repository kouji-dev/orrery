// Coming from the old ADE (decision 0159 §1): the first run asks once, before
// anything else, whether to bring over its projects and agents (design/ade-terminal:
// from-old-ade). The host runs `orrery ade import`; the answer is written there.
import { signal, Text } from "nsh";
import { Button, clamp } from "./sdk/ui.js";
import { call, explain } from "./orrery.js";
import { C, say, screen, tabs } from "./state.js";
import { Buttons, Gap, Panel, useKeys } from "./panels.js";

/** What `orrery ade import --check --json` found: `{ found, projects, agents, skipped, migration }`. */
export const found = signal<any>(null);

export const count = (v: unknown) => (Array.isArray(v) ? v.length : Number(v ?? 0));
export const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;

/** Asks the host once at start; shows the question when the old ADE's data is there and nothing was answered. */
export function checkMigration() {
  // A harness without `ade import` (or no handler) rejects: nothing to ask.
  Promise.resolve()
    .then(() => call<any>("migration", { op: "check" }))
    .then(
      (r) => {
        if (r?.found !== true || r?.migration) return;
        found.set(r);
        // The check runs the harness and answers late: Welcome or What's new, opened by themselves meanwhile, give way
        // (only Welcome held it, so the first start never asked and the second did).
        if ([null, "start", "welcome", "whats-new"].includes(screen())) screen.set("migrate");
      },
      () => {},
    );
}

/** Where the first run goes after the answer. */
const next = () => screen.set(tabs().length ? null : "start");

/** The question's state and its answer, drawn by the terminal's panel and the desktop's dialog. */
export function migrationModel() {
  const busy = signal(false);
  const r = () => found() ?? {};
  const skipped = (): any[] => (Array.isArray(r().skipped) ? r().skipped : []);
  const answer = (yes: boolean) => {
    if (busy()) return;
    busy.set(true);
    call<any>("migration", { op: yes ? "import" : "skip" }).then(
      (a) => {
        next();
        if (!yes) return;
        const p = count(a?.imported?.projects ?? a?.projects);
        const g = count(a?.imported?.agents ?? a?.agents);
        say(`✓ ${plural(p, "project")} and ${plural(g, "agent")} brought over; the Projects panel lists them`);
      },
      (e) => {
        next();
        say(`✗ ${yes ? "Could not bring them over" : "Could not record the no"}: ${explain(e)}`);
      },
    );
  };
  return { busy, r, skipped, answer };
}

export function MigratePanel() {
  const { busy, r, skipped, answer } = migrationModel();
  useKeys({ enter: () => answer(true), escape: () => answer(false) });
  return (
    <Panel title="Bring over your projects and agents?" hint="enter · esc" width={92}>
      <Text>
        <Text style={{ fontWeight: "700" }}>{`${plural(count(r().projects), "project")} · ${plural(count(r().agents), "agent")}`}</Text>
        <Text> from your previous Orrery</Text>
      </Text>
      {skipped().length ? (
        <Text style={{ ...clamp(1) }}>
          <Text style={{ color: C.d }}>{`${skipped().length} skipped: their folders are gone  `}</Text>
          <Text style={{ color: C.dd }}>{skipped().map((s: any) => s?.name ?? s).join(" · ")}</Text>
        </Text>
      ) : null}
      <Text> </Text>
      <Text style={{ color: C.d }}>{busy() ? "Bringing them over…" : "They come into config-ade.toml. The old ADE keeps its own."}</Text>
      <Text> </Text>
      <Buttons>
        <Button text="Not now" onPress={() => answer(false)} />
        <Gap />
        <Button text="Bring them over" kind="primary" onPress={() => answer(true)} />
        <Gap />
      </Buttons>
    </Panel>
  );
}
