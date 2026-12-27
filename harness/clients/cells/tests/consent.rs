//! Plan 37 · the consent element carries the four answers and a countdown,
//! at 100 and 40 columns, in colour and in mono. `harness/clients/cells-ts`
//! asserts the same words in `test/consent.test.ts`. run9 §11: the command
//! is cut into rows by `request_rows`, `more` says which part is on screen.

use orrery_cells::el::chrome::{ConsentChoice, ConsentView, More, consent};
use orrery_cells::{Item, Seg, chars, plain, request_rows};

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
        more: None,
    }
}

/// Eight short rows, the shape of a long command on screen.
const LONG: &str = "set -e\ncd ~/northwind/payments\nmkdir -p out/reports\nnpm ci --no-audit\nnpm run build -- --prod\nnode scripts/seed.js \\\n  --env staging \\\n  --rows 500";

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

/// The drawn rows of the consent element, as the runs of each row.
fn drawn(v: &ConsentView, w: usize) -> Vec<Vec<(String, String)>> {
    consent(v, w, false)
        .into_iter()
        .filter_map(|i| match i {
            Item::Line(l) => Some(
                l.into_iter()
                    .filter_map(|s| match s {
                        Seg::T(text, cls) => Some((text, cls)),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

fn long_view(more: Option<More>) -> ConsentView {
    ConsentView {
        command: LONG.into(),
        more,
        ..view(None, 0)
    }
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
fn narrow_pairs_the_answers_and_puts_the_countdown_last() {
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
    let pair = |a: &str, b: &str| rows.iter().any(|r| r.contains(a) && r.contains(b));
    assert!(pair("y allow once", "a allow always"), "{t}");
    assert!(pair("n deny", "d deny always"), "{t}");
    assert!(rows.iter().any(|r| r.contains("e explain")), "{t}");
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

#[test]
fn the_command_is_drawn_in_rows_joined_back_to_the_text() {
    let cmd = "npm test -- --grep \"a  b\" && echo   done";
    for w in [1, 2, 5, 9, 40, 100] {
        let rows = request_rows(cmd, w);
        assert_eq!(rows.concat(), cmd, "w={w}");
        assert!(rows.iter().all(|r| chars(r) <= w), "w={w}: {rows:?}");
    }
    // The command's rows are the element's rows, never cut: no `…`.
    let v = ConsentView {
        command: cmd.into(),
        ..view(None, 0)
    };
    let t = text(&v, 40, false);
    assert!(!t.contains('…'), "{t}");
    for r in request_rows(cmd, 36) {
        assert!(t.contains(&r), "{r:?} in:\n{t}");
    }
}

#[test]
fn a_break_comes_after_the_last_space_that_fits() {
    assert_eq!(request_rows("aaa bbb ccc", 8), ["aaa bbb ", "ccc"]);
    assert_eq!(request_rows("abcdefgh", 3), ["abc", "def", "gh"]);
    // A space run is kept whole, spread over the rows.
    let rows = request_rows("a      b", 3);
    assert_eq!(rows, ["a  ", "   ", " b"]);
}

#[test]
fn line_breaks_start_rows_and_an_empty_line_is_a_row() {
    assert_eq!(
        request_rows("one\r\ntwo\nthree\n\nfour", 80),
        ["one", "two", "three", "", "four"]
    );
    assert_eq!(request_rows("", 10), [""]);
    assert_eq!(request_rows("x", 0), ["x"]);
}

#[test]
fn wide_characters_count_two_cells_and_still_advance_at_one() {
    assert_eq!(request_rows("漢字漢字", 4), ["漢字", "漢字"]);
    assert_eq!(request_rows("漢字", 1), ["漢", "字"]);
    assert_eq!(request_rows("ab漢c", 3), ["ab", "漢c"]);
}

#[test]
fn a_direction_override_and_a_zero_width_space_are_written_out() {
    assert_eq!(
        request_rows("a\u{202e}b\u{200b}c", 80),
        ["a\\u{202e}b\\u{200b}c"]
    );
    assert_eq!(request_rows("a\u{1b}[2J", 80), ["a\\u{1b}[2J"]);
    // A tab is a space; a lone carriage return is a control.
    assert_eq!(request_rows("a\tb\rc", 80), ["a b\\u{d}c"]);
}

#[test]
fn a_joiner_stays_between_two_emoji_only() {
    let heart = "\u{2764}\u{fe0f}\u{200d}\u{1F525}\u{3164}";
    assert_eq!(
        request_rows(heart, 80),
        ["\u{2764}\\u{fe0f}\\u{200d}\u{1F525}\\u{3164}"]
    );
    assert_eq!(request_rows("a\u{200d}b", 80), ["a\\u{200d}b"]);
}

#[test]
fn more_says_which_rows_are_on_screen_and_dims_the_answers_until_the_end() {
    let m = More {
        first: 1,
        last: 8,
        total: 41,
        wait: true,
    };
    let t = text(&long_view(Some(m)), 80, false);
    assert!(t.contains("rows 1-8 of 41 · ↓ for the rest"), "{t}");
    // The command's rows come first, then the more row, then the detail.
    assert!(
        t.find("set -e").unwrap() < t.find("rows 1-8").unwrap(),
        "{t}"
    );
    let runs = drawn(&long_view(Some(m)), 80);
    let answer = |word: &str| {
        runs.iter()
            .flatten()
            .find(|(text, _)| text == word)
            .map(|(_, cls)| cls.clone())
    };
    assert_eq!(answer("y").as_deref(), Some("dd"), "y is dim while waiting");
    assert_eq!(answer("a").as_deref(), Some("dd"), "a is dim while waiting");
    assert_eq!(answer("n").as_deref(), Some("b"), "n still answers");
    // No cursor on a dim answer.
    assert!(!t.contains("❯"), "{t}");
}

#[test]
fn more_at_the_end_says_how_to_go_back_and_answers_when_seen() {
    let m = More {
        first: 34,
        last: 41,
        total: 41,
        wait: false,
    };
    let t = text(&long_view(Some(m)), 80, false);
    assert!(t.contains("rows 34-41 of 41 · ↑ for the start"), "{t}");
    let runs = drawn(&long_view(Some(m)), 80);
    let y = runs.iter().flatten().find(|(s, _)| s == "y").unwrap();
    assert_ne!(y.1, "dd", "y answers once the end was seen");
}

#[test]
fn a_long_command_at_40_columns_is_all_on_screen_and_two_answers_a_row() {
    let m = More {
        first: 1,
        last: 8,
        total: 8,
        wait: true,
    };
    let v = long_view(Some(m));
    let t = text(&v, 40, false);
    for r in request_rows(LONG, 36) {
        assert!(t.contains(&r), "{r:?} in:\n{t}");
    }
    assert!(!t.contains('…'), "{t}");
    assert!(t.contains("rows 1-8 of 8 · ↑ for the start"), "{t}");
    let rows: Vec<&str> = t.lines().collect();
    assert!(
        rows.iter()
            .any(|r| r.contains("y allow once") && r.contains("a allow always")),
        "{t}"
    );
    assert!(
        rows.iter()
            .any(|r| r.contains("n deny") && r.contains("d deny always")),
        "{t}"
    );
}

#[test]
fn a_frame_of_the_held_and_busy_states_still_shows_the_command_rows() {
    let m = More {
        first: 1,
        last: 2,
        total: 9,
        wait: true,
    };
    for state in ["busy", "held", "blocked"] {
        let mut v = long_view(Some(m));
        v.state = state.into();
        let t = text(&v, 40, true);
        assert!(
            t.contains("set -e") && t.contains("rows 1-2 of 9"),
            "{state}: {t}"
        );
    }
}
