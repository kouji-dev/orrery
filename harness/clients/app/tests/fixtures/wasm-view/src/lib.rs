//! The view `tests/wasm_views.rs` drives: a count, the `state` events it heard, a press that counts, one that runs `gh` (refused by the
//! extension's `[requires]`), one that panics, and a component no ADE draws. (A tree the SDK builds is always
//! a tree: the host's check of a broken one is a unit test in `src/wasm_views.rs`.)
//!
//! And what a TypeScript view draws: a Modal whose footer button is a slotted child, a colour token, a setting
//! saved (refused: `fx` declares none), a one-shot timer and a cancelled one, a key that works while the Field has
//! the keys, a Check's value, a press's position, and the focused agent's branch.

use orrery_view::{
    Event, Node, Outcome, Value, View, button, el, export_view, json, text, token, view,
};

#[derive(Default)]
struct Fixture {
    n: u32,
    said: String,
    /// The `state` events heard: one when the instance takes over, then one per change.
    states: u32,
    modal: bool,
    laters: u32,
    nevers: u32,
    /// The `boot` events heard: the `after` asked for in `init`, before the instance takes the events.
    boots: u32,
    saved: u32,
    typed: String,
    checked: bool,
    branch: String,
}

impl Fixture {
    fn read_branch(&mut self) {
        self.branch = orrery_view::state()
            .focused
            .and_then(|a| a.branch)
            .unwrap_or_default();
    }
}

impl View for Fixture {
    fn init(&mut self, _props: Value) {
        orrery_view::bind_key_always("ctrl+e");
        orrery_view::after(0, "boot");
        self.read_branch();
    }

    fn render(&self) -> Node {
        let mut root = view()
            .style(json!({ "flexDirection": "column" }))
            .child(text(format!("count {}", self.n)))
            .child(text("More").on("press", "inc"))
            .child(text("Run gh").on("press", "gh"))
            .child(text("Boom").on("press", "boom"))
            .child(el("Sparkle").text("stars"))
            .child(text(self.said.clone()))
            .child(text(format!("states {}", self.states)))
            .child(text("tok").style(json!({ "color": token("ok") })))
            .child(text("plain"))
            .child(text("Open").on("press", "open"))
            .child(text("Later").on("press", "later-start"))
            .child(text(format!("laters {} nevers {}", self.laters, self.nevers)))
            .child(text(format!("boots {}", self.boots)))
            .child(text("Save setting").on("press", "set"))
            .child(text("Where").on("press", "where"))
            .child(
                el("Field")
                    .prop("placeholder", "type here")
                    .on("change", "typed"),
            )
            .child(text(format!("typed {} saved {}", self.typed, self.saved)))
            .child(
                el("Check")
                    .prop("label", "Agree")
                    .prop("checked", self.checked)
                    .on("change", "check"),
            )
            .child(text(format!("checked {}", self.checked)))
            .child(text(format!("branch {}", self.branch)));
        if self.modal {
            root = root.child(
                el("Modal")
                    .prop("title", "Ask")
                    .child(text("inside"))
                    .child(button("Done").on("press", "done").slot("footer")),
            );
        }
        root
    }

    fn handle(&mut self, e: Event) {
        match e.handler.as_str() {
            "inc" => self.n += 1,
            "state" => {
                self.states += 1;
                self.read_branch();
            }
            "gh" => {
                self.said = match orrery_view::exec("gh", &["run", "list"], None) {
                    Outcome::Ok(_) => "ran".into(),
                    Outcome::Refused { why, fix } => format!("refused: {why} / {fix}"),
                    Outcome::Error(e) => format!("failed: {e}"),
                }
            }
            "boom" => panic!("boom"),
            "open" => self.modal = true,
            "done" => {
                self.modal = false;
                self.said = "done pressed".into();
            }
            "later-start" => {
                orrery_view::after(50, "later");
                orrery_view::after(50, "never");
                orrery_view::cancel("never");
            }
            "later" => self.laters += 1,
            "boot" => self.boots += 1,
            "never" => self.nevers += 1,
            "set" => {
                self.said = match orrery_view::set_setting("nope", "x") {
                    Outcome::Ok(()) => "saved".into(),
                    Outcome::Refused { why, fix } => format!("setting refused: {why} / {fix}"),
                    Outcome::Error(e) => format!("setting failed: {e}"),
                }
            }
            "where" => {
                let x = &e.data["position"]["x"];
                self.said = format!("pressed at x {}", if x.is_number() { "known" } else { "unknown" });
            }
            "typed" => self.typed = e.data.as_str().unwrap_or_default().to_owned(),
            "check" => self.checked = e.data == Value::Bool(true),
            "key:ctrl+e" => self.saved += 1,
            _ => {}
        }
    }
}

export_view!(Fixture);
