//! `cargo xtask list-entries` (plan 46 step 6, decisions 0097 and 0104 §5).
//!
//! Prints, as a JSON array, the `extensions.json` entry of every **visible**
//! built-in in a release's stage (`<target dir>/<T>/release/extensions/<id>/`), read
//! from the manifests the release packs. `scripts/release/merge-list.mjs` merges it
//! into the list on `kouji-dev/orrery-releases` `main`.
//!
//! An entry is `"builtin": true`, the release's version, `kinds` from `provides`,
//! `groups` (`workspace`, `agent`, decision 0144) from `Manifest::kinds`,
//! `capabilities` from `[requires]`, and a `source` of
//! `github:kouji-dev/orrery-releases#<id>@<version>`: the repository scan finds the
//! zip in release `harness-v<version>`. The description is the crate's. A
//! `release` (`{ "tag": "harness-v<version>", "lang": … }`) names that zip, so the
//! install downloads it with no GitHub API call; a manifest with several
//! languages gets none and is scanned.
//!
//! # Limits
//!
//! - A hidden manifest (`[extension] hidden = true`) is never written.
//! - The stage is the same for every target, so run this for one.
//! - Nothing is built: a missing stage fails, naming the build to run.

use std::collections::BTreeMap;
use std::path::Path;

use orrery_ext_api::ExtensionManifest;
use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item};

/// Where Orrery's own extensions are released.
const RELEASES: &str = "kouji-dev/orrery-releases";

/// The entries for the stage at `stage`, sorted by id. `descriptions` maps an id to
/// its crate's description (an id with none gets a plain sentence).
///
/// # Errors
///
/// A missing stage, or a manifest that does not parse; each names the file.
pub fn entries(
    stage: &Path,
    version: &str,
    descriptions: &BTreeMap<String, String>,
) -> Result<Vec<Value>, String> {
    orrery_registry::Version::parse(version)
        .map_err(|e| format!("--version `{version}` is not a semver (e.g. 0.2.1): {e}"))?;
    let mut dirs: Vec<_> = std::fs::read_dir(stage)
        .map_err(|e| {
            format!(
                "could not read {}: {e}; build first: cargo xtask dev-extensions --shipped --no-install --profile release --target <T>",
                stage.display()
            )
        })?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        let file = dir.join("orrery.toml");
        let text = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: no readable orrery.toml: {e}", dir.display()))?;
        let manifest = ExtensionManifest::from_toml_str(&text, file.display().to_string())
            .map_err(|e| e.to_string())?;
        if manifest.hidden {
            continue;
        }
        let id = manifest.name.to_string();
        let titled = id
            .split('-')
            .map(|w| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" ");
        // `[listing]` first: the crate's description is written for crates.io.
        let name = manifest.listing.title.clone().unwrap_or(titled);
        let description = manifest
            .listing
            .description
            .clone()
            .or_else(|| descriptions.get(&id).cloned())
            .unwrap_or_default();
        let problems = orrery_ext_api::manifest::listing_problems(&name, &description);
        if !problems.is_empty() {
            return Err(format!(
                "{}: the list text does not follow the conventions (CLAUDE.md, \"Extension names and descriptions\"): {}; set `[listing] title` / `description`",
                file.display(),
                problems.join("; ")
            ));
        }
        let mut entry = json!({
            "id": id,
            "name": name,
            "description": description,
            "author": "kouji-dev",
            "source": format!("github:{RELEASES}#{id}@{version}"),
            "repository": "https://github.com/kouji-dev/orrery-releases",
            "version": version,
            "kinds": kinds_of(&manifest),
            // Decision 0144 §3; beside `kinds`, which older builds read strictly.
            "groups": manifest.kinds().names(),
            "capabilities": capabilities_of(&text)?,
            "builtin": true,
        });
        // Where the zip is, so `orrery install <id>` asks the GitHub API nothing.
        if let Some(lang) = orrery_registry::github::zip_lang(&manifest) {
            entry["release"] = json!({ "tag": format!("harness-v{version}"), "lang": lang });
        }
        out.push(entry);
    }
    out.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    Ok(out)
}

/// What a manifest is, as the list spells kinds (the same rule as `orrery ext browse`).
fn kinds_of(m: &ExtensionManifest) -> Vec<&'static str> {
    let p = &m.provides;
    let ui = !p.views.is_empty()
        || !p.renderers.is_empty()
        || !p.elements.is_empty()
        || !m.surfaces.is_empty()
        || !m.views.is_empty()
        || !p.placements.is_empty();
    [
        ("provider", !p.providers.is_empty()),
        ("session-store", p.session.is_some()),
        ("client", !p.clients.is_empty()),
        ("tools", !p.tools.is_empty() || !p.mcp.is_empty()),
        ("commands", !p.commands.is_empty()),
        ("ui", ui),
        ("agents", !p.agents.is_empty()),
    ]
    .into_iter()
    .filter_map(|(k, on)| on.then_some(k))
    .collect()
}

/// The `[requires]` keys that ask for something, as `orrery.toml` spells them.
fn capabilities_of(text: &str) -> Result<Vec<String>, String> {
    let doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("orrery.toml does not parse: {e}"))?;
    Ok(doc
        .get("requires")
        .and_then(Item::as_table_like)
        .into_iter()
        .flat_map(|t| t.iter())
        .filter(|(_, v)| {
            let v = v.as_value();
            v.and_then(toml_edit::Value::as_bool) != Some(false)
                && v.and_then(toml_edit::Value::as_array)
                    .is_none_or(|a| !a.is_empty())
        })
        .map(|(k, _)| k.to_owned())
        .collect())
}

/// Id to crate description, for every in-repo extension crate.
///
/// # Errors
///
/// `cargo metadata` failing.
pub fn crate_descriptions(root: &Path) -> Result<BTreeMap<String, String>, String> {
    let metadata = crate::dev_extensions::cargo_metadata(root)?;
    let by_package: BTreeMap<&str, &str> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p["name"].as_str()?, p["description"].as_str()?)))
        .collect();
    Ok(crate::dev_extensions::discover(&metadata)?
        .into_iter()
        .filter_map(|e| {
            by_package
                .get(e.package.as_str())
                .map(|d| (e.id, (*d).to_owned()))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let write = |id: &str, text: &str| {
            let dir = tmp.path().join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("orrery.toml"), text).unwrap();
        };
        write(
            "openai-compat",
            "api = \"orrery-ext/1\"\nruntime = \"process\"\n[extension]\nid = \"openai-compat\"\nversion = \"0.1.0\"\n[provides]\nproviders = [\"openai-compat\"]\n[requires]\nnet = [\"*\"]\nspawn = []\nread = false\n[process]\ncommand = \"./x\"\n[listing]\ntitle = \"OpenAI-compatible\"\ndescription = \"Any OpenAI-compatible chat endpoint you point it at.\"\n",
        );
        write(
            "relay",
            "api = \"orrery-ext/1\"\nruntime = \"process\"\n[extension]\nid = \"relay\"\nversion = \"0.1.0\"\nhidden = true\n[process]\ncommand = \"./x\"\n",
        );
        tmp
    }

    #[test]
    fn a_visible_builtin_is_listed_and_a_hidden_one_never() {
        let tmp = stage();
        let d = BTreeMap::from([(
            "openai-compat".to_owned(),
            "The crate's own description, for crates.io.".to_owned(),
        )]);
        let got = entries(tmp.path(), "0.2.1", &d).unwrap();
        assert_eq!(got.len(), 1);
        let e = &got[0];
        assert_eq!(e["id"], "openai-compat");
        assert_eq!(e["name"], "OpenAI-compatible");
        assert_eq!(
            e["description"],
            "Any OpenAI-compatible chat endpoint you point it at."
        );
        assert_eq!(e["builtin"], true);
        assert_eq!(e["version"], "0.2.1");
        assert_eq!(e["kinds"], json!(["provider"]));
        assert_eq!(
            e["groups"],
            json!(["agent"]),
            "a provider is Orrery agent only"
        );
        assert_eq!(e["capabilities"], json!(["net"]));
        assert_eq!(
            e["source"],
            "github:kouji-dev/orrery-releases#openai-compat@0.2.1"
        );
        assert_eq!(
            e["release"],
            json!({ "tag": "harness-v0.2.1", "lang": "rust" }),
            "the install downloads the zip by name, with no API call"
        );
    }

    #[test]
    fn list_text_that_breaks_the_conventions_fails_the_release() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("agents");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "api = \"orrery-ext/1\"
runtime = \"process\"
[extension]
id = \"agents\"
version = \"0.1.0\"
[process]
command = \"./x\"
",
        )
        .unwrap();
        let d = BTreeMap::from([(
            "agents".to_owned(),
            "Decision 0021: agents as Markdown files, run through core.".to_owned(),
        )]);
        let err = entries(tmp.path(), "0.2.1", &d).unwrap_err();
        assert!(err.contains("decision or plan numbers"), "{err}");
        assert!(err.contains("[listing]"), "{err}");
    }

    #[test]
    fn a_missing_stage_names_the_build() {
        let err = entries(Path::new("no/such/stage"), "0.2.1", &BTreeMap::new()).unwrap_err();
        assert!(err.contains("dev-extensions --shipped"), "{err}");
    }

    #[test]
    fn the_entry_is_one_the_list_reads() {
        let tmp = stage();
        let got = entries(tmp.path(), "0.2.1", &BTreeMap::new()).unwrap();
        let list = json!({ "schema": 1, "extensions": got });
        let parsed: orrery_registry::List = serde_json::from_value(list).unwrap();
        assert!(parsed.extensions[0].builtin);
        assert_eq!(parsed.extensions[0].groups, ["agent"]);
        let release = parsed.extensions[0].release.as_ref().unwrap();
        assert_eq!(
            (release.tag.as_str(), release.lang.as_str()),
            ("harness-v0.2.1", "rust")
        );
    }

    /// Decision 0148: a launcher is listed in the Workspace group.
    #[test]
    fn a_launcher_is_listed_as_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("claude-code");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("orrery.toml"),
            "[extension]
api = \"orrery-ext/2\"
id = \"claude-code\"
version = \"0.1.0\"
runtime = \"none\"
[[provides.launchers]]
id = \"claude\"
title = \"Claude Code\"
command = \"claude\"
detect = [\"claude\", \"--version\"]
[requires]
spawn = [\"claude\"]
[listing]
title = \"Claude Code\"
description = \"Open Claude Code in a tab, on this computer or another.\"
",
        )
        .unwrap();
        let got = entries(tmp.path(), "0.2.1", &BTreeMap::new()).unwrap();
        assert_eq!(got[0]["groups"], json!(["workspace"]));
    }
}
