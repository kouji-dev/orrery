/**
 * Plan 50 step 8, the chat's half: the PR-board mod example, live, drawn by
 * `orrery-chat` (what the desktop app and Cloud web embed) over a real `orrery serve`
 * and a real GitHub feed. The board's rows in the right pane, the exit-code
 * line under a real `bash` row, Review sending a prompt as the mod's, Mark
 * reviewed counting in its state.
 *
 * Skipped unless `ORRERY_LIVE_BIN` names a built `orrery` with its staged
 * `extensions` beside it (`cargo xtask dev-extensions --shipped --no-install`).
 * Needs the network (60 GitHub requests an hour unauthenticated) and runs on
 * the fixture provider only:
 *
 *     ORRERY_LIVE_BIN=<target>/debug/orrery.exe pnpm exec vitest run test/live.spec.ts
 */

import { type ChildProcess, spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";

import { Component, signal } from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { AguiSession } from "@getorrery/client";
import { afterAll, beforeAll, describe, expect, it } from "vitest";

import { type ChatConnection, OrreryChatComponent, sessionConnection } from "../src/public-api";
import { settle } from "./fixtures";

const BIN = process.env["ORRERY_LIVE_BIN"];
const REPO_ROOT = join(import.meta.dirname, "../../../..");
const PR_BOARD = join(REPO_ROOT, "harness/extensions/examples/pr-board");
const CALL = "0192f3a0-0000-7000-8000-0000000000c1";

@Component({
  standalone: true,
  imports: [OrreryChatComponent],
  template: `<orrery-chat [connection]="connection()" address="live" variant="agent" />`,
})
class Host {
  readonly connection = signal<ChatConnection | null>(null);
}

describe.skipIf(!BIN)("live: the PR-board mod over orrery serve, drawn by the chat", () => {
  let serve: ChildProcess | null = null;
  let endpoint = "";
  let session = "";

  beforeAll(async () => {
    const d = mkdtempSync(join(tmpdir(), "orrery-chat-live-"));
    const home = join(d, "home");
    const ws = join(d, "ws");
    for (const p of [join(home, ".orrery"), join(home, "ProgramData"), ws]) mkdirSync(p, { recursive: true });
    const env: NodeJS.ProcessEnv = { ...process.env, HOME: home, USERPROFILE: home, ProgramData: join(home, "ProgramData") };
    delete env["ORRERY_ENDPOINT"];
    const shipped = join(dirname(BIN!), "extensions");
    for (const pkg of [join(shipped, "fixture"), join(shipped, "builtin"), PR_BOARD]) spawnSync(BIN!, ["install", pkg, "--yes"], { env });
    const cfg = join(home, ".orrery", "config.toml");
    writeFileSync(cfg, readFileSync(cfg, "utf8").replace("[extensions.pr-board]", '[extensions.pr-board]\nrepo = "ratatui/ratatui"'));
    spawnSync(BIN!, ["trust", "grant", ws], { env });
    const stream = (name: string, evs: unknown[]) => {
      const p = join(d, name);
      writeFileSync(p, evs.map((e) => JSON.stringify(e)).join("\n") + "\n");
      return `--provider=fixture:${p}`;
    };
    const providers = [
      stream("bash.jsonl", [
        { t: "started", id: "m1" },
        { t: "tool-use-start", call: CALL, name: "bash" },
        { t: "tool-use-delta", call: CALL, json_fragment: JSON.stringify({ command: "echo hi" }) },
        { t: "tool-use-end", call: CALL },
        { t: "done", stop: "tool-use" },
      ]),
      stream("ran.jsonl", [{ t: "started", id: "m2" }, { t: "text-delta", text: "Ran it." }, { t: "done", stop: "end-turn" }]),
      stream("review.jsonl", [{ t: "started", id: "m3" }, { t: "text-delta", text: "Looking at that pull request." }, { t: "done", stop: "end-turn" }]),
    ];
    serve = spawn(BIN!, ["serve", "--workspace", ws, "--state-dir", join(d, "state"), "--listen", "127.0.0.1:0", "--consent", "always", ...providers], { env });
    let out = "";
    let err = "";
    serve.stdout!.on("data", (b: Buffer) => (out += b.toString()));
    serve.stderr!.on("data", (b: Buffer) => (err += b.toString()));
    for (let i = 0; i < 200 && !(endpoint && session); i += 1) {
      await settle(100);
      endpoint = /http:\/\/127\.0\.0\.1:\d+/.exec(out)?.[0] ?? "";
      session = /session ([0-9a-f-]{36})/.exec(err)?.[1] ?? "";
    }
    if (!endpoint || !session) throw new Error(`orrery serve did not start:\n${out}\n${err}`);
  }, 60_000);

  afterAll(() => {
    // Our own child, by its handle: never by image name.
    serve?.kill();
  });

  it("draws the live board, the attached line, and runs Review and Mark reviewed", async () => {
    const conn = sessionConnection(AguiSession.connect(endpoint), session);
    const f = TestBed.createComponent(Host);
    f.componentInstance.connection.set(conn);
    document.body.appendChild(f.nativeElement as HTMLElement);
    const el = f.nativeElement as HTMLElement;
    const until = async (what: string, ok: () => boolean, ms = 40_000) => {
      for (let t = 0; t < ms; t += 200) {
        f.detectChanges();
        if (ok()) return;
        await settle(200);
      }
      throw new Error(`timed out waiting for ${what}:\n${el.textContent}`);
    };
    const pane = () => el.querySelector("aside.pane.right")?.textContent ?? "";

    await until("the board's rows from GitHub", () => /[1-9]\d* open · 0 reviewed/.test(pane()) && /#\d+ \S/.test(pane()));
    expect(pane()).toContain("Review");

    (f.debugElement.children[0]!.componentInstance as { onSend(t: string): void }).onSend("run echo");
    await until("the bash row's attached line", () => /ok · exit 0/.test(el.querySelector('orrery-attached[place="after.tool"]')?.textContent ?? ""));
    expect(el.querySelector('orrery-attached[place="after.tool"] .o-badge')?.textContent).toBe("Exit code");
    await until("the turn's answer", () => (el.textContent ?? "").includes("Ran it."));

    const button = (label: string) =>
      [...el.querySelectorAll<HTMLElement>("aside.pane.right kj-button button, aside.pane.right button")].find((b) => b.textContent?.trim() === label)!;
    button("Review").click();
    await until("Review's prompt and the agent's answer", () => /Review PR #\d+/.test(el.textContent ?? "") && (el.textContent ?? "").includes("Looking at that pull request."));
    button("Mark reviewed").click();
    await until("the kept count", () => /[1-9]\d* open · 1 reviewed/.test(pane()));
    await conn.close?.();
  }, 120_000);
});
