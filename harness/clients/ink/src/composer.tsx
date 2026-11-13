/**
 * The input line.
 *
 * `^C` means *stop the turn*, not *kill the client*: a person who interrupts a
 * tool call has not asked to lose their transcript. Only a second `^C` with
 * nothing running exits, and `exitOnCtrlC` is off so Ink does not do it first.
 */

import { roleColour } from "./theme.js";
import { Box, Text, useApp, useInput } from "ink";
import { useState, type ReactElement } from "react";
import { type EditKey, type Typed, edit, homeEnd, insert, isDelete, useLastRead, vertical } from "./caret.js";

/**
 * A typed line, as what it asks for: `/name args` and `!command` are commands
 * the host runs; anything else is a message.
 */
export function parseLine(
  line: string,
): { kind: "command"; name: string; args?: string } | { kind: "message"; text: string } {
  if (line.startsWith("!") && line.length > 1) {
    return { kind: "command", name: "shell", args: line.slice(1).trim() };
  }
  // `/skill:<name>` is a command the host knows by its prefix (decision 0117).
  const slash = /^\/(skill:[A-Za-z0-9-]*|[A-Za-z0-9-]+)(?:\s+(.*))?$/.exec(line);
  if (slash) {
    const args = slash[2]?.trim();
    return args ? { kind: "command", name: slash[1]!, args } : { kind: "command", name: slash[1]! };
  }
  return { kind: "message", text: line };
}

/** The composer. */
export function Composer({
  active,
  busy,
  placeholder,
  masked = false,
  label,
  hint,
  width,
  onSubmit,
  onCommand,
  onCancel,
}: {
  active: boolean;
  /** Whether a turn is in flight: that is what `^C` cancels. */
  busy: boolean;
  /** What the empty box says: what the keys do right now. The host's words. */
  placeholder?: string;
  /** A secret: drawn as dots, never echoed. */
  masked?: boolean;
  /** What is being typed, drawn before the value: `Gemini API key ›`
   * (decision 0004). The host's words. */
  label?: string | null;
  /** A line under the input: what to type, what the keys do. The host's words. */
  hint?: string | null;
  /** Column budget: a label takes at most half of it. */
  width?: number;
  onSubmit: (text: string) => void;
  /** Where `/name args` goes, when this client can run commands. */
  onCommand?: (name: string, args?: string) => void;
  onCancel: () => void;
}): ReactElement {
  const [typed, setTyped] = useState<Typed>({ text: "", at: 0 });
  const value = typed.text;
  const [armed, setArmed] = useState(false);
  const { exit } = useApp();
  const lastRead = useLastRead();

  useInput(
    (input, key) => {
      if (key.ctrl && input === "c") {
        if (busy) {
          onCancel();
          setArmed(false);
          return;
        }
        if (armed) {
          exit();
          return;
        }
        setArmed(true);
        return;
      }
      setArmed(false);
      if (key.escape && busy) {
        onCancel();
        return;
      }
      // Shift+Enter, or Alt+Enter: a newline, not a submit.
      if (key.return && (key.shift || key.meta)) {
        setTyped((t) => insert(t, "\n"));
        return;
      }
      // Enter on its own is `key.return`. A terminal that delivers what was
      // typed and the Enter in one read - fast typing, a slow reader, ConPTY
      // on Windows - sends `hello\r` instead: the text before the break is
      // the line, and the break is the Enter.
      const broken = !key.return && !key.ctrl && /[\r\n]/.test(input);
      if ((key.return && !key.ctrl) || broken) {
        const text = insert(typed, broken ? (input.split(/[\r\n]/)[0] ?? "") : "").text.trim();
        setTyped({ text: "", at: 0 });
        if (!text) return;
        const parsed = masked ? { kind: "message" as const, text } : parseLine(text);
        if (parsed.kind === "command" && onCommand) onCommand(parsed.name, parsed.args);
        else onSubmit(text);
        return;
      }
      if (key.upArrow || key.downArrow) {
        const at = vertical(typed, key.upArrow);
        if (at !== null) setTyped((t) => ({ ...t, at }));
        return;
      }
      if (key.escape || key.tab) return;
      // A chord is never text: ctrl+a/e/w/u and alt+b/f edit, the rest do
      // nothing. (`meta` is read only on a letter and backspace: Ink sets it
      // for every escape sequence, Esc and the arrows included.)
      const read = lastRead.current;
      const k: EditKey | null =
        key.delete && isDelete(read)
          ? { code: "delete" }
          : (homeEnd(read) ??
            (key.backspace || key.delete
              ? { code: "backspace", alt: key.meta }
              : key.leftArrow || key.rightArrow
                ? { code: key.leftArrow ? "left" : "right", ctrl: key.ctrl }
                : input
                  ? { code: "char", ch: input, ctrl: key.ctrl, alt: key.meta }
                  : null));
      if (k) setTyped((t) => edit(t, k) ?? t);
    },
    { isActive: active },
  );

  const room = Math.max(1, Math.floor((width ?? 80) / 2));
  const lead = label ? `${label.length > room ? `${label.slice(0, room - 1)}…` : label} › ` : "› ";
  const cs = Array.from(masked ? "•".repeat(Array.from(value).length) : value);
  // The caret's place in code points, the same for the dots.
  const k = Array.from(value.slice(0, typed.at)).length;
  // On a character, the caret is that character inverted; at a line's end, a cell after it.
  const on = active && cs[k] !== undefined && cs[k] !== "\n";
  return (
    <Box flexDirection="column">
      <Box>
        <Text color={active ? roleColour("live") : roleColour("muted")}>{lead}</Text>
        {value ? <Text>{cs.slice(0, k).join("")}</Text> : null}
        {/* The caret: where typing goes, only while typing goes here. On an
            empty box it sits on the placeholder's first cell. */}
        {active ? <Text inverse>{!value && placeholder ? placeholder.slice(0, 1) : on ? cs[k] : " "}</Text> : null}
        {value ? <Text>{cs.slice(on ? k + 1 : k).join("")}</Text> : null}
        {!value && placeholder ? <Text dimColor>{active ? placeholder.slice(1) : placeholder}</Text> : null}
        {armed ? <Text dimColor> (^C again to quit)</Text> : null}
      </Box>
      {hint ? <Text dimColor>{`  ${hint}`}</Text> : null}
    </Box>
  );
}
