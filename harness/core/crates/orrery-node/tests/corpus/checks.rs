//! The checks, one function each: a fixture in, `Err(the first difference)` out. Every check compares against
//! STRAIGHT: a client's terminal fed the whole recording in one go.

use super::fixtures::{Fixture, Target};
use super::screens::{Client, Ignore, Screen, View, Vt100Screen, diff, line};

pub type Check = fn(&Fixture) -> Result<(), String>;

/// Every check, by name.
pub const ALL: &[(&str, Check)] = &[
    ("straight", straight),
    ("cuts", cuts),
    ("snapshot", snapshot),
    ("resync", resync),
    ("size", size),
    ("title", title),
    ("mid_sequence", mid_sequence),
    ("scrollback", scrollback),
];

/// A snapshot is not asked to carry the title: `title` checks it alone.
const NO_TITLE: Ignore = Ignore { title: true };

impl Target for Vt100Screen {
    fn feed(&mut self, bytes: &[u8]) {
        Screen::feed(self, bytes);
    }
    fn resize(&mut self, cols: u16, rows: u16) {
        Screen::resize(self, cols, rows);
    }
}
impl Target for Client {
    fn feed(&mut self, bytes: &[u8]) {
        Client::feed(self, bytes);
    }
    fn resize(&mut self, cols: u16, rows: u16) {
        Client::resize(self, cols, rows);
    }
}

/// The seed every random choice starts from: `CORPUS_SEED` or a fixed one, mixed with the fixture's name.
pub fn seed(fx: &Fixture) -> u64 {
    let base = std::env::var("CORPUS_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0x5eed_0166);
    fx.name
        .bytes()
        .fold(base, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
}
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n.max(1) as u64) as usize
    }
    /// `n` sorted offsets inside `1..len`.
    fn offsets(&mut self, n: usize, len: usize) -> Vec<usize> {
        let mut v: Vec<usize> = (0..n)
            .map(|_| 1 + self.below(len.saturating_sub(1)))
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    /// `n` sorted offsets picked from `from`.
    fn pick(&mut self, n: usize, from: &[usize]) -> Vec<usize> {
        if from.is_empty() {
            return Vec::new();
        }
        let mut v: Vec<usize> = (0..n).map(|_| from[self.below(from.len())]).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

fn client_to(fx: &Fixture, to: usize) -> Client {
    let mut c = Client::new(fx.cols, fx.rows);
    fx.play(&mut c, 0, to);
    c
}
fn node_to(fx: &Fixture, to: usize) -> Vt100Screen {
    let mut n = Vt100Screen::new(fx.cols, fx.rows);
    fx.play(&mut n, 0, to);
    n
}
/// A fresh client of the node's size, drawn from the node's snapshot.
fn from_snapshot(node: &mut Vt100Screen) -> Client {
    let (c, r) = node.size();
    let mut client = Client::new(c, r);
    client.feed(&node.snapshot(500));
    client
}
fn expect(want: &View, got: &View, ignore: Ignore, what: &str) -> Result<(), String> {
    diff(want, got, ignore).map_or(Ok(()), |d| Err(format!("{what}: {d}")))
}

/// The client fed everything at once, and the node's snapshot of everything drawn on a fresh client.
pub fn straight(fx: &Fixture) -> Result<(), String> {
    let s = client_to(fx, fx.bytes.len()).view();
    let mut node = node_to(fx, fx.bytes.len());
    expect(
        &s,
        &from_snapshot(&mut node).view(),
        NO_TITLE,
        "the snapshot of the whole recording",
    )
}

/// The same bytes cut at random places (and at every byte under 4 KiB), to the client and to the node; never
/// inside a UTF-8 character, which the node never cuts (`terminal::log::Utf8Carry`).
pub fn cuts(fx: &Fixture) -> Result<(), String> {
    let len = fx.bytes.len();
    let s = client_to(fx, len).view();
    let mut rng = Rng(seed(fx));
    let mut cuttings: Vec<Vec<usize>> = (0..5).map(|_| rng.offsets(200, len)).collect();
    if len < 4096 {
        cuttings.push((1..len).collect());
        cuttings.extend((1..len).map(|i| vec![i]));
    }
    for cut in &mut cuttings {
        cut.retain(|&k| !fx.inside_char(k));
    }
    for cut in cuttings {
        let (mut client, mut node) = (
            Client::new(fx.cols, fx.rows),
            Vt100Screen::new(fx.cols, fx.rows),
        );
        let mut at = 0;
        for &k in cut.iter().chain([&len]) {
            fx.play(&mut client, at, k);
            fx.play(&mut node, at, k);
            at = k;
        }
        let first = cut.first().copied().unwrap_or(0);
        expect(
            &s,
            &client.view(),
            Ignore::default(),
            &format!("the client, cut at {} places (first {first})", cut.len()),
        )?;
        expect(
            &s,
            &from_snapshot(&mut node).view(),
            NO_TITLE,
            &format!("the node, cut at {} places (first {first})", cut.len()),
        )?;
    }
    Ok(())
}

/// At 50 random offsets where the output is at rest (no escape sequence or character cut): a client drawn from the node's snapshot equals the straight client there, and at the end
/// once both have taken the rest.
pub fn snapshot(fx: &Fixture) -> Result<(), String> {
    let len = fx.bytes.len();
    let s = client_to(fx, len).view();
    for k in Rng(seed(fx) ^ 1).pick(50, &fx.at_rest()) {
        let mut a = client_to(fx, k);
        let mut b = from_snapshot(&mut node_to(fx, k));
        expect(
            &a.view(),
            &b.view(),
            NO_TITLE,
            &format!("right after a snapshot at byte {k}"),
        )?;
        fx.play(&mut a, k, len);
        fx.play(&mut b, k, len);
        expect(
            &s,
            &b.view(),
            NO_TITLE,
            &format!("at the end, from a snapshot at byte {k}"),
        )?;
    }
    Ok(())
}

/// Two snapshots in a row on one client (a resync drawn over what it shows), the second one twice.
pub fn resync(fx: &Fixture) -> Result<(), String> {
    let len = fx.bytes.len();
    let s = client_to(fx, len).view();
    let mut rng = Rng(seed(fx) ^ 2);
    let rest = fx.at_rest();
    for _ in 0..25 {
        let ks = rng.pick(2, &rest);
        let (Some(&k1), Some(&k2)) = (ks.first(), ks.last()) else {
            return Ok(());
        };
        let mut node = node_to(fx, k1);
        let mut b = from_snapshot(&mut node);
        fx.play(&mut b, k1, k2);
        fx.play(&mut node, k1, k2);
        let snap = node.snapshot(500);
        b.feed(&snap);
        expect(
            &client_to(fx, k2).view(),
            &b.view(),
            NO_TITLE,
            &format!("right after a resync at byte {k2} (first snapshot at {k1})"),
        )?;
        b.feed(&snap);
        fx.play(&mut b, k2, len);
        expect(
            &s,
            &b.view(),
            NO_TITLE,
            &format!("at the end, resynced at byte {k2} (first snapshot at {k1})"),
        )?;
    }
    Ok(())
}

/// A snapshot just before and just after each recorded resize, then the rest.
pub fn size(fx: &Fixture) -> Result<(), String> {
    let len = fx.bytes.len();
    let s = client_to(fx, len).view();
    let rest = fx.at_rest();
    for &(off, ..) in &fx.resizes {
        // The rest points on each side of the resize.
        let i = rest.partition_point(|&k| k < off);
        for k in [i.checked_sub(1), Some(i)]
            .into_iter()
            .flatten()
            .filter_map(|i| rest.get(i).copied())
        {
            let mut b = from_snapshot(&mut node_to(fx, k));
            fx.play(&mut b, k, len);
            expect(
                &s,
                &b.view(),
                NO_TITLE,
                &format!("from a snapshot at byte {k}, by the resize at {off}"),
            )?;
        }
    }
    Ok(())
}

/// The title the program set last comes back with a snapshot.
pub fn title(fx: &Fixture) -> Result<(), String> {
    let want = client_to(fx, fx.bytes.len()).view().title;
    let got = from_snapshot(&mut node_to(fx, fx.bytes.len())).view().title;
    if want == got {
        Ok(())
    } else {
        Err(format!("title: want {want:?}, got {got:?}"))
    }
}

/// A snapshot taken while an escape sequence or a character is cut (a read can end anywhere): the client must
/// not see the sequence's rest as text.
pub fn mid_sequence(fx: &Fixture) -> Result<(), String> {
    let len = fx.bytes.len();
    let s = client_to(fx, len).view();
    let rest = fx.at_rest();
    let cut: Vec<usize> = (1..len)
        .filter(|k| rest.binary_search(k).is_err() && !fx.inside_char(*k))
        .collect();
    for k in Rng(seed(fx) ^ 3).pick(50, &cut) {
        let mut b = from_snapshot(&mut node_to(fx, k));
        fx.play(&mut b, k, len);
        expect(
            &s,
            &b.view(),
            NO_TITLE,
            &format!("at the end, from a snapshot inside a sequence at byte {k}"),
        )?;
    }
    Ok(())
}

/// A snapshot's scrollback equals the straight run's last 500 scrollback lines, cell for cell.
pub fn scrollback(fx: &Fixture) -> Result<(), String> {
    let len = fx.bytes.len();
    let want = client_to(fx, len).scrollback();
    let want = &want[want.len().saturating_sub(500)..];
    let got = from_snapshot(&mut node_to(fx, len)).scrollback();
    if got.len() != want.len() {
        return Err(format!(
            "scrollback: want {} lines, got {}",
            want.len(),
            got.len()
        ));
    }
    match (0..want.len()).find(|&i| want[i] != got[i]) {
        None => Ok(()),
        Some(i) => Err(format!(
            "scrollback line {i} of {}:
  want {:?}
  got  {:?}
  first cell that differs: {:?}",
            want.len(),
            line(&want[i]),
            line(&got[i]),
            want[i].iter().zip(&got[i]).find(|(a, b)| a != b)
        )),
    }
}
