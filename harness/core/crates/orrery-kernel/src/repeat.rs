//! A model that goes in circles: the same calls with the same results, round
//! after round (decision 0201 §4).
//!
//! A round is every call of one pass. What is compared is what the model is
//! shown, so a result that differs each time (a duration, a new id) is progress
//! as far as this can tell.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use orrery_proto::{CallId, Outcome};
use orrery_provider::CompletedToolCall;

/// The round after which the model is told, when the limit leaves it one more.
const SAY_AT: u32 = 3;

/// One call's result, as far as a repeat is concerned.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Result {
    hash: u64,
    /// The call's tool waits for something, so asking again is no repeat.
    waits: bool,
}

impl Result {
    /// What `call` came back with. Its own id is left out: a kept output's file
    /// is named after it.
    pub(crate) fn of(call: CallId, outcome: &Outcome, waits: bool) -> Self {
        let mut hasher = DefaultHasher::new();
        // An image is not capped: read as it is written, never copied whole.
        if !waits && crate::output::holds_image(outcome) {
            json_into(outcome, &mut hasher);
        } else if !waits {
            for part in crate::output::model_text(outcome).split(&call.to_string()) {
                part.hash(&mut hasher);
            }
        }
        Self {
            hash: hasher.finish(),
            waits,
        }
    }
}

/// Hash `value` as JSON without holding the text.
fn json_into(value: &impl serde::Serialize, hasher: &mut DefaultHasher) {
    struct Into<'a>(&'a mut DefaultHasher);
    impl std::io::Write for Into<'_> {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.write(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    // Writing into a hasher cannot fail, and a value read from JSON writes back.
    let _ = serde_json::to_writer(Into(hasher), value);
}

/// What a round that repeats the one before asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Repeat {
    No,
    /// Tell the model.
    Say(String),
    /// End the run, saying this to the person.
    Stop(String),
}

/// How many rounds in a row were the same.
#[derive(Debug, Default)]
pub(crate) struct Repeats {
    last: Option<u64>,
    times: u32,
}

impl Repeats {
    /// Count a round that has just settled.
    pub(crate) fn round(
        &mut self,
        calls: &[CompletedToolCall],
        results: &HashMap<CallId, Result>,
        limit: u32,
    ) -> Repeat {
        let mut hasher = DefaultHasher::new();
        for call in calls {
            let Some(result) = results.get(&call.call).filter(|r| !r.waits) else {
                *self = Self::default();
                return Repeat::No;
            };
            call.name.hash(&mut hasher);
            json_into(&call.input, &mut hasher);
            result.hash.hash(&mut hasher);
        }
        let hash = hasher.finish();
        if self.last == Some(hash) {
            self.times += 1;
        } else {
            self.last = Some(hash);
            self.times = 1;
        }
        let times = self.times;
        let what = named(calls);
        if times >= limit {
            return Repeat::Stop(format!(
                "stopped: the agent called {what} {times} times in a row with the same arguments and got the same result each time. Say what to try instead, or set `[tools] repeatLimit` in config.toml higher (0 turns this off)"
            ));
        }
        if times == SAY_AT {
            return Repeat::Say(format!(
                "You called {what} {times} times in a row with the same arguments and got the same result each time. Calling it again will not help: try something else, or say what blocks you. To wait for something, wait longer in one command. The run ends after {limit} times."
            ));
        }
        Repeat::No
    }
}

/// The tools a round called, each once: `` `read` ``, or `` `read` and `grep` ``.
/// A name can be anything the model wrote, and this is printed: no control
/// characters, and not endless.
fn named(calls: &[CompletedToolCall]) -> String {
    let mut names: Vec<String> = Vec::new();
    for call in calls {
        let name: String = call
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        let name = format!("`{name}`");
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names.join(" and ")
}

#[cfg(test)]
mod tests {
    use super::{Repeat, Repeats, Result};
    use orrery_proto::{CallId, Outcome};
    use orrery_provider::CompletedToolCall;
    use serde_json::json;

    fn call(name: &str, input: serde_json::Value) -> CompletedToolCall {
        CompletedToolCall {
            call: CallId::new(),
            name: name.to_owned(),
            input,
        }
    }

    fn ok(text: &str) -> Outcome {
        Outcome::Ok {
            surface: None,
            value: Some(json!(text)),
        }
    }

    /// One round of the calls, each with what it came back with.
    fn round(repeats: &mut Repeats, calls: &[(CompletedToolCall, Outcome)], limit: u32) -> Repeat {
        let results = calls
            .iter()
            .map(|(c, o)| (c.call, Result::of(c.call, o, c.name.starts_with("agent."))))
            .collect();
        let calls: Vec<_> = calls.iter().map(|(c, _)| c.clone()).collect();
        repeats.round(&calls, &results, limit)
    }

    #[test]
    fn the_third_is_said_and_the_fifth_stops() {
        let mut r = Repeats::default();
        let same = || [(call("read", json!({"path": "a"})), ok("x"))];
        assert_eq!(round(&mut r, &same(), 5), Repeat::No);
        assert_eq!(round(&mut r, &same(), 5), Repeat::No);
        assert!(
            matches!(round(&mut r, &same(), 5), Repeat::Say(t) if t.contains("`read` 3 times"))
        );
        assert_eq!(round(&mut r, &same(), 5), Repeat::No);
        assert!(matches!(round(&mut r, &same(), 5), Repeat::Stop(t) if t.contains("repeatLimit")));
    }

    #[test]
    fn other_arguments_or_another_result_start_again() {
        let mut r = Repeats::default();
        for i in 0..20 {
            let c = [(call("read", json!({"path": i % 2})), ok("x"))];
            assert_eq!(round(&mut r, &c, 2), Repeat::No, "round {i}");
        }
        for i in 0..20 {
            let c = [(call("bash", json!({"command": "date"})), ok(&i.to_string()))];
            assert_eq!(round(&mut r, &c, 2), Repeat::No, "round {i}");
        }
    }

    #[test]
    fn many_equal_calls_in_one_pass_are_one_round() {
        let mut r = Repeats::default();
        let c: Vec<_> = (0..9)
            .map(|_| (call("read", json!({"path": "a"})), ok("x")))
            .collect();
        assert_eq!(round(&mut r, &c, 2), Repeat::No);
    }

    #[test]
    fn a_file_named_after_the_call_is_no_difference() {
        let mut r = Repeats::default();
        let big = || {
            let c = call("bash", json!({"command": "ls"}));
            let text = format!("a… kept in output/{}.txt", c.call);
            [(c, ok(&text))]
        };
        assert_eq!(round(&mut r, &big(), 2), Repeat::No);
        assert!(matches!(round(&mut r, &big(), 2), Repeat::Stop(_)));
    }

    #[test]
    fn a_made_up_name_is_printed_without_control_characters() {
        let mut r = Repeats::default();
        let c = || [(call("a\u{1b}[2Jb", json!({})), ok("no such tool"))];
        round(&mut r, &c(), 2);
        assert!(matches!(round(&mut r, &c(), 2), Repeat::Stop(t) if t.contains("`a[2Jb`")));
    }

    #[test]
    fn a_round_that_waits_is_never_a_repeat() {
        let mut r = Repeats::default();
        for _ in 0..9 {
            let c = [(call("agent.wait_for", json!({})), ok("still working"))];
            assert_eq!(round(&mut r, &c, 2), Repeat::No);
        }
    }
}
