// Add-ons' details (board: Add-ons §06): what the list and the installed copy know of one extension, both install
// commands when the list names npm, and what it may do. Enter or a press on a row opens it; ← All goes back.
import { Text, View } from "nsh";
import { Badge, Muted, ds, palette, fs, radius } from "@getorrery/app/ui";
import { AGENT, WORKSPACE, type Row as Ext } from "app/extensions.js";
import { endingsText } from "../viewers.js";
import { GroupLine, Grants } from "./addons-run.js";

/** One line of the facts: a dim label, then its value in mono; left out when the value is empty. */
function Fact(p: { k: string; v: string }) {
  return p.v ? (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 10 }}>
      <Text style={{ width: 72, flexShrink: 0, fontSize: 12, color: palette.d }}>{p.k}</Text>
      <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d2 }}>{p.v}</Text>
    </View>
  ) : null;
}

/** A command a person can type, with what it is. */
function Command(p: { k: string; v: string }) {
  return (
    <View style={{ flexDirection: "row", alignItems: "center", gap: 10, paddingVertical: 5, paddingHorizontal: 10, borderRadius: radius.sm, backgroundColor: palette.bar }}>
      <Text style={{ width: 56, flexShrink: 0, fontSize: 12, color: palette.d }}>{p.k}</Text>
      <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, fontFamily: ds.mono, fontSize: 12, color: palette.ink }}>{p.v}</Text>
    </View>
  );
}

function Heading(p: { text: string }) {
  return <Text style={{ fontSize: 12, fontWeight: "600", color: palette.d2, paddingTop: 4 }}>{p.text}</Text>;
}

/** The details' body: its state, its facts, how to install it, and what it may do. */
export function Details(p: { r: Ext }) {
  const r = p.r;
  const state = r.update ? `↑ ${r.version} in the list` : r.installed ? `● installed · ${r.loaded === false ? "unloaded" : "loaded"}` : "○ not installed";
  return (
    <View accessibilityLabel={`Details of ${r.title}`} style={{ gap: 8, flexGrow: 1, flexBasis: 0, minHeight: 0 }}>
      <View style={{ flexDirection: "row", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
        <Text style={{ fontSize: fs.meta, color: r.update ? palette.ac : r.installed ? palette.ok : palette.d }}>{state}</Text>
        {r.kinds.map((k) => (
          <Badge text={k} />
        ))}
        {r.builtin ? <Badge text="Comes with Orrery" tint="ac" /> : null}
        {r.dev ? <Badge text="dev" tint="at" /> : null}
      </View>
      {r.workspace ? <GroupLine name="Workspace" sentence={WORKSPACE} /> : null}
      {r.agent ? <GroupLine name="Orrery agent" sentence={AGENT} /> : null}
      <View style={{ gap: 4 }}>
        <Fact k="author" v={r.builtin && !r.author ? "Orrery" : r.author} />
        <Fact k="runtime" v={r.runtime} />
        <Fact k="opens" v={r.opens?.length ? `${endingsText(r.opens)} files` : ""} />
        <Fact k="source" v={r.source} />
        <Fact k="kinds" v={r.kinds.join(", ")} />
        <Fact k="tags" v={r.keywords.join(", ")} />
        <Fact k="npm" v={r.npm} />
        <Fact k="added" v={r.added} />
        <Fact k="updated" v={r.updated} />
        <Fact k="folder" v={r.dir} />
      </View>
      <Heading text="Install" />
      <Command k="release" v={`orrery install ${r.id}`} />
      {r.npm ? <Command k="npm" v={`orrery install npm:${r.npm}`} /> : null}
      {r.builtin ? <Muted style={{ fontSize: fs.meta }}>{`Removed, it comes back with orrery install ${r.id}.`}</Muted> : null}
      <Heading text="It may" />
      <Grants r={r} />
    </View>
  );
}
