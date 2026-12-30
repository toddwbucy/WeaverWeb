//! conforms: web-a-turn-is-drawn-live-through-one-trace-reader
//! conforms: web-a-read-mark-is-a-query-ask
//! conforms: web-an-unmarked-event-says-what-state-keeps
//! conforms: web-a-loop-write-is-drawn-landing-as-an-entry
//!
//! **The data cycle's reading of the trace** (Spec 6.5, act b): the one
//! seam the agent page's cycle reads a turn through, and each event's card
//! and mark, computed on the server, so the browser draws what it is sent.
//!
//! **One trace reader** ([`Reader`]): the turn's events as the listener's
//! window holds them, and those that land after. s125 moves the reader to
//! the trace's stream, and nothing else on the page changes, since nothing
//! else reads the window.
//!
//! **Four marks of five are built** (the operator's ruling and pick of
//! 2026-12-17): read by the loop, from a `loop.ask` whose `ask` is `query`;
//! written by the loop, from a `state.write`, its entry drawn in the State
//! lane's entries card ([`entries`]); a row the loop asked to add, change or
//! remove; and every other event, which says what the state keeps of it by
//! the election its run was loaded with ([`Kept`]). The caught mark arrives
//! with WeaverAgent's filter (act f).
//!
//! What each kind is read for is Spec 6.5's table, from WeaverAgent's
//! `weaver-trace-Spec` section 3. A member the record lacks is `None`, which
//! the page draws as the `absent` mark, never a blank.

use std::collections::BTreeMap;

use serde_json::Value;
use tokio::sync::broadcast;

use crate::row_change::{Came, Did};
use crate::traceview::{RING_CAP, TraceEvent, TraceViews};

mod kept;
pub use kept::{Election, Kept};

/// **The sentence over a turn whose start has left the window** (Spec 6.5).
pub const START_LEFT: &str = "The start of this turn has left the window: 10,000 events are kept.";

/// **The sentence over a turn the window holds nothing of** (Spec 6.5).
pub const NOT_IN_WINDOW: &str =
    "This turn is not in the window: the window holds none of its events.";

/// **The longest line a card carries**, in characters, before it is cut
/// and said to be cut.
pub const LINE_MOST: usize = 160;

// ---------- the one seam ----------

/// **The cycle's trace reader**, the page's one seam onto the trace (Spec
/// 6.5): today the listener's window (`TraceViews`), at most
/// [`RING_CAP`] events an agent.
#[derive(Clone)]
pub struct Reader {
    windows: TraceViews,
}

/// **A turn as the window holds it.**
#[derive(Debug, Clone)]
pub struct Turn {
    /// The turn's identity, as the envelope's `turn` names it; none where
    /// the window holds no turn at all.
    pub id: Option<String>,
    /// The turn's run, since turn names begin again in each run; none
    /// where no event of the name states one.
    pub run: Option<String>,
    /// The window's events of the turn, in the order they landed, with each
    /// discontinuity mark that fell among them.
    pub events: Vec<TraceEvent>,
    /// Whether the turn's `turn.started` is in the window; where it is not,
    /// the turn is drawn from what remains, under [`START_LEFT`].
    pub started: bool,
    /// The highest sequence the window held when it was read: the stream
    /// sends only what lands past it.
    pub cursor: u64,
}

impl Reader {
    pub fn new(windows: TraceViews) -> Self {
        Self { windows }
    }

    /// **A turn read**, by its name alone or the latest: [`Reader::turn_of`]
    /// naming no run.
    pub fn turn(&self, agent: &str, turn: Option<&str>) -> Turn {
        self.turn_of(agent, None, turn)
    }

    /// **A turn read**, known by its run and its name: the one `turn` names,
    /// else the latest, the turn of the window's last `turn.started`, else
    /// of its last event naming a turn. A named turn is `run`'s, else the
    /// one of the latest run the window's events of the name state. A `run`
    /// the window holds no such turn of reads as a turn it holds nothing
    /// of. Every discontinuity mark the window holds from the turn's first
    /// event to its cursor is kept in its place, the newest included, so a
    /// break after the turn's latest event is drawn and never falls behind
    /// the stream's start.
    pub fn turn_of(&self, agent: &str, run: Option<&str>, turn: Option<&str>) -> Turn {
        let held = self.windows.snapshot(agent).unwrap_or_default();
        let cursor = held.last().map(|e| e.seq).unwrap_or(0);
        let id = match turn {
            Some(turn) => Some(turn.to_owned()),
            None => latest(&held),
        };
        let Some(id) = id else {
            return Turn {
                id: None,
                run: None,
                events: Vec::new(),
                started: false,
                cursor,
            };
        };
        // A run asked for is a named turn's alone.
        let run = run
            .filter(|_| turn.is_some())
            .or_else(|| latest_run(&held, &id))
            .map(str::to_owned);
        let runless = runless_is_of(&held, run.as_deref(), &id);
        let ours = |e: &TraceEvent| {
            e.turn.as_deref() == Some(id.as_str())
                && match (e.run.as_deref(), run.as_deref()) {
                    (Some(stated), Some(run)) => stated == run,
                    _ => runless,
                }
        };
        let events: Vec<TraceEvent> = match held.iter().position(&ours) {
            Some(first) => held[first..]
                .iter()
                .filter(|e| e.mark.is_some() || ours(e))
                .cloned()
                .collect(),
            None => Vec::new(),
        };
        let started = events
            .iter()
            .any(|e| e.kind.as_deref() == Some("turn.started"));
        Turn {
            id: Some(id),
            run,
            events,
            started,
            cursor,
        }
    }

    /// Whether an event of the name `turn` stating no run is `run`'s
    /// turn's, as the window holds them now.
    pub fn runless_is_of(&self, agent: &str, run: Option<&str>, turn: &str) -> bool {
        runless_is_of(&self.windows.snapshot(agent).unwrap_or_default(), run, turn)
    }

    /// **The `load` event of a run**, the window's latest naming it: the
    /// Loop lane reads its `composer` and `loops`.
    pub fn load_of(&self, agent: &str, run: &str) -> Option<TraceEvent> {
        self.windows
            .snapshot(agent)?
            .into_iter()
            .rev()
            .find(|e| e.kind.as_deref() == Some("load") && e.run.as_deref() == Some(run))
    }

    /// **What a run's state keeps**: the election its `load` names. None
    /// where the window does not hold that `load`, or it names none.
    pub fn election_of(&self, agent: &str, run: Option<&str>) -> Option<Election> {
        self.load_of(agent, run?).as_ref().and_then(Election::of)
    }

    /// **The latest `load` event the window holds** of the agent, whatever
    /// its run: the load the agent's loops are read against (Spec 6.5, act
    /// d).
    pub fn latest_load(&self, agent: &str) -> Option<TraceEvent> {
        self.windows
            .snapshot(agent)?
            .into_iter()
            .rev()
            .find(|e| e.kind.as_deref() == Some("load"))
    }

    /// **The window's latest tables-form install run** (Spec 6.5, act d):
    /// [`tables_run`] over the window's events.
    pub fn tables_run(&self, agent: &str) -> Option<TablesRun> {
        tables_run(&self.windows.snapshot(agent).unwrap_or_default())
    }

    /// **The channels' conversations as the window records them** (Spec
    /// 6.5, act d): [`channels`] over the window's events.
    pub fn channels(&self, agent: &str) -> Recorded {
        channels(&self.windows.snapshot(agent).unwrap_or_default())
    }

    /// **The oldest sequence the window still holds**, or none where it
    /// holds nothing: a stream that fell behind tells by it what the ring no
    /// longer keeps.
    pub fn oldest(&self, agent: &str) -> Option<u64> {
        self.windows.snapshot(agent)?.first().map(|e| e.seq)
    }

    /// **What lands after**: each event and mark as the window takes it.
    pub fn subscribe(&self, agent: &str) -> Option<broadcast::Receiver<TraceEvent>> {
        self.windows.ensure(agent);
        self.windows.subscribe(agent)
    }
}

/// The latest turn the events name: that of the last `turn.started`, else
/// of the last event naming any turn. Which run's is [`latest_run`]'s word.
fn latest(held: &[TraceEvent]) -> Option<String> {
    held.iter()
        .rev()
        .find(|e| e.kind.as_deref() == Some("turn.started") && e.turn.is_some())
        .or_else(|| held.iter().rev().find(|e| e.turn.is_some()))
        .and_then(|e| e.turn.clone())
}

/// The run of the last event of the name `turn` that states one.
pub(crate) fn latest_run<'a>(held: &'a [TraceEvent], turn: &str) -> Option<&'a str> {
    held.iter()
        .rev()
        .filter(|e| e.turn.as_deref() == Some(turn))
        .find_map(|e| e.run.as_deref())
}

/// **Whether an event stating no run is `run`'s turn `turn`'s**: only where
/// one run is in question, every event of the name that states a run stating
/// the same one. Where two do, nothing says whose it is, and neither turn
/// takes it; nor does the turn of a run that no event states.
pub(crate) fn runless_is_of(held: &[TraceEvent], run: Option<&str>, turn: &str) -> bool {
    let stated: Vec<&str> = held
        .iter()
        .filter(|e| e.turn.as_deref() == Some(turn))
        .filter_map(|e| e.run.as_deref())
        .collect();
    match run.or(stated.first().copied()) {
        Some(one) => !stated.is_empty() && stated.iter().all(|other| *other == one),
        None => true,
    }
}

// ---------- one event's card ----------

/// **An event's mark**: two of the three Spec 6.5 names; the caught mark
/// comes with the filter (act f).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mark {
    /// "the loop read {tables} through {query}, {n} rows back".
    Read {
        query: Option<String>,
        /// The tables the query's proof finds it reads; none where the laid
        /// schema names no such query.
        tables: Option<Vec<String>>,
        rows: Option<usize>,
        more: bool,
        /// Where the trace holds the value as a digest alone.
        digest: bool,
    },
    /// "the loop wrote the entry {key} through the tee": a `state.write`.
    Written { key: Option<String> },
    /// A row of a declared table the loop asked for: a `state.append`,
    /// `state.change` or `state.remove`, written before it ran.
    Row { did: Did, table: Option<String> },
    /// "no rule makes a row of it; state keeps its content": every other
    /// event, with what the state keeps of it.
    Other {
        /// A rule of the operator's reads events of its kind, so whether one
        /// made a row of it is not known until the caught mark is built.
        ruled: bool,
        kept: Kept,
    },
}

/// The mark of an event that no other mark is for, before the election is
/// read.
const OTHER: Mark = Mark::Other {
    ruled: false,
    kept: Kept::Unknown,
};

impl Mark {
    /// The mark's word, its class on the page.
    pub fn word(&self) -> &'static str {
        match self {
            Mark::Read { .. } => "read",
            Mark::Written { .. } | Mark::Row { .. } => "written",
            Mark::Other { .. } => "other",
        }
    }

    /// The mark's sentence.
    pub fn said(&self) -> String {
        match self {
            Mark::Other { ruled, kept } => {
                let rule = match (kept, ruled) {
                    // Which rules the run had is not known either.
                    (Kept::Unknown, _) => return kept.said(),
                    (_, true) => {
                        "a rule reads events of this kind, and this page cannot say yet whether one made a row of it"
                    }
                    (_, false) => "no rule makes a row of it",
                };
                format!("{rule}; {}", kept.said())
            }
            Mark::Row { did, table } => format!(
                "the loop asked to {}, and the change_state ask after it says what came of it",
                did.asked(table.as_deref().unwrap_or("absent"))
            ),
            Mark::Written { key } => format!(
                "the loop wrote the entry {} through the tee",
                key.as_deref().unwrap_or("absent")
            ),
            Mark::Read {
                query,
                tables,
                rows,
                more,
                digest,
            } => {
                let query = query
                    .as_deref()
                    .unwrap_or("a query the trace does not name");
                let tables = match tables {
                    Some(t) if !t.is_empty() => t.join(", "),
                    Some(_) => "no table".to_owned(),
                    None => "tables the laid schema does not name".to_owned(),
                };
                let back = match (rows, digest) {
                    (Some(n), _) => format!("{n} row{} back", if *n == 1 { "" } else { "s" }),
                    (None, true) => "the trace holds its value as a digest".to_owned(),
                    (None, false) => "its rows absent from the record".to_owned(),
                };
                let more = if *more { ", and more stand" } else { "" };
                format!("the loop read {tables} through {query}, {back}{more}")
            }
        }
    }
}

/// **One member read**: its name and its value as the card says it, or
/// none where the record lacks it.
pub type Member = (&'static str, Option<String>);

/// **An event's card** (Spec 6.5): its sequence, its time from the turn's
/// start, its kind, one line of what it holds, the members read, and its
/// mark; or a discontinuity, its reason.
#[derive(Debug, Clone)]
pub struct Card {
    pub seq: u64,
    /// Milliseconds from the turn's `turn.started`, where both carry
    /// `wall_ms`.
    pub at_ms: Option<i64>,
    pub kind: Option<String>,
    pub line: String,
    pub members: Vec<Member>,
    pub mark: Mark,
    pub replayed: bool,
    /// A discontinuity's reason, where the event is one.
    pub gap: Option<String>,
    /// The event's JSON as it came.
    pub raw: String,
}

/// The payload's member at a dotted path.
fn at<'a>(raw: &'a Value, path: &str) -> Option<&'a Value> {
    let mut here = raw.get("payload")?;
    for part in path.split('.') {
        here = here.get(part)?;
    }
    Some(here)
}

/// A value said in a word: a string as it is, anything else compact JSON.
fn said(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// A member read at a path, said.
fn member(raw: &Value, name: &'static str, path: &str) -> Member {
    (name, at(raw, path).filter(|v| !v.is_null()).map(said))
}

/// A line cut to one line of at most [`LINE_MOST`] characters.
pub fn one_line(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.trim();
    if flat.chars().count() <= LINE_MOST {
        return flat.to_owned();
    }
    let cut: String = flat.chars().take(LINE_MOST).collect();
    format!("{cut} [cut]")
}

/// A member's word for a line, or "absent".
fn or_absent(member: &Member) -> String {
    member.1.clone().unwrap_or_else(|| "absent".to_owned())
}

/// **One entry the loop wrote** (Spec 6.5, the State lane's entries card):
/// its key, its value as the `state.write` record holds it, the sequence of
/// the write that stands, and the earlier writes of the key it stands over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub key: String,
    pub value: Option<String>,
    pub seq: u64,
    pub over: Vec<u64>,
}

/// **The entries a turn's writes made**, in the order each key was first
/// written, the later write of a key standing over the earlier.
pub fn entries(events: &[TraceEvent]) -> Vec<Entry> {
    let mut held = Vec::new();
    for event in events {
        enter(&mut held, event);
    }
    held
}

/// **One event entered**: a `state.write` naming a key makes or replaces its
/// entry, and says so by returning true; any other event changes nothing.
pub fn enter(held: &mut Vec<Entry>, event: &TraceEvent) -> bool {
    if event.mark.is_some() || event.kind.as_deref() != Some("state.write") {
        return false;
    }
    let raw = &event.raw;
    let Some(key) = at(raw, "key").and_then(Value::as_str) else {
        return false;
    };
    let value = at(raw, "value").filter(|v| !v.is_null()).map(said);
    match held.iter_mut().find(|e| e.key == key) {
        Some(entry) => {
            entry.over.push(entry.seq);
            entry.seq = event.seq;
            entry.value = value;
        }
        None => held.push(Entry {
            key: key.to_owned(),
            value,
            seq: event.seq,
            over: Vec::new(),
        }),
    }
    true
}

/// **The tables each named query reads**, by query name, from the laid
/// schema's proof; the read mark names them.
pub type Reads = BTreeMap<String, Vec<String>>;

/// **An event's card**, its time taken from `start_ms`, the turn's
/// `turn.started` `wall_ms`. `election` is its run's, from
/// [`Reader::election_of`].
pub fn card(
    event: &TraceEvent,
    start_ms: Option<i64>,
    reads: &Reads,
    election: Option<&Election>,
) -> Card {
    let raw_text = match &event.raw {
        Value::Null => String::new(),
        raw => raw.to_string(),
    };
    if let Some(reason) = &event.mark {
        return Card {
            seq: event.seq,
            at_ms: None,
            kind: None,
            line: reason.clone(),
            members: Vec::new(),
            mark: OTHER,
            replayed: event.replayed,
            gap: Some(reason.clone()),
            raw: raw_text,
        };
    }
    let raw = &event.raw;
    let wall = raw.get("wall_ms").and_then(Value::as_i64);
    let at_ms = match (wall, start_ms) {
        (Some(w), Some(s)) => Some(w - s),
        _ => None,
    };
    let kind = event.kind.as_deref().unwrap_or("");
    let (line, members, mut mark) = read_kind(kind, raw, reads);
    if let (Mark::Other { ruled, kept }, Some(election)) = (&mut mark, election) {
        (*ruled, *kept) = (election.ruled(kind), election.kept(event));
    }
    Card {
        seq: event.seq,
        at_ms,
        kind: event.kind.clone(),
        line,
        members,
        mark,
        replayed: event.replayed,
        gap: None,
        raw: raw_text,
    }
}

/// **What one kind is read for** (Spec 6.5's table): the card's line, the
/// members read, and the mark.
fn read_kind(kind: &str, raw: &Value, reads: &Reads) -> (String, Vec<Member>, Mark) {
    let other = OTHER;
    match kind {
        "turn.started" => {
            let m = vec![
                member(raw, "request", "request"),
                member(raw, "dialer", "source.dialer"),
                member(raw, "groups", "source.groups"),
                member(raw, "route", "source.route"),
                member(raw, "loop", "loop"),
            ];
            let line = format!(
                "{}, from dialer {} by route {}",
                one_line(&or_absent(&m[0])),
                or_absent(&m[1]),
                or_absent(&m[3])
            );
            (line, m, other)
        }
        "message.user"
        | "message.assistant"
        | "message.tool_result"
        | "message.system"
        | "message.restored" => {
            let m = vec![member(raw, "role", "role")];
            let line = format!("a {} message", or_absent(&m[0]));
            (line, m, other)
        }
        "model.request" => ("a prompt went to the model".to_owned(), Vec::new(), other),
        "model.output" => {
            let m = vec![
                member(raw, "emission", "emission"),
                member(raw, "finish", "finish"),
            ];
            let line = format!(
                "{} (finished: {})",
                one_line(&or_absent(&m[0])),
                or_absent(&m[1])
            );
            (line, m, other)
        }
        "loop.ask" => loop_ask(raw, reads),
        "state.append" | "state.change" | "state.remove" => {
            let did = Did::of(kind).unwrap_or(Did::Add);
            let named = if did == Did::Add { "append" } else { "write" };
            let mut m = vec![
                member(raw, "table", "table"),
                member(raw, named, named),
                member(raw, "values", "values"),
            ];
            if did != Did::Add {
                m.push(member(raw, "before", "before"));
            }
            m.push(member(raw, "origin", "origin"));
            m.push(member(raw, "derived_from", "derived_from"));
            let table = m[0].1.clone();
            let asked = did.asked(table.as_deref().unwrap_or("absent"));
            let line = format!("{} is to {asked}", or_absent(&m[1]));
            (line, m, Mark::Row { did, table })
        }
        "state.write" => {
            let m = vec![
                member(raw, "key", "key"),
                member(raw, "value", "value"),
                member(raw, "derived_from", "derived_from"),
            ];
            let line = format!("the loop wrote the entry {}", or_absent(&m[0]));
            let mark = Mark::Written {
                key: m[0].1.clone(),
            };
            (line, m, mark)
        }
        "state.clear" => {
            let tables = at(raw, "tables").map(|t| match t {
                Value::Array(names) => names.iter().map(said).collect::<Vec<_>>().join(", "),
                other => said(other),
            });
            let m = vec![("tables", tables)];
            let line = format!("the tables {} were cleared", or_absent(&m[0]));
            (line, m, other)
        }
        "match" => {
            let m = vec![
                member(raw, "state", "state"),
                member(raw, "action_kind", "action_kind"),
                member(raw, "action", "action"),
                member(raw, "row", "row"),
                member(raw, "cause", "cause"),
                (
                    "causal_parent",
                    raw.get("causal_parent").filter(|v| !v.is_null()).map(said),
                ),
            ];
            let line = format!(
                "a behaviour row matched: {} {}, {}",
                or_absent(&m[1]),
                or_absent(&m[2]),
                or_absent(&m[0])
            );
            (line, m, other)
        }
        "turn.path" => {
            let m = vec![member(raw, "state", "state")];
            let line = format!("the answer was {}", or_absent(&m[0]));
            (line, m, other)
        }
        "turn.closed" => {
            let m = vec![
                member(raw, "close", "close"),
                member(raw, "reason", "reason"),
                member(raw, "cause", "cause"),
            ];
            let line = closed_words(m[0].1.as_deref(), m[1].1.as_deref());
            (line, m, other)
        }
        "" => ("an event naming no kind".to_owned(), Vec::new(), other),
        unread => (unread.to_owned(), Vec::new(), other),
    }
}

/// **How a turn closed, in words**: from its `close` word and, where it
/// stopped, its reason. The past talk says the same (`past_talk`).
pub(crate) fn closed_words(close: Option<&str>, reason: Option<&str>) -> String {
    match close {
        Some("clean") => "the turn closed clean".to_owned(),
        Some("stopped") => format!("the turn stopped: {}", reason.unwrap_or("absent")),
        other => format!("the turn closed: {}", other.unwrap_or("absent")),
    }
}

/// **A `loop.ask`**: by its name; a query's is the read mark, and a
/// `change_state`'s line says what came of the change.
fn loop_ask(raw: &Value, reads: &Reads) -> (String, Vec<Member>, Mark) {
    let ask = member(raw, "ask", "ask");
    let name = member(raw, "query", "arguments.name");
    let rows_value = at(raw, "value.rows");
    let rows = rows_value.and_then(Value::as_array).map(Vec::len);
    let more = at(raw, "value.more").and_then(Value::as_bool);
    let arguments_digest = at(raw, "arguments").is_none() && at(raw, "arguments_sha256").is_some();
    let value_digest = at(raw, "value").is_none() && at(raw, "value_sha256").is_some();
    let members = vec![
        ask.clone(),
        name.clone(),
        ("rows", rows.map(|n| n.to_string())),
        ("more", more.map(|m| m.to_string())),
    ];
    let mut line = format!("the loop asked {}", or_absent(&ask));
    let mark = if ask.1.as_deref() == Some("query") {
        let query = name.1.clone();
        Mark::Read {
            tables: query.as_ref().and_then(|q| reads.get(q).cloned()),
            query,
            rows,
            more: more.unwrap_or(false),
            digest: value_digest,
        }
    } else {
        OTHER
    };
    if ask.1.as_deref() == Some("change_state") {
        let payload = raw.get("payload").unwrap_or(&Value::Null);
        line.push_str(match Came::of(payload) {
            Came::Landed => ": it was done",
            Came::Refused => ": refused, and nothing changed",
            Came::Unknown => ": the trace does not say whether it was done",
        });
    }
    if arguments_digest {
        line.push_str("; the trace holds this ask's arguments as a digest");
    }
    if value_digest {
        line.push_str("; the trace holds this ask's value as a digest");
    }
    (line, members, mark)
}

/// **The turn's start**, its `turn.started`'s `wall_ms`, where the window
/// holds it.
pub fn start_ms(turn: &Turn) -> Option<i64> {
    turn.events
        .iter()
        .find(|e| e.kind.as_deref() == Some("turn.started"))
        .and_then(|e| e.raw.get("wall_ms"))
        .and_then(Value::as_i64)
}

/// The window's bound, said where the page names it.
pub const fn window_bound() -> usize {
    RING_CAP
}

#[cfg(test)]
mod tests;

// **Said against the latest load the window holds**, never "the current
// load": the window's latest `load` may belong to a run since unloaded, so
// no status claims the agent runs it now. "Runs from the next load" is the
// contract's (section 8.9): a load reads every laid loop, so the next load
// runs what is laid.

/// A laid loop the latest load named: its name and digest are the load's.
pub const LOOP_RUNS: &str = "in the latest load";
/// A laid loop whose name the latest load ran with another digest.
pub const LOOP_LAID_SINCE: &str = "laid since the latest load; runs from the next load";
/// A laid loop the latest load does not name.
pub const LOOP_NOT_LOADED: &str = "not in the latest load; runs from the next load";
/// The loops' column's head over the latest load's loops.
pub const LATEST_LOAD_RAN: &str = "The latest load ran:";
/// A latest load naming no loops.
pub const LOAD_NAMES_NO_LOOPS: &str =
    "The latest load names no loops: none was laid, or its service speaks below version 10.";
/// No load to compare with.
pub const LOOP_NO_LOAD: &str = "the window holds no load of this agent to compare it with";

/// **A laid loop against the load the window holds** (Spec 6.5, act d):
/// by its name and its digest together, against the `load` event's
/// `loops` (the loop contract's version 10), so a loop laid again under
/// the same name is never said to run until a load runs its digest.
pub fn loop_status(load: Option<&TraceEvent>, name: &str, sha256: &str) -> &'static str {
    let Some(load) = load else {
        return LOOP_NO_LOAD;
    };
    let loops = load
        .raw
        .get("payload")
        .and_then(|p| p.get("loops"))
        .and_then(serde_json::Value::as_array);
    let named = loops.and_then(|loops| {
        loops
            .iter()
            .find(|l| l.get("name").and_then(serde_json::Value::as_str) == Some(name))
    });
    match named {
        Some(l) if l.get("sha256").and_then(serde_json::Value::as_str) == Some(sha256) => LOOP_RUNS,
        Some(_) => LOOP_LAID_SINCE,
        None => LOOP_NOT_LOADED,
    }
}

/// **The channels' conversations, as a serving run records them** (Spec
/// 6.5, act d; the operator contract's section 8.19, the trace Spec's
/// section 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    /// The serving run read from its `load` on: each channel's current
    /// conversation, `None` where it was cleared, absent where the run's
    /// opening named none and no later record did.
    Run {
        run: String,
        channels: std::collections::BTreeMap<u64, Option<String>>,
    },
    /// The window holds events of a run not marked `Seeding` but not the
    /// `load` it opened with, so its opening is gone and no channel can be
    /// told.
    Gone,
    /// The window holds no serving run.
    NoRun,
}

/// A record only a `Seeding` run authors: a turnless `state.write`,
/// `state.clear` or `message.system` (the trace Spec's section 3).
fn seeding_mark(e: &TraceEvent) -> bool {
    e.turn.is_none()
        && matches!(
            e.kind.as_deref(),
            Some("state.write") | Some("state.clear") | Some("message.system")
        )
}

/// **The channels' conversations, from the window's latest serving run**:
/// the latest `load` whose run holds no record only a `Seeding` run
/// authors, so an install's run, which serves no turn, is passed over;
/// then, in order, each `conversation.set` of that run (the run's opening
/// and each change the worker took) and each `turn.started` naming its
/// route and its `conversation` (absent and `null` are two values: an
/// absent member says nothing, at a set as at a turn's start). Where the
/// window holds no serving run's `load` but holds an event of a run not
/// marked `Seeding`, or holds one of another such run after that `load`,
/// a run's `load` has left it: [`Recorded::Gone`].
pub fn channels(events: &[TraceEvent]) -> Recorded {
    let seeding: std::collections::BTreeSet<&str> = events
        .iter()
        .filter(|e| seeding_mark(e))
        .filter_map(|e| e.run.as_deref())
        .collect();
    let serving = events.iter().enumerate().rev().find(|(_, e)| {
        e.kind.as_deref() == Some("load") && e.run.as_deref().is_some_and(|r| !seeding.contains(r))
    });
    // **A run whose `load` has left the window** says the record cannot
    // tell: any event of a run not marked `Seeding`, a long turn's tail or a
    // `conversation.set` alone among them.
    let Some((at, run)) = serving.and_then(|(at, e)| e.run.clone().map(|run| (at, run))) else {
        return if events
            .iter()
            .any(|e| e.run.as_deref().is_some_and(|r| !seeding.contains(r)))
        {
            Recorded::Gone
        } else {
            Recorded::NoRun
        };
    };
    // **A later run whose `load` has left the window** (CodeRabbit on #484):
    // a record of another run not marked `Seeding` after the serving run's
    // `load` is of a run newer than it, whose own opening is gone, so the
    // serving run's word is not the channels' now.
    if events[at + 1..].iter().any(|e| {
        e.run
            .as_deref()
            .is_some_and(|r| r != run && !seeding.contains(r))
    }) {
        return Recorded::Gone;
    }
    let mut channels = std::collections::BTreeMap::new();
    for e in events
        .iter()
        .filter(|e| e.run.as_deref() == Some(run.as_str()))
    {
        let payload = e.raw.get("payload");
        match e.kind.as_deref() {
            Some("conversation.set") => {
                if let Some(channel) = payload
                    .and_then(|p| p.get("channel"))
                    .and_then(serde_json::Value::as_u64)
                {
                    // **An absent member says nothing**, as at a turn's
                    // start; only a `null` clears (CodeRabbit on #484).
                    if let Some(conversation) = payload.and_then(|p| p.get("conversation")) {
                        channels.insert(channel, conversation.as_str().map(str::to_owned));
                    }
                }
            }
            Some("turn.started") => {
                let route = payload
                    .and_then(|p| p.get("source"))
                    .and_then(|s| s.get("route"))
                    .and_then(serde_json::Value::as_u64);
                if let (Some(route), Some(conversation)) =
                    (route, payload.and_then(|p| p.get("conversation")))
                {
                    channels.insert(route, conversation.as_str().map(str::to_owned));
                }
            }
            _ => {}
        }
    }
    Recorded::Run { run, channels }
}

/// **A tables-form install run, as the trace records it** (Spec 6.5, act
/// d; the operator contract's section 8.18, the trace Spec's section 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TablesRun {
    pub run: String,
    /// The tables its `state.clear` names, in its order.
    pub tables: Vec<String>,
    /// Each turnless `state.write` after the clear: its key and its value,
    /// said on one line.
    pub laid: Vec<(String, String)>,
}

/// **The window's latest tables-form install run**: the latest turnless
/// `state.clear`, which only a tables-form `Seeding` run authors, then each
/// turnless `state.write` of its run after it, in order, the rows the
/// install laid. None where the window holds no clear.
pub fn tables_run(events: &[TraceEvent]) -> Option<TablesRun> {
    let clear = events
        .iter()
        .rev()
        .find(|e| e.kind.as_deref() == Some("state.clear") && e.turn.is_none())?;
    let run = clear.run.clone()?;
    let tables = match at(&clear.raw, "tables") {
        Some(Value::Array(names)) => names.iter().map(said).collect(),
        Some(other) => vec![said(other)],
        None => Vec::new(),
    };
    let laid = events
        .iter()
        .filter(|e| {
            e.run.as_deref() == Some(run.as_str())
                && e.seq > clear.seq
                && e.turn.is_none()
                && e.kind.as_deref() == Some("state.write")
        })
        .map(|e| {
            let key = at(&e.raw, "key")
                .map(said)
                .unwrap_or_else(|| "absent".to_owned());
            let value = at(&e.raw, "value")
                .filter(|v| !v.is_null())
                .map(|v| one_line(&said(v)))
                .unwrap_or_else(|| "absent".to_owned());
            (key, value)
        })
        .collect();
    Some(TablesRun { run, tables, laid })
}
