/**
 * The conformance fixtures (`harness/clients/conformance`), run through the
 * chat: the data layer first — the chat's `ChatState` must hold exactly the
 * `expect` state at every checkpoint, as every client's store does — then the
 * drawing layer — the final state of each scenario renders, with every turn's
 * surfaces, every pending prompt and every Tier 1 element the host declared
 * on screen.
 */

import { readdirSync } from "node:fs";

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { afterEach, describe, expect, it } from "vitest";

import { conformance } from "@getorrery/client";

import { ChatState, FixtureConnection, OrreryChatComponent, TIER1_ELEMENTS, type ChatConnection } from "../src/public-api";
import { FIXTURES, scenario, settle, stubChart } from "./fixtures";

const names = readdirSync(FIXTURES)
  .filter((f) => f.endsWith(".jsonl"))
  .sort()
  .map((f) => f.replace(/\.jsonl$/, ""));

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" theme="graphite" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

afterEach(() => TestBed.resetTestingModule());

describe("conformance fixtures through the chat", () => {
  it("has the whole set", () => {
    expect(names.length).toBe(conformance.SCENARIO_COUNT);
  });

  describe.each(names)("%s", (name) => {
    it("the chat's state is the expected state at every checkpoint", () => {
      const sc = scenario(name);
      const state = new ChatState(new FixtureConnection([]));
      let checked = 0;
      for (const step of sc.steps) {
        if (step.kind === "event") state.apply(step.frame);
        else if (step.kind === "unknown") state.applyUnknown(step.seq, step.what);
        else {
          expect(JSON.parse(JSON.stringify(state.state()))).toEqual(step.state);
          checked += 1;
        }
      }
      expect(checked).toBeGreaterThan(0);
    });

    it("draws the final state: every surface, every pending prompt, every Tier 1 element", async () => {
      const sc = scenario(name);
      // Unknown frames are skipped by the store either way; play the known ones.
      const conn = new FixtureConnection(conformance.framesOf(sc));
      stubChart();
      const fixture = TestBed.createComponent(Host);
      fixture.componentInstance.connection.set(conn);
      fixture.detectChanges();
      await settle();
      fixture.detectChanges();
      const el = fixture.nativeElement as HTMLElement;
      const st = conformance.replay(sc).state();

      expect(el.querySelector(".failed")).toBeNull();
      // A turn's surfaces: each drawn as a design item or a surface.
      const items = el.querySelectorAll("orrery-transcript-item");
      const surfaces = st.turns.reduce((n, t) => n + t.surfaces.length, 0);
      if (surfaces > 0) expect(items.length).toBeGreaterThan(0);
      // Pending prompts: the first is the card, the rest its queue.
      const pending = st.turns.flatMap((t) => t.prompts.filter((p) => p.resolved === null));
      expect(el.querySelectorAll("orrery-consent").length).toBe(pending.length > 0 ? 1 : 0);
      if (pending.length > 1) expect(el.querySelector("orrery-consent .queued")!.textContent).toBe(`+${pending.length - 1} queued`);
      // Every Tier 1 element in a region on screen is drawn.
      const doc = st.ui;
      if (doc) {
        const reachable = new Set<string>();
        const walk = (id: string) => {
          if (reachable.has(id)) return;
          reachable.add(id);
          for (const c of doc.nodes[id]?.children ?? []) walk(c);
        };
        walk(doc.root);
        // Every catalog component in the thread (plan 42 W4.2): bound and drawn, never refused.
        const thread = Object.values(doc.nodes).find((n) => n.type === "thread") as { children?: string[] } | undefined;
        for (const id of thread?.children ?? []) {
          if (doc.nodes[id]?.type !== "component") continue;
          const drawn = el.querySelector(`orrery-transcript-item orrery-ui-node[data-type="component"] orrery-component`);
          expect(drawn, `${name}: component ${id}`).not.toBeNull();
          expect(drawn!.getAttribute("data-state"), `${name}: component ${id}`).toBe("node");
        }
        for (const [id, n] of Object.entries(doc.nodes)) {
          if (n.type !== "element" || !reachable.has(id)) continue;
          const elName = String((n as { el?: unknown }).el);
          if (!(TIER1_ELEMENTS as readonly string[]).includes(elName)) continue;
          expect(el.querySelector(`orrery-ui-node[data-el="${elName}"]`), `${name}: ${elName} (${id})`).not.toBeNull();
        }
      }
      fixture.destroy();
    });
  });
});
