// A path typed or picked: the kit's Field with a small button that opens the system's dialog (`orrery.pickPath`,
// `desktop/src/pick.rs`). Typing still works; a pick replaces the value with the absolute path, forward slashes.
import { host, View } from "nsh";
import { Field, Icon, ds, focusRing, radius, tip as tipOf } from "@getorrery/app/ui";
import { explain } from "app/orrery.js";
import { say } from "app/state.js";

/** The button beside a field (`.pf .o-btn`): outlined, the field's 28 points square, its icon centred; off with no `onPress`. */
export function FieldButton(p: { icon: string; label: string; tip: string; onPress?: () => void }) {
  return (
    <View
      accessibilityLabel={p.label}
      tooltip={tipOf(p.tip)}
      onPress={p.onPress}
      hoverStyle={p.onPress ? { borderColor: ds.hair2 } : undefined}
      focusVisibleStyle={focusRing()}
      style={{ width: 28, height: 28, flexShrink: 0, alignItems: "center", justifyContent: "center", borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, opacity: p.onPress ? 1 : 0.4, cursor: p.onPress ? "pointer" : "default" }}
    >
      <Icon name={p.icon} size={14} tone="d2" />
    </View>
  );
}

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
      <FieldButton icon={p.kind === "file" ? "file" : "folder-open"} tip={tip()} label={p.remote ? tip() : what()} onPress={p.remote ? undefined : pick} />
    </View>
  );
}
