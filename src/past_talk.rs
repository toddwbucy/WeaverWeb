//! **The past talk** (Spec 6.6, "The past talk is read from the trace
//! Weaver Web keeps"): an agent's latest turns, across its runs, read from
//! the run files the catch keeps under the trace store (Spec 7.11).
//!
//! The newest run is read first and each file from its end, until
//! [`TURNS`] turns are found or [`MOST`] bytes are read over them all, so
//! there is no index and no migration. A run's file is read only as far as
//! its row says it is committed: later bytes may be a half written line.
//!
//! **A turn's text enters no record of this server's**: no log line and no
//! error here holds it, and no type that holds it derives `Debug`. An error
//! names a run by its number.
//!
//! The check of who may read this is the caller's (Spec 2.13): this module
//! reads for whoever calls it.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Context;
use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::cycle::closed_words;
use crate::row_change::{self, Came, RowChange};
use crate::run_bytes::RunBytes;
use crate::store::catch::RunRow;
use crate::store::{AgentId, Store};

/// The turns a page opens on.
pub const TURNS: usize = 20;
/// The most bytes one read takes over all the files together.
pub const MOST: u64 = 8 * 1024 * 1024;

/// The bytes one step back through a file takes.
const CHUNK: u64 = 64 * 1024;
/// The runs one question of the catalog answers.
const PAGE: i64 = 32;

/// **A turn by its run and its own name**, since each run counts its turns
/// from the first again.
#[derive(Clone, PartialEq, Eq, Default, serde::Deserialize)]
pub struct TurnKey {
    pub run: String,
    pub turn: String,
}

impl TurnKey {
    /// Whether `event` is one of this turn's.
    fn names(&self, event: &Value) -> bool {
        let member = |name| event.get(name).and_then(Value::as_str).unwrap_or("");
        member("turn") == self.turn && member("run") == self.run
    }
}

/// What a turn answered.
#[derive(Clone, PartialEq, Eq)]
pub enum Answer {
    /// The reply its close names or, where it names none, the text of its
    /// last assistant message that holds text.
    Said(String),
    /// What had arrived of a turn that did not close clean, and how it
    /// closed, in words: a stopped turn among them.
    Cut { said: String, closed: String },
    /// No assistant message: how it closed, in words.
    Closed(String),
    /// What had arrived of a turn with no `turn.closed` read.
    Part(String),
    /// Nothing arrived and no `turn.closed` read.
    Open,
}

/// One turn of the past talk.
pub struct PastTurn {
    pub key: TurnKey,
    /// The person's own line: its start's request or, in a record that names
    /// none, the text of its first user message.
    pub asked: Option<String>,
    pub answer: Answer,
    /// The answer's own words, which [`PastTurn::reply`] gives: `answer`
    /// without the calls the model tried, none where it holds nothing else.
    text: Option<String>,
    /// When it started, by the trace's own clock.
    pub at: Option<DateTime<Utc>>,
    /// **The system asked it and no person**: the turn in which an unload
    /// has the agent sum up. The trace names it by no member, so it is known
    /// by what it lacks: the last turn before its run's `unload`, closed
    /// clean with no reply, with no `loop.ask` and no fault of the loop's.
    pub system: bool,
    /// Its reply is the loop's own words and no text of the model's: no
    /// decode of the turn gave one. A loop may tidy the model's answer and
    /// end with what is left, which the close names as its own words too.
    pub own: bool,
    /// The rows its loop added, changed or removed, in their order.
    pub rows: Vec<RowChange>,
    /// How it ended, by its `turn.closed` alone.
    pub end: End,
    /// How its last generation finished, by the trace's word.
    pub finish: Option<String>,
}

/// **How a turn ended**, apart from the words that were read of it.
#[derive(Clone, PartialEq, Eq)]
pub enum End {
    /// No `turn.closed` was read.
    Open,
    /// Clean, with a reply.
    Replied,
    /// Clean, and its loop chose to say nothing.
    Nothing,
    /// Not clean: how, in words.
    Broke(String),
}

impl PastTurn {
    /// **What cut its reply short**, in the gate's words
    /// (`weaver-gate-world-contract` section 3): the turn's token limit, or
    /// the context that filled, which stops the last generation of a turn
    /// that closes clean.
    pub fn cut(&self) -> Option<&'static str> {
        match (&self.end, self.finish.as_deref()) {
            (End::Replied, Some("length")) => Some("length"),
            (End::Replied, Some("stopped")) => Some("capacity"),
            _ => None,
        }
    }

    /// Its whole reply, where it closed clean and the record holds it.
    pub fn reply(&self) -> Option<&str> {
        match (&self.end, &self.answer) {
            (End::Replied, Answer::Said(_)) => self.text.as_deref(),
            _ => None,
        }
    }
}

/// One run's turns, oldest first.
pub struct PastRun {
    pub began: Option<DateTime<Utc>>,
    /// Turns of its own stand before these in the trace.
    pub cut: bool,
    pub turns: Vec<PastTurn>,
}

/// What a read found.
pub struct Past {
    /// Oldest first, a run with no turn left out.
    pub runs: Vec<PastRun>,
    /// Turns or bytes before what was read stand in the trace, those of a run
    /// that says so itself ([`of_run`]) left out.
    pub earlier: bool,
    /// A file its row says it holds could not be read.
    pub unread: bool,
}

/// How far one read goes, so a test can reach each edge with little data.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub turns: usize,
    pub most: u64,
    pub chunk: u64,
    pub page: i64,
}

const BOUNDS: Bounds = Bounds {
    turns: TURNS,
    most: MOST,
    chunk: CHUNK,
    page: PAGE,
};

/// **The agent's latest [`TURNS`] turns**, from the trace store at `dir`.
pub async fn read(store: &Store, dir: &Path, agent: &AgentId) -> anyhow::Result<Past> {
    read_within(store, dir, agent, BOUNDS).await
}

/// **The latest turns of one run**, for a talk that is in no list of the
/// agent's conversations: one that plays on from an earlier turn. They stand
/// last in `past`, which says too where some could not be read or were left out.
pub async fn of_run(
    past: &mut Past,
    dir: &Path,
    agent: &AgentId,
    run: &RunRow,
) -> anyhow::Result<()> {
    let bytes = RunBytes::of(dir, agent.as_str(), run);
    let (committed, run_n) = (run.file_bytes, run.run_n);
    let read = move || read_run(bytes, run_n, committed, TURNS, MOST, CHUNK);
    let found = tokio::task::spawn_blocking(read).await;
    let found = found.map_err(|_| anyhow::anyhow!("the read of run {run_n} did not finish"))?;
    // The conversations stand before it, so it says itself what it left out.
    let (earlier, cut) = (past.earlier, found.cut && !found.turns.is_empty());
    past.take(run, found);
    if let Some(last) = past.runs.last_mut().filter(|_| cut) {
        last.cut = true;
        past.earlier = earlier;
    }
    Ok(())
}

/// **One turn of a run by its name**, wherever it stands in the run's file,
/// none where it is not there or its start is not. No other turn's text is
/// held, and nothing is read that landed before `since`, by the agent's clock,
/// which alone bounds the read: a turn left out for its place would read as
/// one that the record does not hold. So would a file that could not be read
/// this time, which is an error; one that is not there or is damaged is none.
pub async fn named(
    dir: &Path,
    agent: &AgentId,
    run: &RunRow,
    turn: &str,
    since: DateTime<Utc>,
) -> anyhow::Result<Option<PastTurn>> {
    let since = Some(since.timestamp_millis());
    let bytes = RunBytes::of(dir, agent.as_str(), run);
    let (committed, run_n, turn) = (run.file_bytes, run.run_n, turn.to_owned());
    let read = move || {
        let mut backwards = Backwards {
            wanted: 1,
            only: Some(turn),
            since,
            ..Backwards::default()
        };
        not_there(backwards.file(&bytes, committed, u64::MAX, CHUNK), run_n)?;
        std::io::Result::Ok(backwards.out.turns.pop())
    };
    let found = tokio::task::spawn_blocking(read).await;
    let found = found.map_err(|_| anyhow::anyhow!("the read of run {run_n} did not finish"))?;
    found.with_context(|| format!("run {run_n} could not be read"))
}

/// A file that is not there or is damaged holds nothing, however often it is
/// read. Any other failure is one of this moment, and stays an error.
fn not_there(read: std::io::Result<()>, run_n: u64) -> std::io::Result<()> {
    use std::io::ErrorKind::{InvalidData, NotFound, UnexpectedEof};
    match read {
        Err(e) if matches!(e.kind(), NotFound | InvalidData | UnexpectedEof) => {
            tracing::warn!(run = run_n, kind = ?e.kind(), "a run's file does not hold it");
            Ok(())
        }
        read => read,
    }
}

/// **Every turn of a run since `since`**, by the agent's clock, oldest first.
/// None where they do not all stand in the last [`MOST`] bytes of its file, or
/// it could not be read.
pub async fn all_since(
    dir: &Path,
    agent: &AgentId,
    run: &RunRow,
    since: DateTime<Utc>,
) -> anyhow::Result<Option<Vec<PastTurn>>> {
    let bytes = RunBytes::of(dir, agent.as_str(), run);
    let (committed, run_n) = (run.file_bytes, run.run_n);
    let read = move || {
        let mut backwards = Backwards {
            wanted: usize::MAX,
            since: Some(since.timestamp_millis()),
            ..Backwards::default()
        };
        backwards.read(&bytes, run_n, committed, MOST, CHUNK);
        let OfRun {
            mut turns,
            cut,
            unread,
            ..
        } = backwards.out;
        turns.reverse();
        (!cut && !unread).then_some(turns)
    };
    let found = tokio::task::spawn_blocking(read).await;
    found.map_err(|_| anyhow::anyhow!("the read of run {run_n} did not finish"))
}

/// **A run's latest turns**, at most `wanted`, oldest first. A file that could
/// not be read this time is an error ([`named`]), and never a run with no turn.
pub async fn latest(
    dir: &Path,
    agent: &AgentId,
    run: &RunRow,
    wanted: usize,
) -> anyhow::Result<Vec<PastTurn>> {
    let bytes = RunBytes::of(dir, agent.as_str(), run);
    let (committed, run_n) = (run.file_bytes, run.run_n);
    let read = move || {
        let mut backwards = Backwards {
            wanted,
            ..Backwards::default()
        };
        not_there(backwards.file(&bytes, committed, MOST, CHUNK), run_n)?;
        backwards.out.turns.reverse();
        std::io::Result::Ok(backwards.out.turns)
    };
    let found = tokio::task::spawn_blocking(read).await;
    let found = found.map_err(|_| anyhow::anyhow!("the read of run {run_n} did not finish"))?;
    found.with_context(|| format!("run {run_n} could not be read"))
}

impl Past {
    fn take(&mut self, run: &RunRow, found: OfRun) {
        self.earlier |= found.cut;
        self.unread |= found.unread;
        if !found.turns.is_empty() {
            self.runs.push(PastRun {
                began: began(run),
                cut: false,
                turns: found.turns,
            });
        }
    }
}

/// When the run began, by the agent's clock.
pub(crate) fn began(run: &RunRow) -> Option<DateTime<Utc>> {
    let started = DateTime::parse_from_rfc3339(run.started.as_deref()?);
    started.ok().map(|t| t.with_timezone(&Utc))
}

/// [`read`] within `bounds`.
pub(crate) async fn read_within(
    store: &Store,
    dir: &Path,
    agent: &AgentId,
    bounds: Bounds,
) -> anyhow::Result<Past> {
    let mut past = Past {
        runs: Vec::new(),
        earlier: false,
        unread: false,
    };
    let mut wanted = bounds.turns;
    let mut left = bounds.most;
    let mut after = None;
    'runs: loop {
        let page = store.runs_newest(agent, after, bounds.page).await?;
        if page.is_empty() {
            break;
        }
        for (place, run) in page {
            after = Some((place, run.run_n));
            if run.file_bytes == 0 {
                continue;
            }
            if wanted == 0 || left == 0 {
                past.earlier = true;
                break 'runs;
            }
            let bytes = RunBytes::of(dir, agent.as_str(), &run);
            let (committed, run_n) = (run.file_bytes, run.run_n);
            // The join's own error is dropped: it could carry a panic's
            // message, and that message could carry a line's text.
            let found = tokio::task::spawn_blocking(move || {
                read_run(bytes, run_n, committed, wanted, left, bounds.chunk)
            })
            .await
            .map_err(|_| anyhow::anyhow!("the read of run {run_n}'s file did not finish"))?;
            wanted -= found.turns.len();
            left -= found.bytes;
            past.take(&run, found);
        }
    }
    past.runs.reverse();
    Ok(past)
}

/// What one run's file gave.
#[derive(Default)]
pub(crate) struct OfRun {
    /// Oldest first.
    pub(crate) turns: Vec<PastTurn>,
    /// The bytes taken from the file.
    bytes: u64,
    /// A turn, or bytes of this run, were left out.
    cut: bool,
    unread: bool,
}

/// **One run's file from the end of what is committed**, at most `wanted`
/// turns and `left` bytes. A file that is missing, short or failing is
/// `unread`; what a short one still holds is read.
pub(crate) fn read_run(
    of_run: impl Into<RunBytes>,
    run_n: u64,
    committed: u64,
    wanted: usize,
    left: u64,
    chunk: u64,
) -> OfRun {
    let mut backwards = Backwards {
        wanted,
        ..Backwards::default()
    };
    backwards.read(&of_run.into(), run_n, committed, left, chunk);
    // A turn met whose start was not.
    backwards.out.cut |= !backwards.open.is_empty();
    backwards.out.turns.reverse();
    backwards.out
}

/// A turn whose start the read has not reached yet.
#[derive(Default)]
struct Open {
    asked: Option<String>,
    /// Each generation's words, the last one's first, empty where it holds
    /// none. **A decode that uses tools writes one for each round**, the
    /// words before a tool's call among them.
    said: Vec<Words>,
    /// Each decode the loop asked for, the last first.
    decodes: Vec<Decode>,
    /// The record lost lines of it, or a line was not carried.
    gap: bool,
    closed: Option<String>,
    /// Whether it closed clean.
    clean: bool,
    /// How its last generation finished.
    finish: Option<String>,
    reply: Reply,
    /// The loop asked something in it.
    asks: bool,
    /// The loop broke in it.
    broke: bool,
    /// The rows its loop changed, the last first.
    rows: Vec<RowChange>,
    /// What came of each change, by the sequence of its record, which the
    /// ask met before it names.
    came: HashMap<u64, Came>,
}

/// **What one assistant message holds**: as the talk shows it, and its text
/// alone, which is the reply, with no call the model only tried.
#[derive(Default)]
struct Words {
    shown: String,
    text: String,
}

impl Words {
    /// The last words of `said`, whose last message is first. The calls that
    /// the model tried after them and that were not read stand behind them.
    fn last(said: Vec<Words>) -> Option<Words> {
        let worded = said.iter().position(|words| !words.text.is_empty());
        let most = worded.map_or(said.len(), |at| at + 1);
        let mut shown: Vec<&str> = Vec::new();
        for words in said[..most].iter().rev() {
            shown.extend(Some(words.shown.as_str()).filter(|s| !s.is_empty()));
        }
        let shown = shown.join("\n");
        let text = worded.map_or_else(String::new, |at| said[at].text.clone());
        (!shown.is_empty()).then_some(Words { shown, text })
    }
}

/// **One decode the loop asked for**, by its `loop.ask`, which the harness
/// writes after the decode's own lines (`weaver-trace-Spec` section 3).
struct Decode {
    /// Its number in the turn, where the ask's value holds it.
    number: Option<u64>,
    /// The place in [`Open::said`] of what its last generation wrote, which
    /// is its answer. A decode that failed may have none.
    said: Option<usize>,
}

/// **The reply a clean close names** (`weaver-trace-Spec` section 3).
#[derive(Default)]
enum Reply {
    /// The close names none: a record from before the member stood.
    #[default]
    Unnamed,
    /// The answer of the turn's nth decode, counted from 1.
    Decode(u64),
    /// The loop's own words, or why they are not drawn.
    Own(Result<String, &'static str>),
    /// The loop ended the turn with no reply.
    Nothing,
}

impl Reply {
    fn of(payload: Option<&Value>) -> Reply {
        match payload.and_then(|p| p.get("reply")) {
            None => Reply::Unnamed,
            Some(Value::Null) => Reply::Nothing,
            Some(reply) => match reply.get("decode").and_then(Value::as_u64) {
                Some(n) => Reply::Decode(n),
                None => Reply::Own(own_words(reply, payload.and_then(|p| p.get("reply_text")))),
            },
        }
    }
}

/// **The loop's own words, drawn only where they are the digest's**
/// (`weaver-trace-Spec` section 3): a longer text's close holds the digest
/// alone, and so does a record from before the member stood.
fn own_words(reply: &Value, text: Option<&Value>) -> Result<String, &'static str> {
    let Some(text) = text.and_then(Value::as_str) else {
        return Err(OWN);
    };
    let named = reply.get("text_sha256").and_then(Value::as_str);
    if named == Some(crate::link::admin_service::sha256_hex(text.as_bytes()).as_str()) {
        Ok(text.to_owned())
    } else {
        Err(MISMATCH)
    }
}

/// **How a turn closed, for the person who talks** (Spec 6.6): a stop's
/// reason in plain words (`weaver-trace-Spec` section 3, `StopReason`), and
/// one this table does not hold as the trace spells it.
pub(crate) fn talk_words(close: Option<&str>, reason: Option<&str>) -> String {
    let plain = match (close, reason) {
        (Some("stopped"), Some("directive")) => STOPPED,
        // A break's fault, met before its close is said, makes it LOOP_STOPPED.
        (Some("stopped"), Some("loop")) => LOOP_REFUSED,
        // The ask that passed the cap says it, and gives capped_words its number.
        (Some("stopped"), Some("capped")) => return capped_words(None),
        (Some("stopped"), Some("unload")) => UNLOADED,
        (Some("stopped"), Some("fault")) => "a fault in the agent ended this turn",
        (Some("stopped"), Some("refused")) => "a part of the agent refused what this turn asked",
        (Some("stopped"), Some("held")) => "this turn was held, and nobody released it",
        _ => return closed_words(close, reason),
    };
    plain.to_owned()
}

/// The words as a sentence, which the turn's time follows.
pub(crate) fn sentence(words: &str) -> String {
    let words = words.trim_end_matches('.');
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

/// A person's stop. The trace does not say whose.
pub(crate) const STOPPED: &str = "stopped by a person";
/// The loop broke: a `fault` of the case `loop_broken` stands before the close.
pub(crate) const LOOP_STOPPED: &str = "the agent's loop stopped";
/// The loop refused the turn and serves the next.
pub(crate) const LOOP_REFUSED: &str = "the agent's loop refused this turn";
/// **The loop passed its cap and gave no reply**, with the cap where it is
/// known. A decode is a call of the model to the person who reads it.
pub(crate) fn capped_words(cap: Option<u64>) -> String {
    let calls = match cap {
        Some(1) => "1 model call".to_owned(),
        Some(n) => format!("{n} model calls"),
        None => "model calls".to_owned(),
    };
    format!("the agent's loop reached its limit of {calls} in one turn")
}
/// The agent's unload ended the turn.
pub(crate) const UNLOADED: &str = "the agent was unloaded before this turn ended";

/// Where the reply was the loop's own words and the record holds none.
pub(crate) const OWN: &str =
    "The loop answered in words of its own, and the trace keeps only their digest.";
/// Where the words the record holds are not the ones its digest names.
pub(crate) const MISMATCH: &str = "The loop answered in words of its own. The words the trace holds do not match their digest, so they are not shown.";
/// Where the record holds no answer of the decode the close names.
pub(crate) const UNTOLD: &str =
    "The trace does not tell which of the model's texts was the answer, so none is shown.";
/// Where the answer the close names is a message with no text.
pub(crate) const WORDLESS: &str = "The model's answer held no text.";
/// Where the loop ended the turn with no reply.
pub(crate) const NOTHING: &str = "The agent chose to give no answer.";

impl Open {
    /// **Where the answer of the nth decode stands** in [`Open::said`], and
    /// `None` where the record does not tell: by the number its ask holds,
    /// or by its place among the asks, since an ask's long value is a digest
    /// alone, in a turn read `whole` with no gap in it. An ask past the
    /// loop's cap stands after every decode that ran, and shifts no place.
    fn answer_of(&self, n: u64, whole: bool) -> Option<usize> {
        let all = whole && !self.gap;
        let by_number = self.decodes.iter().find(|d| d.number == Some(n));
        let by_place = || {
            let back = self.decodes.len().checked_sub(n as usize)?;
            self.decodes.get(back).filter(|d| all && d.number.is_none())
        };
        by_number.or_else(by_place)?.said
    }

    /// The turn made of what was gathered, `whole` where its start was met,
    /// without which its asks cannot be counted, and `last` where only
    /// its run's `unload` followed it.
    fn turn(
        mut self,
        key: TurnKey,
        at: Option<DateTime<Utc>>,
        whole: bool,
        last: bool,
    ) -> PastTurn {
        let decoded = self.said.iter().any(|words| !words.text.is_empty());
        let system = last && !self.asks && !self.broke && matches!(self.reply, Reply::Nothing);
        if system {
            // Its summary went to no one, and is what there is to read of it.
            self.reply = Reply::Unnamed;
        }
        let mut why = None;
        let said = match self.reply {
            Reply::Decode(n) => {
                let place = self.answer_of(n, whole);
                why = Some(if place.is_none() { UNTOLD } else { WORDLESS });
                place.map(|place| self.said.swap_remove(place))
            }
            _ => Words::last(self.said),
        };
        let (said, text) = match said.filter(|words| !words.shown.is_empty()) {
            Some(words) => (
                Some(words.shown),
                Some(words.text).filter(|t| !t.is_empty()),
            ),
            None => (None, None),
        };
        let nothing = matches!(self.reply, Reply::Nothing);
        let words = match self.reply {
            Reply::Own(words) => Some(words),
            _ => None,
        };
        let own = words.is_some() && !decoded;
        let end = match &self.closed {
            None => End::Open,
            Some(_) if self.clean && nothing => End::Nothing,
            Some(_) if self.clean => End::Replied,
            Some(why) => End::Broke(why.clone()),
        };
        self.rows.reverse();
        // The loop's own words are the reply as they stand.
        let text = match &words {
            Some(Ok(words)) => Some(words.clone()),
            _ => text,
        };
        PastTurn {
            key,
            text,
            asked: self.asked,
            answer: match (words, said, self.closed) {
                (Some(Ok(words)), _, Some(_)) => Answer::Said(words),
                (Some(Err(why)), _, Some(_)) => Answer::Closed(why.to_owned()),
                (None, _, Some(_)) if nothing => Answer::Closed(NOTHING.to_owned()),
                (_, Some(said), Some(closed)) if !self.clean => Answer::Cut { said, closed },
                (_, Some(said), Some(_)) => Answer::Said(said),
                (_, Some(said), None) => Answer::Part(said),
                (_, None, Some(closed)) => Answer::Closed(why.map_or(closed, str::to_owned)),
                (_, None, None) => Answer::Open,
            },
            at,
            system,
            own,
            rows: self.rows,
            end,
            finish: self.finish,
        }
    }
}

/// **One turn as `events` hold it**, an agent's live window among them: with
/// what they still hold of it where its start has left. None where they
/// hold nothing of it. **An event that is `None` is a place where lines are
/// missing**, as a run's file has one by a line of its own.
pub fn turn_of<'a>(
    events: impl DoubleEndedIterator<Item = Option<&'a Value>>,
    key: &TurnKey,
) -> Option<PastTurn> {
    let mut backwards = Backwards {
        wanted: 1,
        ..Backwards::default()
    };
    for event in events.rev() {
        match event {
            None => backwards.gap(),
            Some(event) if key.names(event) => backwards.event(event),
            Some(_) => {}
        }
    }
    let started = backwards.out.turns.pop();
    // Without its start its user message may hold more than the person's line.
    started.or_else(|| {
        let mut held = backwards.open.remove(&key.turn)?;
        held.asked = None;
        Some(held.turn(key.clone(), None, false, false))
    })
}

/// **A run's lines, met last first.** A turn gathers what it holds until
/// its `turn.started` is met, which makes it one of the past talk's.
#[derive(Default)]
struct Backwards {
    wanted: usize,
    open: HashMap<String, Open>,
    out: OfRun,
    /// The run's `unload` was met, so the run is over.
    unloaded: bool,
    /// The one turn that is gathered, where one is asked by its name.
    only: Option<String>,
    /// Another turn than that one was met, which stands after it.
    others: bool,
    /// The time before which nothing is asked for, in milliseconds.
    since: Option<i64>,
    /// An event from before that was met, so nothing before it is read.
    over: bool,
}

impl Backwards {
    /// [`Backwards::file`], a failure told by the run's number and a word,
    /// never by a path or a line.
    fn read(&mut self, of_run: &RunBytes, run_n: u64, committed: u64, left: u64, chunk: u64) {
        if let Err(e) = self.file(of_run, committed, left, chunk) {
            tracing::warn!(run = run_n, kind = ?e.kind(), "a run's file could not be read");
            self.out.unread = true;
        }
    }

    /// Step back through the file a chunk at a time. The pieces of a line
    /// that crosses chunks are held until its start is met, so a line is
    /// parsed whole, and what is held never passes `left` and one chunk.
    fn file(
        &mut self,
        of_run: &RunBytes,
        committed: u64,
        left: u64,
        chunk: u64,
    ) -> std::io::Result<()> {
        // Held open over every step, so all of them read one file.
        let mut run = of_run.open()?;
        let length = run.len()?;
        self.out.unread |= length < committed;
        let mut at = committed.min(length);
        // The line whose start is not met, its pieces last first.
        let mut pending: Vec<Vec<u8>> = Vec::new();
        while at > 0 {
            let take = chunk.min(at).min(left - self.out.bytes);
            if take == 0 {
                self.out.cut = true;
                return Ok(());
            }
            at -= take;
            let mut bytes = vec![0; take as usize];
            run.read_exact_at(at, &mut bytes)?;
            self.out.bytes += take;
            let mut parts = bytes.split(|b| *b == b'\n').rev();
            let tail = parts.next().unwrap_or_default().to_vec();
            pending.push(tail);
            for part in parts {
                self.line(&joined(&mut pending));
                pending.push(part.to_vec());
            }
            if self.over {
                return Ok(());
            }
            // The turns wanted are in hand and one more stands before them.
            // Until one is met the file may hold only a run's first lines.
            if self.out.cut && self.out.turns.len() >= self.wanted {
                return Ok(());
            }
        }
        self.line(&joined(&mut pending));
        Ok(())
    }

    /// One line, the next one back. A line that is not an event of a turn
    /// says nothing, and no line, however odd, is an error.
    fn line(&mut self, line: &[u8]) {
        if self.over || (self.out.turns.len() >= self.wanted && self.out.cut) {
            return;
        }
        let Ok(line) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if let Some(event) = line.get("event") {
            self.event(event);
        } else if line.get("gap").is_some() || line.get("malformed").is_some() {
            self.gap();
        }
    }

    /// **Lines are missing here**: no text before them is known for the
    /// answer of the ask after them, which this one stands between.
    fn gap(&mut self) {
        for held in self.open.values_mut() {
            held.gap = true;
            held.decodes.push(Decode {
                number: None,
                said: None,
            });
        }
    }

    /// One event, the next one back.
    fn event(&mut self, event: &Value) {
        let landed = event.get("wall_ms").and_then(Value::as_i64);
        if landed.zip(self.since).is_some_and(|(at, since)| at < since) {
            self.over = true;
            return;
        }
        self.unloaded |= event.get("kind").and_then(Value::as_str) == Some("unload");
        let (Some(turn), Some(kind)) = (
            event.get("turn").and_then(Value::as_str),
            event.get("kind").and_then(Value::as_str),
        ) else {
            return;
        };
        if self.only.as_ref().is_some_and(|only| only != turn) {
            self.others = true;
            return;
        }
        // Past the turns wanted, the lines in hand are only asked whether
        // one more turn stands among them.
        if self.out.turns.len() >= self.wanted {
            self.out.cut |= kind == "turn.started";
            return;
        }
        let payload = event.get("payload");
        match kind {
            "turn.started" => {
                let at = event
                    .get("wall_ms")
                    .and_then(Value::as_i64)
                    .and_then(DateTime::from_timestamp_millis);
                let mut held = self.open.remove(turn).unwrap_or_default();
                // **The person's own line is the turn's request**, the text as
                // the loop was handed it. The message of the user the loop
                // then made may hold more, what a search found among it, and
                // stands in only for a record that names no request.
                let request = payload
                    .and_then(|p| p.get("request"))
                    .and_then(Value::as_str);
                if let Some(request) = request.filter(|r| !r.is_empty()) {
                    held.asked = Some(request.to_owned());
                }
                let run = event.get("run").and_then(Value::as_str).unwrap_or("");
                let key = TurnKey {
                    run: run.to_owned(),
                    turn: turn.to_owned(),
                };
                let last = self.unloaded && self.out.turns.is_empty() && !self.others;
                self.out.turns.push(held.turn(key, at, true, last));
                // The one that was asked for is whole.
                self.out.cut |= self.only.is_some();
            }
            // Met last first, so the one that stays is the first in the file.
            "message.user" => self.held(turn).asked = text_of(payload),
            "model.output" => {
                let finish = payload
                    .and_then(|p| p.get("finish"))
                    .and_then(Value::as_str);
                let held = self.held(turn);
                if held.finish.is_none() {
                    held.finish = finish.map(str::to_owned);
                }
            }
            "message.assistant" => {
                let said = Words {
                    shown: shown_of(payload).unwrap_or_default(),
                    text: text_of(payload).unwrap_or_default(),
                };
                let held = self.held(turn);
                // The first met of a decode is its last, which is its answer.
                if let Some(decode) = held.decodes.last_mut() {
                    decode.said.get_or_insert(held.said.len());
                }
                held.said.push(said);
            }
            "loop.ask" => {
                let of = |name| payload.and_then(|p| p.get("value")?.get(name)?.as_u64());
                let cap = of("capped");
                let held = self.held(turn);
                held.asks = true;
                if payload.and_then(|p| p.get("ask")) == Some(&"decode".into()) {
                    let number = of("decode");
                    held.decodes.push(Decode { number, said: None });
                }
                if let Some(ask) = payload.filter(|p| p.get("ask") == Some(&"change_state".into()))
                    && let Some(record) = row_change::written(ask)
                {
                    held.came.insert(record, Came::of(ask));
                }
                if cap.is_some() && held.closed.as_ref() == Some(&capped_words(None)) {
                    held.closed = Some(capped_words(cap));
                }
            }
            "fault" if payload.and_then(|p| p.get("case")) == Some(&"loop_broken".into()) => {
                let held = self.held(turn);
                held.broke = true;
                if held.closed.as_deref() == Some(LOOP_REFUSED) {
                    held.closed = Some(LOOP_STOPPED.to_owned());
                }
            }
            "state.append" | "state.change" | "state.remove" => {
                let record = event.get("sequence").and_then(row_change::sequence);
                let held = self.held(turn);
                let came = record.and_then(|n| held.came.remove(&n));
                let row = payload.and_then(|payload| {
                    RowChange::read(kind, payload, came.unwrap_or(Came::Unknown))
                });
                held.rows.extend(row);
            }
            "turn.closed" => {
                let word = |name| {
                    payload
                        .and_then(|p| p.get(name))
                        .filter(|v| !v.is_null())
                        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_owned))
                };
                let close = word("close");
                let closed = talk_words(close.as_deref(), word("reason").as_deref());
                let held = self.held(turn);
                if held.closed.is_none() {
                    held.closed = Some(closed);
                    held.clean = close.as_deref() == Some("clean");
                    if held.clean {
                        held.reply = Reply::of(payload);
                    }
                }
            }
            _ => {}
        }
    }

    fn held(&mut self, turn: &str) -> &mut Open {
        self.open.entry(turn.to_owned()).or_default()
    }
}

/// The line its pieces make, the pieces taken.
fn joined(pending: &mut Vec<Vec<u8>>) -> Vec<u8> {
    let mut line = Vec::with_capacity(pending.iter().map(Vec::len).sum());
    for piece in pending.drain(..).rev() {
        line.extend_from_slice(&piece);
    }
    line
}

/// **A message's text**: its `content` where that is a string, else the
/// `text` of its parts of type `text`, joined by a newline. Other parts, a
/// tool's call among them, are left out. None where no text stands.
fn text_of(payload: Option<&Value>) -> Option<String> {
    joined_parts(payload, false)
}

/// The words before a call the model tried (`unrecovered_call`), so that it
/// reads neither as the model's prose nor as a call that ran.
const TRIED: &str = "The model tried a tool call that was not read, so it did not run:";

/// **An assistant message as the talk shows it**: its text, and each call the
/// model tried that the parse could not recover, in its place among the text,
/// after [`TRIED`].
fn shown_of(payload: Option<&Value>) -> Option<String> {
    joined_parts(payload, true)
}

fn joined_parts(payload: Option<&Value>, tried: bool) -> Option<String> {
    let text = match payload?.get("content")? {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| {
                let member = |name| p.get(name).and_then(Value::as_str);
                match member("type")? {
                    "text" => member("text").map(str::to_owned),
                    "unrecovered_call" if tried => {
                        member("fragment").map(|f| format!("{TRIED}\n{f}"))
                    }
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}
