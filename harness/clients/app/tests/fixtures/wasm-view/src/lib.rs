//! The view `tests/wasm_views.rs` drives: a count, the `state` events it heard, a press that counts, one that runs `gh` (refused by the
//! extension's `[requires]`), one that panics, and a component no ADE draws. (A tree the SDK builds is always
//! a tree: the host's check of a broken one is a unit test in `src/wasm_views.rs`.)

use orrery_view::{Event, Node, Outcome, View, el, export_view, text, view};

#[derive(Default)]
struct Fixture {
    n: u32,
    said: String,
    /// The `state` events heard: one when the instance takes over, then one per change.
    states: u32,
}

impl View for Fixture {
    fn render(&self) -> Node {
        view()
            .style(orrery_view::json!({ "flexDirection": "column" }))
            .child(text(format!("count {}", self.n)))
            .child(text("More").on("press", "inc"))
            .child(text("Run gh").on("press", "gh"))
            .child(text("Boom").on("press", "boom"))
            .child(el("Sparkle").text("stars"))
            .child(text(self.said.clone()))
            .child(text(format!("states {}", self.states)))
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "inc" => self.n += 1,
            "state" => self.states += 1,
            "gh" => {
                self.said = match orrery_view::exec("gh", &["run", "list"], None) {
                    Outcome::Ok(_) => "ran".into(),
                    Outcome::Refused { why, fix } => format!("refused: {why} / {fix}"),
                    Outcome::Error(e) => format!("failed: {e}"),
                }
            }
            "boom" => panic!("boom"),
            _ => {}
        }
    }
}

export_view!(Fixture);
