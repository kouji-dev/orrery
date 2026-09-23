//! JSON Patch, applied: one implementation for everyone who holds the UI
//! document — the client stores and the hub that re-sends it on attach.

use crate::event::PatchOp;

/// Apply one op at `pointer` inside `doc`, with the RFC 6902 rules — `add`
/// inserts (and `/-` appends to an array), `remove` takes the key or the
/// element away — plus our `append` onto a string.
///
/// `pointer` is the op's path with its root taken off: the client store and
/// the hub both hold `/ui` as its own document, so they apply `/nodes/x` to it.
///
/// # Errors
///
/// A reason, in words, when the pointer names nothing the op can act on.
pub fn apply_patch(doc: &mut serde_json::Value, op: &PatchOp, pointer: &str) -> Result<(), String> {
    use serde_json::Value;
    let unescape = |t: &str| t.replace("~1", "/").replace("~0", "~");
    let (parent, last) = match pointer.rfind('/') {
        Some(i) => (&pointer[..i], unescape(&pointer[i + 1..])),
        None => return Err("cannot replace the whole document with a patch".into()),
    };
    let slot = doc
        .pointer_mut(parent)
        .ok_or_else(|| format!("no parent at `{parent}`"))?;
    match (op, slot) {
        (PatchOp::Add { value, .. }, Value::Array(items)) => {
            if last == "-" {
                items.push(value.clone());
            } else {
                let at: usize = last.parse().map_err(|_| format!("bad index `{last}`"))?;
                if at > items.len() {
                    return Err(format!("index {at} past the end"));
                }
                items.insert(at, value.clone());
            }
        }
        (PatchOp::Add { value, .. }, Value::Object(map)) => {
            map.insert(last, value.clone());
        }
        (PatchOp::Replace { value, .. }, Value::Array(items)) => {
            let at: usize = last.parse().map_err(|_| format!("bad index `{last}`"))?;
            *items.get_mut(at).ok_or_else(|| format!("no element {at}"))? = value.clone();
        }
        (PatchOp::Replace { value, .. }, Value::Object(map)) => {
            // A replace that creates is lenient on purpose, like the surface
            // path: the host sends one op whatever a client already holds.
            map.insert(last, value.clone());
        }
        (PatchOp::Remove { .. }, Value::Array(items)) => {
            let at: usize = last.parse().map_err(|_| format!("bad index `{last}`"))?;
            if at >= items.len() {
                return Err(format!("no element {at}"));
            }
            items.remove(at);
        }
        (PatchOp::Remove { .. }, Value::Object(map)) => {
            map.remove(&last).ok_or_else(|| format!("no key `{last}`"))?;
        }
        (PatchOp::Append { value, .. }, Value::Object(map)) => match map.get_mut(&last) {
            Some(Value::String(s)) => s.push_str(value),
            _ => {
                map.insert(last, Value::String(value.clone()));
            }
        },
        (_, _) => return Err(format!("`{parent}` is not an object or an array")),
    }
    Ok(())
}
