//! A mod's file (decision 0124): our keys plus one A2UI message. `orrery.toml`
//! only points at it (`[surface.<id>] path`).
//!
//! ```json
//! { "place": "pane.right", "title": "PR board", "state": { "reviewed": 0 },
//!   "feeds": { "prs": { "http": { "url": "https://api.github.com/…/pulls" }, "every": 120,
//!              "map": { "number": { "@path": "number" } } } },
//!   "on": [ { "event": "feed.updated", "cooldown": 600,
//!             "do": [ { "event": { "name": "notify", "context": { "text": "New pull requests." } } } ] } ],
//!   "a2ui": { "version": "1.0", "createSurface": { … } } }
//! ```
//!
//! [`ModFile`] is the shape; the host checks the rest (the surface against the
//! catalog, every expression, the feeds' addresses) and names the JSON path.
//! [`Reach`] is what the file can reach, worked out from it: what install shows.
//!
//! # Limits
//!
//! - A credential is `${/creds/<name>}` in a feed's URL or headers, and only
//!   there; a request carrying one names its host literally.
//! - The reach is read from the file as written: a URL built from data is
//!   refused, so nothing reaches a host the reach card does not list.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::Placement;

/// One mod file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModFile {
    /// Where its surface goes: `inline`, `pane.left`, `pane.right`, `band`,
    /// `footer`, `after.tool` or `after.message`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Placement>,
    /// The label drawn above it, and its tab's name in a pane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// `after.tool` only: the tools it goes under, a name or a glob.
    #[serde(default, rename = "match", skip_serializing_if = "Option::is_none")]
    pub matches: Option<String>,
    /// `/state`'s starting values, kept per workspace by the host.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub state: Map<String, Value>,
    /// `/feeds/<id>`, by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub feeds: BTreeMap<String, Feed>,
    /// Rules: what happens when.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<Rule>,
    /// The surface: one A2UI `createSurface` message. A file without one
    /// only reacts (`on`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub a2ui: Option<crate::a2ui::Message>,
}

/// A feed: data the host fetches or reads, at `/feeds/<id>` as `rows`,
/// `count`, `status`, `error` and `at`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Feed {
    /// A GET: `https` to any host, `http` only to `localhost`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http: Option<HttpFeed>,
    /// A file or a glob in the workspace, read again when it changes. A `.json` file
    /// is its JSON; a `.md` file is a note: `{file, name, text, sections}`, each `#`
    /// heading's bullets under `sections/<heading in lower case>` as `{text}` rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// Seconds between two fetches: at least 15 for a remote host, 3 for
    /// `localhost`. Default 60.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u64>,
    /// A JSON Pointer to the list in what came back; the whole when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub select: Option<String>,
    /// Each row's fields, as A2UI expressions over one item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub map: Option<Map<String, Value>>,
    /// The most rows kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    /// The rows last first: a glob's files by name, newest name first (dated notes).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub newest: bool,
}

/// A feed's request.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HttpFeed {
    /// Where, written out: the host is literal.
    pub url: String,
    /// Headers; `${/creds/<name>}` places a stored credential.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
}

/// What a rule listens to.
#[non_exhaustive]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum RuleEvent {
    /// A file a file feed reads changed: `/event` is `{path}`.
    #[serde(rename = "file.changed")]
    FileChanged,
    /// A feed has new rows: `/event` is `{feed, count, added}`.
    #[serde(rename = "feed.updated")]
    FeedUpdated,
    /// A turn started: `/event` is `{}`.
    #[serde(rename = "turn.start")]
    TurnStart,
    /// A turn ended: `/event` is `{}`.
    #[serde(rename = "turn.end")]
    TurnEnd,
    /// A tool call ended: `/event` is `{tool, ok}`.
    #[serde(rename = "tool.after")]
    ToolAfter,
}

/// `{event, if, do, cooldown}` (decision 0124 §8).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// What it listens to.
    pub event: RuleEvent,
    /// An A2UI expression over `/event`, `/state`, `/settings` and `/host`.
    #[serde(default, rename = "if", skip_serializing_if = "Option::is_none")]
    pub when: Option<Value>,
    /// A2UI actions, `{"event": {"name": "…", "context": {…}}}`, the host's
    /// own events only, and never `prompt.send`.
    #[serde(rename = "do")]
    pub actions: Vec<Value>,
    /// Seconds before it may fire again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cooldown: Option<u64>,
}

/// What a mod can reach, worked out from its file (decision 0124 §11).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Reach {
    /// Hosts its feeds fetch from.
    pub hosts: Vec<String>,
    /// Workspace files and globs its feeds read.
    pub files: Vec<String>,
    /// Stored credentials its feeds send, by name.
    pub creds: Vec<String>,
    /// Whether a button sends a prompt to the agent (`prompt.send`).
    pub prompts: bool,
}

impl Reach {
    /// The reach card, one line each, as install and `orrery ext check` print it.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let list = |v: &[String]| {
            if v.is_empty() {
                "nothing".to_owned()
            } else {
                v.join(", ")
            }
        };
        vec![
            format!("fetches from  {}", list(&self.hosts)),
            format!("reads         {}", list(&self.files)),
            format!("sends keys    {}", list(&self.creds)),
            format!(
                "prompts       {}",
                if self.prompts {
                    "sends prompts to the agent, labelled as its own"
                } else {
                    "never sends a prompt"
                }
            ),
        ]
    }

    /// Everything `other` reaches added to this.
    pub fn extend(&mut self, other: Reach) {
        for (mine, theirs) in [
            (&mut self.hosts, other.hosts),
            (&mut self.files, other.files),
            (&mut self.creds, other.creds),
        ] {
            for x in theirs {
                if !mine.contains(&x) {
                    mine.push(x);
                }
            }
        }
        self.prompts |= other.prompts;
    }
}

/// The host of a URL as written: `https://api.github.com/x` is `api.github.com`.
#[must_use]
pub fn url_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = if host.starts_with('[') {
        host.split(']').next().map(|h| h.trim_start_matches('['))?
    } else {
        host.split(':').next()?
    };
    (!host.is_empty()).then_some(host)
}

/// Whether `url`'s host is this machine by name: `localhost`, `127.0.0.1`, `::1`.
#[must_use]
pub fn is_local_url(url: &str) -> bool {
    matches!(url_host(url), Some("localhost" | "127.0.0.1" | "::1"))
}

/// A public address: not private, loopback, link-local, metadata,
/// unspecified, multicast or shared (CGNAT).
#[must_use]
pub fn public(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_multicast()
                || v.is_broadcast()
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || o[0] == 0)
        }
        std::net::IpAddr::V6(v) => {
            let s = v.segments();
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped()
                    .is_some_and(|m| !public(std::net::IpAddr::V4(m))))
        }
    }
}

/// Why a feed may not fetch `url` as written (decision 0124 §6), or `None`:
/// `https://` to any host, `http://` to `localhost` only, no credential in
/// the user part, a literal host, no private or metadata address.
#[must_use]
pub fn url_problem(url: &str) -> Option<String> {
    let local = is_local_url(url);
    if !(url.starts_with("https://") || (url.starts_with("http://") && local)) {
        return Some(
            "a feed fetches `https://` from any host, or `http://` from `localhost` only".into(),
        );
    }
    let authority = url
        .split_once("://")
        .map(|x| x.1)
        .unwrap_or_default()
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    if authority.contains('@') {
        return Some(
            "no credential in the URL's user part: put `${/creds/<name>}` in a header instead"
                .into(),
        );
    }
    let host = url_host(url).unwrap_or_default();
    if host.contains("${") || host.is_empty() {
        return Some(
            "the feed's host is written out literally, so the reach card can name it".into(),
        );
    }
    if host
        .parse::<std::net::IpAddr>()
        .is_ok_and(|ip| !public(ip) && !local)
    {
        return Some(format!(
            "`{host}` is a private or metadata address: a feed reaches public hosts and `localhost` only"
        ));
    }
    None
}

/// Why `host`, resolved to `addrs`, may not be fetched: one private or
/// metadata address refuses it (a `localhost` URL is not resolved).
///
/// # Errors
///
/// The first address that is not public, in words.
pub fn resolved_public(
    host: &str,
    addrs: impl IntoIterator<Item = std::net::IpAddr>,
) -> Result<(), String> {
    for ip in addrs {
        if !public(ip) {
            return Err(format!(
                "`{host}` resolves to {ip}, a private or metadata address: a feed reaches public hosts only"
            ));
        }
    }
    Ok(())
}

/// The credential names a text places (`${/creds/<name>}`), in order.
#[must_use]
pub fn creds_in(text: &str) -> Vec<String> {
    names_in(text, "${/creds/")
}

/// The setting names `text` places, as `${/settings/<key>}`, in order, once each:
/// a feed's URL path and query may take the extension's `[extensions.<id>]` keys.
#[must_use]
pub fn settings_in(text: &str) -> Vec<String> {
    names_in(text, "${/settings/")
}

fn names_in(text: &str, open: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find(open) {
        let after = &rest[i + open.len()..];
        let Some(end) = after.find('}') else { break };
        let name = after[..end].to_owned();
        if !out.contains(&name) {
            out.push(name);
        }
        rest = &after[end..];
    }
    out
}

impl ModFile {
    /// What it reaches, from the file as written.
    #[must_use]
    pub fn reach(&self) -> Reach {
        let mut r = Reach::default();
        for feed in self.feeds.values() {
            if let Some(h) = &feed.http {
                if let Some(host) = url_host(&h.url)
                    && !r.hosts.iter().any(|x| x == host)
                {
                    r.hosts.push(host.to_owned());
                }
                for text in std::iter::once(&h.url).chain(h.headers.values()) {
                    for c in creds_in(text) {
                        if !r.creds.contains(&c) {
                            r.creds.push(c);
                        }
                    }
                }
            }
            if let Some(f) = &feed.file
                && !r.files.contains(f)
            {
                r.files.push(f.clone());
            }
        }
        r.prompts = serde_json::to_value(&self.a2ui).is_ok_and(|v| names_event(&v, "prompt.send"));
        r
    }

    /// The `createSurface` this file shows, when it has one.
    #[must_use]
    pub fn create(&self) -> Option<&crate::a2ui::CreateSurface> {
        self.a2ui.as_ref()?.create_surface.as_ref()
    }
}

/// Whether `v` holds an action `{"event": {"name": name}}` anywhere.
#[must_use]
pub fn names_event(v: &Value, name: &str) -> bool {
    match v {
        Value::Object(m) => {
            m.get("event")
                .and_then(|e| e.get("name"))
                .and_then(Value::as_str)
                == Some(name)
                || m.values().any(|x| names_event(x, name))
        }
        Value::Array(a) => a.iter().any(|x| names_event(x, name)),
        _ => false,
    }
}

/// The JSON Schema of a mod file, published beside the catalog.
#[must_use]
pub fn schema() -> Value {
    serde_json::to_value(schemars::schema_for!(ModFile)).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_decisions_example_reads_and_its_reach_is_worked_out() {
        let f: ModFile = serde_json::from_value(json!({
            "place": "pane.right", "title": "PR board", "state": {"reviewed": 0},
            "feeds": {"prs": {"http": {"url": "https://api.github.com/repos/kouji-dev/orrery/pulls",
                                       "headers": {"Authorization": "Bearer ${/creds/github}"}},
                              "every": 120, "map": {"number": {"@path": "number"}}},
                      "ci": {"file": ".ci/*.json"}},
            "on": [{"event": "feed.updated", "cooldown": 600,
                    "do": [{"event": {"name": "notify", "context": {"text": "New pull requests."}}}]}],
            "a2ui": {"version": "1.0", "createSurface": {"surfaceId": "board",
                "catalogId": crate::a2ui::CATALOG_ID, "components": [
                {"id": "root", "component": "Button", "child": "l",
                 "action": {"event": {"name": "prompt.send", "context": {"text": "Review."}}}},
                {"id": "l", "component": "Text", "text": "Review"}]}}
        }))
        .unwrap();
        let r = f.reach();
        assert_eq!(r.hosts, ["api.github.com"]);
        assert_eq!(r.files, [".ci/*.json"]);
        assert_eq!(r.creds, ["github"]);
        assert!(r.prompts);
        assert_eq!(r.lines().len(), 4);
        assert!(serde_json::from_value::<ModFile>(json!({"placed": "band"})).is_err());
        assert!(schema()["definitions"]["Feed"].is_object());
    }

    #[test]
    fn hosts_and_creds_read_as_written() {
        assert_eq!(
            url_host("https://u:p@api.x.dev:8443/a?b"),
            Some("api.x.dev")
        );
        assert_eq!(url_host("http://[::1]:3000/"), Some("::1"));
        assert_eq!(url_host("nope"), None);
        assert!(url_problem("https://api.github.com/x").is_none());
        assert!(url_problem("http://localhost:3000/x").is_none());
        assert!(url_problem("http://example.com/").is_some());
        assert!(url_problem("https://u:p@x.dev/").is_some());
        assert!(url_problem("https://10.0.0.1/").is_some());
        assert!(resolved_public("x", ["169.254.169.254".parse().unwrap()]).is_err());
        assert_eq!(
            creds_in("a ${/creds/x} b ${/creds/y} ${/creds/x}"),
            ["x", "y"]
        );
    }
}
