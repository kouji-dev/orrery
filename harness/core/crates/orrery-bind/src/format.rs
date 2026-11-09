//! `format` and stringification. Every rounding is `floor(x + 0.5)` on an f64 so the
//! TypeScript binder (`Math.floor(x + 0.5)`) gets the same digits, ties included.
//!
//! Limits:
//! - A non-number under a format is stringified as-is (`null` is ""), not refused: data is
//!   live, and one odd value should not blank the component.
//! - Floats that are not whole print with Rust's shortest form; JS switches to exponent form
//!   below 1e-6 and from 1e21, so fixtures stay inside that range.
//! - Objects and arrays stringify as compact JSON; key order may differ between binders.

use serde_json::{Number, Value};

pub(crate) fn format(kind: &str, v: &Value, now_ms: i64) -> String {
    // A date as text (`2026-11-08T18:52:56Z`, what most APIs answer) for `relative` and `date`.
    let parsed = matches!(kind, "relative" | "date")
        .then(|| v.as_str().and_then(rfc3339_ms))
        .flatten();
    let Some(n) = v.as_f64().or(parsed) else {
        return stringify(v);
    };
    match kind {
        "duration" => duration(n),
        "bytes" => bytes(n),
        "number" => group(&num_f(n)),
        "percent" => format!("{}%", num_f(round(n * 100.0))),
        "relative" => relative(now_ms as f64 - n),
        "date" => date(n),
        _ => stringify(v),
    }
}

/// `n` with exactly `d` decimals, grouped (`formatNumber` with `decimals`).
pub(crate) fn fixed(n: f64, d: u64) -> String {
    let d = usize::try_from(d.min(12)).unwrap_or(12);
    let s = format!("{n:.d$}");
    match s.split_once('.') {
        Some((whole, frac)) => format!("{}.{frac}", group(whole)),
        None => group(&s),
    }
}

/// Strings raw, `null` empty, whole numbers without `.0`, everything else as JSON.
pub(crate) fn stringify(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => num_str(n),
        other => other.to_string(),
    }
}

fn num_str(n: &Number) -> String {
    match (n.as_i64(), n.as_u64(), n.as_f64()) {
        (Some(i), _, _) => i.to_string(),
        (_, Some(u), _) => u.to_string(),
        (_, _, Some(f)) => num_f(f),
        _ => n.to_string(),
    }
}

fn num_f(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        (f as i64).to_string()
    } else {
        f.to_string()
    }
}

fn round(x: f64) -> f64 {
    (x + 0.5).floor()
}

/// `12345.5` → `12,345.5`: commas in the integer part only.
fn group(s: &str) -> String {
    let (sign, rest) = s.strip_prefix('-').map_or(("", s), |r| ("-", r));
    let (int, frac) = rest
        .split_once('.')
        .map_or((rest, None), |(i, f)| (i, Some(f)));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

/// ms → `450ms`, `12s`, `1m 05s`, `2h 03m` (floored to the shown unit).
fn duration(ms: f64) -> String {
    let t = round(ms.abs()) as u64;
    let sign = if ms < 0.0 && t > 0 { "-" } else { "" };
    let (s, m, h) = (t / 1000, t / 60_000, t / 3_600_000);
    let body = if t < 1000 {
        format!("{t}ms")
    } else if s < 60 {
        format!("{s}s")
    } else if m < 60 {
        format!("{m}m {:02}s", s % 60)
    } else {
        format!("{h}h {:02}m", m % 60)
    };
    format!("{sign}{body}")
}

/// 1024-based, one decimal past bytes: `512 B`, `1.2 KB`, `3.4 MB`.
fn bytes(n: f64) -> String {
    const UNITS: &[&str] = &["KB", "MB", "GB", "TB", "PB"];
    let sign = if n < 0.0 { "-" } else { "" };
    let mut x = n.abs();
    if x < 1024.0 {
        return format!("{sign}{} B", num_f(x));
    }
    let mut u = 0;
    x /= 1024.0;
    while x >= 1024.0 && u + 1 < UNITS.len() {
        x /= 1024.0;
        u += 1;
    }
    let mut t = round(x * 10.0) as u64;
    // 1023.96 KB rounds to 1024.0 KB: show it as 1.0 MB instead.
    if t >= 10240 && u + 1 < UNITS.len() {
        x /= 1024.0;
        u += 1;
        t = round(x * 10.0) as u64;
    }
    format!("{sign}{}.{} {}", t / 10, t % 10, UNITS[u])
}

/// `now - t` in ms → `just now`, `45s ago`, `3m ago`, `2h ago`, `3d ago`; future → `in 1m`.
fn relative(diff: f64) -> String {
    let a = diff.abs();
    if a < 1000.0 {
        return "just now".into();
    }
    let s = (a / 1000.0).floor() as u64;
    let body = match (s / 60, s / 3600, s / 86_400) {
        (0, _, _) => format!("{s}s"),
        (m, 0, _) => format!("{m}m"),
        (_, h, 0) => format!("{h}h"),
        (_, _, d) => format!("{d}d"),
    };
    if diff < 0.0 {
        format!("in {body}")
    } else {
        format!("{body} ago")
    }
}

/// epoch ms → `2026-10-31 14:05`, UTC, minutes floored.
fn date(ms: f64) -> String {
    let ms = ms.floor() as i64;
    let (days, rem) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3_600_000,
        rem % 3_600_000 / 60_000
    )
}

/// epoch ms → `2026-10-31T14:05:09.120Z`: an A2UI action's `timestamp` (ISO 8601, UTC).
#[must_use]
pub fn timestamp(ms: i64) -> String {
    let (days, rem) = (ms.div_euclid(86_400_000), ms.rem_euclid(86_400_000));
    let (y, m, d) = civil(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3_600_000,
        rem % 3_600_000 / 60_000,
        rem % 60_000 / 1000,
        rem % 1000
    )
}

/// Days since 1970-01-01 → (year, month, day); Howard Hinnant's `civil_from_days`.
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// `YYYY-MM-DDTHH:MM:SS[.fff](Z|±HH:MM)` as ms since the epoch; `None` for anything else.
fn rfc3339_ms(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, sec) = (
        n(0..4)?,
        n(5..7)?,
        n(8..10)?,
        n(11..13)?,
        n(14..16)?,
        n(17..19)?,
    );
    let mut rest = &s[19..];
    let mut frac = 0.0;
    if let Some(f) = rest.strip_prefix('.') {
        let digits = f.chars().take_while(char::is_ascii_digit).count();
        frac = format!("0.{}", &f[..digits]).parse().ok()?;
        rest = &f[digits..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        o if o.len() == 6 && matches!(&o[..1], "+" | "-") && &o[3..4] == ":" => {
            let m = o[1..3].parse::<i64>().ok()? * 60 + o[4..6].parse::<i64>().ok()?;
            if o.starts_with('-') { -m } else { m }
        }
        _ => return None,
    };
    // Days from 1970-01-01 (Howard Hinnant's days_from_civil).
    let (yy, mm) = if mo <= 2 {
        (y - 1, mo + 9)
    } else {
        (y, mo - 3)
    };
    let era = yy.div_euclid(400);
    let yoe = yy - era * 400;
    let doy = (153 * mm + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3_600 + mi * 60 + sec - offset * 60;
    #[allow(clippy::cast_precision_loss)]
    Some((secs as f64 + frac) * 1_000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration(0.0), "0ms");
        assert_eq!(duration(450.0), "450ms");
        assert_eq!(duration(999.6), "1s");
        assert_eq!(duration(12_345.0), "12s");
        assert_eq!(duration(65_000.0), "1m 05s");
        assert_eq!(duration(7_380_000.0), "2h 03m");
        assert_eq!(duration(-1500.0), "-1s");
    }

    #[test]
    fn byte_sizes() {
        assert_eq!(bytes(512.0), "512 B");
        assert_eq!(bytes(1229.0), "1.2 KB");
        assert_eq!(bytes(3_565_158.0), "3.4 MB");
        assert_eq!(bytes(1_048_575.0), "1.0 MB");
        assert_eq!(bytes(1024.0f64.powi(6)), "1024.0 PB");
    }

    #[test]
    fn grouping() {
        assert_eq!(group("12345"), "12,345");
        assert_eq!(group("-1234567.5"), "-1,234,567.5");
        assert_eq!(group("999"), "999");
        assert_eq!(group("100"), "100");
        assert_eq!(group("1000"), "1,000");
    }

    #[test]
    fn an_rfc3339_date_reads_as_its_ms() {
        assert_eq!(rfc3339_ms("1970-01-01T00:00:00Z"), Some(0.0));
        assert_eq!(
            rfc3339_ms("2026-11-08T18:52:56Z"),
            Some(1_794_163_976_000.0)
        );
        assert_eq!(
            rfc3339_ms("2026-11-08T19:52:56+01:00"),
            Some(1_794_163_976_000.0)
        );
        assert_eq!(
            rfc3339_ms("2026-11-08T18:52:56.5Z"),
            Some(1_794_163_976_500.0)
        );
        assert_eq!(rfc3339_ms("yesterday"), None);
        let now = 1_794_163_976_000 + 2 * 3_600_000;
        assert_eq!(
            format("relative", &serde_json::json!("2026-11-08T18:52:56Z"), now),
            format("relative", &serde_json::json!(1_794_163_976_000_i64), now)
        );
    }

    #[test]
    fn relatives() {
        assert_eq!(relative(500.0), "just now");
        assert_eq!(relative(45_000.0), "45s ago");
        assert_eq!(relative(180_000.0), "3m ago");
        assert_eq!(relative(7_200_000.0), "2h ago");
        assert_eq!(relative(3.0 * 86_400_000.0), "3d ago");
        assert_eq!(relative(-60_000.0), "in 1m");
    }

    #[test]
    fn dates() {
        assert_eq!(date(0.0), "1970-01-01 00:00");
        assert_eq!(date(1_793_455_530_999.0), "2026-10-31 14:05");
        assert_eq!(date(951_868_740_000.0), "2000-02-29 23:59");
        assert_eq!(date(-3_600_000.0), "1969-12-31 23:00");
    }

    #[test]
    fn percent_and_numbers() {
        assert_eq!(format("percent", &serde_json::json!(0.42), 0), "42%");
        assert_eq!(format("percent", &serde_json::json!(0.125), 0), "13%");
        assert_eq!(format("percent", &serde_json::json!(-0.001), 0), "0%");
        assert_eq!(
            format("number", &serde_json::json!(1234567.5), 0),
            "1,234,567.5"
        );
        assert_eq!(format("duration", &serde_json::json!("soon"), 0), "soon");
        assert_eq!(format("bytes", &Value::Null, 0), "");
    }

    #[test]
    fn stringifies() {
        assert_eq!(stringify(&serde_json::json!(2.0)), "2");
        assert_eq!(stringify(&serde_json::json!(1.5)), "1.5");
        assert_eq!(stringify(&serde_json::json!(true)), "true");
        assert_eq!(stringify(&serde_json::json!([1, "a"])), "[1,\"a\"]");
    }
}
