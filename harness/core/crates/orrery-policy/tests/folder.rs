//! A rule that names a command holds in the workspace: in another folder the folder is part of the question.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use common::{Workspace, wide_scope};
use orrery_policy::r#match::real_path;
use orrery_policy::{Asked, Decision, PendingCall, PolicyBuilder, PolicyEngine, Prompter};
use orrery_proto::{ConsentAnswerKind, ConsentPrompt, Layer, Subject};

/// `<ws>/inside`, `<ws>/vendor` and `<other>`, a folder beside the workspace.
struct Places {
    ws: Workspace,
    other: tempfile::TempDir,
}

impl Places {
    fn new() -> Self {
        let ws = Workspace::new();
        for dir in ["inside", "vendor"] {
            std::fs::create_dir_all(ws.root().join(dir)).unwrap();
        }
        Self {
            ws,
            other: tempfile::tempdir().unwrap(),
        }
    }
    fn other(&self) -> String {
        real(self.other.path())
            .display()
            .to_string()
            .replace('\\', "/")
    }
    fn engine(&self, permissions: &str) -> PolicyEngine {
        let toml = format!("[permissions]\n{permissions}\n");
        PolicyEngine::new(
            PolicyBuilder::new(self.ws.root())
                .layer_toml(&toml, "config.toml", Layer::Project, true)
                .unwrap()
                .build()
                .unwrap(),
        )
    }
    fn call(&self, line: &str, folder: &Path) -> PendingCall {
        PendingCall::spawn(line).in_folder(&real(folder), &[self.ws.root()])
    }
    fn allowed(&self, permissions: &str, line: &str, folder: &Path) -> bool {
        matches!(
            self.engine(permissions).check(
                &self.call(line, folder),
                &Subject::Agent,
                &wide_scope()
            ),
            Decision::Allow { .. }
        )
    }
}

fn real(path: &Path) -> PathBuf {
    real_path(&path.to_string_lossy(), Path::new(""))
}

#[test]
fn a_narrow_allow_holds_in_the_workspace_only() {
    let p = Places::new();
    for allow in ["spawn(git *)", "spawn(re:git)"] {
        let allow = format!("allow = [\"{allow}\"]");
        assert!(p.allowed(&allow, "git status", p.ws.root()), "{allow}");
        assert!(
            p.allowed(&allow, "git status", &p.ws.root().join("inside")),
            "{allow}"
        );
        assert!(!p.allowed(&allow, "git status", p.other.path()), "{allow}");
    }
    assert!(p.allowed("allow = [\"spawn(*)\"]", "git status", p.other.path()));
}

/// A folder whose name begins like the workspace's is another one.
#[test]
fn a_neighbour_with_a_longer_name_is_outside() {
    let p = Places::new();
    let mut name = p.ws.root().file_name().unwrap().to_os_string();
    name.push("-evil");
    let near = p.ws.root().with_file_name(name);
    std::fs::create_dir_all(&near).unwrap();
    let allowed = p.allowed("allow = [\"spawn(git *)\"]", "git status", &near);
    std::fs::remove_dir(&near).unwrap();
    assert!(!allowed);
}

#[test]
fn a_rule_can_name_the_folder_and_only_that_one() {
    let p = Places::new();
    let child = p.other.path().join("child");
    std::fs::create_dir_all(&child).unwrap();
    let allow = format!("allow = [\"spawn(git *, param:cwd={})\"]", p.other());
    assert!(p.allowed(&allow, "git status", p.other.path()));
    assert!(!p.allowed(&allow, "make", p.other.path()));
    assert!(!p.allowed(&allow, "git status", &child));
    let deep = format!("allow = [\"spawn(git *, param:cwd={}/**)\"]", p.other());
    assert!(p.allowed(&deep, "git status", &child));
    // Relative to the workspace, as in a read rule; and a deny reaches a folder of the workspace.
    let deny = "allow = [\"spawn(git *)\"]\ndeny = [\"spawn(*, param:cwd=./vendor)\", \"spawn(*, param:cwd=./vendor/**)\"]";
    std::fs::create_dir_all(p.ws.root().join("vendor/lib")).unwrap();
    assert!(!p.allowed(deny, "git status", &p.ws.root().join("vendor")));
    assert!(!p.allowed(deny, "git status", &p.ws.root().join("vendor/lib")));
    assert!(p.allowed(deny, "git status", &p.ws.root().join("inside")));
}

#[test]
fn a_deny_holds_in_every_folder() {
    let p = Places::new();
    let rules = "allow = [\"spawn(*)\"]\ndeny = [\"spawn(rm *)\"]";
    assert!(!p.allowed(rules, "rm x", p.other.path()));
}

/// The refusal says where, and the rule it suggests, pasted, allows the command there and not elsewhere.
#[test]
fn the_refusal_names_the_folder_and_a_rule_that_works() {
    let p = Places::new();
    let call = p.call("git status", p.other.path());
    let Decision::Deny { reason, .. } =
        p.engine("allow = [\"spawn(make)\"]")
            .check(&call, &Subject::Agent, &wide_scope())
    else {
        panic!("refused")
    };
    assert!(reason.contains("outside the workspace"), "{reason}");
    let rule = reason.split("[permissions] ").nth(1).unwrap();
    let rule = &rule[..rule.find('`').unwrap()];
    assert!(p.allowed(rule, "git status", p.other.path()), "{rule}");
    assert!(!p.allowed(rule, "git status", p.ws.root()), "{rule}");
}

#[test]
fn a_file_read_into_a_command_is_not_covered() {
    let p = Places::new();
    assert!(!p.allowed(
        "allow = [\"spawn(git *)\"]",
        "git hash-object --stdin < x",
        p.ws.root()
    ));
    assert!(p.allowed(
        "allow = [\"spawn(*)\"]",
        "git hash-object --stdin < x",
        p.ws.root()
    ));
}

#[derive(Debug)]
struct Always(ConsentAnswerKind, Mutex<Vec<String>>);

#[async_trait]
impl Prompter for Always {
    async fn ask(&self, prompt: &ConsentPrompt, _: u64) -> Asked {
        self.1.lock().unwrap().push(prompt.reason.clone());
        Asked::Answered(self.0)
    }
}

/// With two roots the folder is named from where the session works, and in full when it is not below that; the audit has it too.
#[test]
fn a_folder_is_named_from_where_the_session_works() {
    let p = Places::new();
    let app = p.ws.root().join("App");
    std::fs::create_dir_all(app.join("Vendor")).unwrap();
    let below = |folder: &Path| {
        let call = PendingCall::spawn("make").in_folder(&real(folder), &[p.ws.root(), &app]);
        assert!(!call.elsewhere);
        (call.below.clone(), call.audit_text())
    };
    assert_eq!(below(&app).0, None);
    let (vendor, audit) = below(&app.join("Vendor"));
    assert_eq!(vendor.as_deref(), Some("Vendor"));
    assert!(audit.ends_with(" in Vendor"), "{audit}");
    let whole = below(p.ws.root()).0.expect("another folder");
    assert!(Path::new(&whole).is_absolute(), "{whole}");
}

/// "Allow always" asks again in another folder, below the workspace too, once, with the folder first; "deny always" holds in all.
#[tokio::test]
async fn an_always_is_kept_for_its_folder_and_a_never_for_all() {
    let p = Places::new();
    for (kind, asked) in [
        (ConsentAnswerKind::AllowAlways, 3),
        (ConsentAnswerKind::DenyAlways, 1),
    ] {
        let engine = p.engine("ask = [\"spawn(*)\"]");
        let person = Arc::new(Always(kind, Mutex::default()));
        engine.set_prompter(Some(person.clone()));
        for folder in [
            p.ws.root(),
            &p.ws.root().join("inside"),
            p.other.path(),
            p.other.path(),
        ] {
            engine
                .check_settled(
                    &p.call("git status", folder),
                    &Subject::Agent,
                    &wide_scope(),
                )
                .await;
        }
        let seen = person.1.lock().unwrap();
        assert_eq!(seen.len(), asked, "{seen:?}");
        if asked == 3 {
            assert!(seen[1].starts_with("in `inside`: "), "{seen:?}");
            assert!(
                seen[2].starts_with(&format!("in `{}`, outside", p.other())),
                "{seen:?}"
            );
        }
    }
}
