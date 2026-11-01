//! The fullscreen layout: `layout(fullscreen) → banner (as the thread's first
//! item) → thread → dock → consent → input → footer`.
//!
//! The host declares which regions exist and their order; this is how a
//! terminal client fills a screen of `W × H` with them. Everything under the
//! thread keeps its rows; the thread gets the rest. The last column is the
//! scroll track, reserved whether or not it shows, so nothing reflows when it
//! appears. A block that starts above the view (the banner's logo) is cut to
//! blank rows rather than drawn half.

use serde::Deserialize;
use serde_json::Value;

use crate::el::chrome::{FooterView, footer_lines, new_pill};
use crate::el::{self, BadProps};
use crate::{Item, Line, flow_items, pad, soft, t};

/// One element in a region: its id and its props.
#[derive(Clone, Debug, Deserialize)]
pub struct Part {
    /// The element (`banner`, `status`, `blocks` …).
    pub el: String,
    /// Its props.
    #[serde(default)]
    pub props: Value,
}

/// A whole screen.
#[derive(Clone, Debug, Deserialize)]
pub struct ScreenView {
    /// The thread, top to bottom.
    #[serde(default)]
    pub thread: Vec<Part>,
    /// The dock.
    #[serde(default)]
    pub dock: Vec<Part>,
    /// The consent bar.
    #[serde(default)]
    pub consent: Vec<Part>,
    /// The input.
    #[serde(default)]
    pub input: Vec<Part>,
    /// The footer.
    #[serde(default)]
    pub footer: Option<FooterView>,
    /// Scrolled up: the first row in view and how many items arrived below.
    #[serde(default)]
    pub scroll: Option<(usize, usize)>,
}

fn parts(ps: &[Part], w: usize, m: bool) -> Result<Vec<Item>, BadProps> {
    let mut o = Vec::new();
    for p in ps {
        o.extend(el::render(&p.el, p.props.clone(), w, m)?);
    }
    Ok(o)
}

/// Where the scroll thumb sits: first row and length, for a view of `th`
/// rows starting at `top` over `total` rows.
#[must_use]
pub fn thumb(top: usize, th: usize, total: usize) -> (usize, usize) {
    let frac = top as f64 / (total.saturating_sub(th)).max(1) as f64;
    let len = ((th * th) as f64 / total.max(1) as f64).round().max(2.0) as usize;
    let start = (frac * th.saturating_sub(len) as f64).round() as usize;
    (start, len)
}

/// The thread's rows at `cw` columns, blocks expanded into the rows they
/// cover.
///
/// # Errors
///
/// [`BadProps`] for a part whose props do not fit.
pub fn thread_rows(ps: &[Part], cw: usize, m: bool) -> Result<Vec<Item>, BadProps> {
    let mut src = Vec::new();
    for i in flow_items(soft(|| parts(ps, cw, m))?, cw) {
        let h = match &i {
            Item::Blk(b) => b.h.unwrap_or(1),
            _ => 1,
        };
        src.push(i);
        for _ in 1..h {
            src.push(Item::Skip);
        }
    }
    Ok(src)
}

/// Fill `w × h` with the screen's regions.
///
/// # Errors
///
/// [`BadProps`] for a part whose props do not fit.
pub fn compose(s: &ScreenView, w: usize, h: usize, m: bool) -> Result<Vec<Item>, BadProps> {
    let cw = w - 1;
    let mut below = parts(&s.dock, w, m)?;
    below.extend(parts(&s.consent, w, m)?);
    below.extend(parts(&s.input, w, m)?);
    if let Some(f) = &s.footer {
        below.extend(footer_lines(f, w, m).into_iter().map(Item::Line));
    }
    let th = h.saturating_sub(below.len());
    let src = thread_rows(&s.thread, cw, m)?;
    let mut trk = None;
    let mut view: Vec<Item> = if let Some((top, new)) = s.scroll {
        let mut v: Vec<Item> = src
            .iter()
            .skip(top)
            .take(th.saturating_sub(1))
            .cloned()
            .collect();
        while v.len() < th.saturating_sub(1) {
            v.push(Item::Line(vec![]));
        }
        v.push(Item::Line(new_pill(new, cw)));
        trk = Some(thumb(top, th, src.len()));
        v
    } else if src.len() > th {
        src[src.len() - th..].to_vec()
    } else {
        let mut v = src.clone();
        while v.len() < th {
            v.push(Item::Line(vec![]));
        }
        v
    };
    for i in &mut view {
        if matches!(i, Item::Skip) {
            *i = Item::Line(vec![]);
        } else {
            break;
        }
    }
    let rows = view.into_iter().enumerate().map(|(i, it)| match it {
        Item::Line(l) => {
            let tk = match trk {
                Some((s0, n)) if i >= s0 && i < s0 + n => t("┃", if m { "i" } else { "ac" }),
                Some(_) => t("│", "dd"),
                None => t(" ", ""),
            };
            let mut l: Line = pad(l, cw);
            l.push(tk);
            Item::Line(l)
        }
        other => other,
    });
    let mut o: Vec<Item> = rows.collect();
    o.extend(below);
    Ok(o)
}
