//! The builder in `orrery_ext_sdk::catalog` gives an A2UI message the binder
//! takes, and the same bound tree as a binding fixture written by hand.

use orrery_ext_sdk::catalog::{Surface, c, path, set, text};
use serde_json::{Value, json};

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/../../../clients/conformance/binding/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

#[test]
fn a_built_surface_binds_like_the_fixture() {
    let f = fixture("format-string");
    let msg = Surface::new("prs")
        .component(c("root", "Column").template("r", "/prs"))
        .component(c("r", "Text").prop("text", text("#${number} ${title} (${/repo}) \\${x}")))
        .create();
    msg.check().unwrap();
    let create = msg.create_surface.unwrap();
    assert_eq!(create.structure(), f["structure"]);
    let bound = orrery_bind::bind(
        &create.structure(),
        &f["data"],
        &orrery_bind::BindCtx::new(0),
    )
    .unwrap();
    assert_eq!(bound, f["bound"]);
}

#[test]
fn place_title_updates_and_data() {
    let msg = Surface::new("ci")
        .place(orrery_proto::Placement::Band)
        .title("CI")
        .component(c("root", "Text").prop("text", path("/n")))
        .create();
    let p = msg.create_surface.unwrap().placing().unwrap();
    assert_eq!(
        (p.place, p.title.as_deref()),
        (Some(orrery_proto::Placement::Band), Some("CI"))
    );
    let up = Surface::new("ci")
        .component(c("root", "Badge").prop("text", "x"))
        .update();
    assert_eq!(
        up.update_components.unwrap().components[0]["component"],
        "Badge"
    );
    let d = set("ci", "/n", json!(3));
    assert_eq!(d.update_data_model.unwrap().value, Some(json!(3)));
}
