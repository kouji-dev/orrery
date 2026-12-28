//! What the broker answers for a part of a file and for a folder it cannot list:
//! the bytes asked for, and an error that names nothing the caller may not see.

use std::path::Path;
use std::sync::Arc;

use orrery_broker::LocalBroker;
use orrery_ext_api::{BrokerError, BrokerFacade as _, ListRequest, ReadRequest};
use orrery_harness::{Origin, PolicyBroker};
use orrery_policy::{PolicyBuilder, PolicyEngine};
use orrery_proto::{
    AgentScope, Aspect, BranchId, CallId, Capability, ExtId, Grant, Layer, Subject,
};
use orrery_tools::ToolBudget;
use tokio_util::sync::CancellationToken;

const OPEN: &str = "[permissions]\nallow = [\"read(./**)\"]\n";

const MIB: u64 = 1 << 20;

fn scope(grant: Grant) -> AgentScope {
    AgentScope {
        agent: "main".to_owned(),
        branch: BranchId::new(),
        tools: vec!["*".to_owned()],
        grant,
    }
}

/// The session's broker over `dir`, outside any call.
fn broker(dir: &Path, rules: &str) -> Arc<PolicyBroker> {
    let rules = PolicyBuilder::new(dir)
        .layer_toml(rules, "orrery.toml", Layer::Project, true)
        .expect("the rules parse")
        .build()
        .expect("the rules compile");
    let engine = Arc::new(PolicyEngine::new(rules));
    let local = Arc::new(LocalBroker::new(engine.ledger().clone()));
    PolicyBroker::new(
        engine,
        local,
        dir,
        Subject::Agent,
        scope(Grant::nothing()),
        ToolBudget::new(30_000, MIB),
    )
}

/// The same broker, for one call `origin` made.
fn called_by(host: &PolicyBroker, origin: Origin) -> Arc<PolicyBroker> {
    let call = CallId::new();
    host.origins().note_origin(call, origin);
    host.for_call(call, CancellationToken::new())
}

fn put(dir: &Path, rel: &str, body: impl AsRef<[u8]>) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

/// The names a listing of `path` gives, or what it says went wrong.
async fn list(broker: &PolicyBroker, path: &str) -> Result<Vec<String>, String> {
    match broker.list(ListRequest::new(path, 1000).recursive()).await {
        Ok(listing) => Ok(listing
            .entries
            .iter()
            .filter(|e| !e.is_dir)
            .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect()),
        Err(BrokerError::Io { message }) => Err(message),
        Err(other) => panic!("{path}: {other:?}"),
    }
}

fn unseen(path: &str) -> Result<Vec<String>, String> {
    Err(format!("{path} is not there, or this call may not read it"))
}

#[tokio::test]
async fn a_file_read_in_pages_is_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let whole: Vec<u8> = (0..3 * MIB).map(|n| (n % 251) as u8).collect();
    put(dir.path(), "big.bin", &whole);
    let broker = broker(dir.path(), OPEN);

    let mut read = Vec::new();
    let mut pages = 0;
    loop {
        let at = read.len() as u64;
        let page = broker
            .read(ReadRequest::new("big.bin", 700_000).at(at))
            .await
            .unwrap();
        assert_eq!(page.total, Some(3 * MIB), "the size is the file's");
        read.extend_from_slice(&page.bytes);
        pages += 1;
        if page.eof {
            break;
        }
        assert!(pages < 10, "it ends");
    }
    assert_eq!(pages, 5);
    assert!(read == whole, "the pages are the file");
}

#[tokio::test]
async fn an_offset_past_the_end_reads_nothing() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a.txt", "abc");
    let broker = broker(dir.path(), OPEN);
    for offset in [3, 4, MIB] {
        let page = broker
            .read(ReadRequest::new("a.txt", 100).at(offset))
            .await
            .unwrap();
        assert!(page.bytes.is_empty() && page.eof, "{offset}: {page:?}");
        assert_eq!(page.total, Some(3));
    }
}

#[tokio::test]
async fn a_root_that_cannot_be_listed_says_why() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a.txt", "abc");
    let broker = broker(dir.path(), OPEN);
    assert_eq!(
        list(&broker, "./no").await,
        Err("no such file or folder: ./no".to_owned())
    );
    assert_eq!(
        list(&broker, "a.txt").await,
        Err("a.txt is a file, not a folder".to_owned())
    );
    // Longer than any system takes: refused, and neither missing nor a file.
    let long = "x".repeat(300);
    let said = list(&broker, &long).await.unwrap_err();
    assert!(said.starts_with(&format!("{long}: ")), "{said}");
}

#[tokio::test]
async fn a_denied_root_says_the_same_whether_it_is_there_or_not() {
    let rules = "[permissions]\nallow = [\"read(./**)\"]\ndeny = [\"read(./secret/**)\"]\n";
    let full = tempfile::tempdir().unwrap();
    put(full.path(), "secret/key.txt", "shh");
    std::fs::create_dir_all(full.path().join("secret/empty")).unwrap();
    let bare = tempfile::tempdir().unwrap();
    let (full, bare) = (broker(full.path(), rules), broker(bare.path(), rules));
    for path in ["secret", "secret/key.txt", "secret/empty"] {
        assert_eq!(list(&full, path).await, unseen(path), "it is there");
        assert_eq!(list(&bare, path).await, unseen(path), "it is not");
    }
}

/// A rule that names the folder or a file, and nothing below it.
#[tokio::test]
async fn a_root_denied_by_its_own_name_says_the_same_whether_it_is_there_or_not() {
    let rules = "[permissions]\nallow = [\"read(./**)\"]\ndeny = [\"read(./secret)\", \"read(**/key.txt)\"]\n";
    let full_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(full_dir.path().join("secret")).unwrap();
    put(full_dir.path(), "x/key.txt", "shh");
    let bare_dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(bare_dir.path().join("x")).unwrap();
    let (full, bare) = (
        broker(full_dir.path(), rules),
        broker(bare_dir.path(), rules),
    );
    for path in ["secret", "x/key.txt/below"] {
        assert_eq!(list(&full, path).await, list(&bare, path).await, "{path}");
    }
    assert_eq!(list(&full, "secret").await, unseen("secret"));
    // A read below a hidden file says no more either: only the folder differs.
    let mut said = Vec::new();
    for (broker, root) in [(&full, &full_dir), (&bare, &bare_dir)] {
        let got = broker.read(ReadRequest::new("x/key.txt/below", 10)).await;
        let root = root.path().display().to_string();
        said.push(format!("{:?}", got.unwrap_err()).replace(&root.escape_debug().to_string(), ""));
    }
    assert_eq!(said[0], said[1]);

    // The same for a folder a rule asks about.
    let rules = "[permissions]\nallow = [\"read(./**)\"]\nask = [\"read(./secret)\"]\n";
    for dir in [&full_dir, &bare_dir] {
        let broker = broker(dir.path(), rules);
        assert_eq!(list(&broker, "secret").await, unseen("secret"));
    }
}

#[tokio::test]
async fn an_empty_folder_and_a_grant_deeper_down_still_list() {
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "a/closed.txt", "x");
    put(dir.path(), "a/b/open.txt", "x");
    std::fs::create_dir_all(dir.path().join("empty")).unwrap();
    let rules = "[permissions]\nallow = [\"read(./empty/**)\", \"read(./a/b/**)\"]\n";
    let broker = broker(dir.path(), rules);
    assert_eq!(list(&broker, "empty").await, Ok(vec![]));
    assert_eq!(list(&broker, "a").await, Ok(vec!["open.txt".to_owned()]));
}

/// A listing answers as a read would for the same caller: a sub-agent under its
/// own rules or a scope that reads nothing, and an extension under its denies.
#[tokio::test]
async fn a_listing_asks_as_its_caller() {
    let rules = r#"
[permissions]
allow = ["read(./**)"]

[permissions."agent:critic"]
allow = ["read(./**)"]
deny = ["read(./private/**)"]

[permissions."ext:notes"]
deny = ["read(./private/**)"]
"#;
    let dir = tempfile::tempdir().unwrap();
    put(dir.path(), "open.txt", "x");
    put(dir.path(), "private/plan.txt", "x");
    let host = broker(dir.path(), rules);
    let origin = |subject: Subject, ext: Option<&str>| Origin {
        subject,
        scope: None,
        ext: ext.map(|id| ExtId::new(id).unwrap()),
    };

    let main = called_by(&host, origin(Subject::Agent, None));
    assert_eq!(
        list(&main, "private").await,
        Ok(vec!["plan.txt".to_owned()])
    );

    for narrow in [
        origin(Subject::SubAgent("critic".into()), None),
        origin(Subject::Agent, Some("notes")),
    ] {
        let who = format!("{narrow:?}");
        let narrow = called_by(&host, narrow);
        for path in ["private", "private/plan.txt", "private/no"] {
            assert_eq!(list(&narrow, path).await, unseen(path), "{who}");
        }
        assert_eq!(
            list(&narrow, ".").await,
            Ok(vec!["open.txt".to_owned()]),
            "{who}"
        );
    }

    let mut grant = Grant::nothing();
    grant.capabilities = vec![Capability::all(Aspect::Spawn)];
    let blind = called_by(
        &host,
        Origin {
            scope: Some(scope(grant)),
            ..origin(Subject::SubAgent("runner".into()), None)
        },
    );
    assert_eq!(list(&blind, "private").await, unseen("private"));
}
