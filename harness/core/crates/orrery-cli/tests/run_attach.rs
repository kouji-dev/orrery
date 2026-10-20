//! `orrery run --attach <path>` — files with a prompt, non-interactive
//! (decision 0050). The fixture provider stands in for the model: no network,
//! no key. What the model was shown is read back through `replay`, which
//! re-emits the stored turn — the resolved blocks, not the parts.

mod common;

use common::{args, base, jsonl, orrery, workspace};

/// The session the one run in `dir` wrote.
fn only_session(dir: &std::path::Path) -> String {
    let listed = orrery(&args(&base(dir, &[]), &["--json", "session", "list"]));
    jsonl(&listed.stdout)[0]["session"]
        .as_str()
        .expect("an id")
        .to_owned()
}

#[test]
fn a_text_file_goes_into_the_turn_inline_under_its_name() {
    let dir = workspace();
    let file = dir.path().join("notes.md");
    std::fs::write(&file, "# Plan\nship the attach button\n").unwrap();

    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &[
            "--json",
            "run",
            "-p",
            "summarise the notes",
            "--attach",
            file.to_str().unwrap(),
        ],
    ));
    assert!(
        out.status.success(),
        "the turn runs with the file: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let id = only_session(dir.path());
    let replay = orrery(&args(&base(dir.path(), &[]), &["--json", "replay", &id]));
    let text = String::from_utf8_lossy(&replay.stdout);
    assert!(
        text.contains(r#"<file name=\"notes.md\" type=\"text/markdown\">"#)
            && text.contains("ship the attach button"),
        "the stored turn holds the file, resolved: {text}"
    );
}

#[test]
fn an_image_goes_where_the_model_reads_images_and_a_binary_file_is_refused_by_name() {
    let dir = workspace();
    // The fixture provider declares `images`: the image goes as an image.
    let shot = dir.path().join("shot.png");
    std::fs::write(&shot, [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]).unwrap();
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &[
            "--json",
            "run",
            "-p",
            "what is this",
            "--attach",
            shot.to_str().unwrap(),
        ],
    ));
    assert!(
        out.status.success(),
        "an image to a model that reads images: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    // A binary file the model cannot read is a run that says why.
    let blob = dir.path().join("dump.bin");
    std::fs::write(&blob, [0u8, 1, 2, 0xff, 0xfe, 0]).unwrap();
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &[
            "--json",
            "run",
            "-p",
            "what is this",
            "--attach",
            blob.to_str().unwrap(),
        ],
    ));
    assert!(!out.status.success(), "a refused file is not a success");
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        all.contains("dump.bin is a binary file") && all.contains("only text files and images"),
        "says which file and what to do: {all}"
    );
    assert!(all.contains("input.attachment"), "under its code: {all}");
}

#[test]
fn a_missing_or_oversized_file_is_a_usage_mistake_before_anything_runs() {
    let dir = workspace();
    let missing = dir.path().join("nope.txt");
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["run", "-p", "x", "--attach", missing.to_str().unwrap()],
    ));
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("nope.txt: cannot read it"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let big = dir.path().join("big.log");
    std::fs::write(&big, vec![b'a'; 5 * 1024 * 1024 + 1]).unwrap();
    let out = orrery(&args(
        &base(dir.path(), &["text-turn.jsonl"]),
        &["run", "-p", "x", "--attach", big.to_str().unwrap()],
    ));
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("big.log is 5.0 MB: files up to 5.0 MB can be attached"),
        "{err}"
    );
}
