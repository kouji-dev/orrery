// Which changes on disk wake a read, asked of real git: a table of answers hid that git refused the question.
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { afterAll, beforeAll, expect, it, vi } from "vitest";
import { installBridge } from "@getorrery/app";
import { git, home, real } from "./real-git";

// The controller's drawing half needs nsh; `settle` does not.
vi.mock("@getorrery/app/ui", () => ({}));
const { settle, SETTLE_MS } = await import("../views/controller");

beforeAll(() => {
  installBridge(real);
  vi.useFakeTimers();
});
afterAll(() => {
  vi.useRealTimers();
  installBridge(undefined);
  rmSync(home, { recursive: true, force: true });
});

it("a build in an ignored folder wakes nothing, its name with spaces and accents; a file elsewhere does", async () => {
  const dir = join(home, "r").replace(/\\/g, "/");
  git(home, "init", "-q", dir);
  writeFileSync(join(dir, ".gitignore"), "target/\nbuild out/\n");
  for (const d of ["target/debug", "build out/é ü", "src/é ü"]) mkdirSync(join(dir, d), { recursive: true });
  const read = vi.fn();
  const s = settle(dir, read);
  s.add(`${dir}/target/debug/x.o`);
  s.add(`${dir}/build out/é ü/y.o`);
  await vi.advanceTimersByTimeAsync(SETTLE_MS);
  expect(read).not.toHaveBeenCalled();
  s.add(`${dir}/src/é ü/a.ts`);
  await vi.advanceTimersByTimeAsync(SETTLE_MS);
  expect(read).toHaveBeenCalledTimes(1);
});
