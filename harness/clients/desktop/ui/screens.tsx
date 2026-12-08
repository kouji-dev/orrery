// The shell's screens over the body: which one is open (`screen()`), each in its own file under `screens/`.
import { effect, View } from "nsh";
import { active, screen } from "app/state.js";
import { type Wired } from "app/wiring.js";
import { H, W, terminalSize } from "./shell.js";
import { NewAgent } from "./screens/new-agent.js";
import { Quit, Send, Stop } from "./screens/confirm.js";
import { Palette } from "./screens/palette.js";
import { runOwn } from "./keybind.js";
import { Migrate, checkMigrations } from "./screens/migrate.js";
import { Addons } from "./screens/addons.js";
import { AddMachine, Machines } from "./screens/machines.js";
import { Settings } from "./screens/settings.js";
import { GoTo } from "./screens/goto.js";
import { LayoutDialog } from "./screens/layout.js";
import { Welcome, checkWelcome, welcomeDue } from "./screens/welcome.js";
import { checkNews, news } from "./screens/whats-new.js";
import { Changelog, openNews } from "./screens/changelog.js";

/**
 * Decides when Welcome and What's new open by themselves. Called once by the shell, which is always there:
 * `Screens` is mounted only while a screen is open, so a check made inside it never ran with none open.
 */
export function watchScreens() {
  checkWelcome();
  checkNews();
  checkMigrations();
  effect(() => {
    // The app's first-run Start (after the old ADE's question): Welcome once, else nothing (the empty state offers
    // New session). Null: not known yet, so it waits.
    if (screen() === "start" && welcomeDue() !== null) screen.set(welcomeDue() ? "welcome" : null);
    // What's new after an update waits until no other screen is open: the changelog, the versions crossed marked new.
    else if (screen() === null && news()) openNews();
  });
}

export function Screens(p: { wired: Wired }) {
  const s = () => screen();
  // The desktop's own commands (commit, push, the graph, Performance, split) are not the app's to run.
  const run = (what: string) => {
    screen.set(null);
    if (!runOwn(what)) p.wired.runCommand(what);
  };
  // The boards draw every screen as a dialog over the whole window, its backdrop dimming the shell behind it.
  return (
    <View style={{ position: "absolute", left: 0, top: 0, width: W(), height: H() }}>
      {s() === "migrate" ? (
        <Migrate />
      ) : s() === "welcome" ? (
        <Welcome />
      ) : s() === "whats-new" ? (
        <Changelog />
      ) : s() === "new-agent" ? (
        <NewAgent
          first={false}
          size={terminalSize}
          opened={(i) => {
            active.set(i);
            screen.set(null);
          }}
        />
      ) : s() === "extensions" ? (
        <Addons />
      ) : s() === "close" ? (
        <Stop index={p.wired.closing} />
      ) : s() === "quit" ? (
        <Quit />
      ) : s() === "send" ? (
        <Send />
      ) : s() === "machines" ? (
        <Machines />
      ) : s() === "machine-add" ? (
        <AddMachine />
      ) : s() === "settings" ? (
        <Settings />
      ) : s() === "goto" ? (
        <GoTo run={run} open={p.wired.openView} />
      ) : s() === "layout" ? (
        <LayoutDialog />
      ) : s() === "commands" || s() === "keys" ? (
        <Palette kind={s() as "commands" | "keys"} run={run} />
      ) : null}
    </View>
  );
}
