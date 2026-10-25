// The stock AG-UI client, unmodified, against a real kernel (harness decision
// 0072). Run by `orrery-cli`'s `serve` test, which starts the kernel:
//
//   node stock-agui.mjs <http endpoint> <session>
//
// Prints a JSON summary and exits 1 on anything a stock client would stumble
// on: a verifier error, a patch it could not apply, a field it stripped, a run
// that never ends.
import { HttpAgent } from "@ag-ui/client";

const [url, session] = process.argv.slice(2);
const complaints = [];
for (const level of ["warn", "error"]) {
  console[level] = (...args) => complaints.push(args.map(String).join(" ").slice(0, 300));
}

const agent = new HttpAgent({ url: `${url}/run`, threadId: session });
agent.addMessage({ id: "u1", role: "user", content: "read Cargo.toml" });
let error = null;
const run = agent
  .runAgent({ runId: "stock" }, { onRunFailed: ({ error: e }) => (error ??= String(e?.message ?? e)) })
  .then(
    () => "ended",
    (e) => ((error ??= String(e?.message ?? e)), "failed"),
  );
const outcome = await Promise.race([run, new Promise((r) => setTimeout(() => r("never ended"), 30_000))]);

const roles = agent.messages.map((m) => m.role);
const summary = { outcome, error, complaints, roles, state: Object.keys(agent.state ?? {}) };
process.stdout.write(`${JSON.stringify(summary)}\n`);
const ok =
  outcome === "ended" && error === null && complaints.length === 0 && roles.includes("assistant") && roles.includes("tool");
process.exit(ok ? 0 : 1);
