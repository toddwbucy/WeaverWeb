//! conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
//! conforms: web-the-catch-keeps-each-line-once-and-says-each-break
//! conforms: web-the-catch-is-bounded-and-asks-again-alone
//! conforms: web-a-dropped-runs-file-is-gone-by-its-row
//! conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
//! conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
//!
//! **The catch** (Spec 7.11): the server's memory of each agent's feed
//! first, and its files and catalog behind. A line admin-con relays is
//! checked against the chain and held the moment it arrives; one writer per
//! agent appends it to its run's file, syncs, commits the catalog row that
//! names it, and only then acknowledges it, so `taken` means stored. Every
//! break is kept and said; the server alone decides every ask again.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context;
use chrono::{DateTime, Utc};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, mpsc, oneshot};

use crate::alerting::{Alerts, Failure};
use crate::link::admin_service::sha256_hex;
use crate::link::frames::ToClient;
use crate::run_bytes::RunBytes;
use crate::store::alerts::{AlertKind, Raise};
use crate::store::catch::{BreakRow, Commit, Dropped, Dropping, RunRow};
use crate::store::{AgentId, Store};
use crate::trace_facts::{Point, ReplayKind, RunFacts, run_name};
use crate::traceview::{TraceEvent, TraceViews, parse_line};

/// Line 1's `prev`: 64 zeros.
pub const ZEROS: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// The catch's default bound on an agent's lines not yet acknowledged.
pub const AGENT_BYTES: u64 = 64 * 1024 * 1024;
/// The catch's default bound across all agents.
pub const TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
/// How often a writer the trace store refuses tries again.
pub const RETRY: Duration = Duration::from_secs(5);
/// **An `idle` this long after an ask again** was written after the
/// service read the ask, since the service idles only after 5 seconds of
/// quiet: one that names a line past the hole says the hole stands.
pub const ASK_SETTLES: Duration = Duration::from_secs(6);
/// How long a frame to admin-con's connection waits for room.
pub const SEND_BOUND: Duration = Duration::from_secs(5);
/// **The highest number the catalog holds**: its columns are `BIGINT`, so a
/// number past it from the wire would be refused at every commit and
/// block the catch for good. A line, `gone` or `idle` naming one is
/// dropped before it is kept.
pub const MAX_N: u64 = i64::MAX as u64;
/// The catalog's bound on a body's name (`last_body`).
pub const BODY_NAME: usize = 64;
/// **The most breaks of one agent that wait for the trace store** each by
/// itself (Spec 7.11); the ones past it are counted, and one break says them.
pub const BREAKS_QUEUED: usize = 1024;
/// The folder, in a feed's, for what a start set aside (Spec 7.11).
const ASIDE: &str = "aside";
/// **The copy of the lines a start takes again** (Spec 7.11), in the feed's
/// folder: it stands from before their files are cut until the catalog names
/// the last of them.
const AGAIN: &str = "again.ndjson";
/// That copy while it is written. No start reads it: until it is renamed,
/// what it was made from stands whole.
const AGAIN_PART: &str = "again.ndjson.part";

/// **A feed's identity's shape**, the catalog's own (migration `0080`):
/// `tf-` and 16 lowercase hexadecimal digits.
pub fn is_feed_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("tf-")
        && id[3..]
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// **A count from a line, kept where the catalog can hold it**: a value
/// past `BIGINT` is none, never a negative number a `CHECK` refuses.
fn fits(v: Option<u64>) -> Option<u64> {
    v.filter(|v| *v <= MAX_N)
}

/// The catch's bounds and its store, from the server's configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub dir: PathBuf,
    pub agent_bytes: u64,
    pub total_bytes: u64,
}

impl Config {
    /// **The trace store, as the server's start checks it** (Spec 7.11):
    /// `trace_store`, or its default where unset, an absolute path to a
    /// directory the server can create a file in, or the server does not
    /// start.
    pub fn configured(dir: &Path, agent_bytes: u64, total_bytes: u64) -> anyhow::Result<Config> {
        if !dir.is_absolute() {
            anyhow::bail!("trace_store {} is not an absolute path", dir.display());
        }
        if !std::fs::metadata(dir).is_ok_and(|m| m.is_dir()) {
            anyhow::bail!("trace_store {} is not a directory", dir.display());
        }
        let mut name = [0u8; 8];
        getrandom::fill(&mut name).expect("the operating system's random source answers");
        let probe = dir.join(format!(
            ".weaver-web-probe-{}",
            crate::store::identity::hex(&name)
        ));
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
            .map_err(|e| {
                anyhow::anyhow!(
                    "the server cannot create a file in trace_store {}: {e}",
                    dir.display()
                )
            })?;
        std::fs::remove_file(&probe)?;
        Ok(Config {
            dir: dir.to_owned(),
            agent_bytes,
            total_bytes,
        })
    }
}

/// What the listener does for a line or a report: an event for the window
/// (through the listener's landing), a frame for admin-con, or, at a run's
/// `end`, the server's `show` where no `unload` was landed before it.
#[derive(Debug)]
pub enum Out {
    Event(TraceEvent),
    /// The last `turn.path` of the run that stands, read from its file at the
    /// first opening after a start: it lands nothing but a hold.
    Path(TraceEvent),
    Send(ToClient),
    Ended,
}

/// How much of a run's end is read for its last `turn.path`. A held agent
/// writes nothing new, so the record of a hold that stands is the run's last
/// event, and its texts are bounded by the trace.
const PATH_TAIL: u64 = 1024 * 1024;

/// What a person is told where an instance comes back (#702).
pub const CAME_BACK: &str = "the agent's service came back with an instance from before, as it does where its machine was set back to an earlier state: its trace is not caught, and the service holds the lines. Restart the agent's service: it then begins a new instance, which is caught";

/// **The catch's standing for one agent**, as the agent's page says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Standing {
    /// A trace connection carries the agent's feed to the catch now.
    pub linked: bool,
    /// The catch holds the agent's bound, or the total, unwritten.
    pub full: bool,
    /// The trace store refuses the agent's writes.
    pub failing: bool,
    /// The agent's service came back with an instance from before, whose
    /// lines are not caught.
    pub came_back: bool,
}

/// The catch, shared by the listener and the writers.
#[derive(Clone)]
pub struct Catch {
    inner: Arc<Inner>,
}

struct Inner {
    store: Store,
    cfg: Config,
    alerts: Alerts,
    windows: TraceViews,
    total: AtomicU64,
    agents: Mutex<HashMap<String, Arc<Agent>>>,
    retry: Duration,
    ask_settles: Duration,
    /// How long a frame to the connection waits for room: five seconds,
    /// or the retry where it is shorter, as in the tests.
    send_bound: Duration,
    /// A test's lever: the catalog's reads that fail next.
    #[cfg(test)]
    fail_reads: AtomicU64,
}

struct Agent {
    id: AgentId,
    state: Mutex<State>,
    wake: Notify,
}

#[derive(Default)]
struct State {
    loaded: bool,
    feed: Option<Feed>,
    link: Option<mpsc::Sender<ToClient>>,
    queue: VecDeque<Item>,
    /// The `Item::Break`s not yet committed, in the queue or in the writer's
    /// batch, never past [`BREAKS_QUEUED`].
    breaks: usize,
    /// Lines held and not yet acknowledged: their feed, number and bytes.
    held: VecDeque<(String, u64, Arc<Vec<u8>>)>,
    held_bytes: u64,
    hole: Option<Hole>,
    failing: bool,
    /// The earlier instance the service names now ([`Standing::came_back`]).
    came_back: Option<String>,
    /// **A `feed_stored` whose send failed**, sent again at the writer's
    /// next pass: a held agent writes nothing new, so no later commit
    /// would send it.
    owed: Option<ToClient>,
    /// **The writer has stopped**, with the server: a drop asked now is
    /// refused, never queued to a writer that will not take it.
    stopped: bool,
    /// The feed whose copy of the lines taken again stands, and the last of
    /// them ([`AGAIN`]).
    again: Option<(String, u64)>,
    /// The last `turn.path` of the run that stood at the start was looked for.
    path_read: bool,
}

/// Where a line is written: the feed's own file, or a run's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum File {
    Feed,
    Run(u64),
}

struct Feed {
    feed_id: String,
    instance: String,
    /// The highest line held, in memory or stored.
    highest: u64,
    /// That line's hash; none where it is not known (past a `gone` or a
    /// skip that stood), so the next line's `prev` is not checked.
    last_hash: Option<String>,
    stored: u64,
    /// **The stored line's digest**, the sha256 of line `stored`: a new
    /// connection carries that line again (`feed_next` names it), and it is
    /// compared by this digest, never by reading its file.
    stored_hash: Option<String>,
    on_full: Option<String>,
    /// **Whether `mark_gap` stood since the last kept worker line** (a
    /// run's start or an event): a `gap` is said by the setting its drop
    /// happened under, and the service writes a count still pending as its
    /// gap after an `on_full` naming `hold` (contract section 8.5.4).
    mark_stood: bool,
    /// **Whether the setting in force is known**, and whether it was at the
    /// last kept worker line. After a start neither is: the catalog keeps the
    /// setting of a run's start, and an `on_full` line after it may have
    /// changed it. Nor is either past lines that are not held
    /// ([`Feed::setting_lost`]). A `run` line that names one, or an `on_full` line, says it.
    setting_known: bool,
    span_known: bool,
    run: Option<RunRow>,
    /// The highest held when the trace connection opened: an event at or
    /// below it is replayed.
    opened_at: u64,
    /// Which file holds which numbers, for comparing a line that came again.
    segments: Vec<(u64, u64, File)>,
    /// **The runs whose trace was dropped**, by their `run` line: their
    /// files are gone by their rows (Spec 7.11). The feed's own file is
    /// never dropped while the catch carries the feed: only a closed feed's
    /// is, and the latest feed is never closed, since its close opens the
    /// next in the same transaction.
    dropped: HashSet<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Full,
    Skip,
}

/// **A hole the catch keeps nothing past**: the first line missing, why,
/// and whether the server has asked again.
#[derive(Debug, Clone)]
struct Hole {
    at: u64,
    why: Why,
    asked: Option<Instant>,
    past: Option<u64>,
}

impl State {
    /// **Whether the catch is full for the agent**: a line found no room, and
    /// the server has not asked for it again. Read from the hole, so it ends
    /// wherever the hole does, at a new opening of the connection among them.
    fn is_full(&self) -> bool {
        let full = |h: &Hole| h.why == Why::Full && h.asked.is_none();
        self.hole.as_ref().is_some_and(full)
    }
}

enum Item {
    Line {
        feed_id: String,
        n: u64,
        bytes: Arc<Vec<u8>>,
        file: File,
        hash: String,
        body: String,
        run: Option<Box<RunRow>>,
        /// What the line says of a save point, written with it.
        point: Option<Box<Point>>,
    },
    Break(String, BreakRow),
    /// **The breaks past the bound**, counted and said as one.
    Unkept(String, Unkept),
    Idle(String, u64, DateTime<Utc>),
    Feed {
        feed_id: String,
        instance: String,
    },
    /// **A person's drop of a run's trace** (Spec 7.11), taken by the
    /// writer in its order, so no file being written is removed.
    Drop(Box<DropAsk>),
}

/// A drop as the writer takes it, and where it answers.
struct DropAsk {
    asked: Dropping,
    answer: oneshot::Sender<anyhow::Result<DropDone>>,
}

/// **A drop asked of a writer that has stopped**, with the server: refused
/// before it is queued, its record the caller's to close.
#[derive(Debug)]
pub struct Stopping;

impl std::fmt::Display for Stopping {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the server is stopping, and the trace store's writer takes no drop")
    }
}

impl std::error::Error for Stopping {}

/// **A drop's answer** (Spec 7.11): the catalog's, and where it was done,
/// whether every file it named is removed and its folder synced.
#[derive(Debug)]
pub struct DropDone {
    pub dropped: Dropped,
    /// Why a file of the drop could not be removed or its folder synced. At
    /// the next start a run's file left is named by no row and removed
    /// unread, and a closed feed's own file is named at length 0 and cut.
    pub left: Option<String>,
}

impl Item {
    fn feed_id(&self) -> &str {
        match self {
            Item::Line { feed_id, .. }
            | Item::Break(feed_id, _)
            | Item::Unkept(feed_id, _)
            | Item::Idle(feed_id, ..) => feed_id,
            Item::Feed { feed_id, .. } => feed_id,
            Item::Drop(ask) => &ask.asked.feed_id,
        }
    }
}

/// **The breaks a full queue did not keep each by itself** (Spec 7.11): how
/// many, the lowest line and its break's kind, and the highest line.
#[derive(Debug, Clone, Copy)]
struct Unkept {
    count: u64,
    first: u64,
    kind: &'static str,
    last: u64,
    /// The trace store refused the batch that held it. Its row may stand all
    /// the same, where the commit's answer was lost, so it is written again
    /// word for word and takes nothing more in.
    tried: bool,
}

impl Unkept {
    fn add(&mut self, other: Unkept) {
        self.count += other.count;
        if other.first < self.first {
            self.first = other.first;
            self.kind = other.kind;
        }
        self.last = self.last.max(other.last);
    }

    /// The one break that says them. Its line and its kind are those of the
    /// lowest, so a `skipped` or a `gone` kind names a line that is missing.
    fn row(&self) -> BreakRow {
        BreakRow {
            n: self.first,
            kind: self.kind,
            said: format!(
                "breaks not kept each by itself: {}, from line {} to line {}: {BREAKS_QUEUED} breaks of this agent already waited for the trace store",
                self.count, self.first, self.last
            ),
            bytes: None,
            sha256: None,
        }
    }
}

/// The count of a feed's breaks past the bound, where the queue holds one that
/// was in no batch yet.
fn unkept_of<'a>(queue: &'a mut VecDeque<Item>, feed_id: &str) -> Option<&'a mut Unkept> {
    queue.iter_mut().rev().find_map(|item| match item {
        Item::Unkept(feed, unkept) if feed == feed_id && !unkept.tried => Some(unkept),
        _ => None,
    })
}

/// **What the writer takes at once from the queue's front.**
fn batch_of(queue: &mut VecDeque<Item>) -> Vec<Item> {
    // One feed's items at a time: a new feed ends the batch, and a
    // drop is a batch of its own.
    let mut batch = Vec::new();
    while let Some(item) = queue.front() {
        if let Item::Feed { .. } | Item::Drop(_) = item {
            if batch.is_empty() {
                batch.push(queue.pop_front().expect("front"));
            }
            break;
        }
        if batch
            .first()
            .is_some_and(|b: &Item| b.feed_id() != item.feed_id())
        {
            break;
        }
        // **A count that was tried ends its batch**, so the newer one
        // waits until it landed, and no feed has more than the two.
        let tried = matches!(item, Item::Unkept(_, unkept) if unkept.tried);
        batch.push(queue.pop_front().expect("front"));
        if tried {
            break;
        }
    }
    batch
}

/// **A batch the trace store refused, put back at the queue's front**, in its
/// order. What came while it was written stands behind it: a newer `idle` of
/// its feed takes its `idle`'s place. Its count of breaks stays as it was, so
/// that a row which landed is not counted once more under other words, and the
/// newer one stands behind it by itself.
fn put_back(queue: &mut VecDeque<Item>, batch: Vec<Item>) {
    for mut item in batch.into_iter().rev() {
        match &mut item {
            Item::Idle(feed, ..)
                if queue
                    .iter()
                    .any(|q| matches!(q, Item::Idle(f, ..) if f == feed)) =>
            {
                continue;
            }
            Item::Unkept(_, unkept) => unkept.tried = true,
            _ => {}
        }
        queue.push_front(item);
    }
}

/// **A feed's folder under the trace store, in its agent's** (Spec 7.11):
/// `<store>/<agent>/<feed>/`, since one store holds many agents' traces.
fn folder(dir: &Path, agent_id: &str, feed_id: &str) -> PathBuf {
    dir.join(agent_id).join(feed_id)
}

/// The folder a store laid out before the agent's folder held a feed's.
fn folder_before(dir: &Path, feed_id: &str) -> PathBuf {
    dir.join(feed_id)
}

fn path_of(dir: &Path, agent_id: &str, feed_id: &str, file: File) -> PathBuf {
    match file {
        File::Feed => folder(dir, agent_id, feed_id).join("feed.ndjson"),
        File::Run(n) => folder(dir, agent_id, feed_id).join(format!("run-{n}.ndjson")),
    }
}

/// **A pack's file** (Spec 7.13), beside the feeds' folders and in none of
/// them.
pub(crate) fn pack_file(dir: &Path, agent_id: &str, pack_id: &str) -> PathBuf {
    dir.join(agent_id)
        .join("packs")
        .join(format!("{pack_id}.tar"))
}

/// **What still stands loose of the runs that a deleted pack held goes**
/// (Spec 7.13, step 2 of a deletion): each run's file, a closed feed's own
/// where it went with the last of its runs, and their folders synced. One that
/// is gone already is no fault, since a stop may have come after it.
pub(crate) fn remove_dropped(
    dir: &Path,
    agent_id: &str,
    runs: &[(String, u64)],
    feeds: &[String],
) -> std::io::Result<()> {
    let gone = |done: std::io::Result<()>| match done {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    for (feed_id, run_n) in runs {
        let path = path_of(dir, agent_id, feed_id, File::Run(*run_n));
        gone(std::fs::remove_file(path))?;
    }
    for feed_id in feeds {
        let path = path_of(dir, agent_id, feed_id, File::Feed);
        gone(std::fs::remove_file(path))?;
    }
    let folders: HashSet<&String> = runs.iter().map(|(feed_id, _)| feed_id).collect();
    for feed_id in folders {
        let folder = std::fs::File::open(folder(dir, agent_id, feed_id));
        gone(folder.and_then(|folder| folder.sync_all()))?;
    }
    Ok(())
}

/// **A run's file**, for [`crate::run_bytes`], through which every reader
/// outside the catch reads it (Spec 7.13): the one place the layout is stated
/// stays [`path_of`].
pub(crate) fn run_file(dir: &Path, agent_id: &str, feed_id: &str, run_n: u64) -> PathBuf {
    path_of(dir, agent_id, feed_id, File::Run(run_n))
}

/// A string member of `v`, none where absent or not a string.
fn text<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|m| m.as_str())
}

/// Whether the line is the fault an agent writes where its state stopped.
fn says_state_lost(event: &serde_json::Value) -> bool {
    text(event, "kind") == Some("fault")
        && event.get("payload").and_then(|p| text(p, "case")) == Some("state_lost")
}

/// **The window's event for an `event` line** (Spec 7.11): the worker's
/// line, its sequence the agent's `sequence`
/// where it carries one, else the line's number.
fn window_event(n: u64, event: &serde_json::Value, replayed: bool) -> TraceEvent {
    let seq = event.get("sequence").and_then(|s| s.as_u64()).unwrap_or(n);
    let mut ev = parse_line(seq, &event.to_string());
    ev.replayed = replayed;
    ev
}

/// **Whether the live window takes an event** (Spec 7.13): of a replay its
/// `load` and its `unload` alone, since its recorded text would stand there as
/// a new answer. Its file has the rest. Its `load` says that the run before is
/// over. A run that is played on serves, and what it says is new.
pub(crate) fn is_shown_live(event: &TraceEvent) -> bool {
    let run = event.run.as_deref();
    run.and_then(ReplayKind::named) != Some(ReplayKind::Replay)
        || matches!(event.kind.as_deref(), Some("load" | "unload"))
}

impl Feed {
    /// Lines that are not held may have changed the setting, and may have ended
    /// the span that a later gap is said by.
    fn setting_lost(&mut self) {
        self.on_full = None;
        self.mark_stood = false;
        self.setting_known = false;
        self.span_known = false;
    }
}

/// The sentence of a `gap`, by the setting its drop happened under:
/// `mark_gap` wherever it stood since the last kept worker line, `hold`
/// otherwise, and neither where the catch cannot tell.
fn gap_said(f: &Feed, lines: u64, bytes: u64) -> String {
    let on_full = match f.on_full.as_deref() {
        _ if f.mark_stood => Some("mark_gap"),
        _ if !f.span_known => {
            return format!(
                "the agent's service did not keep {lines} lines ({bytes} bytes); the cause is not known, since Weaver Web cannot tell which setting they were lost under"
            );
        }
        on_full => on_full,
    };
    match on_full {
        Some("mark_gap") => {
            format!("the agent dropped {lines} lines ({bytes} bytes) while its buffer was full")
        }
        Some("hold") => format!(
            "the agent's service closed the run's intake, a flow line not taken within 10 seconds: {lines} lines ({bytes} bytes) read and not kept, and what the worker wrote after is lost"
        ),
        _ => format!("the agent's service did not keep {lines} lines ({bytes} bytes)"),
    }
}

impl Catch {
    /// **The catch at the server's start** (Spec 7.11): each feed's last
    /// line is the catalog's. The whole lines a file of an agent's latest
    /// feed holds past its catalog row are read, and those whose numbers and
    /// chain continue the catalog are taken again, so the writer writes and
    /// names them. **No other whole line that the catalog does not name is
    /// destroyed**: it is set aside in the feed's folder, and an alert says
    /// so. Then each file is cut back to the length its row names, and a
    /// file no row names is removed. A partial last line was never
    /// acknowledged and is cut.
    pub async fn open(
        store: Store,
        cfg: Config,
        alerts: Alerts,
        windows: TraceViews,
    ) -> anyhow::Result<Self> {
        let (reads, dir, stopping) = (store.clone(), cfg.dir.clone(), windows.stopping());
        let packs = (store.clone(), cfg.dir.clone(), alerts.clone());
        let catch = Self::open_inner(store, cfg, alerts, windows, RETRY, ASK_SETTLES).await?;
        // **Old traces are read behind the catch** (Spec 7.13), by a task
        // that neither the start nor the stop waits for.
        let pace = crate::trace_reader::PACE;
        tokio::spawn(crate::trace_reader::run(reads, dir, pace, stopping.clone()));
        // So is the look at each pack, and the rest of a deletion.
        tokio::spawn(async move {
            let (store, dir, alerts) = packs;
            crate::packing::at_start(&store, &dir, &alerts, crate::packing::PACE, &stopping).await;
        });
        Ok(catch)
    }

    /// A test's catch, with its own retry and settle bounds.
    #[cfg(test)]
    pub(crate) async fn open_with(
        store: Store,
        cfg: Config,
        alerts: Alerts,
        windows: TraceViews,
        retry: Duration,
        ask_settles: Duration,
    ) -> anyhow::Result<Self> {
        Self::open_inner(store, cfg, alerts, windows, retry, ask_settles).await
    }

    async fn open_inner(
        store: Store,
        cfg: Config,
        alerts: Alerts,
        windows: TraceViews,
        retry: Duration,
        ask_settles: Duration,
    ) -> anyhow::Result<Self> {
        let feeds = store.every_feed().await?;
        move_into_agents(&cfg.dir, &feeds).await?;
        let mut latest: HashMap<String, i32> = HashMap::new();
        for feed in &feeds {
            let place = latest.entry(feed.agent_id.clone()).or_insert(feed.place);
            *place = (*place).max(feed.place);
        }
        let named: HashSet<String> = feeds.iter().map(|f| f.feed_id.clone()).collect();
        // **A feed's folder that the catalog does not name is said and left**
        // (Spec 7.11). A store that cannot be listed stops no start.
        let unnamed = unnamed_folders(&cfg.dir, &named).unwrap_or_else(|e| {
            tracing::error!("the trace store's folders could not be listed at the start: {e}");
            BTreeMap::new()
        });
        let mut again: Vec<(crate::store::catch::FeedRow, Vec<Numbered>)> = Vec::new();
        // **What the catalog names and the store no longer holds** (Spec
        // 7.11): a feed's folder gone, or a file shorter than its row, is a
        // loss, a break and an alert, never skipped.
        let mut lost: Vec<(String, String, BreakRow)> = Vec::new();
        // The feeds whose files faulted: a break each, and no loss.
        let mut faults: Vec<(String, String, BreakRow)> = Vec::new();
        // Loose files of packed runs that are not as long as the packed copy.
        let mut odd: Vec<(String, String)> = Vec::new();
        for feed in feeds {
            let dir = folder(&cfg.dir, &feed.agent_id, &feed.feed_id);
            let runs = store.runs_of_feed(&feed.feed_id).await?;
            // A dropped run's file is gone by its row, and a packed one's by
            // its pack, never a loss.
            let stored_anything =
                feed.feed_bytes > 0 || runs.iter().any(|r| is_loose(r) && r.file_bytes > 0);
            if !dir.is_dir() {
                if stored_anything {
                    lost.push((
                        feed.agent_id.clone(),
                        feed.feed_id.clone(),
                        BreakRow {
                            n: 1,
                            kind: "lost",
                            said: format!(
                                "the trace store holds no folder for feed {}: every line it stored, through line {}, is lost",
                                feed.feed_id, feed.last_n
                            ),
                            bytes: None,
                            sha256: None,
                        },
                    ));
                }
                continue;
            }
            let is_latest = latest.get(&feed.agent_id) == Some(&feed.place);
            let (agent_id, feed_id) = (feed.agent_id.clone(), feed.feed_id.clone());
            let files = recover_feed(
                &store, &cfg, &alerts, feed, runs, is_latest, &mut lost, &mut odd,
            );
            match files.await {
                Ok(Some(found)) => again.push(found),
                Ok(None) => {}
                // **A fault in one feed's files is that agent's loss, said**
                // (Spec 7.11), and the start goes on for every other agent.
                // The catalog's own fault stops it: nothing can be read.
                Err(e) if e.downcast_ref::<sqlx::Error>().is_none() => {
                    tracing::error!(
                        "{agent_id}: feed {feed_id}'s files could not be read at the server's start: {e:#}"
                    );
                    let b = fault_break(&feed_id, &e);
                    faults.push((agent_id, feed_id, b));
                }
                Err(e) => return Err(e),
            }
        }
        let catch = Self {
            inner: Arc::new(Inner {
                store,
                cfg,
                alerts,
                windows,
                total: AtomicU64::new(0),
                agents: Mutex::new(HashMap::new()),
                retry,
                ask_settles,
                send_bound: retry.min(SEND_BOUND),
                #[cfg(test)]
                fail_reads: AtomicU64::new(0),
            }),
        };
        let lost = lost.into_iter().map(|l| (l, true));
        let faults = faults.into_iter().map(|f| (f, false));
        for ((agent_id, feed_id, b), is_loss) in lost.chain(faults) {
            let id: AgentId = agent_id
                .parse()
                .map_err(|_| anyhow::anyhow!("a catalog row names agent {agent_id}"))?;
            // **A loss is said once**: a later start that finds it again
            // adds no row, and raises and marks nothing.
            let added = catch
                .inner
                .store
                .keep_breaks(&feed_id, std::slice::from_ref(&b))
                .await?;
            if added == 0 {
                continue;
            }
            tracing::error!("{id}: {}", b.said);
            catch.mark(&id, &b.said);
            // **A fault deleted nothing**, so its alert speaks of no loss.
            let (subject, summary) = if is_loss {
                let summary = format!(
                    "{}; the agent's service no longer holds them, since they were taken",
                    b.said
                );
                ("trace store lost lines", summary)
            } else {
                ("trace store not read at the start", b.said.clone())
            };
            catch.raise(&id, subject, summary, b.said.clone());
        }
        // Said at each start while it stands: an alert that is open is one.
        for (agent_id, said) in odd {
            let id: AgentId = agent_id
                .parse()
                .map_err(|_| anyhow::anyhow!("a catalog row names agent {agent_id}"))?;
            tracing::error!("{id}: {said}");
            catch.raise(&id, "trace store odd file", said.clone(), said);
        }
        for (feed, lines) in again {
            let id: AgentId = feed
                .agent_id
                .parse()
                .map_err(|_| anyhow::anyhow!("a catalog row names agent {}", feed.agent_id))?;
            let (mut highest, taken) = (feed.last_n, lines.len());
            let agent = catch.agent(&id);
            agent.state.lock().expect("state").again =
                lines.last().map(|(n, _)| (feed.feed_id.clone(), *n));
            for (n, bytes) in lines {
                highest = n;
                // **Not held to the catch's bounds**: the lines are in memory
                // already, and no service may hold them any more.
                for out in catch
                    .take_line(&id, &feed.instance, n, bytes, false)
                    .await?
                {
                    if let Out::Event(mut event) = out
                        && is_shown_live(&event)
                    {
                        event.replayed = true;
                        catch.inner.windows.ensure(id.as_str());
                        catch.inner.windows.ingest(id.as_str(), event);
                    }
                }
            }
            tracing::info!(
                "{id}: {taken} lines synced past the catalog at the server's start taken again, through line {highest}"
            );
        }
        // After the lines taken again: nothing here ends the start.
        for (agent_id, feeds) in unnamed {
            let more = match feeds.len().saturating_sub(ASIDE_NAMED) {
                0 => String::new(),
                more => format!(" and {more} more"),
            };
            let said = format!(
                "the trace store holds folders of feeds that the catalog does not name: {}{more}. Nothing of them was read or deleted, and no page shows their lines. A database restored from an older copy is the usual cause",
                feeds[..feeds.len().min(ASIDE_NAMED)].join(", ")
            );
            tracing::error!("{agent_id}: {said}");
            // An alert is a registered agent's; of another the log alone says.
            let Ok(id) = agent_id.parse::<AgentId>() else {
                continue;
            };
            match catch.inner.store.agent(&id).await {
                Ok(Some(_)) => {
                    catch.raise(&id, "trace store folders not named", said.clone(), said)
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::error!("{id}: whether it is registered could not be read: {e:#}")
                }
            }
        }
        Ok(catch)
    }

    /// Whether the agent's writer has ended.
    #[cfg(test)]
    pub(crate) fn writer_ended(&self, id: &AgentId) -> bool {
        self.agent(id).state.lock().expect("state").stopped
    }

    /// The next read of the catalog for an agent's feed fails.
    #[cfg(test)]
    pub(crate) fn fail_next_read(&self) {
        self.inner.fail_reads.fetch_add(1, Ordering::Relaxed);
    }

    fn read_fault(&self) -> anyhow::Result<()> {
        #[cfg(test)]
        if self
            .inner
            .fail_reads
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
        {
            anyhow::bail!("the catalog's read failed by the test's lever");
        }
        Ok(())
    }

    /// The `idle`s, breaks and counts of breaks that wait for an agent's
    /// writer now.
    #[cfg(test)]
    pub(crate) fn queued(&self, id: &AgentId) -> (usize, usize, usize) {
        let agent = self.agent(id);
        let state = agent.state.lock().expect("state");
        let count = |of: fn(&Item) -> bool| state.queue.iter().filter(|i| of(i)).count();
        (
            count(|i| matches!(i, Item::Idle(..))),
            count(|i| matches!(i, Item::Break(..))),
            count(|i| matches!(i, Item::Unkept(..))),
        )
    }

    /// The bytes held and not yet acknowledged across all agents.
    pub fn total_held(&self) -> u64 {
        self.inner.total.load(Ordering::Relaxed)
    }

    /// **What the agent's page says of the catch** (Spec 7.11), read from
    /// the catch's memory alone and never asked of the agent: whether a
    /// trace connection carries the feed now, the catch full, and the trace
    /// store refusing writes. An agent the catch has not met since the
    /// server's start stands at none of the three, and no writer is made
    /// for it by the read.
    pub fn standing(&self, id: &AgentId) -> Standing {
        let agents = self.inner.agents.lock().expect("the catch's agents");
        let Some(agent) = agents.get(id.as_str()) else {
            return Standing::default();
        };
        let state = agent.state.lock().expect("state");
        Standing {
            linked: state.link.as_ref().is_some_and(|l| !l.is_closed()),
            full: state.is_full(),
            failing: state.failing,
            came_back: state.came_back.is_some(),
        }
    }

    fn agent(&self, id: &AgentId) -> Arc<Agent> {
        let mut agents = self.inner.agents.lock().expect("the catch's agents");
        agents
            .entry(id.as_str().to_owned())
            .or_insert_with(|| {
                let agent = Arc::new(Agent {
                    id: id.clone(),
                    state: Mutex::new(State::default()),
                    wake: Notify::new(),
                });
                tokio::spawn(writer(self.clone(), agent.clone()));
                agent
            })
            .clone()
    }

    /// The agent's state, read from the catalog once.
    async fn loaded(&self, id: &AgentId) -> anyhow::Result<Arc<Agent>> {
        let agent = self.agent(id);
        if agent.state.lock().expect("state").loaded {
            return Ok(agent);
        }
        self.read_fault()?;
        let row = self.inner.store.latest_feed(id).await?;
        let feed = match row {
            None => None,
            Some(row) => {
                // A run past the feed's last line, left by a feed set back,
                // is not yet caught.
                let runs: Vec<RunRow> = self
                    .inner
                    .store
                    .runs_of_feed(&row.feed_id)
                    .await?
                    .into_iter()
                    .filter(|r| r.run_n <= row.last_n)
                    .collect();
                let open = runs
                    .iter()
                    .rev()
                    .find(|r| r.end_reason.is_none() && !r.closed)
                    .cloned();
                let mut segments = Vec::new();
                for r in &runs {
                    segments.push((r.run_n, r.last_n, File::Run(r.run_n)));
                }
                let dropped = runs
                    .iter()
                    .filter(|r| r.dropped.is_some())
                    .map(|r| r.run_n)
                    .collect();
                Some(Feed {
                    feed_id: row.feed_id,
                    instance: row.instance,
                    highest: row.last_n,
                    stored_hash: row.last_hash.clone(),
                    last_hash: Some(row.last_hash.unwrap_or_else(|| ZEROS.to_owned())),
                    stored: row.last_n,
                    on_full: None,
                    mark_stood: false,
                    setting_known: false,
                    span_known: false,
                    run: open,
                    opened_at: row.last_n,
                    segments,
                    dropped,
                })
            }
        };
        let mut state = agent.state.lock().expect("state");
        if !state.loaded {
            state.feed = feed;
            state.loaded = true;
        }
        drop(state);
        Ok(agent)
    }

    /// **The line a new trace connection starts from** (Spec 7.11): the
    /// instance the catch last caught and the highest line it stored of it,
    /// or 1 where it stored none; line 1 of no instance where it holds no
    /// feed.
    pub async fn next(&self, id: &AgentId) -> anyhow::Result<ToClient> {
        let agent = self.loaded(id).await?;
        let state = agent.state.lock().expect("state");
        // **The highest line stored, not the one after it** (Spec 7.11):
        // the service refuses a `taken` above the highest line sent on the
        // connection (contract section 8.5.3), so a new connection carries
        // that line again, the same bytes and no break, and its `taken` can
        // go though the agent writes nothing new. Nothing stored names 1.
        Ok(match &state.feed {
            Some(f) => ToClient::FeedNext {
                instance: Some(f.instance.clone()),
                next: f.stored.max(1),
            },
            None => ToClient::FeedNext {
                instance: None,
                next: 1,
            },
        })
    }

    /// **admin-con met an instance** at its trace connection's opening: the
    /// one the catch carries goes on, from the next line it needs; another
    /// begins a new feed in the next place, the one before closed and
    /// joined to it. `link` is the connection's sender, for what the catch
    /// acknowledges and asks again.
    ///
    /// **An instance that had a feed before the current one begins none**
    /// (#702): the agent's machine was set back to an earlier state, and its
    /// lines differ from the ones caught under the same numbers. The feed the
    /// catch carries stands as it is, the alert and the page say that nothing
    /// is caught, and the next instance that is new goes on behind it.
    pub async fn instance(
        &self,
        id: &AgentId,
        instance: &str,
        link: mpsc::Sender<ToClient>,
    ) -> anyhow::Result<Vec<Out>> {
        let agent = self.loaded(id).await?;
        let same = {
            let mut state = agent.state.lock().expect("state");
            state.link = Some(link);
            // The opening sends what is stored itself.
            state.owed = None;
            match &mut state.feed {
                Some(f) if f.instance == instance => {
                    f.opened_at = f.highest;
                    let stored = (f.stored > 0).then(|| ToClient::FeedStored {
                        instance: f.instance.clone(),
                        n: f.stored,
                    });
                    // The connection's `from` is the next line named, so a
                    // hole is asked again by it.
                    state.hole = None;
                    state.came_back = None;
                    Some(stored)
                }
                _ => None,
            }
        };
        if let Some(stored) = same {
            let path = self.path_at_start(id, &agent).await;
            let stored = stored.into_iter().map(Out::Send);
            return Ok(path.into_iter().map(Out::Path).chain(stored).collect());
        }
        self.read_fault()?;
        if self.inner.store.named_before(id, instance).await? {
            let back = Some(instance.to_owned());
            let mut state = agent.state.lock().expect("state");
            let said = state.came_back == back;
            state.came_back = back;
            drop(state);
            if !said {
                let summary = format!("{CAME_BACK}. The instance is {instance}.");
                tracing::error!("{id}: {summary}");
                self.raise(
                    id,
                    "trace of an earlier state not caught",
                    summary,
                    String::new(),
                );
            }
            return Ok(Vec::new());
        }
        let feed_id = self.inner.store.mint_key("tf").await?;
        let mut state = agent.state.lock().expect("state");
        state.came_back = None;
        state.hole = None;
        state.feed = Some(Feed {
            feed_id: feed_id.clone(),
            instance: instance.to_owned(),
            highest: 0,
            last_hash: Some(ZEROS.to_owned()),
            stored: 0,
            stored_hash: None,
            on_full: None,
            mark_stood: false,
            setting_known: true,
            span_known: true,
            run: None,
            opened_at: 0,
            segments: Vec::new(),
            dropped: HashSet::new(),
        });
        state.queue.push_back(Item::Feed {
            feed_id,
            instance: instance.to_owned(),
        });
        drop(state);
        agent.wake.notify_one();
        Ok(Vec::new())
    }

    /// **The last `turn.path` of the run that stands**, once after a start
    /// (#826): a hold is kept in memory alone, and the feed goes on from the
    /// last line stored, so its record does not come again. A file that cannot
    /// be read is said, and ends nothing.
    async fn path_at_start(&self, id: &AgentId, agent: &Agent) -> Option<TraceEvent> {
        let path = {
            let mut state = agent.state.lock().expect("state");
            if std::mem::replace(&mut state.path_read, true) {
                return None;
            }
            let feed = state.feed.as_ref()?;
            let run = feed.run.as_ref()?;
            run_file(&self.inner.cfg.dir, id.as_str(), &feed.feed_id, run.run_n)
        };
        let read = tokio::task::spawn_blocking(move || last_path(&path)).await;
        match read.map_err(std::io::Error::other).and_then(|read| read) {
            Ok(event) => event,
            Err(e) => {
                tracing::error!("{id}: the run's file was not read for a held turn: {e}");
                None
            }
        }
    }

    /// **A person's drop of a run's trace** (Spec 7.11), its first record
    /// written by the caller: queued to the agent's writer behind every item
    /// before it, so no file being written is removed, and answered once the
    /// writer has taken it. The agent's state is loaded first, so the drop
    /// it marks is the one a line that comes again is compared by. A writer
    /// that has stopped refuses it ([`Stopping`]).
    pub async fn drop_run(
        &self,
        id: &AgentId,
        asked: Dropping,
    ) -> anyhow::Result<oneshot::Receiver<anyhow::Result<DropDone>>> {
        let agent = self.loaded(id).await?;
        let (answer, answered) = oneshot::channel();
        let mut state = agent.state.lock().expect("state");
        if state.stopped {
            return Err(Stopping.into());
        }
        let ask = DropAsk { asked, answer };
        state.queue.push_back(Item::Drop(Box::new(ask)));
        drop(state);
        agent.wake.notify_one();
        Ok(answered)
    }

    /// **The trace connection ended**: the catch no longer has its sender.
    pub fn unlink(&self, id: &AgentId, link: &mpsc::Sender<ToClient>) {
        let agent = self.agent(id);
        let mut state = agent.state.lock().expect("state");
        if state.link.as_ref().is_some_and(|l| l.same_channel(link)) {
            state.link = None;
        }
    }

    fn mark(&self, id: &AgentId, said: &str) {
        self.inner.windows.ensure(id.as_str());
        self.inner.windows.mark(id.as_str(), said);
    }

    fn keep_break(&self, id: &AgentId, state: &mut State, feed_id: &str, b: BreakRow) {
        tracing::warn!("{id}: the trace's feed breaks: {}", b.said);
        self.mark(id, &b.said);
        if state.breaks < BREAKS_QUEUED {
            state.breaks += 1;
            state.queue.push_back(Item::Break(feed_id.to_owned(), b));
            return;
        }
        let one = Unkept {
            count: 1,
            first: b.n,
            kind: b.kind,
            last: b.n,
            tried: false,
        };
        match unkept_of(&mut state.queue, feed_id) {
            Some(unkept) => unkept.add(one),
            None => state.queue.push_back(Item::Unkept(feed_id.to_owned(), one)),
        }
    }

    fn raise(&self, id: &AgentId, subject: &str, summary: String, detail: String) {
        raise(&self.inner.alerts, id, subject, summary, detail);
    }

    /// **A line, whole** (Spec 7.11): kept once by its number, checked
    /// against the chain, held, and queued for its writer; what the listener
    /// does for it is answered.
    pub async fn line(
        &self,
        id: &AgentId,
        instance: &str,
        n: u64,
        bytes: Vec<u8>,
    ) -> anyhow::Result<Vec<Out>> {
        self.take_line(id, instance, n, bytes, true).await
    }

    /// [`Catch::line`], held to the catch's bounds where `bounded`.
    async fn take_line(
        &self,
        id: &AgentId,
        instance: &str,
        n: u64,
        bytes: Vec<u8>,
        bounded: bool,
    ) -> anyhow::Result<Vec<Out>> {
        if n > MAX_N {
            tracing::warn!(
                "{id}: line {n} of instance {instance} is past the catalog's numbers, dropped"
            );
            return Ok(Vec::new());
        }
        let agent = self.loaded(id).await?;
        let value: Option<serde_json::Value> = serde_json::from_slice(&bytes).ok();
        // **A line the catch already holds** is compared byte for byte, with
        // the line in memory or, once it is stored, the one in its file.
        enum Again {
            New,
            Held(Arc<Vec<u8>>),
            Digest(String),
            Filed(RunBytes),
            /// A run's line, by its feed and its `run` line.
            Run(String, u64),
            /// **A line a drop took** (Spec 7.11): its file is gone by its
            /// row, so it is not compared, and never read as one the catch
            /// never held.
            Dropped,
        }
        let again = {
            let state = agent.state.lock().expect("state");
            let Some(f) = state.feed.as_ref().filter(|f| f.instance == instance) else {
                tracing::warn!(
                    "{id}: line {n} of instance {instance}, which the catch does not carry, dropped"
                );
                return Ok(Vec::new());
            };
            if n > f.highest {
                Again::New
            } else if let Some((_, _, held)) = state
                .held
                .iter()
                .find(|(fid, m, _)| *fid == f.feed_id && *m == n)
            {
                Again::Held(held.clone())
            } else if n == f.stored
                && let Some(digest) = &f.stored_hash
            {
                Again::Digest(digest.clone())
            } else {
                let file = f
                    .segments
                    .iter()
                    .rev()
                    .find(|(a, b, _)| *a <= n && n <= *b)
                    .map(|(_, _, file)| *file)
                    .unwrap_or(File::Feed);
                match file {
                    File::Run(r) if f.dropped.contains(&r) => Again::Dropped,
                    File::Run(r) => Again::Run(f.feed_id.clone(), r),
                    // The feed's own file is no run's, and is never packed
                    // (Spec 7.13): it is read where it stands.
                    File::Feed => Again::Filed(RunBytes::from(path_of(
                        &self.inner.cfg.dir,
                        id.as_str(),
                        &f.feed_id,
                        file,
                    ))),
                }
            }
        };
        // **The run's row says where it stands now**: it may be in a pack since
        // the catch read it (Spec 7.13), or dropped. Where the row cannot be
        // read, only its own file can say that the line is the same.
        let again = match again {
            Again::Run(feed_id, r) => {
                let (dir, agent) = (&self.inner.cfg.dir, id.as_str());
                let row = self.inner.store.run_on(id, &feed_id, r).await;
                let loose = RunBytes::loose(dir, agent, &feed_id, r);
                match row {
                    Ok(Some((run, _))) if run.dropped.is_some() => Again::Dropped,
                    Ok(Some((run, _))) => Again::Filed(RunBytes::of(dir, agent, &run)),
                    Ok(None) => Again::Filed(loose),
                    Err(e) => match loose.line(n).await {
                        Ok(Some(held)) => Again::Held(Arc::new(held)),
                        _ => return Err(e.context("the run of a line that came again")),
                    },
                }
            }
            again => again,
        };
        // Whether the line came again with the same bytes: none where the
        // catch never held it.
        let same: Option<Option<bool>> = match again {
            Again::New => None,
            Again::Dropped => {
                tracing::warn!(
                    "{id}: line {n} of instance {instance} came again, and its trace was dropped: not compared, dropped"
                );
                return Ok(Vec::new());
            }
            // Looked up above.
            Again::Run(..) => Some(None),
            Again::Held(held) => Some(Some(held.as_slice() == bytes.as_slice())),
            Again::Digest(digest) => Some(Some(sha256_hex(&bytes) == digest)),
            // A file that is missing and one that cannot be read both count
            // as not holding the line.
            Again::Filed(filed) => {
                Some(filed.line(n).await.ok().flatten().map(|held| held == bytes))
            }
        };
        if let Some(same) = same {
            // **A line below the highest held that no file holds** is one
            // a `gone` or a skip passed: the catch never had it, and keeps
            // nothing of it now.
            if same.is_none() {
                tracing::warn!(
                    "{id}: line {n} of instance {instance} came below the highest held and the catch never held it, dropped"
                );
                return Ok(Vec::new());
            }
            if same == Some(false) {
                let mut state = agent.state.lock().expect("state");
                let feed_id = state
                    .feed
                    .as_ref()
                    .map(|f| f.feed_id.clone())
                    .unwrap_or_default();
                let b = BreakRow {
                    n,
                    kind: "twice",
                    said: format!("line {n} came twice with different bytes"),
                    bytes: Some(bytes.len() as u64),
                    sha256: Some(sha256_hex(&bytes)),
                };
                self.keep_break(id, &mut state, &feed_id, b);
                drop(state);
                agent.wake.notify_one();
            }
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        let mut state = agent.state.lock().expect("state");
        let state = &mut *state;
        let Some(f) = state.feed.as_mut().filter(|f| f.instance == instance) else {
            return Ok(Vec::new());
        };
        // **Nothing is kept past a hole** until its first line arrives: the
        // service still holds every line not acknowledged.
        if let Some(h) = &mut state.hole {
            if n == h.at {
                state.hole = None;
            } else {
                if n > h.at {
                    h.past = Some(h.past.map_or(n, |p| p.min(n)));
                }
                return Ok(out);
            }
        }
        let expected = f.highest + 1;
        if n > expected {
            tracing::warn!(
                "{id}: line {n} came where line {expected} was due, asked again from {expected}"
            );
            state.hole = Some(Hole {
                at: expected,
                why: Why::Skip,
                asked: Some(Instant::now()),
                past: Some(n),
            });
            out.push(Out::Send(ToClient::FeedFrom {
                instance: f.instance.clone(),
                n: expected,
            }));
            return Ok(out);
        }
        // **The catch is bounded**: an agent's catch holding nothing admits
        // one line whatever either bound.
        let len = bytes.len() as u64;
        let total = self.inner.total.load(Ordering::Relaxed);
        let over_agent = state.held_bytes + len > self.inner.cfg.agent_bytes;
        let over_total = total + len > self.inner.cfg.total_bytes;
        if bounded && !state.held.is_empty() && (over_agent || over_total) {
            state.hole = Some(Hole {
                at: n,
                why: Why::Full,
                asked: None,
                past: None,
            });
            let (subject, summary) = if over_agent {
                (
                    "trace catch full",
                    format!(
                        "the trace's catch for this agent is full: {} bytes wait for the trace store; lines arriving are not caught, and the agent's service holds them",
                        state.held_bytes
                    ),
                )
            } else {
                (
                    "trace catch full",
                    format!(
                        "the trace's catch is full across agents: {total} bytes wait for the trace store, {} of them this agent's; its lines arriving are not caught, and the agent's service holds them",
                        state.held_bytes
                    ),
                )
            };
            tracing::error!("{id}: {summary}");
            self.raise(id, subject, summary.clone(), summary);
            return Ok(out);
        }
        let hash = sha256_hex(&bytes);
        let prev = value.as_ref().and_then(|v| text(v, "prev")).unwrap_or("");
        let mut breaks = Vec::new();
        if let Some(last) = &f.last_hash
            && prev != last
        {
            breaks.push(BreakRow {
                n,
                kind: "chain",
                said: format!(
                    "line {n} does not follow line {}: the chain breaks here",
                    n.saturating_sub(1)
                ),
                bytes: None,
                sha256: None,
            });
        }
        let body = body_name(value.as_ref());
        let member = value.as_ref().and_then(|v| v.get(&body));
        let mut file = f.run.as_ref().map_or(File::Feed, |r| File::Run(r.run_n));
        let mut point = None;
        match (body.as_str(), member) {
            ("run", Some(run)) => {
                if let Some(mut open) = f.run.take() {
                    // **A run whose `end` never came**, before the next `run`.
                    let said = format!(
                        "the run whose run line is line {}: the run's `end` was not caught",
                        open.run_n
                    );
                    tracing::warn!("{id}: {said}");
                    self.inner.windows.ensure(id.as_str());
                    self.inner.windows.mark(id.as_str(), &said);
                    open.closed = true;
                    state.queue.push_back(Item::Line {
                        feed_id: f.feed_id.clone(),
                        n: 0,
                        bytes: Arc::new(Vec::new()),
                        file: File::Run(open.run_n),
                        hash: String::new(),
                        body: String::new(),
                        run: Some(Box::new(open)),
                        point: None,
                    });
                }
                f.on_full = text(run, "on_full").map(str::to_owned).or(f.on_full.take());
                f.setting_known |= text(run, "on_full").is_some();
                f.run = Some(RunRow {
                    feed_id: f.feed_id.clone(),
                    run_n: n,
                    buffer: fits(run.get("buffer").and_then(|b| b.as_u64())),
                    on_full: text(run, "on_full")
                        .filter(|s| *s == "hold" || *s == "mark_gap")
                        .map(str::to_owned),
                    started: text(run, "started")
                        .filter(|s| !s.is_empty() && s.len() <= 64)
                        .map(str::to_owned),
                    run_id: None,
                    first_prev: if prev.len() == 64 && prev.bytes().all(|b| b.is_ascii_hexdigit()) {
                        prev.to_ascii_lowercase()
                    } else {
                        ZEROS.to_owned()
                    },
                    last_n: n,
                    end_reason: None,
                    end_hash: None,
                    closed: false,
                    file_bytes: 0,
                    state_lost: None,
                    facts: RunFacts::default(),
                    dropped: None,
                    packed: None,
                });
                file = File::Run(n);
            }
            ("event", Some(event)) => {
                if let Some(run) = &mut f.run
                    && run.run_id.is_none()
                    && text(event, "kind") == Some("load")
                {
                    run.run_id = run_name(event.get("run"));
                }
                if let Some(run) = &mut f.run {
                    point = run.facts.line(n, event).map(Box::new);
                }
                if let Some(run) = &mut f.run
                    && run.state_lost.is_none()
                    && says_state_lost(event)
                {
                    run.state_lost = Some(n);
                }
                out.push(Out::Event(window_event(n, event, n <= f.opened_at)));
            }
            ("gap", Some(gap)) => {
                let lines = gap.get("lines").and_then(|l| l.as_u64()).unwrap_or(0);
                let bytes = gap.get("bytes").and_then(|b| b.as_u64()).unwrap_or(0);
                breaks.push(BreakRow {
                    n,
                    kind: "gap",
                    said: gap_said(f, lines, bytes),
                    bytes: fits(Some(bytes)),
                    sha256: None,
                });
            }
            ("malformed", Some(m)) => {
                let bytes = m.get("bytes").and_then(|b| b.as_u64()).unwrap_or(0);
                // **Only a digest's own shape enters the sentence**: the
                // service's text is otherwise unbounded, and a sentence past
                // the catalog's bound would be refused at every commit.
                let digest = text(m, "sha256")
                    .filter(|d| d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()))
                    .map(str::to_ascii_lowercase);
                let named = digest.as_deref().unwrap_or("not named");
                breaks.push(BreakRow {
                    n,
                    kind: "malformed",
                    said: format!(
                        "line {n} was not carried: the agent's line was {bytes} bytes and not one JSON object, or past the bound; its digest is {named}"
                    ),
                    bytes: fits(Some(bytes)),
                    sha256: digest,
                });
            }
            ("on_full", Some(setting)) => {
                f.on_full = setting.as_str().map(str::to_owned);
                f.mark_stood |= f.on_full.as_deref() == Some("mark_gap");
                f.setting_known = true;
            }
            _ => {}
        }
        // **A kept worker line starts the span a later gap is said by**:
        // the setting in force at it, and every `on_full` after it.
        if matches!(body.as_str(), "run" | "event") {
            f.mark_stood = f.on_full.as_deref() == Some("mark_gap");
            f.span_known = f.setting_known;
        }
        let run = match &mut f.run {
            Some(run) if file == File::Run(run.run_n) => {
                run.last_n = n;
                if body == "end" {
                    run.end_reason = Some(
                        member
                            .and_then(|e| text(e, "reason"))
                            .filter(|r| !r.is_empty() && r.len() <= 64)
                            .unwrap_or("unnamed")
                            .to_owned(),
                    );
                    run.end_hash = Some(hash.clone());
                }
                Some(Box::new(run.clone()))
            }
            _ => None,
        };
        if body == "end" {
            f.run = None;
            out.push(Out::Ended);
        }
        match f.segments.last_mut() {
            Some((_, last, seg)) if *seg == file => *last = n,
            _ => f.segments.push((n, n, file)),
        }
        f.highest = n;
        f.last_hash = Some(hash.clone());
        let feed_id = f.feed_id.clone();
        let bytes = Arc::new(bytes);
        state.held.push_back((feed_id.clone(), n, bytes.clone()));
        state.held_bytes += len;
        self.inner.total.fetch_add(len, Ordering::Relaxed);
        for b in breaks {
            self.keep_break(id, state, &feed_id, b);
        }
        state.queue.push_back(Item::Line {
            feed_id,
            n,
            bytes,
            file,
            hash,
            body,
            run,
            point,
        });
        agent.wake.notify_one();
        Ok(out)
    }

    /// **A `gone`** (Spec 7.11): the lines below `oldest` were taken
    /// already; those the catch does not hold are a break.
    pub async fn gone(&self, id: &AgentId, instance: &str, oldest: u64) -> anyhow::Result<()> {
        if oldest > MAX_N {
            tracing::warn!(
                "{id}: a gone naming line {oldest}, past the catalog's numbers, dropped"
            );
            return Ok(());
        }
        let agent = self.loaded(id).await?;
        let mut state = agent.state.lock().expect("state");
        let state = &mut *state;
        let Some(f) = state.feed.as_mut().filter(|f| f.instance == instance) else {
            return Ok(());
        };
        if oldest <= f.highest + 1 {
            return Ok(());
        }
        let b = BreakRow {
            n: f.highest + 1,
            kind: "gone",
            said: format!(
                "lines {} to {} were reported taken and are not held",
                f.highest + 1,
                oldest - 1
            ),
            bytes: None,
            sha256: None,
        };
        f.highest = oldest - 1;
        f.last_hash = None;
        f.setting_lost();
        let feed_id = f.feed_id.clone();
        if state.hole.as_ref().is_some_and(|h| h.at < oldest) {
            state.hole = None;
        }
        self.keep_break(id, state, &feed_id, b);
        agent.wake.notify_one();
        Ok(())
    }

    /// **An `idle`**: kept for the next join, and where an ask again has
    /// settled with the hole's first line still not sent, the skip stands
    /// as a break and the catch goes on from the first line it dropped.
    pub async fn idle(&self, id: &AgentId, instance: &str, next: u64) -> anyhow::Result<Vec<Out>> {
        if next > MAX_N {
            tracing::warn!("{id}: an idle naming line {next}, past the catalog's numbers, dropped");
            return Ok(Vec::new());
        }
        // Lines are numbered from 1, so an `idle` naming 0 is a defect.
        if next == 0 {
            tracing::warn!("{id}: an idle naming line 0, a defect, dropped");
            return Ok(Vec::new());
        }
        let agent = self.loaded(id).await?;
        let mut out = Vec::new();
        let mut state = agent.state.lock().expect("state");
        let state = &mut *state;
        let Some(f) = state.feed.as_mut().filter(|f| f.instance == instance) else {
            return Ok(out);
        };
        // **One `idle` of a feed waits**: the newer takes the older's place at
        // the queue's end, since the catalog keeps the last one alone.
        state
            .queue
            .retain(|i| !matches!(i, Item::Idle(feed, ..) if *feed == f.feed_id));
        state
            .queue
            .push_back(Item::Idle(f.feed_id.clone(), next, Utc::now()));
        if let Some(h) = state.hole.clone()
            && h.why == Why::Skip
            && h.asked
                .is_some_and(|at| at.elapsed() >= self.inner.ask_settles)
            && next > h.at
        {
            let stop = h.past.unwrap_or(next).max(h.at + 1);
            let said = if stop - 1 == h.at {
                format!(
                    "line {} was skipped: the agent's service did not send it when asked again",
                    h.at
                )
            } else {
                format!(
                    "lines {} to {} were skipped: the agent's service did not send them when asked again",
                    h.at,
                    stop - 1
                )
            };
            let b = BreakRow {
                n: h.at,
                kind: "skipped",
                said,
                bytes: None,
                sha256: None,
            };
            f.highest = stop - 1;
            f.last_hash = None;
            f.setting_lost();
            let feed_id = f.feed_id.clone();
            let instance = f.instance.clone();
            state.hole = h.past.map(|p| Hole {
                at: p,
                why: Why::Skip,
                asked: Some(Instant::now()),
                past: None,
            });
            if let Some(p) = h.past {
                out.push(Out::Send(ToClient::FeedFrom { instance, n: p }));
            }
            self.keep_break(id, state, &feed_id, b);
        }
        agent.wake.notify_one();
        Ok(out)
    }

    /// **A frame not sent, left owed**: a `feed_stored` is kept to send
    /// again, the highest kept; an ask again unmarks its hole.
    fn owe(&self, agent: &Agent, frame: ToClient) {
        let mut state = agent.state.lock().expect("state");
        match frame {
            ToClient::FeedStored { n, .. } => {
                let higher = match &state.owed {
                    Some(ToClient::FeedStored { n: owed, .. }) => n > *owed,
                    _ => true,
                };
                if higher {
                    state.owed = Some(frame);
                }
            }
            ToClient::FeedFrom { n, .. } => {
                if let Some(h) = &mut state.hole
                    && h.at == n
                {
                    h.asked = None;
                }
            }
            _ => {}
        }
    }

    /// **What is owed now**: the `feed_stored` not sent, and the ask again
    /// of a full catch whose room has returned and that nobody asked.
    fn due(&self, agent: &Agent) -> Vec<ToClient> {
        let mut state = agent.state.lock().expect("state");
        let state = &mut *state;
        if state.link.is_none() {
            return Vec::new();
        }
        let mut due: Vec<ToClient> = state.owed.take().into_iter().collect();
        if let Some(f) = &state.feed
            && let Some(h) = &mut state.hole
            && h.why == Why::Full
            && h.asked.is_none()
        {
            let total = self.inner.total.load(Ordering::Relaxed);
            let room = state.held.is_empty()
                || (state.held_bytes < self.inner.cfg.agent_bytes
                    && total < self.inner.cfg.total_bytes);
            if room {
                h.asked = Some(Instant::now());
                due.push(ToClient::FeedFrom {
                    instance: f.instance.clone(),
                    n: h.at,
                });
            }
        }
        due
    }

    /// Whether anything is owed, for the writer's next pass.
    fn owes(&self, agent: &Agent) -> bool {
        let state = agent.state.lock().expect("state");
        state.link.is_some() && (state.owed.is_some() || state.is_full())
    }

    /// **Stored**: the writer committed every line through `n` of
    /// `feed_id`. They leave memory, and where the catch was full and room
    /// has returned, the server asks again from the first line it dropped.
    fn stored(&self, agent: &Agent, feed_id: &str, n: u64, hash: String) -> Vec<ToClient> {
        let mut frames = Vec::new();
        let mut state = agent.state.lock().expect("state");
        let state = &mut *state;
        let mut freed = 0;
        state.held.retain(|(fid, m, bytes)| {
            let keep = !(fid == feed_id && *m <= n);
            if !keep {
                freed += bytes.len() as u64;
            }
            keep
        });
        state.held_bytes -= freed;
        self.inner.total.fetch_sub(freed, Ordering::Relaxed);
        if let Some(f) = state.feed.as_mut().filter(|f| f.feed_id == feed_id) {
            if n >= f.stored {
                f.stored = n;
                f.stored_hash = Some(hash);
            }
            frames.push(ToClient::FeedStored {
                instance: f.instance.clone(),
                n: f.stored,
            });
            let total = self.inner.total.load(Ordering::Relaxed);
            // **Room has returned** where both bounds have it, or where this
            // agent holds nothing, since its empty catch admits a line
            // whatever the total.
            let room = state.held.is_empty()
                || (state.held_bytes < self.inner.cfg.agent_bytes
                    && total < self.inner.cfg.total_bytes);
            if let Some(h) = &mut state.hole
                && h.why == Why::Full
                && h.asked.is_none()
                && room
            {
                h.asked = Some(Instant::now());
                frames.push(ToClient::FeedFrom {
                    instance: f.instance.clone(),
                    n: h.at,
                });
            }
        }
        frames
    }
}

/// A line's number and its bytes.
type Numbered = (u64, Vec<u8>);

/// **One feed's files at the server's start** (Spec 7.11): set back where a
/// lost answer left them cut, each loss said, the lines synced past the
/// catalog found again for the latest feed, what else the catalog does not
/// name set aside, and the rest cut. A fault in the files is answered as an
/// error the caller says as that agent's loss.
#[allow(clippy::too_many_arguments)]
async fn recover_feed(
    store: &Store,
    cfg: &Config,
    alerts: &Alerts,
    mut feed: crate::store::catch::FeedRow,
    runs: Vec<RunRow>,
    is_latest: bool,
    lost: &mut Vec<(String, String, BreakRow)>,
    odd: &mut Vec<(String, String)>,
) -> anyhow::Result<Option<(crate::store::catch::FeedRow, Vec<Numbered>)>> {
    let dir = folder(&cfg.dir, &feed.agent_id, &feed.feed_id);
    // **A dropped run's file is gone by its row** (Spec 7.11): it is not
    // kept, read or said lost, and one a drop left is removed below,
    // unread, as no row names it.
    let dropped: HashSet<PathBuf> = runs
        .iter()
        .filter(|r| r.dropped.is_some())
        .map(|r| path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, File::Run(r.run_n)))
        .collect();
    // **A packed run needs no loose file** (Spec 7.13): one that stands is
    // the packing's to remove, and is neither cut nor read here.
    let packed: HashMap<PathBuf, u64> = runs
        .iter()
        .filter(|r| r.packed.is_some())
        .map(|r| {
            let path = path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, File::Run(r.run_n));
            (path, r.file_bytes)
        })
        .collect();
    let mut keep: HashMap<PathBuf, u64> = runs
        .iter()
        .filter(|r| is_loose(r))
        .map(|r| {
            (
                path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, File::Run(r.run_n)),
                r.file_bytes,
            )
        })
        .collect();
    keep.insert(
        path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, File::Feed),
        feed.feed_bytes,
    );
    // The first line a file names: its run's `run` line, or 1.
    let (agent_id, feed_id) = (feed.agent_id.clone(), feed.feed_id.clone());
    let first_of = |path: &Path| -> u64 {
        runs.iter()
            .find(|r| path_of(&cfg.dir, &agent_id, &feed_id, File::Run(r.run_n)) == path)
            .map_or(1, |r| r.run_n)
    };
    // A file's length, 0 where it is gone, none where it cannot be read.
    let held_of = |path: &Path| match std::fs::metadata(path) {
        Ok(m) => Some(m.len()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(0),
        Err(_) => None,
    };
    let short = keep
        .iter()
        .any(|(path, len)| held_of(path).is_none_or(|held| held < *len));
    // **A file shorter than its row in the agent's latest feed is
    // set back, not lost** (Spec 7.11), where no file holds the
    // catalog's last line: a commit whose answer was lost left the
    // files cut back and the catalog ahead of them. Nothing past what
    // the files hold was acknowledged, so the service holds it, and
    // `feed_next` naming the line the files hold carries it again.
    let mut rewound = false;
    if is_latest && short {
        let mut tails = HashMap::new();
        for (path, len) in &keep {
            let tail = last_whole_line(path, *len).map_err(|e| match e.downcast::<Damaged>() {
                Ok(d) => anyhow::Error::from(Damaged {
                    n: first_of(path),
                    ..d
                }),
                Err(e) => e,
            })?;
            tails.insert(path.clone(), tail);
        }
        // **The highest line held**: a file's last whole line, or the last
        // line a drop took, a dropped run's end or the last line of one that
        // went with its pack, its hash kept on its row (Spec 7.11), or the
        // last of a packed run, kept the same way (Spec 7.13). A drop takes
        // only lines stored and taken, so no `from` asks for them, and the
        // feed is never set back below one. The latest feed is never closed,
        // so its own file is never dropped.
        let filed = tails
            .values()
            .flatten()
            .max_by_key(|(n, ..)| *n)
            .map(|(n, bytes, _)| {
                let value = serde_json::from_slice::<serde_json::Value>(bytes).ok();
                (*n, sha256_hex(bytes), body_name(value.as_ref()))
            });
        let took = runs
            .iter()
            .filter_map(|r| {
                let drop = r.dropped.as_ref()?;
                let body = r.end_hash.as_ref().map_or("line", |_| "end");
                let hash = r.end_hash.clone().or(drop.last_hash.clone())?;
                Some((r.last_n, hash, body.to_owned()))
            })
            .max_by_key(|(n, ..)| *n);
        let in_pack = runs
            .iter()
            .filter_map(|r| {
                let body = r.end_reason.as_ref().map_or("line", |_| "end");
                let packed = r.packed.as_ref().filter(|_| r.file_bytes > 0)?;
                Some((r.last_n, packed.last_hash.clone(), body.to_owned()))
            })
            .max_by_key(|(n, ..)| *n);
        let top = [filed, took, in_pack]
            .into_iter()
            .flatten()
            .max_by_key(|(n, ..)| *n);
        let to = top.as_ref().map_or(0, |(n, ..)| *n);
        // **Only lines past R are missing** (Spec 7.11), the shape a lost
        // answer leaves: a file whose row ends at or below R is whole, and
        // one whose row ends past R holds every line of its own through R.
        // Anything else lost an acknowledged line, which no `from` asks for,
        // and is a loss, said for each short file.
        let tail_of = |path: &Path| tails.get(path).and_then(|t| t.as_ref()).map(|(n, ..)| *n);
        let only_past = runs.iter().filter(|r| is_loose(r)).all(|run| {
            let path = path_of(
                &cfg.dir,
                &feed.agent_id,
                &feed.feed_id,
                File::Run(run.run_n),
            );
            held_of(&path).is_some_and(|held| held >= run.file_bytes)
                || run.run_n > to
                || (run.last_n > to && tail_of(&path) == Some(to))
        }) && {
            // The feed's own file holds the lines outside every run: the
            // last of them at or below R is held.
            let path = path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, File::Feed);
            held_of(&path).is_some_and(|held| held >= feed.feed_bytes)
                || last_outside_runs(&runs, to)
                    .is_none_or(|m| tail_of(&path).is_some_and(|l| l >= m))
        };
        if to < feed.last_n && only_past {
            let last = top.clone();
            let length = |path: &Path| {
                tails
                    .get(path)
                    .and_then(|t| t.as_ref())
                    .map_or(0, |(_, _, cut)| *cut)
            };
            let feed_bytes = length(&path_of(
                &cfg.dir,
                &feed.agent_id,
                &feed.feed_id,
                File::Feed,
            ));
            let mut rows = Vec::new();
            for run in runs.iter().filter(|r| is_loose(r)) {
                let path = path_of(
                    &cfg.dir,
                    &feed.agent_id,
                    &feed.feed_id,
                    File::Run(run.run_n),
                );
                let mut row = run.clone();
                row.file_bytes = length(&path);
                match tails.get(&path).and_then(|t| t.as_ref()) {
                    Some((n, ..)) if run.run_n <= to => {
                        // **Open again**, whether its `end` or the next
                        // `run` line had closed it: its lines come again.
                        if run.last_n > *n {
                            row.last_n = *n;
                            row.end_reason = None;
                            row.end_hash = None;
                            row.closed = false;
                        }
                    }
                    // A run that starts past the line the files
                    // hold: its row stands, read as not yet caught
                    // until its `run` line comes again.
                    _ => {
                        row.last_n = run.run_n;
                        row.end_reason = None;
                        row.end_hash = None;
                        row.closed = false;
                        row.file_bytes = 0;
                    }
                }
                if row != *run {
                    rows.push(row);
                }
            }
            store
                .rewind_feed(&feed.feed_id, last.clone(), feed_bytes, &rows)
                .await?;
            tracing::warn!(
                "{}: feed {} names line {} and its files hold through line {to}: set back to line {to}, the agent's service carrying the rest again",
                feed.agent_id,
                feed.feed_id,
                feed.last_n
            );
            for (path, len) in keep.iter_mut() {
                *len = length(path);
            }
            feed.last_n = to;
            feed.last_hash = last.map(|(_, hash, _)| hash);
            feed.feed_bytes = feed_bytes;
            rewound = true;
        }
    }
    // Each file the catalog names, held shorter than its row or not
    // at all: the bytes past what it holds are lost.
    // In the order of their lines, so the breaks are said in it.
    let mut named: Vec<(&PathBuf, &u64)> = keep.iter().filter(|_| !rewound).collect();
    named.sort_by_key(|(path, _)| (first_of(path), path.to_path_buf()));
    for (path, len) in named {
        let held = held_of(path);
        if held.is_none_or(|held| held < *len) {
            let name = path
                .file_name()
                .map_or_else(String::new, |f| f.to_string_lossy().into_owned());
            // **A file that cannot be read is said so**, never as holding
            // no bytes.
            let said = match held {
                Some(held) => format!(
                    "the trace store's {name} of feed {} holds {held} bytes where {len} were stored: what it held past them is lost",
                    feed.feed_id
                ),
                None => format!(
                    "the trace store's {name} of feed {} could not be read at the server's start: what it held is lost",
                    feed.feed_id
                ),
            };
            lost.push((
                feed.agent_id.clone(),
                feed.feed_id.clone(),
                BreakRow {
                    n: first_of(path),
                    kind: "lost",
                    said,
                    bytes: held.map(|held| len - held),
                    sha256: None,
                },
            ));
        }
    }
    // The files that hold bytes past what the catalog names.
    let mut past: Vec<Past> = Vec::new();
    let mut removed = false;
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        // **What a start set aside is passed over** (Spec 7.11): the server
        // neither reads it nor removes it.
        if entry.file_name() == ASIDE && entry.file_type()?.is_dir() {
            continue;
        }
        // The copy of an earlier start is read apart, below.
        if entry.file_name() == AGAIN || entry.file_name() == AGAIN_PART {
            continue;
        }
        // **A dropped run's file a drop left is removed unread**, and one
        // that cannot be removed is logged and left, never a loss: nothing
        // of it is lost, and the next start tries again.
        if dropped.contains(&path) {
            match std::fs::remove_file(&path) {
                Ok(()) => {
                    removed = true;
                    tracing::warn!(
                        "{}: {} is a dropped run's file a drop left, removed unread",
                        feed.agent_id,
                        path.display()
                    );
                }
                Err(e) => tracing::error!(
                    "{}: {} is a dropped run's file a drop left, and it could not be removed ({e}): left unread, and the next start tries again",
                    feed.agent_id,
                    path.display()
                ),
            }
            continue;
        }
        let len = keep.get(&path).copied();
        let held = std::fs::metadata(&path)?.len();
        if let Some(packed) = packed.get(&path) {
            if held != *packed {
                odd.push((
                    feed.agent_id.clone(),
                    format!(
                        "{} of feed {} is in a pack, and the loose file beside it holds {held} bytes where the packed copy holds {packed}: it is kept, and nothing reads it",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        feed.feed_id
                    ),
                ));
            }
            continue;
        }
        if len.is_some_and(|len| held <= len) {
            continue;
        }
        let mut tail = Vec::new();
        if is_latest {
            // Only what lies past the catalog's length is read.
            use std::io::{Read, Seek};
            let mut file = std::fs::File::open(&path)?;
            file.seek(std::io::SeekFrom::Start(len.unwrap_or(0)))?;
            file.read_to_end(&mut tail)?;
        }
        past.push(Past {
            path,
            len,
            held,
            tail,
            aside: false,
            needed: false,
        });
    }
    // **The copy an earlier start left** (Spec 7.11): it holds the lines of
    // files that are cut already, so its lines are taken like theirs.
    let copy = dir.join(AGAIN);
    let copied = match std::fs::read(&copy) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        read => Some(read),
    };
    let copy_tail = match &copied {
        Some(Ok(bytes)) => bytes.as_slice(),
        _ => &[],
    };
    // **What is taken again is decided over all the feed's files together**,
    // before anything is cut.
    let lines = if is_latest {
        let tails = past.iter().map(|f| f.tail.as_slice());
        continuing(&feed, tails.chain([copy_tail]))
    } else {
        Vec::new()
    };
    let taken: HashSet<&[u8]> = lines.iter().map(|(_, bytes)| bytes.as_slice()).collect();
    let own = path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, File::Feed);
    for file in &mut past {
        // **A closed feed's own file a drop or a close left** is that drop's
        // leftover: a person asked for it, and it is cut unread.
        if feed.own_dropped.is_some() && file.path == own {
            continue;
        }
        file.aside = if is_latest {
            !all_taken(&file.tail, &taken)
        } else {
            holds_a_line(&file.path, file.len.unwrap_or(0))?
        };
    }
    // **All that is set aside stands aside before anything is cut or
    // removed**, the copies first, so a copy that fails moves no file.
    let id: AgentId = feed
        .agent_id
        .parse()
        .map_err(|_| anyhow::anyhow!("a catalog row names agent {}", feed.agent_id))?;
    // **A file whose lines only the new copy will hold is copied aside and
    // stands until that copy does**, though no row names it: moved first, its
    // lines would be read by no later start where the copy cannot be written.
    let stands: HashSet<&[u8]> = copy_tail.split(|b| *b == b'\n').collect();
    for file in &mut past {
        file.needed = file
            .tail
            .split(|b| *b == b'\n')
            .any(|l| taken.contains(l) && !stands.contains(l));
    }
    let mut aside: Vec<(&Path, Option<u64>)> = past
        .iter()
        .filter(|f| f.aside)
        .map(|f| (f.path.as_path(), f.len.or(f.needed.then_some(0))))
        .collect();
    // **A copy that cannot be read is moved aside, and one that holds a line
    // held nowhere else and not taken again is copied there**, since it still
    // holds the others until the new copy stands.
    match &copied {
        Some(Err(e)) => {
            tracing::error!(
                "{}: {} could not be read: {e}",
                feed.agent_id,
                copy.display()
            );
            aside.push((&copy, None));
        }
        // Where that cannot be told, it is set aside.
        Some(Ok(bytes)) => {
            let path = |file| path_of(&cfg.dir, &feed.agent_id, &feed.feed_id, file);
            if only_in_the_copy(bytes, &taken, &feed, &runs, &keep, path).unwrap_or(true) {
                aside.push((&copy, Some(0)));
            }
        }
        None => {}
    }
    aside.sort_by_key(|(path, len)| (len.is_none(), *path));
    keep_aside(alerts, &id, &feed.feed_id, &dir, &aside, is_latest)?;
    // **The lines taken again stand in one copy before their files are cut**
    // (Spec 7.11; issue #643), written over an earlier start's only as a
    // whole. Where it cannot be written, nothing is cut. **An earlier copy
    // that holds them all stays**, so a full drive stops no start that needs
    // no new one.
    let stands = lines.iter().all(|(_, l)| stands.contains(l.as_slice()));
    if lines.is_empty() {
        for path in [copy, dir.join(AGAIN_PART)] {
            match std::fs::remove_file(&path) {
                Ok(()) => removed = true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => tracing::error!(
                    "{}: {} is needed no more and could not be removed: {e}",
                    feed.agent_id,
                    path.display()
                ),
            }
        }
    } else {
        let kept = match stands {
            // Its own start may have ended before the rename was synced.
            true => std::fs::File::open(&dir).and_then(|d| d.sync_all()),
            false => keep_again(&dir, &lines).await,
        };
        kept.context("copying the lines to be taken again")?;
    }
    dies_at("copy").await;
    // **A file that cannot be cut or removed is left as it is**, never the
    // feed's fault: the lines read for the writer would go with it, and other
    // files are cut by then. The writer's first write, or the next start,
    // meets what is left.
    for file in &past {
        let done = match file.len {
            Some(len) => {
                tracing::warn!(
                    "{}: {} holds {} bytes past its catalog row, cut back to {len}",
                    feed.agent_id,
                    file.path.display(),
                    file.held - len
                );
                std::fs::OpenOptions::new()
                    .write(true)
                    .open(&file.path)
                    .and_then(|f| f.set_len(len).and_then(|()| f.sync_all()))
            }
            // Moved aside already.
            None if file.aside && !file.needed => Ok(()),
            None => {
                tracing::warn!(
                    "{}: {} is named by no catalog row, removed",
                    feed.agent_id,
                    file.path.display()
                );
                removed = true;
                std::fs::remove_file(&file.path)
            }
        };
        if let Err(e) = done {
            tracing::error!(
                "{}: {} could not be cut back at the server's start and is left: {e}",
                feed.agent_id,
                file.path.display()
            );
        }
    }
    dies_at("cut").await;
    // **A removal is synced into the feed's folder**, so a file removed at
    // the start does not stand again after a crash.
    if removed && let Err(e) = std::fs::File::open(&dir).and_then(|d| d.sync_all()) {
        tracing::error!(
            "{}: the folder of feed {} could not be synced after a removal at the start: {e}",
            feed.agent_id,
            feed.feed_id
        );
    }
    Ok((!lines.is_empty()).then_some((feed, lines)))
}

/// A file of a feed that holds bytes past what the catalog names: the length
/// its row names, none where no row names it, its own length, those bytes for
/// the latest feed, whether they are set aside, and whether they hold a line
/// taken again that no copy of an earlier start holds.
struct Past {
    path: PathBuf,
    len: Option<u64>,
    held: u64,
    tail: Vec<u8>,
    aside: bool,
    needed: bool,
}

/// **The lines of the latest feed's files that continue the catalog**, over
/// all of them together (`tails`, what each holds past it): the next number,
/// its `prev` the hash of the line before.
fn continuing<'a>(
    feed: &crate::store::catch::FeedRow,
    tails: impl Iterator<Item = &'a [u8]>,
) -> Vec<Numbered> {
    let mut held: BTreeMap<u64, Vec<Vec<u8>>> = BTreeMap::new();
    for (n, bytes) in tails.flat_map(whole_lines) {
        held.entry(n).or_default().push(bytes);
    }
    let mut n = feed.last_n;
    let mut last = feed.last_hash.clone().unwrap_or_else(|| ZEROS.to_owned());
    let mut out = Vec::new();
    while let Some(bytes) = held.remove(&(n + 1)).and_then(|same| {
        same.into_iter().find(|bytes| {
            serde_json::from_slice::<serde_json::Value>(bytes)
                .ok()
                .is_some_and(|v| text(&v, "prev") == Some(last.as_str()))
        })
    }) {
        n += 1;
        last = sha256_hex(&bytes);
        out.push((n, bytes));
    }
    out
}

/// Whether every whole line of `tail` is one of `taken`. A part with no
/// newline after it is no line.
fn all_taken(tail: &[u8], taken: &HashSet<&[u8]>) -> bool {
    tail.iter().rposition(|b| *b == b'\n').is_none_or(|last| {
        tail[..last]
            .split(|b| *b == b'\n')
            .all(|l| taken.contains(l))
    })
}

/// **The whole lines of a copy left by an earlier start that are held nowhere
/// else** (Spec 7.11): not `taken` again, and not among the bytes that the
/// catalog names of the file they belong to (`keep`, each file's length). A
/// number below the catalog's last proves nothing, since a `gone` or a skip
/// passes a line that was never stored. A dropped run's lines, a dropped own
/// file's and a packed run's are that drop's and that pack's.
fn only_in_the_copy(
    copy: &[u8],
    taken: &HashSet<&[u8]>,
    feed: &crate::store::catch::FeedRow,
    runs: &[RunRow],
    keep: &HashMap<PathBuf, u64>,
    path_of: impl Fn(File) -> PathBuf,
) -> std::io::Result<bool> {
    use std::io::{BufRead, BufReader, Read};
    let Some(last) = copy.iter().rposition(|b| *b == b'\n') else {
        return Ok(false);
    };
    let mut of: HashMap<PathBuf, HashSet<&[u8]>> = HashMap::new();
    for line in copy[..last].split(|b| *b == b'\n') {
        if taken.contains(line) {
            continue;
        }
        let read = serde_json::from_slice::<serde_json::Value>(line).ok();
        let Some(n) = read.and_then(|v| v.get("n")?.as_u64()) else {
            return Ok(true);
        };
        let run = runs.iter().find(|r| (r.run_n..=r.last_n).contains(&n));
        if run.map_or(feed.own_dropped.is_some(), |r| !is_loose(r)) {
            continue;
        }
        let file = run.map_or(File::Feed, |r| File::Run(r.run_n));
        of.entry(path_of(file)).or_default().insert(line);
    }
    for (path, mut lines) in of {
        let len = keep.get(&path).copied().unwrap_or(0);
        let mut held = BufReader::new(std::fs::File::open(&path)?.take(len));
        let mut line = Vec::new();
        while !lines.is_empty() && held.read_until(b'\n', &mut line)? > 0 {
            if line.last() == Some(&b'\n') {
                lines.remove(&line[..line.len() - 1]);
            }
            line.clear();
        }
        if !lines.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// **One copy of `lines` in the feed's folder `dir`** (Spec 7.11): written
/// under a second name, synced and renamed over an earlier one, so a whole
/// copy stands at every moment.
async fn keep_again(dir: &Path, lines: &[Numbered]) -> std::io::Result<()> {
    use std::io::Write;
    let part = dir.join(AGAIN_PART);
    let f = std::fs::File::create(&part)?;
    dies_at("part").await;
    let written = (|| {
        let mut out = std::io::BufWriter::new(&f);
        for (_, bytes) in lines {
            out.write_all(bytes)?;
            out.write_all(b"\n")?;
        }
        out.flush()?;
        drop(out);
        f.sync_all()
    })();
    if let Err(e) = written {
        // A full drive gets its room back.
        let _ = std::fs::remove_file(&part);
        return Err(e);
    }
    std::fs::rename(&part, dir.join(AGAIN))?;
    std::fs::File::open(dir)?.sync_all()
}

#[cfg(test)]
thread_local! {
    /// The point where a test's start goes no further, as one that is killed
    /// there; emptied as the start reaches it.
    pub(crate) static DIE_AT: std::cell::Cell<Option<&'static str>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
async fn dies_at(point: &str) {
    if DIE_AT.with(|d| d.get()) == Some(point) {
        DIE_AT.with(|d| d.set(None));
        std::future::pending::<()>().await;
    }
}

#[cfg(not(test))]
async fn dies_at(_: &str) {}

/// Whether the file holds a whole line past its first `from` bytes.
fn holds_a_line(path: &Path, from: u64) -> std::io::Result<bool> {
    use std::io::{Read, Seek};
    let mut file = std::fs::File::open(path)?;
    file.seek(std::io::SeekFrom::Start(from))?;
    let mut chunk = vec![0; 64 * 1024];
    loop {
        match file.read(&mut chunk)? {
            0 => return Ok(false),
            read if chunk[..read].contains(&b'\n') => return Ok(true),
            _ => {}
        }
    }
}

/// The last `turn.path` in the last [`PATH_TAIL`] bytes of a run's file.
fn last_path(path: &Path) -> std::io::Result<Option<TraceEvent>> {
    use std::io::{Read, Seek};
    let mut file = std::fs::File::open(path)?;
    let from = file.metadata()?.len().saturating_sub(PATH_TAIL);
    file.seek(std::io::SeekFrom::Start(from))?;
    let mut tail = Vec::new();
    file.take(PATH_TAIL).read_to_end(&mut tail)?;
    // A first line that is cut is no JSON, and is passed over.
    Ok(tail.split(|b| *b == b'\n').rev().find_map(|line| {
        let line: serde_json::Value = serde_json::from_slice(line).ok()?;
        let event = line.get("event")?;
        let n = line.get("n")?.as_u64()?;
        (text(event, "kind") == Some("turn.path")).then(|| window_event(n, event, true))
    }))
}

/// The most set-aside files an alert names; the log names each.
const ASIDE_NAMED: usize = 5;

/// **The bytes of `files` past what the catalog names, set aside and said**
/// (Spec 7.11): stored in the feed's folder `aside`, then said by one alert.
/// Each file comes with the length that it is copied from, none where it is
/// moved whole.
/// Where one fails the rest are left, and what stands aside is still said.
/// `taken` where some of the lines may be taken again, as in the latest feed.
fn keep_aside(
    alerts: &Alerts,
    id: &AgentId,
    feed_id: &str,
    folder: &Path,
    files: &[(&Path, Option<u64>)],
    taken: bool,
) -> std::io::Result<()> {
    let mut names = Vec::new();
    let mut bytes = 0;
    let mut kept = Ok(());
    for (path, from) in files {
        let held = std::fs::metadata(path).map(|m| m.len().saturating_sub(from.unwrap_or(0)));
        match held.and_then(|held| Ok((held, set_aside(folder, path, *from)?))) {
            Ok((held, name)) => {
                tracing::error!("{id}: {held} bytes of feed {feed_id} set aside as {name}");
                bytes += held;
                names.push(name);
            }
            Err(e) => {
                kept = Err(e);
                break;
            }
        }
    }
    if names.is_empty() {
        return kept;
    }
    // Both folders: the new names', and the one a move took a file from.
    let synced = std::fs::File::open(folder.join(ASIDE))
        .and_then(|f| f.sync_all())
        .and_then(|()| std::fs::File::open(folder)?.sync_all());
    let shown = if taken {
        "the lines there that the catch does not take again"
    } else {
        "these lines"
    };
    let more = match names.len().saturating_sub(ASIDE_NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    names.truncate(ASIDE_NAMED);
    let said = format!(
        "the trace store set {bytes} bytes of feed {feed_id} aside, in the folder {ASIDE} of that feed's folder: {}{more}. The catalog does not name them. Nothing was deleted, and no page shows {shown}. A database restored from an older copy is the usual cause",
        names.join(", ")
    );
    tracing::error!("{id}: {said}");
    let subject = format!("trace store set lines aside: {feed_id}");
    raise(alerts, id, &subject, said.clone(), said);
    kept.and(synced)
}

/// **Set aside** (Spec 7.11): into the folder `aside` of the feed's `folder`,
/// as `<file's name>.<Unix seconds>`, over no file that stands. A file the
/// catalog names, and one whose lines are still needed where they stand, is
/// copied from `from` on and the copy synced, for the caller to cut or remove;
/// another is synced and renamed whole. **A copy of the same
/// bytes that stands already is synced and taken as the copy**, so a cut that fails at
/// every start makes one copy and not one at each. The caller syncs the
/// folders. The name it took is answered.
fn set_aside(folder: &Path, path: &Path, from: Option<u64>) -> std::io::Result<String> {
    use std::io::{ErrorKind, Seek};
    let aside = folder.join(ASIDE);
    match std::fs::create_dir(&aside) {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
        _ => {}
    }
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    if let Some(from) = from {
        for entry in std::fs::read_dir(&aside)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.rsplit_once('.').is_some_and(|(of, _)| of == file)
                // One that cannot be read is not the same.
                && same_bytes(path, from, &entry.path()).unwrap_or(false)
            {
                // Its own start may have ended before it was synced.
                std::fs::File::open(entry.path())?.sync_all()?;
                return Ok(name);
            }
        }
    }
    let mut at = Utc::now().timestamp();
    let (name, to) = loop {
        let name = format!("{file}.{at}");
        let to = aside.join(&name);
        match std::fs::symlink_metadata(&to) {
            Ok(_) => at += 1,
            Err(e) if e.kind() == ErrorKind::NotFound => break (name, to),
            Err(e) => return Err(e),
        }
    };
    let Some(from) = from else {
        // A rename needs no right to read.
        if let Ok(held) = std::fs::File::open(path) {
            held.sync_all()?;
        }
        std::fs::rename(path, &to)?;
        return Ok(name);
    };
    let mut held = std::fs::File::open(path)?;
    held.seek(std::io::SeekFrom::Start(from))?;
    let mut copy = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&to)?;
    if let Err(e) = std::io::copy(&mut held, &mut copy).and_then(|_| copy.sync_all()) {
        // Part of a copy, whose source stands whole.
        let _ = std::fs::remove_file(&to);
        return Err(e);
    }
    Ok(name)
}

/// Whether `copy` holds exactly what `path` holds past its first `from` bytes.
fn same_bytes(path: &Path, from: u64, copy: &Path) -> std::io::Result<bool> {
    use std::io::{BufRead, BufReader, Seek};
    let (mut a, b) = (std::fs::File::open(path)?, std::fs::File::open(copy)?);
    if a.metadata()?.len().saturating_sub(from) != b.metadata()?.len() {
        return Ok(false);
    }
    a.seek(std::io::SeekFrom::Start(from))?;
    let (mut a, mut b) = (BufReader::new(a), BufReader::new(b));
    loop {
        let (x, y) = (a.fill_buf()?, b.fill_buf()?);
        let n = x.len().min(y.len());
        if n == 0 {
            return Ok(x.len() == y.len());
        }
        if x[..n] != y[..n] {
            return Ok(false);
        }
        a.consume(n);
        b.consume(n);
    }
}

/// **The folders of an agent's feeds that the catalog does not name** (Spec
/// 7.11), those that hold anything: each agent's folder's name and its feeds'.
fn unnamed_folders(
    dir: &Path,
    named: &HashSet<String>,
) -> std::io::Result<BTreeMap<String, Vec<String>>> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for agent in std::fs::read_dir(dir)? {
        let agent = agent?;
        let agent_id = agent.file_name().to_string_lossy().into_owned();
        if !crate::store::identity::is_agent_id(&agent_id) || !agent.file_type()?.is_dir() {
            continue;
        }
        for feed in std::fs::read_dir(agent.path())? {
            let feed = feed?;
            let feed_id = feed.file_name().to_string_lossy().into_owned();
            if is_feed_id(&feed_id)
                && !named.contains(&feed_id)
                && feed.file_type()?.is_dir()
                && std::fs::read_dir(feed.path())?.next().is_some()
            {
                found.entry(agent_id.clone()).or_default().push(feed_id);
            }
        }
    }
    for feeds in found.values_mut() {
        feeds.sort();
    }
    Ok(found)
}

/// **A `data_at_risk` alert of the catch's**, the server's own.
fn raise(alerts: &Alerts, id: &AgentId, subject: &str, summary: String, detail: String) {
    alerts.raise(Failure {
        raise: Raise {
            agent: id.clone(),
            kind: AlertKind::DataAtRisk,
            subject: subject.to_owned(),
            summary,
            detail,
            first: None,
            options: Vec::new(),
            run: None,
            source: "server",
            once: false,
        },
        plane: "admin",
        principal: "server".to_owned(),
        outcome: "failed",
        reason: serde_json::json!({ "trace": subject }),
        once_granted: false,
    });
}

/// **Whether the run's lines stand in its own file**, neither dropped nor in a
/// pack.
fn is_loose(run: &RunRow) -> bool {
    run.dropped.is_none() && run.packed.is_none()
}

/// The highest number at or below `to` outside every run's lines, the
/// feed's own file's last at or below it; none where every number is a
/// run's.
fn last_outside_runs(runs: &[RunRow], to: u64) -> Option<u64> {
    let mut m = to;
    while m > 0 {
        match runs.iter().find(|r| r.run_n <= m && m <= r.last_n) {
            Some(r) => m = r.run_n - 1,
            None => return Some(m),
        }
    }
    None
}

/// **A file that does not end with a line of the feed**: its name, and
/// the first line it names.
#[derive(Debug)]
struct Damaged {
    name: String,
    n: u64,
}

impl std::fmt::Display for Damaged {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} does not end with a line of the feed", self.name)
    }
}

impl std::error::Error for Damaged {}

/// **A fault in a feed's files at the start, said as a break**: what the
/// files hold past the catalog's last line is not read, and stands until the
/// next start or the next write sets it aside.
fn fault_break(feed_id: &str, e: &anyhow::Error) -> BreakRow {
    match e.downcast_ref::<Damaged>() {
        Some(d) => BreakRow {
            n: d.n,
            kind: "lost",
            said: format!(
                "the trace store's {} of feed {feed_id} does not end with a line the catch wrote: it was not read at the server's start. Nothing of it was deleted, and no page shows what it holds past its last line stored",
                d.name
            ),
            bytes: None,
            sha256: None,
        },
        None => {
            let kind = e
                .downcast_ref::<std::io::Error>()
                .map_or_else(|| "an error".to_owned(), |e| e.kind().to_string());
            BreakRow {
                n: 1,
                kind: "lost",
                said: format!(
                    "the trace store's files of feed {feed_id} could not be read or set aside at the server's start ({kind}). Nothing of them was deleted, and no page shows what they hold past the catalog's last line"
                ),
                bytes: None,
                sha256: None,
            }
        }
    }
}

/// **A line's body, as the catalog names it**: its first member past `n`
/// and `prev`, `unparsed` where it is not an object.
fn body_name(value: Option<&serde_json::Value>) -> String {
    let body = value
        .and_then(|v| v.as_object())
        .and_then(|o| o.keys().find(|k| *k != "n" && *k != "prev").cloned())
        .unwrap_or_else(|| "unparsed".to_owned());
    // **A body's name the catalog cannot hold** is kept as `unnamed`: the
    // line is still written whole, and its own bytes keep the name.
    if body.is_empty() || body.len() > BODY_NAME {
        "unnamed".to_owned()
    } else {
        body
    }
}

/// **A file's last whole line within its first `end` bytes**: its number,
/// its bytes and the length that ends with it; none where those bytes hold
/// no whole line. Read backwards from `end`, so what is held in memory is
/// the last line, never the file. A last line that is not one of the
/// feed's is an error: the file is not what the catch wrote.
fn last_whole_line(path: &Path, end: u64) -> anyhow::Result<Option<(u64, Vec<u8>, u64)>> {
    use std::io::{Read, Seek};
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let end = end.min(file.metadata()?.len());
    const CHUNK: u64 = 64 * 1024;
    // The bytes from `at` to `end`, read backwards until they hold the
    // newline before the last line, or reach the start.
    let mut tail: Vec<u8> = Vec::new();
    let mut at = end;
    loop {
        let cut = tail.iter().rposition(|b| *b == b'\n');
        let enough = cut.is_some_and(|c| tail[..c].contains(&b'\n'));
        if enough || at == 0 {
            let Some(cut) = cut else {
                return Ok(None);
            };
            let start = tail[..cut]
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |p| p + 1);
            let line = tail[start..cut].to_vec();
            let n = serde_json::from_slice::<serde_json::Value>(&line)
                .ok()
                .and_then(|v| v.get("n")?.as_u64())
                .ok_or_else(|| Damaged {
                    name: path
                        .file_name()
                        .map_or_else(String::new, |f| f.to_string_lossy().into_owned()),
                    n: 0,
                })?;
            return Ok(Some((n, line, at + cut as u64 + 1)));
        }
        let from = at.saturating_sub(CHUNK);
        let mut chunk = vec![0; (at - from) as usize];
        file.seek(std::io::SeekFrom::Start(from))?;
        file.read_exact(&mut chunk)?;
        chunk.extend_from_slice(&tail);
        tail = chunk;
        at = from;
    }
}

/// **The whole lines of `bytes`**, each ended by a newline, by their
/// number; a part with no newline after it is left out.
fn whole_lines(bytes: &[u8]) -> Vec<Numbered> {
    let Some(last) = bytes.iter().rposition(|b| *b == b'\n') else {
        return Vec::new();
    };
    bytes[..last]
        .split(|b| *b == b'\n')
        .filter_map(|line| {
            let v: serde_json::Value = serde_json::from_slice(line).ok()?;
            Some((v.get("n")?.as_u64()?, line.to_vec()))
        })
        .collect()
}

/// **The catch's frames to admin-con**, each waiting at most the send
/// bound for room. One that is not sent is left owed (Spec 7.11): a
/// `feed_stored` goes again at the writer's next pass, and an ask again is
/// unmarked, so the next pass asks again. Nothing is owed with no
/// connection: the next one's opening names the line and what is stored.
async fn send(catch: &Catch, agent: &Agent, frames: Vec<ToClient>) {
    let link = agent.state.lock().expect("state").link.clone();
    for frame in frames {
        let sent = match &link {
            Some(link) => tokio::time::timeout(catch.inner.send_bound, link.send(frame.clone()))
                .await
                .is_ok_and(|r| r.is_ok()),
            None => false,
        };
        if !sent && link.is_some() {
            tracing::warn!(
                "{}: {} not sent to admin-con within {:?}; sent again at the next pass",
                agent.id,
                crate::link::frames::to_client_name(&frame),
                catch.inner.send_bound
            );
            catch.owe(agent, frame);
        }
    }
    agent.wake.notify_one();
}

/// **Sync a folder**, so the names created in it survive a crash.
async fn sync_folder(dir: &Path) -> std::io::Result<()> {
    tokio::fs::File::open(dir).await?.sync_all().await
}

/// **A store laid out before the agents' folders is moved into them once,
/// at the start** (Spec 7.11), before any file is read: each feed the
/// catalog names whose folder stands at `<store>/<feed>` and not at
/// `<store>/<agent>/<feed>` is renamed there, its agent's folder made
/// first. A rename is atomic, so a start cut short leaves each feed's
/// folder at one place or the other, and the next start moves the rest.
/// **A feed whose folder stands at both places refuses the start**, both
/// named: neither is overwritten, merged or removed. A folder the catalog
/// names no feed for is left where it stands, as it always was.
///
/// **Every start syncs what a move may have changed, before it goes on or
/// refuses**: each agent's folder that holds a feed the catalog names, then
/// the store's. So a rename made before a refusal, or by a start cut short
/// between its rename and its sync, is made durable by this start whether
/// or not it moves anything itself, and a feed never returns to its old
/// place after a power loss.
async fn move_into_agents(
    dir: &Path,
    feeds: &[crate::store::catch::FeedRow],
) -> anyhow::Result<()> {
    let stands = |path: &Path| match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(anyhow::anyhow!("{}: {e}", path.display())),
    };
    let mut holding: Vec<PathBuf> = Vec::new();
    let mut moved = 0usize;
    let mut refused = None;
    for feed in feeds {
        let before = folder_before(dir, &feed.feed_id);
        let now = folder(dir, &feed.agent_id, &feed.feed_id);
        let agent_folder = dir.join(&feed.agent_id);
        if stands(&before)? {
            if stands(&now)? {
                refused = Some(anyhow::anyhow!(
                    "the trace store holds feed {} at both {} and {}: move one aside, then start again",
                    feed.feed_id,
                    before.display(),
                    now.display()
                ));
                break;
            }
            tokio::fs::create_dir_all(&agent_folder)
                .await
                .map_err(|e| anyhow::anyhow!("{}: {e}", agent_folder.display()))?;
            tokio::fs::rename(&before, &now).await.map_err(|e| {
                anyhow::anyhow!("moving {} to {}: {e}", before.display(), now.display())
            })?;
            moved += 1;
        }
        if stands(&now)? && !holding.contains(&agent_folder) {
            holding.push(agent_folder);
        }
    }
    for agent_folder in &holding {
        sync_folder(agent_folder)
            .await
            .map_err(|e| anyhow::anyhow!("{}: {e}", agent_folder.display()))?;
    }
    sync_folder(dir)
        .await
        .map_err(|e| anyhow::anyhow!("{}: {e}", dir.display()))?;
    if moved > 0 {
        tracing::info!(
            "the trace store's feeds moved into their agents' folders: {moved} feed{}",
            if moved == 1 { "" } else { "s" }
        );
    }
    match refused {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

/// **One agent's writer** (Spec 7.11): appends the lines to their files in
/// order, syncs, commits the catalog, then acknowledges, and where the
/// trace store refuses, tries again every five seconds with nothing more
/// acknowledged and every line kept in memory.
async fn writer(catch: Catch, agent: Arc<Agent>) {
    let mut stopping = catch.inner.windows.stopping();
    let mut durable: HashMap<PathBuf, u64> = HashMap::new();
    let mut files: HashMap<PathBuf, tokio::fs::File> = HashMap::new();
    let mut unsynced: std::collections::HashSet<PathBuf> = std::collections::HashSet::new();
    loop {
        if *stopping.borrow() {
            close_queued_drops(&catch, &agent).await;
            return;
        }
        let batch: Vec<Item> = {
            let mut state = agent.state.lock().expect("state");
            batch_of(&mut state.queue)
        };
        if batch.is_empty() {
            // **What a failed send left owed** goes again: a `feed_stored`,
            // and the ask again of a full catch whose room has returned.
            let due = catch.due(&agent);
            if !due.is_empty() {
                send(&catch, &agent, due).await;
            }
            let waiting = catch.owes(&agent);
            tokio::select! {
                _ = agent.wake.notified() => {}
                _ = stopping.changed() => {}
                _ = tokio::time::sleep(catch.inner.retry), if waiting => {}
            }
            continue;
        }
        if let [Item::Drop(_)] = batch.as_slice() {
            if let Some(Item::Drop(ask)) = batch.into_iter().next() {
                take_drop(&catch, &agent, *ask, &mut durable, &mut files).await;
            }
            continue;
        }
        match write(
            &catch,
            &agent,
            &batch,
            &mut durable,
            &mut files,
            &mut unsynced,
        )
        .await
        {
            Ok(frames) => {
                let failing = {
                    let mut state = agent.state.lock().expect("state");
                    state.breaks -= batch
                        .iter()
                        .filter(|i| matches!(i, Item::Break(..)))
                        .count();
                    std::mem::take(&mut state.failing)
                };
                if failing {
                    tracing::info!("{}: the trace store takes writes again", agent.id);
                }
                send(&catch, &agent, frames).await;
            }
            Err(e) => {
                let first = {
                    let mut state = agent.state.lock().expect("state");
                    put_back(&mut state.queue, batch);
                    !std::mem::replace(&mut state.failing, true)
                };
                if first {
                    let summary = format!(
                        "the trace store refuses writes: {e:#}; nothing more is acknowledged for this agent, its lines stay in memory, and the agent's service holds them"
                    );
                    tracing::error!("{}: {summary}", agent.id);
                    catch.raise(
                        &agent.id,
                        "trace store refuses writes",
                        summary,
                        format!("{e:#}"),
                    );
                }
                tokio::select! {
                    _ = tokio::time::sleep(catch.inner.retry) => {}
                    _ = stopping.changed() => {}
                }
            }
        }
    }
}

/// **The drops a stopping writer did not take, closed** (Spec 7.11): each
/// record written failed and its answer dropped, so the page says the
/// drop was not taken; the writer then refuses any drop asked after it.
async fn close_queued_drops(catch: &Catch, agent: &Agent) {
    let asks: Vec<DropAsk> = {
        let mut state = agent.state.lock().expect("state");
        state.stopped = true;
        let mut asks = Vec::new();
        let queue = std::mem::take(&mut state.queue);
        for item in queue {
            match item {
                Item::Drop(ask) => asks.push(*ask),
                other => state.queue.push_back(other),
            }
        }
        asks
    };
    for ask in asks {
        tracing::warn!(
            "{}: run {} of feed {} was not dropped: the server stopped before its writer took the drop",
            agent.id,
            ask.asked.run_n,
            ask.asked.feed_id
        );
        if let Err(e) = catch
            .inner
            .store
            .audit_outcome(&ask.asked.first, false)
            .await
        {
            tracing::error!(
                "{}: the drop's outcome could not be written: {e:#}",
                agent.id
            );
        }
    }
}

/// **A drop, taken in the writer's order** (Spec 7.11): the catalog's
/// transaction first, so a file is removed only once its row says it is
/// dropped; then the run's file, and the feed's own file where it went with
/// it, each closed, removed, and its folder synced. A run's file a failure
/// leaves is named by no row, so the next start removes it unread; a closed
/// feed's own file is named at length 0, so the next start cuts it. A
/// drop is answered and never tried again: the person asks it again. The
/// writer closes the act's record whatever the page does, which may stop
/// waiting: a drop refused, or failed with its outcome known, is written
/// failed.
async fn take_drop(
    catch: &Catch,
    agent: &Agent,
    ask: DropAsk,
    durable: &mut HashMap<PathBuf, u64>,
    files: &mut HashMap<PathBuf, tokio::fs::File>,
) {
    let DropAsk { asked, answer } = ask;
    let dropped = catch.inner.store.drop_run(&agent.id, &asked).await;
    let Dropping {
        feed_id,
        run_n,
        person,
        first,
        ..
    } = asked;
    let failed = match &dropped {
        Ok(Dropped::Done { .. }) => false,
        Ok(_) => true,
        Err(_) => !crate::store::commit::outcome_unknown(&dropped),
    };
    if failed && let Err(e) = catch.inner.store.audit_outcome(&first, false).await {
        tracing::error!(
            "{}: the drop's outcome could not be written: {e:#}",
            agent.id
        );
    }
    let done = match dropped {
        Ok(Dropped::Done { own }) => {
            let dir = &catch.inner.cfg.dir;
            let mut gone = vec![path_of(dir, agent.id.as_str(), &feed_id, File::Run(run_n))];
            {
                let mut state = agent.state.lock().expect("state");
                if let Some(f) = state.feed.as_mut().filter(|f| f.feed_id == feed_id) {
                    f.dropped.insert(run_n);
                }
            }
            if own.is_some() {
                gone.push(path_of(dir, agent.id.as_str(), &feed_id, File::Feed));
            }
            let mut left = Vec::new();
            for path in &gone {
                files.remove(path);
                durable.remove(path);
                match tokio::fs::remove_file(path).await {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => left.push(format!("{}: {e}", path.display())),
                }
            }
            match sync_folder(&folder(dir, agent.id.as_str(), &feed_id)).await {
                Ok(()) => {}
                // **A file is gone only where its folder stands**: with the trace
                // store away it seems gone, and comes back with it.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => left.push(
                    "the feed's folder is not there now, so the file may still stand where the trace store is".to_owned(),
                ),
                Err(e) => left.push(format!("syncing the feed's folder: {e}")),
            }
            let left = (!left.is_empty()).then(|| left.join("; "));
            match &left {
                None => tracing::info!(
                    "{}: run {run_n} of feed {feed_id} dropped by {person}{}",
                    agent.id,
                    if own.is_some() {
                        ", the feed's own file with it"
                    } else {
                        ""
                    }
                ),
                Some(why) => tracing::error!(
                    "{}: run {run_n} of feed {feed_id} dropped by {person}, and a file of it could not be removed ({why}): the next start removes or cuts it",
                    agent.id
                ),
            }
            Ok(DropDone {
                dropped: Dropped::Done { own },
                left,
            })
        }
        Ok(dropped) => Ok(DropDone {
            dropped,
            left: None,
        }),
        Err(e) => Err(e),
    };
    let _ = answer.send(done);
}

/// **The copy of the lines taken again goes once the catalog names the last
/// of them** (Spec 7.11), here line `n` of the feed, or none where the commit
/// held no line: the catalog is asked then. One that cannot be removed is
/// tried again at the next commit, and at the next start.
async fn again_named(catch: &Catch, agent: &Agent, feed_id: &str, n: Option<u64>) {
    let again = agent.state.lock().expect("state").again.clone();
    let Some((_, last)) = again.filter(|(feed, _)| feed == feed_id) else {
        return;
    };
    let named = match n {
        Some(n) => n,
        None => match catch.inner.store.latest_feed(&agent.id).await {
            Ok(feed) => feed
                .filter(|f| f.feed_id == feed_id)
                .map_or(0, |f| f.last_n),
            Err(e) => {
                tracing::warn!("{}: the feed's row could not be read: {e:#}", agent.id);
                0
            }
        },
    };
    if named < last {
        return;
    }
    let copy = folder(&catch.inner.cfg.dir, agent.id.as_str(), feed_id).join(AGAIN);
    match tokio::fs::remove_file(&copy).await {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => tracing::error!(
            "{}: {} is needed no more and could not be removed: {e}",
            agent.id,
            copy.display()
        ),
        _ => agent.state.lock().expect("state").again = None,
    }
}

/// One batch: written, synced and committed, or on any failure every file
/// it touched cut back to what was committed before it.
async fn write(
    catch: &Catch,
    agent: &Agent,
    batch: &[Item],
    durable: &mut HashMap<PathBuf, u64>,
    files: &mut HashMap<PathBuf, tokio::fs::File>,
    unsynced: &mut std::collections::HashSet<PathBuf>,
) -> anyhow::Result<Vec<ToClient>> {
    let dir = &catch.inner.cfg.dir;
    if let [Item::Feed { feed_id, instance }] = batch {
        files.clear();
        let (row, closed, own) = catch
            .inner
            .store
            .open_feed(feed_id, &agent.id, instance)
            .await?;
        // **A close that took the closed feed's own file removes it**, after
        // its commit, as a drop does (Spec 7.11): every run of that feed was
        // dropped already. A file left is cut to its row's 0 at the next
        // start.
        if let Some(closed_feed) = own {
            let path = path_of(dir, agent.id.as_str(), &closed_feed, File::Feed);
            durable.remove(&path);
            let gone = match tokio::fs::remove_file(&path).await {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => sync_folder(&folder(dir, agent.id.as_str(), &closed_feed)).await,
            };
            match gone {
                Ok(()) => tracing::info!(
                    "{}: feed {closed_feed} closed with every run dropped, its own file with them",
                    agent.id
                ),
                Err(e) => tracing::error!(
                    "{}: feed {closed_feed} closed with every run dropped, and its own file could not be removed ({e}): the next start cuts it",
                    agent.id
                ),
            }
        }
        let lines_of = |caught: bool| {
            closed
                .iter()
                .filter(|(_, c)| *c == caught)
                .map(|(n, _)| n.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut unended = String::new();
        if closed.iter().any(|(_, caught)| *caught) {
            unended.push_str(&format!(
                "; the earlier feed's run whose run line is line {}: the run's `end` was not caught",
                lines_of(true)
            ));
        }
        // A run past the feed's last line, left by a feed set back: none of
        // its lines was caught, its `run` line included.
        if closed.iter().any(|(_, caught)| !*caught) {
            unended.push_str(&format!(
                "; the earlier feed's run whose run line is line {}: the run's lines were not caught",
                lines_of(false)
            ));
        }
        let said = match &row.joined {
            Some(joined) => format!(
                "a new instance of the agent's service, {instance}, feed {} in place {}: {joined}{unended} (Weaver Web's record of what it saw, not the agent's)",
                row.feed_id, row.place
            ),
            None => format!(
                "the agent's service's first instance caught, {instance}, feed {}",
                row.feed_id
            ),
        };
        catch.mark(&agent.id, &said);
        return Ok(Vec::new());
    }
    let feed_id = batch[0].feed_id().to_owned();
    let mut touched: HashMap<PathBuf, u64> = HashMap::new();
    let result = async {
        let mut commit = Commit::default();
        let mut runs: Vec<RunRow> = Vec::new();
        let mut last_n = None;
        for item in batch {
            match item {
                Item::Line {
                    n,
                    bytes,
                    file,
                    hash,
                    body,
                    run,
                    point,
                    ..
                } => {
                    let path = path_of(dir, agent.id.as_str(), &feed_id, *file);
                    if *n > 0 {
                        if !files.contains_key(&path) {
                            if let Some(parent) = path.parent()
                                && !tokio::fs::try_exists(parent).await?
                            {
                                // **A new folder is synced into the one
                                // holding it**, the feed's into its agent's and
                                // a new agent's into the store's, so a line
                                // acknowledged in it survives a crash; owed
                                // until a sync succeeds, since the next try
                                // finds the folder made.
                                unsynced.insert(dir.to_path_buf());
                                if let Some(agent_folder) = parent.parent() {
                                    unsynced.insert(agent_folder.to_path_buf());
                                }
                                tokio::fs::create_dir_all(parent).await?;
                            }
                            if !tokio::fs::try_exists(&path).await?
                                && let Some(parent) = path.parent()
                            {
                                unsynced.insert(parent.to_path_buf());
                            }
                            let f = tokio::fs::OpenOptions::new()
                                .create(true)
                                .append(true)
                                .open(&path)
                                .await?;
                            if !durable.contains_key(&path) {
                                // **What the catalog names is what was
                                // committed** (Spec 7.11): a feed whose files
                                // faulted at the start was not cut back to its
                                // rows, and a line appended after bytes never
                                // acknowledged would stand beside its own copy
                                // when the service sends it again. The first
                                // append cuts the file back to it. A file
                                // shorter than its row lost what it held past
                                // its length, said at the start. **The whole lines
                                // that this cut would take are set aside
                                // first**, and where they cannot be, the batch
                                // fails and nothing is cut.
                                // **The catalog itself is asked**, by the
                                // batch's own feed, which may have been
                                // followed by another since.
                                let run = match file {
                                    File::Feed => None,
                                    File::Run(n) => Some(*n),
                                };
                                let named = catch.inner.store.stored_bytes(&feed_id, run).await?;
                                let held = f.metadata().await?.len();
                                if held > named {
                                    let alerts = catch.inner.alerts.clone();
                                    let (id, feed) = (agent.id.clone(), feed_id.clone());
                                    let path = path.clone();
                                    tokio::task::spawn_blocking(move || {
                                        if holds_a_line(&path, named)? {
                                            let folder = path.parent().unwrap_or(Path::new("."));
                                            let files = [(path.as_path(), Some(named))];
                                            keep_aside(&alerts, &id, &feed, folder, &files, true)?;
                                        }
                                        Ok::<_, std::io::Error>(())
                                    })
                                    .await??;
                                }
                                durable.insert(path.clone(), held.min(named));
                            }
                            files.insert(path.clone(), f);
                        }
                        // The folders owed a sync, the store's first.
                        let mut owed: Vec<PathBuf> = unsynced.iter().cloned().collect();
                        owed.sort_by_key(|p| p.components().count());
                        for folder in owed {
                            sync_folder(&folder).await?;
                            unsynced.remove(&folder);
                        }
                        // **The file holds what was committed before it,
                        // and nothing more** (Spec 7.11): a cut back after a
                        // failure may itself have failed, and a line
                        // appended past bytes no commit names would stand
                        // beside its own earlier copy. It is cut again, and
                        // where it cannot be, the batch fails.
                        if !touched.contains_key(&path) {
                            let f = files.get(&path).expect("opened above");
                            let held = f.metadata().await?.len();
                            let want = durable[&path];
                            if held != want {
                                tracing::warn!(
                                    "{}: {} holds {held} bytes where {want} were committed, cut back before it is written",
                                    agent.id,
                                    path.display()
                                );
                                f.set_len(want).await?;
                                let now = f.metadata().await?.len();
                                if now != want {
                                    anyhow::bail!(
                                        "{} holds {now} bytes where {want} were committed, and cutting it back failed",
                                        path.display()
                                    );
                                }
                            }
                        }
                        touched.entry(path.clone()).or_insert(durable[&path]);
                        let f = files.get_mut(&path).expect("opened above");
                        let mut line = Vec::with_capacity(bytes.len() + 1);
                        line.extend_from_slice(bytes);
                        line.push(b'\n');
                        f.write_all(&line).await?;
                        f.flush().await?;
                        commit.last = Some((*n, hash.clone(), body.clone(), Utc::now()));
                        last_n = Some((*n, hash.clone()));
                    }
                    if let Some(run) = run {
                        runs.retain(|r| r.run_n != run.run_n);
                        runs.push(run.as_ref().clone());
                        if let Some(point) = point {
                            commit.points.push((run.run_n, point.as_ref().clone()));
                        }
                    }
                }
                Item::Break(_, b) => commit.breaks.push(b.clone()),
                Item::Unkept(_, unkept) => commit.breaks.push(unkept.row()),
                Item::Idle(_, next, at) => commit.idle = Some((*next, *at)),
                Item::Feed { .. } | Item::Drop(_) => {}
            }
        }
        for path in touched.keys() {
            files.get(path).expect("written above").sync_data().await?;
        }
        for mut run in runs {
            let path = path_of(dir, agent.id.as_str(), &feed_id, File::Run(run.run_n));
            run.file_bytes = match tokio::fs::metadata(&path).await {
                Ok(m) => m.len(),
                Err(_) => 0,
            };
            commit.runs.push(run);
        }
        let feed_path = path_of(dir, agent.id.as_str(), &feed_id, File::Feed);
        if touched.contains_key(&feed_path) {
            commit.feed_bytes = Some(tokio::fs::metadata(&feed_path).await?.len());
        }
        catch.inner.store.commit_catch(&feed_id, &commit).await?;
        Ok::<_, anyhow::Error>(last_n)
    }
    .await;
    match result {
        Ok(last_n) => {
            for path in touched.keys() {
                if let Ok(m) = tokio::fs::metadata(path).await {
                    durable.insert(path.clone(), m.len());
                }
            }
            again_named(catch, agent, &feed_id, last_n.as_ref().map(|(n, _)| *n)).await;
            // **A run's file is closed at its `end`.**
            for item in batch {
                if let Item::Line {
                    body,
                    file: File::Run(r),
                    ..
                } = item
                    && body == "end"
                {
                    files.remove(&path_of(dir, agent.id.as_str(), &feed_id, File::Run(*r)));
                }
            }
            Ok(match last_n {
                Some((n, hash)) => catch.stored(agent, &feed_id, n, hash),
                None => Vec::new(),
            })
        }
        Err(e) => {
            files.clear();
            // Cut back to what was committed; where that fails, the next
            // batch finds the file's length and cuts it again before it
            // writes, or fails.
            for (path, len) in &touched {
                let cut = std::fs::OpenOptions::new()
                    .write(true)
                    .open(path)
                    .and_then(|f| f.set_len(*len));
                if let Err(cut) = cut {
                    tracing::warn!(
                        "{}: cutting {} back to {len} bytes failed: {cut}; the next write cuts it first",
                        agent.id,
                        path.display()
                    );
                }
            }
            Err(e)
        }
    }
}

#[cfg(test)]
mod put_back_tests {
    use super::*;

    /// **A batch put back keeps one `idle` of a feed, and its count of breaks
    /// word for word**, since its row may stand already: the newer count stays
    /// by itself, and takes in what comes.
    ///
    /// Perturbations: in `put_back`, push every item of the batch to the front,
    /// and the queue holds two `idle`s; do not mark the count tried, and the
    /// next break changes the words of a row that may stand; go on past it in
    /// `batch_of`, and a third count can come behind the two.
    ///
    /// conforms: web-the-catch-is-bounded-and-asks-again-alone
    #[test]
    fn a_batch_put_back_keeps_one_idle_and_its_count_word_for_word() {
        let idle = |next| Item::Idle("tf-a".to_owned(), next, Utc::now());
        let unkept = |count, first, kind, last| {
            let of = Unkept {
                count,
                first,
                kind,
                last,
                tried: false,
            };
            Item::Unkept("tf-a".to_owned(), of)
        };
        let mut queue = VecDeque::from([idle(9), unkept(2, 7, "twice", 8)]);
        put_back(&mut queue, vec![idle(5), unkept(3, 4, "gone", 6)]);
        let of = |unkept: &Unkept| (unkept.count, unkept.first, unkept.kind, unkept.last);
        let [
            Item::Unkept(_, before),
            Item::Idle(_, next, _),
            Item::Unkept(_, newer),
        ] = queue.make_contiguous()
        else {
            panic!("the count that was tried, one idle and the newer count, in that order");
        };
        assert_eq!(*next, 9);
        assert_eq!(of(before), (3, 4, "gone", 6));
        assert_eq!(of(newer), (2, 7, "twice", 8));
        let last = unkept_of(&mut queue, "tf-a").expect("the newer one takes the next");
        assert_eq!(last.first, 7);

        // The newer one is in no batch before the tried one landed.
        let sizes = [batch_of(&mut queue).len(), batch_of(&mut queue).len()];
        assert_eq!((sizes, queue.len()), ([1, 2], 0));

        // With the tried one alone the next begins one of its own.
        let mut queue = VecDeque::new();
        put_back(&mut queue, vec![unkept(3, 4, "gone", 6)]);
        assert!(unkept_of(&mut queue, "tf-a").is_none());
    }
}
