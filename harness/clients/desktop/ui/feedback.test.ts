// Send feedback's pure state under node, no dependency: `node --test harness/clients/desktop/ui/feedback.test.ts`
// (node 22.18+ strips the types). The shell's build skips `.test.` files; its tsconfig has no node types, hence the ignores.
// @ts-ignore node's own module
import { test } from "node:test";
// @ts-ignore node's own module
import assert from "node:assert/strict";
// @ts-ignore node resolves the .ts file itself
import { MAX, after, counter, emptyDraft, mailto, missing, onSend, plain, request } from "./feedback.ts";

const d = (more: object = {}) => ({ ...emptyDraft(), ...more });

test("Feedback: Send is off until a kind and a message, and says what is missing", () => {
  assert.equal(missing(d()), "Pick a kind and write a message");
  assert.equal(missing(d({ kind: "Bug report" })), "Write a message");
  assert.equal(missing(d({ message: "hi" })), "Pick a kind");
  assert.equal(missing(d({ kind: "Bug report", message: "   " })), "Write a message");
  assert.equal(missing(d({ kind: "Other", message: "hi" })), null);
  assert.equal(missing(d({ kind: "Elsewhere", message: "hi" })), "Pick a kind");
  assert.match(missing(d({ kind: "Other", message: "x".repeat(MAX + 1) }))!, /5,000/);
  assert.match(missing(d({ kind: "Other", message: "hi", email: "not an address" }))!, /name@example.com/);
  assert.equal(missing(d({ kind: "Other", message: "hi", email: "a@b" })), null);
});

test("Feedback: what Send does in each state", () => {
  const ready = d({ kind: "Feature request", message: "pin a session" });
  assert.equal(onSend(ready, "editing"), "send");
  assert.equal(onSend(ready, "failed"), "send");
  assert.equal(onSend(ready, "offline"), "send");
  assert.equal(onSend(ready, "sending"), "none");
  assert.equal(onSend(ready, "sent"), "none");
  assert.equal(onSend(d(), "editing"), "none");
});

test("Feedback: the request holds the kind, the text and the email only", () => {
  assert.deepEqual(request(d({ kind: "Bug report", message: "  it broke \n", email: "" })), { op: "send", kind: "Bug report", message: "it broke" });
  assert.deepEqual(request(d({ kind: "Other", message: "x", email: " a@b.c " })), { op: "send", kind: "Other", message: "x", email: "a@b.c" });
});

test("Feedback: the counter shows near the limit only", () => {
  assert.equal(counter("x".repeat(4499)), null);
  assert.equal(counter("x".repeat(4612)), "4,612 / 5,000");
});

test("Feedback: an answer leads to sent, failed or offline; none is a failure", () => {
  assert.deepEqual(after({ ok: true }), { phase: "sent", failure: null });
  assert.deepEqual(after({ ok: false, why: "W", fix: "F" }), { phase: "failed", failure: { why: "W", fix: "F" } });
  assert.equal(after({ ok: false, why: "W", fix: "F", offline: true }).phase, "offline");
  assert.equal(after(null).phase, "failed");
});

test("Feedback: copied and mailed text carry the kind, the message and the version line only", () => {
  const n = d({ kind: "Bug report", message: "tab lost", email: "me@x.y" });
  assert.equal(plain(n, "0.30.0", "Windows"), "[Orrery] Bug report\n\ntab lost\n\n--\nOrrery 0.30.0 · Windows");
  const url = mailto("to@example.com", n, "0.30.0", "Windows");
  assert.ok(url.startsWith("mailto:to@example.com?subject=%5BOrrery%5D%20Bug%20report&body="), url);
  assert.ok(decodeURIComponent(url.split("body=")[1]).endsWith("Orrery 0.30.0 · Windows"));
  assert.ok(!url.includes("me%40x.y"));
});
