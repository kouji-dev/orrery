// The shell's screens over the body: which one is open (`screen()`), each in its own file under `screens/`.
import { effect, View } from "nsh";
import { ds } from "@getorrery/app/ui";
import { active, screen } from "app/state.js";
import { type Wired } from "app/wiring.js";
import { body, terminalSize } from "./shell.js";
import { NewAgent } from "./screens/new-agent.js";
import { Quit, Send, Stop } from "./screens/confirm.js";
import { Palette } from "./screens/palette.js";
import { Migrate } from "./screens/migrate.js";
import { Addons } from "./screens/addons.js";
import { AddMachine, Machines } from "./screens/machines.js";
import { Settings } from "./screens/settings.js";
import { GoTo } from "./screens/goto.js";
import { LayoutDialog } from "./screens/layout.js";
import { Welcome, checkWelcome, welcomeDue } from "./screens/welcome.js";
import { WhatsNew, checkNews, hasNotes, news } from "./screens/whats-new.js";

/**
 * Decides when Welcome and What's new open by themselves. Called once by the shell, which is always there:
 * `Screens` is mounted only while a screen is open, so a check made inside it never ran with none open.
 */
export function watchScreens() {
  checkWelcome();
  checkNews();
  effect(() => {
    // The first run's Start (after the old ADE's question) shows Welcome first, once.
    if (screen() === "start" && welcomeDue()) screen.set("welcome");
    // What's new waits until no other screen is open; with no notes it never opens.
    else if (screen() === null && news()) screen.set("whats-new");
    else if (screen() === "whats-new" && !hasNotes()) screen.set(null);
  });
}

export function Screens(p: { wired: Wired }) {
  const s = () => screen();
  return (
    <View style={{ position: "absolute", left: 0, top: body().y, width: body().w, height: body().h, backgroundColor: ds.bg }}>
      {s() === "migrate" ? (
        <Migrate />
      ) : s() === "welcome" ? (
        <Welcome />
      ) : s() === "whats-new" ? (
        <WhatsNew />
      ) : s() === "start" && welcomeDue() === null ? null : s() === "start" || s() === "new-agent" ? (
        <NewAgent
          first={s() === "start"}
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
        <GoTo run={p.wired.runCommand} open={p.wired.openView} />
      ) : s() === "layout" ? (
        <LayoutDialog />
      ) : s() === "commands" || s() === "keys" ? (
        <Palette kind={s() as "commands" | "keys"} run={p.wired.runCommand} />
      ) : null}
    </View>
  );
}
