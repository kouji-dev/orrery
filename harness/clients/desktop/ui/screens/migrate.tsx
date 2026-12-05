// The old ADE's projects and agents, asked once: the terminal's question (`migrationModel`) as a dialog.
import { cleanup, Text, View } from "nsh";
import { Button, Modal, Muted, keymap, palette } from "@getorrery/app/ui";
import { count, migrationModel, plural } from "app/migrate.js";

export function Migrate() {
  const { busy, r, skipped, answer } = migrationModel();
  cleanup(keymap.bind({ enter: () => answer(true), escape: () => answer(false) }, { when: "notEditing" }));
  return (
    <Modal
      title="Bring over your projects and agents?"
      width={520}
      onClose={() => answer(false)}
      footer={[<Button text="Not now" disabled={busy()} onPress={() => answer(false)} />, <Button text="Bring them over" kind="primary" disabled={busy()} onPress={() => answer(true)} />]}
    >
      <Text>
        <Text style={{ fontWeight: "600" }}>{`${plural(count(r().projects), "project")} · ${plural(count(r().agents), "agent")}`}</Text>
        <Text style={{ color: palette.d2 }}> from your previous Orrery</Text>
      </Text>
      {skipped().length ? (
        <View style={{ gap: 2 }}>
          <Muted>{`${skipped().length} skipped: their folders are gone`}</Muted>
          <Text style={{ numberOfLines: 2, fontSize: 12, color: palette.dd }}>{skipped().map((s: any) => s?.name ?? s).join(" · ")}</Text>
        </View>
      ) : null}
      <Muted>{busy() ? "Bringing them over…" : "They come into config-ade.toml. The old ADE keeps its own."}</Muted>
    </Modal>
  );
}
