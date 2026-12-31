// Who draws a file (decision 0212) under node: `node --test harness/clients/desktop/ui/viewers.test.ts`. One case per
// rule, in the order `drawnBy` asks them.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node resolves the .ts file itself
import { FILES_PANE, copyKey, type Item, type Pane } from "./arrange.ts";
// @ts-ignore node resolves the .ts file itself
import { FILES, TEXT, drawnBy, endingOf, endingsText, nextWay, onceKey, viewerKey, viewersIn, viewersOf, wayLabel, whyOf, type Held, type Kind } from "./viewers.ts";

const eq = (a: unknown, b: unknown, what: string) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what}: ${JSON.stringify(a)} != ${JSON.stringify(b)}`);
};
const table: Kind = { kind: "tables:table", ext: "tables", title: "Table", opens: ["csv", "tsv"] };
const sheet: Kind = { kind: "sheets:sheet", ext: "sheets", title: "Sheet", opens: ["csv"] };
const folders: Kind = { kind: "ours:grid", ext: "ours", title: "A grid", opens: ["csv"], workspace: true };
const csv: Item = { id: "C:/p/a.csv", title: "a.csv" };
const pane = (items: Item[] = [csv], kind = "files:editor"): Pane => ({ id: "ed", session: "pane:ed", kind, items, item: items[0]?.id });
const held = (h: Partial<Held> = {}): Held => ({ kinds: [table], open: {}, once: {}, failed: [], ...h });
const draws = (h: Partial<Held>, item: Item = csv) => drawnBy(pane([item]), item, held(h));
const press = (way: string, folder?: boolean) => ({ [onceKey("ed", csv.id)]: { way, ...(folder ? { folder } : {}) } });

test("Viewers: the names written twice are the same", () => {
  eq([FILES, viewerKey(table.kind, "ed")], [FILES_PANE, copyKey({ ...pane(), kind: table.kind })], "arrange.ts and viewers.ts");
});

test("Viewers: a name's ending", () => {
  eq(["C:\\x\\Sales.CSV", "/a.b/Makefile", ".env", "plan.drawio.svg", "odd.", ""].map(endingOf), ["csv", null, "env", "svg", null, null], "last part, small letters");
});

test("Viewers 1: only the Files pane, only an ending somebody opens", () => {
  eq([drawnBy(pane([csv], "notes:board"), csv, held()), drawnBy(pane([]), undefined, held())], [null, null], "another pane, no item");
  eq([draws({}, { id: "a.rs", title: "a.rs" }), draws({ kinds: [] }), draws({}, { id: "A.CSV", title: "A.CSV" })], [null, null, "tables:table"], "no opener; nothing installed; capitals");
  eq(draws({}, { id: "x", title: "a.csv", props: { path: "C:/p/a.csv" } }), "tables:table", "by the path Files was given");
});
test("Viewers 2: what is not saved is Files', whatever was pressed", () => {
  eq(draws({ open: { csv: "tables:table" }, once: press("tables:table") }, { ...csv, dirty: true }), null, "dirty");
});
test("Viewers 3: changes or blame asked for is Files'", () => {
  eq(draws({ open: { csv: "tables:table" } }, { ...csv, props: { form: "changes" } }), null, "a form");
});
test("Viewers 4: a press on this file wins, a folder's viewer too", () => {
  eq([draws({ kinds: [table, folders], once: press("ours:grid", true) }), draws({ once: press(TEXT) })], ["ours:grid", null], "the folder's; Text");
  const taken = { ...table, workspace: true as const };
  eq([draws({ kinds: [taken], once: press("tables:table") }), draws({ once: press("tables:table", true) })], [null, "tables:table"], "a press on an installed one is no press on the folder's of the same id; the reverse leaves the one viewer");
});
test("Viewers 5 and 6: the person's choice", () => {
  eq(draws({ open: { csv: TEXT } }), null, "Text");
  eq(draws({ kinds: [table, sheet], open: { csv: "sheets:sheet" } }), "sheets:sheet", "one of two");
  eq([draws({ kinds: [table], open: { csv: "gone:x" } }), draws({ kinds: [table, sheet], open: { csv: "gone:x" } }), draws({ kinds: [], open: { csv: "gone:x" } })], ["tables:table", null, null], "a choice that is not here is as none");
  eq(draws({ kinds: [{ ...table, workspace: true }], open: { csv: "tables:table" } }), null, "a folder's extension with the id of the chosen one");
  eq(draws({ kinds: [table, sheet], open: { csv: "sheets:sheet" }, failed: ["sheets:sheet@ed"] }), null, "the chosen one failed: Text, not another");
});
test("Viewers 7 and 8: one viewer draws, two do not without a choice, a folder's never", () => {
  eq([draws({}), draws({ kinds: [table, sheet] }), draws({ kinds: [folders] }), draws({ kinds: [table, folders] })], ["tables:table", null, null, "tables:table"], "no choice");
  eq([draws({ failed: ["tables:table@ed"] }), draws({ failed: ["tables:table@other"] })], [null, "tables:table"], "failed in this pane, in another");
});

test("Viewers: a copy each, however many files", () => {
  const items = [csv, { id: "b.csv", title: "b.csv" }, { id: "c.tsv", title: "c.tsv" }, { id: "d.rs", title: "d.rs" }];
  eq([viewersIn(pane(items), held()), viewersIn(pane(items), held({ open: { csv: TEXT, tsv: TEXT } }))], [["tables:table"], []], "one, none");
});
test("Viewers: the ways of a file, in order and around", () => {
  const ways = [...viewersOf(csv, [folders, table, sheet]).map((k: Kind) => k.kind), TEXT];
  eq(ways, ["sheets:sheet", "tables:table", "ours:grid", TEXT], "the person's by title, the folder's, Text");
  eq([nextWay(ways, TEXT), nextWay(ways, "tables:table"), nextWay(ways, "ours:grid")], ["sheets:sheet", "ours:grid", TEXT], "around");
});
test("Viewers: words", () => {
  const long = "A".repeat(40);
  eq([wayLabel(table), wayLabel({ ...table, title: long }), wayLabel({ ...table, title: long }, true)], ["Table", `${"A".repeat(19)}…`, long], "a name on the switch, cut, whole");
  eq([wayLabel({ ...folders, title: "Text" }), wayLabel({ ...folders, title: long })], ["this folder's Text", `this folder's ${"A".repeat(11)}…`], "a folder's is said, whatever its title");
  eq([endingsText(["csv"]), endingsText(["csv", "tsv"]), endingsText(["csv", "tsv", "txt"])], [".csv", ".csv and .tsv", ".csv, .tsv and .txt"], "endings");
  eq([whyOf({ state: "stopped", detail: "It did not compile." }), whyOf({ state: "refused", detail: { why: "no reads" } }), whyOf({ state: "consent", detail: null }), whyOf({ state: "stopped", detail: "" })], ["It did not compile", "no reads", "it asks for more than you allowed", "stopped"], "why");
});
