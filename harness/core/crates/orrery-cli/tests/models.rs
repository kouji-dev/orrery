//! `orrery models`: one list across the providers somebody set up.
//!
//! **Nothing here leaves the machine.** The one server is a loopback stub
//! answering `GET /v1/models`, and the providers pointed at nothing are pointed
//! at a port nobody listens on.

mod common;

use common::{args, home_with, orrery_in, quiet, workspace};

/// With nothing set up it says how to set something up, rather than printing
/// an empty table.
#[test]
fn with_nothing_set_up_it_says_how() {
    let dir = workspace();
    let home = home_with("");
    let out = orrery_in(home.path(), &args(&quiet(dir.path()), &["models"]));
    assert_eq!(
        out.status.code(),
        Some(2),
        "nothing to list is a usage answer"
    );
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("/providers"), "{said}");
}

/// A model can only be added to a provider that is set up; anything else is a
/// usage answer that says how to set it up, and nothing is written.
#[test]
fn adding_to_a_provider_that_is_not_set_up_says_how() {
    let dir = workspace();
    let home = home_with("");
    let out = orrery_in(
        home.path(),
        &args(&quiet(dir.path()), &["models", "add", "vllm", "big-1"]),
    );
    assert_eq!(out.status.code(), Some(2));
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        said.contains("/providers vllm") && said.contains("orrery providers add vllm"),
        "{said}"
    );
    assert!(
        !home.path().join(".orrery/config.toml").exists()
            || !std::fs::read_to_string(home.path().join(".orrery/config.toml"))
                .unwrap_or_default()
                .contains("big-1"),
        "nothing was written"
    );
}

#[cfg(feature = "openai-compat")]
mod live {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::common::{args, home_with, jsonl, orrery_in, quiet, workspace};

    const BODY: &str = r#"{"data":[{"id":"small"},{"id":"big"}]}"#;

    /// Answers every request with the model list, forever, on a thread.
    fn stub() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        std::thread::spawn(move || {
            for sock in listener.incoming() {
                let Ok(mut sock) = sock else { return };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    match sock.read(&mut byte) {
                        Ok(0) | Err(_) => break,
                        Ok(_) => head.push(byte[0]),
                    }
                }
                let reply = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{BODY}",
                    BODY.len()
                );
                let _ = sock.write_all(reply.as_bytes());
            }
        });
        format!("http://{addr}/v1")
    }

    /// A port that refuses: bound, then dropped.
    fn nobody() -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        drop(listener);
        format!("http://{addr}/v1")
    }

    /// Every model, flat, marked in use; a provider that is down is a row that
    /// says so and still offers its configured model.
    #[test]
    fn one_list_across_providers_with_the_one_in_use_marked() {
        let dir = workspace();
        let home = home_with(&format!(
            "[providers]\ndefault = \"vllm\"\n\n\
             [providers.vllm]\nmodel = \"big\"\nbaseUrl = \"{}\"\n\n\
             [providers.ollama]\nmodel = \"qwen3:4b\"\nbaseUrl = \"{}\"\n",
            stub(),
            nobody()
        ));
        let out = orrery_in(
            home.path(),
            &args(&quiet(dir.path()), &["models", "--json"]),
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let rows = jsonl(&out.stdout);
        let listed: Vec<(String, String, bool)> = rows
            .iter()
            .filter(|r| !r["model"].is_null())
            .map(|r| {
                (
                    r["provider"].as_str().unwrap().to_owned(),
                    r["model"].as_str().unwrap().to_owned(),
                    r["active"].as_bool().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("vllm".to_owned(), "big".to_owned(), true),
                ("vllm".to_owned(), "small".to_owned(), false),
                ("ollama".to_owned(), "qwen3:4b".to_owned(), false),
            ],
            "sorted per provider, in the order they were set up: {rows:?}"
        );
        let down = rows
            .iter()
            .find(|r| r["model"].is_null())
            .expect("the provider that is down has a row");
        assert_eq!(down["provider"], "ollama");
        assert!(
            down["note"].as_str().unwrap().contains("not reachable"),
            "{down:?}"
        );
    }

    /// `orrery models add <provider> <model> --use`: saved to the provider's
    /// `models` and made the one in use; the list then offers it, marked as a
    /// model the server does not list yet.
    #[test]
    fn a_model_added_by_id_is_saved_listed_and_in_use() {
        let dir = workspace();
        let home = home_with(&format!(
            "[providers]\ndefault = \"vllm\"\n\n[providers.vllm]\nmodel = \"big\"\nbaseUrl = \"{}\"\n",
            stub()
        ));
        let out = orrery_in(
            home.path(),
            &args(
                &quiet(dir.path()),
                &["models", "add", "vllm", "huge-1", "--use"],
            ),
        );
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(
            said.contains("vllm · huge-1") && said.contains("in use"),
            "{said}"
        );

        let saved = std::fs::read_to_string(home.path().join(".orrery/config.toml")).unwrap();
        assert!(saved.contains("models = [\"huge-1\"]"), "{saved}");
        assert!(saved.contains("model = \"huge-1\""), "{saved}");

        // Adding it again is not an error, and not a second entry.
        let again = orrery_in(
            home.path(),
            &args(&quiet(dir.path()), &["models", "add", "vllm", "huge-1"]),
        );
        assert!(again.status.success());
        assert!(String::from_utf8_lossy(&again.stdout).contains("already there"));

        let out = orrery_in(
            home.path(),
            &args(&quiet(dir.path()), &["models", "--json"]),
        );
        let rows = jsonl(&out.stdout);
        let huge = rows
            .iter()
            .find(|r| r["model"] == "huge-1")
            .expect("the added model is listed");
        assert_eq!(huge["active"], true);
        assert!(
            huge["label"]
                .as_str()
                .unwrap_or_default()
                .contains("not on the server"),
            "{huge}"
        );
    }
}
