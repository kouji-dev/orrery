// An image in the File tab (the desktop): fitted to the tab and never drawn larger than its own pixels, with its pixel
// and file size in the header; no editor. On a png or a jpg the person comments spot by spot (decision 0227): Comment or
// alt+m, then each press puts a ring there and opens the app's box. Its number stays, in the colour of who began it, and
// a press on one floats its words. The rules are `picture.ts`'s.

import { desk, notify, type PicturePlace } from "@getorrery/app";
// By namespace: an older app's kit has no `ThreadsLost` (`threads` in ./review).
import * as kit from "@getorrery/app/ui";
import { Button, ds, Empty, IconButton, Image, palette, signal, Text, untracked, View } from "@getorrery/app/ui";
import { read, reading } from "./comment";
import { baseName, relative, sizeText, type Shown } from "./files";
import { BADGE, fit, pinAt, RING, spotOf, whyOff, type Pin, type Point, type Size } from "./picture";
import { failText, session, threads } from "./review";

/** The picture whose next press comments on it. */
export const marking = signal<string | null>(null);

type Of = { path: string; root: string };
type Press = { position?: Point; pagePosition?: Point };

/** Why this picture takes no comment; "" when it does. */
const offOf = (a: Of, of: Shown) => (of.id ? "" : whyOff(a.path, { old: !threads?.picture, session: !!session(a), said: of.why }));
/** Comment, and alt+m. */
export function toggleMarking(a: Of, of: Shown) {
  const off = offOf(a, of);
  if (off) return notify(off);
  marking.update((m) => (m === a.path ? null : a.path));
}

const PAD = 24;
/** Under this width the bar leaves the session out. */
const NARROW = 420;

export function Picture(p: { path: string; root: string; of: Shown; crumb: () => unknown; pins: () => Pin[]; mine: () => Parameters<typeof kit.ThreadsLost>[0]["of"]; width: () => number }) {
  const px = signal<Size | null>(p.of.size ?? null);
  const broken = signal(false);
  const room = signal<Size | null>(null);
  /** The press the app's box is open for. */
  const ring = signal<Point | null>(null);
  const on = () => marking() === p.path && !!p.of.id;
  const box = () => {
    const [s, r] = [px(), room()];
    return s && r ? fit(s, r) : null;
  };
  const to = () => desk.sessions().find((s) => s.sessionId === p.of.session)?.name;

  /** The picture, whose path the app turns into its name. The app's own copy has no file of the session: its first thread says what it is. */
  const named = (): Pick<PicturePlace, "file" | "label"> => {
    if (!p.of.kept) return { file: p.path };
    const was = untracked(p.pins)[0]?.place;
    return was?.file ? { file: was.file } : { label: was?.label ?? baseName(p.path) };
  };
  const press = async (e: Press) => {
    const b = box();
    if (!on() || !e?.position || !b || !p.of.id) return;
    const spot = spotOf(e.position, b);
    ring.set(spot);
    const r = await threads!.write({ ...named(), picture: { id: p.of.id, ...spot } }, e, p.of.session);
    // A press elsewhere meanwhile has the ring.
    if (untracked(ring) === spot) ring.set(null);
    if (!r.ok) notify(`The comment box did not open. ${failText(r)}`);
  };

  const circle = (at: Point, tint: string) => (
    <View style={{ position: "absolute", left: at.x, top: at.y, width: RING, height: RING, borderRadius: RING / 2, borderWidth: 2, borderColor: tint, boxShadow: "0 0 0 1px #00000066" }} />
  );
  const pin = (m: Pin, b: Size) => {
    const at = pinAt(m.place.picture, b);
    return (
      <>
        {circle(at.ring, kit.whoTone(m.by.tone) ?? palette.ink)}
        <View style={{ position: "absolute", left: at.badge.x, top: at.badge.y }}>
          <kit.ThreadMark of={m} text={String(m.place.picture.n ?? "")} size={BADGE} on={reading()?.ids.includes(m.thread)} onPress={(e) => read(p, [{ of: m }], e?.pagePosition)} />
        </View>
      </>
    );
  };

  return (
    <View style={{ flexGrow: 1, flexBasis: 0, minHeight: 0, flexDirection: "column" }}>
      <View style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: 28, gap: 8, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair }}>
        {p.of.kept ? <Text style={{ numberOfLines: 1, minWidth: 0, flexShrink: 1, fontSize: 12, color: palette.ink }}>{baseName(p.path)}</Text> : p.crumb()}
        <View style={{ flexGrow: 1 }} />
        <Text style={{ flexShrink: 0, fontFamily: ds.mono, fontSize: 11, color: palette.d }}>{px() ? `${px()!.width} × ${px()!.height} px · ${sizeText(p.of.bytes)}` : sizeText(p.of.bytes)}</Text>
        <IconButton
          icon="chat"
          size={24}
          title={on() ? "Stop commenting · Alt+M" : offOf(p, p.of) || "Comment on this picture · Alt+M"}
          label={on() ? "Comment, on" : "Comment"}
          kind={on() ? "primary" : undefined}
          tone={offOf(p, p.of) ? "dd" : "d"}
          onPress={() => toggleMarking(p, p.of)}
        />
      </View>
      {on() ? (
        <View accessibilityLabel="Comments on this picture" style={{ flexDirection: "row", alignItems: "center", flexShrink: 0, height: 32, gap: 8, paddingHorizontal: 12, borderBottomWidth: 1, borderColor: ds.hair, backgroundColor: ds.panel }}>
          <Text style={{ numberOfLines: 1, flexGrow: 1, flexBasis: 0, minWidth: 0, fontSize: 12, color: palette.ink }}>{`Press a place to comment${p.width() >= NARROW && to() ? ` · to ${to()}` : ""}`}</Text>
          <Button text="Done" size="sm" onPress={() => marking.set(null)} />
        </View>
      ) : null}
      {threads && p.of.id ? <kit.ThreadsLost of={p.mine()} found={p.pins().map((m) => m.thread)} onPress={(e) => void threads?.open(undefined, e, p.of.session)} /> : null}
      {broken() ? (
        <View style={{ flexGrow: 1, justifyContent: "center" }}>
          <Empty text="Cannot show this image" icon="file" body={`${relative(p.root, p.path)} did not decode: it may be damaged. Open it in the system's app.`} />
        </View>
      ) : (
        <View
          onLayout={(e: { bounds?: { size?: Size } }) => {
            const s = e?.bounds?.size;
            if (s) room.set({ width: Math.max(1, s.width - 2 * PAD), height: Math.max(1, s.height - 2 * PAD) });
          }}
          style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, minHeight: 0, alignItems: "center", justifyContent: "center", overflow: "hidden", backgroundColor: ds.bg }}
        >
          <View style={box() ? { flexShrink: 0, width: box()!.width, height: box()!.height } : { width: 1, height: 1, opacity: 0 }}>
            <View testID="file-picture" onPress={(e: Press) => void press(e)} focusable={false} style={{ width: "100%", height: "100%", cursor: on() ? "pointer" : "default" }}>
              <Image
                testID="file-image"
                src={p.of.src}
                accessibilityLabel={baseName(p.path)}
                onLoad={(e: { size?: Size }) => (!e?.size?.width || !e.size.height ? broken.set(true) : p.of.size ? undefined : px.set(e.size))}
                onError={() => broken.set(true)}
                style={{ width: "100%", height: "100%", objectFit: "contain" }}
              />
            </View>
            {box() ? p.pins().map((m) => pin(m, box()!)) : null}
            {ring() && box() ? circle(pinAt(ring()!, box()!).ring, palette.pri) : null}
          </View>
        </View>
      )}
    </View>
  );
}
