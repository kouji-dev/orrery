// A path typed or picked: the kit's Field with a small button that opens the system's dialog (`orrery.pickPath`,
// `desktop/src/pick.rs`). Typing still works; a pick replaces the value with the absolute path, forward slashes.
import { host, View } from "nsh";
import { Field } from "@getorrery/app/ui";
import { SmallIcon } from "./bits.js";
import { explain } from "app/orrery.js";
import { say } from "app/state.js";

/**
 * `kind` picks a folder or a file; `onPick` gets the path chosen (never on Cancel). `remote` names the machine the
 * path is on: the dialog shows this computer only, so the button is off there and says to type the path. The rest
 * go to the Field.
 */
export function PathField(p: {
  kind: "folder" | "file";
  value: string;
  onPick: (path: string) => void;
  remote?: string | null;
  label?: string;
  onChange?: (e: any) => void;
  onSubmit?: () => void;
  onBlur?: () => void;
  placeholder?: string;
  accessibilityLabel?: string;
  style?: any;
}) {
  const what = () => (p.kind === "file" ? "Choose a file…" : "Choose a folder…");
  const pick = () => {
    if (p.remote) return;
    const start = String(p.value ?? "").trim();
    // No timeout: the dialog stays open as long as the person takes.
    (host.call as any)("orrery.pickPath", { kind: p.kind, title: p.label ? `${p.label}: ${what()}` : what(), ...(start ? { start } : {}) }, { timeout: 0 }).then(
      (r: { path: string | null } | null) => r?.path && p.onPick(r.path),
      (e: unknown) => say(`✗ ${explain(e)}`),
    );
  };
  const tip = () => (p.remote ? `The picker shows this computer's folders: type the path on ${p.remote}` : what());
  return (
    <View style={{ flexDirection: "row", alignItems: "flex-end", gap: 6 }}>
      <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0 }}>
        <Field label={p.label} value={p.value} onChange={p.onChange} onSubmit={p.onSubmit} onBlur={p.onBlur} placeholder={p.placeholder} accessibilityLabel={p.accessibilityLabel} style={p.style} />
      </View>
      {/* `.pf .o-btn`: outlined, 22 points, centred on the 28-point field. */}
      <View style={{ marginBottom: 3 }}>
        <SmallIcon icon={p.kind === "file" ? "file" : "folder-open"} tip={tip()} label={p.remote ? tip() : what()} onPress={p.remote ? undefined : pick} />
      </View>
    </View>
  );
}
