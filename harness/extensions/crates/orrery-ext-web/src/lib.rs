//! Fetch a web page as text for the agent to read.
//!
//! One tool, `web.fetch`: a `GET` through the broker's `fetch`, never a socket
//! of its own, so every request is a policy-checked `net(domain: <host>)` call
//! the ledger records. HTML comes back as readable text with its links kept as
//! `text (url)`; other text and JSON as they are; anything else as its type and
//! size only.
//!
//! # Why the plain `fetch` and not `fetch_stream`
//!
//! A shipped extension's declared `net` pre-grants its `fetch_stream` requests
//! (plan 39 P7): with no rule, they would go out without anybody being asked.
//! The plain `fetch` is checked against the rules alone, so with no `net` rule
//! a request is refused, and the refusal names the rule that allows it.
//!
//! No search: a search needs a provider and usually a key, which is a product
//! decision, not a tool.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

use async_trait::async_trait;
use orrery_ext_api::{BrokerError, CallCtx, HostError, NativeExtension, NetRequest, ToolDef};
use orrery_proto::{Aspect, Outcome};
use serde_json::{Value, json};

/// The manifest this extension ships, parsed by the same parser a third
/// party's is.
pub const MANIFEST: &str = include_str!("../orrery.toml");

/// How much of a body is read when the model does not say.
pub const DEFAULT_MAX_BYTES: u64 = 256 * 1024;
/// The most it will read however large a number the model asks for.
pub const MAX_BYTES: u64 = 1 << 20;

/// The web bundle.
#[derive(Debug, Default, Clone, Copy)]
pub struct WebTools;

impl WebTools {
    /// The bundle.
    #[must_use]
    pub fn new() -> Self {
        Self
    }
}

/// The URL, trimmed, when it is http or https; otherwise why not.
///
/// # Errors
///
/// Any other scheme, or none.
pub fn checked_url(url: &str) -> Result<&str, String> {
    let url = url.trim();
    let lower = url.to_ascii_lowercase();
    let rest = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"));
    match rest {
        Some(rest) if !rest.is_empty() => Ok(url),
        _ => Err(format!(
            "`{url}` is not an http or https URL: only those are fetched, \
             so file, ftp, data and every other scheme are refused"
        )),
    }
}

/// `scheme://authority` and the host alone, for an http(s) URL.
fn origin_and_host(url: &str) -> (&str, &str) {
    let after = url.find("://").map_or(0, |i| i + 3);
    let end = url[after..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| after + i);
    let authority = &url[after..end];
    let host = authority.rsplit('@').next().unwrap_or(authority);
    let host = match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(v6),
        None => host.split(':').next().unwrap_or(host),
    };
    (&url[..end], host)
}

/// A link's target as an absolute URL, read against the page's own.
fn resolve(base: &str, href: &str) -> String {
    let lower = href.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return href.to_owned();
    }
    let (origin, _) = origin_and_host(base);
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = origin.split("://").next().unwrap_or("https");
        return format!("{scheme}://{rest}");
    }
    if href.starts_with('/') {
        return format!("{origin}{href}");
    }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    let dir = match path[origin.len()..].rfind('/') {
        Some(i) => &path[..origin.len() + i + 1],
        None => return format!("{origin}/{href}"),
    };
    format!("{dir}{href}")
}

/// The five basic entities, `&nbsp;` and numeric ones; anything else is kept.
#[must_use]
pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        rest = &rest[amp..];
        let decoded = rest[1..]
            .char_indices()
            .take(10)
            .find(|&(_, c)| c == ';')
            .and_then(|(semi, _)| entity(&rest[1..1 + semi]).map(|c| (c, semi + 2)));
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character an entity's name (between `&` and `;`) stands for.
fn entity(name: &str) -> Option<char> {
    let code = match name {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" => return Some('\''),
        "nbsp" => return Some(' '),
        _ => name.strip_prefix('#')?,
    };
    let n = match code.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => code.parse().ok()?,
    };
    char::from_u32(n)
}

/// The value of attribute `name` in a tag's text, entities decoded.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|i| from + i) {
        from = at + name.len();
        // `data-href` is not `href`.
        if !lower[..at].ends_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let after = lower[from..].trim_start();
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let start = tag.len() - value.trim_start().len();
        let value = &tag[start..];
        let raw = match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or(""),
            _ => value
                .split(|c: char| c.is_ascii_whitespace() || c == '>')
                .next()
                .unwrap_or(""),
        };
        return Some(decode_entities(raw));
    }
    None
}

/// Tags that start a new line of text.
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "br",
    "tr",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "table",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "main",
    "aside",
    "blockquote",
    "pre",
    "hr",
    "title",
    "dt",
    "dd",
    "form",
    "figure",
    "li",
];

/// HTML as readable text: scripts, styles and comments dropped, tags taken out,
/// entities decoded, whitespace collapsed, and each link kept as `text (url)`
/// with its target made absolute against `base`.
///
/// shortcut: a scanner, not a parser; `<pre>` loses its layout and tables become
/// lines. Upgrade to a real HTML parser if pages read badly.
#[must_use]
pub fn html_to_text(html: &str, base: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::new();
    let mut link: Option<(String, usize)> = None;
    let mut i = 0;
    while i < html.len() {
        let Some(lt) = html[i..].find('<').map(|n| i + n) else {
            push_text(&mut out, &html[i..]);
            break;
        };
        push_text(&mut out, &html[i..lt]);
        if lower[lt..].starts_with("<!--") {
            i = lower[lt..].find("-->").map_or(html.len(), |n| lt + n + 3);
            continue;
        }
        let Some(gt) = html[lt..].find('>').map(|n| lt + n) else {
            break;
        };
        let tag = &html[lt + 1..gt];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase();
        i = gt + 1;
        if !closing && matches!(name.as_str(), "script" | "style" | "noscript") {
            let end = format!("</{name}");
            i = lower[i..]
                .find(&end)
                .and_then(|n| lower[i + n..].find('>').map(|m| i + n + m + 1))
                .unwrap_or(html.len());
            continue;
        }
        match (name.as_str(), closing) {
            ("a", false) => {
                link = attr(tag, "href").map(|href| (href, out.len()));
            }
            ("a", true) => {
                if let Some((href, start)) = link.take() {
                    let lower_href = href.to_ascii_lowercase();
                    if !href.is_empty()
                        && !href.starts_with('#')
                        && !lower_href.starts_with("javascript:")
                    {
                        let url = resolve(base, &href);
                        let text = out[start..].trim();
                        if text.is_empty() {
                            out.push_str(&url);
                        } else if text != url {
                            out.push_str(&format!(" ({url})"));
                        }
                    }
                }
            }
            ("li", false) => out.push_str("\n- "),
            ("td" | "th", _) => out.push(' '),
            (n, _) if BLOCKS.contains(&n) => out.push('\n'),
            _ => {}
        }
    }
    out.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty() && line != "-")
        .collect::<Vec<_>>()
        .join("\n")
}

/// Text between tags: entities decoded, its own line breaks only spaces.
fn push_text(out: &mut String, raw: &str) {
    out.push_str(&decode_entities(raw).replace(['\n', '\r', '\t'], " "));
}

/// The response's media type, lowercased, without its parameters.
fn media_type(headers: &[(String, String)]) -> String {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .unwrap_or_default()
}

fn bad_request(message: String) -> Outcome {
    Outcome::Failed {
        code: "bad_request".to_owned(),
        message,
    }
}

async fn fetch(url: &str, max: u64, ctx: &CallCtx) -> Outcome {
    let request = NetRequest {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: vec![
            ("user-agent".to_owned(), "Orrery-web/0.1".to_owned()),
            (
                "accept".to_owned(),
                "text/html, text/*;q=0.9, application/json;q=0.8, */*;q=0.1".to_owned(),
            ),
        ],
        body: None,
    };
    let response = match ctx.broker.fetch(request).await {
        Ok(r) => r,
        Err(BrokerError::Denied { rule, reason }) => {
            let (_, host) = origin_and_host(url);
            // Only the closed default gets the fix: a deny rule is meant.
            let reason = if reason.starts_with("no rule allows") {
                format!(
                    "{reason}: add `[permissions] allow = [\"net(domain: {host})\"]` to your \
                     config.toml to allow this host, or `ask = [\"net(domain: *)\"]` to be \
                     asked for each request"
                )
            } else {
                reason
            };
            return Outcome::Denied { rule, reason };
        }
        Err(e @ BrokerError::Cancelled { .. }) => return e.into_outcome(),
        Err(e) => {
            return Outcome::Failed {
                code: "fetch".to_owned(),
                message: format!("fetching `{url}` failed: {e}"),
            };
        }
    };
    let status = response.status;
    let header = |name: &str| {
        response
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    };
    // The broker follows a redirect only within the origin it checked.
    if (300..400).contains(&status) {
        if let Some(location) = header("location") {
            let to = resolve(url, &location);
            return Outcome::Ok {
                surface: Some(ctx.ui.text(format!("{url}: {status}, moved to {to}"))),
                value: Some(json!({
                    "url": url,
                    "status": status,
                    "location": to,
                    "note": "redirected to another origin: call web.fetch on `location` to follow it",
                })),
            };
        }
    }
    if status >= 400 {
        return Outcome::Failed {
            code: "http".to_owned(),
            message: format!("`{url}` answered {status}"),
        };
    }
    let kind = media_type(&response.headers);
    let body = &response.body;
    let size = body.len();
    let is_html = matches!(kind.as_str(), "text/html" | "application/xhtml+xml");
    let is_text = is_html
        || kind.starts_with("text/")
        || kind == "application/json"
        || kind.ends_with("+json")
        || (kind.is_empty() && !body.iter().take(1024).any(|&b| b == 0));
    if !is_text {
        return Outcome::Ok {
            surface: Some(
                ctx.ui
                    .text(format!("{url}: {kind}, {size} bytes, not text")),
            ),
            value: Some(json!({
                "url": url,
                "status": status,
                "content_type": kind,
                "bytes": size,
                "note": "not text, so no body is returned",
            })),
        };
    }
    let max = usize::try_from(max).unwrap_or(usize::MAX);
    // The host cuts at the call's output ceiling before this sees the body.
    let cut = size > max || size as u64 >= ctx.budget.output_bytes;
    let raw = String::from_utf8_lossy(&body[..size.min(max)]);
    let mut text = if is_html {
        html_to_text(&raw, url)
    } else {
        raw.into_owned()
    };
    if cut {
        text.push_str(&format!(
            "\n\n[cut: only the first {} bytes were read; max_bytes goes up to {MAX_BYTES}]",
            size.min(max)
        ));
    }
    let shown = if kind.is_empty() {
        "unknown type"
    } else {
        &kind
    };
    let note = if cut { ", cut" } else { "" };
    Outcome::Ok {
        surface: Some(
            ctx.ui
                .text(format!("{url}: {status}, {shown}, {size} bytes{note}")),
        ),
        value: Some(json!({
            "url": url,
            "status": status,
            "content_type": kind,
            "truncated": cut,
            "text": text,
        })),
    }
}

#[async_trait]
impl NativeExtension for WebTools {
    fn manifest(&self) -> &str {
        MANIFEST
    }

    fn tools(&self) -> Vec<ToolDef> {
        vec![
            ToolDef::new("fetch")
                .described(
                    "Fetch an http or https URL with GET and return the page as text: \
                     HTML without its markup, links kept as `text (url)`; other text \
                     and JSON as they are; anything else only its type and size.",
                )
                .with_schema(json!({
                    "type": "object",
                    "properties": {
                        "url": { "type": "string", "description": "The http or https URL." },
                        "max_bytes": {
                            "type": "integer",
                            "description": "How much of the body to read, at most 1048576. Defaults to 262144.",
                            "minimum": 1,
                        },
                    },
                    "required": ["url"],
                }))
                .requiring([Aspect::Net]),
        ]
    }

    async fn call(&self, tool: &str, input: Value, ctx: &CallCtx) -> Result<Outcome, HostError> {
        if tool != "fetch" {
            return Err(HostError::NoSuchTool {
                ext: ctx.ext.clone(),
                tool: tool.to_owned(),
            });
        }
        let Some(url) = input.get("url").and_then(Value::as_str) else {
            return Ok(bad_request("`fetch` needs a `url`".to_owned()));
        };
        let url = match checked_url(url) {
            Ok(u) => u,
            Err(message) => {
                return Ok(Outcome::Failed {
                    code: "unsupported_scheme".to_owned(),
                    message,
                });
            }
        };
        let max = input
            .get("max_bytes")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_MAX_BYTES)
            .clamp(1, MAX_BYTES);
        if ctx.is_cancelled() {
            return Ok(Outcome::Cancelled {
                reason: orrery_proto::CancelReason::User,
            });
        }
        Ok(fetch(url, max, ctx).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_styles_and_comments_are_dropped() {
        let html = "<html><head><title>T</title><style>p{color:red}</style>\
                    <SCRIPT type=x>alert('<b>')</SCRIPT></head>\
                    <body><!-- hidden --><p>Hello <b>world</b></p></body></html>";
        assert_eq!(html_to_text(html, "https://a.test/"), "T\nHello world");
    }

    #[test]
    fn links_are_kept_and_made_absolute() {
        let base = "https://a.test/docs/page?x=1";
        let html = r##"<p><a href="/guide">Guide</a>, <a class=x href='next.html'>Next</a>,
            <a href="https://b.test/">https://b.test/</a>, <a href="#top">Top</a>,
            <a data-href="no" href="//c.test/z">Z</a></p>"##;
        assert_eq!(
            html_to_text(html, base),
            "Guide (https://a.test/guide), Next (https://a.test/docs/next.html), \
             https://b.test/, Top, Z (https://c.test/z)"
        );
    }

    #[test]
    fn entities_are_decoded() {
        assert_eq!(
            decode_entities(
                "a &amp; b &lt;c&gt; &quot;d&quot; &apos;e&#39; &#x41;&#66;&nbsp;&copy; &"
            ),
            "a & b <c> \"d\" 'e' AB &copy; &"
        );
        assert_eq!(
            html_to_text("<a href=\"/q?a=1&amp;b=2\">Q</a>", "https://a.test"),
            "Q (https://a.test/q?a=1&b=2)"
        );
    }

    #[test]
    fn blocks_and_list_items_become_lines() {
        let html = "<ul><li>one</li><li>two</li></ul><div>three</div>\n\n\n<p>four</p>";
        assert_eq!(
            html_to_text(html, "https://a.test/"),
            "- one\n- two\nthree\nfour"
        );
    }

    #[test]
    fn only_http_and_https_are_accepted() {
        assert_eq!(checked_url(" HTTPS://a.test/x "), Ok("HTTPS://a.test/x"));
        assert!(checked_url("http://a.test").is_ok());
        for bad in [
            "file:///etc/passwd",
            "ftp://a.test/",
            "data:text/html,hi",
            "javascript:alert(1)",
            "a.test",
            "https://",
        ] {
            assert!(checked_url(bad).is_err(), "{bad}");
        }
    }
}
