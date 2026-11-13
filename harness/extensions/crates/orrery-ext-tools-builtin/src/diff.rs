//! The line diff `write` and `edit` show: the file before and after, as the
//! core `diff` surface (`path` + hunks), so every client draws the change the
//! way it draws any diff: the chat's edit card, ratatui and Ink alike.
//!
//! Small and dependency-free on purpose: an extension crate may not pull a
//! kernel crate, and the diff only has to be right, not minimal at any size.
//! The changed middle (after the common head and tail) is aligned by a line
//! LCS while it is at most [`LCS_CELLS`] cells; past that it is shown as one
//! remove block and one add block, which is still a correct diff.

use orrery_proto::{DiffLine, DiffLineKind, Hunk};

/// Unchanged lines kept around each change, as `git diff` does.
const CONTEXT: usize = 3;

/// The largest middle (old lines x new lines) aligned line by line.
const LCS_CELLS: usize = 4_000_000;

/// The hunks that turn `old` into `new`. Empty when they are equal. A new
/// file is `old = ""`: one hunk at `-0,0`, every line an addition.
#[must_use]
pub(crate) fn hunks(old: &str, new: &str) -> Vec<Hunk> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let ops = script(&a, &b);
    group(&ops, &a, &b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Same(usize, usize),
    Del(usize),
    Add(usize),
}

fn script(a: &[&str], b: &[&str]) -> Vec<Op> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (am, bm) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let mut ops: Vec<Op> = (0..head).map(|i| Op::Same(i, i)).collect();
    if am.len().saturating_mul(bm.len()) <= LCS_CELLS {
        ops.extend(lcs(am, bm).into_iter().map(|op| match op {
            Op::Same(i, j) => Op::Same(head + i, head + j),
            Op::Del(i) => Op::Del(head + i),
            Op::Add(j) => Op::Add(head + j),
        }));
    } else {
        ops.extend((0..am.len()).map(|i| Op::Del(head + i)));
        ops.extend((0..bm.len()).map(|j| Op::Add(head + j)));
    }
    ops.extend((0..tail).map(|k| Op::Same(a.len() - tail + k, b.len() - tail + k)));
    ops
}

/// The classic LCS table; removals before additions within a change.
fn lcs(a: &[&str], b: &[&str]) -> Vec<Op> {
    let (n, m) = (a.len(), b.len());
    let mut t = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[at(i, j)] = if a[i] == b[j] {
                t[at(i + 1, j + 1)] + 1
            } else {
                t[at(i + 1, j)].max(t[at(i, j + 1)])
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut ops = Vec::with_capacity(n + m);
    while i < n && j < m {
        if a[i] == b[j] {
            ops.push(Op::Same(i, j));
            i += 1;
            j += 1;
        } else if t[at(i + 1, j)] >= t[at(i, j + 1)] {
            ops.push(Op::Del(i));
            i += 1;
        } else {
            ops.push(Op::Add(j));
            j += 1;
        }
    }
    ops.extend((i..n).map(Op::Del));
    ops.extend((j..m).map(Op::Add));
    ops
}

/// Cut the script into hunks with [`CONTEXT`] lines of context.
fn group(ops: &[Op], a: &[&str], b: &[&str]) -> Vec<Hunk> {
    let changed: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| !matches!(op, Op::Same(..)))
        .map(|(k, _)| k)
        .collect();
    let Some(&first) = changed.first() else {
        return Vec::new();
    };
    // Ranges of `ops`, merged when their context would touch.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut start = first.saturating_sub(CONTEXT);
    let mut end = (first + CONTEXT + 1).min(ops.len());
    for &k in &changed[1..] {
        let lo = k.saturating_sub(CONTEXT);
        if lo > end {
            ranges.push((start, end));
            start = lo;
        }
        end = (k + CONTEXT + 1).min(ops.len());
    }
    ranges.push((start, end));

    // Hunks come in order, so the counters carry on from the last hunk.
    let (mut old_at, mut new_at, mut done) = (0usize, 0usize, 0usize);
    ranges
        .into_iter()
        .map(|(lo, hi)| {
            // Where this hunk starts in each file: the lines every earlier op
            // consumed.
            for op in &ops[done..lo] {
                match op {
                    Op::Same(..) => {
                        old_at += 1;
                        new_at += 1;
                    }
                    Op::Del(_) => old_at += 1,
                    Op::Add(_) => new_at += 1,
                }
            }
            done = lo;
            let mut lines = Vec::with_capacity(hi - lo);
            let (mut old_lines, mut new_lines) = (0u64, 0u64);
            for op in &ops[lo..hi] {
                let (kind, text) = match *op {
                    Op::Same(i, _) => {
                        old_lines += 1;
                        new_lines += 1;
                        (DiffLineKind::Context, a[i])
                    }
                    Op::Del(i) => {
                        old_lines += 1;
                        (DiffLineKind::Remove, a[i])
                    }
                    Op::Add(j) => {
                        new_lines += 1;
                        (DiffLineKind::Add, b[j])
                    }
                };
                lines.push(DiffLine {
                    kind,
                    text: text.to_owned(),
                });
            }
            // `git diff`'s convention: an empty side starts at 0.
            let start = |at: usize, n: u64| at as u64 + u64::from(n > 0);
            Hunk {
                old_start: start(old_at, old_lines),
                old_lines,
                new_start: start(new_at, new_lines),
                new_lines,
                lines,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(h: &[Hunk]) -> Vec<String> {
        h.iter()
            .flat_map(|h| {
                let head = format!(
                    "@@ -{},{} +{},{} @@",
                    h.old_start, h.old_lines, h.new_start, h.new_lines
                );
                std::iter::once(head).chain(h.lines.iter().map(|l| {
                    let sign = match l.kind {
                        DiffLineKind::Add => '+',
                        DiffLineKind::Remove => '-',
                        _ => ' ',
                    };
                    format!("{sign}{}", l.text)
                }))
            })
            .collect()
    }

    #[test]
    fn equal_texts_have_no_hunks() {
        assert!(hunks("a\nb\n", "a\nb\n").is_empty());
    }

    #[test]
    fn a_new_file_is_all_additions_from_zero() {
        assert_eq!(
            render(&hunks("", "x\ny\n")),
            ["@@ -0,0 +1,2 @@", "+x", "+y"]
        );
    }

    #[test]
    fn one_changed_line_keeps_three_lines_of_context() {
        let old = "1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = "1\n2\n3\n4\nFIVE\n6\n7\n8\n9\n";
        assert_eq!(
            render(&hunks(old, new)),
            [
                "@@ -2,7 +2,7 @@",
                " 2",
                " 3",
                " 4",
                "-5",
                "+FIVE",
                " 6",
                " 7",
                " 8"
            ]
        );
    }

    #[test]
    fn far_apart_changes_are_two_hunks() {
        let old: String = (1..=20).map(|n| format!("{n}\n")).collect();
        let new = old
            .replacen("2\n", "two\n", 1)
            .replacen("19\n", "nineteen\n", 1);
        let h = hunks(&old, &new);
        assert_eq!(h.len(), 2, "{:?}", render(&h));
        assert_eq!((h[1].old_start, h[1].new_start), (16, 16));
    }

    #[test]
    fn two_hundred_hunks_start_at_their_counted_lines() {
        // 200 one-line changes, ten lines apart: each its own hunk.
        let old: String = (0..2_010).map(|n| format!("{n}\n")).collect();
        let mut new = old.clone();
        for k in 0..200 {
            new = new.replacen(&format!("\n{}\n", 10 * k + 5), &format!("\nX{k}\n"), 1);
        }
        let h = hunks(&old, &new);
        assert_eq!(h.len(), 200);
        // Change k is 0-based line 10k+5, so its hunk starts 3 lines earlier: 1-based 10k+3.
        for k in [0usize, 99, 199] {
            assert_eq!(h[k].old_start, (10 * k + 3) as u64, "hunk {k}");
            assert_eq!(h[k].new_start, (10 * k + 3) as u64, "hunk {k}");
        }
    }

    #[test]
    fn emptying_a_file_removes_every_line() {
        assert_eq!(
            render(&hunks("a\nb\n", "")),
            ["@@ -1,2 +0,0 @@", "-a", "-b"]
        );
    }
}
