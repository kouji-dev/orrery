//! An animation definition on the wire (decision 0043): one `CUSTOM` event,
//! `orrery.ui.anim`, outside the session's `seq` order (`seq` 0).

use orrery_agui::{ANIM, AguiEvent, Frame, anim_frame};
use orrery_proto::AnimDef;

fn def() -> AnimDef {
    serde_json::from_value(serde_json::json!({
        "id": "dot", "viewBox": [0, 0, 10, 10],
        "template": "<svg><circle r=\"{{r}}\"/></svg>", "slots": ["r"],
        "themes": { "graphite": { "statics": {}, "frames": { "on": [["1"], ["2"]] } } },
        "states": { "on": { "fps": 2, "frames": 2, "loop": true } }
    }))
    .unwrap()
}

#[test]
fn the_name_is_orrery_ui_anim() {
    assert_eq!(ANIM, "orrery.ui.anim");
}

#[test]
fn a_definition_is_a_custom_frame_at_seq_zero() {
    let frame = anim_frame(&def());
    assert_eq!(frame.seq, 0, "outside the session's order: seq starts at 1");
    let AguiEvent::Custom { name, value } = &frame.event else {
        panic!("a CUSTOM event: {frame:?}");
    };
    assert_eq!(name, "orrery.ui.anim");
    assert_eq!(value["id"], "dot");
    assert_eq!(value["viewBox"][2], 10.0);
    let back: AnimDef = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(back, def());
}

#[test]
fn it_survives_the_frame_json() {
    let text = serde_json::to_string(&anim_frame(&def())).unwrap();
    let back: Frame = serde_json::from_str(&text).unwrap();
    assert_eq!(back, anim_frame(&def()));
}
