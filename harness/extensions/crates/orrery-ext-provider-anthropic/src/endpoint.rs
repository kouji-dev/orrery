//! The endpoint beyond its base URL: `headers` and `query` (decisions 0109, 0110).
//!
//! The host reads them and adds them to each request, as it adds the key, so
//! in a process this provider sees neither; a linked one applies them itself.

pub use orrery_ext_api::endpoint::{Extra, entries};

/// One named entry of a table read with [`entries`].
pub(crate) fn entry<'a>(entries: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    entries.iter().find(|(k, _)| k == name).map(|(_, v)| *v)
}
