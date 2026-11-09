/**
 * `<App>` — the only thing that holds a session.
 *
 * It subscribes once, feeds every frame to a `SurfaceStore` from
 * `@getorrery/client`, and hands components plain data. Interaction bubbles back
 * up here, because a client never writes state: a person's edit leaves as an
 * `intent` the kernel validates.
 *
 * The screen is §6.4's hybrid. Settled turns go into `<Static>`, which prints
 * them once into native scrollback and never redraws them, so selection and
 * scrolling stay the terminal's. Only the live turn, the consent bar, the
 * footer and the composer are redrawn.
 */

import { roleColour } from "./theme.js";
import { Box, Static, Text, useApp, useInput, useStdout } from "ink";
import { useCallback, useEffect, useRef, useState, type ReactElement } from "react";

import { printable, session as sessionCells } from "@getorrery/cells";
import { DETACHED_TURN, SurfaceStore, type Frame } from "@getorrery/client";

import { Composer } from "./composer.js";
import { ConsentBar } from "./consent.js";
import { focusOf, pendingPrompt, type Focus } from "./focus.js";
import { Footer, type Usage } from "./footer.js";
import { Fullscreen, anyRunning, declaresFullscreen, prewarm } from "./fullscreen.js";
import { foldData } from "./data.js";
import { Row, type ThemeKind, detectTheme } from "./paint.js";
import { Turn } from "./turn.js";
import { withSegments } from "./segments.js";

/**
 * Everything this client can ask a kernel to do.
 *
 * `AguiSession` from `@getorrery/client` satisfies it; so does a fixture-backed
 * fake, which is how every test here runs without a model or a socket.
 */
export interface Connection {
  /** The event stream. Ends when the kernel hangs up. */
  frames(): AsyncIterable<Frame>;
  /** Re-attach, replaying from `since`. */
  attach(session: string, since?: number): Promise<void>;
  /** Start a turn. */
  submit(text: string): Promise<unknown>;
  /** Stop one. */
  cancel(turn: string): Promise<void>;
  /** Answer a consent prompt. */
  answer(prompt: string, answer: string): Promise<void>;
  /** Send what a surface produced. */
  intent(surface: string, value: unknown): Promise<void>;
  /** An action on a node of the UI document (decision 0002). */
  uiIntent?(node: string, action: string, value: unknown): Promise<void>;
  /** Run a command the host owns: `/model`, `/providers`, `/help`. */
  command?(name: string, args?: string): Promise<void>;
  /**
   * The context API's `watch` (decision 0016): one key of one extension, its
   * value now and each change. Resolves to `stop()`.
   */
  watch?(ext: string, key: string, onChange: (value: unknown) => void): Promise<() => Promise<void>>;
  /**
   * This client's connection (decision 0058), as the HelloAck or
   * `x-orrery-conn` gave it. Absent: `0`, the client the host linked itself.
   */
  readonly conn?: number;
}

/** What `<App>` needs. */
export interface AppProps {
  connection: Connection;
  /** The session to re-attach to after a gap. */
  session?: string;
  /** Column budget. Defaults to the terminal's width. */
  width?: number;
  /** Called once the frame stream ends. Tests wait on this. */
  onDrained?: (store: SurfaceStore) => void;
  /** Rows. Defaults to the terminal's height. */
  height?: number;
  /** The palette, fullscreen. `ORRERY_THEME`, `NO_COLOR` and `TERM` decide when absent. */
  theme?: ThemeKind;
  /** Called on the way out of fullscreen with the exit summary to print. */
  onLeave?: (summary: string) => void;
}

/** The whole client. */
export function App({
  connection,
  session,
  width,
  height,
  theme,
  onLeave,
  onDrained,
}: AppProps): ReactElement {
  const { stdout } = useStdout();
  const columns = width ?? stdout?.columns ?? 80;
  const rows = height ?? stdout?.rows ?? 24;
  const storeRef = useRef<SurfaceStore>(null as unknown as SurfaceStore);
  if (storeRef.current === null) storeRef.current = new SurfaceStore();
  const store = storeRef.current;
  const size = useRef({ columns, rows, theme });
  size.current = { columns, rows, theme };

  const [, bump] = useState(0);
  // A container session's setup (decision 0046 §3): the store does not keep
  // it, so it is folded here, from the first event until a turn starts.
  const setupRef = useRef<sessionCells.SetupView>(sessionCells.emptySetup());
  const [usage, setUsage] = useState<Usage | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  // The theme extension's `current`, watched like any extension's state
  // (decision 0016). Refused when none is declared: then there is none.
  const [extTheme, setExtTheme] = useState<string | null>(null);
  useEffect(() => {
    let stop: (() => Promise<void>) | null = null;
    let alive = true;
    connection
      .watch?.("theme", "current", (v) => {
        if (alive) setExtTheme(typeof v === "string" ? v : null);
      })
      .then((s) => {
        if (alive) stop = s;
        else s().catch(() => {});
      })
      .catch(() => {});
    return () => {
      alive = false;
      // best effort: on unmount the host may already be gone (a closed
      // server, a dropped relay) — a failed unwatch must not surface as an
      // unhandled rejection
      stop?.().catch(() => {});
    };
    // Once, as the subscription above.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        for await (const frame of connection.frames()) {
          if (!alive) return;
          const before = store.state().last_seq;
          const custom = frame as { type: string; name?: string; value?: unknown };
          if (custom.type === "CUSTOM" && custom.name === sessionCells.SETUP_EVENT) {
            setupRef.current = sessionCells.applySetup(setupRef.current, custom.value);
          }
          // `/data` (decision 0092 §4): the store keeps `/ui` only.
          foldData(store, frame);
          const changes = store.apply(frame);
          for (const change of changes) {
            if (change.kind === "turn-started" && change.turn !== DETACHED_TURN) {
              setupRef.current = sessionCells.setupTurnStarted(setupRef.current);
            }
            if (change.kind !== "gap-detected") continue;
            setNotice(`lost frames ${change.expected}…${change.got - 1}; re-attaching`);
            // `since` is the last seq this client actually saw, never the one
            // it missed: the kernel replays from there.
            if (session) void connection.attach(session, before ?? undefined);
          }
          if (frame.type === "RUN_FINISHED") {
            const result = (frame as { result?: unknown }).result as Usage | null | undefined;
            if (result && typeof result === "object") setUsage(result);
          }
          // Your own components render here, outside React: on this frame, not a tick later.
          prewarm(store, size.current.columns, size.current.rows, size.current.theme ?? detectTheme());
          bump((n) => n + 1);
        }
      } finally {
        if (alive) onDrained?.(store);
      }
    })();
    return () => {
      alive = false;
    };
    // The subscription is made once, on purpose: a re-subscribe would replay.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const state = store.state();
  const settled = state.turns.filter((t) => t.settled);
  const live = state.live === null ? null : (store.turn(state.live) ?? null);
  const prompt = pendingPrompt(state);

  const onIntent = useCallback(
    (surface: string, value: unknown) => {
      void connection.intent(surface, value);
    },
    [connection],
  );

  const onAnswer = useCallback(
    (id: string, answer: string) => {
      void connection.answer(id, answer);
    },
    [connection],
  );

  const onSubmit = useCallback(
    (text: string) => {
      void connection.submit(text);
    },
    [connection],
  );

  // Esc stops whatever runs (decision 0005): every turn not yet settled, and
  // a flow's run the host answers to by any id.
  const onCancel = useCallback(() => {
    const running = store
      .state()
      .turns.filter((t) => !t.settled && t.id !== DETACHED_TURN)
      .map((t) => t.id);
    const ids = running.length > 0 ? running : live ? [live.id] : [];
    for (const id of ids) void connection.cancel(id);
  }, [connection, live, store]);

  // ^D, `/quit`: leave. Leaving is not cancelling (decision 0028): nothing
  // is stopped from here — the host closes what runs, it ends `closed`, and
  // `orrery --continue` carries it on.
  const { exit } = useApp();
  const leaving = useRef(false);
  const leave = useCallback(() => {
    if (leaving.current) return;
    leaving.current = true;
    exit();
  }, [exit]);
  const fullscreen = declaresFullscreen(state);
  // Fullscreen, the screen has every key, ^D included.
  useInput((input, key) => {
    if (fullscreen || !(key.ctrl && input === "d")) return;
    leave();
  });

  // Ctrl+O, outside fullscreen: the live turn's reasoning, open or folded.
  const [openLive, setOpenLive] = useState(false);
  useInput(
    (input, key) => {
      if (key.ctrl && input === "o") setOpenLive((o) => !o);
    },
    { isActive: !declaresFullscreen(store.state()) },
  );

  const onCommand = useCallback(
    (name: string, args?: string) => {
      if (connection.command) void connection.command(name, args);
      else void connection.submit(args ? `/${name} ${args}` : `/${name}`);
    },
    [connection],
  );

  const onAct = useCallback(
    (node: string, action: string, value: unknown) => {
      void connection.uiIntent?.(node, action, value);
    },
    [connection],
  );

  // The host declared the screen: draw it (decision 0002).
  if (fullscreen) {
    return (
      <Fullscreen
        store={store}
        width={columns}
        height={rows}
        onSubmit={onSubmit}
        onCommand={onCommand}
        onCancel={onCancel}
        onIntent={onIntent}
        onAnswer={onAnswer}
        onAct={onAct}
        onExit={leave}
        onLeave={onLeave}
        theme={theme ?? detectTheme()}
        themeNamed={theme !== undefined || Boolean(process.env["ORRERY_THEME"])}
        extTheme={extTheme}
        setup={setupRef.current}
        conn={connection.conn ?? 0}
      />
    );
  }

  const conn = connection.conn ?? 0;
  const focus: Focus = focusOf(prompt, live, conn);
  // The session's own rows: its setup while it comes up, its live changes
  // once it streams them (decision 0046 §3, §6).
  const kind = theme ?? detectTheme();
  const mono = kind === "mono";
  const sessionRows = [
    ...sessionCells.setupLines(setupRef.current, columns, mono),
    ...(state.changes ? sessionCells.changesLines({ changes: state.changes, machine: null, git: sessionCells.gitOutcome(state.turns) }, columns, mono) : []),
  ];

  return (
    <Box flexDirection="column">
      <Static items={settled}>
        {(turn) => <Turn key={turn.id} turn={withSegments(turn, store)} width={columns} />}
      </Static>
      {live ? (
        <Turn
          turn={withSegments(live, store)}
          width={columns}
          active={focus === "surface"}
          open={openLive}
          conn={conn}
          onIntent={onIntent}
        />
      ) : null}
      {notice ? <Text color={roleColour("attn")}>{printable(notice)}</Text> : null}
      {sessionRows.map((line, i) => (
        <Row key={`session-${i}`} line={line} w={columns} kind={kind} now={0} />
      ))}
      {prompt ? (
        <ConsentBar
          prompt={prompt}
          width={columns}
          active={focus === "consent"}
          onAnswer={onAnswer}
          onCancel={onCancel}
        />
      ) : null}
      <Footer usage={usage} live={live?.id ?? null} gaps={state.gaps.length} width={columns} ext={store.extStatus()} notices={store.notices()} />
      <Composer
        active={focus === "composer"}
        onSubmit={onSubmit}
        onCommand={connection.command ? onCommand : undefined}
        onCancel={onCancel}
        busy={anyRunning(state)}
      />
    </Box>
  );
}
