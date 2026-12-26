/**
 * What must pass before the web app ships, the same on a PC and in CI: types, unit tests, the
 * production build, then the mocked end-to-end specs (offline and chart on that build).
 * No server, no relay, no network. Stops at the first failure.
 */
import { spawnSync } from "node:child_process";

const SPECS = ["offline", "chart", "phone", "push", "sign-in", "pair"].map((s) => `e2e/${s}.spec.ts`);
const steps = ["pnpm run typecheck", "pnpm exec vitest run", "pnpm run build", `pnpm exec playwright test ${SPECS.join(" ")}`];

for (const step of steps) {
  console.log(`\n> ${step}`);
  // The build step just made dist/: the specs use it instead of building again.
  const { status } = spawnSync(step, { cwd: new URL("..", import.meta.url), stdio: "inherit", shell: true, env: { ...process.env, OFFLINE_E2E_NO_BUILD: "1" } });
  if (status !== 0) {
    console.error(`gate: \`${step}\` failed`);
    process.exit(status ?? 1);
  }
}
