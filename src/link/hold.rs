//! conforms: web-a-held-turn-is-read-from-the-trace-and-cleared-by-its-end
//!
//! **A held turn as the server holds it** (Spec 6.3, 7.10; the operator
//! contract's section 8.17 and `weaver-trace-Spec` section 3, as WeaverAgent's
//! #810 merged them, main `de3574af`, and #814 moved them, main `3963101e`).
//!
//! A loop's `tripwire` or `hold` ask holds a turn and writes a `turn.path`
//! record whose `state` is `held` before the hold takes effect.
//! The server reads it from the trace the listener already reads, live or
//! replayed, and keeps one hold per agent in memory, never in the store: the
//! agent runs one turn at a time. A restart rebuilds it from the backfill.
//!
//! **The hold clears** on the trace's `released` or `refused` for its run
//! and turn, whoever answered and whatever the refusal names; on any record
//! of another run, which is the first record of a later run; on a `not_held`
//! answer naming it; and on a `show` asked after the hold was read that
//! answers unloaded. The last two are the listener's ([`Holds::not_held`],
//! [`Holds::unloaded`]).
//!
//! **`by`, `english`, `ste` and `risky` are read as optional** (the
//! Planner's word of 2026-12-16 and WeaverAgent #814): a `hold` ask's record
//! carries no text and no risky row, a `tripwire`'s carries its English and
//! its STE where it read one, and a record written before #814 names no `by`
//! and is a tripwire's. A `by` this server does not know is a hold all the
//! same, so a person can still answer it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};

use crate::link::admin_service::{self, HeldAnswer};
use crate::store::AgentId;
use crate::traceview::TraceEvent;

/// **The most the panel keeps of the English or its STE**, in bytes: the
/// trace's own value bound (`STATE_WRITE_VALUE_BOUND`), a text cut at the
/// last character boundary within it.
pub const TEXT_BOUND: usize = 61440;

/// **The most risky words the panel keeps** of one hold; a record naming
/// more keeps its first, in the table's key order.
pub const RISKY_BOUND: usize = 64;

/// One `risky_words` row that fired: the English `word` and the STE verb
/// the adapter turned it into, which the STE does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Risky {
    pub word: String,
    pub verb: String,
}

/// **What held the turn**, the record's `by`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBy {
    /// A loop's `tripwire` ask that fired, or a record naming no `by`,
    /// which only a tripwire wrote before WeaverAgent #814.
    Tripwire,
    /// A loop's `hold` ask, which holds every turn of its source.
    Hold,
    /// A `by` this server does not know.
    Unknown,
}

/// **One held turn in the server's view**, as its `held` record names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hold {
    /// The envelope's `run` and `turn`, copied as it carries them: what an
    /// answer names.
    pub run: String,
    pub turn: String,
    /// What held it.
    pub by: HeldBy,
    /// The English the tripwire read, where the record carries it, cut at
    /// [`TEXT_BOUND`].
    pub english: Option<String>,
    /// Its STE, where the record carries it.
    pub ste: Option<String>,
    /// The rows that fired, where the record carries them.
    pub risky: Vec<Risky>,
    /// The time a caller shows, the harness's wall clock in Unix
    /// milliseconds and approximate.
    pub deadline_wall_ms: u64,
    /// The hold's setting, `hold_ms`, where the record carries it: with
    /// [`Hold::read_at`], the server's own cap on its asking again.
    pub hold_ms: Option<u64>,
    /// When the server read the record, on the server's clock.
    pub read_at: DateTime<Utc>,
    /// **Whether the record came in an opening's replay** (Spec 7.2): the
    /// trace before the opening's boundary, which the opening's `show` and
    /// every ask after it follow, so any `show` answering unloaded after
    /// the server read it clears it ([`Holds::unloaded`]).
    pub replayed: bool,
    /// The answer the server is asking again on `busy`, where it is.
    pub asking: Option<HeldAnswer>,
    /// The ticket of the asking that stands, so a superseded one stops.
    pub asking_ticket: u64,
    /// **The presses on this hold**, numbered from 1 in the order the server
    /// took them ([`Holds::press`]).
    pub presses: u64,
    /// The highest number of a refusal that was sent, 0 with none: a release
    /// of a lower number is never sent after it ([`Holds::sending`]).
    pub refused: u64,
    /// What the last answer to this hold said, for the panel.
    pub said: Option<String>,
}

impl Hold {
    /// The hold's deadline as text, `held until 13:42:10 UTC`, or the
    /// milliseconds where they are past the clock's range.
    pub fn until_said(&self) -> String {
        match i64::try_from(self.deadline_wall_ms)
            .ok()
            .and_then(DateTime::from_timestamp_millis)
        {
            Some(at) => format!("held until {}", at.format("%H:%M:%S UTC")),
            None => format!("held until {} ms", self.deadline_wall_ms),
        }
    }

    /// Whether `now` is past the deadline: the panel then says the hold has
    /// lapsed and keeps the buttons, since asking still finds it or not.
    pub fn lapsed(&self, now: DateTime<Utc>) -> bool {
        u64::try_from(now.timestamp_millis()).is_ok_and(|now| now > self.deadline_wall_ms)
    }

    /// **The end of the server's asking again** (Spec 7.10) by the agent's
    /// clock: the deadline and 30 s past it, in Unix milliseconds.
    pub fn asks_until_ms(&self) -> u64 {
        self.deadline_wall_ms.saturating_add(RETRY_PAST_MS)
    }

    /// **Whether the server still asks again at `now`** (Spec 7.10): before
    /// [`Hold::asks_until_ms`], which is the agent's wall clock, and, where
    /// the record names its `hold_ms`, before the read and `hold_ms` and
    /// 30 s on the server's own clock, so an agent's clock set far ahead
    /// does not hold the asking open.
    pub fn asks_at(&self, now: DateTime<Utc>) -> bool {
        let by_agent =
            u64::try_from(now.timestamp_millis()).is_ok_and(|now| now < self.asks_until_ms());
        let by_server = self.hold_ms.is_none_or(|ms| {
            i64::try_from(ms.saturating_add(RETRY_PAST_MS))
                .ok()
                .and_then(chrono::TimeDelta::try_milliseconds)
                .and_then(|d| self.read_at.checked_add_signed(d))
                .is_none_or(|end| now < end)
        });
        by_agent && by_server
    }

    /// Whether this hold is the one `run` and `turn` name.
    pub fn is(&self, run: &str, turn: &str) -> bool {
        self.run == run && self.turn == turn
    }
}

/// **How long past the deadline the server asks again on `busy`** (Spec
/// 7.10), in milliseconds.
pub const RETRY_PAST_MS: u64 = 30_000;

/// **What one trace record says of a hold.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// A `held` record, read whole.
    Held(Hold),
    /// A `released` or `refused` record for `run` and `turn`, and how it
    /// ended: `released`, or the refusal's `cause`.
    Ended {
        run: String,
        turn: String,
        how: String,
    },
    /// A `held` record that cannot be read, and why, by its run where it
    /// names one: it sets no hold, and clears one of another run as any
    /// record of it does.
    Malformed { why: String, run: Option<String> },
    /// Any other record, by its run where it names one.
    Other { run: Option<String> },
}

/// A text cut at the last character boundary within `bound` bytes.
fn cut(text: &str, bound: usize) -> String {
    if text.len() <= bound {
        return text.to_owned();
    }
    let mut end = bound;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

/// **What `event` says of a hold**, read at `at`. A mark, or a record that
/// is not `turn.path`, is [`Seen::Other`].
pub fn read(event: &TraceEvent, at: DateTime<Utc>) -> Seen {
    if event.mark.is_some() {
        return Seen::Other { run: None };
    }
    let run = event.run.clone();
    if event.kind.as_deref() != Some("turn.path") {
        return Seen::Other { run };
    }
    let payload = event.raw.get("payload");
    let state = payload
        .and_then(|p| p.get("state"))
        .and_then(|s| s.as_str());
    match state {
        Some("held") => held(event, payload, at).unwrap_or_else(|why| Seen::Malformed { why, run }),
        Some(end @ ("released" | "refused")) => {
            let (Some(run), Some(turn)) = (event.run.clone(), event.turn.clone()) else {
                return Seen::Other { run };
            };
            let how = if end == "released" {
                "released".to_owned()
            } else {
                payload
                    .and_then(|p| p.get("cause"))
                    .and_then(|c| c.as_str())
                    .map_or_else(|| "refused".to_owned(), |c| format!("refused: {c}"))
            };
            Seen::Ended { run, turn, how }
        }
        _ => Seen::Other { run },
    }
}

/// A `held` record read whole, or why not.
fn held(
    event: &TraceEvent,
    payload: Option<&serde_json::Value>,
    at: DateTime<Utc>,
) -> Result<Seen, String> {
    let (Some(run), Some(turn)) = (event.run.as_deref(), event.turn.as_deref()) else {
        return Err("a held record without its run or its turn".to_owned());
    };
    for (what, value) in [("run", run), ("turn", turn)] {
        if !admin_service::is_held_id(value) {
            return Err(format!(
                "a held record whose {what} is {} bytes, outside 1 to {} without a control character",
                value.len(),
                admin_service::HELD_ID_BOUND
            ));
        }
    }
    let Some(payload) = payload else {
        return Err("a held record without its payload".to_owned());
    };
    let by = match payload.get("by").and_then(|b| b.as_str()) {
        None | Some("tripwire") => HeldBy::Tripwire,
        Some("hold") => HeldBy::Hold,
        Some(_) => HeldBy::Unknown,
    };
    let english = payload
        .get("english")
        .and_then(|e| e.as_str())
        .map(|e| cut(e, TEXT_BOUND));
    let Some(deadline_wall_ms) = payload.get("deadline_wall_ms").and_then(|d| d.as_u64()) else {
        return Err("a held record without its deadline_wall_ms".to_owned());
    };
    let ste = payload
        .get("ste")
        .and_then(|s| s.as_str())
        .map(|s| cut(s, TEXT_BOUND));
    let risky = payload
        .get("risky")
        .and_then(|r| r.as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(Risky {
                        word: row.get("word")?.as_str()?.to_owned(),
                        verb: row.get("risky_verb")?.as_str()?.to_owned(),
                    })
                })
                .filter(|r| !r.word.is_empty())
                .take(RISKY_BOUND)
                .collect()
        })
        .unwrap_or_default();
    Ok(Seen::Held(Hold {
        run: run.to_owned(),
        turn: turn.to_owned(),
        by,
        english,
        ste,
        risky,
        deadline_wall_ms,
        hold_ms: payload.get("hold_ms").and_then(|h| h.as_u64()),
        read_at: at,
        replayed: event.replayed,
        asking: None,
        asking_ticket: 0,
        presses: 0,
        refused: 0,
        said: None,
    }))
}

/// **What marking a hold as asked again did** ([`Holds::start_asking`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// The asking is this press's, under its ticket.
    Started(u64),
    /// Another press asks this answer, or a refusal a release may not take
    /// the place of.
    AlreadyAsking(HeldAnswer),
    /// The hold no longer stands.
    Cleared,
}

/// **Whether an asking still stands** ([`Holds::still_asking`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Still {
    Mine,
    /// A refusal took its place.
    Superseded(HeldAnswer),
    /// The hold no longer stands.
    Cleared,
}

/// **The holds of every agent**, one each, shared by the listener and the
/// tasks asking again.
#[derive(Debug, Clone, Default)]
pub struct Holds {
    held: Arc<Mutex<HashMap<AgentId, Hold>>>,
}

impl Holds {
    /// **A record of the agent's trace read** (the module's rules): a
    /// `held` sets the hold, its end clears it, and a record of another run
    /// clears it. Whether the hold changed.
    pub fn observe(&self, agent: &AgentId, seen: Seen) -> bool {
        let mut held = self.held.lock().unwrap();
        match seen {
            // **The same hold read again**, from an opening's replay, keeps
            // its presses, so a refusal sent before it still stands before
            // an earlier release, and the answer that is asked again now,
            // whose asking goes on through the new opening.
            Seen::Held(mut hold) => {
                if let Some(h) = held.get(agent).filter(|h| h.is(&hold.run, &hold.turn)) {
                    (hold.presses, hold.refused) = (h.presses, h.refused);
                    (hold.asking, hold.asking_ticket) = (h.asking, h.asking_ticket);
                    hold.said = h.said.clone();
                }
                held.insert(agent.clone(), hold);
                true
            }
            Seen::Ended { run, turn, .. } => {
                if held.get(agent).is_some_and(|h| h.is(&run, &turn)) {
                    held.remove(agent);
                    true
                } else {
                    false
                }
            }
            Seen::Other { run: Some(run) } | Seen::Malformed { run: Some(run), .. } => {
                if held.get(agent).is_some_and(|h| h.run != run) {
                    held.remove(agent);
                    true
                } else {
                    false
                }
            }
            Seen::Other { run: None } | Seen::Malformed { run: None, .. } => false,
        }
    }

    /// **A `not_held` naming the hold** clears it.
    pub fn not_held(&self, agent: &AgentId, run: &str, turn: &str) -> bool {
        let mut held = self.held.lock().unwrap();
        if held.get(agent).is_some_and(|h| h.is(run, turn)) {
            held.remove(agent);
            true
        } else {
            false
        }
    }

    /// **A `show` asked at `asked` answered unloaded**: it clears a hold
    /// read before the ask, and a hold read from an opening's replay
    /// whenever it was read, and no live hold read after the ask.
    ///
    /// **A replayed hold is the trace before the opening's boundary**, and
    /// admin-con runs the opening's `show` after that boundary, with no
    /// other invocation in flight while an opening stands (Spec 7.2). So a
    /// `show` whose answer lands after the server read a replayed hold ran
    /// after the hold's record, though the server asked it first: a restart
    /// rebuilds a hold from the backfill after asking the admission's
    /// `show`, and a worker that died while held wrote no end.
    pub fn unloaded(&self, agent: &AgentId, asked: DateTime<Utc>) -> bool {
        let mut held = self.held.lock().unwrap();
        if held
            .get(agent)
            .is_some_and(|h| h.replayed || h.read_at <= asked)
        {
            held.remove(agent);
            true
        } else {
            false
        }
    }

    /// The agent's hold, where one stands.
    pub fn of(&self, agent: &AgentId) -> Option<Hold> {
        self.held.lock().unwrap().get(agent).cloned()
    }

    /// **A press on the hold `run` and `turn` name**, its number, 0 where
    /// the hold is not in view. A refusal of number 0 marks nothing, so a
    /// release of number 0 may still follow it. Only two presses around a
    /// restart of the server can meet in this way: a person presses from a
    /// page that shows the hold, and with no hold in view nothing is asked
    /// again.
    pub fn press(&self, agent: &AgentId, run: &str, turn: &str) -> u64 {
        match self.held.lock().unwrap().get_mut(agent) {
            Some(h) if h.is(run, turn) => {
                h.presses += 1;
                h.presses
            }
            _ => 0,
        }
    }

    /// **The answer of press `press` at its frame** (Spec 7.10): `send` runs
    /// under the holds' lock, so the frames of one hold leave in the order
    /// they are judged. A refusal is sent, and ends a release asked again. A
    /// release pressed before a refusal that was sent is not sent, whatever
    /// it read before it came here; `false` says so.
    pub fn sending(
        &self,
        agent: &AgentId,
        (run, turn): (&str, &str),
        answer: HeldAnswer,
        press: u64,
        send: impl FnOnce(),
    ) -> bool {
        let mut held = self.held.lock().unwrap();
        if let Some(h) = held.get_mut(agent).filter(|h| h.is(run, turn)) {
            match answer {
                HeldAnswer::Release if press < h.refused => return false,
                HeldAnswer::Release => {}
                HeldAnswer::Refuse => {
                    h.refused = h.refused.max(press);
                    if h.asking == Some(HeldAnswer::Release) {
                        h.asking = None;
                    }
                }
            }
        }
        send();
        true
    }

    /// Whether a refusal pressed after `press` was sent for the hold `run`
    /// and `turn` name.
    pub fn overtaken(&self, agent: &AgentId, run: &str, turn: &str, press: u64) -> bool {
        self.held
            .lock()
            .unwrap()
            .get(agent)
            .is_some_and(|h| h.is(run, turn) && press < h.refused)
    }

    /// **Marks the hold `run` and `turn` name as asked again** for
    /// `answer` (Spec 7.10): where nothing asks for it, or where a release
    /// is asked and this is a refusal, which takes its place as the safer
    /// answer and stops the release's asking at its next wake. A release
    /// never takes a refusal's place, and one answer is asked by one press.
    pub fn start_asking(
        &self,
        agent: &AgentId,
        run: &str,
        turn: &str,
        answer: HeldAnswer,
    ) -> Start {
        let mut held = self.held.lock().unwrap();
        match held.get_mut(agent) {
            Some(h) if h.is(run, turn) => match h.asking {
                Some(asked) if !(asked == HeldAnswer::Release && answer == HeldAnswer::Refuse) => {
                    Start::AlreadyAsking(asked)
                }
                _ => {
                    h.asking = Some(answer);
                    h.asking_ticket += 1;
                    Start::Started(h.asking_ticket)
                }
            },
            _ => Start::Cleared,
        }
    }

    /// **Whether the asking holding `ticket` still stands** for the hold
    /// `run` and `turn` name.
    pub fn still_asking(&self, agent: &AgentId, run: &str, turn: &str, ticket: u64) -> Still {
        match self.held.lock().unwrap().get(agent) {
            Some(h) if h.is(run, turn) => match h.asking {
                Some(_) if h.asking_ticket == ticket => Still::Mine,
                Some(by) => Still::Superseded(by),
                None => Still::Superseded(HeldAnswer::Refuse),
            },
            _ => Still::Cleared,
        }
    }

    /// The answer asked again for the hold `run` and `turn` name, where it
    /// stands and one is.
    pub fn asking(&self, agent: &AgentId, run: &str, turn: &str) -> Option<HeldAnswer> {
        self.held
            .lock()
            .unwrap()
            .get(agent)
            .filter(|h| h.is(run, turn))
            .and_then(|h| h.asking)
    }

    /// **The asking holding `ticket` ended** for the hold `run` and `turn`
    /// name, with what its last answer said, where the hold still stands
    /// and no later asking took its place.
    pub fn stop_asking(
        &self,
        agent: &AgentId,
        run: &str,
        turn: &str,
        ticket: u64,
        said: Option<String>,
    ) {
        if let Some(h) = self
            .held
            .lock()
            .unwrap()
            .get_mut(agent)
            .filter(|h| h.is(run, turn) && h.asking_ticket == ticket && h.asking.is_some())
        {
            h.asking = None;
            if said.is_some() {
                h.said = said;
            }
        }
    }

    /// What an answer said, kept on the hold `run` and `turn` name where it
    /// still stands.
    pub fn said(&self, agent: &AgentId, run: &str, turn: &str, said: String) {
        if let Some(h) = self
            .held
            .lock()
            .unwrap()
            .get_mut(agent)
            .filter(|h| h.is(run, turn))
        {
            h.said = Some(said);
        }
    }

    /// Whether the hold `run` and `turn` name stands.
    pub fn stands(&self, agent: &AgentId, run: &str, turn: &str) -> bool {
        self.held
            .lock()
            .unwrap()
            .get(agent)
            .is_some_and(|h| h.is(run, turn))
    }
}

/// **One stretch of the English**, marked where it is a risky word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stretch {
    pub text: String,
    pub marked: bool,
}

/// Whether `c` joins a word, so a match beside it is inside a longer word.
fn joins(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// **The English with each risky word marked** (Spec 6.3): every whole
/// occurrence of a row's `word`, compared with ASCII letters folded, a
/// longer word preferred where two start at one place. The stretches,
/// joined, are the English as it was.
pub fn marked(english: &str, risky: &[Risky]) -> Vec<Stretch> {
    let lower = english.to_ascii_lowercase();
    let mut words: Vec<String> = risky
        .iter()
        .map(|r| r.word.to_ascii_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    // Longest first, equal words side by side so the dedup meets them.
    words.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    words.dedup();
    let mut stretches = Vec::new();
    let mut plain_from = 0;
    let mut at = 0;
    while at < lower.len() {
        let found = words.iter().find(|w| {
            lower[at..].starts_with(w.as_str())
                && english.is_char_boundary(at + w.len())
                && !joins(english[..at].chars().next_back())
                && !joins(english[at + w.len()..].chars().next())
        });
        match found {
            Some(w) => {
                if plain_from < at {
                    stretches.push(Stretch {
                        text: english[plain_from..at].to_owned(),
                        marked: false,
                    });
                }
                stretches.push(Stretch {
                    text: english[at..at + w.len()].to_owned(),
                    marked: true,
                });
                at += w.len();
                plain_from = at;
            }
            None => {
                at += english[at..].chars().next().map_or(1, char::len_utf8);
            }
        }
    }
    if plain_from < english.len() {
        stretches.push(Stretch {
            text: english[plain_from..].to_owned(),
            marked: false,
        });
    }
    stretches
}
