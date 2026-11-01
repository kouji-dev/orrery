//! Every element, in every state the design draws, at 80 and 40 columns, in
//! colour and in mono — against the design's own goldens, cell by cell.
//!
//! Goldens: `harness/clients/conformance/design/golden/<id>.json`, written by
//! `generate.mjs` from `design/source/`. Props: `…/design/props/<id>.json`,
//! `{ "base": {…}, "states": { "<state>": {…} } }`, merged shallowly the way
//! the design merges them. `DESIGN_ONLY=footer,input` narrows the run.

use std::path::PathBuf;

use serde_json::{Map, Value};

use orrery_cells::el::{ELEMENTS, render};
use orrery_cells::golden;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../conformance/design")
}

fn load(p: PathBuf) -> Value {
    let s = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    serde_json::from_str(&s).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn merge(base: &Value, over: &Value) -> Value {
    let mut m: Map<String, Value> = base.as_object().cloned().unwrap_or_default();
    for (k, v) in over.as_object().into_iter().flatten() {
        m.insert(k.clone(), v.clone());
    }
    Value::Object(m)
}

/// One element-state-width that did not match.
struct Miss {
    what: String,
    why: String,
    key: (String, String, String),
}

/// A place the sheet is knowingly not followed, and why
/// (`design/deviations.json`).
struct Deviation {
    element: String,
    state: Option<String>,
    render: Option<String>,
    used: bool,
}

impl Deviation {
    fn covers(&self, (id, state, render): &(String, String, String)) -> bool {
        self.element == *id
            && self.state.as_ref().is_none_or(|s| s == state)
            && self
                .render
                .as_ref()
                .is_none_or(|r| match r.strip_prefix('*') {
                    Some(suffix) => render.ends_with(suffix),
                    None => r == render,
                })
    }
}

fn deviations() -> Vec<Deviation> {
    load(dir().join("deviations.json"))
        .as_array()
        .expect("deviations is a list")
        .iter()
        .map(|d| {
            assert!(
                d["reason"].as_str().is_some_and(|r| r.len() > 20),
                "a deviation says why: {d}"
            );
            Deviation {
                element: d["element"].as_str().expect("element").to_owned(),
                state: d["state"].as_str().map(str::to_owned),
                render: d["render"].as_str().map(str::to_owned),
                used: false,
            }
        })
        .collect()
}

fn check(id: &str, misses: &mut Vec<Miss>, passed: &mut usize) {
    let pf = dir().join("props").join(format!("{id}.json"));
    if !pf.exists() {
        misses.push(Miss {
            what: id.into(),
            why: "no props fixture".into(),
            key: (id.into(), String::new(), String::new()),
        });
        return;
    }
    let props = load(pf);
    let gf = dir().join("golden").join(format!("{id}.json"));
    if !gf.exists() {
        drawn_without_golden(id, &props, misses, passed);
        return;
    }
    let g = load(gf);
    for st in g["states"].as_array().expect("states") {
        if st.get("na").is_some() {
            continue;
        }
        let name = st["name"].as_str().expect("name");
        let Some(over) = props["states"].get(name) else {
            misses.push(Miss {
                what: format!("{id} · {name}"),
                why: "no props for this state".into(),
                key: (id.into(), name.into(), String::new()),
            });
            continue;
        };
        let p = merge(&props["base"], over);
        for (key, want) in st["renders"].as_object().expect("renders") {
            let m = key.ends_with('m');
            let w: usize = key.trim_end_matches('m').parse().expect("width");
            let what = format!("{id} · {name} · {w}{}", if m { " mono" } else { "" });
            let key3 = (id.to_owned(), name.to_owned(), key.clone());
            match render(id, p.clone(), w, m) {
                Err(e) => misses.push(Miss {
                    what,
                    why: e.to_string(),
                    key: key3,
                }),
                Ok(items) => {
                    let got = golden::rows(&items, w);
                    let want = want.as_array().expect("rows");
                    let d = if m {
                        golden::diff_mono(want, &got)
                    } else {
                        golden::diff(want, &got)
                    };
                    match d {
                        None => *passed += 1,
                        Some(why) => misses.push(Miss {
                            what,
                            why,
                            key: key3,
                        }),
                    }
                }
            }
        }
    }
}

/// An element with no golden yet (host chrome the sheet does not draw, and
/// plan 41's kinds until `tui-sheet-next.js` joins the conformance source):
/// every state of its props draws, at 80 and 40, in colour and mono, and no
/// row runs past the width.
fn drawn_without_golden(id: &str, props: &Value, misses: &mut Vec<Miss>, passed: &mut usize) {
    let states = props["states"].as_object().cloned().unwrap_or_default();
    if states.is_empty() {
        misses.push(Miss {
            what: id.into(),
            why: "no golden and no states in its props".into(),
            key: (id.into(), String::new(), String::new()),
        });
    }
    for (name, over) in &states {
        let p = merge(&props["base"], over);
        for (w, m) in [(80, false), (80, true), (40, false), (40, true)] {
            let what = format!("{id} · {name} · {w}{}", if m { " mono" } else { "" });
            let key3 = (
                id.to_owned(),
                name.clone(),
                format!("{w}{}", if m { "m" } else { "" }),
            );
            match render(id, p.clone(), w, m) {
                Err(e) => misses.push(Miss {
                    what,
                    why: e.to_string(),
                    key: key3,
                }),
                Ok(items) => {
                    let wide = items.iter().find_map(|i| match i {
                        orrery_cells::Item::Line(l) if orrery_cells::len(l) > w => {
                            Some(orrery_cells::plain(l))
                        }
                        _ => None,
                    });
                    match wide {
                        Some(r) => misses.push(Miss {
                            what,
                            why: format!("a row runs past {w}: {r}"),
                            key: key3,
                        }),
                        None if items.is_empty() => misses.push(Miss {
                            what,
                            why: "draws nothing".into(),
                            key: key3,
                        }),
                        None => *passed += 1,
                    }
                }
            }
        }
    }
}

#[test]
fn every_element_matches_the_design() {
    let only: Option<Vec<String>> = std::env::var("DESIGN_ONLY")
        .ok()
        .map(|s| s.split(',').map(str::to_owned).collect());
    let mut misses = Vec::new();
    let mut passed = 0;
    for id in ELEMENTS {
        if only.as_ref().is_some_and(|o| !o.iter().any(|x| x == id)) {
            continue;
        }
        check(id, &mut misses, &mut passed);
    }
    let mut devs = deviations();
    misses.retain(|m| match devs.iter_mut().find(|d| d.covers(&m.key)) {
        Some(d) => {
            d.used = true;
            false
        }
        None => true,
    });
    if only.is_none() {
        for d in devs
            .iter()
            .filter(|d| !d.used && !d.element.starts_with("screen:"))
        {
            misses.push(Miss {
                what: format!("deviation {} {:?} {:?}", d.element, d.state, d.render),
                why: "listed in deviations.json but the render now matches the sheet: remove it"
                    .into(),
                key: Default::default(),
            });
        }
    }
    if misses.is_empty() {
        return;
    }
    let mut msg = format!("{} renders match, {} do not:\n", passed, misses.len());
    for m in &misses {
        msg.push_str(&format!(
            "  ✗ {} — {}\n",
            m.what,
            m.why.lines().next().unwrap_or("")
        ));
    }
    let show: usize = std::env::var("DESIGN_SHOW")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);
    for m in misses.iter().take(show) {
        msg.push_str(&format!("\n━━ {}\n{}\n", m.what, m.why));
    }
    panic!("{msg}");
}

#[test]
fn every_screen_matches_the_design() {
    use orrery_cells::screen::{ScreenView, compose};
    let goldens = load(dir().join("golden/screens.json"));
    let props = load(dir().join("props/screens.json"));
    let mut misses = Vec::new();
    let mut passed = 0;
    for sc in goldens.as_array().expect("screens") {
        let id = sc["id"].as_str().expect("id");
        let Some(p) = props.get(id) else {
            misses.push(format!("{id}: no props"));
            continue;
        };
        let view: ScreenView =
            serde_json::from_value(p.clone()).unwrap_or_else(|e| panic!("{id}: {e}"));
        for (key, want) in sc["renders"].as_object().expect("renders") {
            let m = key.ends_with('m');
            let w: usize = key.trim_end_matches('m').parse().expect("width");
            let h = sc["height"][w.to_string()].as_u64().expect("height") as usize;
            let got = golden::rows(&compose(&view, w, h, m).expect("composes"), w);
            let want = want.as_array().expect("rows");
            let key3 = (format!("screen:{id}"), String::new(), key.clone());
            match if m {
                golden::diff_mono(want, &got)
            } else {
                golden::diff(want, &got)
            } {
                None => passed += 1,
                Some(_) if deviations().iter().any(|d| d.covers(&key3)) => passed += 1,
                Some(why) => misses.push(format!("{id} · {key}: {why}")),
            }
        }
    }
    assert!(
        misses.is_empty(),
        "{passed} screens match, {} do not:\n{}",
        misses.len(),
        misses.join("\n\n")
    );
}
