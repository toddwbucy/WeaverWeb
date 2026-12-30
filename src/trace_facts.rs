//! conforms: web-a-replay-is-no-conversation
//!
//! **What a line of the trace says** (Spec 7.13): the facts a run's row and
//! the list of save points keep. The catch and the reader of old files both
//! take a run's lines through [`RunFacts::line`], so there is one reading of
//! a line.
//!
//! A member that is not of its shape is left out, never guessed and never a
//! fault. Every value let through fits its column in migration `0089`, so no
//! line can make the catch's commit fail. Nothing of a line enters a log line
//! or an error here.
//!
//! The members stand in the event's `payload` (WeaverAgent's trace Spec,
//! section 3): a `load`'s `lineage`, `reset` and `changes`, a `save_point`'s
//! own six, and what a replay was made from. A line's time is the event's
//! `wall_ms`.

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::link::catch::MAX_N;

/// The last time a line may carry, 9999-12-31 23:59:59.999 UTC.
const LAST_MS: u64 = 253_402_300_799_999;

/// **What a run's lines say of it**, as its row keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunFacts {
    /// The line of the run's first `load`.
    pub load_line: Option<u64>,
    /// The save point that `load` started from.
    pub from_save_point: Option<String>,
    pub reset: Option<Reset>,
    pub changes: Option<Changes>,
    /// The last save point the run made, and its line.
    pub last_save_point: Option<(String, u64)>,
    /// The line of its `unload`, and the time that line carries.
    pub unload: Option<(u64, DateTime<Utc>)>,
    /// What it replays, where it is no conversation.
    pub replay: Option<Replay>,
}

/// **A run that is no conversation** (WeaverAgent's admin-operator contract,
/// section 8.21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    pub kind: ReplayKind,
    /// The run it was made from and the last turn taken from it, as its own
    /// `replay.identity` names them, or the `built_from` of its `load`.
    pub source: Option<(String, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayKind {
    /// A recorded run fed again.
    Replay,
    /// A run played on from a turn of a recorded one.
    PlayOn,
}

impl ReplayKind {
    /// **By the run's name**, which ends in it and which every line carries.
    pub fn named(run: &str) -> Option<ReplayKind> {
        let ends = |end| run.ends_with(end);
        (ends("-replay").then_some(ReplayKind::Replay))
            .or(ends("-play-on").then_some(ReplayKind::PlayOn))
    }

    /// The word its row keeps.
    pub fn word(self) -> &'static str {
        match self {
            ReplayKind::Replay => "replay",
            ReplayKind::PlayOn => "play_on",
        }
    }

    pub fn of_word(word: &str) -> Option<ReplayKind> {
        let all = [ReplayKind::Replay, ReplayKind::PlayOn];
        all.into_iter().find(|kind| kind.word() == word)
    }
}

/// The run that did not end cleanly, as a `load` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reset {
    pub run: String,
    pub reason: String,
}

/// The changes a `load` landed over its save point.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    pub run: String,
    pub count: u64,
    pub sequence: u64,
}

/// **What one line says of one save point**, for the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Point {
    pub digest: String,
    /// The line that says it.
    pub line: u64,
    /// The file name and the time where the line made it; none where a
    /// `load` only names it.
    pub made: Option<(String, DateTime<Utc>)>,
    /// The trace position it covers.
    pub run: Option<String>,
    pub sequence: Option<u64>,
    pub turn: Option<u64>,
}

/// **A run's name**: printable, at most 128 bytes.
pub(crate) fn run_name(value: Option<&Value>) -> Option<String> {
    let run = value?.as_str()?;
    (!run.is_empty() && run.len() <= 128 && !run.chars().any(char::is_control))
        .then(|| run.to_owned())
}

/// A count, bare or as the decimal string the trace writes a large one as,
/// that a `BIGINT` holds.
fn number(value: Option<&Value>) -> Option<u64> {
    let value = value?;
    value
        .as_u64()
        .or_else(|| {
            let s = value.as_str()?;
            s.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| s.parse().ok())?
        })
        .filter(|n| *n <= MAX_N)
}

/// A save point's digest: 64 lower-case hex digits.
fn digest(value: Option<&Value>) -> Option<String> {
    let s = value?.as_str()?;
    (s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .then(|| s.to_owned())
}

/// A member of at most `most` bytes of ASCII letters, digits and `also`.
fn word(value: Option<&Value>, also: &[u8], most: usize) -> Option<String> {
    let s = value?.as_str()?;
    (!s.is_empty()
        && s.len() <= most
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || also.contains(&b)))
    .then(|| s.to_owned())
}

/// The time the event carries.
fn time(event: &Value) -> Option<DateTime<Utc>> {
    let ms = event.get("wall_ms")?.as_u64().filter(|ms| *ms <= LAST_MS)?;
    DateTime::from_timestamp_millis(i64::try_from(ms).ok()?)
}

impl RunFacts {
    /// The run is a replay, `kind` where its name did not say which, and of
    /// this run up to this turn where both are named.
    fn replays(&mut self, kind: ReplayKind, run: Option<&Value>, through: Option<&Value>) {
        let replay = self.replay.get_or_insert(Replay { kind, source: None });
        let source = run_name(run).zip(number(through));
        replay.source = replay.source.take().or(source);
    }

    /// **Take the run's event of line `n`**, the lines given in order, and
    /// answer what it says of a save point.
    pub fn line(&mut self, n: u64, event: &Value) -> Option<Point> {
        let payload = event.get("payload");
        let member = |name: &str| payload.and_then(|p| p.get(name));
        if self.replay.is_none() {
            let run = event.get("run").and_then(Value::as_str);
            let kind = run.and_then(ReplayKind::named);
            self.replay = kind.map(|kind| Replay { kind, source: None });
        }
        match event.get("kind").and_then(Value::as_str)? {
            // **The first `load` of a run counts.**
            "load" if self.load_line.is_none() => {
                self.load_line = Some(n);
                self.reset = member("reset").and_then(|r| {
                    Some(Reset {
                        run: run_name(r.get("prior_run"))?,
                        reason: word(r.get("reason"), b"-_", 64)
                            .filter(|w| !w.bytes().any(|b| b.is_ascii_uppercase()))?,
                    })
                });
                self.changes = member("changes").and_then(|c| {
                    Some(Changes {
                        run: run_name(c.get("run"))?,
                        count: number(c.get("count"))?,
                        sequence: number(c.get("sequence"))?,
                    })
                });
                let lineage = member("lineage")?;
                // `built_from` means a run that is played on and nothing else.
                if let Some(of) = lineage.get("built_from").filter(|of| of.is_object()) {
                    self.replays(ReplayKind::PlayOn, of.get("run"), of.get("through"));
                }
                let from = digest(lineage.get("save_point"))?;
                self.from_save_point = Some(from.clone());
                Some(Point {
                    digest: from,
                    line: n,
                    made: None,
                    run: run_name(lineage.get("run")),
                    sequence: number(lineage.get("sequence")),
                    turn: number(lineage.get("turn")),
                })
            }
            "save_point" => {
                // A making is taken whole, with its name and time, or not at
                // all, so the row never names one that the list does not hold.
                let made = digest(member("save_point"))?;
                let name = word(member("name"), b"._-", 128)?;
                let at = time(event)?;
                self.last_save_point = Some((made.clone(), n));
                Some(Point {
                    digest: made,
                    line: n,
                    made: Some((name, at)),
                    run: run_name(member("run")),
                    sequence: number(member("sequence")),
                    turn: number(member("turn")),
                })
            }
            // A run that says so is one, whatever its name.
            "replay.opened" | "replay.identity" => {
                let (run, through) = (member("replayed_run"), member("through"));
                self.replays(ReplayKind::Replay, run, through);
                None
            }
            "unload" if self.unload.is_none() => {
                self.unload = time(event).map(|at| (n, at));
                None
            }
            _ => None,
        }
    }
}
