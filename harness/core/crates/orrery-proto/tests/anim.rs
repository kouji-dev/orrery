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
    assert_eq!(def.view_box, [0.0, 0.0, 200.0, 200.0]);
    let states: Vec<&str> = def.states.keys().map(String::as_str).collect();
    assert_eq!(
        states,
        [
            "done",
            "error",
            "executing",
            "idle",
            "loading",
            "static",
            "thinking",
            "waiting"
        ]
    );
    def.validate().expect("complete");
    assert_eq!(
        def.states.len(),
        8,
        "the seven states and the banner's `static`"
    );
    assert_eq!(def.states["static"].frames, 1);
    assert!(!def.states["static"].looping && !def.states["done"].looping);
    let pixel = def.pixel.as_ref().expect("pixel frames");
    assert_eq!(pixel.size, 16);
    for (theme, states) in &pixel.themes {
        for state in def.states.keys() {
            assert!(states.contains_key(state), "{theme}/{state} pixel frames");
            assert!(def.glyphs.contains_key(state), "{state} glyphs");
        }
    }
}

/// The pixels sit where the design's `<orr-logo type="pixel">` puts them. Changing this picture is
/// changing the logo: it needs the design to change first.
#[test]
fn the_pixel_mark_is_the_designs_to_the_pixel() {
    let def: AnimDef = serde_json::from_str(ORRERY).expect("the definition parses");
    let pixel = def.pixel.expect("pixel frames");
    let rows: Vec<String> = pixel.themes["graphite"]["static"].frames[0]
        .iter()
        .map(|r| {
            r.chars()
                .map(|c| if c == '.' { ' ' } else { '#' })
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [
            "                ",
            "     #####      ",
            "   #######      ",
            "  ####### ###   ",
            "  ####    ###   ",
            " ####      ##   ",
            " ###         ## ",
            " ###        ### ",
            " ###        ### ",
            " ###        ### ",
            " ####      #### ",
            "  ####    ####  ",
            "  ############  ",
            "   ##########   ",
            "     ######     ",
            "                ",
        ]
    );
}

/// The banner's fine frames, as `<orr-logo type="pixel" grid="40">` puts them.
#[test]
fn the_fine_pixel_mark_is_the_designs_to_the_pixel() {
    let def = orrery();
    let fine = def.pixel_fine.expect("fine frames");
    assert_eq!(fine.size, 32);
    for states in fine.themes.values() {
        let names: Vec<&str> = states.keys().map(String::as_str).collect();
        assert_eq!(names, ["error", "loading", "static"]);
        for (state, st) in states {
            assert_eq!(
                st.fps,
                def.pixel.as_ref().unwrap().themes["graphite"][state].fps
            );
        }
    }
    let rows: Vec<String> = fine.themes["graphite"]["static"].frames[0]
        .iter()
        .map(|r| {
            r.chars()
                .map(|c| if c == '.' { ' ' } else { '#' })
                .collect()
        })
        .collect();
    assert_eq!(
        rows,
        [
            "                                ",
            "               ##               ",
            "           ##########           ",
            "         ###########            ",
            "       ############             ",
            "      #############   ####      ",
            "     #############   ######     ",
            "    ##############   ######     ",
            "    #########        ######     ",
            "   #########         ######     ",
            "   #######            ####      ",
            "  ########                   #  ",
            "  #######                   ##  ",
            "  ######                  ####  ",
            "  ######                ######  ",
            " #######                ####### ",
            " #######                ####### ",
            "  ######                ######  ",
            "  ######                ######  ",
            "  #######              #######  ",
            "  ########            ########  ",
            "   #######            #######   ",
            "   #########        #########   ",
            "    #########      #########    ",
            "    ########################    ",
            "     ######################     ",
            "      ####################      ",
            "       ##################       ",
            "         ##############         ",
            "           ##########           ",
            "               ##               ",
            "                                ",
        ]
    );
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
    assert_eq!(v["states"]["done"]["loop"], false);
    assert!(
        v["states"]["error"].get("loopFrom").is_none(),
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
fn validate_checks_the_fine_frames() {
    let mut def = orrery();
    def.states.remove("error");
    for t in def.themes.values_mut() {
        t.frames.remove("error");
    }
    let e = def.validate().unwrap_err();
    assert!(e.contains("pixelFine.themes") && e.contains("error"), "{e}");

    let mut def = orrery();
    let fine = def.pixel_fine.as_mut().unwrap();
    fine.themes
        .get_mut("graphite")
        .unwrap()
        .get_mut("static")
        .unwrap()
        .frames[0]
        .pop();
    let e = def.validate().unwrap_err();
    assert!(e.contains("pixelFine.size"), "{e}");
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
    def.template = def
        .template
        .replace("{{orb.transform}}", "{{orb.transfrom}}");
    let e = def.validate().unwrap_err();
    assert!(e.contains("template") && e.contains("orb.transfrom"), "{e}");
}
