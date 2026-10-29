import { readFileSync } from "node:fs";
import { join } from "node:path";

import type { Page } from "@playwright/test";

/**
 * Shared bits for the specs that drive the ADE's harness side against the
 * scripted node, cloud and relay (`src/app/harness-chat/fixture-backend.ts`,
 * picked up from `window.__ORRERY_HARNESS_FIXTURE__` by dev builds only).
 */

/** A conformance scenario's frames (no `orrery`, no network, no model). */
export function frames(name: string): unknown[] {
  const text = readFileSync(join(__dirname, "../../../harness/clients/conformance", `${name}.jsonl`), "utf8");
  return text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.startsWith("{"))
    .map((l) => JSON.parse(l) as { ev?: unknown })
    .flatMap((v) => (v.ev ? [v.ev] : []));
}

/** The consent scenario cut right after its prompt: a session already waiting on the person. */
export function waitingOnConsent(): unknown[] {
  const all = frames("consent-prompt") as { name?: string }[];
  return all.slice(0, all.findIndex((f) => f.name === "orrery.consent.request") + 1);
}

/** Boot the dev build on a fixture, optionally in a face. */
export async function boot(page: Page, fixture: unknown, face?: "deck" | "ide"): Promise<void> {
  await page.addInitScript(
    ([f, fc]) => {
      (window as unknown as { __ORRERY_HARNESS_FIXTURE__: unknown }).__ORRERY_HARNESS_FIXTURE__ = f;
      if (fc) localStorage.setItem("orrery.face", fc as string);
    },
    [fixture, face ?? null] as const,
  );
  await page.goto("/");
  await page.waitForSelector("app-top-bar");
}

/** An external agent, straight into the agents store (no backend). */
export async function seedAgent(page: Page, id: string, name: string, status: string): Promise<void> {
  await page.evaluate(
    ([id, name, status]) => {
      const bar = (window as unknown as { ng: { getComponent(e: Element | null): Record<string, Record<string, Record<string, { upsert(a: unknown): void }>>> } }).ng.getComponent(
        document.querySelector("app-top-bar"),
      );
      bar["agentActions"]!["agentsStore"]!["store"]!.upsert({
        id, projectId: "p-e2e", tool: "claude", model: "sonnet-4.6", name, task: `${name}'s task`, status,
        branch: `agent/${name}`, worktree: "", base: "main", commits: 0, elapsed: 0, progress: 0, pending: [],
      });
    },
    [id, name, status] as const,
  );
}

/** A project, straight into the projects store (no backend). */
export async function seedProject(page: Page, id: string, name: string): Promise<void> {
  await page.evaluate(
    ([id, name]) => {
      const bar = (window as unknown as { ng: { getComponent(e: Element | null): Record<string, Record<string, Record<string, { upsert(a: unknown): void }>>> } }).ng.getComponent(
        document.querySelector("app-top-bar"),
      );
      bar["projects"]!["projectsStore"]!["store"]!.upsert({
        id, name, path: `/home/me/code/${name}`, icon: "folder", color: "#6ea8fe",
        folderExists: true, hasGit: true, defaultBranch: "main", branches: ["main"], head: "abc1234",
      });
    },
    [id, name] as const,
  );
}

/** A permission prompt from an external agent's hook, straight into the feed. */
export async function seedPermission(page: Page, agentId: string, agentName: string, cmd: string): Promise<void> {
  await page.evaluate(
    ([agentId, agentName, cmd]) => {
      // the Needs-you bell holds the service that reads the hook bridge's feed
      const ny = (window as unknown as { ng: { getComponent(e: Element | null): Record<string, Record<string, Record<string, { push(n: unknown): void }>>> } }).ng.getComponent(
        document.querySelector("app-needs-you-pill"),
      );
      ny["needs"]!["notifications"]!["store"]!.push({
        agentId, agentName, kind: "permission", title: "Permission needed", detail: cmd, tool: "Bash", command: cmd,
      });
    },
    [agentId, agentName, cmd] as const,
  );
}

/** Play another client: answer a prompt on the local node, first answer wins. */
export async function answerElsewhere(page: Page, prompt: string, machine?: string): Promise<void> {
  await page.evaluate(
    ([prompt, machine]) => {
      const b = (window as unknown as { __ORRERY_HARNESS__: { node: { answerElsewhere(p: string): void }; remote: Map<string, { answerElsewhere(p: string): void }> } }).__ORRERY_HARNESS__;
      (machine ? b.remote.get(machine)! : b.node).answerElsewhere(prompt);
    },
    [prompt, machine ?? null] as const,
  );
}

/** Take focus off any terminal: a focused xterm keeps plain keys and Ctrl chords for the shell. */
export async function blur(page: Page): Promise<void> {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur());
}
