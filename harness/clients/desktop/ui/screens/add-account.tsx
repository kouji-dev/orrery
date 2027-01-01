// New session's Account (board `desktop.dc.html`, `#new-session-accounts`): the accounts of the picked agent as boxes,
// what they say of their sign-in, and the dialog that adds one. An account is a name and a folder; the agent keeps its
// sign-in there and asks for it in its own terminal: nothing here ever sees one. An agent whose sign-in does not move with
// the folder takes a key, and the dialog asks where that comes from, never for the key. The rules are `spawn.ts`'s.
import { cleanup, computed, effect, signal, Text, untracked, View } from "nsh";
import { Button, Field, Icon, Modal, Notice, Ring, ds, focusRing, palette, radius, tip } from "@getorrery/app/ui";
import { explain } from "app/orrery.js";
import type { Launcher } from "app/panels.js";
import { say } from "app/state.js";
import { PathField } from "../path-field.js";
import { accounts, addAccount, folders, saveFolder, signedIn, type Session } from "../sessions.js";
import { W } from "../shell.js";
import { accountFolder, accountName, accountUnsure, accountProblem, addedAccounts, isUsual, keyFrom, usualName } from "../spawn.js";

/** A sign-in asked for shows its ring only after this. */
const RING_MS = 300;

/**
 * The account New session and Edit session would save. `local`: it runs on this computer; `folder`: the one it goes in.
 * Its sign-in is asked for the picked account only, and only once its agent has more than one. One that is named (by the
 * folder, by the edited session) and cannot be used is said, and no other is picked for the person. `locked`: what is
 * picked is being saved.
 */
export function accountModel(p: { launcher: () => Launcher | null; agent: () => string | null; local: () => boolean; folder: () => string; editing?: Session; locked: () => boolean }) {
  const { editing } = p;
  /** The person's own pick, kept with its agent: another agent has other accounts. */
  const pick = signal<{ agent: string; account: string } | null>(null);
  const adding = signal(false);
  const agent = () => p.agent() ?? "";
  const shown = () => p.local() && !!p.launcher() && (!!p.launcher()!.account || !!named());
  /** Those that can be picked: an extension that lost its accounts starts none of the added ones. */
  const boxes = computed(() => ["", ...(p.launcher()?.account ? addedAccounts(accounts(), agent()).map((a) => a.name) : [])]);
  const plain = (account: string | undefined) => (account && account !== usualName(accounts(), agent()) ? account : "");
  const kept = () => plain(folders().find((f) => f.name === p.folder())?.account?.[agent()]);
  const picked = () => (pick()?.agent === agent() ? pick()!.account : null);
  const own = () => !!editing && editing.run === agent();
  /** The one it is on before a pick, usable or not. */
  const named = () => (own() ? plain(editing!.account) : kept());
  const now = () => picked() ?? named();
  /** The named one while it cannot be used: a box of its own, which cannot be picked. */
  const lost = () => (boxes().includes(named()) ? "" : named());
  const title = () => p.launcher()?.title ?? agent();
  const problem = () => (boxes().includes(now()) ? null : (accountProblem(accounts(), agent(), title(), !!p.launcher()?.account, now()) ?? `${title()} has no account ${now()} in config-ade.toml`));
  const called = (account: string) => accountName(accounts(), agent(), account);

  const state = signal<boolean | null>(null);
  const asking = signal(false);
  let asked = 0;
  const about = computed(() => (shown() && boxes().length > 1 && boxes().includes(now()) ? JSON.stringify([agent(), now()]) : ""));
  effect(() => {
    const key = about();
    const n = ++asked;
    state.set(null);
    asking.set(false);
    if (!key) return;
    const [a, account] = JSON.parse(key) as [string, string];
    const ring = setTimeout(() => n === asked && asking.set(true), RING_MS);
    const over = (s: boolean | null) => {
      clearTimeout(ring);
      if (n !== asked) return;
      asking.set(false);
      state.set(s);
    };
    signedIn(a, account || undefined).then(over, () => over(null));
    cleanup(() => clearTimeout(ring));
  });

  const unsure = () => accountUnsure(p.launcher()?.account);
  /** The line under the boxes: what the person must know first. */
  const line = (): { text: string; path?: boolean; bad?: boolean } => {
    if (problem()) return { text: `✗ ${problem()}. Pick an account, or put that right.`, bad: true };
    if (own() && now() !== named()) return { text: `Its conversation stays in ${called(named())}. It starts a new one in ${called(now())}.` };
    if (!now() && unsure()) return { text: unsure()! };
    if (state() === false) return { text: `${called(now())} is not signed in yet: ${title()} asks you to sign in when the session starts.` };
    const row = accounts().find((a) => a.agent === agent() && a.name === now());
    return { text: [row?.folder ?? p.launcher()?.account?.usual, keyFrom(row?.key)].filter(Boolean).join(" · "), path: true };
  };

  return {
    shown,
    boxes,
    lost,
    problem,
    now,
    called,
    state,
    asking,
    line,
    unsure,
    adding,
    /** Closes the dialog after this key: the Return that pressed its Cancel must not reach New session's own. */
    close: () => void setTimeout(() => adding.set(false)),
    choose: (account: string) => void (p.locked() || pick.set({ agent: agent(), account })),
    /** Why nothing is made yet: no account was picked in place of one that cannot be used. An edited session keeps its own. */
    stops: () => (shown() && problem() && !(own() && picked() === null) ? `Pick an account under Run. ${problem()}.` : null),
    /** The account added from here is the one picked. */
    took: (account: string) => {
      pick.set({ agent: agent(), account });
      adding.set(false);
    },
    /** `[[sessions]] account`: kept as it is while its launcher says nothing of accounts, gone on another machine. */
    saved: (): string | undefined => (!p.local() ? undefined : shown() ? (own() && now() === named() ? editing!.account : now() || undefined) : own() ? editing!.account : undefined),
    /** Edited on another machine: its account cannot stay. */
    drops: () => (own() && !p.local() ? editing!.account : undefined),
    /** Why a first prompt cannot go now; null: it can, or nobody knows. Asked again: the person may have signed in since. */
    promptWaits: async (): Promise<string | null> => {
      for (;;) {
        const key = untracked(about);
        if (!key) return null;
        const [a, account] = JSON.parse(key) as [string, string];
        const who = untracked(() => called(account));
        const s = await signedIn(a, account || undefined).catch(() => null);
        // Another was picked while this one was asked: that is the one the prompt would go to.
        if (untracked(about) !== key) continue;
        return s === false ? `${who} is not signed in yet. Create the session without a prompt, sign in, then send it.` : null;
      }
    },
    /** The folder's next session of this agent starts on this account. A repository's folder is not written. */
    remember: (folder: string | undefined): void => {
      const [a, account] = [untracked(agent), untracked(now)];
      const row = untracked(folders).find((f) => f.name === folder);
      if (!untracked(shown) || !row || row.workspace || row.view || (row.account?.[a] ?? "") === account) return;
      // This agent's alone: another window may have kept another one's meanwhile.
      saveFolder(row.name, row.name, undefined, undefined, { [a]: account || null }).catch((e) => say(`✗ ${row.name} does not remember the account: ${explain(e)}`));
    },
  };
}
export type AccountModel = ReturnType<typeof accountModel>;

/** One account: 32 high, as Run's cards; its state at the right keeps its room, so the name gives way. */
function Box(p: { name: string; tip?: string; on: boolean; says: string; asking: boolean; off?: boolean; onPress?: () => void }) {
  return (
    <View
      focusable={false}
      role="radio"
      accessibilityState={{ checked: p.on, disabled: !!p.off }}
      accessibilityLabel={[p.name, p.says].filter(Boolean).join(", ")}
      tooltip={tip(p.tip)}
      onPress={p.onPress}
      hoverStyle={{ borderColor: p.on ? ds.onRing : p.off ? ds.hair : ds.hair2 }}
      style={{ height: 32, flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderStyle: p.off ? "dashed" : "solid", borderColor: p.on ? ds.onRing : ds.hair, backgroundColor: palette.bar, cursor: p.off ? "default" : "pointer" }}
    >
      <Text style={{ numberOfLines: 1, flexGrow: 1, flexShrink: 1, flexBasis: 0, minWidth: 0, fontSize: 13, color: p.off ? palette.d : palette.ink }}>{p.name}</Text>
      {p.on ? <Icon name="check" size={12} tone="ac" /> : null}
      {p.asking ? <Ring size={10} /> : p.says ? <Text style={{ numberOfLines: 1, flexShrink: 0, fontSize: 11, color: palette.d }}>{p.says}</Text> : null}
    </View>
  );
}

/** With one account: where it is, and the button. With more: a box each, one tab stop whose arrows move the pick, then the button. */
export function AccountField(p: { model: AccountModel; launcher: () => Launcher | null }) {
  const m = p.model;
  /** An extension that knows no accounts adds none. */
  const adds = () => !!p.launcher()?.account;
  const many = () => m.boxes().length > 1 || !!m.lost();
  const rows = computed(() => {
    const cells: (string | null)[] = [...m.boxes(), ...(m.lost() ? [m.lost()] : []), ...(adds() ? [null] : [])];
    const per = W() <= 760 ? 1 : 3;
    return Array.from({ length: Math.ceil(cells.length / per) }, (_, i) => Array.from({ length: per }, (_, j) => cells[i * per + j]));
  });
  const move = (e: any) => {
    const k = String((e?.nativeEvent ?? e)?.key ?? "");
    const by = k === "ArrowRight" || k === "ArrowDown" ? 1 : k === "ArrowLeft" || k === "ArrowUp" ? -1 : 0;
    const all = m.boxes();
    const at = all.indexOf(m.now());
    if (by) m.choose(all[at < 0 ? (by > 0 ? 0 : all.length - 1) : (at + by + all.length) % all.length]);
  };
  const folderOf = (name: string) => (name ? accounts().find((a) => a.agent === p.launcher()?.id && a.name === name)?.folder : p.launcher()?.account?.usual) ?? undefined;
  const says = (name: string) => (name === m.now() && m.state() === false ? "not signed in" : "");
  const add = () => m.adding.set(true);
  return (
    <View style={{ gap: 4 }}>
      {many() ? (
        <View role="radiogroup" focusable accessibilityLabel={`Account, ${m.problem() ? "none picked" : m.called(m.now())}`} onKeyDown={move} focusVisibleStyle={focusRing()} style={{ gap: 6, borderRadius: radius.sm }}>
          {rows().map((row) => (
            <View style={{ flexDirection: "row", gap: 6 }}>
              {row.map((name) =>
                name === undefined ? (
                  <View style={{ flexGrow: 1, flexBasis: 0, minWidth: 0, paddingHorizontal: 8, borderWidth: 1, borderColor: "transparent" }} />
                ) : name === null ? (
                  <View
                    accessibilityLabel="Add an account"
                    onPress={add}
                    hoverStyle={{ borderColor: ds.hair2 }}
                    focusVisibleStyle={focusRing()}
                    style={{ height: 32, flexGrow: 1, flexBasis: 0, minWidth: 0, flexDirection: "row", alignItems: "center", gap: 7, paddingHorizontal: 8, borderRadius: radius.sm, borderWidth: 1, borderColor: ds.hair, cursor: "pointer" }}
                  >
                    <Icon name="plus" size={12} tone="d2" />
                    <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontSize: 13, color: palette.d2 }}>Add an account</Text>
                  </View>
                ) : name && name === m.lost() ? (
                  <Box name={name} on={false} says="cannot be used" asking={false} off />
                ) : (
                  <Box name={m.called(name)} tip={folderOf(name)} on={m.now() === name} says={says(name)} asking={m.now() === name && m.asking()} onPress={() => m.choose(name)} />
                ),
              )}
            </View>
          ))}
        </View>
      ) : (
        <View style={{ flexDirection: "row", alignItems: "center", gap: 10, height: 32 }}>
          <Text style={{ numberOfLines: 1, flexShrink: 1, minWidth: 0, fontFamily: ds.mono, fontSize: 12, color: palette.d }}>{folderOf("") ?? ""}</Text>
          {adds() ? <Button text="Add an account" icon="plus" kind="ghost" size="sm" onPress={add} /> : null}
        </View>
      )}
      {many() || m.unsure() ? <Text style={{ fontSize: 12, fontFamily: m.line().path ? ds.mono : ds.ui, color: m.line().bad ? palette.er : palette.d }}>{m.line().text}</Text> : null}
    </View>
  );
}

/** Over New session, which keeps what was typed. Closed while it checks, the account may still be added: said in the footer. */
export function AddAccount(p: { launcher: Launcher; onClose: () => void; onAdded: (name: string) => void }) {
  const l = p.launcher;
  const usual = l.account!.usual;
  const wantsKey = l.account!.key;
  const example = wantsKey?.example ?? "$WORK_KEY";
  const name = signal("");
  const folder = signal<string | null>(null);
  const key = signal("");
  const usualIs = signal("");
  const busy = signal(false);
  const failed = signal<string | null>(null);
  const folderNow = () => folder() ?? accountFolder(usual, name());
  const asksUsual = !usualName(untracked(accounts), l.id);
  let open = true;
  cleanup(() => (open = false));
  const add = () => {
    if (busy()) return;
    const n = name().trim();
    if (!n) return failed.set("Type a name for it, like Work.");
    if (isUsual(n)) return failed.set("Usual is what the account you use now is called: type another name.");
    if (!folderNow().trim()) return failed.set(`Type its folder, like ${accountFolder(usual, n)}.`);
    if (wantsKey && !key().trim()) return failed.set(`Type where its key comes from, like ${example}.`);
    busy.set(true);
    failed.set(null);
    addAccount({ agent: l.id, name: n, folder: folderNow().trim(), ...(wantsKey ? { key: key().trim() } : {}), ...(usualIs().trim() ? { usual: usualIs().trim() } : {}) }).then(
      () => (open ? p.onAdded(n) : say(`✓ ${l.title} has the account ${n} now: pick it in New session`)),
      (e) => {
        if (!open) return say(`✗ The account ${n} was not added: ${explain(e)}`);
        busy.set(false);
        failed.set(explain(e));
      },
    );
  };
  // Made once: a field beside the refusal that comes and goes would be built again and lose the keys.
  const nameField = <Field label="Name" value={name()} onChange={({ value }: any) => name.set(value)} onSubmit={add} placeholder="Work" accessibilityLabel="Account name" />;
  const folderField = <PathField kind="folder" label="Its folder" value={folderNow()} onChange={({ value }: any) => value !== folderNow() && folder.set(value)} onPick={(path) => folder.set(path)} onSubmit={add} placeholder={accountFolder(usual, "Work")} accessibilityLabel="Account folder" />;
  const keyField = wantsKey ? (
    <View tooltip={tip("A command that prints the key, or $NAME of a variable. Orrery asks for it at each start and never keeps it.")}>
      <Field label="Where its key comes from" value={key()} onChange={({ value }: any) => key.set(value)} onSubmit={add} placeholder={example} accessibilityLabel="Where its key comes from" />
    </View>
  ) : null;
  const usualField = <Field label="The one you use now is called" value={usualIs()} onChange={({ value }: any) => usualIs.set(value)} onSubmit={add} placeholder="optional, like Personal" accessibilityLabel="Usual account name" />;
  return (
    <Modal
      size="sm"
      title={`Add an account of ${l.title}`}
      onClose={p.onClose}
      footer={
        <View style={{ flexDirection: "row", gap: 8 }}>
          <Button text="Cancel" onPress={p.onClose} />
          <Button text={busy() ? "Checking…" : wantsKey ? "Add account" : "Sign in"} kind="primary" disabled={busy()} onPress={add} />
        </View>
      }
    >
      {nameField}
      {folderField}
      {keyField}
      {asksUsual ? usualField : null}
      {failed() ? <Notice kind="er" panel text={failed()!} /> : null}
    </Modal>
  );
}
