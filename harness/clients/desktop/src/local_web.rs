//! `orrery.serveLocal { path }` (decision 0181): a file or a folder of this computer, served on loopback for a web
//! pane. One listener on `127.0.0.1`, a port the system picks, started at the first call and kept for the run. Each
//! opened root (a file's folder, or the folder itself) gets a 128-bit random token:
//! `http://127.0.0.1:<port>/<token>/<path under the root>`. Answers `{ url, address, root, dir }`: `address` is the
//! `file:///…` the bar shows, `root` the root's `file:///…/`.
//!
//! Read-only (GET and HEAD). Nothing outside the root is served: a `..` or a link out is a 403 page saying to open
//! the folder that holds both. Nothing hidden either: a file or folder whose name starts with `.` (`.git`, `.env`,
//! `.ssh`) is a 403, after links are followed. A folder is listed only when the folder itself was opened: a file opened
//! alone gets its own token, whose folders are never listed. Every answer says `Content-Security-Policy: connect-src
//! 'self'; form-action 'self'`, so a page cannot `fetch` or post what it reads to another site. An absolute `/x.css`
//! from a served page resolves inside its root (by its `Referer`). A token is never logged.
//!
//! Limits: a file is read whole into memory and sent at once, with no `Range` (a long video plays but may not seek);
//! the listing is the folder's entries only (no `index.html` instead, no sizes, no hidden ones); a token lives until
//! the app closes.

use parking_lot::Mutex;
use std::{
    collections::HashMap,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    body::Body,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::Response,
};
use orrery_app::host::Core;
use serde_json::{Value, json};

/// One opened root: its folder, and whether its folders are listed (only when the folder itself was opened).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Root {
    pub path: PathBuf,
    pub listed: bool,
}

/// The served roots by token.
pub type Roots = Mutex<HashMap<String, Root>>;

/// What every answer carries: a page reads its folder but cannot send it anywhere by `fetch`, XHR, a socket, a beacon
/// or a form.
///
/// shortcut: a page can still leak what it read in a link it navigates to or an image address, and read any
/// non-hidden file under its folder (a page opened from the home folder reads Documents); upgrade to a sandboxed
/// origin per page (`img-src`/`navigate-to` limits) if pages from untrusted sources become common.
pub const CSP: &str = "connect-src 'self'; form-action 'self'";

/// The served roots by token, and the listener's port once it is up.
#[derive(Clone, Default)]
pub struct Local {
    roots: Arc<Roots>,
    port: Arc<Mutex<Option<u16>>>,
}

/// Serves `orrery.serveLocal` to the pane copies whose extension lists `file` under `[requires] web` (the Browser
/// extension, decision 0184 §9); the listener starts at the first call.
pub fn serve(core: &Core) {
    let local = Local::default();
    let rt = core.rt.clone();
    orrery_app::window::pass::serve_local(Arc::new(move |call| {
        let (local, rt2) = (local.clone(), rt.clone());
        let path = call.data()["path"].as_str().unwrap_or("").to_owned();
        // The disk may be slow (a network drive): never on the caller's thread.
        rt.spawn_blocking(move || call.reply(local.open(&rt2, &path)));
    }));
}

impl Local {
    /// Opens `path` (absolute, `~/…` or `file:///…`): its root gets a token (the same one when already open).
    ///
    /// # Errors
    ///
    /// The path is not a full one, is missing or cannot be read, or the listener did not start: in words that say
    /// what to do.
    pub fn open(&self, rt: &tokio::runtime::Handle, path: &str) -> Result<Value, String> {
        let target = resolve(path)?;
        let dir = target.is_dir();
        let root = if dir {
            target.clone()
        } else {
            target
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| target.clone())
        };
        let port = self.start(rt)?;
        let token = {
            let mut roots = self.roots.lock();
            let want = Root {
                path: root.clone(),
                listed: dir,
            };
            match roots.iter().find(|(_, r)| **r == want) {
                Some((t, _)) => t.clone(),
                None => {
                    let t = token()?;
                    roots.insert(t.clone(), want);
                    t
                }
            }
        };
        let mut url = format!("http://127.0.0.1:{port}/{token}/");
        let rel = target.strip_prefix(&root).unwrap_or(Path::new(""));
        let segs: Vec<String> = rel
            .components()
            .map(|c| encode(&c.as_os_str().to_string_lossy()))
            .collect();
        url.push_str(&segs.join("/"));
        if dir && !segs.is_empty() {
            url.push('/');
        }
        Ok(
            json!({ "url": url, "address": address(&target, dir), "root": address(&root, true), "dir": dir }),
        )
    }

    /// The listener's port, started now when it is not yet.
    fn start(&self, rt: &tokio::runtime::Handle) -> Result<u16, String> {
        let mut port = self.port.lock();
        if let Some(p) = *port {
            return Ok(p);
        }
        let failed = |e: std::io::Error| {
            format!(
                "the app could not listen on 127.0.0.1 ({e}): close a program that holds many local ports, then try again"
            )
        };
        let std = std::net::TcpListener::bind("127.0.0.1:0").map_err(failed)?;
        std.set_nonblocking(true).map_err(failed)?;
        let p = std.local_addr().map_err(failed)?.port();
        let _in = rt.enter();
        let listener = tokio::net::TcpListener::from_std(std).map_err(failed)?;
        let app = Router::new()
            .fallback(handle)
            .with_state(self.roots.clone());
        rt.spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                orrery_app::log::warn("web", &format!("the local pages' listener stopped: {e}"));
            }
        });
        *port = Some(p);
        Ok(p)
    }
}

/// A 128-bit random token, as hex.
fn token() -> Result<String, String> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).map_err(|e| format!("no random token ({e}): try again"))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// What was typed, as a canonical path that exists and can be read.
fn resolve(typed: &str) -> Result<PathBuf, String> {
    let t = typed.trim();
    let path = if t.len() >= 5 && t[..5].eq_ignore_ascii_case("file:") {
        url::Url::parse(t)
            .ok()
            .and_then(|u| u.to_file_path().ok())
            .ok_or_else(|| {
                format!(
                    "{t} is not a file address of this computer: write it as file:///{}",
                    if cfg!(windows) {
                        "C:/folder/page.html"
                    } else {
                        "folder/page.html"
                    }
                )
            })?
    } else if t == "~" || t.starts_with("~/") || t.starts_with("~\\") {
        let home = <orrery_platform::Os as orrery_platform::Paths>::home()
            .ok_or("your home folder is not known: give the full path")?;
        home.join(t[1..].trim_start_matches(['/', '\\']))
    } else {
        PathBuf::from(t)
    };
    if t.is_empty() || !path.is_absolute() {
        return Err(format!(
            "{t:?} is not a full path: give it from the top ({}) or from your home (~/…)",
            if cfg!(windows) { "C:\\…" } else { "/…" }
        ));
    }
    let shown = path.display();
    let real = std::fs::canonicalize(&path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!(
            "{shown} does not exist: check the path, or open its folder to see what is there"
        ),
        _ => format!("{shown} cannot be read ({e}): check its permissions"),
    })?;
    let readable = if real.is_dir() {
        std::fs::read_dir(&real).map(drop)
    } else {
        std::fs::File::open(&real).map(drop)
    };
    readable.map_err(|e| format!("{shown} cannot be read ({e}): check its permissions"))?;
    Ok(real)
}

/// A canonical path without Windows' `\\?\` prefix, for the eye and for `file:` addresses.
fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

/// The `file:///…` address of a path; a folder's ends in `/`.
fn address(p: &Path, dir: bool) -> String {
    let p = plain(p);
    let u = if dir {
        url::Url::from_directory_path(&p)
    } else {
        url::Url::from_file_path(&p)
    };
    u.map(String::from)
        .unwrap_or_else(|()| format!("file:///{}", p.to_string_lossy().replace('\\', "/")))
}

/// One path segment, percent-encoded (all but unreserved characters).
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// A percent-encoded segment decoded (a broken escape is kept as it is).
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// An answer, before it is a response: what the tests read.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

fn page(status: u16, title: &str, body: &str) -> Reply {
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>{t}</title><style>:root{{color-scheme:light dark;font:14px/1.5 system-ui,sans-serif}}body{{margin:24px}}h1{{font-size:15px;font-weight:600;word-break:break-all}}ul{{list-style:none;padding:0}}li{{padding:2px 0}}a{{color:LinkText}}</style><h1>{t}</h1>{body}",
        t = escape(title)
    );
    Reply {
        status,
        headers: vec![("content-type", "text/html; charset=utf-8".to_owned())],
        body: html.into_bytes(),
    }
}

fn redirect(status: u16, to: String) -> Reply {
    Reply {
        status,
        headers: vec![("location", to)],
        body: Vec::new(),
    }
}

/// The type a file's extension names; plain bytes when it names none we know.
fn kind(p: &Path) -> &'static str {
    match p
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("txt" | "md") => "text/plain; charset=utf-8",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        Some("pdf") => "application/pdf",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

/// The answer to `method path` (path still percent-encoded), with the page that asked (`referer`) when one did.
pub fn respond(roots: &Roots, method: &Method, path: &str, referer: Option<&str>) -> Reply {
    if method != Method::GET && method != Method::HEAD {
        let mut r = page(
            405,
            "Only reading",
            "<p>A page from the disk is read only here.</p>",
        );
        r.headers.push(("allow", "GET, HEAD".to_owned()));
        return r;
    }
    let rest = path.trim_start_matches('/');
    let (token, under) = rest
        .split_once('/')
        .map_or((rest, None), |(t, u)| (t, Some(u)));
    let root = roots.lock().get(token).cloned();
    let (Some(root), Some(under)) = (root.clone(), under) else {
        if root.is_some() {
            return redirect(301, format!("/{rest}/"));
        }
        // `/x.css` from a served page: inside that page's root.
        let from = referer
            .and_then(|r| r.split_once("://"))
            .and_then(|(_, r)| r.split_once('/'))
            .and_then(|(_, p)| p.split_once('/'))
            .map(|(t, _)| t);
        if let Some(t) = from.filter(|t| roots.lock().contains_key(*t)) {
            return redirect(307, format!("/{t}/{rest}"));
        }
        return page(
            404,
            "Nothing is open at this address",
            "<p>Open the file or folder again in the web pane.</p>",
        );
    };
    let Root { path: root, listed } = root;
    let segs: Vec<String> = under
        .split('/')
        .filter(|s| !s.is_empty())
        .map(decode)
        .collect();
    let refused = || {
        page(
            403,
            "Outside the folder opened here",
            "<p>This page is outside the folder opened here. Open the folder that holds both in the web pane.</p>",
        )
    };
    if segs.iter().any(|s| s == ".." || s.contains(['/', '\\'])) {
        return refused();
    }
    let hidden = || {
        page(
            403,
            "Hidden files are not served",
            "<p>A file or folder whose name starts with a dot (.git, .env, .ssh) is not served to a page. Open that file itself in the web pane to see it.</p>",
        )
    };
    if segs.iter().any(|s| s.starts_with('.')) {
        return hidden();
    }
    let wanted = segs.iter().fold(root.clone(), |p, s| p.join(s));
    if wanted
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return refused();
    }
    let real = match std::fs::canonicalize(&wanted) {
        Ok(r) => r,
        Err(_) => {
            return page(
                404,
                "Not found",
                &format!(
                    "<p>{} does not exist.</p>",
                    escape(&plain(&wanted).display().to_string())
                ),
            );
        }
    };
    let Ok(inside) = real.strip_prefix(&root) else {
        return refused();
    };
    // A link inside the folder to a hidden one in it.
    if inside
        .components()
        .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return hidden();
    }
    if real.is_dir() {
        if !listed {
            return page(
                403,
                "Folders are not listed here",
                "<p>This page was opened alone, so its folders are not listed. Open the folder itself in the web pane to browse it.</p>",
            );
        }
        if !under.is_empty() && !under.ends_with('/') {
            return redirect(301, format!("{path}/"));
        }
        return listing(&real);
    }
    match std::fs::read(&real) {
        Ok(body) => Reply {
            status: 200,
            headers: vec![("content-type", kind(&real).to_owned())],
            body,
        },
        Err(e) => page(
            403,
            "Cannot be read",
            &format!(
                "<p>{} cannot be read ({}): check its permissions.</p>",
                escape(&plain(&real).display().to_string()),
                escape(&e.to_string())
            ),
        ),
    }
}

/// A folder's page: its folders, then its files, by name, each a relative link.
fn listing(dir: &Path) -> Reply {
    let mut entries: Vec<(bool, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            (
                !e.path().is_dir(),
                e.file_name().to_string_lossy().into_owned(),
            )
        })
        .filter(|(_, name)| !name.starts_with('.'))
        .collect();
    entries.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase()))
            .then_with(|| a.1.cmp(&b.1))
    });
    let items: String = entries
        .iter()
        .map(|(file, name)| {
            let slash = if *file { "" } else { "/" };
            format!(
                "<li><a href=\"./{}{slash}\">{}{slash}</a></li>",
                encode(name),
                escape(name)
            )
        })
        .collect();
    let body = if items.is_empty() {
        "<p>This folder is empty.</p>".to_owned()
    } else {
        format!("<ul>{items}</ul>")
    };
    page(200, &address(dir, true), &body)
}

async fn handle(
    State(roots): State<Arc<Roots>>,
    method: Method,
    headers: HeaderMap,
    uri: Uri,
) -> Response {
    let referer = headers
        .get(header::REFERER)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let path = uri.path().to_owned();
    let reply =
        tokio::task::spawn_blocking(move || respond(&roots, &method, &path, referer.as_deref()))
            .await
            .unwrap_or_else(|_| {
                page(
                    500,
                    "The app failed to read this page",
                    "<p>Reload to try again.</p>",
                )
            });
    let mut r = Response::builder()
        .status(StatusCode::from_u16(reply.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR));
    for (k, v) in reply.headers {
        r = r.header(k, v);
    }
    r.header(header::CACHE_CONTROL, "no-store")
        .header(header::CONTENT_SECURITY_POLICY, CSP)
        .body(Body::from(reply.body))
        .expect("a response")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn site() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("orrery-local-web-{}", token().unwrap()));
        std::fs::create_dir_all(dir.join("site/b dir")).unwrap();
        std::fs::create_dir_all(dir.join("site/A")).unwrap();
        std::fs::write(dir.join("site/index.html"), "<h1>hi</h1>").unwrap();
        std::fs::write(dir.join("site/a.css"), "x{}").unwrap();
        std::fs::write(dir.join("secret.txt"), "no").unwrap();
        std::fs::canonicalize(dir).unwrap()
    }
    fn token_of(url: &str) -> String {
        url.split('/').nth(3).unwrap().to_owned()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_file_is_served_with_its_type_over_the_listener() {
        let dir = site();
        let local = Local::default();
        let rt = tokio::runtime::Handle::current();
        let file = dir.join("site/index.html");
        let opened = tokio::task::spawn_blocking({
            let (l, f) = (local.clone(), file.clone());
            move || l.open(&rt, &f.to_string_lossy()).unwrap()
        })
        .await
        .unwrap();
        assert_eq!(opened["dir"], false);
        assert_eq!(opened["address"], address(&file, false));
        let url = opened["url"].as_str().unwrap();
        assert!(
            url.starts_with("http://127.0.0.1:") && url.ends_with("/index.html"),
            "{url}"
        );
        let (hostport, path) = url["http://".len()..].split_once('/').unwrap();
        let mut s = tokio::net::TcpStream::connect(hostport).await.unwrap();
        s.write_all(
            format!("GET /{path} HTTP/1.1\r\nHost: {hostport}\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .await
        .unwrap();
        let mut got = String::new();
        s.read_to_string(&mut got).await.unwrap();
        let low = got.to_ascii_lowercase();
        assert!(got.starts_with("HTTP/1.1 200"), "{got}");
        assert!(
            low.contains("content-type: text/html") && low.contains("cache-control: no-store"),
            "{got}"
        );
        assert!(
            low.contains("content-security-policy: connect-src 'self'; form-action 'self'"),
            "a page cannot upload what it reads: {got}"
        );
        assert!(got.ends_with("<h1>hi</h1>"), "{got}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_same_root_reuses_its_token_and_file_and_home_forms_resolve() {
        let dir = site();
        let local = Local::default();
        let rt = tokio::runtime::Handle::current();
        let l = local.clone();
        let d = dir.clone();
        let (a, b, c) = tokio::task::spawn_blocking(move || {
            let a = l
                .open(&rt, &d.join("site/index.html").to_string_lossy())
                .unwrap();
            let by_url = url::Url::from_file_path(plain(&d.join("site/a.css")))
                .unwrap()
                .to_string();
            let b = l.open(&rt, &by_url).unwrap();
            let c = l.open(&rt, &d.join("site").to_string_lossy()).unwrap();
            (a, b, c)
        })
        .await
        .unwrap();
        assert_eq!(
            token_of(a["url"].as_str().unwrap()),
            token_of(b["url"].as_str().unwrap()),
            "a file: address of the same folder"
        );
        assert_ne!(
            token_of(a["url"].as_str().unwrap()),
            token_of(c["url"].as_str().unwrap()),
            "the folder itself is listed: a token of its own"
        );
        assert_eq!(c["dir"], true);
        assert!(c["url"].as_str().unwrap().ends_with('/'));
        assert_eq!(a["root"], c["address"]);
        // `~` is the home folder.
        let home = <orrery_platform::Os as orrery_platform::Paths>::home().unwrap();
        assert_eq!(resolve("~").unwrap(), std::fs::canonicalize(home).unwrap());
        assert!(
            resolve("relative/x.html")
                .unwrap_err()
                .contains("not a full path")
        );
        assert!(
            resolve(&dir.join("gone.html").to_string_lossy())
                .unwrap_err()
                .contains("does not exist")
        );
    }

    fn served(root: &Path) -> (Roots, String) {
        served_as(root, true)
    }

    fn served_as(root: &Path, listed: bool) -> (Roots, String) {
        let roots = Mutex::new(HashMap::from([(
            "t0".to_owned(),
            Root {
                path: root.to_path_buf(),
                listed,
            },
        )]));
        (roots, "t0".to_owned())
    }

    #[test]
    fn a_file_opened_alone_lists_nothing_and_nothing_hidden_is_served() {
        let dir = site();
        let site = dir.join("site");
        std::fs::create_dir_all(site.join(".git")).unwrap();
        std::fs::write(site.join(".git/config"), "url = secret").unwrap();
        std::fs::write(site.join(".env"), "KEY=secret").unwrap();
        let (roots, t) = served_as(&site, false);
        for p in [format!("/{t}/"), format!("/{t}/A/")] {
            let r = respond(&roots, &Method::GET, &p, None);
            assert_eq!(r.status, 403, "{p}");
            assert!(
                String::from_utf8(r.body)
                    .unwrap()
                    .contains("Open the folder itself"),
                "{p}"
            );
        }
        assert_eq!(
            respond(&roots, &Method::GET, &format!("/{t}/a.css"), None).status,
            200,
            "its folder's files still load"
        );
        let (listed, t) = served(&site);
        for roots in [&roots, &listed] {
            for p in [
                format!("/{t}/.env"),
                format!("/{t}/.git/config"),
                format!("/{t}/%2egit/config"),
            ] {
                let r = respond(roots, &Method::GET, &p, None);
                assert_eq!(r.status, 403, "{p}");
                assert!(
                    String::from_utf8(r.body)
                        .unwrap()
                        .contains("starts with a dot"),
                    "{p}"
                );
            }
        }
        let html = String::from_utf8(respond(&listed, &Method::GET, &format!("/{t}/"), None).body)
            .unwrap();
        assert!(
            !html.contains(".git") && !html.contains(".env") && html.contains("index.html"),
            "{html}"
        );
        // A link inside the folder to a hidden one: refused once followed.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(site.join(".git"), site.join("cfg")).unwrap();
            assert_eq!(
                respond(&listed, &Method::GET, &format!("/{t}/cfg/config"), None).status,
                403
            );
        }
    }

    #[test]
    fn a_folder_lists_folders_then_files_by_name() {
        let dir = site();
        let (roots, t) = served(&dir.join("site"));
        let r = respond(&roots, &Method::GET, &format!("/{t}/"), None);
        let html = String::from_utf8(r.body).unwrap();
        let at = |s: &str| html.find(s).unwrap_or_else(|| panic!("{s} in {html}"));
        assert!(
            at("./A/") < at("./b%20dir/")
                && at("./b%20dir/") < at("./a.css")
                && at("./a.css") < at("./index.html")
        );
        assert!(
            html.contains(&escape(&address(&dir.join("site"), true))),
            "the title is its address"
        );
        assert_eq!(
            respond(&roots, &Method::GET, &format!("/{t}/A"), None).status,
            301,
            "a folder without its slash"
        );
    }

    #[test]
    fn nothing_outside_the_root_and_unknown_tokens_are_not_found() {
        let dir = site();
        let (roots, t) = served(&dir.join("site"));
        for p in [
            format!("/{t}/../secret.txt"),
            format!("/{t}/%2e%2e/secret.txt"),
            format!("/{t}/A/%2e%2e%2f%2e%2e%2fsecret.txt"),
        ] {
            let r = respond(&roots, &Method::GET, &p, None);
            assert_eq!(r.status, 403, "{p}");
            assert!(
                String::from_utf8(r.body)
                    .unwrap()
                    .contains("Open the folder that holds both")
            );
        }
        assert_eq!(
            respond(&roots, &Method::GET, "/nope/index.html", None).status,
            404
        );
        assert_eq!(
            respond(&roots, &Method::GET, &format!("/{t}/gone.html"), None).status,
            404
        );
        assert_eq!(
            respond(&roots, &Method::POST, &format!("/{t}/index.html"), None).status,
            405
        );
        let css = respond(&roots, &Method::GET, &format!("/{t}/a.css"), None);
        assert_eq!(
            (css.status, css.headers[0].1.as_str()),
            (200, "text/css; charset=utf-8")
        );
        // `/a.css` from a served page: inside its root.
        let r = respond(
            &roots,
            &Method::GET,
            "/a.css",
            Some(&format!("http://127.0.0.1:1/{t}/index.html")),
        );
        assert_eq!((r.status, r.headers[0].1.as_str()), (307, "/t0/a.css"));
    }
}
