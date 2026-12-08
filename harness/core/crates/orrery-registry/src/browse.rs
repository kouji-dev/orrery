//! One list of every extension, installed or not (decision 0100 §1): what
//! `orrery ext browse` prints and `/extensions` draws, merged once here.
//!
//! The caller says what is installed ([`Have`]); the list is
//! `extensions.json` ([`List`]). [`rows`] merges them into [`Row`]s, the shape
//! every client draws (ratatui, Ink, the chat): a mark (installed, available,
//! update), a subtitle, kinds, author, description. Nothing here installs.

use std::path::Path;
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::list::{Kind, List, Listed, fetch_list};
use crate::remote::{Http, cache_dir};

/// One installed extension, as the caller found it on disk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Have {
    /// Its id.
    pub id: String,
    /// The version installed.
    pub version: String,
    /// What it is, from its manifest, as the list spells kinds (`session-store`).
    pub kinds: Vec<String>,
    /// Its groups (decision 0144): `workspace`, `agent`.
    pub groups: Vec<String>,
    /// A folder linked by `orrery ext dev` (decision 0147), not a copy.
    pub dev: bool,
    /// Not turned off by `[extensions.<id>] enabled = false`.
    pub loaded: bool,
    /// Comes with Orrery (compiled in or shipped): updated with Orrery only.
    pub builtin: bool,
    /// The installed copy's folder, when known: a list entry from
    /// `extensionSources` with newer files than it is an update.
    pub dir: Option<std::path::PathBuf>,
}

/// One row of the list, as every client draws it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    /// Its id: what `orrery install <id>` takes.
    pub id: String,
    /// What the row is called: its listing's title, else its id (decision 0107 §5).
    #[serde(default)]
    pub name: String,
    /// The installed version, else the listed one.
    pub version: String,
    /// What it is, kebab-case (`tools`, `session-store`).
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Which groups of the list it is in (decision 0144): `workspace`, `agent`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
    /// A folder linked by `orrery ext dev` (decision 0147): listed `dev`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dev: bool,
    /// The author's login, when the list names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The list's one or two sentences.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Installed here.
    #[serde(default)]
    pub installed: bool,
    /// Installed and not turned off.
    #[serde(default)]
    pub loaded: bool,
    /// Comes with Orrery: never offered an update here.
    #[serde(default)]
    pub builtin: bool,
    /// The newer version the list has, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<String>,
    /// `installed`, `available` or `update`: the ● ○ ↑ mark, in words.
    #[serde(default)]
    pub mark: String,
    /// The line under the name (decision 0100 §1).
    #[serde(default)]
    pub subtitle: String,
    /// The list's search words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
    /// What `orrery install` takes for it, when listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Where its code is read, when listed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// When it was listed (`YYYY-MM-DD`), when the list says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added: Option<String>,
    /// When its entry last changed (`YYYY-MM-DD`), when the list says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<String>,
    /// It crashed, broke or was skipped (a live host says so; the list never does).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
    /// The npm package that also carries it, when the list names one: `orrery install npm:<it>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub npm: Option<String>,
    /// The `[requires]` keys it asks for (`net`, `spawn`), as the list gives them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<String>,
}

/// A kind as the list spells it: `session-store`.
#[must_use]
pub fn kind_word(kind: Kind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Kinds for a person: `pane, session store`.
fn kinds_text(kinds: &[String]) -> String {
    kinds
        .iter()
        .map(|k| k.replace('-', " "))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `a · b · c`, empty parts left out.
fn dotted(parts: &[&str]) -> String {
    parts
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" · ")
}

/// `newer` is a later semver than `than`; anything unparsable is not.
fn is_newer(newer: &str, than: &str) -> bool {
    match (semver::Version::parse(newer), semver::Version::parse(than)) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}

impl Row {
    /// Recompute the mark and the subtitle from the fields.
    pub fn refresh(&mut self) {
        let kinds = kinds_text(&self.kinds);
        self.mark = if self.update.is_some() {
            "update"
        } else if self.installed {
            "installed"
        } else {
            "available"
        }
        .to_owned();
        self.subtitle = if self.installed {
            let first = if self.builtin {
                "comes with Orrery"
            } else {
                self.version.as_str()
            };
            dotted(&[
                first,
                if self.dev { "dev" } else { "" },
                &kinds,
                if self.loaded { "loaded" } else { "unloaded" },
            ])
        } else {
            let by = if self.builtin {
                "comes with Orrery"
            } else {
                self.author.as_deref().unwrap_or("")
            };
            dotted(&[&kinds, by, self.description.as_deref().unwrap_or("")])
        };
    }

    fn listed(&mut self, e: &Listed) {
        if !e.name.is_empty() {
            self.name.clone_from(&e.name);
        }
        if !e.kinds.is_empty() {
            self.kinds = e.kinds.iter().map(|k| kind_word(*k)).collect();
        }
        if self.groups.is_empty() {
            self.groups.clone_from(&e.groups);
        }
        self.author = (!e.author.is_empty()).then(|| e.author.clone());
        self.description = (!e.description.is_empty()).then(|| e.description.clone());
        self.keywords.clone_from(&e.keywords);
        self.source = (!e.source.is_empty()).then(|| e.source.clone());
        self.repository = (!e.repository.is_empty()).then(|| e.repository.clone());
        self.builtin |= e.builtin;
        self.added.clone_from(&e.added);
        self.updated.clone_from(&e.updated);
        self.npm.clone_from(&e.npm);
        self.capabilities.clone_from(&e.capabilities);
    }
}

/// Merge what is installed with the list: installed first (yours, then what
/// comes with Orrery, each by id), then what is listed and not installed, by
/// id. A built-in is never marked for update: it updates with Orrery.
#[must_use]
pub fn rows(have: &[Have], list: Option<&List>) -> Vec<Row> {
    let entries: &[Listed] = list.map_or(&[], |l| l.extensions.as_slice());
    let mut mine: Vec<&Have> = have.iter().collect();
    mine.sort_by(|a, b| (a.builtin, &a.id).cmp(&(b.builtin, &b.id)));
    let mut out: Vec<Row> = Vec::new();
    for h in mine {
        if out.iter().any(|r| r.id == h.id) {
            continue;
        }
        let mut row = Row {
            id: h.id.clone(),
            name: h.id.clone(),
            version: h.version.clone(),
            kinds: h.kinds.clone(),
            groups: h.groups.clone(),
            dev: h.dev,
            installed: true,
            loaded: h.loaded,
            builtin: h.builtin,
            ..Row::default()
        };
        if let Some(e) = entries.iter().find(|e| e.id == h.id) {
            row.listed(e);
            let newer = is_newer(&e.version, &h.version);
            // From `extensionSources`: a newer build is an update, built-in or not.
            let rebuilt = |from: &Path| {
                e.version == h.version
                    && h.dir
                        .as_deref()
                        .is_some_and(|d| crate::local::newer_files(from, d))
            };
            let update = match &e.local {
                Some(from) => newer || rebuilt(from),
                None => !row.builtin && newer,
            };
            if update {
                row.update = Some(e.version.clone());
            }
        }
        row.refresh();
        out.push(row);
    }
    let mut rest: Vec<&Listed> = entries
        .iter()
        .filter(|e| !have.iter().any(|h| h.id == e.id))
        .collect();
    rest.sort_by(|a, b| a.id.cmp(&b.id));
    for e in rest {
        let mut row = Row {
            id: e.id.clone(),
            name: e.id.clone(),
            version: e.version.clone(),
            ..Row::default()
        };
        row.listed(e);
        row.refresh();
        out.push(row);
    }
    out
}

/// What `/` searches: id, description, author, keywords and kinds (either
/// spelling), case-insensitive. An empty query matches everything.
#[must_use]
pub fn matches(row: &Row, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    let has = |s: &str| s.to_lowercase().contains(&q);
    has(&row.id)
        || has(&row.name)
        || row.description.as_deref().is_some_and(has)
        || row.author.as_deref().is_some_and(has)
        || row.keywords.iter().any(|k| has(k))
        || row
            .kinds
            .iter()
            .any(|k| has(k) || has(&k.replace('-', " ")))
}

/// All · Installed · Updates (Tab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    /// Every row.
    #[default]
    All,
    /// What is installed, built-ins included.
    Installed,
    /// Rows with a newer version in the list.
    Updates,
}

impl Filter {
    /// The next one, as Tab moves.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::All => Self::Installed,
            Self::Installed => Self::Updates,
            Self::Updates => Self::All,
        }
    }

    /// `all`, `installed` or `updates`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Installed => "installed",
            Self::Updates => "updates",
        }
    }

    /// Whether `row` shows under this filter.
    #[must_use]
    pub fn keeps(self, row: &Row) -> bool {
        match self {
            Self::All => true,
            Self::Installed => row.installed,
            Self::Updates => row.update.is_some(),
        }
    }
}

/// How many rows each filter has, and how many are unloaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    /// Every row.
    pub all: usize,
    /// Installed rows.
    pub installed: usize,
    /// Rows with an update.
    pub updates: usize,
    /// Installed and turned off.
    pub unloaded: usize,
}

/// Count `rows`.
#[must_use]
pub fn counts(rows: &[Row]) -> Counts {
    Counts {
        all: rows.len(),
        installed: rows.iter().filter(|r| r.installed).count(),
        updates: rows.iter().filter(|r| r.update.is_some()).count(),
        unloaded: rows.iter().filter(|r| r.installed && !r.loaded).count(),
    }
}

/// The required roles (decision 0099 §2) and what fills each: the first
/// installed, loaded row of that kind, else `None`.
#[must_use]
pub fn roles(rows: &[Row]) -> Vec<(&'static str, Option<String>)> {
    ["session-store", "provider", "client"]
        .into_iter()
        .map(|k| {
            let by = rows
                .iter()
                .find(|r| r.installed && r.loaded && r.kinds.iter().any(|x| x == k));
            (k, by.map(|r| r.id.clone()))
        })
        .collect()
}

/// The list as it was read: the list itself, how old the copy is, and why the
/// network was not used.
#[derive(Clone, Debug, Default)]
pub struct Loaded {
    /// The list, fresh or cached; `None` when there is none.
    pub list: Option<List>,
    /// How old the copy is, in seconds: 0 when fresh, `None` with no list.
    pub age_secs: Option<u64>,
    /// No network: the copy (if any) is from earlier.
    pub offline: bool,
    /// The fetch or the parse failed, and how (`HTTP 503`).
    pub failed: Option<String>,
}

/// What a fetch error means: an HTTP status is the list failing; anything
/// else (DNS, connect, TLS) is being offline.
fn is_http_status(why: &str) -> bool {
    why.starts_with("HTTP ")
}

/// The cached copy of `url` under `cache`, with no network: what a screen
/// draws at once while the fetch runs. A local file is read as is.
#[must_use]
pub fn cached(url: &str, cache: &Path) -> Option<(List, u64)> {
    if !crate::install::is_remote(url) {
        let text = std::fs::read_to_string(url).ok()?;
        return List::parse(&text, url).ok().map(|l| (l, 0));
    }
    let file = cache_dir(cache, url).join("extensions.json");
    let text = std::fs::read_to_string(&file).ok()?;
    let list = List::parse(&text, url).ok()?;
    Some((list, age_of(&file)))
}

/// Seconds since `file` was written; 0 when unknown.
fn age_of(file: &Path) -> u64 {
    std::fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map_or(0, |d| d.as_secs())
}

/// Read the list at `url`: a local file off disk, else fetched (cached by
/// ETag under `cache`), the cached copy when the network fails. Never an
/// error: what went wrong is in [`Loaded::failed`] and [`Loaded::offline`].
#[must_use]
pub fn load(http: &dyn Http, url: &str, cache: &Path) -> Loaded {
    if !crate::install::is_remote(url) {
        return match std::fs::read_to_string(url) {
            Ok(text) => match List::parse(&text, url) {
                Ok(list) => Loaded {
                    list: Some(list),
                    age_secs: Some(0),
                    ..Loaded::default()
                },
                Err(e) => Loaded {
                    failed: Some(e.to_string()),
                    ..Loaded::default()
                },
            },
            Err(e) => Loaded {
                failed: Some(format!("{url}: {e}")),
                ..Loaded::default()
            },
        };
    }
    let file = cache_dir(cache, url).join("extensions.json");
    match fetch_list(http, url, cache) {
        Ok((list, _, None)) => {
            // A 304 leaves the file as it was: it is fresh now, so its age says so.
            if let Ok(f) = std::fs::File::options().append(true).open(&file) {
                let _ = f.set_modified(SystemTime::now());
            }
            Loaded {
                list: Some(list),
                age_secs: Some(0),
                ..Loaded::default()
            }
        }
        Ok((list, _, Some(why))) => Loaded {
            list: Some(list),
            age_secs: Some(age_of(&file)),
            offline: !is_http_status(&why),
            failed: is_http_status(&why).then_some(why),
        },
        Err(crate::RegistryError::IndexFetch { message, .. }) => Loaded {
            offline: !is_http_status(&message),
            failed: Some(message),
            ..Loaded::default()
        },
        Err(e) => Loaded {
            failed: Some(e.to_string()),
            ..Loaded::default()
        },
    }
}

/// An age in its largest unit: `now`, `5m`, `2h`, `3d`.
#[must_use]
pub fn age_words(secs: u64) -> String {
    match secs {
        0..60 => "now".to_owned(),
        60..3600 => format!("{}m", secs / 60),
        3600..86_400 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> List {
        List::parse(
            r#"{ "schema": 1, "extensions": [
              { "id": "ci-watch", "name": "CI watch", "description": "Watches CI.", "author": "acme",
                "source": "npm:ci-watch", "repository": "https://github.com/acme/ci-watch", "version": "1.3.0", "kinds": ["ui", "tools"] },
              { "id": "git", "name": "git", "description": "Git tools.", "author": "orrery",
                "source": "crate:git", "repository": "https://github.com/kouji-dev/orrery", "version": "0.4.0", "kinds": ["tools"], "builtin": true },
              { "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "author": "example",
                "source": "npm:jira", "repository": "https://github.com/example/jira", "version": "0.4.2", "kinds": ["tools"], "keywords": ["mcp"] }
            ] }"#,
            "test",
        )
        .unwrap()
    }

    fn have(id: &str, version: &str, loaded: bool, builtin: bool) -> Have {
        Have {
            id: id.into(),
            version: version.into(),
            kinds: vec!["tools".into()],
            loaded,
            builtin,
            dir: None,
            ..Have::default()
        }
    }

    /// Installed first, then listed; an older installed version is an update;
    /// a built-in never is; unloaded says so.
    #[test]
    fn merges_marks_and_subtitles() {
        let r = rows(
            &[
                have("git", "0.3.0", true, true),
                have("ci-watch", "1.2.0", false, false),
            ],
            Some(&list()),
        );
        let ids: Vec<&str> = r.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["ci-watch", "git", "jira"]);
        assert_eq!(r[0].mark, "update");
        assert_eq!(r[0].update.as_deref(), Some("1.3.0"));
        assert_eq!(r[0].subtitle, "1.2.0 · ui, tools · unloaded");
        assert_eq!(r[1].mark, "installed");
        assert!(
            r[1].update.is_none(),
            "a built-in is never offered an update"
        );
        assert_eq!(r[1].subtitle, "comes with Orrery · tools · loaded");
        assert_eq!(r[2].mark, "available");
        assert_eq!(r[2].subtitle, "tools · example · Jira issues as tools.");
        let c = counts(&r);
        assert_eq!((c.all, c.installed, c.updates, c.unloaded), (3, 2, 1, 1));
    }

    /// No list: the installed rows alone, their own kinds.
    #[test]
    fn without_a_list_the_installed_rows_stand() {
        let r = rows(&[have("mail", "0.4.0", true, false)], None);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].subtitle, "0.4.0 · tools · loaded");
    }

    /// Decision 0144: an installed row keeps its own groups; a listed one
    /// takes the list's. Decision 0147: a linked folder says `dev`.
    #[test]
    fn groups_and_dev_reach_the_rows() {
        let mut list = list();
        list.extensions[2].groups = vec!["agent".into()];
        let mine = Have {
            groups: vec!["workspace".into()],
            dev: true,
            ..have("mail", "0.4.0", true, false)
        };
        let r = rows(&[mine], Some(&list));
        assert_eq!(r[0].groups, ["workspace"]);
        assert!(r[0].dev);
        assert_eq!(r[0].subtitle, "0.4.0 · dev · tools · loaded");
        let jira = r.iter().find(|r| r.id == "jira").unwrap();
        assert_eq!(jira.groups, ["agent"]);
        assert!(!jira.dev);
    }

    /// `/` finds kinds, keywords and authors; filters keep their rows.
    #[test]
    fn search_and_filters() {
        let r = rows(&[have("ci-watch", "1.2.0", true, false)], Some(&list()));
        let found: Vec<&str> = r
            .iter()
            .filter(|r| matches(r, "MCP"))
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(found, ["jira"]);
        assert!(matches(&r[0], "acme") && matches(&r[0], "ui"));
        assert_eq!(r.iter().filter(|r| Filter::Updates.keeps(r)).count(), 1);
        assert_eq!(r.iter().filter(|r| Filter::Installed.keeps(r)).count(), 1);
        assert_eq!(Filter::Updates.next(), Filter::All);
    }

    /// A role is filled by an installed, loaded row of its kind.
    #[test]
    fn roles_name_what_fills_them() {
        let mut p = have("anthropic", "0.3.0", true, true);
        p.kinds = vec!["provider".into()];
        let r = rows(&[p], None);
        let roles = roles(&r);
        assert_eq!(roles[1], ("provider", Some("anthropic".to_owned())));
        assert_eq!(roles[0], ("session-store", None));
    }

    /// `extensionSources`: a built-in is offered the folder's newer version,
    /// and the list shows the folder's entry instead of the released one.
    #[test]
    fn a_folder_entry_updates_a_builtin() {
        let dir = tempfile::tempdir().unwrap();
        let git = dir.path().join("git");
        std::fs::create_dir_all(&git).unwrap();
        std::fs::write(
            git.join("orrery.toml"),
            "[extension]
api = \"orrery-ext/1\"
name = \"git\"
version = \"0.5.0\"
             runtime = \"native\"

[provides]
tools = [\"git\"]
",
        )
        .unwrap();
        let list = crate::local::overlay(Some(list()), &[dir.path().to_path_buf()]);
        let r = rows(&[have("git", "0.3.0", true, true)], list.as_ref());
        let row = r.iter().find(|r| r.id == "git").unwrap();
        assert_eq!(row.update.as_deref(), Some("0.5.0"));
        assert_eq!(
            row.source.as_deref(),
            Some(&*format!("path:{}", git.display()))
        );
        // The same version, an installed copy at least as new: no update.
        let mut same = have("git", "0.5.0", true, true);
        same.dir = Some(git.clone());
        let r = rows(&[same], list.as_ref());
        assert_eq!(r.iter().find(|r| r.id == "git").unwrap().update, None);
    }

    #[test]
    fn ages_read_in_one_unit() {
        assert_eq!(age_words(5), "now");
        assert_eq!(age_words(7200), "2h");
        assert_eq!(age_words(3 * 86_400), "3d");
    }
}
