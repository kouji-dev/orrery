//! The size catalogue: what `POST /instances` may create, what each size
//! costs and the `[node]` limits cloud-init writes for it (platform decisions
//! 0005, 0009 §2).
//!
//! It is data, not code. The built-in table below is the default; a TOML file
//! named by `CLOUD_SIZES` replaces it at start (`cloud/sizes.toml` holds the
//! built-in rows in that format). A bad file stops the server with the size
//! and the field to fix. Provider server types are renamed and repriced
//! (Hetzner's CX22 line became CX23 in 2026, `docs/limits.md` §1), so a new
//! type or price is a file edit and a restart, never a release.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// The environment variable naming a size catalogue file.
pub const ENV: &str = "CLOUD_SIZES";

/// GiB the kernel and firmware keep from a VPS's advertised RAM (a 4 GB
/// Hetzner server shows ~3.7 GiB, `docs/limits.md` §1). Only used to derive
/// the shown per-session memory; the node derives the real value itself.
const KERNEL_GIB: f64 = 0.3;

/// One size as `GET /instances/sizes` serves it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Size {
    /// The catalogue name: what `POST /instances {size}` sends, what an
    /// instance row stores and what `STRIPE_PRICES` maps.
    pub id: String,
    pub label: String,
    /// The provider's server type the VPS is created as (Hetzner `cx23`).
    pub server_type: String,
    pub vcpu: u32,
    pub memory_gb: u32,
    pub disk_gb: u32,
    pub fits: String,
    /// Sessions running at once: `[node] max_sessions` (decision 0009 §2).
    pub max_sessions: u32,
    /// Memory kept for the host: `[node] reserve_memory`.
    pub reserve_memory: String,
    /// Each session's memory, derived on the node from the two above.
    pub session_memory: String,
    /// The provider's monthly price for the server type, IPv4 included, VAT excluded.
    pub provider_cents: i64,
    /// Our monthly service fee (decision 0005 §2: provider price + our margin).
    pub fee_cents: i64,
    pub total_cents: i64,
    pub currency: String,
    /// Older names that still resolve to this size (instances created before
    /// a rename, `STRIPE_PRICES`, scripts). Never served.
    #[serde(skip)]
    pub aliases: Vec<String>,
}

/// One `[[size]]` table of a catalogue file. Unknown keys are refused, so a
/// typo names itself.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    name: String,
    label: String,
    server_type: String,
    vcpu: u32,
    /// GB, as the provider advertises it.
    ram: u32,
    /// GB.
    disk: u32,
    provider_cents: i64,
    fee_cents: i64,
    max_sessions: u32,
    reserve_memory: String,
    #[serde(default)]
    session_memory: Option<String>,
    #[serde(default)]
    fits: Option<String>,
    #[serde(default)]
    aliases: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    size: Vec<Row>,
}

/// The built-in catalogue (verified 2026-10-13, `docs/limits.md` §1):
/// Hetzner's CX Gen3 types at their 15 June 2026 prices with a primary IPv4
/// (€0.50), plus the fees of decision 0005. `cloud/sizes.toml` is the same
/// table as a file; a test keeps the two equal.
pub fn builtin() -> Vec<Size> {
    #[allow(clippy::too_many_arguments)] // a table row, read positionally below
    fn row(
        name: &str,
        label: &str,
        (vcpu, ram, disk): (u32, u32, u32),
        provider_cents: i64,
        fee_cents: i64,
        (max_sessions, reserve_memory): (u32, &str),
        alias: &str,
    ) -> Row {
        Row {
            name: name.into(),
            label: label.into(),
            server_type: name.into(),
            vcpu,
            ram,
            disk,
            provider_cents,
            fee_cents,
            max_sessions,
            reserve_memory: reserve_memory.into(),
            session_memory: None,
            fits: None,
            aliases: vec![alias.into()],
        }
    }
    let rows = vec![
        row("cx23", "Small", (2, 4, 40), 599, 400, (2, "1g"), "cx22"),
        row("cx33", "Medium", (4, 8, 80), 899, 600, (3, "1.5g"), "cx32"),
        row("cx43", "Large", (8, 16, 160), 1649, 900, (5, "2g"), "cx42"),
    ];
    build(rows).expect("the built-in size catalogue is valid")
}

/// Parse a catalogue file's text. `source` names it in errors.
pub fn parse(text: &str, source: &str) -> Result<Vec<Size>, String> {
    let file: File = toml::from_str(text).map_err(|e| format!("{source}: {e}"))?;
    build(file.size).map_err(|e| format!("{source}: {e}"))
}

/// Read and parse a catalogue file.
pub fn load(path: &Path) -> Result<Vec<Size>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "{ENV}={}: cannot read the size catalogue: {e}",
            path.display()
        )
    })?;
    parse(&text, &format!("{ENV}={}", path.display()))
}

static CATALOGUE: OnceLock<Vec<Size>> = OnceLock::new();

/// Load the catalogue named by `CLOUD_SIZES`, or keep the built-in one when
/// it is unset. Call once at start, before serving; an error stops the server.
/// Returns the file that was loaded, if any.
pub fn init_from_env() -> Result<Option<PathBuf>, String> {
    let path = std::env::var_os(ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let sizes = match &path {
        Some(p) => load(p)?,
        None => builtin(),
    };
    CATALOGUE
        .set(sizes)
        .map_err(|_| format!("{ENV}: the size catalogue was already loaded"))?;
    Ok(path)
}

/// The sizes on offer, in order (built-in until [`init_from_env`] loaded a file).
pub fn catalogue() -> &'static [Size] {
    CATALOGUE.get_or_init(builtin)
}

/// A size by name or by one of its older names.
pub fn find_size(id: &str) -> Option<&'static Size> {
    let all = catalogue();
    all.iter()
        .find(|s| s.id == id)
        .or_else(|| all.iter().find(|s| s.aliases.iter().any(|a| a == id)))
}

fn build(rows: Vec<Row>) -> Result<Vec<Size>, String> {
    if rows.is_empty() {
        return Err("no `[[size]]` table: the catalogue needs at least one size".into());
    }
    let mut out: Vec<Size> = Vec::with_capacity(rows.len());
    for (i, r) in rows.into_iter().enumerate() {
        let at = format!("size {} (`{}`)", i + 1, r.name);
        let size = validate(r).map_err(|e| format!("{at}: {e}"))?;
        for name in std::iter::once(&size.id).chain(&size.aliases) {
            if out
                .iter()
                .any(|s| &s.id == name || s.aliases.contains(name))
            {
                return Err(format!(
                    "{at}: `name`/`aliases`: `{name}` is already used by another size"
                ));
            }
        }
        out.push(size);
    }
    Ok(out)
}

fn validate(r: Row) -> Result<Size, String> {
    let ident = |field: &str, v: &str| -> Result<(), String> {
        let ok = !v.is_empty()
            && v.len() <= 32
            && v.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
        if ok {
            Ok(())
        } else {
            Err(format!(
                "`{field}` must be 1–32 of a-z, 0-9 and '-', like `cx23` (got `{v}`)"
            ))
        }
    };
    ident("name", &r.name)?;
    ident("server_type", &r.server_type)?;
    for a in &r.aliases {
        ident("aliases", a)?;
    }
    if r.label.trim().is_empty() {
        return Err("`label` must not be empty, like `Small`".into());
    }
    for (field, v) in [("vcpu", r.vcpu), ("ram", r.ram), ("disk", r.disk)] {
        if v == 0 {
            return Err(format!("`{field}` must be at least 1"));
        }
    }
    if r.max_sessions == 0 {
        return Err("`max_sessions` must be at least 1".into());
    }
    for (field, v) in [
        ("provider_cents", r.provider_cents),
        ("fee_cents", r.fee_cents),
    ] {
        if v < 0 {
            return Err(format!(
                "`{field}` must not be negative (EUR cents a month)"
            ));
        }
    }
    let reserve = gib(&r.reserve_memory).ok_or_else(|| {
        format!(
            "`reserve_memory` must be a size like \"1g\", \"1.5g\" or \"512m\" (got \"{}\")",
            r.reserve_memory
        )
    })?;
    let usable = f64::from(r.ram) - KERNEL_GIB - reserve;
    // Down to 0.25 GiB, as the node rounds it (docs/limits.md §2).
    let per = (usable / f64::from(r.max_sessions) * 4.0).floor() / 4.0;
    if per < 0.25 {
        return Err(format!(
            "`max_sessions` = {} leaves under 0.25 GiB a session of `ram` {} GB − `reserve_memory` {}: lower one of them",
            r.max_sessions, r.ram, r.reserve_memory
        ));
    }
    let session_memory = r
        .session_memory
        .unwrap_or_else(|| format!("{} GiB", num(per)));
    let fits = r.fits.unwrap_or_else(|| {
        let agents = if r.max_sessions == 1 {
            "agent"
        } else {
            "agents"
        };
        format!(
            "up to {} {agents} at once · {session_memory} memory each",
            r.max_sessions
        )
    });
    Ok(Size {
        id: r.name,
        label: r.label,
        server_type: r.server_type,
        vcpu: r.vcpu,
        memory_gb: r.ram,
        disk_gb: r.disk,
        fits,
        max_sessions: r.max_sessions,
        reserve_memory: r.reserve_memory,
        session_memory,
        provider_cents: r.provider_cents,
        fee_cents: r.fee_cents,
        total_cents: r.provider_cents + r.fee_cents,
        currency: crate::currency::BILLING.to_string(),
        aliases: r.aliases,
    })
}

/// `"1.5g"` → 1.5, `"512m"` → 0.5 (GiB), as `[node] reserve_memory` reads it.
fn gib(v: &str) -> Option<f64> {
    let v = v.trim().to_ascii_lowercase();
    let (n, scale) = if let Some(n) = v.strip_suffix('g') {
        (n, 1.0)
    } else if let Some(n) = v.strip_suffix('m') {
        (n, 1.0 / 1024.0)
    } else {
        return None;
    };
    let n: f64 = n.parse().ok()?;
    (n.is_finite() && n > 0.0).then_some(n * scale)
}

/// 2.0 → "2", 1.25 → "1.25".
fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROW: &str = r#"
[[size]]
name = "small"
label = "Small"
server_type = "cx23"
vcpu = 2
ram = 4
disk = 40
provider_cents = 599
fee_cents = 400
max_sessions = 2
reserve_memory = "1g"
"#;

    #[test]
    fn sizes_builtin_rows_match_decision_0009() {
        let b = builtin();
        let rows: Vec<_> = b
            .iter()
            .map(|s| {
                (
                    s.id.as_str(),
                    s.server_type.as_str(),
                    s.max_sessions,
                    s.session_memory.as_str(),
                    s.total_cents,
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("cx23", "cx23", 2, "1.25 GiB", 999),
                ("cx33", "cx33", 3, "2 GiB", 1499),
                ("cx43", "cx43", 5, "2.5 GiB", 2549),
            ]
        );
        assert_eq!(b[0].fits, "up to 2 agents at once · 1.25 GiB memory each");
    }

    #[test]
    fn sizes_file_in_the_repo_is_the_builtin_table() {
        let text = include_str!("../../sizes.toml");
        assert_eq!(parse(text, "cloud/sizes.toml").unwrap(), builtin());
    }

    #[test]
    fn sizes_a_file_row_derives_fits_and_memory() {
        let s = parse(ROW, "t").unwrap();
        assert_eq!(s[0].id, "small");
        assert_eq!(s[0].server_type, "cx23");
        assert_eq!(s[0].session_memory, "1.25 GiB");
        assert_eq!(s[0].total_cents, 999);
        assert_eq!(s[0].currency, "EUR");
    }

    #[test]
    fn sizes_errors_name_the_size_and_the_field() {
        let missing = parse(&ROW.replace("server_type = \"cx23\"\n", ""), "f").unwrap_err();
        assert!(missing.contains("server_type"), "{missing}");
        let typo = parse(&ROW.replace("vcpu =", "vcpus ="), "f").unwrap_err();
        assert!(typo.contains("vcpus"), "{typo}");
        let zero = parse(&ROW.replace("vcpu = 2", "vcpu = 0"), "f").unwrap_err();
        assert!(
            zero.contains("size 1 (`small`)") && zero.contains("`vcpu`"),
            "{zero}"
        );
        let bad = parse(&ROW.replace("\"1g\"", "\"lots\""), "f").unwrap_err();
        assert!(bad.contains("`reserve_memory`"), "{bad}");
        let crowded =
            parse(&ROW.replace("max_sessions = 2", "max_sessions = 40"), "f").unwrap_err();
        assert!(crowded.contains("`max_sessions`"), "{crowded}");
        let ty = parse(&ROW.replace("\"cx23\"", "\"CX 23\""), "f").unwrap_err();
        assert!(ty.contains("`server_type`"), "{ty}");
        let twice = parse(&format!("{ROW}{ROW}"), "f").unwrap_err();
        assert!(
            twice.contains("size 2") && twice.contains("already used"),
            "{twice}"
        );
        let empty = parse("", "f").unwrap_err();
        assert!(empty.contains("[[size]]"), "{empty}");
    }

    #[test]
    fn sizes_load_names_the_variable_and_the_file() {
        let dir = std::env::temp_dir().join(format!("orrery-sizes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("sizes.toml");
        std::fs::write(&f, ROW.replace("ram = 4", "ram = 0")).unwrap();
        let e = load(&f).unwrap_err();
        assert!(e.starts_with("CLOUD_SIZES=") && e.contains("`ram`"), "{e}");
        let gone = load(&dir.join("nope.toml")).unwrap_err();
        assert!(gone.contains("cannot read the size catalogue"), "{gone}");
        std::fs::write(&f, ROW).unwrap();
        assert_eq!(load(&f).unwrap()[0].server_type, "cx23");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sizes_old_names_resolve() {
        assert_eq!(find_size("cx22").map(|s| s.id.as_str()), Some("cx23"));
        assert_eq!(find_size("cx43").map(|s| s.label.as_str()), Some("Large"));
        assert!(find_size("cx99").is_none());
    }
}
