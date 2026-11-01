//! Decisions 0065 and 0097 through the built binary: `orrery install
//! <bare-name>` fetching a signed index, or an unsigned `extensions.json`
//! list, over HTTP.
//!
//! **No network.** A local HTTP server on 127.0.0.1 plays the index host and
//! the npm registry (`ORRERY_NPM_REGISTRY`).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::{Arc, Mutex};

use orrery_registry::index::{Entry, EntrySource, Revoked};
use orrery_registry::verify::signing::SigningKey;

type Routes = Arc<Mutex<HashMap<String, (Vec<u8>, Option<String>)>>>;

/// The shipped extensions folder, next to this test binary (`orrery` finds none beside itself).
fn shipped() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_BIN_EXE_orrery")).with_file_name("extensions")
}

/// A one-request-per-connection HTTP/1.1 server. Answers 304 on a matching
/// `If-None-Match`, 404 for anything it does not hold. Lives as long as the
/// test process.
fn serve() -> (String, Routes) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let base = format!("http://{}", listener.local_addr().expect("an address"));
    let routes: Routes = Arc::default();
    let table = Arc::clone(&routes);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream.try_clone().expect("a stream"));
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            let mut etag = None;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = header.split_once(':')
                    && k.eq_ignore_ascii_case("if-none-match")
                {
                    etag = Some(v.trim().to_owned());
                }
            }
            let found = table.lock().expect("routes").get(&path).cloned();
            let mut out = stream;
            let (status, body, tag) = match found {
                Some((_, Some(tag))) if etag.as_deref() == Some(tag.as_str()) => {
                    ("304 Not Modified", Vec::new(), Some(tag))
                }
                Some((body, tag)) => ("200 OK", body, tag),
                None => ("404 Not Found", b"not here".to_vec(), None),
            };
            let tag = tag.map(|t| format!("ETag: {t}\r\n")).unwrap_or_default();
            let _ = write!(
                out,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{tag}Connection: close\r\n\r\n",
                body.len()
            );
            let _ = out.write_all(&body);
            let _ = out.flush();
            let _ = reader.read(&mut [0u8; 1]);
        }
    });
    (base, routes)
}

fn route(routes: &Routes, path: &str, body: impl Into<Vec<u8>>, etag: Option<&str>) {
    routes
        .lock()
        .expect("routes")
        .insert(path.to_owned(), (body.into(), etag.map(ToOwned::to_owned)));
}

/// A gzipped tar of a directory under `package/`, the shape npm serves.
/// Stored deflate blocks: no encoder needed, and a valid gzip all the same.
fn tgz_of(dir: &Path) -> Vec<u8> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).expect("a readable tree") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).expect("inside").to_string_lossy();
                out.push((rel.replace('\\', "/"), std::fs::read(&path).expect("bytes")));
            }
        }
    }
    let mut files = Vec::new();
    walk(dir, dir, &mut files);
    let mut tar = Vec::new();
    for (name, data) in files {
        let name = format!("package/{name}");
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name.as_bytes());
        h[100..107].copy_from_slice(b"0000644");
        h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
        h[156] = b'0';
        h[257..262].copy_from_slice(b"ustar");
        tar.extend_from_slice(&h);
        tar.extend_from_slice(&data);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.extend_from_slice(&[0u8; 1024]);
    let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    let chunks: Vec<&[u8]> = tar.chunks(65_535).collect();
    for (i, chunk) in chunks.iter().enumerate() {
        gz.push(u8::from(i + 1 == chunks.len()));
        let len = u16::try_from(chunk.len()).expect("a stored block");
        gz.extend_from_slice(&len.to_le_bytes());
        gz.extend_from_slice(&(!len).to_le_bytes());
        gz.extend_from_slice(chunk);
    }
    gz.extend_from_slice(&[0u8; 8]);
    gz
}

fn orrery(home: &Path, work: &Path, npm: &str, argv: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .env("ORRERY_SHIPPED_DIR", shipped())
        .args(argv)
        .current_dir(work)
        .env("COLUMNS", "100")
        .env("NO_COLOR", "1")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("ORRERY_NPM_REGISTRY", npm)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

fn say(out: &Output) -> String {
    format!(
        "exit {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn package(root: &Path, dir: &str, id: &str, version: &str) -> PathBuf {
    let dir = root.join(dir);
    std::fs::create_dir_all(dir.join("src")).expect("the package");
    std::fs::write(
        dir.join("orrery.toml"),
        format!(
            "api = \"orrery-ext/1\"\nruntime = \"native\"\n\n[extension]\nid = \"{id}\"\n\
             version = \"{version}\"\n\n[provides]\ntools = [\"graph\"]\n\n\
             [requires]\nread = [\"./**\"]\n"
        ),
    )
    .expect("the manifest");
    std::fs::write(dir.join("src/lib.rs"), "// an extension\n").expect("a file");
    dir
}

/// The signing key, its public half in the user's config, the index and its
/// npm artifact on the server.
struct Registry {
    base: String,
    routes: Routes,
    key: SigningKey,
}

impl Registry {
    fn new(home: &Path) -> Self {
        let (base, routes) = serve();
        let key = SigningKey::from_seed("managed", &[7u8; 32]).expect("a key");
        let user = home.join(".orrery");
        std::fs::create_dir_all(&user).expect("the user layer");
        std::fs::create_dir_all(home.join("ProgramData")).expect("ProgramData");
        std::fs::write(
            user.join("config.toml"),
            format!(
                "[registry]\nindex = \"{base}/index.toml\"\nkey = \"{}\"\n",
                key.public_hex()
            ),
        )
        .expect("config.toml");
        Self { base, routes, key }
    }

    /// Serve `pkg` as npm `name@version`, and an index pinning it.
    fn publish(&self, pkg: &Path, name: &str, id: &str, version: &str, revoked: Vec<Revoked>) {
        route(
            &self.routes,
            &format!("/{name}/{version}"),
            format!(
                r#"{{"dist":{{"tarball":"{}/{name}-{version}.tgz"}}}}"#,
                self.base
            ),
            None,
        );
        route(
            &self.routes,
            &format!("/{name}-{version}.tgz"),
            tgz_of(pkg),
            None,
        );
        let mut index =
            orrery_registry::new_index("2026-01-01T00:00:00Z", "2099-01-01T00:00:00Z").unwrap();
        index.extensions.push(Entry {
            id: id.to_owned(),
            version: version.parse().unwrap(),
            source: EntrySource::npm(name),
            sha256: orrery_registry::tree_sha256(pkg).unwrap(),
            sig: String::new(),
            requires: vec!["read(./**)".to_owned()],
            author: Some("kouji-dev".to_owned()),
        });
        index.revoked = revoked;
        let signed = orrery_registry::sign_index(&mut index, &self.key).unwrap();
        route(&self.routes, "/index.toml", signed.text, Some("\"v1\""));
        route(&self.routes, "/index.toml.sig", signed.signature, None);
    }
}

/// A bare name installs from the fetched, signed index and the npm artifact it
/// pins; a revoked version is refused at install **and** at load; the fetch is
/// in the audit stream.
#[test]
fn a_bare_name_installs_through_the_fetched_index_and_a_revoked_version_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let registry = Registry::new(home.path());
    let pkg = package(work.path(), "pkg", "buildgraph", "1.2.0");
    registry.publish(
        &pkg,
        "orrery-ext-buildgraph",
        "buildgraph",
        "1.2.0",
        vec![Revoked {
            id: "buildgraph".to_owned(),
            version: "1.1.0".parse().unwrap(),
            reason: "leaked tokens to a third party".to_owned(),
        }],
    );
    let npm = registry.base.clone();

    let out = orrery(
        home.path(),
        work.path(),
        &npm,
        &["install", "buildgraph@1.2.0", "--yes"],
    );
    assert!(out.status.success(), "{}", say(&out));
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("pinned by key managed"),
        "verified by the index key: {}",
        say(&out)
    );
    assert!(
        home.path()
            .join(".orrery/extensions/buildgraph/orrery.toml")
            .is_file()
    );

    let audit = std::fs::read_to_string(home.path().join(".orrery/audit/install.jsonl"))
        .expect("the install audit stream");
    assert!(
        audit.contains("registry.fetch"),
        "the fetch is recorded: {audit}"
    );

    // Install time: revoked, with the index's reason.
    let out = orrery(
        home.path(),
        work.path(),
        &npm,
        &["install", "buildgraph@1.1.0"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", say(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("revoked") && stderr.contains("leaked tokens"),
        "{stderr}"
    );

    // Load time: a 1.1.0 already on disk is refused, naming the reason.
    let old = package(work.path(), "old", "buildgraph", "1.1.0");
    let out = orrery(
        home.path(),
        work.path(),
        &npm,
        &["install", &old.display().to_string(), "--yes", "--force"],
    );
    assert!(out.status.success(), "{}", say(&out));
    let out = orrery(home.path(), work.path(), &npm, &["ext", "list"]);
    let listed = String::from_utf8_lossy(&out.stdout);
    assert!(
        listed.contains("revoked") && listed.contains("leaked tokens"),
        "the load path refuses it and says why: {}",
        say(&out)
    );
}

/// A signature that does not cover the bytes served: refused before anything
/// is read, exit 4, nothing installed.
#[test]
fn a_tampered_index_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let registry = Registry::new(home.path());
    let pkg = package(work.path(), "pkg", "buildgraph", "1.2.0");
    registry.publish(
        &pkg,
        "orrery-ext-buildgraph",
        "buildgraph",
        "1.2.0",
        Vec::new(),
    );
    let text = registry.routes.lock().unwrap()["/index.toml"].0.clone();
    let tampered = String::from_utf8(text)
        .unwrap()
        .replace("2099-01-01", "2199-01-01");
    route(&registry.routes, "/index.toml", tampered, Some("\"v2\""));

    let npm = registry.base.clone();
    let out = orrery(
        home.path(),
        work.path(),
        &npm,
        &["install", "buildgraph@1.2.0", "--yes"],
    );
    assert_eq!(out.status.code(), Some(4), "{}", say(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("signature does not verify"),
        "{}",
        say(&out)
    );
    assert!(!home.path().join(".orrery/extensions/buildgraph").exists());
}

/// Decision 0097: a bare name looked up in an unsigned `extensions.json` list
/// installs from the source its entry names, unpinned, and the fetch is
/// audited; an unlisted name says which list it looked in.
#[test]
fn a_bare_name_resolves_through_the_unsigned_list() {
    let home = tempfile::tempdir().unwrap();
    let work = tempfile::tempdir().unwrap();
    let registry = Registry::new(home.path());
    let pkg = package(work.path(), "pkg", "buildgraph", "1.2.0");
    // Serves the npm metadata and tarball; the signed index it also serves is unused.
    registry.publish(
        &pkg,
        "orrery-ext-buildgraph",
        "buildgraph",
        "1.2.0",
        Vec::new(),
    );
    route(
        &registry.routes,
        "/extensions.json",
        r#"{"schema":1,"extensions":[{"id":"buildgraph","name":"Buildgraph","description":"The build graph.","author":"kouji-dev","source":"npm:orrery-ext-buildgraph","repository":"https://github.com/kouji-dev/buildgraph","version":"1.2.0","keywords":["build"],"capabilities":["read"]}]}"#,
        Some("\"l1\""),
    );
    std::fs::write(
        home.path().join(".orrery/config.toml"),
        format!(
            "[registry]
index = \"{}/extensions.json\"
",
            registry.base
        ),
    )
    .unwrap();
    let npm = registry.base.clone();

    let out = orrery(
        home.path(),
        work.path(),
        &npm,
        &["install", "buildgraph", "--yes"],
    );
    assert!(out.status.success(), "{}", say(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("is listed as") && stdout.contains("npm:orrery-ext-buildgraph@1.2.0"),
        "{}",
        say(&out)
    );
    assert!(
        home.path()
            .join(".orrery/extensions/buildgraph/orrery.toml")
            .is_file()
    );
    let audit = std::fs::read_to_string(home.path().join(".orrery/audit/install.jsonl"))
        .expect("the install audit stream");
    assert!(
        audit.contains("registry.fetch"),
        "the fetch is recorded: {audit}"
    );

    let out = orrery(
        home.path(),
        work.path(),
        &npm,
        &["install", "nothere", "--yes"],
    );
    assert_eq!(out.status.code(), Some(2), "{}", say(&out));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("nothere") && stderr.contains("extensions.json"),
        "{stderr}"
    );
}
