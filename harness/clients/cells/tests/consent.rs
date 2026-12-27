//! Plan 37 · the consent element carries the four answers and a countdown,
//! at 100 and 40 columns, in colour and in mono. `harness/clients/cells-ts`
//! asserts the same words in `test/consent.test.ts`.

use orrery_cells::el::chrome::{ConsentChoice, ConsentView, consent};
use orrery_cells::{Item, plain};

fn view(seconds: Option<u64>, queued: usize) -> ConsentView {
    let choice = |key: &str, label: &str| ConsentChoice {
        key: key.into(),
        label: label.into(),
    };
    ConsentView {
        tool: "builtin.write".into(),
        command: "`write(./docs/**)` asks before `write(docs/a.md)`".into(),
        detail: "~/w".into(),
        choices: vec![
            choice("y", "allow once"),
            choice("a", "allow always"),
            choice("n", "deny"),
            choice("d", "deny always"),
            choice("e", "explain"),
        ],
        state: "asking".into(),
        selected: 0,
        queued,
        seconds,
    }
}

fn text(v: &ConsentView, w: usize, mono: bool) -> String {
    consent(v, w, mono)
        .iter()
        .filter_map(|i| match i {
            Item::Line(l) => Some(plain(l)),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_four_answers_and_the_countdown_show_wide() {
    let t = text(&view(Some(42), 0), 100, false);
    for word in [
        "y allow once",
        "a allow always",
        "n deny",
        "d deny always",
        "42 s left",
    ] {
        assert!(t.contains(word), "{word} in:\n{t}");
    }
}

#[test]
fn narrow_stacks_the_answers_and_puts_the_countdown_last() {
    let t = text(&view(Some(7), 0), 40, true);
    let rows: Vec<&str> = t.lines().collect();
    assert!(
        t.contains("d deny always") && t.contains("[permission]"),
        "{t}"
    );
    assert!(
        rows.iter()
            .rev()
            .nth(1)
            .is_some_and(|r| r.contains("7 s left")),
        "the countdown is the last body row:\n{t}"
    );
}

#[test]
fn a_queued_request_says_so_beside_the_countdown() {
    let t = text(&view(Some(30), 2), 100, false);
    assert!(t.contains("30 s left · +2 queued"), "{t}");
}

#[test]
fn no_deadline_draws_no_countdown() {
    assert!(!text(&view(None, 0), 100, false).contains("s left"));
}

#[test]
fn held_says_how_to_answer_and_where_typing_goes() {
    for (w, mono) in [(100, false), (40, true)] {
        let mut v = view(Some(9), 0);
        v.state = "held".into();
        let t = text(&v, w, mono);
        for word in ["tab answer", "or carry on", "9 s left"] {
            assert!(t.contains(word), "{word} in:\n{t}");
        }
        assert!(!t.contains("allow once"), "its letters do not work:\n{t}");
    }
}
