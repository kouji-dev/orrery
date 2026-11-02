//! Decision 0097: Orrery's public extension list — unsigned JSON, a bare name
//! resolving to the source its entry names, cached by ETag.

use std::sync::Mutex;

use orrery_registry::list::Kind;
use orrery_registry::remote::{Http, Reply};
use orrery_registry::{
    List, PUBLIC_INDEX, PUBLIC_LIST, RegistryError, Source, fetch_list, is_list,
};

/// One entry with the required fields, plus `extra` (JSON fields, leading comma).
fn entry(id: &str, extra: &str) -> String {
    format!(
        r#"{{"id":"{id}","name":"N","description":"d","author":"a","source":"npm:x","repository":"https://e.x","version":"1.0.0"{extra}}}"#
    )
}

fn list_of(entries: &[String]) -> String {
    format!(r#"{{"schema":1,"extensions":[{}]}}"#, entries.join(","))
}

const LIST: &str = r#"{
  "schema": 1,
  "extensions": [
    { "id": "buildgraph", "name": "Buildgraph", "description": "The build graph.",
      "author": "kouji-dev", "source": "npm:@kouji/orrery-ext-buildgraph",
      "repository": "https://github.com/kouji-dev/buildgraph", "version": "1.2.0",
      "keywords": ["build"], "capabilities": ["read", "spawn"] },
    { "id": "lint", "name": "Lint", "description": "Lints.", "author": "someone",
      "source": "github:someone/lint", "repository": "https://github.com/someone/lint",
      "version": "0.3.1" },
    { "id": "notes", "name": "Notes", "description": "Notes.", "author": "someone",
      "source": "https://gitlab.com/someone/notes.git#v2", "repository": "https://github.com/someone/notes",
      "version": "2.0.0" }
  ]
}"#;

fn source(s: &str) -> Source {
    s.parse().unwrap()
}

#[test]
fn the_public_index_is_the_list_on_orrery_releases() {
    assert_eq!(PUBLIC_INDEX, PUBLIC_LIST);
    assert_eq!(
        PUBLIC_LIST,
        "https://raw.githubusercontent.com/kouji-dev/orrery-releases/main/extensions.json"
    );
    assert!(is_list(PUBLIC_LIST) && is_list("./mirror/Extensions.JSON"));
    assert!(!is_list("https://corp.example/index.toml"));
}

#[test]
fn a_bare_name_resolves_to_its_entrys_source_at_the_listed_or_asked_version() {
    let list = List::parse(LIST, "extensions.json").unwrap();
    let to = |asked: &str| {
        list.resolve(&source(asked), PUBLIC_LIST)
            .unwrap()
            .to_string()
    };
    assert_eq!(to("buildgraph"), "npm:@kouji/orrery-ext-buildgraph@1.2.0");
    assert_eq!(
        to("buildgraph@1.1.0"),
        "npm:@kouji/orrery-ext-buildgraph@1.1.0"
    );
    assert_eq!(
        to("lint"),
        "github:someone/lint#lint@0.3.1",
        "the entry's id picks in the repository"
    );
    assert_eq!(
        to("notes"),
        "https://gitlab.com/someone/notes.git#v2",
        "a git source keeps its own ref"
    );
    // Not a bare name: untouched.
    assert_eq!(to("npm:other"), "npm:other");

    let err = list.resolve(&source("nothere"), PUBLIC_LIST).unwrap_err();
    assert!(
        matches!(&err, RegistryError::NotInIndex { id, index } if id == "nothere" && index == PUBLIC_LIST),
        "{err:?}"
    );
}

#[test]
fn a_list_missing_a_field_or_of_another_schema_is_refused() {
    let err = List::parse(r#"{"schema":1,"extensions":[{"id":"x"}]}"#, "l.json").unwrap_err();
    assert!(matches!(err, RegistryError::Syntax { .. }), "{err:?}");
    let err = List::parse(r#"{"schema":2,"extensions":[]}"#, "l.json").unwrap_err();
    assert!(
        matches!(err, RegistryError::UnknownSchema { .. }),
        "{err:?}"
    );
    assert!(List::parse(r#"{"schema":1,"extensions":[]}"#, "l.json").is_ok());
}

struct Fake {
    body: Option<&'static str>,
    seen: Mutex<Vec<Option<String>>>,
}

impl Http for Fake {
    fn get(&self, _url: &str, etag: Option<&str>) -> Result<Reply, String> {
        self.seen.lock().unwrap().push(etag.map(ToOwned::to_owned));
        let body = self.body.ok_or("connection refused")?;
        if etag == Some("\"v1\"") {
            return Ok(Reply::NotModified);
        }
        Ok(Reply::Body {
            bytes: body.as_bytes().to_vec(),
            etag: Some("\"v1\"".to_owned()),
        })
    }
}

#[test]
fn the_list_is_fetched_cached_by_etag_and_used_offline() {
    let cache = tempfile::tempdir().unwrap();
    let up = Fake {
        body: Some(LIST),
        seen: Mutex::default(),
    };
    let (list, _, offline) = fetch_list(&up, PUBLIC_LIST, cache.path()).unwrap();
    assert_eq!(list.extensions.len(), 3);
    assert!(offline.is_none());
    let (again, _, _) = fetch_list(&up, PUBLIC_LIST, cache.path()).unwrap();
    assert_eq!(again, list, "a 304 reuses the cached copy");
    assert_eq!(
        up.seen.lock().unwrap().last().unwrap().as_deref(),
        Some("\"v1\"")
    );

    let down = Fake {
        body: None,
        seen: Mutex::default(),
    };
    let (cached, _, offline) = fetch_list(&down, PUBLIC_LIST, cache.path()).unwrap();
    assert_eq!(cached, list);
    assert!(offline.is_some());

    let empty = tempfile::tempdir().unwrap();
    let err = fetch_list(&down, PUBLIC_LIST, empty.path()).unwrap_err();
    assert!(matches!(err, RegistryError::IndexFetch { .. }), "{err:?}");
    let err = fetch_list(&down, "http://example.com/extensions.json", empty.path()).unwrap_err();
    assert!(
        matches!(err, RegistryError::InsecureIndex { .. }),
        "{err:?}"
    );
}

#[test]
fn an_entry_without_the_new_fields_still_parses_and_writes_none_of_them() {
    let old = List::parse(&list_of(&[entry("buildgraph", "")]), "l.json").unwrap();
    let e = &old.extensions[0];
    assert!(e.kinds.is_empty() && e.npm.is_none() && !e.builtin);
    assert!(e.added.is_none() && e.updated.is_none());
    let json = serde_json::to_string(e).unwrap();
    for field in ["kinds", "npm", "builtin", "added", "updated"] {
        assert!(
            !json.contains(&format!("\"{field}\":")),
            "{field} should be skipped when unset: {json}"
        );
    }
}

#[test]
fn each_new_field_parses() {
    let extra = r#","kinds":["client","session-store","agents"],"npm":"orrery-ext-b","builtin":true,"added":"2026-10-01","updated":"2026-11-01""#;
    let list = List::parse(&list_of(&[entry("buildgraph", extra)]), "l.json").unwrap();
    let e = &list.extensions[0];
    assert_eq!(
        e.kinds,
        vec![Kind::Client, Kind::SessionStore, Kind::Agents]
    );
    assert_eq!(e.npm.as_deref(), Some("orrery-ext-b"));
    assert!(e.builtin);
    assert_eq!(e.added.as_deref(), Some("2026-10-01"));
    assert_eq!(e.updated.as_deref(), Some("2026-11-01"));
    let json = serde_json::to_string(e).unwrap();
    assert!(
        json.contains(r#""kinds":["client","session-store","agents"]"#),
        "{json}"
    );
}

#[test]
fn an_unknown_kind_is_refused_and_the_message_names_the_entry_and_the_allowed_kinds() {
    let text = list_of(&[entry("buildgraph", r#","kinds":["client","toolbox"]"#)]);
    let err = List::parse(&text, "l.json").unwrap_err();
    assert!(
        matches!(&err, RegistryError::UnknownKind { id, .. } if id == "buildgraph"),
        "{err:?}"
    );
    let msg = err.to_string();
    assert!(
        msg.contains("toolbox") && msg.contains("session-store"),
        "{msg}"
    );
}

#[test]
fn a_date_that_is_not_yyyy_mm_dd_is_refused_and_names_the_entry() {
    for bad in [
        "2026-13-01",
        "11/01/2026",
        "2026-11-1",
        "2026-11-01T00:00:00Z",
    ] {
        let text = list_of(&[entry("lint", &format!(r#","updated":"{bad}""#))]);
        let err = List::parse(&text, "l.json").unwrap_err();
        assert!(
            matches!(&err, RegistryError::BadDate { id, field, .. } if id == "lint" && field == "updated"),
            "{bad}: {err:?}"
        );
    }
    let text = list_of(&[entry("lint", r#","added":"2026-11-01""#)]);
    assert!(List::parse(&text, "l.json").is_ok(), "a valid date parses");
}

#[test]
fn a_repeated_id_is_refused_and_the_message_names_it() {
    let text = list_of(&[entry("lint", ""), entry("lint", "")]);
    let err = List::parse(&text, "l.json").unwrap_err();
    assert!(
        matches!(&err, RegistryError::DuplicateId { id, .. } if id == "lint"),
        "{err:?}"
    );
    assert!(err.to_string().contains("`lint`"), "{err}");
}
