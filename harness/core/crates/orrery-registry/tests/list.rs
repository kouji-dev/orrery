//! Decision 0097: Orrery's public extension list — unsigned JSON, a bare name
//! resolving to the source its entry names, cached by ETag.

use std::sync::Mutex;

use orrery_registry::remote::{Http, Reply};
use orrery_registry::{List, PUBLIC_INDEX, PUBLIC_LIST, RegistryError, Source, fetch_list, is_list};

const LIST: &str = r#"{
  "schema": 1,
  "extensions": [
    { "id": "buildgraph", "name": "Buildgraph", "description": "The build graph.",
      "author": "kouji-dev", "source": "npm:@kouji/orrery-ext-buildgraph",
      "repository": "https://github.com/kouji-dev/buildgraph", "version": "1.2.0",
      "keywords": ["build"], "capabilities": ["read", "spawn"] },
    { "id": "lint", "name": "Lint", "description": "Lints.", "author": "someone",
      "source": "crate:orrery-ext-lint", "repository": "https://github.com/someone/lint",
      "version": "0.3.1" },
    { "id": "notes", "name": "Notes", "description": "Notes.", "author": "someone",
      "source": "https://github.com/someone/notes.git#v2", "repository": "https://github.com/someone/notes",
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
    let to = |asked: &str| list.resolve(&source(asked), PUBLIC_LIST).unwrap().to_string();
    assert_eq!(to("buildgraph"), "npm:@kouji/orrery-ext-buildgraph@1.2.0");
    assert_eq!(to("buildgraph@1.1.0"), "npm:@kouji/orrery-ext-buildgraph@1.1.0");
    assert_eq!(to("lint"), "crates-io:orrery-ext-lint@0.3.1");
    assert_eq!(to("notes"), "https://github.com/someone/notes.git#v2", "a git source keeps its own ref");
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
    assert!(matches!(err, RegistryError::UnknownSchema { .. }), "{err:?}");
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
    assert_eq!(up.seen.lock().unwrap().last().unwrap().as_deref(), Some("\"v1\""));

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
    assert!(matches!(err, RegistryError::InsecureIndex { .. }), "{err:?}");
}
