//! Reviewing flashcards (P24): progress, and what to ask next.
//!
//! Progress is in `.ox/flashcards/` only, an append-only log for each device
//! (`<device>.jsonl`), a line for each grade, and for suspending, burying, undoing and
//! resetting. No device writes another's file, so nothing conflicts when they sync. The schedule
//! is worked out from all the logs together, in order of time, with FSRS. It is kept in memory,
//! and for long logs in the index (`.ox/index.sqlite`), with how far each log was read: a later
//! line that comes after all its card has seen is added to it, and anything else (an undo, an
//! older line that has only just synced) has it all worked out again.

use super::{CardRef, CardSet, DIR, Entry, Settings, cards, finish};
use crate::vault::{Error, Result, Vault};
use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, TimeZone, Utc};
use rs_fsrs::{Card as Memory, FSRS, Parameters, Rating, State as Stage};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// With nothing else to ask, a card still being learnt is asked this long before its time.
const AHEAD_MS: i64 = 20 * 60_000;
/// Logs longer than this keep what was worked out in the index, written again after as many
/// more lines.
const KEEP_AFTER: usize = 500;

/// One line of a log. `t` is ms since 1970, unique on its device.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Line {
    t: i64,
    /// The card's ID with the suffix of what was asked.
    c: String,
    /// 1 to 4: Again, Hard, Good, Easy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    g: Option<u8>,
    /// `suspend`, `resume`, `bury` (until `until`), `reset`, or `undo` (the line at `of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    op: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    until: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    of: Option<i64>,
}

/// What is known of one thing asked.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Progress {
    /// When it is due, and when it was last graded (ms); 0 when never.
    due: i64,
    last: i64,
    stability: f64,
    difficulty: f64,
    /// 0 new, 1 learning, 2 in review, 3 learning again.
    stage: u8,
    reps: i32,
    lapses: i32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    suspended: bool,
    #[serde(default)]
    buried: i64,
    /// The time of its last line.
    seen: i64,
}

/// A day's reviews.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Day {
    /// By grade.
    grades: [u32; 4],
    /// Cards seen for the first time.
    new: u32,
    /// Cards in review that were asked, and of them those remembered.
    asked: u32,
    kept: u32,
}

/// How far a log was read, and the end of what was read, to tell a log that was replaced.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
struct Mark {
    len: u64,
    tail: String,
}

/// All progress, as worked out.
#[derive(Serialize, Deserialize, Default)]
pub struct Book {
    /// The settings and version it was worked out with.
    key: String,
    logs: BTreeMap<String, Mark>,
    cards: HashMap<String, Progress>,
    days: BTreeMap<i32, Day>,
    lines: usize,
    /// How many lines it had when it was last kept in the index.
    #[serde(skip)]
    kept_at: usize,
    #[serde(skip)]
    loaded: bool,
    /// The time of the last line written here: each line of a device has its own.
    #[serde(skip)]
    wrote: i64,
}

// ---------------------------------------------------------------------------------------------
// Time

fn at(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(ms).single().unwrap_or_default()
}

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

/// The day a moment is in, where the user is, by the hour days start.
fn day_of(ms: i64, s: &Settings) -> i32 {
    (at(ms).with_timezone(&Local) - Duration::hours(s.day_start))
        .date_naive()
        .num_days_from_ce()
}

fn date(day: i32) -> NaiveDate {
    NaiveDate::from_num_days_from_ce_opt(day).unwrap_or_default()
}

/// When a day starts.
fn start_of(day: i32, s: &Settings) -> i64 {
    let naive = date(day).and_hms_opt(0, 0, 0).unwrap_or_default() + Duration::hours(s.day_start);
    // An hour the clocks skip: the one after it.
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| {
            Local
                .from_local_datetime(&(naive + Duration::hours(1)))
                .earliest()
        })
        .map_or(0, |t| t.timestamp_millis())
}

// ---------------------------------------------------------------------------------------------
// Scheduling

fn fsrs(s: &Settings) -> FSRS {
    FSRS::new(Parameters {
        request_retention: s.retention / 100.0,
        maximum_interval: s.max_interval,
        ..Default::default()
    })
}

fn rating(g: u8) -> Rating {
    match g {
        1 => Rating::Again,
        2 => Rating::Hard,
        3 => Rating::Good,
        _ => Rating::Easy,
    }
}

impl Progress {
    /// As FSRS has it, for an answer at `now`: the days since the last one are counted as the
    /// user's days, so an evening's card asked the next morning is a day old.
    fn memory(&self, now: i64, s: &Settings) -> Memory {
        let days = (day_of(now, s) - day_of(self.last, s)).max(0);
        Memory {
            due: at(self.due),
            stability: self.stability,
            difficulty: self.difficulty,
            reps: self.reps,
            lapses: self.lapses,
            state: match self.stage {
                0 => Stage::New,
                1 => Stage::Learning,
                2 => Stage::Review,
                _ => Stage::Relearning,
            },
            last_review: at(now) - Duration::days(days.into()),
            ..Default::default()
        }
    }

    fn grade(&mut self, now: i64, g: u8, f: &FSRS, s: &Settings) {
        let m = f.next(self.memory(now, s), at(now), rating(g)).card;
        self.due = m.due.timestamp_millis();
        self.last = now;
        self.stability = m.stability;
        self.difficulty = m.difficulty;
        self.stage = m.state as u8;
        self.reps = m.reps;
        self.lapses = m.lapses;
    }

    fn learning(&self) -> bool {
        self.stage == 1 || self.stage == 3
    }
}

impl Book {
    fn apply(&mut self, l: &Line, f: &FSRS, s: &Settings) {
        self.lines += 1;
        let p = self.cards.entry(l.c.clone()).or_default();
        p.seen = p.seen.max(l.t);
        if let Some(g) = l.g.filter(|g| (1..=4).contains(g)) {
            let d = self.days.entry(day_of(l.t, s)).or_default();
            d.grades[g as usize - 1] += 1;
            if p.stage == 0 {
                d.new += 1;
            } else if p.stage == 2 {
                d.asked += 1;
                d.kept += u32::from(g > 1);
            }
            p.grade(l.t, g, f, s);
            return;
        }
        match l.op.as_deref() {
            Some("suspend") => p.suspended = true,
            Some("resume") => {
                p.suspended = false;
                p.buried = 0;
            }
            Some("bury") => p.buried = l.until.unwrap_or(0),
            Some("reset") => {
                *p = Progress {
                    seen: p.seen,
                    suspended: p.suspended,
                    ..Default::default()
                }
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The logs

/// The logs there are, by name.
fn logs(v: &Vault) -> Vec<(String, PathBuf)> {
    let Ok(dir) = std::fs::read_dir(v.root().join(DIR)) else {
        return vec![];
    };
    let mut out: Vec<_> = dir
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.ends_with(".jsonl") && !name.starts_with('.')).then(|| (name, e.path()))
        })
        .collect();
    out.sort();
    out
}

/// The end of what was read of a log.
fn tail(b: &[u8]) -> String {
    crate::index::hash_bytes(&b[b.len().saturating_sub(256)..])
}

/// A log's whole lines from `from` on, and where they end. Lines that are not whole or not
/// understood are left.
fn read_log(path: &PathBuf, from: &Mark) -> std::io::Result<Option<(Vec<Line>, Mark)>> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len < from.len {
        return Ok(None);
    }
    let back = from.len.min(256);
    f.seek(SeekFrom::Start(from.len - back))?;
    let mut b = Vec::new();
    f.read_to_end(&mut b)?;
    if from.len > 0 && tail(&b[..back as usize]) != from.tail {
        return Ok(None);
    }
    let end = b
        .iter()
        .rposition(|&c| c == b'\n')
        .map_or(0, |p| p + 1)
        .max(back as usize);
    let lines = String::from_utf8_lossy(&b[back as usize..end])
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();
    let mark = Mark {
        len: from.len - back + end as u64,
        tail: tail(&b[..end]),
    };
    Ok(Some((lines, mark)))
}

/// The device a log is of: a copy a syncing program made (`a.sync-conflict-….jsonl`) is the
/// same device's.
fn device_of(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

fn key(s: &Settings) -> String {
    format!("1 {} {} {}", s.retention, s.max_interval, s.day_start)
}

/// The index's table for what was worked out.
fn kept(v: &Vault) -> rusqlite::Result<rusqlite::Connection> {
    let c = rusqlite::Connection::open(v.search_index_path())?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch("CREATE TABLE IF NOT EXISTS flashcards(id INTEGER PRIMARY KEY, book TEXT);")?;
    Ok(c)
}

impl Book {
    /// Bring it up to date with the logs and the settings.
    fn refresh(&mut self, v: &Vault, s: &Settings) {
        let key = key(s);
        let files = logs(v);
        if !self.loaded {
            self.loaded = true;
            let size: u64 = files
                .iter()
                .filter_map(|(_, p)| p.metadata().ok())
                .map(|m| m.len())
                .sum();
            // Short logs are quicker read than kept.
            if size > 40 * KEEP_AFTER as u64
                && v.search_index_path().is_file()
                && let Ok(text) = kept(v).and_then(|c| {
                    c.query_row("SELECT book FROM flashcards WHERE id = 1", [], |r| {
                        r.get::<_, String>(0)
                    })
                })
                && let Ok(b) = serde_json::from_str::<Book>(&text)
            {
                let lines = b.lines;
                *self = Book {
                    loaded: true,
                    kept_at: lines,
                    ..b
                };
            }
        }
        if (self.key != key || !self.add_new(&files, s)) && !self.rebuild(&files, s, key) {
            return;
        }
        if self.lines >= self.kept_at + KEEP_AFTER {
            self.kept_at = self.lines;
            let r = serde_json::to_string(self).map(|text| {
                kept(v).and_then(|c| {
                    c.execute(
                        "INSERT OR REPLACE INTO flashcards(id, book) VALUES (1, ?1)",
                        [text],
                    )
                })
            });
            if let Ok(Err(e)) = r {
                eprintln!("ox: the flashcards' schedule was not kept in the index: {e}");
            }
        }
    }

    /// Add the logs' new lines, if they come after what their cards have seen. False: it must
    /// all be worked out again.
    fn add_new(&mut self, files: &[(String, PathBuf)], s: &Settings) -> bool {
        if self.logs.keys().any(|n| !files.iter().any(|(f, _)| f == n)) {
            return false;
        }
        let mut new: Vec<(Line, &str)> = Vec::new();
        let mut marks = Vec::new();
        for (name, path) in files {
            let from = self.logs.get(name).cloned().unwrap_or_default();
            if path.metadata().is_ok_and(|m| m.len() == from.len) {
                continue;
            }
            match read_log(path, &from) {
                Ok(Some((lines, mark))) => {
                    // A second log of a device may repeat the lines of its first.
                    if !lines.is_empty()
                        && files
                            .iter()
                            .any(|(n, _)| n != name && device_of(n) == device_of(name))
                    {
                        return false;
                    }
                    new.extend(lines.into_iter().map(|l| (l, name.as_str())));
                    marks.push((name.clone(), mark));
                }
                Ok(None) => return false,
                Err(e) => eprintln!("ox: {}: {e}", path.display()),
            }
        }
        if new.iter().any(|(l, _)| {
            l.op.as_deref() == Some("undo") || self.cards.get(&l.c).is_some_and(|p| p.seen >= l.t)
        }) {
            return false;
        }
        new.sort_by(|a, b| (a.0.t, a.1).cmp(&(b.0.t, b.1)));
        let f = fsrs(s);
        for (l, _) in &new {
            self.apply(l, &f, s);
        }
        self.logs.extend(marks);
        true
    }

    fn rebuild(&mut self, files: &[(String, PathBuf)], s: &Settings, key: String) -> bool {
        let mut all: Vec<(Line, &str)> = Vec::new();
        let mut marks = BTreeMap::new();
        let mut seen: HashSet<(String, i64, String)> = HashSet::new();
        for (name, path) in files {
            let Ok(Some((lines, mark))) = read_log(path, &Mark::default()) else {
                // Unreadable for now: what was known stays.
                eprintln!("ox: {} cannot be read", path.display());
                return false;
            };
            marks.insert(name.clone(), mark);
            let device = device_of(name);
            for l in lines {
                if seen.insert((device.to_string(), l.t, l.c.clone())) {
                    all.push((l, device));
                }
            }
        }
        let undone: HashSet<(&str, i64)> = all
            .iter()
            .filter(|(l, _)| l.op.as_deref() == Some("undo"))
            .filter_map(|(l, d)| Some((*d, l.of?)))
            .collect();
        let mut keep: Vec<&(Line, &str)> = all
            .iter()
            .filter(|(l, d)| l.op.as_deref() != Some("undo") && !undone.contains(&(*d, l.t)))
            .collect();
        keep.sort_by(|a, b| (a.0.t, a.1).cmp(&(b.0.t, b.1)));
        *self = Book {
            key,
            logs: marks,
            loaded: true,
            wrote: self.wrote,
            ..Default::default()
        };
        let f = fsrs(s);
        for (l, _) in keep {
            self.apply(l, &f, s);
        }
        // Undone lines count towards the log's length, not the schedule.
        self.lines = all.len();
        true
    }

    /// Write a line to this device's log, and take it in. Its time.
    fn write(&mut self, v: &Vault, s: &Settings, mut l: Line) -> Result<i64> {
        // After all its card has seen, even from a device whose clock is ahead.
        l.t = now_ms()
            .max(self.wrote + 1)
            .max(self.cards.get(&l.c).map_or(0, |p| p.seen + 1));
        append(v, &l)?;
        self.wrote = l.t;
        self.refresh(v, s);
        Ok(l.t)
    }
}

/// This device's name in the logs: made once, at random, and kept out of the vault.
fn device(v: &Vault) -> String {
    static HERE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let local = v.local();
    let file = local
        .device_dir
        .or(local.computer_dir)
        .map(|d| d.join("flashcards-device"));
    let good = |s: &str| {
        !s.is_empty() && s.len() < 60 && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    };
    if let Some(name) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok())
        && good(name.trim())
    {
        return name.trim().to_string();
    }
    let name = HERE.get_or_init(|| {
        let id = uuid::Uuid::new_v4().simple().to_string();
        format!("{}-{}", std::env::consts::OS, &id[..8])
    });
    if let Some(f) = file {
        let _ = f.parent().map(std::fs::create_dir_all);
        if let Err(e) = std::fs::write(&f, format!("{name}\n")) {
            eprintln!("ox: {}: {e}", f.display());
        }
    }
    name.clone()
}

fn append(v: &Vault, l: &Line) -> Result<()> {
    let dir = v.root().join(DIR);
    std::fs::create_dir_all(&dir)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(dir.join(format!("{}.jsonl", device(v))))?;
    let mut text = serde_json::to_string(l).map_err(|e| Error::Invalid(e.to_string()))?;
    text.push('\n');
    // A line cut short (the battery ran out) is ended first.
    if f.metadata()?.len() > 0 {
        f.seek(SeekFrom::End(-1))?;
        let mut last = [0u8];
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            text.insert(0, '\n');
        }
    }
    f.write_all(text.as_bytes())?;
    f.sync_data()?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// What to ask

/// One thing to ask: a card, and which of its asks.
#[derive(Clone)]
struct Ask<'a> {
    e: &'a Entry,
    ask: String,
    p: Option<Progress>,
}

impl Ask<'_> {
    fn key(&self) -> String {
        format!("{}{}", self.e.card.id.as_deref().unwrap_or(""), self.ask)
    }
}

/// What there is to ask now, each kind in order.
#[derive(Default)]
struct Queue<'a> {
    learning: Vec<Ask<'a>>,
    due: Vec<Ask<'a>>,
    new: Vec<Ask<'a>>,
}

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
struct Counts {
    new: usize,
    learning: usize,
    due: usize,
}

fn in_deck(deck: &str, wanted: &[String]) -> bool {
    wanted.is_empty()
        || wanted.iter().any(|w| {
            deck == w
                || deck
                    .strip_prefix(w.as_str())
                    .is_some_and(|r| r.starts_with('/'))
        })
}

impl Book {
    fn asks<'a>(&self, e: &'a Entry) -> Vec<Ask<'a>> {
        e.card
            .asks()
            .into_iter()
            .map(|ask| {
                let p = e
                    .card
                    .id
                    .as_ref()
                    .and_then(|id| self.cards.get(&format!("{id}{ask}")))
                    .cloned();
                Ask { e, ask, p }
            })
            .collect()
    }

    /// What there is to ask of the decks at `now`, before the day's limits. Of one card's asks
    /// only one comes each day; one being learnt keeps the others waiting.
    fn queue<'a>(&self, set: &'a CardSet, decks: &[String], now: i64, s: &Settings) -> Queue<'a> {
        let today = day_of(now, s);
        let mut q = Queue::default();
        for e in set
            .cards
            .iter()
            .filter(|e| !e.duplicate && in_deck(&e.deck, decks))
        {
            let asks: Vec<Ask> = self
                .asks(e)
                .into_iter()
                .filter(|a| a.p.as_ref().is_none_or(|p| !p.suspended && p.buried <= now))
                .collect();
            let graded_today = |a: &Ask| {
                a.p.as_ref()
                    .is_some_and(|p| p.last > 0 && day_of(p.last, s) == today)
            };
            let (learning, rest): (Vec<Ask>, Vec<Ask>) = asks
                .into_iter()
                .partition(|a| a.p.as_ref().is_some_and(Progress::learning));
            if !learning.is_empty() {
                q.learning.extend(learning);
                continue;
            }
            if self.asks(e).iter().any(graded_today) {
                continue;
            }
            let stage = |a: &Ask| a.p.as_ref().map_or(0, |p| p.stage);
            let due = rest
                .iter()
                .filter(|a| {
                    stage(a) == 2 && a.p.as_ref().is_some_and(|p| day_of(p.due, s) <= today)
                })
                .min_by_key(|a| a.p.as_ref().map_or(0, |p| p.due));
            if let Some(a) = due {
                q.due.push(a.clone());
            } else if let Some(a) = rest.iter().find(|a| stage(a) == 0) {
                q.new.push(a.clone());
            }
        }
        q.learning
            .sort_by_key(|a| a.p.as_ref().map_or(0, |p| p.due));
        // The longest due first; within a day, mixed, and the same way until the day ends.
        q.due.sort_by_cached_key(|a| {
            let day = a.p.as_ref().map_or(0, |p| day_of(p.due, s));
            (day, mix(&format!("{today}{}", a.key())))
        });
        q
    }

    /// How many new and due cards the day's limits still allow.
    fn left_today(&self, now: i64, s: &Settings) -> (usize, usize) {
        let d = self.days.get(&day_of(now, s)).cloned().unwrap_or_default();
        (
            s.new_per_day.saturating_sub(d.new as usize),
            s.reviews_per_day.saturating_sub(d.asked as usize),
        )
    }

    fn counts(&self, q: &Queue, now: i64, s: &Settings) -> Counts {
        let (new, due) = self.left_today(now, s);
        Counts {
            new: q.new.len().min(new),
            learning: q.learning.len(),
            due: q.due.len().min(due),
        }
    }

    /// The card to ask now, with what is left, or when the next one comes.
    fn next(&self, set: &CardSet, decks: &[String], now: i64, s: &Settings) -> Value {
        let q = self.queue(set, decks, now, s);
        let left = self.counts(&q, now, s);
        let soon = q.learning.first();
        let due_at = |a: &Ask| a.p.as_ref().map_or(0, |p| p.due);
        let pick = soon
            .filter(|a| due_at(a) <= now)
            .or_else(|| q.due.first().filter(|_| left.due > 0))
            .or_else(|| q.new.first().filter(|_| left.new > 0))
            .or_else(|| soon.filter(|a| due_at(a) <= now + AHEAD_MS));
        json!({
            "card": pick.map(|a| self.card(a, now, s)),
            "left": left,
            "wait": soon.filter(|_| pick.is_none()).map(|a| due_at(a) - now),
            // Held back by the day's limits.
            "held": { "new": q.new.len() - left.new, "due": q.due.len() - left.due },
        })
    }

    /// A card as the review shows it.
    fn card(&self, a: &Ask, now: i64, s: &Settings) -> Value {
        let (front, back) = a.e.card.sides(&a.ask);
        let p = a.p.clone().unwrap_or_default();
        let next = fsrs(s).repeat(p.memory(now, s), at(now));
        let grades: Vec<i64> = (1..=4)
            .map(|g| {
                next.get(&rating(g))
                    .map_or(0, |i| i.card.due.timestamp_millis() - now)
            })
            .collect();
        json!({
            "key": a.e.card.id.as_ref().map(|_| a.key()),
            "ask": a.ask,
            "ref": reference(a.e),
            "kind": a.e.card.kind,
            "deck": a.e.deck,
            "tags": a.e.tags,
            "front": front,
            "back": back,
            "stage": p.stage,
            "grades": grades,
        })
    }
}

fn reference(e: &Entry) -> CardRef {
    CardRef {
        id: e.card.id.clone(),
        path: e.path.clone(),
        line: e.card.line,
        front: e.card.front.clone(),
    }
}

fn mix(s: &str) -> u64 {
    xxhash_rust::xxh3::xxh3_64(s.as_bytes())
}

// ---------------------------------------------------------------------------------------------
// Methods

fn params<T: DeserializeOwned>(p: Value) -> Result<T> {
    let p = if p.is_null() { json!({}) } else { p };
    serde_json::from_value(p).map_err(|e| Error::Invalid(format!("bad params: {e}")))
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct DecksP {
    decks: Vec<String>,
    /// The key of the card on screen: that one again, as its note has it now, while it is there.
    keep: Option<String>,
}

#[derive(Deserialize)]
struct AnswerP {
    card: CardRef,
    #[serde(default)]
    ask: String,
    grade: u8,
    #[serde(default)]
    decks: Vec<String>,
}

#[derive(Deserialize)]
struct ActP {
    card: CardRef,
    /// Which of its asks; none: all of them.
    #[serde(default)]
    ask: Option<String>,
    op: String,
    #[serde(default)]
    decks: Vec<String>,
}

#[derive(Deserialize)]
struct UndoP {
    /// The lines to undo: (when, the card's key).
    lines: Vec<(i64, String)>,
    #[serde(default)]
    decks: Vec<String>,
}

#[derive(Deserialize)]
struct NoteP {
    path: String,
    /// The note's text as it is in the editor; none: as indexed.
    text: Option<String>,
}

pub fn dispatch(v: &Vault, method: &str, p: Value) -> Result<Value> {
    let s = Settings::from_config(&v.config());
    let set = cards(v);
    let mut book = v.flashcards.book.lock();
    book.refresh(v, &s);
    let now = now_ms();
    match method {
        "flashcards.decks" => Ok(decks(&book, &set, now, &s)),
        "flashcards.next" => {
            let p: DecksP = params(p)?;
            let mut out = book.next(&set, &p.decks, now, &s);
            if let Some(a) = p.keep.and_then(|k| ask_of(&book, &set, &k)) {
                out["card"] = book.card(&a, now, &s);
            }
            Ok(out)
        }
        "flashcards.status" => Ok(status(&book, &set, now, &s)),
        "flashcards.answer" => {
            let a: AnswerP = params(p)?;
            if !(1..=4).contains(&a.grade) {
                return Err(Error::Invalid("a grade is 1 to 4".into()));
            }
            let id = finish(v, &a.card)?;
            let c = format!("{id}{}", a.ask);
            let t = book.write(v, &s, line(&c, Some(a.grade), None))?;
            let set = cards(v);
            let mut out = book.next(&set, &a.decks, now_ms(), &s);
            out["lines"] = json!([[t, c]]);
            Ok(out)
        }
        "flashcards.act" => {
            let a: ActP = params(p)?;
            if !["suspend", "resume", "bury", "reset"].contains(&a.op.as_str()) {
                return Err(Error::Invalid(format!("no such action: {}", a.op)));
            }
            let id = finish(v, &a.card)?;
            let set = cards(v);
            let asks = match a.ask {
                Some(k) => vec![k],
                None => set.by_id(&id).map(|e| e.card.asks()).unwrap_or_default(),
            };
            let mut lines = vec![];
            for k in asks {
                let c = format!("{id}{k}");
                let mut l = line(&c, None, Some(&a.op));
                if a.op == "bury" {
                    l.until = Some(start_of(day_of(now, &s) + 1, &s));
                }
                lines.push((book.write(v, &s, l)?, c));
            }
            let mut out = book.next(&set, &a.decks, now_ms(), &s);
            out["lines"] = json!(lines);
            Ok(out)
        }
        "flashcards.undo" => {
            let u: UndoP = params(p)?;
            for (t, c) in &u.lines {
                let mut l = line(c, None, Some("undo"));
                l.of = Some(*t);
                book.write(v, &s, l)?;
            }
            // The card again, where it was undone.
            let mut out = book.next(&set, &u.decks, now, &s);
            let card = u
                .lines
                .first()
                .and_then(|(_, c)| Some(book.card(&ask_of(&book, &set, c)?, now, &s)));
            if let Some(c) = card {
                out["card"] = c;
            }
            Ok(out)
        }
        "flashcards.cram" => {
            let p: DecksP = params(p)?;
            let all: Vec<Value> = set
                .cards
                .iter()
                .filter(|e| !e.duplicate && in_deck(&e.deck, &p.decks))
                .flat_map(|e| book.asks(e))
                .filter(|a| a.p.as_ref().is_none_or(|p| !p.suspended))
                .map(|a| book.card(&a, now, &s))
                .collect();
            Ok(json!({ "cards": all }))
        }
        "flashcards.stats" => Ok(stats(&book, &set, now, &s)),
        "flashcards.note" => {
            let p: NoteP = params(p)?;
            note(v, &book, &set, &p, now, &s)
        }
        _ => Err(Error::NotFound(format!("method {method}"))),
    }
}

/// What a key names: a card's ID with the suffix of one of its asks.
fn ask_of<'a>(book: &Book, set: &'a CardSet, key: &str) -> Option<Ask<'a>> {
    let (id, ask) = key.split_at(key.find('/').unwrap_or(key.len()));
    let asks = book.asks(set.by_id(id)?);
    asks.into_iter().find(|a| a.ask == ask)
}

fn line(c: &str, g: Option<u8>, op: Option<&str>) -> Line {
    Line {
        t: 0,
        c: c.to_string(),
        g,
        op: op.map(str::to_string),
        until: None,
        of: None,
    }
}

/// Every deck, the levels above them included, with what is left today; and the cards set
/// aside.
fn decks(book: &Book, set: &CardSet, now: i64, s: &Settings) -> Value {
    let q = book.queue(set, &[], now, s);
    #[derive(Default)]
    struct Row {
        cards: usize,
        new: usize,
        learning: usize,
        due: usize,
    }
    let mut rows: BTreeMap<String, Row> = BTreeMap::new();
    let mut each = |deck: &str, f: &dyn Fn(&mut Row)| {
        let mut end = 0;
        while end < deck.len() {
            end = deck[end..].find('/').map_or(deck.len(), |p| end + p);
            f(rows.entry(deck[..end].to_string()).or_default());
            end += 1;
        }
    };
    let mut aside = Vec::new();
    for e in &set.cards {
        let asks = book.asks(e);
        each(&e.deck, &|r| r.cards += asks.len());
        for a in asks {
            let p = a.p.clone().unwrap_or_default();
            let why = if e.duplicate {
                "duplicate"
            } else if p.suspended {
                "suspended"
            } else if p.buried > now {
                "buried"
            } else {
                continue;
            };
            aside.push(json!({ "why": why, "ref": reference(e), "ask": a.ask, "deck": e.deck, "front": a.e.card.sides(&a.ask).0 }));
            if e.duplicate {
                break;
            }
        }
    }
    for a in &q.new {
        each(&a.e.deck, &|r| r.new += 1);
    }
    for a in &q.learning {
        each(&a.e.deck, &|r| r.learning += 1);
    }
    for a in &q.due {
        each(&a.e.deck, &|r| r.due += 1);
    }
    let (new, due) = book.left_today(now, s);
    let rows: Vec<Value> = rows
        .iter()
        .map(|(name, r)| {
            json!({ "name": name, "cards": r.cards, "new": r.new.min(new), "learning": r.learning, "due": r.due.min(due) })
        })
        .collect();
    json!({ "decks": rows, "left": book.counts(&q, now, s), "aside": aside })
}

/// For the status bar and the phone's reminder: what is left now, and how many cards there will
/// be on each of the next days if none is reviewed until then.
fn status(book: &Book, set: &CardSet, now: i64, s: &Settings) -> Value {
    let today = day_of(now, s);
    let q = book.queue(set, &[], now, s);
    let left = book.counts(&q, now, s);
    let days: Vec<Value> = (0..14)
        .map(|i| {
            let n = if i == 0 {
                left.new + left.learning + left.due
            } else {
                // Just after that day starts.
                let then = start_of(today + i, s) + 1;
                let q = book.queue(set, &[], then, s);
                q.learning.len()
                    + q.due.len().min(s.reviews_per_day)
                    + q.new.len().min(s.new_per_day)
            };
            json!({ "date": date(today + i).to_string(), "cards": n })
        })
        .collect();
    let wait = q
        .learning
        .first()
        .and_then(|a| a.p.as_ref())
        .map(|p| p.due - now);
    json!({ "left": left, "days": days, "wait": wait, "cards": set.cards.len() })
}

fn stats(book: &Book, set: &CardSet, now: i64, s: &Settings) -> Value {
    let today = day_of(now, s);
    let day = |d: i32| book.days.get(&d).cloned().unwrap_or_default();
    let past: Vec<Value> = (0..30)
        .rev()
        .map(|i| {
            let d = day(today - i);
            json!({ "date": date(today - i).to_string(), "grades": d.grades, "new": d.new })
        })
        .collect();
    let mut coming = vec![0usize; 30];
    let mut stages = [0usize; 3];
    let mut suspended = 0;
    for e in set.cards.iter().filter(|e| !e.duplicate) {
        for a in book.asks(e) {
            let p = a.p.unwrap_or_default();
            if p.suspended {
                suspended += 1;
                continue;
            }
            stages[match p.stage {
                0 => 0,
                2 => 2,
                _ => 1,
            }] += 1;
            if p.stage != 0 {
                let i = (day_of(p.due.max(p.buried), s) - today).max(0) as usize;
                if let Some(n) = coming.get_mut(i) {
                    *n += 1;
                }
            }
        }
    }
    let kept = |days: i32| {
        let (mut asked, mut kept) = (0, 0);
        for (_, d) in book.days.range(today - days + 1..=today) {
            asked += d.asked;
            kept += d.kept;
        }
        json!({ "days": days, "asked": asked, "kept": kept })
    };
    let mut streak = 0;
    let reviewed = |d: i32| day(d).grades.iter().sum::<u32>() > 0;
    let from = if reviewed(today) { today } else { today - 1 };
    while reviewed(from - streak) {
        streak += 1;
    }
    let coming: Vec<Value> = coming
        .iter()
        .enumerate()
        .map(|(i, n)| json!({ "date": date(today + i as i32).to_string(), "cards": n }))
        .collect();
    json!({
        "past": past,
        "coming": coming,
        "remembered": [kept(30), kept(365)],
        "goal": s.retention,
        "stages": { "new": stages[0], "learning": stages[1], "review": stages[2], "suspended": suspended },
        "streak": streak,
    })
}

/// A note's cards, for the editor: their two sides and when each of their asks is due.
fn note(v: &Vault, book: &Book, set: &CardSet, p: &NoteP, now: i64, s: &Settings) -> Result<Value> {
    let parsed = match &p.text {
        Some(t) => std::sync::Arc::new(crate::parse::parse_markdown(t)),
        None => v
            .index()
            .files
            .get(&p.path)
            .and_then(|e| e.note.clone())
            .ok_or_else(|| Error::NotFound(p.path.clone()))?,
    };
    let mut seen = HashSet::new();
    let cards: Vec<Value> = super::entries(&parsed, &p.path)
        .iter()
        .map(|e| {
            let c = &e.card;
            let duplicate = c.id.as_ref().is_some_and(|id| {
                !seen.insert(id.clone()) || set.by_id(id).is_some_and(|f| f.path < p.path)
            });
            let asks: Vec<Value> = book
                .asks(e)
                .iter()
                .map(|a| {
                    let p = a.p.clone().unwrap_or_default();
                    json!({
                        "ask": a.ask,
                        "stage": p.stage,
                        "due": (p.stage != 0).then_some(p.due),
                        "days": (p.stage == 2).then(|| day_of(p.due, s) - day_of(now, s)),
                        "suspended": p.suspended,
                        "buried": p.buried > now,
                    })
                })
                .collect();
            json!({
                "ref": reference(e),
                "end": c.end,
                "kind": c.kind,
                "deck": e.deck,
                "front": super::format::shown(&c.front, &c.clozes, None),
                "back": c.back,
                "both": c.both,
                "duplicate": duplicate,
                "asks": asks,
            })
        })
        .collect();
    Ok(json!({ "cards": cards }))
}

#[cfg(test)]
mod tests {
    use super::super::tests::vault;
    use super::*;
    use std::sync::Arc;

    const DAY: i64 = 86_400_000;

    fn call(v: &Arc<Vault>, m: &str, p: Value) -> Value {
        dispatch(v, &format!("flashcards.{m}"), p).unwrap()
    }

    fn put_log(v: &Vault, device: &str, lines: &[Line]) {
        let dir = v.root().join(DIR);
        std::fs::create_dir_all(&dir).unwrap();
        let text: String = lines
            .iter()
            .map(|l| serde_json::to_string(l).unwrap() + "\n")
            .collect();
        std::fs::write(dir.join(format!("{device}.jsonl")), text).unwrap();
    }

    fn graded(t: i64, c: &str, g: u8) -> Line {
        Line {
            t,
            ..line(c, Some(g), None)
        }
    }

    fn book(v: &Vault) -> Book {
        let mut b = Book::default();
        b.refresh(v, &Settings::from_config(&v.config()));
        b
    }

    const NOTE: &str = "::: {.flashcard #one}\nq1\n. . .\na1\n:::\n\n::: {.flashcards .both deck=\"es/animals\"}\nperro\n: dog\n\n[gato]{#gato}\n: cat\n:::\n\n::: {.flashcard #cl deck=es}\n[a]{.cloze n=1} [b]{.cloze n=2}\n:::\n";

    #[test]
    fn a_review_from_start_to_end() {
        let (d, v) = vault(&[("Cards.md", NOTE)]);
        let decks = call(&v, "decks", json!(null));
        assert_eq!(
            decks["decks"],
            json!([
                { "name": "Cards", "cards": 1, "new": 1, "learning": 0, "due": 0 },
                { "name": "es", "cards": 6, "new": 3, "learning": 0, "due": 0 },
                { "name": "es/animals", "cards": 4, "new": 2, "learning": 0, "due": 0 }
            ])
        );
        // One of each card's asks a day; the levels above a deck hold it.
        let mut r = call(&v, "next", json!({ "decks": ["es"] }));
        assert_eq!(r["left"], json!({ "new": 3, "learning": 0, "due": 0 }));
        assert_eq!(r["card"]["front"], "perro");
        assert_eq!(r["card"]["key"], Value::Null);
        assert_eq!(r["card"]["grades"][0], 60_000);
        // The first answer writes the card's ID to the note, and nothing else.
        r = call(
            &v,
            "answer",
            json!({ "card": r["card"]["ref"], "ask": "", "grade": 4, "decks": ["es"] }),
        );
        let key = r["lines"][0][1].as_str().unwrap().to_string();
        let text = std::fs::read_to_string(d.path().join("Cards.md")).unwrap();
        assert_eq!(text, NOTE.replace("perro", &format!("[perro]{{#{key}}}")));
        assert_eq!(r["left"], json!({ "new": 2, "learning": 0, "due": 0 }));
        assert_eq!(r["card"]["front"], "gato");
        // Good on a new card: being learnt, and it comes after the others.
        r = call(
            &v,
            "answer",
            json!({ "card": r["card"]["ref"], "ask": "", "grade": 3, "decks": ["es"] }),
        );
        assert_eq!(r["left"], json!({ "new": 1, "learning": 1, "due": 0 }));
        assert_eq!(r["card"]["front"], "[…]{.cloze-hidden} b");
        let undo = r["lines"].clone();
        // Undo, and it is asked again.
        r = call(&v, "undo", json!({ "lines": undo, "decks": ["es"] }));
        assert_eq!(r["card"]["key"], "gato");
        assert_eq!(r["left"], json!({ "new": 2, "learning": 0, "due": 0 }));
        call(
            &v,
            "answer",
            json!({ "card": r["card"]["ref"], "ask": "", "grade": 3 }),
        );
        // Burying and suspending one ask leaves its siblings.
        r = call(&v, "next", json!({ "decks": ["es"] }));
        assert_eq!(r["card"]["key"], "cl/1");
        r = call(
            &v,
            "act",
            json!({ "card": r["card"]["ref"], "ask": "/1", "op": "suspend", "decks": ["es"] }),
        );
        assert_eq!(r["card"]["key"], "cl/2");
        r = call(
            &v,
            "act",
            json!({ "card": r["card"]["ref"], "ask": "/2", "op": "bury", "decks": ["es"] }),
        );
        // Nothing else is left: the card being learnt is asked before its ten minutes.
        assert_eq!(r["card"]["key"], "gato");
        let aside = call(&v, "decks", json!(null))["aside"].clone();
        assert_eq!(aside[0]["why"], "suspended");
        assert_eq!(aside[1]["why"], "buried");
        r = call(
            &v,
            "answer",
            json!({ "card": r["card"]["ref"], "ask": "", "grade": 3, "decks": ["es"] }),
        );
        assert_eq!(r["card"], Value::Null);
        assert_eq!(r["wait"], Value::Null);
        // One log, for this device, with a line for each thing done.
        let logs = logs(&v);
        assert_eq!(logs.len(), 1);
        let n = std::fs::read_to_string(&logs[0].1).unwrap().lines().count();
        assert_eq!(n, 7);
        // Cramming leaves it as it is.
        let crammed = call(&v, "cram", json!({ "decks": ["es"] }));
        assert_eq!(crammed["cards"].as_array().unwrap().len(), 5);
        // The note's cards, with when they are due.
        let n = call(&v, "note", json!({ "path": "Cards.md" }));
        assert_eq!(n["cards"][1]["asks"][0]["stage"], 2);
        assert!(n["cards"][1]["asks"][0]["days"].as_i64().unwrap() > 7);
        assert_eq!(n["cards"][1]["asks"][1]["stage"], 0);
        assert_eq!(n["cards"][3]["asks"][0]["suspended"], true);
        let st = call(&v, "stats", json!(null));
        assert_eq!(st["past"][29]["grades"], json!([0, 0, 2, 1]));
        assert_eq!(st["streak"], 1);
        // Another Ox reading the logs has the same.
        let b = book(&v);
        assert_eq!(b.cards, v.flashcards.book.lock().cards);
        assert_eq!(b.days, v.flashcards.book.lock().days);
    }

    #[test]
    fn two_devices_count_together_in_any_order() {
        let (_d, v) = vault(&[("Cards.md", NOTE)]);
        let t = now_ms() - 40 * DAY;
        let a = [graded(t, "one", 3), graded(t + 600_000, "one", 3)];
        let b = [
            graded(t + 5 * DAY, "one", 3),
            graded(t + 5 * DAY, "gato", 1),
        ];
        put_log(&v, "phone", &b);
        let mut book1 = book(&v);
        assert_eq!(book1.cards["one"].reps, 1);
        // The computer's older reviews arrive later: all of them count, in order of time.
        put_log(&v, "computer", &a);
        let s = Settings::from_config(&v.config());
        book1.refresh(&v, &s);
        assert_eq!(book1.cards["one"].reps, 3);
        assert_eq!(book1.cards, book(&v).cards);
        // A copy that a syncing program made repeats nothing.
        put_log(&v, "phone.sync-conflict-20261227-100000-ABCDEFG", &b);
        book1.refresh(&v, &s);
        assert_eq!(book1.cards["one"].reps, 3);
        // A line half written is left until it is whole.
        let f = v.root().join(DIR).join("phone.jsonl");
        let text = std::fs::read_to_string(&f).unwrap();
        std::fs::write(&f, format!("{text}{{\"t\":{},\"c\":\"on", now_ms())).unwrap();
        book1.refresh(&v, &s);
        assert_eq!(book1.cards["one"].reps, 3);
        // Another setting works it all out again.
        let s2 = Settings {
            retention: 80.0,
            ..s.clone()
        };
        let due = book1.cards["one"].due;
        book1.refresh(&v, &s2);
        assert!(book1.cards["one"].due > due, "a lower goal: longer");
    }

    #[test]
    fn days_and_limits() {
        let mut text = String::new();
        for i in 0..5 {
            text.push_str(&format!("::: {{.flashcard #c{i}}}\nq\n. . .\na\n:::\n\n"));
        }
        let (_d, v) = vault(&[
            ("Cards.md", &text),
            (
                ".ox/config.toml",
                "[plugins.flashcards]\nnew_per_day = 2\nreviews_per_day = 1\n",
            ),
        ]);
        let s = Settings::from_config(&v.config());
        let t = now_ms() - 60 * DAY;
        let old: Vec<Line> = (0..3).map(|i| graded(t + i, &format!("c{i}"), 4)).collect();
        put_log(&v, "computer", &old);
        let r = call(&v, "next", json!(null));
        assert_eq!(r["left"], json!({ "new": 2, "learning": 0, "due": 1 }));
        assert_eq!(r["held"], json!({ "new": 0, "due": 2 }));
        let r = call(
            &v,
            "answer",
            json!({ "card": r["card"]["ref"], "grade": 3 }),
        );
        assert_eq!(r["left"], json!({ "new": 2, "learning": 0, "due": 0 }));
        assert_eq!(r["card"]["stage"], 0);
        let st = call(&v, "stats", json!(null));
        assert_eq!(st["remembered"][0]["asked"], 1);
        // Tomorrow's count, for the reminder: the limits start again.
        let st = call(&v, "status", json!(null));
        assert_eq!(st["days"][1]["cards"], 3);
        // An evening's card is a day old the next morning.
        let today = day_of(now_ms(), &s);
        let (evening, morning) = (
            start_of(today, &s) - 2 * 3_600_000,
            start_of(today, &s) + 3_600_000,
        );
        assert_eq!(day_of(evening, &s) + 1, day_of(morning, &s));
        let p = Progress {
            last: evening,
            stage: 2,
            stability: 1.0,
            difficulty: 5.0,
            ..Default::default()
        };
        let days = (at(morning) - p.memory(morning, &s).last_review).num_days();
        assert_eq!(days, 1);
    }

    #[test]
    fn long_logs_are_kept_in_the_index() {
        let (_d, v) = vault(&[("Cards.md", NOTE)]);
        let s = Settings::from_config(&v.config());
        let t = now_ms() - 400 * DAY;
        let mut lines: Vec<Line> = (0..700)
            .map(|i| graded(t + i * 3_600_000, &format!("c{}", i % 40), 3))
            .collect();
        put_log(&v, "computer", &lines);
        let first = book(&v);
        assert_eq!(first.kept_at, 700);
        // The next start reads the rest of the log only (a line changed in what was read, but
        // not in its end, is not seen).
        lines[0].g = Some(1);
        lines.push(graded(now_ms() - DAY, "one", 4));
        put_log(&v, "computer", &lines);
        let second = book(&v);
        assert_eq!((second.kept_at, second.lines), (700, 701));
        assert_eq!(second.cards["c0"], first.cards["c0"]);
        assert_eq!(second.cards["one"].reps, 1);
        // A log that was replaced is read again.
        put_log(&v, "computer", &lines[..600]);
        let mut third = book(&v);
        assert_eq!(third.lines, 600);
        third.refresh(&v, &s);
        assert_eq!(third.lines, 600);
        assert_ne!(third.cards["c0"], first.cards["c0"]);
    }
}
