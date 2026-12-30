//! The six tools a default turn offers, through the door a third party gets.
//!
//! Every test here loads the bundle with
//! [`orrery_ext_api::testing::load_for_test`] and drives it against
//! [`MockBroker`](orrery_ext_api::testing::MockBroker) — the same harness
//! `orrery ext test` runs, and the one plan 18 points a community author at.
//! So this file is the worked example as well as the suite: nothing in it
//! names a kernel crate, and `deps-check` rule 3 is satisfied by construction.
//!
//! The tests of the *broker* — a ceiling that bounds peak memory, a write that
//! reverts on cancel, a child whose grandchild dies with it — live in
//! `orrery-harness/tests/builtin.rs`, because a broker is what this crate may
//! not name. These are the tests of the *tools*: what each one asks the broker
//! for, and what it does with every answer the broker can give.

use orrery_ext_api::testing::{BrokerCall, TestHarness, load_for_test};
use orrery_ext_api::{
    BrokerFacade, BrokerResult, NativeExtension, ReadChunk, ReadRequest, SpawnOutput, ToolBudget,
};
use orrery_ext_tools_builtin::{BuiltinTools, MANIFEST};
use orrery_proto::{DiffLineKind, Outcome, SurfaceKind};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// The workspace every test pretends to run in.
const WS: &str = "/ws";

/// A bundle loaded with the grants its own manifest asks for, resolved to the
/// test's workspace.
fn rig() -> TestHarness {
    load_for_test(MANIFEST, &["read:/ws/**", "write:/ws/**", "spawn:*"])
        .expect("the bundle's own orrery.toml parses with the parser a third party is held to")
}

/// A bundle that may read but not write, and may not spawn.
fn read_only() -> TestHarness {
    load_for_test(MANIFEST, &["read:/ws/**"])
        .expect("the bundle's own orrery.toml parses with the parser a third party is held to")
}

/// The text an outcome shows.
fn text_of(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Ok { value, .. } => value
            .as_ref()
            .and_then(|v| v.get("text"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        Outcome::Failed { message, .. } => message.clone(),
        other => panic!("expected something with text in it, got {other:?}"),
    }
}

/// Call one tool.
async fn call(harness: &TestHarness, tool: &str, input: Value) -> Outcome {
    BuiltinTools::new()
        .call(tool, input, &harness.ctx(tool))
        .await
        .expect("the harness carries the call; a refusal is a value, not an error")
}

/// Call one tool under a ceiling and a cancel token of the test's choosing.
async fn call_with(
    harness: &TestHarness,
    tool: &str,
    input: Value,
    budget: ToolBudget,
    cancel: CancellationToken,
) -> Outcome {
    BuiltinTools::new()
        .call(tool, input, &harness.ctx_with(tool, budget, cancel))
        .await
        .expect("the harness carries the call; a refusal is a value, not an error")
}

// --- the manifest and the tool table agree --------------------------------

#[test]
fn every_promised_tool_is_offered() {
    let harness = rig();
    let mut promised: Vec<String> = harness.manifest().provides.tools.to_vec();
    promised.sort();
    let mut offered: Vec<String> = BuiltinTools::new()
        .tools()
        .into_iter()
        .map(|t| t.name.clone())
        .collect();
    offered.sort();
    assert_eq!(
        offered, promised,
        "the manifest promises exactly what the bundle offers"
    );
}

// --- read -----------------------------------------------------------------

#[tokio::test]
async fn read_returns_the_file_through_the_broker() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "hello");
    let outcome = call(&harness, "read", json!({ "path": format!("{WS}/a.txt") })).await;
    assert_eq!(text_of(&outcome), "hello");
    assert!(
        matches!(
            harness.recorded().as_slice(),
            [BrokerCall::Read { allowed: true, .. }]
        ),
        "one read, through the broker: {:?}",
        harness.recorded()
    );
}

/// A host that sends no `result_bytes` also ignores an offset: one bounded
/// piece, and the rest is said rather than asked for again and again.
#[tokio::test]
async fn read_on_an_older_host_reads_one_piece_and_says_so() {
    let harness = rig().with_file(format!("{WS}/big.txt"), "x".repeat(4096));
    let old = ToolBudget::new(30_000, 64);
    let text = text_of(&read_with(&harness, json!({ "path": format!("{WS}/big.txt") }), old).await);
    assert_eq!(
        text,
        format!(
            "{}\n[only the first 64 bytes were read: the rest needs a newer Orrery]",
            "x".repeat(64)
        )
    );
    // And the ask itself was bounded: the rest never entered memory.
    match harness.recorded().as_slice() {
        [BrokerCall::Read { limit, .. }] => assert_eq!(*limit, 64),
        other => panic!("one bounded read: {other:?}"),
    }
    let far = json!({ "path": format!("{WS}/big.txt"), "offset": 9 });
    let text = text_of(&read_with(&harness, far, old).await);
    assert!(text.contains("needs a newer Orrery"), "{text}");
}

/// Call `read` under a budget.
async fn read_with(harness: &TestHarness, input: Value, budget: ToolBudget) -> Outcome {
    call_with(harness, "read", input, budget, CancellationToken::new()).await
}

/// A budget of `result` bytes for a result, read in pieces of `piece` bytes.
fn paged(piece: u64, result: u64) -> ToolBudget {
    ToolBudget::new(30_000, piece).with_result(result)
}

/// What the kernel measures of a result, in bytes.
fn measured(outcome: &Outcome) -> u64 {
    outcome.model_len()
}

/// `n` numbered lines with quotes, accents and CRLF.
fn numbered(n: u64) -> String {
    (1..=n)
        .map(|i| format!("line {i}: \"é\" and\tmore 日本 words\r\n"))
        .collect()
}

/// A page of `numbered(100)`: its text and what `read` says of it.
async fn part(input: Value) -> Outcome {
    let harness = rig().with_file(format!("{WS}/a.txt"), numbered(100));
    let mut input = input;
    input["path"] = json!(format!("{WS}/a.txt"));
    // Pieces of 37 bytes: lines and characters are split across them.
    read_with(&harness, input, paged(37, 12_800)).await
}

#[tokio::test]
async fn read_gives_the_lines_asked_for_and_names_the_next() {
    let text = text_of(&part(json!({ "offset": 70, "limit": 2 })).await);
    assert_eq!(
        text,
        "line 70: \"é\" and\tmore 日本 words\r\nline 71: \"é\" and\tmore 日本 words\r\n\
         [lines 70 to 71. For more: offset 72]",
        "the end was not read, so no total"
    );
}

#[tokio::test]
async fn read_says_the_total_when_the_end_was_read() {
    let harness = rig().with_file(format!("{WS}/a.txt"), numbered(100));
    let ask = |input: Value| read_with(&harness, input, paged(1 << 20, 12_800));
    let path = format!("{WS}/a.txt");
    let text = text_of(&ask(json!({ "path": path, "offset": 70, "limit": 2 })).await);
    assert!(
        text.ends_with("[lines 70 to 71 of 100. For more: offset 72]"),
        "{text}"
    );
    let text = text_of(&ask(json!({ "path": path, "offset": 99 })).await);
    assert!(text.ends_with("\r\n[lines 99 to 100 of 100]"), "{text}");
}

#[tokio::test]
async fn read_returns_a_file_that_fits_as_it_is() {
    let whole = text_of(&part(json!({})).await);
    assert_eq!(whole, numbered(100));
    let whole = text_of(&part(json!({ "offset": 0, "limit": 100 })).await);
    assert_eq!(whole, numbered(100), "offset 0 is line 1");

    // To the byte: a result that fits exactly has nothing added.
    let file = "\"é\"\n".repeat(200);
    let harness = rig().with_file(format!("{WS}/b.txt"), file.clone());
    let fits = json!({ "text": file }).to_string().len() as u64;
    let input = json!({ "path": format!("{WS}/b.txt") });
    let outcome = read_with(&harness, input.clone(), paged(100, fits)).await;
    assert_eq!(text_of(&outcome), file);
    let outcome = read_with(&harness, input, paged(100, fits - 1)).await;
    assert!(text_of(&outcome).contains("[lines 1 to "), "{outcome:?}");
}

#[tokio::test]
async fn read_shows_the_start_of_a_line_larger_than_a_page() {
    let file = format!("one\n{}\nthree\n", "\"é".repeat(20_000));
    let harness = rig().with_file(format!("{WS}/a.txt"), file);
    let path = format!("{WS}/a.txt");
    let first = text_of(&read_with(&harness, json!({ "path": path }), paged(999, 3_200)).await);
    assert!(first.starts_with("one\n[lines 1 to 1"), "{first}");
    assert!(first.ends_with(". For more: offset 2]"), "{first}");
    let outcome = read_with(
        &harness,
        json!({ "path": path, "offset": 2 }),
        paged(999, 3_200),
    )
    .await;
    let text = text_of(&outcome);
    assert!(text.starts_with("\"é\"é"), "{text}");
    assert!(
        text.ends_with(
            "\n[line 2 is too long for one result: only its start is shown. For more: offset 3]"
        ),
        "{text}"
    );
    assert!(measured(&outcome) <= 3_200 && measured(&outcome) > 2_900);

    // The last line of the file names no next one.
    let harness = rig().with_file(&path, "x".repeat(480_000));
    let text = text_of(&read_with(&harness, json!({ "path": path }), paged(1 << 20, 3_200)).await);
    assert!(
        text.ends_with("\n[line 1 is too long for one result: only its start is shown]"),
        "{text}"
    );
}

/// Only 1 MiB of a line is held, so it is never taken for the whole of it.
#[tokio::test]
async fn read_says_when_it_holds_only_the_start_of_a_line() {
    let file = format!("{}\nend", "x".repeat(3 << 20));
    let harness = rig().with_file(format!("{WS}/a.txt"), file);
    let input = json!({ "path": format!("{WS}/a.txt") });
    let text = text_of(&read_with(&harness, input, paged(1 << 20, 64 << 20)).await);
    assert!(
        text.ends_with(
            "\n[line 1 is too long for one result: only its start is shown. For more: offset 2]"
        ),
        "{}",
        &text[text.len() - 200..]
    );
    // What comes after it is still counted right.
    let input = json!({ "path": format!("{WS}/a.txt"), "offset": 2 });
    let text = text_of(&read_with(&harness, input, paged(1 << 20, 64 << 20)).await);
    assert_eq!(text, "end\n[lines 2 to 2 of 2]");
    // A line of exactly what is held is whole.
    let full = format!("{}\nend\n", "x".repeat(1 << 20));
    let harness = rig().with_file(format!("{WS}/a.txt"), full.clone());
    let input = json!({ "path": format!("{WS}/a.txt") });
    for piece in [1 << 20, 700_000] {
        let text = text_of(&read_with(&harness, input.clone(), paged(piece, 64 << 20)).await);
        assert!(text == full, "{}", &text[text.len() - 200..]);
    }
}

/// A call past its time is cut off with nothing, so a long scan ends first.
#[tokio::test]
async fn a_scan_out_of_time_answers_what_it_has() {
    let harness = rig().with_file(format!("{WS}/a.txt"), numbered(500));
    let path = format!("{WS}/a.txt");
    let mut budget = paged(1_000, 64 << 20);
    budget.wall_clock_ms = 0;
    let ran = |tool: &'static str, input: Value| {
        let harness = &harness;
        async move { text_of(&call_with(harness, tool, input, budget, CancellationToken::new()).await) }
    };
    let why = "bytes were read: the call's time was running out]";
    let text = ran("grep", json!({ "pattern": "^line 1:", "path": path })).await;
    assert!(
        text.contains("a.txt:1: line 1:") && text.ends_with(why),
        "{text}"
    );
    let text = ran("read", json!({ "path": path })).await;
    assert!(text.starts_with("line 1:") && text.ends_with(why), "{text}");
}

/// A page with no room for a line says so, rather than skipping every line.
#[tokio::test]
async fn read_with_no_room_for_a_line_is_an_error() {
    let harness = rig().with_file(format!("{WS}/a.txt"), numbered(50));
    let input = json!({ "path": format!("{WS}/a.txt") });
    match read_with(&harness, input, paged(1 << 20, 100)).await {
        Outcome::Failed { message, .. } => {
            assert!(message.contains("outputMaxTokens"), "{message}")
        }
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn read_past_the_end_and_an_empty_file_say_so() {
    for (file, says) in [
        ("a\nb\nc\n", "the file has 3 lines"),
        ("a\nb\nc", "the file has 3 lines"),
        ("a", "the file has 1 line"),
    ] {
        let harness = rig().with_file(format!("{WS}/a.txt"), file);
        let input = json!({ "path": format!("{WS}/a.txt"), "offset": 9 });
        match read_with(&harness, input, paged(2, 3_200)).await {
            Outcome::Failed { message, .. } => assert_eq!(message, says),
            other => panic!("past the end is a failure: {other:?}"),
        }
    }
    let harness = rig().with_file(format!("{WS}/a.txt"), "");
    let input = json!({ "path": format!("{WS}/a.txt") });
    let outcome = read_with(&harness, input, paged(64, 3_200)).await;
    assert!(outcome.is_ok(), "{outcome:?}");
    assert_eq!(text_of(&outcome), "[the file is empty]");
}

#[tokio::test]
async fn a_number_is_taken_or_refused_never_ignored() {
    let text = text_of(&part(json!({ "offset": 70.0, "limit": 1.0 })).await);
    assert!(text.starts_with("line 70:"), "{text}");
    for (tool, name, bad) in [
        ("read", "limit", json!(0)),
        ("read", "limit", json!(-1)),
        ("read", "offset", json!(1.5)),
        ("read", "offset", json!("7")),
        ("grep", "max_matches", json!(-1)),
        ("glob", "max_results", json!(2.5)),
        ("bash", "timeout_ms", json!(-1)),
    ] {
        let harness = rig().with_file(format!("{WS}/a.txt"), "a");
        let mut input = args_for(tool, &format!("{WS}/a.txt"));
        input[name] = bad;
        match call(&harness, tool, input).await {
            Outcome::Failed { code, message } => {
                assert_eq!(code, "invalid-input");
                assert!(
                    message.contains(name) && message.contains("takes a whole number"),
                    "{message}"
                );
            }
            other => panic!("`{tool}` ignored a bad `{name}`: {other:?}"),
        }
        assert!(harness.recorded().is_empty(), "nothing was done");
    }
}

/// Following the last line gives back the file, and no page is over what the
/// kernel lets through, the ignored line included.
#[tokio::test]
async fn pages_never_pass_the_budget_and_add_up_to_the_file() {
    let file = numbered(6_000);
    let harness = rig().with_file(format!("{WS}/a.txt"), file.clone());
    for budget in [3_200, 12_800, 80_000] {
        let mut read = String::new();
        let mut offset = Some(1);
        while let Some(at) = offset {
            let input = json!({ "path": format!("{WS}/a.txt"), "offset": at, "line": "é\"" });
            let outcome = read_with(&harness, input, paged(1_001, budget)).await;
            assert!(measured(&outcome) <= budget, "{}", measured(&outcome));
            let text = text_of(&outcome);
            let (first, rest) = text.split_once('\n').expect("the ignored line");
            assert_eq!(
                first,
                "[ignored: read takes no `line`. It takes path, offset, limit]"
            );
            let (page, note) = rest.split_at(rest.rfind("[lines ").expect("which lines"));
            read.push_str(page);
            offset = note
                .split_once("offset ")
                .map(|(_, n)| n.trim_end_matches(']').parse().expect("a number"));
            assert!(
                offset.is_none() || measured(&outcome) > budget - 300,
                "a page is full: {}",
                measured(&outcome)
            );
        }
        assert_eq!(read, file, "budget {budget}");
    }
    for call in harness.recorded() {
        assert!(matches!(call, BrokerCall::Read { limit: 1_001, .. }));
    }
}

/// A broker that is told to stop while it reads the first piece.
#[derive(Debug)]
struct StopsAfterOnePiece(CancellationToken);

#[async_trait::async_trait]
impl BrokerFacade for StopsAfterOnePiece {
    async fn read(&self, req: ReadRequest) -> BrokerResult<ReadChunk> {
        assert_eq!(req.offset, 0, "no second piece after the stop");
        self.0.cancel();
        Ok(ReadChunk {
            bytes: b"a\n".to_vec(),
            eof: false,
            total: None,
        })
    }
}

#[tokio::test]
async fn a_stop_between_two_pieces_is_noticed() {
    let harness = rig();
    let cancel = CancellationToken::new();
    let mut ctx = harness.ctx_with("read", paged(2, 3_200), cancel.clone());
    ctx.broker = std::sync::Arc::new(StopsAfterOnePiece(cancel));
    let outcome = BuiltinTools::new()
        .call("read", json!({ "path": format!("{WS}/a.txt") }), &ctx)
        .await
        .expect("the harness carries the call");
    assert!(matches!(outcome, Outcome::Cancelled { .. }), "{outcome:?}");
}

#[tokio::test]
async fn read_denied_is_a_denial_not_an_error() {
    let harness = read_only().with_file("/elsewhere/secret", "shh");
    let outcome = call(&harness, "read", json!({ "path": "/elsewhere/secret" })).await;
    assert!(
        matches!(outcome, Outcome::Denied { .. }),
        "a path outside the grants settles denied: {outcome:?}"
    );
    assert!(
        matches!(
            harness.recorded().as_slice(),
            [BrokerCall::Read { allowed: false, .. }]
        ),
        "the ask is recorded as refused, not swallowed: {:?}",
        harness.recorded()
    );
}

#[tokio::test]
async fn read_without_a_path_says_which_argument_is_missing() {
    let harness = rig();
    let outcome = call(&harness, "read", json!({})).await;
    match outcome {
        Outcome::Failed { code, message } => {
            assert_eq!(code, "invalid-input");
            assert!(message.contains("path"), "it names the argument: {message}");
        }
        other => panic!("bad arguments are a value the model can fix: {other:?}"),
    }
    assert!(
        harness.recorded().is_empty(),
        "nothing reached the broker: {:?}",
        harness.recorded()
    );
}

// --- write and edit: all-or-nothing ---------------------------------------

#[tokio::test]
async fn write_goes_out_atomically() {
    let harness = rig();
    let outcome = call(
        &harness,
        "write",
        json!({ "path": format!("{WS}/new.txt"), "content": "body" }),
    )
    .await;
    assert!(text_of(&outcome).contains("4 bytes"));
    match harness.recorded().as_slice() {
        [
            BrokerCall::Read { .. },
            BrokerCall::Write {
                bytes,
                atomic,
                allowed: true,
                ..
            },
        ] => {
            assert_eq!(*bytes, 4);
            assert!(*atomic, "a `write` is all-or-nothing");
        }
        other => panic!("a read of what was there, then one atomic write: {other:?}"),
    }
}

/// A hunk header: `(old_start, old_lines, new_start, new_lines)`.
type Head = (u64, u64, u64, u64);

/// The diff an outcome shows: a [`Head`] per hunk, and every line as `+text` / `-text` / ` text`.
fn diff_of(outcome: &Outcome) -> (String, Vec<Head>, Vec<String>) {
    let Outcome::Ok {
        surface: Some(surface),
        ..
    } = outcome
    else {
        panic!("a change shows a surface: {outcome:?}")
    };
    let SurfaceKind::Diff { path, hunks } = &surface.kind else {
        panic!("a change shows a diff, the edit card's shape: {surface:?}")
    };
    let heads = hunks
        .iter()
        .map(|h| (h.old_start, h.old_lines, h.new_start, h.new_lines))
        .collect();
    let lines = hunks
        .iter()
        .flat_map(|h| &h.lines)
        .map(|l| {
            let sign = match l.kind {
                DiffLineKind::Add => '+',
                DiffLineKind::Remove => '-',
                _ => ' ',
            };
            format!("{sign}{}", l.text)
        })
        .collect();
    (path.clone(), heads, lines)
}

/// A new file is every line added, from `-0,0`: the same `diff` surface an
/// edit shows, so the clients draw a write as an edit card too.
#[tokio::test]
async fn write_of_a_new_file_shows_every_line_added() {
    let harness = rig();
    let outcome = call(
        &harness,
        "write",
        json!({ "path": format!("{WS}/new.txt"), "content": "one\ntwo\n" }),
    )
    .await;
    assert!(text_of(&outcome).contains("(new file)"), "{outcome:?}");
    let (path, heads, lines) = diff_of(&outcome);
    assert!(path.ends_with("new.txt"), "{path}");
    assert_eq!(heads, [(0, 0, 1, 2)]);
    assert_eq!(lines, ["+one", "+two"]);
}

/// Over an existing file, the diff is old against new.
#[tokio::test]
async fn write_over_a_file_shows_old_against_new() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "keep\nold\n");
    let outcome = call(
        &harness,
        "write",
        json!({ "path": format!("{WS}/a.txt"), "content": "keep\nnew\n" }),
    )
    .await;
    assert!(!text_of(&outcome).contains("new file"), "{outcome:?}");
    let (_, heads, lines) = diff_of(&outcome);
    assert_eq!(heads, [(1, 2, 1, 2)]);
    assert_eq!(lines, [" keep", "-old", "+new"]);
}

#[tokio::test]
async fn write_denied_is_a_denial_not_an_error() {
    let harness = read_only();
    let outcome = call(
        &harness,
        "write",
        json!({ "path": format!("{WS}/new.txt"), "content": "body" }),
    )
    .await;
    assert!(
        matches!(outcome, Outcome::Denied { .. }),
        "no write grant, so denied: {outcome:?}"
    );
}

#[tokio::test]
async fn edit_replaces_one_run_of_text() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "one two one");
    let outcome = call(
        &harness,
        "edit",
        json!({ "path": format!("{WS}/a.txt"), "old_text": "two", "new_text": "three" }),
    )
    .await;
    assert!(text_of(&outcome).contains("1 occurrence"));
    let (_, heads, lines) = diff_of(&outcome);
    assert_eq!(heads, [(1, 1, 1, 1)]);
    assert_eq!(lines, ["-one two one", "+one three one"]);
    match harness.recorded().as_slice() {
        [BrokerCall::Read { .. }, BrokerCall::Write { atomic, .. }] => {
            assert!(*atomic, "an `edit` is all-or-nothing");
        }
        other => panic!("read then write, nothing else: {other:?}"),
    }
}

/// The revert an atomic edit promises, in the shape a mock can show it: when
/// the edit cannot be made safely, **no write is attempted at all**, so there
/// is nothing to roll back and the file is exactly as it was.
#[tokio::test]
async fn an_ambiguous_edit_writes_nothing() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "one two one");
    let outcome = call(
        &harness,
        "edit",
        json!({ "path": format!("{WS}/a.txt"), "old_text": "one", "new_text": "1" }),
    )
    .await;
    let text = text_of(&outcome);
    assert!(
        text.contains("appears 2 times"),
        "it says how many and what to do: {text}"
    );
    assert!(
        !harness
            .recorded()
            .iter()
            .any(|c| matches!(c, BrokerCall::Write { .. })),
        "a refused edit never reaches the write: {:?}",
        harness.recorded()
    );
}

/// The other half of the same promise: a file longer than the ceiling is not
/// rewritten from the slice that was read, which would delete the rest of it.
#[tokio::test]
async fn an_edit_of_a_file_past_the_ceiling_writes_nothing() {
    let harness = rig().with_file(
        format!("{WS}/big.txt"),
        format!("needle{}", "x".repeat(4096)),
    );
    let outcome = call_with(
        &harness,
        "edit",
        json!({ "path": format!("{WS}/big.txt"), "old_text": "needle", "new_text": "pin" }),
        ToolBudget::new(30_000, 64),
        CancellationToken::new(),
    )
    .await;
    let text = text_of(&outcome);
    assert!(
        text.contains("longer than this call's ceiling"),
        "it says why: {text}"
    );
    assert!(
        !harness
            .recorded()
            .iter()
            .any(|c| matches!(c, BrokerCall::Write { .. })),
        "nothing was written: {:?}",
        harness.recorded()
    );
}

/// Audit item 76: a lossy decode wrote U+FFFD over the `é` of a Latin-1 file.
#[tokio::test]
async fn an_edit_of_a_file_that_is_not_utf8_leaves_it_byte_identical() {
    let latin1: &[u8] = b"caf\xe9 old\n";
    let harness = rig().with_file(format!("{WS}/latin1.txt"), latin1);
    let outcome = call(
        &harness,
        "edit",
        json!({ "path": format!("{WS}/latin1.txt"), "old_text": "old", "new_text": "new" }),
    )
    .await;
    match &outcome {
        Outcome::Failed { code, message } => {
            assert_eq!(code, "invalid-input");
            assert!(message.contains("not UTF-8 text"), "{message}");
            assert!(message.contains("untouched"), "{message}");
        }
        other => panic!("a non-UTF-8 file is refused: {other:?}"),
    }
    assert!(
        !harness
            .recorded()
            .iter()
            .any(|c| matches!(c, BrokerCall::Write { .. })),
        "nothing was written: {:?}",
        harness.recorded()
    );
    let after = harness
        .ctx("read")
        .broker
        .read(ReadRequest::new(format!("{WS}/latin1.txt"), 1024))
        .await
        .expect("the file is still there");
    assert_eq!(after.bytes, latin1, "byte for byte as it was");
}

/// The file's bytes now.
async fn bytes_of(harness: &TestHarness, path: &str) -> Vec<u8> {
    harness
        .ctx("read")
        .broker
        .read(ReadRequest::new(path, 64 << 20))
        .await
        .expect("the file is there")
        .bytes
}

/// `write` replaced every byte `read` had shown as U+FFFD, on `edit`'s own advice.
#[tokio::test]
async fn a_file_that_is_not_text_is_never_replaced_by_what_was_read_of_it() {
    let latin1 = b"caf\xe9 old\n".to_vec();
    let unmarked: Vec<u8> = "old\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
    let marked = [&[0xff, 0xfe][..], &unmarked].concat();
    let cut = b"old caf\xe9".to_vec();
    let path = format!("{WS}/a.txt");
    for file in [latin1, unmarked, marked, cut] {
        let harness = rig().with_file(&path, file.clone());
        let shown = text_of(&read_with(&harness, json!({ "path": path }), paged(5, 3_200)).await);
        assert!(shown.contains("[not UTF-8 text"), "{shown}");
        for (tool, input) in [
            (
                "edit",
                json!({ "path": path, "old_text": "o", "new_text": "oo" }),
            ),
            ("write", json!({ "path": path, "content": "new\n" })),
        ] {
            match call(&harness, tool, input).await {
                Outcome::Failed { code, message } => {
                    assert_eq!(code, "invalid-input");
                    assert!(message.contains("`bash`"), "a way to go on: {message}");
                    assert!(tool == "write" || !message.contains("`write`"), "{message}");
                }
                other => panic!("{tool} of {file:?}: {other:?}"),
            }
            assert_eq!(bytes_of(&harness, &path).await, file, "{tool}");
        }
    }
}

#[tokio::test]
async fn text_is_written_over_and_read_with_nothing_added() {
    let path = format!("{WS}/a.txt");
    for file in [
        "",
        "caf\u{e9} \u{65e5}\n",
        "\u{feff}mark\n",
        "a \u{fffd} of its own\n",
    ] {
        let harness = rig().with_file(&path, file);
        let shown = text_of(&read_with(&harness, json!({ "path": path }), paged(2, 3_200)).await);
        assert!(!shown.contains("not UTF-8"), "{shown}");
        let outcome = call(&harness, "write", json!({ "path": path, "content": "new" })).await;
        assert!(outcome.is_ok(), "{file:?}: {outcome:?}");
    }
    // So does the most that is held of one line.
    let file = format!("{}\u{e9}\nend", "x".repeat((1 << 20) - 1));
    let harness = rig().with_file(&path, file);
    let input = json!({ "path": path });
    let shown = text_of(&read_with(&harness, input, paged(1 << 20, 64 << 20)).await);
    assert!(!shown.contains("not UTF-8"));
    // The ceiling cuts the last character in two: that is no fault of the file.
    let harness = rig().with_file(&path, "aaa\u{e9}bbb");
    let input = json!({ "path": path, "content": "new" });
    let outcome = call_with(
        &harness,
        "write",
        input,
        paged(4, 3_200),
        CancellationToken::new(),
    );
    assert!(outcome.await.is_ok());
}

/// The line that says it is counted, and is not said of lines that are text.
#[tokio::test]
async fn the_line_about_bytes_that_are_not_text_stays_under_the_cap() {
    let path = format!("{WS}/a.txt");
    let mut file = "plain line\n".repeat(300).into_bytes();
    file.extend(b"caf\xe9 line\n".repeat(300));
    let harness = rig().with_file(&path, file);
    let first = read_with(&harness, json!({ "path": path }), paged(1 << 20, 1_000)).await;
    assert!(!text_of(&first).contains("not UTF-8"), "{first:?}");
    for cap in 600..900 {
        let input = json!({ "path": path, "offset": 295 });
        let outcome = read_with(&harness, input, paged(1 << 20, cap)).await;
        assert!(text_of(&outcome).contains("[not UTF-8 text"), "{outcome:?}");
        assert!(measured(&outcome) <= cap, "{} > {cap}", measured(&outcome));
    }
    // One line longer than a result, and a read that ran out of time.
    let harness = rig().with_file(&path, b"\xe9 caf ".repeat(500));
    for cap in 600..700 {
        let outcome = read_with(&harness, json!({ "path": path }), paged(1 << 20, cap)).await;
        let text = text_of(&outcome);
        assert!(
            text.contains("[not UTF-8 text") && text.contains("too long"),
            "{text}"
        );
        assert!(measured(&outcome) <= cap, "{} > {cap}", measured(&outcome));
    }
    let harness = rig().with_file(&path, b"caf\xe9 line\n".repeat(500));
    let mut budget = paged(1_000, 3_200);
    budget.wall_clock_ms = 0;
    let text = text_of(&read_with(&harness, json!({ "path": path }), budget).await);
    assert!(
        text.contains("[not UTF-8 text") && text.ends_with("running out]"),
        "{text}"
    );
    // A whole file, at each size around the cap.
    let file = b"caf\xe9 line\n".repeat(40);
    let harness = rig().with_file(&path, file);
    for cap in 400..800 {
        let outcome = read_with(&harness, json!({ "path": path }), paged(1 << 20, cap)).await;
        assert!(measured(&outcome) <= cap, "{} > {cap}", measured(&outcome));
        assert!(text_of(&outcome).contains("[not UTF-8 text"), "{outcome:?}");
    }
}

/// What the model sends has `\n`; the file keeps its own line endings.
#[tokio::test]
async fn an_edit_lands_whatever_the_line_endings_and_keeps_the_files_own() {
    for (file, old, new, all, after) in [
        // Several lines, in a file of either kind.
        (
            "a\r\nb\r\nc\r\n",
            "a\nb\n",
            "x\ny\nz\n",
            false,
            "x\r\ny\r\nz\r\nc\r\n",
        ),
        ("a\nb\nc\n", "a\r\nb", "x\r\ny", false, "x\ny\nc\n"),
        // One line made into two.
        ("a\r\nb\r\n", "b", "x\ny", false, "a\r\nx\r\ny\r\n"),
        ("a\r\nb", "b", "x\ny", false, "a\r\nx\r\ny"),
        ("a\nb\n", "b", "x\r\ny", false, "a\nx\ny\n"),
        // The lines around a place keep theirs.
        (
            "a\nb\r\nc\r\nd\n",
            "b\nc",
            "x\ny",
            false,
            "a\nx\r\ny\r\nd\n",
        ),
        ("a\nb\r\na\r\nb\n", "a\nb", "x\ny", true, "x\ny\r\nx\r\ny\n"),
        // A place that starts or ends at a line ending takes the whole of it.
        ("a\r\nb\r\nc", "\nb\n", "\n", false, "a\r\nc"),
        ("a\r\nb\r\nc", "a\nb\n", "", false, "c"),
        // Each place takes the ending it has.
        (
            "a\r\nb\r\n-\r\na\r\nb\r\n",
            "a\nb",
            "x\ny",
            true,
            "x\r\ny\r\n-\r\nx\r\ny\r\n",
        ),
        ("k\r\nk\n", "k", "x\ny", true, "x\r\ny\r\nx\ny\n"),
        ("a\r\nb\r\n", "\nb", "\nx\nb", false, "a\r\nx\r\nb\r\n"),
        // An edit about line endings is done as it was sent, and never inside a pair.
        ("a\r\nb\n", "\n", "\r\n", true, "a\r\nb\r\n"),
        ("a\r\nb\r\n", "\r", "", true, "a\nb\n"),
        ("a\r\nb\r\n", "a\r\n", "a\n", false, "a\nb\r\n"),
        ("a\r\nb\nc\n", "a\r\nb\n", "a\r\nx\n", false, "a\r\nx\nc\n"),
        // No line ending to go by, and a lone `\r` is no line ending.
        ("a", "a", "x\r\ny", false, "x\r\ny"),
        ("a\rb\r\nc\r\n", "b\nc", "x\ny", false, "a\rx\r\ny\r\n"),
    ] {
        let path = format!("{WS}/a.txt");
        let harness = rig().with_file(&path, file);
        let input = json!({ "path": path, "old_text": old, "new_text": new, "replace_all": all });
        let outcome = call(&harness, "edit", input).await;
        assert!(outcome.is_ok(), "{old:?} in {file:?}: {outcome:?}");
        let now = String::from_utf8(bytes_of(&harness, &path).await).unwrap();
        assert_eq!(now, after, "{old:?} to {new:?} in {file:?}");
    }
}

#[tokio::test]
async fn places_that_differ_in_line_endings_only_are_counted_and_refused() {
    let path = format!("{WS}/a.txt");
    let file = "a\r\nb\r\na\r\nb\r\n";
    let harness = rig().with_file(&path, file);
    for (old, says) in [
        ("a\nb", "appears 2 times"),
        ("a\nc", "does not contain"),
        ("", "`old_text` is empty"),
    ] {
        let input = json!({ "path": path, "old_text": old, "new_text": "x" });
        let text = text_of(&call(&harness, "edit", input).await);
        assert!(text.contains(says), "{text}");
        assert_eq!(bytes_of(&harness, &path).await, file.as_bytes());
    }
}

// --- bash -----------------------------------------------------------------

/// The shell the bundle asks the broker to start on this platform.
fn shell() -> &'static str {
    if cfg!(windows) { "cmd" } else { "/bin/sh" }
}

#[tokio::test]
async fn bash_runs_the_command_through_the_broker() {
    let harness = rig().with_spawn_response(shell(), "hi\n");
    let outcome = call(&harness, "bash", json!({ "command": "echo hi" })).await;
    assert_eq!(text_of(&outcome), "hi\n");
    match harness.recorded().as_slice() {
        [
            BrokerCall::Spawn {
                program,
                args,
                allowed: true,
            },
        ] => {
            assert_eq!(program, shell(), "the tool never spawns; the broker does");
            assert!(
                args.iter().any(|a| a == "echo hi"),
                "the command is an argument, not a shell the tool built: {args:?}"
            );
        }
        other => panic!("one spawn: {other:?}"),
    }
}

/// A long output never hides how the command ended.
#[tokio::test]
async fn bash_says_how_a_command_with_a_long_output_ended() {
    let ran = |status| {
        rig().with_spawn_output(
            shell(),
            SpawnOutput {
                status,
                stdout: b"first\n[9 bytes left out here]\n2 tests failed\n".to_vec(),
                truncated: true,
                ..SpawnOutput::default()
            },
        )
    };
    let failed = call(&ran(Some(1)), "bash", json!({ "command": "make test" })).await;
    let Outcome::Failed { code, message } = &failed else {
        panic!("exit 1 is a failure, cut or not: {failed:?}");
    };
    assert_eq!(code, "exit-1");
    assert!(message.contains("2 tests failed"), "{message}");
    assert!(message.ends_with("to read that part.]"), "{message}");

    let passed = call(&ran(Some(0)), "bash", json!({ "command": "make test" })).await;
    assert!(matches!(passed, Outcome::Truncated { .. }), "{passed:?}");
    assert!(
        serde_json::to_string(&passed)
            .unwrap()
            .contains("Part of it is left out"),
        "{passed:?}"
    );

    let killed = call(&ran(None), "bash", json!({ "command": "make test" })).await;
    let Outcome::Failed { code, message } = &killed else {
        panic!("no exit code is not a success: {killed:?}");
    };
    assert_eq!(code, "no-exit-code");
    assert!(message.contains("by a signal"), "{message}");
}

/// Session `01a0e778`: a timeout came back as `truncated, 0 bytes`. It is its
/// own outcome, with the window, the output so far and what to do next.
#[tokio::test]
async fn bash_timeout_is_its_own_outcome_with_the_output_so_far() {
    let harness = rig().with_spawn_output(
        shell(),
        SpawnOutput {
            status: None,
            stdout: b"scanned 3 of 9\n".to_vec(),
            stderr: Vec::new(),
            truncated: false,
            timed_out: true,
        },
    );
    let outcome = call_with(
        &harness,
        "bash",
        json!({ "command": "du -sh *", "timeout_ms": 30_000 }),
        ToolBudget::new(120_000, 1 << 20),
        CancellationToken::new(),
    )
    .await;
    let Outcome::Failed { code, message } = &outcome else {
        panic!("a timeout is a failure the model reads, not a cut: {outcome:?}");
    };
    assert_eq!(code, "timed-out");
    assert!(message.contains("timed out after 30s"), "{message}");
    assert!(
        message.contains("scanned 3 of 9"),
        "the output so far: {message}"
    );
    assert!(
        message.contains("timeout_ms") && message.contains("60000"),
        "the hint names the argument and a longer value: {message}"
    );
    assert!(
        !message.contains("at most"),
        "the call's wall clock is not a ceiling: {message}"
    );

    // Nothing printed says so, rather than an empty block.
    let silent = rig().with_spawn_output(
        shell(),
        SpawnOutput {
            timed_out: true,
            ..SpawnOutput::default()
        },
    );
    let outcome = call(&silent, "bash", json!({ "command": "ping -t x" })).await;
    assert!(text_of(&outcome).contains("printed nothing"), "{outcome:?}");
}

/// Decision 0032 §3: `timeout_ms` may lengthen the call's wall clock, not only
/// shorten it — the window a timeout reports is the one asked for.
#[tokio::test]
async fn bash_timeout_ms_may_lengthen_the_call_wall_clock() {
    let harness = rig().with_spawn_output(
        shell(),
        SpawnOutput {
            timed_out: true,
            ..SpawnOutput::default()
        },
    );
    let outcome = call_with(
        &harness,
        "bash",
        json!({ "command": "du -sh *", "timeout_ms": 600_000 }),
        ToolBudget::new(30_000, 1 << 20),
        CancellationToken::new(),
    )
    .await;
    let Outcome::Failed { message, .. } = &outcome else {
        panic!("a timeout: {outcome:?}");
    };
    assert!(
        message.contains("timed out after 600s"),
        "not clamped to 30 s: {message}"
    );

    // And the description says the default and that it can be lengthened.
    let tools = BuiltinTools::new().tools();
    let bash = tools
        .iter()
        .find(|t| t.name == "bash")
        .expect("bash is offered");
    assert!(
        bash.description.contains("5 minutes"),
        "{}",
        bash.description
    );
    assert!(
        bash.description.contains("shorten or lengthen"),
        "{}",
        bash.description
    );
}

/// The model is told which OS and which shell, so it does not reach for `du`
/// on Windows.
#[test]
fn bash_names_the_os_and_the_shell() {
    let tools = BuiltinTools::new().tools();
    let bash = tools
        .iter()
        .find(|t| t.name == "bash")
        .expect("bash is offered");
    if cfg!(windows) {
        assert!(bash.description.contains("Windows"), "{}", bash.description);
        assert!(bash.description.contains("cmd.exe"), "{}", bash.description);
        assert!(
            bash.description.contains("powershell -NoProfile -Command"),
            "how to reach PowerShell: {}",
            bash.description
        );
    } else {
        assert!(bash.description.contains("/bin/sh"), "{}", bash.description);
        assert!(
            bash.description.contains(std::env::consts::OS),
            "{}",
            bash.description
        );
    }
}

#[tokio::test]
async fn bash_denied_is_a_denial_not_an_error() {
    let harness = read_only();
    let outcome = call(&harness, "bash", json!({ "command": "echo hi" })).await;
    assert!(
        matches!(outcome, Outcome::Denied { .. }),
        "no spawn grant, so denied: {outcome:?}"
    );
    assert!(
        matches!(
            harness.recorded().as_slice(),
            [BrokerCall::Spawn { allowed: false, .. }]
        ),
        "the ask is recorded as refused: {:?}",
        harness.recorded()
    );
}

// --- grep and glob --------------------------------------------------------

#[tokio::test]
async fn grep_reports_matches_it_may_read() {
    let harness = rig()
        .with_file(format!("{WS}/a.txt"), "needle here\nnothing\n")
        .with_file(format!("{WS}/b.txt"), "nothing at all\n");
    let outcome = call(&harness, "grep", json!({ "pattern": "needle", "path": WS })).await;
    let text = text_of(&outcome);
    assert!(text.contains("a.txt:1: needle here"), "{text}");
    assert!(!text.contains("b.txt"), "{text}");
}

/// A binary file is not searched: `sessions.db-wal` matched on a real call, and
/// its bytes filled the window.
#[tokio::test]
async fn grep_skips_a_binary_file() {
    let harness = rig().with_file(
        format!("{WS}/a.db"),
        "needle\u{0}\u{0}\u{0}
",
    );
    let outcome = call(&harness, "grep", json!({ "pattern": "needle", "path": WS })).await;
    assert!(!text_of(&outcome).contains("a.db"));
}

/// A name is information too: discovery goes through the broker, so a file the
/// grants do not cover is not listed and therefore not searched.
#[tokio::test]
async fn grep_never_names_what_the_grants_hide() {
    let harness = load_for_test(MANIFEST, &["read:/ws/src/**"])
        .expect("the manifest parses")
        .with_file(format!("{WS}/src/a.txt"), "needle here\n")
        .with_file(format!("{WS}/secret.txt"), "needle here too\n");
    let outcome = call(&harness, "grep", json!({ "pattern": "needle", "path": WS })).await;
    let text = text_of(&outcome);
    assert!(text.contains("src/a.txt"), "the readable match: {text}");
    assert!(!text.contains("secret.txt"), "not even named: {text}");
}

#[tokio::test]
async fn grep_bounds_each_file_and_says_so() {
    let harness = rig().with_file(
        format!("{WS}/big.txt"),
        format!("needle\n{}", "x".repeat(4096)),
    );
    let outcome = call_with(
        &harness,
        "grep",
        json!({ "pattern": "needle", "path": WS }),
        ToolBudget::new(30_000, 64),
        CancellationToken::new(),
    )
    .await;
    let text = text_of(&outcome);
    assert!(text.contains("needle"), "{text}");
    assert!(
        text.contains("only the first 64 bytes"),
        "a bounded search says what it did not read: {text}"
    );
}

#[tokio::test]
async fn glob_lists_only_what_matches() {
    let harness = rig()
        .with_file(format!("{WS}/a.rs"), "")
        .with_file(format!("{WS}/b.txt"), "");
    let outcome = call(&harness, "glob", json!({ "pattern": "*.rs", "path": WS })).await;
    let text = text_of(&outcome);
    assert_eq!(
        text, "a.rs",
        "relative to the root, forward slashes: {text}"
    );
}

/// Audit item 77: `wor.d` did not match `hello world`.
#[tokio::test]
async fn grep_takes_a_regex_and_falls_back_to_literal_text() {
    let harness = rig()
        .with_file(format!("{WS}/a.txt"), "hello world\n")
        .with_file(format!("{WS}/b.txt"), "call(x\n");
    let text = text_of(&call(&harness, "grep", json!({ "pattern": "wor.d", "path": WS })).await);
    assert!(text.contains("a.txt:1: hello world"), "{text}");
    assert!(
        !text.contains("literal"),
        "a valid regex needs no note: {text}"
    );

    let text = text_of(&call(&harness, "grep", json!({ "pattern": "call(", "path": WS })).await);
    assert!(text.contains("b.txt:1: call(x"), "{text}");
    assert!(text.contains("searched as literal text"), "{text}");
}

/// Every match line carried the absolute path, about 150 characters each.
#[tokio::test]
async fn grep_and_glob_print_paths_relative_to_the_root() {
    let harness = rig().with_file(format!("{WS}/src/a.txt"), "needle\n");
    let text = text_of(&call(&harness, "grep", json!({ "pattern": "needle", "path": WS })).await);
    assert_eq!(text, "src/a.txt:1: needle");
    let text = text_of(
        &call(
            &harness,
            "glob",
            json!({ "pattern": "**/*.txt", "path": WS }),
        )
        .await,
    );
    assert_eq!(text, "src/a.txt");
}

/// The model picks `max_matches`; a huge one is held to the ceiling, and hitting it is said.
#[tokio::test]
async fn grep_holds_max_matches_to_a_ceiling() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "needle\n".repeat(1_500));
    let text = text_of(
        &call(
            &harness,
            "grep",
            json!({ "pattern": "needle", "path": WS, "max_matches": 1_000_000 }),
        )
        .await,
    );
    assert_eq!(
        text.lines().filter(|l| l.starts_with("a.txt:")).count(),
        1_000,
        "held to the ceiling"
    );
    assert!(text.contains("stopped at 1000 matches"), "{text}");
}

#[tokio::test]
async fn glob_holds_max_results_to_a_ceiling() {
    let mut harness = rig();
    for i in 0..1_200 {
        harness = harness.with_file(format!("{WS}/f{i:04}.rs"), "");
    }
    let text = text_of(
        &call(
            &harness,
            "glob",
            json!({ "pattern": "*.rs", "path": WS, "max_results": 1_000_000 }),
        )
        .await,
    );
    assert_eq!(text.lines().filter(|l| l.ends_with(".rs")).count(), 1_000);
    assert!(text.contains("[200 more not shown"), "{text}");
}

/// `listing.truncated` was dropped: the model never learned the walk was cut.
#[tokio::test]
async fn a_walk_cut_short_says_so() {
    let mut harness = rig();
    for i in 0..20_001 {
        harness = harness.with_file(format!("{WS}/f{i:05}.txt"), "");
    }
    let text = text_of(&call(&harness, "glob", json!({ "pattern": "*.rs", "path": WS })).await);
    assert!(
        text.contains("the walk stopped after 20000 entries") && text.contains("narrow `path`"),
        "{text}"
    );
}

#[tokio::test]
async fn a_pattern_that_is_not_a_glob_says_so() {
    let harness = rig();
    let outcome = call(&harness, "glob", json!({ "pattern": "[", "path": WS })).await;
    match outcome {
        Outcome::Failed { code, message } => {
            assert_eq!(code, "invalid-input");
            assert!(message.contains("is not a glob"), "{message}");
        }
        other => panic!("a malformed glob is a value the model can fix: {other:?}"),
    }
}

/// `grep` on one file, read in pieces of `piece` bytes.
async fn grep_one(harness: &TestHarness, input: Value, piece: u64) -> String {
    let budget = paged(piece, 12_800);
    text_of(&call_with(harness, "grep", input, budget, CancellationToken::new()).await)
}

#[tokio::test]
async fn grep_searches_one_file_whole_in_pieces() {
    let harness = rig()
        .with_file(format!("{WS}/a.txt"), numbered(500))
        .with_file(format!("{WS}/b.txt"), "line 251: not asked for\n");
    // A path is shown as it was given, before it is normalised.
    let path = format!("{WS}/./a.txt");
    let input = json!({ "pattern": "^line 251:.*words$", "path": path });
    let text = grep_one(&harness, input, 101).await;
    assert_eq!(
        text,
        format!("{path}:251: line 251: \"é\" and\tmore 日本 words")
    );
    let input = json!({ "pattern": "absent", "path": path });
    assert_eq!(
        grep_one(&harness, input, 101).await,
        "no match for `absent`"
    );
    let input = json!({ "pattern": "line", "path": path, "max_matches": 3 });
    let text = grep_one(&harness, input, 101).await;
    assert!(text.contains("[stopped at 3 matches"), "{text}");
    assert!(!text.contains("line 4:"), "{text}");
}

#[tokio::test]
async fn grep_searches_the_first_mebibyte_of_a_longer_line() {
    let file = format!("start{}hidden\nafter\n", "x".repeat(2 << 20));
    let harness = rig().with_file(format!("{WS}/a.txt"), file);
    let input = json!({ "pattern": "hidden|^after", "path": format!("{WS}/a.txt") });
    let text = grep_one(&harness, input, 1 << 20).await;
    assert_eq!(
        text,
        format!(
            "{WS}/a.txt:2: after\n[1 line(s) are longer than 1048576 bytes: \
             only the start of each was searched]"
        )
    );
}

#[tokio::test]
async fn grep_holds_no_more_matches_than_one_ceiling() {
    let harness = rig().with_file(format!("{WS}/a.txt"), numbered(500));
    let input = json!({ "pattern": "line", "path": format!("{WS}/a.txt"), "max_matches": 1000 });
    let text = grep_one(&harness, input, 1_000).await;
    assert!(text.len() < 1_200, "{}", text.len());
    assert!(text.contains("bytes of matching lines"), "{text}");
}

#[tokio::test]
async fn grep_on_a_binary_file_says_it_is_not_text() {
    let harness = rig().with_file(format!("{WS}/a.db"), b"needle\0\n".to_vec());
    let input = json!({ "pattern": "needle", "path": format!("{WS}/a.db") });
    let text = grep_one(&harness, input, 1 << 20).await;
    assert!(text.contains("a.db` is not text"), "{text}");
}

#[tokio::test]
async fn grep_on_a_file_of_an_older_host_says_what_it_did_not_search() {
    let harness = rig().with_file(format!("{WS}/a.txt"), numbered(100));
    let outcome = call_with(
        &harness,
        "grep",
        json!({ "pattern": "^line 1:", "path": format!("{WS}/a.txt") }),
        ToolBudget::new(30_000, 64),
        CancellationToken::new(),
    )
    .await;
    let text = text_of(&outcome);
    assert!(text.contains("a.txt:1: line 1:"), "{text}");
    assert!(
        text.contains("[only the first 64 bytes were read: the rest needs a newer Orrery]"),
        "{text}"
    );
}

/// The listing's own error, whatever the read said after it.
#[tokio::test]
async fn a_path_that_cannot_be_searched_is_an_error() {
    let harness = rig()
        .with_file(format!("{WS}/a.txt"), "needle\n")
        .with_file("/outside/secret", "needle\n");
    for tool in ["grep", "glob"] {
        for (path, says) in [
            (format!("{WS}/nowhere"), "no such file or folder"),
            ("/outside/secret".to_owned(), "may not read it"),
            ("/outside/absent".to_owned(), "may not read it"),
        ] {
            match call(&harness, tool, args_for(tool, &path)).await {
                Outcome::Failed { message, .. } => assert!(message.contains(says), "{message}"),
                other => panic!("`{tool}` on {path}: {other:?}"),
            }
        }
    }
    let input = args_for("glob", &format!("{WS}/a.txt"));
    let text = text_of(&call(&harness, "glob", input).await);
    assert!(text.contains("is a file, not a folder"), "{text}");
}

// --- arguments no tool takes ----------------------------------------------

#[tokio::test]
async fn an_argument_the_tool_does_not_take_is_named_first() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "one\n");
    let input = json!({ "pattern": "one", "path": WS, "glob": "*.rs", "-n": true });
    let outcome = call(&harness, "grep", input).await;
    let line = "[ignored: grep takes no `glob`, `-n`. It takes pattern, path, max_matches]\n";
    assert_eq!(text_of(&outcome), format!("{line}a.txt:1: one"));
    let Outcome::Ok {
        surface: Some(surface),
        ..
    } = &outcome
    else {
        panic!("{outcome:?}")
    };
    let SurfaceKind::Markdown { value, .. } = &surface.kind else {
        panic!("{surface:?}")
    };
    assert!(value.starts_with(line), "the person sees it too: {value}");

    // On a failure too, and an endless name does not fill the result.
    let input = json!({ "path": format!("{WS}/no.txt"), "x".repeat(9_000): 1 });
    let outcome = call(&harness, "read", input).await;
    assert!(matches!(outcome, Outcome::Failed { .. }), "{outcome:?}");
    let text = text_of(&outcome);
    assert!(text.starts_with("[ignored: read takes no `xxx"), "{text}");
    assert!(
        text.contains("\nno such file") && text.len() < 400,
        "{text}"
    );
}

#[tokio::test]
async fn an_argument_that_changes_what_is_asked_is_refused() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "one\n");
    for (tool, name, says) in [
        ("write", "append", "nothing was written"),
        ("bash", "background", "tasks.start"),
        ("bash", "run_in_background", "tasks.start"),
    ] {
        let mut input = args_for(tool, &format!("{WS}/a.txt"));
        input[name] = json!(true);
        match call(&harness, tool, input).await {
            Outcome::Failed { message, .. } => assert!(
                message.contains(&format!("`{name}`")) && message.contains(says),
                "{message}"
            ),
            other => panic!("`{tool}` ran with `{name}`: {other:?}"),
        }
    }
    assert!(harness.recorded().is_empty(), "nothing was done");
}

#[tokio::test]
async fn a_description_on_bash_is_taken_without_a_word() {
    let harness = rig().with_spawn_response(shell(), "hi\n");
    let input = json!({ "command": "echo hi", "description": "Say hi" });
    assert_eq!(text_of(&call(&harness, "bash", input).await), "hi\n");
}

// --- the two rules that hold for every tool -------------------------------

/// The arguments that make one tool do its ordinary work against `path`.
fn args_for(tool: &str, path: &str) -> Value {
    match tool {
        "read" => json!({ "path": path }),
        "write" => json!({ "path": path, "content": "body" }),
        "edit" => json!({ "path": path, "old_text": "a", "new_text": "b" }),
        "bash" => json!({ "command": "echo hi" }),
        "grep" => json!({ "pattern": "a", "path": path }),
        "glob" => json!({ "pattern": "*", "path": path }),
        other => panic!(
            "`{other}` is a new tool with no entry here — add one, so the two \
             rules below cover it too"
        ),
    }
}

/// Cancellation reaches **every** tool, not the ones somebody remembered.
///
/// Driven off `tools()` rather than a list written here, so a seventh tool that
/// ignores `ctx.cancel` fails this test the day it is added. That is the point:
/// the ceiling and the denial are enforced by the broker, but noticing that the
/// turn was cancelled is the tool's own job — `PolicyBroker` checks the token
/// on `write` and on nothing else — and until this test nothing checked it.
#[tokio::test]
async fn a_cancelled_call_stops_in_every_tool() {
    for tool in BuiltinTools::new().tools() {
        let harness = rig()
            .with_file(format!("{WS}/a.txt"), "a")
            .with_spawn_response(shell(), "hi");
        let cancel = CancellationToken::new();
        cancel.cancel();
        let outcome = call_with(
            &harness,
            &tool.name,
            args_for(&tool.name, &format!("{WS}/a.txt")),
            ToolBudget::default(),
            cancel,
        )
        .await;
        assert!(
            matches!(outcome, Outcome::Cancelled { .. }),
            "`{}` must settle cancelled when the call was cancelled, got {outcome:?}",
            tool.name
        );
        assert!(
            harness.recorded().is_empty(),
            "`{}` did work after it was cancelled: {:?}",
            tool.name,
            harness.recorded()
        );
    }
}

/// `..` never buys a path the grants do not cover.
///
/// The tools normalise a path before handing it to the broker, so
/// `/ws/../outside` is asked about as `/outside` and refused. Without the
/// normalisation a grant of `read:/ws/**` matches the *string*
/// `/ws/../outside` — `**` spans separators — and the escape is free against
/// any broker that does not normalise for itself.
///
/// Driven off `tools()`, so a seventh tool that takes a path is covered the day
/// it is added.
#[tokio::test]
async fn dot_dot_never_escapes_the_grants_in_any_tool() {
    for tool in BuiltinTools::new().tools() {
        let takes_a_path = tool
            .input_schema
            .get("properties")
            .and_then(|p| p.get("path"))
            .is_some();
        if !takes_a_path {
            continue;
        }
        // A tool that *names* one file must refuse outright. A tool that
        // walks — `grep`, `glob` — answers "nothing", because a listing omits
        // rather than refuses: a name is information too.
        let names_one_file = tool
            .input_schema
            .get("required")
            .and_then(Value::as_array)
            .is_some_and(|r| r.iter().any(|v| v.as_str() == Some("path")));

        let harness = rig().with_file("/outside/secret", "shh");
        let outcome = call(
            &harness,
            &tool.name,
            args_for(&tool.name, &format!("{WS}/../outside/secret")),
        )
        .await;
        if names_one_file {
            assert!(
                !matches!(outcome, Outcome::Ok { .. }),
                "`{}` let `..` out of the workspace: {outcome:?}",
                tool.name
            );
        }
        let shown = format!("{outcome:?}");
        assert!(
            !shown.contains("shh"),
            "`{}` showed something from outside the workspace: {shown}",
            tool.name
        );
        for recorded in harness.recorded() {
            let (path, allowed) = match &recorded {
                BrokerCall::Read { path, allowed, .. }
                | BrokerCall::List { path, allowed, .. }
                | BrokerCall::Write { path, allowed, .. } => (path.display().to_string(), *allowed),
                other => panic!("`{}` asked for {other:?}", tool.name),
            };
            assert!(
                !path.contains(".."),
                "`{}` handed the broker an unnormalised `{path}`",
                tool.name
            );
            assert!(
                !allowed,
                "`{}` was allowed `{path}`, outside the grants",
                tool.name
            );
        }
    }
}

/// And the normalisation does not cost a legitimate path.
#[tokio::test]
async fn a_dot_dot_that_stays_inside_still_reads() {
    let harness = rig().with_file(format!("{WS}/a.txt"), "hello");
    let outcome = call(
        &harness,
        "read",
        json!({ "path": format!("{WS}/sub/../a.txt") }),
    )
    .await;
    assert_eq!(
        text_of(&outcome),
        "hello",
        "`sub/../a.txt` is `a.txt`, and it is inside the workspace"
    );
}
