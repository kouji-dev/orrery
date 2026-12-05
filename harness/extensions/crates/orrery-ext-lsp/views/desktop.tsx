// The Editor tab on the desktop: the same file, keys and language server as the terminal's (`./panel`, `./intel`),
// drawn with the desktop's kit. A header names the file, the caret's place and the server (starting, indexing),
// with Hover, Definition, References, Outline and Symbols; problems are marked in the text and listed under it (a
// click goes to the line); the hover is a card over the text; Outline and Symbols are a list beside it, with a
// filter or a search field, a click going to the place.

import type { Agent } from "@getorrery/app";
import { Button, Chip, Close, computed, ds, Empty, Field, Icon, Notice, palette, Row, Scroll, Text, tone, View } from "@getorrery/app/ui";
import { baseName, hoverLines, type Caret, type Diagnostic, type Problem } from "./editor";
import type { Intel } from "./intel";

type Settable<T> = { (): T; set(value: T): void };

export default function EditorDesktop(p: {
  agent: () => Agent | undefined;
  path: () => string | undefined;
  typed: Settable<string>;
  asking: Settable<boolean>;
  base: () => string | undefined;
  problem: () => Problem | undefined;
  dirty: () => boolean;
  caret: () => Caret | undefined;
  openTyped: () => void;
  save: () => void;
  reopen: () => void;
  editor: (path: string, style?: Record<string, unknown>) => unknown;
  ls: Intel;
}) {
  const ls = p.ls;
  const tint: Record<Diagnostic["severity"], string | undefined> = { error: tone("er"), warning: tone("at"), info: tone("ch"), hint: tone("d") };
  // Made once per change: the Editor's ref must be the mounted one's.
  const view = computed(body);
  return <View style={{ flexGrow: 1, flexDirection: "column", backgroundColor: ds.bg, fontFamily: ds.ui, fontSize: 13 }}>{view()}</View>;

  function body() {
    if (p.asking() || !p.path()) return openForm();
    const path = p.path()!;
    const name = baseName(path);
    if (p.base() === undefined)
      return p.problem() ? (
        <View style={{ padding: 12, gap: 8, alignItems: "flex-start" }}>
          <Notice kind="er" text={`${name}: ${p.problem()!.why}`} />
          <Text style={{ color: palette.d2 }}>{p.problem()!.fix}</Text>
          <Button text="Open another" onPress={p.reopen} />
        </View>
      ) : (
        <Text style={{ padding: 16, color: palette.d }}>{`Reading ${name}…`}</Text>
      );
    return (
      <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "column" }}>
        {header(name)}
        {p.problem() ? (
          <View style={{ padding: 8 }}>
            <Notice kind="er" text={`${p.problem()!.why} ${p.problem()!.fix}`} />
          </View>
        ) : null}
        <View style={{ flexGrow: 1, flexBasis: 0, flexDirection: "row" }}>
          <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "column" }}>
            {p.editor(path)}
            {ls.hover() !== undefined ? hoverCard() : null}
          </View>
          {ls.side() ? sideList() : null}
        </View>
        {ls.note() ? (
          <View style={{ padding: 8 }}>
            <Notice kind="info" text={ls.note()} />
          </View>
        ) : null}
        {problems()}
      </View>
    );
  }

  function openForm() {
    const a = p.agent();
    return (
      <View style={{ flexGrow: 1, justifyContent: "center", alignItems: "center", padding: 24 }}>
        <View style={{ width: 440, gap: 10 }}>
          <Empty text="Open a file" icon="file" body={a ? `A path inside ${a.cwd}, or an absolute one.` : "An absolute path: no agent is open."} />
          <Field
            value={p.typed()}
            onChange={({ value }: { value: string }) => p.typed.set(value)}
            onSubmit={p.openTyped}
            submitBehavior="submit"
            placeholder="src/main.ts"
            accessibilityLabel="The file to open"
            autoFocus
          />
          <View style={{ flexDirection: "row", gap: 8 }}>
            <Button text="Open" kind="primary" size="sm" onPress={p.openTyped} />
            {p.path() ? <Button text="Back" size="sm" onPress={() => p.asking.set(false)} /> : null}
          </View>
        </View>
      </View>
    );
  }

  function header(name: string) {
    const at = p.caret();
    return (
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: 34, gap: 6, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Icon name="file" size={14} />
        <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, color: palette.ink }}>{name}</Text>
        <Text style={{ fontSize: 12, color: p.dirty() ? tone("at") : palette.dd }}>{p.dirty() ? "modified" : "saved"}</Text>
        <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>
          {`${at ? `Ln ${at.line + 1}, Col ${at.column + 1}` : ""}${ls.statusLine() ? `  ·  ${ls.statusLine()}` : ""}`}
        </Text>
        <Button text="Hover" icon="info" size="sm" kind="ghost" onPress={() => void ls.showHover()} />
        <Button text="Definition" icon="arrow-right" size="sm" kind="ghost" onPress={() => void ls.definition()} />
        <Button text="References" icon="link" size="sm" kind="ghost" onPress={() => void ls.references()} />
        <Chip text="Outline" on={ls.side() === "outline"} onPress={ls.toggleOutline} />
        <Chip text="Symbols" on={ls.side() === "search"} onPress={() => (ls.side() === "search" ? ls.side.set(null) : ls.openSearch())} />
        <Button text="Save" icon="download" size="sm" disabled={!p.dirty()} onPress={p.save} />
      </View>
    );
  }

  /** The hover: a card over the text's top right, the server's markdown as text. */
  function hoverCard() {
    return (
      <View
        style={{
          position: "absolute",
          top: 8,
          right: 16,
          width: 440,
          maxHeight: 280,
          flexDirection: "column",
          borderRadius: 8,
          borderWidth: 1,
          borderColor: ds.hair,
          backgroundColor: ds.panel,
          boxShadow: "0 8px 24px rgba(0,0,0,0.35)",
        }}
      >
        <View style={{ flexDirection: "row", alignItems: "center", height: 28, paddingLeft: 10, paddingRight: 4, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Text style={{ flexGrow: 1, fontSize: 12, fontWeight: "600", color: palette.d }}>Hover</Text>
          <Close onPress={() => ls.hover.set(undefined)} />
        </View>
        <Scroll style={{ flexShrink: 1 }}>
          <Text style={{ padding: 10, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{hoverLines(ls.hover()!, 40)}</Text>
        </Scroll>
      </View>
    );
  }

  /** Outline, references or the project's symbols, beside the text. */
  function sideList() {
    const s = ls.side()!;
    const title = s === "outline" ? "Outline" : s === "references" ? "References" : "Symbols in the project";
    return (
      <View style={{ width: 300, flexShrink: 0, flexDirection: "column", borderLeftWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <View style={{ flexDirection: "row", alignItems: "center", height: 30, paddingLeft: 10, paddingRight: 4, borderBottomWidth: 1, borderColor: ds.hair }}>
          <Text style={{ flexGrow: 1, fontSize: 12, fontWeight: "600", color: palette.d }}>{title}</Text>
          <Close onPress={() => ls.side.set(null)} />
        </View>
        {s === "references" ? null : (
          <View style={{ padding: 8 }}>
            <Field
              value={ls.query()}
              onChange={({ value }: { value: string }) => ls.type(value)}
              placeholder={s === "outline" ? "Filter symbols…" : "Search symbols by name…"}
              accessibilityLabel={s === "outline" ? "Filter the outline" : "Search the project's symbols"}
              autoFocus
            />
          </View>
        )}
        <Scroll style={{ flexGrow: 1, flexBasis: 0 }}>
          {ls.listState() ? (
            <Text style={{ padding: 12, color: palette.d }}>{ls.listState()}</Text>
          ) : (
            <View style={{ flexDirection: "column", paddingBottom: 8 }}>
              {ls.entries().map((e, i) => (
                <View style={{ flexDirection: "column" }}>
                  {e.group ? (
                    <Text style={{ paddingHorizontal: 10, paddingTop: 8, paddingBottom: 2, fontSize: 11, fontWeight: "600", color: palette.dd }}>{e.group.toUpperCase()}</Text>
                  ) : null}
                  <Row text={e.text} note={e.note} selected={i === ls.selected()} onPress={() => ls.pick(i)} />
                </View>
              ))}
            </View>
          )}
        </Scroll>
      </View>
    );
  }

  /** The diagnostics: a line, then (when any) the first few, a click going to the line. */
  function problems() {
    const items = ls.diagnostics();
    return (
      <View style={{ flexDirection: "column", flexShrink: 0, borderTopWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
        <Text style={{ numberOfLines: 1, minWidth: 0, paddingHorizontal: 12, paddingVertical: 6, fontSize: 12, color: palette.d }}>
          {ls.said() ?? "Asking the language server…"}
        </Text>
        {items.length ? (
          <Scroll style={{ maxHeight: 130 }}>
            {items.map((d) => (
              <View
                onPress={() => ls.goto(d.range.start)}
                hoverStyle={{ backgroundColor: palette.chip }}
                style={{ flexDirection: "row", alignItems: "center", height: 24, gap: 8, paddingHorizontal: 12, cursor: "pointer" }}
              >
                <Text style={{ width: 56, flexShrink: 0, fontSize: 11, fontWeight: "600", color: tint[d.severity] }}>{d.severity}</Text>
                <Text style={{ width: 40, flexShrink: 0, textAlign: "right", fontFamily: ds.mono, fontSize: 11, color: palette.dd }}>{String(d.line)}</Text>
                <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.d2 }}>{d.message}</Text>
              </View>
            ))}
          </Scroll>
        ) : null}
      </View>
    );
  }
}
