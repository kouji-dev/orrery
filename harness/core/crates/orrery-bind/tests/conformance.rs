//! Every fixture in `harness/clients/conformance/binding/` binds to its `bound` tree, or fails
//! at its `error.path`. Each `bound` tree is a typed catalog node (`check_bound`), and a
//! fixture with `text` has that node's text form. `@getorrery/bind` (this crate as WebAssembly)
//! runs the same files.

use orrery_bind::{BindCtx, apply_defaults, bind, check_bound, text};
use serde_json::Value;
use std::path::PathBuf;

#[test]
fn every_binding_fixture_passes() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../clients/conformance/binding");
    let mut count = 0;
    for entry in std::fs::read_dir(&dir).expect("fixture dir") {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let name = path.display();
        let f: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let data = match f.get("schema") {
            Some(s) => apply_defaults(s, &f["data"]),
            None => f["data"].clone(),
        };
        let ctx = BindCtx::new(f["now"].as_i64().unwrap_or(0));
        let got = bind(&f["structure"], &data, &ctx);
        match f.get("error") {
            Some(e) => {
                let err = got.expect_err(&format!("{name}: expected an error"));
                assert_eq!(err.path, e["path"].as_str().unwrap(), "{name}: {err}");
            }
            None => {
                assert_eq!(
                    got.unwrap_or_else(|e| panic!("{name}: {e}")),
                    f["bound"],
                    "{name}"
                );
                if !f["bound"].is_null() {
                    check_bound(&f["bound"])
                        .unwrap_or_else(|e| panic!("{name}: bound is not a catalog node: {e}"));
                }
            }
        }
        if let Some(t) = f.get("text") {
            let got = text(&f["structure"], &data, &ctx).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(got, t.as_str().expect("`text` is a string"), "{name}");
        }
        count += 1;
    }
    assert!(count >= 20, "only {count} fixtures in {}", dir.display());
}
