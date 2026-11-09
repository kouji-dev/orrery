//! A published package's bytes: where npm or crates.io serves a version, and
//! unpacking its `.tgz` / `.crate` into a directory (decision 0065 §2).
//!
//! Unpacking runs nothing: no install script, no build script. The hash the
//! index pins is [`crate::tree_sha256`] of the unpacked tree, so `orrery
//! publish`, the index repository's CI and `orrery install` compute one hash.

use std::path::{Component, Path};

use orrery_platform::{Files, Os};

use crate::error::RegistryError;
use crate::fetch::{DirFetcher, PackageFetcher};
use crate::index::EntrySource;
use crate::remote::{Http, Reply};

/// Where the two registries are. Overridable for a mirror or a test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hosts {
    /// The npm registry, e.g. `https://registry.npmjs.org`.
    pub npm: String,
    /// The crates.io download host, e.g. `https://static.crates.io`.
    pub crates: String,
}

impl Default for Hosts {
    fn default() -> Self {
        Self {
            npm: "https://registry.npmjs.org".to_owned(),
            crates: "https://static.crates.io".to_owned(),
        }
    }
}

fn fetch_error(source: &EntrySource, message: impl Into<String>) -> RegistryError {
    RegistryError::Fetch {
        id: source.target().to_owned(),
        origin: source.to_string(),
        message: message.into(),
    }
}

fn body(http: &dyn Http, url: &str, source: &EntrySource) -> Result<Vec<u8>, RegistryError> {
    match http.get(url, None) {
        Ok(Reply::Body { bytes, .. }) => Ok(bytes),
        Ok(Reply::NotModified) => Err(fetch_error(source, format!("{url}: 304 with no copy"))),
        Err(e) => Err(fetch_error(source, format!("{url}: {e}"))),
    }
}

/// The URL of the archive a registry serves for `version`.
///
/// # Errors
///
/// [`RegistryError::Fetch`] when npm has no such version, or for a kind that
/// is not `npm`, `crates-io` or `url`.
pub fn artifact_url(
    http: &dyn Http,
    hosts: &Hosts,
    source: &EntrySource,
    version: &semver::Version,
) -> Result<String, RegistryError> {
    match source.kind.as_str() {
        "npm" => {
            let name = source.name().unwrap_or_default().replace('/', "%2F");
            let url = format!("{}/{name}/{version}", hosts.npm.trim_end_matches('/'));
            let meta: serde_json::Value = serde_json::from_slice(&body(http, &url, source)?)
                .map_err(|e| fetch_error(source, format!("{url}: {e}")))?;
            meta["dist"]["tarball"]
                .as_str()
                .map(ToOwned::to_owned)
                .ok_or_else(|| fetch_error(source, format!("{url}: no dist.tarball")))
        }
        "crates-io" => {
            let name = source.name().unwrap_or_default();
            Ok(format!(
                "{}/crates/{name}/{name}-{version}.crate",
                hosts.crates.trim_end_matches('/')
            ))
        }
        "url" => Ok(source.target().to_owned()),
        other => Err(fetch_error(
            source,
            format!("`{other}` is not fetched over HTTP"),
        )),
    }
}

/// Download the published `version` and unpack it into `into`.
///
/// # Errors
///
/// [`RegistryError::Fetch`] for the network or a bad archive.
pub fn stage_published(
    http: &dyn Http,
    hosts: &Hosts,
    source: &EntrySource,
    version: &semver::Version,
    into: &Path,
) -> Result<String, RegistryError> {
    let url = artifact_url(http, hosts, source, version)?;
    let bytes = body(http, &url, source)?;
    unpack_tgz(&bytes, into).map_err(|e| fetch_error(source, format!("{url}: {e}")))?;
    Ok(url)
}

/// The installer's fetcher: the local mirror when it holds the package,
/// otherwise the registry over HTTP.
pub struct HttpFetcher<'a> {
    /// The transport.
    pub http: &'a dyn Http,
    /// The registries.
    pub hosts: Hosts,
    /// The mirror directory tried first.
    pub mirror: DirFetcher,
}

impl PackageFetcher for HttpFetcher<'_> {
    fn stage(&self, id: &str, source: &EntrySource, into: &Path) -> Result<(), RegistryError> {
        self.mirror.stage(id, source, into)
    }

    fn stage_version(
        &self,
        id: &str,
        source: &EntrySource,
        version: &semver::Version,
        into: &Path,
    ) -> Result<(), RegistryError> {
        if self.mirror.stage(id, source, into).is_ok() {
            return Ok(());
        }
        stage_published(self.http, &self.hosts, source, version, into).map(|_| ())
    }
}

/// Unpack a gzipped tar into `into`, dropping the archive's top directory
/// (`package/` for npm, `<name>-<version>/` for a crate).
///
/// Regular files only: links and devices are skipped, and a path that is
/// absolute or climbs out with `..` refuses the whole archive.
///
/// # Errors
///
/// A sentence saying what is wrong with the archive.
pub fn unpack_tgz(bytes: &[u8], into: &Path) -> Result<(), String> {
    untar(&gunzip(bytes)?, into, true)
}

/// Unpack a tar archive, gzipped or not, into `into` with its paths kept:
/// an agent's build (`./goose`, `bin/agent`), where the paths are what the
/// registry's `cmd` names. Entries as [`unpack_tgz`] reads them; an entry
/// whose mode has an execute bit is made executable.
///
/// # Errors
///
/// A sentence saying what is wrong with the archive.
pub fn unpack_tar(bytes: &[u8], into: &Path) -> Result<(), String> {
    let gzipped = bytes.starts_with(&[0x1f, 0x8b]);
    let tar = if gzipped {
        gunzip(bytes)?
    } else {
        bytes.to_vec()
    };
    untar(&tar, into, false)
}

/// The entries of `tar` into `into`; `strip_top` drops each path's first
/// part (the archive's own top directory).
fn untar(tar: &[u8], into: &Path, strip_top: bool) -> Result<(), String> {
    let mut at = 0usize;
    let mut long_name: Option<String> = None;
    while at + 512 <= tar.len() {
        let header = &tar[at..at + 512];
        if header.iter().all(|b| *b == 0) {
            break;
        }
        let size = octal(&header[124..136]).ok_or("a tar header with a bad size")?;
        let data_at = at + 512;
        let data = tar
            .get(data_at..data_at + size)
            .ok_or("a tar entry runs past the end")?;
        at = data_at + size.div_ceil(512) * 512;
        let kind = header[156];
        match kind {
            // GNU long name, and a pax header's `path=`: the next entry's name.
            b'L' => long_name = Some(cstr(data)),
            b'x' => {
                long_name = String::from_utf8_lossy(data)
                    .lines()
                    .find_map(|l| l.split_once(" path=").map(|(_, p)| p.to_owned()))
                    .or(long_name);
            }
            b'0' | 0 => {
                let name = long_name.take().unwrap_or_else(|| {
                    let name = cstr(&header[0..100]);
                    let prefix = cstr(&header[345..500]);
                    if &header[257..262] == b"ustar" && !prefix.is_empty() {
                        format!("{prefix}/{name}")
                    } else {
                        name
                    }
                });
                let rel = Path::new(&name);
                let mut parts = rel.components();
                // The archive's own top directory, or `./`.
                if strip_top || name.starts_with("./") {
                    parts.next();
                }
                let rest = parts.as_path();
                if rest.as_os_str().is_empty() {
                    continue;
                }
                if rest
                    .components()
                    .any(|c| !matches!(c, Component::Normal(_)))
                {
                    return Err(format!("`{name}` leaves the package"));
                }
                let path = into.join(rest);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))?;
                if octal(&header[100..108]).is_some_and(|mode| mode & 0o111 != 0) {
                    let _ = Os::set_executable(&path);
                }
            }
            _ => long_name = None,
        }
    }
    Ok(())
}

/// The most an extension zip may unpack to, all entries together.
pub const ZIP_TOTAL_MAX: usize = 1 << 30;

/// Unpack an extension zip (decision 0104 §1) into `into`, entries at the root.
///
/// Stored and deflated entries only (what `cargo xtask package-extensions` and
/// every common zipper write); no zip64. A path that is absolute or climbs out
/// with `..` refuses the whole archive. Unix: an entry whose mode has an execute
/// bit is made executable. CRCs are not re-checked: the `SHA256SUMS` hash over
/// the whole zip is the integrity check, done before this.
///
/// # Errors
///
/// A sentence saying what is wrong with the archive.
pub fn unpack_zip(bytes: &[u8], into: &Path) -> Result<(), String> {
    let u16_at = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 2)
            .map(|b| usize::from(u16::from_le_bytes([b[0], b[1]])))
            .ok_or_else(|| "a truncated zip".to_owned())
    };
    let u32_at = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| "a truncated zip".to_owned())
    };
    // The end-of-central-directory record: the last `PK\5\6`, within the
    // 64 KiB a comment may take.
    let floor = bytes.len().saturating_sub(22 + 65_535);
    let eocd = (floor..bytes.len().saturating_sub(21))
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4b, 0x05, 0x06])
        .ok_or("not a zip archive (no end of central directory)")?;
    let count = u16_at(eocd + 10)?;
    let mut at = u32_at(eocd + 16)?;
    // All of it, unpacked: a small zip whose entries all point at one big
    // stream would otherwise fill the disk.
    let mut total = 0usize;
    let mut offsets = std::collections::HashSet::new();
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4b50 {
            return Err("a damaged zip central directory".to_owned());
        }
        let method = u16_at(at + 10)?;
        let compressed = u32_at(at + 20)?;
        let size = u32_at(at + 24)?;
        let (name_len, extra_len, comment_len) =
            (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let mode = u32_at(at + 38)? >> 16;
        let local = u32_at(at + 42)?;
        let name = String::from_utf8_lossy(
            bytes
                .get(at + 46..at + 46 + name_len)
                .ok_or("a truncated zip")?,
        )
        .replace('\\', "/");
        at += 46 + name_len + extra_len + comment_len;

        if name.ends_with('/') {
            continue;
        }
        let rel = Path::new(&name);
        if name.starts_with('/') || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
            return Err(format!("`{name}` leaves the package"));
        }
        if !offsets.insert(local) {
            return Err(format!("`{name}` shares its data with another entry"));
        }
        total = total.saturating_add(size);
        if total > ZIP_TOTAL_MAX {
            return Err(format!(
                "the package unpacks to more than {} MiB; a package is not a disk image",
                ZIP_TOTAL_MAX >> 20
            ));
        }
        if u32_at(local)? != 0x0403_4b50 {
            return Err(format!("`{name}`: a damaged zip entry"));
        }
        let data_at = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let raw = bytes
            .get(data_at..data_at + compressed)
            .ok_or_else(|| format!("`{name}` runs past the end of the zip"))?;
        let data = match method {
            0 => raw.to_vec(),
            // 512 MiB: a package, not a disk image.
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, 512 << 20)
                .map_err(|e| format!("`{name}`: deflate: {e:?}"))?,
            other => {
                return Err(format!(
                    "`{name}` uses zip method {other}; only stored and deflated are read"
                ));
            }
        };
        if data.len() != size {
            return Err(format!("`{name}`: unpacked size differs from the zip's"));
        }
        let path = into.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&path, &data).map_err(|e| format!("{}: {e}", path.display()))?;
        if mode & 0o111 != 0 {
            let _ = Os::set_executable(&path);
        }
    }
    Ok(())
}

/// The members of a gzip stream, inflated. The sha256 pin is the integrity
/// check, so the CRC is not re-checked.
fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() < 18 || bytes[0..3] != [0x1f, 0x8b, 8] {
        return Err("not a gzip archive".to_owned());
    }
    let flags = bytes[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let len = usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
        at += 2 + len;
    }
    for flag in [8u8, 16] {
        if flags & flag != 0 {
            at += bytes
                .get(at..)
                .and_then(|rest| rest.iter().position(|b| *b == 0))
                .ok_or("a truncated gzip header")?
                + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    let deflated = bytes.get(at..).ok_or("a truncated gzip header")?;
    // 512 MiB: a package, not a disk image.
    miniz_oxide::inflate::decompress_to_vec_with_limit(deflated, 512 << 20)
        .map_err(|e| format!("gzip: {e:?}"))
}

fn octal(field: &[u8]) -> Option<usize> {
    let text = cstr(field);
    let text = text.trim();
    if text.is_empty() {
        return Some(0);
    }
    usize::from_str_radix(text, 8).ok()
}

fn cstr(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::unpack_tgz;

    /// A tar of `(name, bytes)`, gzipped with stored blocks: no encoder needed.
    pub(crate) fn tgz(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, data) in files {
            let mut h = [0u8; 512];
            h[..name.len()].copy_from_slice(name.as_bytes());
            h[100..107].copy_from_slice(b"0000644");
            h[124..135].copy_from_slice(format!("{:011o}", data.len()).as_bytes());
            h[156] = b'0';
            h[257..262].copy_from_slice(b"ustar");
            tar.extend_from_slice(&h);
            tar.extend_from_slice(data);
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

    #[test]
    fn unpacks_and_drops_the_top_directory() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = tgz(&[
            ("package/orrery.toml", b"x = 1\n"),
            ("package/src/a.js", b"hi"),
        ]);
        unpack_tgz(&bytes, dir.path()).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join("orrery.toml")).unwrap(),
            b"x = 1\n"
        );
        assert_eq!(std::fs::read(dir.path().join("src/a.js")).unwrap(), b"hi");
    }

    /// A stored zip whose central directory lists `names`, every one pointing
    /// at the same single local entry.
    fn zip_sharing_one_entry(names: &[&str], data: &[u8]) -> Vec<u8> {
        let le16 = |n: usize| (n as u16).to_le_bytes();
        let le32 = |n: usize| (n as u32).to_le_bytes();
        let mut out = Vec::new();
        out.extend(le32(0x0403_4b50));
        out.extend([0u8; 14]);
        out.extend(le32(data.len()));
        out.extend(le32(data.len()));
        out.extend(le16(1));
        out.extend(le16(0));
        out.push(b'a');
        out.extend(data);
        let dir = out.len();
        for name in names {
            out.extend(le32(0x0201_4b50));
            out.extend([0u8; 16]);
            out.extend(le32(data.len()));
            out.extend(le32(data.len()));
            out.extend(le16(name.len()));
            out.extend([0u8; 12]);
            out.extend(le32(0));
            out.extend(name.as_bytes());
        }
        let size = out.len() - dir;
        out.extend(le32(0x0605_4b50));
        out.extend([0u8; 6]);
        out.extend(le16(names.len()));
        out.extend(le32(size));
        out.extend(le32(dir));
        out.extend(le16(0));
        out
    }

    #[test]
    fn entries_that_share_one_stream_refuse_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let zip = zip_sharing_one_entry(&["a", "b"], b"hello");
        let why = super::unpack_zip(&zip, dir.path()).unwrap_err();
        assert!(why.contains("shares its data"), "{why}");
        let one = zip_sharing_one_entry(&["a"], b"hello");
        super::unpack_zip(&one, dir.path()).expect("one entry unpacks");
    }

    #[test]
    fn an_agents_build_keeps_its_paths() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = tgz(&[("./goose", b"bin"), ("lib/x.so", b"lib")]);
        super::unpack_tar(&bytes, dir.path()).unwrap();
        assert_eq!(std::fs::read(dir.path().join("goose")).unwrap(), b"bin");
        assert_eq!(std::fs::read(dir.path().join("lib/x.so")).unwrap(), b"lib");
        let bad = tgz(&[("../evil", b"x")]);
        assert!(
            super::unpack_tar(&bad, dir.path())
                .unwrap_err()
                .contains("leaves the package")
        );
    }

    #[test]
    fn a_path_that_climbs_out_refuses_the_archive() {
        let dir = tempfile::tempdir().unwrap();
        let bytes = tgz(&[("package/../../evil", b"x")]);
        let err = unpack_tgz(&bytes, dir.path()).unwrap_err();
        assert!(err.contains("leaves the package"), "{err}");
    }
}
