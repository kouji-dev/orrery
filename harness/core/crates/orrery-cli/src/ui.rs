//! Renderer selection. Every renderer is a contribution; none is privileged,
//! the linked-in ones included.
//!
//! # What this module does not know
//!
//! Which renderers exist. It used to be an enum with an arm per client and a
//! launcher per arm, which is why the binary linked two renderers and could not
//! be given a third. Now it asks a [`ClientCatalog`] — filled by the facade,
//! which links whatever the build's features say, and by the `[ui.<id>]` tables
//! configuration describes — and the answer is a [`ClientDef`] this file cannot
//! tell apart from any other.
//!
//! The default is chosen by [`Role`], not by name: a human renderer at a
//! terminal, a machine-readable one down a pipe. A build that registered
//! neither has no default and says so, because drawing nothing and calling it
//! success is worse than one honest sentence.
//!
//! Implementation plan: `harness/docs/plans/17-cli.md` task 2, and
//! `harness/docs/plans/19-extension-seams.md` task C.

use std::sync::Arc;

use orrery_client_host::{ClientCatalog, ClientDef, Role};
use orrery_client_spec::ClientRegistry;

/// Start an external client, and check first that it is installed.
///
/// Re-exported so a caller selecting a renderer needs one import, not two.
pub use orrery_client_spec::{probe as probe_client, spawn as spawn_client};

/// `--ui` could not be honoured.
#[derive(Debug, thiserror::Error)]
pub enum UiError {
    /// An id nothing registered. The message lists what *is* registered,
    /// because the whole point of an open set is that a person cannot be
    /// expected to guess what is in it.
    #[error(
        "there is no `{name}` client. Registered: {}\n\
         A client is either linked into this build or a `[ui.<id>]` table with a \
         `command`; see the `client.toml` shipped beside any client.",
        .registered.join(", ")
    )]
    Unknown {
        /// What was asked for.
        name: String,
        /// Every id that would have worked.
        registered: Vec<String>,
    },
    /// Nothing can draw. A build with no renderer compiled in and no
    /// `[ui.<id>]` table describing one.
    #[error(
        "this build has no {what} client, so there is nothing to show the session \
         with. Install one and describe it in a `[ui.<id>]` table, or build with \
         the renderer features on."
    )]
    NoClient {
        /// Which kind was wanted, in words a person can act on.
        what: &'static str,
    },
}

/// Which renderer to use, given what was asked for and where stdout goes.
///
/// The tty rule applies to the **interactive** surface — bare `orrery`, and
/// `attach`. `run` is a non-interactive command whose default is its human
/// output regardless of where stdout goes; see [`for_run`].
///
/// # Errors
///
/// [`UiError`] when `--ui` named something nothing registered, or when nothing
/// can draw at all.
pub fn resolve(
    explicit: Option<&str>,
    json: bool,
    tty: bool,
    catalog: &ClientCatalog,
) -> Result<Arc<ClientDef>, UiError> {
    if json {
        return catalog
            .for_role(Role::Machine)
            .ok_or(UiError::NoClient { what: "events" });
    }
    match explicit {
        Some(name) => named(name, catalog),
        None => catalog.default_for(tty).ok_or(UiError::NoClient {
            what: if tty { "drawing" } else { "events" },
        }),
    }
}

/// Which renderer `run` uses, and whether it uses one at all.
///
/// `--json` and a machine-readable `--ui` give events; everything else gives
/// the final text, which is what `None` means here. A piped `orrery run` still
/// prints text, because a script that pipes it and wanted events says `--json`
/// — guessing from a pipe would mean the same command printed different things
/// under `| tee`. An unknown `--ui` is still an error: a typo must not quietly
/// become the default.
///
/// # Errors
///
/// [`UiError`] when `--ui` named something nothing registered, or when events
/// were asked for and nothing can emit them.
pub fn for_run(
    explicit: Option<&str>,
    json: bool,
    catalog: &ClientCatalog,
) -> Result<Option<Arc<ClientDef>>, UiError> {
    if json {
        return catalog
            .for_role(Role::Machine)
            .map(Some)
            .ok_or(UiError::NoClient { what: "events" });
    }
    match explicit {
        Some(name) => {
            let def = named(name, catalog)?;
            Ok((def.role == Role::Machine).then_some(def))
        }
        None => Ok(None),
    }
}

/// The renderer with this id.
fn named(name: &str, catalog: &ClientCatalog) -> Result<Arc<ClientDef>, UiError> {
    catalog.get(name).ok_or_else(|| UiError::Unknown {
        name: name.to_owned(),
        registered: catalog.ids().into_iter().map(str::to_owned).collect(),
    })
}

/// Whether stdout is a terminal.
#[must_use]
pub fn stdout_is_tty() -> bool {
    std::io::IsTerminal::is_terminal(&std::io::stdout())
}

/// Every client this build can select: the renderers the facade linked, plus
/// every `[ui.<id>]` table the layers in force describe.
///
/// A `[ui.<id>]` table that does not parse is reported on stderr and left out:
/// one broken table is one client missing, not an `orrery` that will not run.
#[must_use]
pub fn catalog(resolved: &orrery_config::ResolvedConfig) -> ClientCatalog {
    let mut catalog = ClientCatalog::new();
    // The facade is the one crate allowed to name a renderer. This file cannot,
    // and after this line it does not know which ones arrived.
    orrery_harness::features::register_clients(&mut catalog);

    let described = ClientRegistry::discover(&ConfiguredClients(resolved));
    for problem in described.problems() {
        eprintln!("orrery: {problem}");
    }
    catalog.register_described(&described);
    catalog
}

/// The `[ui.<id>]` tables a resolved configuration holds.
///
/// A newtype because `orrery-client-spec` is published and `orrery-config` is
/// not, so the trait cannot be implemented over there — and because this binary
/// is the composition root, which is the one place allowed to know both halves
/// at once.
pub struct ConfiguredClients<'a>(pub &'a orrery_config::ResolvedConfig);

impl orrery_client_spec::UiTables for ConfiguredClients<'_> {
    fn ui_tables(&self) -> Vec<(String, toml::Table)> {
        self.0
            .values
            .effective()
            .get("ui")
            .and_then(toml::Value::as_table)
            .map(orrery_client_spec::UiTables::ui_tables)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_client_host::{RenderCtx, RenderError, Renderer, RendererFactory};

    struct Never;

    impl RendererFactory for Never {
        fn open(&self, _ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
            Err(RenderError::Renderer("a test factory never opens".into()))
        }
    }

    /// A catalog shaped like a real build: one drawing renderer, one event
    /// stream, and a client nothing in this repository has heard of.
    fn built() -> ClientCatalog {
        let mut catalog = ClientCatalog::new();
        catalog.register(ClientDef::in_process(
            "drawing",
            "a TUI",
            Role::Human,
            Arc::new(Never),
        ));
        catalog.register(ClientDef::in_process(
            "events",
            "a stream",
            Role::Machine,
            Arc::new(Never),
        ));
        let tables: toml::Table = "[acme]\ncommand = \"acme-client\"\n"
            .parse()
            .expect("the fixture parses");
        catalog.register_described(&ClientRegistry::discover(&tables));
        catalog
    }

    /// Piping the output selects the machine-readable renderer, and a terminal
    /// selects the drawing one — by role, never by name.
    #[test]
    fn defaults_to_events_without_a_tty() {
        let catalog = built();
        assert_eq!(
            resolve(None, false, false, &catalog).expect("a default").id,
            "events"
        );
        assert_eq!(
            resolve(None, false, true, &catalog).expect("a default").id,
            "drawing"
        );
    }

    /// `--json` wins over the tty, and `--ui` wins over the default — including
    /// a `--ui` naming a client core has never heard of.
    #[test]
    fn explicit_beats_the_default() {
        let catalog = built();
        assert_eq!(
            resolve(None, true, true, &catalog)
                .expect("a machine client")
                .id,
            "events"
        );

        let def = resolve(Some("acme"), false, false, &catalog).expect("acme resolves");
        assert_eq!(def.id, "acme");
        assert_eq!(
            def.spec().expect("a described client").command,
            "acme-client"
        );
        assert!(def.factory().is_none(), "a stranger is not linked in");
    }

    /// `run` prints text unless it is asked for events.
    #[test]
    fn run_is_text_unless_asked() {
        let catalog = built();
        assert!(
            for_run(None, false, &catalog)
                .expect("no name to resolve")
                .is_none()
        );
        assert_eq!(
            for_run(None, true, &catalog)
                .expect("a machine client")
                .expect("events")
                .id,
            "events"
        );
        assert!(
            for_run(Some("drawing"), false, &catalog)
                .expect("drawing resolves")
                .is_none(),
            "`run` still prints text when a drawing client was asked for"
        );
    }

    /// An id nothing registered names what would have worked, rather than
    /// listing the arms of an enum somebody would have had to edit.
    #[test]
    fn an_unknown_id_lists_what_is_registered() {
        let catalog = built();
        let err =
            resolve(Some("nope"), false, true, &catalog).expect_err("nothing registered `nope`");
        let UiError::Unknown { name, registered } = &err else {
            panic!("the wrong error: {err}");
        };
        assert_eq!(name, "nope");
        assert_eq!(registered, &["acme", "drawing", "events"]);
        assert!(err.to_string().contains("acme"), "{err}");

        assert!(
            for_run(Some("nope"), false, &catalog).is_err(),
            "a typo must not quietly become the default"
        );
    }

    /// A build that registered nothing fails with a sentence rather than
    /// drawing nothing and calling it success.
    #[test]
    fn a_build_with_no_client_says_so() {
        let catalog = ClientCatalog::new();
        for err in [
            resolve(None, false, true, &catalog).expect_err("nothing to draw with"),
            resolve(None, false, false, &catalog).expect_err("nothing to stream with"),
            resolve(None, true, true, &catalog).expect_err("nothing to stream with"),
        ] {
            assert!(matches!(err, UiError::NoClient { .. }), "{err}");
            assert!(err.to_string().contains("Install one"), "{err}");
        }
    }
}
