//! conforms: web-the-analysis-tab-shows-what-the-program-says
//!
//! **An agent's conversations, as the Analysis tab lists them** (Spec 6.7).
//! A conversation is one run today: from a load to its unload. **Only this
//! module knows that**, so that a conversation of its own can take a run's
//! place in the list one day without a change to the page.
//!
//! The rows come from the catalog of the trace (Spec 7.13). What was said in
//! a conversation comes from the analysis program alone ([`crate::analysis`])
//! but for one line: which model a turn ran on and at what temperature, which
//! the program does not give and the turn's own lines name ([`ran_on`]).

use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;

use crate::analysis::Record;
use crate::deadline;
use crate::run_bytes::RunBytes;
use crate::store::catch::RunRow;
use crate::store::{AgentId, Store};
use crate::trace_facts::ReplayKind;

/// The conversations one page lists.
pub const LISTED: usize = 20;
/// **The most bytes of trace that are read to count a page's turns.** Past
/// it an older conversation stands in the list without its count.
pub const COUNTED: u64 = 64 * 1024 * 1024;

/// One conversation of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    /// The run it is, by its own name.
    pub run: String,
    pub began: Option<DateTime<Utc>>,
    row: RunRow,
    pub committed: u64,
}

impl Conversation {
    /// None where the catch holds no line that names the run, or no bytes.
    pub(crate) fn of(row: RunRow) -> Option<Conversation> {
        let began = row.started.as_deref();
        Some(Conversation {
            run: row.run_id.clone().filter(|_| row.file_bytes > 0)?,
            began: began
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.with_timezone(&Utc)),
            committed: row.file_bytes,
            row,
        })
    }

    /// **Whether nothing more comes of its trace**: its end was caught, or its
    /// feed was closed without one.
    pub(crate) fn closed(&self) -> bool {
        self.row.is_closed()
    }

    /// **Whether its `load` was caught and names no save point**, as an agent's
    /// first does.
    pub(crate) fn began_on_nothing(&self) -> bool {
        self.row.facts.load_line.is_some() && self.row.facts.from_save_point.is_none()
    }

    /// The digest of the save point that it began on, where its row holds one.
    pub(crate) fn began_on(&self) -> Option<&str> {
        self.row.facts.from_save_point.as_deref()
    }

    /// Its `load` stands on no row, so neither of the two is known by it.
    pub(crate) fn beginning_not_read(&self) -> bool {
        self.row.facts.load_line.is_none()
    }

    fn bytes(&self, dir: &Path, agent: &AgentId) -> RunBytes {
        RunBytes::of(dir, agent.as_str(), &self.row)
    }

    /// Its trace, for the program to read.
    pub(crate) fn record(&self, dir: &Path, agent: &AgentId) -> Record {
        Record {
            bytes: self.bytes(dir, agent),
            committed: self.committed,
        }
    }

    /// **What its turn ran on** ([`ran_on`]), nothing where that cannot be
    /// read: the page draws the turn all the same.
    pub(crate) async fn ran(&self, dir: &Path, agent: &AgentId, turn: &str) -> Ran {
        let (bytes, committed) = (self.bytes(dir, agent), self.committed);
        let turn = turn.to_owned();
        let read = move || ran_on(bytes.open()?.take(committed), &turn);
        read_within(read, RAN_WITHIN).await
    }
}

/// What `read` gives within `most`, and nothing past it: a disk that does
/// not answer holds a thread, and not the page that waits for it.
async fn read_within(
    read: impl FnOnce() -> io::Result<Ran> + Send + 'static,
    most: Duration,
) -> Ran {
    let until = tokio::time::Instant::now() + most;
    match deadline::before(tokio::task::spawn_blocking(read), until).await {
        Ok(Ok(Ok(ran))) => return ran,
        Ok(Ok(Err(e))) => tracing::warn!("what a turn ran on could not be read: {}", e.kind()),
        Ok(Err(_)) => {}
        Err(deadline::Passed) => {
            tracing::warn!("what a turn ran on was not read within {most:?}");
        }
    }
    Ran::default()
}

/// A page of the list, newest first.
pub struct Listed {
    pub conversations: Vec<Conversation>,
    /// The first of the page after it.
    pub older: Option<String>,
    /// The page starts past the newest.
    pub newer: bool,
}

/// **The page of the list on which `run` stands**: the newest one where it
/// stands there or none is asked for, and else the one that starts with it.
/// None where the agent has no such conversation, or its trace was dropped.
pub async fn listed(
    store: &Store,
    agent: &AgentId,
    run: Option<&str>,
) -> anyhow::Result<Option<Listed>> {
    let newest = page(store, agent, None).await?;
    let Some(run) = run else {
        return Ok(Some(newest));
    };
    if newest.conversations.iter().any(|c| c.run == run) {
        return Ok(Some(newest));
    }
    let Some((place, row)) = store.run_called(agent, run).await? else {
        return Ok(None);
    };
    let from = page(store, agent, Some((place, row.run_n + 1))).await?;
    let holds = from.conversations.first().is_some_and(|c| c.run == run);
    Ok(holds.then_some(Listed {
        newer: true,
        ..from
    }))
}

async fn page(
    store: &Store,
    agent: &AgentId,
    mut after: Option<(i32, u64)>,
) -> anyhow::Result<Listed> {
    let mut conversations = Vec::new();
    // Runs that are no conversation are passed over, so a page may take more
    // than one read.
    while conversations.len() <= LISTED {
        let rows = store.runs_newest(agent, after, LISTED as i64 + 1).await?;
        let Some((place, last)) = rows.last() else {
            break;
        };
        after = Some((*place, last.run_n));
        conversations.extend(rows.into_iter().filter_map(|(_, r)| Conversation::of(r)));
    }
    let older = conversations.get(LISTED).map(|c| c.run.clone());
    conversations.truncate(LISTED);
    Ok(Listed {
        conversations,
        older,
        newer: false,
    })
}

/// The conversations of `runs`, those that the agent has.
pub async fn called(
    store: &Store,
    agent: &AgentId,
    runs: &[String],
) -> anyhow::Result<Vec<Conversation>> {
    let mut found = Vec::new();
    for run in runs {
        let row = store.run_called(agent, run).await?;
        found.extend(row.and_then(|(_, row)| Conversation::of(row)));
    }
    Ok(found)
}

/// **The conversations before `conversation`**, oldest first, at most `most`.
pub async fn before(
    store: &Store,
    agent: &AgentId,
    conversation: &Conversation,
    most: i64,
) -> anyhow::Result<Vec<Conversation>> {
    let Some((place, row)) = store.run_called(agent, &conversation.run).await? else {
        return Ok(Vec::new());
    };
    let found = store.runs_newest(agent, Some((place, row.run_n)), most);
    let found = found.await?.into_iter().rev();
    Ok(found.filter_map(|(_, r)| Conversation::of(r)).collect())
}

/// A run that was fed again from a conversation's turns.
pub struct PlayedAgain {
    pub trace: Conversation,
    /// The last turn that it was fed.
    pub through: u64,
    /// Nothing more comes of its trace.
    pub closed: bool,
}

/// **The newest replays of `run`**, at most `most`.
pub async fn played_again(
    store: &Store,
    agent: &AgentId,
    run: &str,
    most: usize,
) -> anyhow::Result<Vec<PlayedAgain>> {
    let kind = ReplayKind::Replay;
    let found = store.replays_of(agent, run, kind, most as i64).await?;
    let of = |(through, row): (u64, RunRow)| {
        let closed = row.is_closed();
        Conversation::of(row).map(|trace| PlayedAgain {
            trace,
            through,
            closed,
        })
    };
    Ok(found.into_iter().filter_map(of).collect())
}

/// **A talk that was played on from a turn of a conversation** (Spec 6.7). Its
/// trace holds the turns that it was fed too, under the names that they have
/// there.
pub struct Fork {
    pub trace: Conversation,
    /// The run of the conversation that it left.
    pub of: String,
    /// The last turn that it was fed.
    pub through: u64,
}

impl Fork {
    /// Whether `turn` came after those that it was fed.
    pub fn owns(&self, turn: &str) -> bool {
        let number = turn.strip_prefix("t-").and_then(|n| n.parse::<u64>().ok());
        number.is_some_and(|number| number > self.through)
    }
}

/// **The newest forks of `run`**, at most `most`, the oldest of them first.
pub async fn forks(
    store: &Store,
    agent: &AgentId,
    run: &str,
    most: usize,
) -> anyhow::Result<Vec<Fork>> {
    let kind = ReplayKind::PlayOn;
    let found = store.replays_of(agent, run, kind, most as i64).await?;
    let of = |(through, row): (u64, RunRow)| {
        Conversation::of(row).map(|trace| Fork {
            trace,
            of: run.to_owned(),
            through,
        })
    };
    Ok(found.into_iter().rev().filter_map(of).collect())
}

/// **The fork that calls itself `run`**, or none where that is no fork, where
/// its trace does not say what it left, or where it was dropped.
pub async fn fork_called(
    store: &Store,
    agent: &AgentId,
    run: &str,
) -> anyhow::Result<Option<Fork>> {
    if ReplayKind::named(run) != Some(ReplayKind::PlayOn) {
        return Ok(None);
    }
    let row = store.run_named(agent, run).await?;
    let Some(row) = row.filter(|row| row.dropped.is_none()) else {
        return Ok(None);
    };
    let source = row.facts.replay.as_ref();
    let source = source.filter(|of| of.kind == ReplayKind::PlayOn);
    let Some((of, through)) = source.and_then(|of| of.source.clone()) else {
        return Ok(None);
    };
    Ok(Conversation::of(row).map(|trace| Fork { trace, of, through }))
}

/// **What a turn ran on**, by its own lines.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Ran {
    /// The model's file, without its folders and its ending.
    pub model: Option<String>,
    pub temperature: Option<f64>,
}

/// **The model and the temperature that the turn `turn` names** in its
/// `model.request` and `model.measurement`, each only where every one of
/// them names the same. The program gives neither. A line is parsed only
/// where it holds the turn's name, and the reading ends with the turn, or at
/// the next one's start where this one has no close. One that lasts past
/// [`RAN_WITHIN`] names nothing, since the rest may name another.
fn ran_on(trace: impl Read, turn: &str) -> io::Result<Ran> {
    #[derive(Deserialize)]
    struct Line {
        event: Option<Event>,
    }
    #[derive(Deserialize)]
    struct Event {
        turn: Option<String>,
        kind: Option<String>,
        payload: Option<Value>,
    }
    let mut trace = BufReader::new(trace);
    let name = serde_json::to_string(turn)?;
    let (mut models, mut temperatures) = (Named::Not, Named::Not);
    let mut line = Vec::new();
    let mut within = false;
    let until = Instant::now() + RAN_WITHIN;
    loop {
        line.clear();
        if Instant::now() > until {
            return Ok(Ran::default());
        }
        if trace.read_until(b'\n', &mut line)? == 0 {
            break;
        }
        if !holds(&line, name.as_bytes()) {
            // Within a string of the line its quotes would be escaped.
            if within && holds(&line, br#""turn.started""#) {
                break;
            }
            continue;
        }
        let Ok(Line { event: Some(event) }) = serde_json::from_slice(&line) else {
            continue;
        };
        if event.turn.as_deref() != Some(turn) {
            continue;
        }
        within = true;
        let payload = event.payload.unwrap_or_default();
        match event.kind.as_deref() {
            Some("model.request") => {
                let at = payload.pointer("/sampling/temperature");
                // One that names none may have run on another.
                temperatures.add(Some(at.and_then(Value::as_f64)));
            }
            Some("model.measurement") => {
                let file = payload.get("model").and_then(Value::as_str);
                models.add(file.and_then(stem));
            }
            Some("turn.closed") => break,
            _ => {}
        }
    }
    Ok(Ran {
        model: models.one(),
        temperature: temperatures.one().flatten(),
    })
}

/// What the lines of a turn name: nothing yet, one thing, or several.
enum Named<T> {
    Not,
    One(T),
    Several,
}

impl<T: PartialEq> Named<T> {
    /// A line that names none says nothing against the others.
    fn add(&mut self, name: Option<T>) {
        let Some(name) = name else { return };
        match self {
            Named::Not => *self = Named::One(name),
            Named::One(one) if *one != name => *self = Named::Several,
            _ => {}
        }
    }

    fn one(self) -> Option<T> {
        match self {
            Named::One(one) => Some(one),
            _ => None,
        }
    }
}

fn holds(line: &[u8], name: &[u8]) -> bool {
    line.windows(name.len()).any(|at| at == name)
}

/// The most time that [`ran_on`] reads a trace: its page waits for it.
const RAN_WITHIN: Duration = Duration::from_secs(5);

/// **A model file's own name**: its folders are the appliance's, and no page
/// shows them here. Only a model file's ending is taken off, since a folder
/// may be the model and hold a point in its name.
fn stem(file: &str) -> Option<String> {
    let name = Path::new(file).file_name()?.to_str()?;
    let ends = [".gguf", ".safetensors"];
    let stem = ends.iter().find_map(|end| name.strip_suffix(end));
    Some(stem.unwrap_or(name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A disk that does not answer holds no page**: past its time the
    /// reading names nothing, though its thread waits on.
    ///
    /// Perturbation (measured 2026-12-30): wait for the thread with no bound, and the reading
    /// never ends.
    #[tokio::test]
    async fn a_reading_that_stalls_names_nothing_at_its_time() {
        let (answers, disk) = std::sync::mpsc::channel::<()>();
        let stalled = move || {
            let _ = disk.recv();
            Ok(Ran::default())
        };
        let read = read_within(stalled, Duration::from_millis(50));
        let read = tokio::time::timeout(Duration::from_secs(20), read).await;
        drop(answers);
        assert!(read.is_ok(), "the reading waited for its disk");
    }

    /// **A turn's own lines name what it ran on**, and no other turn's, one
    /// whose name begins alike among them.
    ///
    /// Perturbation (measured 2026-12-30): leave the turn's name unasked, and the first turn's
    /// model is given for the second.
    #[test]
    fn a_turn_names_the_model_and_the_temperature_it_ran_on() {
        let event = |turn: &str, kind: &str, payload: &str| {
            format!(
                "{{\"n\":1,\"event\":{{\"turn\":\"{turn}\",\"kind\":\"{kind}\",\"payload\":{payload}}}}}\n"
            )
        };
        let trace = [
            "{\"n\":1,\"run\":{}}\n".to_owned(),
            event(
                "t-10",
                "model.request",
                r#"{"sampling":{"temperature":1.5}}"#,
            ),
            event("t-10", "model.measurement", r#"{"model":"/a/first.gguf"}"#),
            event("t-1", "message.user", r#"{"content":[]}"#),
            event(
                "t-1",
                "model.request",
                r#"{"sampling":{"temperature":0.699999988079071}}"#,
            ),
            event(
                "t-1",
                "model.measurement",
                r#"{"model":"/a/b/second-4.2.gguf"}"#,
            ),
            event("t-1", "turn.closed", "{}"),
            event(
                "t-7",
                "model.request",
                r#"{"sampling":{"temperature":0.5}}"#,
            ),
            event("t-7", "model.measurement", r#"{"model":"/a/one.gguf"}"#),
            event("t-7", "model.request", r#"{"sampling":{"temperature":0}}"#),
            event("t-7", "model.measurement", r#"{"model":"/b/one.gguf"}"#),
            event("t-7", "turn.closed", "{}"),
            event("t-8", "model.request", r#"{"sampling":{"temperature":2}}"#),
            event("t-8", "model.request", "{}"),
            event("t-8", "turn.closed", "{}"),
            event("t-2", "turn.closed", "{}"),
            event("t-4", "turn.started", "{}"),
            event("t-5", "turn.started", "{}"),
            event("t-4", "model.measurement", r#"{"model":"/a/late.gguf"}"#),
            event("t-6", "model.measurement", r#"{"model":"/a/Of-2.5-7B"}"#),
            "not a line".to_owned(),
        ]
        .concat();
        let ran = |turn| ran_on(trace.as_bytes(), turn).unwrap();
        let second = Ran {
            model: Some("second-4.2".to_owned()),
            temperature: Some(0.699999988079071),
        };
        assert_eq!(ran("t-1"), second);
        assert_eq!(ran("t-10").model.as_deref(), Some("first"));
        assert_eq!(ran("t-2"), Ran::default());
        assert_eq!(ran("t-3"), Ran::default());
        // One that never closed is read to the next one's start.
        assert_eq!(ran("t-4"), Ran::default());
        // Two requests that differ name no temperature, and so does one of
        // which another says nothing.
        assert_eq!(ran("t-8").temperature, None);
        let two = Ran {
            model: Some("one".to_owned()),
            temperature: None,
        };
        assert_eq!(ran("t-7"), two);
        assert_eq!(ran("t-6").model.as_deref(), Some("Of-2.5-7B"));
    }
}
