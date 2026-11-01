//! The animation definition (decision 0043, plan 38): the shape the host sends
//! as `orrery.ui.anim`, checked against the checked-in `orrery` definition.

use orrery_proto::AnimDef;

const ORRERY: &str = include_str!("../../orrery-client-host/assets/orrery.anim.json");

fn orrery() -> AnimDef {
    serde_json::from_str(ORRERY).expect("the checked-in definition parses")
}

#[test]
fn the_orrery_definition_parses_and_validates() {
    let def = orrery();
    assert_eq!(def.id, "orrery");
    assert_eq!(def.view_box, [11.0, 11.0, 78.0, 78.0]);
    let states: Vec<&str> = def.states.keys().map(String::as_str).collect();
    assert_eq!(
        states,
        [
            "done",
            "error",
            "executing",
            "idle",
            "loading",
            "thinking",
            "waiting"
        ]
    );
    def.validate().expect("complete");
}

#[test]
fn no_css_is_left_in_the_definition() {
    for banned in ["var(--", "color-mix", "oklch", "drop-shadow("] {
        assert!(!ORRERY.contains(banned), "`{banned}` must be resolved away");
    }
}

#[test]
fn camel_case_on_the_wire() {
    let v = serde_json::to_value(orrery()).unwrap();
    assert!(v.get("viewBox").is_some(), "viewBox, not view_box");
    assert_eq!(v["states"]["error"]["loopFrom"], 14);
    assert_eq!(v["states"]["done"]["loop"], false);
    assert!(
        v["states"]["idle"].get("loopFrom").is_none(),
        "absent, not null"
    );
}

#[test]
fn a_minimal_definition_parses_and_unknown_fields_are_ignored() {
    let json = serde_json::json!({
        "id": "dot",
        "viewBox": [0, 0, 10, 10],
        "template": "<svg><circle r=\"{{r}}\"/></svg>",
        "slots": ["r"],
        "themes": { "graphite": { "statics": {}, "frames": { "on": [["1"], ["2"]] } } },
        "states": { "on": { "fps": 2, "frames": 2, "loop": true } },
        "futureField": { "a": 1 }
    });
    let def: AnimDef = serde_json::from_value(json).expect("optional fields are additive");
    assert!(def.pixel.is_none() && def.glyphs.is_empty() && def.sizes.is_empty());
    def.validate().unwrap();
}

#[test]
fn validate_names_the_field_and_the_fix() {
    let mut def = orrery();
    def.themes
        .get_mut("paper")
        .unwrap()
        .frames
        .get_mut("idle")
        .unwrap()
        .pop();
    let e = def.validate().unwrap_err();
    assert!(
        e.contains("themes.paper.frames.idle") && e.contains("states.idle.frames"),
        "{e}"
    );

    let mut def = orrery();
    def.template = def.template.replace("{{g.transform}}", "{{g.transfrom}}");
    let e = def.validate().unwrap_err();
    assert!(e.contains("template") && e.contains("g.transfrom"), "{e}");
}
