//! The endpoint beyond its base URL: the `headers` and `query` tables a gateway
//! needs on every request (decision 0109).
//!
//! ```toml
//! [providers.work]
//! headers = { "x-team" = "infra", "Ocp-Apim-Subscription-Key" = "$APIM_KEY" }
//! query = { "api-version" = "2025-01-01" }
//! ```
//!
//! Read once, when the provider is built. A `"$VAR"` that is not set fails
//! there, naming the key, rather than on the first turn.

use orrery_ext_api::def::ProviderSettings;
use orrery_provider::ProviderError;

/// Headers a config may not set: the provider sends these itself, and a second
/// copy would go out beside its own. Each names what to use instead.
const REFUSED: &[(&str, &str)] = &[
    (
        "x-api-key",
        "the key is set with `apiKey` or `auth`, which sends it as `x-api-key`",
    ),
    (
        "authorization",
        "the key is set with `apiKey` or `auth`, which sends it as `Authorization`",
    ),
    (
        "anthropic-version",
        "the API version is fixed by this provider",
    ),
    (
        "anthropic-beta",
        "the betas are set with `compat.anthropic-beta`",
    ),
    ("accept", "the provider sets `accept` on each request"),
    (
        "content-type",
        "the provider sets `content-type` on each request",
    ),
];

/// The entries of one table (`headers`, `query`, `compat`, `options`), as
/// `(name, value)`. A dotted name arrives quoted from configuration; the quotes
/// are taken off here.
pub(crate) fn entries<'a>(settings: &'a ProviderSettings, table: &str) -> Vec<(String, &'a str)> {
    let prefix = format!("{table}.");
    settings
        .iter()
        .filter_map(|(key, value)| {
            key.strip_prefix(&prefix)
                .map(|name| (name.trim_matches('"').to_owned(), value))
        })
        .collect()
}

/// One named entry of a table read with [`entries`].
pub(crate) fn entry<'a>(entries: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    entries.iter().find(|(k, _)| k == name).map(|(_, v)| *v)
}

/// The headers and query pairs every request carries.
///
/// Values are resolved: a `"$VAR"` is the variable's value, read now, and a
/// literal is kept as written. `Debug` shows the names only, because a value
/// can be a secret.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Extra {
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
}

impl std::fmt::Debug for Extra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names = |pairs: &[(String, String)]| -> Vec<String> {
            pairs.iter().map(|(k, _)| k.clone()).collect()
        };
        f.debug_struct("Extra")
            .field("headers", &names(&self.headers))
            .field("query", &names(&self.query))
            .finish()
    }
}

impl Extra {
    /// The `headers` and `query` tables of `settings`.
    ///
    /// # Errors
    ///
    /// [`ProviderError::BadRequest`] for a refused or malformed header name, a
    /// value that is not a header value, a `!command`, or a `"$VAR"` that is
    /// not set. Each names the key and the fix.
    pub fn from_settings(settings: &ProviderSettings) -> Result<Self, ProviderError> {
        Ok(Self {
            headers: pairs(settings, "headers", true)?,
            query: pairs(settings, "query", false)?,
        })
    }

    /// `url` with this provider's query appended, `?` or `&` as the URL needs.
    #[must_use]
    pub fn append_query(&self, url: &str) -> String {
        if self.query.is_empty() {
            return url.to_owned();
        }
        let joined = self
            .query
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        let sep = if url.contains('?') { '&' } else { '?' };
        format!("{url}{sep}{joined}")
    }

    /// The headers every request adds.
    #[must_use]
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }
}

fn pairs(
    settings: &ProviderSettings,
    table: &str,
    is_header: bool,
) -> Result<Vec<(String, String)>, ProviderError> {
    let mut out = Vec::new();
    for (name, raw) in entries(settings, table) {
        let key = format!("{table}.{name}");
        if is_header {
            if let Some((_, why)) = REFUSED
                .iter()
                .find(|(refused, _)| refused.eq_ignore_ascii_case(&name))
            {
                return Err(ProviderError::BadRequest(format!(
                    "`{key}` is refused: {why}. Remove it from [providers.<name>.headers]"
                )));
            }
            if reqwest::header::HeaderName::from_bytes(name.as_bytes()).is_err() {
                return Err(ProviderError::BadRequest(format!(
                    "`{key}` is not a header name: use letters, digits and dashes, like `x-team`"
                )));
            }
        }
        let value = resolve(&key, raw)?;
        if is_header && reqwest::header::HeaderValue::from_str(&value).is_err() {
            return Err(ProviderError::BadRequest(format!(
                "the value of `{key}` holds a character a header cannot carry: remove the line break or control character"
            )));
        }
        out.push((name, value));
    }
    Ok(out)
}

/// A literal, or the value of a `"$VAR"`, read now.
fn resolve(key: &str, raw: &str) -> Result<String, ProviderError> {
    let raw = raw.trim();
    if raw.starts_with('!') {
        return Err(ProviderError::BadRequest(format!(
            "`{key}` runs a command, which is not supported: write the value, or \"$VAR\" to read it from an environment variable"
        )));
    }
    let Some(var) = raw.strip_prefix('$') else {
        return Ok(raw.to_owned());
    };
    let var = var.trim_matches(|c| c == '{' || c == '}');
    match std::env::var(var) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(ProviderError::BadRequest(format!(
            "`{key} = \"${var}\"` names a variable that is not set here: export {var}, then restart or /extensions reload"
        ))),
    }
}

/// Percent-encodes a query name or value (RFC 3986 unreserved characters pass).
fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_what_a_query_cannot_carry_raw() {
        assert_eq!(encode("2025-01-01"), "2025-01-01");
        assert_eq!(encode("a b&c"), "a%20b%26c");
    }

    #[test]
    fn appends_with_the_right_separator() {
        let extra = Extra {
            headers: Vec::new(),
            query: vec![("api-version".to_owned(), "2025-01-01".to_owned())],
        };
        assert_eq!(
            extra.append_query("https://h/v1/messages"),
            "https://h/v1/messages?api-version=2025-01-01"
        );
        assert_eq!(
            extra.append_query("https://h/v1/models?limit=1000"),
            "https://h/v1/models?limit=1000&api-version=2025-01-01"
        );
    }
}
