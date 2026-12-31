// The described actions of Changes (decision 0186, exposed to `orrery command` by 0188), as data with no imports so
// `orrery.toml`'s `[action.<id>]` tables are written from it (`toToml`) and a test keeps the two equal. The handlers
// are in `./actions`.

export type FieldType = "string" | "number" | "boolean" | "object" | "array";
export type Field = FieldType | { type: FieldType; description?: string; optional?: boolean };
export interface Spec {
  id: string;
  title: string;
  description: string;
  input?: Record<string, Field>;
  returns?: Record<string, Field>;
  exposed: true;
}

const files: Field = { type: "array", description: "Paths of the changed files, as `status` lists them (strings)." };
const branch: Field = { type: "string", description: "The branch checked out, or the short sha of a detached HEAD." };
const CALL = " Acts on the repository of the session that runs it, else the focused session's.";
const SLOW = " Gives up after 30 s: a slow remote fails the call, and git may still finish in the background.";

export const SPECS: Spec[] = [
  {
    id: "changes.status",
    title: "Changes: status",
    description: "Lists the branch, how far it is ahead of and behind its upstream, any merge or rebase half done, and the staged and unstaged files with their line counts." + CALL,
    returns: {
      branch,
      detached: "boolean",
      upstream: { type: "string", description: "origin/main style name, or empty when the branch tracks nothing." },
      ahead: "number",
      behind: "number",
      pending: { type: "string", description: "merge, rebase, cherry-pick, or empty." },
      staged: { type: "array", description: "Objects { path, kind, added, deleted }; kind is modified, added, deleted, renamed, copied, type, untracked or conflict." },
      unstaged: { type: "array", description: "Same objects as staged." },
    },
    exposed: true,
  },
  {
    id: "changes.diff",
    title: "Changes: diff of a file",
    description: "Returns one file's unified diff. Defaults to the unstaged change, else the staged one. A new untracked file has no diff: read the file." + CALL,
    input: { path: { type: "string", description: "A path as `status` lists it." }, staged: { type: "boolean", description: "true for the staged change.", optional: true } },
    returns: { path: "string", staged: "boolean", binary: "boolean", hunks: "number", truncated: { type: "boolean", description: "The diff was cut at 100000 characters." }, diff: "string" },
    exposed: true,
  },
  {
    id: "changes.stage",
    title: "Changes: stage files",
    description: "Stages the given files (git add)." + CALL,
    input: { files },
    returns: { count: "number" },
    exposed: true,
  },
  {
    id: "changes.unstage",
    title: "Changes: unstage files",
    description: "Takes the given files out of the staging area, keeping the edits." + CALL,
    input: { files },
    returns: { count: "number" },
    exposed: true,
  },
  {
    id: "changes.stage-all",
    title: "Changes: stage everything",
    description: "Stages every change, new files included (git add --all)." + CALL,
    returns: { count: "number" },
    exposed: true,
  },
  {
    id: "changes.discard",
    title: "Changes: discard files",
    description: "Puts the given files back as the index has them. The file as it was goes to the Recycle Bin or Trash first; an untracked file only goes there. Every path is checked first: a staged change, a conflict or a folder refuses the call with nothing changed. Stops at the first file the trash cannot take (the session is not in front, a drive with no trash) or git fails on, and after 20 s, saying which files were discarded." + CALL,
    input: { files },
    returns: { count: "number" },
    exposed: true,
  },
  {
    id: "changes.commit",
    title: "Changes: commit",
    description: "Commits what is staged with the message. Refused when nothing is staged, the message is empty, or a rebase or cherry-pick is half done." + CALL,
    input: { message: "string" },
    returns: { branch, files: { type: "number", description: "How many files were staged." } },
    exposed: true,
  },
  {
    id: "changes.push",
    title: "Changes: push",
    description: "Pushes the branch, never forced; a branch with no upstream is published to origin and tracked. Refused on a detached HEAD." + SLOW + CALL,
    returns: { branch, upstream: { type: "string", description: "Where it went, or empty when git did not say." } },
    exposed: true,
  },
  {
    id: "changes.pull",
    title: "Changes: pull",
    description: "Pulls the upstream, fast-forward only: a branch that diverged is refused, never merged." + SLOW + CALL,
    returns: { branch },
    exposed: true,
  },
  {
    id: "changes.fetch",
    title: "Changes: fetch",
    description: "Fetches from the remotes without changing the working tree." + SLOW + CALL,
    returns: { branch },
    exposed: true,
  },
  {
    id: "changes.branches",
    title: "Changes: list branches",
    description: "Lists the local branches, then the remote ones no local branch has." + CALL,
    returns: { current: "string", branches: { type: "array", description: "Objects { name, current, remote?, upstream? }; remote is set for a branch only on that remote." } },
    exposed: true,
  },
  {
    id: "changes.switch-branch",
    title: "Changes: switch branch",
    description: "Switches to a branch from `branches`; a remote-only branch is created and tracked. Git refuses when a change would be lost, and a merge or rebase half done refuses it too." + CALL,
    input: { name: "string" },
    returns: { branch },
    exposed: true,
  },
  {
    id: "changes.create-branch",
    title: "Changes: create branch",
    description: "Creates a branch from HEAD and switches to it; the changes come along." + CALL,
    input: { name: "string" },
    returns: { branch },
    exposed: true,
  },
  {
    id: "changes.stashes",
    title: "Changes: list stashes",
    description: "Lists the stashes, newest first." + CALL,
    returns: { stashes: { type: "array", description: "Objects { ref, text }; ref is like stash@{0}." } },
    exposed: true,
  },
  {
    id: "changes.stash-save",
    title: "Changes: stash changes",
    description: "Puts every change away, untracked files too. Refused when there is nothing to stash." + CALL,
    input: { message: { type: "string", optional: true } },
    returns: { stashes: { type: "number", description: "How many stashes there are now." } },
    exposed: true,
  },
  {
    id: "changes.stash-apply",
    title: "Changes: apply a stash",
    description: "Brings a stash's changes back; the stash stays until dropped." + CALL,
    input: { ref: { type: "string", description: "A ref from `stashes`, such as stash@{0}." } },
    returns: { ref: "string" },
    exposed: true,
  },
  {
    id: "changes.stash-drop",
    title: "Changes: drop a stash",
    description: "Deletes a stash for good. This cannot be undone." + CALL,
    input: { ref: { type: "string", description: "A ref from `stashes`, such as stash@{0}." } },
    returns: { ref: "string" },
    exposed: true,
  },
  {
    id: "changes.pull-request",
    title: "Changes: pull request state",
    description: "Tells whether the branch is pushed, how many commits are unpushed, which base a pull request would target, and the open pull request for it if there is one. Needs gh signed in. Only reads." + CALL,
    returns: {
      branch: "string",
      base: "string",
      upstream: { type: "boolean", description: "The branch tracks a remote branch." },
      unpushed: "number",
      number: { type: "number", description: "The open pull request's number; absent when none.", optional: true },
      url: { type: "string", description: "The open pull request's page; absent when none.", optional: true },
    },
    exposed: true,
  },
  {
    id: "changes.show",
    title: "Changes: show the view",
    description: "Opens the Changes view in the app for the person to look at.",
    returns: { opened: "boolean" },
    exposed: true,
  },
];

const q = (s: string) => JSON.stringify(s);
const inline = (f: Field) => {
  if (typeof f === "string") return q(f);
  const parts = [`type = ${q(f.type)}`];
  if (f.description !== undefined) parts.push(`description = ${q(f.description)}`);
  if (f.optional) parts.push("optional = true");
  return `{ ${parts.join(", ")} }`;
};

/** The manifest's text for every action: paste it, or let the test compare it. */
export function toToml(specs: Spec[] = SPECS): string {
  return specs
    .map((s) => {
      const id = s.id.replace(/^changes\./, "");
      const out = [`[action.${id}]`, `title       = ${q(s.title)}`, `description = ${q(s.description)}`, "exposed     = true"];
      for (const [k, t] of [["input", s.input], ["returns", s.returns]] as const) {
        if (!t) continue;
        out.push("", `[action.${id}.${k}]`, ...Object.entries(t).map(([n, f]) => `${n} = ${inline(f)}`));
      }
      return out.join("\n");
    })
    .join("\n\n");
}
