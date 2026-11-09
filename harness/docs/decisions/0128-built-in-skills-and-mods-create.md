# 0128 · An extension ships skills; `/mods create` makes a mod with the person

**Status.** accepted · 2026-11-08 (the user, in session: "a built-in skill", `/mods create`, asking where each time) · §4 amended by [0130](0130-mods-create-is-one-word.md): the command is `/mods:create`
**Date.** 2026-11-08
**Amends.** decision [0117](0117-skills-an-index-and-a-load.md) §1 (a fifth source of skills: the
extensions installed); decision [0124](0124-mods-a-surface-is-one-json-file.md) (how a person makes a mod without
writing JSON).

## Context

Skills were found only in folders a person or a project writes (`~/.orrery/skills`, `.agents/skills`, a project's
`.orrery/skills`). A manifest could list `[provides] skills`, but nothing read them, so Orrery had no way to ship a
skill. Making a mod meant writing its JSON by hand from the docs. The user asked for a built-in skill that asks what
the mod shows and where, sketches its layout to confirm, then writes it and says where it is.

## Decision

1. **An extension ships skills.** Each name in its `[provides] skills` is read from
   `<package>/skills/<name>/SKILL.md`, and joins the index after every other source. A person's or a project's skill
   with the same name wins. A turned-off extension gives none, and a folder not listed in the manifest is not read.
   Built-in skills ship this way, in Orrery's own extensions: decision 0099 holds.
2. **`create-mod`, shipped in `builtin`.** It asks what the mod shows, where it goes, where its data comes from and
   what its buttons do. Then it sketches the mod at 80 columns and asks to confirm, and asks where to keep it each
   time (this project by default, or the person's user folder). It writes the JSON, checks it with
   `orrery ui preview`, and ends with the paths, what the mod reaches, and how to see it.
3. **One extension holds a place's mods.** In a project, every mod made this way is a `[surface.<id>]` of one
   `mods` extension at `<root>/.orrery/extensions/mods/`. A user-wide mod is drafted in the project
   (`.orrery/mod-drafts/<id>/`) and installed with `orrery install --to user`, because the agent writes only inside
   the project.
4. **`/mods create [words]`** loads the skill as `/skill:create-mod [words]` does. `/mods` alone says what it does.
   The skill is the person's to start (`disable-model-invocation: true`): it is in no model's index, so a session
   that never makes a mod pays nothing for it (defaults cost nothing).

## Consequences

- `orrery-config` discovery gains the extension step. `cargo xtask dev-extensions` stages a package's `skills/`,
  so the release zips carry it. The command registry gains `/mods`.
- Docs: `extend/skills.md`, `extend/mods.md`, `extend/manifest.md`, `reference/cli.md`.
- A skill is text the model reads. `create-mod` runs nothing by itself: what it writes, it writes through
  `builtin.write` under the person's rules, and `orrery install` asks its own question.

## Open questions

- Editing or removing a mod made this way: today the skill can be asked to change one, from its file.
- A user-wide mod is one extension each; collecting them into one is left for later.
