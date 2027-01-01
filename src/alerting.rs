//! conforms: web-raising-an-alert-never-waits
//! conforms: web-a-bounded-write-is-never-sent-once-its-deadline-has-come
//!
//! **The server's alerts and its operations log** (Spec 2.14; act 12, PR
//! 1; the operator's rulings of 2026-10-14): a failure the listener meets,
//! an act failed or unknown, a refusal for a system reason, lost contact, a
//! failure that could lose data, becomes an alert on the agent (the store's
//! `alerts`) and one line in the operations log, a file the server appends
//! to, whose path is the config's (no default, no path in this tree).
//!
//! **Raising never waits.** The connection task and an ask hand a failure
//! to a bounded queue with `try_send` and go on; a worker of its own writes
//! the alert, then the log line naming it. A full queue drops the failure
//! and counts the drops, the count logged at error, so a stalled store or a
//! full disk never holds a connection, a teardown or an ask.
//!
//! **Never a turn's text**: a failure carries the act's name (a verb, or
//! `turn`) and the reason's fields, which are admin's refusal object, a
//! connector's fault, the gate's close reason or a teardown's reason.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

#[cfg(test)]
use crate::deadline::hold::{self, Point};
use crate::deadline::{self, Passed};
use crate::link::listener::{RunWords, stood_at};
use crate::store::alerts::{AlertKind, Claimed, Quiet, Raise};
use crate::store::{AgentId, Store};

/// **How many failures wait for the worker** before a raise drops one.
const QUEUE: usize = 256;

/// How long the worker gives the store for one alert before logging the
/// failure without its identity.
pub(crate) const STORE_BOUND: Duration = Duration::from_secs(10);

/// A failure, as raised.
#[derive(Debug, Clone)]
pub struct Failure {
    pub raise: Raise,
    /// `admin` or `gate`.
    pub plane: &'static str,
    /// The principal of the act: `server`, or the person's `pe-` identity;
    /// `server` too for lost contact.
    pub principal: String,
    /// The outcome or the refusal: `failed`, `unknown`, `refused`,
    /// `lost_contact`.
    pub outcome: &'static str,
    /// The reason's fields, as the log line carries them.
    pub reason: serde_json::Value,
    /// **No alert where the agent has never declared a grant** (Spec 2.14):
    /// the line stands alone and says why.
    pub once_granted: bool,
}

/// **A connector's entry, as the server took it** (Spec 2.14; act 12, PR
/// 2): one line of the operations log, and the alert it raises where it
/// raises one.
#[derive(Debug, Clone)]
pub struct Entry {
    pub agent: AgentId,
    pub plane: &'static str,
    pub source: String,
    /// For a line of `admin.log`, whether it came through WeaverWeb, the
    /// service's judgment admin-con carries.
    pub own: Option<bool>,
    pub entry: serde_json::Value,
    pub raise: Option<Raise>,
}

enum Note {
    Failure(Box<Failure>),
    Restored {
        agent: AgentId,
        plane: &'static str,
    },
    /// The listener stops: what was queued before this is written, then
    /// the worker ends.
    Stop,
}

/// **The worker and the drainer**, tracked by their listener and ended at
/// its stop in the order the work flows: the worker once the connections'
/// teardowns have raised and it has written what was queued, then the
/// drainer, whose rows are durable and stand for the next start.
pub struct AlertTasks {
    worker: tokio::task::JoinHandle<()>,
    drainer: tokio::task::JoinHandle<()>,
}

/// How long the stop gives the worker to write what was queued.
const STOP_BOUND: Duration = Duration::from_secs(10);

impl AlertTasks {
    /// **Stop in order**: the worker writes what was queued before the
    /// stop, held to a bound, and ends; then the drainer is ended, an
    /// unfinished row rolling back to stand for the next start.
    pub async fn stop(self, alerts: &Alerts) {
        let asked = tokio::time::timeout(STOP_BOUND, alerts.tx.send(Note::Stop)).await;
        let mut worker = self.worker;
        if !matches!(asked, Ok(Ok(())))
            || tokio::time::timeout(STOP_BOUND, &mut worker).await.is_err()
        {
            tracing::error!(
                "the alerts' worker did not write its queue within {STOP_BOUND:?}; ended"
            );
            worker.abort();
            let _ = worker.await;
        }
        self.drainer.abort();
        let _ = self.drainer.await;
    }

    /// Both ended at once, nothing drained: a stop that cannot await.
    pub fn abort(&self) {
        self.worker.abort();
        self.drainer.abort();
    }
}

/// **The raising half**, cloned wherever a failure is met.
#[derive(Clone)]
pub struct Alerts {
    tx: mpsc::Sender<Note>,
    dropped: Arc<AtomicU64>,
    /// Wakes the inbox's drainer: an entry was taken.
    inbox: Arc<tokio::sync::Notify>,
    /// The run that each agent has loaded, which the listener keeps.
    runs: RunWords,
    #[cfg(test)]
    stall: Arc<tokio::sync::Mutex<()>>,
    /// A test's lever: the drainer's next line fails once.
    #[cfg(test)]
    fail_line: Arc<std::sync::atomic::AtomicBool>,
    /// A test's lever: every row of this run fails, each failure taking
    /// the time given.
    #[cfg(test)]
    poisoned: Arc<std::sync::Mutex<Option<(String, Duration)>>>,
    /// A test's lever: the next row's record of its alert fails, after the
    /// raise, inside their transaction.
    #[cfg(test)]
    fail_record: Arc<std::sync::atomic::AtomicBool>,
}

impl Alerts {
    /// Start the worker, which writes alerts to the store and lines to the
    /// operations log where one is configured.
    pub fn start(store: Store, log: Option<PathBuf>) -> (Self, AlertTasks) {
        let (tx, rx) = mpsc::channel(QUEUE);
        let alerts = Self {
            tx,
            dropped: Arc::new(AtomicU64::new(0)),
            inbox: Arc::new(tokio::sync::Notify::new()),
            runs: RunWords::default(),
            #[cfg(test)]
            stall: Arc::new(tokio::sync::Mutex::new(())),
            #[cfg(test)]
            fail_line: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            #[cfg(test)]
            poisoned: Arc::new(std::sync::Mutex::new(None)),
            #[cfg(test)]
            fail_record: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        // **The worker and the drainer live and die with their listener**,
        // which tracks the handles answered here with its own tasks and
        // ends them at its stop, before its lock is released.
        let tasks = AlertTasks {
            worker: tokio::spawn(work(
                store.clone(),
                log.clone(),
                rx,
                #[cfg(test)]
                alerts.stall.clone(),
            )),
            drainer: tokio::spawn(drain(store, log, alerts.clone())),
        };
        (alerts, tasks)
    }

    /// The run that each agent has loaded, for its listener to keep.
    pub(crate) fn runs(&self) -> RunWords {
        self.runs.clone()
    }

    /// **An entry was taken into the inbox**: the drainer is woken, never
    /// waited on.
    pub fn wake_inbox(&self) {
        self.inbox.notify_one();
    }

    /// Every row of `run` fails, as a row that never applies would.
    #[cfg(test)]
    pub fn poison_run(&self, run: &str) {
        self.poison_run_slowly(run, Duration::ZERO);
    }

    /// Every row of `run` fails, each failure taking `slow`.
    #[cfg(test)]
    pub fn poison_run_slowly(&self, run: &str, slow: Duration) {
        *self.poisoned.lock().unwrap() = Some((run.to_owned(), slow));
    }

    /// The next row's record of its alert fails once, after the raise.
    #[cfg(test)]
    pub fn fail_next_record(&self) {
        self.fail_record.store(true, Ordering::Relaxed);
    }

    /// The drainer's next line fails once.
    #[cfg(test)]
    pub fn fail_next_line(&self) {
        self.fail_line.store(true, Ordering::Relaxed);
    }

    /// **Raise a failure, never waiting**: a full queue drops it, counts
    /// the drop, and logs the count at error.
    pub fn raise(&self, failure: Failure) {
        if self.tx.try_send(Note::Failure(Box::new(failure))).is_err() {
            let dropped = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::error!(
                "the alerts' queue is full or gone: a failure dropped, {dropped} dropped in all"
            );
        }
    }

    /// Contact restored on the plane: the open lost-contact alert notes
    /// when. Dropped like a failure where the queue is full.
    pub fn restored(&self, agent: &AgentId, plane: &'static str) {
        if self
            .tx
            .try_send(Note::Restored {
                agent: agent.clone(),
                plane,
            })
            .is_err()
        {
            let dropped = self.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            tracing::error!(
                "the alerts' queue is full or gone: a restoration dropped, {dropped} dropped in all"
            );
        }
    }

    /// How many raises the full queue dropped.
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Hold the worker until the guard drops, so a test can fill the queue.
    #[cfg(test)]
    pub async fn stall_worker(&self) -> tokio::sync::OwnedMutexGuard<()> {
        self.stall.clone().lock_owned().await
    }
}

async fn work(
    store: Store,
    log: Option<PathBuf>,
    mut rx: mpsc::Receiver<Note>,
    #[cfg(test)] stall: Arc<tokio::sync::Mutex<()>>,
) {
    let mut agains = Agains::default();
    loop {
        // **A failure in the queue goes before a raise that is tried again**, and
        // waits for one such try at most, so that the queue does not fill behind
        // a store that refuses slowly.
        let note = tokio::select! {
            biased;
            note = rx.recv() => note,
            () = agains.due() => {
                if let Some(next) = agains.next() {
                    agains.try_again(&store, next).await;
                }
                continue;
            }
        };
        // At the stop what waits is tried once more, and waits for nothing.
        let Some(note) = note.filter(|note| !matches!(note, Note::Stop)) else {
            for again in std::mem::take(&mut agains.0) {
                agains.try_again(&store, again).await;
            }
            return;
        };
        #[cfg(test)]
        drop(stall.lock().await);
        match note {
            Note::Stop => return,
            Note::Restored { agent, plane } => {
                agains.restored(&agent, plane);
                // **Read before the write is polled** (Spec 2.14, 7.2): a
                // restoration logged as not noted was not sent.
                let until = tokio::time::Instant::now() + STORE_BOUND;
                #[cfg(test)]
                hold::bound(Point::Restored, until);
                match deadline::before(store.alert_contact_restored(&agent, plane), until).await {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => tracing::error!(
                        "{agent} ({plane}): contact's restoration could not be noted on its alert: {e:#}"
                    ),
                    Err(Passed) => tracing::error!(
                        "{agent} ({plane}): contact's restoration was not noted within {STORE_BOUND:?}"
                    ),
                }
            }
            Note::Failure(failure) => {
                let quiet = if failure.once_granted && never_granted(&store, &failure.raise).await {
                    Some(Quiet::NeverGranted.said())
                } else {
                    None
                };
                let tried = match quiet {
                    Some(_) => Tried::Raised(None),
                    None => raised(&store, &failure.raise).await,
                };
                if let Some(path) = &log {
                    let alert = match &tried {
                        Tried::Raised(alert) => alert.as_deref(),
                        Tried::Refused | Tried::Passed => None,
                    };
                    write_line(path, &failure, alert, quiet).await;
                }
                if matches!(tried, Tried::Refused) {
                    agains.keep(*failure, 0);
                }
            }
        }
    }
}

/// The pauses before a refused raise is tried again.
const RAISE_AGAIN: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];

/// **A raise that the store refused, to be tried again** (Spec 2.14, #700):
/// nothing else would bring the alert to the agent's page. It stands beside the
/// queue and holds no failure behind it back, whose lines are written at once.
struct Again {
    failure: Failure,
    at: tokio::time::Instant,
    /// How many of [`RAISE_AGAIN`] are behind it.
    tried: usize,
}

/// **The raises that are tried again**, as many as the queue holds at most.
#[derive(Default)]
struct Agains(Vec<Again>);

impl Agains {
    fn keep(&mut self, failure: Failure, tried: usize) {
        let Some(pause) = RAISE_AGAIN.get(tried) else {
            return;
        };
        if self.0.len() < QUEUE {
            let at = tokio::time::Instant::now() + *pause;
            self.0.push(Again { failure, at, tried });
        }
    }

    /// Contact is back, so a loss that was not raised is over.
    fn restored(&mut self, agent: &AgentId, plane: &str) {
        self.0.retain(|again| {
            let raise = &again.failure.raise;
            raise.kind != AlertKind::LostContact || raise.agent != *agent || raise.subject != plane
        });
    }

    /// The next that is due, once it is, or never where none waits.
    async fn due(&self) {
        match self.0.iter().map(|again| again.at).min() {
            Some(at) => tokio::time::sleep_until(at).await,
            None => std::future::pending().await,
        }
    }

    /// The one that is due first, taken out.
    fn next(&mut self) -> Option<Again> {
        let first = (0..self.0.len()).min_by_key(|n| self.0[*n].at)?;
        Some(self.0.remove(first))
    }

    /// One of them, tried once more.
    async fn try_again(&mut self, store: &Store, Again { failure, tried, .. }: Again) {
        match raised(store, &failure.raise).await {
            Tried::Refused => self.keep(failure, tried + 1),
            Tried::Passed => {}
            Tried::Raised(_) => tracing::info!(
                "{}: an alert that was refused stands now: {}",
                failure.raise.agent,
                failure.raise.summary
            ),
        }
    }
}

/// How one raise went.
enum Tried {
    /// The alert's identity, none where nothing was raised.
    Raised(Option<String>),
    Refused,
    Passed,
}

/// **The alert raised, bounded** (Spec 2.14). The deadline is read before the
/// raise is polled (Spec 7.2), so a raise still waiting when the bound passes
/// is never sent, and the operations log's line naming no alert agrees with the
/// store, a statement in flight at the bound excepted (Spec 10). One whose bound
/// passed is not tried again: the queue behind it has waited long enough.
async fn raised(store: &Store, raise: &Raise) -> Tried {
    let until = tokio::time::Instant::now() + STORE_BOUND;
    #[cfg(test)]
    hold::bound(Point::Raise, until);
    match deadline::before(store.raise_alert(raise), until).await {
        Ok(Ok(id)) => Tried::Raised(id),
        Ok(Err(e)) => {
            tracing::error!("{}: an alert could not be raised: {e:#}", raise.agent);
            Tried::Refused
        }
        Err(Passed) => {
            tracing::error!(
                "{}: an alert was not raised within {STORE_BOUND:?}",
                raise.agent
            );
            Tried::Passed
        }
    }
}

/// Whether the raise's agent is known to have never declared a grant. Where
/// that cannot be read the answer is no, so the alert is raised.
async fn never_granted(store: &Store, raise: &Raise) -> bool {
    let until = tokio::time::Instant::now() + STORE_BOUND;
    match deadline::before(store.ever_granted(&raise.agent), until).await {
        Ok(Ok(ever)) => !ever,
        Ok(Err(e)) => {
            tracing::error!(
                "{}: whether it ever declared a grant could not be read: {e:#}",
                raise.agent
            );
            false
        }
        Err(Passed) => {
            tracing::error!(
                "{}: whether it ever declared a grant was not read within {STORE_BOUND:?}",
                raise.agent
            );
            false
        }
    }
}

/// **One JSON line per failure**, the file opened per write with append, so
/// a rotation needs no signal. A line that cannot be written is logged at
/// error and the worker goes on.
async fn write_line(path: &PathBuf, failure: &Failure, alert: Option<&str>, quiet: Option<&str>) {
    let mut line = serde_json::json!({
        "time": chrono::Utc::now().to_rfc3339(),
        "agent": failure.raise.agent.as_str(),
        "plane": failure.plane,
        "act": failure.raise.subject,
        "first": failure.raise.first,
        "principal": failure.principal,
        "outcome": failure.outcome,
        "kind": failure.raise.kind.as_str(),
        "summary": failure.raise.summary,
        "reason": failure.reason,
        "alert": alert,
    });
    say_quiet(&mut line, quiet);
    append(path, line).await;
}

/// Why the line's failure raised no alert, where that was decided.
fn say_quiet(line: &mut serde_json::Value, quiet: Option<&str>) {
    if let Some(quiet) = quiet {
        line["quiet"] = quiet.into();
    }
}

/// One line appended to the operations log, a failure logged at error.
async fn append(path: &PathBuf, line: serde_json::Value) {
    if let Err(e) = appended(path, line).await {
        tracing::error!("the operations log could not be written: {e}");
    }
}

/// One line appended to the operations log, or why not.
async fn appended(path: &PathBuf, line: serde_json::Value) -> std::io::Result<()> {
    let mut bytes = line.to_string().into_bytes();
    bytes.push(b'\n');
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await?;
    file.write_all(&bytes).await?;
    file.flush().await
}

/// How often the drainer looks at the inbox with nothing woken it: a
/// restart's rows, and a row whose line or alert failed, are taken again.
const DRAIN_PERIOD: Duration = Duration::from_secs(1);

/// **The inbox's drainer** (Spec 2.14): each entry taken, claimed in a
/// transaction of its own and applied from its durable copy, its alert
/// raised and kept on its row, then its operations-log line written, then
/// the row deleted, all in the claim's transaction, **held to the store's
/// bound**. A line not written backs the row off, its alert kept. A raise
/// that fails, a bound that passes, or a drainer that dies ends the
/// transaction uncommitted: the claim and any raise roll back, the row is
/// backed off by a statement of its own where the drainer still runs, and
/// is due again. The alert is never raised twice; the line is written at
/// least once.
async fn drain(store: Store, log: Option<PathBuf>, alerts: Alerts) {
    loop {
        #[cfg(test)]
        drop(alerts.stall.lock().await);
        let claimed = match tokio::time::timeout(STORE_BOUND, store.claim_entry()).await {
            Ok(Ok(claimed)) => claimed,
            Ok(Err(e)) => {
                tracing::error!("the entries' inbox could not be read: {e:#}");
                None
            }
            Err(_) => {
                tracing::error!("the entries' inbox was not read within {STORE_BOUND:?}");
                None
            }
        };
        let Some(claimed) = claimed else {
            tokio::select! {
                () = alerts.inbox.notified() => {}
                () = tokio::time::sleep(DRAIN_PERIOD) => {}
            }
            continue;
        };
        let inbox_id = claimed.row.inbox_id;
        // **Read before the row's work is polled** (Spec 2.14, 7.2): a row
        // logged as not applied was not committed, so its claim and its
        // raise rolled back and its back-off below finds it standing.
        let until = tokio::time::Instant::now() + STORE_BOUND;
        #[cfg(test)]
        hold::bound(Point::Apply, until);
        let applied = deadline::before(apply(claimed, log.as_ref(), &alerts), until).await;
        let failed = match applied {
            Ok(Ok(())) => false,
            Ok(Err(e)) => {
                tracing::error!("an inbox row ({inbox_id}) was not applied: {e:#}");
                true
            }
            Err(Passed) => {
                tracing::error!("an inbox row ({inbox_id}) was not applied within {STORE_BOUND:?}");
                true
            }
        };
        if failed {
            backed_off(&store, inbox_id).await;
        }
    }
}

/// **A row whose effect failed, backed off**, bounded, the deadline read
/// before the write is polled (Spec 7.2): a back-off logged as not written
/// was not sent, and the row is due again as it stood.
async fn backed_off(store: &Store, inbox_id: i64) {
    let until = tokio::time::Instant::now() + STORE_BOUND;
    #[cfg(test)]
    hold::bound(Point::InboxFailed, until);
    match deadline::before(store.inbox_failed(inbox_id), until).await {
        Ok(Ok(())) => {}
        Ok(Err(e)) => tracing::error!("an inbox row ({inbox_id}) could not be backed off: {e:#}"),
        Err(Passed) => {
            tracing::error!("an inbox row ({inbox_id}) was not backed off within {STORE_BOUND:?}")
        }
    }
}

/// One claimed row applied in its claim's transaction: committed with its
/// effects, or backed off where its line was not written; an error leaves
/// the transaction to roll back.
async fn apply(mut claimed: Claimed, log: Option<&PathBuf>, alerts: &Alerts) -> anyhow::Result<()> {
    #[cfg(test)]
    {
        let poisoned = alerts.poisoned.lock().unwrap().clone();
        if let Some((run, slow)) = poisoned
            && run == claimed.row.run_id
        {
            tokio::time::sleep(slow).await;
            anyhow::bail!("a test fault failed the rows of run {}", claimed.row.run_id);
        }
    }
    let Some(mut effect) = crate::link::listener::entry_effect(&claimed.row) else {
        anyhow::bail!(
            "the row ({} {}) no longer passes the door's check; kept and backed off",
            claimed.row.run_id,
            claimed.row.seq
        );
    };
    // **A prompt of the box's own line names the run that stood then** (Spec
    // 2.14), which the line itself does not.
    if let Some(raise) = &mut effect.raise
        && raise.kind == AlertKind::SavePointMissed
    {
        let at = effect.entry.pointer("/line/wall_ms");
        raise.run = at
            .and_then(|at| at.as_i64())
            .and_then(|at| stood_at(&alerts.runs, &effect.agent, at));
    }
    let mut alert = claimed.row.alert_id.clone();
    if alert.is_none()
        && claimed.row.quiet.is_none()
        && let Some(raise) = &effect.raise
    {
        #[cfg(test)]
        let fail_record = alerts.fail_record.swap(false, Ordering::Relaxed);
        #[cfg(not(test))]
        let fail_record = false;
        alert = claimed.raise(raise, fail_record).await?;
    }
    if let Some(path) = log {
        let mut line = serde_json::json!({
            "time": chrono::Utc::now().to_rfc3339(),
            "agent": effect.agent.as_str(),
            "plane": effect.plane,
            "source": effect.source,
            "own": effect.own,
            "entry": effect.entry,
            "alert": alert,
        });
        say_quiet(&mut line, claimed.row.quiet.as_deref());
        #[cfg(test)]
        let written = if alerts.fail_line.swap(false, Ordering::Relaxed) {
            Err(std::io::Error::other("a test fault failed an entry's line"))
        } else {
            appended(path, line).await
        };
        #[cfg(not(test))]
        let written = appended(path, line).await;
        // **A line not written backs its row off**, its alert kept on the
        // row, to be written at a later try.
        if let Err(e) = written {
            tracing::error!("an entry's operations-log line could not be written: {e}");
            return claimed.failed().await;
        }
    }
    let _ = alerts;
    claimed.done().await
}

/// **The operations log can be appended to**, checked at the server's
/// start, which refuses where it cannot.
pub fn appendable(path: &PathBuf) -> anyhow::Result<()> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map(|_| ())
        .map_err(|e| {
            anyhow::anyhow!(
                "operations_log {} cannot be opened for appending: {e}",
                path.display()
            )
        })
}
