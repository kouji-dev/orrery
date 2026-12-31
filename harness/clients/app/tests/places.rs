//! Folders an extension fills (decision 0215), as `orrery.sessions` and its calls write and answer them.

use std::path::{Path, PathBuf};

use orrery_app::{
    extensions::Place,
    sessions::{answer_with, tabs},
};
use orrery_config::ade;
use serde_json::{Value, json};

struct Home {
    _dir: tempfile::TempDir,
    file: PathBuf,
    ws: PathBuf,
    places: Vec<Place>,
}

fn browser(many: bool) -> Vec<Place> {
    vec![Place {
        view: "browser:page".into(),
        title: "Browser".into(),
        many,
    }]
}

/// A person's file with `text`, and Browser running.
fn home(text: &str) -> Home {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(ade::FILE);
    std::fs::write(&file, text).unwrap();
    Home {
        file,
        ws: dir.path().join("ws"),
        places: browser(true),
        _dir: dir,
    }
}

impl Home {
    fn try_call(&self, op: &str, data: Value) -> Result<Value, String> {
        answer_with(&self.file, &self.ws, op, &data, &self.places)
    }
    fn call(&self, op: &str, data: Value) -> Value {
        self.try_call(op, data).unwrap()
    }
    fn list(&self) -> Value {
        self.call("sessions", Value::Null)
    }
    fn text(&self) -> String {
        std::fs::read_to_string(&self.file).unwrap()
    }
}

fn folders(v: &Value) -> Vec<&str> {
    let rows = v["folders"].as_array().unwrap();
    rows.iter().map(|f| f["name"].as_str().unwrap()).collect()
}

const SHOP: &str = "[[folders]]\nname = \"shop\"\nopen = true\n[[sessions]]\nname = \"a\"\nfolder = \"shop\"\nid = \"s-a\"\n";

#[test]
fn an_extensions_folder_is_added_once_pinned_and_open() {
    let h = home(SHOP);
    let v = h.list();
    assert_eq!(v["added"], json!(["Browser"]));
    assert_eq!(
        v["folders"][1],
        json!({ "name": "Browser", "open": true, "pinned": true, "view": "browser:page" })
    );
    // The person's unpin, close, rename and move stay: a later call adds and changes nothing.
    h.call("folderPin", json!({ "name": "Browser", "pinned": false }));
    h.call("folderOpen", json!({ "name": "Browser", "open": false }));
    h.call("folderSave", json!({ "was": "Browser", "name": "Web" }));
    h.call("folderMove", json!({ "name": "Web", "before": "shop" }));
    let v = h.list();
    assert!(v.get("added").is_none(), "{v}");
    assert_eq!(
        v["folders"],
        json!([{ "name": "Web", "view": "browser:page" }, { "name": "shop", "open": true }])
    );
}

#[test]
fn it_is_added_after_open_is_migrated() {
    let h = home("[[folders]]\nname = \"a\"\n[[folders]]\nname = \"b\"\n");
    let v = h.list();
    assert_eq!(
        v["folders"][0],
        json!({ "name": "a", "open": true, "shown": true }),
        "a file from before `open` still opens its first folder"
    );
    assert_eq!(folders(&v), ["a", "b", "Browser"]);
}

#[test]
fn a_taken_name_gets_a_number() {
    let h = home(
        "[[folders]]\nname = \"Browser\"\nopen = true\n[[folders]]\nname = \"Browser-2\"\nopen = true\n",
    );
    let v = h.list();
    assert_eq!(v["added"], json!(["Browser-3"]));
    assert!(v["folders"][0].get("view").is_none(), "{v}");
}

#[test]
fn a_turned_off_extensions_folder_stays_in_the_file() {
    let mut h = home(SHOP);
    h.list();
    h.call(
        "folderSave",
        json!({ "name": "Grafana", "view": "browser:page" }),
    );
    let text = h.text();
    // Off, uninstalled, or missed by a scan: the host sees the same, no such extension.
    h.places = Vec::new();
    let v = h.list();
    assert_eq!(folders(&v), ["shop", "Browser", "Grafana"]);
    assert_eq!(v["folders"][2]["view"], "browser:page");
    assert_eq!(h.text(), text);
    h.places = browser(true);
    assert!(h.list().get("added").is_none());
    assert_eq!(h.text(), text);
}

#[test]
fn a_repositorys_list_names_the_places_it_hides() {
    let h = home(SHOP);
    assert!(h.list().get("places").is_none());
    std::fs::create_dir_all(h.ws.join(".orrery")).unwrap();
    ade::trust_in_process(&h.ws);
    let theirs = "[[folders]]\nname = \"Browser\"\nview = \"browser:page\"\n";
    std::fs::write(ade::workspace_path(&h.ws), theirs).unwrap();
    let v = h.list();
    assert_eq!(folders(&v), ["Browser"]);
    assert!(v["folders"][0].get("view").is_none(), "{v}");
    assert_eq!(v["places"], json!(["Browser"]));
}

#[test]
fn nothing_is_written_when_every_folder_is_there() {
    let h = home(SHOP);
    h.list();
    let when = || std::fs::metadata(&h.file).unwrap().modified().unwrap();
    let (text, at) = (h.text(), when());
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(h.list().get("added").is_none());
    assert_eq!((h.text(), when()), (text, at));
}

#[test]
fn no_folder_is_made_while_the_file_does_not_read_or_cannot_be_written() {
    let h = home("[[folders]\nname = 3\n");
    let v = h.list();
    assert!(
        folders(&v).is_empty() && v.get("added").is_none(),
        "the next good read makes it: {v}"
    );
    assert_eq!(h.text(), "[[folders]\nname = 3\n");

    let h = home(SHOP);
    let lock = h.file.with_file_name(format!("{}.lock", ade::FILE));
    std::fs::create_dir(&lock).unwrap();
    let v = h.list();
    assert!(
        folders(&v) == ["shop"] && v.get("added").is_none(),
        "a row that is not in the file is not listed: {v}"
    );
}

#[test]
fn a_session_in_an_extensions_folder_goes_home() {
    let h = home(
        "[[folders]]\nname = \"web\"\nopen = true\nview = \"browser:page\"\n[[sessions]]\nname = \"a\"\nfolder = \"web\"\n[[sessions]]\nname = \"b\"\nfolder = \"web\"\n[[sessions]]\nname = \"c\"\n",
    );
    let v = h.list();
    assert_eq!(folders(&v), ["home", "web"]);
    assert!(
        v["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["folder"] == "home")
    );
    assert_eq!(
        v["moved"],
        json!([{ "folder": "web", "sessions": 2, "to": "home" }]),
        "the loose one was in no place"
    );
    assert!(h.list().get("moved").is_none(), "said once");
    for (op, data) in [
        (
            "sessionSave",
            json!({ "session": { "name": "d", "folder": "web" } }),
        ),
        ("sessionMove", json!({ "name": "a", "folder": "web" })),
    ] {
        let why = h.try_call(op, data).unwrap_err();
        assert!(why.contains("pick a folder of sessions"), "{op}: {why}");
    }
    // It may still be the folder in front.
    tabs(
        &h.file,
        &h.ws,
        "tabsSave",
        &json!({ "tabs": [], "folder": "web" }),
    )
    .unwrap();
}

#[test]
fn a_place_called_home_sends_its_sessions_beside_it() {
    let h = home(
        "[[folders]]\nname = \"home\"\nopen = true\nview = \"browser:page\"\n[[sessions]]\nname = \"a\"\nfolder = \"home\"\n",
    );
    let v = h.list();
    assert_eq!(folders(&v), ["home-2", "home"]);
    assert_eq!(v["sessions"][0]["folder"], "home-2");
}

#[test]
fn the_last_folder_of_a_running_extension_is_not_deleted() {
    let mut h = home(SHOP);
    h.list();
    let remove = |h: &Home, name: &str| h.try_call("folderRemove", json!({ "name": name }));
    let why = remove(&h, "Browser").unwrap_err();
    assert!(why.contains("turn Browser off"), "not unpin first: {why}");

    h.call(
        "folderSave",
        json!({ "name": "Grafana", "view": "browser:page", "pinned": true }),
    );
    assert!(remove(&h, "Browser").unwrap_err().contains("Unpin"));
    h.call("folderPin", json!({ "name": "Browser", "pinned": false }));
    tabs(
        &h.file,
        &h.ws,
        "tabsSave",
        &json!({ "tabs": [
            { "panes": ["a"], "shown": true },
            { "panes": ["browser:page https://a.b"], "folder": "Browser" },
            { "panes": ["browser:page https://c.d"], "folder": "Grafana" },
        ] }),
    )
    .unwrap();
    assert_eq!(
        folders(&remove(&h, "Browser").unwrap()),
        ["shop", "Grafana"]
    );
    let left = tabs(&h.file, &h.ws, "tabs", &Value::Null).unwrap();
    let panes: Vec<&Value> = left["tabs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["panes"][0])
        .collect();
    assert_eq!(
        panes,
        ["a", "browser:page https://c.d"],
        "its page goes with it"
    );

    // Its extension gone, the last one goes too.
    h.call("folderPin", json!({ "name": "Grafana", "pinned": false }));
    h.places = Vec::new();
    assert_eq!(folders(&remove(&h, "Grafana").unwrap()), ["shop"]);
}

#[test]
fn the_thirteenth_folder_of_an_extension_is_refused() {
    let h = home("# mine\n");
    h.list();
    let make = |n: usize| {
        h.try_call(
            "folderSave",
            json!({ "name": format!("p{n}"), "view": "browser:page" }),
        )
    };
    for n in 2..=12 {
        make(n).unwrap();
    }
    let v = h.list();
    assert_eq!(folders(&v).len(), 12);
    assert!(
        v["folders"][1].get("pinned").is_none(),
        "pinned only when asked: {v}"
    );
    let text = h.text();
    let why = make(13).unwrap_err();
    assert!(
        why.contains("Browser has 12 folders") && why.contains("delete some"),
        "{why}"
    );
    assert_eq!(h.text(), text);
}

#[test]
fn a_folder_is_made_only_for_a_running_view_that_may_fill_one() {
    let mut h = home(SHOP);
    h.places = browser(false);
    h.list();
    let make = |view: &str| h.try_call("folderSave", json!({ "name": "x", "view": view }));
    let why = make("browser:page").unwrap_err();
    assert!(
        why.contains("one folder, `Browser`"),
        "without `many`: {why}"
    );
    for view in ["browser:tabs", "notes:pad", "browser:page https://a.b"] {
        assert!(
            make(view).unwrap_err().contains("fills no folder"),
            "{view}"
        );
    }
    let renamed = json!({ "was": "shop", "name": "x", "view": "browser:page" });
    assert!(h.try_call("folderSave", renamed).is_err());
}

fn repository(ws: &Path, text: &str) {
    std::fs::create_dir_all(ws.join(".orrery")).unwrap();
    ade::trust_in_process(ws);
    std::fs::write(ade::workspace_path(ws), text).unwrap();
}

#[test]
fn a_repositorys_folder_is_no_extensions() {
    let h = home(SHOP);
    repository(
        &h.ws,
        "[[folders]]\nname = \"w\"\nview = \"browser:page\"\npinned = true\n",
    );
    let v = h.list();
    assert_eq!(v["folders"], json!([{ "name": "w", "workspace": true }]));
    assert!(v.get("added").is_none(), "nobody sees it here: {v}");
    let why = h
        .try_call(
            "folderSave",
            json!({ "name": "Grafana", "view": "browser:page" }),
        )
        .unwrap_err();
    assert!(why.contains("the repository's"), "{why}");
}

#[test]
fn a_folder_kept_from_the_agent_stays_so_through_a_rename_and_an_undo() {
    let mut h = home("[[folders]]\nname = \"a\"\nopen = true\nask = false\n");
    h.places = Vec::new();
    assert_eq!(h.list()["folders"][0]["ask"], false);
    let v = h.call("folderSave", json!({ "was": "a", "name": "b" }));
    assert_eq!(v["folders"][0]["ask"], false);
    h.call("folderRemove", json!({ "name": "b" }));
    let v = h.call("folderSave", json!({ "name": "b", "ask": false }));
    assert_eq!(v["folders"][0]["ask"], false);
    repository(&h.ws, "[[folders]]\nname = \"w\"\nask = false\n");
    assert!(h.list()["folders"][0].get("ask").is_none());
}
