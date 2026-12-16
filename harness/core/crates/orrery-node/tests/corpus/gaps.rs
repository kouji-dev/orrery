//! What the emulator or its snapshot is known not to do yet: `(fixture, check, reason)`. The tests skip these;
//! `cargo test -p orrery-node --test corpus -- --ignored` runs them, and each must still fail (a fixed gap is
//! taken off this list). This list is the to-do list of plan 60.

pub const GAPS: &[(&str, &str, &str)] = &[];

pub fn reason(fixture: &str, check: &str) -> Option<&'static str> {
    GAPS.iter()
        .find(|g| (g.0 == fixture || g.0 == "*") && g.1 == check)
        .map(|g| g.2)
}
