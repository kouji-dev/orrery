//! Writing the user layer: the providers a person has set up, and which one is
//! in use.
//!
//! # Why a writer exists at all
//!
//! Every other module here *reads*. A person wrote the files and the harness
//! explains them. The interactive client is the first thing that has to write
//! one back: `/login` adds a provider, `/model` picks one, and both have to
//! still be true the next time `orrery` starts. Asking a person to paste a
//! table into a file they have never opened is not onboarding.
//!
//! # The shape
//!
//! ```toml
//! [providers]
//! default = "localco"            # the one in use
//!
//! [providers.localco]
//! model = "small-1"            # that provider's model
//!
//! [providers.hostedco]
//! model = "large-1"
//! ```
//!
//! Many set up, one in use. Every `[providers.<id>]` key is the provider's own
//! and is passed through unread, exactly as the older single `[provider]`
//! table's keys are. **No credential is ever written here**: a key lives in
//! the credential file beside this one, which `config explain` never prints.
//!
//! # Only the user layer
//!
//! It needs no trust decision and applies in every workspace, so a choice made
//! once is a choice made. A workspace layer is a file in somebody's repository,
//! and a client quietly editing it is a diff nobody asked for.
//!
//! # What it keeps
//!
//! Comments, ordering and every key it was not asked about. The document is
//! edited through `toml_edit`, not re-serialised from a struct, and written to
//! a sibling file first and renamed over the original, so a crash half-way
//! leaves the old file rather than half of a new one.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table};

use crate::error::ConfigError;

/// The table the providers live under.
pub const PROVIDERS: &str = "providers";
/// The key, under [`PROVIDERS`], naming the provider in use.
pub const DEFAULT: &str = "default";
/// The table MCP servers are declared under.
pub const MCP_SERVERS: &str = "mcp_servers";
/// The older single-provider table, still read and migrated on first write.
const LEGACY: &str = "provider";

/// One user config file, open for editing.
#[derive(Debug)]
pub struct UserConfig {
    path: PathBuf,
    doc: DocumentMut,
}

impl UserConfig {
    /// Open the file, or start an empty document when it is not there yet.
    ///
    /// # Errors
    ///
    /// When the file exists and cannot be read, or is not valid TOML. The
    /// error names the line: a file that will not parse is not one to
    /// overwrite.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        let path = path.as_ref().to_path_buf();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(source) => return Err(ConfigError::Io { file: path, source }),
        };
        let doc = text
            .parse::<DocumentMut>()
            .map_err(|e| ConfigError::Syntax {
                line: e
                    .span()
                    .map_or(0, |s| crate::layer::line_at(&text, s.start)),
                message: e.message().to_owned(),
                file: path.clone(),
            })?;
        Ok(Self { path, doc })
    }

    /// Where it will be written.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The providers set up here, in the order they appear.
    ///
    /// Includes the provider a legacy `[provider]` table names, so a file
    /// written before this module existed still answers.
    #[must_use]
    pub fn providers(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .providers_table()
            .map(|t| {
                t.iter()
                    .filter(|(_, item)| item.is_table_like())
                    .map(|(id, _)| id.to_owned())
                    .collect()
            })
            .unwrap_or_default();
        if let Some(kind) = self.legacy_kind()
            && !out.contains(&kind)
        {
            out.push(kind);
        }
        out
    }

    /// The provider in use, and its model when one is set.
    #[must_use]
    pub fn active(&self) -> Option<(String, Option<String>)> {
        let id = self
            .providers_table()
            .and_then(|t| t.get(DEFAULT))
            .and_then(Item::as_str)
            .map(str::to_owned)
            .or_else(|| self.legacy_kind())?;
        let model = self.setting(&id, "model");
        Some((id, model))
    }

    /// One key of one provider's table.
    #[must_use]
    pub fn setting(&self, id: &str, key: &str) -> Option<String> {
        if let Some(value) = self
            .providers_table()
            .and_then(|t| t.get(id))
            .and_then(|item| item.get(key))
            .and_then(Item::as_str)
        {
            return Some(value.to_owned());
        }
        // The legacy table answers for its own kind only.
        let legacy = self.doc.get(LEGACY)?;
        if legacy.get("kind").and_then(Item::as_str) != Some(id) {
            return None;
        }
        legacy.get(key).and_then(Item::as_str).map(str::to_owned)
    }

    /// Add a provider, or change the keys given on one already here.
    ///
    /// Keys not named are left alone, and a key given an empty value is
    /// removed — which is how "use the provider's own default endpoint again"
    /// is said. Keys are written as given; callers pass the camelCase a person
    /// would type (`baseUrl`).
    pub fn upsert_provider(&mut self, id: &str, settings: &[(&str, &str)]) {
        self.migrate_legacy();
        let table = self.provider_table_mut(id);
        for (key, value) in settings {
            if value.is_empty() {
                table.remove(key);
            } else {
                table.insert(key, toml_edit::value(*value));
            }
        }
    }

    /// Make a provider the one in use, with this model when one is given.
    ///
    /// A top-level `model =` in this file is removed: it outranks the
    /// provider's own `model` key, so leaving it would make the choice just
    /// made not the one in force on the next start.
    pub fn set_active(&mut self, id: &str, model: Option<&str>) {
        self.migrate_legacy();
        if let Some(model) = model {
            self.provider_table_mut(id)
                .insert("model", toml_edit::value(model));
        } else {
            self.provider_table_mut(id);
        }
        self.providers_table_mut()
            .insert(DEFAULT, toml_edit::value(id));
        self.doc.remove("model");
    }

    /// The models added to a provider by hand, in the order they were added:
    /// `models = [...]` in its table. What `/model` offers beside whatever the
    /// provider lists itself.
    #[must_use]
    pub fn models(&self, id: &str) -> Vec<String> {
        self.providers_table()
            .and_then(|t| t.get(id))
            .and_then(|item| item.get("models"))
            .and_then(Item::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    }

    /// Add a model id to a provider's `models`. False when it was already
    /// there; the list is not touched then.
    pub fn add_model(&mut self, id: &str, model: &str) -> bool {
        self.migrate_legacy();
        let table = self.provider_table_mut(id);
        let item = table
            .entry("models")
            .or_insert_with(|| toml_edit::value(toml_edit::Array::new()));
        if item.as_array().is_none() {
            *item = toml_edit::value(toml_edit::Array::new());
        }
        let list = item.as_array_mut().expect("just made an array");
        if list.iter().any(|v| v.as_str() == Some(model)) {
            return false;
        }
        list.push(model);
        true
    }

    /// Forget a provider. When it was the one in use, nothing is in use.
    pub fn remove_provider(&mut self, id: &str) {
        self.migrate_legacy();
        let providers = self.providers_table_mut();
        providers.remove(id);
        if providers.get(DEFAULT).and_then(Item::as_str) == Some(id) {
            providers.remove(DEFAULT);
        }
    }

    /// The MCP servers declared here, by name, with their command line.
    #[must_use]
    pub fn mcp_servers(&self) -> Vec<(String, String, Vec<String>)> {
        let Some(table) = self.doc.get(MCP_SERVERS).and_then(Item::as_table) else {
            return Vec::new();
        };
        table
            .iter()
            .filter_map(|(name, item)| {
                let command = item.get("command").and_then(Item::as_str)?.to_owned();
                let args = item
                    .get("args")
                    .and_then(Item::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                Some((name.to_owned(), command, args))
            })
            .collect()
    }

    /// Declare an MCP server started as `command args…`, replacing one of the
    /// same name.
    pub fn set_mcp_server(&mut self, name: &str, command: &str, args: &[String]) {
        let servers = self
            .doc
            .entry(MCP_SERVERS)
            .or_insert_with(|| Item::Table(Table::new()));
        if !servers.is_table() {
            *servers = Item::Table(Table::new());
        }
        let servers = servers.as_table_mut().expect("just made a table");
        servers.set_implicit(true);
        let mut server = Table::new();
        server.insert("command", toml_edit::value(command));
        let mut array = toml_edit::Array::new();
        for arg in args {
            array.push(arg.as_str());
        }
        server.insert("args", toml_edit::value(array));
        servers.insert(name, Item::Table(server));
    }

    /// Forget an MCP server. False when there was none by that name here.
    pub fn remove_mcp_server(&mut self, name: &str) -> bool {
        self.doc
            .get_mut(MCP_SERVERS)
            .and_then(Item::as_table_mut)
            .is_some_and(|t| t.remove(name).is_some())
    }

    /// Write it back: a sibling file first, then a rename over the original.
    ///
    /// # Errors
    ///
    /// When the directory cannot be created or the file cannot be written.
    pub fn save(&self) -> Result<(), ConfigError> {
        let io = |file: &Path, source| ConfigError::Io {
            file: file.to_path_buf(),
            source,
        };
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
        }
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        std::fs::write(&tmp, self.doc.to_string()).map_err(|e| io(&tmp, e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| io(&self.path, e))
    }

    /// The document as it would be written.
    #[must_use]
    pub fn render(&self) -> String {
        self.doc.to_string()
    }

    fn legacy_kind(&self) -> Option<String> {
        self.doc
            .get(LEGACY)
            .and_then(|t| t.get("kind"))
            .and_then(Item::as_str)
            .map(str::to_owned)
    }

    fn providers_table(&self) -> Option<&Table> {
        self.doc.get(PROVIDERS).and_then(Item::as_table)
    }

    fn providers_table_mut(&mut self) -> &mut Table {
        let item = self
            .doc
            .entry(PROVIDERS)
            .or_insert_with(|| Item::Table(Table::new()));
        if !item.is_table() {
            // A `providers = "…"` somebody wrote by hand is not a shape this
            // module can add to without guessing, so it is replaced.
            *item = Item::Table(Table::new());
        }
        let table = item.as_table_mut().expect("just made a table");
        table.set_implicit(false);
        table
    }

    fn provider_table_mut(&mut self, id: &str) -> &mut Table {
        let providers = self.providers_table_mut();
        let item = providers
            .entry(id)
            .or_insert_with(|| Item::Table(Table::new()));
        if !item.is_table() {
            *item = Item::Table(Table::new());
        }
        item.as_table_mut().expect("just made a table")
    }

    /// Fold a `[provider]` table into `[providers.<kind>]`, once.
    ///
    /// Its keys move over except `kind`, which becomes the table's name; it
    /// becomes the provider in use unless one already is. A top-level `model`
    /// moves into it when it has no model of its own, because that is what the
    /// top-level key was selecting.
    fn migrate_legacy(&mut self) {
        let Some(Item::Table(legacy)) = self.doc.remove(LEGACY) else {
            return;
        };
        let Some(kind) = legacy.get("kind").and_then(Item::as_str).map(str::to_owned) else {
            // A `[provider]` with no kind named nothing; put it back untouched.
            self.doc.insert(LEGACY, Item::Table(legacy));
            return;
        };
        let top_model = self
            .doc
            .get("model")
            .and_then(Item::as_str)
            .map(str::to_owned);
        let table = self.provider_table_mut(&kind);
        for (key, value) in legacy.iter() {
            if key != "kind" && !table.contains_key(key) {
                table.insert(key, value.clone());
            }
        }
        if !table.contains_key("model")
            && let Some(model) = top_model
        {
            table.insert("model", toml_edit::value(model));
        }
        let providers = self.providers_table_mut();
        if !providers.contains_key(DEFAULT) {
            providers.insert(DEFAULT, toml_edit::value(kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(text: &str) -> (tempfile::TempDir, UserConfig) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, text).unwrap();
        let cfg = UserConfig::open(&path).unwrap();
        (dir, cfg)
    }

    #[test]
    fn a_missing_file_is_an_empty_one() {
        let dir = tempfile::tempdir().unwrap();
        let cfg = UserConfig::open(dir.path().join("nope/config.toml")).unwrap();
        assert!(cfg.providers().is_empty());
        assert_eq!(cfg.active(), None);
    }

    #[test]
    fn choosing_a_model_writes_the_provider_and_makes_it_the_one_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".orrery/config.toml");
        let mut cfg = UserConfig::open(&path).unwrap();
        cfg.set_active("localco", Some("small-1"));
        cfg.save().unwrap();

        let again = UserConfig::open(&path).unwrap();
        assert_eq!(again.providers(), ["localco"]);
        assert_eq!(
            again.active(),
            Some(("localco".to_owned(), Some("small-1".to_owned())))
        );
        assert!(!dir.path().join(".orrery/config.toml.tmp").exists());
    }

    #[test]
    fn comments_and_unrelated_keys_survive_a_write() {
        let (_dir, mut cfg) =
            open("# my settings\nsystemPrompt = \"be brief\" # keep\n\n[budget]\nmaxUsd = 2.5\n");
        cfg.upsert_provider("hostedco", &[("model", "large-1")]);
        let text = cfg.render();
        assert!(text.starts_with("# my settings\n"), "{text}");
        assert!(
            text.contains("systemPrompt = \"be brief\" # keep"),
            "{text}"
        );
        assert!(text.contains("maxUsd = 2.5"), "{text}");
        assert!(text.contains("[providers.hostedco]"), "{text}");
    }

    #[test]
    fn many_providers_one_in_use() {
        let (_dir, mut cfg) = open("");
        cfg.upsert_provider("localco", &[("model", "small-1")]);
        cfg.upsert_provider("hostedco", &[("model", "large-1")]);
        cfg.set_active("hostedco", None);
        assert_eq!(cfg.providers(), ["localco", "hostedco"]);
        assert_eq!(
            cfg.active(),
            Some(("hostedco".to_owned(), Some("large-1".to_owned())))
        );

        cfg.set_active("localco", Some("small-2"));
        assert_eq!(
            cfg.active(),
            Some(("localco".to_owned(), Some("small-2".to_owned())))
        );
        assert_eq!(
            cfg.setting("hostedco", "model").as_deref(),
            Some("large-1"),
            "switching away does not touch the other provider"
        );
    }

    #[test]
    fn a_model_is_added_once_and_kept_in_order() {
        let (_dir, mut cfg) = open("[providers.localco]\nmodel = \"small-1\"\n");
        assert!(cfg.models("localco").is_empty());
        assert!(cfg.add_model("localco", "big-2"));
        assert!(cfg.add_model("localco", "tiny-3"));
        assert!(!cfg.add_model("localco", "big-2"), "already there");
        assert_eq!(cfg.models("localco"), ["big-2", "tiny-3"]);
        cfg.save().expect("saves");
        let text = cfg.render();
        assert!(text.contains("models = [\"big-2\", \"tiny-3\"]"), "{text}");
        assert_eq!(cfg.setting("localco", "model").as_deref(), Some("small-1"));
    }

    #[test]
    fn an_empty_value_removes_the_key() {
        let (_dir, mut cfg) = open("[providers.localco]\nbaseUrl = \"http://x\"\nmodel = \"m\"\n");
        cfg.upsert_provider("localco", &[("baseUrl", "")]);
        assert_eq!(cfg.setting("localco", "baseUrl"), None);
        assert_eq!(cfg.setting("localco", "model").as_deref(), Some("m"));
    }

    #[test]
    fn a_top_level_model_is_removed_when_a_choice_is_made() {
        let (_dir, mut cfg) = open("model = \"old\"\n[providers.localco]\nmodel = \"m\"\n");
        cfg.set_active("localco", Some("new"));
        let text = cfg.render();
        assert!(!text.contains("\"old\""), "{text}");
        assert_eq!(cfg.setting("localco", "model").as_deref(), Some("new"));
    }

    #[test]
    fn the_legacy_table_is_read_and_folded_in_on_the_first_write() {
        let (_dir, mut cfg) = open(
            "model = \"small-1\"\n\n[provider]\nkind = \"localco\"\nbaseUrl = \"http://h:1/v1\"\n",
        );
        assert_eq!(cfg.providers(), ["localco"]);
        assert_eq!(
            cfg.active(),
            Some(("localco".to_owned(), None)),
            "the legacy table names a provider; its model was the top-level key"
        );

        cfg.upsert_provider("hostedco", &[("model", "g")]);
        let text = cfg.render();
        assert!(!text.contains("[provider]\n"), "{text}");
        assert_eq!(
            cfg.setting("localco", "baseUrl").as_deref(),
            Some("http://h:1/v1")
        );
        assert_eq!(cfg.setting("localco", "model").as_deref(), Some("small-1"));
        assert_eq!(cfg.active().map(|(id, _)| id).as_deref(), Some("localco"));
    }

    #[test]
    fn removing_the_provider_in_use_leaves_nothing_in_use() {
        let (_dir, mut cfg) = open("[providers]\ndefault = \"a\"\n[providers.a]\n[providers.b]\n");
        cfg.remove_provider("a");
        assert_eq!(cfg.providers(), ["b"]);
        assert_eq!(cfg.active(), None);
    }

    #[test]
    fn an_mcp_server_is_declared_and_forgotten() {
        let (_dir, mut cfg) = open("# keep me\nsystemPrompt = \"x\"\n");
        cfg.set_mcp_server(
            "files",
            "npx",
            &["-y".to_owned(), "server-files".to_owned()],
        );
        let text = cfg.render();
        assert!(text.starts_with("# keep me\nsystemPrompt"), "{text}");
        assert!(text.contains("[mcp_servers.files]"), "{text}");
        assert_eq!(
            cfg.mcp_servers(),
            [(
                "files".to_owned(),
                "npx".to_owned(),
                vec!["-y".to_owned(), "server-files".to_owned()]
            )]
        );
        assert!(cfg.remove_mcp_server("files"));
        assert!(!cfg.remove_mcp_server("files"));
        assert!(cfg.mcp_servers().is_empty());
    }

    #[test]
    fn a_file_that_will_not_parse_is_refused_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        std::fs::write(&path, "model = \n").unwrap();
        let err = UserConfig::open(&path).unwrap_err();
        assert_eq!(err.line(), Some(1), "{err}");
    }
}
