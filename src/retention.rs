//! conforms: web-the-next-pack-goes-from-seal-to-seal-on-one-branch
//!
//! **Which runs the next pack of an agent holds** (Spec 7.13), and why each
//! other run that is old enough is not packed. It reads what the catalog says
//! of the runs, and writes nothing.
//!
//! The runs are the lines of a tree and the save points are its forks. A run
//! that ended with a save point of its own can **seal** a pack. Every other run
//! goes along with one that can: a crashed run with the run whose `load` said
//! so, and any other with the next one on its branch.

use std::collections::{BTreeSet, HashMap};

use chrono::{DateTime, TimeDelta, Utc};

use crate::store::catch::RunRow;
use crate::store::pack::RunKey;

/// One run of the agent, as the catalog and the trace store hold it.
#[derive(Debug, Clone)]
pub struct Run {
    pub row: RunRow,
    /// Its feed's place among the agent's.
    pub place: i32,
    /// No line of it can still come.
    pub finished: bool,
    /// Every line of it was read for the list of save points.
    pub read: bool,
    /// The save points that the list says it made first.
    pub made: Vec<String>,
    /// A line of it is lost, does not fit the line before it, or came twice.
    pub broken: bool,
    /// Each line of it follows the one before it, or a break says why not;
    /// none where that is not known yet.
    pub follows: Option<bool>,
    /// Its loose file's length, none where that cannot be told.
    pub held: Option<u64>,
}

impl Run {
    pub fn key(&self) -> RunKey {
        (self.row.feed_id.clone(), self.row.run_n)
    }

    /// The run's own name, or where it stands.
    pub fn name(&self) -> String {
        let stands = || format!("run {} of feed {}", self.row.run_n, self.place);
        self.row.run_id.clone().unwrap_or_else(stands)
    }

    pub fn loose(&self) -> bool {
        self.row.dropped.is_none() && self.row.packed.is_none()
    }

    /// **Whether it can seal a pack**: a save point of its own stands before
    /// its `unload`.
    fn seals(&self) -> bool {
        let facts = &self.row.facts;
        let last = facts.last_save_point.as_ref();
        facts.replay.is_none()
            && last
                .zip(facts.unload)
                .is_some_and(|(point, unload)| point.1 < unload.0)
    }

    /// The save points that a later run can have started from as this one's.
    fn makes(&self) -> impl Iterator<Item = &str> {
        let last = self.row.facts.last_save_point.as_ref();
        let last = last.map(|(last, _)| last.as_str());
        self.made.iter().map(String::as_str).chain(last)
    }
}

/// **Why a run that is old enough is not in the next pack.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    NotRead,
    /// Nothing says when it ended.
    NoEnd,
    Broken,
    /// Its file is not the length its row says.
    Length,
    /// Breaks were counted together that may be its own, and its file has not
    /// been read for them yet.
    Unsure,
    /// Lines of it are missing or do not follow, and no break of its own says
    /// so.
    Unnamed,
    /// No run after it that it can go with ended with a save point.
    NoSeal,
    /// It goes with this run, which is not old enough yet.
    Young(String),
    /// The save point that it would go with stands on the agent no more.
    NotHeld,
    /// It waits for this run, which cannot be packed now.
    Waits(String),
    /// It can be packed, in a later pack.
    Later,
}

impl Why {
    pub fn said(&self) -> String {
        match self {
            Why::NotRead => {
                "Its file has not been read for its save points yet. The server reads old traces once an hour.".into()
            }
            Why::NoEnd => "Nothing says when it ended, since no run came after it.".into(),
            Why::Broken => {
                "A line of it is lost, came twice, or does not follow the line before it. Drop the run, or leave it: until then no later run of its line is packed.".into()
            }
            Why::Length => {
                "Its file does not have the length that was stored. Drop the run, or leave it: until then no later run of its line is packed.".into()
            }
            Why::Unsure => {
                "Some of its lines may be missing, since the trace store refused writes for a time. The server reads such a file once an hour, and this page then says what it found.".into()
            }
            Why::Unnamed => {
                "Some of its lines are missing or do not follow each other, and no note says where. That can be where there were too many gaps to note each one. It can never be packed. Drop the run, or leave it: until then no later run of its line is packed.".into()
            }
            Why::NoSeal => {
                "No later run of its line has ended with a save point yet, and a pack ends at one.".into()
            }
            Why::Young(name) => format!("It is packed together with {name}, which is not old enough yet."),
            Why::NotHeld => {
                "The agent no longer has the save point that its pack would end at. It goes into the pack of a later one on its line.".into()
            }
            Why::Waits(name) => format!("It waits for {name}, which cannot be packed now."),
            Why::Later => "It goes into a later pack. One pack is made in a day.".into(),
        }
    }
}

/// **The next pack**, as nothing has begun it yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Next {
    /// By their feed's place and their line.
    pub runs: Vec<RunKey>,
    /// The bytes of their loose files.
    pub bytes: u64,
    pub seal: String,
    /// When the run that it is sealed to ended.
    pub ends: DateTime<Utc>,
    /// The pack before it on its branch.
    pub before: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choice {
    pub next: Option<Next>,
    /// The runs that are not in it for another reason than their age, by
    /// their names.
    pub left: Vec<(String, Why)>,
    /// How many runs are not old enough.
    pub young: usize,
    /// How many have not ended.
    pub open: usize,
}

/// What stands against one run by itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Bar {
    Open,
    NotRead,
    NoEnd,
    Young,
    Broken,
    Length,
    Unsure,
    Unnamed,
    /// Behind this run, whose lines may say more of it.
    Behind(usize),
}

/// **The runs of the next pack** (Spec 7.13) by its four rules, where a run
/// ends `days` whole days before `now`. `runs` stand by their feed's place and
/// their line.
///
/// Of more than one branch the one with the oldest run comes first, so none
/// waits for ever, and it goes to its newest save point that the rules reach.
pub fn choose(runs: &[Run], days: u32, now: DateTime<Utc>) -> Choice {
    choose_to(runs, days, now, &|_| true)
}

/// **The same, where a pack may end at the save points that `held` names
/// alone**: those that still stand on the agent.
pub fn choose_to(
    runs: &[Run],
    days: u32,
    now: DateTime<Utc>,
    held: &dyn Fn(&str) -> bool,
) -> Choice {
    let tree = Tree::of(runs, days, now);
    let ends = |i: usize| {
        let last = runs[i].row.facts.last_save_point.as_ref();
        tree.sealer(i) && last.is_some_and(|(last, _)| held(last))
    };
    let mut best: Option<(usize, usize, Vec<usize>, Option<String>)> = None;
    for tip in (0..runs.len()).filter(|&i| ends(i) && tree.blocked[i].is_none()) {
        let (held, before) = tree.pack(tip);
        let first = held[0];
        // The oldest first run, and then the newest seal.
        if best.as_ref().is_none_or(|(oldest, ..)| first <= *oldest) {
            best = Some((first, tip, held, before));
        }
    }
    let mut choice = Choice::default();
    let mut held = vec![false; runs.len()];
    for &i in best.iter().flat_map(|(_, _, runs, _)| runs) {
        held[i] = true;
    }
    for (i, run) in runs.iter().enumerate() {
        if !run.loose() || held[i] {
            continue;
        }
        let why = match tree.bars[i] {
            Some(Bar::Open) => {
                choice.open += 1;
                continue;
            }
            Some(Bar::Young) => {
                choice.young += 1;
                continue;
            }
            Some(Bar::NotRead) => Why::NotRead,
            Some(Bar::NoEnd) => Why::NoEnd,
            Some(Bar::Broken) => Why::Broken,
            Some(Bar::Length) => Why::Length,
            Some(Bar::Unsure) => Why::Unsure,
            Some(Bar::Unnamed) => Why::Unnamed,
            Some(Bar::Behind(by)) => Why::Waits(runs[by].name()),
            None => match tree.home[i].map(|home| tree.kept_by(home, &ends)) {
                None => Why::NoSeal,
                Some(None) => Why::NotHeld,
                Some(Some(None)) => Why::Later,
                Some(Some(Some(by))) if matches!(tree.bars[by], Some(Bar::Young | Bar::Open)) => {
                    Why::Young(runs[by].name())
                }
                Some(Some(Some(by))) => Why::Waits(runs[by].name()),
            },
        };
        choice.left.push((run.name(), why));
    }
    choice.next = best.and_then(|(_, tip, held, before)| {
        let (seal, _) = runs[tip].row.facts.last_save_point.clone()?;
        Some(Next {
            runs: held.iter().map(|&i| runs[i].key()).collect(),
            bytes: held.iter().map(|&i| runs[i].row.file_bytes).sum(),
            seal,
            ends: runs[tip].row.facts.unload?.1,
            before,
        })
    });
    choice
}

/// **The first run that ended with this save point** and can still seal a pack,
/// and when it ended. A later one that changed nothing ends with the same.
pub fn sealed_by<'a>(runs: &'a [Run], seal: &str) -> Option<(&'a Run, DateTime<Utc>)> {
    let made = |run: &&Run| {
        let last = run.row.facts.last_save_point.as_ref();
        run.loose() && run.seals() && last.is_some_and(|(last, _)| last == seal)
    };
    let run = runs.iter().find(made)?;
    Some((run, run.row.facts.unload?.1))
}

/// **Whether a pack can end at this save point** once it is old enough.
pub fn can_end(runs: &[Run], seal: &str) -> bool {
    let ever = DateTime::<Utc>::MAX_UTC;
    choose_to(runs, 0, ever, &|held| held == seal)
        .next
        .is_some()
}

/// Whether a run ended with this save point after `at`.
pub fn made_since(runs: &[Run], seal: &str, at: DateTime<Utc>) -> bool {
    runs.iter().any(|run| {
        let facts = &run.row.facts;
        let last = facts.last_save_point.as_ref();
        last.is_some_and(|(last, _)| last == seal) && facts.unload.is_some_and(|(_, u)| u > at)
    })
}

/// **Whether the agent went on from this save point**: whether the run that
/// ended with it led to the agent's own latest one whose start is known. False
/// where a person took the agent back to an older save point since, or where it
/// began anew.
pub fn on_its_line(runs: &[Run], seal: &str) -> bool {
    let tree = Tree::of(runs, 0, DateTime::<Utc>::MAX_UTC);
    let own = |&i: &usize| {
        let facts = &runs[i].row.facts;
        let anew = facts.load_line.is_some() && facts.from_save_point.is_none();
        facts.replay.is_none() && (tree.parent[i].is_some() || runs[i].seals() || anew)
    };
    let Some(latest) = (0..runs.len()).rev().find(own) else {
        return true;
    };
    let ended = |i: usize| {
        let last = runs[i].row.facts.last_save_point.as_ref();
        last.is_some_and(|(last, _)| last == seal)
    };
    tree.line(latest).any(ended)
}

struct Tree<'a> {
    runs: &'a [Run],
    /// The run whose save point it started from.
    parent: Vec<Option<usize>>,
    bars: Vec<Option<Bar>>,
    /// The run that can seal it: itself, or the one it goes along with.
    home: Vec<Option<usize>>,
    /// Of a run that can seal: the run that keeps its pack from being made.
    blocked: Vec<Option<usize>>,
}

impl<'a> Tree<'a> {
    fn of(runs: &'a [Run], days: u32, now: DateTime<Utc>) -> Tree<'a> {
        // The last run so far that made each save point.
        let mut made = HashMap::new();
        let parent = |(i, run): (usize, &'a Run)| {
            let from = run.row.facts.from_save_point.as_deref();
            let parent = from.and_then(|from| made.get(from).copied());
            for point in run.makes() {
                made.insert(point, i);
            }
            parent
        };
        let parent = runs.iter().enumerate().map(parent).collect();
        let (home, blocked) = (vec![None; runs.len()], vec![None; runs.len()]);
        let bars = bars(runs, days, now);
        let mut tree = Tree {
            runs,
            parent,
            bars,
            home,
            blocked,
        };
        tree.find_homes();
        // A parent stands before its child, so its own answer is there.
        for i in 0..runs.len() {
            if tree.sealer(i) {
                let before = tree.before(i);
                let goes = (0..runs.len()).filter(|&x| tree.home[x] == Some(i));
                // One that led to it and goes into another pack, since that
                // one's `load` said how it crashed.
                let led = tree.line(i).take_while(|&x| Some(x) != before);
                let own = goes.chain(led).filter(|&x| tree.bars[x].is_some()).min();
                let before = before.filter(|&p| runs[p].loose());
                tree.blocked[i] = before.and_then(|p| tree.blocked[p]).or(own);
            }
        }
        tree
    }

    /// A loose run that can seal a pack.
    fn sealer(&self, i: usize) -> bool {
        self.runs[i].loose() && self.runs[i].seals()
    }

    /// The runs that led to `i`, itself first.
    fn line(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(i), |&i| self.parent[i])
    }

    /// **What keeps the pack that the run of `home` would go into**: none where
    /// no save point that a pack may end at is reached from it, else the run
    /// that is in the way, if any is.
    fn kept_by(&self, home: usize, ends: &dyn Fn(usize) -> bool) -> Option<Option<usize>> {
        let goes = |&t: &usize| ends(t) && self.line(t).any(|x| x == home);
        let goes: Vec<usize> = (home..self.runs.len()).filter(goes).collect();
        let free = goes.iter().any(|&t| self.blocked[t].is_none());
        match (goes.first(), self.blocked[home]) {
            _ if free => Some(None),
            (None, None) => None,
            (None, by) => Some(by),
            (Some(&t), _) => Some(self.blocked[t]),
        }
    }

    /// The seal before `i` on its branch, loose or packed. A dropped run's is
    /// passed over: it is in no pack and can begin none.
    fn before(&self, i: usize) -> Option<usize> {
        let kept = |j: &usize| self.runs[*j].row.dropped.is_none() && self.runs[*j].seals();
        self.line(i).skip(1).find(kept)
    }

    /// **The run that each loose run goes along with.**
    fn find_homes(&mut self) {
        // A crashed run and the failed loads after it, with the run whose
        // `load` said so: the agent's own next one, where a replay that came
        // between them said it too.
        let mut said: Vec<Option<usize>> = vec![None; self.runs.len()];
        for (i, run) in self.runs.iter().enumerate() {
            let named = |j: &usize| {
                let reset = self.runs[*j].row.facts.reset.as_ref();
                reset.is_some_and(|reset| Some(&reset.run) == run.row.run_id.as_ref())
            };
            let own = |j: &usize| named(j) && self.runs[*j].row.facts.replay.is_none();
            let mut after = i + 1..self.runs.len();
            let by = after.clone().find(own).or_else(|| after.find(named));
            if let Some(by) = by.filter(|&by| self.runs[by].loose()) {
                said[i..by].fill(Some(by));
            }
        }
        for i in (0..self.runs.len()).rev() {
            if !self.runs[i].loose() {
                continue;
            }
            self.home[i] = if self.runs[i].seals() {
                Some(i)
            } else if let Some(by) = said[i] {
                self.home[by]
            } else {
                self.next_seal(i)
            };
        }
    }

    /// The next run that can seal a pack and comes from `i`, or from the save
    /// point that `i` started from. A run whose start no run here made goes
    /// with the next of any.
    fn next_seal(&self, i: usize) -> Option<usize> {
        let from = self.runs[i].row.facts.from_save_point.as_ref();
        let beside = |p: usize| match self.parent[i] {
            _ if p == i => true,
            Some(parent) => p == parent,
            None => from.is_some() && from == self.runs[p].row.facts.from_save_point.as_ref(),
        };
        let mut on = vec![false; self.runs.len()];
        for m in 0..self.runs.len() {
            on[m] = beside(m) || self.parent[m].is_some_and(|p| on[p]);
            if on[m] && m > i && self.sealer(m) {
                return Some(m);
            }
        }
        let mut after = i + 1..self.runs.len();
        after.find(|&m| self.parent[i].is_none() && self.sealer(m))
    }

    /// The runs of a pack that ends at `tip`, and the pack before it.
    fn pack(&self, tip: usize) -> (Vec<usize>, Option<String>) {
        let mut seals = BTreeSet::from([tip]);
        let mut at = tip;
        let before = loop {
            match self.before(at) {
                Some(p) if self.runs[p].loose() => {
                    seals.insert(p);
                    at = p;
                }
                p => break p.and_then(|p| self.runs[p].row.packed.as_ref()),
            }
        };
        let held = |i: &usize| self.home[*i].is_some_and(|home| seals.contains(&home));
        let held = (0..self.runs.len()).filter(held).collect();
        (held, before.map(|pack| pack.pack_id.clone()))
    }
}

/// What the four rules say of each run by itself.
fn bars(runs: &[Run], days: u32, now: DateTime<Utc>) -> Vec<Option<Bar>> {
    let old = TimeDelta::days(days.into());
    let mut behind = None;
    let bar = |(i, run): (usize, &Run)| {
        if !run.loose() {
            return None;
        }
        let began = |run: &Run| {
            let started = run.row.started.as_deref()?;
            let at = DateTime::parse_from_rfc3339(started).ok()?;
            Some(at.with_timezone(&Utc))
        };
        let ended = run.row.facts.unload.map(|(_, at)| at);
        let ended = ended.or_else(|| runs.get(i + 1).and_then(began));
        let bar = if !run.finished {
            Some(Bar::Open)
        } else if ended.is_some_and(|ended| now.signed_duration_since(ended) < old) {
            Some(Bar::Young)
        } else if !run.read {
            Some(Bar::NotRead)
        } else if ended.is_none() {
            Some(Bar::NoEnd)
        } else if run.broken {
            Some(Bar::Broken)
        } else if run.held.unwrap_or(0) != run.row.file_bytes {
            Some(Bar::Length)
        } else if run.follows != Some(true) {
            Some(run.follows.map_or(Bar::Unsure, |_| Bar::Unnamed))
        } else {
            behind.map(Bar::Behind)
        };
        // What is not known of it may be of any run after it.
        if !run.finished || !run.read {
            behind = behind.or(Some(i));
        }
        bar
    };
    runs.iter().enumerate().map(bar).collect()
}
