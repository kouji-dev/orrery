//! Which clients this installation has, by id.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::spec::ClientSpec;

/// Where the `[ui.<id>]` tables come from.
///
/// A trait rather than `&orrery_config::ResolvedConfig` for one reason: the
/// config crate is `publish = false`, and a published crate may not depend on
/// one nobody outside this repository could resolve. The composition root — the
/// binary, the one place allowed to be concrete — implements this in a dozen
/// lines over the configuration it already resolved.
pub trait UiTables {
    /// Every `[ui.<id>]` table in force, as `(id, table)`.
    fn ui_tables(&self) -> Vec<(String, toml::Table)>;
}

/// The `[ui]` table itself, for a caller that already has one — and for tests,
/// which is the only way to prove a stranger's client resolves without writing
/// a config layer to disk.
impl UiTables for toml::Table {
    fn ui_tables(&self) -> Vec<(String, toml::Table)> {
        self.iter()
            .filter_map(|(id, value)| Some((id.clone(), value.as_table()?.clone())))
            .collect()
    }
}

/// Every client that can be selected by name.
#[derive(Clone, Debug, Default)]
pub struct ClientRegistry {
    specs: BTreeMap<String, Arc<ClientSpec>>,
    problems: Vec<String>,
}

impl ClientRegistry {
    /// Read every `[ui.<id>]` table the configuration resolved to.
    ///
    /// A table that does not describe a client is **left out and reported**
    /// rather than failing the command: one broken `[ui.<id>]` is one client
    /// missing, not an `orrery` that will not start.
    #[must_use]
    pub fn discover(config: &dyn UiTables) -> Self {
        let mut registry = Self::default();
        for (id, table) in config.ui_tables() {
            match ClientSpec::from_table(&id, table) {
                Ok(spec) => {
                    registry.specs.insert(id, Arc::new(spec));
                }
                Err(e) => registry.problems.push(e.to_string()),
            }
        }
        registry
    }

    /// One client, by the id `--ui` names.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Arc<ClientSpec>> {
        self.specs.get(id).cloned()
    }

    /// Every id, sorted, which is the order an error lists them in.
    #[must_use]
    pub fn ids(&self) -> Vec<&str> {
        self.specs.keys().map(String::as_str).collect()
    }

    /// What was declared and did not parse.
    #[must_use]
    pub fn problems(&self) -> &[String] {
        &self.problems
    }

    /// Whether configuration described no clients at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(text: &str) -> toml::Table {
        text.parse::<toml::Table>().expect("the fixture parses")
    }

    /// A client core has never heard of is registered from its table alone.
    #[test]
    fn a_stranger_is_registered_from_its_table() {
        let registry = ClientRegistry::discover(&tables(
            r#"
            [acme]
            label   = "Acme"
            command = "acme-client"
            args    = ["--endpoint", "{endpoint}", "--session", "{session}"]
            probe   = ["acme-client", "--version"]
            "#,
        ));
        let spec = registry.get("acme").expect("acme is registered");
        assert_eq!(spec.id, "acme");
        assert_eq!(spec.label(), "Acme");
        assert_eq!(registry.ids(), vec!["acme"]);

        let launch = spec.resolve("pipe://x", "s1");
        assert_eq!(launch.program, "acme-client");
        assert_eq!(
            launch.args,
            vec!["--endpoint", "pipe://x", "--session", "s1"]
        );
    }

    /// The smallest honest client is a command and nothing else.
    #[test]
    fn a_command_is_enough() {
        let registry = ClientRegistry::discover(&tables("[bare]\ncommand = \"bare-client\"\n"));
        let spec = registry.get("bare").expect("bare is registered");
        assert_eq!(spec.label(), "bare", "the id is the fallback label");
        assert!(spec.args.is_empty());
        assert!(spec.probe.is_empty());
    }

    /// One broken table is one client missing, said out loud.
    #[test]
    fn a_broken_table_is_reported_not_fatal() {
        let registry = ClientRegistry::discover(&tables(
            "[good]\ncommand = \"good-client\"\n\n[bad]\ncommnad = \"typo\"\n",
        ));
        assert_eq!(registry.ids(), vec!["good"]);
        assert_eq!(registry.problems().len(), 1);
        assert!(registry.problems()[0].contains("[ui.bad]"), "{:?}", registry.problems());
    }

    /// Nothing declared is an empty registry, not a default anybody inherits.
    #[test]
    fn nothing_declared_registers_nothing() {
        let registry = ClientRegistry::discover(&toml::Table::new());
        assert!(registry.is_empty());
        assert!(registry.ids().is_empty());
    }
}
