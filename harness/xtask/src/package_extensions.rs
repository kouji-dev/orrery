//! `cargo xtask package-extensions` (plan 46 step 3, decision 0104 §1, §3, §4).
//!
//! Packs what `cargo xtask dev-extensions --shipped --profile release --target <T>
//! --package orrery-relay` already built into the release's assets, written to
//! `--out`:
//!
//! - `orrery-<v>-<target>.tar.gz` (`.zip` on Windows): the `orrery` binary only;
//! - one zip per staged extension in `<target dir>/<T>/release/extensions/<id>/`,
//!   named by [`ZipName`] (`git-0.2.1-x86_64-pc-windows-msvc-rust.zip`), holding
//!   its `orrery.toml` and program at the root;
//! - `relay-<v>-<target>-rust.zip`: `orrery-relay` with
//!   `harness/core/crates/orrery-relay/orrery.toml` (`hidden = true`).
//!
//! Each manifest packed gets `[extension] version` set to the release's: a
//! built-in is only ever the version of the `orrery` it ships with (0098 §2), and
//! an install refuses a zip whose manifest disagrees with its name (0104 §8).
//! `SHA256SUMS` is written once over every target's assets, by
//! `harness/install/make-manifest.mjs` in the release's publish job.
//!
//! # Limits
//!
//! - Nothing is built here: a missing stage fails, naming the build to run.
//! - The language comes from the manifest's one `[lang.<name>]` table, else from
//!   its `runtime` (`process` → `rust`: true of Orrery's own, not of any process).
//! - Deterministic: sorted entries; zip times fixed at 1980-01-01; tar mtimes are
//!   `SOURCE_DATE_EPOCH` (else 0), owner root, gzip with no name or time. No zip64:
//!   a file over 4 GiB is refused.

use std::io::Write;
use std::path::{Path, PathBuf};

use flate2::Compression;
use flate2::GzBuilder;
use flate2::write::DeflateEncoder;
use orrery_registry::Version;
use orrery_registry::zipname::{ZipName, is_compiled};
use toml_edit::{DocumentMut, Item, value};

use crate::dev_extensions::rewrite_manifest;

/// What `package-extensions` was asked to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// The release's version (`0.2.1`).
    pub version: String,
    /// The target triple the stage was built for.
    pub target: String,
    /// Where the assets are written.
    pub out: PathBuf,
    /// Print the names; write nothing.
    pub dry_run: bool,
}

/// One release asset: its file name and what goes inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// The file name (`git-0.2.1-x86_64-pc-windows-msvc-rust.zip`).
    pub name: String,
    /// Its entries, in the order written.
    pub entries: Vec<Entry>,
}

/// One file inside an asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its path inside the archive (`/`-separated).
    pub path: String,
    /// Its bytes, or the file they are read from at write time.
    pub body: Body,
    /// Mode 0755 rather than 0644.
    pub executable: bool,
}

/// An entry's contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// Written as given (a rewritten manifest).
    Bytes(Vec<u8>),
    /// Copied from this file (a built program).
    File(PathBuf),
}

/// Plan and (unless `dry_run`) write every asset. Returns the names.
///
/// # Errors
///
/// A missing stage or binary, a manifest that does not say its id or language, or
/// a file that cannot be read or written; each says what to do.
pub fn run(root: &Path, options: &Options) -> Result<Vec<String>, String> {
    let metadata = crate::dev_extensions::cargo_metadata(root)?;
    let target_dir = PathBuf::from(
        metadata["target_directory"]
            .as_str()
            .ok_or("cargo metadata named no target_directory")?,
    );
    let release = target_dir.join(&options.target).join("release");
    let relay = root.join("harness/core/crates/orrery-relay/orrery.toml");
    let assets = plan(&release, &relay, &options.version, &options.target)?;
    let names = assets.iter().map(|a| a.name.clone()).collect();
    if options.dry_run {
        for asset in &assets {
            let paths: Vec<&str> = asset.entries.iter().map(|e| e.path.as_str()).collect();
            println!(
                "package-extensions: would write {} ({})",
                asset.name,
                paths.join(", ")
            );
        }
        return Ok(names);
    }
    let mtime = std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    std::fs::create_dir_all(&options.out)
        .map_err(|e| format!("could not create {}: {e}", options.out.display()))?;
    for asset in &assets {
        let bytes = write(asset, mtime)?;
        let path = options.out.join(&asset.name);
        std::fs::write(&path, &bytes)
            .map_err(|e| format!("could not write {}: {e}", path.display()))?;
        println!(
            "package-extensions: wrote {} ({} bytes)",
            path.display(),
            bytes.len()
        );
    }
    Ok(names)
}

/// Every asset for one target, from `release` (`<target dir>/<T>/release`).
///
/// # Errors
///
/// See [`run`].
pub fn plan(
    release: &Path,
    relay_manifest: &Path,
    version: &str,
    target: &str,
) -> Result<Vec<Asset>, String> {
    let version = Version::parse(version)
        .map_err(|e| format!("--version `{version}` is not a semver (e.g. 0.2.1): {e}"))?;
    let windows = target.contains("windows");
    let exe = if windows { ".exe" } else { "" };
    let build = format!(
        "build first: cargo xtask dev-extensions --shipped --no-install --profile release --target {target} --package orrery-relay"
    );
    let need = |path: PathBuf| {
        if path.exists() {
            Ok(path)
        } else {
            Err(format!("no {}; {build}", path.display()))
        }
    };

    let orrery = need(release.join(format!("orrery{exe}")))?;
    let mut assets = vec![Asset {
        name: format!(
            "orrery-{version}-{target}.{}",
            if windows { "zip" } else { "tar.gz" }
        ),
        entries: vec![Entry {
            path: format!("orrery{exe}"),
            body: Body::File(orrery),
            executable: true,
        }],
    }];
    // The ADE (`orrery --ade`, decision 0152) rides in the same archive, beside
    // `orrery`, where `orrery --ade` looks for it. Built only where the release
    // builds it (Windows today): absent elsewhere, the archive is unchanged.
    let app = release.join(format!("orrery-app{exe}"));
    if app.exists() {
        assets[0].entries.push(Entry {
            path: format!("orrery-app{exe}"),
            body: Body::File(app),
            executable: true,
        });
    }

    let stage = need(release.join("extensions"))?;
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&stage)
        .map_err(|e| format!("could not read {}: {e}", stage.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for dir in &dirs {
        let manifest = std::fs::read_to_string(dir.join("orrery.toml"))
            .map_err(|e| format!("{}: no readable orrery.toml: {e}", dir.display()))?;
        let mut files = Vec::new();
        collect(dir, dir, &mut files)?;
        assets.push(extension(&manifest, files, &version, target, dir)?);
    }

    let relay_exe = format!("orrery-relay{exe}");
    let relay_bin = need(release.join(&relay_exe))?;
    let text = std::fs::read_to_string(relay_manifest)
        .map_err(|e| format!("could not read {}: {e}", relay_manifest.display()))?;
    let text = rewrite_manifest(&text, &relay_exe)
        .map_err(|e| format!("{}: {e}", relay_manifest.display()))?;
    assets.push(extension(
        &text,
        vec![(relay_exe, relay_bin)],
        &version,
        target,
        relay_manifest,
    )?);
    Ok(assets)
}

/// Every file under `dir` but `orrery.toml`, as (archive path, file), sorted.
fn collect(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("could not read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            collect(base, &path, out)?;
            continue;
        }
        let rel = path.strip_prefix(base).unwrap_or(&path);
        let rel: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        let rel = rel.join("/");
        if rel != "orrery.toml" {
            out.push((rel, path));
        }
    }
    Ok(())
}

/// One extension's zip: its manifest (version stamped) and its files.
fn extension(
    manifest: &str,
    files: Vec<(String, PathBuf)>,
    version: &Version,
    target: &str,
    from: &Path,
) -> Result<Asset, String> {
    let at = || from.display().to_string();
    let mut doc: DocumentMut = manifest
        .parse()
        .map_err(|e| format!("{}: orrery.toml does not parse: {e}", at()))?;
    let table = doc
        .get_mut("extension")
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("{}: orrery.toml has no `[extension]` table", at()))?;
    // A client names itself with `name` (the folder it installs into).
    let id = table
        .get("id")
        .or_else(|| table.get("name"))
        .and_then(Item::as_str)
        .ok_or_else(|| format!("{}: orrery.toml has no `[extension] id`", at()))?
        .to_owned();
    table.insert("version", value(version.to_string()));
    let lang = lang_of(&doc).map_err(|e| format!("{}: {e}", at()))?;
    let name = ZipName {
        id,
        version: version.clone(),
        target: is_compiled(&lang).then(|| target.to_owned()),
        lang,
    };
    let file = name.to_string();
    // The name must read back as written, or no install could check it.
    if ZipName::parse(&file).as_ref() != Ok(&name) {
        return Err(format!(
            "{}: `{file}` does not read back as id `{}`; an id is words in a-z0-9_ joined by `-`, none of them a version",
            at(),
            name.id
        ));
    }
    let mut entries = vec![Entry {
        path: "orrery.toml".to_owned(),
        body: Body::Bytes(doc.to_string().into_bytes()),
        executable: false,
    }];
    // A staged folder is its manifest and its program: everything else is the program.
    entries.extend(files.into_iter().map(|(path, file)| Entry {
        path,
        body: Body::File(file),
        executable: true,
    }));
    Ok(Asset {
        name: file,
        entries,
    })
}

/// The manifest's one `[lang.<name>]`, else its `runtime` mapped to a language.
fn lang_of(doc: &DocumentMut) -> Result<String, String> {
    if let Some(langs) = doc.get("lang").and_then(Item::as_table_like) {
        let keys: Vec<&str> = langs.iter().map(|(k, _)| k).collect();
        return match keys.as_slice() {
            [one] => Ok((*one).to_owned()),
            _ => Err(format!(
                "`[lang.*]` names {keys:?}; a release zip carries exactly one language"
            )),
        };
    }
    let runtime = doc
        .get("runtime")
        .or_else(|| doc.get("extension").and_then(|e| e.get("runtime")))
        .and_then(Item::as_str);
    match runtime {
        Some("process") => Ok("rust".to_owned()),
        Some(r @ ("node" | "wasm")) => Ok(r.to_owned()),
        other => Err(format!(
            "runtime {other:?} names no language; add a `[lang.<name>]` table (rust, node, python, wasm, none)"
        )),
    }
}

/// The asset's bytes: a `.tar.gz` by its name, else a `.zip`.
///
/// # Errors
///
/// A file that cannot be read, or one too large for the format.
pub fn write(asset: &Asset, mtime: u64) -> Result<Vec<u8>, String> {
    let mut loaded = Vec::new();
    for entry in &asset.entries {
        let data = match &entry.body {
            Body::Bytes(b) => b.clone(),
            Body::File(p) => {
                std::fs::read(p).map_err(|e| format!("could not read {}: {e}", p.display()))?
            }
        };
        loaded.push((entry.path.as_str(), data, entry.executable));
    }
    let io = |e: std::io::Error| format!("{}: {e}", asset.name);
    if asset.name.ends_with(".tar.gz") {
        let tar = tar(&loaded, mtime)?;
        let mut gz = GzBuilder::new()
            .mtime(0)
            .write(Vec::new(), Compression::best());
        gz.write_all(&tar).map_err(io)?;
        gz.finish().map_err(io)
    } else {
        zip(&loaded).map_err(|e| format!("{}: {e}", asset.name))
    }
}

fn mode(executable: bool) -> u32 {
    if executable { 0o100_755 } else { 0o100_644 }
}

fn u32_of(n: usize) -> Result<u32, String> {
    u32::try_from(n).map_err(|_| "a file over 4 GiB needs zip64, which is not written".to_owned())
}

/// A zip of `entries`, deflated, every time 1980-01-01 00:00, made by Unix (so the
/// mode survives).
fn zip(entries: &[(&str, Vec<u8>, bool)]) -> Result<Vec<u8>, String> {
    const DOS_DATE: u16 = (1 << 5) | 1; // 1980-01-01
    let mut out = Vec::new();
    let mut central = Vec::new();
    let le16 = |v: &mut Vec<u8>, n: u16| v.extend_from_slice(&n.to_le_bytes());
    let le32 = |v: &mut Vec<u8>, n: u32| v.extend_from_slice(&n.to_le_bytes());
    for (path, data, executable) in entries {
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
        enc.write_all(data).map_err(|e| e.to_string())?;
        let packed = enc.finish().map_err(|e| e.to_string())?;
        let offset = u32_of(out.len())?;
        let (csize, size) = (u32_of(packed.len())?, u32_of(data.len())?);
        let name = path.as_bytes();
        let nlen = u16::try_from(name.len()).map_err(|_| format!("`{path}` is too long"))?;

        le32(&mut out, 0x0403_4b50);
        for n in [20, 0, 8, 0, DOS_DATE] {
            le16(&mut out, n); // version needed, flags, deflate, time, date
        }
        for n in [crc.sum(), csize, size] {
            le32(&mut out, n);
        }
        le16(&mut out, nlen);
        le16(&mut out, 0);
        out.extend_from_slice(name);
        out.extend_from_slice(&packed);

        le32(&mut central, 0x0201_4b50);
        for n in [0x0314, 20, 0, 8, 0, DOS_DATE] {
            le16(&mut central, n); // made by Unix 2.0, needed, flags, deflate, time, date
        }
        for n in [crc.sum(), csize, size] {
            le32(&mut central, n);
        }
        for n in [nlen, 0, 0, 0, 0] {
            le16(&mut central, n); // name, extra, comment, disk, internal attributes
        }
        le32(&mut central, mode(*executable) << 16);
        le32(&mut central, offset);
        central.extend_from_slice(name);
    }
    let count = u16::try_from(entries.len()).map_err(|_| "too many entries".to_owned())?;
    let (cd_size, cd_offset) = (u32_of(central.len())?, u32_of(out.len())?);
    out.extend_from_slice(&central);
    le32(&mut out, 0x0605_4b50);
    for n in [0, 0, count, count] {
        le16(&mut out, n);
    }
    le32(&mut out, cd_size);
    le32(&mut out, cd_offset);
    le16(&mut out, 0);
    Ok(out)
}

/// A ustar archive of `entries`: owner root (0), times `mtime`.
fn tar(entries: &[(&str, Vec<u8>, bool)], mtime: u64) -> Result<Vec<u8>, String> {
    fn octal(field: &mut [u8], n: u64) {
        let text = format!("{n:0width$o}\0", width = field.len() - 1);
        field.copy_from_slice(text.as_bytes());
    }
    let mut out = Vec::new();
    for (path, data, executable) in entries {
        let name = path.as_bytes();
        if name.len() > 100 {
            return Err(format!("`{path}` is longer than a ustar name (100 bytes)"));
        }
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name);
        octal(&mut h[100..108], u64::from(mode(*executable) & 0o7777));
        octal(&mut h[108..116], 0);
        octal(&mut h[116..124], 0);
        octal(&mut h[124..136], data.len() as u64);
        octal(&mut h[136..148], mtime);
        h[148..156].fill(b' ');
        h[156] = b'0';
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[265..269].copy_from_slice(b"root");
        h[297..301].copy_from_slice(b"root");
        let sum: u32 = h.iter().map(|b| u32::from(*b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }
    out.extend_from_slice(&[0u8; 1024]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELAY: &str = include_str!("../../core/crates/orrery-relay/orrery.toml");

    /// A fake `<target>/release` with two staged extensions (one a client named by
    /// `name`), `orrery` and `orrery-relay`. Nothing is built.
    fn fake_release(windows: bool) -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let exe = if windows { ".exe" } else { "" };
        let release = tmp.path().join("release");
        let write = |p: PathBuf, s: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        };
        write(release.join(format!("orrery{exe}")), "orrery");
        write(release.join(format!("orrery-relay{exe}")), "relay");
        write(
            release.join("extensions/git/orrery.toml"),
            "api = \"orrery-ext/1\"\nruntime = \"process\"\n\n[extension]\nid = \"git\"\nversion = \"0.1.0\"\n\n[process]\ncommand = \"./orrery-ext-git\"\nchannel = \"pipe\"\n",
        );
        write(
            release.join(format!("extensions/git/orrery-ext-git{exe}")),
            "git",
        );
        write(
            release.join("extensions/ratatui/orrery.toml"),
            "[extension]\napi = \"orrery-ext/1\"\nname = \"ratatui\"\nversion = \"0.1.0\"\nruntime = \"process\"\n\n[process]\ncommand = \"./orrery-ratatui\"\n",
        );
        write(
            release.join(format!("extensions/ratatui/orrery-ratatui{exe}")),
            "tui",
        );
        let relay = tmp.path().join("relay.toml");
        write(relay.clone(), RELAY);
        (tmp, relay)
    }

    fn names(assets: &[Asset]) -> Vec<&str> {
        assets.iter().map(|a| a.name.as_str()).collect()
    }

    #[test]
    fn names_for_every_target() {
        for (target, windows, archive) in [
            ("x86_64-unknown-linux-musl", false, "tar.gz"),
            ("aarch64-unknown-linux-musl", false, "tar.gz"),
            ("x86_64-pc-windows-msvc", true, "zip"),
            ("aarch64-apple-darwin", false, "tar.gz"),
        ] {
            let (tmp, relay) = fake_release(windows);
            let assets = plan(&tmp.path().join("release"), &relay, "0.2.1", target).unwrap();
            assert_eq!(
                names(&assets),
                [
                    format!("orrery-0.2.1-{target}.{archive}"),
                    format!("git-0.2.1-{target}-rust.zip"),
                    format!("ratatui-0.2.1-{target}-rust.zip"),
                    format!("relay-0.2.1-{target}-rust.zip"),
                ]
            );
            let exe = if windows { ".exe" } else { "" };
            // The Orrery archive holds the binary only.
            assert_eq!(assets[0].entries.len(), 1);
            assert_eq!(assets[0].entries[0].path, format!("orrery{exe}"));
            // Each zip: the manifest, then the program, at the root.
            let paths: Vec<&str> = assets[3].entries.iter().map(|e| e.path.as_str()).collect();
            assert_eq!(paths, ["orrery.toml", &format!("orrery-relay{exe}")]);
        }
    }

    #[test]
    fn manifests_get_the_release_version_and_the_relay_stays_hidden() {
        let (tmp, relay) = fake_release(true);
        let target = "x86_64-pc-windows-msvc";
        let assets = plan(&tmp.path().join("release"), &relay, "1.0.0-beta.1", target).unwrap();
        let manifest = |a: &Asset| match &a.entries[0].body {
            Body::Bytes(b) => String::from_utf8(b.clone())
                .unwrap()
                .parse::<DocumentMut>()
                .unwrap(),
            Body::File(_) => panic!("the manifest is rewritten"),
        };
        for asset in &assets[1..] {
            let doc = manifest(asset);
            assert_eq!(doc["extension"]["version"].as_str(), Some("1.0.0-beta.1"));
        }
        let relay = manifest(&assets[3]);
        assert_eq!(relay["extension"]["hidden"].as_bool(), Some(true));
        assert_eq!(
            relay["process"]["command"].as_str(),
            Some("./orrery-relay.exe")
        );
        assert_eq!(
            assets[3].name,
            format!("relay-1.0.0-beta.1-{target}-rust.zip")
        );
    }

    #[test]
    fn lang_tables_win_and_platform_free_langs_drop_the_target() {
        let v = Version::parse("0.3.0").unwrap();
        let node = "api = \"orrery-ext/1\"\n[extension]\nid = \"jira\"\nversion = \"0\"\n[lang.node]\nentry = \"x.js\"\n";
        let a = extension(node, vec![], &v, "x86_64-pc-windows-msvc", Path::new("t")).unwrap();
        assert_eq!(a.name, "jira-0.3.0-node.zip");
        let wasm = "runtime = \"wasm\"\n[extension]\nid = \"theme\"\n";
        let a = extension(wasm, vec![], &v, "aarch64-apple-darwin", Path::new("t")).unwrap();
        assert_eq!(a.name, "theme-0.3.0-wasm.zip");
        let two = "[extension]\nid = \"x\"\n[lang.node]\n[lang.rust]\n";
        let err = extension(two, vec![], &v, "t", Path::new("t")).unwrap_err();
        assert!(err.contains("exactly one language"), "{err}");
        let native = "runtime = \"native\"\n[extension]\nid = \"sqlite\"\n";
        let err = extension(native, vec![], &v, "t", Path::new("t")).unwrap_err();
        assert!(err.contains("[lang.<name>]"), "{err}");
        let bad_id = "runtime = \"process\"\n[extension]\nid = \"tool-1.0.0\"\n";
        let err =
            extension(bad_id, vec![], &v, "x86_64-pc-windows-msvc", Path::new("t")).unwrap_err();
        assert!(err.contains("does not read back"), "{err}");
    }

    #[test]
    fn a_missing_stage_names_the_build() {
        let tmp = tempfile::tempdir().unwrap();
        let err = plan(tmp.path(), tmp.path(), "0.2.1", "x86_64-pc-windows-msvc").unwrap_err();
        assert!(
            err.contains("cargo xtask dev-extensions --shipped"),
            "{err}"
        );
        let err = plan(tmp.path(), tmp.path(), "v0.2", "x").unwrap_err();
        assert!(err.contains("not a semver"), "{err}");
    }

    #[test]
    fn archives_are_deterministic_and_well_formed() {
        let asset = |name: &str| Asset {
            name: name.into(),
            entries: vec![
                Entry {
                    path: "orrery.toml".into(),
                    body: Body::Bytes(b"[extension]\n".to_vec()),
                    executable: false,
                },
                Entry {
                    path: "bin".into(),
                    body: Body::Bytes(vec![7; 2000]),
                    executable: true,
                },
            ],
        };
        let z = write(&asset("x-1.0.0-node.zip"), 5).unwrap();
        assert_eq!(z, write(&asset("x-1.0.0-node.zip"), 99).unwrap());
        assert_eq!(&z[..4], b"PK\x03\x04");
        let eocd = &z[z.len() - 22..];
        assert_eq!(&eocd[..4], b"PK\x05\x06");
        assert_eq!(u16::from_le_bytes([eocd[10], eocd[11]]), 2);

        let t = write(&asset("orrery-1.0.0-x.tar.gz"), 1_700_000_000).unwrap();
        assert_eq!(
            t,
            write(&asset("orrery-1.0.0-x.tar.gz"), 1_700_000_000).unwrap()
        );
        assert_eq!(&t[..2], [0x1f, 0x8b]);
        let mut tar = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&t[..]), &mut tar).unwrap();
        assert_eq!(&tar[257..262], b"ustar");
        assert_eq!(&tar[100..107], b"0000644");
        // Two headers, the data padded to 512, then two zero blocks.
        assert_eq!(tar.len(), 512 + 512 + 512 + 2048 + 1024);
        assert_eq!(&tar[1024 + 100..1024 + 107], b"0000755");
    }

    /// Decision 0152: the ADE rides in `orrery`'s archive when the release built it.
    #[test]
    fn the_ade_rides_beside_orrery_when_built() {
        let (tmp, relay) = fake_release(true);
        let release = tmp.path().join("release");
        let target = "x86_64-pc-windows-msvc";
        let without = plan(&release, &relay, "0.2.1", target).unwrap();
        assert_eq!(
            without[0].entries.len(),
            1,
            "no app built: the archive is unchanged"
        );
        std::fs::write(release.join("orrery-app.exe"), "app").unwrap();
        let with = plan(&release, &relay, "0.2.1", target).unwrap();
        let paths: Vec<&str> = with[0].entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["orrery.exe", "orrery-app.exe"]);
    }
}
