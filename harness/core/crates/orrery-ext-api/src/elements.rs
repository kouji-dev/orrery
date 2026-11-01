//! What a client must draw, and how elements are registered (decisions 0039,
//! 0040 and 0041, as amended by decision 0042).
//!
//! - **Required** ([`REQUIRED_TO_RUN`]): every Tier 1 node and element, the
//!   chrome the host declares. A client that does not draw one is an error, at
//!   install and at attach: the message names the elements and tells its author
//!   to implement them. There is no fallback and no safe default for a missing
//!   required element.
//! - **Everything else** is Tier 2 (the core set beyond Tier 1, and any element
//!   an extension provides). A client's claim is proven by its fixtures when it
//!   ships them; a claim nothing defines, or one that fails its fixture,
//!   counts as not drawn.
//!
//! A client's `draws` lists **every** element id it implements, the required
//! set included.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

use crate::manifest::{ClientGrant, ElementDecl, ExtensionManifest};

/// What a client must draw (decision 0042 §1): every Tier 1 node and element
/// but `fullscreen` (a mode of `layout`) and `agentview` (a client without
/// agent views still runs). A client missing one is refused at install,
/// registration and attach.
pub const REQUIRED_TO_RUN: &[&str] = &[
    "layout", "banner", "thread", "message", "input", "footer", "status", "overlay", "dock",
    "consent", "trust", "toast", "retry", "update", "exit", "notify", "mode",
];

/// The core element set: what every client draws, and what a fallback may
/// name. The one list lives in `orrery-proto` (`CORE_IDS`): the screen's
/// structure (`layout`, `fullscreen`, `overlay`), then the design's elements.
pub use orrery_proto::ui::CORE_IDS as CORE;

/// Whether `id` is chrome the host alone provides (invariant 12, decision
/// 0039 §4): the screen's structure and the Tier 1 elements, so an extension
/// may not provide one.
#[must_use]
pub fn is_tier1(id: &str) -> bool {
    orrery_proto::STRUCTURE_IDS.contains(&id) || orrery_proto::TIER1_ELEMENTS.contains(&id)
}

/// Whether `id` is in the core set.
#[must_use]
pub fn is_core(id: &str) -> bool {
    CORE.contains(&id)
}

/// What a client draws, sorted into what matters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Assessment {
    /// Required elements it does not draw: a refusal.
    pub missing_required: Vec<String>,
    /// Claims nothing defines: counted as not drawn.
    pub unknown: Vec<String>,
}

/// Assess a client's `draws`. `known` is every element some installed
/// extension provides, beyond [`CORE`].
#[must_use]
pub fn assess(draws: &[String], known: &BTreeSet<String>) -> Assessment {
    let has = |id: &str| draws.iter().any(|d| d == id);
    Assessment {
        missing_required: REQUIRED_TO_RUN
            .iter()
            .filter(|id| !has(id))
            .map(|s| (*s).to_owned())
            .collect(),
        unknown: draws
            .iter()
            .filter(|d| !is_core(d) && !known.contains(d.as_str()))
            .cloned()
            .collect(),
    }
}

impl Assessment {
    /// Why the client cannot run, or `None` when it can.
    #[must_use]
    pub fn refusal(&self, client: &str) -> Option<String> {
        if self.missing_required.is_empty() {
            return None;
        }
        Some(format!(
            "client \"{client}\" does not draw {} — implement {} (see extensions/README.md, \"Writing a client\")",
            self.missing_required.join(", "),
            if self.missing_required.len() == 1 {
                "it"
            } else {
                "them"
            },
        ))
    }

    /// The install warning: each claim nothing defines. `None` when there is
    /// nothing to say.
    #[must_use]
    pub fn warning(&self, client: &str) -> Option<String> {
        (!self.unknown.is_empty()).then(|| {
            format!(
                "client \"{client}\" claims {}, which no installed extension defines: counted as not drawn",
                self.unknown.join(", ")
            )
        })
    }
}

/// Whether a client may answer consent prompts (decision 0041 §2): it draws
/// `consent` **and** holds the `consent` grant.
///
/// # Errors
///
/// The sentence naming why not.
pub fn consent_verdict(
    client: &str,
    draws: &[String],
    grants: &[ClientGrant],
) -> Result<(), String> {
    if !draws.iter().any(|d| d == "consent") {
        return Err(format!("client \"{client}\" has no consent screen"));
    }
    if !grants.contains(&ClientGrant::Consent) {
        return Err(format!(
            "client \"{client}\" does not hold the consent grant (its `[grants] client` lacks \"consent\", or a managed layer refuses it)"
        ));
    }
    Ok(())
}

/// One element an installed extension provides.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registered {
    /// The providing extension.
    pub ext: String,
    /// Its declaration.
    pub decl: ElementDecl,
}

/// Every element installed extensions provide (decision 0039 §1): one owner
/// per id, no shadowing.
#[derive(Clone, Debug, Default)]
pub struct ElementRegistry {
    by_id: BTreeMap<String, Registered>,
}

impl ElementRegistry {
    /// Register a manifest's elements.
    ///
    /// # Errors
    ///
    /// An id another extension already provides.
    pub fn add(&mut self, manifest: &ExtensionManifest) -> Result<(), String> {
        let ext = manifest.name.to_string();
        for decl in &manifest.provides.elements {
            if let Some(owner) = self.by_id.get(&decl.id)
                && owner.ext != ext
            {
                return Err(format!(
                    "element `{}` is already provided by `{}`; `{ext}` cannot shadow it (decision 0039): rename it, e.g. `{ext}.{}`",
                    decl.id,
                    owner.ext,
                    decl.id.rsplit('.').next().unwrap_or(&decl.id)
                ));
            }
        }
        for decl in &manifest.provides.elements {
            self.by_id.insert(
                decl.id.clone(),
                Registered {
                    ext: ext.clone(),
                    decl: decl.clone(),
                },
            );
        }
        Ok(())
    }

    /// One provided element.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Registered> {
        self.by_id.get(id)
    }

    /// The core element a client that cannot draw `id` is sent.
    #[must_use]
    pub fn fallback_for(&self, id: &str) -> Option<&str> {
        self.by_id.get(id).map(|r| r.decl.fallback.as_str())
    }

    /// Every provided element, by id.
    pub fn provided(&self) -> impl Iterator<Item = &Registered> {
        self.by_id.values()
    }

    /// Every element id that exists: the core set and what is provided.
    #[must_use]
    pub fn known(&self) -> BTreeSet<String> {
        CORE.iter()
            .map(|s| (*s).to_owned())
            .chain(self.by_id.keys().cloned())
            .collect()
    }
}

/// The install-time gate for a package that declares clients or elements
/// (decision 0039 §5, 0040 §4-5): runs each element's conformance fixture,
/// refuses a client missing what it needs to run, and returns the warnings for
/// what it lacks.
///
/// # Errors
///
/// The sentence naming what is wrong and the fix.
pub fn check_package(manifest: &ExtensionManifest, dir: &Path) -> Result<Vec<String>, String> {
    let mut own = BTreeSet::new();
    for decl in &manifest.provides.elements {
        check_element(&manifest.name.to_string(), decl, dir)?;
        own.insert(decl.id.clone());
    }
    // Fields that parse but do nothing (`renderers`) warn at install, never degrade a load.
    let mut warnings = manifest.notes();
    for client in &manifest.provides.clients {
        let a = assess(&client.draws, &own);
        if let Some(why) = a.refusal(&client.id) {
            return Err(why);
        }
        warnings.extend(a.warning(&client.id));
    }
    Ok(warnings)
}

/// One thing the installer hands a client in probe mode: draw `element` from
/// `props`, and say whether it could (`orrery-conformance/1`, one JSON object
/// per line each way).
#[derive(Clone, Debug, PartialEq)]
pub struct ProbeCase {
    /// The element.
    pub element: String,
    /// Which case of its fixture: `base`, a state's name, or `props`.
    pub case: String,
    /// The view model to draw.
    pub props: Value,
}

/// What running the cases showed: each claim that failed, with why.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Proof {
    /// Element id -> what went wrong. A claim that ran and failed counts as
    /// not drawn (decision 0040 §5).
    pub failed: BTreeMap<String, String>,
}

/// The cases of a client's own fixtures: for each element it claims, the file
/// `<fixtures>/<element>.json`, in the design's shape (`{ "base", "states" }`,
/// each state a shallow patch over the base) or as `{ "props" }` (or a list of
/// them). A claim with no file is not run. Cases are in claim order.
///
/// # Errors
///
/// The sentence naming the unreadable file.
pub fn probe_cases(
    client: &crate::manifest::ClientDecl,
    dir: &Path,
) -> Result<Vec<ProbeCase>, String> {
    let Some(fixtures) = &client.fixtures else {
        return Ok(Vec::new());
    };
    let mut cases = Vec::new();
    for element in &client.draws {
        let rel = format!("{fixtures}/{element}.json");
        if !dir.join(&rel).is_file() {
            continue;
        }
        let doc = read_json(&client.id, element, "client fixture", &rel, dir)?;
        let mut push = |case: &str, props: Value| {
            cases.push(ProbeCase {
                element: element.clone(),
                case: case.to_owned(),
                props,
            });
        };
        if let Some(base) = doc.get("base") {
            push("base", base.clone());
            if let Some(states) = doc.get("states").and_then(Value::as_object) {
                for (name, patch) in states {
                    let mut merged = base.clone();
                    if let (Some(m), Some(p)) = (merged.as_object_mut(), patch.as_object()) {
                        for (k, v) in p {
                            m.insert(k.clone(), v.clone());
                        }
                    }
                    push(name, merged);
                }
            }
        } else if let Value::Array(list) = &doc {
            for (i, item) in list.iter().enumerate() {
                push(
                    &format!("props{i}"),
                    item.get("props").cloned().unwrap_or(Value::Null),
                );
            }
        } else if let Some(props) = doc.get("props") {
            push("props", props.clone());
        } else {
            return Err(format!(
                "client `{}`: fixture `{rel}` must be {{ \"base\", \"states\" }} or {{ \"props\" }} (or a list of them)",
                client.id
            ));
        }
    }
    Ok(cases)
}

/// A client's claims, less those that failed their fixture.
#[must_use]
pub fn proven_draws(draws: &[String], failed: &BTreeMap<String, String>) -> Vec<String> {
    draws
        .iter()
        .filter(|d| !failed.contains_key(d.as_str()))
        .cloned()
        .collect()
}

/// Judge a client by what its fixtures showed (decision 0039 §5): a failed
/// claim on a required element refuses it, the same as not drawing it; any
/// other failed claim counts as not drawn and is warned.
///
/// # Errors
///
/// The refusal, naming the elements, what went wrong and the fix.
pub fn judge(client: &crate::manifest::ClientDecl, proof: &Proof) -> Result<Vec<String>, String> {
    let bad_required: Vec<String> = REQUIRED_TO_RUN
        .iter()
        .filter_map(|id| proof.failed.get(*id).map(|why| format!("{id} ({why})")))
        .collect();
    if !bad_required.is_empty() {
        return Err(format!(
            "client \"{}\" fails its fixtures for {}: every Tier 1 element is required. Fix the drawing of {} so its fixture passes",
            client.id,
            bad_required.join(", "),
            if bad_required.len() == 1 {
                "it"
            } else {
                "them"
            }
        ));
    }
    let mut warnings = Vec::new();
    for (id, why) in &proof.failed {
        warnings.push(format!(
            "client \"{}\" claims {id} but fails its fixture ({why}): counted as not drawn",
            client.id
        ));
    }
    Ok(warnings)
}

fn read_json(ext: &str, id: &str, what: &str, rel: &str, dir: &Path) -> Result<Value, String> {
    let path = dir.join(rel);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        format!(
            "element `{id}` of `{ext}`: {what} `{rel}` cannot be read ({e}): \
             ship it in the package, relative to its orrery.toml"
        )
    })?;
    serde_json::from_str(&text)
        .map_err(|e| format!("element `{id}` of `{ext}`: {what} `{rel}` is not JSON: {e}"))
}

/// The conformance run for one provided element: the fallback is a core
/// element, the fixture parses and carries props, and the props fit the schema
/// when the element ships one.
fn check_element(ext: &str, decl: &ElementDecl, dir: &Path) -> Result<(), String> {
    if !is_core(&decl.fallback) {
        return Err(format!(
            "element `{}` of `{ext}`: fallback `{}` is not a core element: name one every client draws (text, stack, markdown, …)",
            decl.id, decl.fallback
        ));
    }
    let fixture = read_json(ext, &decl.id, "fixture", &decl.fixture, dir)?;
    let cases: Vec<&Value> = match &fixture {
        Value::Array(cases) => cases.iter().collect(),
        one => vec![one],
    };
    let schema = decl
        .props
        .as_deref()
        .map(|rel| read_json(ext, &decl.id, "props schema", rel, dir))
        .transpose()?;
    for case in cases {
        let Some(props) = case.get("props").filter(|p| p.is_object()) else {
            return Err(format!(
                "element `{}` of `{ext}`: fixture `{}` must be {{ \"props\": {{ … }} }} (or a list of them)",
                decl.id, decl.fixture
            ));
        };
        if let Some(schema) = &schema {
            fit(&decl.id, props, schema)?;
        }
    }
    Ok(())
}

/// The part of JSON Schema a props file uses: `required`, and the `type` of
/// each listed property.
fn fit(id: &str, props: &Value, schema: &Value) -> Result<(), String> {
    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        for key in required.iter().filter_map(Value::as_str) {
            if props.get(key).is_none() {
                return Err(format!(
                    "element `{id}`: fixture props lack `{key}`, which its props schema requires"
                ));
            }
        }
    }
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        for (key, spec) in properties {
            let (Some(value), Some(want)) =
                (props.get(key), spec.get("type").and_then(Value::as_str))
            else {
                continue;
            };
            let ok = match want {
                "string" => value.is_string(),
                "number" => value.is_number(),
                "integer" => value.is_i64() || value.is_u64(),
                "boolean" => value.is_boolean(),
                "array" => value.is_array(),
                "object" => value.is_object(),
                _ => true,
            };
            if !ok {
                return Err(format!(
                    "element `{id}`: fixture prop `{key}` is not a {want}, as its props schema says"
                ));
            }
        }
    }
    Ok(())
}
