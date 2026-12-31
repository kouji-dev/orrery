//! What the app and the extensions asked the person's own agent (decision 0214): the record, and its sums for
//! Settings › Cost. This file alone writes and reads the format.
//!
//! `<home>/usage/ask.jsonl` holds one JSON object a question. Past [`FOLD_AT`] its oldest whole days become totals in
//! `<home>/usage/ask-days.jsonl`, whose first line says up to which day it goes (`folded`): a line of such a day is in
//! a total already, so a crash between the two writes never counts it twice.
//!
//! A day is the person's own: `at` is local time with its offset, and the day is its first ten characters. A number
//! nobody reported is left out, never 0.
//!
//! Limits: `ask.jsonl` can reach [`HARD`] when today and yesterday fill it; past that they fold too, and while they
//! cannot no question is added. The questions of a day folded while it runs are in the totals and in no hour of the Day
//! chart. A line that does not read goes with the days around it when they fold. Totals older than [`KEEP_DAYS`] before the last folded day are dropped. A name
//! with a space in it is not recorded.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, BufRead as _, BufReader, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;

use chrono::{DateTime, Datelike as _, Days, FixedOffset, Local, Months, NaiveDate, Timelike as _};
use orrery_config::atomic;
use orrery_proto::terminal::plain_line;
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Value, json};

use crate::cache::{Cache, file_stamp};
use crate::node::CallError;

/// Past this size the oldest days of `ask.jsonl` become totals, until it is under [`FOLD_TO`].
const FOLD_AT: u64 = 4 << 20;
const FOLD_TO: u64 = 2 << 20;
/// Past this size today and yesterday are folded too.
const HARD: u64 = 16 << 20;
/// A file over this was not written here: it is refused, not read into memory.
const READ_MAX: u64 = 32 << 20;
/// Over the longest line the app writes (four names of [`NAME_MAX`]).
const LINE_MAX: u64 = 4096;
const NAME_MAX: usize = 200;
const KEEP_DAYS: u64 = 400;
/// More tokens or dollars than one line can mean: read as not reported. Sums of them stay inside a `u64`.
const TOKENS_MAX: u64 = 1_000_000_000_000;
const COST_MAX: f64 = 1_000_000.0;
/// The names with a colour in the chart; the rest are one series.
const SERIES: usize = 4;
const PAGE: usize = 50;
/// The most callers, and models without a price, that one answer names.
const NAMED: usize = 100;

/// An id or a model's name: never a sentence, so no words of a question or an answer fit in a [`Line`].
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Name(String);

impl Name {
    /// `None` for text with a space or any other character no id has, and past 200 characters.
    #[must_use]
    pub fn new(text: &str) -> Option<Self> {
        let ok = (1..=NAME_MAX).contains(&text.len())
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.:/@[]+".contains(&b));
        ok.then(|| Self(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Who asked: `app`, or `ext:<id>`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Who(Name);

impl Who {
    #[must_use]
    pub fn app() -> Self {
        Self(Name("app".into()))
    }

    /// `None` for what is no extension id.
    #[must_use]
    pub fn ext(id: &str) -> Option<Self> {
        Self::read(&format!("ext:{id}"))
    }

    fn read(text: &str) -> Option<Self> {
        let known = text == "app" || text.strip_prefix("ext:").is_some_and(|id| !id.is_empty());
        Name::new(text).filter(|_| known).map(Self)
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// What the app itself asked for. An extension's question has none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    SessionLine,
    FolderLine,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Simple,
    Intelligent,
}

/// Who paid: the person's plan, their key, or something else (Bedrock, a base URL).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Pay {
    Plan,
    Key,
    Other,
}

/// How a question whose program started ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Ok,
    Timeout,
    Failed,
    Unreadable,
    Cancelled,
}

/// The tokens of a question. `fresh`, `cached` (read from the cache) and `written` (to it) do not overlap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
    pub fresh: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cached: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub written: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out: Option<u64>,
    /// Said by the agent's program; `false` for characters over 4.
    pub exact: bool,
}

/// One question whose program started.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Line {
    /// `chrono::Local::now().fixed_offset()`, when it was asked.
    #[serde(serialize_with = "in_seconds")]
    pub at: DateTime<FixedOffset>,
    pub who: Who,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub what: Option<What>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<Tier>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<Name>,
    /// The one that ran, not the one asked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effort: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pay: Option<Pay>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ms: Option<u64>,
    /// `None` when nothing was reported and nothing was answered to count from.
    #[serde(flatten)]
    pub tokens: Option<Tokens>,
    /// US dollars, as the agent's program named them that day.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "dollars")]
    pub cost: Option<f64>,
    pub result: Outcome,
}

fn in_seconds<S: Serializer>(at: &DateTime<FixedOffset>, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(&at.format("%Y-%m-%dT%H:%M:%S%:z"))
}

/// Sums of decimals without their binary tail (`0.30000000000000004`).
fn dollars<S: Serializer>(cost: &Option<f64>, s: S) -> Result<S::Ok, S::Error> {
    cost.map(|c| (c * 1e9).round() / 1e9).serialize(s)
}

fn count(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n <= TOKENS_MAX)
}

fn money(v: &Value) -> Option<f64> {
    v.as_f64().filter(|c| (0.0..=COST_MAX).contains(c))
}

fn name(v: &Value) -> Option<Name> {
    Name::new(v.as_str()?)
}

fn date(v: &Value) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(v.as_str()?, "%Y-%m-%d").ok()
}

impl Line {
    fn day(&self) -> NaiveDate {
        self.at.date_naive()
    }

    /// `None` for a line that does not read: no JSON, another `v`, no `at` or no `who`.
    fn read(raw: &[u8]) -> Option<Self> {
        let v: Value = serde_json::from_slice(raw).ok()?;
        if v["v"] != 1 {
            return None;
        }
        let tokens = Tokens {
            fresh: count(&v["in"]),
            cached: count(&v["cached"]),
            written: count(&v["written"]),
            out: count(&v["out"]),
            exact: v["exact"] == true,
        };
        Some(Self {
            at: DateTime::parse_from_rfc3339(v["at"].as_str()?).ok()?,
            who: Who::read(v["who"].as_str()?)?,
            what: What::deserialize(&v["what"]).ok(),
            tier: Tier::deserialize(&v["tier"]).ok(),
            agent: name(&v["agent"]),
            model: name(&v["model"]),
            effort: name(&v["effort"]),
            pay: Pay::deserialize(&v["pay"]).ok(),
            ms: v["ms"].as_u64(),
            tokens: Some(tokens).filter(|t| t.any()),
            cost: money(&v["cost"]),
            // A word a newer app added is not `ok`.
            result: Outcome::deserialize(&v["result"]).unwrap_or(Outcome::Failed),
        })
    }

    fn sums(&self) -> Sums {
        let t = self.tokens.unwrap_or_default();
        Sums {
            n: 1,
            failed: u64::from(self.result != Outcome::Ok),
            silent: u64::from(self.tokens.is_none()),
            about: u64::from(self.tokens.is_some_and(|t| !t.exact)),
            // A question that used nothing it said has nothing to price: `silent` says so.
            unpriced: u64::from(self.tokens.is_some() && self.cost.is_none()),
            fresh: t.fresh,
            cached: t.cached,
            written: t.written,
            out: t.out,
            cost: self.cost,
        }
    }
}

impl Tokens {
    fn any(&self) -> bool {
        [self.fresh, self.cached, self.written, self.out]
            .iter()
            .any(Option::is_some)
    }
}

/// What several questions add up to. A number none of them reported stays out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
struct Sums {
    n: u64,
    failed: u64,
    /// No tokens reported.
    silent: u64,
    /// Tokens counted from the length of the text.
    about: u64,
    /// Tokens, and no cost.
    unpriced: u64,
    #[serde(rename = "in", skip_serializing_if = "Option::is_none")]
    fresh: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cached: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    written: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    out: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "dollars")]
    cost: Option<f64>,
}

impl Sums {
    fn add(&mut self, o: &Self) {
        let plus = |a: &mut Option<u64>, b: Option<u64>| {
            if let Some(b) = b {
                *a = Some(a.unwrap_or(0).saturating_add(b));
            }
        };
        self.n += o.n;
        self.failed += o.failed;
        self.silent += o.silent;
        self.about += o.about;
        self.unpriced += o.unpriced;
        plus(&mut self.fresh, o.fresh);
        plus(&mut self.cached, o.cached);
        plus(&mut self.written, o.written);
        plus(&mut self.out, o.out);
        if let Some(c) = o.cost {
            self.cost = Some(self.cost.unwrap_or(0.0) + c);
        }
    }

    fn tokens(&self) -> u64 {
        [self.fresh, self.cached, self.written, self.out]
            .into_iter()
            .flatten()
            .fold(0, u64::saturating_add)
    }
}

/// Whose total a row of `ask-days.jsonl` is. The day first: the map of them is in the order of the days.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
struct Day {
    #[serde(serialize_with = "as_date")]
    day: NaiveDate,
    who: Who,
    #[serde(skip_serializing_if = "Option::is_none")]
    agent: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<Name>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pay: Option<Pay>,
}

fn as_date<S: Serializer>(day: &NaiveDate, s: S) -> Result<S::Ok, S::Error> {
    s.collect_str(day)
}

impl Day {
    fn read(v: &Value) -> Option<(Self, Sums)> {
        let n = count(&v["n"]).filter(|n| *n > 0)?;
        let part = |key: &str| count(&v[key]).unwrap_or(0).min(n);
        Some((
            Self {
                day: date(&v["day"])?,
                who: Who::read(v["who"].as_str()?)?,
                agent: name(&v["agent"]),
                model: name(&v["model"]),
                pay: Pay::deserialize(&v["pay"]).ok(),
            },
            Sums {
                n,
                failed: part("failed"),
                silent: part("silent"),
                about: part("about"),
                unpriced: part("unpriced"),
                fresh: count(&v["in"]),
                cached: count(&v["cached"]),
                written: count(&v["written"]),
                out: count(&v["out"]),
                cost: money(&v["cost"]),
            },
        ))
    }
}

/// `ask-days.jsonl`.
#[derive(Debug, Default)]
struct Totals {
    /// Every line up to this day is in `rows`.
    folded: Option<NaiveDate>,
    rows: BTreeMap<Day, Sums>,
    skipped: u64,
    /// Holds a line of a later format, which writing the file again would lose.
    newer: bool,
}

/// The totals, to write them again: refused when a newer app wrote some of them.
fn totals_to_change(path: &Path) -> io::Result<Totals> {
    let totals = Totals::read(path)?;
    if totals.newer {
        return Err(io::Error::other(format!(
            "{} was written by a newer Orrery: update this one",
            path.display()
        )));
    }
    Ok(totals)
}

impl Totals {
    fn read(path: &Path) -> io::Result<Self> {
        sized(path)?;
        let mut totals = Self::default();
        each_line(path, |raw, _| {
            let v: Value = serde_json::from_slice(raw).unwrap_or_default();
            totals.newer |= v["v"].as_u64().is_some_and(|v| v > 1);
            if v["v"] == 1 {
                if let Some(to) = date(&v["folded"]) {
                    totals.folded = Some(to);
                    return;
                }
                if let Some((day, sums)) = Day::read(&v) {
                    totals.rows.entry(day).or_default().add(&sums);
                    return;
                }
            }
            totals.skipped += 1;
        })?;
        if totals.folded.is_none() {
            // The first line was broken by hand: a day with a total is folded all the same.
            totals.folded = totals.rows.last_key_value().map(|(d, _)| d.day);
        }
        Ok(totals)
    }

    fn add(&mut self, line: &Line) {
        let day = Day {
            day: line.day(),
            who: line.who.clone(),
            agent: line.agent.clone(),
            model: line.model.clone(),
            pay: line.pay,
        };
        self.rows.entry(day).or_default().add(&line.sums());
    }

    fn write(&mut self, path: &Path) -> io::Result<()> {
        #[derive(Serialize)]
        struct Row<'a> {
            v: u8,
            #[serde(flatten)]
            day: &'a Day,
            #[serde(flatten)]
            sums: &'a Sums,
        }
        let Some(folded) = self.folded else {
            return Ok(());
        };
        // From the last folded day, not today: a clock set years ahead must not empty the file.
        if let Some(oldest) = folded.checked_sub_days(Days::new(KEEP_DAYS)) {
            self.rows.retain(|d, _| d.day >= oldest);
        }
        let mut text = format!("{}\n", json!({ "v": 1, "folded": folded.to_string() }));
        for (day, sums) in &self.rows {
            text += &serde_json::to_string(&Row { v: 1, day, sums })?;
            text.push('\n');
        }
        // Synced: the lines these totals replace are deleted next.
        atomic::write_private(path, text)
    }
}

fn lines_file(home: &Path) -> PathBuf {
    home.join("usage").join("ask.jsonl")
}

fn totals_file(home: &Path) -> PathBuf {
    home.join("usage").join("ask-days.jsonl")
}

/// Whether `path` is there; refused when it is too large to have been written here.
fn sized(path: &Path) -> io::Result<bool> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
        Ok(m) if m.len() > READ_MAX => Err(io::Error::other(format!(
            "it is {} MB, more than Orrery writes; move it to another folder",
            m.len() >> 20
        ))),
        Ok(_) => Ok(true),
    }
}

/// Each line of `path` that is not blank, and whether it has its line break. No file, no line. Of a line over
/// [`LINE_MAX`] only the start is given, which is no JSON.
fn each_line(path: &Path, mut f: impl FnMut(&[u8], bool)) -> io::Result<()> {
    let file = match File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        file => file?,
    };
    let mut from = BufReader::new(file);
    let mut raw = Vec::new();
    loop {
        raw.clear();
        if from
            .by_ref()
            .take(LINE_MAX + 1)
            .read_until(b'\n', &mut raw)?
            == 0
        {
            return Ok(());
        }
        let long = raw.len() as u64 > LINE_MAX && !raw.ends_with(b"\n");
        if long {
            from.skip_until(b'\n')?;
        }
        if !raw.trim_ascii().is_empty() {
            f(&raw, long || raw.ends_with(b"\n"));
        }
    }
}

/// The lines of `ask.jsonl` with the day each belongs to: one that does not read goes with the one before it.
fn each_question(
    path: &Path,
    mut f: impl FnMut(Option<NaiveDate>, Option<&Line>, &[u8]),
) -> io::Result<()> {
    let mut day = None;
    each_line(path, |raw, _| {
        let line = Line::read(raw);
        day = line.as_ref().map(Line::day).or(day);
        f(day, line.as_ref(), raw);
    })
}

fn first_line(path: &Path) -> io::Result<Vec<u8>> {
    let mut raw = Vec::new();
    match File::open(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        file => {
            BufReader::new(file?.take(LINE_MAX)).read_until(b'\n', &mut raw)?;
        }
    }
    Ok(raw)
}

/// Says `why` in the log, once while it stays the same: a full record is met at every question.
pub(crate) fn warn_once(why: &str) {
    static SAID: Mutex<String> = Mutex::new(String::new());
    let mut said = SAID.lock();
    if *said != why {
        crate::log::warn("ask", why);
        why.clone_into(&mut said);
    }
}

/// Adds one question to the record. Call it off the window's thread: a fold rewrites a few megabytes.
///
/// # Errors
///
/// When the question is not in the record: a file or its lock that cannot be opened or written, or a file past
/// [`HARD`] that does not fold. Under it a fold that fails is only logged; the next question tries it again.
pub fn append(home: &Path, line: &Line) -> io::Result<()> {
    append_on(home, line, Local::now().date_naive())
}

fn append_on(home: &Path, line: &Line, today: NaiveDate) -> io::Result<()> {
    #[derive(Serialize)]
    struct Row<'a> {
        v: u8,
        #[serde(flatten)]
        line: &'a Line,
    }
    let row = serde_json::to_vec(&Row { v: 1, line })?;
    // Read back, so a number out of range is left out here as it is there.
    let line = Line::read(&row).ok_or_else(|| io::Error::other("not a line of the record"))?;
    let mut row = serde_json::to_vec(&Row { v: 1, line: &line })?;
    row.push(b'\n');

    let path = lines_file(home);
    atomic::locked(&path, || {
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > HARD)
            && let Err(e) = fold(home, today)
        {
            return Err(io::Error::other(format!(
                "`{}` is full and its old days cannot be added up: {e}",
                shown(&path)
            )));
        }
        let totals = totals_file(home);
        let header: Value = serde_json::from_slice(&first_line(&totals)?).unwrap_or_default();
        if header["v"] == 1 && date(&header["folded"]).is_some_and(|to| line.day() <= to) {
            // The day is folded already (a clock set back, or a day of 16 MB): beside the totals it would not count.
            let mut all = totals_to_change(&totals)?;
            all.add(&line);
            return all.write(&totals);
        }
        if !path.exists() {
            atomic::create_private(&path, "")?;
        }
        let mut file = File::options().read(true).append(true).open(&path)?;
        let len = file.metadata()?.len();
        if len > 0 {
            let mut last = [0];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last != *b"\n" {
                // A crash cut the last line: closed, or this one is lost with it.
                row.insert(0, b'\n');
            }
        }
        file.write_all(&row)?;
        drop(file);
        if len + row.len() as u64 > FOLD_AT
            && let Err(e) = fold(home, today)
        {
            warn_once(&format!("the record of questions was not folded: {e}"));
        }
        Ok(())
    })?
}

/// The oldest whole days of `ask.jsonl` into the totals. The caller holds the lock.
fn fold(home: &Path, today: NaiveDate) -> io::Result<()> {
    let (path, totals_path) = (lines_file(home), totals_file(home));
    let yesterday = today.pred_opt().unwrap_or(today);
    // Two busy days can hold it over FOLD_AT for hours: the first line says so without reading the rest.
    if std::fs::metadata(&path)?.len() <= HARD
        && Line::read(&first_line(&path)?).is_some_and(|l| l.day() >= yesterday)
    {
        return Ok(());
    }
    let mut totals = totals_to_change(&totals_path)?;
    let mut sizes: BTreeMap<Option<NaiveDate>, u64> = BTreeMap::new();
    each_question(&path, |day, _, raw| {
        *sizes.entry(day).or_default() += raw.len() as u64;
    })?;
    let before = totals.folded;
    let mut left: u64 = sizes.values().sum();
    for (&day, size) in &sizes {
        let enough = if day >= Some(yesterday) {
            HARD
        } else {
            FOLD_TO
        };
        if day > totals.folded {
            if left <= enough {
                break;
            }
            totals.folded = day;
        }
        left -= size;
    }
    let to = totals.folded;
    let mut kept = Vec::new();
    each_question(&path, |day, line, raw| {
        if day > to {
            if raw.ends_with(b"\n") {
                kept.extend_from_slice(raw);
            }
        } else if day > before
            && let Some(line) = line
        {
            totals.add(line);
        }
    })?;
    // The totals first: after a crash here their `folded` leaves out the lines still there.
    if to != before {
        totals.write(&totals_path)?;
    }
    atomic::write_private(&path, kept)
}

/// Both files, parsed.
#[derive(Debug, Default)]
struct Record {
    totals: Totals,
    lines: Vec<Line>,
    skipped: u64,
}

/// One question, or one day's total of them.
struct Item<'a> {
    day: NaiveDate,
    /// `None` for a total.
    hour: Option<u32>,
    who: &'a Who,
    model: Option<&'a Name>,
    pay: Option<Pay>,
    sums: Sums,
}

impl<'a> Item<'a> {
    fn id(&self, by: By) -> &'a str {
        match by {
            By::Who => self.who.as_str(),
            By::Model => self.model.map_or(NO_MODEL, Name::as_str),
        }
    }
}

/// The series of the questions whose model nobody named. No [`Name`] holds this character.
const NO_MODEL: &str = "?";

impl Record {
    fn read(home: &Path) -> Result<Self, CallError> {
        let (path, totals_path) = (lines_file(home), totals_file(home));
        let wrong = |path: &Path, e: &io::Error| {
            CallError::refused(
                format!("`{}` could not be read: {e}", shown(path)),
                "Check that the file is yours to read, then try again",
            )
        };
        let there = sized(&path).map_err(|e| wrong(&path, &e))?
            | sized(&totals_path).map_err(|e| wrong(&totals_path, &e))?;
        if !there {
            // Before the lock, which would make the folder and its own file.
            return Ok(Self::default());
        }
        // Held over both files: a fold in between would hide a day.
        atomic::locked(&path, || {
            let totals = Totals::read(&totals_path).map_err(|e| wrong(&totals_path, &e))?;
            let mut record = Self {
                skipped: totals.skipped,
                totals,
                lines: Vec::new(),
            };
            let folded = record.totals.folded;
            each_line(&path, |raw, ended| match Line::read(raw) {
                // Being written, or cut.
                _ if !ended => {}
                Some(line) if folded.is_some_and(|to| line.day() <= to) => {}
                Some(line) => record.lines.push(line),
                None => record.skipped += 1,
            })
            .map_err(|e| wrong(&path, &e))?;
            Ok(record)
        })
        .map_err(|e| wrong(&path, &e))?
    }

    fn items(&self) -> impl Iterator<Item = Item<'_>> {
        let totals = self.totals.rows.iter().map(|(d, sums)| Item {
            day: d.day,
            hour: None,
            who: &d.who,
            model: d.model.as_ref(),
            pay: d.pay,
            sums: *sums,
        });
        totals.chain(self.lines.iter().map(|l| Item {
            day: l.day(),
            hour: Some(l.at.hour()),
            who: &l.who,
            model: l.model.as_ref(),
            pay: l.pay,
            sums: l.sums(),
        }))
    }

    /// The names with a colour, most tokens first over the whole record. A name keeps its place while the page is
    /// open; a new one takes a place only while one is free.
    fn settle(&self, order: &mut Vec<String>, by: By) {
        if order.len() >= SERIES {
            return;
        }
        let mut used: BTreeMap<&str, u64> = BTreeMap::new();
        for i in self.items() {
            let tokens = used.entry(i.id(by)).or_default();
            *tokens = tokens.saturating_add(i.sums.tokens());
        }
        let mut new: Vec<_> = used
            .into_iter()
            .filter(|(id, _)| !order.iter().any(|o| o == id))
            .collect();
        new.sort_by_key(|(_, tokens)| Reverse(*tokens));
        let free = SERIES - order.len();
        order.extend(new.into_iter().take(free).map(|(id, _)| id.to_owned()));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Range {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum By {
    Who,
    Model,
}

/// What the page asks for.
struct Ask {
    range: Range,
    by: By,
    who: Option<String>,
    page: usize,
}

impl Ask {
    fn read(input: &Value) -> Result<Self, CallError> {
        fn word<T: DeserializeOwned>(
            input: &Value,
            key: &str,
            words: &str,
        ) -> Result<T, CallError> {
            T::deserialize(&input[key]).map_err(|_| {
                CallError::refused(
                    format!("`{key}` is {}", input[key]),
                    format!("Give it one of {words}"),
                )
            })
        }
        Ok(Self {
            range: word(input, "range", "day, week, month, year")?,
            by: word(input, "by", "who, model")?,
            who: input["who"].as_str().map(str::to_owned),
            page: input["page"]
                .as_u64()
                .map_or(0, |p| usize::try_from(p).unwrap_or(usize::MAX)),
        })
    }
}

type Titles<'a> = &'a dyn Fn(&str) -> Option<String>;

/// What the page shows. Pure: `today` and the names are given.
fn summary(
    record: &Record,
    order: &[String],
    ask: &Ask,
    today: NaiveDate,
    titles: Titles,
) -> Value {
    let back = |days| today.checked_sub_days(Days::new(days)).unwrap_or(today);
    let first = match ask.range {
        Range::Day => today,
        Range::Week => back(6),
        Range::Month => back(29),
        Range::Year => today
            .with_day(1)
            .and_then(|d| d.checked_sub_months(Months::new(11)))
            .unwrap_or(today),
    };
    let names: Vec<String> = match ask.range {
        Range::Day => (0..24).map(|h| format!("{today}T{h:02}")).collect(),
        Range::Week | Range::Month => first
            .iter_days()
            .take_while(|d| *d <= today)
            .map(|d| d.to_string())
            .collect(),
        Range::Year => (0..12)
            .filter_map(|m| first.checked_add_months(Months::new(m)))
            .map(|d| d.format("%Y-%m").to_string())
            .collect(),
    };
    let place = |i: &Item| -> Option<usize> {
        let at = match ask.range {
            Range::Day => i64::from(i.hour?),
            Range::Week | Range::Month => (i.day - first).num_days(),
            Range::Year => {
                i64::from(i.day.year() - first.year()) * 12 + i64::from(i.day.month())
                    - i64::from(first.month())
            }
        };
        usize::try_from(at).ok()
    };

    let mut total = Sums::default();
    let mut on_key: Option<f64> = None;
    let mut all_on_plan = true;
    let mut series = vec![Sums::default(); order.len() + 1];
    let mut others: BTreeSet<&str> = BTreeSet::new();
    let mut buckets = vec![(vec![0_u64; order.len() + 1], Sums::default()); names.len()];
    let mut asked: BTreeMap<&str, u64> = BTreeMap::new();
    let mut unpriced: BTreeSet<&str> = BTreeSet::new();
    for i in record.items().filter(|i| i.day >= first && i.day <= today) {
        total.add(&i.sums);
        if let Some(cost) = i.sums.cost {
            all_on_plan &= i.pay == Some(Pay::Plan);
            if i.pay == Some(Pay::Key) {
                on_key = Some(on_key.unwrap_or(0.0) + cost);
            }
        }
        let id = i.id(ask.by);
        let at = order.iter().position(|o| o == id).unwrap_or(order.len());
        if at == order.len() {
            others.insert(id);
        }
        series[at].add(&i.sums);
        if let Some((v, sums)) = place(&i).and_then(|p| buckets.get_mut(p)) {
            v[at] = v[at].saturating_add(i.sums.tokens());
            sums.add(&i.sums);
        }
        *asked.entry(i.who.as_str()).or_default() += i.sums.n;
        if i.sums.unpriced > 0
            && let Some(model) = i.model
        {
            unpriced.insert(model.as_str());
        }
    }

    let titled = |id: &str| named(id, titles);
    let mut drawn: Vec<Value> = order
        .iter()
        .zip(&series)
        .map(|(id, sums)| {
            let mut s = match ask.by {
                By::Who => titled(id),
                By::Model if id == NO_MODEL => json!({ "id": id, "title": "Model not named" }),
                By::Model => json!({ "id": id, "title": id }),
            };
            priced(&mut s, sums);
            s
        })
        .collect();
    if others.is_empty() {
        for (v, _) in &mut buckets {
            v.pop();
        }
    } else {
        let mut s = json!({ "id": "", "title": match others.len() {
            1 => "1 other".to_owned(),
            n => format!("{n} others"),
        }});
        priced(&mut s, &series[order.len()]);
        drawn.push(s);
    }

    // Newest first, and of one second the last written first. A day after today (the clock moved) is only here.
    let mut rows: Vec<&Line> = record
        .lines
        .iter()
        .rev()
        .filter(|l| l.day() >= first && ask.who.as_deref().is_none_or(|w| w == l.who.as_str()))
        .collect();
    rows.sort_by_key(|l| Reverse(l.at));

    let mut callers: Vec<_> = asked.into_iter().collect();
    callers.sort_by_key(|(_, n)| Reverse(*n));

    let mut out = json!({
        "from": first.to_string(),
        "to": today.to_string(),
        "total": total,
        "series": drawn,
        "buckets": names.iter().zip(buckets).map(|(at, (v, sums))| {
            let mut b = json!({ "at": at, "v": v, "n": sums.n });
            put_cost(&mut b, "cost", sums.cost);
            b
        }).collect::<Vec<_>>(),
        "asked": callers.into_iter().take(NAMED).map(|(id, n)| {
            let mut a = titled(id);
            a["n"] = json!(n);
            a
        }).collect::<Vec<_>>(),
        "unpriced": unpriced.into_iter().take(NAMED).collect::<Vec<_>>(),
        "rows": rows.iter().skip(ask.page.saturating_mul(PAGE)).take(PAGE).map(|l| {
            let mut r = json!(l);
            r["title"] = titled(l.who.as_str())["title"].take();
            r
        }).collect::<Vec<_>>(),
        "rowsTotal": rows.len(),
        "skipped": record.skipped,
    });
    put_cost(&mut out["total"], "keyCost", on_key);
    if total.cost.is_some() && all_on_plan {
        out["total"]["pay"] = json!(Pay::Plan);
    }
    if let Some(next) = record
        .totals
        .folded
        .filter(|to| *to >= first)
        .and_then(|to| to.succ_opt())
    {
        out["linesFrom"] = json!(next.to_string());
    }
    out
}

fn put_cost(v: &mut Value, key: &str, cost: Option<f64>) {
    if let Some(c) = cost {
        v[key] = json!((c * 1e9).round() / 1e9);
    }
}

fn priced(v: &mut Value, sums: &Sums) {
    v["tokens"] = json!(sums.tokens());
    put_cost(v, "cost", sums.cost);
}

/// Who asked, by the name people know: `{ id, title, removed? }`.
fn named(id: &str, titles: Titles) -> Value {
    let Some(ext) = id.strip_prefix("ext:") else {
        return json!({ "id": id, "title": "Orrery" });
    };
    match titles(ext) {
        // An extension wrote its title.
        Some(t) => json!({ "id": id, "title": plain_line(&t, NAME_MAX).as_deref().unwrap_or(ext) }),
        None => json!({ "id": id, "title": ext, "removed": true }),
    }
}

/// `path` as the person reads it: `~/` for the home, `/` between folders.
fn shown(path: &Path) -> String {
    match crate::user_home().and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
        None => path.to_string_lossy().into_owned(),
    }
}

type Stamp = [Option<(SystemTime, u64)>; 2];

/// What stays in memory while the page is open.
struct Kept {
    record: Cache<PathBuf, Stamp, Result<Record, CallError>>,
    /// The names with a colour, by who asked and by model.
    order: Mutex<[Vec<String>; 2]>,
}

impl Kept {
    fn new() -> Self {
        Self {
            record: Cache::new(1),
            order: Mutex::default(),
        }
    }

    fn record(&self, home: &Path) -> Arc<Result<Record, CallError>> {
        let key = home.to_path_buf();
        let stamp = [
            file_stamp(&totals_file(home)),
            file_stamp(&lines_file(home)),
        ];
        let record = self.record.get(&key, stamp, || Record::read(home));
        if record.is_err() {
            // Try again reads again, though the file is the same.
            self.record.forget(&key);
        }
        record
    }

    fn usage(
        &self,
        home: &Path,
        input: &Value,
        titles: Titles,
        today: NaiveDate,
    ) -> Result<Value, CallError> {
        // One call at a time: a `done` waits for the reading under way, and drops it too.
        let mut order = self.order.lock();
        if input["done"] == true {
            self.record.forget(&home.to_path_buf());
            *order = Default::default();
            return Ok(json!({}));
        }
        let ask = Ask::read(input)?;
        let record = self.record(home);
        let record = record.as_ref().as_ref().map_err(CallError::clone)?;
        let order = &mut order[ask.by as usize];
        record.settle(order, ask.by);
        let mut answer = summary(record, order, &ask, today, titles);
        answer["file"] = json!(shown(&lines_file(home)));
        Ok(answer)
    }
}

/// `orrery.ask.usage`: the tiles, the chart and one page of the list, or `{}` for `{ done: true }`, which drops what
/// was kept. `titles` gives an extension's title by its id, `None` when it is not installed. Off the window's thread.
///
/// # Errors
///
/// A `range` or `by` it does not know, and a file that cannot be read, with the system's words.
pub fn usage(
    home: &Path,
    input: &Value,
    titles: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, CallError> {
    static KEPT: LazyLock<Kept> = LazyLock::new(Kept::new);
    KEPT.usage(home, input, titles, Local::now().date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: &str = "2026-12-30";

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn line(at: &str) -> Line {
        Line {
            at: DateTime::parse_from_rfc3339(at).unwrap(),
            who: Who::app(),
            what: Some(What::SessionLine),
            tier: Some(Tier::Simple),
            agent: Name::new("claude"),
            model: Name::new("claude-haiku-5-5"),
            effort: Name::new("low"),
            pay: Some(Pay::Plan),
            ms: Some(1200),
            tokens: Some(Tokens {
                fresh: Some(1000),
                cached: Some(800),
                written: Some(100),
                out: Some(60),
                exact: true,
            }),
            cost: Some(0.002),
            result: Outcome::Ok,
        }
    }

    fn by(at: &str, who: &str, out: u64) -> Line {
        Line {
            who: Who::ext(who).unwrap(),
            what: None,
            tokens: Some(Tokens {
                out: Some(out),
                exact: true,
                ..Tokens::default()
            }),
            ..line(at)
        }
    }

    fn silent(at: &str) -> Line {
        Line {
            tokens: None,
            cost: None,
            result: Outcome::Timeout,
            ..line(at)
        }
    }

    fn titles(id: &str) -> Option<String> {
        (id != "gone").then(|| id.to_uppercase())
    }

    /// The record of a home, and what the page asks of it.
    struct Home {
        dir: tempfile::TempDir,
        kept: Kept,
    }

    impl Home {
        fn new(lines: &[Line]) -> Self {
            let home = Self {
                dir: tempfile::tempdir().unwrap(),
                kept: Kept::new(),
            };
            for l in lines {
                home.append(l, TODAY);
            }
            home
        }

        /// `ask.jsonl` and `ask-days.jsonl` as given, by hand.
        fn with(lines: &str, totals: &str) -> Self {
            let home = Self::new(&[]);
            std::fs::create_dir_all(home.dir.path().join("usage")).unwrap();
            for (path, text) in [(home.lines(), lines), (home.totals(), totals)] {
                if !text.is_empty() {
                    std::fs::write(path, text).unwrap();
                }
            }
            home
        }

        fn append(&self, l: &Line, today: &str) {
            append_on(self.dir.path(), l, day(today)).unwrap();
        }

        fn lines(&self) -> PathBuf {
            lines_file(self.dir.path())
        }

        fn totals(&self) -> PathBuf {
            totals_file(self.dir.path())
        }

        fn ask(&self, input: Value) -> Result<Value, CallError> {
            self.kept
                .usage(self.dir.path(), &input, &titles, day(TODAY))
        }

        fn show(&self, range: &str) -> Value {
            self.ask(json!({ "range": range, "by": "who" })).unwrap()
        }
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    /// `count` lines, `each` a day, the last on `last`.
    fn many(count: u64, each: u64, last: &str) -> String {
        let mut l = line("2026-01-01T09:00:00+01:00");
        l.who = Who::ext("backlog").unwrap();
        let last = day(last);
        let mut text = String::new();
        for i in 0..count {
            let on = last - Days::new((count - 1 - i) / each);
            l.at = DateTime::parse_from_rfc3339(&format!("{on}T09:00:00+01:00")).unwrap();
            let mut v = json!(l);
            v["v"] = json!(1);
            text += &format!("{v}\n");
        }
        text
    }

    #[test]
    fn a_line_says_all_the_page_needs_and_leaves_out_what_was_not_reported() {
        let home = Home::new(&[
            line("2026-12-30T14:31:02.750+01:00"),
            silent("2026-12-30T15:00:00Z"),
        ]);
        let text = read(&home.lines());
        let written: Vec<Value> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(
            written[0],
            json!({
                "v": 1, "at": "2026-12-30T14:31:02+01:00", "who": "app", "what": "session-line",
                "tier": "simple", "agent": "claude", "model": "claude-haiku-5-5", "effort": "low",
                "pay": "plan", "ms": 1200, "in": 1000, "cached": 800, "written": 100, "out": 60,
                "exact": true, "cost": 0.002, "result": "ok"
            })
        );
        for key in ["in", "cached", "written", "out", "exact", "cost"] {
            assert!(written[1].get(key).is_none(), "`{key}` in {}", written[1]);
        }
        assert_eq!(written[1]["result"], "timeout");
        assert_eq!(
            Line::read(text.lines().next().unwrap().as_bytes()),
            Some(line("2026-12-30T14:31:02+01:00")),
            "what is written reads back"
        );
    }

    #[test]
    fn a_name_is_never_a_sentence() {
        for good in ["claude-haiku-5-5", "claude-opus-5[1m]", "us.anthropic/x:0"] {
            assert!(Name::new(good).is_some(), "{good}");
        }
        let long = "a".repeat(201);
        for bad in ["", "Fix the login", "a\nb", "a\u{202E}b", "é", &long] {
            assert!(Name::new(bad).is_none(), "{bad:?}");
        }
        assert!(Who::ext("").is_none());
        assert_eq!(Who::ext("backlog").unwrap().as_str(), "ext:backlog");
    }

    #[test]
    fn an_empty_home_answers_nothing_and_makes_no_file() {
        let home = Home::new(&[]);
        let v = home.show("week");
        assert_eq!(v["total"]["n"], 0);
        assert!(v["total"].get("in").is_none() && v["total"].get("cost").is_none());
        assert_eq!(v["series"], json!([]));
        assert_eq!(v["buckets"].as_array().unwrap().len(), 7);
        assert_eq!(v["rowsTotal"], 0);
        assert_eq!(std::fs::read_dir(home.dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_tiles_add_up_and_the_cache_is_not_counted_twice() {
        let home = Home::new(&[
            line("2026-12-29T10:00:00+01:00"),
            line("2026-12-30T10:00:00+01:00"),
        ]);
        let v = home.show("week");
        assert_eq!(
            v["total"],
            json!({
                "n": 2, "failed": 0, "silent": 0, "about": 0, "unpriced": 0,
                "in": 2000, "cached": 1600, "written": 200, "out": 120, "cost": 0.004, "pay": "plan"
            })
        );
        assert_eq!(v["series"][0]["tokens"], 3920, "each kind once");
        assert_eq!(
            v["buckets"][6],
            json!({ "at": "2026-12-30", "v": [1960], "n": 1, "cost": 0.002 })
        );
        assert_eq!(
            v["buckets"][0],
            json!({ "at": "2026-12-24", "v": [0], "n": 0 })
        );
        assert_eq!(
            (&v["from"], &v["to"]),
            (&json!("2026-12-24"), &json!(TODAY))
        );
        assert_eq!(home.show("day")["total"]["n"], 1);
    }

    #[test]
    fn a_question_belongs_to_the_day_it_was_asked_in() {
        // One instant, two places: each keeps the day its own clock said.
        let home = Home::new(&[
            line("2026-12-30T00:30:00+09:00"),
            line("2026-12-29T16:30:00+01:00"),
        ]);
        let v = home.show("day");
        assert_eq!(v["total"]["n"], 1);
        assert_eq!(v["buckets"][0]["n"], 1);
        assert_eq!(v["buckets"][0]["at"], "2026-12-30T00");

        // 25 October 2026 has 25 hours in Paris: 02:30 comes twice, and is one bar.
        let long = Home::new(&[
            line("2026-10-25T00:10:00+02:00"),
            line("2026-10-25T02:30:00+02:00"),
            line("2026-10-25T02:30:00+01:00"),
            line("2026-10-25T23:50:00+01:00"),
        ]);
        let v = long
            .kept
            .usage(
                long.dir.path(),
                &json!({ "range": "day", "by": "who" }),
                &titles,
                day("2026-10-25"),
            )
            .unwrap();
        assert_eq!(v["buckets"].as_array().unwrap().len(), 24);
        assert_eq!(v["total"]["n"], 4);
        assert_eq!(
            [0, 2, 23].map(|h: usize| v["buckets"][h]["n"].as_u64().unwrap()),
            [1, 2, 1]
        );
        assert_eq!(
            v["rows"][1]["at"], "2026-10-25T02:30:00+01:00",
            "the later of the two first"
        );
    }

    #[test]
    fn a_year_adds_totals_and_lines() {
        let home = Home::with(
            &many(2, 1, "2026-12-30"),
            concat!(
                r#"{"v":1,"folded":"2026-12-20"}"#,
                "\n",
                r#"{"v":1,"day":"2025-12-31","who":"app","n":9,"in":9}"#,
                "\n",
                r#"{"v":1,"day":"2026-01-01","who":"app","n":5,"failed":1,"silent":1,"about":2,"unpriced":3,"in":500,"cost":1.5,"pay":"key"}"#,
                "\n",
                r#"{"v":1,"day":"2026-12-20","who":"ext:gone","n":2,"out":40}"#,
                "\n",
            ),
        );
        let v = home.show("year");
        assert_eq!(v["from"], "2026-01-01");
        assert_eq!(v["buckets"].as_array().unwrap().len(), 12);
        assert_eq!(v["buckets"][0]["at"], "2026-01");
        assert_eq!(v["buckets"][0]["n"], 5);
        assert_eq!(v["buckets"][11]["n"], 4, "a total and two lines");
        assert_eq!(v["total"]["n"], 9, "a day before the range is not in it");
        assert_eq!(v["total"]["failed"], 1);
        assert_eq!(v["total"]["about"], 2);
        assert_eq!(v["total"]["unpriced"], 3);
        assert_eq!(v["rowsTotal"], 2);
        assert_eq!(v["linesFrom"], "2026-12-21");
        assert!(
            home.show("week").get("linesFrom").is_none(),
            "every question of the week is in the list"
        );
    }

    #[test]
    fn a_folded_day_still_in_the_lines_counts_once() {
        let home = Home::with(
            &many(3, 1, "2026-12-30"),
            concat!(
                r#"{"v":1,"folded":"2026-12-28"}"#,
                "\n",
                r#"{"v":1,"day":"2026-12-28","who":"ext:backlog","n":1,"in":1000}"#,
                "\n",
            ),
        );
        let v = home.show("week");
        assert_eq!(v["total"]["n"], 3);
        assert_eq!(v["rowsTotal"], 2);
        assert_eq!(v["skipped"], 0);

        // The first line broken by hand: a day with a total is folded all the same.
        let home = Home::with(
            &many(3, 1, "2026-12-30"),
            "{{{\n{\"v\":1,\"day\":\"2026-12-28\",\"who\":\"app\",\"n\":1}\n",
        );
        let v = home.show("week");
        assert_eq!((&v["total"]["n"], &v["skipped"]), (&json!(3), &json!(1)));
    }

    #[test]
    fn a_fold_moves_the_oldest_days_and_every_sum_stays() {
        // 40 days, over 4 MB.
        let text = many(20_000, 500, TODAY);
        assert!((FOLD_AT..HARD).contains(&(text.len() as u64)));
        let home = Home::with(&text, "");
        let before = home.show("year");
        assert_eq!(before["total"]["n"], 20_000);
        let new = by("2026-12-30T10:00:00+01:00", "review", 7);
        home.append(&new, TODAY);

        let kept = read(&home.lines());
        assert!((kept.len() as u64) < FOLD_TO + 1024, "{}", kept.len());
        assert!(kept.lines().count() > 1000, "the newest days stay");
        let after = home.show("year");
        assert_eq!(after["total"]["n"], 20_001);
        assert_eq!(after["total"]["in"], before["total"]["in"]);
        assert_eq!(after["series"][0], before["series"][0]);
        assert_eq!(after["linesFrom"].as_str().unwrap(), {
            let first: Value = serde_json::from_str(kept.lines().next().unwrap()).unwrap();
            first["at"].as_str().unwrap()[..10].to_owned()
        });
        let totals = read(&home.totals());
        assert!(
            totals.starts_with(r#"{"v":1,"folded":"2026-12-"#),
            "{}",
            &totals[..60]
        );
        let row: Value = serde_json::from_str(totals.lines().nth(2).unwrap()).unwrap();
        assert_eq!(
            row,
            json!({
                "v": 1, "day": row["day"], "who": "ext:backlog", "agent": "claude",
                "model": "claude-haiku-5-5", "pay": "plan", "n": 500, "failed": 0, "silent": 0,
                "about": 0, "unpriced": 0, "in": 500_000, "cached": 400_000, "written": 50_000,
                "out": 30_000, "cost": 1.0
            })
        );
        let left: Vec<_> = std::fs::read_dir(home.dir.path().join("usage"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn a_crash_between_the_two_files_never_counts_twice() {
        let text = many(20_000, 500, TODAY);
        let home = Home::with(&text, "");
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        let whole = home.show("year")["total"].clone();
        assert_eq!(whole["n"], 20_001);

        // The totals are written and the lines are not: the file from before the fold is still there.
        let (mut old, folded) = (text, read(&home.totals()));
        old += read(&home.lines()).lines().last().unwrap();
        old.push('\n');
        std::fs::write(home.lines(), &old).unwrap();
        assert_eq!(home.show("year")["total"], whole);

        // The next question clears the lines left, and adds none of them again.
        home.append(&line("2026-12-30T11:00:00+01:00"), TODAY);
        assert!(std::fs::metadata(home.lines()).unwrap().len() < FOLD_AT);
        assert_eq!(home.show("year")["total"]["n"], 20_002);
        assert_eq!(read(&home.totals()), folded);
    }

    #[test]
    fn today_and_yesterday_fold_only_past_16_mb() {
        let home = Home::with(&many(20_000, 10_000, TODAY), "");
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        assert!(!home.totals().exists());
        assert_eq!(read(&home.lines()).lines().count(), 20_001);

        // Yesterday and today over 16 MB: yesterday goes, today stays.
        let text = many(80_000, 40_000, TODAY);
        assert!(text.len() as u64 > HARD);
        let home = Home::with(&text, "");
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        assert_eq!(read(&home.lines()).lines().count(), 40_001);
        assert!(read(&home.totals()).starts_with(r#"{"v":1,"folded":"2026-12-29"}"#));
        assert_eq!(home.show("week")["total"]["n"], 80_001);

        // Today alone over 16 MB: it folds too, and its next question is not lost.
        let home = Home::with(&many(80_000, 80_000, TODAY), "");
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        home.append(&line("2026-12-30T11:00:00+01:00"), TODAY);
        assert_eq!(home.show("day")["total"]["n"], 80_002);
        assert_eq!(read(&home.lines()), "");
        assert_eq!(home.show("day")["linesFrom"], "2026-12-31");
        home.append(&line("2026-12-31T09:00:00+01:00"), "2026-12-31");
        assert_eq!(
            read(&home.lines()).lines().count(),
            1,
            "the next day is lines again"
        );
    }

    #[test]
    fn totals_older_than_400_days_are_dropped() {
        let home = Home::with(
            &many(20_000, 500, TODAY),
            concat!(
                r#"{"v":1,"folded":"2026-11-01"}"#,
                "\n",
                r#"{"v":1,"day":"2025-01-01","who":"app","n":1}"#,
                "\n",
                r#"{"v":1,"day":"2026-01-01","who":"app","n":1}"#,
                "\n",
            ),
        );
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        let totals = read(&home.totals());
        assert!(!totals.contains("2025-01-01") && totals.contains("2026-01-01"));
    }

    #[test]
    fn a_full_record_that_does_not_fold_takes_no_more() {
        let home = Home::with(&many(80_000, 40_000, TODAY), "{\"v\":2}\n");
        let len = || std::fs::metadata(home.lines()).unwrap().len();
        let full = len();
        assert!(full > HARD);
        let add = || {
            append_on(
                home.dir.path(),
                &line("2026-12-30T10:00:00+01:00"),
                day(TODAY),
            )
        };
        assert!(add().unwrap_err().to_string().contains("update this one"));
        assert_eq!(len(), full);
        std::fs::remove_file(home.totals()).unwrap();
        add().unwrap();
        assert!(len() < HARD);
    }

    #[test]
    fn totals_of_a_newer_app_are_left_as_they_are() {
        let newer = "{\"v\":2,\"folded\":\"2026-11-01\"}\n";
        let home = Home::with(&many(20_000, 500, TODAY), newer);
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        assert_eq!(read(&home.totals()), newer);
        assert_eq!(
            read(&home.lines()).lines().count(),
            20_001,
            "no line is lost"
        );
        assert_eq!(home.show("year")["skipped"], 1);
    }

    #[test]
    fn a_cut_last_line_is_ignored_and_a_bad_line_is_counted() {
        let good = many(1, 1, TODAY);
        let cut = &good[..good.len() / 2];
        let bad = [
            "not json",
            "[]",
            "7",
            r#"{"v":2,"at":"2026-12-30T10:00:00Z","who":"app"}"#,
            r#"{"v":1,"who":"app"}"#,
            r#"{"v":1,"at":"yesterday","who":"app"}"#,
            r#"{"v":1,"at":"2026-12-30T10:00:00Z"}"#,
            r#"{"v":1,"at":"2026-12-30T10:00:00Z","who":"somebody"}"#,
            &"x".repeat(9000),
            &format!("{{\"v\":1,\"a\":{}", "[".repeat(3000)),
        ];
        let home = Home::with(&format!("{good}\n\n{}\n{good}{cut}", bad.join("\n")), "");
        let v = home.show("week");
        assert_eq!(v["total"]["n"], 2);
        assert_eq!(v["skipped"], bad.len());

        // The next question closes the cut line, so it is not lost with it.
        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
        let v = home.show("week");
        assert_eq!(v["total"]["n"], 3);
        assert_eq!(v["skipped"], bad.len() + 1);

        // Bytes that are no text at all.
        std::fs::write(home.lines(), [0xFF, 0xFE, 0, b'\n', b'{', 0, b'\n']).unwrap();
        assert_eq!(home.show("week")["skipped"], 2);
    }

    #[test]
    fn a_missing_number_is_missing_and_never_zero() {
        let mut half = line("2026-12-30T10:00:00+01:00");
        half.tokens = Some(Tokens {
            out: Some(5),
            ..Tokens::default()
        });
        half.cost = None;
        let home = Home::new(&[half, silent("2026-12-30T11:00:00+01:00")]);
        let v = home.show("day");
        assert_eq!(
            v["total"],
            json!({ "n": 2, "failed": 1, "silent": 1, "about": 1, "unpriced": 1, "out": 5 })
        );
        assert!(v["rows"][0].get("out").is_none() && v["rows"][0].get("exact").is_none());
        assert_eq!(v["rows"][1]["exact"], false);
        assert!(v["series"][0].get("cost").is_none());
        assert!(v["buckets"][10].get("cost").is_none());

        // Out of range, negative, a fraction, a word: not reported.
        let odd = r#"{"v":1,"at":"2026-12-30T10:00:00Z","who":"app","result":"ok","in":-4,"cached":1e30,"written":1.5,"out":"9","cost":-1,"model":"two words","pay":"iou"}"#;
        let home = Home::with(&format!("{odd}\n"), "");
        let v = home.show("day");
        assert_eq!(
            v["total"],
            json!({ "n": 1, "failed": 0, "silent": 1, "about": 0, "unpriced": 0 })
        );
        assert_eq!(v["skipped"], 0);

        let mut wrong = line("2026-12-30T10:00:00+01:00");
        wrong.cost = Some(f64::NAN);
        wrong.tokens = Some(Tokens {
            fresh: Some(u64::MAX),
            ..Tokens::default()
        });
        let home = Home::new(&[wrong]);
        let text = read(&home.lines());
        assert!(!text.contains("cost") && !text.contains("\"in\""), "{text}");
    }

    #[test]
    fn a_failed_question_counts() {
        let mut failed = line("2026-12-30T10:00:00+01:00");
        failed.result = Outcome::Unreadable;
        let home = Home::new(&[failed, silent("2026-12-30T11:00:00+01:00")]);
        let v = home.show("day");
        assert_eq!(
            (&v["total"]["n"], &v["total"]["failed"]),
            (&json!(2), &json!(2))
        );
        assert_eq!(v["total"]["in"], 1000, "what it said it used counts");
        assert_eq!(v["rows"][0]["result"], "timeout");
        assert_eq!(v["rows"][1]["result"], "unreadable");

        let newer = r#"{"v":1,"at":"2026-12-30T10:00:00Z","who":"app","result":"melted"}"#;
        let v = Home::with(&format!("{newer}\n"), "").show("day");
        assert_eq!(
            v["total"]["failed"], 1,
            "a word it does not know is not `ok`"
        );
    }

    #[test]
    fn a_model_without_a_price_is_named() {
        let mut free = line("2026-12-30T10:00:00+01:00");
        (free.model, free.cost) = (Name::new("some-model"), None);
        let mut unnamed = line("2026-12-30T11:00:00+01:00");
        unnamed.model = None;
        let home = Home::new(&[
            free,
            unnamed,
            silent("2026-12-30T12:00:00+01:00"),
            line("2026-12-30T13:00:00+01:00"),
        ]);
        let v = home.ask(json!({ "range": "day", "by": "model" })).unwrap();
        assert_eq!(v["unpriced"], json!(["some-model"]));
        assert_eq!(v["total"]["unpriced"], 1);
        let mut titles: Vec<_> = v["series"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["title"].as_str().unwrap())
            .collect();
        titles.sort_unstable();
        assert_eq!(
            titles,
            ["Model not named", "claude-haiku-5-5", "some-model"]
        );
        assert_eq!(
            v["asked"][0]["id"], "app",
            "who asked stays who, whatever the split"
        );
    }

    #[test]
    fn only_a_key_is_called_billed() {
        let paid = |pay| {
            let mut l = line("2026-12-30T10:00:00+01:00");
            l.pay = pay;
            l
        };
        let total = |lines: &[Line]| Home::new(lines).show("day")["total"].take();
        let plan = total(&[paid(Some(Pay::Plan))]);
        assert_eq!(plan["pay"], "plan");
        assert!(plan.get("keyCost").is_none());
        let both = total(&[paid(Some(Pay::Plan)), paid(Some(Pay::Key))]);
        assert_eq!(
            (&both["cost"], &both["keyCost"]),
            (&json!(0.004), &json!(0.002))
        );
        assert!(both.get("pay").is_none());
        for other in [Some(Pay::Other), None] {
            let v = total(&[paid(Some(Pay::Plan)), paid(other)]);
            assert!(v.get("pay").is_none() && v.get("keyCost").is_none(), "{v}");
        }
    }

    #[test]
    fn the_fifth_caller_goes_to_others_and_no_range_changes_the_order() {
        let old = "2026-12-01T10:00:00+01:00";
        let new = "2026-12-30T10:00:00+01:00";
        let home = Home::new(&[
            by(old, "a", 50),
            by(old, "b", 40),
            by(old, "c", 30),
            by(old, "d", 20),
            by(old, "e", 5),
            by(new, "d", 1),
            by(new, "e", 9),
            by(new, "f", 2),
        ]);
        let ids = |v: &Value| -> Vec<String> {
            v["series"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s["id"].as_str().unwrap().to_owned())
                .collect()
        };
        let four = ["ext:a", "ext:b", "ext:c", "ext:d"];
        let v = home.show("day");
        assert_eq!(ids(&v), [&four[..], &[""]].concat());
        assert_eq!(
            v["series"][4],
            json!({ "id": "", "title": "2 others", "tokens": 11, "cost": 0.004 })
        );
        assert_eq!(v["buckets"][10]["v"], json!([0, 0, 0, 1, 11]));
        assert_eq!(home.show("month")["series"][4]["title"], "2 others");

        // A question that would change the ranking repaints nothing until the page closes.
        home.append(&by(new, "e", 1000), TODAY);
        assert_eq!(ids(&home.show("day")), [&four[..], &[""]].concat());
        home.ask(json!({ "done": true })).unwrap();
        assert_eq!(ids(&home.show("day"))[0], "ext:e");

        // While a colour is free, the next caller takes it and moves nobody.
        let home = Home::new(&[by(new, "a", 1)]);
        assert_eq!(ids(&home.show("day")), ["ext:a"]);
        home.append(&by(new, "b", 100), TODAY);
        assert_eq!(ids(&home.show("day")), ["ext:a", "ext:b"]);
    }

    #[test]
    fn a_removed_extension_keeps_its_id() {
        let at = "2026-12-30T10:00:00+01:00";
        let home = Home::new(&[by(at, "gone", 9), by(at, "backlog", 5), line(at)]);
        let v = home.show("day");
        let of = |list: &str, id: &str| {
            let found = v[list].as_array().unwrap().iter().find(|s| s["id"] == id);
            found.unwrap().clone()
        };
        assert_eq!(of("series", "ext:gone")["title"], "gone");
        assert_eq!(of("series", "ext:gone")["removed"], true);
        assert_eq!(
            of("asked", "ext:backlog"),
            json!({ "id": "ext:backlog", "title": "BACKLOG", "n": 1 })
        );
        assert_eq!(of("asked", "app")["title"], "Orrery");
        assert_eq!(v["rows"][2]["title"], "gone");

        let odd = named("ext:x", &|_| {
            Some(format!("\u{202E}a\n{}", "b".repeat(900)))
        });
        assert_eq!(odd["title"].as_str().unwrap().len(), NAME_MAX);
        assert!(odd["title"].as_str().unwrap().starts_with("a bb"));
        assert_eq!(named("ext:x", &|_| Some("\u{202E} ".into()))["title"], "x");
    }

    #[test]
    fn one_person_filters_the_list_and_not_the_tiles() {
        let at = "2026-12-30T10:00:00+01:00";
        let home = Home::new(&[line(at), by(at, "backlog", 5), line(at)]);
        let v = home
            .ask(json!({ "range": "day", "by": "who", "who": "ext:backlog" }))
            .unwrap();
        assert_eq!(v["total"]["n"], 3);
        assert_eq!(v["rowsTotal"], 1);
        assert_eq!(v["rows"][0]["who"], "ext:backlog");
        assert_eq!(
            v["asked"][0],
            json!({ "id": "app", "title": "Orrery", "n": 2 })
        );
    }

    #[test]
    fn a_page_holds_50_questions_the_newest_first() {
        let lines: Vec<_> = (0..60)
            .map(|m| line(&format!("2026-12-30T10:{m:02}:00+01:00")))
            .collect();
        let home = Home::new(&lines);
        let page = |p: Value| {
            home.ask(json!({ "range": "day", "by": "who", "page": p }))
                .unwrap()
        };
        let first = page(json!(0));
        assert_eq!(first["rows"].as_array().unwrap().len(), 50);
        assert_eq!(first["rows"][0]["at"], "2026-12-30T10:59:00+01:00");
        let second = page(json!(1));
        assert_eq!(second["rows"].as_array().unwrap().len(), 10);
        assert_eq!(second["rows"][9]["at"], "2026-12-30T10:00:00+01:00");
        for past in [json!(2), json!(u64::MAX)] {
            assert_eq!(page(past)["rows"], json!([]));
        }
    }

    #[test]
    fn a_date_after_today_is_only_in_the_list() {
        let home = Home::new(&[
            line("2026-12-30T10:00:00+01:00"),
            line("2031-01-01T10:00:00+01:00"),
        ]);
        for range in ["day", "week", "month", "year"] {
            let v = home.show(range);
            assert_eq!(v["total"]["n"], 1, "{range}");
            assert_eq!(v["rowsTotal"], 2, "{range}");
            assert_eq!(v["rows"][0]["at"], "2031-01-01T10:00:00+01:00");
        }
    }

    #[test]
    fn an_old_total_does_not_move() {
        let home = Home::new(&[line("2026-12-29T10:00:00+01:00")]);
        let old = home.show("week")["buckets"][5].clone();
        let mut dearer = line("2026-12-30T10:00:00+01:00");
        dearer.cost = Some(4.0);
        home.append(&dearer, TODAY);
        assert_eq!(home.show("week")["buckets"][5], old);
        assert_eq!(home.show("week")["total"]["cost"], 4.002);
    }

    #[test]
    fn a_word_it_does_not_know_is_refused_with_those_it_does() {
        let home = Home::new(&[]);
        for (input, words) in [
            (
                json!({ "range": "decade", "by": "who" }),
                "day, week, month, year",
            ),
            (json!({ "range": "day" }), "who, model"),
            (json!(null), "day, week, month, year"),
        ] {
            let said = home.ask(input).unwrap_err().said();
            assert!(said.contains(words), "{said}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_refused_with_its_name() {
        let home = Home::new(&[]);
        std::fs::create_dir_all(home.lines()).unwrap();
        let e = home
            .ask(json!({ "range": "day", "by": "who" }))
            .unwrap_err();
        assert!(matches!(e, CallError::Refused { .. }));
        assert!(e.said().contains("ask.jsonl"), "{}", e.said());

        // Try again reads again.
        std::fs::remove_dir(home.lines()).unwrap();
        assert_eq!(home.show("day")["total"]["n"], 0);

        // Far larger than the app writes: not taken into memory.
        let home = Home::with("\n", "");
        let file = File::options().write(true).open(home.lines()).unwrap();
        file.set_len(READ_MAX + 1).unwrap();
        let e = home
            .ask(json!({ "range": "day", "by": "who" }))
            .unwrap_err();
        assert!(e.said().contains("32 MB"), "{}", e.said());
    }

    #[test]
    fn a_second_range_reads_no_file() {
        let home = Home::new(&[line("2026-12-30T10:00:00+01:00")]);
        home.show("week");
        let kept = home.kept.record(home.dir.path());
        home.show("year");
        assert!(Arc::ptr_eq(&kept, &home.kept.record(home.dir.path())));
        home.append(&line("2026-12-30T11:00:00+01:00"), TODAY);
        assert_eq!(home.show("year")["total"]["n"], 2, "a new question is read");
    }

    #[test]
    fn nothing_is_kept_after_the_page_closes() {
        let home = Home::new(&[line("2026-12-30T10:00:00+01:00")]);
        home.show("week");
        let kept = Arc::downgrade(&home.kept.record(home.dir.path()));
        assert!(kept.upgrade().is_some());
        assert_eq!(home.ask(json!({ "done": true })).unwrap(), json!({}));
        assert!(kept.upgrade().is_none());
        assert!(home.kept.order.lock().iter().all(Vec::is_empty));
    }

    #[test]
    fn writers_in_parallel_lose_no_question() {
        let home = Home::new(&[]);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    for _ in 0..25 {
                        home.append(&line("2026-12-30T10:00:00+01:00"), TODAY);
                    }
                });
            }
        });
        let v = home.show("day");
        assert_eq!((&v["total"]["n"], &v["skipped"]), (&json!(100), &json!(0)));
    }

    #[test]
    fn a_hundred_thousand_lines_give_one_small_answer() {
        let one = |i: u32| {
            format!(
                "{{\"v\":1,\"at\":\"2026-12-{:02}T10:00:00Z\",\"who\":\"ext:e{}\",\"in\":2,\"exact\":true}}\n",
                1 + i % 30,
                i % 1000
            )
        };
        let home = Home::with(&(0..100_000).map(one).collect::<String>(), "");
        let v = home.show("year");
        assert_eq!(v["total"]["n"], 100_000);
        assert_eq!(v["total"]["in"], 200_000);
        assert_eq!(v["series"].as_array().unwrap().len(), SERIES + 1);
        assert_eq!(v["series"][SERIES]["title"], "996 others");
        assert_eq!(v["asked"].as_array().unwrap().len(), NAMED);
        assert_eq!(v["rows"].as_array().unwrap().len(), PAGE);
        assert_eq!(v["rowsTotal"], 100_000);
    }

    #[test]
    fn the_answer_is_small_for_a_year() {
        let home = Home::with(&many(400, 1, TODAY), "");
        for range in ["month", "year"] {
            let size = home.show(range).to_string().len();
            assert!(size < 40 * 1024, "{range}: {size} bytes");
        }
    }

    /// By hand, in a release build: `cargo test --release -p orrery-app --lib ask_usage -- --ignored --nocapture`.
    /// The number to look at is `first`: under 200 ms.
    #[test]
    #[ignore = "a timing, read by hand"]
    fn how_long_the_first_answer_takes() {
        let mut totals = json!({ "v": 1, "folded": "2026-11-19" }).to_string() + "\n";
        for i in 0..1100_u64 {
            let on = day("2026-11-19") - Days::new(i / 4);
            totals += &format!(
                "{{\"v\":1,\"day\":\"{on}\",\"who\":\"ext:e{}\",\"n\":60,\"in\":9000,\"cost\":0.1}}\n",
                i % 4
            );
        }
        let home = Home::with(&many(16_000, 400, TODAY), &totals);
        let start = std::time::Instant::now();
        assert_eq!(home.show("year")["total"]["n"], 16_000 + 1100 * 60);
        let first = start.elapsed();
        home.show("month");
        println!(
            "first {first:?}, another range {:?}",
            start.elapsed() - first
        );
    }
}
