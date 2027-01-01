// The script a page is asked with (views/in-page.ts, decision 0225), in a page of jsdom. jsdom lays nothing out: where a part
// is and what is under a point are given here, so a real page's scroll, zoom and boxes are not proven.
// @ts-expect-error jsdom has no types, and a test is not worth one more package.
import { JSDOM } from "jsdom";
import { afterEach, expect, it } from "vitest";
import { answer, script, type Answer, type Ask, type Mark } from "../views/pick";

const O = "http://localhost:3000";
const SIZE = { w: 800, h: 600 };
const KEY = Symbol.for("orrery.marks");
const ROW = (name: string) => `<li>${name} <button>Delete</button></li>`;
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let open: any[] = [];
afterEach(() => {
  for (const d of open) d.window.close();
  open = [];
});
let seq = 0;
type Put<T> = T extends unknown ? Omit<T, "n" | "o" | "w"> : never;
function page(body: string) {
  const dom = new JSDOM(`<!doctype html><body>${body}</body>`, { url: `${O}/cart`, runScripts: "outside-only", pretendToBeVisual: true });
  open.push(dom);
  const w = dom.window;
  Object.defineProperty(w, "innerWidth", { value: SIZE.w });
  Object.defineProperty(w, "innerHeight", { value: SIZE.h });
  const said: string[] = [];
  w.nsh = { postMessage: (text: string) => said.push(text) };
  w.Element.prototype.getBoundingClientRect = () => ({ left: 10, top: 10, right: 110, bottom: 40, width: 100, height: 30 });
  w.Element.prototype.scrollIntoView = () => {};
  /** Asks, and reads the answer as the pane does. */
  const ask = (what: Put<Ask>, more: Partial<Ask> = {}): Answer | null => {
    const q = { n: `q-${++seq}`, o: O, w: SIZE.w, ...what, ...more } as Ask;
    said.length = 0;
    w.eval(script(q));
    return said.length ? answer(said[said.length - 1], q, SIZE) : null;
  };
  /** The mark of a part, as a press on it makes one. */
  const markOf = (el: any): Mark => {
    w.document.elementFromPoint = () => el;
    const p = ask({ op: "part", x: 20, y: 20 })?.part;
    if (!p) throw new Error("no part");
    return { tag: p.tag, text: p.text, find: p.find, near: p.near };
  };
  const found = (mark: Mark) => ask({ op: "show", mark })?.mark?.as;
  return { w, doc: w.document, said, ask, markOf, found };
}

it("a part is found again or said gone, never guessed", () => {
  const rows = (names: string[]) => `<ul id="rows">${names.map(ROW).join("")}</ul>`;
  const list = page(rows(["Ada", "Bob"]));
  const bob = list.markOf(list.doc.querySelectorAll("button")[1]);
  expect(bob).toMatchObject({ tag: "button", text: "Delete", near: "Bob Delete" });
  expect(list.found(bob)).toBe("same");
  const now = (names: string[]) => {
    list.doc.body.innerHTML = rows(names);
    return list.found(bob);
  };
  expect(now(["New", "Ada", "Bob"])).toBe("moved");
  // The next row's button is at Bob's path now, and is not Bob's.
  expect(now(["Ada", "Cy"])).toBe("gone");
  expect(now(["Bob", "Bob"])).toBe("gone");

  const pay = page('<button id="pay">Pay 12.00</button>');
  const mark = pay.markOf(pay.doc.getElementById("pay"));
  pay.doc.getElementById("pay").textContent = "Pay 15.00";
  expect(pay.found(mark)).toBe("changed");

  const inside = page('<x-box id="box"></x-box>');
  const host = inside.doc.getElementById("box");
  const root = host.attachShadow({ mode: "open" });
  root.innerHTML = '<button class="go">Go</button>';
  root.elementFromPoint = () => root.firstElementChild;
  const go = inside.markOf(host);
  expect(go.find).toBe("#box >>> button.go");
  expect(inside.found(go)).toBe("same");

  // An agent's: its path alone, and only when it fits one part.
  const path = (find: string) => list.found({ tag: "", text: "", find, near: "" });
  expect([path("#rows"), path("#rows > li"), path("#none"), path("]")]).toEqual(["same", "gone", "gone", "gone"]);
});

it("the script does nothing on another origin and leaves nothing behind", async () => {
  const { w, doc, ask, said, markOf, found } = page(`<button id="pay" aria-label="&lt;/script&gt; &quot;it's&quot; \${x}">Pay</button>`);
  let live = 0;
  // Only what was made in the page is the script's: jsdom listens too, with functions of its own, once it is asked a selector.
  const own = (f: unknown) => (f instanceof w.Function ? 1 : 0);
  for (const t of [w, doc]) {
    const [add, remove] = [t.addEventListener.bind(t), t.removeEventListener.bind(t)];
    t.addEventListener = (...a: unknown[]) => ((live += own(a[1])), add(...a));
    t.removeEventListener = (...a: unknown[]) => ((live -= own(a[1])), remove(...a));
  }
  let watching = 0;
  w.MutationObserver = class {
    constructor(private heard: unknown) {}
    observe() {
      watching += own(this.heard);
    }
    disconnect() {
      watching -= own(this.heard);
    }
  };
  const mark = markOf(doc.getElementById("pay"));
  expect(mark.text).toBe(`</script> "it's" \${x}`);
  expect(found(mark)).toBe("same");

  expect(ask({ op: "marks", marks: [mark] }, { o: "http://localhost:4000" })).toBeNull();
  expect([live, watching, w[KEY]]).toEqual([0, 0, undefined]);

  ask({ op: "marks", marks: [mark] });
  await wait(100);
  // Both are seen while it follows, or the zeros here would prove nothing.
  expect(live).toBeGreaterThan(0);
  expect(watching).toBe(1);
  expect(JSON.parse(said[0]).marks).toEqual([{ as: "same", box: { x: 10, y: 10, w: 100, h: 30 } }]);
  ask({ op: "marks", marks: [] }, { n: "" });
  await wait(50);
  expect([live, watching, w[KEY], said.length]).toEqual([0, 0, undefined, 0]);

  // What ends a line in a program does not end the question.
  const odd: Ask = { n: "q", o: O, w: 800, op: "show", mark: { ...mark, near: 'a\u2028b\u2029"' } };
  const text = script(odd);
  expect(text).not.toMatch(/[\u2028\u2029]/);
  expect(JSON.parse(text.slice(text.lastIndexOf("})({") + 3, text.lastIndexOf(");true")))).toEqual(odd);
});

it("read gives text, headings and fields and no secret", () => {
  const SECRET = "s3cret-words";
  const { w, ask, said, doc } = page(`
    <h1 id="top">Cart</h1><p>Two things.</p>
    <label for="city">City</label><input id="city" value="Lyon">
    <input type="checkbox" id="gift" checked aria-label="Gift">
    <input type="password" id="shown" aria-label="Pass" value="${SECRET}">
    <input type="hidden" name="state" value="${SECRET}">
    <input autocomplete="cc-number" aria-label="Number" value="${SECRET}">
    <input autocomplete="one-time-code" aria-label="Six figures" value="${SECRET}">
    <input autocomplete="section-a new-password" aria-label="New" value="${SECRET}">
    <input name="api_token" value="${SECRET}"><textarea id="card-number">${SECRET}</textarea>`);
  // A textarea's words are text to jsdom, which has no innerText; a browser leaves them out.
  doc.getElementById("card-number").textContent = "";
  doc.getElementById("card-number").value = SECRET;
  // The eye of a password field makes it a text field.
  doc.getElementById("shown").type = "text";
  const got = ask({ op: "read" })!.read!;
  expect(said.join("")).not.toContain(SECRET);
  expect(got.text).toContain("Two things.");
  expect(got.headings).toEqual([{ level: 1, text: "Cart", find: "#top" }]);
  expect(got.fields[0]).toEqual({ label: "City", type: "text", value: "Lyon", filled: true, find: "#city" });
  expect(got.fields[1]).toEqual({ label: "Gift", type: "checkbox", filled: true, find: "#gift" });
  expect(got.fields).toHaveLength(9);
  for (const f of got.fields.slice(2)) expect([f.value, f.filled], f.label).toEqual([undefined, true]);
  expect(got.cut).toBe(false);

  w.document.body.innerHTML = `<p>${"word ".repeat(12_000)}</p>`;
  const long = ask({ op: "read" })!.read!;
  expect(long.text.length).toBeLessThanOrEqual(50_000);
  expect(long.cut).toBe(true);
});
