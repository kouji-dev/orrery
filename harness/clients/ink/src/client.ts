/**
 * The client as a library (decision 0093): `createClient()`, your own
 * components, `run()`.
 *
 * ```tsx
 * import { createClient, type ComponentProps } from "@getorrery/client-ink";
 * import { Text } from "ink";
 *
 * const Gantt = ({ props }: ComponentProps) => <Text>gantt: {JSON.stringify(props)}</Text>;
 * createClient({ components: { "acme.gantt": Gantt } }).run();
 * ```
 *
 * A component draws a `custom` node or surface whose `kind` it is registered
 * under, from its props, at the width its place gives it. A kind nobody
 * registered keeps the fallback order: the sender's fallback, then the text
 * form (decision 0086). `createClient()` with no components is the shipped
 * client.
 *
 * Limits:
 * - The registry is per process: one set of components for the client's life.
 *   A second `createClient` naming a kind already registered to another
 *   component is refused.
 * - In the full screen and inside a catalog component, a component is drawn as
 *   rows, rendered once per kind, width and props by a throwaway Ink instance:
 *   a named colour becomes the theme's role (red, green, yellow, blue,
 *   magenta, cyan, gray), an RGB or 256 colour is kept as given, and bold,
 *   dim, italic, underline, strikethrough and inverse stay. Mono drops the
 *   colours. Inline (no full screen) it is drawn as React.
 * - It is on the first frame after the frame that carries it. A width change
 *   (a resize, a pane that opens) draws the fallback for one frame, then the
 *   component.
 * - Props are keyed by their JSON: a component reading anything but its props
 *   and width (a clock, a file) is not redrawn until they change.
 * - It draws only in this client; the ADE, Cloud web and the ratatui TUI draw
 *   the fallback.
 */

import { createInterface } from "node:readline";

import { DRAWS } from "./draws.js";
import { main, Misconfigured } from "./index.js";
import { componentLines, registerRenderer, rendererFor, type CustomRenderer } from "./registry.js";

/** What a component is handed: the node's `props`, its width, and its kind. */
export type { CustomProps as ComponentProps } from "./registry.js";

/** What `createClient` takes. */
export interface ClientOptions {
  /** Your components, keyed by element id (`<ext>.<name>`). */
  components?: Record<string, CustomRenderer>;
}

/** Your own client: ours, plus the components you registered. */
export interface Client {
  /**
   * Run as the host's client process (or against `--endpoint`), or answer
   * the install-time fixture probe under `ORRERY_CONFORMANCE=1`. Exits the
   * process when done: 2 when misconfigured, 1 when the kernel would not talk.
   */
  run(argv?: string[], env?: NodeJS.ProcessEnv): Promise<void>;
}

/**
 * Register `components` for this process and return the client.
 *
 * @throws Misconfigured, a sentence with the fix: a key that is not an
 * element id (`<ext>.<name>`), or one already registered to another component.
 */
export function createClient(options: ClientOptions = {}): Client {
  // An object's keys cannot repeat: "twice" is a second `createClient`.
  const components = Object.entries(options.components ?? {});
  for (const [kind, component] of components) {
    const dot = kind.indexOf(".");
    if (dot <= 0 || dot === kind.length - 1) {
      throw new Misconfigured(
        `component \`${kind}\` is not an element id: name it \`<ext>.<name>\`, as its \`[[provides.elements]] id\` is (e.g. \`acme.gantt\`)`,
      );
    }
    const had = rendererFor(kind);
    if (had && had !== component) {
      throw new Misconfigured(`component \`${kind}\` is registered twice: keep one \`"${kind}": …\` in one createClient`);
    }
    if (typeof component !== "function" && typeof component !== "object") {
      throw new Misconfigured(`component \`${kind}\` is not a React component: pass a function \`({ props, width }) => <Text>…</Text>\``);
    }
  }
  for (const [kind, component] of components) registerRenderer(kind, component);
  return { run };
}

/** `createClient().run`: start, and leave the process with the right code. */
async function run(argv = process.argv.slice(2), env = process.env): Promise<void> {
  if (env["ORRERY_CONFORMANCE"] === "1") {
    await probe();
    process.exit(0);
  }
  try {
    await main(argv, env);
    // Leaving is leaving (decision 0028): an open subscription must not keep
    // the process — and the host waiting on it to close the run — alive.
    // Exit once what was written is flushed.
    process.stdout.write("", () => process.exit(0));
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    process.stderr.write(`orrery ink: ${message}\n`);
    if (env["ORRERY_DEBUG"] && error instanceof Error) process.stderr.write(`${error.stack ?? ""}\n`);
    // 2 is "you configured it wrong"; 1 is "the kernel would not talk to me".
    process.exit(error instanceof Misconfigured ? 2 : 1);
  }
}

/**
 * One fixture case: null when this client draws `element` from `props`, else
 * why not. A registered component draws its kind; the rest of `DRAWS` is
 * proved by this package's own suite.
 */
export function probeCase(element: string, props: unknown): string | null {
  if (rendererFor(element)) {
    try {
      componentLines(element, (props ?? {}) as Record<string, unknown>, 60);
      return null;
    } catch (error) {
      return error instanceof Error ? error.message : String(error);
    }
  }
  return DRAWS.includes(element) ? null : `ink draws no \`${element}\`: register a component for it with createClient`;
}

/** The fixture probe: one `{element, case, props}` line in, one `{element, case, ok}` line out, until stdin ends. */
async function probe(): Promise<void> {
  for await (const line of createInterface({ input: process.stdin })) {
    let c: { element?: string; case?: unknown; props?: unknown };
    try {
      c = JSON.parse(line) as typeof c;
    } catch {
      continue;
    }
    const element = c.element ?? "";
    const error = probeCase(element, c.props);
    process.stdout.write(`${JSON.stringify(error === null ? { element, case: c.case, ok: true } : { element, case: c.case, ok: false, error })}\n`);
  }
}
