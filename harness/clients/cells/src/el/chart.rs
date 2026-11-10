//! `chart`, `raster` and `image` (decision 0090; boards `H1-Content-28`,
//! `-29`, `-30` in `design/harness/shared/tui-sheet-next.js`).
//!
//! A chart is drawn in block eighths (bars, columns, sparklines, gauges) and
//! braille (line, area, scatter, the donut ring); values sit right-aligned in
//! their own column, and without colour patterns (`░▒▓█`) and labels carry
//! the parts. A raster is half-blocks, two pixels a cell, coloured through an
//! `rgb:` class (`rgb:RRGGBB:RRGGBB`, fg then bg) the renderer maps itself. An
//! image is a reserved box where the client said the terminal shows images
//! ([`show_images`]), else its `alt`.
//!
//! Every row is cut to the width ([`hfit`]), never wrapped: a chart that
//! wraps is noise.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use orrery_proto::surface::{ChartKind, LegendItem, RasterLabels, Series};
use serde::Deserialize;

use super::de_flag;
use crate::{Item, Line, Seg, dim, g, hfit, items, lr, para, pr, ps, sp, t, tr};

/// The series colours, in order: one class per part or series.
const PALETTE: [&str; 6] = ["ac", "lv", "ch", "at", "ok", "er"];
/// Eighths across (`▏…▉`).
const E8: [char; 8] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];
/// Eighths upright (`▁…▇`).
const V8: [char; 8] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇'];
/// A sparkline's steps.
const SPK: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
/// A part's pattern without colour.
const PAT: [char; 4] = ['█', '▓', '▒', '░'];

fn pal(i: usize) -> &'static str {
    PALETTE[i % PALETTE.len()]
}

fn pat(i: usize) -> char {
    PAT[i % PAT.len()]
}

/// A number as people write it: `7`, `0.25`, `1240`.
#[must_use]
pub fn num(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

// ── chart ───────────────────────────────────────────────────────────────────

/// A chart's view model: the surface's own fields (decision 0090), plus the
/// client's `dim` (rewound).
#[derive(Clone, Debug, Deserialize)]
pub struct ChartView {
    /// Which chart.
    pub kind: ChartKind,
    /// A heading.
    #[serde(default)]
    pub title: Option<String>,
    /// The values' unit.
    #[serde(default)]
    pub unit: Option<String>,
    /// The series.
    #[serde(default)]
    pub series: Vec<Series>,
    /// What each value is.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Drawn dim: its turn was rewound.
    #[serde(default, deserialize_with = "de_flag")]
    pub dim: bool,
}

struct Cls {
    bar: &'static str,
    val: &'static str,
    dim: bool,
}

impl Cls {
    fn of(d: bool) -> Self {
        if d {
            Self {
                bar: "dd",
                val: "dd",
                dim: true,
            }
        } else {
            Self {
                bar: "ac",
                val: "i",
                dim: false,
            }
        }
    }
    fn part(&self, i: usize) -> &'static str {
        if self.dim { "dd" } else { pal(i) }
    }
}

/// `█` and an eighth for `v` of `max` across `w` cells.
fn hbar(v: f64, max: f64, w: usize) -> String {
    let e = if max > 0.0 {
        ((v.max(0.0) / max) * w as f64 * 8.0).round() as usize
    } else {
        0
    };
    let e = e.min(w * 8);
    let mut s = "█".repeat(e / 8);
    if e % 8 != 0 {
        s.push(E8[e % 8]);
    }
    s
}

fn label(labels: &[String], i: usize) -> String {
    labels
        .get(i)
        .cloned()
        .unwrap_or_else(|| (i + 1).to_string())
}

/// Bars across: label · bar · value in its own right-aligned column. Narrower
/// than label + 14 cells (a pane), each label sits over its bar.
fn bars(labels: &[String], values: &[f64], unit: &str, w: usize, c: &Cls) -> Vec<Line> {
    let max = values.iter().copied().fold(0.0_f64, f64::max);
    let vals: Vec<String> = values
        .iter()
        .map(|v| format!("{}{unit}", num(*v)))
        .collect();
    let lw = (0..values.len())
        .map(|i| chars(&label(labels, i)))
        .max()
        .unwrap_or(0);
    let vw = vals.iter().map(|v| chars(v)).max().unwrap_or(0).max(2);
    if w < lw + 14 {
        let bw = w.saturating_sub(vw + 1).max(1);
        return values
            .iter()
            .enumerate()
            .flat_map(|(i, v)| {
                [
                    vec![t(tr(&label(labels, i), w), if c.dim { "dd" } else { "i" })],
                    vec![
                        t(ps(&hbar(*v, max, bw), bw), c.bar),
                        sp(1),
                        t(pr(&vals[i], vw), c.val),
                    ],
                ]
            })
            .collect();
    }
    let bw = (w.saturating_sub(2 + lw + 2 + 2 + vw)).clamp(1, 40);
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            vec![
                sp(2),
                t(ps(&label(labels, i), lw), if c.dim { "dd" } else { "i" }),
                sp(2),
                t(ps(&hbar(*v, max, bw), bw), c.bar),
                sp(2),
                t(pr(&vals[i], vw), c.val),
            ]
        })
        .collect()
}

/// Upright, six rows of eighths; label and value under each column,
/// right-aligned in it.
fn columns(labels: &[String], values: &[f64], w: usize, c: &Cls) -> Vec<Line> {
    const H: usize = 6;
    let max = values.iter().copied().fold(0.0_f64, f64::max);
    let vals: Vec<String> = values.iter().map(|v| num(*v)).collect();
    let n = values.len();
    let cw = (0..n)
        .map(|i| chars(&label(labels, i)).max(chars(&vals[i])))
        .max()
        .unwrap_or(0)
        .max(3);
    let gap = if 2 + n * cw + n.saturating_sub(1) * 2 > w {
        1
    } else {
        2
    };
    let at = |i: usize| {
        if i > 0 {
            vec![sp(gap as isize)]
        } else {
            vec![]
        }
    };
    let mut out = Vec::new();
    for r in 0..H {
        let mut l = vec![sp(2)];
        for (i, v) in values.iter().enumerate() {
            l.extend(at(i));
            let e = if max > 0.0 {
                ((v.max(0.0) / max) * (H * 8) as f64).round() as i64
            } else {
                0
            } - ((H - 1 - r) * 8) as i64;
            let ch = if e >= 8 {
                '█'
            } else if e > 0 {
                V8[e as usize]
            } else {
                ' '
            };
            l.push(t(ch.to_string().repeat(cw), c.bar));
        }
        out.push(l);
    }
    let mut names = vec![sp(2)];
    let mut nums = vec![sp(2)];
    for (i, v) in vals.iter().enumerate().take(n) {
        names.extend(at(i));
        names.push(t(pr(&label(labels, i), cw), "d"));
        nums.extend(at(i));
        nums.push(t(pr(v, cw), c.val));
    }
    out.push(names);
    out.push(nums);
    out
}

/// Parts of a whole per label, to one scale (absolute only: the wire has no
/// 100% flag); each part's
/// value in its own column; a colour per part, a pattern per part in mono.
fn stacked(
    labels: &[String],
    series: &[Series],
    unit: &str,
    w: usize,
    m: bool,
    c: &Cls,
) -> Vec<Line> {
    let rows = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let at = |s: &Series, r: usize| s.values.get(r).copied().unwrap_or(0.0).max(0.0);
    let tot: Vec<f64> = (0..rows)
        .map(|r| series.iter().map(|s| at(s, r)).sum())
        .collect();
    let max = tot.iter().copied().fold(0.0_f64, f64::max);
    let lw = (0..rows)
        .map(|r| chars(&label(labels, r)))
        .max()
        .unwrap_or(0);
    let shown = |r: usize, s: &Series| format!("{}{unit}", num(at(s, r)));
    let vw = (0..rows)
        .flat_map(|r| series.iter().map(move |s| (r, s)))
        .map(|(r, s)| chars(&shown(r, s)))
        .chain(series.iter().map(|s| chars(&s.label)))
        .max()
        .unwrap_or(0)
        .max(5);
    let vals = (series.len() * (vw + 1)).saturating_sub(1);
    let bw = w.saturating_sub(2 + lw + 2 + 2 + vals).clamp(1, 40);
    let mut out = Vec::new();
    let mut head = vec![sp((2 + lw + 2 + bw + 2) as isize)];
    for (i, s) in series.iter().enumerate() {
        if i > 0 {
            head.push(sp(1));
        }
        head.push(t(pr(&s.label, vw), "d"));
    }
    out.push(head);
    for r in 0..rows {
        let sc = if max > 0.0 { bw as f64 / max } else { 0.0 };
        let (mut cum, mut prev) = (0.0, 0usize);
        let mut l = vec![sp(2), t(ps(&label(labels, r), lw), "d"), sp(2)];
        for (i, s) in series.iter().enumerate() {
            cum += at(s, r);
            let e = ((cum * sc).round() as usize).min(bw);
            if e > prev {
                let ch = if m { pat(i) } else { '█' };
                l.push(t(
                    ch.to_string().repeat(e - prev),
                    if m {
                        if c.dim { "dd" } else { "i" }
                    } else {
                        c.part(i)
                    },
                ));
                prev = e;
            }
        }
        l.push(sp((bw - prev + 2) as isize));
        for (i, s) in series.iter().enumerate() {
            if i > 0 {
                l.push(sp(1));
            }
            l.push(t(pr(&shown(r, s), vw), c.val));
        }
        out.push(l);
    }
    out.push(legend(
        series.iter().map(|s| s.label.as_str()),
        2 + lw + 2,
        m,
        c,
    ));
    out
}

/// `■ pass   ■ flaky   ■ fail`, or the patterns in mono.
fn legend<'a>(names: impl Iterator<Item = &'a str>, lead: usize, m: bool, c: &Cls) -> Line {
    let names: Vec<&str> = names.collect();
    let mut l = vec![sp(lead as isize)];
    for (i, n) in names.iter().enumerate() {
        l.push(t(
            if m { pat(i).to_string() } else { "■".into() },
            if m { "i" } else { c.part(i) },
        ));
        l.push(t(
            format!(" {n}{}", if i + 1 < names.len() { "   " } else { "" }),
            "d",
        ));
    }
    l
}

/// Braille: 2 × 4 dots a cell.
struct Canvas {
    cw: usize,
    ch: usize,
    bits: Vec<u8>,
    cls: Vec<&'static str>,
}

const BB: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

impl Canvas {
    fn new(cw: usize, ch: usize) -> Self {
        Self {
            cw,
            ch,
            bits: vec![0; cw * ch],
            cls: vec![""; cw * ch],
        }
    }

    fn set(&mut self, x: f64, y: f64, c: &'static str) {
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if x >= self.cw * 2 || y >= self.ch * 4 {
            return;
        }
        let i = (y / 4) * self.cw + x / 2;
        self.bits[i] |= BB[y % 4][x % 2];
        if !c.is_empty() {
            self.cls[i] = c;
        }
    }

    fn row(&self, r: usize, base: &str) -> Line {
        let mut l: Line = Vec::new();
        for i in 0..self.cw {
            let b = self.bits[r * self.cw + i];
            let (ch, c) = if b == 0 {
                (' ', "")
            } else {
                (
                    char::from_u32(0x2800 + u32::from(b)).unwrap_or(' '),
                    if self.cls[r * self.cw + i].is_empty() {
                        base
                    } else {
                        self.cls[r * self.cw + i]
                    },
                )
            };
            match l.last_mut() {
                Some(Seg::T(s, k)) if k == c => s.push(ch),
                _ => l.push(t(ch.to_string(), c)),
            }
        }
        l
    }
}

/// `a` resampled to `n` points, linearly.
fn resample(a: &[f64], n: usize) -> Vec<f64> {
    if a.is_empty() || n == 0 {
        return vec![];
    }
    if a.len() == 1 || n == 1 {
        return vec![a[0]; n];
    }
    (0..n)
        .map(|i| {
            let x = i as f64 * (a.len() - 1) as f64 / (n - 1) as f64;
            let j = x.floor() as usize;
            let next = a.get(j + 1).copied().unwrap_or(a[j]);
            a[j] + (next - a[j]) * (x - j as f64)
        })
        .collect()
}

struct Axes<'a> {
    rows: usize,
    lo: f64,
    hi: f64,
    title: Option<&'a str>,
    right: Option<String>,
    x: (String, String),
}

/// An axis plot: ticks right-aligned in their own column, `┤` marks, the
/// braille field, the `└` axis, x labels at both ends.
fn plot(
    w: usize,
    a: &Axes<'_>,
    c: &Cls,
    draw: impl FnOnce(&mut Canvas, usize, usize),
) -> Vec<Line> {
    let h = a.rows;
    let tick = |r: usize| -> Option<String> {
        (r == 0 || r == h - 1 || r == h / 2)
            .then(|| num((a.hi - (a.hi - a.lo) * r as f64 / (h - 1).max(1) as f64).round()))
    };
    let aw = (0..h)
        .filter_map(tick)
        .map(|s| chars(&s))
        .max()
        .unwrap_or(1);
    let pw = w.saturating_sub(aw + 2).clamp(4, 60);
    let mut cv = Canvas::new(pw, h);
    draw(&mut cv, pw * 2, h * 4);
    let mut out = Vec::new();
    if a.title.is_some() || a.right.is_some() {
        out.push(lr(
            vec![t(a.title.unwrap_or(""), if c.dim { "d" } else { "b" })],
            a.right.iter().map(|r| t(r, "d")).collect(),
            aw + 2 + pw,
            true,
        ));
    }
    for r in 0..h {
        let mark = tick(r);
        let mut l = vec![
            t(format!("{} ", pr(mark.as_deref().unwrap_or(""), aw)), "d"),
            t(if mark.is_some() { "┤" } else { "│" }, "dd"),
        ];
        l.extend(cv.row(r, c.bar));
        out.push(l);
    }
    out.push(vec![
        sp(aw as isize + 1),
        t(format!("└{}", "─".repeat(pw)), "dd"),
    ]);
    let gap = pw.saturating_sub(chars(&a.x.0) + chars(&a.x.1));
    out.push(vec![
        sp(aw as isize + 2),
        t(&a.x.0, "d"),
        sp(gap as isize),
        t(&a.x.1, "d"),
    ]);
    out
}

fn y_of(lo: f64, hi: f64, v: f64, hd: usize) -> f64 {
    ((hi - v) / (hi - lo) * (hd - 1) as f64).round()
}

fn range(vals: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = vals.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
        (a.min(v), b.max(v))
    });
    if !lo.is_finite() {
        return (0.0, 1.0);
    }
    if hi <= lo { (lo, lo + 1.0) } else { (lo, hi) }
}

fn lines(p: &ChartView, w: usize, m: bool, fill: bool, c: &Cls) -> Vec<Line> {
    let unit = p.unit.as_deref().unwrap_or("");
    let (lo, hi) = range(p.series.iter().flat_map(|s| s.values.iter().copied()));
    let lo = if fill { lo.min(0.0) } else { lo };
    let first = &p.series[0];
    let right = first.values.last().map(|v| match p.labels.last() {
        Some(l) => format!("{l} {}{unit}", num(*v)),
        None => format!("{}{unit}", num(*v)),
    });
    let x = (
        p.labels.first().cloned().unwrap_or_default(),
        if p.labels.len() > 1 {
            p.labels.last().cloned().unwrap_or_default()
        } else {
            String::new()
        },
    );
    let axes = Axes {
        rows: if fill { 5 } else { 6 },
        lo,
        hi,
        title: p.title.as_deref(),
        right,
        x,
    };
    let series = &p.series;
    let mut out = plot(w, &axes, c, |cv, wd, hd| {
        for (k, s) in series.iter().enumerate() {
            let cls = if c.dim || m { "" } else { pal(k) };
            let mut py: Option<f64> = None;
            for (x, v) in resample(&s.values, wd).into_iter().enumerate() {
                let y = y_of(lo, hi, v, hd);
                let (a, b) = if fill {
                    (y, (hd - 1) as f64)
                } else {
                    (py.unwrap_or(y).min(y), py.unwrap_or(y).max(y))
                };
                let mut k = a;
                while k <= b {
                    cv.set(x as f64, k, cls);
                    k += 1.0;
                }
                py = Some(y);
            }
        }
    });
    if p.series.len() > 1 {
        out.push(legend(
            p.series.iter().map(|s| s.label.as_str()),
            axes_lead(&out),
            m,
            c,
        ));
    }
    out
}

/// Where the field starts: under the title, past the ticks and the `┤`.
fn axes_lead(rows: &[Line]) -> usize {
    rows.get(1)
        .map_or(2, |r| r.iter().take(2).map(Seg::width).sum())
}

fn scatter(p: &ChartView, w: usize, m: bool, c: &Cls) -> Vec<Line> {
    let pts: Vec<(usize, f64, f64)> = p
        .series
        .iter()
        .enumerate()
        .flat_map(|(k, s)| s.values.chunks_exact(2).map(move |xy| (k, xy[0], xy[1])))
        .collect();
    let (xlo, xhi) = range(pts.iter().map(|p| p.1));
    let (ylo, yhi) = range(pts.iter().map(|p| p.2));
    let x = match (p.labels.first(), p.labels.last()) {
        (Some(a), Some(b)) if p.labels.len() > 1 => (a.clone(), b.clone()),
        _ => (num(xlo), num(xhi)),
    };
    let axes = Axes {
        rows: 6,
        lo: ylo,
        hi: yhi,
        title: p.title.as_deref(),
        right: None,
        x,
    };
    let mut out = plot(w, &axes, c, |cv, wd, hd| {
        for (k, x, y) in &pts {
            let cls = if c.dim || m { "" } else { pal(*k) };
            let px = (x - xlo) / (xhi - xlo) * (wd - 2) as f64;
            let py = (yhi - y) / (yhi - ylo) * (hd - 2) as f64;
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                cv.set(px + a, py + b, cls);
            }
        }
    });
    if p.series.len() > 1 {
        out.push(legend(
            p.series.iter().map(|s| s.label.as_str()),
            axes_lead(&out),
            m,
            c,
        ));
    }
    out
}

fn spark(a: &[f64]) -> String {
    let (lo, hi) = range(a.iter().copied());
    a.iter()
        .map(|v| SPK[(((v - lo) / (hi - lo)) * 7.0).round().clamp(0.0, 7.0) as usize])
        .collect()
}

/// One series a row: label, the line, the last value right-aligned, its unit.
fn sparks(series: &[Series], unit: &str, w: usize, c: &Cls) -> Vec<Line> {
    let lw = (series.iter().map(|s| chars(&s.label)).max().unwrap_or(0) + 2).min(16);
    let last: Vec<String> = series
        .iter()
        .map(|s| s.values.last().map(|v| num(*v)).unwrap_or_default())
        .collect();
    let vw = last.iter().map(|v| chars(v)).max().unwrap_or(0).max(2);
    let uw = if unit.is_empty() { 0 } else { chars(unit) + 1 };
    let room = w.saturating_sub(2 + lw + 2 + vw + uw).max(1);
    series
        .iter()
        .zip(&last)
        .map(|(s, v)| {
            let vals = if s.values.len() > room {
                resample(&s.values, room)
            } else {
                s.values.clone()
            };
            let mut l = vec![
                sp(2),
                t(ps(&s.label, lw), if c.dim { "dd" } else { "i" }),
                t(spark(&vals), c.bar),
                sp((2 + room - vals.len().min(room)) as isize),
                t(pr(v, vw), if c.dim { "dd" } else { "b" }),
            ];
            if uw > 0 {
                l.push(t(format!(" {unit}"), "d"));
            }
            l
        })
        .collect()
}

/// A braille ring with an arc per part, the legend beside it; a 100% stacked
/// bar where braille cannot tell the parts apart (no colour) or does not fit.
fn donut(p: &ChartView, w: usize, m: bool, c: &Cls) -> Vec<Line> {
    let parts: Vec<(String, f64)> = if p.labels.is_empty() {
        p.series
            .iter()
            .map(|s| (s.label.clone(), s.values.iter().sum()))
            .collect()
    } else {
        let v = p
            .series
            .first()
            .map(|s| s.values.as_slice())
            .unwrap_or_default();
        p.labels
            .iter()
            .enumerate()
            .map(|(i, l)| (l.clone(), v.get(i).copied().unwrap_or(0.0).max(0.0)))
            .collect()
    };
    let total: f64 = parts.iter().map(|p| p.1).sum();
    let share = |v: f64| {
        if total > 0.0 {
            (v / total * 100.0).round()
        } else {
            0.0
        }
    };
    let nw = parts
        .iter()
        .map(|p| chars(&p.0))
        .max()
        .unwrap_or(0)
        .clamp(4, 12);
    let leg = |i: usize| -> Line {
        vec![
            t(
                if m { pat(i).to_string() } else { "■".into() },
                if m { "i" } else { c.part(i) },
            ),
            t(format!(" {}", ps(&parts[i].0, nw)), "d"),
            t(pr(&format!("{}%", share(parts[i].1)), 5), c.val),
        ]
    };
    if m || w < 2 + 12 + 3 + 1 + nw + 6 {
        let bw = w.saturating_sub(4).clamp(1, 40);
        let (mut cum, mut prev) = (0.0, 0usize);
        let mut bar = vec![sp(2)];
        for (i, (_, v)) in parts.iter().enumerate() {
            cum += v;
            let e = if total > 0.0 {
                ((cum / total) * bw as f64).round() as usize
            } else {
                0
            };
            if e > prev {
                let ch = if m { pat(i) } else { '█' };
                bar.push(t(
                    ch.to_string().repeat(e - prev),
                    if m { "i" } else { c.part(i) },
                ));
                prev = e;
            }
        }
        let mut out = vec![bar, vec![]];
        out.extend((0..parts.len()).map(|i| [vec![sp(2)], leg(i)].concat()));
        return out;
    }
    let mut cv = Canvas::new(12, 6);
    let cc = 11.5_f64;
    let mut cum = 0.0;
    let edges: Vec<f64> = parts
        .iter()
        .map(|(_, v)| {
            cum += v;
            if total > 0.0 { cum / total } else { 1.0 }
        })
        .collect();
    for y in 0..24 {
        for x in 0..24 {
            let (fx, fy) = (f64::from(x), f64::from(y));
            let d = (fx - cc).hypot(fy - cc);
            if !(7.4..=11.9).contains(&d) {
                continue;
            }
            let a = ((fx - cc).atan2(cc - fy) / std::f64::consts::TAU + 1.0) % 1.0;
            let k = edges
                .iter()
                .position(|e| a < *e)
                .unwrap_or(parts.len().saturating_sub(1));
            cv.set(fx, fy, c.part(k));
        }
    }
    let mut out: Vec<Line> = (0..6)
        .map(|r| {
            let mut l = vec![sp(2)];
            l.extend(cv.row(r, "dd"));
            if r > 0 && r - 1 < parts.len().min(4) {
                l.push(sp(3));
                l.extend(leg(r - 1));
            }
            l
        })
        .collect();
    out.extend((4..parts.len()).map(|i| [vec![sp(2 + 12 + 3)], leg(i)].concat()));
    out
}

/// One value against its maximum (`values: [value, max]`, max 100 when
/// absent): eighths over a `░` track, the value and its share right-aligned.
fn gauges(series: &[Series], unit: &str, w: usize, c: &Cls) -> Vec<Line> {
    let mut out = Vec::new();
    for (k, s) in series.iter().enumerate() {
        let v = s.values.first().copied().unwrap_or(0.0);
        let max = s.values.get(1).copied().unwrap_or(100.0);
        let share = if max > 0.0 {
            (v / max).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let text = format!("{} / {}{unit}", num(v), num(max));
        let vw = chars(&text);
        let bw = w.saturating_sub(2 + 2 + vw + 2 + 4).clamp(4, 40);
        let f = share * bw as f64;
        let mut full = f.floor() as usize;
        let mut e = ((f - full as f64) * 8.0).round() as usize;
        if e == 8 {
            full += 1;
            e = 0;
        }
        let mut fill = "█".repeat(full);
        if e > 0 {
            fill.push(E8[e]);
        }
        let track = bw.saturating_sub(full + usize::from(e > 0));
        if k > 0 {
            out.push(vec![]);
        }
        out.push(vec![sp(2), t(&s.label, if c.dim { "dd" } else { "i" })]);
        out.push(vec![
            sp(2),
            t(fill, c.bar),
            t("░".repeat(track), "dd"),
            sp(2),
            t(text, c.val),
            sp(2),
            t(
                pr(
                    &format!(
                        "{}%",
                        if max > 0.0 {
                            (v / max * 100.0).round()
                        } else {
                            0.0
                        }
                    ),
                    4,
                ),
                if c.dim { "dd" } else { "b" },
            ),
        ]);
    }
    out
}

/// Draw a chart.
#[must_use]
pub fn chart(p: &ChartView, w: usize, m: bool) -> Vec<Item> {
    items(chart_lines(p, w, m))
}

/// A chart's rows, each cut to `w`.
#[must_use]
pub fn chart_lines(p: &ChartView, w: usize, m: bool) -> Vec<Line> {
    let c = Cls::of(p.dim);
    let unit = p.unit.as_deref().unwrap_or("");
    let head = |out: &mut Vec<Line>| {
        if let Some(ti) = &p.title {
            out.push(vec![t(ti, if p.dim { "d" } else { "b" })]);
        }
    };
    let mut out: Vec<Line> = Vec::new();
    if p.series.iter().all(|s| s.values.is_empty()) {
        head(&mut out);
        out.push(vec![sp(2), t("nothing to show", "d")]);
        return out.into_iter().map(|l| hfit(l, w)).collect();
    }
    match p.kind {
        ChartKind::Line => out = lines(p, w, m, false, &c),
        ChartKind::Area => out = lines(p, w, m, true, &c),
        ChartKind::Scatter => out = scatter(p, w, m, &c),
        _ => {
            head(&mut out);
            match p.kind {
                ChartKind::Columns => {
                    for (k, s) in p.series.iter().enumerate() {
                        if p.series.len() > 1 {
                            if k > 0 {
                                out.push(vec![]);
                            }
                            out.push(vec![sp(2), t(&s.label, "d")]);
                        }
                        out.extend(columns(&p.labels, &s.values, w, &c));
                    }
                }
                ChartKind::Stacked => {
                    out.extend(stacked(&p.labels, &p.series, unit, w, m, &c));
                }
                ChartKind::Sparkline => out.extend(sparks(&p.series, unit, w, &c)),
                ChartKind::Donut => out.extend(donut(p, w, m, &c)),
                ChartKind::Gauge => out.extend(gauges(&p.series, unit, w, &c)),
                // Bars, and any kind a newer host sends: one value per label.
                _ => {
                    for (k, s) in p.series.iter().enumerate() {
                        if p.series.len() > 1 {
                            if k > 0 {
                                out.push(vec![]);
                            }
                            out.push(vec![sp(2), t(&s.label, "d")]);
                        }
                        out.extend(bars(&p.labels, &s.values, unit, w, &c));
                    }
                }
            }
        }
    }
    out.into_iter().map(|l| hfit(l, w)).collect()
}

// ── raster ──────────────────────────────────────────────────────────────────

/// A raster's view model: the surface's fields, plus the client's `dim`.
#[derive(Clone, Debug, Deserialize)]
pub struct RasterView {
    /// Width, in pixels.
    pub w: u16,
    /// Height, in pixels.
    pub h: u16,
    /// `w * h` packed colours, row by row.
    #[serde(default)]
    pub cells: Vec<u32>,
    /// Row and column names.
    #[serde(default)]
    pub labels: Option<RasterLabels>,
    /// What the colours mean.
    #[serde(default)]
    pub legend: Option<Vec<LegendItem>>,
    /// What it shows, in words.
    #[serde(default)]
    pub alt: String,
    /// Drawn dim: its turn was rewound.
    #[serde(default, deserialize_with = "de_flag")]
    pub dim: bool,
}

/// The `rgb:` class of a half-block: `top` in front, `bot` behind.
#[must_use]
pub fn rgb_class(top: u32, bot: Option<u32>) -> String {
    match bot {
        Some(b) => format!("rgb:{:06x}:{:06x}", top & 0xff_ffff, b & 0xff_ffff),
        None => format!("rgb:{:06x}", top & 0xff_ffff),
    }
}

/// Parse an `rgb:` class: the foreground, then the background if any.
#[must_use]
pub fn parse_rgb(cls: &str) -> Option<(u32, Option<u32>)> {
    let rest = cls
        .split_whitespace()
        .find_map(|c| c.strip_prefix("rgb:"))?;
    let mut it = rest.split(':');
    let fg = u32::from_str_radix(it.next()?, 16).ok()?;
    let bg = it.next().and_then(|b| u32::from_str_radix(b, 16).ok());
    Some((fg, bg))
}

fn lum(c: u32) -> f64 {
    let (r, g, b) = (
        f64::from((c >> 16) & 0xff),
        f64::from((c >> 8) & 0xff),
        f64::from(c & 0xff),
    );
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}

/// A pixel as a glyph, for mono: its legend step (`·` the first, then
/// `░▒▓█`), or its brightness where there is no legend.
fn glyph(c: u32, legend: Option<&[LegendItem]>) -> char {
    const STEPS: [char; 5] = ['·', '░', '▒', '▓', '█'];
    if let Some(i) =
        legend.and_then(|l| l.iter().position(|x| x.colour & 0xff_ffff == c & 0xff_ffff))
    {
        return STEPS[i.min(4)];
    }
    STEPS[(lum(c) * 4.0).round().clamp(0.0, 4.0) as usize]
}

/// Draw a raster.
#[must_use]
pub fn raster(p: &RasterView, w: usize, m: bool) -> Vec<Item> {
    items(raster_lines(p, w, m))
}

/// A raster's rows, each cut to `w`. Over the cap, or short of cells (the
/// host refuses both), its `alt`.
#[must_use]
pub fn raster_lines(p: &RasterView, w: usize, m: bool) -> Vec<Line> {
    let (pw, ph) = (usize::from(p.w), usize::from(p.h));
    let ok = pw > 0
        && ph > 0
        && pw <= usize::from(orrery_proto::surface::RASTER_MAX_W)
        && ph <= usize::from(orrery_proto::surface::RASTER_MAX_H)
        && p.cells.len() == pw * ph;
    if !ok {
        return para(vec![g(m, "▦", "raster", "d"), sp(1)], &p.alt, w, "i", None);
    }
    let px = |r: usize, c: usize| p.cells[r * pw + c];
    let rows = p
        .labels
        .as_ref()
        .map(|l| l.rows.as_slice())
        .filter(|r| !r.is_empty());
    let cols = p
        .labels
        .as_ref()
        .map(|l| l.cols.as_slice())
        .filter(|c| !c.is_empty());
    let legend = p.legend.as_deref();
    let rc = if p.dim { "dd" } else { "d" };
    let mut out: Vec<Line> = Vec::new();
    let cols_row = |lead: usize, span: usize| -> Line {
        let cs = cols.unwrap_or_default();
        let a = cs.first().cloned().unwrap_or_default();
        let b = if cs.len() > 1 {
            cs.last().cloned().unwrap_or_default()
        } else {
            String::new()
        };
        vec![
            sp(lead as isize),
            t(&a, "d"),
            sp(span.saturating_sub(chars(&a) + chars(&b)) as isize),
            t(&b, "d"),
        ]
    };
    if m || p.dim {
        // No colour to split a cell with: one pixel a cell (two when it fits),
        // its legend step as a pattern.
        let lw = if rows.is_some() { 10 } else { 2 };
        let two = lw + pw * 2 <= w;
        if cols.is_some() {
            out.push(cols_row(lw, if two { pw * 2 } else { pw }));
        }
        for r in 0..ph {
            let name = rows
                .and_then(|n| n.get(r))
                .map_or_else(|| " ".repeat(lw), |n| ps(n, lw));
            let body: String = (0..pw)
                .map(|c| {
                    let gch = glyph(px(r, c), legend);
                    if two {
                        format!("{gch} ")
                    } else {
                        gch.to_string()
                    }
                })
                .collect();
            out.push(vec![t(name, rc), t(body, if p.dim { "dd" } else { "i" })]);
        }
        if let Some(l) = legend {
            const STEPS: [char; 5] = ['·', '░', '▒', '▓', '█'];
            let text = l
                .iter()
                .enumerate()
                .map(|(i, x)| format!("{} {}", STEPS[i.min(4)], x.label))
                .collect::<Vec<_>>()
                .join("  ");
            out.push(vec![sp(lw as isize), t(text, "d")]);
        }
        return out.into_iter().map(|l| hfit(l, w)).collect();
    }
    let lead = if rows.is_some() { 12 } else { 2 };
    if cols.is_some() {
        out.push(cols_row(lead, pw));
    }
    for r in (0..ph).step_by(2) {
        let mut cells: Line = Vec::with_capacity(pw);
        for c in 0..pw {
            let bot = (r + 1 < ph).then(|| px(r + 1, c));
            cells.push(t("▀", &rgb_class(px(r, c), bot)));
        }
        let mut l: Line = match rows {
            Some(n) => vec![
                t("▀ ", "dd"),
                t(ps(n.get(r).map_or("", String::as_str), 8), rc),
                sp(2),
            ],
            None => vec![sp(lead as isize)],
        };
        l.extend(cells);
        if let Some(below) = rows.and_then(|n| n.get(r + 1)) {
            l.extend([sp(2), t("▄ ", "dd"), t(below, rc)]);
        }
        out.push(l);
    }
    if let Some(l) = legend {
        let mut row = vec![sp(lead as isize)];
        for (i, x) in l.iter().enumerate() {
            row.push(t("■", &rgb_class(x.colour, None)));
            row.push(t(
                format!(" {}{}", x.label, if i + 1 < l.len() { "  " } else { "" }),
                "d",
            ));
        }
        out.push(row);
    }
    out.into_iter().map(|l| hfit(l, w)).collect()
}

// ── image ───────────────────────────────────────────────────────────────────

/// An image's view model: the surface's fields, plus the client's `dim`.
#[derive(Clone, Debug, Deserialize)]
pub struct ImageView {
    /// `image/png`, …
    #[serde(default)]
    pub mime: String,
    /// The bytes, base64.
    #[serde(default)]
    pub data: String,
    /// What it shows, in words.
    #[serde(default)]
    pub alt: String,
    /// The caption.
    #[serde(default)]
    pub title: Option<String>,
    /// Width in pixels.
    #[serde(default)]
    pub w: Option<u32>,
    /// Height in pixels.
    #[serde(default)]
    pub h: Option<u32>,
    /// Drawn dim: its turn was rewound (a picture cannot dim: its alt line).
    #[serde(default, deserialize_with = "de_flag")]
    pub dim: bool,
}

/// The zero-width run that opens an image's box: its class is this, then
/// `<cols>x<rows>:<key>`; [`picture`] gives the bytes for the key.
pub const IMAGE_MARK: &str = "\u{E030}img:";

/// The widest an image's box is, in cells.
pub const IMAGE_MAX_COLS: usize = 32;

struct Pictures {
    /// The mime types this terminal shows: `image/png`, or `image/` for all.
    shows: Vec<String>,
    /// Recently drawn images, by key: (key, mime, data).
    recent: VecDeque<(String, String, std::sync::Arc<str>)>,
}

static PICTURES: Mutex<Pictures> = Mutex::new(Pictures {
    shows: Vec::new(),
    recent: VecDeque::new(),
});

/// The client says which images its terminal draws (a prefix: `image/png`,
/// or `image/` for any); empty, every image is its `alt`.
pub fn show_images(mimes: &[&str]) {
    let mut g = PICTURES.lock().unwrap_or_else(PoisonError::into_inner);
    g.shows = mimes.iter().map(|m| (*m).to_owned()).collect();
}

fn shows(mime: &str) -> bool {
    let g = PICTURES.lock().unwrap_or_else(PoisonError::into_inner);
    g.shows.iter().any(|p| mime.starts_with(p.as_str()))
}

/// The image a box's mark names: its mime and its base64 data.
#[must_use]
pub fn picture(key: &str) -> Option<(String, std::sync::Arc<str>)> {
    let g = PICTURES.lock().unwrap_or_else(PoisonError::into_inner);
    g.recent
        .iter()
        .find(|(k, _, _)| k == key)
        .map(|(_, m, d)| (m.clone(), d.clone()))
}

fn remember(mime: &str, data: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    data.hash(&mut h);
    let key = format!("{:x}", h.finish());
    let mut g = PICTURES.lock().unwrap_or_else(PoisonError::into_inner);
    if !g.recent.iter().any(|(k, _, _)| *k == key) {
        // shortcut: the 16 most recent images only; an older one still on
        // screen draws as a blank box until it is drawn again.
        if g.recent.len() >= 16 {
            g.recent.pop_front();
        }
        g.recent
            .push_back((key.clone(), mime.to_owned(), data.into()));
    }
    key
}

fn kb(data: &str) -> String {
    let bytes = data.trim_end_matches('=').len() * 3 / 4;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", ((bytes as f64 / 1024.0).round() as usize).max(1))
    }
}

/// Its box in cells: as wide as it is (8 px a cell) up to [`IMAGE_MAX_COLS`]
/// and the width, as tall as its aspect says (a cell is twice as tall as wide).
#[must_use]
pub fn image_box(pw: Option<u32>, ph: Option<u32>, w: usize) -> (usize, usize) {
    let cols = pw
        .map_or(IMAGE_MAX_COLS, |x| (x as usize).div_ceil(8))
        .clamp(1, IMAGE_MAX_COLS.min(w.max(1)));
    let aspect = match (pw, ph) {
        (Some(a), Some(b)) if a > 0 => f64::from(b) / f64::from(a),
        _ => 10.0 / 16.0,
    };
    (cols, ((cols as f64 * aspect / 2.0).round() as usize).max(1))
}

/// Draw an image.
#[must_use]
pub fn image(p: &ImageView, w: usize, m: bool) -> Vec<Item> {
    items(image_lines(p, w, m))
}

/// An image's rows: a reserved box and its caption where this terminal shows
/// it, else `▧ title · size` and its `alt`.
#[must_use]
pub fn image_lines(p: &ImageView, w: usize, m: bool) -> Vec<Line> {
    let name = p.title.clone().unwrap_or_else(|| "image".into());
    let dims =
        p.w.zip(p.h)
            .map(|(a, b)| format!(" · {a}×{b}"))
            .unwrap_or_default();
    if !m && !p.dim && !p.data.is_empty() && shows(&p.mime) {
        let (cols, rows) = image_box(p.w, p.h, w);
        let key = remember(&p.mime, &p.data);
        let mut out: Vec<Line> = vec![vec![
            t("", &format!("{IMAGE_MARK}{cols}x{rows}:{key}")),
            sp(cols as isize),
        ]];
        out.extend((1..rows).map(|_| vec![sp(cols as isize)]));
        out.push(hfit(
            vec![t(&name, "d"), t(format!("{dims} · {}", kb(&p.data)), "d")],
            w,
        ));
        return out;
    }
    // Matches `@getorrery/cells`: `▧ title-or-mime · dims (60+ cols) · size`.
    let label = p.title.clone().unwrap_or_else(|| p.mime.clone());
    let head = format!(
        " {label}{} · {}",
        if w < 60 { "" } else { dims.as_str() },
        kb(&p.data)
    );
    let mut out = vec![hfit(vec![g(m, "▧", "image", "d"), t(head, "d")], w)];
    out.extend(para(
        vec![sp(2)],
        &p.alt,
        w,
        if p.dim { "dd" } else { "i" },
        None,
    ));
    if p.dim {
        out = out.into_iter().map(dim).collect();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{len, plain};

    fn view(kind: ChartKind, labels: &[&str], values: &[f64]) -> ChartView {
        ChartView {
            kind,
            title: Some("t".into()),
            unit: None,
            series: vec![Series {
                label: "s".into(),
                values: values.to_vec(),
            }],
            labels: labels.iter().map(|s| (*s).to_owned()).collect(),
            dim: false,
        }
    }

    #[test]
    fn bars_put_values_right_aligned_in_their_own_column() {
        let rows = chart_lines(
            &view(ChartKind::Bars, &["a", "bbb"], &[7.0, 12.0]),
            60,
            false,
        );
        let text: Vec<String> = rows.iter().map(|r| plain(r)).collect();
        assert_eq!(text[0], "t");
        assert!(
            text[1].ends_with(" 7") && text[2].ends_with("12"),
            "{text:?}"
        );
        assert_eq!(chars(&text[1]), chars(&text[2]));
    }

    #[test]
    fn every_kind_draws_within_the_width_in_colour_and_mono() {
        for kind in [
            ChartKind::Bars,
            ChartKind::Columns,
            ChartKind::Stacked,
            ChartKind::Line,
            ChartKind::Area,
            ChartKind::Scatter,
            ChartKind::Sparkline,
            ChartKind::Donut,
            ChartKind::Gauge,
        ] {
            for (w, m) in [(80, false), (40, false), (40, true), (24, false)] {
                let rows = chart_lines(
                    &view(kind, &["a", "b", "c", "d"], &[1.0, 5.0, 3.0, 8.0]),
                    w,
                    m,
                );
                assert!(rows.len() > 1, "{kind:?}");
                assert!(
                    rows.iter().all(|r| len(r) <= w),
                    "{kind:?} at {w}: {:?}",
                    rows.iter().map(|r| plain(r)).collect::<Vec<_>>()
                );
            }
        }
    }

    #[test]
    fn a_raster_is_two_pixels_a_cell_and_patterns_in_mono() {
        let p = RasterView {
            w: 2,
            h: 2,
            cells: vec![0xff0000, 0x00ff00, 0x0000ff, 0xffffff],
            labels: None,
            legend: None,
            alt: "x".into(),
            dim: false,
        };
        let rows = raster_lines(&p, 40, false);
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0]
                .iter()
                .any(|s| matches!(s, Seg::T(x, c) if x == "▀" && c == "rgb:ff0000:0000ff"))
        );
        let mono = raster_lines(&p, 40, true);
        assert_eq!(mono.len(), 2);
        assert_eq!(
            parse_rgb("rgb:ff0000:0000ff"),
            Some((0xff0000, Some(0x0000ff)))
        );
    }

    #[test]
    fn an_image_is_its_alt_unless_the_terminal_shows_it() {
        let p = ImageView {
            mime: "image/png".into(),
            data: "iVBORw0KGgo=".into(),
            alt: "a cat".into(),
            title: None,
            w: Some(256),
            h: Some(160),
            dim: false,
        };
        let rows = image_lines(&p, 40, false);
        assert!(plain(&rows[1]).contains("a cat"));
        assert_eq!(image_box(Some(1280), Some(800), 80), (32, 10));
    }
}
