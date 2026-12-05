import { afterEach, describe, expect, it } from "vitest";
import { createDouble, fail, refuse, type Double } from "@getorrery/app/testing";
import { costOf, costText, count, dayKey, MAX_BYTES, MAX_FILES, parseSession, projectsDir, scan, scanNote, sentSettings, shortModel, shown, summarize, toRead, type Entry } from "../views/cost";
import { priceOf } from "../views/prices";

// Made-up records in Claude Code's shape: no real session is copied here.
const rec = (o: { id: string; req?: string; model?: string; t: string; in?: number; out?: number; cw?: number; cr?: number; cw1h?: number; cwd?: string; session?: string }) =>
  JSON.stringify({
    type: "assistant",
    timestamp: o.t,
    sessionId: o.session ?? "s-1",
    cwd: o.cwd ?? "C:\\p\\shop",
    requestId: o.req ?? `req_${o.id}`,
    message: {
      id: o.id,
      model: o.model ?? "claude-opus-4-8",
      usage: {
        input_tokens: o.in ?? 0,
        output_tokens: o.out ?? 0,
        cache_creation_input_tokens: o.cw ?? 0,
        cache_read_input_tokens: o.cr ?? 0,
        ...(o.cw1h ? { cache_creation: { ephemeral_1h_input_tokens: o.cw1h, ephemeral_5m_input_tokens: (o.cw ?? 0) - o.cw1h } } : {}),
      },
    },
  });

const SESSION = [
  JSON.stringify({ type: "user", timestamp: "2026-12-03T12:00:00Z", message: { role: "user", content: "hi" } }),
  rec({ id: "m1", t: "2026-12-03T12:00:01Z", in: 1000, out: 200, cw: 4000, cr: 10000 }),
  rec({ id: "m1", t: "2026-12-03T12:00:02Z", in: 1000, out: 200, cw: 4000, cr: 10000 }), // the same answer, streamed again
  rec({ id: "m2", t: "2026-12-01T12:00:00Z", model: "claude-made-up-9", in: 500, out: 50 }),
  '{"type":"assistant","message":{"usage":', // cut mid-write
  "",
].join("\n");

describe("parse", () => {
  it("counts each answer once and skips what is not an answer or is cut", () => {
    const e = parseSession(SESSION, "C--p-shop", "s-1");
    expect(e.map((x) => [x.model, x.in, x.out, x.cacheWrite, x.cacheRead, x.project, x.session])).toEqual([
      ["claude-opus-4-8", 1000, 200, 4000, 10000, "shop", "s-1"],
      ["claude-made-up-9", 500, 50, 0, 0, "shop", "s-1"],
    ]);
    expect(parseSession(SESSION.replace(/\n/g, "\r\n"), "x", "s").length).toBe(2);
    expect(parseSession("", "x", "s")).toEqual([]);
  });

  it("prices a known model, and leaves an unknown one without a cost", () => {
    const [opus, unknown] = parseSession(SESSION, "x", "s");
    // 1000*5 + 200*25 + 4000*6.25 + 10000*0.5, per million
    expect(opus.cost).toBeCloseTo((5000 + 5000 + 25000 + 5000) / 1e6, 10);
    expect(unknown.cost).toBeUndefined();
  });

  it("prices a dated id as its model, a 1-hour cache write at 2x, and Haiku 5.5's long prompts at the higher rate", () => {
    expect(priceOf("claude-haiku-4-5-20251001")).toBe(priceOf("claude-haiku-4-5"));
    expect(costOf("claude-opus-4-8", { in: 0, out: 0, cacheWrite: 1e6, cacheRead: 0, cacheWrite1h: 1e6 })).toBeCloseTo(10);
    expect(costOf("claude-haiku-5-5", { in: 1e6, out: 0, cacheWrite: 0, cacheRead: 0 })).toBeCloseTo(0.5);
    expect(costOf("claude-haiku-5-5", { in: 1000, out: 0, cacheWrite: 0, cacheRead: 0 })).toBeCloseTo(0.0001);
    expect(costOf("gpt-x", { in: 1, out: 1, cacheWrite: 0, cacheRead: 0 })).toBeUndefined();
  });

  it("says numbers and costs in words", () => {
    expect([count(950), count(12_345), count(4_500_000)]).toEqual(["950", "12k", "4.5M"]);
    expect(shortModel("claude-opus-4-8-20260101")).toBe("opus-4-8");
    const s = { in: 1, out: 0, cacheWrite: 0, cacheRead: 0, cost: 1.2, entries: 2, unpriced: 0 };
    expect(costText(s)).toBe("$1.20");
    expect(costText({ ...s, unpriced: 1 })).toBe("$1.20 + unknown");
    expect(costText({ ...s, cost: 0, unpriced: 2 })).toBe("unknown");
    expect(costText({ ...s, cost: 0.001 })).toBe("<$0.01");
  });
});

describe("sums", () => {
  const now = Date.parse("2026-12-03T15:00:00Z");
  const e = (day: string, session: string, project: string, cost: number | undefined): Entry => {
    const time = Date.parse(`${day}T12:00:00Z`);
    return { time, day: dayKey(time), model: "claude-opus-4-8", session, project, in: 10, out: 1, cacheWrite: 0, cacheRead: 0, cost };
  };
  const entries = [e("2026-12-03", "a", "shop", 1), e("2026-12-02", "b", "api", 2), e("2026-11-20", "c", "shop", 4), e("2026-10-01", "d", "old", 8), e("2026-12-03", "a", "shop", undefined)];

  it("adds up today, 7 and 30 days", () => {
    const r = summarize(entries, now, 1);
    expect([r.today.cost, r.week.cost, r.month.cost]).toEqual([1, 3, 7]);
    expect(r.today.unpriced).toBe(1);
  });

  it("lists the range's sessions latest first, its projects dearest first, and a bar per day", () => {
    const r = summarize(entries, now, 30);
    expect(r.sessions.map((s) => s.session)).toEqual(["a", "b", "c"]);
    expect(r.projects.map((p) => [p.project, p.cost])).toEqual([["shop", 5], ["api", 2]]);
    expect(r.days.length).toBe(30);
    expect(r.days.at(-1)!.day).toBe(dayKey(now));
    expect(summarize(entries, now, 1).days.length).toBe(7);
    expect(summarize([], now, 7)).toMatchObject({ sessions: [], projects: [] });
  });
});

describe("with the double", () => {
  let app: Double | undefined;
  afterEach(() => app?.uninstall());
  const DIR = "C:/u/.claude/projects";

  it("reads where config.toml says, and nothing when it is not set", () => {
    app = createDouble().install();
    expect(projectsDir()).toBeUndefined();
    app.setState({ settings: { claudeProjects: "C:\\u\\.claude\\projects\\" } });
    expect(projectsDir()).toBe("C:\\u\\.claude\\projects");
  });

  it("is loading before the settings arrive, then reads the folder, or says where with its fix", () => {
    app = createDouble().install();
    const sent = sentSettings();
    expect(shown(sent())).toEqual({ kind: "loading" });
    app.setState({ settings: {} });
    expect(shown(sent())).toMatchObject({ kind: "unset", why: "Say where Claude Code keeps its sessions", fix: expect.stringContaining("claudeProjects") });
    app.setState({ settings: { claudeProjects: DIR } });
    expect(shown(sent())).toEqual({ kind: "read", dir: DIR });
  });

  it("takes settings that were already there as arrived", () => {
    app = createDouble({ state: { settings: { claudeProjects: DIR } } }).install();
    expect(shown(sentSettings()())).toEqual({ kind: "read", dir: DIR });
  });

  it("reads a changed folder once, and nothing while it stays or is loading", () => {
    const read = (d: string) => shown({ claudeProjects: d });
    expect(toRead(undefined, shown(undefined))).toBeUndefined();
    expect(toRead(undefined, shown({}))).toBeUndefined();
    expect(toRead(undefined, read(DIR))).toBe(DIR);
    expect(toRead(DIR, read(DIR))).toBeUndefined();
    expect(toRead(DIR, read("D:/other"))).toBe("D:/other");
    expect(toRead("D:/other", read("D:/other/"))).toBeUndefined();
  });

  it("reads each project's session files, skips one over 4 MiB, and counts answers once across files", async () => {
    app = createDouble({
      answers: {
        [`list ${DIR}`]: [
          { name: "C--p-shop", kind: "dir" },
          { name: "notes.txt", kind: "file", size: 3 },
        ],
        [`list ${DIR}/C--p-shop`]: [
          { name: "s-1.jsonl", kind: "file", size: 100 },
          { name: "s-2.jsonl", kind: "file", size: 100 },
          { name: "huge.jsonl", kind: "file", size: MAX_BYTES + 1 },
        ],
        [`read ${DIR}/C--p-shop/s-1.jsonl`]: SESSION,
        [`read ${DIR}/C--p-shop/s-2.jsonl`]: SESSION,
      },
    }).install();
    const s = await scan(DIR);
    expect(s).toMatchObject({ ok: true, files: 3, read: 2, tooBig: 1, failed: 0 });
    expect(s.ok && s.entries.length).toBe(2);
    expect(s.ok && scanNote(s)).toBe("1 over 4 MiB not read.");
  });

  it("reads at most MAX_FILES files and says so", async () => {
    const many = Array.from({ length: MAX_FILES + 5 }, (_, i) => ({ name: `s${i}.jsonl`, kind: "file", size: 10 }));
    const answers: Record<string, unknown> = { [`list ${DIR}`]: [{ name: "p", kind: "dir" }], [`list ${DIR}/p`]: many };
    for (const f of many) answers[`read ${DIR}/p/${f.name}`] = "";
    app = createDouble({ answers }).install();
    const s = await scan(DIR);
    expect(s.ok && [s.files, s.read]).toEqual([MAX_FILES + 5, MAX_FILES]);
    expect(s.ok && scanNote(s)).toContain(`Read ${MAX_FILES} of ${MAX_FILES + 5}`);
  });

  it("says no sessions when the folder is not there, and shows a refusal with its fix", async () => {
    app = createDouble({ answers: { [`list ${DIR}`]: fail("could not list: The system cannot find the path specified. (os error 3)") } }).install();
    expect(await scan(DIR)).toMatchObject({ ok: false, why: `No Claude Code sessions at ${DIR}.` });
    app.answers[`list ${DIR}`] = refuse("`cost` may not read it", "add the path to [requires] read");
    expect(await scan(DIR)).toEqual({ ok: false, why: "`cost` may not read it", fix: "add the path to [requires] read" });
  });
});
