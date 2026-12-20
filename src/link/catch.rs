//! conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
//! conforms: web-the-catch-keeps-each-line-once-and-says-each-break
//! conforms: web-the-catch-is-bounded-and-asks-again-alone
//!
//! **The catch** (Spec 7.11): the server's memory of each agent's feed
//! first, and its files and catalog behind. A line admin-con relays is
//! checked against the chain and held the moment it arrives; one writer per
//! agent appends it to its run's file, syncs, commits the catalog row that
//! names it, and only then acknowledges it, so `taken` means stored. Every
//! break is kept and said; the server alone decides every ask again.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, mpsc};

use crate::alerting::{Alerts, Failure};
use crate::link::admin_service::sha256_hex;
use crate::link::frames::ToClient;
use crate::store::alerts::{AlertKind, Raise};
use crate::store::catch::{BreakRow, Commit, RunRow};
use crate::store::{AgentId, Store};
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

/// The catch's bounds and its store, from the server's configuration.
#[derive(Debug, Clone)]
pub struct Config {
    pub dir: PathBuf,
    pub agent_bytes: u64,
    pub total_bytes: u64,
}

impl Config {
    /// **The trace store, as the server's start checks it** (Spec 7.11):
    /// none where unset; set, an absolute path to a directory the server can
    /// create a file in, or the server does not start.
    pub fn configured(
        dir: Option<&Path>,
        agent_bytes: u64,
        total_bytes: u64,
    ) -> anyhow::Result<Option<Config>> {
        let Some(dir) = dir else {
            return Ok(None);
        };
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
        Ok(Some(Config {
            dir: dir.to_owned(),
            agent_bytes,
            total_bytes,
        }))
    }
}

/// What the listener does for a line or a report: an event for the window
/// (through the listener's landing), or a frame for admin-con.
#[derive(Debug)]
pub enum Out {
    Event(TraceEvent),
    Send(ToClient),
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
    /// Lines held and not yet acknowledged: their feed, number and bytes.
    held: VecDeque<(String, u64, Arc<Vec<u8>>)>,
    held_bytes: u64,
    hole: Option<Hole>,
    full: bool,
    failing: bool,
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
    on_full: Option<String>,
    run: Option<RunRow>,
    /// The highest held when the trace connection opened: an event at or
    /// below it is replayed.
    opened_at: u64,
    /// Which file holds which numbers, for comparing a line that came again.
    segments: Vec<(u64, u64, File)>,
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

enum Item {
    Line {
        feed_id: String,
        n: u64,
        bytes: Arc<Vec<u8>>,
        file: File,
        hash: String,
        body: String,
        run: Option<Box<RunRow>>,
    },
    Break(String, BreakRow),
    Idle(String, u64, DateTime<Utc>),
    Feed {
        feed_id: String,
        instance: String,
    },
}

impl Item {
    fn feed_id(&self) -> &str {
        match self {
            Item::Line { feed_id, .. } | Item::Break(feed_id, _) | Item::Idle(feed_id, ..) => {
                feed_id
            }
            Item::Feed { feed_id, .. } => feed_id,
        }
    }
}

/// A feed's folder under the trace store.
fn folder(dir: &Path, feed_id: &str) -> PathBuf {
    dir.join(feed_id)
}

fn path_of(dir: &Path, feed_id: &str, file: File) -> PathBuf {
    match file {
        File::Feed => folder(dir, feed_id).join("feed.ndjson"),
        File::Run(n) => folder(dir, feed_id).join(format!("run-{n}.ndjson")),
    }
}

/// A string member of `v`, none where absent or not a string.
fn text<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|m| m.as_str())
}

/// A run identity kept on the catalog: printable, at most 128 bytes.
fn run_identity(event: &serde_json::Value) -> Option<String> {
    let run = text(event, "run")?;
    (!run.is_empty() && run.len() <= 128 && !run.chars().any(char::is_control))
        .then(|| run.to_owned())
}

/// **The window's event for an `event` line** (Spec 7.11): the worker's
/// line as the relay's records are, its sequence the agent's `sequence`
/// where it carries one, else the line's number.
fn window_event(n: u64, event: &serde_json::Value, replayed: bool) -> TraceEvent {
    let seq = event.get("sequence").and_then(|s| s.as_u64()).unwrap_or(n);
    let mut ev = parse_line(seq, &event.to_string());
    ev.replayed = replayed;
    ev
}

/// The sentence of a `gap`, by the setting in force when it came.
fn gap_said(on_full: Option<&str>, lines: u64, bytes: u64) -> String {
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
    /// feed holds past its catalog row (written and synced, not yet named)
    /// are read, each file is cut back to the length its row names, a
    /// run's file no row names is removed, and the lines read are taken
    /// again in order while their numbers and chain continue the catalog,
    /// so the writer writes and names them; a partial last line, or one
    /// that does not continue, was never acknowledged, and the service
    /// still holds it. An earlier feed's files are only cut back.
    pub async fn open(
        store: Store,
        cfg: Config,
        alerts: Alerts,
        windows: TraceViews,
    ) -> anyhow::Result<Self> {
        Self::open_inner(store, cfg, alerts, windows, RETRY, ASK_SETTLES).await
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
        let mut latest: HashMap<String, i32> = HashMap::new();
        for feed in &feeds {
            let place = latest.entry(feed.agent_id.clone()).or_insert(feed.place);
            *place = (*place).max(feed.place);
        }
        let mut again: Vec<(crate::store::catch::FeedRow, Vec<Numbered>)> = Vec::new();
        for feed in feeds {
            let dir = folder(&cfg.dir, &feed.feed_id);
            if !dir.is_dir() {
                continue;
            }
            let is_latest = latest.get(&feed.agent_id) == Some(&feed.place);
            let runs = store.runs_of_feed(&feed.feed_id).await?;
            let mut keep: HashMap<PathBuf, u64> = runs
                .iter()
                .map(|r| {
                    (
                        path_of(&cfg.dir, &feed.feed_id, File::Run(r.run_n)),
                        r.file_bytes,
                    )
                })
                .collect();
            keep.insert(
                path_of(&cfg.dir, &feed.feed_id, File::Feed),
                feed.feed_bytes,
            );
            let mut lines = Vec::new();
            for entry in std::fs::read_dir(&dir)? {
                let path = entry?.path();
                let len = keep.get(&path).copied();
                let held = std::fs::metadata(&path)?.len();
                if len.is_some_and(|len| held <= len) {
                    continue;
                }
                if is_latest {
                    let bytes = std::fs::read(&path)?;
                    lines.extend(whole_lines(&bytes[len.unwrap_or(0) as usize..]));
                }
                match len {
                    Some(len) => {
                        tracing::warn!(
                            "{}: {} holds {} bytes past its catalog row, cut back to {len}",
                            feed.agent_id,
                            path.display(),
                            held - len
                        );
                        let file = std::fs::OpenOptions::new().write(true).open(&path)?;
                        file.set_len(len)?;
                        file.sync_all()?;
                    }
                    None => {
                        tracing::warn!(
                            "{}: {} is named by no catalog row, removed",
                            feed.agent_id,
                            path.display()
                        );
                        std::fs::remove_file(&path)?;
                    }
                }
            }
            if !lines.is_empty() {
                again.push((feed, lines));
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
            }),
        };
        for (feed, mut lines) in again {
            let id: AgentId = feed
                .agent_id
                .parse()
                .map_err(|_| anyhow::anyhow!("a catalog row names agent {}", feed.agent_id))?;
            lines.sort_by_key(|(n, _)| *n);
            lines.dedup_by_key(|(n, _)| *n);
            let mut highest = feed.last_n;
            let mut last = feed.last_hash.clone().unwrap_or_else(|| ZEROS.to_owned());
            let mut taken = 0;
            for (n, bytes) in lines {
                let prev = serde_json::from_slice::<serde_json::Value>(&bytes)
                    .ok()
                    .and_then(|v| text(&v, "prev").map(str::to_owned));
                if n != highest + 1 || prev.as_deref() != Some(last.as_str()) {
                    break;
                }
                last = sha256_hex(&bytes);
                highest = n;
                for out in catch.line(&id, &feed.instance, n, bytes).await? {
                    if let Out::Event(mut event) = out {
                        event.replayed = true;
                        catch.inner.windows.ensure(id.as_str());
                        catch.inner.windows.ingest(id.as_str(), event);
                    }
                }
                taken += 1;
            }
            tracing::info!(
                "{id}: {taken} lines synced past the catalog at the server's start taken again, through line {highest}"
            );
        }
        Ok(catch)
    }

    /// The bytes held and not yet acknowledged across all agents.
    pub fn total_held(&self) -> u64 {
        self.inner.total.load(Ordering::Relaxed)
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
        let row = self.inner.store.latest_feed(id).await?;
        let feed = match row {
            None => None,
            Some(row) => {
                let runs = self.inner.store.runs_of_feed(&row.feed_id).await?;
                let open = runs
                    .iter()
                    .rev()
                    .find(|r| r.end_reason.is_none() && !r.closed)
                    .cloned();
                let mut segments = Vec::new();
                for r in &runs {
                    segments.push((r.run_n, r.last_n, File::Run(r.run_n)));
                }
                Some(Feed {
                    feed_id: row.feed_id,
                    instance: row.instance,
                    highest: row.last_n,
                    last_hash: Some(row.last_hash.unwrap_or_else(|| ZEROS.to_owned())),
                    stored: row.last_n,
                    on_full: open.as_ref().and_then(|r| r.on_full.clone()),
                    run: open,
                    opened_at: row.last_n,
                    segments,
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
                    Some(stored)
                }
                _ => None,
            }
        };
        if let Some(stored) = same {
            return Ok(stored.into_iter().map(Out::Send).collect());
        }
        let feed_id = self.inner.store.mint_key("tf").await?;
        let mut state = agent.state.lock().expect("state");
        state.hole = None;
        state.feed = Some(Feed {
            feed_id: feed_id.clone(),
            instance: instance.to_owned(),
            highest: 0,
            last_hash: Some(ZEROS.to_owned()),
            stored: 0,
            on_full: None,
            run: None,
            opened_at: 0,
            segments: Vec::new(),
        });
        state.queue.push_back(Item::Feed {
            feed_id,
            instance: instance.to_owned(),
        });
        drop(state);
        agent.wake.notify_one();
        Ok(Vec::new())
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
        state.queue.push_back(Item::Break(feed_id.to_owned(), b));
    }

    fn raise(&self, id: &AgentId, subject: &str, summary: String, detail: String) {
        self.inner.alerts.raise(Failure {
            raise: Raise {
                agent: id.clone(),
                kind: AlertKind::DataAtRisk,
                subject: subject.to_owned(),
                summary,
                detail,
                first: None,
                options: Vec::new(),
                source: "server",
                once: false,
            },
            plane: "admin",
            principal: "server".to_owned(),
            outcome: "failed",
            reason: serde_json::json!({ "trace": subject }),
        });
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
        let agent = self.loaded(id).await?;
        let value: Option<serde_json::Value> = serde_json::from_slice(&bytes).ok();
        // **A line the catch already holds** is compared byte for byte, with
        // the line in memory or, once it is stored, the one in its file.
        enum Again {
            New,
            Held(Arc<Vec<u8>>),
            Filed(PathBuf),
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
            } else {
                let file = f
                    .segments
                    .iter()
                    .rev()
                    .find(|(a, b, _)| *a <= n && n <= *b)
                    .map(|(_, _, file)| *file)
                    .unwrap_or(File::Feed);
                Again::Filed(path_of(&self.inner.cfg.dir, &f.feed_id, file))
            }
        };
        let again = match again {
            Again::New => None,
            Again::Held(held) => Some(Some(held.as_ref().clone())),
            Again::Filed(path) => Some(read_line(&path, n).await),
        };
        if let Some(held) = again {
            // **A line below the highest held that no file holds** is one
            // a `gone` or a skip passed: the catch never had it, and keeps
            // nothing of it now.
            if held.is_none() {
                tracing::warn!(
                    "{id}: line {n} of instance {instance} came below the highest held and the catch never held it, dropped"
                );
                return Ok(Vec::new());
            }
            if held.as_deref() != Some(bytes.as_slice()) {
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
        if !state.held.is_empty() && (over_agent || over_total) {
            state.hole = Some(Hole {
                at: n,
                why: Why::Full,
                asked: None,
                past: None,
            });
            if !state.full {
                state.full = true;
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
            }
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
        let body = value
            .as_ref()
            .and_then(|v| v.as_object())
            .and_then(|o| o.keys().find(|k| *k != "n" && *k != "prev").cloned())
            .unwrap_or_else(|| "unparsed".to_owned());
        let member = value.as_ref().and_then(|v| v.get(&body));
        let mut file = f.run.as_ref().map_or(File::Feed, |r| File::Run(r.run_n));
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
                    });
                }
                f.on_full = text(run, "on_full").map(str::to_owned).or(f.on_full.take());
                f.run = Some(RunRow {
                    feed_id: f.feed_id.clone(),
                    run_n: n,
                    buffer: run.get("buffer").and_then(|b| b.as_u64()),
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
                });
                file = File::Run(n);
            }
            ("event", Some(event)) => {
                if let Some(run) = &mut f.run
                    && run.run_id.is_none()
                    && text(event, "kind") == Some("load")
                {
                    run.run_id = run_identity(event);
                }
                out.push(Out::Event(window_event(n, event, n <= f.opened_at)));
            }
            ("gap", Some(gap)) => {
                let lines = gap.get("lines").and_then(|l| l.as_u64()).unwrap_or(0);
                let bytes = gap.get("bytes").and_then(|b| b.as_u64()).unwrap_or(0);
                breaks.push(BreakRow {
                    n,
                    kind: "gap",
                    said: gap_said(f.on_full.as_deref(), lines, bytes),
                    bytes: Some(bytes),
                    sha256: None,
                });
            }
            ("malformed", Some(m)) => {
                let bytes = m.get("bytes").and_then(|b| b.as_u64()).unwrap_or(0);
                let digest = text(m, "sha256").unwrap_or("not named");
                breaks.push(BreakRow {
                    n,
                    kind: "malformed",
                    said: format!(
                        "line {n} was not carried: the agent's line was {bytes} bytes and not one JSON object, or past the bound; its digest is {digest}"
                    ),
                    bytes: Some(bytes),
                    sha256: (digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
                        .then(|| digest.to_ascii_lowercase()),
                });
            }
            ("on_full", Some(setting)) => {
                f.on_full = setting.as_str().map(str::to_owned);
            }
            _ => {}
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
        });
        agent.wake.notify_one();
        Ok(out)
    }

    /// **A `gone`** (Spec 7.11): the lines below `oldest` were taken
    /// already; those the catch does not hold are a break.
    pub async fn gone(&self, id: &AgentId, instance: &str, oldest: u64) -> anyhow::Result<()> {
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
        let agent = self.loaded(id).await?;
        let mut out = Vec::new();
        let mut state = agent.state.lock().expect("state");
        let state = &mut *state;
        let Some(f) = state.feed.as_mut().filter(|f| f.instance == instance) else {
            return Ok(out);
        };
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

    /// **Stored**: the writer committed every line through `n` of
    /// `feed_id`. They leave memory, and where the catch was full and room
    /// has returned, the server asks again from the first line it dropped.
    fn stored(&self, agent: &Agent, feed_id: &str, n: u64) -> Vec<ToClient> {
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
            f.stored = f.stored.max(n);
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
                state.full = false;
            }
        }
        frames
    }
}

/// A line's number and its bytes.
type Numbered = (u64, Vec<u8>);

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

/// **A line held in a file**, found by its number, for comparing one that
/// came again: none where the file does not hold it.
async fn read_line(path: &Path, n: u64) -> Option<Vec<u8>> {
    let bytes = tokio::fs::read(path).await.ok()?;
    let head = format!("{{\"n\":{n},");
    bytes
        .split(|b| *b == b'\n')
        .find(|line| line.starts_with(head.as_bytes()))
        .map(<[u8]>::to_vec)
}

/// **One agent's writer** (Spec 7.11): appends the lines to their files in
/// order, syncs, commits the catalog, then acknowledges, and where the
/// trace store refuses, tries again every five seconds with nothing more
/// acknowledged and every line kept in memory.
async fn writer(catch: Catch, agent: Arc<Agent>) {
    let mut stopping = catch.inner.windows.stopping();
    let mut durable: HashMap<PathBuf, u64> = HashMap::new();
    let mut files: HashMap<PathBuf, tokio::fs::File> = HashMap::new();
    loop {
        if *stopping.borrow() {
            return;
        }
        let batch: Vec<Item> = {
            let mut state = agent.state.lock().expect("state");
            // One feed's items at a time: a new feed ends the batch.
            let mut batch = Vec::new();
            while let Some(item) = state.queue.front() {
                if let Item::Feed { .. } = item {
                    if batch.is_empty() {
                        batch.push(state.queue.pop_front().expect("front"));
                    }
                    break;
                }
                if batch
                    .first()
                    .is_some_and(|b: &Item| b.feed_id() != item.feed_id())
                {
                    break;
                }
                batch.push(state.queue.pop_front().expect("front"));
            }
            batch
        };
        if batch.is_empty() {
            tokio::select! {
                _ = agent.wake.notified() => {}
                _ = stopping.changed() => {}
            }
            continue;
        }
        match write(&catch, &agent, &batch, &mut durable, &mut files).await {
            Ok(frames) => {
                let failing = std::mem::take(&mut agent.state.lock().expect("state").failing);
                if failing {
                    tracing::info!("{}: the trace store takes writes again", agent.id);
                }
                let link = agent.state.lock().expect("state").link.clone();
                if let Some(link) = link {
                    for frame in frames {
                        let _ =
                            tokio::time::timeout(Duration::from_secs(5), link.send(frame)).await;
                    }
                }
            }
            Err(e) => {
                let first = {
                    let mut state = agent.state.lock().expect("state");
                    for item in batch.into_iter().rev() {
                        state.queue.push_front(item);
                    }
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

/// One batch: written, synced and committed, or on any failure every file
/// it touched cut back to what was committed before it.
async fn write(
    catch: &Catch,
    agent: &Agent,
    batch: &[Item],
    durable: &mut HashMap<PathBuf, u64>,
    files: &mut HashMap<PathBuf, tokio::fs::File>,
) -> anyhow::Result<Vec<ToClient>> {
    let dir = &catch.inner.cfg.dir;
    if let [Item::Feed { feed_id, instance }] = batch {
        files.clear();
        let (row, closed) = catch
            .inner
            .store
            .open_feed(feed_id, &agent.id, instance)
            .await?;
        let unended = if closed.is_empty() {
            String::new()
        } else {
            format!(
                "; the earlier feed's run whose run line is line {}: the run's `end` was not caught",
                closed
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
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
                    ..
                } => {
                    let path = path_of(dir, &feed_id, *file);
                    if *n > 0 {
                        if !files.contains_key(&path) {
                            if let Some(parent) = path.parent() {
                                tokio::fs::create_dir_all(parent).await?;
                            }
                            let f = tokio::fs::OpenOptions::new()
                                .create(true)
                                .append(true)
                                .open(&path)
                                .await?;
                            if !durable.contains_key(&path) {
                                durable.insert(path.clone(), f.metadata().await?.len());
                            }
                            files.insert(path.clone(), f);
                        }
                        touched.entry(path.clone()).or_insert(durable[&path]);
                        let f = files.get_mut(&path).expect("opened above");
                        let mut line = Vec::with_capacity(bytes.len() + 1);
                        line.extend_from_slice(bytes);
                        line.push(b'\n');
                        f.write_all(&line).await?;
                        f.flush().await?;
                        commit.last = Some((*n, hash.clone(), body.clone(), Utc::now()));
                        last_n = Some(*n);
                    }
                    if let Some(run) = run {
                        runs.retain(|r| r.run_n != run.run_n);
                        runs.push(run.as_ref().clone());
                    }
                }
                Item::Break(_, b) => commit.breaks.push(b.clone()),
                Item::Idle(_, next, at) => commit.idle = Some((*next, *at)),
                Item::Feed { .. } => {}
            }
        }
        for path in touched.keys() {
            files.get(path).expect("written above").sync_data().await?;
        }
        for mut run in runs {
            let path = path_of(dir, &feed_id, File::Run(run.run_n));
            run.file_bytes = match tokio::fs::metadata(&path).await {
                Ok(m) => m.len(),
                Err(_) => 0,
            };
            commit.runs.push(run);
        }
        let feed_path = path_of(dir, &feed_id, File::Feed);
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
            // **A run's file is closed at its `end`.**
            for item in batch {
                if let Item::Line {
                    body,
                    file: File::Run(r),
                    ..
                } = item
                    && body == "end"
                {
                    files.remove(&path_of(dir, &feed_id, File::Run(*r)));
                }
            }
            Ok(match last_n {
                Some(n) => catch.stored(agent, &feed_id, n),
                None => Vec::new(),
            })
        }
        Err(e) => {
            files.clear();
            for (path, len) in &touched {
                if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
                    let _ = f.set_len(*len);
                }
            }
            Err(e)
        }
    }
}
