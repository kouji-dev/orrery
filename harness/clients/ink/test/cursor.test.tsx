/**
 * No flashing cursor (decision 0033 §3): every frame this client writes is one
 * synchronized update that hides the terminal's cursor before its first cell,
 * and never shows it — the caret is painted (decision 0018).
 */

import { EventEmitter } from "node:events";

import { render } from "ink";
import { describe, expect, it } from "vitest";

import type { Frame } from "@getorrery/client";

import { App } from "../src/app.js";
import { BEGIN, END, HIDE, SHOW, framed } from "../src/cursor.js";
import { FakeConnection, settle } from "./fake.js";

/** A terminal that keeps every chunk it is handed, as it was handed. */
class Tty extends EventEmitter {
  readonly isTTY = true;
  readonly columns = 60;
  readonly rows = 20;
  readonly chunks: string[] = [];
  write(chunk: string | Uint8Array, cb?: () => void): boolean {
    this.chunks.push(typeof chunk === "string" ? chunk : Buffer.from(chunk).toString("utf8"));
    cb?.();
    return true;
  }
}

class Keys extends EventEmitter {
  readonly isTTY = true;
  setEncoding(): void {}
  setRawMode(): void {}
  resume(): void {}
  pause(): void {}
  ref(): void {}
  unref(): void {}
  read(): null {
    return null;
  }
}

function numbered(list: object[]): Frame[] {
  return list.map((f, i) => ({ ...f, seq: i + 1 }) as unknown as Frame);
}

/** The banner (its mark traces itself) and a running turn (its mark spins). */
function busy(): Frame[] {
  return numbered([
    {
      type: "STATE_SNAPSHOT",
      snapshot: {
        ui: {
          root: "root",
          nodes: {
            root: { type: "layout", mode: "fullscreen", children: ["banner", "thread", "input", "footer"] },
            banner: { type: "banner", name: "Orrery", version: "0.1.0", workspace: "~/w", trusted: true, model: "local · m" },
            thread: { type: "thread" },
            input: { type: "input", placeholder: "Say something", mode: "prompt", commands: [] },
            footer: { type: "footer", children: ["status"] },
            status: { type: "status", state: "idle", title: "ready" },
          },
        },
      },
    },
    { type: "RUN_STARTED", threadId: "s", runId: "r1" },
    { type: "TEXT_MESSAGE_START", messageId: "m", role: "assistant" },
    { type: "TEXT_MESSAGE_CONTENT", messageId: "m", delta: "working" },
  ]);
}

/** A printable character outside any escape sequence: a cell being written. */
function firstCell(chunk: string): number {
  // Strip CSI and OSC sequences, keeping positions.
  const masked = chunk
    .replace(/\u001B\[[0-?]*[ -/]*[@-~]/g, (m) => "\0".repeat(m.length))
    .replace(/\u001B\][^\u0007]*\u0007/g, (m) => "\0".repeat(m.length));
  return masked.search(/[^\0\r\n]/);
}

describe("the terminal cursor", () => {
  it("is hidden before every frame's first cell and never shown mid-frame", async () => {
    const tty = new Tty();
    const unframe = framed(tty as unknown as { write: (chunk: never) => boolean });
    const connection = new FakeConnection(busy());
    const app = render(<App connection={connection} session="s" />, {
      stdout: tty as unknown as NodeJS.WriteStream,
      stderr: new Tty() as unknown as NodeJS.WriteStream,
      stdin: new Keys() as unknown as NodeJS.ReadStream,
      exitOnCtrlC: false,
      patchConsole: false,
    });
    // Long enough for the spinner and the banner's mark to move several times.
    await settle(80);
    const drawn = tty.chunks.filter((c) => firstCell(c) >= 0);
    expect(drawn.length).toBeGreaterThan(2);
    for (const chunk of drawn) {
      expect(chunk.startsWith(`${BEGIN}${HIDE}`), JSON.stringify(chunk.slice(0, 40))).toBe(true);
      expect(chunk.endsWith(END)).toBe(true);
      expect(chunk.includes(SHOW)).toBe(false);
      expect(chunk.indexOf(HIDE)).toBeLessThan(firstCell(chunk));
    }
    connection.close();
    app.unmount();
    await settle(2);
    app.cleanup();
    // Given back: the stream's own write, and the cursor shown.
    unframe();
    expect(tty.chunks.at(-1)).toBe(SHOW);
  });

  it("passes empty writes and bytes through untouched", () => {
    const tty = new Tty();
    const unframe = framed(tty as unknown as { write: (chunk: never) => boolean });
    let flushed = false;
    tty.write("", () => {
      flushed = true;
    });
    expect(flushed).toBe(true);
    expect(tty.chunks).toEqual([""]);
    unframe();
  });
});
