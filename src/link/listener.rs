//! conforms: web-link-refuses-a-credential-not-live-before-the-roster
//! conforms: web-link-identity-is-the-certificates-binding-never-the-roster
//! conforms: web-one-live-connection-per-credential
//! conforms: web-link-state-is-reset-when-the-listener-starts
//! conforms: web-agent-present-only-when-both-planes-match-one-row
//! conforms: web-a-setup-ask-is-refused-while-its-credentials-connection-stands-and-counts-for-nothing-in-presence
//! conforms: web-tuple-is-admins-word-and-never-gate-cons
//! conforms: web-nothing-crosses-the-link-in-the-clear
//! conforms: web-the-servers-asks-are-audited
//! conforms: web-verb-refused-before-an-ask-unless-granted
//! conforms: web-a-bounded-write-is-never-sent-once-its-deadline-has-come
//! conforms: web-a-hellos-admission-is-bounded-from-its-connections-accept-and-leaves-no-live-entry-past-its-deadline
//! conforms: web-a-held-turns-answer-and-the-tables-are-carried-at-version-9
//! conforms: web-a-persons-answer-to-a-held-turn-goes-through-the-held-ask
//! conforms: web-a-held-turn-is-read-from-the-trace-and-cleared-by-its-end
//! conforms: web-a-busy-answer-to-a-held-turn-is-asked-again-until-the-hold-clears
//! conforms: web-link-takes-the-feed-only-where-the-hello-states-it
//! conforms: web-the-catch-is-open-before-a-door-accepts
//! conforms: web-the-not-asked-alert-says-which-bound-passed
//! conforms: web-what-is-no-fault-raises-no-alert-and-is-logged
//!
//! The listener (Spec section 8): the mutual-TLS accept loop, admission
//! under the row's lock, the heartbeat, the incarnations that bind every
//! link-state write to its connection, the asks the server routes to a
//! connector, and the landing of what the admin plane reports (Spec 2.12
//! and the clauses of 7.2 the server enacts). The live window is the seed's
//! server half of `traceview.rs`, one ring per agent.
//!
//! **The live map is mutated under the row's lock on every path**, the
//! admission's install, the teardown's uninstall, and the cleanup after a
//! store error, through `Store::with_row_lock`. The one exception is a
//! store that cannot be reached at all, where the lock cannot be taken and
//! the entry is removed without it and the exception logged, so a
//! credential is not stranded as connected in memory by a database outage.
//! A hello's admission that has not committed by its deadline is that
//! case: the store did not answer within the bound, so the entry its
//! install put in comes out at once and logged, and the refusal does not
//! wait on the lock of a store that has just failed to answer (#151).
//!
//! **A store failure while landing anything on a connection closes it**
//! with a typed refusal, through the normal teardown, the acknowledged
//! position standing at the last success (Spec 7.2). The connector
//! reconnects under the heartbeat's rule, the hello's answer names that
//! position so the replay resends the failed event and everything after,
//! and the admission's `show` is asked again; a pending ask whose answer
//! could not be landed answers an error and never the outcome. So nothing
//! is acknowledged that did not land and no lifecycle update is lost.

use crate::adapters::gate::{GateClose, Request, request_line};
use crate::alerting::{Alerts, Failure};
#[cfg(test)]
use crate::deadline::hold::{self, Point};
use crate::deadline::{self, Passed};
use crate::link::admin_service::{self, KeepAsk, OnFull};
use crate::link::authority::{Authority, fingerprint};
use crate::link::frames::{
    FromClient, KeptPrompt, LaidLoop, Line, LineReader, PAIR_PROTOCOL, Plane, Position, Principal,
    Refusal, SetupAsk, ToClient, TraceFullRefused, TurnFault, UnkeptPrompt, UnknownPrompt,
    VerbFault, VerbOutcome, WireBytes, capability, no_transfer,
};
use crate::link::held_turn::HeldTurnAnswer;
use crate::link::keeping::{self, PersonKeeps};
use crate::link::prompt_box::{PromptBack, PromptInstall, SaveName, SavePoints, SavePointsBack};
use crate::link::register::{
    ConstituentsWrite, CredentialState, Observation, REVOCATION_CHANNEL, TransitionWrite,
    TupleWrite,
};
use crate::link::replay_crossing::{self, Crossings, Moved, ReplayAsk};
use crate::link::state_install::{SchemaLay, StateInstall, TablesInstall};
use crate::link::state_seed::StateSeed;
use crate::store::access::{shared_hold, verbs_granted_in};
use crate::store::alerts::{
    AlertKind, InboxRow, Quiet, Raise, STDERR_BOUND, TakenEntry, bounded as cut,
};
use crate::store::audit::{self, PersonMethod, Target};
use crate::store::identity::session_stands;
use crate::store::program_messages::{AsProgram, Message, NotTaken, program_stands_in};
use crate::store::{AgentId, Store};
use crate::trace_facts::ReplayKind;
use crate::traceview::{TraceEvent, TraceViews};
use chrono::{DateTime, Utc};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, oneshot, watch};
use tokio_rustls::LazyConfigAcceptor;

/// How long a peer has to complete the handshake, and then to say hello. A
/// peer that speaks plaintext never completes the handshake and is dropped
/// here; nothing it sent was read as a frame.
pub(crate) const HANDSHAKE_SECS: u64 = 10;

/// The least silence bound the cadence rule admits: the cadence is the
/// bound divided by four, so a bound under four seconds would have a
/// cadence of zero.
pub const LEAST_SILENCE_SECS: u64 = 4;

/// **The bound on a setup ask's answer from the connection's accept**
/// (Spec 8.3), where the silence bound is longer. The box gives an ask up
/// at `client::ASK_SECS` from its dial, so the listener answers within this
/// of the accept, the handshake, the register's lookup, the admission and
/// the store's answer all inside it, and the box keeps
/// `SETUP_ANSWER_MARGIN_SECS` of its own bound for its dial and its read of
/// the answer.
pub const SETUP_ANSWER_SECS: u64 = 20;

/// What the box keeps of its own bound outside the listener's: its dial
/// before the accept and its read of the answer.
pub const SETUP_ANSWER_MARGIN_SECS: u64 = 10;

/// **At most this many pulls are served at once, across every box** (Spec
/// 8.3): a pull past them is refused `busy`, and the box retries.
pub const TRANSFERS_IN_FLIGHT: usize = 4;

/// **The sweep's backoff on a row it could not read** (#258's review): the
/// first read again after this, each next one after twice the last, to
/// `SWEEP_RETRY_CAP`. A test's run reads again sooner.
#[cfg(not(test))]
const SWEEP_RETRY_BASE: Duration = Duration::from_secs(1);
#[cfg(test)]
const SWEEP_RETRY_BASE: Duration = Duration::from_millis(50);
const SWEEP_RETRY_CAP: Duration = Duration::from_secs(30);

/// **How many times a verb's outcome is written** before its failure is
/// logged, and the first pause between tries, doubled after each: 1, 2 and
/// 4 seconds, all inside the outcome's silence bound and the caller's own
/// deadline. A test's run tries again sooner, at 250, 500 and 1000 ms, long
/// enough that a test can tell a pause kept inside an admission's deadline
/// from one that is not.
const OUTCOME_TRIES: u32 = 4;
#[cfg(not(test))]
const OUTCOME_PAUSE: Duration = Duration::from_secs(1);
#[cfg(test)]
const OUTCOME_PAUSE: Duration = Duration::from_millis(250);

/// **The bound on one of the sweep's reads of the register**, so a store
/// that hangs holds neither the revocation channel nor the retry worker:
/// a read past it counts as one that failed, and is read again.
const SWEEP_READ_BOUND: Duration = Duration::from_secs(10);

/// A row the sweep could not read: the agent, the plane and the
/// credential's fingerprint.
type SweepRow = (AgentId, Plane, String);

/// A duration in whole milliseconds, for an atomic.
fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// **The sweep's retry worker's flag, lowered when the worker ends** by a
/// panic or an early return; disarmed where the worker lowers the flag
/// itself under the rows' lock. **Rows still waiting start a new worker**
/// (#258's third review): a sweep that added rows while this worker ran
/// found the flag up and started none, so the guard starts one.
struct SweepWorker {
    inner: std::sync::Weak<Inner>,
    armed: bool,
}

impl Drop for SweepWorker {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        let waiting = {
            let rows = inner
                .sweep_unread
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.sweep_retrying.store(false, Ordering::Release);
            !rows.is_empty()
        };
        if waiting && tokio::runtime::Handle::try_current().is_ok() {
            inner.retry_unread();
        }
    }
}

/// **The listener's workers' tasks, and whether its stop has begun.**
#[derive(Default)]
struct Workers {
    stopped: bool,
    sweep: Option<tokio::task::JoinHandle<()>>,
    retry: Option<tokio::task::JoinHandle<()>>,
    teardowns: Option<tokio::task::JoinHandle<()>>,
}

impl Workers {
    /// The stop's first step: no worker starts after it, and the running
    /// ones are handed back to be aborted outside the lock.
    fn stop(&mut self) -> Vec<tokio::task::JoinHandle<()>> {
        self.stopped = true;
        [self.sweep.take(), self.retry.take(), self.teardowns.take()]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// **The coalesced sweep's flag, lowered when its task ends**, a panic
/// included; disarmed where the task lowers it itself. A sweep asked for
/// meanwhile starts another, as the retry worker's guard does.
struct SweepRunning {
    inner: std::sync::Weak<Inner>,
    armed: bool,
}

impl Drop for SweepRunning {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let Some(inner) = self.inner.upgrade() else {
            return;
        };
        // Lowered under the workers' lock, as a sweep's own end is; a sweep
        // asked again is started by `request_sweep`, which starts none once
        // the stop has begun.
        let again = {
            let _workers = inner
                .workers
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            inner.sweep_running.store(false, Ordering::SeqCst);
            inner.sweep_again.load(Ordering::SeqCst)
        };
        if again && tokio::runtime::Handle::try_current().is_ok() {
            inner.request_sweep();
        }
    }
}

/// The largest read of a served file before its write: the one buffer a
/// transfer holds, so no file is held in memory.
const TRANSFER_CHUNK: usize = 256 * 1024;

/// **A pull's file, handed to the connection's writer** (Spec 8.3) once
/// its `serving` line is enqueued: the writer takes it only after the
/// frame channel has closed, so the line is the last frame written and no
/// frame lands inside the bytes. The permit is held until the transfer
/// ends.
struct Transfer {
    /// The `serving` line, written first, by `head_by`.
    head: Vec<u8>,
    head_by: tokio::time::Instant,
    /// A test's hold of the line's write.
    #[cfg(test)]
    head_hold: Option<Arc<crate::test_hold::Hold>>,
    /// The cache file, read by position in blocking threads, from `offset`.
    file: Arc<std::fs::File>,
    offset: u64,
    /// The bytes to send, the file's from the offset to its end.
    len: u64,
    /// The cache reads' permits: each read holds one until it returns. The
    /// first chunk's, taken at admission before the `serving` line.
    reads: Arc<tokio::sync::Semaphore>,
    first_read: Option<tokio::sync::OwnedSemaphorePermit>,
    /// A test's hold of each cache read, in its thread, and its count of
    /// the waits for a read permit.
    #[cfg(test)]
    read_hold: Option<Arc<crate::test_hold::Hold>>,
    #[cfg(test)]
    permit_wait: Option<Arc<crate::test_hold::Hold>>,
    done: oneshot::Sender<TransferEnd>,
    _permit: tokio::sync::OwnedSemaphorePermit,
    /// A test's cut, after this many bytes.
    #[cfg(test)]
    cut_at: Option<u64>,
}

/// **How a transfer ended**, for its log line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TransferEnd {
    sent: u64,
    ended: Ended,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Ended {
    /// Every byte written and flushed.
    Complete,
    /// A write did not complete within the silence bound.
    Stalled,
    /// The peer closed, or a write failed.
    PeerGone(String),
    /// The cache file failed a read, or ended before its bytes.
    Unread(String),
    /// The `serving` line was not written by the setup's deadline.
    Late,
    /// A read of the cache file did not return within the bound.
    ReadStalled,
    /// No read permit came free within the bound: earlier reads, stalled,
    /// hold them all.
    ReadsHeld,
}

impl std::fmt::Display for Ended {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Ended::Complete => f.write_str("complete"),
            Ended::Stalled => f.write_str(
                "a chunk was not written, or the last one flushed, within its deadline (the silence bound from the chunk's start, its read included), dropped",
            ),
            Ended::PeerGone(why) => write!(f, "the box went away: {why}"),
            Ended::Unread(why) => write!(f, "the cache file failed: {why}"),
            Ended::Late => f.write_str("the serving line was not written by the setup's deadline"),
            Ended::ReadStalled => f.write_str(
                "a read of the cache file did not return within the silence bound, dropped",
            ),
            Ended::ReadsHeld => f.write_str(
                "no read permit came free within the silence bound, every one held by a stalled read; dropped",
            ),
        }
    }
}

/// **Write a transfer's bytes** on the connection's write half in chunks of
/// at most `TRANSFER_CHUNK`, **each chunk under one deadline, `bound` (the
/// silence bound) from its start**, over its read permit's wait, its read,
/// its write and, after the last, the flush (#258's fourth review): a box
/// that stops reading drops its transfer and lets its slot go.
/// **The `serving` line goes first, by the setup's deadline read before
/// the write is polled** (`deadline::before`, #258's third review), so a
/// writer first polled past the deadline writes nothing. **Each read of
/// the cache is inside its chunk's deadline** (#258's third review): it
/// runs in a blocking thread holding one of the reads' permits until it
/// returns, so a read a stalled disk holds ends the transfer at the
/// deadline, its claim and permit with it, and stalled reads cannot pile
/// past the permits. No deadline covers the whole file.
async fn write_transfer<W: tokio::io::AsyncWrite + Unpin>(
    write: &mut W,
    transfer: Transfer,
    bound: Duration,
) {
    let head = crate::deadline::before(
        async {
            #[cfg(test)]
            if let Some(hold) = &transfer.head_hold {
                hold.pass().await;
            }
            write.write_all(&transfer.head).await
        },
        transfer.head_by,
    )
    .await;
    match head {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            let ended = Ended::PeerGone(e.to_string());
            let _ = transfer.done.send(TransferEnd { sent: 0, ended });
            return;
        }
        Err(_) => {
            let _ = transfer.done.send(TransferEnd {
                sent: 0,
                ended: Ended::Late,
            });
            return;
        }
    }
    let mut buffer = vec![0u8; TRANSFER_CHUNK];
    let mut sent = 0u64;
    let mut first_read = transfer.first_read;
    // **One deadline from each chunk's start to its bytes' delivery** (#258's
    // fourth review): the read permit's wait, the read, the write and, after
    // the last chunk, the flush, so the box, which gives a stream up after
    // a stall of its own bound, never hears nothing for longer than the
    // silence bound while this transfer holds its claim. A file of no bytes
    // has its flush bounded from the line's write.
    let mut by = tokio::time::Instant::now() + bound;
    let ended = loop {
        #[cfg(test)]
        if transfer.cut_at.is_some_and(|cut| sent >= cut) {
            break Ended::PeerGone("cut by the test's lever".to_owned());
        }
        if sent == transfer.len {
            break match tokio::time::timeout_at(by, write.flush()).await {
                Ok(Ok(())) => Ended::Complete,
                Ok(Err(e)) => Ended::PeerGone(e.to_string()),
                Err(_) => Ended::Stalled,
            };
        }
        #[allow(unused_mut)]
        let mut want = usize::try_from(transfer.len - sent)
            .unwrap_or(usize::MAX)
            .min(TRANSFER_CHUNK);
        #[cfg(test)]
        if let Some(cut) = transfer.cut_at {
            want = want.min(usize::try_from(cut - sent).unwrap_or(usize::MAX));
        }
        // A permit an ended transfer's read still holds comes back when that
        // read returns, and a healthy transfer waits for it within the
        // chunk's deadline (the Planner's point 1 of 2026-11-30). The first
        // chunk's permit was taken before the `serving` line.
        by = tokio::time::Instant::now() + bound;
        let read_permit = match first_read.take() {
            Some(permit) => permit,
            None => {
                #[cfg(test)]
                if let Some(wait) = &transfer.permit_wait {
                    wait.pass().await;
                }
                match tokio::time::timeout_at(by, transfer.reads.clone().acquire_owned()).await {
                    Ok(Ok(permit)) => permit,
                    Ok(Err(_)) => break Ended::Unread("the read permits are closed".to_owned()),
                    Err(_) => break Ended::ReadsHeld,
                }
            }
        };
        let file = transfer.file.clone();
        let at = transfer.offset + sent;
        #[cfg(test)]
        let hold = transfer.read_hold.clone();
        let reading = tokio::task::spawn_blocking(move || {
            use std::os::unix::fs::FileExt;
            let _read_permit = read_permit;
            #[cfg(test)]
            if let Some(hold) = hold {
                hold.pass_blocking();
            }
            let read = file.read_at(&mut buffer[..want], at);
            (buffer, read)
        });
        let n = match tokio::time::timeout_at(by, reading).await {
            Ok(Ok((back, read))) => {
                buffer = back;
                match read {
                    Ok(0) => {
                        break Ended::Unread(format!(
                            "it ended after {sent} of {} bytes",
                            transfer.len
                        ));
                    }
                    Ok(n) => n,
                    Err(e) => break Ended::Unread(e.to_string()),
                }
            }
            Ok(Err(e)) => break Ended::Unread(format!("the read did not finish: {e}")),
            Err(_) => break Ended::ReadStalled,
        };
        match tokio::time::timeout_at(by, write.write_all(&buffer[..n])).await {
            Ok(Ok(())) => sent += n as u64,
            Ok(Err(e)) => break Ended::PeerGone(e.to_string()),
            Err(_) => break Ended::Stalled,
        }
    };
    let _ = transfer.done.send(TransferEnd { sent, ended });
}

const _: () = assert!(
    SETUP_ANSWER_SECS + SETUP_ANSWER_MARGIN_SECS <= crate::link::frames::ASK_SECS,
    "a setup ask's answer leaves the box its margin within its own bound"
);

/// **The bound on a hello's admission from the connection's accept** (Spec
/// 8). A connector gives its hello up at `client::HELLO_SECS` from its dial,
/// its handshake and its hello inside that bound, so the listener answers
/// within this of the accept, the handshake, the register's lookup and the
/// admission's commit all inside it, and the connector keeps
/// `HELLO_ANSWER_MARGIN_SECS` of its own bound for its dial and its read of
/// the answer. An admission not committed by then is refused
/// `store_unavailable`, and the connector reconnects on its backoff.
pub const HELLO_ANSWER_SECS: u64 = 7;

/// What a connector keeps of its own hello bound outside the listener's:
/// its dial before the accept and its read of the answer.
pub const HELLO_ANSWER_MARGIN_SECS: u64 = 3;

const _: () = assert!(
    HELLO_ANSWER_SECS + HELLO_ANSWER_MARGIN_SECS <= crate::link::frames::HELLO_SECS,
    "a hello's answer leaves the connector its margin within its own bound"
);

/// **One listener per store, held at the store** (Spec 8): the key of the
/// session-level advisory lock a listener takes before its epoch and
/// reset, and holds for its life on a connection of its own. **A constant
/// of this crate's and never a value from config**, because the point is
/// that every weaver-web process against one store contends for the same
/// lock whatever its config says; two listeners on one store would each
/// admit the same credential, and the second's reset would mark the
/// first's connections disconnected.
pub const LISTENER_LOCK_KEY: i64 = i64::from_be_bytes(*b"weaverwb");

/// **The authority lock** (Spec 8): the key of the session-level advisory
/// lock every verb that mints a credential or replaces the authority holds
/// across its store transaction and its file switch, so a registration
/// cannot mint under an authority a concurrent rotation is retiring and
/// commit fingerprints that die at the next restart. A constant of this
/// crate's for the same reason as the listener's: every process against
/// one store must contend for the same lock whatever its config says. A
/// second key rather than the listener's, since the listener holds its own
/// for its life and a verb must not wait on the server.
pub const AUTHORITY_LOCK_KEY: i64 = i64::from_be_bytes(*b"weaverca");

/// **The re-asks of a door's close** (Spec 2.12, 7.2): where the `show`
/// the server asks at a close of the trace door answers `in_transition`
/// and the door stays closed, it is asked again at most this many times,
/// each `CLOSE_REASK` after the answer before it. Past them the row keeps
/// its transition, dated, and nothing asks again until the next admission
/// or opening of the door.
pub const CLOSE_REASKS: u32 = 3;

/// The gap before each re-ask of a door's close (`CLOSE_REASKS`).
pub const CLOSE_REASK: Duration = Duration::from_secs(5);

/// **The gap before a held turn's answer is asked again on `busy`** (Spec
/// 6.3, 7.10): the service runs one run at a time, and a run that stands
/// while a turn is held is short or ends the hold, so the server asks again
/// until a final answer or the hold clears, within the hold's deadline and
/// 30 s past it (`hold::RETRY_PAST_MS`).
pub const HOLD_REASK: Duration = Duration::from_secs(2);

/// **The `show` asked at a door's close**, while its answer or its re-ask
/// is owed: the ask's id, the re-asks already made, and when the next is
/// due once an answer said `in_transition`.
struct CloseShow {
    id: u64,
    reasks: u32,
    due: Option<tokio::time::Instant>,
}

/// A live connection as the listener holds it: the credential it was
/// admitted on, the write path, the incarnation that every link-state write
/// about it names, the asks it has not answered, and the close the revoking
/// act pulls.
struct LiveConnection {
    fingerprint: String,
    incarnation: i64,
    tx: mpsc::Sender<ToClient>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<FromClient>>>>,
    close: watch::Sender<bool>,
    /// Set by an ask whose enqueue could not complete within the bound,
    /// so the close that follows is named as the peer gone silent.
    silent: Arc<std::sync::atomic::AtomicBool>,
    /// **Set before a close that reads the grants again** (Spec 7.2), so
    /// the close that follows is named [`GRANTS_READ_AGAIN`].
    regrant: Arc<std::sync::atomic::AtomicBool>,
    /// False from the install until the admission committed and the hello
    /// answer was enqueued; an ask treats a not-ready connection as absent,
    /// so no frame of its own enters the ordered channel ahead of the
    /// answer.
    ready: bool,
    /// **On the admin plane, the ceiling this connection's hello declared**
    /// (Spec 8), held with the connection and fixed for its life: every
    /// verb ask is checked against it under the live map's lock, so a
    /// reconnection that narrows the ceiling cannot race an ask. The row's
    /// copy is what surfaces read and never the authorization input.
    ceiling: Option<Arc<BTreeSet<String>>>,
    /// **Whether a close of the trace door asks `show` of this connection**
    /// (Spec 7.2, 8): its ceiling grants `show` and its hello stated
    /// [`capability::CLOSE_SHOW`]. Fixed for its life, and read by the
    /// agent page's line on a state under a closed door.
    close_shows: bool,
    /// **Whether this connection takes the loop's frames** (Spec 7.4, 8):
    /// its hello stated [`capability::LOOP`]. Fixed for its life; a loop's
    /// ask of a connection that did not state it is refused as outside the
    /// ceiling, whatever the ceiling names.
    loops: bool,
    /// **Whether this connection takes gate-con's enrollment frames** (Spec
    /// 7.4, 8): its hello stated [`capability::GATE`], as `loops` is held.
    gates: bool,
    /// **Whether this connection takes the prompt's frames and the save
    /// points** (Spec 7.5, 8): its hello stated [`capability::PROMPT`], as
    /// `loops` is held. A named restore needs it too, though its line,
    /// `restore`, is a lifecycle verb's.
    prompts: bool,
    /// **Whether this connection takes the model's check** (Spec 7.6, 8):
    /// its hello stated [`capability::CHECK`], which admin-con states only
    /// where its service opened at the operator contract's version 5, as
    /// `loops` is held. A check asked of one that did not is refused as
    /// outside what it carries, whatever the ceiling names.
    checks: bool,
    /// **Whether this connection takes the state's seed** (Spec 7.5, 8): its
    /// hello stated [`capability::SEED`], which admin-con states only where
    /// its service opened at the operator contract's version 6, as `loops`
    /// is held. A seed asked of one that did not is refused as outside what
    /// it carries, whatever the ceiling names.
    seeds: bool,
    /// **Whether this connection takes the move's two frames** (Spec 7.9,
    /// 8): its hello stated [`capability::MOVE`], which admin-con states
    /// only where its service opened at the operator contract's version 8,
    /// as `loops` is held. A lay or an install asked of one that did not is
    /// refused as outside what it carries, whatever the ceiling names, and
    /// on one that did the prompt's install is judged by the ceiling on
    /// `install-state`, the line admin-con runs it on.
    moves: bool,
    /// **Whether this connection takes a held turn's answer** (the
    /// contract's section 8.17): its hello stated [`capability::HOLD`],
    /// which admin-con states only where its service opened at the operator
    /// contract's version 9, as `loops` is held. An answer asked of one that
    /// did not is refused as outside what it carries, whatever the ceiling
    /// names.
    holds: bool,
    /// **Whether this connection takes a channel's conversation** (Spec
    /// 7.12): its hello stated [`capability::CONVERSATION`], as `holds` is
    /// held.
    conversations: bool,
    /// **Whether this connection takes the loops by name, their list and
    /// a removal** (Spec 7.12): its hello stated [`capability::NAMED`],
    /// which admin-con states only where its service opened at the operator
    /// contract's version 10, as `holds` is held. An install or a read
    /// naming a loop or a cap, a list or a removal asked of one that did
    /// not is refused as outside what it carries, whatever the ceiling
    /// names, since one built before the names would drop them and lay
    /// `default`.
    named: bool,
    /// **Whether this connection takes a replay** (Spec 7.16): its hello
    /// stated [`capability::REPLAY`], which admin-con states only where its
    /// service opened at the operator contract's version 13, as `holds` is
    /// held.
    replays: bool,
    /// **Whether it takes one that plays on** (Spec 7.16): its hello stated
    /// [`capability::PLAY_ON`], which admin-con states beside `replay`.
    plays_on: bool,
    /// **Whether this connection takes what the agent keeps** (Spec 7.13): its
    /// hello stated [`capability::KEEP`], which admin-con states only where
    /// its service opened at the operator contract's version 14.
    keeps_points: bool,
    /// **Whether this gate connection takes a turn's names** (Spec 8): its
    /// hello stated [`capability::LINE_NAMES`], as each does that came with a
    /// gate that takes them.
    names: bool,
    /// **The replays' streams on their way over this connection** (Spec
    /// 7.16), gone with it.
    crossings: Crossings,
    /// **Whether this connection takes `trace_full`** (Spec 7.11): its hello
    /// stated [`capability::FEED`], as `loops` is held.
    feeds: bool,
    /// **Whether this admin connection takes a transfer** (Spec 8.3): its
    /// hello stated [`capability::TRANSFER`]. Fixed for its life.
    takes_transfer: bool,
    /// **Why it takes none**, the hello's `no_transfer` word where it gave
    /// one of [`no_transfer::ALL`].
    no_transfer: Option<String>,
    /// **The uid gate-con runs as** (Spec 6.6, 8): its hello's `uid`, on the
    /// gate plane alone; none from a gate-con built before it.
    uid: Option<u32>,
    /// **Set under the live map's lock when the teardown begins** (Spec
    /// 8.3), before the transfer's loss is taken: a transfer is never asked
    /// of a connection whose teardown has begun, so no transfer can be
    /// bound to an incarnation whose loss was already taken and wait out
    /// its bound.
    torn: bool,
    /// **Each verb ask's record, by its ask** (Spec 2.13, 7.2): the verb
    /// asked and its first record, where the ask is audited. The
    /// connection task's own, filled before the frame enters the channel
    /// and taken by the answer the frame's id names, which is checked
    /// against it, so an answer is matched to its own ask and record only.
    /// It goes with the connection, and an entry still in it then is a
    /// first record with no second, the audit's "unknown".
    asks: Asks,
    /// **Each person's verb from its check to its enqueue** (Spec 2.13),
    /// the claims the hold of a second identical ask reads beside `asks`:
    /// claimed under the live map's lock at the check and moved into `asks`
    /// under it at the enqueue, so a second ask finds the first in one map
    /// or the other and never in neither. Never drained into an alert: an
    /// ask still claimed has sent no frame.
    claims: Claims,
    /// The places of `PERSON_SLOTS` on this connection.
    person_slots: Arc<tokio::sync::Semaphore>,
    /// **When the server last read a frame from this connection**, any
    /// frame, heartbeats included (Spec 2.14): in memory alone, never
    /// written per heartbeat, for the surfaces' "last heard".
    heard: Arc<Mutex<std::time::Instant>>,
}

impl LiveConnection {
    /// **The admin lines this connection can carry**, by the capabilities
    /// its hello stated, each read as an ask's check reads it: the eight
    /// lifecycle verbs, then each group its capability tells of. A line
    /// outside this set is not declared by the next hello of the same
    /// admin-con, whatever the grants.
    fn carried_lines(&self) -> Vec<&'static str> {
        use crate::link::admin_service as service;
        // Version 0 names the eight alone.
        let mut lines = service::lines(0);
        let groups: [(bool, &[&str]); 10] = [
            (self.loops, &service::LOOP_LINES),
            (self.gates, &service::GATE_LINES),
            (self.prompts, &service::PROMPT_LINES),
            // `seed` also seeds the state, under its own capability.
            (self.seeds && !self.prompts, &["seed"]),
            (self.checks, &service::CHECK_LINES),
            (self.moves, &service::MOVE_LINES),
            (self.named, &service::NAMED_LINES),
            (self.replays, &service::REPLAY_LINES),
            (self.keeps_points, &service::KEEP_LINES),
            (
                self.holds,
                &["release-turn", "refuse-turn", "install-tables"],
            ),
        ];
        for (carried, group) in groups {
            if carried {
                lines.extend_from_slice(group);
            }
        }
        // The last of version 9's four has a capability of its own.
        if self.conversations {
            lines.push("set-conversation");
        }
        lines
    }

    /// **Whether the connection takes new work**: admitted, and no close
    /// to read the grants again asked of it (Spec 7.2; CodeRabbit on
    /// #433), since that close ends the connection at its teardown and
    /// work taken in between would end lost or of unknown outcome. Every
    /// site that places a frame, a held ask or a transfer on a connection
    /// finds it by this.
    fn takes_work(&self) -> bool {
        self.ready && !self.regrant.load(Ordering::Relaxed)
    }
}

/// What the connection holds of one verb ask until its answer.
struct Asked {
    verb: String,
    first: Option<String>,
    /// The act's principal, `server` or a person's `pe-`, for an alert's
    /// operations-log line.
    principal: String,
    /// When the server took the ask, which a held second ask names.
    at: DateTime<Utc>,
    /// **What the answer must name** (Spec 7.4): an install's digest and
    /// size, an enrollment's request or its adoption; nothing for any other
    /// ask.
    expects: Expect,
    /// **Whose save point its `ok` outcome keeps** (Spec 7.9, 7.12): the
    /// tables' install, the state's install and its seed; written with the
    /// outcome by the connection that took the answer, never by the waiter.
    keeps: Option<audit::SavePointOf>,
}

/// **What an ask's answer at exit 0 must name beyond the verb's shape**
/// (Spec 7.4), checked at the door.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Expect {
    Nothing,
    /// `loop_installed`, naming the digest and the size sent.
    Installed(String, usize),
    /// `gate_request`, naming a certificate request in PEM.
    GateRequest,
    /// `gate_adopted`, naming the connection's agent and its identity and
    /// a digest.
    GateAdopted,
    /// `prompt_seeded`, naming the digest and the length sent and a save
    /// point.
    Seeded(String, usize),
    /// `save_points`, its lines of the contract's shape.
    SavePoints,
    /// `restore_named`, whose `name` or `save_point` is the value asked.
    RestoredNamed(String),
    /// `save_points_kept`, the state after the ask, or `save_point_not_here`.
    Keeps(KeepAsk),
    /// `state_seeded`, naming the prompt's digest and length sent, a save
    /// point, and each entry's key, digest and length, in the order sent.
    StateSeeded {
        prompt: (String, i32),
        entries: Vec<(String, String, i32)>,
    },
    /// `schema_laid`, naming the digest, the length, the version and the
    /// origin sent, and whether it stood already.
    Laid {
        sha256: String,
        bytes: usize,
        version: u64,
        origin: String,
    },
    /// `turn_released` for a release and `turn_refused` for a refusal,
    /// naming the run and the turn sent (the contract's section 8.17).
    HeldAnswered {
        kind: &'static str,
        run: String,
        turn: String,
    },
    /// `loop_installed`, naming the digest and the size sent, and the loop
    /// and cap asked, 8 where none was (Spec 7.12; section 8.9).
    InstalledNamed {
        sha256: String,
        size: usize,
        name: String,
        max_decodes: u64,
    },
    /// A read of the loop named, whose laid loop names it (Spec 7.12).
    ReadNamed(String),
    /// A list of the laid loops (Spec 7.12): a `loop` frame carrying
    /// `loops`, never a laid loop or none.
    Listed,
    /// `loop_removed`, naming the loop asked (Spec 7.12; section 8.9).
    Removed(String),
    /// `conversation_kept`, naming the channel and the conversation sent
    /// and `at` of `next_turn` or `next_load` (Spec 7.12; section 8.19).
    ConversationKept(ConversationSet),
    /// `tables_installed`, naming the digest and the size sent and a save
    /// point (Spec 7.12; section 8.18).
    TablesInstalled(String, usize),
    /// `replaying`, naming the session and the source sent, the second
    /// trace's run and the turns to feed (Spec 7.16; section 8.21). One that
    /// plays on stands under its source's own session (section 8.21.1).
    Replaying {
        source: crate::link::replay::Source,
        session: String,
        plays_on: bool,
    },
}

/// The connection's map from an ask's id to its record.
type Asks = Arc<Mutex<HashMap<u64, Asked>>>;

/// **A person's verb claimed on its connection**, from its check to its
/// enqueue: its verb, its person, when the server took it, and its first
/// record once that is durable.
struct Claimed {
    verb: String,
    person: String,
    at: DateTime<Utc>,
    first: Option<String>,
}

/// The connection's map from an ask's id to its claim.
type Claims = Arc<Mutex<HashMap<u64, Claimed>>>;

/// **The claim's guard** (Spec 2.13): whatever ends the ask before its
/// enqueue, a refusal, a lost connection or the bound, takes its claim off
/// the connection, so a hold never outlives the ask it holds for. At the
/// enqueue the claim moves into `asks`, and the guard's removal then finds
/// nothing.
struct Claim {
    claims: Claims,
    id: u64,
}

impl Claim {
    /// The claim's first record, durable: a second ask held from now names
    /// it.
    fn recorded(&self, first: &str) {
        if let Some(claimed) = self.claims.lock().unwrap().get_mut(&self.id) {
            claimed.first = Some(first.to_owned());
        }
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.claims.lock().unwrap().remove(&self.id);
    }
}

/// The connection's map from an ask's id to its asker's reply.
type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<FromClient>>>>;

/// **From an ask's first record to its frame in the channel** (Spec 2.13):
/// whatever ends the ask in between, an error or its future dropped while
/// the send waits on a full channel, removes the ask's entries and answers
/// its first record `failed`, since the frame never left. Armed by the
/// record step before the record's insert and disarmed only once the send
/// has completed; the one cleanup of `Inner::ask` and `ask_show` alike.
/// **Drop cannot await**, so the outcome's write is spawned, held to the
/// silence bound, and waits on the first's outcome lock for its insert's
/// transaction to end (`Store::audit_unsent`).
struct Unsent {
    id: u64,
    agent: AgentId,
    first: Option<String>,
    store: Store,
    silence: Duration,
    pending: Option<Pending>,
    asks: Option<Asks>,
    armed: bool,
}

impl Unsent {
    /// The frame is in the channel: the ask's entries now belong to its
    /// answer, and its first to the outcome the answer writes.
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for Unsent {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        if let Some(pending) = &self.pending {
            pending.lock().unwrap().remove(&self.id);
        }
        if let Some(asks) = &self.asks {
            asks.lock().unwrap().remove(&self.id);
        }
        let Some(first) = self.first.take() else {
            return;
        };
        let (store, silence, agent) = (self.store.clone(), self.silence, self.agent.clone());
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::error!("{agent}: no runtime to answer {first} failed, its frame never sent");
            return;
        };
        runtime.spawn(async move {
            // **Read before the write is polled** (Spec 7.2), so a `failed`
            // outcome still waiting when the bound passes is never sent.
            let until = tokio::time::Instant::now() + silence;
            #[cfg(test)]
            hold::bound(Point::Unsent, until);
            match deadline::before(store.audit_unsent(&first), until).await {
                Ok(Ok(true)) => {}
                Ok(Ok(false)) => {
                    tracing::info!("{agent}: {first} never landed, so it has no outcome to answer")
                }
                Ok(Err(e)) => tracing::error!(
                    "{agent}: the failed outcome of {first}, its frame never sent, could not be written: {e:#}"
                ),
                Err(Passed) => tracing::error!(
                    "{agent}: the failed outcome of {first}, its frame never sent, was not written within {silence:?}"
                ),
            }
        });
    }
}

/// **Who claims a verb on its connection** (Spec 2.13): the ask, its person
/// and when the server took it.
struct Claimant<'a> {
    ask: u64,
    person: &'a str,
    at: DateTime<Utc>,
}

/// Why an ask did not reach a connection.
#[derive(Debug)]
enum AskError {
    /// No ready connection on the plane, or the ask could not be enqueued
    /// on it: nothing left the server.
    NotConnected,
    /// The ask was enqueued on the connection, and the connection ended
    /// before an answer came back.
    Unanswered,
    /// The verb is outside the connection's ceiling: refused on the server
    /// before any frame left it (Spec 8).
    OutsideCeiling(Vec<String>),
    /// The verb's first record could not be written: nothing was asked.
    Audit,
}

/// Why a verb was not answered with an outcome.
#[derive(Debug)]
pub enum VerbError {
    /// No admin-con is connected for this agent: the verb never left the
    /// server.
    NotConnected,
    /// **The verb was sent and never answered: its outcome is unknown
    /// here.** The connection ended with the verb in flight, and it may
    /// have run on the box, which `toddwbucy/WeaverAgent#60` makes
    /// dangerous to guess about. admin's trace and its next `show` hold
    /// the outcome. It is never "not connected", which would say the verb
    /// did not run.
    Unanswered,
    /// The verb is outside the ceiling the connection declared; refused on
    /// the server before any frame left it (Spec 8).
    OutsideCeiling { verb: String, ceiling: Vec<String> },
    /// admin-con's typed reason it did not run the verb.
    Fault(VerbFault),
    /// **The server asks `show` only** (Spec 2.13): any other verb asked
    /// as the server is refused before any frame leaves, as one refusal
    /// record.
    ServerAsksShowOnly { verb: String },
    /// **The audit could not record the ask**, its first record or its
    /// refusal: the server's failure, and nothing was asked.
    Audit,
    /// The person holds no grant on the agent, or their session no longer
    /// stands: refused with one record, and answered to them as an agent
    /// that does not exist.
    NoGrant,
    /// The person's grants on the agent do not carry the verb: refused
    /// with one record.
    NotGranted { verb: String },
    /// The connection ended after the first record and before the frame
    /// left: nothing was asked, and the first is answered `failed`.
    Lost,
    /// The store could not be read or written for the ask: the server's
    /// failure, and nothing was asked.
    Server(String),
    /// The connection's slots for persons' asks are all taken: refused
    /// with one record.
    Busy,
    /// The ask did not reach its enqueue within its bound, a store or a
    /// queue of asks too slow: the server's failure, and nothing was asked.
    Stalled,
    /// **The ask did not reach its enqueue by its asker's deadline** (Spec
    /// 2.17), the bound the hooks' door gives an act, where that came
    /// before the listener's own silence bound: nothing was asked. Its own
    /// refusal, so the alert and the log line say which bound passed and
    /// do not read as a store or a queue the listener's bound found slow
    /// (#517).
    PastAskersDeadline,
    /// **A refusal pressed after this release was sent before it** (Spec
    /// 7.10): the release was not sent, and its first is answered `failed`.
    Overtaken,
    /// **The first message of a talk that plays on waits still** (Spec 6.8):
    /// this turn was not sent before it, and its first is answered `failed`.
    FirstWaits,
    /// **The agent is in another talk than the one the person's page showed**
    /// (Spec 6.6): the turn was not sent, and its first is answered `failed`.
    OtherTalk(OtherTalk),
    /// **A program's message was not taken** (Spec 2.18), by its number, the
    /// one under way or the day's count: nothing was sent, and the ask's
    /// first is answered `failed`.
    NotTaken(NotTaken),
    /// The server is taking no more asks now, or none more of this
    /// person's: nothing was asked and nothing recorded.
    Shed,
    /// **The same person's same verb on the agent is in flight** (Spec
    /// 2.13): held by the console with one refusal record, no frame sent,
    /// naming when the first was taken and its first record (none while
    /// that record is still being written).
    AlreadyAsked {
        verb: String,
        at: DateTime<Utc>,
        first: Option<String>,
    },
    /// **A `load` held for the model's check** (Spec 6.2; the operator's
    /// ruling of 2026-12-10, Q2): the agent has never loaded and its
    /// tuple's latest check is not `model_checked` at exit 0. Refused with
    /// one record, naming the setup whose Confirm page runs the check.
    CheckOwed { setup: String },
}

impl std::fmt::Display for VerbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VerbError::NotConnected => write!(f, "no admin-con is connected for this agent"),
            VerbError::Unanswered => write!(
                f,
                "the verb was sent and the connection ended before its answer came back: its outcome is unknown here, and admin's trace and its next show hold it"
            ),
            VerbError::OutsideCeiling { verb, ceiling } => write!(
                f,
                "{verb} is outside the ceiling admin-con declared ({}), so it was not asked",
                if ceiling.is_empty() {
                    "empty".to_owned()
                } else {
                    ceiling.join(", ")
                }
            ),
            VerbError::Fault(fault) => write!(f, "{}: {}", fault.kind, fault.message),
            VerbError::ServerAsksShowOnly { verb } => write!(
                f,
                "the server asks show only, so {verb} was refused and not asked"
            ),
            VerbError::Audit => write!(
                f,
                "the audit could not record the ask, so nothing was asked"
            ),
            VerbError::NoGrant => write!(f, "no grant on the agent"),
            VerbError::NotGranted { verb } => {
                write!(f, "the roles held on the agent do not carry {verb}")
            }
            VerbError::Lost => write!(
                f,
                "the connection ended before the verb left; it was not asked"
            ),
            VerbError::Server(why) => write!(f, "the server could not ask: {why}"),
            VerbError::Busy => write!(
                f,
                "admin-con's slots for persons' asks are all taken; ask again"
            ),
            VerbError::Stalled => write!(
                f,
                "the ask was not made within its bound; nothing was asked"
            ),
            VerbError::PastAskersDeadline => write!(
                f,
                "the ask was not made by its asker's deadline, which came before the server's own bound; nothing was asked"
            ),
            VerbError::Overtaken => write!(
                f,
                "a refusal pressed since was sent first, so the release was not sent"
            ),
            VerbError::FirstWaits => f.write_str(FIRST_WAITS),
            VerbError::OtherTalk(other) => f.write_str(other.said()),
            VerbError::NotTaken(refused) => refused.fmt(f),
            VerbError::Shed => write!(
                f,
                "the server is taking no more asks now; nothing was asked, ask again"
            ),
            VerbError::AlreadyAsked { verb, at, first } => write!(
                f,
                "{verb} was already asked at {}, {}, and is not yet answered: this ask was not sent",
                at.format("%Y-%m-%d %H:%M:%S UTC"),
                match first {
                    Some(first) => format!("recorded as {first}"),
                    None => "its record still being written".to_owned(),
                }
            ),
            VerbError::CheckOwed { setup } => write!(
                f,
                "the model's check is owed: this agent has not loaded, and its tuple's latest check has not answered model_checked, so load was not asked; run Check the model on the setup's Confirm page, /setup/{setup}/confirm"
            ),
        }
    }
}

impl std::error::Error for VerbError {}

/// **The longest certificate request a `gate_request` answer names**: the
/// 16 KiB `gate-con request` prints its line within (the operator
/// contract's section 8.11).
const GATE_REQUEST_BOUND: usize = 16 * 1024;

/// **What a person asks of an agent** (Spec 2.13): a lifecycle verb on the
/// admin plane, or a turn on the gate plane. One mechanism serves both;
/// what differs is the verb the person's grant must carry (`turn` for a
/// turn), the plane, the ceiling (a verb's alone: none applies to a turn,
/// the gate's own admission being the box's), and the frame.
#[derive(Debug)]
pub enum Act {
    Verb(String),
    Turn(TurnText),
    /// **The agent's wire file, installed from a saved version** (Spec 7.4).
    InstallLoop(LoopInstall),
    /// **The agent's wire file, read back** (Spec 7.4).
    ReadLoop,
    /// **Gate-con's key and request made on the box** (Spec 7.4), at the
    /// loop's install.
    GateRequest,
    /// **The console's answer adopted into gate-con's config** (Spec 7.4).
    GateAdopt(GateAnswer),
    /// **The agent's system prompt, installed** (Spec 7.5), by `seed`.
    InstallPrompt(PromptInstall),
    /// **The prompt the next load seats, read back** (Spec 7.5), by
    /// `read-prompt`.
    ReadPrompt,
    /// **The save points a load can restore, listed** (Spec 7.5), by
    /// `list-save-points`, in a `verb` frame.
    SavePoints,
    /// **The save point the next load restores, named** (Spec 7.5), by
    /// `restore`.
    RestoreNamed(SaveName),
    /// **The agent's state, seeded** (Spec 6.4, 7.5): the system prompt and
    /// every live entry's head in one `seed_state`, by `seed`.
    SeedState(StateSeed),
    /// **The agent's schema, laid** (Spec 6.4, 7.9): the staged version's
    /// file, its queries proved, in one `lay_schema`, by `lay-schema`.
    LaySchema(SchemaLay),
    /// **The agent's state, installed** (Spec 6.4, 7.9): the seed's frame
    /// with each table of the version laid as one entry of its rows, in one
    /// `install_state`, by `install-state`.
    InstallState(StateInstall),
    /// **A held turn released or refused** (the operator contract's section
    /// 8.17): the answer, and the run and turn the trace's `Held` record
    /// names, in one `held_turn`, by `release-turn` or `refuse-turn`.
    HeldTurn(HeldTurnAnswer, u64),
    /// **A laid loop read back by name** (Spec 7.12; the contract's section
    /// 8.9, version 10), by `read-loop`, the name checked when it was made.
    ReadNamedLoop(LoopName),
    /// **The laid loops, listed** (Spec 7.12; section 8.9, version 10),
    /// under `read-loop`'s grant.
    ListLoops,
    /// **One laid loop, removed** (Spec 7.12; section 8.9, version 10), by
    /// `remove-loop`, the name checked when it was made; and the request a
    /// session staged that the person's Remove was asked from, if any (Spec
    /// 2.17), which the removal's record beside its first names.
    RemoveLoop(LoopName, Option<String>),
    /// **A channel's conversation, set or cleared** (Spec 7.12; section
    /// 8.19, version 9), by `set-conversation`.
    SetConversation(ConversationSet),
    /// **The tables installed alone** (Spec 7.12; section 8.18, version 9),
    /// by `install-tables`.
    InstallTables(TablesInstall),
    /// **A recorded run fed to the agent again** (Spec 7.16; section 8.21,
    /// version 13), by `replay`: the ask alone, its stream after it in parts.
    Replay(ReplayAsk),
    /// **What the agent keeps** (Spec 7.13; section 8.22, version 14), by
    /// `keep-save-points`: the number of save points, or a person's mark.
    KeepSavePoints(PersonKeeps),
}

/// **A channel's conversation to set** (Spec 7.12; the contract's section
/// 8.19): the `routes` row's position, 0 to 2^53 - 1, and the conversation,
/// 1 to 64 bytes of ASCII letters, digits, `.`, `_` and `-`, or none to
/// clear it. Checked when it is made, before any record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationSet {
    channel: u64,
    conversation: Option<String>,
}

impl ConversationSet {
    /// The set of `channel` to `conversation`, or why not.
    pub fn new(channel: u64, conversation: Option<&str>) -> Result<Self, String> {
        if channel > crate::link::admin_service::CHANNEL_MAX {
            return Err(format!("the channel {channel} passes 2^53 - 1"));
        }
        if let Some(c) = conversation
            && !crate::link::admin_service::is_conversation(c)
        {
            return Err(
                "the conversation is not 1 to 64 bytes of ASCII letters, digits, ., _ and -".into(),
            );
        }
        Ok(Self {
            channel,
            conversation: conversation.map(str::to_owned),
        })
    }

    /// The channel, a `routes` row's position.
    pub fn channel(&self) -> u64 {
        self.channel
    }

    /// The conversation, none where the set clears the channel.
    pub fn conversation(&self) -> Option<&str> {
        self.conversation.as_deref()
    }
}

/// **A loop's name, checked** (Spec 7.12; the contract's section 8.9):
/// 1 to 64 bytes of `a` to `z`, `0` to `9` and `-`, never `wires`. Its one
/// constructor is the check, so an act that carries one carries a name the
/// check took (#471).
///
/// A name cannot be built around the check, and the compiler says so:
///
/// ```compile_fail,E0423
/// use weaver_web::link::listener::{Act, LoopName};
/// let _ = Act::RemoveLoop(LoopName("wires".to_owned()), None);
/// ```
///
/// Nor can an act carry an unchecked string:
///
/// ```compile_fail,E0308
/// use weaver_web::link::listener::Act;
/// let _ = Act::ReadNamedLoop("wires".to_owned());
/// ```
///
/// The same acts built through the check compile, which is the pin's
/// other half:
///
/// ```
/// use weaver_web::link::listener::{Act, LoopName};
/// let _ = Act::RemoveLoop(LoopName::new("triage").unwrap(), None);
/// let _ = Act::ReadNamedLoop(LoopName::new("triage").unwrap());
/// assert!(LoopName::new("wires").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopName(String);

impl LoopName {
    /// The name, or why it is not one.
    pub fn new(name: &str) -> Result<Self, String> {
        if crate::link::admin_service::is_loop_name(name) {
            Ok(Self(name.to_owned()))
        } else {
            Err(format!(
                "{name:?} is not 1 to 64 bytes of a to z, 0 to 9 and -, other than wires"
            ))
        }
    }

    /// The name as checked.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// **The capability an act needs of its connection beyond its line** (Spec
/// 7.5, 7.9, 8): version 4's asks need `prompt`, the state's seed `seed`,
/// the move's two `move`, a held turn's answer `hold`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Needs {
    Prompt,
    Seed,
    Move,
    Hold,
    /// A loop by name, a cap, the list or a removal (Spec 7.12).
    Named,
    /// A channel's conversation (Spec 7.12).
    Conversation,
    /// A replay (Spec 7.16), and one that plays on.
    Replay,
    PlayOn,
    /// What the agent keeps (Spec 7.13).
    Keep,
}

/// **The console's answer to gate-con's request** (Spec 7.4, 8.2): the
/// answer file's bytes and their digest, checked against each other when
/// it is made. It holds certificates alone; its `Debug` names its size.
pub struct GateAnswer {
    sha256: String,
    bytes: Vec<u8>,
}

impl GateAnswer {
    /// The answer of `bytes`, or why not: outside 1 to 65,536 bytes.
    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        let bound = crate::link::admin_service::GATE_ANSWER_BOUND;
        if bytes.is_empty() || bytes.len() > bound {
            return Err(format!(
                "the answer is {} bytes, outside 1 to {bound}",
                bytes.len()
            ));
        }
        Ok(Self {
            sha256: crate::link::admin_service::sha256_hex(&bytes),
            bytes,
        })
    }
}

impl std::fmt::Debug for GateAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "GateAnswer({} bytes, sha256 {})",
            self.bytes.len(),
            self.sha256
        )
    }
}

/// **A saved version's wire file, to install** (Spec 7.4): the version's
/// identity, the digest and the bytes, checked against each other when it
/// is made. The bytes go into the frame alone, never a record, a log line
/// or an error, and its `Debug` names their size alone.
pub struct LoopInstall {
    loop_id: String,
    sha256: String,
    bytes: Vec<u8>,
    /// The loop's name and cap where the install names either (Spec
    /// 7.12), else `default` at the default cap.
    name: Option<String>,
    max_decodes: Option<u64>,
    /// **The request a session staged that the person's Install was asked
    /// from** (Spec 2.17), which the install's record names; none for an
    /// install from the loops' forms.
    request: Option<String>,
}

impl LoopInstall {
    /// The install of the saved version `loop_id`, or why not: an identity
    /// of another shape, bytes outside 1 to 262,144, or bytes whose digest
    /// is not `sha256`. Checked before any record, since the console's
    /// saved version is what names them.
    pub fn new(loop_id: &str, sha256: &str, bytes: Vec<u8>) -> Result<Self, String> {
        let shaped = loop_id.len() == 19
            && loop_id.starts_with("lp-")
            && loop_id[3..]
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !shaped {
            return Err(format!("{loop_id} names no saved version"));
        }
        if bytes.is_empty() || bytes.len() > crate::link::admin_service::LOOP_BOUND {
            return Err(format!(
                "the wire file is {} bytes, outside 1 to {}",
                bytes.len(),
                crate::link::admin_service::LOOP_BOUND
            ));
        }
        if crate::link::admin_service::sha256_hex(&bytes) != sha256 {
            return Err(format!("the wire file's digest is not {sha256}"));
        }
        Ok(Self {
            loop_id: loop_id.to_owned(),
            sha256: sha256.to_owned(),
            bytes,
            name: None,
            max_decodes: None,
            request: None,
        })
    }

    /// **The install asked from the request `request`** (Spec 2.17), or
    /// why not: an identity of another shape. The install's record names it,
    /// and the store checks the request is the agent's install request
    /// asking this version, name and cap.
    pub fn from_request(mut self, request: &str) -> Result<Self, String> {
        if !crate::store::loop_request::is_request_id(request) {
            return Err(format!("{request} names no request"));
        }
        self.request = Some(request.to_owned());
        Ok(self)
    }

    /// **The install laid as the loop `name`, with its decode cap** (Spec
    /// 7.12; the contract's section 8.9, version 10), or why not: a name
    /// out of 8.9's grammar, or a cap outside 1 to 63. Asked only of a
    /// connection that stated `named`.
    pub fn named(mut self, name: &str, max_decodes: Option<u64>) -> Result<Self, String> {
        self.name = Some(LoopName::new(name)?.0);
        if let Some(cap) = max_decodes
            && !crate::link::admin_service::MAX_DECODES.contains(&cap)
        {
            return Err(format!("the cap {cap} is outside 1 to 63"));
        }
        self.max_decodes = max_decodes;
        Ok(self)
    }

    /// Whether the install names a loop or a cap.
    fn is_named(&self) -> bool {
        self.name.is_some() || self.max_decodes.is_some()
    }

    /// The saved version's identity.
    pub fn loop_id(&self) -> &str {
        &self.loop_id
    }

    /// The saved version's digest.
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

impl std::fmt::Debug for LoopInstall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "LoopInstall({}, {}, {} bytes)",
            self.loop_id,
            self.sha256,
            self.bytes.len()
        )
    }
}

/// **What a read of the loop found** (Spec 7.4), the server's digest check
/// passed: the loop laid, none laid, or admin's refusal, which says why a
/// load would refuse.
#[derive(Debug, Clone)]
pub enum LoopBack {
    /// The loop laid; where the service named them (version 10), its name
    /// and decode cap.
    Laid {
        sha256: String,
        laid: String,
        bytes: Vec<u8>,
        name: Option<String>,
        max_decodes: Option<u64>,
    },
    None,
    Refused(VerbOutcome),
}

/// **What a list of the loops found** (Spec 7.12), checked at the door:
/// the laid loops in name order, or admin's refusal.
#[derive(Debug, Clone)]
pub enum LoopsBack {
    Listed(Vec<crate::link::admin_service::ListedLoop>),
    Refused(VerbOutcome),
}

/// **A turn's text, which goes into its frame and nowhere else** (Spec
/// 2.13: the agent's trace on its box is the record of what was said): not
/// the audit, not a log line, not an error. Its `Debug` names no part of it.
pub struct TurnText {
    text: String,
    /// It is the message that every other one waits for ([`FirstWaits`]).
    first: bool,
    /// The program's message it is, where a program sends it.
    message: Option<Message>,
    /// The run of the talk that the person's page showed, where it knew one.
    shown: Option<String>,
}

/// **What the agent's gate says of a line that names a run which does not
/// serve** (`weaver-gate-world-contract` section 2): no turn opened.
const FOR_ANOTHER_RUN: &str = "the line is meant for another run";

/// Whether the agent's gate gave a message back, since another run serves.
pub(crate) fn for_another_run(close: &GateClose) -> bool {
    close.kind == "refused" && close.reason.as_deref() == Some(FOR_ANOTHER_RUN)
}

/// **The name of a conversation, as the agent's memory keeps it** (Spec 8): a
/// talk is one run, so it is the run's name in the letters that the gate's line
/// takes, or its digest where that is too long.
fn conversation_of(run: &str) -> String {
    let plain = |c: char| match c {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' => c,
        _ => '.',
    };
    match run.len() {
        1..=CONVERSATION_MOST => run.chars().map(plain).collect(),
        _ => crate::link::admin_service::sha256_hex(run.as_bytes()),
    }
}

/// The longest name of a conversation that the gate takes, and of a run.
const CONVERSATION_MOST: usize = 64;
const RUN_MOST: usize = 128;

/// **Whether a turn's text fits the gate's line**, with the longest names that
/// may go beside it, so that the answer is the same for every agent.
pub(crate) fn fits_the_line(text: &str) -> bool {
    let longest = |most| Some("x".repeat(most));
    let request = Request {
        text: text.to_owned(),
        conversation: longest(CONVERSATION_MOST),
        person: longest(CONVERSATION_MOST),
        run: longest(RUN_MOST),
    };
    request_line(&request).is_ok()
}

/// **What the agent is in instead of the talk that a page showed.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OtherTalk {
    /// A talk that plays on from an earlier turn, by its run.
    PlaysOn(String),
    /// Another run of its own.
    Another(String),
    /// A replay, which takes no message.
    Replays,
    /// None whose name is known.
    NotKnown,
}

impl OtherTalk {
    /// The run that is loaded, where its name is known.
    pub(crate) fn run(&self) -> Option<&str> {
        match self {
            OtherTalk::PlaysOn(run) | OtherTalk::Another(run) => Some(run),
            OtherTalk::Replays | OtherTalk::NotKnown => None,
        }
    }

    fn said(&self) -> &'static str {
        match self {
            OtherTalk::PlaysOn(_) => {
                "Your message was not sent. A fork stands on this agent now, a talk that goes on from an earlier turn, and your page showed another one. Send it again to say it in the fork."
            }
            OtherTalk::Another(_) => {
                "Your message was not sent. The agent was loaded again since you opened this page, so it would go to a new talk. Send it again to say it there."
            }
            OtherTalk::Replays => {
                "Your message was not sent. This agent goes through the turns of an earlier talk again now, so it takes no message."
            }
            OtherTalk::NotKnown => {
                "Your message was not sent. Which talk the agent is in is not known at this moment, and it may not be the one that this page shows. Load this page again before you send it."
            }
        }
    }
}

impl TurnText {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            first: false,
            message: None,
            shown: None,
        }
    }

    /// **A person's message, from a page that showed the talk of `run`**: it is
    /// sent into that talk and into no other.
    pub(crate) fn of_page(text: impl Into<String>, run: Option<String>) -> Self {
        Self {
            shown: run,
            ..Self::new(text)
        }
    }

    /// **A program's message** (Spec 2.18), which gets a row of its own.
    pub(crate) fn of_program(text: impl Into<String>, message: Message) -> Self {
        Self {
            message: Some(message),
            ..Self::new(text)
        }
    }

    /// **The first message of a talk that plays on**, the talk of `run`, by
    /// whoever keeps the others waiting for it.
    pub(crate) fn first(text: impl Into<String>, run: Option<String>, _waits: &FirstWaits) -> Self {
        Self {
            first: true,
            shown: run,
            ..Self::new(text)
        }
    }
}

impl TurnText {
    /// **The frame, with the names of who asks and of the talk** (Spec 8):
    /// `person` is given where gate-con takes names, and the other two where
    /// the run is known that the message is meant for.
    fn frame(self, id: u64, person: Option<&str>) -> ToClient {
        let of = self.message.map(|message| message.run).or(self.shown);
        let run = of.filter(|run| person.is_some() && run.len() <= RUN_MOST);
        ToClient::Turn {
            id,
            text: self.text,
            conversation: run.as_deref().map(conversation_of),
            person: person.map(str::to_owned),
            run,
        }
    }
}

impl std::fmt::Debug for TurnText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TurnText(..)")
    }
}

impl Act {
    /// The program's message it is, where it is one.
    fn message(&self) -> Option<&Message> {
        match self {
            Act::Turn(turn) => turn.message.as_ref(),
            _ => None,
        }
    }

    /// The plane the act goes on.
    fn plane(&self) -> Plane {
        match self {
            Act::Verb(_)
            | Act::InstallLoop(_)
            | Act::ReadLoop
            | Act::GateRequest
            | Act::GateAdopt(_)
            | Act::InstallPrompt(_)
            | Act::ReadPrompt
            | Act::SavePoints
            | Act::RestoreNamed(_)
            | Act::SeedState(_)
            | Act::LaySchema(_)
            | Act::InstallState(_)
            | Act::HeldTurn(..)
            | Act::ReadNamedLoop(_)
            | Act::ListLoops
            | Act::RemoveLoop(..)
            | Act::SetConversation(_)
            | Act::InstallTables(_)
            | Act::Replay(_)
            | Act::KeepSavePoints(_) => Plane::Admin,
            Act::Turn(_) => Plane::Gate,
        }
    }

    /// **Whose save point the act's `ok` outcome keeps** (Spec 7.9, 7.12),
    /// for the acts whose answer at exit 0 names one this server keeps.
    fn keeps(&self) -> Option<audit::SavePointOf> {
        match self {
            Act::InstallTables(_) => Some(audit::SavePointOf::Tables),
            Act::InstallState(_) => Some(audit::SavePointOf::StateInstall),
            Act::SeedState(_) => Some(audit::SavePointOf::StateSeed),
            _ => None,
        }
    }

    /// **What the answer must name**, kept with its ask so its answer is
    /// checked against it (Spec 7.4).
    fn expects(&self) -> Expect {
        match self {
            Act::InstallLoop(install) if install.is_named() => Expect::InstalledNamed {
                sha256: install.sha256.clone(),
                size: install.bytes.len(),
                name: install
                    .name
                    .clone()
                    .unwrap_or_else(|| crate::link::admin_service::DEFAULT_LOOP.to_owned()),
                max_decodes: install.max_decodes.unwrap_or(8),
            },
            Act::InstallLoop(install) => {
                Expect::Installed(install.sha256.clone(), install.bytes.len())
            }
            Act::ReadNamedLoop(name) => Expect::ReadNamed(name.0.clone()),
            Act::ListLoops => Expect::Listed,
            Act::RemoveLoop(name, _) => Expect::Removed(name.0.clone()),
            Act::SetConversation(set) => Expect::ConversationKept(set.clone()),
            Act::InstallTables(install) => {
                Expect::TablesInstalled(install.sha256.clone(), install.bytes.len())
            }
            Act::Replay(ask) => Expect::Replaying {
                source: ask.source(),
                session: ask.stream().stands_under().to_owned(),
                plays_on: ask.plays_on(),
            },
            Act::KeepSavePoints(keeps) => Expect::Keeps(keeps.ask().clone()),
            Act::GateRequest => Expect::GateRequest,
            Act::GateAdopt(_) => Expect::GateAdopted,
            Act::InstallPrompt(install) => {
                Expect::Seeded(install.sha256.clone(), install.bytes.len())
            }
            Act::SavePoints => Expect::SavePoints,
            Act::RestoreNamed(name) => Expect::RestoredNamed(name.as_str().to_owned()),
            Act::SeedState(seed) => {
                let (_, sha256, bytes) = seed.prompt();
                Expect::StateSeeded {
                    prompt: (sha256.to_owned(), bytes),
                    entries: seed
                        .entries()
                        .iter()
                        .map(|e| (e.key.clone(), e.sha256.clone(), e.bytes))
                        .collect(),
                }
            }
            Act::LaySchema(lay) => Expect::Laid {
                sha256: lay.sha256.clone(),
                bytes: lay.bytes.len(),
                version: lay.version,
                origin: lay.version_id.clone(),
            },
            Act::HeldTurn(held, _) => Expect::HeldAnswered {
                kind: match held.answer {
                    crate::link::admin_service::HeldAnswer::Release => "turn_released",
                    crate::link::admin_service::HeldAnswer::Refuse => "turn_refused",
                },
                run: held.run.clone(),
                turn: held.turn.clone(),
            },
            // **An install is answered as a seed** (the contract's section
            // 8.16): `state_seeded`, each entry as sent, a table's among them.
            Act::InstallState(install) => {
                let (_, sha256, bytes) = install.prompt();
                Expect::StateSeeded {
                    prompt: (sha256.to_owned(), bytes),
                    entries: install
                        .entries()
                        .iter()
                        .map(|e| (e.key.clone(), e.sha256.clone(), e.bytes))
                        .collect(),
                }
            }
            _ => Expect::Nothing,
        }
    }

    /// **Whether the act is a generic verb naming a line version 4 asks by
    /// its own act** (Spec 7.5): `seed`, `read-prompt` and
    /// `list-save-points` go only as their typed acts, which check the
    /// capability and the answer's shape, as version 8's `lay-schema` and
    /// `install-state` do (Spec 7.9), and version 9's three lines (the
    /// contract's sections 8.17 and 8.18). A plain `restore` stays a verb.
    fn is_typed_line_as_verb(&self) -> bool {
        matches!(self, Act::Verb(verb) if matches!(verb.as_str(), "seed" | "read-prompt" | "list-save-points" | "lay-schema" | "install-state" | "release-turn" | "refuse-turn" | "install-tables" | "set-conversation" | "remove-loop" | "replay" | "keep-save-points"))
    }

    /// **The capability the act needs** (Spec 7.5, 8): version 4's acts are
    /// asked only of a connection that stated `prompt`, a named restore
    /// among them though its line is `restore`'s; the state's seed only of
    /// one that stated `seed`, though its line is `seed`, as an install's
    /// is.
    fn needs(&self) -> Option<Needs> {
        match self {
            Act::InstallPrompt(_) | Act::ReadPrompt | Act::SavePoints | Act::RestoreNamed(_) => {
                Some(Needs::Prompt)
            }
            Act::SeedState(_) => Some(Needs::Seed),
            Act::LaySchema(_) | Act::InstallState(_) => Some(Needs::Move),
            Act::HeldTurn(..) | Act::InstallTables(_) => Some(Needs::Hold),
            Act::InstallLoop(install) if install.is_named() => Some(Needs::Named),
            Act::ReadNamedLoop(_) | Act::ListLoops | Act::RemoveLoop(..) => Some(Needs::Named),
            Act::SetConversation(_) => Some(Needs::Conversation),
            Act::Replay(ask) if ask.plays_on() => Some(Needs::PlayOn),
            Act::Replay(_) => Some(Needs::Replay),
            Act::KeepSavePoints(_) => Some(Needs::Keep),
            _ => None,
        }
    }

    /// **The record beside the act's first**, where it carries what the
    /// first does not (Spec 7.4, 7.5, 2.13): an install's version, digest
    /// and size; a seed's digest and length, never its text; a named
    /// restore's save point.
    fn beside(&self) -> Option<Beside> {
        match self {
            Act::InstallLoop(install) => Some(Beside::Loop {
                loop_id: install.loop_id.clone(),
                sha256: install.sha256.clone(),
                bytes: install.bytes.len(),
                name: install.name.clone(),
                max_decodes: install.max_decodes,
                request: install.request.clone(),
            }),
            Act::RemoveLoop(name, request) => Some(Beside::Removal {
                name: name.0.clone(),
                request: request.clone(),
            }),
            Act::SetConversation(set) => Some(Beside::Conversation(set.clone())),
            Act::InstallTables(install) => Some(Beside::Tables {
                laid: install.laid_version_id().to_owned(),
                entries: install.entries().to_vec(),
            }),
            Act::InstallPrompt(install) => Some(Beside::Prompt {
                sha256: install.sha256.clone(),
                bytes: install.bytes.len(),
            }),
            Act::RestoreNamed(name) => Some(Beside::Restore {
                save_point: name.as_str().to_owned(),
            }),
            Act::SeedState(seed) => {
                let (version, sha256, bytes) = seed.prompt();
                Some(Beside::State {
                    prompt: (version, sha256.to_owned(), bytes),
                    entries: seed.entries().to_vec(),
                })
            }
            Act::LaySchema(lay) => Some(Beside::Lay {
                version_id: lay.version_id.clone(),
                version: lay.version,
                sha256: lay.sha256.clone(),
                bytes: lay.bytes.len(),
            }),
            Act::InstallState(install) => {
                let (version, sha256, bytes) = install.prompt();
                Some(Beside::Install {
                    laid: install.laid_version_id().to_owned(),
                    prompt: (version, sha256.to_owned(), bytes),
                    entries: install.entries().to_vec(),
                })
            }
            Act::HeldTurn(held, _) => Some(Beside::Held(held.clone())),
            Act::Replay(ask) => Some(Beside::Replay(ask.clone())),
            Act::KeepSavePoints(keeps) => Some(Beside::Keep(keeps.ask().clone())),
            _ => None,
        }
    }

    /// **The line asked**, which is the first record's action and what the
    /// answer must name: the verb, `turn`, or a loop's or an enrollment's
    /// line.
    fn line(&self) -> &str {
        match self {
            Act::Verb(verb) => verb,
            Act::Turn(_) => "turn",
            Act::InstallLoop(_) => "install-loop",
            Act::ReadLoop => "read-loop",
            Act::GateRequest => "gate-request",
            Act::GateAdopt(_) => "gate-adopt",
            Act::InstallPrompt(_) => "seed",
            Act::ReadPrompt => "read-prompt",
            Act::SavePoints => "list-save-points",
            Act::RestoreNamed(_) => "restore",
            Act::SeedState(_) => "seed",
            Act::LaySchema(_) => "lay-schema",
            Act::InstallState(_) => "install-state",
            Act::HeldTurn(held, _) => held.line(),
            Act::ReadNamedLoop(_) | Act::ListLoops => "read-loop",
            Act::RemoveLoop(..) => "remove-loop",
            Act::SetConversation(_) => "set-conversation",
            Act::InstallTables(_) => "install-tables",
            Act::Replay(_) => "replay",
            Act::KeepSavePoints(_) => keeping::LINE,
        }
    }

    /// **The verb the person's grant must carry**: the line, except that
    /// gate-con's enrollment is the loop's install's last act (Spec 7.4,
    /// 2.13), so its two lines are carried by `install-loop` and no role
    /// names them.
    fn granted(&self) -> &str {
        match self {
            Act::GateRequest | Act::GateAdopt(_) => "install-loop",
            _ => self.line(),
        }
    }

    /// The verb the connection's ceiling must grant: the line; none for a
    /// turn.
    fn ceilinged(&self) -> Option<&str> {
        match self {
            Act::Turn(_) => None,
            _ => Some(self.line()),
        }
    }

    /// The act's frame: a verb names its person by `pe-` identity, a claim
    /// the box never reads; a turn carries its text, which it alone does, and
    /// its three names where gate-con takes them (`names`).
    fn frame(self, id: u64, person_id: &str, names: bool) -> ToClient {
        match self {
            Act::Verb(verb) => ToClient::Verb {
                id,
                verb,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
            },
            Act::Turn(turn) => turn.frame(id, names.then_some(person_id)),
            Act::InstallLoop(LoopInstall {
                sha256,
                bytes,
                name,
                max_decodes,
                ..
            }) => ToClient::InstallLoop {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                bytes: WireBytes::of(&bytes),
                name,
                max_decodes,
            },
            Act::ReadLoop => ToClient::ReadLoop {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                name: None,
            },
            Act::ReadNamedLoop(name) => ToClient::ReadLoop {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                name: Some(name.0),
            },
            Act::ListLoops => ToClient::ListLoops {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
            },
            Act::RemoveLoop(name, _) => ToClient::RemoveLoop {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                name: name.0,
            },
            Act::SetConversation(ConversationSet {
                channel,
                conversation,
            }) => ToClient::SetConversation {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                channel,
                conversation,
            },
            Act::InstallTables(TablesInstall { sha256, bytes, .. }) => ToClient::InstallTables {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                bytes: WireBytes::of(&bytes),
            },
            Act::Replay(ask) => ask.frame(
                id,
                Principal::Person {
                    person_id: person_id.to_owned(),
                },
            ),
            Act::KeepSavePoints(keeps) => keep_frame(
                id,
                Principal::Person {
                    person_id: person_id.to_owned(),
                },
                keeps.ask().clone(),
            ),
            Act::GateRequest => ToClient::GateRequest {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
            },
            Act::GateAdopt(GateAnswer { sha256, bytes }) => ToClient::GateAdopt {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                bytes: WireBytes::of(&bytes),
            },
            Act::InstallPrompt(PromptInstall { sha256, bytes }) => ToClient::InstallPrompt {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                bytes: WireBytes::of(&bytes),
            },
            Act::ReadPrompt => ToClient::ReadPrompt {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
            },
            Act::SeedState(StateSeed { sha256, bytes, .. }) => ToClient::SeedState {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                bytes: WireBytes::of(&bytes),
            },
            Act::LaySchema(SchemaLay {
                version_id,
                version,
                sha256,
                bytes,
                ..
            }) => ToClient::LaySchema {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                version,
                origin: version_id,
                bytes: WireBytes::of(&bytes),
            },
            Act::InstallState(StateInstall { sha256, bytes, .. }) => ToClient::InstallState {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                sha256,
                bytes: WireBytes::of(&bytes),
            },
            Act::HeldTurn(HeldTurnAnswer { answer, run, turn }, _) => ToClient::HeldTurn {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                answer,
                run,
                turn,
            },
            // **The listing rides a `verb` frame** (Spec 7.5): it carries
            // nothing beside its line.
            Act::SavePoints => ToClient::Verb {
                id,
                verb: "list-save-points".to_owned(),
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
            },
            Act::RestoreNamed(name) => ToClient::RestoreNamed {
                id,
                principal: Principal::Person {
                    person_id: person_id.to_owned(),
                },
                save_point: name.as_str().to_owned(),
            },
        }
    }
}

/// **A record beside an act's first** (Spec 7.4, 7.5, 2.13), written after
/// the first and before the frame.
enum Beside {
    Loop {
        loop_id: String,
        sha256: String,
        bytes: usize,
        name: Option<String>,
        max_decodes: Option<u64>,
        /// The request the install was asked from (Spec 2.17).
        request: Option<String>,
    },
    /// A loop's removal: its name, and the request it was asked from.
    Removal {
        name: String,
        request: Option<String>,
    },
    /// A channel's conversation set.
    Conversation(ConversationSet),
    /// The tables' install: the version laid and each table sent.
    Tables {
        laid: String,
        entries: Vec<crate::link::state_install::TablesEntry>,
    },
    Prompt {
        sha256: String,
        bytes: usize,
    },
    Restore {
        save_point: String,
    },
    State {
        prompt: (i64, String, i32),
        entries: Vec<crate::store::state::SeedEntry>,
    },
    Lay {
        version_id: String,
        version: u64,
        sha256: String,
        bytes: usize,
    },
    Install {
        laid: String,
        prompt: (i64, String, i32),
        entries: Vec<crate::link::state_install::InstallEntry>,
    },
    /// A held turn's answer: the line, and the run and turn it names.
    Held(HeldTurnAnswer),
    /// A replay: the run and the turn, the second trace's name, and the
    /// stream's size and digest, never its text.
    Replay(ReplayAsk),
    /// What the agent is to keep: the number, or the mark.
    Keep(KeepAsk),
}

/// The one frame of a [`KeepAsk`].
fn keep_frame(id: u64, principal: Principal, asked: KeepAsk) -> ToClient {
    let (mut keep, mut mark, mut unmark) = (None, None, None);
    match asked {
        KeepAsk::Keep(number) => keep = Some(number),
        KeepAsk::Mark(put) => mark = Some(put),
        KeepAsk::Unmark(off) => unmark = Some(off),
    }
    ToClient::KeepSavePoints {
        id,
        principal,
        keep,
        mark,
        unmark,
    }
}

/// **What a person's answer to a held turn came to** within the page's
/// wait (Spec 6.3, 7.10).
#[derive(Debug)]
pub enum HoldAsked {
    /// The first answer that is not `busy`, or a refusal, as it came.
    Answered(Result<VerbOutcome, VerbError>),
    /// The service answered `busy` and the server asks again past the
    /// page's wait.
    AskingAgain,
    /// The service answered `busy` while another press asks again for the
    /// same hold, the answer it asks: the same answer, or a refusal, which a
    /// release does not take the place of.
    AlreadyAsking(crate::link::admin_service::HeldAnswer),
    /// The hold cleared while its answer was asked again.
    Cleared,
    /// A refusal pressed since took this release's place, and the server
    /// asks it again instead.
    Superseded(crate::link::admin_service::HeldAnswer),
}

/// **What an answer to a held turn says, kept on the hold** for its panel:
/// the outcome's `kind`, or the refusal's words.
fn hold_said(asked: &Result<VerbOutcome, VerbError>) -> String {
    match asked {
        Ok(outcome) => match outcome
            .answer
            .as_ref()
            .and_then(|a| a.get("kind"))
            .and_then(|k| k.as_str())
        {
            Some(kind) => kind.to_owned(),
            None => format!("an answer at exit {:?}", outcome.exit_code),
        },
        Err(VerbError::Fault(f)) => f.kind.clone(),
        Err(e) => e.to_string(),
    }
}

/// **Who asks a verb through the server** (Spec 2.13): the session that
/// asks and its person, checked again under the ask's hold.
#[derive(Debug, Clone)]
pub struct Asker {
    /// Whose grants the ask stands on: the person who asks, or the owner of
    /// the program that does.
    pub person_id: String,
    pub through: Through,
}

/// **What the ask came through**, which says what is checked again under its
/// hold and whose record it is.
#[derive(Debug, Clone)]
pub enum Through {
    /// A browser's session, by its row.
    Session(i64),
    /// **A hooks session's ask** (Spec 2.17), by its claimed session: the
    /// person asks through the hooks' door and holds no browser session.
    /// Their enabled flag stands in for the session's check.
    Hooks(String),
    /// **A program's ask, by its key** (Spec 2.18). It asks a turn and
    /// nothing else.
    Program(AsProgram),
}

impl Asker {
    pub fn session(session_id: i64, person_id: String) -> Asker {
        Asker {
            person_id,
            through: Through::Session(session_id),
        }
    }

    /// The asker of a program's ask, its owner the person.
    pub(crate) fn program(owner: &str, asks: AsProgram) -> Asker {
        Asker {
            person_id: owner.to_owned(),
            through: Through::Program(asks),
        }
    }

    /// The browser's session it came through, where it did.
    pub fn session_id(&self) -> Option<i64> {
        match self.through {
            Through::Session(id) => Some(id),
            Through::Hooks(_) | Through::Program(_) => None,
        }
    }

    /// The asker of a hooks session's ask, by its person and claimed
    /// session.
    pub fn hooks(person_id: &str, session: &str) -> Asker {
        Asker {
            person_id: person_id.to_owned(),
            through: Through::Hooks(session.to_owned()),
        }
    }

    /// The ask's principal in the audit.
    pub fn principal(&self) -> audit::Principal<'_> {
        match &self.through {
            Through::Session(_) => audit::Principal::Person {
                person_id: &self.person_id,
                method: PersonMethod::Session,
            },
            Through::Hooks(session) => audit::Principal::Hooks {
                person_id: &self.person_id,
                session,
            },
            Through::Program(asks) => audit::Principal::Program {
                owner: &self.person_id,
                program: &asks.program,
            },
        }
    }
}

/// **A person's verb in the channel**, its first record durable before it:
/// the record's identity, and the answer to wait for. Waiting is the
/// caller's alone and bounds nothing of the ask; the outcome is written at
/// the answer whatever the caller does.
pub struct Enqueued {
    pub first: String,
    /// When the server took the ask, which the page names past its wait.
    pub at: DateTime<Utc>,
    /// **The fingerprint of the connection the ask was enqueued on**, read
    /// under the live map's lock where its reply was placed: the answer
    /// comes from that credential's connection alone, so a write that
    /// rests on the answer compares this, and not a row read before it,
    /// with the row under its lock (Spec 8.2).
    pub over: String,
    verb: String,
    reply: oneshot::Receiver<FromClient>,
    _unask: Unask,
}

impl Enqueued {
    /// admin's answer, or why there is none.
    pub async fn answer(self) -> Result<VerbOutcome, VerbError> {
        match self.reply.await {
            Ok(FromClient::Verb {
                outcome: Some(o), ..
            }) => Ok(o),
            Ok(FromClient::Verb { error: Some(e), .. }) => Err(VerbError::Fault(e)),
            Ok(_) => Err(VerbError::NotConnected),
            Err(_) => Err(VerbError::Unanswered),
        }
    }

    /// **What a read of the loop found**, or why there is none (Spec 7.4):
    /// the frame was checked at the door, the digest included, so the bytes
    /// decode here as they did there.
    pub async fn loop_read(self) -> Result<LoopBack, VerbError> {
        match self.reply.await {
            Ok(FromClient::Loop {
                laid: Some(laid), ..
            }) => match laid.bytes.decode() {
                Ok(bytes) => Ok(LoopBack::Laid {
                    sha256: laid.sha256,
                    laid: laid.laid,
                    bytes,
                    name: laid.name,
                    max_decodes: laid.max_decodes,
                }),
                Err(why) => Err(VerbError::Server(why.to_owned())),
            },
            Ok(FromClient::Loop { none: true, .. }) => Ok(LoopBack::None),
            Ok(FromClient::Loop {
                outcome: Some(o), ..
            }) => Ok(LoopBack::Refused(o)),
            Ok(FromClient::Loop { error: Some(e), .. }) => Err(VerbError::Fault(e)),
            Ok(_) => Err(VerbError::NotConnected),
            Err(_) => Err(VerbError::Unanswered),
        }
    }

    /// **What a list of the loops found**, or why there is none (Spec
    /// 7.12): the frame was checked at the door, the list's shape included.
    pub async fn loops_read(self) -> Result<LoopsBack, VerbError> {
        match self.reply.await {
            Ok(FromClient::Loop {
                loops: Some(loops), ..
            }) => Ok(LoopsBack::Listed(loops)),
            Ok(FromClient::Loop {
                outcome: Some(o), ..
            }) => Ok(LoopsBack::Refused(o)),
            Ok(FromClient::Loop { error: Some(e), .. }) => Err(VerbError::Fault(e)),
            Ok(_) => Err(VerbError::NotConnected),
            Err(_) => Err(VerbError::Unanswered),
        }
    }

    /// **What a read of the prompt found**, or why there is none (Spec
    /// 7.5): the frame was checked at the door, the digest and UTF-8
    /// included, so the text decodes here as it did there.
    pub async fn prompt_read(self) -> Result<PromptBack, VerbError> {
        match self.reply.await {
            Ok(FromClient::Prompt {
                kept: Some(kept), ..
            }) => {
                let KeptPrompt {
                    sha256,
                    save_point,
                    bytes,
                } = *kept;
                match bytes.decode().map(String::from_utf8) {
                    Ok(Ok(text)) => Ok(PromptBack::Kept {
                        sha256,
                        save_point,
                        text,
                    }),
                    Ok(Err(_)) => Err(VerbError::Server("the kept prompt is not UTF-8".into())),
                    Err(why) => Err(VerbError::Server(why.to_owned())),
                }
            }
            Ok(FromClient::Prompt { none: true, .. }) => Ok(PromptBack::None),
            Ok(FromClient::Prompt {
                unkept: Some(unkept),
                ..
            }) => Ok(PromptBack::Unkept {
                sha256: unkept.sha256,
                save_point: unkept.save_point,
            }),
            Ok(FromClient::Prompt {
                unknown: Some(unknown),
                ..
            }) => Ok(PromptBack::Unknown {
                save_point: unknown.save_point,
            }),
            Ok(FromClient::Prompt {
                outcome: Some(o), ..
            }) => Ok(PromptBack::Refused(o)),
            Ok(FromClient::Prompt { error: Some(e), .. }) => Err(VerbError::Fault(e)),
            Ok(_) => Err(VerbError::NotConnected),
            Err(_) => Err(VerbError::Unanswered),
        }
    }

    /// **What a listing of the save points found**, or why there is none
    /// (Spec 7.5): at exit 0 the lines, judged at the door and read again
    /// here; admin's refusal at exit 1.
    pub async fn save_points(self) -> Result<SavePointsBack, VerbError> {
        SavePointsBack::of(self.answer().await?)
    }

    /// The gate's close of a turn, or why there is none.
    pub async fn close(self) -> Result<GateClose, TurnError> {
        match self.reply.await {
            Ok(FromClient::Turn { close: Some(c), .. }) => Ok(c),
            Ok(FromClient::Turn { error: Some(e), .. }) => Err(TurnError::Gate(e)),
            Ok(_) => Err(TurnError::NotConnected),
            Err(_) => Err(TurnError::Unanswered),
        }
    }

    /// The verb asked, or `turn`.
    pub fn verb(&self) -> &str {
        &self.verb
    }
}

/// **A cancelled ask removes its own entry**: run when the asker's wait is
/// dropped, under the pending map's own lock, so a hung connector that still
/// heartbeats does not collect one entry per cancelled ask. An answered ask
/// finds it gone.
struct Unask(Pending, u64);

/// **An ask in the channel** ([`Inner::enqueue`]): its first record, where
/// it is audited, and its answer's receiver with the guard that takes it
/// out of the pending map.
struct AskEnqueued {
    first: Option<String>,
    reply: oneshot::Receiver<FromClient>,
    _unask: Unask,
}

/// **The server's `trace_full`, by its action's name** (Spec 7.11).
pub const TRACE_FULL: &str = "trace_full";

/// **How long the server waits for a `trace_full`'s answer** (Spec 7.11):
/// admin-con's bound and a margin for the link. Past it the ask is written
/// not confirmed, and an answer that comes later still lands.
pub const TRACE_FULL_WAIT: Duration =
    Duration::from_secs(crate::link::frames::TRACE_FULL_BOUND.as_secs() + 5);

/// **What one `trace_full` asks** (Spec 7.11), read under the agent's
/// order lock: the store's values; the store's `on_full` alone, after a
/// size refused against the ceiling; or a read, after a cleared size stood
/// in by the ceiling was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TraceFullAsks {
    Stored,
    OnFullAlone,
    Read,
}

/// **What a `trace_full` came to** (Spec 7.11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceFullLanded {
    Answered(admin_service::TraceFull),
    Refused(TraceFullRefused),
    /// No answer came, or admin-con answered a fault: why.
    Unconfirmed(String),
}

impl Drop for Unask {
    fn drop(&mut self) {
        self.0.lock().unwrap().remove(&self.1);
    }
}

/// **How many persons' asks hold the identity exclusion at once.** A held
/// ask keeps one of the store's connections for its hold and takes a second
/// for its first record's insert or its refusal's record, so with every
/// connection held by a hold no insert could be had, and the asks would
/// wait together to the pool's own timeout: eight persons asking at once
/// against the store's eight connections. Three held asks take at most six
/// and leave two for every other writer. An ask waits for its place after
/// its slot is reserved and before its hold, a wait on other asks' store
/// writes and never on a peer; a lifecycle verb is a person's rare act.
const HELD_ASKS: usize = 3;

/// **How many persons' asks the server holds outstanding at once**, from
/// their admission to the end of their task, on every agent. An ask's task
/// is detached so a dropped request cannot cut it, and detached work is
/// admitted against a bound before it is detached: past this the server
/// takes no more asks until some end, so a client posting and disconnecting
/// faster than the held asks drain piles nothing up. Each outstanding ask
/// lives at most two silence bounds and holds a few kilobytes; sixty-four is
/// four connections' worth of `PERSON_SLOTS`, far past what persons asking
/// verbs by hand ever hold at once.
const OUTSTANDING_ASKS: usize = 64;

/// **One person's share of `OUTSTANDING_ASKS`**, so one session cannot
/// starve every other person's verbs: a person asks a verb at a time from
/// a page, and four covers a few tabs with a slow agent behind them, while
/// sixteen persons at their share still fit.
const PERSON_SHARE: usize = 4;

/// **An ask admitted against `OUTSTANDING_ASKS` and its person's share**,
/// taken before its task is detached and carried into it, released when
/// the task ends. `Listener::ask_as_person` takes one, so no person's ask
/// is detached without it.
pub struct Admission {
    _slot: tokio::sync::OwnedSemaphorePermit,
    shares: Arc<Mutex<HashMap<String, usize>>>,
    person: String,
}

impl Drop for Admission {
    fn drop(&mut self) {
        let mut shares = self.shares.lock().unwrap();
        if let Some(held) = shares.get_mut(&self.person) {
            *held -= 1;
            if *held == 0 {
                shares.remove(&self.person);
            }
        }
    }
}

/// **How many persons' asks may hold a slot on one connection at once**,
/// from their reservation to their enqueue. A slot is capacity only the
/// peer can drain, and the write channel holds 64 frames: persons' asks
/// parked on the server's own waits (a place among `HELD_ASKS`, the store)
/// with their slots held would otherwise fill it, and the connection task's
/// own frames, the `landed` that ends admin-con's hold and an opening's
/// `show`, would time out as a silent peer and close a healthy connection.
/// **As many as admin-con's own queue holds** (`admin_con::VERB_QUEUE`,
/// 16), so the server never refuses as busy an ask admin-con would still
/// take, and forty-eight frames stay for the server's own. An ask past the
/// cap takes no slot and decides nothing: it goes into the hold like one
/// with no connection, where the grant is checked first, and is refused as
/// busy.
const PERSON_SLOTS: usize = crate::link::frames::VERB_QUEUE;

/// What an ask's reservation found.
enum Slot {
    /// A slot on the connection, and the incarnation it is on.
    Reserved(Reserved),
    /// The connection's persons' slots are all taken.
    Busy,
    /// No ready connection, or none whose channel took a reservation.
    None,
}

/// A slot reserved on a connection, its place among `PERSON_SLOTS`, and
/// the incarnation it is on.
struct Reserved {
    incarnation: i64,
    permit: mpsc::OwnedPermit<ToClient>,
    _place: tokio::sync::OwnedSemaphorePermit,
}

/// Where a test may stop a person's ask (`Listener::pause_ask_at`).
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskPoint {
    /// The slot reserved, the hold not yet taken.
    BeforeHold,
    /// Under the hold, the grants about to be read, inside the deadline.
    AtGrants,
    /// Under the hold, a refusal's record about to be written.
    AtRefusal,
    /// Under the hold, the first record durable, the frame not yet sent.
    UnderHold,
    /// Not an ask's: a connection's teardown written and its row released,
    /// its in-flight acts not yet raised.
    AfterTeardown,
    /// Not an ask's: an admin connection's teardown past its transfer's
    /// loss, its live entry not yet removed.
    AfterTransferLoss,
    /// Not an ask's: a run ended on the feed, its agent's row about to be
    /// read.
    AtRunsEnd,
}

/// What is said of a turn that would go before the first message of a talk that
/// plays on.
pub(crate) const FIRST_WAITS: &str = "this agent goes back to an earlier turn of a talk, so it takes no other message now. Send yours once that is over";

/// **What is known of an agent's loaded run** (Spec 2.18).
#[derive(Debug, Clone, Default)]
struct RunWord {
    /// Its name, none where none is loaded or its name is not known.
    named: Option<String>,
    /// The newest run ever heard of, by the names' own times.
    newest: Option<String>,
}

/// Whether a run that is loaded takes messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Takes {
    Messages,
    Later,
    None,
}

/// Kept while the first message of a talk that plays on waits.
pub(crate) struct FirstWaits(Listener, AgentId);

impl Drop for FirstWaits {
    fn drop(&mut self) {
        let mut waits = self.0.inner.first_waits.lock().unwrap();
        if let Some(count) = waits.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                waits.remove(&self.1);
            }
        }
    }
}

/// A test's stop in a person's ask: reached, then released.
#[cfg(test)]
type Pause = (AskPoint, Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>);

/// The most verbs a ceiling may name, and the longest name: the hello is
/// bounded like every frame's content (Spec 8). Twenty-five, every line a
/// grants answer may name at the operator contract's version 14 (its
/// section 8.22), which admin-con speaks; a test pins the two
/// together, so a later version's lines move it in the same act. A bound
/// that loosens refuses no hello it admitted before, and no stored row
/// holds it.
pub(crate) const CEILING_BOUND: usize = 25;
const VERB_NAME_BOUND: usize = 32;

/// What landing a verb's answer did: wrote an observation on the row,
/// had nothing to write (no answer, or not a state), or failed at the
/// store.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Landing {
    Observation,
    Nothing,
    Failed,
}

struct Inner {
    store: Store,
    /// The mutual-TLS configuration as built, which every ClientHello
    /// without the pairing protocol meets (Spec 8.2).
    tls: Arc<rustls::ServerConfig>,
    /// The pairing's configuration, which a ClientHello offering
    /// `weaver-pair/1` meets, and the boxes waiting (Spec 8.2).
    pairing_tls: Arc<rustls::ServerConfig>,
    waiting: crate::link::pairing::Waiting,
    epoch: i64,
    arrival: AtomicI64,
    silence: Duration,
    live: Mutex<HashMap<(AgentId, Plane), LiveConnection>>,
    /// **The credentials a setup connection holds** (Spec 8.3), claimed under
    /// the row's lock beside the live map, so one live connection per
    /// credential holds across a plane connection and a setup ask both ways.
    /// Never in the live map, so no verb, turn or `show` reaches one. Each
    /// holds its credential's fingerprint and a close signal, so a revoke,
    /// rotate or retire ends a pull in flight as it closes a live
    /// connection.
    setups: Mutex<HashMap<(AgentId, Plane), SetupHeld>>,
    /// **The ticketed pulls in flight** (Spec 8.3), apart from the setup
    /// claims since they claim nothing, each with its credential's
    /// fingerprint and a close signal, so a revoke ends them as it ends a
    /// setup connection's pull.
    ticketed: Mutex<HashMap<u64, (AgentId, SetupHeld)>>,
    next_ticketed: AtomicU64,
    /// **The describes in flight, one per row** (Spec 8.3; the Planner's
    /// grade of 2026-12-12): a describe claims nothing, so it is admitted
    /// beside the live admin connection, and a second one for the same
    /// row while the first is answered is refused `busy`.
    describing: Mutex<HashSet<AgentId>>,
    windows: TraceViews,
    acknowledged: Mutex<HashMap<AgentId, Position>>,
    next_ask: AtomicU64,
    next_incarnation: AtomicI64,
    address: SocketAddr,
    /// The data door's bound address, or `None` where one door serves both
    /// planes (Spec 8).
    data_address: Option<SocketAddr>,
    /// The connection holding the listener's advisory lock, dropped by
    /// `stop` or with the listener; its session ending releases the lock.
    /// The backend holding the listener's advisory lock: what the monitor
    /// pings, and what a test ends to see the listener halt.
    lock_pid: i32,
    /// Asks to the monitor, which owns the lock's connection, to ping it
    /// now and answer (see `prove_lock`).
    prove: mpsc::Sender<oneshot::Sender<Result<(), String>>>,
    cadence: Duration,
    /// Set once, with why, when the listener halted itself; what the
    /// binary awaits so the process exits for its supervisor to restart.
    halted: tokio::sync::watch::Sender<Option<String>>,
    /// The accept loop and the notification task, aborted by `stop` and
    /// by `halt`.
    tasks: Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// **The alerts' worker and drainer**, ended at the stop after the
    /// connections' teardowns have raised (Spec 2.14).
    alert_tasks: Mutex<Option<crate::alerting::AlertTasks>>,
    /// Every connection task, handshaking or admitted, so `halt` and
    /// `stop` abort and drain them all before the lock's session ends: a
    /// replacement listener must not take the lock while an old task can
    /// still admit the same credential.
    connections: Mutex<tokio::task::JoinSet<()>>,
    /// Set under the set's lock when the listener quiesces, so an accept
    /// that completed a moment before refuses to spawn into a set that
    /// has been drained and would go untracked.
    closed: std::sync::atomic::AtomicBool,
    /// The monitor task, which owns the lock's connection; aborted last.
    monitor: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// Set when the listener quiesces, so a connection still handshaking
    /// or waiting for its hello ends on its own rather than by abort.
    halting: watch::Sender<bool>,
    /// Teardowns whose disconnected write the store refused: the row still
    /// records the incarnation as connected, so each is retried until it
    /// lands or the incarnation is superseded (a reconciliation, not a
    /// forgetting). The startup reset covers a restart.
    failed_teardowns: Mutex<Vec<(AgentId, Plane, i64)>>,
    /// Whether the one reconciliation worker runs; set and cleared under
    /// the list's lock, so the worker exits exactly when the list empties
    /// and a new entry starts exactly one.
    reconciling: std::sync::atomic::AtomicBool,
    /// The rows a sweep could not read, waiting to be read again, and
    /// whether the one worker that reads them runs (#258's second review).
    /// Each row carries the epoch of the sweep's last failed read of it, so
    /// a worker removes a row it settled only where no sweep failed it
    /// again since the worker took its copy (the code review of #258's
    /// third round).
    sweep_unread: Mutex<std::collections::HashMap<SweepRow, u64>>,
    sweep_epoch: AtomicU64,
    sweep_retrying: std::sync::atomic::AtomicBool,
    /// Told when a sweep adds a row the worker did not hold, so the worker
    /// reads again from the backoff's first step.
    sweep_arrived: Arc<tokio::sync::Notify>,
    /// Whether the coalesced sweep's task runs, and whether a sweep was
    /// asked since its pass began (#258's third review).
    sweep_running: std::sync::atomic::AtomicBool,
    sweep_again: std::sync::atomic::AtomicBool,
    /// **The listener's workers**: the coalesced sweep, the retry worker
    /// and the teardowns' reconciliation, each started under this lock and
    /// none once it says stopped, which the stop sets under it before it
    /// aborts and joins them (the Planner's points 3 and 4 of 2026-11-30).
    workers: Mutex<Workers>,
    /// The retry worker's next backoff, kept so a worker that ends, a panic
    /// included, is restarted at it (the Planner's point 5).
    sweep_backoff_ms: AtomicU64,
    /// **The cache reads in flight**, `TRANSFERS_IN_FLIGHT` permits, each
    /// held by its blocking read until that read returns, so reads a
    /// stalled disk holds past their bound cannot pile up (#258's third
    /// review).
    reads: Arc<tokio::sync::Semaphore>,
    /// A test's lever: each message is one lost and re-established
    /// revocation channel, taken by the channel's loop, which counts each
    /// once it has asked its sweep. Counted, so two losses are never one.
    #[cfg(test)]
    lose_channel: (
        mpsc::UnboundedSender<()>,
        Mutex<Option<mpsc::UnboundedReceiver<()>>>,
    ),
    #[cfg(test)]
    losses_taken: Arc<crate::test_hold::Hold>,
    /// A test's counts: the coalesced sweep's passes, the passes running
    /// now, and the most that ever ran at once.
    #[cfg(test)]
    sweep_passes: AtomicU64,
    #[cfg(test)]
    sweeps_now: AtomicU64,
    #[cfg(test)]
    sweeps_at_once: AtomicU64,
    /// **A test's holds** (`crate::test_hold`; #258's fourth review), each
    /// counting its arrivals and keeping them while the test asks: every
    /// transfer's cache reads; a sweep's read, its answer in, before it is
    /// acted on; the retry worker's, likewise; a stalled setup ask's
    /// arrival; a pull's cache open; a `serving` line's write; a pull's
    /// claim past its last byte; a refusal `already_connected`; and the
    /// retry worker's passes, each also timed.
    #[cfg(test)]
    read_hold: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    sweep_read_hold: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    worker_read_hold: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    setup_stalls: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    open_hold: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    serving_hold: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    claim_hold: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    already_connected: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    worker_passes: Arc<crate::test_hold::Hold>,
    #[cfg(test)]
    worker_pass_times: Mutex<Vec<tokio::time::Instant>>,
    /// A test's transfer bound in milliseconds in place of the silence
    /// bound, none where 0, so a test can keep the bound from freeing what
    /// it watches another path free.
    #[cfg(test)]
    transfer_bound_ms: AtomicU64,
    /// A test's lever: the retry worker panics at its next passes.
    #[cfg(test)]
    panic_sweep_worker: AtomicU64,
    /// The places of `HELD_ASKS`.
    held: tokio::sync::Semaphore,
    /// **The alerts' raising half** (Spec 2.14): never waited on.
    alerts: Alerts,
    /// The places of `OUTSTANDING_ASKS`, and each person's count of them.
    outstanding: Arc<tokio::sync::Semaphore>,
    shares: Arc<Mutex<HashMap<String, usize>>>,
    #[cfg(test)]
    fault_next_teardown: std::sync::atomic::AtomicBool,
    /// A test's lever: the next entry's take fails once.
    #[cfg(test)]
    fault_next_entry: std::sync::atomic::AtomicBool,
    /// A test's lever: this many entry acknowledgements are dropped, as a
    /// full write queue drops them.
    #[cfg(test)]
    drop_entry_acks: std::sync::atomic::AtomicUsize,
    /// A test's one lever on the store: the next landing fails once, so
    /// the ack's dependence on the write can be watched.
    #[cfg(test)]
    fault_next_land: std::sync::atomic::AtomicBool,
    #[cfg(test)]
    stall_next_land: std::sync::atomic::AtomicBool,
    /// The same lever on a verb's first record: the next one never
    /// completes, so its bound can be watched.
    #[cfg(test)]
    stall_next_first: std::sync::atomic::AtomicBool,
    /// The same lever on a setup ask's store call: the next one never
    /// completes, so its bound can be watched.
    #[cfg(test)]
    stall_next_setup: std::sync::atomic::AtomicBool,
    /// **The model cache a pull is served from** (Spec 8.3, 2.15): a
    /// value, given at the start, since the server always holds one.
    models: crate::hugging_face::cache::Cache,
    /// **The trace's catch** (Spec 7.11), where the server keeps a trace
    /// store.
    catch: std::sync::RwLock<Option<crate::link::catch::Catch>>,
    /// **The server's `trace_full` asks of one agent, one at a time from
    /// the row's write to the frame in the channel** (Spec 7.11), so the
    /// frames go in the order the row names them and the service applies
    /// them in it. **One lock per agent**, since the order is of one
    /// agent's row: a send to one agent's admin-con that waits, its channel
    /// full, never holds another agent's ask. An entry is removed once no
    /// ask holds or waits on it.
    trace_full_order: Mutex<HashMap<AgentId, Arc<tokio::sync::Mutex<()>>>>,
    /// A `trace_full`'s send to the named agent, held until notified, in a
    /// test of one agent's waiting send.
    #[cfg(test)]
    trace_full_stall: Mutex<Option<(AgentId, Arc<tokio::sync::Notify>)>>,
    /// The server's wait for a `trace_full`'s answer: [`TRACE_FULL_WAIT`],
    /// shorter in a test, in milliseconds.
    trace_full_wait_ms: AtomicU64,
    /// The transfers in flight, `TRANSFERS_IN_FLIGHT` permits.
    transfers: Arc<tokio::sync::Semaphore>,
    /// **The cache opens in flight**, `TRANSFERS_IN_FLIGHT` permits, each
    /// held by its blocking open until that open returns, so a stalled
    /// models disk cannot pile opens past the bound (#258's review).
    opens: Arc<tokio::sync::Semaphore>,
    /// **The transfers Confirm asked, by agent** (Spec 8.3): each one's
    /// ticket digest, plan, bound, progress and waiter.
    asked_transfers: crate::link::transfers::Transfers,
    /// **How many times in a row each agent's empty ceiling was closed to
    /// read the grants again** (Spec 7.2), the retry's step: cleared by an
    /// admission whose hello declared a ceiling that is not empty.
    regrants: Mutex<HashMap<AgentId, u32>>,
    /// **When the server itself last closed a link to read the grants
    /// again** (Spec 2.14), until the redial takes it. In memory alone: a
    /// server that ended since was down, and that is an outage.
    own_closes: Mutex<HashMap<(AgentId, Plane), tokio::time::Instant>>,
    /// **Whether each agent's state read last is the present one** (Spec
    /// 2.14), so contact lost with one at rest raises nothing.
    rest: super::rest::Rest,
    /// **The agents a build waits on** (Spec 6.6): their empty ceiling is
    /// read again at the first step, whatever step the retry stands at.
    soon: super::checks::Soon,
    /// A test's bound on a Confirm transfer in milliseconds, none where 0.
    #[cfg(test)]
    confirm_bound_ms: AtomicU64,
    /// A test's lever: the bytes after which the next transfer is cut, 0
    /// for none.
    #[cfg(test)]
    cut_next_transfer: AtomicU64,
    /// A test's reading: the `serving` lines sent.
    #[cfg(test)]
    transfers_served: std::sync::atomic::AtomicUsize,
    /// A lever on the register's lookup at a connection: the next one
    /// fails, so its refusal can be watched.
    #[cfg(test)]
    fail_next_lookup: std::sync::atomic::AtomicBool,
    /// A lever on the sweep's reads of the register: this many fail, so its
    /// reading again can be watched.
    #[cfg(test)]
    fail_sweep_reads: std::sync::atomic::AtomicUsize,
    /// A test's reading: every setup ask that reached `serve_setup`,
    /// counted on arrival, before its admission or claim.
    #[cfg(test)]
    setup_asks: std::sync::atomic::AtomicUsize,
    /// A test's setup answer bound in milliseconds in place of
    /// `SETUP_ANSWER_SECS`, none where 0.
    #[cfg(test)]
    setup_answer_ms: AtomicU64,
    /// A test's first wait of the empty ceiling's retry in milliseconds in
    /// place of [`GRANTS_AGAIN`], none where 0.
    #[cfg(test)]
    grants_again_ms: AtomicU64,
    /// A test's hello answer bound in milliseconds in place of
    /// `HELLO_ANSWER_SECS`, none where 0.
    #[cfg(test)]
    hello_answer_ms: AtomicU64,
    /// A lever on a connection's task: the next one starts this many
    /// milliseconds after its accept, none where 0.
    #[cfg(test)]
    start_late_ms: AtomicU64,
    /// And on a verb's outcome: the next one waits this long first.
    #[cfg(test)]
    delay_next_outcome: Mutex<Option<Duration>>,
    /// The stops a test set in persons' asks.
    #[cfg(test)]
    pauses: Mutex<Vec<Pause>>,
    /// The gap before a re-ask of a door's close, in milliseconds:
    /// `CLOSE_REASK`, which a test shortens.
    close_reask_ms: AtomicU64,
    /// **Each agent's held turn, read from its trace** (Spec 6.3, 7.10):
    /// in memory alone, rebuilt from the backfill at a restart.
    holds: crate::link::hold::Holds,
    /// **What each agent last said of a replay** (Spec 7.16), in memory
    /// alone: the admission's `show` says it anew after a restart.
    replays_seen: watch::Sender<HashMap<AgentId, crate::replay_ask::Seen>>,
    /// The run that each agent has loaded, by its last word, in memory alone.
    ///
    /// **Three locks have one order**: `first_waits`, then `runs`, then
    /// `replays_seen`. A turn's frame is judged under all three, so whoever
    /// holds a later one never waits for an earlier one.
    runs: Mutex<HashMap<AgentId, RunWord>>,
    /// The agents whose talk plays on and whose first message has not gone.
    first_waits: Mutex<HashMap<AgentId, usize>>,
    /// When each agent was last heard to run, and to be unloaded.
    stood: Mutex<HashMap<AgentId, crate::replay_ask::Stood>>,
    /// The gap before a held turn's answer is asked again on `busy`, in
    /// milliseconds: `HOLD_REASK`, which a test shortens.
    hold_reask_ms: AtomicU64,
}

/// **Whether an agent's admin connection takes a transfer** (Spec 8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferOffer {
    NotConnected,
    Offered,
    /// Connected, offering none, with the hello's word where it gave one.
    NotOffered(Option<String>),
}

/// **Why a transfer was not asked** (Spec 8.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferAskError {
    /// No admitted admin connection, or its write path is full or gone.
    NotConnected,
    /// The connection takes no transfer, with the hello's word.
    NotOffered(Option<String>),
    /// One already runs for the agent.
    Running,
}

/// **A transfer's bound** (Spec 8.3), `TRANSFER_BOUND_SECS`, which a test
/// shortens on its own listener.
fn transfer_bound(inner: &Inner) -> Duration {
    #[cfg(test)]
    {
        let ms = inner.confirm_bound_ms.load(Ordering::Relaxed);
        if ms > 0 {
            return Duration::from_millis(ms);
        }
    }
    let _ = inner;
    Duration::from_secs(crate::link::frames::TRANSFER_BOUND_SECS)
}

/// **admin-con's end landed**, and what the waiting Confirm hears: the
/// state the store landed, or the end lost where the store could not land
/// it, the row then ended where it can be.
async fn land_transfer_end(
    store: &Store,
    transfer: &str,
    outcome: &str,
    reason: Option<String>,
    files: Vec<crate::link::frames::TransferFile>,
    plan: &crate::store::transfer::Plan,
) -> crate::link::transfers::TransferEnd {
    use crate::link::transfers::TransferEnd;
    match store
        .land_transfer(transfer, outcome, reason, &files, plan)
        .await
    {
        Ok(Some(landed)) => TransferEnd::Done {
            outcome: landed.state,
            reason: landed.reason,
            files,
        },
        Ok(None) => TransferEnd::Lost("the transfer had already ended".to_owned()),
        Err(e) => {
            tracing::error!("transfer {transfer}: its end could not be landed: {e:#}");
            let why = "the transfer's end could not be recorded";
            end_transfer_row(store, transfer, why).await;
            TransferEnd::Lost(why.to_owned())
        }
    }
}

/// A running transfer's row ended `ended`, and written again until it
/// lands where the store refuses it (#276's review): no later end of the
/// transfer comes once its registration is gone.
async fn end_transfer_row(store: &Store, transfer: &str, why: &str) {
    store.end_transfer_until_landed(transfer, why).await;
}

/// The server's handle on the link: the asks it routes and the window it
/// reads. Clones share one listener.
#[derive(Clone)]
pub struct Listener {
    inner: Arc<Inner>,
}

/// What a turn ask can fail with on the server side.
#[derive(Debug)]
pub enum TurnError {
    /// The gate's own typed error, relayed.
    Gate(TurnFault),
    /// No gate-con is connected for this agent: the turn never left the
    /// server.
    NotConnected,
    /// **The turn was sent and never answered: its outcome is unknown
    /// here.** The connection ended with the turn in flight, at gate-con's
    /// shutdown or a link loss. A turn whose request crossed to the agent
    /// runs to its end whatever becomes of its caller
    /// (`toddwbucy/WeaverAgent#59`), so it may have been answered, and the
    /// agent's trace, relayed by admin-con, is where its outcome is read.
    /// It is never "not connected", which would say the turn did not run.
    Unanswered,
    /// The server refused the turn before any frame left, or did not take
    /// it: the person's ask's own answer.
    Refused(VerbError),
}

impl std::fmt::Display for TurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TurnError::Gate(e) => write!(f, "{}", e.message),
            TurnError::NotConnected => write!(f, "no gate-con is connected for this agent"),
            TurnError::Unanswered => write!(
                f,
                "the turn was sent and the connection ended before its close came back: its outcome is unknown here, and the agent's trace holds it"
            ),
            TurnError::Refused(refused) => write!(f, "{refused}"),
        }
    }
}

impl Listener {
    /// **Start** (Spec 8): the authority is already loaded, so this binds,
    /// then in one transaction increments the epoch and resets every plane
    /// recorded as connected, and only then accepts. The notification
    /// channel for revocations is subscribed before the first accept, so
    /// no revocation committed after this returns can be missed.
    ///
    /// **`models` is the model cache pulls are served from** (Spec 8.3),
    /// at every start: the server's own, and a test's a directory of its
    /// own. A value (Spec 2.15), so a listener with none is not built, and
    /// the compiler says so:
    ///
    /// ```compile_fail,E0308
    /// use weaver_web::link::{authority::Authority, listener::Listener};
    /// # async fn f(store: weaver_web::store::Store, authority: &Authority) {
    /// let silence = std::time::Duration::from_secs(60);
    /// Listener::start(store, authority, "127.0.0.1:0", silence, None).await.unwrap();
    /// # }
    /// ```
    ///
    /// The same call with a cache compiles, which is the pin's other half:
    ///
    /// ```no_run
    /// use weaver_web::hugging_face::cache::Cache;
    /// use weaver_web::link::{authority::Authority, listener::Listener};
    /// # async fn f(store: weaver_web::store::Store, authority: &Authority, models: Cache) {
    /// let silence = std::time::Duration::from_secs(60);
    /// Listener::start(store, authority, "127.0.0.1:0", silence, models).await.unwrap();
    /// # }
    /// ```
    pub async fn start(
        store: Store,
        authority: &Authority,
        listen: &str,
        silence: Duration,
        models: crate::hugging_face::cache::Cache,
    ) -> anyhow::Result<Self> {
        Self::start_with(store, authority, listen, silence, None, models).await
    }

    /// **Start, writing the operations log** (Spec 2.14) at the path the
    /// config names: each failure the listener raises as an alert is also a
    /// line there.
    pub async fn start_with(
        store: Store,
        authority: &Authority,
        listen: &str,
        silence: Duration,
        operations_log: Option<std::path::PathBuf>,
        models: crate::hugging_face::cache::Cache,
    ) -> anyhow::Result<Self> {
        Self::start_doors(
            store,
            authority,
            listen,
            None,
            silence,
            operations_log,
            models,
        )
        .await
    }

    /// **Start with two doors** (Spec 8): `listen` is the management door,
    /// admin-con's and an appliance's enrollment, and `data_door`, where it
    /// is given, gate-con's alone. With none, one door serves both planes.
    pub async fn start_doors(
        store: Store,
        authority: &Authority,
        listen: &str,
        data_door: Option<&str>,
        silence: Duration,
        operations_log: Option<std::path::PathBuf>,
        models: crate::hugging_face::cache::Cache,
    ) -> anyhow::Result<Self> {
        Self::start_opening(
            store,
            authority,
            listen,
            data_door,
            silence,
            operations_log,
            models,
            |_| async { Ok(()) },
        )
        .await
    }

    /// **Start with the trace's catch open before a door accepts** (Spec
    /// 7.11): the server's own start. The catch reads every feed's and run's
    /// file against the catalog, which takes its time on a large store, and
    /// an admin-con admitted before it ended would be sent no next line and
    /// leave the agent a stored alert for a condition of the start alone
    /// (#515). So the doors are bound, the store's lock held and the link
    /// state reset, then the catch opens, and only then is a connection
    /// accepted: one dialed meanwhile waits at its door and is served its
    /// next line as its first. A catch that cannot open is the start's
    /// refusal, with nothing accepted.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_catching(
        store: Store,
        authority: &Authority,
        listen: &str,
        data_door: Option<&str>,
        silence: Duration,
        operations_log: Option<std::path::PathBuf>,
        models: crate::hugging_face::cache::Cache,
        catch: crate::link::catch::Config,
    ) -> anyhow::Result<Self> {
        Self::start_opening(
            store,
            authority,
            listen,
            data_door,
            silence,
            operations_log,
            models,
            |listener| async move { listener.catch_into(catch).await },
        )
        .await
    }

    /// **The start, with what must stand before a door accepts** (Spec 7.11,
    /// 8): `before_accept` runs on the listener once its doors are bound,
    /// its lock held and its state reset, and before the first accept, so
    /// no connection is served ahead of what it lays. Where it fails the
    /// start fails with its error, and nothing was accepted.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn start_opening<F, Opened>(
        store: Store,
        authority: &Authority,
        listen: &str,
        data_door: Option<&str>,
        silence: Duration,
        operations_log: Option<std::path::PathBuf>,
        models: crate::hugging_face::cache::Cache,
        before_accept: F,
    ) -> anyhow::Result<Self>
    where
        F: FnOnce(Listener) -> Opened,
        Opened: Future<Output = anyhow::Result<()>>,
    {
        if silence.as_secs() < LEAST_SILENCE_SECS {
            anyhow::bail!(
                "the silence bound is {silence:?}, under the {LEAST_SILENCE_SECS} s the cadence rule admits"
            );
        }
        let tls = authority.server_tls()?;
        let pairing_tls = authority.pairing_tls()?;
        let tcp = TcpListener::bind(listen).await?;
        let address = tcp.local_addr()?;
        let data_tcp = match data_door {
            Some(gate) => Some(TcpListener::bind(gate).await?),
            None => None,
        };
        let data_address = match &data_tcp {
            Some(tcp) => Some(tcp.local_addr()?),
            None => None,
        };
        // **The store's lock first** (Spec 8): a session-level advisory
        // lock on a connection detached from the pool, so it lives with
        // this listener and with nothing the pool hands out later. A
        // predecessor's session may still be closing, so the try is
        // repeated briefly before the refusal.
        let mut lock = store.pool.acquire().await?.detach();
        let mut held = false;
        for _ in 0..20 {
            held = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
                .bind(LISTENER_LOCK_KEY)
                .fetch_one(&mut lock)
                .await?;
            if held {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if !held {
            anyhow::bail!(
                "another weaver-web listener holds this store (advisory lock {LISTENER_LOCK_KEY}): one listener per store, and this one refuses to start beside it"
            );
        }
        let (prove_tx, mut prove_rx) = mpsc::channel::<oneshot::Sender<Result<(), String>>>(16);
        let lock_pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
            .fetch_one(&mut lock)
            .await?;
        let (halted, _) = tokio::sync::watch::channel(None);
        let epoch = store.listener_start().await?;
        // **No transfer outlives the process that held its ticket** (Spec
        // 6.2, step 5).
        let ended = store.end_running_transfers().await?;
        if ended > 0 {
            tracing::warn!("{ended} transfer(s) running at the last stop ended");
        }
        let mut notifications = sqlx::postgres::PgListener::connect_with(&store.pool).await?;
        notifications.listen(REVOCATION_CHANNEL).await?;
        let (alerts, alert_tasks) = Alerts::start(store.clone(), operations_log);
        let listener = Self {
            inner: Arc::new(Inner {
                store,
                tls,
                pairing_tls,
                waiting: crate::link::pairing::Waiting::default(),
                epoch,
                arrival: AtomicI64::new(0),
                silence,
                live: Mutex::new(HashMap::new()),
                setups: Mutex::new(HashMap::new()),
                ticketed: Mutex::new(HashMap::new()),
                next_ticketed: AtomicU64::new(0),
                describing: Mutex::new(HashSet::new()),
                windows: TraceViews::new(),
                acknowledged: Mutex::new(HashMap::new()),
                next_ask: AtomicU64::new(1),
                next_incarnation: AtomicI64::new(1),
                address,
                data_address,
                lock_pid,
                prove: prove_tx,
                cadence: silence / 4,
                halted,
                tasks: Mutex::new(Vec::new()),
                alert_tasks: Mutex::new(Some(alert_tasks)),
                connections: Mutex::new(tokio::task::JoinSet::new()),
                closed: std::sync::atomic::AtomicBool::new(false),
                monitor: Mutex::new(None),
                halting: watch::channel(false).0,
                failed_teardowns: Mutex::new(Vec::new()),
                reconciling: std::sync::atomic::AtomicBool::new(false),
                sweep_unread: Mutex::new(std::collections::HashMap::new()),
                sweep_epoch: AtomicU64::new(0),
                sweep_retrying: std::sync::atomic::AtomicBool::new(false),
                sweep_arrived: Arc::new(tokio::sync::Notify::new()),
                sweep_running: std::sync::atomic::AtomicBool::new(false),
                sweep_again: std::sync::atomic::AtomicBool::new(false),
                workers: Mutex::new(Workers::default()),
                sweep_backoff_ms: AtomicU64::new(millis(SWEEP_RETRY_BASE)),
                reads: Arc::new(tokio::sync::Semaphore::new(TRANSFERS_IN_FLIGHT)),
                #[cfg(test)]
                lose_channel: {
                    let (tx, rx) = mpsc::unbounded_channel();
                    (tx, Mutex::new(Some(rx)))
                },
                #[cfg(test)]
                losses_taken: crate::test_hold::Hold::new("losses_taken"),
                #[cfg(test)]
                sweep_passes: AtomicU64::new(0),
                #[cfg(test)]
                sweeps_now: AtomicU64::new(0),
                #[cfg(test)]
                sweeps_at_once: AtomicU64::new(0),
                #[cfg(test)]
                read_hold: crate::test_hold::Hold::new("read_hold"),
                #[cfg(test)]
                sweep_read_hold: crate::test_hold::Hold::new("sweep_read_hold"),
                #[cfg(test)]
                worker_read_hold: crate::test_hold::Hold::new("worker_read_hold"),
                #[cfg(test)]
                setup_stalls: crate::test_hold::Hold::new("setup_stalls"),
                #[cfg(test)]
                open_hold: crate::test_hold::Hold::new("open_hold"),
                #[cfg(test)]
                serving_hold: crate::test_hold::Hold::new("serving_hold"),
                #[cfg(test)]
                claim_hold: crate::test_hold::Hold::new("claim_hold"),
                #[cfg(test)]
                already_connected: crate::test_hold::Hold::new("already_connected"),
                #[cfg(test)]
                worker_passes: crate::test_hold::Hold::new("worker_passes"),
                #[cfg(test)]
                worker_pass_times: Mutex::new(Vec::new()),
                #[cfg(test)]
                transfer_bound_ms: AtomicU64::new(0),
                #[cfg(test)]
                panic_sweep_worker: AtomicU64::new(0),
                held: tokio::sync::Semaphore::new(HELD_ASKS),
                alerts,
                outstanding: Arc::new(tokio::sync::Semaphore::new(OUTSTANDING_ASKS)),
                shares: Arc::new(Mutex::new(HashMap::new())),
                #[cfg(test)]
                fault_next_teardown: std::sync::atomic::AtomicBool::new(false),
                #[cfg(test)]
                fault_next_entry: std::sync::atomic::AtomicBool::new(false),
                #[cfg(test)]
                drop_entry_acks: std::sync::atomic::AtomicUsize::new(0),
                #[cfg(test)]
                fault_next_land: std::sync::atomic::AtomicBool::new(false),
                #[cfg(test)]
                stall_next_land: std::sync::atomic::AtomicBool::new(false),
                #[cfg(test)]
                stall_next_first: std::sync::atomic::AtomicBool::new(false),
                #[cfg(test)]
                stall_next_setup: std::sync::atomic::AtomicBool::new(false),
                models,
                catch: std::sync::RwLock::new(None),
                trace_full_order: Mutex::new(HashMap::new()),
                #[cfg(test)]
                trace_full_stall: Mutex::new(None),
                trace_full_wait_ms: AtomicU64::new(TRACE_FULL_WAIT.as_millis() as u64),
                transfers: Arc::new(tokio::sync::Semaphore::new(TRANSFERS_IN_FLIGHT)),
                opens: Arc::new(tokio::sync::Semaphore::new(TRANSFERS_IN_FLIGHT)),
                asked_transfers: crate::link::transfers::Transfers::default(),
                regrants: Mutex::new(HashMap::new()),
                own_closes: Mutex::new(HashMap::new()),
                rest: Default::default(),
                soon: super::checks::Soon::default(),
                #[cfg(test)]
                confirm_bound_ms: AtomicU64::new(0),
                #[cfg(test)]
                cut_next_transfer: AtomicU64::new(0),
                #[cfg(test)]
                transfers_served: std::sync::atomic::AtomicUsize::new(0),
                #[cfg(test)]
                fail_next_lookup: std::sync::atomic::AtomicBool::new(false),
                #[cfg(test)]
                fail_sweep_reads: std::sync::atomic::AtomicUsize::new(0),
                #[cfg(test)]
                setup_asks: std::sync::atomic::AtomicUsize::new(0),
                #[cfg(test)]
                setup_answer_ms: AtomicU64::new(0),
                #[cfg(test)]
                grants_again_ms: AtomicU64::new(0),
                #[cfg(test)]
                hello_answer_ms: AtomicU64::new(0),
                #[cfg(test)]
                start_late_ms: AtomicU64::new(0),
                #[cfg(test)]
                delay_next_outcome: Mutex::new(None),
                #[cfg(test)]
                pauses: Mutex::new(Vec::new()),
                close_reask_ms: AtomicU64::new(CLOSE_REASK.as_millis() as u64),
                holds: crate::link::hold::Holds::default(),
                replays_seen: watch::Sender::new(HashMap::new()),
                runs: Mutex::new(HashMap::new()),
                first_waits: Mutex::new(HashMap::new()),
                stood: Mutex::new(HashMap::new()),
                hold_reask_ms: AtomicU64::new(HOLD_REASK.as_millis() as u64),
            }),
        };
        // **Before the first accept** (Spec 7.11): the doors are bound, so a
        // connector that dials now waits at its door, and is accepted only
        // once this has ended. The server's start opens the trace's catch
        // here.
        if let Err(e) = before_accept(listener.clone()).await {
            listener.stop_now();
            return Err(e);
        }
        match data_address {
            Some(data) => tracing::info!(
                "link listening under epoch {epoch}: the management door on {address}, the data door on {data}"
            ),
            None => tracing::info!(
                "link listening on {address} under epoch {epoch}: one door for both planes"
            ),
        };

        let mut accepts = vec![spawn_accept(
            &listener.inner,
            tcp,
            match data_tcp {
                Some(_) => Door::Management,
                None => Door::Both,
            },
        )];
        if let Some(data_tcp) = data_tcp {
            accepts.push(spawn_accept(&listener.inner, data_tcp, Door::Data));
        }
        // **The revocation channel outlives its errors, and the sweep
        // follows the re-subscription.** A notification raised while the
        // connection to the store is down is lost, so once the subscription
        // stands again the live map is swept against the register and
        // anything revoked is closed. The order is the point: a revocation
        // committed after a sweep but before LISTEN is back is neither
        // swept nor delivered, while with LISTEN back first every
        // revocation is one or the other. `try_recv` answers `None` only
        // after a lost connection was re-established and re-LISTENed
        // (sqlx's eager reconnect), so a sweep after `None` is after the
        // re-subscription; where the re-establishment itself fails the
        // channel is re-listened explicitly until it stands, and then
        // swept. (sqlx records the channel again on each explicit listen;
        // a duplicate LISTEN is a no-op, one entry per outage survived.)
        let weak = Arc::downgrade(&listener.inner);
        #[cfg(test)]
        let mut lose = listener
            .inner
            .lose_channel
            .1
            .lock()
            .unwrap()
            .take()
            .expect("the channel's loop starts once");
        let notify = tokio::spawn(async move {
            loop {
                #[cfg(test)]
                let received = tokio::select! {
                    received = notifications.try_recv() => received,
                    Some(()) = lose.recv() => Ok(None),
                };
                #[cfg(not(test))]
                let received = notifications.try_recv().await;
                match received {
                    Ok(Some(notification)) => {
                        let Some(inner) = weak.upgrade() else { return };
                        inner.close_fingerprint(notification.payload());
                        continue;
                    }
                    Ok(None) => {
                        tracing::warn!(
                            "the revocation channel was lost and stands again; sweeping the live map"
                        );
                    }
                    Err(e) => {
                        tracing::error!(
                            "the revocation channel failed: {e}; re-establishing it before the sweep"
                        );
                        loop {
                            tokio::time::sleep(Duration::from_secs(1)).await;
                            if weak.upgrade().is_none() {
                                return;
                            }
                            match notifications.listen(REVOCATION_CHANNEL).await {
                                Ok(()) => break,
                                Err(e) => {
                                    tracing::error!("re-establishing the revocation channel: {e}");
                                }
                            }
                        }
                    }
                }
                // **Never awaited here** (#258's third review): the sweep
                // runs on its own task, after the re-subscription above, and
                // this loop goes back to the channel at once.
                let Some(inner) = weak.upgrade() else { return };
                inner.request_sweep();
                #[cfg(test)]
                inner.losses_taken.pass().await;
            }
        });
        // **The lock's session is monitored, and its loss halts the
        // listener.** The session holding the advisory lock is pinged at
        // the heartbeat's cadence; when the ping fails the lock is gone
        // with the session, another listener may already hold the store,
        // and reacquiring after a gap would be that listener's chance
        // already taken. So this one stops: every connection closed,
        // nothing accepted, and `halted` set for the binary to exit on, so
        // the operator's supervisor restarts it into a clean start.
        let weak = Arc::downgrade(&listener.inner);
        let cadence = silence / 4;
        // The monitor owns the lock's connection, so the connection ends
        // with the monitor's task, and pings on its own cadence or on an
        // admission's ask, whichever comes first.
        let monitor = tokio::spawn(async move {
            let mut lock = lock;
            loop {
                let ask = tokio::select! {
                    _ = tokio::time::sleep(cadence) => None,
                    ask = prove_rx.recv() => match ask {
                        Some(ask) => Some(ask),
                        // Every asker is gone with the listener's state.
                        None => return,
                    },
                };
                let ping =
                    tokio::time::timeout(cadence, sqlx::query("SELECT 1").execute(&mut lock)).await;
                let lost = match ping {
                    Ok(Ok(_)) => None,
                    Ok(Err(e)) => Some(e.to_string()),
                    Err(_) => Some("the ping did not answer within the cadence".to_owned()),
                };
                if let Some(ask) = ask {
                    let _ = ask.send(lost.clone().map_or(Ok(()), Err));
                }
                if let Some(why) = lost {
                    let Some(inner) = weak.upgrade() else { return };
                    inner
                        .halt(format!(
                            "the session holding the listener's lock was lost ({why}); another listener may already hold the store, so this one stops rather than reacquiring"
                        ))
                        .await;
                    return;
                }
            }
        });
        listener
            .inner
            .tasks
            .lock()
            .unwrap()
            .extend(accepts.into_iter().chain([notify]));
        *listener.inner.monitor.lock().unwrap() = Some(monitor);
        Ok(listener)
    }

    /// The backend holding the listener's advisory lock.
    pub fn lock_pid(&self) -> i32 {
        self.inner.lock_pid
    }

    /// **The agent's `trace_full` order held by a test**, so an ask waits
    /// for it as it waits for another ask.
    #[cfg(test)]
    pub(crate) async fn hold_trace_full_order(
        &self,
        agent: &AgentId,
    ) -> tokio::sync::OwnedMutexGuard<()> {
        let order = self
            .inner
            .trace_full_order
            .lock()
            .unwrap()
            .entry(agent.clone())
            .or_default()
            .clone();
        order.lock_owned().await
    }

    /// **The server's `trace_full` of the agent** (Spec 7.11), as at each
    /// opening of its trace connection: after a person's change, with the
    /// values the store holds. Not connected where no admin-con of the
    /// agent stated `feed`; audited as the server's own.
    pub async fn ask_trace_full(&self, agent: &AgentId) -> Result<TraceFullLanded, VerbError> {
        match self.inner.ask_trace_full(agent).await {
            Ok(landed) => Ok(landed),
            Err(AskError::Audit) => Err(VerbError::Audit),
            Err(AskError::Unanswered) => Err(VerbError::Unanswered),
            Err(_) => Err(VerbError::NotConnected),
        }
    }

    /// The monitor's own end, which is a halt's, seen without waiting on
    /// [`Listener::halted`].
    #[cfg(test)]
    pub(crate) async fn monitor_ended(&self) {
        let monitor = self.inner.monitor.lock().unwrap().take();
        let _ = monitor.expect("the monitor is taken once").await;
    }

    /// Resolves with why, once the listener has halted itself, or at once
    /// where it has already.
    pub async fn halted(&self) -> String {
        let mut rx = self.inner.halted.subscribe();
        loop {
            if let Some(why) = rx.borrow().clone() {
                return why;
            }
            if rx.changed().await.is_err() {
                return "the listener is gone".into();
            }
        }
    }

    /// Stop accepting and release the store's lock, so another listener
    /// may start against the store. Connections already admitted run to
    /// their own close; the process that owned them is, in the real case,
    /// gone.
    pub async fn stop(&self) {
        // Nothing more accepted, every connection task aborted and
        // drained, and only then the monitor, whose dropped connection
        // ends the session and releases the lock.
        self.inner.quiesce().await;
        if let Some(monitor) = self.inner.monitor.lock().unwrap().take() {
            monitor.abort();
        }
    }

    /// `stop` for a place that cannot await: everything aborted, nothing
    /// drained. The lock's release may then precede a connection task's
    /// end by the moment it takes to drop.
    pub fn stop_now(&self) {
        if let Some(alert_tasks) = self.inner.alert_tasks.lock().unwrap().take() {
            alert_tasks.abort();
        }
        let workers = self.inner.workers.lock().unwrap().stop();
        for task in self.inner.tasks.lock().unwrap().drain(..) {
            task.abort();
        }
        for worker in workers {
            worker.abort();
        }
        self.inner.connections.lock().unwrap().abort_all();
        if let Some(monitor) = self.inner.monitor.lock().unwrap().take() {
            monitor.abort();
        }
    }

    pub fn address(&self) -> SocketAddr {
        self.inner.address
    }

    /// **The trace's catch over the trace store** (Spec 7.11): opened over
    /// the listener's store, alerts and window, each file cut back to its
    /// catalog and the lines synced past it taken again, then kept for
    /// every feed connection after. The crate's own: the server opens its
    /// catch through `start_catching` and no other way, before a door
    /// accepts, and a test opens one on a listener it started with none.
    pub(crate) async fn catch_into(&self, cfg: crate::link::catch::Config) -> anyhow::Result<()> {
        let catch = crate::link::catch::Catch::open(
            self.inner.store.clone(),
            cfg,
            self.inner.alerts.clone(),
            self.inner.windows.clone(),
        )
        .await?;
        *self.inner.catch.write().unwrap() = Some(catch);
        Ok(())
    }

    /// **A `trace_full`'s send to `agent` held** until the returned
    /// notify, in a test of one agent's waiting send.
    #[cfg(test)]
    pub(crate) fn trace_full_stall(&self, agent: &AgentId) -> Arc<tokio::sync::Notify> {
        let notify = Arc::new(tokio::sync::Notify::new());
        *self.inner.trace_full_stall.lock().unwrap() = Some((agent.clone(), notify.clone()));
        notify
    }

    /// **The server's wait for a `trace_full`'s answer, shortened** in a
    /// test of what lands past it.
    #[cfg(test)]
    pub(crate) fn trace_full_wait(&self, wait: Duration) {
        self.inner
            .trace_full_wait_ms
            .store(wait.as_millis() as u64, Ordering::Relaxed);
    }

    /// The trace's catch, where the server keeps one.
    pub fn catch(&self) -> Option<crate::link::catch::Catch> {
        self.inner.catch()
    }

    /// A test's catch, with its own retry and settle bounds.
    #[cfg(test)]
    pub(crate) async fn catch_into_with(
        &self,
        cfg: crate::link::catch::Config,
        retry: Duration,
        settles: Duration,
    ) -> anyhow::Result<()> {
        let catch = crate::link::catch::Catch::open_with(
            self.inner.store.clone(),
            cfg,
            self.inner.alerts.clone(),
            self.inner.windows.clone(),
            retry,
            settles,
        )
        .await?;
        *self.inner.catch.write().unwrap() = Some(catch);
        Ok(())
    }

    /// The data door's bound address, or `None` where one door serves both
    /// planes (Spec 8).
    pub fn data_address(&self) -> Option<SocketAddr> {
        self.inner.data_address
    }

    /// Whether one door serves both planes (Spec 8), which the register
    /// page and the agent page say.
    pub fn one_door(&self) -> bool {
        self.inner.data_address.is_none()
    }

    /// **The boxes waiting to pair** (Spec 8.2), each by the name it
    /// claims, its peer address and how long it has waited. Never a code.
    pub fn waiting(&self) -> Vec<crate::link::pairing::WaitingBox> {
        self.inner.waiting.list()
    }

    /// **The waiting connection whose code is `code`**, taken out of the
    /// table for the exchange, or none (Spec 8.2). A match spends the
    /// connection, so its code matches nothing after.
    pub async fn take_pairing(
        &self,
        code: &crate::link::pair_code::Code,
    ) -> Option<crate::link::pairing::Taken> {
        self.inner.waiting.take(code).await
    }

    /// The wait of the connection `handle` named ended lately (Spec 8.2).
    pub fn wait_ended(&self, handle: &str) -> bool {
        self.inner.waiting.wait_ended(handle)
    }

    /// **The waiting connection `handle` names, asked alone** (Spec 8.2):
    /// New agent's entry, taken where `code` is its own, else a miss on it,
    /// the last of `pairing::TRIES` closing it (`Waiting::take_chosen`).
    pub async fn take_chosen(
        &self,
        handle: &str,
        code: &crate::link::pair_code::Code,
    ) -> crate::link::pairing::Chosen {
        self.inner.waiting.take_chosen(handle, code).await
    }

    /// A test's lever: a probe for `code` its entry gave up on, read by
    /// every waiting connection (`Waiting::probe_abandoned`).
    #[cfg(test)]
    pub(crate) async fn probe_abandoned(&self, code: &crate::link::pair_code::Code) {
        self.inner.waiting.probe_abandoned(code).await
    }

    /// A test's lever on every waiting connection's task
    /// (`pairing::Lever`).
    // Pulled by `enrollment_tests` alone.
    #[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
    pub(crate) fn set_pairing_lever(&self, lever: Option<crate::link::pairing::Lever>) {
        self.inner.waiting.set_lever(lever);
    }

    /// `pairing::Lever::HoldClose`'s release: a held close goes on.
    #[cfg(all(test, feature = "passkeys", feature = "enrollment"))]
    pub(crate) fn release_pairing_close(&self) {
        self.inner.waiting.release_close();
    }

    /// A test's lever: the waiting boxes' bounds, shortened.
    #[cfg(test)]
    pub fn set_pairing_bounds(&self, bounds: crate::link::pairing::Bounds) {
        self.inner.waiting.set_bounds(bounds);
    }

    pub fn epoch(&self) -> i64 {
        self.inner.epoch
    }

    /// **The alerts' raising half**, for what a surface raises itself.
    pub fn alerts(&self) -> &Alerts {
        &self.inner.alerts
    }

    /// **How long since the server last read a frame from the agent's live
    /// connection on the plane** (Spec 2.14), any frame, heartbeats
    /// included; `None` where no admitted connection stands.
    pub fn last_heard(&self, agent: &AgentId, plane: Plane) -> Option<Duration> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), plane))
            .filter(|c| c.ready)
            .map(|c| c.heard.lock().unwrap().elapsed())
    }

    /// **Whether the agent's admin connection takes the loop's frames**
    /// (Spec 7.4, 8): its hello stated [`capability::LOOP`], which admin-con
    /// states only where its service speaks the operator contract's version
    /// 2. `None` where no admitted admin connection stands; a page reads
    /// `false` as the loop "not here yet" on that agent.
    pub fn takes_loops(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.loops)
    }

    /// **Whether the agent's admin connection takes gate-con's enrollment**
    /// (Spec 7.4, 8): its hello stated [`capability::GATE`], which admin-con
    /// states only where its service speaks the operator contract's version
    /// 3. `None` where no admitted admin connection stands.
    pub fn takes_gates(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.gates)
    }

    /// **Whether the agent's admin connection takes the prompt's frames and
    /// the save points** (Spec 7.5, 8): its hello stated
    /// [`capability::PROMPT`], which admin-con states only where its service
    /// opened at the operator contract's version 4. `None` where no admitted
    /// admin connection stands; the Loop page reads `false` as the service
    /// at an older version.
    pub fn takes_prompts(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.prompts)
    }

    /// **The agent's empty ceiling read again soon while the answer is
    /// held** (Spec 6.6): a build waits on it.
    pub(crate) fn look_soon_at(&self, agent: &AgentId) -> super::checks::LookSoon {
        super::checks::LookSoon::of(&self.inner.soon, agent)
    }

    /// **Whether the agent's admin connection takes the model's check**
    /// (Spec 7.6, 8): its hello stated [`capability::CHECK`]. `None` where
    /// no admitted admin connection stands; Confirm's pane reads `false` as
    /// the service at an older version.
    pub fn takes_checks(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.checks)
    }

    /// **Whether the agent's admin connection takes the state's seed** (Spec
    /// 7.5, 8): its hello stated [`capability::SEED`]. `None` where no
    /// admitted admin connection stands; the Prepare state page reads
    /// `false` as the service at an older version.
    pub fn takes_seeds(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.seeds)
    }

    /// **Whether the agent's admin connection takes the move's two frames**
    /// (Spec 7.9, 8): its hello stated [`capability::MOVE`]. `None` where
    /// no admitted admin connection stands; the Move pane reads `false`
    /// as the service at an older version.
    pub fn takes_moves(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.moves)
    }

    /// **The uid the agent's gate-con runs as** (Spec 6.6, 8): `None` where
    /// no admitted gate connection stands, and `Some(None)` where one does
    /// whose hello stated none.
    pub fn gate_uid(&self, agent: &AgentId) -> Option<Option<u32>> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Gate))
            .filter(|c| c.ready)
            .map(|c| c.uid)
    }

    /// **Whether the agent's admin connection takes a held turn's answer**
    /// (the contract's section 8.17): its hello stated
    /// [`capability::HOLD`]. `None` where no admitted admin connection
    /// stands.
    pub fn takes_holds(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.holds)
    }

    /// **Whether the agent's admin connection takes a replay** (Spec 7.16):
    /// its hello stated [`capability::REPLAY`]. `None` where no admitted admin
    /// connection stands.
    pub fn takes_replays(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.replays)
    }

    /// **Whether it takes a replay that plays on** (Spec 7.16): its hello
    /// stated [`capability::PLAY_ON`] beside it.
    pub fn takes_play_on(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.replays && c.plays_on)
    }

    /// **Whether the agent keeps save points by an ask of ours** (Spec 7.13):
    /// its hello stated [`capability::KEEP`] and its ceiling carries the line.
    /// `None` where no admitted admin connection stands.
    pub fn takes_keeps(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| {
                let ceiling = c.ceiling.as_deref();
                c.keeps_points && ceiling.is_some_and(|set| set.contains(keeping::LINE))
            })
    }

    /// **No other message leaves for `agent`**, for as long as what is given here
    /// is kept: the first one of a talk that plays on has not gone yet, or the
    /// agent is unloaded for a replay.
    pub(crate) fn first_waits(&self, agent: &AgentId) -> FirstWaits {
        let mut waits = self.inner.first_waits.lock().unwrap();
        *waits.entry(agent.clone()).or_default() += 1;
        drop(waits);
        FirstWaits(self.clone(), agent.clone())
    }

    /// **Whether a turn is with the agent**, or may still go to it: any that this
    /// server asked and that nothing has answered.
    pub(crate) fn turn_in_flight(&self, agent: &AgentId) -> bool {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Gate))
            .is_some_and(|c| !c.asks.lock().unwrap().is_empty())
    }

    /// Whether one waits for `agent`.
    pub(crate) fn waits_first(&self, agent: &AgentId) -> bool {
        self.inner.first_waits.lock().unwrap().contains_key(agent)
    }

    /// **What each agent last said of a replay** (Spec 7.16), as it is said:
    /// an agent that said nothing since this server started is not in it.
    pub fn replays_seen(&self) -> watch::Receiver<HashMap<AgentId, crate::replay_ask::Seen>> {
        self.inner.replays_seen.subscribe()
    }

    /// **The name of the run that is loaded**, as the agent's last `show` or
    /// that run's own `load` said it, none where none is known.
    pub(crate) fn run_loaded(&self, agent: &AgentId) -> Option<String> {
        self.inner.run_loaded(agent)
    }

    /// **What the agent is in instead of the talk of `shown`**, once its own
    /// gate gave a message for that one back. Where the last word still names
    /// that one, it is old, and nobody here knows.
    pub(crate) fn other_talk(&self, agent: &AgentId, shown: Option<&str>) -> OtherTalk {
        let run = self.inner.run_loaded(agent);
        let is_in = |shown| self.inner.is_in(agent, run.as_deref(), shown);
        let other = shown.and_then(|shown| is_in(shown).err());
        other.unwrap_or(OtherTalk::NotKnown)
    }

    /// Whether that run takes messages now.
    pub(crate) fn takes(&self, agent: &AgentId) -> Takes {
        self.inner.takes(agent, self.waits_first(agent))
    }

    /// **When the agent was last heard to run, and to be unloaded**, since this
    /// server started.
    pub fn stood(&self, agent: &AgentId) -> crate::replay_ask::Stood {
        let stood = self.inner.stood.lock().unwrap();
        stood.get(agent).copied().unwrap_or_default()
    }

    /// **Whether a stream is on its way to the agent.**
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn crosses(&self, agent: &AgentId) -> bool {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .is_some_and(|c| !c.crossings.is_empty())
    }

    /// **Whether a person's "Read the grants again" would close the
    /// agent's admin connection now** (Spec 7.2, 2.13): an admitted admin
    /// connection stands, one admin line that `granted` carries and the
    /// connection can carry ([`LiveConnection::carried_lines`]) is outside its
    /// ceiling, and nothing is outstanding on it. Its incarnation where it
    /// would, which [`Listener::read_grants_again`] closes only if it still
    /// stands. Nothing is closed here, so the person's first record is
    /// written between the two.
    pub fn grants_again_offered(
        &self,
        agent: &AgentId,
        granted: &BTreeSet<String>,
    ) -> Result<i64, GrantsAgain> {
        let live = self.inner.live.lock().unwrap();
        let conn = live
            .get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.takes_work() && !c.torn)
            .ok_or(GrantsAgain::NotConnected)?;
        let lines = conn.carried_lines();
        let ceiling = conn.ceiling.as_deref();
        // **The enrollment's two lines come with `install-loop`**: no role
        // names them, and an install asks them under that grant (Spec 8.2).
        let theirs = |line: &str| {
            granted.contains(line)
                || (crate::link::admin_service::GATE_LINES.contains(&line)
                    && granted.contains("install-loop"))
        };
        let outside = lines
            .iter()
            .any(|line| theirs(line) && !ceiling.is_some_and(|c| c.iter().any(|v| v == line)));
        if !outside {
            return Err(GrantsAgain::NothingOutside);
        }
        if self.inner.outstanding(agent, conn) {
            return Err(GrantsAgain::Busy);
        }
        Ok(conn.incarnation)
    }

    /// **Close the agent's admin connection so admin-con's next hello reads
    /// the grants again** (Spec 7.2): only the connection of `incarnation`,
    /// still admitted, with nothing outstanding on it, checked under the
    /// live map's lock as the close is pulled. The close is named
    /// [`GRANTS_READ_AGAIN`], one of the server's own, so no contact is
    /// lost; admin-con redials on its backoff.
    pub fn read_grants_again(&self, agent: &AgentId, incarnation: i64) -> Result<(), GrantsAgain> {
        self.inner.close_to_read_grants(agent, incarnation)
    }

    /// **Whether the agent's admin connection's ceiling carries every line
    /// named** (Spec 8): `None` where no admitted admin connection stands.
    pub fn ceiling_carries(&self, agent: &AgentId, lines: &[&str]) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| {
                let ceiling = c.ceiling.as_deref();
                lines
                    .iter()
                    .all(|line| ceiling.is_some_and(|set| set.contains(*line)))
            })
    }

    /// **Whether the agent's admin connection takes a transfer** (Spec
    /// 8.3): not connected, or connected and taking one, or connected with
    /// the reason its hello gave for taking none.
    pub fn transfer_offer(&self, agent: &AgentId) -> TransferOffer {
        let live = self.inner.live.lock().unwrap();
        match live.get(&(agent.clone(), Plane::Admin)).filter(|c| c.ready) {
            None => TransferOffer::NotConnected,
            Some(c) if c.takes_transfer => TransferOffer::Offered,
            Some(c) => TransferOffer::NotOffered(c.no_transfer.clone()),
        }
    }

    /// **Ask the agent's admin-con to transfer `described`'s files** (Spec
    /// 8.3, 6.2), the caller's first record committed before: a ticket is
    /// minted, the transfer held against the live admin connection's
    /// incarnation, and the frame enqueued without waiting. The receiver
    /// hears the transfer's end, admin-con's or its loss.
    pub fn ask_transfer(
        &self,
        agent: &AgentId,
        setup: &str,
        transfer: &str,
        described: crate::link::frames::Described,
    ) -> Result<oneshot::Receiver<crate::link::transfers::TransferEnd>, TransferAskError> {
        let plan = crate::store::transfer::plan_of(&described);
        let live = self.inner.live.lock().unwrap();
        let connection = match live
            .get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.takes_work() && !c.torn)
        {
            None => return Err(TransferAskError::NotConnected),
            Some(c) if !c.takes_transfer => {
                return Err(TransferAskError::NotOffered(c.no_transfer.clone()));
            }
            Some(c) => c,
        };
        let ticket = crate::link::transfers::mint_ticket();
        let (end_tx, end_rx) = oneshot::channel();
        if self
            .inner
            .asked_transfers
            .begin(
                agent.as_str(),
                setup,
                transfer,
                connection.incarnation,
                &ticket,
                plan,
                transfer_bound(&self.inner),
                end_tx,
            )
            .is_err()
        {
            return Err(TransferAskError::Running);
        }
        let frame = ToClient::Transfer {
            transfer: transfer.to_owned(),
            ticket,
            described: Box::new(described),
        };
        if connection.tx.try_send(frame).is_err() {
            self.inner.asked_transfers.end(agent.as_str(), transfer);
            return Err(TransferAskError::NotConnected);
        }
        drop(live);
        // **The bound's own task** (Spec 8.3): past `TRANSFER_BOUND` the
        // transfer ends `ended` and its waiter hears it. It holds the
        // listener weakly, so a stopped listener is not kept for the bound.
        let weak = Arc::downgrade(&self.inner);
        let bound = transfer_bound(&self.inner);
        let (agent, transfer) = (agent.as_str().to_owned(), transfer.to_owned());
        tokio::spawn(async move {
            tokio::time::sleep(bound).await;
            let Some(inner) = weak.upgrade() else {
                return;
            };
            if let Some(waiter) = inner.asked_transfers.end(&agent, &transfer) {
                let why = "the transfer's bound passed without its end";
                end_transfer_row(&inner.store, &transfer, why).await;
                let _ = waiter.send(crate::link::transfers::TransferEnd::Lost(why.to_owned()));
            }
        });
        Ok(end_rx)
    }

    /// A test's lever: this listener's transfers end after `ms`.
    #[cfg(test)]
    pub fn shorten_transfer_bound(&self, ms: u64) {
        self.inner.confirm_bound_ms.store(ms, Ordering::Relaxed);
    }

    /// **The agent's running transfer and each file's progress**, as
    /// admin-con last sent it (Spec 8.3), for the page.
    pub fn transfer_progress(
        &self,
        agent: &AgentId,
    ) -> Option<(String, Vec<crate::link::frames::TransferProgress>)> {
        self.inner.asked_transfers.progress_of(agent.as_str())
    }

    /// **Whether a close of the agent's trace door asks `show`** (Spec 7.2,
    /// 8): the live admin connection's ceiling grants it and its hello
    /// stated [`capability::CLOSE_SHOW`]; `None` where no admitted admin
    /// connection stands.
    pub fn asks_show_at_close(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.close_shows)
    }

    /// **Whether the agent's live admin connection stated `feed`** (Spec
    /// 7.11), so its trace is the catch's; `None` where no admin connection
    /// stands ready.
    pub fn feeds(&self, agent: &AgentId) -> Option<bool> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.ready)
            .map(|c| c.feeds)
    }

    /// **The silence bound**, which a caller waiting for a verb's answer
    /// holds its own wait to.
    pub fn silence(&self) -> Duration {
        self.inner.silence
    }

    /// Stop the next person's ask at `point`: the first notifier fires when
    /// it is reached, and the ask goes on once the second is notified.
    #[cfg(test)]
    pub fn pause_ask_at(
        &self,
        point: AskPoint,
    ) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
        let (reached, release) = (
            Arc::new(tokio::sync::Notify::new()),
            Arc::new(tokio::sync::Notify::new()),
        );
        self.inner
            .pauses
            .lock()
            .unwrap()
            .push((point, reached.clone(), release.clone()));
        (reached, release)
    }

    /// The store the listener writes, for a test's fixtures.
    #[cfg(test)]
    pub fn store(&self) -> &Store {
        &self.inner.store
    }

    /// The live window: one ring per agent, fed by the admin plane.
    pub fn windows(&self) -> &TraceViews {
        &self.inner.windows
    }

    /// The acknowledged position this process holds for an agent's trace
    /// (Spec 7.2), or none.
    pub fn acknowledged(&self, agent: &AgentId) -> Option<Position> {
        self.inner.acknowledged.lock().unwrap().get(agent).cloned()
    }

    /// Whether a connection is installed for the agent's plane.
    pub fn connected(&self, agent: &AgentId, plane: Plane) -> bool {
        self.inner
            .live
            .lock()
            .unwrap()
            .contains_key(&(agent.clone(), plane))
    }

    /// Make the next store write of an observation fail, once.
    #[cfg(test)]
    pub fn fail_next_land(&self) {
        self.inner.fault_next_land.store(true, Ordering::Relaxed);
    }

    /// Set the gap before a held turn's answer is asked again on `busy`,
    /// `HOLD_REASK` in service.
    #[cfg(test)]
    pub fn set_hold_reask(&self, gap: Duration) {
        self.inner
            .hold_reask_ms
            .store(gap.as_millis() as u64, Ordering::Relaxed);
    }

    /// Set the gap before a re-ask of a door's close, `CLOSE_REASK` in
    /// service.
    #[cfg(test)]
    pub fn set_close_reask(&self, gap: Duration) {
        self.inner
            .close_reask_ms
            .store(gap.as_millis() as u64, Ordering::Relaxed);
    }

    /// Make the next store write of an observation never complete, once.
    #[cfg(test)]
    pub fn stall_next_land(&self) {
        self.inner.stall_next_land.store(true, Ordering::Relaxed);
    }

    /// Make the next verb's first record never complete, once.
    #[cfg(test)]
    pub fn stall_next_first(&self) {
        self.inner.stall_next_first.store(true, Ordering::Relaxed);
    }

    /// Make the next setup ask's store call never complete, once.
    #[cfg(test)]
    pub fn stall_next_setup_ask(&self) {
        self.inner.stall_next_setup.store(true, Ordering::Relaxed);
    }

    /// The holds a test keeps and counts (`crate::test_hold`): each
    /// transfer's cache reads, a sweep's reads, the retry worker's reads, a
    /// stalled setup ask's arrivals, a pull's cache open, a `serving` line's
    /// write, a pull's claim past its last byte, the refusals
    /// `already_connected`, the retry worker's passes and the revocation
    /// channel's losses taken.
    #[cfg(test)]
    pub fn read_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.read_hold.clone()
    }
    #[cfg(test)]
    pub fn sweep_read_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.sweep_read_hold.clone()
    }
    #[cfg(test)]
    pub fn worker_read_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.worker_read_hold.clone()
    }
    #[cfg(test)]
    pub fn setup_stalls(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.setup_stalls.clone()
    }
    #[cfg(test)]
    pub fn open_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.open_hold.clone()
    }
    #[cfg(test)]
    pub fn serving_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.serving_hold.clone()
    }
    #[cfg(test)]
    pub fn claim_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.claim_hold.clone()
    }
    #[cfg(test)]
    pub fn already_connected(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.already_connected.clone()
    }
    #[cfg(test)]
    pub fn worker_pass_hold(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.worker_passes.clone()
    }
    #[cfg(test)]
    pub fn losses_taken(&self) -> Arc<crate::test_hold::Hold> {
        self.inner.losses_taken.clone()
    }

    /// The retry worker's passes' times, in order.
    #[cfg(test)]
    pub fn worker_pass_times(&self) -> Vec<tokio::time::Instant> {
        self.inner.worker_pass_times.lock().unwrap().clone()
    }

    /// Bound each transfer by `bound` in place of the silence bound.
    #[cfg(test)]
    pub fn set_transfer_bound(&self, bound: Duration) {
        self.inner
            .transfer_bound_ms
            .store(millis(bound), Ordering::Relaxed);
    }

    /// A test's lever: cut the next transfer after `bytes` of its bytes,
    /// as a dropped connection would, once.
    #[cfg(test)]
    pub fn cut_next_transfer_at(&self, bytes: u64) {
        self.inner.cut_next_transfer.store(bytes, Ordering::Relaxed);
    }

    /// A test's lever: `n` of the transfers' permits, held as `n` transfers
    /// in flight hold them, until the answer is dropped.
    #[cfg(test)]
    pub fn hold_transfer_permits(&self, n: u32) -> tokio::sync::OwnedSemaphorePermit {
        self.inner
            .transfers
            .clone()
            .try_acquire_many_owned(n)
            .expect("the permits are free")
    }

    /// A test's reading: the transfers' permits free, of
    /// `TRANSFERS_IN_FLIGHT`.
    #[cfg(test)]
    pub fn transfers_free(&self) -> usize {
        self.inner.transfers.available_permits()
    }

    /// A test's reading: the `serving` lines sent since the start.
    #[cfg(test)]
    pub fn transfers_served(&self) -> usize {
        self.inner.transfers_served.load(Ordering::Relaxed)
    }

    /// Make the next connection's lookup of its credential fail, once.
    #[cfg(test)]
    pub fn fail_next_lookup(&self) {
        self.inner.fail_next_lookup.store(true, Ordering::Relaxed);
    }

    /// Make the sweep's next `n` reads of the register fail.
    #[cfg(test)]
    pub fn fail_sweep_reads(&self, n: usize) {
        self.inner.fail_sweep_reads.store(n, Ordering::Relaxed);
    }

    /// A test's reading: every setup ask that reached `serve_setup` since
    /// the start, counted on arrival, before its admission or claim.
    #[cfg(test)]
    pub fn setup_asks(&self) -> usize {
        self.inner.setup_asks.load(Ordering::Relaxed)
    }

    /// Make the revocation channel's loop take one more turn as a lost and
    /// re-established channel, which asks a sweep; `losses_taken` counts
    /// each once asked.
    #[cfg(test)]
    pub fn lose_revocation_channel(&self) {
        let _ = self.inner.lose_channel.0.send(());
    }

    /// Make the sweep's retry worker panic at each of its next `n` passes.
    #[cfg(test)]
    pub fn panic_sweep_worker_times(&self, n: u64) {
        self.inner.panic_sweep_worker.store(n, Ordering::Relaxed);
    }

    /// The retry worker's passes so far.
    #[cfg(test)]
    pub fn worker_passes(&self) -> u64 {
        self.inner.worker_passes.arrived()
    }

    /// The coalesced sweep's passes so far, the most that ran at once, and
    /// whether its task runs.
    #[cfg(test)]
    pub fn sweep_passes(&self) -> u64 {
        self.inner.sweep_passes.load(Ordering::SeqCst)
    }
    #[cfg(test)]
    pub fn sweeps_at_once(&self) -> u64 {
        self.inner.sweeps_at_once.load(Ordering::SeqCst)
    }
    #[cfg(test)]
    pub fn sweeping(&self) -> bool {
        self.inner.sweep_running.load(Ordering::SeqCst)
    }

    /// The cache reads' free permits.
    #[cfg(test)]
    pub fn reads_free(&self) -> usize {
        self.inner.reads.available_permits()
    }

    /// Hold every cache read permit, as stalled reads would, until the
    /// answer is dropped.
    #[cfg(test)]
    pub fn hold_every_read(&self) -> tokio::sync::OwnedSemaphorePermit {
        self.inner
            .reads
            .clone()
            .try_acquire_many_owned(TRANSFERS_IN_FLIGHT as u32)
            .expect("every read permit free")
    }

    /// Make the sweep's retry worker panic at its next pass, once.
    #[cfg(test)]
    pub fn panic_sweep_worker(&self) {
        self.panic_sweep_worker_times(1);
    }

    /// Close the credential `fp` as its revoke's notification closes it,
    /// with no change at the store.
    #[cfg(test)]
    pub fn close_credential(&self, fp: &str) {
        self.inner.close_fingerprint(fp);
    }

    /// A test's reading: the cache opens' permits free.
    #[cfg(test)]
    pub fn opens_free(&self) -> usize {
        self.inner.opens.available_permits()
    }

    /// A test's lever: how many closes in a row the retry has counted.
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn set_regrants(&self, agent: &AgentId, tries: u32) {
        let mut regrants = self.inner.regrants.lock().unwrap();
        regrants.insert(agent.clone(), tries);
    }

    /// A test's lever: the empty ceiling's first wait, shortened from
    /// [`GRANTS_AGAIN`].
    #[cfg(test)]
    pub fn set_grants_again(&self, first: Duration) {
        self.inner
            .grants_again_ms
            .store(first.as_millis() as u64, Ordering::Relaxed);
    }

    /// A test's lever: the setup answer bound, shortened from
    /// `SETUP_ANSWER_SECS`.
    #[cfg(test)]
    pub fn set_setup_answer_bound(&self, bound: Duration) {
        self.inner
            .setup_answer_ms
            .store(bound.as_millis() as u64, Ordering::Relaxed);
    }

    /// A test's lever: the next connection's task starts `late` after its
    /// accept, as a busy runtime would start it.
    #[cfg(test)]
    pub fn start_next_late(&self, late: Duration) {
        self.inner
            .start_late_ms
            .store(late.as_millis() as u64, Ordering::Relaxed);
    }

    /// A test's lever: the hello answer bound, shortened from
    /// `HELLO_ANSWER_SECS`.
    #[cfg(test)]
    pub fn set_hello_answer_bound(&self, bound: Duration) {
        self.inner
            .hello_answer_ms
            .store(bound.as_millis() as u64, Ordering::Relaxed);
    }

    /// How many asks the agent's admin connection holds: its pending
    /// replies and its first records.
    #[cfg(test)]
    pub fn held_asks(&self, agent: &AgentId) -> Option<(usize, usize)> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), Plane::Admin)).map(|c| {
            (
                c.pending.lock().unwrap().len(),
                c.asks.lock().unwrap().len(),
            )
        })
    }

    /// The locks that come before that of the agents' last word of a replay,
    /// held for as long as what is given here is kept.
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn holds_the_waits(&self) -> impl Sized + '_ {
        self.inner.first_waits.lock().unwrap()
    }

    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn holds_the_names(&self) -> impl Sized + '_ {
        self.inner.runs.lock().unwrap()
    }

    /// What the agent last said of a replay, taken to be `by` older.
    #[cfg(test)]
    pub fn age_replay_word(&self, agent: &AgentId, by: Duration) {
        self.inner.replays_seen.send_modify(|all| {
            all.get_mut(agent).expect("it said something").at -= by;
        });
    }

    /// The server's own close of the agent's admin link, once it is noted,
    /// taken to be `by` older than it is.
    #[cfg(test)]
    pub async fn age_own_close(&self, agent: &AgentId, by: Duration) {
        let key = (agent.clone(), Plane::Admin);
        let until = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(at) = self.inner.own_closes.lock().unwrap().get_mut(&key) {
                *at -= by;
                return;
            }
            assert!(tokio::time::Instant::now() < until, "no own close is noted");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// Whether an ask of this person's stands on the agent's connection of
    /// the plane. It is put there and sent with no wait between.
    #[cfg(test)]
    pub fn asked_on(&self, agent: &AgentId, plane: Plane, person_id: &str) -> bool {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), plane)).is_some_and(|c| {
            let asks = c.asks.lock().unwrap();
            asks.values().any(|a| a.principal == person_id)
        })
    }

    /// Make the next verb's outcome wait `delay` before its write, once.
    #[cfg(test)]
    pub fn delay_next_outcome(&self, delay: Duration) {
        *self.inner.delay_next_outcome.lock().unwrap() = Some(delay);
    }

    /// Drop the next `n` entry acknowledgements, as a full queue would.
    #[cfg(test)]
    pub fn drop_entry_acks(&self, n: usize) {
        self.inner.drop_entry_acks.store(n, Ordering::Relaxed);
    }

    /// Make the next entry's take fail, once.
    #[cfg(test)]
    pub fn fail_next_entry(&self) {
        self.inner.fault_next_entry.store(true, Ordering::Relaxed);
    }

    /// Whether the agent is known to be at rest (`link::rest`).
    #[cfg(test)]
    pub(crate) fn at_rest(&self, agent: &AgentId, within: Duration) -> bool {
        self.inner.rest.known(agent, within)
    }

    /// An ask of `verb` as gone to the agent, with no frame of it.
    #[cfg(test)]
    pub(crate) fn went(&self, agent: &AgentId, verb: &str) {
        let id = self.inner.next_ask.fetch_add(1, Ordering::Relaxed);
        self.inner.sends(agent, verb, id, || ());
    }

    /// Make the next teardown's store write fail, once.
    #[cfg(test)]
    pub fn fail_next_teardown(&self) {
        self.inner
            .fault_next_teardown
            .store(true, Ordering::Relaxed);
    }

    /// Retry every teardown the store refused, once each; what the retry
    /// task does every second while any stands, and what a sweep does.
    pub async fn reconcile_teardowns(&self) {
        self.inner.reconcile_teardowns().await
    }

    /// How many teardowns still wait for the store.
    pub fn failed_teardowns(&self) -> usize {
        self.inner.failed_teardowns.lock().unwrap().len()
    }

    /// **A test's sweep, run at once** beside any coalesced one (the
    /// Planner's point 6 of 2026-11-30): the listener's own sweeps go
    /// through `request_sweep`, one at a time.
    #[cfg(test)]
    pub async fn sweep_revoked(&self) {
        self.inner.sweep_revoked().await
    }

    /// **The server's own verb across the link** (Spec 7.2, 2.13): routed
    /// to the agent's admin-con, whose answer lands on the row where it is
    /// `show` before it is answered here, and **audited as the server's**,
    /// its first record committed before the frame enters the channel and
    /// its outcome written when the answer lands. **The server asks `show`
    /// only**: any other verb is refused here, before any frame leaves, as
    /// one refusal record, and a refusal the audit cannot record answers
    /// the server's failure instead. **A verb outside the ceiling the live
    /// connection declared is refused here** too, before any record.
    pub async fn verb(&self, agent: &AgentId, verb: &str) -> Result<VerbOutcome, VerbError> {
        if verb != "show" {
            // **Read before the write is polled** (Spec 7.2): a refusal
            // answered as unrecorded was not sent.
            let until = tokio::time::Instant::now() + self.inner.silence;
            #[cfg(test)]
            hold::bound(Point::Refusal, until);
            let refused = deadline::before(
                self.inner.store.audit_refusal(
                    audit::Principal::Server,
                    Target::Agent(agent.as_str()),
                    verb,
                    "the server asks show only",
                ),
                until,
            )
            .await;
            return match refused {
                Ok(Ok(_)) => Err(VerbError::ServerAsksShowOnly {
                    verb: verb.to_owned(),
                }),
                Ok(Err(e)) => {
                    tracing::error!(
                        "{agent}: the server's refusal of {verb} could not be recorded: {e:#}"
                    );
                    Err(VerbError::Audit)
                }
                Err(Passed) => {
                    tracing::error!(
                        "{agent}: the server's refusal of {verb} was not recorded within {:?}",
                        self.inner.silence
                    );
                    Err(VerbError::Audit)
                }
            };
        }
        self.ask_verb(agent, verb).await
    }

    /// **A person's ask admitted, or not**: a place among
    /// `OUTSTANDING_ASKS` and within the person's `PERSON_SHARE`, taken
    /// without waiting. `None` is the server taking no more asks now, which
    /// is no refusal of the person's authority and writes no record.
    pub fn admit_ask(&self, person_id: &str) -> Option<Admission> {
        let mut shares = self.inner.shares.lock().unwrap();
        if shares.get(person_id).copied().unwrap_or(0) >= PERSON_SHARE {
            return None;
        }
        let slot = self.inner.outstanding.clone().try_acquire_owned().ok()?;
        *shares.entry(person_id.to_owned()).or_insert(0) += 1;
        Some(Admission {
            _slot: slot,
            shares: self.inner.shares.clone(),
            person: person_id.to_owned(),
        })
    }

    /// How many persons' slots the agent's connection on the plane holds.
    #[cfg(test)]
    pub fn slots_taken(&self, agent: &AgentId, plane: Plane) -> Option<usize> {
        let live = self.inner.live.lock().unwrap();
        live.get(&(agent.clone(), plane))
            .map(|c| PERSON_SLOTS - c.person_slots.available_permits())
    }

    /// How many persons' asks are outstanding.
    #[cfg(test)]
    pub fn outstanding_asks(&self) -> usize {
        OUTSTANDING_ASKS - self.inner.outstanding.available_permits()
    }

    /// **A person's verb, asked through the server** (Spec 2.13, 8): the
    /// whole ask, from the reservation of its slot to its enqueue and its
    /// refusals' records, runs in a task its caller cannot cancel, which
    /// `Inner::ask_held` describes, **admitted before it is detached** and
    /// carrying its admission until it ends; this waits for that task and
    /// hands back the frame in the channel, or the refusal.
    pub async fn ask_as_person(
        &self,
        admission: Admission,
        asker: &Asker,
        agent: &AgentId,
        act: Act,
    ) -> Result<Enqueued, VerbError> {
        self.ask_under(admission, asker, agent, act).await.1
    }

    /// **[`Listener::ask_as_person`], its admission handed back once the
    /// ask's task ends** (Spec 2.14), so a caller that goes on waiting, a
    /// decision's sequence through its answers and its next ask, holds its
    /// one place throughout and asks again under it rather than admitting
    /// twice. `None` where the ask's task itself ended abnormally, the
    /// admission going with it.
    pub async fn ask_under(
        &self,
        admission: Admission,
        asker: &Asker,
        agent: &AgentId,
        act: Act,
    ) -> (Option<Admission>, Result<Enqueued, VerbError>) {
        let (admission, asked, _) = self.ask_under_raising(admission, asker, agent, act).await;
        (admission, asked)
    }

    /// **[`Listener::ask_under`], saying whether it raised an alert** for
    /// its refusal, so a caller that raises its own for the same failure,
    /// a reload left half done, raises none where this one did (Spec 2.14).
    pub async fn ask_under_raising(
        &self,
        admission: Admission,
        asker: &Asker,
        agent: &AgentId,
        act: Act,
    ) -> (Option<Admission>, Result<Enqueued, VerbError>, bool) {
        self.asked_by(admission, asker, agent, act, None).await
    }

    /// **[`Listener::ask_under`] by the caller's deadline `by`** (Spec
    /// 2.17): the ask's whole task, the slot's wait included, ends by `by`
    /// or by its own silence bound, whichever comes first, so a caller
    /// whose own wait is shorter than the listener's gets its answer within
    /// it and leaves no task behind that could enqueue later. Past `by`
    /// before the enqueue the ask is refused `PastAskersDeadline`, nothing
    /// asked, or `Stalled` where the listener's own bound was the earlier;
    /// an ask enqueued by `by` is the caller's to wait for, and its outcome
    /// is written at admin's answer as any ask's.
    pub async fn ask_under_by(
        &self,
        admission: Admission,
        asker: &Asker,
        agent: &AgentId,
        act: Act,
        by: tokio::time::Instant,
    ) -> (Option<Admission>, Result<Enqueued, VerbError>) {
        let (admission, asked, _) = self.asked_by(admission, asker, agent, act, Some(by)).await;
        (admission, asked)
    }

    /// The one body of [`Listener::ask_under_raising`] and
    /// [`Listener::ask_under_by`]: `by`, where given, the caller's deadline.
    async fn asked_by(
        &self,
        admission: Admission,
        asker: &Asker,
        agent: &AgentId,
        act: Act,
        by: Option<tokio::time::Instant>,
    ) -> (Option<Admission>, Result<Enqueued, VerbError>, bool) {
        let (inner, asker_, agent_) = (self.inner.clone(), asker.clone(), agent.clone());
        let (plane, subject) = (act.plane(), act.line().to_owned());
        let task = async move {
            let mut authorized = false;
            let message = act.message().cloned();
            let asked = inner
                .ask_held(&asker_, &agent_, act, by, &mut authorized)
                .await;
            // **A message that never left gives its number back** (Spec
            // 2.18), before its program hears that nothing was sent.
            if asked.is_err()
                && let Some(message) = message
                && let Some(first) = message.written()
            {
                inner
                    .forget_message(&agent_, &message.program, &first)
                    .await;
            }
            (asked, authorized, admission)
        };
        let (asked, authorized, admission) = match tokio::spawn(task).await {
            Ok((asked, authorized, admission)) => (asked, authorized, Some(admission)),
            Err(e) => {
                tracing::error!("{agent}: a person's {subject} was not asked: its task ended: {e}");
                (
                    Err(VerbError::Server(format!("the ask's task ended: {e}"))),
                    false,
                    None,
                )
            }
        };
        // **A refusal for a system reason is an alert** (Spec 2.14), **and
        // only where the act's authorization stood**: the session standing
        // and a grant carrying the act. A failure before that check is the
        // server's log line at error and never an alert, so a person holding
        // no grant on an agent raises nothing on it. Not an authorization
        // refusal either, which is the audit's, and not a shed request,
        // which by design leaves no trace. NotConnected, Busy,
        // OutsideCeiling and Lost are reached only past the check. An agent
        // that takes no ask of what it keeps is no fault (Spec 7.13).
        let takes_none =
            subject == keeping::LINE && matches!(&asked, Err(VerbError::OutsideCeiling { .. }));
        let raises = authorized
            && !takes_none
            && matches!(
                &asked,
                Err(VerbError::NotConnected
                    | VerbError::Busy
                    | VerbError::Stalled
                    | VerbError::PastAskersDeadline
                    | VerbError::Audit
                    | VerbError::Lost
                    | VerbError::OutsideCeiling { .. }
                    | VerbError::Server(_))
            );
        if raises && let Err(refused) = &asked {
            // **Which bound passed** (Spec 2.14, 2.17): the asker's
            // deadline is not the listener's silence bound, and the alert
            // names it, with whose it was.
            let detail = match refused {
                VerbError::PastAskersDeadline => format!(
                    "the bound that passed was the deadline the ask's asker gave, {}, and not the server's own silence bound of {:?}",
                    match asker.through {
                        Through::Hooks(_) => "the hooks' door's for an act through admin-con",
                        Through::Session(_) | Through::Program(_) => "its caller's",
                    },
                    self.inner.silence
                ),
                _ => String::new(),
            };
            self.inner.alerts.raise(failure_of(
                agent,
                plane,
                &subject,
                None,
                asker.person_id.clone(),
                Raised {
                    kind: AlertKind::Refused,
                    summary: format!("{subject} was not asked: {refused}"),
                    detail,
                    reason: serde_json::json!({ "refusal": refused.to_string() }),
                    options: Vec::new(),
                    outcome: "refused",
                },
            ));
        }
        (admission, asked, raises)
    }

    /// A person's verb, admitted, asked, and its answer awaited without a
    /// bound.
    pub async fn verb_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        verb: &str,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::Verb(verb.to_owned()))
            .await?
            .answer()
            .await
    }

    /// **A person's install of a saved loop** (Spec 7.4, 2.13), admitted,
    /// asked through the same held ask as a verb, and admin's answer awaited
    /// without a bound: `install-loop` must be in the person's grants on the
    /// agent and in the connection's ceiling, and the connection must have
    /// stated `loop`.
    pub async fn install_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: LoopInstall,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::InstallLoop(install))
            .await?
            .answer()
            .await
    }

    /// **A person's read of the loop** (Spec 7.4, 2.13), on the same terms
    /// with `read-loop`, its answer awaited without a bound.
    pub async fn read_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<LoopBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ReadLoop)
            .await?
            .loop_read()
            .await
    }

    /// **A person's read of one loop by name** (Spec 7.12, 2.13), on the
    /// same terms as [`Listener::read_loop_for_person`], the connection
    /// having stated `named`; its laid loop names the loop asked.
    pub async fn read_named_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: &str,
    ) -> Result<LoopBack, VerbError> {
        let name = LoopName::new(name).map_err(VerbError::Server)?;
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ReadNamedLoop(name))
            .await?
            .loop_read()
            .await
    }

    /// **A person's list of the laid loops** (Spec 7.12, 2.13), under
    /// `read-loop`'s grant, the connection having stated `named`; its
    /// answer awaited without a bound.
    pub async fn list_loops_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<LoopsBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ListLoops)
            .await?
            .loops_read()
            .await
    }

    /// **A person's removal of one laid loop** (Spec 7.12, 2.13), on the
    /// same terms with `remove-loop`, the connection having stated `named`;
    /// beside its first record stands the name. admin's answer is awaited
    /// without a bound.
    pub async fn remove_loop_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: &str,
    ) -> Result<VerbOutcome, VerbError> {
        let name = LoopName::new(name).map_err(VerbError::Server)?;
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::RemoveLoop(name, None))
            .await?
            .answer()
            .await
    }

    /// **A person's set of a channel's conversation** (Spec 7.12, 2.13), on
    /// the same terms with `set-conversation`, the connection having stated
    /// `conversation`; beside its first record stand the channel and the
    /// conversation. admin's answer is awaited without a bound.
    pub async fn set_conversation_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        set: ConversationSet,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::SetConversation(set))
            .await?
            .answer()
            .await
    }

    /// **A person's install of the tables alone** (Spec 7.12, 2.13), on the
    /// same terms with `install-tables`, the connection having stated
    /// `hold`; beside its first record stand the version laid, each table
    /// and each row sent, never a value. admin's answer is awaited without
    /// a bound. At an answer of exit 0, which the door has checked names a
    /// save point, the connection that took it keeps the save point in its
    /// `ok` outcome's own transaction, before this wait is answered and
    /// whether or not it still waits (#472).
    pub async fn install_tables_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: TablesInstall,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::InstallTables(install))
            .await?
            .answer()
            .await
    }

    /// **A person's install of the agent's system prompt** (Spec 7.5, 2.13),
    /// admitted, asked through the same held ask as a verb, and admin's
    /// answer awaited without a bound: `seed` must be in the person's grants
    /// on the agent and in the connection's ceiling, and the connection must
    /// have stated `prompt`. Beside its first record stands the prompt's
    /// digest and length, never its text.
    pub async fn install_prompt_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        install: PromptInstall,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::InstallPrompt(install))
            .await?
            .answer()
            .await
    }

    /// **A person's read of the prompt** (Spec 7.5, 2.13), on the same terms
    /// with `read-prompt`, its answer awaited without a bound.
    pub async fn read_prompt_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<PromptBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::ReadPrompt)
            .await?
            .prompt_read()
            .await
    }

    /// **A person's listing of the save points** (Spec 7.5, 2.13), on the
    /// same terms with `list-save-points`, its answer awaited without a
    /// bound.
    pub async fn save_points_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
    ) -> Result<SavePointsBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::SavePoints)
            .await?
            .save_points()
            .await
    }

    /// **A person's naming of the save point the next load restores** (Spec
    /// 7.5, 2.13), on the same terms with `restore`, the connection having
    /// stated `prompt`; beside its first record stands the save point named.
    /// admin's answer is awaited without a bound.
    pub async fn restore_named_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        name: SaveName,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::RestoreNamed(name))
            .await?
            .answer()
            .await
    }

    /// **A person's answer to a held turn** (the operator contract's section
    /// 8.17, 2.13), on the same terms with the answer's line, `release-turn`
    /// or `refuse-turn`, the connection having stated `hold`; beside its
    /// first record stand the line, the run and the turn. admin's answer is
    /// awaited without a bound. A refusal at exit 1 (`not_held`,
    /// `unanswered` and the others) is the outcome as it came, `failed`.
    /// The ask is a press of its own ([`crate::link::hold::Holds::press`]).
    pub async fn held_turn_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        held: HeldTurnAnswer,
    ) -> Result<VerbOutcome, VerbError> {
        let press = self.inner.holds.press(agent, held.run(), held.turn());
        self.held_turn_of_press(asker, agent, held, press).await
    }

    /// [`Listener::held_turn_for_person`] for the press of number `press`: a
    /// release that a later refusal overtook is [`VerbError::Overtaken`].
    async fn held_turn_of_press(
        &self,
        asker: &Asker,
        agent: &AgentId,
        held: HeldTurnAnswer,
        press: u64,
    ) -> Result<VerbOutcome, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        self.ask_as_person(admission, asker, agent, Act::HeldTurn(held, press))
            .await?
            .answer()
            .await
    }

    /// **The agent's held turn in the server's view** (Spec 6.3, 7.10),
    /// where one stands: read from the trace, cleared by its end.
    pub fn hold(&self, agent: &AgentId) -> Option<crate::link::hold::Hold> {
        self.inner.holds.of(agent)
    }

    /// **A person's answer to a held turn, asked again on `busy`** (Spec
    /// 6.3, 7.10; the Planner's pick of 2026-12-16, approved by the
    /// operator): asked through [`Listener::held_turn_for_person`], each
    /// send its own first record and outcome, in a task the listener owns
    /// and aborts at its halt, so the person's request leaving cuts
    /// nothing. **A `busy` is asked again** every `HOLD_REASK` while the
    /// hold the answer names stands in the server's view, until the hold's
    /// deadline and 30 s past it, and stops at once when the hold clears.
    /// The press waits `wait`, the page's own wait, for the first answer
    /// that is not `busy`, and is answered [`HoldAsked::AskingAgain`] past
    /// it. A `busy` while another press already asks again for the same
    /// hold is [`HoldAsked::AlreadyAsking`], asked no more by this one,
    /// save a refusal while a release is asked again: the refusal takes
    /// its place as the safer answer. **It takes it when it is sent**: no
    /// release pressed before it is sent after it, and that release's asking
    /// ends [`HoldAsked::Superseded`]. The asking ends too at
    /// the deadline and 30 s by the agent's clock, or, where the record
    /// names `hold_ms`, at the read and `hold_ms` and 30 s by the server's
    /// ([`crate::link::hold::Hold::asks_at`]).
    pub async fn answer_hold(
        &self,
        asker: &Asker,
        agent: &AgentId,
        held: HeldTurnAnswer,
        wait: Duration,
    ) -> HoldAsked {
        let (tell, told) = oneshot::channel();
        let (me, asker, agent) = (self.clone(), asker.clone(), agent.clone());
        let press = self.inner.holds.press(&agent, held.run(), held.turn());
        {
            // **No task after the stop** (the Planner's review of #459): the
            // stop sets this flag under the workers' lock before it drains
            // the tasks, so a task pushed while it is down is drained, and a
            // press after it is answered as lost with nothing spawned.
            let workers = self.inner.workers.lock().unwrap();
            if workers.stopped {
                return HoldAsked::Answered(Err(VerbError::Lost));
            }
            let task =
                tokio::spawn(
                    async move { me.ask_hold_again(asker, agent, held, press, tell).await },
                );
            let mut tasks = self.inner.tasks.lock().unwrap();
            tasks.retain(|t| !t.is_finished());
            tasks.push(task);
        }
        match tokio::time::timeout(wait, told).await {
            Ok(Ok(asked)) => asked,
            // The task aborted at the listener's halt before any answer.
            Ok(Err(_)) => HoldAsked::Answered(Err(VerbError::Lost)),
            Err(_) => HoldAsked::AskingAgain,
        }
    }

    /// The asking of [`Listener::answer_hold`], telling the press its first
    /// answer that is not `busy`, or that the hold cleared, or that a
    /// refusal took its place.
    async fn ask_hold_again(
        &self,
        asker: Asker,
        agent: AgentId,
        held: HeldTurnAnswer,
        press: u64,
        tell: oneshot::Sender<HoldAsked>,
    ) {
        use crate::link::admin_service::HeldAnswer;
        use crate::link::hold::{Start, Still};
        let holds = &self.inner.holds;
        let (run, turn, answer) = (held.run().to_owned(), held.turn().to_owned(), held.answer());
        let mut tell = Some(tell);
        let mut ticket = None;
        let mut halting = self.inner.halting.subscribe();
        let ended = |tell: &mut Option<oneshot::Sender<HoldAsked>>, how: HoldAsked| {
            if let Some(tell) = tell.take() {
                let _ = tell.send(how);
            }
        };
        loop {
            let asked = self
                .held_turn_of_press(&asker, &agent, held.clone(), press)
                .await;
            // **Overtaken at its frame, or while its `busy` was on its way**:
            // asked no more.
            let busy = matches!(&asked, Err(VerbError::Fault(f)) if f.kind == VerbFault::BUSY);
            if matches!(&asked, Err(VerbError::Overtaken))
                || busy
                    && answer == HeldAnswer::Release
                    && holds.overtaken(&agent, &run, &turn, press)
            {
                return ended(&mut tell, HoldAsked::Superseded(HeldAnswer::Refuse));
            }
            let within = busy
                && holds
                    .of(&agent)
                    .is_some_and(|h| h.is(&run, &turn) && h.asks_at(Utc::now()));
            if within {
                let mine = match ticket {
                    Some(mine) => mine,
                    None => match holds.start_asking(&agent, &run, &turn, answer) {
                        Start::Started(mine) => {
                            ticket = Some(mine);
                            mine
                        }
                        Start::AlreadyAsking(by) => {
                            return ended(&mut tell, HoldAsked::AlreadyAsking(by));
                        }
                        Start::Cleared => return ended(&mut tell, HoldAsked::Cleared),
                    },
                };
                let gap = Duration::from_millis(self.inner.hold_reask_ms.load(Ordering::Relaxed));
                tokio::select! {
                    _ = tokio::time::sleep(gap) => {}
                    _ = halting.changed() => {
                        holds.stop_asking(&agent, &run, &turn, mine, None);
                        return;
                    }
                }
                match holds.still_asking(&agent, &run, &turn, mine) {
                    Still::Mine => continue,
                    Still::Superseded(by) => {
                        tracing::info!(
                            "{agent}: the hold run {run} turn {turn}: {} replaced {} asked again",
                            by.line(),
                            answer.line()
                        );
                        return ended(&mut tell, HoldAsked::Superseded(by));
                    }
                    Still::Cleared => {
                        tracing::info!(
                            "{agent}: the hold run {run} turn {turn} cleared while its answer was asked again"
                        );
                        return ended(&mut tell, HoldAsked::Cleared);
                    }
                }
            }
            let said = hold_said(&asked);
            match ticket {
                Some(mine) => holds.stop_asking(&agent, &run, &turn, mine, Some(said)),
                None => holds.said(&agent, &run, &turn, said),
            }
            return ended(&mut tell, HoldAsked::Answered(asked));
        }
    }

    /// **A person's turn** (Spec 7.1, 2.13), admitted, placed through the
    /// same held ask as a verb, and its close awaited without a bound. **No
    /// deadline on the close**: the gate serializes turns and a queued turn
    /// legitimately waits; a connector that drops with the turn in flight
    /// answers it `Unanswered`, its outcome unknown.
    pub async fn turn_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        text: &str,
    ) -> Result<GateClose, TurnError> {
        let admission = self
            .admit_ask(&asker.person_id)
            .ok_or(TurnError::Refused(VerbError::Shed))?;
        match self
            .ask_as_person(admission, asker, agent, Act::Turn(TurnText::new(text)))
            .await
        {
            Ok(enqueued) => enqueued.close().await,
            Err(VerbError::NotConnected) => Err(TurnError::NotConnected),
            Err(refused) => Err(TurnError::Refused(refused)),
        }
    }

    /// The server's own verb across the link, its frame's principal and its
    /// first record's the server.
    async fn ask_verb(&self, agent: &AgentId, verb: &str) -> Result<VerbOutcome, VerbError> {
        let v = verb.to_owned();
        let frame = |id| ToClient::Verb {
            id,
            verb: v,
            principal: Principal::Server,
        };
        self.ask_own(agent, verb, frame, Expect::Nothing).await
    }

    /// An ask of the server's own, answered by a `verb` frame.
    async fn ask_own(
        &self,
        agent: &AgentId,
        verb: &str,
        frame: impl FnOnce(u64) -> ToClient,
        expects: Expect,
    ) -> Result<VerbOutcome, VerbError> {
        let principal = audit::Principal::Server;
        match self.inner.ask(agent, verb, principal, frame, expects).await {
            Ok(FromClient::Verb {
                outcome: Some(o), ..
            }) => Ok(o),
            Ok(FromClient::Verb { error: Some(e), .. }) => Err(VerbError::Fault(e)),
            Err(AskError::OutsideCeiling(ceiling)) => Err(VerbError::OutsideCeiling {
                verb: verb.to_owned(),
                ceiling,
            }),
            Err(AskError::Unanswered) => Err(VerbError::Unanswered),
            Err(AskError::Audit) => Err(VerbError::Audit),
            _ => Err(VerbError::NotConnected),
        }
    }

    /// **The server's mark for a pack, or its lifting** (Spec 7.13), its first
    /// record the server's, whose answer is waited for `within`.
    pub(super) async fn keep_as_server(
        &self,
        agent: &AgentId,
        asked: KeepAsk,
        within: Duration,
    ) -> Result<VerbOutcome, VerbError> {
        let expects = Expect::Keeps(asked.clone());
        let frame = |id| keep_frame(id, Principal::Server, asked);
        let answer = self.ask_own(agent, keeping::LINE, frame, expects);
        let answer = tokio::time::timeout(within, answer).await;
        answer.unwrap_or(Err(VerbError::Unanswered))
    }

    /// **The server's listing of the save points** (Spec 7.13), on the same
    /// terms with `list-save-points`.
    pub(super) async fn save_points_as_server(
        &self,
        agent: &AgentId,
        within: Duration,
    ) -> Result<SavePointsBack, VerbError> {
        const LIST: &str = "list-save-points";
        let frame = |id| ToClient::Verb {
            id,
            verb: LIST.to_owned(),
            principal: Principal::Server,
        };
        let answer = self.ask_own(agent, LIST, frame, Expect::SavePoints);
        let answer = tokio::time::timeout(within, answer).await;
        SavePointsBack::of(answer.unwrap_or(Err(VerbError::Unanswered))?)
    }
}

impl Inner {
    /// The gap before a re-ask of a door's close: `CLOSE_REASK`, or what a
    /// test set.
    fn close_reask(&self) -> Duration {
        Duration::from_millis(self.close_reask_ms.load(Ordering::Relaxed))
    }

    /// **The record step** (Spec 2.13): a verb's first record, written
    /// before its frame enters the channel, for `Inner::ask` and `ask_show`
    /// alike. **The duty to answer the first `failed` is owned from before
    /// its insert until its frame is in the channel**:
    ///
    /// - the record's identity is drawn here and the `Unsent` guard armed
    ///   with it before the insert, which takes the record's outcome lock;
    /// - the insert runs in a task of its own, which its asker cannot
    ///   cancel, and hands the armed guard back; a guard dropped anywhere,
    ///   in the task on an insert error or a lost answer, in the hand-over
    ///   where the asker is gone, or in the ask before its send completes,
    ///   answers the first `failed` under the same lock, so only once the
    ///   insert's transaction has ended, and only where it landed;
    /// - the asker waits to the silence bound, so a store that stalls never
    ///   holds an ask, or the connection task asking its own `show`, past
    ///   it; the task finishes on its own and its guard answers.
    ///
    /// 6b2 holds the identity exclusion shared from the person's check
    /// across this step to the enqueue.
    async fn record_ask(
        &self,
        ask: u64,
        agent: &AgentId,
        verb: &str,
        principal: audit::Principal<'_>,
    ) -> anyhow::Result<Unsent> {
        let first = audit::draw_audit_id();
        let record = audit::FirstRecord::new(principal, Target::Agent(agent.as_str()), verb);
        let unsent = Unsent {
            id: ask,
            agent: agent.clone(),
            first: Some(first.clone()),
            store: self.store.clone(),
            silence: self.silence,
            pending: None,
            asks: None,
            armed: true,
        };
        let (store, silence, owner) = (self.store.clone(), self.silence, agent.clone());
        #[cfg(test)]
        let stall = self.stall_next_first.swap(false, Ordering::Relaxed);
        let (hand_over, handed) = oneshot::channel();
        tokio::spawn(async move {
            let insert = async {
                #[cfg(test)]
                if stall {
                    std::future::pending::<()>().await;
                }
                store.audit_first_as(&first, &record).await
            };
            // **Read before the insert is polled** (Spec 7.2): a first still
            // waiting when the bound passes is never committed, so the guard
            // this task drops finds no first to answer.
            let until = tokio::time::Instant::now() + silence;
            #[cfg(test)]
            hold::bound(Point::FirstRecord, until);
            match deadline::before(insert, until).await {
                // A receiver gone hands the guard back here, and it drops.
                Ok(Ok(())) => {
                    let _ = hand_over.send(unsent);
                }
                Ok(Err(e)) => {
                    tracing::error!("{owner}: the first record {first} was not written: {e:#}");
                }
                Err(Passed) => tracing::error!(
                    "{owner}: the first record {first} was not written within {silence:?}"
                ),
            }
        });
        match tokio::time::timeout(self.silence, handed).await {
            Ok(Ok(unsent)) => Ok(unsent),
            Ok(Err(_)) => anyhow::bail!("not written"),
            Err(_) => anyhow::bail!("not written within {:?}", self.silence),
        }
    }

    /// **A program's message whose frame never left**, its row taken back
    /// within the silence bound (Spec 2.18). One that could not be stays as
    /// sent, so it is never sent again under its number.
    async fn forget_message(&self, agent: &AgentId, program: &str, first: &str) {
        let until = tokio::time::Instant::now() + self.silence;
        let forgotten = self.store.forget_program_message(program, first);
        match deadline::before(forgotten, until).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::error!(
                "{agent}: a program's message that never left could not give its number back: {e:#}"
            ),
            Err(Passed) => tracing::error!(
                "{agent}: a program's message that never left did not give its number back within {:?}",
                self.silence
            ),
        }
    }

    /// **A verb's outcome, naming its first** (Spec 2.13), bounded. One that
    /// cannot be written is logged at error and changes nothing else: the
    /// act already happened, or never left.
    ///
    /// **The write is tried again** within the same bound (CodeRabbit on
    /// #400): up to `OUTCOME_TRIES` times, pausing 1, 2 and 4 seconds, and
    /// after a failed try it stops where the outcome has landed, since the
    /// one-outcome index refuses a repeat of a try that committed. A `load`
    /// answered `ok` records the agent's first load in the outcome's own
    /// insert (migration `0066`), so a store failing for a moment does not
    /// leave a loaded agent held.
    ///
    /// **The tries after the first stay inside `retry_until`**, the
    /// caller's own deadline where it has one (CodeRabbit on #400): the
    /// admission's, since its landing follows this write and is refused
    /// past it. No pause is taken that would end at or past it, and no try
    /// is polled once it has come, so a failed write hands the landing what
    /// remains of the deadline, as a single try did. The first try keeps the
    /// silence bound alone, so an answer near the deadline still has its
    /// outcome.
    ///
    /// **`kept` is the save point an `ok` outcome keeps** (Spec 7.9, 7.12):
    /// written with it in one transaction at every try, so neither lands
    /// without the other. **`ends` marks a loop's install or removal**
    /// (Spec 2.17): its `ok` outcome ends the request the try was asked
    /// from in the same transaction, at every try.
    async fn record_outcome(
        &self,
        agent: &AgentId,
        first: &str,
        ok: bool,
        kept: Option<(audit::SavePointOf, &str)>,
        retry_until: Option<tokio::time::Instant>,
        ends: bool,
    ) {
        let kept = kept.filter(|_| ok);
        let write = || async move {
            match kept {
                Some((of, save_point)) => {
                    self.store
                        .audit_outcome_keeping(first, of, save_point)
                        .await
                }
                None if ends => self.store.audit_outcome_ending(first, ok).await,
                None => self.store.audit_outcome(first, ok).await,
            }
        };
        // **Read before the write is polled** (Spec 7.2): an outcome logged
        // as unwritten was not sent.
        let until = tokio::time::Instant::now() + self.silence;
        let retry_until = retry_until.map_or(until, |by| by.min(until));
        let outcome = async {
            #[cfg(test)]
            {
                let delay = self.delay_next_outcome.lock().unwrap().take();
                if let Some(delay) = delay {
                    tokio::time::sleep(delay).await;
                }
            }
            let failed = match write().await {
                Ok(id) => return Ok(id),
                Err(e) => e,
            };
            let retried = async {
                let mut failed = failed;
                let mut tries = 1u32;
                loop {
                    if matches!(self.store.audit_outcome_landed(first).await, Ok(true)) {
                        return Ok(String::new());
                    }
                    if tries >= OUTCOME_TRIES {
                        return Err(failed);
                    }
                    let pause = OUTCOME_PAUSE * 2u32.pow(tries - 1);
                    if tokio::time::Instant::now() + pause >= retry_until {
                        return Err(failed.context(format!(
                            "try {tries} failed, and its pause would end past the caller's deadline"
                        )));
                    }
                    tracing::warn!(
                        "{agent}: the outcome of {first} was not written, try {tries}: {failed:#}"
                    );
                    tokio::time::sleep(pause).await;
                    match write().await {
                        Ok(id) => return Ok(id),
                        Err(e) => failed = e,
                    }
                    tries += 1;
                }
            };
            match deadline::before(retried, retry_until).await {
                Ok(retried) => retried,
                Err(Passed) => Err(anyhow::anyhow!(
                    "its tries after the first did not answer by the caller's deadline"
                )),
            }
        };
        #[cfg(test)]
        hold::bound(Point::Outcome, until);
        match deadline::before(outcome, until).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => {
                tracing::error!("{agent}: the outcome of {first} could not be written: {e:#}")
            }
            Err(Passed) => tracing::error!(
                "{agent}: the outcome of {first} was not written within {:?}",
                self.silence
            ),
        }
    }

    /// **The server's own ask** (Spec 2.13): its `show`, on the admin
    /// plane, its first record the server's. Every other frame either plane
    /// carries is a person's, through `Inner::ask_held`, so no frame leaves
    /// the server without its first record.
    async fn ask(
        &self,
        agent: &AgentId,
        verb: &str,
        principal: audit::Principal<'_>,
        make: impl FnOnce(u64) -> ToClient,
        expects: Expect,
    ) -> Result<FromClient, AskError> {
        // **The ceiling is the live connection's own**, checked under the
        // same lock that found the connection (Spec 8), and so is the
        // capability of an ask that needs one.
        let admits = |conn: &LiveConnection| {
            let ceiling = conn.ceiling.as_deref().cloned().unwrap_or_default();
            if ceiling.contains(verb) && (verb != keeping::LINE || conn.keeps_points) {
                Ok(())
            } else {
                Err(AskError::OutsideCeiling(ceiling.into_iter().collect()))
            }
        };
        let enqueued = self
            .enqueue(agent, verb, principal, admits, make, expects)
            .await?;
        // Enqueued: from here an ended connection leaves the ask's outcome
        // unknown rather than never sent.
        enqueued.reply.await.map_err(|_| AskError::Unanswered)
    }

    /// **An ask of the server's or a person's, to its enqueue**: the
    /// connection found and admitted by `admits` under the live map's lock,
    /// the first record committed, the frame in the channel. Answers the
    /// first record and the answer's receiver, whose guard takes the ask
    /// out of the pending map when dropped.
    async fn enqueue(
        &self,
        agent: &AgentId,
        verb: &str,
        principal: audit::Principal<'_>,
        admits: impl FnOnce(&LiveConnection) -> Result<(), AskError>,
        make: impl FnOnce(u64) -> ToClient,
        expects: Expect,
    ) -> Result<AskEnqueued, AskError> {
        let trace_asked = verb == TRACE_FULL;
        let id = self.next_ask.fetch_add(1, Ordering::Relaxed);
        let plane = Plane::Admin;
        // **Checked before any record**: no ready connection, or a verb
        // outside its ceiling, asks nothing and writes nothing.
        let incarnation = {
            let live = self.live.lock().unwrap();
            let conn = live
                .get(&(agent.clone(), plane))
                .filter(|c| c.takes_work())
                .ok_or(AskError::NotConnected)?;
            admits(conn)?;
            conn.incarnation
        };
        // **The first record commits before the frame enters the channel**
        // (Spec 2.13), outside the live map's lock since it awaits the
        // store.
        // **Armed from before the record until the frame is in the
        // channel.**
        let mut unsent = match self.record_ask(id, agent, verb, principal).await {
            Ok(unsent) => unsent,
            Err(e) => {
                tracing::error!(
                    "{agent} ({plane}): the first record of {verb} could not be written, nothing asked: {e:#}"
                );
                return Err(AskError::Audit);
            }
        };
        let first = unsent.first.clone();
        // **What is asked to be kept stands beside its first record** (Spec
        // 7.13), before its frame.
        if let (Expect::Keeps(asked), Some(first)) = (&expects, &first) {
            let until = tokio::time::Instant::now() + self.silence;
            let recorded = self.store.record_keep(first, agent, None, asked);
            let why = match deadline::before(recorded, until).await {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(format!("{e:#}")),
                Err(Passed) => Some("not within the bound".to_owned()),
            };
            if let Some(why) = why {
                tracing::error!(
                    "{agent}: the record beside {verb} {first} could not be written, nothing asked: {why}"
                );
                return Err(AskError::Audit);
            }
        }
        // **A `trace_full` is written on the agent's row before its frame**
        // (Spec 7.11), so no landing of it, a fault at once among them,
        // meets a row that does not name it. A row that cannot be written
        // asks nothing, its first answered `failed`.
        if trace_asked
            && let Some(first) = &first
            && let Err(e) = self.store.trace_asked(agent, first).await
        {
            tracing::error!(
                "{agent}: trace_full {first} could not be written on its row, nothing asked: {e:#}"
            );
            return Err(AskError::Audit);
        }
        let (reply_tx, reply_rx) = oneshot::channel();
        // **The sender is inserted in the same critical section that found
        // the connection**: a teardown then either sees the entry and drops
        // its pending map, failing this await, or has already removed it and
        // this finds no connection. Inserted outside the lock, the sender
        // could land in a map nothing reads and wait forever. **Found again
        // as the incarnation checked above**, so the ceiling that admitted
        // the verb is the one it is sent under.
        let found = {
            let live = self.live.lock().unwrap();
            live.get(&(agent.clone(), plane))
                .filter(|c| c.takes_work() && c.incarnation == incarnation)
                .map(|conn| {
                    conn.pending.lock().unwrap().insert(id, reply_tx);
                    // **Every ask is recorded with its verb**, so its
                    // answer is checked against it.
                    conn.asks.lock().unwrap().insert(
                        id,
                        Asked {
                            verb: verb.to_owned(),
                            first: first.clone(),
                            principal: "server".to_owned(),
                            at: Utc::now(),
                            expects: expects.clone(),
                            keeps: None,
                        },
                    );
                    (
                        conn.tx.clone(),
                        conn.pending.clone(),
                        conn.asks.clone(),
                        conn.close.clone(),
                        conn.silent.clone(),
                    )
                })
        };
        // **A frame that never entered the channel is an act that never
        // happened**: each return below, and a drop of this future at the
        // send, leaves `unsent` to answer its first `failed`.
        let Some((tx, pending, asks, close, silent)) = found else {
            return Err(AskError::NotConnected);
        };
        unsent.pending = Some(pending.clone());
        unsent.asks = Some(asks);
        // **Bounded like every enqueue, and a bound that passes is the
        // peer gone silent**: a connector that stopped reading fills the
        // write channel, and the connection task, which on the gate plane
        // sends nothing of its own, would otherwise live on while every
        // ask failed. The ask fails and the connection is closed as silent.
        // A send that does not complete leaves nothing in the channel.
        #[cfg(test)]
        if trace_asked {
            let stall = self
                .trace_full_stall
                .lock()
                .unwrap()
                .as_ref()
                .filter(|(a, _)| a == agent)
                .map(|(_, n)| n.clone());
            if let Some(stall) = stall {
                stall.notified().await;
            }
        }
        match tokio::time::timeout(self.silence, tx.reserve()).await {
            Ok(Ok(permit)) => {
                self.sends(agent, verb, id, || permit.send(make(id)));
                unsent.disarm();
            }
            Ok(Err(_)) => return Err(AskError::NotConnected),
            Err(_) => {
                tracing::warn!(
                    "{agent} ({plane}): an ask could not be enqueued within the bound, the peer stopped reading"
                );
                silent.store(true, Ordering::Relaxed);
                let _ = close.send(true);
                return Err(AskError::NotConnected);
            }
        }
        Ok(AskEnqueued {
            first,
            reply: reply_rx,
            _unask: Unask(pending.clone(), id),
        })
    }

    /// **What a `trace_full` asks**, read from the store under the agent's
    /// order lock, so an ask never sends a setting a later change replaced.
    async fn trace_full_values(
        &self,
        agent: &AgentId,
        asks: TraceFullAsks,
    ) -> Option<(Option<OnFull>, Option<u64>, bool)> {
        if asks == TraceFullAsks::Read {
            return Some((None, None, false));
        }
        match self.store.trace_setting(agent).await {
            Ok(row) => {
                let (on_full, buffer, stood_in) = row
                    .map(|row| {
                        let (on_full, buffer) = row.ask();
                        (on_full, buffer, row.buffer.is_none() && buffer.is_some())
                    })
                    .unwrap_or((None, None, false));
                Some(match asks {
                    TraceFullAsks::OnFullAlone => (on_full, None, false),
                    _ => (on_full, buffer, stood_in),
                })
            }
            Err(e) => {
                tracing::error!(
                    "{agent}: the trace's settings did not read, trace_full not asked: {e:#}"
                );
                None
            }
        }
    }

    /// **The server's `trace_full`** (Spec 7.11): what `asks` names, read
    /// from the store under the agent's order lock and asked of the
    /// agent's admin-con where its hello stated `feed`, audited as the
    /// server's own, the ask written on the agent's row. The answer lands
    /// at the door; this waits for it within [`TRACE_FULL_WAIT`] and writes
    /// the ask not confirmed where none came. Answers the landing with the
    /// values asked and whether a cleared size was stood in by the ceiling.
    async fn trace_full_once(
        &self,
        agent: &AgentId,
        asks: TraceFullAsks,
    ) -> Result<(TraceFullLanded, Option<OnFull>, Option<u64>, bool), AskError> {
        let order = self
            .trace_full_order
            .lock()
            .unwrap()
            .entry(agent.clone())
            .or_default()
            .clone();
        let held = order.lock().await;
        let sent = self.trace_full_values(agent, asks).await;
        let enqueued = match sent {
            None => Err(AskError::Audit),
            Some((on_full, buffer, _)) => {
                self.enqueue(
                    agent,
                    TRACE_FULL,
                    audit::Principal::Server,
                    |conn| {
                        if conn.feeds {
                            Ok(())
                        } else {
                            Err(AskError::NotConnected)
                        }
                    },
                    |id| ToClient::TraceFull {
                        id,
                        on_full,
                        buffer,
                    },
                    Expect::Nothing,
                )
                .await
            }
        };
        drop(held);
        {
            // Cloned only under the map's lock, so two counts are the map's
            // and this ask's alone: nothing else holds or waits on it.
            let mut map = self.trace_full_order.lock().unwrap();
            if Arc::strong_count(&order) == 2 {
                map.remove(agent);
            }
        }
        let enqueued = enqueued?;
        let (on_full, buffer, stood_in) = sent.expect("an ask is enqueued only with its values");
        let first = enqueued.first.clone().unwrap_or_default();
        let wait = Duration::from_millis(self.trace_full_wait_ms.load(Ordering::Relaxed));
        let answer = tokio::time::timeout(wait, enqueued.reply).await;
        let unconfirmed = |why: String| async move {
            if let Err(e) = self.store.trace_unconfirmed(agent, &first).await {
                tracing::error!(
                    "{agent}: trace_full {first} not confirmed, and that was not written: {e:#}"
                );
            }
            Ok(TraceFullLanded::Unconfirmed(why))
        };
        let landed = match answer {
            Ok(Ok(FromClient::TraceFull {
                answer: Some(answer),
                ..
            })) => Ok(TraceFullLanded::Answered(answer)),
            Ok(Ok(FromClient::TraceFull {
                refused: Some(refused),
                ..
            })) => Ok(TraceFullLanded::Refused(refused)),
            // **A fault is written not confirmed at the door**, as it lands.
            Ok(Ok(FromClient::TraceFull {
                error: Some(fault), ..
            })) => Ok(TraceFullLanded::Unconfirmed(fault.message)),
            Ok(Ok(other)) => unconfirmed(format!("answered with {}", frame_name(&other))).await,
            Ok(Err(_)) => unconfirmed("the connection ended with it in flight".to_owned()).await,
            Err(_) => unconfirmed(format!("no answer within {} ms", wait.as_millis())).await,
        };
        landed.map(|landed| (landed, on_full, buffer, stood_in))
    }

    /// **The server's `trace_full`, with its one retry** (Spec 7.11): the
    /// store's values asked, and where the service refuses the size as
    /// `buffer_refused` while an `on_full` is set, that setting asked again
    /// alone, so it stands while the size waits for the operator against
    /// the ceiling the refusal named. Each ask reads the store again under
    /// the agent's order lock. Answers the last ask's landing.
    async fn ask_trace_full(&self, agent: &AgentId) -> Result<TraceFullLanded, AskError> {
        let (landed, on_full, buffer, stood_in) =
            self.trace_full_once(agent, TraceFullAsks::Stored).await?;
        match (&landed, on_full) {
            (TraceFullLanded::Refused(refused), Some(_))
                if refused.word == admin_service::word::BUFFER_REFUSED && buffer.is_some() =>
            {
                tracing::warn!(
                    "{agent}: the size was refused against the ceiling {:?}; asking on_full alone",
                    refused.ceiling
                );
                self.trace_full_once(agent, TraceFullAsks::OnFullAlone)
                    .await
                    .map(|(landed, ..)| landed)
            }
            // **A cleared size stood in by the ceiling last answered**,
            // refused against a lower one (a new instance's): asked again
            // as a read, so the row takes the new ceiling and the next
            // opening asks it, never the same refusal at each opening.
            (TraceFullLanded::Refused(refused), None)
                if refused.word == admin_service::word::BUFFER_REFUSED && stood_in =>
            {
                tracing::warn!(
                    "{agent}: the cleared size, asked as the ceiling last answered, was refused against {:?}; reading what stands",
                    refused.ceiling
                );
                self.trace_full_once(agent, TraceFullAsks::Read)
                    .await
                    .map(|(landed, ..)| landed)
            }
            _ => Ok(landed),
        }
    }

    /// **A person's verb, from its slot to its enqueue** (Spec 2.13, as
    /// built on 2026-10-13), run by `Listener::ask_as_person` in a task its
    /// caller cannot cancel, so a request dropped mid-ask leaves it to
    /// finish: refused with its record, or enqueued with its first.
    ///
    /// 1. **The slot, reserved before the hold**, held to the silence
    ///    bound with the silent-peer close: no wait on a peer runs under
    ///    the hold. The reservation decides nothing: an ask with none goes
    ///    into the hold all the same, where the grant is checked first, so
    ///    a person with no grant meets the unknown agent's answer and never
    ///    learns the agent's presence.
    /// 2. **A place among `HELD_ASKS`**, so held asks never take every
    ///    connection the store has, then **the hold**, the identity
    ///    exclusion shared, in one transaction:
    ///    the session standing and the person's grants on the agent (the
    ///    per-agent ones alone), then the live connection the slot was
    ///    reserved on, ready, and its ceiling. A refusal is one record,
    ///    written under the hold, and asks nothing.
    /// 3. **The first record**, durable through the record step, still
    ///    under the hold.
    /// 4. **The enqueue**, through the permit on the incarnation the
    ///    ceiling was read from; then the hold's commit.
    ///
    /// **From the place to the commit, one deadline**, the silence bound
    /// read at each await: a store or a queue of asks that stalls answers
    /// the ask as the server's failure within it and frees its place. The
    /// whole task is so bounded by the slot's wait and this deadline.
    ///
    /// A revocation or a disable either commits before the check or waits
    /// for the enqueue. Store I/O runs under the hold (the checks, the
    /// records); peer I/O never does.
    /// **`authorized` is set once the act's authorization stands**, the
    /// session standing and a grant carrying the act, so the caller raises
    /// an alert only for a failure past that check (Spec 2.14).
    ///
    /// **`by`, the caller's deadline where it gives one** (Spec 2.17), the
    /// hooks' door's half of the silence bound: the slot's wait is bounded
    /// by it, without judging the peer silent, and the deadline is the
    /// earlier of it and the silence bound's, so past it the ask is refused
    /// before its first record, or in the record step with its first
    /// answered `failed`, and never enqueued. **Where it is the bound that
    /// passed, the refusal is `PastAskersDeadline`** and the log line says
    /// so (Spec 2.14); `Stalled` is the listener's own bound. Without it,
    /// the ask runs as before.
    async fn ask_held(
        &self,
        asker: &Asker,
        agent: &AgentId,
        act: Act,
        by: Option<tokio::time::Instant>,
        authorized: &mut bool,
    ) -> Result<Enqueued, VerbError> {
        if act.is_typed_line_as_verb() {
            return Err(VerbError::Server(format!(
                "{} is asked by its own act, never as a plain verb",
                act.line()
            )));
        }
        // **A program asks a message of its own and nothing else** (Spec
        // 2.18), and nobody else asks one.
        let message = act.message().cloned();
        let of_program = match &asker.through {
            Through::Program(asks) => Some(&asks.program),
            Through::Session(_) | Through::Hooks(_) => None,
        };
        if of_program != message.as_ref().map(|m| &m.program) {
            return Err(VerbError::Server(
                "a program asks its own message and nothing else".to_owned(),
            ));
        }
        let id = self.next_ask.fetch_add(1, Ordering::Relaxed);
        // **When the server took the ask**, which a held second ask and the
        // page past its wait name.
        let at = Utc::now();
        let plane = act.plane();
        // **The verb the grant must carry, and the line asked**, which is
        // the first record's action: the verb, or `turn`; never a turn's
        // text, which only the frame carries. They differ for gate-con's
        // enrollment alone, carried by `install-loop`.
        let granted = act.granted().to_owned();
        let line = act.line().to_owned();
        let verb = line.as_str();
        let expects = act.expects();
        let keeps = act.keeps();
        let beside = act.beside();
        let needs = act.needs();
        let by_passed = |what: &str| {
            tracing::error!(
                "{agent}: a person's {verb} was not asked: {what}, a bound shorter than the listener's own {:?}",
                self.silence
            );
            VerbError::PastAskersDeadline
        };
        let reserved = match by {
            None => self.reserve(agent, plane).await,
            // **The slot's wait ends at the caller's deadline**, its place
            // let go with the dropped wait; a peer that has not yet read
            // its queue is not judged silent by a bound shorter than its
            // own.
            Some(by) => match tokio::time::timeout_at(by, self.reserve(agent, plane)).await {
                Ok(reserved) => reserved,
                Err(_) => {
                    return Err(by_passed(
                        "no slot on the connection was had by its asker's deadline",
                    ));
                }
            },
        };
        let start = tokio::time::Instant::now();
        if by.is_some_and(|by| start >= by) {
            return Err(by_passed(
                "a slot on the connection was had only past its asker's deadline",
            ));
        }
        // **One deadline from the place to the commit** (6b1's rule: nothing
        // waits unboundedly on the store), an instant read at each await.
        // Passed before the first record, the ask is the server's failure
        // with nothing asked and nothing recorded; passed in the record
        // step, `Unsent` answers its first `failed`. The caller's deadline,
        // where earlier, is this one.
        let own = start + self.silence;
        let deadline = by.map_or(own, |by| by.min(own));
        let within = deadline.saturating_duration_since(start);
        // **Whose bound the deadline is** (Spec 2.14, 2.17): the asker's
        // where it comes before the listener's own, and then the refusal
        // and the log line name it.
        let askers = by.is_some_and(|by| by < own);
        let stalled = |what: &str| {
            if askers {
                tracing::error!(
                    "{agent}: a person's {verb} was not asked: {what} did not complete within {within:?}, what its asker's deadline left it, a bound shorter than the listener's own {:?}",
                    self.silence
                );
                VerbError::PastAskersDeadline
            } else {
                tracing::error!(
                    "{agent}: a person's {verb} was not asked: {what} did not complete within {within:?}"
                );
                VerbError::Stalled
            }
        };
        let server = |what: &str, e: anyhow::Error| {
            tracing::error!("{agent}: a person's {verb} was not asked: {what}: {e:#}");
            VerbError::Server(format!("{what}: {e:#}"))
        };
        // A place among the held asks, after the slot and before the hold;
        // the semaphore is never closed.
        let Ok(_held) = tokio::time::timeout_at(deadline, self.held.acquire()).await else {
            return Err(stalled("a place among the held asks"));
        };
        #[cfg(test)]
        self.pause_at(AskPoint::BeforeHold).await;
        let mut hold = match tokio::time::timeout_at(deadline, shared_hold(&self.store)).await {
            Ok(hold) => hold.map_err(|e| server("the hold", e))?,
            Err(_) => return Err(stalled("the hold")),
        };
        let principal = asker.principal();
        let stands = match tokio::time::timeout_at(deadline, async {
            match &asker.through {
                Through::Session(id) => session_stands(&mut hold, *id, &asker.person_id).await,
                Through::Hooks(_) => {
                    crate::store::hooks::enabled_in(&mut hold, &asker.person_id).await
                }
                Through::Program(asks) => {
                    program_stands_in(&mut hold, asks, &asker.person_id, agent).await
                }
            }
        })
        .await
        {
            Ok(stands) => stands.map_err(|e| server("the session", e))?,
            Err(_) => return Err(stalled("the session's read")),
        };
        let verbs = if stands {
            let granted = async {
                #[cfg(test)]
                self.pause_at(AskPoint::AtGrants).await;
                verbs_granted_in(&mut hold, &asker.person_id, agent).await
            };
            match tokio::time::timeout_at(deadline, granted).await {
                Ok(verbs) => verbs.map_err(|e| server("the grants", e))?,
                Err(_) => return Err(stalled("the grants' read")),
            }
        } else {
            None
        };
        // **A load is held for the model's check** (Spec 6.2), read under
        // the same hold as the grants and only once they carry it, so a
        // person holding no `load` learns nothing of the agent's check.
        let check_owed = match &verbs {
            Some(verbs) if line == "load" && verbs.contains(&granted) => {
                let owed = async {
                    #[cfg(test)]
                    self.pause_at(AskPoint::AtGrants).await;
                    Store::load_held_on(&mut hold, agent.as_str()).await
                };
                match tokio::time::timeout_at(deadline, owed).await {
                    Ok(owed) => owed.map_err(|e| server("the model's check", e))?,
                    Err(_) => return Err(stalled("the model's check's read")),
                }
            }
            _ => None,
        };
        let mut claim = None;
        let refusal: Option<(VerbError, Cow<'static, str>)> = match &verbs {
            None => Some((VerbError::NoGrant, "no grant on the agent".into())),
            Some(verbs) if !verbs.contains(&granted) => Some((
                VerbError::NotGranted {
                    verb: granted.clone(),
                },
                "the roles held on the agent do not carry the verb".into(),
            )),
            Some(_) if check_owed.is_some() => {
                *authorized = true;
                let owed = check_owed.clone().expect("matched as some");
                Some((
                    VerbError::CheckOwed {
                        setup: owed.setup_id.clone(),
                    },
                    format!(
                        "the model's check is owed on tuple {}: run Check the model",
                        owed.tuple_id
                    )
                    .into(),
                ))
            }
            Some(_) => {
                *authorized = true;
                let claimant = Claimant {
                    ask: id,
                    person: &asker.person_id,
                    at,
                };
                match self.connection_check(
                    agent,
                    plane,
                    &reserved,
                    act.ceilinged(),
                    needs,
                    claimant,
                ) {
                    Ok(claimed) => {
                        claim = claimed;
                        None
                    }
                    Err(refused) => Some(refused),
                }
            }
        };
        if let Some((answer, why)) = refusal {
            #[cfg(test)]
            self.pause_at(AskPoint::AtRefusal).await;
            // **Read before the record is polled** (Spec 2.13, 7.2): a
            // refusal answered as the bound's failure was not sent, so the
            // audit holds no refusal the person was not told of.
            #[cfg(test)]
            hold::bound(Point::Refusal, deadline);
            let recorded = deadline::before(
                self.store
                    .audit_refusal(principal, Target::Agent(agent.as_str()), verb, &why),
                deadline,
            )
            .await;
            return match recorded {
                Ok(Ok(_)) => Err(answer),
                Ok(Err(e)) => {
                    tracing::error!(
                        "{agent}: a person's refusal of {verb} could not be recorded: {e:#}"
                    );
                    Err(VerbError::Audit)
                }
                // **A refusal that cannot be recorded is the server's
                // failure**, answered as the bound passed.
                Err(Passed) => Err(stalled("the refusal's record")),
            };
        }
        let mut unsent = match tokio::time::timeout_at(
            deadline,
            self.record_ask(id, agent, verb, principal),
        )
        .await
        {
            Ok(Ok(unsent)) => {
                if let (Some(claim), Some(first)) = (&claim, &unsent.first) {
                    claim.recorded(first);
                }
                unsent
            }
            Ok(Err(e)) => {
                tracing::error!(
                    "{agent}: the first record of a person's {verb} could not be written, nothing asked: {e:#}"
                );
                return Err(VerbError::Audit);
            }
            // The record step's hand-over finds no one to take its guard,
            // which answers the first `failed` where it landed.
            Err(_) => return Err(stalled("the first record")),
        };
        // **The record beside the first, before the frame** (Spec 7.4, 7.5,
        // 2.13): an install's version, digest and size, a seed's digest and
        // length, a named restore's save point; never a wire file's or a
        // prompt's text. One that cannot be written sends nothing, the guard
        // answering the first `failed`.
        if let (Some(beside), Some(first)) = (&beside, &unsent.first) {
            let person = asker.person_id.as_str();
            let recorded = match beside {
                Beside::Loop {
                    loop_id,
                    sha256,
                    bytes,
                    name,
                    max_decodes,
                    request,
                } => {
                    deadline::before(
                        self.store.record_requested_loop_install(
                            first,
                            agent,
                            person,
                            loop_id,
                            sha256,
                            *bytes,
                            name.as_deref(),
                            *max_decodes,
                            request.as_deref(),
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Removal { name, request } => {
                    deadline::before(
                        self.store.record_loop_removal(
                            first,
                            agent,
                            person,
                            name,
                            request.as_deref(),
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Conversation(set) => {
                    deadline::before(
                        self.store.record_conversation_set(
                            first,
                            agent,
                            person,
                            set.channel,
                            set.conversation.as_deref(),
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Tables { laid, entries } => {
                    deadline::before(
                        self.store
                            .tables_install_record(first, agent, person, laid, entries),
                        deadline,
                    )
                    .await
                }
                Beside::Prompt { sha256, bytes } => {
                    deadline::before(
                        self.store
                            .record_prompt_install(first, agent, person, sha256, *bytes),
                        deadline,
                    )
                    .await
                }
                Beside::Restore { save_point } => {
                    deadline::before(
                        self.store
                            .record_restore_named(first, agent, person, save_point),
                        deadline,
                    )
                    .await
                }
                Beside::State { prompt, entries } => {
                    deadline::before(
                        self.store.state_seed_record(
                            first,
                            agent,
                            person,
                            (prompt.0, &prompt.1, prompt.2),
                            entries,
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Lay {
                    version_id,
                    version,
                    sha256,
                    bytes,
                } => {
                    deadline::before(
                        self.store.schema_lay_record(
                            first, agent, person, version_id, *version, sha256, *bytes,
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Install {
                    laid,
                    prompt,
                    entries,
                } => {
                    deadline::before(
                        self.store.state_install_record(
                            first,
                            agent,
                            person,
                            laid,
                            (prompt.0, &prompt.1, prompt.2),
                            entries,
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Held(held) => {
                    deadline::before(
                        self.store.record_held_answer(
                            first,
                            agent,
                            person,
                            held.line(),
                            held.run(),
                            held.turn(),
                        ),
                        deadline,
                    )
                    .await
                }
                Beside::Keep(asked) => {
                    deadline::before(
                        self.store.record_keep(first, agent, Some(person), asked),
                        deadline,
                    )
                    .await
                }
                Beside::Replay(ask) => {
                    deadline::before(
                        self.store
                            .record_replay_ask(first, agent, person, ask.stream()),
                        deadline,
                    )
                    .await
                }
            };
            match recorded {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    tracing::error!(
                        "{agent}: the record beside a person's {verb} could not be written, nothing asked: {e:#}"
                    );
                    return Err(VerbError::Audit);
                }
                Err(Passed) => return Err(stalled("the record beside the first")),
            }
        }
        // **A program's message has its row before its frame** (Spec 2.18),
        // where its number is judged for the last time.
        if let (Some(message), Some(first)) = (&message, &unsent.first) {
            let written = self.store.write_program_message(message, first);
            match deadline::before(written, deadline).await {
                Ok(Ok(Ok(()))) => {}
                Ok(Ok(Err(refused))) => return Err(VerbError::NotTaken(refused)),
                Ok(Err(e)) => {
                    tracing::error!(
                        "{agent}: a program's message could not be written, nothing asked: {e:#}"
                    );
                    return Err(VerbError::Audit);
                }
                Err(Passed) => return Err(stalled("the message's row")),
            }
        }
        #[cfg(test)]
        self.pause_at(AskPoint::UnderHold).await;
        let Slot::Reserved(Reserved {
            incarnation,
            permit,
            _place,
        }) = reserved
        else {
            return Err(VerbError::Lost);
        };
        let first = unsent.first.clone().unwrap_or_default();
        let (reply_tx, reply_rx) = oneshot::channel();
        // **Inserted where the ceiling was read**, the same incarnation
        // under the live map's lock: a teardown since leaves nothing to
        // send on, and the first is answered `failed`. **A verb's claim
        // moves into `asks` here**, under the same lock as the check that
        // reads both, so the hold sees the ask throughout.
        let found = {
            let live = self.live.lock().unwrap();
            live.get(&(agent.clone(), plane))
                .filter(|c| c.takes_work() && c.incarnation == incarnation)
                .map(|conn| {
                    conn.pending.lock().unwrap().insert(id, reply_tx);
                    conn.claims.lock().unwrap().remove(&id);
                    conn.asks.lock().unwrap().insert(
                        id,
                        Asked {
                            verb: verb.to_owned(),
                            first: Some(first.clone()),
                            principal: asker.person_id.clone(),
                            at,
                            expects: expects.clone(),
                            keeps,
                        },
                    );
                    (
                        conn.pending.clone(),
                        conn.crossings.clone(),
                        conn.asks.clone(),
                        conn.fingerprint.clone(),
                        conn.names,
                    )
                })
        };
        let Some((pending, crossings, asks, over, names)) = found else {
            return Err(VerbError::Lost);
        };
        unsent.pending = Some(pending.clone());
        unsent.asks = Some(asks);
        // **Never enqueued past the caller's deadline**, though every await
        // before it was ready at its first poll: the caller has answered
        // that nothing was asked, and `Unsent` answers the first `failed`.
        // The refusal names whichever bound came first, as `stalled` does.
        if by.is_some_and(|by| tokio::time::Instant::now() >= by) {
            return Err(stalled("the step to the enqueue"));
        }
        // **The enqueue, through the slot reserved before the hold**: no
        // wait, so nothing of the peer runs under the hold.
        // **A held turn's answer is judged at its frame** (Spec 7.10), since
        // everything it read before is several trips to the store old: a
        // release a later refusal overtook is not sent, and `Unsent` answers
        // its first `failed`.
        if let Act::HeldTurn(held, press) = &act {
            let (press, held) = (*press, held.clone());
            let named = (held.run(), held.turn());
            let send = || drop(permit.send(act.frame(id, &asker.person_id, names)));
            if !self.holds.sending(agent, named, held.answer(), press, send) {
                return Err(VerbError::Overtaken);
            }
        } else if let Act::Turn(TurnText { first, shown, .. }) = &act {
            // **Judged at its frame, under the lock that takes the wait**: a
            // turn asked before the talk stood, and still here when it does,
            // would else go before its first message.
            let waits = self.first_waits.lock().unwrap();
            let waiting = waits.contains_key(agent);
            // **A program's message names its run**, and another may be loaded
            // since its program was let in, as a person's names the one that
            // the page showed. The name is held until the frame is placed, so
            // no word of another run comes between the two.
            let runs = self.runs.lock().unwrap();
            let named = runs.get(agent).and_then(|of| of.named.as_deref());
            if let Some(message) = &message {
                let taken = self.takes_message(agent, message, named, waiting);
                taken.map_err(VerbError::NotTaken)?;
            }
            if waiting && !first {
                return Err(VerbError::FirstWaits);
            }
            if let Some(shown) = shown {
                let in_it = self.is_in(agent, named, shown);
                in_it.map_err(VerbError::OtherTalk)?;
            }
            permit.send(act.frame(id, &asker.person_id, names));
            drop((runs, waits));
        } else {
            // **Nothing is owed under a replay's ask before it goes**, so one
            // that never leaves keeps no stream.
            if let Act::Replay(ask) = &act {
                crossings.begin(id, ask);
            }
            self.sends(agent, verb, id, || {
                drop(permit.send(act.frame(id, &asker.person_id, names)));
            });
        }
        unsent.disarm();
        // **The commit is bounded too**: past the deadline the transaction
        // is dropped, its lock ending with it, and the ask stands enqueued.
        match tokio::time::timeout_at(deadline, hold.commit()).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!(
                "{agent}: the hold of a person's {verb} did not commit after its enqueue, its lock ending with its transaction: {e:#}"
            ),
            Err(_) => tracing::warn!(
                "{agent}: the hold of a person's {verb} did not commit within its bound after its enqueue; dropped, its lock ending with it"
            ),
        }
        Ok(Enqueued {
            first,
            at,
            over,
            verb: verb.to_owned(),
            reply: reply_rx,
            _unask: Unask(pending, id),
        })
    }

    /// **A slot on the agent's admin connection**, ready, reserved before
    /// any hold and held to the silence bound; a bound that passes is the
    /// peer gone silent and closes it, as an enqueue's does. `None` where
    /// there is no slot to be had, which decides nothing by itself.
    async fn reserve(&self, agent: &AgentId, plane: Plane) -> Slot {
        let found = {
            let live = self.live.lock().unwrap();
            live.get(&(agent.clone(), plane))
                .filter(|c| c.takes_work())
                .map(|conn| {
                    (
                        conn.incarnation,
                        conn.tx.clone(),
                        conn.close.clone(),
                        conn.silent.clone(),
                        conn.person_slots.clone(),
                    )
                })
        };
        let Some((incarnation, tx, close, silent, places)) = found else {
            return Slot::None;
        };
        // **A place among the connection's persons' slots, never waited
        // for**: past the cap the ask takes no slot.
        let Ok(place) = places.try_acquire_owned() else {
            return Slot::Busy;
        };
        match tokio::time::timeout(self.silence, tx.reserve_owned()).await {
            Ok(Ok(permit)) => Slot::Reserved(Reserved {
                incarnation,
                permit,
                _place: place,
            }),
            Ok(Err(_)) => Slot::None,
            Err(_) => {
                tracing::warn!(
                    "{agent} ({plane}): a slot could not be reserved within the bound, the peer stopped reading"
                );
                silent.store(true, Ordering::Relaxed);
                let _ = close.send(true);
                Slot::None
            }
        }
    }

    /// **The connection's half of the check**, under the hold: the
    /// connection the slot was reserved on still live and ready, and its
    /// ceiling granting the verb. **Then, for a verb, the hold of a second
    /// identical ask** (Spec 2.13): the same person's same verb already in
    /// flight on this connection, claimed or enqueued, refuses this one as
    /// `already_asked`, naming the first; otherwise this ask is claimed,
    /// both under the live map's lock, so of two identical asks at once one
    /// is claimed and the other held. Not held: a different verb, another
    /// person's same verb, the server's own `show`, and a turn, since two
    /// turns are two turns.
    fn connection_check(
        &self,
        agent: &AgentId,
        plane: Plane,
        reserved: &Slot,
        ceilinged: Option<&str>,
        needs: Option<Needs>,
        claimant: Claimant<'_>,
    ) -> Result<Option<Claim>, (VerbError, Cow<'static, str>)> {
        let not_connected = || {
            (
                VerbError::NotConnected,
                Cow::Borrowed(match plane {
                    Plane::Admin => "admin-con is not connected",
                    Plane::Gate => "gate-con is not connected",
                }),
            )
        };
        let reserved = match reserved {
            Slot::Reserved(reserved) => reserved,
            Slot::Busy => {
                return Err((
                    VerbError::Busy,
                    "the connection's slots for persons' asks are all taken".into(),
                ));
            }
            Slot::None => return Err(not_connected()),
        };
        let live = self.live.lock().unwrap();
        let Some(conn) = live
            .get(&(agent.clone(), plane))
            .filter(|c| c.takes_work() && c.incarnation == reserved.incarnation)
        else {
            return Err(not_connected());
        };
        // **A turn has no ceiling**: the gate's own admission is the box's.
        let Some(verb) = ceilinged else {
            return Ok(None);
        };
        let ceiling = conn.ceiling.as_deref().cloned().unwrap_or_default();
        // **The prompt's install is judged on the line admin-con runs it
        // on** (Spec 7.9): `install-state` on a connection that stated
        // `move`, whose service reads that line's grant for it; `seed`
        // below.
        let judged = if conn.moves && needs == Some(Needs::Prompt) && verb == "seed" {
            "install-state"
        } else {
            verb
        };
        if !ceiling.contains(judged) {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "outside the connection's ceiling".into(),
            ));
        }
        // **A loop's line only of a connection that stated `loop`** (Spec
        // 7.4, 8): one that did not would take its frame as a protocol
        // fault, so the ask is refused here as outside what it carries.
        if crate::store::identity::LOOP_LINES.contains(&verb) && !conn.loops {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the loop capability".into(),
            ));
        }
        // **An enrollment's line only of a connection that stated `gate`**
        // (Spec 7.4, 8), on the same ground.
        if crate::link::admin_service::GATE_LINES.contains(&verb) && !conn.gates {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the gate capability".into(),
            ));
        }
        // **Version 4's asks only of a connection that stated `prompt`**
        // (Spec 7.5, 8), on the same ground: a named restore among them,
        // which a plain `restore` is not.
        if needs == Some(Needs::Prompt) && !conn.prompts {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the prompt capability".into(),
            ));
        }
        // **The model's check only of a connection that stated `check`**
        // (Spec 7.6, 8), on the same ground: a service below version 5
        // has no such line.
        if crate::store::identity::CHECK_LINES.contains(&verb) && !conn.checks {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the check capability".into(),
            ));
        }
        // **The state's seed only of a connection that stated `seed`** (Spec
        // 7.5, 8), on the same ground: a service below version 6 carries
        // `seed` for the prompt alone.
        if needs == Some(Needs::Seed) && !conn.seeds {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the seed capability".into(),
            ));
        }
        // **The move's two only of a connection that stated `move`** (Spec
        // 7.9, 8), on the same ground: a service below version 8 has no
        // such lines.
        if needs == Some(Needs::Move) && !conn.moves {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the move capability".into(),
            ));
        }
        // **A held turn's answer only of a connection that stated `hold`**
        // (the contract's section 8.17), on the same ground: a service
        // below version 9 has no such lines.
        if needs == Some(Needs::Hold) && !conn.holds {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the hold capability".into(),
            ));
        }
        // **A channel's conversation only of a connection that stated
        // `conversation`, and a loop by name, a cap, the list or a removal
        // only of one that stated `named`** (Spec 7.12), on the same
        // ground: one built before them would refuse the frame or drop the
        // name.
        if needs == Some(Needs::Conversation) && !conn.conversations {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the conversation capability".into(),
            ));
        }
        if needs == Some(Needs::Named) && !conn.named {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the named capability".into(),
            ));
        }
        // **A replay only of a connection that stated `replay`** (Spec 7.16),
        // on the same ground: a service below version 13 has no such line.
        if needs == Some(Needs::Replay) && !conn.replays {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the replay capability".into(),
            ));
        }
        if needs == Some(Needs::PlayOn) && !(conn.replays && conn.plays_on) {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the capability of playing on".into(),
            ));
        }
        // **What the agent keeps only of a connection that stated `keep`**
        // (Spec 7.13): a service below version 14 has no such line.
        if needs == Some(Needs::Keep) && !conn.keeps_points {
            return Err((
                VerbError::OutsideCeiling {
                    verb: verb.to_owned(),
                    ceiling: ceiling.into_iter().collect(),
                },
                "admin-con did not state the keep capability".into(),
            ));
        }
        let Claimant { ask, person, at } = claimant;
        let in_flight = conn
            .asks
            .lock()
            .unwrap()
            .values()
            .find(|a| a.principal == person && a.verb == verb)
            .map(|a| (a.at, a.first.clone()));
        let mut claims = conn.claims.lock().unwrap();
        let held = in_flight.or_else(|| {
            claims
                .values()
                .find(|c| c.person == person && c.verb == verb)
                .map(|c| (c.at, c.first.clone()))
        });
        if let Some((at, first)) = held {
            let why = match &first {
                Some(first) => format!("already_asked: in flight as {first}"),
                None => "already_asked: in flight, its first record still being written".to_owned(),
            };
            return Err((
                VerbError::AlreadyAsked {
                    verb: verb.to_owned(),
                    at,
                    first,
                },
                why.into(),
            ));
        }
        claims.insert(
            ask,
            Claimed {
                verb: verb.to_owned(),
                person: person.to_owned(),
                at,
                first: None,
            },
        );
        Ok(Some(Claim {
            claims: conn.claims.clone(),
            id: ask,
        }))
    }

    /// A test's stop, where one was set for this point.
    #[cfg(test)]
    async fn pause_at(&self, point: AskPoint) {
        let pause = {
            let mut pauses = self.pauses.lock().unwrap();
            pauses
                .iter()
                .position(|(at, ..)| *at == point)
                .map(|at| pauses.remove(at))
        };
        if let Some((_, reached, release)) = pause {
            reached.notify_one();
            release.notified().await;
        }
    }

    /// The revoking act's close (Spec 8): a notification names a
    /// fingerprint, and the connection installed on it, if any, is closed
    /// now rather than at the next hello. **Resolved in the live map and
    /// not in the register**: a rotation has already replaced the row's
    /// fingerprints by the time its notification arrives, so a lookup in
    /// the register would find nothing to close and leave the old
    /// connections relaying.
    /// **Whether anything is outstanding on an admin connection** (Spec
    /// 7.2): an ask's reply or record, a person's claim or held slot, or a
    /// transfer. A close would turn any of them `unknown`, so the grants are
    /// not read again across one.
    fn outstanding(&self, agent: &AgentId, conn: &LiveConnection) -> bool {
        !conn.pending.lock().unwrap().is_empty()
            || !conn.asks.lock().unwrap().is_empty()
            || !conn.claims.lock().unwrap().is_empty()
            || conn.person_slots.available_permits() < PERSON_SLOTS
            || self.asked_transfers.running(agent.as_str()).is_some()
    }

    /// The close behind [`Listener::read_grants_again`].
    fn close_to_read_grants(&self, agent: &AgentId, incarnation: i64) -> Result<(), GrantsAgain> {
        let live = self.live.lock().unwrap();
        let conn = live
            .get(&(agent.clone(), Plane::Admin))
            .filter(|c| c.takes_work() && !c.torn && c.incarnation == incarnation)
            .ok_or(GrantsAgain::NotConnected)?;
        if self.outstanding(agent, conn) {
            return Err(GrantsAgain::Busy);
        }
        conn.regrant.store(true, Ordering::Relaxed);
        let _ = conn.close.send(true);
        tracing::info!(
            "{agent} (admin): closing incarnation {incarnation} to read the grants again"
        );
        Ok(())
    }

    fn close_fingerprint(&self, fingerprint: &str) {
        let closes: Vec<(AgentId, Plane, watch::Sender<bool>)> = {
            let live = self.live.lock().unwrap();
            live.iter()
                .filter(|(_, c)| c.fingerprint == fingerprint)
                .map(|((agent, plane), c)| (agent.clone(), *plane, c.close.clone()))
                .collect()
        };
        for (agent, plane, close) in closes {
            tracing::info!(
                "credential {} of {agent} ({plane}) revoked: closing its live connection",
                &fingerprint[..12]
            );
            let _ = close.send(true);
        }
        let setups: Vec<(AgentId, Plane, watch::Sender<bool>)> = {
            let setups = self.setups.lock().unwrap();
            setups
                .iter()
                .filter(|(_, held)| held.fingerprint == fingerprint)
                .map(|((agent, plane), held)| (agent.clone(), *plane, held.close.clone()))
                .collect()
        };
        let ticketed: Vec<watch::Sender<bool>> = {
            let ticketed = self.ticketed.lock().unwrap();
            ticketed
                .values()
                .filter(|(_, held)| held.fingerprint == fingerprint)
                .map(|(_, held)| held.close.clone())
                .collect()
        };
        for close in ticketed {
            tracing::info!(
                "credential {} revoked: ending its ticketed pull",
                &fingerprint[..12]
            );
            let _ = close.send(true);
        }
        for (agent, plane, close) in setups {
            tracing::info!(
                "credential {} of {agent} ({plane}) revoked: ending its setup connection",
                &fingerprint[..12]
            );
            let _ = close.send(true);
        }
    }

    /// Retry each failed teardown's disconnected write; one that lands, or
    /// finds its incarnation superseded, leaves the list.
    async fn reconcile_teardowns(&self) {
        let pending: Vec<(AgentId, Plane, i64)> = self.failed_teardowns.lock().unwrap().clone();
        for (agent, plane, incarnation) in pending {
            match self
                .store
                .teardown(&agent, plane, incarnation, |_| {})
                .await
            {
                Ok(landed) => {
                    tracing::info!(
                        "{agent} ({plane}) incarnation {incarnation}: the deferred teardown {}",
                        if landed { "landed" } else { "was superseded" }
                    );
                    self.failed_teardowns
                        .lock()
                        .unwrap()
                        .retain(|(a, p, i)| !(*a == agent && *p == plane && *i == incarnation));
                }
                Err(e) => tracing::warn!(
                    "{agent} ({plane}) incarnation {incarnation}: the deferred teardown still fails: {e:#}"
                ),
            }
        }
    }

    /// Record a teardown the store refused. **One worker** retries the list
    /// every second while any entry stands and exits when it empties: it is
    /// started when the list goes from empty to non-empty, under the list's
    /// lock, so N dropped links during an outage give one worker and not N.
    fn defer_teardown(self: &Arc<Self>, agent: AgentId, plane: Plane, incarnation: i64) {
        let start = {
            let mut list = self.failed_teardowns.lock().unwrap();
            list.push((agent, plane, incarnation));
            !self.reconciling.swap(true, Ordering::AcqRel)
        };
        if !start {
            return;
        }
        let mut workers = self.workers.lock().unwrap();
        if workers.stopped {
            // The stop has begun: the entry waits for the next start's
            // reset, which reconciles every row.
            self.reconciling.store(false, Ordering::Release);
            return;
        }
        let weak = Arc::downgrade(self);
        workers.teardowns = Some(tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                let Some(inner) = weak.upgrade() else { return };
                inner.reconcile_teardowns().await;
                let list = inner.failed_teardowns.lock().unwrap();
                if list.is_empty() {
                    inner.reconciling.store(false, Ordering::Release);
                    return;
                }
            }
        }));
    }

    /// **A sweep asked for, run on a task of its own** (#258's third
    /// review), so the revocation channel's loop never waits on one and a
    /// notification arriving during a sweep closes its connection at once.
    /// One sweep runs at a time: an ask while one runs makes it run once
    /// more after, so asks coalesce. The teardowns' reconciliation follows
    /// each sweep, as it followed the inline one.
    fn request_sweep(self: &Arc<Self>) {
        let mut workers = self.workers.lock().unwrap();
        if workers.stopped {
            return;
        }
        self.sweep_again.store(true, Ordering::SeqCst);
        if self.sweep_running.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(self);
        workers.sweep = Some(tokio::spawn(async move {
            let mut guard = SweepRunning {
                inner: weak.clone(),
                armed: true,
            };
            loop {
                let Some(inner) = weak.upgrade() else { return };
                inner.sweep_again.store(false, Ordering::SeqCst);
                #[cfg(test)]
                {
                    inner.sweep_passes.fetch_add(1, Ordering::SeqCst);
                    let now = inner.sweeps_now.fetch_add(1, Ordering::SeqCst) + 1;
                    inner.sweeps_at_once.fetch_max(now, Ordering::SeqCst);
                }
                inner.sweep_revoked().await;
                inner.reconcile_teardowns().await;
                #[cfg(test)]
                inner.sweeps_now.fetch_sub(1, Ordering::SeqCst);
                // **The look for an ask and the hand-over under the workers'
                // lock** (#258's fourth review), which every ask takes
                // before it raises the flag and starts a task: an ask finds
                // this sweep running and leaves it the work, or finds the
                // flag down and starts the one task the lock then holds, so
                // no sweep runs without its handle where the stop finds it.
                let workers = inner.workers.lock().unwrap();
                if !workers.stopped && inner.sweep_again.load(Ordering::SeqCst) {
                    drop(workers);
                    continue;
                }
                inner.sweep_running.store(false, Ordering::SeqCst);
                guard.armed = false;
                return;
            }
        }));
    }

    /// Close every live connection, and end every setup connection's pull,
    /// whose credential is no longer the live one on its row, whether
    /// revoked or replaced by a rotation: a revoke whose notification was
    /// lost ends a setup pull or a ticketed pull here as it ends a live
    /// connection (Spec 8.3).
    ///
    /// **A row the sweep cannot read is read again** (#258's review), at a
    /// backoff from `SWEEP_RETRY_BASE` doubling to `SWEEP_RETRY_CAP`, for as
    /// long as the connection it would judge stands on the same
    /// fingerprint, on one task of its own however many sweeps leave rows
    /// unread, so the revocation channel is not held; a connection is
    /// closed only on a read that finds its credential no longer live.
    async fn sweep_revoked(self: &Arc<Self>) {
        let mut unread = Vec::new();
        for (agent, plane, fp) in self.held_credentials() {
            let stands = self.credential_stands(&agent, plane, &fp).await;
            // A test's hold of a sweep's read, its answer in, so the
            // register can move before the answer is acted on; the retry
            // worker's reads are held by its own.
            #[cfg(test)]
            self.sweep_read_hold.pass().await;
            match stands {
                Ok(true) => {}
                Ok(false) => self.close_fingerprint(&fp),
                Err(e) => {
                    tracing::error!("sweep could not read {agent}: {e:#}; it is read again");
                    unread.push((agent, plane, fp));
                }
            }
        }
        if unread.is_empty() {
            return;
        }
        {
            let mut waiting = self.sweep_unread.lock().unwrap();
            let mut arrived = false;
            for row in unread {
                let epoch = self.sweep_epoch.fetch_add(1, Ordering::Relaxed) + 1;
                // Failed again, a worker's copy taken before now no longer
                // settles it; new, the worker reads from its first step.
                if waiting.insert(row, epoch).is_none() {
                    arrived = true;
                }
            }
            // **New rows read from the backoff's first step**: told to the
            // running worker under the rows lock, which it lowers its flag
            // under, so no wake-up is stored for a worker that has ended
            // (the code review of #258's fourth round); a worker started
            // below starts there.
            if arrived {
                self.sweep_backoff_ms
                    .store(millis(SWEEP_RETRY_BASE), Ordering::Relaxed);
                if self.sweep_retrying.load(Ordering::Acquire) {
                    self.sweep_arrived.notify_one();
                }
            }
        }
        self.retry_unread();
    }

    /// **The one retry worker, started where none runs**, to read again the
    /// rows a sweep could not read. A row stays in the set until it is
    /// settled (read, closed, or its connection gone), so a worker that ends
    /// early, a panic included, leaves every unsettled row for the next.
    fn retry_unread(self: &Arc<Self>) {
        let mut workers = self.workers.lock().unwrap();
        if workers.stopped || self.sweep_retrying.swap(true, Ordering::AcqRel) {
            return;
        }
        let weak = Arc::downgrade(self);
        let arrived = self.sweep_arrived.clone();
        let mut backoff = Duration::from_millis(self.sweep_backoff_ms.load(Ordering::Relaxed));
        workers.retry = Some(tokio::spawn(async move {
            // **The flag goes down with the worker however it ends**, a
            // panic included, and rows still waiting start another, at the
            // backoff this one had reached.
            let mut guard = SweepWorker {
                inner: weak.clone(),
                armed: true,
            };
            loop {
                tokio::select! {
                    () = tokio::time::sleep(backoff) => {}
                    () = arrived.notified() => {
                        // New rows: read from the backoff's first step.
                        backoff = SWEEP_RETRY_BASE;
                        if let Some(inner) = weak.upgrade() {
                            inner.sweep_backoff_ms.store(millis(backoff), Ordering::Relaxed);
                        }
                        continue;
                    }
                }
                let Some(inner) = weak.upgrade() else { return };
                // The next step is kept before the pass, so a worker that
                // ends in it is restarted there, not at the first step.
                let next = (backoff * 2).min(SWEEP_RETRY_CAP);
                inner
                    .sweep_backoff_ms
                    .store(millis(next), Ordering::Relaxed);
                #[cfg(test)]
                {
                    inner
                        .worker_pass_times
                        .lock()
                        .unwrap()
                        .push(tokio::time::Instant::now());
                    inner.worker_passes.pass().await;
                    if inner
                        .panic_sweep_worker
                        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
                        .is_ok()
                    {
                        panic!("the test's lever panics the sweep's retry worker");
                    }
                }
                let rows: Vec<(SweepRow, u64)> = inner
                    .sweep_unread
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|(row, epoch)| (row.clone(), *epoch))
                    .collect();
                let mut settled = std::collections::HashMap::new();
                for ((agent, plane, fp), epoch) in rows {
                    if inner.holds_credential(&agent, plane, &fp) {
                        let stands = inner.credential_stands(&agent, plane, &fp).await;
                        // A test's hold of the worker's own read, its
                        // answer in; a sweep's reads are never held by it.
                        #[cfg(test)]
                        inner.worker_read_hold.pass().await;
                        match stands {
                            Ok(true) => {}
                            Ok(false) => inner.close_fingerprint(&fp),
                            Err(e) => {
                                tracing::error!("sweep could not read {agent} again: {e:#}");
                                continue;
                            }
                        }
                    }
                    settled.insert((agent, plane, fp), epoch);
                }
                {
                    let mut waiting = inner.sweep_unread.lock().unwrap();
                    waiting.retain(|row, epoch| settled.get(row) != Some(epoch));
                    if waiting.is_empty() {
                        // Under the lock, so a sweep that adds a row after
                        // this finds the flag down and starts a worker; the
                        // guard is disarmed, so it lowers no later worker's.
                        inner.sweep_retrying.store(false, Ordering::Release);
                        inner
                            .sweep_backoff_ms
                            .store(millis(SWEEP_RETRY_BASE), Ordering::Relaxed);
                        guard.armed = false;
                        return;
                    }
                }
                backoff = next;
            }
        }));
    }

    /// Whether the credential `fp` is the live one on the agent's row for
    /// the plane, read from the register.
    async fn credential_stands(
        &self,
        agent: &AgentId,
        plane: Plane,
        fp: &str,
    ) -> anyhow::Result<bool> {
        #[cfg(test)]
        if self
            .fail_sweep_reads
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1))
            .is_ok()
        {
            anyhow::bail!("the test's lever failed the sweep's read");
        }
        let row = tokio::time::timeout(SWEEP_READ_BOUND, self.store.agent(agent))
            .await
            .map_err(|_| {
                anyhow::anyhow!("the register did not answer within {SWEEP_READ_BOUND:?}")
            })??;
        Ok(match row {
            Some(row) => {
                let credential = row.credential(plane);
                credential.fingerprint.as_deref() == Some(fp)
                    && credential.state == CredentialState::Live
            }
            None => false,
        })
    }

    /// Whether a live or setup connection, or a ticketed pull (the admin
    /// plane's), still stands on `fp` for the agent and plane.
    fn holds_credential(&self, agent: &AgentId, plane: Plane, fp: &str) -> bool {
        let key = (agent.clone(), plane);
        self.live
            .lock()
            .unwrap()
            .get(&key)
            .is_some_and(|c| c.fingerprint == fp)
            || self
                .setups
                .lock()
                .unwrap()
                .get(&key)
                .is_some_and(|c| c.fingerprint == fp)
            || (plane == Plane::Admin
                && self
                    .ticketed
                    .lock()
                    .unwrap()
                    .values()
                    .any(|(a, c)| a == agent && c.fingerprint == fp))
    }

    /// Every credential a live or setup connection, or a ticketed pull,
    /// stands on.
    fn held_credentials(&self) -> Vec<(AgentId, Plane, String)> {
        let mut held: Vec<(AgentId, Plane, String)> = {
            let live = self.live.lock().unwrap();
            live.iter()
                .map(|((agent, plane), c)| (agent.clone(), *plane, c.fingerprint.clone()))
                .collect()
        };
        held.extend({
            let setups = self.setups.lock().unwrap();
            setups
                .iter()
                .map(|((agent, plane), c)| (agent.clone(), *plane, c.fingerprint.clone()))
                .collect::<Vec<_>>()
        });
        // A ticketed pull is the admin plane's, and claims nothing.
        held.extend({
            let ticketed = self.ticketed.lock().unwrap();
            ticketed
                .values()
                .map(|(agent, c)| (agent.clone(), Plane::Admin, c.fingerprint.clone()))
                .collect::<Vec<_>>()
        });
        held
    }

    /// **Admission is coupled to ownership of the lock.** Between one of
    /// the monitor's pings and the next, a lock session PostgreSQL
    /// terminated would let a second listener take the key while this one
    /// still admits; so every admission pings the lock's connection, under
    /// the per-credential exclusion and before the install, and a failed
    /// ping refuses the admission and halts the listener as the monitor
    /// would. The window that remains, a ping that succeeded and a session
    /// lost before the install, is one round trip, the same bound the
    /// verbs accept, and the replacement listener's startup reset is the
    /// designed recovery for it. Admissions are rare, so the round trip
    /// costs nothing that matters.
    async fn prove_lock(&self) -> Result<(), String> {
        let (reply, answer) = oneshot::channel();
        if self.prove.send(reply).await.is_err() {
            return Err("the lock's monitor is gone".to_owned());
        }
        // The monitor's ping is bounded by the cadence; one more for the
        // ask to reach it behind a ping already in flight.
        match tokio::time::timeout(self.cadence * 2, answer).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("the lock's monitor is gone".to_owned()),
            Err(_) => Err("the lock's monitor did not answer within two cadences".to_owned()),
        }
    }

    /// Stop everything: no more accepts, every live connection closed,
    /// and `halted` set with why, whoever waits for it yet: a plain `send`
    /// keeps nothing where nobody does, and the server's process waits only
    /// once its other doors stand. Nothing is reacquired.
    async fn halt(&self, why: String) {
        tracing::error!("the listener halts: {why}");
        self.quiesce().await;
        self.halted.send_replace(Some(why));
    }

    /// Stop accepting and notifying, tell every connection task to end
    /// (the admitted ones tear down and write their disconnected state,
    /// the handshaking ones return), wait for them, and abort whatever is
    /// still running after a grace period, so the lock's session ends only
    /// once no task of this listener can admit anything.
    async fn quiesce(&self) {
        // The accept and notification tasks are aborted and **joined**
        // before the set is taken: an accept that had just completed
        // could otherwise spawn into the replacement set after this one
        // was drained, and the lock would be released with it untracked.
        let workers = self.workers.lock().unwrap().stop();
        let tasks: Vec<_> = self.tasks.lock().unwrap().drain(..).collect();
        for task in tasks {
            task.abort();
            let _ = task.await;
        }
        // **The workers are aborted and joined too** (the code review of
        // #258's third round; the Planner's points 3 and 4): the coalesced
        // sweep, the retry worker and the teardowns' reconciliation run on
        // tasks of their own, and their writes must end before the lock
        // goes. None starts after `stop` above, which set the flag under
        // the same lock every start takes.
        for worker in workers {
            worker.abort();
            let _ = worker.await;
        }
        // Kept for a connection's task that has yet to look (see `halt`).
        self.halting.send_replace(true);
        let closes: Vec<watch::Sender<bool>> = self
            .live
            .lock()
            .unwrap()
            .values()
            .map(|c| c.close.clone())
            .collect();
        for close in closes {
            let _ = close.send(true);
        }
        let mut set = {
            let mut guard = self.connections.lock().unwrap();
            self.closed.store(true, Ordering::Release);
            std::mem::take(&mut *guard)
        };
        let graceful = tokio::time::timeout(Duration::from_secs(5), async {
            while set.join_next().await.is_some() {}
        })
        .await;
        if graceful.is_err() {
            tracing::warn!("connection tasks still running after the grace period are aborted");
            set.abort_all();
            while set.join_next().await.is_some() {}
        }
        // **Then the alerts, in the order the work flows** (Spec 2.14): the
        // teardowns above have raised; the worker writes what was queued
        // and ends, then the drainer; the lock is released after this.
        let alert_tasks = self.alert_tasks.lock().unwrap().take();
        if let Some(alert_tasks) = alert_tasks {
            alert_tasks.stop(&self.alerts).await;
        }
    }

    /// **An ask's frame put into its connection's channel by `send`**, a
    /// `load`'s with the number that every ask drawn from then on is past,
    /// so a `show` is known to be read after it (`link::rest`). A `replay`
    /// loads the agent too. A refused one may have loaded it first, so its
    /// refusal ends no doubt, as a refused `load`'s does.
    fn sends(&self, agent: &AgentId, verb: &str, id: u64, send: impl FnOnce()) {
        if matches!(verb, LOAD | REPLAY) {
            let drawn = || self.next_ask.fetch_add(1, Ordering::Relaxed);
            self.rest.load_sent(agent, id, send, drawn);
        } else {
            send();
        }
    }

    fn next_arrival(&self) -> i64 {
        self.arrival.fetch_add(1, Ordering::Relaxed) + 1
    }

    fn acknowledged(&self, agent: &AgentId) -> Option<Position> {
        self.acknowledged.lock().unwrap().get(agent).cloned()
    }

    /// Remove the connection from the live map if it is still the one
    /// installed for its plane. Answers whether it was.
    /// **The live entry of `incarnation` marked torn**, so no transfer is
    /// asked of it (Spec 8.3); an entry of another incarnation is left.
    fn mark_torn(&self, key: &(AgentId, Plane), incarnation: i64) {
        let mut live = self.live.lock().unwrap();
        if let Some(c) = live.get_mut(key).filter(|c| c.incarnation == incarnation) {
            c.torn = true;
        }
    }

    fn remove_if_mine(&self, key: &(AgentId, Plane), incarnation: i64) -> bool {
        let mut live = self.live.lock().unwrap();
        if live.get(key).map(|c| c.incarnation) == Some(incarnation) {
            live.remove(key);
            // What is loaded is not known until the agent says it again.
            if key.1 == Plane::Admin {
                self.run_is(&key.0, None);
            }
            true
        } else {
            false
        }
    }

    /// The cleanup after a store error on a path that already installed:
    /// under the row's lock where the store can be reached, and without it,
    /// logged, where it cannot (the module header's one exception).
    /// `on_removed` runs where the entry comes out, under the lock where
    /// it is held.
    async fn remove_after_error(
        &self,
        key: &(AgentId, Plane),
        incarnation: i64,
        on_removed: &(dyn Fn() + Sync),
    ) -> bool {
        let removed = std::sync::atomic::AtomicBool::new(false);
        let locked = self
            .store
            .with_row_lock(&key.0, || {
                let mine = self.remove_if_mine(key, incarnation);
                removed.store(mine, Ordering::Relaxed);
                if mine {
                    on_removed();
                }
            })
            .await;
        if let Err(e) = locked {
            tracing::error!(
                "{} ({}): the row's lock could not be taken for the cleanup, removing the connection without it: {e:#}",
                key.0,
                key.1
            );
            let mine = self.remove_if_mine(key, incarnation);
            removed.store(mine, Ordering::Relaxed);
            if mine {
                on_removed();
            }
        }
        removed.load(Ordering::Relaxed)
    }
}

/// A best-effort send for a refusal or an answer on a connection that is
/// about to close: bounded, so a peer that stopped reading cannot hold the
/// task on it.
async fn send(tx: &mpsc::Sender<ToClient>, frame: ToClient) {
    let _ = tokio::time::timeout(Duration::from_secs(5), tx.send(frame)).await;
}

/// Why a connection closes when the catch could not read its feed.
const CATALOG_UNREAD: &str = "the trace's catalog could not be read";

/// The refusal it closes with, which admin-con retries under its waits.
fn catalog_unread() -> ToClient {
    ToClient::Refusal {
        reason: Refusal::StoreUnavailable,
    }
}

/// The verb that takes an agent from rest.
const LOAD: &str = "load";
const REPLAY: &str = "replay";

/// Why a connection closes when its `show`'s first record could not be
/// written: the audit's, named so.
const AUDIT_UNWRITTEN: &str = "the audit could not record the server's show";

/// **The server's own `show`, audited** (Spec 2.13): its first record,
/// principal and method `server`, committed through the record step before
/// the frame enters the channel, and the ask's id kept against it in the
/// connection's map. A record that cannot be written sends no frame, and
/// the connection closes with the audit's reason, refused as the store
/// unavailable so admin-con reconnects and the next admission asks again;
/// a frame that cannot be enqueued has its first answered `failed`, by the
/// `Unsent` guard.
async fn ask_show(
    inner: &Inner,
    agent: &AgentId,
    tx: &mpsc::Sender<ToClient>,
    asks: &Asks,
    close: &mut watch::Receiver<bool>,
) -> Result<u64, &'static str> {
    let id = inner.next_ask.fetch_add(1, Ordering::Relaxed);
    let mut unsent = match bounded(
        inner.record_ask(id, agent, "show", audit::Principal::Server),
        inner.silence,
        close,
    )
    .await
    {
        Bounded::Done(Ok(unsent)) => unsent,
        Bounded::Done(Err(e)) => {
            tracing::error!("{agent}: the server's show was not asked: its first record: {e:#}");
            send(
                tx,
                ToClient::Refusal {
                    reason: Refusal::StoreUnavailable,
                },
            )
            .await;
            return Err(AUDIT_UNWRITTEN);
        }
        // The record step holds its own bound; this one is the select's.
        Bounded::TimedOut => {
            tracing::error!("{agent}: the server's show was not asked: its first record stalled");
            send(
                tx,
                ToClient::Refusal {
                    reason: Refusal::StoreUnavailable,
                },
            )
            .await;
            return Err(AUDIT_UNWRITTEN);
        }
        Bounded::Closed => return Err("closed by revocation, rotation or halt"),
    };
    let first = unsent
        .first
        .clone()
        .expect("the record step names its first");
    asks.lock().unwrap().insert(
        id,
        Asked {
            verb: "show".into(),
            first: Some(first),
            principal: "server".to_owned(),
            at: Utc::now(),
            expects: Expect::Nothing,
            keeps: None,
        },
    );
    unsent.asks = Some(asks.clone());
    let frame = ToClient::Verb {
        id,
        verb: "show".into(),
        principal: Principal::Server,
    };
    enqueue(tx, frame, inner.silence, close).await?;
    unsent.disarm();
    Ok(id)
}

/// **Wait for a close's re-ask to fall due**, or forever where none is.
async fn reask_at(due: Option<tokio::time::Instant>) {
    match due {
        Some(due) => tokio::time::sleep_until(due).await,
        None => std::future::pending().await,
    }
}

/// **A verb's answer, classified once**: admin's outcome, or a fault,
/// admin-con's or the invocation's. A frame outside the contract's shape
/// is no answer and has no classification.
enum Answer {
    Outcome(VerbOutcome),
    Fault(VerbFault),
}

/// **A read of the loop's answer, classified once at the door** (Spec
/// 7.4): the loop laid, its bytes checked against its digest and its header
/// judged; none laid; or admin's refusal or a fault, classified as a verb's
/// answer is.
enum LoopAnswer {
    Laid(LaidLoop),
    None,
    Listed(Vec<crate::link::admin_service::ListedLoop>),
    Verb(Answer),
}

impl LoopAnswer {
    /// **The door for a `loop` frame**: exactly one of the four members, a
    /// laid loop whose bytes decode within the contract's bound, whose
    /// digest is their own and whose `laid` is a UTC time, and an outcome
    /// that is admin's refusal (exit 1) naming `read-loop` and the
    /// connection's agent. **The server checks the digest again** against
    /// what admin-con carried, as admin-con checked it against the service.
    ///
    /// **A list answers a list alone** (Spec 7.12): the laid loops judged
    /// as the contract shapes them (`admin_service::judge_loops`), never a
    /// laid loop or none; and a read answers a read alone, its laid loop
    /// naming the loop asked where one was, and a name and a cap, where it
    /// names them, of 8.9's grammar.
    fn of(
        laid: Option<LaidLoop>,
        none: bool,
        loops: Option<Vec<crate::link::admin_service::ListedLoop>>,
        outcome: Option<VerbOutcome>,
        error: Option<VerbFault>,
        agent: &str,
        expects: &Expect,
    ) -> Result<Self, &'static str> {
        let listed = *expects == Expect::Listed;
        match (laid, none, loops, outcome, error) {
            (None, false, Some(loops), None, None) if listed => {
                crate::link::admin_service::judge_loops(&loops)
                    .map_err(|_| "its loops are not listed as the contract shapes them")?;
                Ok(LoopAnswer::Listed(loops))
            }
            (Some(_), _, _, _, _) | (_, true, _, _, _) if listed => {
                Err("it answers a list with a read")
            }
            (_, _, Some(_), _, _) => Err("it answers a read with a list"),
            (Some(laid), false, None, None, None) => {
                let bytes = laid.bytes.decode()?;
                let header = crate::link::admin_service::LoopHeader {
                    length: bytes.len() as u64,
                    sha256: laid.sha256.clone(),
                    laid: laid.laid.clone(),
                    name: None,
                    max_decodes: None,
                };
                if header.judge().is_err() {
                    return Err("its laid loop frames nothing the contract admits");
                }
                if laid
                    .name
                    .as_deref()
                    .is_some_and(|n| !crate::link::admin_service::is_loop_name(n))
                    || laid
                        .max_decodes
                        .is_some_and(|c| !crate::link::admin_service::MAX_DECODES.contains(&c))
                {
                    return Err("its laid loop names a loop or a cap outside the contract's");
                }
                // **The loop asked**: a named read's, or an unnamed read's
                // `default` (section 8.9), whose answer from an older
                // service names none.
                let named_otherwise = match expects {
                    Expect::ReadNamed(asked) => laid.name.as_deref() != Some(asked.as_str()),
                    _ => laid
                        .name
                        .as_deref()
                        .is_some_and(|n| n != crate::link::admin_service::DEFAULT_LOOP),
                };
                if named_otherwise {
                    return Err("its laid loop is not the loop asked");
                }
                if crate::link::admin_service::sha256_hex(&bytes) != laid.sha256 {
                    return Err("its laid loop's bytes are not the digest it names");
                }
                Ok(LoopAnswer::Laid(laid))
            }
            (None, true, None, None, None) => Ok(LoopAnswer::None),
            (None, false, None, outcome, error) => {
                let answer = Answer::of(outcome, error, "read-loop", agent)?;
                if let Answer::Outcome(outcome) = &answer
                    && outcome.exit_code != Some(1)
                {
                    return Err(
                        "its outcome is not admin's refusal, the one outcome a read carries",
                    );
                }
                Ok(LoopAnswer::Verb(answer))
            }
            _ => Err("it carries more than one of a loop, none, an outcome and a fault"),
        }
    }

    /// **The read's outcome record, as `show`'s** (Spec 7.4, 2.13): a loop
    /// or none is `ok`; admin's refusal and a fault as a verb's answer.
    fn audited(&self) -> Option<bool> {
        match self {
            LoopAnswer::Laid(_) | LoopAnswer::None | LoopAnswer::Listed(_) => Some(true),
            LoopAnswer::Verb(answer) => answer.audited(),
        }
    }

    /// What the read raises: nothing for what it found, and for admin's
    /// refusal or a fault what a verb's would (Spec 2.14).
    fn raised(&self) -> Option<Raised> {
        match self {
            LoopAnswer::Laid(_) | LoopAnswer::None | LoopAnswer::Listed(_) => None,
            LoopAnswer::Verb(answer) => answer.raised("read-loop"),
        }
    }

    /// The asker's answer, the one classification as a frame.
    fn into_frame(self, id: u64) -> FromClient {
        let (laid, none, loops, outcome, error) = match self {
            LoopAnswer::Laid(laid) => (Some(laid), false, None, None, None),
            LoopAnswer::None => (None, true, None, None, None),
            LoopAnswer::Listed(loops) => (None, false, Some(loops), None, None),
            LoopAnswer::Verb(Answer::Outcome(outcome)) => (None, false, None, Some(outcome), None),
            LoopAnswer::Verb(Answer::Fault(fault)) => (None, false, None, None, Some(fault)),
        };
        FromClient::Loop {
            id,
            laid,
            none,
            loops,
            outcome,
            error,
        }
    }
}

/// **A read of the prompt's answer, classified once at the door** (Spec
/// 7.5): the prompt kept, its bytes checked against its digest as UTF-8
/// text within the prompt's bound; none; a prompt whose copy is not kept; a
/// save point naming no prompt; or admin's refusal or a fault, classified
/// as a verb's answer is.
enum PromptAnswer {
    Kept(Box<KeptPrompt>),
    None,
    Unkept(Box<UnkeptPrompt>),
    Unknown(Box<UnknownPrompt>),
    Verb(Answer),
}

impl PromptAnswer {
    /// **The door for a `prompt` frame**: exactly one of the six members; a
    /// kept prompt whose bytes decode to 1 to `PROMPT_READ_BOUND` bytes of UTF-8
    /// whose digest is their own, naming a save point; an unkept one naming
    /// a digest and a save point; an unknown one naming a save point; and an
    /// outcome that is admin's refusal (exit 1) naming `read-prompt` and the
    /// connection's agent. **The server checks the digest again** against
    /// what admin-con carried, as admin-con checked it against the service.
    #[allow(clippy::too_many_arguments)]
    fn of(
        kept: Option<Box<KeptPrompt>>,
        none: bool,
        unkept: Option<Box<UnkeptPrompt>>,
        unknown: Option<Box<UnknownPrompt>>,
        outcome: Option<VerbOutcome>,
        error: Option<VerbFault>,
        agent: &str,
    ) -> Result<Self, &'static str> {
        use crate::link::admin_service::{PROMPT_READ_BOUND, is_save_point, is_sha256, sha256_hex};
        match (kept, none, unkept, unknown, outcome, error) {
            (Some(kept), false, None, None, None, None) => {
                let bytes = kept.bytes.decode()?;
                // **A read's bound, not an install's** (`PROMPT_READ_BOUND`):
                // the agent's copy is shown whole.
                if !(1..=PROMPT_READ_BOUND).contains(&bytes.len()) {
                    return Err("its kept prompt is outside 1 to the read's bound");
                }
                if sha256_hex(&bytes) != kept.sha256 {
                    return Err("its kept prompt's bytes are not the digest it names");
                }
                if std::str::from_utf8(&bytes).is_err() {
                    return Err("its kept prompt is not UTF-8");
                }
                if !is_save_point(&kept.save_point) {
                    return Err("its kept prompt names no save point");
                }
                Ok(PromptAnswer::Kept(kept))
            }
            (None, true, None, None, None, None) => Ok(PromptAnswer::None),
            (None, false, Some(unkept), None, None, None) => {
                if is_sha256(&unkept.sha256) && is_save_point(&unkept.save_point) {
                    Ok(PromptAnswer::Unkept(unkept))
                } else {
                    Err("its unkept prompt names no digest and save point")
                }
            }
            (None, false, None, Some(unknown), None, None) => {
                if is_save_point(&unknown.save_point) {
                    Ok(PromptAnswer::Unknown(unknown))
                } else {
                    Err("its unknown prompt names no save point")
                }
            }
            (None, false, None, None, outcome, error) => {
                let answer = Answer::of(outcome, error, "read-prompt", agent)?;
                if let Answer::Outcome(outcome) = &answer
                    && outcome.exit_code != Some(1)
                {
                    return Err(
                        "its outcome is not admin's refusal, the one outcome a read carries",
                    );
                }
                Ok(PromptAnswer::Verb(answer))
            }
            _ => Err(
                "it carries more than one of a prompt, none, unkept, unknown, an outcome and a fault",
            ),
        }
    }

    /// **The read's outcome record, as `show`'s** (Spec 7.5, 2.13): what it
    /// found is `ok`; admin's refusal and a fault as a verb's answer.
    fn audited(&self) -> Option<bool> {
        match self {
            PromptAnswer::Verb(answer) => answer.audited(),
            _ => Some(true),
        }
    }

    /// What the read raises: nothing for what it found, and for admin's
    /// refusal or a fault what a verb's would (Spec 2.14).
    fn raised(&self) -> Option<Raised> {
        match self {
            PromptAnswer::Verb(answer) => answer.raised("read-prompt"),
            _ => None,
        }
    }

    /// The asker's answer, the one classification as a frame.
    fn into_frame(self, id: u64) -> FromClient {
        let mut frame = (None, false, None, None, None, None);
        match self {
            PromptAnswer::Kept(kept) => frame.0 = Some(kept),
            PromptAnswer::None => frame.1 = true,
            PromptAnswer::Unkept(unkept) => frame.2 = Some(unkept),
            PromptAnswer::Unknown(unknown) => frame.3 = Some(unknown),
            PromptAnswer::Verb(Answer::Outcome(outcome)) => frame.4 = Some(outcome),
            PromptAnswer::Verb(Answer::Fault(fault)) => frame.5 = Some(fault),
        }
        let (kept, none, unkept, unknown, outcome, error) = frame;
        FromClient::Prompt {
            id,
            kept,
            none,
            unkept,
            unknown,
            outcome,
            error,
        }
    }
}

/// **A fault that says its verb was not run**: any other leaves it unknown.
pub(crate) fn never_ran(fault: &VerbFault) -> bool {
    [
        VerbFault::BUSY,
        VerbFault::NOT_STARTED,
        VerbFault::OUTSIDE_CEILING,
        VerbFault::NOT_GRANTED,
    ]
    .contains(&fault.kind.as_str())
}

impl Answer {
    /// **The door**: a verb frame checked against the contract and the ask
    /// it answers, the verb asked and the connection's agent, or why it is
    /// outside them. Exactly one of an outcome and a fault. An outcome
    /// names the verb asked and the connection's agent, and has the shape
    /// the box's invocation answers (`weaver-admin-operator-contract`,
    /// carried by `link::service_invoker`): exit 0 or 1 and one answer object,
    /// with no raw output beside it, which is kept only where no object
    /// parsed. A fault's kind stays free on the wire; what it means is the
    /// audit's allow-list.
    fn of(
        outcome: Option<VerbOutcome>,
        error: Option<VerbFault>,
        asked: &str,
        agent: &str,
    ) -> Result<Self, &'static str> {
        match (outcome, error) {
            (Some(outcome), None) => {
                if outcome.verb != asked {
                    Err("its outcome names another verb than the one asked")
                } else if outcome.agent != agent {
                    Err("its outcome names another agent than the connection's")
                } else if !matches!(outcome.exit_code, Some(0 | 1)) {
                    Err("its exit status is neither an answer's nor a refusal's")
                } else if !outcome.answer.as_ref().is_some_and(|a| a.is_object()) {
                    Err("its outcome carries no answer object")
                } else if outcome.raw_stdout.is_some() {
                    Err("its outcome carries raw output beside its answer object")
                } else {
                    Ok(Answer::Outcome(outcome))
                }
            }
            (None, Some(fault)) => Ok(Answer::Fault(fault)),
            _ => Err("it carries both an outcome and a fault, or neither"),
        }
    }

    /// **An answer at exit 0 names what its ask expects** (Spec 7.4): where
    /// the ask sent a wire file, admin's `loop_installed` names its digest
    /// and its size; a `gate-request`'s `gate_request` names one certificate
    /// request in PEM within 16 KiB; a `gate-adopt`'s `gate_adopted` names
    /// the connection's agent, its identity and a digest. Otherwise the
    /// answer is outside the contract's shape for that ask. The server's own
    /// check, after admin-con's and the service's.
    fn as_expected(
        &self,
        expects: &Expect,
        agent: &str,
        agent_id: &str,
    ) -> Result<(), &'static str> {
        let Answer::Outcome(outcome) = self else {
            return Ok(());
        };
        if outcome.exit_code != Some(0) || *expects == Expect::Nothing {
            return Ok(());
        }
        let answer = outcome.answer.as_ref();
        let named = |key: &str| answer.and_then(|a| a.get(key));
        let text = |key: &str| named(key).and_then(|v| v.as_str());
        match expects {
            Expect::Nothing => Ok(()),
            Expect::Installed(sha256, size) => {
                let installed = text("kind") == Some("loop_installed")
                    && text("sha256") == Some(sha256.as_str())
                    && named("bytes").and_then(|b| b.as_u64()) == Some(*size as u64);
                if installed {
                    Ok(())
                } else {
                    Err("its loop_installed does not name the digest and size sent")
                }
            }
            Expect::GateRequest => {
                let request = text("request").filter(|r| {
                    r.len() <= GATE_REQUEST_BOUND
                        && r.starts_with("-----BEGIN CERTIFICATE REQUEST-----")
                });
                if text("kind") == Some("gate_request") && request.is_some() {
                    Ok(())
                } else {
                    Err("its gate_request names no certificate request in PEM within 16 KiB")
                }
            }
            Expect::GateAdopted => {
                let adopted = text("kind") == Some("gate_adopted")
                    && text("agent") == Some(agent)
                    && text("agent_id") == Some(agent_id)
                    && text("sha256").is_some_and(crate::link::admin_service::is_sha256);
                if adopted {
                    Ok(())
                } else {
                    Err(
                        "its gate_adopted does not name the connection's agent, its identity and a digest",
                    )
                }
            }
            Expect::Seeded(sha256, size) => {
                let seeded = text("kind") == Some("prompt_seeded")
                    && text("sha256") == Some(sha256.as_str())
                    && named("bytes").and_then(|b| b.as_u64()) == Some(*size as u64)
                    && text("save_point").is_some_and(crate::link::admin_service::is_save_point);
                if seeded {
                    Ok(())
                } else {
                    Err(
                        "its prompt_seeded does not name the digest and length sent and a save point",
                    )
                }
            }
            Expect::StateSeeded { prompt, entries } => {
                // **Every entry named as sent, in the order sent** (the
                // contract's section 8.14): its key, the digest of its
                // compact spelling and that spelling's length.
                let named_entries =
                    named("entries")
                        .and_then(|e| e.as_array())
                        .is_some_and(|said| {
                            said.len() == entries.len()
                                && said.iter().zip(entries).all(|(s, (key, sha256, bytes))| {
                                    s.get("key").and_then(|k| k.as_str()) == Some(key.as_str())
                                        && s.get("sha256").and_then(|d| d.as_str())
                                            == Some(sha256.as_str())
                                        && s.get("bytes").and_then(|b| b.as_u64())
                                            == u64::try_from(*bytes).ok()
                                })
                        });
                let seeded = text("kind") == Some("state_seeded")
                    && text("sha256") == Some(prompt.0.as_str())
                    && named("bytes").and_then(|b| b.as_u64()) == u64::try_from(prompt.1).ok()
                    && text("save_point").is_some_and(crate::link::admin_service::is_save_point)
                    && named_entries;
                if seeded {
                    Ok(())
                } else {
                    Err(
                        "its state_seeded does not name the prompt's digest and length sent, a save point and each entry as sent",
                    )
                }
            }
            Expect::Laid {
                sha256,
                bytes,
                version,
                origin,
            } => {
                // **The lay names what was sent** (the contract's section
                // 8.16): the digest, the length, the number and the origin,
                // and whether it stood already.
                let laid = text("kind") == Some("schema_laid")
                    && text("sha256") == Some(sha256.as_str())
                    && named("bytes").and_then(|b| b.as_u64()) == Some(*bytes as u64)
                    && named("version").and_then(|v| v.as_u64()) == Some(*version)
                    && text("origin") == Some(origin.as_str())
                    && named("again").is_some_and(|a| a.is_boolean());
                if laid {
                    Ok(())
                } else {
                    Err("its schema_laid does not name the digest, length, version and origin sent")
                }
            }
            Expect::HeldAnswered { kind, run, turn } => {
                // **The answer names the held turn asked** (the contract's
                // section 8.17): `turn_released` for a release and
                // `turn_refused` for a refusal, each naming the run and the
                // turn sent.
                let answered = text("kind") == Some(*kind)
                    && text("run") == Some(run.as_str())
                    && text("turn") == Some(turn.as_str());
                if answered {
                    Ok(())
                } else {
                    Err("its answer does not name the held turn asked by the answer asked")
                }
            }
            Expect::Keeps(asked) => match answer {
                Some(answer) => keeping::answers(asked, answer),
                None => Err("its outcome carries no answer object"),
            },
            Expect::SavePoints => match answer {
                Some(answer) => SavePoints::of(answer).map(|_| ()),
                None => Err("its outcome carries no answer object"),
            },
            Expect::InstalledNamed {
                sha256,
                size,
                name,
                max_decodes,
            } => {
                let installed = text("kind") == Some("loop_installed")
                    && text("sha256") == Some(sha256.as_str())
                    && named("bytes").and_then(|b| b.as_u64()) == Some(*size as u64)
                    && text("name") == Some(name.as_str())
                    && named("max_decodes").and_then(|c| c.as_u64()) == Some(*max_decodes);
                if installed {
                    Ok(())
                } else {
                    Err("its loop_installed does not name the digest, size, loop and cap sent")
                }
            }
            // A read's or a list's answer is judged at the `loop` frame's
            // door; its one outcome is admin's refusal.
            Expect::ReadNamed(_) | Expect::Listed => Ok(()),
            Expect::Removed(name) => {
                if text("kind") == Some("loop_removed") && text("name") == Some(name.as_str()) {
                    Ok(())
                } else {
                    Err("its loop_removed does not name the loop asked")
                }
            }
            Expect::ConversationKept(set) => {
                let conversation = match named("conversation") {
                    Some(serde_json::Value::Null) => Some(None),
                    Some(serde_json::Value::String(c)) => Some(Some(c.as_str())),
                    _ => None,
                };
                let kept = text("kind") == Some("conversation_kept")
                    && named("channel").and_then(|c| c.as_u64()) == Some(set.channel)
                    && conversation == Some(set.conversation.as_deref())
                    && matches!(text("at"), Some("next_turn" | "next_load"));
                if kept {
                    Ok(())
                } else {
                    Err(
                        "its conversation_kept does not name the channel and conversation sent and when it takes effect",
                    )
                }
            }
            Expect::TablesInstalled(sha256, size) => {
                let installed = text("kind") == Some("tables_installed")
                    && text("sha256") == Some(sha256.as_str())
                    && named("bytes").and_then(|b| b.as_u64()) == Some(*size as u64)
                    && text("save_point").is_some_and(crate::link::admin_service::is_save_point);
                if installed {
                    Ok(())
                } else {
                    Err(
                        "its tables_installed does not name the digest and length sent and a save point",
                    )
                }
            }
            Expect::Replaying {
                source,
                session,
                plays_on,
            } => {
                let names = |a| replay_crossing::names_it(a, source, session, *plays_on);
                if answer.is_some_and(names) {
                    Ok(())
                } else {
                    Err(
                        "its replaying does not name the session and the source sent, a replay's run and its turns",
                    )
                }
            }
            // **The answer names the save point asked** (the Planner's
            // ruling of 2026-12-05): admin's `RestoreNamed` carries the
            // asked line's published `name` and its digest as `save_point`
            // whichever form was asked (WeaverAgent's
            // `crates/weaver-types/src/wire.rs` at `b3ab595b`), so the value
            // asked is one of the two, and an answer naming another save
            // point is refused.
            Expect::RestoredNamed(asked) => {
                let shaped =
                    |key: &str| text(key).filter(|v| crate::link::admin_service::is_save_point(v));
                let named_one = text("kind") == Some("restore_named")
                    && shaped("name").is_some()
                    && shaped("save_point").is_some()
                    && (text("name") == Some(asked.as_str())
                        || text("save_point") == Some(asked.as_str()));
                if named_one {
                    Ok(())
                } else {
                    Err("its restore_named does not name the save point asked")
                }
            }
        }
    }

    /// **What a replay's refusal says beside its word is let go** (Spec 7.16):
    /// the root program's own reading of a stream may quote a line of it, and
    /// the answer goes on to an alert, a page and the log.
    fn kept_to_its_word(mut self) -> Answer {
        if let Answer::Outcome(outcome) = &mut self
            && outcome.verb == "replay"
        {
            outcome.stderr = None;
            outcome.raw_stdout = None;
        }
        self
    }

    /// **The save point an answer at exit 0 names**, which the door has
    /// checked for the acts that keep one (Spec 7.9, 7.12); none for any
    /// other answer.
    fn save_point(&self) -> Option<&str> {
        match self {
            Answer::Outcome(outcome) if outcome.exit_code == Some(0) => outcome
                .answer
                .as_ref()
                .and_then(|a| a.get("save_point"))
                .and_then(|s| s.as_str()),
            _ => None,
        }
    }

    /// **What the answer says of the act**, for its outcome record, and
    /// **only the contract's evidence writes one**, in every field the
    /// audit reads from the peer's frame: `weaver-admin-operator-contract`'s
    /// exit status, 0 a `lifecycle-answer` and so `ok`, 1 a
    /// `lifecycle-refusal` and so `failed`; any other status, or none, is a
    /// fault by the contract and writes no outcome, a shape the door
    /// refuses and kept here as defence. A fault writes `failed` only
    /// where its kind proves the verb never ran, by an allow-list: `busy`,
    /// `not_started`, `outside_ceiling`, and `not_granted`, the service's
    /// read of the grant at the verb. **Every other kind, known or not,
    /// writes no outcome** (`None`): `unknown` and `fault`, which leave the
    /// act unknown, `not_landed`, which is this server's own, and any kind
    /// a connector of another version invents. The first then stands
    /// alone, which is the audit's "unknown", as where the connection ends
    /// with the frame in flight.
    fn audited(&self) -> Option<bool> {
        match self {
            Answer::Outcome(outcome) => match outcome.exit_code {
                Some(0) => Some(true),
                Some(1) => Some(false),
                _ => None,
            },
            Answer::Fault(fault) if never_ran(fault) => Some(false),
            Answer::Fault(_) => None,
        }
    }

    /// **A `show` in transition**: admin's answer, exit 0, of kind
    /// `in_transition`, which claims no state (Spec 2.12) and, at a door's
    /// close, is asked again (Spec 7.2).
    fn in_transition(&self) -> bool {
        match self {
            Answer::Outcome(outcome) => {
                outcome.verb == "show"
                    && outcome.exit_code == Some(0)
                    && outcome
                        .answer
                        .as_ref()
                        .and_then(|a| a.get("kind"))
                        .and_then(|k| k.as_str())
                        == Some("in_transition")
            }
            Answer::Fault(_) => false,
        }
    }

    /// The asker's answer, the one classification as a frame.
    fn into_frame(self, id: u64) -> FromClient {
        match self {
            Answer::Outcome(outcome) => FromClient::Verb {
                id,
                outcome: Some(outcome),
                error: None,
            },
            Answer::Fault(fault) => FromClient::Verb {
                id,
                outcome: None,
                error: Some(fault),
            },
        }
    }
}

/// **A turn's answer, classified once**: the gate's close, or gate-con's
/// fault. A frame outside the contract's shape is no answer.
enum TurnAnswer {
    Close(GateClose),
    Fault(TurnFault),
}

/// **Whether a turn's fault proves that the message never reached the agent**,
/// by an allow-list ([`TurnAnswer::audited`]).
pub(crate) fn fault_never_reached(fault: &TurnFault) -> bool {
    const NEVER_REACHED: [&str; 4] = [
        "busy",
        crate::link::frames::TURN_NOT_STARTED,
        "unloaded",
        "line_too_long",
    ];
    NEVER_REACHED.contains(&fault.kind.as_str())
}

impl TurnAnswer {
    /// **The door**: a turn frame checked against the ask it answers, which
    /// must be a turn, and the contract's shape, exactly one of a close and
    /// a fault. A close's kind and a fault's stay free on the wire; what
    /// they mean is `audited`'s allow-lists.
    fn of(
        close: Option<GateClose>,
        error: Option<TurnFault>,
        asked: &str,
    ) -> Result<Self, &'static str> {
        if asked != "turn" {
            return Err("it answers an ask that is no turn");
        }
        match (close, error) {
            (Some(close), None) => Ok(TurnAnswer::Close(close)),
            (None, Some(fault)) => Ok(TurnAnswer::Fault(fault)),
            _ => Err("it carries both a close and a fault, or neither"),
        }
    }

    /// **What the answer says of the turn**, for its outcome record, and
    /// **only the contract's evidence writes one**, by allow-lists:
    /// `weaver-gate-world-contract`'s close kind decides a close, `answered`
    /// and `ended` `ok`, each a clean close, the second's loop having chosen
    /// to give no answer, and `stopped` or `refused` `failed`, the gate's own
    /// word that the turn ended without its answer. A fault's kind decides a
    /// fault: `failed` where it proves the turn never reached the gate (`busy` and
    /// `not_started`, gate-con's own; `unloaded`, no gate to reach;
    /// `line_too_long`, never sent). **Everything else writes no outcome**:
    /// `delivery_lost`, `bad_close`, `close_too_long`, which cannot say
    /// whether the agent answered, any kind on no list, and, at the
    /// connection, a link that ends with the turn in flight.
    fn audited(&self) -> Option<bool> {
        const CLOSED_CLEAN: [&str; 2] = ["answered", "ended"];
        const ENDED_UNANSWERED: [&str; 2] = ["stopped", "refused"];
        match self {
            TurnAnswer::Close(close) if CLOSED_CLEAN.contains(&close.kind.as_str()) => Some(true),
            TurnAnswer::Close(close) if ENDED_UNANSWERED.contains(&close.kind.as_str()) => {
                Some(false)
            }
            TurnAnswer::Close(_) => None,
            TurnAnswer::Fault(fault) if fault_never_reached(fault) => Some(false),
            TurnAnswer::Fault(_) => None,
        }
    }

    /// The asker's answer, the one classification as a frame.
    fn into_frame(self, id: u64) -> FromClient {
        match self {
            TurnAnswer::Close(close) => FromClient::Turn {
                id,
                close: Some(close),
                error: None,
            },
            TurnAnswer::Fault(fault) => FromClient::Turn {
                id,
                close: None,
                error: Some(fault),
            },
        }
    }
}

/// **The teardown reasons that are the server's own act**, which raise no
/// lost contact (Spec 2.14): a revocation, a rotation or a retirement
/// closing the credential's connection, the listener's halt, and a row that
/// names another connection, a rotation landed before its close. A
/// duplicate's refusal never admits, so it has no teardown to raise from.
/// Every other reason, the connector dropping, a silent peer, a malformed
/// frame, a store unavailable, an admission incomplete, is lost contact.
const SERVERS_OWN_CLOSES: [&str; 3] = [
    "closed by revocation, rotation or halt",
    "the row names another connection",
    GRANTS_READ_AGAIN,
];

/// **Why an admin connection the server closed to read the grants again
/// ended** (Spec 7.2): a person's "Read the grants again", or the retry of
/// an empty ceiling. admin-con redials, and its next hello asks the
/// service's `grants` again. The server's own close, so no contact is lost.
pub const GRANTS_READ_AGAIN: &str = "closed to read the grants again";

/// **How long after its own close the server takes the redial for the end of
/// it** (Spec 2.14): the connector's longest wait between two dials is 60 s,
/// and up to a quarter more by its jitter. A link that stays down longer is
/// an outage, whoever closed it.
const OWN_CLOSE_REDIAL: Duration = Duration::from_secs(90);

/// **The empty ceiling's first wait** (Spec 7.2): an admission whose
/// hello declared an empty ceiling from a speaking service is closed to read
/// the grants again after it, then after twice it, and so on.
pub const GRANTS_AGAIN: Duration = Duration::from_secs(30);
/// The longest wait between two reads of an empty ceiling.
pub const GRANTS_AGAIN_MOST: Duration = Duration::from_secs(600);

/// **Why the grants were not read again** (Spec 7.2), each a person's
/// refusal with its own answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantsAgain {
    /// No admitted admin connection stands for the agent.
    NotConnected,
    /// Every admin line the person's grants carry is inside the ceiling.
    NothingOutside,
    /// An ask, a held ask or a transfer is outstanding on the connection.
    Busy,
}

impl std::fmt::Display for GrantsAgain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            GrantsAgain::NotConnected => "the agent's admin-con is not connected",
            GrantsAgain::NothingOutside => {
                "no verb your grants carry that this admin-con can carry is outside the connection's ceiling"
            }
            GrantsAgain::Busy => {
                "an ask is outstanding on the agent's admin connection; read the grants again once it is answered"
            }
        })
    }
}

/// **An empty ceiling read again** (Spec 7.2): waits the retry's step for
/// the agent, [`GRANTS_AGAIN`] doubled for each close before it in a row and
/// at most [`GRANTS_AGAIN_MOST`], then closes the connection of
/// `incarnation`. **While a build waits on the agent the step is
/// [`GRANTS_AGAIN`]** (Spec 6.6), a longer wait already begun included.
/// Never across an outstanding ask: the wait is taken again. Ends with the
/// connection.
async fn read_grants_again_later(
    inner: Arc<Inner>,
    agent: AgentId,
    incarnation: i64,
    mut closed: watch::Receiver<bool>,
) {
    let tries = inner
        .regrants
        .lock()
        .unwrap()
        .get(&agent)
        .copied()
        .unwrap_or(0);
    #[allow(unused_mut)]
    let mut first = GRANTS_AGAIN;
    #[cfg(test)]
    {
        let ms = inner.grants_again_ms.load(Ordering::Relaxed);
        if ms > 0 {
            first = Duration::from_millis(ms);
        }
    }
    let wait = first
        .saturating_mul(1u32 << tries.min(10))
        .min(GRANTS_AGAIN_MOST.max(first));
    let mut began = tokio::time::Instant::now();
    loop {
        tokio::select! {
            _ = tokio::time::sleep(first) => {}
            _ = closed.changed() => return,
        }
        if *closed.borrow() {
            return;
        }
        let soon = inner.soon.lock().unwrap().contains_key(&agent);
        if !soon && began.elapsed() < wait {
            continue;
        }
        match inner.close_to_read_grants(&agent, incarnation) {
            Ok(()) => {
                *inner.regrants.lock().unwrap().entry(agent).or_insert(0) += 1;
                return;
            }
            Err(GrantsAgain::Busy) => began = tokio::time::Instant::now(),
            Err(_) => return,
        }
    }
}

/// **What an alert says of a failure**, before it is raised.
struct Raised {
    kind: AlertKind,
    summary: String,
    detail: String,
    reason: serde_json::Value,
    options: Vec<String>,
    /// `failed`, `unknown`, `refused` or `lost_contact`, for the log line.
    outcome: &'static str,
}

/// A failure on the agent's plane, as the alerts' queue takes it.
fn failure_of(
    agent: &AgentId,
    plane: Plane,
    subject: &str,
    first: Option<String>,
    principal: String,
    raised: Raised,
) -> Failure {
    Failure {
        raise: Raise {
            agent: agent.clone(),
            kind: raised.kind,
            subject: subject.to_owned(),
            summary: raised.summary,
            detail: raised.detail,
            first,
            options: raised.options,
            source: "server",
            once: false,
        },
        plane: plane.as_str(),
        principal,
        outcome: raised.outcome,
        reason: raised.reason,
        once_granted: false,
    }
}

/// **The sources an entry may name, by plane** (Spec 2.14): the box's
/// `admin.log` and admin-con's own failures on the admin plane, gate-con's
/// own on the gate plane.
const ADMIN_ENTRY_SOURCES: [&str; 2] = [crate::link::frames::ADMIN_LOG_SOURCE, "admin-con"];
const GATE_ENTRY_SOURCES: [&str; 1] = ["gate-con"];

/// **The kinds of admin's answer** (`weaver-types` `LifecycleAnswer`, at
/// `toddwbucy/WeaverAgent` `ba3eb4e`), disjoint from the refusal's by the
/// floor's own rule, and `replaying` of the operator contract's section
/// 8.21: a box line whose outcome is one of these is a success
/// and the log's alone, and any other is a refusal.
const ANSWER_KINDS: [&str; 17] = [
    "ready",
    "left",
    "save_point_taken",
    "restore_named",
    "turn_aborted",
    "at_rest",
    "admitted",
    "released",
    "gate_ready",
    "gate_stopped",
    "gate_quiesced",
    "validated",
    "in_transition",
    "state",
    "replaying",
    "save_points_kept",
    "save_point_not_here",
];

/// What an entry is, as the door checked it.
#[derive(Debug)]
enum EntryShape {
    /// A line of `admin.log`, as admin wrote it, and whether it came through
    /// WeaverWeb, the service's judgment admin-con carries.
    Line { own: bool },
    /// A discontinuity of the file, or a line past the bound.
    Marked,
    /// A connector's own failure: its kind, the alert's subject.
    Failure { kind: String, message: String },
}

/// **An entry the door checked** (Spec 2.14).
#[derive(Debug)]
struct CheckedEntry {
    source: &'static str,
    shape: EntryShape,
    entry: serde_json::Value,
}

impl CheckedEntry {
    /// **Why the entry is due no alert** (Spec 2.14): the outage that the
    /// server's own close made, `own_close` saying that this connection is
    /// the redial after one; and a log that the service will not open, where
    /// the agent has never declared a grant.
    fn quiet(&self, own_close: bool) -> Option<Quiet> {
        match &self.shape {
            EntryShape::Failure { kind, .. } if kind == "link_outage" && own_close => {
                Some(Quiet::OwnClose)
            }
            EntryShape::Failure { kind, .. } if kind == "service_log_unread" => {
                Some(Quiet::NeverGranted)
            }
            _ => None,
        }
    }

    /// The door's one check: the run drawn as a connector draws it, a
    /// sequence from one, the source on the plane's allow-list, an object
    /// within the bound, and the source's own shape.
    fn of(
        plane: Plane,
        run: &str,
        seq: u64,
        source: &str,
        entry: serde_json::Value,
    ) -> Result<Self, &'static str> {
        if run.len() != 16 || !run.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err("a run not drawn as a connector draws one");
        }
        if seq == 0 || i64::try_from(seq).is_err() {
            return Err("a sequence outside its range");
        }
        let allowed: &[&str] = match plane {
            Plane::Admin => &ADMIN_ENTRY_SOURCES,
            Plane::Gate => &GATE_ENTRY_SOURCES,
        };
        let Some(source) = allowed.iter().copied().find(|s| *s == source) else {
            return Err("a source not on the plane's allow-list");
        };
        let Some(object) = entry.as_object() else {
            return Err("an entry that is not an object");
        };
        if serde_json::to_string(&entry).map_or(usize::MAX, |s| s.len())
            > crate::link::frames::ENTRY_BOUND
        {
            return Err("an entry past the bound");
        }
        let text = |member: &str| object.get(member).and_then(|v| v.as_str());
        let shape = if source == crate::link::frames::ADMIN_LOG_SOURCE {
            match (
                object.get("line"),
                object.get("own").and_then(|o| o.as_bool()),
                text("discontinuity"),
                text("oversized"),
            ) {
                (Some(line), Some(own), None, None) if line.is_object() || line.is_string() => {
                    EntryShape::Line { own }
                }
                (None, _, Some(_), None) | (None, _, None, Some(_)) => EntryShape::Marked,
                _ => return Err("a line of admin.log outside its shape"),
            }
        } else {
            match (text("kind"), text("message")) {
                (Some(kind), Some(message))
                    if !kind.is_empty()
                        && kind.len() <= 64
                        && kind.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') =>
                {
                    EntryShape::Failure {
                        kind: kind.to_owned(),
                        message: message.to_owned(),
                    }
                }
                _ => return Err("a connector's failure outside its shape"),
            }
        };
        Ok(Self {
            source,
            shape,
            entry,
        })
    }

    /// **The entry as the operations log takes it, with the alert it
    /// raises** (Spec 2.14): every entry is a line; an alert only for a
    /// line of `admin.log` that is not admin-con's own, an act on the box
    /// that did not come through WeaverWeb, classified by the doors'
    /// allow-lists, and for a connector's own failure. **Never twice**: an
    /// act asked through WeaverWeb raised its alert at the door, and its
    /// own line raises nothing here.
    fn into_entry(self, agent: &AgentId, plane: Plane) -> crate::alerting::Entry {
        let raise = |kind, subject: &str, summary: String, detail: String, options, source| Raise {
            agent: agent.clone(),
            kind,
            subject: subject.to_owned(),
            summary,
            detail,
            first: None,
            options,
            source,
            once: false,
        };
        let (own, raise) = match &self.shape {
            EntryShape::Line { own } => (
                Some(*own),
                if *own {
                    None
                } else {
                    self.entry
                        .get("line")
                        .and_then(box_line_raised)
                        .map(|(subject, raised)| {
                            raise(
                                raised.kind,
                                &subject,
                                format!("on the box, not through WeaverWeb: {}", raised.summary),
                                raised.detail,
                                raised.options,
                                "admin",
                            )
                        })
                },
            ),
            EntryShape::Marked => (None, None),
            EntryShape::Failure { kind, message } => (
                None,
                Some(raise(
                    AlertKind::Failed,
                    kind,
                    format!("{}: {message}", self.source),
                    String::new(),
                    Vec::new(),
                    self.source,
                )),
            ),
        };
        crate::alerting::Entry {
            agent: agent.clone(),
            plane: plane.as_str(),
            source: self.source.to_owned(),
            own,
            entry: self.entry,
            raise,
        }
    }
}

/// **Whether the door takes an entry** of `source` on `plane`, for the
/// tests that every shape a connector sends passes it.
#[cfg(all(test, feature = "passkeys"))]
pub(crate) fn entry_passes(plane: Plane, source: &str, entry: serde_json::Value) -> bool {
    CheckedEntry::of(plane, "0123456789abcdef", 1, source, entry).is_ok()
}

/// **What an inbox row causes** (Spec 2.14): its entry checked again by the
/// door's own check from its durable copy, its operations-log line and the
/// alert it raises; `None` for a row that no longer passes.
pub(crate) fn entry_effect(row: &InboxRow) -> Option<crate::alerting::Entry> {
    let plane = match row.plane.as_str() {
        "admin" => Plane::Admin,
        "gate" => Plane::Gate,
        _ => return None,
    };
    let agent: AgentId = row.agent_id.parse().ok()?;
    let seq = u64::try_from(row.seq).ok()?;
    let entry = serde_json::from_str(&row.entry).ok()?;
    CheckedEntry::of(plane, &row.run_id, seq, &row.source, entry)
        .ok()
        .map(|checked| checked.into_entry(&agent, plane))
}

/// **What a line of `admin.log` that is not admin-con's own raises**, by
/// allow-list (Spec 2.14): an invocation's refusal, by the doors' own rules
/// (the save-point prompt where an `unload` stopped at its save point with
/// the run at rest); a load rolled back or a verb refused before its
/// answer; and the relay refusing a peer, another party at the trace's
/// door. An answer, any other line, and a line of no known shape raise
/// nothing. The subject and what is raised.
///
/// **The alert says what happened and admin's own word on it, and no more**:
/// the verb, admin's outcome (the refusal object), and admin's time; for
/// the relay, that a peer other than admin-con was refused. Never the line's
/// caller uid, command line or boundary digest, facts about the box that
/// every grant holder's panel has no need of: the operations log on the
/// server keeps the whole line.
fn box_line_raised(line: &serde_json::Value) -> Option<(String, Raised)> {
    let text = |member: &str| line.get(member).and_then(|v| v.as_str());
    let when = line
        .get("wall_ms")
        .and_then(|w| w.as_i64())
        .and_then(chrono::DateTime::<Utc>::from_timestamp_millis)
        .map(|at| format!("at {} on the box", at.format("%Y-%m-%d %H:%M:%S UTC")))
        .unwrap_or_default();
    if text("actor") == Some("relay") {
        if text("event") != Some("refused") {
            return None;
        }
        return Some((
            "trace door".to_owned(),
            Raised {
                kind: AlertKind::Failed,
                summary: "the trace relay refused a peer other than admin-con at the trace's door"
                    .to_owned(),
                detail: when,
                reason: serde_json::json!({ "relay": "refused" }),
                options: Vec::new(),
                outcome: "failed",
            },
        ));
    }
    let verb = text("verb")?;
    let outcome = text("outcome")?;
    match serde_json::from_str::<serde_json::Value>(outcome) {
        Ok(object) if object.is_object() => {
            let kind = object.get("kind").and_then(|k| k.as_str()).unwrap_or("");
            if ANSWER_KINDS.contains(&kind) {
                return None;
            }
            let mut raised = refusal_raised(verb, &object, "");
            if !when.is_empty() {
                raised.detail = format!("{}\n{when}", raised.detail);
            }
            Some((verb.to_owned(), raised))
        }
        _ if outcome.starts_with("refused") || outcome.starts_with("rolled back") => Some((
            verb.to_owned(),
            Raised {
                kind: AlertKind::Failed,
                summary: format!("{verb}: {}", cut(outcome, 512)),
                detail: when,
                reason: serde_json::json!({ "outcome": cut(outcome, 512) }),
                options: Vec::new(),
                outcome: "failed",
            },
        )),
        _ => None,
    }
}

/// **The legs of a save point an unload can miss with the run left standing
/// at rest, its gate lowered** (`weaver-admin-operator-contract` section 5,
/// S9, at `toddwbucy/WeaverAgent` `55fbc66`), by allow-list: a miss naming
/// any of these is the decision prompt's; `published` ends the run, and a
/// leg on no list is a plain failure.
const LEGS_AT_REST: [&str; 3] = ["answer", "finished", "member_dead"];

/// **The leg an `unload` stopped at its save point missed**, the run left
/// standing at rest (S9): admin's refusal `save_point_not_taken` to an
/// `unload`, naming a leg of [`LEGS_AT_REST`]. The door's prompt and the
/// verb page read it alike.
pub fn stopped_at_save_point<'a>(verb: &str, outcome: &'a VerbOutcome) -> Option<&'a str> {
    if outcome.exit_code != Some(1) {
        return None;
    }
    missed_at_rest(verb, outcome.answer.as_ref()?)
}

/// The leg of an `unload`'s refusal object that left the run at rest.
fn missed_at_rest<'a>(verb: &str, object: &'a serde_json::Value) -> Option<&'a str> {
    let leg = object.get("missed").and_then(|m| m.as_str())?;
    (verb == "unload"
        && object.get("kind").and_then(|k| k.as_str()) == Some("save_point_not_taken")
        && LEGS_AT_REST.contains(&leg))
    .then_some(leg)
}

/// **What admin's refusal of `verb` raises**, by allow-list (Spec 2.14):
/// the decision prompt where an `unload` stopped at its save point with the
/// run at rest, an explaining alert where a refusal could have lost data
/// (`save_point_not_taken` naming `published`, `boundary_unverified`), and
/// a failure otherwise, each carrying the refusal object and admin's
/// stderr, bounded. The door's and a box line's alike.
fn refusal_raised(verb: &str, object: &serde_json::Value, stderr: &str) -> Raised {
    let kind = object
        .get("kind")
        .and_then(|k| k.as_str())
        .unwrap_or("unnamed")
        .to_owned();
    let missed = object.get("missed").and_then(|m| m.as_str());
    let stderr = cut(stderr, STDERR_BOUND);
    let detail = if stderr.is_empty() {
        object.to_string()
    } else {
        format!("{object}\nstderr: {stderr}")
    };
    let reason = serde_json::json!({ "refusal": object, "stderr": stderr });
    let (alert, summary, options) = match (missed_at_rest(verb, object), kind.as_str(), missed) {
        (Some(leg), _, _) => (
            AlertKind::SavePointMissed,
            format!(
                "unload stopped at its save point (missed: {leg}): the run stands at rest, its gate lowered, and nothing is lost yet"
            ),
            vec![SAVE_POINT_THEN_UNLOAD.to_owned(), FORCE_UNLOAD.to_owned()],
        ),
        (None, "save_point_not_taken", Some("published")) => (
            AlertKind::DataAtRisk,
            format!(
                "{verb} refused: a save point was taken and did not publish; what it holds is not in the published save points"
            ),
            Vec::new(),
        ),
        (None, "boundary_unverified", _) => (
            AlertKind::DataAtRisk,
            format!(
                "{verb} refused: a save point's boundary could not be verified; it is cleared on the box"
            ),
            Vec::new(),
        ),
        _ => (
            AlertKind::Failed,
            format!("{verb} refused by admin: {kind}"),
            Vec::new(),
        ),
    };
    Raised {
        kind: alert,
        summary,
        detail,
        reason,
        options,
        outcome: "failed",
    }
}

/// The decision prompt's two options for an unload stopped at its save point.
pub const SAVE_POINT_THEN_UNLOAD: &str = "save_point_then_unload";
pub const FORCE_UNLOAD: &str = "force_unload";

impl Answer {
    /// **What admin's answer raises** (Spec 2.14): nothing for its answer
    /// (exit 0); for its refusal (exit 1), the decision prompt where an
    /// `unload` stopped at its save point with the run at rest, an
    /// explaining alert where a refusal could have lost data
    /// (`save_point_not_taken` naming `published`, `boundary_unverified`),
    /// and a failure otherwise, each carrying the refusal object and
    /// admin's stderr, bounded; for a fault, a failure or an unknown
    /// outcome by the door's own allow-list.
    fn raised(&self, verb: &str) -> Option<Raised> {
        match self {
            Answer::Outcome(outcome) if outcome.exit_code == Some(0) => None,
            Answer::Outcome(outcome) => {
                let object = outcome.answer.clone().unwrap_or(serde_json::Value::Null);
                Some(refusal_raised(
                    verb,
                    &object,
                    outcome.stderr.as_deref().unwrap_or(""),
                ))
            }
            Answer::Fault(fault) => {
                let reason = serde_json::json!({ "fault": fault.kind, "message": fault.message });
                Some(match self.audited() {
                    Some(_) => Raised {
                        kind: AlertKind::Failed,
                        summary: format!("{verb} was not run: {}", fault.kind),
                        detail: fault.message.clone(),
                        reason,
                        options: Vec::new(),
                        outcome: "failed",
                    },
                    None => Raised {
                        kind: AlertKind::Unknown,
                        summary: format!("{verb}: whether admin acted is unknown ({})", fault.kind),
                        detail: fault.message.clone(),
                        reason,
                        options: Vec::new(),
                        outcome: "unknown",
                    },
                })
            }
        }
    }
}

impl TurnAnswer {
    /// **What the gate's answer raises** (Spec 2.14): nothing for a clean
    /// close, `answered` or `ended`; a failure for a `stopped` or `refused`
    /// close, with the agent's reason, but not for a message that was meant
    /// for another run, and for a fault proving the turn never reached
    /// the gate; an unknown outcome otherwise. Never the turn's text, which
    /// no answer carries.
    fn raised(&self) -> Option<Raised> {
        match self {
            TurnAnswer::Close(_) if self.audited() == Some(true) => None,
            // As where this server itself keeps it back: its page is told.
            TurnAnswer::Close(close) if for_another_run(close) => None,
            TurnAnswer::Close(close) => {
                let reason_text = close.reason.clone().unwrap_or_default();
                let reason = serde_json::json!({ "close": close.kind, "reason": reason_text });
                Some(match self.audited() {
                    Some(_) => Raised {
                        kind: AlertKind::Failed,
                        summary: format!("the turn was {}: {reason_text}", close.kind),
                        detail: reason_text,
                        reason,
                        options: Vec::new(),
                        outcome: "failed",
                    },
                    None => Raised {
                        kind: AlertKind::Unknown,
                        summary: format!(
                            "the turn closed as {}, which says nothing of it",
                            close.kind
                        ),
                        detail: reason_text,
                        reason,
                        options: Vec::new(),
                        outcome: "unknown",
                    },
                })
            }
            TurnAnswer::Fault(fault) => {
                let reason = serde_json::json!({ "fault": fault.kind, "message": fault.message });
                Some(match self.audited() {
                    Some(_) => Raised {
                        kind: AlertKind::Failed,
                        summary: format!("the turn was not placed: {}", fault.kind),
                        detail: fault.message.clone(),
                        reason,
                        options: Vec::new(),
                        outcome: "failed",
                    },
                    None => Raised {
                        kind: AlertKind::Unknown,
                        summary: format!(
                            "the turn: whether the agent answered is unknown ({})",
                            fault.kind
                        ),
                        detail: fault.message.clone(),
                        reason,
                        options: Vec::new(),
                        outcome: "unknown",
                    },
                })
            }
        }
    }
}

/// **A send to a peer that stopped reading is the peer gone silent.** The
/// write channel behind the socket is bounded, so a peer that stops reading
/// fills it and a plain send would suspend the connection task where the
/// silence timeout, which wraps only the read, never fires. Every enqueue
/// is held to the silence bound and watches the close signal, and one that
/// cannot complete answers the reason the connection ends for.
async fn enqueue(
    tx: &mpsc::Sender<ToClient>,
    frame: ToClient,
    bound: Duration,
    close: &mut watch::Receiver<bool>,
) -> Result<(), &'static str> {
    tokio::select! {
        sent = tokio::time::timeout(bound, tx.send(frame)) => match sent {
            Ok(Ok(())) => Ok(()),
            Ok(Err(_)) => Err("the write path is gone"),
            Err(_) => Err("silent for the bound: the peer stopped reading"),
        },
        _ = close.changed() => Err("closed by revocation, rotation or halt"),
    }
}

/// How a bounded store landing ended.
enum Bounded<T> {
    Done(T),
    TimedOut,
    Closed,
}

/// **A store landing is awaited against the bound and the close signal,
/// as reads and enqueues are.** A stalled store would otherwise hold the
/// task past the silence timer and the close signal, so a revocation could
/// not finish closing the connection until the store answered. A landing
/// that does not complete within the bound is treated as not landed: the
/// connection closes as `store_unavailable` with no ack, and the replay
/// resends. The landing's future is dropped where it is cut off, so its
/// write may or may not have reached the row; the resend or the next
/// admission's show settles it.
async fn bounded<T>(
    landing: impl Future<Output = T>,
    bound: Duration,
    close: &mut watch::Receiver<bool>,
) -> Bounded<T> {
    bounded_at(landing, tokio::time::Instant::now() + bound, close).await
}

/// `bounded` to an instant rather than a span: **a deadline kept as an
/// instant is read at the await it bounds**, where a remainder computed
/// earlier would be stale and a remainder of zero would still wait for the
/// timer's next tick. **The landing is never polled once its deadline has
/// come** (Spec 7.2): the instant is read at every poll, before the
/// landing is. tokio's `timeout_at` polls the wrapped future before it
/// reads its deadline, at every poll and the timer's own wake among them,
/// so a landing handed a deadline already past would send its statement at
/// its first poll, and one waiting on the pool when the deadline came could
/// take its connection and send it at the wake. A single-statement write
/// that goes out commits whether or not its answer is waited for, so an
/// admission refused as incomplete would still land its `show`. What this
/// leaves is a statement that goes out before the deadline and is answered
/// after it: it commits while the bound reads as timed out. The close
/// signal is read before the landing too, so a close standing at a poll
/// ends the bound there.
async fn bounded_at<T>(
    landing: impl Future<Output = T>,
    deadline: tokio::time::Instant,
    close: &mut watch::Receiver<bool>,
) -> Bounded<T> {
    let mut landing = std::pin::pin!(landing);
    let mut timer = std::pin::pin!(tokio::time::sleep_until(deadline));
    let mut closed = std::pin::pin!(close.changed());
    std::future::poll_fn(|cx| {
        // The timer is polled even where the clock answers, so a poll that
        // finds the deadline still ahead leaves its wake registered.
        if tokio::time::Instant::now() >= deadline || timer.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(Bounded::TimedOut);
        }
        if closed.as_mut().poll(cx).is_ready() {
            return std::task::Poll::Ready(Bounded::Closed);
        }
        landing.as_mut().poll(cx).map(Bounded::Done)
    })
    .await
}

/// **A connection's writer task, aborted with its connection** (Spec 8.3):
/// the task is spawned on its own, so a connection task aborted at a halt
/// would otherwise leave it writing, a transfer streaming on with its
/// permit after the credential's claim has gone. Dropped, it aborts the
/// task, which ends at its next await.
struct Writer(tokio::task::JoinHandle<()>);

impl Drop for Writer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Wait for the writer to drain what it holds, bounded: a peer that stopped
/// reading would otherwise hold the task on the socket's send buffer.
async fn drain_writer(mut writer: Writer) {
    if tokio::time::timeout(Duration::from_secs(5), &mut writer.0)
        .await
        .is_err()
    {
        writer.0.abort();
    }
}

/// Refuse, close the write path, and wait for it to drain.
async fn refuse(tx: mpsc::Sender<ToClient>, writer: Writer, reason: Refusal) {
    send(&tx, ToClient::Refusal { reason }).await;
    drop(tx);
    drain_writer(writer).await;
}

/// **A setup ask's bound** from the connection's accept: the silence
/// bound, or `SETUP_ANSWER_SECS` where that is shorter.
fn setup_bound(inner: &Inner) -> Duration {
    let answer = Duration::from_secs(SETUP_ANSWER_SECS);
    #[cfg(test)]
    let answer = match inner.setup_answer_ms.load(Ordering::Relaxed) {
        0 => answer,
        ms => Duration::from_millis(ms),
    };
    inner.silence.min(answer)
}

/// **A hello's admission's bound** from the connection's accept:
/// `HELLO_ANSWER_SECS`, within the connector's own `HELLO_SECS`.
fn hello_bound(inner: &Inner) -> Duration {
    let answer = Duration::from_secs(HELLO_ANSWER_SECS);
    #[cfg(test)]
    let answer = match inner.hello_answer_ms.load(Ordering::Relaxed) {
        0 => answer,
        ms => Duration::from_millis(ms),
    };
    #[cfg(not(test))]
    let _ = inner;
    answer
}

/// A setup connection's first frame, as it came.
struct SetupAsked {
    name: String,
    plane: Plane,
    ask: SetupAsk,
}

/// **A setup connection's hold on its credential**: the fingerprint it
/// was admitted on and the signal its credential's close sends.
struct SetupHeld {
    fingerprint: String,
    close: watch::Sender<bool>,
}

/// A setup connection's claim on its credential, given back however the
/// connection ends.
struct SetupClaim<'a> {
    setups: &'a Mutex<HashMap<(AgentId, Plane), SetupHeld>>,
    key: (AgentId, Plane),
}

/// A describe's place among the describes in flight, its row's one, given
/// back however the describe ends.
struct DescribeHeld<'a> {
    describing: &'a Mutex<HashSet<AgentId>>,
    agent: AgentId,
}

impl<'a> DescribeHeld<'a> {
    /// The row's place, or `None` where a describe of the row is in flight.
    fn hold(describing: &'a Mutex<HashSet<AgentId>>, agent: &AgentId) -> Option<Self> {
        describing
            .lock()
            .unwrap()
            .insert(agent.clone())
            .then(|| DescribeHeld {
                describing,
                agent: agent.clone(),
            })
    }
}

impl Drop for DescribeHeld<'_> {
    fn drop(&mut self) {
        self.describing.lock().unwrap().remove(&self.agent);
    }
}

/// A ticketed pull's entry, taken out however the pull ends.
struct TicketedHeld<'a> {
    ticketed: &'a Mutex<HashMap<u64, (AgentId, SetupHeld)>>,
    id: u64,
}

impl Drop for TicketedHeld<'_> {
    fn drop(&mut self) {
        self.ticketed.lock().unwrap().remove(&self.id);
    }
}

impl Drop for SetupClaim<'_> {
    fn drop(&mut self) {
        self.setups.lock().unwrap().remove(&self.key);
    }
}

/// **Serve a setup connection** (Spec 8.3): admitted by the hello's rules,
/// its roster a check against the certificate's binding and its plane the
/// admin's, and by one live connection per credential, decided under the
/// row's lock against the live map and every other setup connection, but
/// for its two exceptions, the ticketed pull and the describe, which claim
/// nothing. It opens no trace door, asks no `show`, writes no link state, so it counts
/// for nothing in presence, and is answered once and closed.
#[allow(clippy::too_many_arguments)]
async fn serve_setup(
    inner: &Inner,
    agent: &crate::link::register::Agent,
    plane: Plane,
    fp: &str,
    peer: SocketAddr,
    asked: SetupAsked,
    until: tokio::time::Instant,
    tx: mpsc::Sender<ToClient>,
    writer: Writer,
    raw: oneshot::Sender<Transfer>,
) {
    #[cfg(test)]
    inner.setup_asks.fetch_add(1, Ordering::Relaxed);
    if asked.name != agent.name || asked.plane != plane {
        tracing::warn!(
            "link from {peer}: a setup ask named {} ({}) on a credential bound to {} ({plane}) of {}, refused as a mismatch",
            asked.name,
            asked.plane,
            agent.name,
            agent.agent_id
        );
        refuse(tx, writer, Refusal::RosterMismatch).await;
        return;
    }
    if plane != Plane::Admin {
        tracing::warn!(
            "link from {peer}: a setup ask on {}'s gate credential, refused: the setup connection is the admin plane's",
            agent.agent_id
        );
        refuse(tx, writer, Refusal::WrongPlane).await;
        return;
    }
    // **One deadline from the accept spans the lookup, the admission and
    // the store's answer** (Spec 8.3), at the silence bound or
    // `SETUP_ANSWER_SECS`, whichever is shorter, so the box hears the refusal
    // before it gives the ask up. The admission puts the claim in inside its
    // transaction, before the commit, so past the deadline it comes out
    // here, and the ask is refused `store_unavailable`. The admission commits
    // nothing.
    let bound = setup_bound(inner);
    // **The ticketed pull, the first exception to one live connection per
    // credential** (Spec 8.3; the operator's ruling of 2026-11-29): admitted
    // beside the live admin connection, and claiming nothing, only where the
    // ticket is live, of this row, and names the blob. It never touches the
    // live map or the setup claims, so it displaces nothing and counts for
    // nothing in presence.
    if let SetupAsk::TicketedPull {
        ticket,
        blob,
        offset,
    } = &asked.ask
    {
        match inner
            .asked_transfers
            .admit(agent.agent_id.as_str(), ticket, blob)
        {
            Ok(_setup) => {
                let (close, closing) = watch::channel(false);
                let id = inner.next_ticketed.fetch_add(1, Ordering::Relaxed);
                inner.ticketed.lock().unwrap().insert(
                    id,
                    (
                        agent.agent_id.clone(),
                        SetupHeld {
                            fingerprint: fp.to_owned(),
                            close,
                        },
                    ),
                );
                let _held = TicketedHeld {
                    ticketed: &inner.ticketed,
                    id,
                };
                serve_pull(
                    inner, agent, fp, peer, blob, *offset, until, tx, writer, raw, closing,
                )
                .await;
            }
            Err(refused) => {
                let refusal = match refused {
                    crate::link::transfers::TicketRefusal::NoTicket => Refusal::NoTicket,
                    crate::link::transfers::TicketRefusal::NotPicked => Refusal::NotPicked,
                };
                tracing::warn!(
                    "link from {peer}: {} ticketed pull of {blob} refused {refusal}",
                    agent.agent_id
                );
                refuse(tx, writer, refusal).await;
            }
        }
        return;
    }
    // **A describe, the second exception** (Spec 8.3; the Planner's grade
    // of 2026-12-12): a read, admitted beside the live admin connection and
    // claiming nothing, so it never displaces admin-con nor refuses its
    // reconnection, and counts for nothing in presence. One per row at a
    // time, `busy` past it. The store's answer still checks the asking
    // credential is live.
    let _describing = if matches!(asked.ask, SetupAsk::Describe) {
        let Some(held) = DescribeHeld::hold(&inner.describing, &agent.agent_id) else {
            tracing::warn!(
                "link from {peer}: a setup describe for {} while another is answered, refused busy",
                agent.agent_id
            );
            refuse(tx, writer, Refusal::Busy).await;
            return;
        };
        Some(held)
    } else {
        None
    };
    let (_claim, closing) = if _describing.is_some() {
        (None, watch::channel(false).1)
    } else {
        let key = (agent.agent_id.clone(), plane);
        let mut claimed = false;
        let (close, closing) = watch::channel(false);
        let locked = tokio::time::timeout_at(
            until,
            inner.store.with_row_lock(&agent.agent_id, || {
                let live = inner.live.lock().unwrap();
                let mut setups = inner.setups.lock().unwrap();
                if !live.contains_key(&key) && !setups.contains_key(&key) {
                    setups.insert(
                        key.clone(),
                        SetupHeld {
                            fingerprint: fp.to_owned(),
                            close: close.clone(),
                        },
                    );
                    claimed = true;
                }
            }),
        )
        .await;
        let unlocked = match locked {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("could not be locked: {e:#}")),
            Err(_) => Some(format!("was not locked within {bound:?} of the accept")),
        };
        if let Some(why) = unlocked {
            tracing::error!(
                "link from {peer}: the row of {} {why}, for a setup ask",
                agent.agent_id
            );
            if claimed {
                inner.setups.lock().unwrap().remove(&key);
            }
            refuse(tx, writer, Refusal::StoreUnavailable).await;
            return;
        }
        if !claimed {
            tracing::warn!(
                "link from {peer}: a setup ask for {} while its admin credential is connected, refused",
                agent.agent_id
            );
            #[cfg(test)]
            inner.already_connected.pass().await;
            refuse(tx, writer, Refusal::AlreadyConnected).await;
            return;
        }
        (
            Some(SetupClaim {
                setups: &inner.setups,
                key,
            }),
            closing,
        )
    };
    // **A pull holds the claim to its last byte** (Spec 8.3), so a pull
    // beside admin-con's own connection is refused as any setup ask is, and
    // one file crosses per connection.
    if let SetupAsk::Pull { blob, offset } = &asked.ask {
        serve_pull(
            inner, agent, fp, peer, blob, *offset, until, tx, writer, raw, closing,
        )
        .await;
        return;
    }
    // **The store's answer by the same deadline**: past it the ask is
    // refused `store_unavailable` and the claim goes with this function. The
    // report commits, so `deadline::before` bounds it and never polls it past
    // the deadline. The describe reads.
    let stalled = async {
        #[cfg(test)]
        if inner.stall_next_setup.swap(false, Ordering::Relaxed) {
            inner.setup_stalls.pass().await;
            std::future::pending::<()>().await;
        }
    };
    let (what, answered) = match &asked.ask {
        SetupAsk::Describe => (
            "describe",
            tokio::time::timeout_at(until, async {
                stalled.await;
                inner.store.described(&agent.agent_id, fp).await
            })
            .await
            .map_err(|_| Passed)
            .map(|answered| {
                answered.map(|d| {
                    d.map(|described| ToClient::Described {
                        described: Box::new(described),
                    })
                })
            }),
        ),
        SetupAsk::Pull { .. } | SetupAsk::TicketedPull { .. } => {
            unreachable!("a pull is served above")
        }
        SetupAsk::Report { stage, report } => (
            stage.as_str(),
            deadline::before(
                async {
                    stalled.await;
                    inner
                        .store
                        .land_report(&agent.agent_id, fp, *stage, report)
                        .await
                },
                until,
            )
            .await
            .map(|answered| answered.map(|landed| landed.map(|()| ToClient::Accepted))),
        ),
    };
    let answered = match answered {
        Ok(answered) => answered,
        Err(Passed) => {
            tracing::error!(
                "link from {peer}: {} setup {what} not answered by the store within {bound:?} of the accept",
                agent.agent_id
            );
            Ok(Err(Refusal::StoreUnavailable))
        }
    };
    match answered {
        Ok(Ok(frame)) => {
            tracing::info!("link from {peer}: {} setup {what} answered", agent.agent_id);
            send(&tx, frame).await;
            drop(tx);
            drain_writer(writer).await;
        }
        Ok(Err(refusal)) => {
            tracing::warn!(
                "link from {peer}: {} setup {what} refused: {refusal}",
                agent.agent_id
            );
            refuse(tx, writer, refusal).await;
        }
        Err(e) => {
            tracing::error!(
                "link from {peer}: {} setup {what} could not be served: {e:#}",
                agent.agent_id
            );
            refuse(tx, writer, Refusal::StoreUnavailable).await;
        }
    }
}

/// **A blob's name as the cache holds it**: its SHA-256 (64 hex) or its
/// git blob id (40 hex), lower case.
fn is_blob_name(blob: &str) -> bool {
    matches!(blob.len(), 40 | 64) && blob.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// **Serve a pull** (Spec 8.3), the claim held by the caller: the blob
/// checked against the linked setup's verified picks by the store, by the
/// setup ask's one deadline; a permit of `TRANSFERS_IN_FLIGHT`; the cache
/// file opened from the store's row, without following a link, a regular
/// file of the row's bytes; then the `serving` line, the file's bytes
/// from the offset behind it, and one log line for the transfer.
#[allow(clippy::too_many_arguments)]
async fn serve_pull(
    inner: &Inner,
    agent: &crate::link::register::Agent,
    fp: &str,
    peer: SocketAddr,
    blob: &str,
    offset: u64,
    until: tokio::time::Instant,
    tx: mpsc::Sender<ToClient>,
    writer: Writer,
    raw: oneshot::Sender<Transfer>,
    mut closing: watch::Receiver<bool>,
) {
    let refused = |refusal: Refusal, why: String| {
        let level_error = matches!(refusal, Refusal::CacheFault | Refusal::StoreUnavailable);
        if level_error {
            tracing::error!(
                "link from {peer}: {} setup pull of {blob} refused {refusal}: {why}",
                agent.agent_id
            );
        } else {
            tracing::warn!(
                "link from {peer}: {} setup pull of {blob} refused {refusal}: {why}",
                agent.agent_id
            );
        }
        refusal
    };
    if !is_blob_name(blob) {
        let refusal = refused(
            Refusal::Malformed,
            "the blob is not a blob's name".to_owned(),
        );
        refuse(tx, writer, refusal).await;
        return;
    }
    let stalled = async {
        #[cfg(test)]
        if inner.stall_next_setup.swap(false, Ordering::Relaxed) {
            inner.setup_stalls.pass().await;
            std::future::pending::<()>().await;
        }
    };
    // **The credential's close is watched from here** (#258's review): a
    // revoke while the store's approval or the cache's open is pending ends
    // the ask then, refused `not_live`, and never past it.
    let closed = |closing: &mut watch::Receiver<bool>| *closing.borrow_and_update();
    if closed(&mut closing) {
        refuse(
            tx,
            writer,
            refused(Refusal::NotLive, "its credential closed".to_owned()),
        )
        .await;
        return;
    }
    let looked = tokio::select! {
        looked = tokio::time::timeout_at(until, async {
            stalled.await;
            inner.store.servable(&agent.agent_id, fp, blob).await
        }) => looked,
        _ = closing.changed() => {
            let refusal = refused(Refusal::NotLive, "its credential closed during the approval".to_owned());
            refuse(tx, writer, refusal).await;
            return;
        }
    };
    let servable = match looked {
        Ok(Ok(Ok(servable))) => servable,
        Ok(Ok(Err(refusal))) => {
            let refusal = refused(refusal, "by the store".to_owned());
            refuse(tx, writer, refusal).await;
            return;
        }
        Ok(Err(e)) => {
            let refusal = refused(Refusal::StoreUnavailable, format!("{e:#}"));
            refuse(tx, writer, refusal).await;
            return;
        }
        Err(_) => {
            let refusal = refused(
                Refusal::StoreUnavailable,
                "the store did not answer within the setup ask's bound".to_owned(),
            );
            refuse(tx, writer, refusal).await;
            return;
        }
    };
    if offset > servable.bytes {
        let refusal = refused(
            Refusal::Malformed,
            format!(
                "the offset {offset} passes the file's {} bytes",
                servable.bytes
            ),
        );
        refuse(tx, writer, refusal).await;
        return;
    }
    let Ok(permit) = inner.transfers.clone().try_acquire_owned() else {
        let refusal = refused(
            Refusal::Busy,
            format!("{TRANSFERS_IN_FLIGHT} transfers are in flight"),
        );
        refuse(tx, writer, refusal).await;
        return;
    };
    // **A read permit before the `serving` line** (the Planner's point 2 of
    // 2026-11-30): where stalled reads hold all four, the ask is refused
    // `busy`, which the box retries, never served a line it would wait a
    // bound behind. The permit is the transfer's first read's.
    let Ok(first_read) = inner.reads.clone().try_acquire_owned() else {
        let refusal = refused(
            Refusal::Busy,
            "every cache read is held by a stalled read".to_owned(),
        );
        refuse(tx, writer, refusal).await;
        return;
    };
    let cache = inner.models.clone();
    let (repository, name, bytes) = (
        servable.repository.clone(),
        servable.blob.clone(),
        servable.bytes,
    );
    // **An open holds a permit of its own until it returns** (#258's
    // review): a timed-out open's blocking thread runs on, so its permit
    // goes with the thread and not with the refusal, and an open with none
    // free is refused `busy` at once, never queued.
    let Ok(open_permit) = inner.opens.clone().try_acquire_owned() else {
        let refusal = refused(
            Refusal::Busy,
            format!("{TRANSFERS_IN_FLIGHT} cache opens are in flight"),
        );
        refuse(tx, writer, refusal).await;
        return;
    };
    #[cfg(test)]
    let open_hold = inner.open_hold.clone();
    // **The open by the setup's one deadline** (#258's review): the claim
    // and the permit are held while it runs, so a stalled models disk
    // would hold both past the box's ask and answer its retry
    // `already_connected`. Past the deadline the ask is refused
    // `store_unavailable`, which the box retries; the blocking thread is not
    // cancelled. The transfer's permit goes when this function returns; the
    // open's permit is moved into the blocking thread and goes only when
    // that thread's open returns, so stalled opens cannot pile past the
    // bound.
    let opening = tokio::task::spawn_blocking(move || -> anyhow::Result<std::fs::File> {
        let _open_permit = open_permit;
        #[cfg(test)]
        open_hold.pass_blocking();
        let file = cache.open(&repository, &name)?;
        let len = file.metadata()?.len();
        anyhow::ensure!(
            len == bytes,
            "the cache file holds {len} bytes, and its pull recorded {bytes}"
        );
        Ok(file)
    });
    let opened = tokio::select! {
        opened = tokio::time::timeout_at(until, opening) => opened,
        _ = closing.changed() => {
            let refusal = refused(Refusal::NotLive, "its credential closed during the open".to_owned());
            refuse(tx, writer, refusal).await;
            return;
        }
    };
    let Ok(opened) = opened else {
        let refusal = refused(
            Refusal::StoreUnavailable,
            "the cache file did not open within the setup ask's bound".to_owned(),
        );
        refuse(tx, writer, refusal).await;
        return;
    };
    let file = match opened {
        Ok(Ok(file)) => Arc::new(file),
        Ok(Err(e)) => {
            let refusal = refused(Refusal::CacheFault, format!("{e:#}"));
            refuse(tx, writer, refusal).await;
            return;
        }
        Err(e) => {
            let refusal = refused(Refusal::CacheFault, format!("the open did not finish: {e}"));
            refuse(tx, writer, refusal).await;
            return;
        }
    };
    if closed(&mut closing) {
        refuse(
            tx,
            writer,
            refused(Refusal::NotLive, "its credential closed".to_owned()),
        )
        .await;
        return;
    }
    // **The `serving` line by the setup's one deadline** (Spec 8.3, #258's
    // review): it rides the transfer and the writer writes it, the frame
    // channel closed, within `until`, and the bytes behind it within the
    // silence bound each.
    let mut head = match serde_json::to_string(&ToClient::Serving {
        blob: servable.blob.clone(),
        bytes: servable.bytes,
        offset,
    }) {
        Ok(head) => head,
        Err(e) => {
            // The console's own failure, never the box's: `malformed`
            // would name the box's frame.
            let refusal = refused(
                Refusal::StoreUnavailable,
                format!("the serving line could not be written: {e}"),
            );
            refuse(tx, writer, refusal).await;
            return;
        }
    };
    head.push('\n');
    let (done_tx, done_rx) = oneshot::channel();
    #[cfg(test)]
    inner.transfers_served.fetch_add(1, Ordering::Relaxed);
    let _ = raw.send(Transfer {
        head: head.into_bytes(),
        head_by: until,
        #[cfg(test)]
        head_hold: Some(inner.serving_hold.clone()),
        file,
        offset,
        len: servable.bytes - offset,
        reads: inner.reads.clone(),
        first_read: Some(first_read),
        #[cfg(test)]
        read_hold: Some(inner.read_hold.clone()),
        #[cfg(test)]
        permit_wait: None,
        done: done_tx,
        _permit: permit,
        #[cfg(test)]
        cut_at: match inner.cut_next_transfer.swap(0, Ordering::Relaxed) {
            0 => None,
            cut => Some(cut),
        },
    });
    drop(tx);
    // **The writer is waited for whole**, not for `drain_writer`'s five
    // seconds: each of its writes is bounded by the silence bound, so a box
    // that stops reading ends the transfer, and one that reads is served to
    // the last byte. **A halt ends it at once** (Spec 8.3): the writer is
    // aborted at the listener's halting, and its permit goes with the claim
    // this function's caller holds. **So does its credential's close**: a
    // revoke, rotate or retire signals the claim as it closes a live
    // connection, since a pull can run for hours.
    let mut writer = writer;
    let mut halting = inner.halting.subscribe();
    let ended = if *halting.borrow_and_update() {
        Some("the listener's halt")
    } else if *closing.borrow_and_update() {
        Some("its credential's close")
    } else {
        tokio::select! {
            _ = &mut writer.0 => None,
            _ = halting.changed() => Some("the listener's halt"),
            _ = closing.changed() => Some("its credential's close"),
        }
    };
    if let Some(by) = ended {
        writer.0.abort();
        let _ = (&mut writer.0).await;
        tracing::warn!(
            "link from {peer}: {} setup pull of {} served from offset {offset}: ended by {by}",
            agent.agent_id,
            servable.blob
        );
        return;
    }
    let end = done_rx.await.unwrap_or(TransferEnd {
        sent: 0,
        ended: Ended::PeerGone("the serving line was not written".to_owned()),
    });
    let line = format!(
        "link from {peer}: {} setup pull of {} served from offset {offset}: {} of {} bytes sent, {}",
        agent.agent_id,
        servable.blob,
        end.sent,
        servable.bytes - offset,
        end.ended
    );
    if end.ended == Ended::Complete {
        tracing::info!("{line}");
    } else {
        tracing::warn!("{line}");
    }
    #[cfg(test)]
    inner.claim_hold.pass().await;
}

/// **Which door a connection came by** (Spec 8): the management door
/// serves the admin plane and the pairing, the data door the gate plane
/// alone, and one door both planes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Door {
    Management,
    Data,
    Both,
}

impl Door {
    fn admits(self, plane: Plane) -> bool {
        match self {
            Door::Both => true,
            Door::Management => plane == Plane::Admin,
            Door::Data => plane == Plane::Gate,
        }
    }

    fn pairs(self) -> bool {
        self != Door::Data
    }
}

/// **One door's accept loop** (Spec 8): each accepted connection carries
/// its door, and the loop ends with its listener.
fn spawn_accept(inner: &Arc<Inner>, tcp: TcpListener, door: Door) -> tokio::task::JoinHandle<()> {
    let weak = Arc::downgrade(inner);
    tokio::spawn(async move {
        loop {
            let (stream, accepted) = match tcp.accept().await {
                // **The accept's instant is taken here**, not where the
                // connection's task starts (Spec 8, 8.3): both deadlines
                // run from it.
                Ok((stream, peer)) => (
                    stream,
                    Accepted {
                        peer,
                        door,
                        at: tokio::time::Instant::now(),
                        dialed: std::time::Instant::now(),
                    },
                ),
                Err(e) => {
                    tracing::error!("link accept failed: {e}");
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue;
                }
            };
            let Some(inner) = weak.upgrade() else { return };
            let mut set = inner.connections.lock().unwrap();
            if inner.closed.load(Ordering::Acquire) {
                tracing::info!(
                    "link from {}: the listener is closing, refused",
                    accepted.peer
                );
                drop(stream);
                continue;
            }
            while set.try_join_next().is_some() {}
            set.spawn(serve_connection(inner.clone(), stream, accepted));
        }
    })
}

/// **A connection as the accept loop took it**: its peer and the instants
/// of its accept, from which its deadlines run.
struct Accepted {
    peer: SocketAddr,
    door: Door,
    at: tokio::time::Instant,
    dialed: std::time::Instant,
}

async fn serve_connection(inner: Arc<Inner>, stream: TcpStream, accepted: Accepted) {
    let Accepted {
        peer,
        door,
        at: accepted,
        dialed,
    } = accepted;
    #[cfg(test)]
    {
        let late = inner.start_late_ms.swap(0, Ordering::Relaxed);
        if late > 0 {
            tokio::time::sleep(Duration::from_millis(late)).await;
        }
    }
    let handshake_by = accepted + Duration::from_secs(HANDSHAKE_SECS);
    // **A setup ask's one deadline is made at the accept** (Spec 8.3): the
    // box writes its frame once its handshake completes, so the handshake
    // and the register's lookup spend the box's own bound and sit inside
    // the deadline.
    let bound = setup_bound(&inner);
    let answer_by = accepted + bound;
    // **A hello's admission's deadline is made at the accept too** (Spec 8,
    // #151): the connector's `HELLO_SECS` runs from its dial.
    let hello_within = hello_bound(&inner);
    let hello_by = accepted + hello_within;
    let mut halting = inner.halting.subscribe();
    if *halting.borrow() {
        return;
    }
    // **The ClientHello chooses the configuration** (Spec 8.2): one that
    // offers the pairing protocol meets the pairing's, and every other the
    // mutual-TLS configuration as built, so section 8's refusal of a
    // credential that is not live binds every plane connection exactly as
    // it stands.
    let hello = tokio::select! {
        h = tokio::time::timeout_at(handshake_by, LazyConfigAcceptor::new(rustls::server::Acceptor::default(), stream)) => h,
        _ = halting.changed() => {
            tracing::info!("link from {peer}: the listener is halting, the handshake is dropped");
            return;
        }
    };
    let start = match hello {
        Ok(Ok(start)) => start,
        Ok(Err(e)) => {
            tracing::warn!("link handshake from {peer} failed, refused in the clear: {e}");
            return;
        }
        Err(_) => {
            tracing::warn!("link handshake from {peer} did not complete, refused");
            return;
        }
    };
    let pairs = start
        .client_hello()
        .alpn()
        .is_some_and(|mut offered| offered.any(|p| p == PAIR_PROTOCOL));
    // **The data door never serves the pairing protocol** (Spec 8): there a
    // ClientHello offering it meets the mutual-TLS configuration as every
    // other does, and with no client certificate its handshake fails.
    if pairs && door.pairs() {
        crate::link::pairing::serve(
            start,
            crate::link::pairing::Context {
                waiting: &inner.waiting,
                config: inner.pairing_tls.clone(),
                peer: peer.ip().to_canonical(),
                dialed,
                handshake_by,
                cadence: inner.cadence,
                write_bound: inner.silence,
                halting,
            },
        )
        .await;
        return;
    }
    // **The handshake is the only door**: a peer that does not complete
    // mutual TLS with a certificate this authority signed is dropped here,
    // and nothing it wrote was read as a frame.
    let handshake = tokio::select! {
        h = tokio::time::timeout_at(handshake_by, start.into_stream(inner.tls.clone())) => h,
        _ = halting.changed() => {
            tracing::info!("link from {peer}: the listener is halting, the handshake is dropped");
            return;
        }
    };
    let tls = match handshake {
        Ok(Ok(tls)) => tls,
        Ok(Err(e)) => {
            tracing::warn!("link handshake from {peer} failed, refused in the clear: {e}");
            return;
        }
        Err(_) => {
            tracing::warn!("link handshake from {peer} did not complete, refused");
            return;
        }
    };
    let Some(fp) = tls
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certs| certs.first())
        .map(|c| fingerprint(c.as_ref()))
    else {
        tracing::warn!("link from {peer} completed the handshake with no client certificate");
        return;
    };

    let (read_half, mut write_half) = tokio::io::split(tls);
    let (tx, mut rx) = mpsc::channel::<ToClient>(64);
    // **A pull's file, behind the frames** (Spec 8.3): the slot is filled
    // before the last sender is dropped, so the writer finds it once the
    // channel has closed, and a connection that serves no pull leaves it
    // empty and waits on nothing.
    let (raw_tx, mut raw_rx) = oneshot::channel::<Transfer>();
    let (close_tx, mut close_rx) = watch::channel(false);
    let silent = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let regrant = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let heard = Arc::new(Mutex::new(std::time::Instant::now()));
    // **A write that cannot complete within the silence bound is the peer
    // gone silent**, whatever fills the channel: persons' asks hold few
    // slots and send through permits that never wait, so a peer that
    // heartbeats and never reads is found here, at the socket, and the
    // connection closes as silent.
    let (write_bound, writer_close, writer_silent) =
        (inner.silence, close_tx.clone(), silent.clone());
    #[cfg(not(test))]
    let transfer_bound = write_bound;
    #[cfg(test)]
    let transfer_bound = match inner.transfer_bound_ms.load(Ordering::Relaxed) {
        0 => write_bound,
        ms => Duration::from_millis(ms),
    };
    let writer = Writer(tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            let Ok(mut line) = serde_json::to_string(&frame) else {
                continue;
            };
            line.push('\n');
            match tokio::time::timeout(write_bound, write_half.write_all(line.as_bytes())).await {
                Ok(Ok(())) => {}
                Ok(Err(_)) => return,
                Err(_) => {
                    tracing::warn!(
                        "link from {peer}: a write did not complete within {write_bound:?}, the peer stopped reading"
                    );
                    writer_silent.store(true, Ordering::Relaxed);
                    let _ = writer_close.send(true);
                    return;
                }
            }
        }
        if let Ok(transfer) = raw_rx.try_recv() {
            write_transfer(&mut write_half, transfer, transfer_bound).await;
        }
        let _ = tokio::time::timeout(write_bound, write_half.shutdown()).await;
    }));
    let mut reader = LineReader::new(read_half);

    // **The lookup comes before the roster** (Spec 8): the fingerprint is
    // looked up in the register and a credential that is absent or
    // revoked is refused here, before any byte of the hello is read. The
    // connection's purpose is known only at its first frame, so the lookup
    // has the setup ask's deadline whatever the purpose, and a register that
    // fails or is not read by then is refused `store_unavailable`, which
    // names nothing of the register and which a connector retries on its
    // normal backoff.
    let looked_up = tokio::time::timeout_at(answer_by, async {
        #[cfg(test)]
        if inner.fail_next_lookup.swap(false, Ordering::Relaxed) {
            anyhow::bail!("the test's lever failed the lookup");
        }
        inner.store.agent_by_fingerprint(&fp).await
    })
    .await;
    let (agent, plane) = match looked_up {
        Ok(Ok(Some((agent, plane)))) if agent.credential(plane).state == CredentialState::Live => {
            (agent, plane)
        }
        Ok(Ok(Some((agent, plane)))) => {
            tracing::warn!(
                "link from {peer}: credential {} of {} ({plane}) is revoked, refused before its roster",
                &fp[..12],
                agent.agent_id
            );
            refuse(tx, writer, Refusal::NotLive).await;
            return;
        }
        Ok(Ok(None)) => {
            tracing::warn!(
                "link from {peer}: credential {} is not in the register, refused before its roster",
                &fp[..12]
            );
            refuse(tx, writer, Refusal::NotLive).await;
            return;
        }
        Ok(Err(e)) => {
            tracing::error!("link from {peer}: the register could not be read: {e:#}");
            refuse(tx, writer, Refusal::StoreUnavailable).await;
            return;
        }
        Err(_) => {
            tracing::error!(
                "link from {peer}: the register was not read within {bound:?} of the accept"
            );
            refuse(tx, writer, Refusal::StoreUnavailable).await;
            return;
        }
    };

    // **Each door admits its own plane** (Spec 8): a live credential at the
    // other plane's door is the connector's defect, its config naming the
    // wrong address, and is refused before its first frame is read.
    if !door.admits(plane) {
        tracing::error!(
            "link from {peer}: credential {} of {} ({plane}) came by the {door:?} door, which serves the other plane; refused wrong_door, the connector's config names the other door",
            &fp[..12],
            agent.agent_id
        );
        refuse(tx, writer, Refusal::WrongDoor).await;
        return;
    }
    // The hello has the handshake's bound, not the silence bound: a peer
    // that authenticated and then says nothing is not a connector yet.
    let hello = tokio::select! {
        h = tokio::time::timeout(Duration::from_secs(HANDSHAKE_SECS), reader.next()) => h,
        _ = halting.changed() => {
            tracing::info!("link from {peer}: the listener is halting before the hello, dropped");
            drop(tx);
            drain_writer(writer).await;
            return;
        }
    };
    let (name, said_plane, tail, ceiling, door, capabilities, no_transfer, uid) = match hello {
        Ok(Line::Frame(line)) => match serde_json::from_str::<FromClient>(&line) {
            Ok(FromClient::Hello {
                agent,
                plane,
                tail,
                ceiling,
                door,
                capabilities,
                no_transfer,
                uid,
            }) => (
                agent,
                plane,
                tail,
                ceiling,
                door,
                capabilities,
                no_transfer,
                uid,
            ),
            Ok(FromClient::Setup {
                agent: name,
                plane: said_plane,
                ask,
            }) => {
                let asked = SetupAsked {
                    name,
                    plane: said_plane,
                    ask,
                };
                serve_setup(
                    &inner, &agent, plane, &fp, peer, asked, answer_by, tx, writer, raw_tx,
                )
                .await;
                return;
            }
            _ => {
                tracing::warn!("link from {peer}: the first frame was not a hello, refused");
                refuse(tx, writer, Refusal::Malformed).await;
                return;
            }
        },
        Ok(Line::Malformed(why)) => {
            tracing::warn!("link from {peer}: {why} before the hello, refused");
            refuse(tx, writer, Refusal::Malformed).await;
            return;
        }
        _ => {
            drop(tx);
            drain_writer(writer).await;
            return;
        }
    };

    // **Identity is the certificate's binding** (Spec 8): the roster is a
    // check and never a source, and a hello naming another agent or plane
    // is refused as a mismatch and logged against the row.
    if name != agent.name || said_plane != plane {
        tracing::warn!(
            "link from {peer}: hello named {name} ({said_plane}) on a credential bound to {} ({plane}) of {}, refused as a mismatch",
            agent.name,
            agent.agent_id
        );
        refuse(tx, writer, Refusal::RosterMismatch).await;
        return;
    }
    // **The replay boundary is fixed from the hello where the trace door
    // is open** (Spec 7.2): an open door's hello carries the boundary
    // admin-con took at the opening, and **a closed door's carries none**,
    // its replay ended at once, `caught_up` taken as sent, so the server
    // admits it and serves verbs per the ceiling with their answers landing
    // at receipt. An admin hello whose door and boundary disagree, or that
    // names no door, is refused; a gate hello carries no door.
    let (mut boundary, door) = match (plane, door, tail) {
        (Plane::Admin, Some(true), Some(tail)) => (Some(tail), Some(true)),
        (Plane::Admin, Some(false), None) => (None, Some(false)),
        (Plane::Admin, door, tail) => {
            tracing::warn!(
                "link from {peer}: admin-con of {} said hello with door {door:?} and {} boundary, refused",
                agent.agent_id,
                if tail.is_some() { "a" } else { "no" }
            );
            refuse(tx, writer, Refusal::Malformed).await;
            return;
        }
        (Plane::Gate, None, _) => (None, None),
        (Plane::Gate, Some(_), _) => {
            tracing::warn!(
                "link from {peer}: gate-con of {} said hello with a trace door, refused",
                agent.agent_id
            );
            refuse(tx, writer, Refusal::Malformed).await;
            return;
        }
    };
    // **The ceiling is the admin plane's and is declared in its hello**
    // (Spec 8): an admin hello without one, a gate hello with one, or a
    // ceiling past its bound is refused as malformed.
    let ceiling: Option<Arc<BTreeSet<String>>> = match (plane, ceiling) {
        (Plane::Admin, Some(verbs))
            if verbs.len() <= CEILING_BOUND && verbs.iter().all(|v| v.len() <= VERB_NAME_BOUND) =>
        {
            Some(Arc::new(verbs.into_iter().collect()))
        }
        (Plane::Gate, None) => None,
        (plane, _) => {
            tracing::warn!(
                "link from {peer}: {} ({plane}) said hello with a ceiling the plane does not carry or past its bound, refused",
                agent.agent_id
            );
            refuse(tx, writer, Refusal::Malformed).await;
            return;
        }
    };
    let ceiling_copy: Option<Vec<String>> = ceiling.as_deref().map(|c| c.iter().cloned().collect());
    // **The close's `show` is asked only of an admin-con that states it can
    // take one** (Spec 7.2, 8), and whose ceiling grants `show`. One built
    // before the capability may take a close's `show` met during an
    // opening as that opening's hold and wait on its landing for the
    // connection's life (Codex on #113), so its closes land the door's
    // state alone, as before the close's `show` existed.
    let close_shows = ceiling.as_deref().is_some_and(|c| c.contains("show"))
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::CLOSE_SHOW));
    // **The trace rides the feed where admin-con states `feed`** (Spec
    // 7.11, 8): its door opens with no boundary and no replay, and only it
    // sends the feed's frames or is sent `feed_next`.
    let feeds = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::FEED));
    // **A hello stating `feed` says its door closed, with no boundary**
    // (Spec 7.11, 8): the trace opens by the feed alone, never by a
    // boundary's replay.
    if feeds && door != Some(false) {
        tracing::warn!(
            "link from {peer}: admin-con of {} stated feed with its door open, refused",
            agent.agent_id
        );
        refuse(tx, writer, Refusal::Malformed).await;
        return;
    }
    // A feed line's parts as they arrive.
    let mut feed_parts = crate::link::feed_parts::Parts::default();
    // **The loop's frames go only to an admin-con that states `loop`**
    // (Spec 7.4, 8).
    let loops = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::LOOP));
    // **gate-con's enrollment frames go only to an admin-con that states
    // `gate`** (Spec 7.4, 8).
    let gates = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::GATE));
    // **The prompt's frames go only to an admin-con that states `prompt`**
    // (Spec 7.5, 8).
    let prompts = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::PROMPT));
    // **The model's check goes only to an admin-con that states `check`**
    // (Spec 7.6, 8).
    let checks = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::CHECK));
    // **The state's seed goes only to an admin-con that states `seed`**
    // (Spec 7.5, 8).
    let seeds = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::SEED));
    // **The move goes only to an admin-con that states `move`** (Spec 7.9,
    // 8).
    let moves = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::MOVE));
    // **A held turn's answer goes only to an admin-con that states `hold`**
    // (the contract's section 8.17).
    let holds = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::HOLD));
    // **A channel's conversation goes only to an admin-con that states
    // `conversation`, and a loop by name only to one that states `named`**
    // (Spec 7.12).
    let conversations = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::CONVERSATION));
    let named = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::NAMED));
    // **A replay goes only to an admin-con that states `replay`** (Spec
    // 7.16).
    let replays = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::REPLAY));
    let plays_on = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::PLAY_ON));
    let keeps_points = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::KEEP));
    let names = plane == Plane::Gate
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::LINE_NAMES));
    // **A transfer is asked only of an admin-con that states it takes one**
    // (Spec 8.3), and the reason it gives where it does not is kept only as
    // one of its known words.
    let takes_transfer = plane == Plane::Admin
        && capabilities
            .as_deref()
            .is_some_and(|c| c.iter().any(|name| name == capability::TRANSFER));
    let no_transfer = no_transfer.filter(|word| {
        !takes_transfer && plane == Plane::Admin && no_transfer::ALL.contains(&word.as_str())
    });

    let incarnation = (inner.epoch << 32) | inner.next_incarnation.fetch_add(1, Ordering::Relaxed);
    let pending = Arc::new(Mutex::new(HashMap::new()));
    let asks: Asks = Arc::new(Mutex::new(HashMap::new()));
    let crossings = Crossings::default();
    let key = (agent.agent_id.clone(), plane);
    // **The admission is a committing write bounded by the hello's deadline**
    // (Spec 8, #151): never polled past it, so a commit not sent by then is
    // never sent. Whether the install ran says whether an entry is left to
    // take out past it.
    let installed = std::sync::atomic::AtomicBool::new(false);
    #[cfg(test)]
    hold::bound(Point::Admit, hello_by);
    let admitted = deadline::before(
        inner.store.admit(
            &agent.agent_id,
            plane,
            &fp,
            incarnation,
            &peer.to_string(),
            ceiling_copy.as_deref(),
            door,
            // The monitor halts the listener on the failed ping; this
            // admission is refused.
            async || match inner.prove_lock().await {
                Ok(()) => Ok(()),
                Err(why) => {
                    tracing::error!(
                        "link from {peer}: admission refused, the listener's lock could not be proven ({why})"
                    );
                    Err(Refusal::StoreUnavailable)
                }
            },
            || {
                // **One live connection per credential** (Spec 8), decided
                // under the row's lock: a second connection is refused rather
                // than replacing the first.
                let mut live = inner.live.lock().unwrap();
                if live.contains_key(&key) || inner.setups.lock().unwrap().contains_key(&key) {
                    return Err(Refusal::AlreadyConnected);
                }
                live.insert(
                    key.clone(),
                    LiveConnection {
                        fingerprint: fp.clone(),
                        incarnation,
                        tx: tx.clone(),
                        pending: pending.clone(),
                        close: close_tx.clone(),

                        silent: silent.clone(),
                        regrant: regrant.clone(),
                        ready: false,
                        ceiling: ceiling.clone(),
                        close_shows,
                        loops,
                        gates,
                        prompts,
                        checks,
                        seeds,
                        moves,
                        holds,
                        conversations,
                        named,
                        replays,
                        plays_on,
                        keeps_points,
                        names,
                        crossings: crossings.clone(),
                        feeds,
                        takes_transfer,
                        no_transfer: no_transfer.clone(),
                        uid: uid.filter(|_| plane == Plane::Gate),
                        torn: false,
                        asks: asks.clone(),
                        claims: Arc::new(Mutex::new(HashMap::new())),
                        person_slots: Arc::new(tokio::sync::Semaphore::new(PERSON_SLOTS)),
                        heard: heard.clone(),
                    },
                );
                installed.store(true, Ordering::Relaxed);
                Ok(())
            },
        ),
        hello_by,
    )
    .await;
    let admitted = match admitted {
        Ok(admitted) => admitted,
        Err(Passed) => {
            tracing::error!(
                "link from {peer}: {} ({plane}) admission not committed within {hello_within:?} of the accept, refused",
                agent.agent_id
            );
            // **Past the deadline the entry comes out at once** (the module
            // header's exception): the store did not answer within the
            // bound, so the refusal does not wait on the row's lock. A
            // commit sent before the deadline may land after it, leaving
            // the row connected under this incarnation with no socket, so
            // the incarnation-bound teardown is deferred to the
            // reconciliation, as the admission's error arm defers it.
            if installed.load(Ordering::Relaxed) {
                if inner.remove_if_mine(&key, incarnation) {
                    tracing::error!(
                        "{} ({plane}): the admission's entry removed without the row's lock, its deadline passed",
                        agent.agent_id
                    );
                }
                inner.defer_teardown(agent.agent_id.clone(), plane, incarnation);
            }
            refuse(tx, writer, Refusal::StoreUnavailable).await;
            return;
        }
    };
    match admitted {
        Ok(Ok(())) => {}
        Ok(Err(refusal)) => {
            tracing::warn!(
                "link from {peer}: {} ({plane}) refused at admission: {refusal}",
                agent.agent_id
            );
            refuse(tx, writer, refusal).await;
            return;
        }
        Err(e) => {
            tracing::error!("link from {peer}: admission could not be written: {e:#}");
            // **A failed admission is refused as one past its deadline is**
            // (Spec 8): the install may have run before the write failed, and
            // its entry comes out at once, without the row's lock, since the
            // store has just failed to answer and the lock could hold the
            // refusal past the connector's bound. Never admitted, so no
            // contact was had to lose. The commit may have landed before its
            // answer was lost, leaving the row connected under this
            // incarnation with no socket: an incarnation-bound teardown is
            // deferred to the reconciliation, which writes disconnected where
            // the row names this incarnation and drops the entry where it
            // does not.
            if installed.load(Ordering::Relaxed) && inner.remove_if_mine(&key, incarnation) {
                tracing::error!(
                    "{} ({plane}): the admission's entry removed without the row's lock, its write failed",
                    agent.agent_id
                );
            }
            inner.defer_teardown(agent.agent_id.clone(), plane, incarnation);
            refuse(tx, writer, Refusal::StoreUnavailable).await;
            return;
        }
    }
    tracing::info!(
        "link from {peer}: {} ({plane}) admitted as incarnation {incarnation}",
        agent.agent_id
    );
    inner.alerts.restored(&agent.agent_id, plane.as_str());
    // **An empty ceiling from a speaking service is read again** (Spec
    // 7.2): a hello that stated any capability came from the service's
    // invoker, so the agent is laid and its rules were read too early, since
    // no role grants nothing. An admin-con with no agent laid states none
    // and is left alone. A ceiling that is not empty ends the retry.
    if plane == Plane::Admin
        && let Some(declared) = &ceiling
    {
        if declared.is_empty() && (loops || gates || prompts || checks || seeds || moves) {
            tokio::spawn(read_grants_again_later(
                inner.clone(),
                agent.agent_id.clone(),
                incarnation,
                close_tx.subscribe(),
            ));
        } else if !declared.is_empty() {
            inner.regrants.lock().unwrap().remove(&agent.agent_id);
        }
    }

    // Whether this is the redial after the server's own close.
    let own_close = {
        let closed = inner.own_closes.lock().unwrap().remove(&key);
        closed.is_some_and(|at| at.elapsed() <= OWN_CLOSE_REDIAL)
    };

    // The hello is answered, then on the admin plane `show` is asked
    // before the connection's first event is read (Spec 7.2, 2.12).
    let acknowledged = inner.acknowledged(&agent.agent_id);
    // Why the connection ended, for the window's mark.
    let mut reason = match plane {
        Plane::Admin => "dropped by admin-con",
        Plane::Gate => "dropped by gate-con",
    };
    'serve: {
        if let Err(why) = enqueue(
            &tx,
            ToClient::HelloAnswer {
                cadence_secs: inner.silence.as_secs() / 4,
                silence_secs: inner.silence.as_secs(),
                acknowledged,
            },
            inner.silence,
            &mut close_rx,
        )
        .await
        {
            reason = why;
            break 'serve;
        }
        // **The feed's next line, at each opening of the plane** (Spec
        // 7.11): the instance the catch last caught and the line after the
        // highest it holds.
        if feeds {
            match inner.feed_next(&agent.agent_id).await {
                Ok(Some(next)) => {
                    if let Err(why) = enqueue(&tx, next, inner.silence, &mut close_rx).await {
                        reason = why;
                        break 'serve;
                    }
                }
                Ok(None) => {}
                Err(why) => {
                    send(&tx, catalog_unread()).await;
                    reason = why;
                    break 'serve;
                }
            }
        }
        // **The admission's `show` is the connection's initialisation.**
        // Until it answers with a usable observation the row's tuple and
        // load state are from before the reconnect; an admin-con that
        // errors, answers without a state, or only heartbeats would leave
        // the connection admitted on stale word. So the ask's id and a
        // deadline at the silence bound are held, and a connection whose
        // show has not landed by then, or answers with anything else, is
        // closed with a typed refusal so the reconnect asks again.
        let mut admission_show: Option<(u64, tokio::time::Instant)> = None;
        if plane == Plane::Admin {
            inner.rest.admitted(&agent.agent_id, incarnation);
            inner.windows.ensure(agent.agent_id.as_str());
            if inner.windows.has_events(agent.agent_id.as_str()) {
                inner
                    .windows
                    .mark(agent.agent_id.as_str(), crate::traceview::RECONNECTED);
            }
            // **Only where the ceiling grants `show`** (Spec 7.2, 8): where
            // it does not, nothing is asked, admission completes at
            // `caught_up`, and the row's state stands on live events.
            if ceiling.as_deref().is_some_and(|c| c.contains("show")) {
                match ask_show(&inner, &agent.agent_id, &tx, &asks, &mut close_rx).await {
                    Ok(id) => {
                        admission_show = Some((id, tokio::time::Instant::now() + inner.silence))
                    }
                    Err(why) => {
                        reason = why;
                        break 'serve;
                    }
                }
            }
        }
        // The hello's answer and, on the admin plane, the admission's show
        // are in the channel ahead of anything an ask could add: the
        // connection is ready for asks from here and not before, since a
        // verb ask entering the channel ahead of the show would hold the
        // show behind a slow verb and close the connection as incomplete.
        if let Some(conn) = inner.live.lock().unwrap().get_mut(&key)
            && conn.incarnation == incarnation
        {
            conn.ready = true;
        }

        // Whether admin-con's replay has reached the boundary (Spec 7.2): the
        // frame that decides what is replayed and what is live. **A closed
        // door's hello has no replay**, so it is taken as sent.
        let mut caught_up = door == Some(false);
        // **The `show` asked at the door's last close** (Spec 2.12, 7.2),
        // while its answer or a re-ask is owed. Any door frame ends it.
        let mut close_show: Option<CloseShow> = None;
        // When the read's silence window began. A re-ask resumes the read
        // without starting the window again, so a re-ask never stretches
        // the silence bound.
        let mut quiet_since = tokio::time::Instant::now();
        let mut resumed = false;
        loop {
            if !resumed {
                quiet_since = tokio::time::Instant::now();
            }
            resumed = false;
            // The read waits to the silence bound, or to the admission
            // show's deadline where that is sooner.
            let quiet = (quiet_since + inner.silence)
                .saturating_duration_since(tokio::time::Instant::now());
            let wait = match admission_show {
                Some((_, deadline)) => deadline
                    .saturating_duration_since(tokio::time::Instant::now())
                    .min(quiet),
                None => quiet,
            };
            let line = tokio::select! {
                l = tokio::time::timeout(wait, reader.next()) => l,
                // **A close's re-ask** (Spec 7.2): its `show` answered
                // `in_transition`, the door is still closed, and the gap
                // has passed. The read is cancel-safe, so the arm drops
                // nothing.
                _ = reask_at(close_show.as_ref().and_then(|c| c.due)) => {
                    let reasks = close_show.as_ref().map_or(0, |c| c.reasks) + 1;
                    match ask_show(&inner, &agent.agent_id, &tx, &asks, &mut close_rx).await {
                        Ok(id) => close_show = Some(CloseShow { id, reasks, due: None }),
                        Err(why) => {
                            reason = why;
                            break;
                        }
                    }
                    resumed = true;
                    continue;
                }
                _ = close_rx.changed() => {
                    if *close_rx.borrow() {
                        tracing::info!(
                            "link from {peer}: {} ({plane}) closed by revocation, rotation or halt",
                            agent.agent_id
                        );
                        reason = if silent.load(Ordering::Relaxed) {

                            "silent for the bound: the peer stopped reading"

                        } else {

                            "closed by revocation, rotation or halt"

                        };
                        break;
                    }
                    continue;
                }
            };
            let line = match line {
                Ok(Line::Frame(line)) => {
                    *heard.lock().unwrap() = std::time::Instant::now();
                    line
                }
                Ok(Line::Closed) => break,
                Ok(Line::Malformed(why)) => {
                    tracing::warn!(
                        "link from {peer}: {} ({plane}) sent {why}, refused",
                        agent.agent_id
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::Malformed,
                        },
                    )
                    .await;
                    reason = "refused as malformed";
                    break;
                }
                Err(_)
                    if admission_show
                        .is_some_and(|(_, deadline)| tokio::time::Instant::now() >= deadline) =>
                {
                    tracing::warn!(
                        "link from {peer}: {} (admin) did not answer the admission's show within {:?}, closed so the reconnect asks again",
                        agent.agent_id,
                        inner.silence
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::AdmissionIncomplete,
                        },
                    )
                    .await;
                    reason = "the admission's show did not answer";
                    break;
                }
                Err(_) => {
                    tracing::info!(
                        "link from {peer}: {} ({plane}) silent for {:?}, closed",
                        agent.agent_id,
                        inner.silence
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::Silence,
                        },
                    )
                    .await;
                    reason = "silent for the bound";
                    break;
                }
            };
            let frame: FromClient = match serde_json::from_str(&line) {
                Ok(f) => f,
                Err(e) => {
                    tracing::warn!("link from {peer}: a frame did not parse, closed: {e}");
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::Malformed,
                        },
                    )
                    .await;
                    reason = "refused as malformed";
                    break;
                }
            };
            match (plane, frame) {
                (_, FromClient::Heartbeat) => {}
                (Plane::Admin, FromClient::CaughtUp) => {
                    caught_up = true;
                }
                // **A transfer's progress and its end** (Spec 8.3), taken
                // only where they name the agent's running transfer on this
                // connection; anything else is logged and dropped, never a
                // close, since the transfer is Confirm's and not the link's.
                (Plane::Admin, FromClient::TransferProgress { transfer, files }) => {
                    if !inner.asked_transfers.progress(
                        agent.agent_id.as_str(),
                        incarnation,
                        &transfer,
                        files,
                    ) {
                        tracing::warn!(
                            "link from {peer}: {} sent progress of {transfer}, which runs on no connection of its, dropped",
                            agent.agent_id
                        );
                    }
                }
                (
                    Plane::Admin,
                    FromClient::TransferDone {
                        transfer,
                        outcome,
                        reason,
                        files,
                    },
                ) => {
                    tracing::info!(
                        "link from {peer}: {} transfer {transfer} ended {outcome}, {} paths",
                        agent.agent_id,
                        files.len()
                    );
                    match inner.asked_transfers.take(
                        agent.agent_id.as_str(),
                        incarnation,
                        &transfer,
                    ) {
                        // **Landed before Confirm hears it** (Spec 8.3), in
                        // a task of its own so the connection reads on.
                        Some((waiter, plan)) => {
                            let store = inner.store.clone();
                            tokio::spawn(async move {
                                let end = land_transfer_end(
                                    &store, &transfer, &outcome, reason, files, &plan,
                                )
                                .await;
                                let _ = waiter.send(end);
                            });
                        }
                        None => tracing::warn!(
                            "link from {peer}: {} ended {transfer}, which runs on no connection of its, dropped",
                            agent.agent_id
                        ),
                    }
                }
                // **The feed's frames** (Spec 7.11, 8), from an admin-con
                // that stated `feed` alone: a `feed_ask` answered with the
                // next line, a line's parts joined and checked and the line
                // given to the catch, and an instance, an `idle` and a
                // `gone` checked for their shape and given to it.
                (Plane::Admin, FromClient::FeedAsk) if feeds => {
                    match inner.feed_next(&agent.agent_id).await {
                        Ok(Some(next)) => send(&tx, next).await,
                        Ok(None) => {}
                        Err(why) => {
                            send(&tx, catalog_unread()).await;
                            reason = why;
                            break;
                        }
                    }
                }
                (
                    Plane::Admin,
                    FromClient::Feed {
                        instance,
                        n,
                        part,
                        parts,
                        conn,
                        bytes,
                    },
                ) if feeds => match feed_parts.take(instance, n, part, parts, conn, &bytes) {
                    Ok(Some(line)) => match inner.catch() {
                        Some(catch) => {
                            match catch
                                .line(&agent.agent_id, &line.instance, line.n, line.bytes)
                                .await
                            {
                                // **A run's `end` with no `unload` landed
                                // before it asks `show`** (Spec 7.11): the
                                // feed's door outlives the run, so no close
                                // of it does. As a close's: the server's own
                                // ask, holding nothing.
                                Ok(outs) => {
                                    let ended = inner.carry_catch(&agent.agent_id, &tx, outs).await
                                        && close_shows;
                                    let asks_show = ended
                                        && match bounded(
                                            inner.reads_unloaded(&agent.agent_id),
                                            inner.silence,
                                            &mut close_rx,
                                        )
                                        .await
                                        {
                                            // The row reads so of the run
                                            // that ended, and a `load` no
                                            // `show` has answered for may
                                            // have begun another.
                                            Bounded::Done(unloaded) => {
                                                !unloaded || inner.rest.load_open(&agent.agent_id)
                                            }
                                            Bounded::TimedOut => true,
                                            // The bound took the close's one
                                            // signal, so it ends the
                                            // connection here.
                                            Bounded::Closed => {
                                                reason = if silent.load(Ordering::Relaxed) {
                                                    "silent for the bound: the peer stopped reading"
                                                } else {
                                                    "closed by revocation, rotation or halt"
                                                };
                                                break;
                                            }
                                        };
                                    if asks_show {
                                        match ask_show(
                                            &inner,
                                            &agent.agent_id,
                                            &tx,
                                            &asks,
                                            &mut close_rx,
                                        )
                                        .await
                                        {
                                            Ok(id) => {
                                                close_show = Some(CloseShow {
                                                    id,
                                                    reasks: 0,
                                                    due: None,
                                                })
                                            }
                                            Err(why) => {
                                                reason = why;
                                                break;
                                            }
                                        }
                                    }
                                }
                                Err(e) => tracing::error!(
                                    "link from {peer}: {} (admin) relayed line {} the catch could not take, not acknowledged: {e:#}",
                                    agent.agent_id,
                                    line.n
                                ),
                            }
                        }
                        None => tracing::debug!(
                            "link from {peer}: {} (admin) relayed line {} of instance {}, which no open catch keeps",
                            agent.agent_id,
                            line.n,
                            line.instance
                        ),
                    },
                    Ok(None) => {}
                    Err(why) => {
                        tracing::warn!(
                            "link from {peer}: {} (admin) sent a feed part that breaks its shape ({why}), refused",
                            agent.agent_id
                        );
                        send(
                            &tx,
                            ToClient::Refusal {
                                reason: Refusal::Malformed,
                            },
                        )
                        .await;
                        reason = "refused as malformed";
                        break;
                    }
                },
                (
                    Plane::Admin,
                    frame @ (FromClient::FeedInstance { .. }
                    | FromClient::FeedIdle { .. }
                    | FromClient::FeedGone { .. }),
                ) if feeds
                    && feed_instance(&frame).is_some_and(crate::link::admin_service::is_id) =>
                {
                    // **Every opening of the trace connection is asked
                    // `trace_full`** (Spec 7.11), in a task of its own so the
                    // read loop, which lands the answer, never waits on it.
                    if let FromClient::FeedInstance { .. } = &frame {
                        let (inner, id) = (inner.clone(), agent.agent_id.clone());
                        tokio::spawn(async move {
                            if let Err(e) = inner.ask_trace_full(&id).await {
                                tracing::warn!(
                                    "{id}: trace_full at the feed's opening was not asked: {e:?}"
                                );
                            }
                        });
                    }
                    if let Some(catch) = inner.catch() {
                        let id = &agent.agent_id;
                        let taken = match frame {
                            FromClient::FeedInstance { instance } => {
                                catch.instance(id, &instance, tx.clone()).await
                            }
                            FromClient::FeedIdle { instance, next, .. } => {
                                catch.idle(id, &instance, next).await
                            }
                            FromClient::FeedGone {
                                instance, oldest, ..
                            } => catch.gone(id, &instance, oldest).await.map(|()| Vec::new()),
                            _ => Ok(Vec::new()),
                        };
                        match taken {
                            // A report carries no line, so no run's end.
                            Ok(outs) => {
                                inner.carry_catch(id, &tx, outs).await;
                            }
                            // **Ended, so admin-con's reconnect opens the
                            // feed again** (Spec 7.11): no line is taken for a
                            // feed the catch could not read.
                            Err(e) => {
                                tracing::error!(
                                    "link from {peer}: {id} (admin) sent a feed report the catch could not take: {e:#}"
                                );
                                send(&tx, catalog_unread()).await;
                                reason = CATALOG_UNREAD;
                                break;
                            }
                        }
                    }
                }
                (
                    _,
                    frame @ (FromClient::FeedAsk
                    | FromClient::Feed { .. }
                    | FromClient::FeedInstance { .. }
                    | FromClient::FeedIdle { .. }
                    | FromClient::FeedGone { .. }),
                ) => {
                    tracing::warn!(
                        "link from {peer}: {} ({plane}) sent {} {}, refused",
                        agent.agent_id,
                        frame_name(&frame),
                        if feeds {
                            "naming an instance that is not 16 hex digits"
                        } else {
                            "on a connection whose hello stated no feed"
                        }
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::Malformed,
                        },
                    )
                    .await;
                    reason = "refused as malformed";
                    break;
                }
                (_, FromClient::Hello { .. }) => {
                    tracing::warn!(
                        "link from {peer}: {} ({plane}) said hello again mid-stream, refused",
                        agent.agent_id
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::Malformed,
                        },
                    )
                    .await;
                    reason = "refused as malformed";
                    break;
                }
                (Plane::Gate, FromClient::Turn { id, close, error }) => {
                    // **A turn's answer is checked once, here at the door,
                    // against the contract and the ask it answers** (Spec
                    // 2.13, 7.1), as a verb's is: an answer to no ask, or
                    // with both a close and a fault or neither, is the
                    // peer's protocol violation, refused as malformed, its
                    // first given no outcome and its asker no answer.
                    // **A refused answer leaves its ask in flight** (Spec
                    // 2.14): the entry goes back, so the teardown's drain
                    // raises the act's unknown like any act left in flight.
                    let asked = asks.lock().unwrap().remove(&id);
                    let checked = match asked {
                        None => Err("it answers no ask"),
                        Some(asked) => match TurnAnswer::of(close, error, &asked.verb) {
                            Ok(answer) => Ok((asked.first, asked.principal, answer)),
                            Err(why) => {
                                asks.lock().unwrap().insert(id, asked);
                                Err(why)
                            }
                        },
                    };
                    let (first, principal, answer) = match checked {
                        Ok(checked) => checked,
                        Err(why) => {
                            tracing::warn!(
                                "link from {peer}: {} (gate) answered ask {id} outside the contract's shape ({why}), refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    // **The outcome when the answer lands**, by the
                    // contract's evidence alone, written whatever closes
                    // the connection, as a verb's.
                    if let Some((first, ok)) = first.clone().zip(answer.audited()) {
                        inner
                            .record_outcome(&agent.agent_id, &first, ok, None, None, false)
                            .await;
                    }
                    // **A failed or unknown outcome is an alert**, raised
                    // without waiting (Spec 2.14).
                    if let Some(raised) = answer.raised() {
                        inner.alerts.raise(failure_of(
                            &agent.agent_id,
                            plane,
                            "turn",
                            first,
                            principal,
                            raised,
                        ));
                    }
                    resolve(&pending, id, answer.into_frame(id));
                }
                (
                    Plane::Admin,
                    FromClient::TraceFull {
                        id,
                        answer,
                        refused,
                        error,
                    },
                ) => {
                    // **A `trace_full`'s answer is checked at the door**
                    // (Spec 7.11): of the ask it names, exactly one of the
                    // three, an answer of the contract's shape, a refusal's
                    // word of its shape naming a ceiling only on
                    // `buffer_refused`. Anything else is the peer's
                    // protocol violation, refused as malformed.
                    let shaped = match (&answer, &refused, &error) {
                        (Some(answer), None, None) => answer.holds(),
                        (None, Some(refused), None) => refused.holds(),
                        (None, None, Some(_)) => true,
                        _ => false,
                    };
                    let asked = asks.lock().unwrap().remove(&id);
                    let checked = match asked {
                        None => Err("it answers no ask"),
                        Some(asked) if asked.verb != TRACE_FULL || !shaped => {
                            let why = if asked.verb != TRACE_FULL {
                                "it answers an ask that is not a trace_full"
                            } else {
                                "it is not one of the three of the contract's shape"
                            };
                            asks.lock().unwrap().insert(id, asked);
                            Err(why)
                        }
                        Some(asked) => Ok(asked),
                    };
                    let asked = match checked {
                        Ok(asked) => asked,
                        Err(why) => {
                            tracing::warn!(
                                "link from {peer}: {} (admin) answered trace_full {id} outside the contract's shape ({why}), refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    let id_of = &agent.agent_id;
                    let first = asked.first.clone().unwrap_or_default();
                    // **Landed on the agent's row** within the silence
                    // bound, as an outcome is: what the service answered,
                    // its refusal, or a fault written not confirmed.
                    let landing = async {
                        match (&answer, &refused) {
                            (Some(answer), _) => {
                                inner.store.trace_answered(id_of, &first, answer).await
                            }
                            (_, Some(refused)) => {
                                inner
                                    .store
                                    .trace_refused(id_of, &first, &refused.word, refused.ceiling)
                                    .await
                            }
                            _ => inner.store.trace_faulted(id_of, &first).await,
                        }
                    };
                    let landed = match crate::deadline::before(
                        landing,
                        tokio::time::Instant::now() + inner.silence,
                    )
                    .await
                    {
                        Ok(Ok(())) => None,
                        Ok(Err(e)) => Some(format!("{e:#}")),
                        Err(_) => Some("not within the bound".to_owned()),
                    };
                    // **An answer that did not land is not confirmed**
                    // (Spec 7.11): the row keeps the last answer, so the ask
                    // is written not confirmed where that can be written, its
                    // outcome failed, its asker told and the fault's alert
                    // raised, never an answer the page does not show. The next
                    // opening or change asks again.
                    let (answer, error) = match (answer, landed) {
                        (Some(_), Some(why)) => {
                            tracing::error!(
                                "{id_of}: trace_full {first}'s answer did not land ({why}): not confirmed"
                            );
                            match crate::deadline::before(
                                inner.store.trace_unconfirmed(id_of, &first),
                                tokio::time::Instant::now() + inner.silence,
                            )
                            .await
                            {
                                Ok(Ok(_)) => {}
                                Ok(Err(e)) => tracing::error!(
                                    "{id_of}: trace_full {first} not confirmed, and that was not written: {e:#}"
                                ),
                                Err(_) => tracing::error!(
                                    "{id_of}: trace_full {first} not confirmed, and that was not written within the bound"
                                ),
                            }
                            (
                                None,
                                Some(VerbFault {
                                    kind: VerbFault::UNKNOWN.into(),
                                    message: format!(
                                        "the service answered, and its answer could not be kept: {why}"
                                    ),
                                }),
                            )
                        }
                        (answer, Some(why)) => {
                            tracing::error!(
                                "{id_of}: trace_full {first}'s answer did not land: {why}"
                            );
                            (answer, error)
                        }
                        (answer, None) => (answer, error),
                    };
                    if let Some(first) = &asked.first {
                        inner
                            .record_outcome(id_of, first, answer.is_some(), None, None, false)
                            .await;
                    }
                    // **A refusal or a fault is an alert** (Spec 2.14): the
                    // operator's setting may not stand.
                    let raised = match (&refused, &error) {
                        (Some(refused), _) => Some(Raised {
                            kind: AlertKind::Refused,
                            summary: format!(
                                "trace_full: the agent's service refused the trace's settings, {}",
                                refused.word
                            ),
                            detail: refused
                                .ceiling
                                .map(|c| format!("the ceiling it names is {c}"))
                                .unwrap_or_default(),
                            reason: serde_json::json!({ "refused": refused }),
                            options: Vec::new(),
                            outcome: "refused",
                        }),
                        (_, Some(fault)) => Some(Raised {
                            kind: AlertKind::Unknown,
                            summary: "trace_full: the trace's settings were not confirmed"
                                .to_owned(),
                            detail: fault.message.clone(),
                            reason: serde_json::json!({ "fault": fault.kind }),
                            options: Vec::new(),
                            outcome: "unknown",
                        }),
                        _ => None,
                    };
                    if let Some(raised) = raised {
                        let mut failure = failure_of(
                            id_of,
                            plane,
                            TRACE_FULL,
                            asked.first,
                            asked.principal,
                            raised,
                        );
                        // An appliance is paired before its agent is made.
                        failure.once_granted =
                            refused.as_ref().is_some_and(|r| r.word == "agent_unknown");
                        inner.alerts.raise(failure);
                    }
                    resolve(
                        &pending,
                        id,
                        FromClient::TraceFull {
                            id,
                            answer,
                            refused,
                            error,
                        },
                    );
                }
                (
                    Plane::Admin,
                    FromClient::Loop {
                        id,
                        laid,
                        none,
                        loops,
                        outcome,
                        error,
                    },
                ) => {
                    // **A read's answer is checked once, here at the door**
                    // (Spec 7.4), against the contract and the ask it
                    // answers, as a verb's is: an answer to no read, or of
                    // another shape, or whose bytes are not their digest, is
                    // the peer's protocol violation, refused as malformed,
                    // its first left with no outcome and its ask in flight.
                    let asked = asks.lock().unwrap().remove(&id);
                    let checked = match asked {
                        None => Err("it answers no ask"),
                        Some(asked) if asked.verb != "read-loop" => {
                            asks.lock().unwrap().insert(id, asked);
                            Err("it answers an ask that is not a read of the loop")
                        }
                        Some(asked) => {
                            match LoopAnswer::of(
                                laid,
                                none,
                                loops,
                                outcome,
                                error,
                                &agent.name,
                                &asked.expects,
                            ) {
                                Ok(answer) => Ok((asked, answer)),
                                Err(why) => {
                                    asks.lock().unwrap().insert(id, asked);
                                    Err(why)
                                }
                            }
                        }
                    };
                    let (asked, answer) = match checked {
                        Ok(checked) => checked,
                        Err(why) => {
                            tracing::warn!(
                                "link from {peer}: {} (admin) answered read {id} outside the contract's shape ({why}), refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    // **Audited as `show` is** (Spec 7.4): its outcome when
                    // the answer lands, written whatever closes the
                    // connection, as a verb's is. A read lands nothing.
                    if let (Some(first), Some(ok)) = (&asked.first, answer.audited()) {
                        inner
                            .record_outcome(&agent.agent_id, first, ok, None, None, false)
                            .await;
                    }
                    if let Some(raised) = answer.raised() {
                        inner.alerts.raise(failure_of(
                            &agent.agent_id,
                            plane,
                            "read-loop",
                            asked.first,
                            asked.principal,
                            raised,
                        ));
                    }
                    resolve(&pending, id, answer.into_frame(id));
                }
                (
                    Plane::Admin,
                    FromClient::Prompt {
                        id,
                        kept,
                        none,
                        unkept,
                        unknown,
                        outcome,
                        error,
                    },
                ) => {
                    // **A read of the prompt's answer is checked once, here
                    // at the door** (Spec 7.5), as a read of the loop's is:
                    // an answer to no read of the prompt, or of another
                    // shape, or whose bytes are not their digest, is the
                    // peer's protocol violation, refused as malformed, its
                    // first left with no outcome and its ask in flight.
                    let asked = asks.lock().unwrap().remove(&id);
                    let checked = match asked {
                        None => Err("it answers no ask"),
                        Some(asked) if asked.verb != "read-prompt" => {
                            asks.lock().unwrap().insert(id, asked);
                            Err("it answers an ask that is not a read of the prompt")
                        }
                        Some(asked) => match PromptAnswer::of(
                            kept,
                            none,
                            unkept,
                            unknown,
                            outcome,
                            error,
                            &agent.name,
                        ) {
                            Ok(answer) => Ok((asked, answer)),
                            Err(why) => {
                                asks.lock().unwrap().insert(id, asked);
                                Err(why)
                            }
                        },
                    };
                    let (asked, answer) = match checked {
                        Ok(checked) => checked,
                        Err(why) => {
                            tracing::warn!(
                                "link from {peer}: {} (admin) answered read {id} of the prompt outside the contract's shape ({why}), refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    // **Audited as `show` is** (Spec 7.5). A read lands
                    // nothing.
                    if let (Some(first), Some(ok)) = (&asked.first, answer.audited()) {
                        inner
                            .record_outcome(&agent.agent_id, first, ok, None, None, false)
                            .await;
                    }
                    if let Some(raised) = answer.raised() {
                        inner.alerts.raise(failure_of(
                            &agent.agent_id,
                            plane,
                            "read-prompt",
                            asked.first,
                            asked.principal,
                            raised,
                        ));
                    }
                    resolve(&pending, id, answer.into_frame(id));
                }
                (Plane::Admin, FromClient::ReplayHeld { id, n }) => {
                    // **The next part goes once the one before it is held**
                    // (Spec 7.16), through the one write path, so a frame of
                    // any other ask waits behind one part at most.
                    match crossings.held(id, n) {
                        Moved::Part(n, bytes) => {
                            let part = ToClient::ReplayPart { id, n, bytes };
                            if let Err(why) = enqueue(&tx, part, inner.silence, &mut close_rx).await
                            {
                                reason = why;
                                break;
                            }
                        }
                        Moved::Whole => {
                            tracing::info!("{}: a replay's stream is held whole", agent.agent_id)
                        }
                        Moved::Late => tracing::warn!(
                            "{}: a part of a replay was held later than a part is waited for, so no more of it goes",
                            agent.agent_id
                        ),
                        Moved::None => {}
                        Moved::OutOfOrder { sent } => {
                            tracing::warn!(
                                "link from {peer}: {} (admin) holds {n} parts of a replay where {sent} went, refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    }
                }
                (Plane::Admin, FromClient::Verb { id, outcome, error }) => {
                    // **An answer's shape is checked once, here at the door,
                    // against the contract and the ask it answers** (Spec
                    // 2.13, 7.2, 8), and the audit, the landing and the
                    // asker all read that one classification. An answer
                    // outside it, to no ask or of the wrong shape, is the
                    // peer's protocol violation, refused as malformed as
                    // any frame of the wrong shape is; its first record
                    // gets no outcome, since what admin did cannot be said,
                    // and the asker gets no answer, its ask ending with the
                    // connection. Nothing past the door sees it.
                    // **A refused answer leaves its ask in flight** (Spec
                    // 2.14): the entry goes back, so the teardown's drain
                    // raises the act's unknown, the server's own `show`
                    // excepted, like any act left in flight. **A read of
                    // the loop or of the prompt is answered by its own
                    // frame alone**, never a verb frame (Spec 7.4, 7.5).
                    let asked = asks.lock().unwrap().remove(&id);
                    let checked = match asked {
                        None => Err("it answers no ask"),
                        Some(asked)
                            if matches!(asked.verb.as_str(), "read-loop" | "read-prompt") =>
                        {
                            asks.lock().unwrap().insert(id, asked);
                            Err("it answers a read of the loop or the prompt with a verb frame")
                        }
                        Some(asked) => match Answer::of(outcome, error, &asked.verb, &agent.name)
                            .and_then(|answer| {
                                answer
                                    .as_expected(
                                        &asked.expects,
                                        &agent.name,
                                        agent.agent_id.as_str(),
                                    )
                                    .map(|()| answer)
                            }) {
                            Ok(answer) => Ok((
                                asked.first,
                                asked.principal,
                                asked.verb,
                                answer.kept_to_its_word(),
                                asked.at,
                                asked.keeps,
                            )),
                            Err(why) => {
                                asks.lock().unwrap().insert(id, asked);
                                Err(why)
                            }
                        },
                    };
                    let (first, principal, verb, answer, asked_at, keeps) = match checked {
                        Ok(checked) => checked,
                        Err(why) => {
                            tracing::warn!(
                                "link from {peer}: {} (admin) answered ask {id} outside the contract's shape ({why}), refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    let is_admission = admission_show.is_some_and(|(ask, _)| ask == id);
                    // **Whatever came of a replay's ask, no part of its stream
                    // is owed after its answer** (`weaver-link-Spec` section
                    // 5.5).
                    crossings.end(id);
                    // **What the answer says of a replay that stands** (Spec
                    // 7.16), whoever asked it.
                    if let Answer::Outcome(outcome) = &answer
                        && outcome.exit_code == Some(0)
                        && let Some(said) = outcome.answer.as_ref()
                        && let Some(replay) = crate::replay_ask::said_of(&verb, said)
                    {
                        let of = said.get("load").unwrap_or(said).get("run");
                        let run = of.and_then(|run| run.as_str()).map(str::to_owned);
                        inner.saw_replay(&agent.agent_id, replay, run);
                    }
                    // **A held turn's answer and a `show` clear the hold**
                    // (Spec 6.3, 7.10; the contract's section 8.17): a
                    // `not_held` naming it, and a `show` asked after the
                    // hold was read that answers unloaded, since a worker
                    // that died writes no end of its hold.
                    if let Answer::Outcome(outcome) = &answer
                        && let Some(said) = outcome.answer.as_ref()
                    {
                        let kind = said.get("kind").and_then(|k| k.as_str());
                        if verb == LOAD && outcome.exit_code == Some(1) {
                            inner
                                .rest
                                .load_refused(&agent.agent_id, id, kind.unwrap_or_default());
                        }
                        if verb == "show"
                            && kind == Some("state")
                            && said.get("state").and_then(|s| s.as_str()) == Some("unloaded")
                            && inner.holds.unloaded(&agent.agent_id, asked_at)
                        {
                            tracing::info!(
                                "{}: the hold cleared, the show asked after it answered unloaded",
                                agent.agent_id
                            );
                        }
                        if crate::store::identity::HOLD_LINES.contains(&verb.as_str())
                            && kind == Some("not_held")
                            && let (Some(run), Some(turn)) = (
                                said.get("run").and_then(|r| r.as_str()),
                                said.get("turn").and_then(|t| t.as_str()),
                            )
                            && inner.holds.not_held(&agent.agent_id, run, turn)
                        {
                            tracing::info!(
                                "{}: the hold cleared, its answer found it not held",
                                agent.agent_id
                            );
                        }
                    }
                    // **The outcome when the answer lands, naming its own
                    // first** (Spec 2.13): the entry this answer's id names
                    // was taken at the door, so a second answer to one ask
                    // finds none.
                    // Written ahead of the landing, which a store failure
                    // can cut short after admin has acted. **Once the
                    // answer is in hand its outcome is written whatever
                    // closes the connection**: not raced against the close
                    // signal, since a revocation, rotation or halt landing
                    // mid-write would leave an answered ask's first alone,
                    // reading as unknown. Held to the record step's own
                    // silence bound, and not the admission's deadline, so an
                    // answer near the deadline still has its outcome. What
                    // the close costs: it waits at most one silence bound on
                    // a stalled store, a halt within its grace and aborted
                    // past it. **Its tries after a failed first stay inside
                    // the admission's deadline** (CodeRabbit on #400), so
                    // their pauses never take the landing past it.
                    // **An install's or a seed's save point is kept in the
                    // outcome's own transaction** (Spec 7.9, 7.12): the
                    // answer at exit 0, which the door has checked names
                    // one, so the `ok` and its save point land together
                    // here, before the waiter is answered and whatever
                    // became of it (#472).
                    let owed = first.clone().zip(answer.audited());
                    if let Some((first, ok)) = owed {
                        let retry_until = admission_show
                            .filter(|(ask, _)| *ask == id)
                            .map(|(_, deadline)| deadline);
                        let kept = keeps.zip(answer.save_point());
                        // **A loop's install or removal ends its request**
                        // in its outcome's write (Spec 2.17).
                        let ends = matches!(verb.as_str(), "install-loop" | "remove-loop");
                        inner
                            .record_outcome(&agent.agent_id, &first, ok, kept, retry_until, ends)
                            .await;
                    }
                    // **A failed or unknown outcome is an alert**, and a
                    // refusal that could lose data a prompt or an
                    // explaining alert, raised without waiting (Spec 2.14).
                    let said = match &answer {
                        Answer::Outcome(outcome) => outcome.answer.as_ref(),
                        Answer::Fault(_) => None,
                    };
                    let quiet =
                        verb == keeping::LINE && keeping::quiet(principal == "server", said);
                    if let Some(raised) = answer.raised(&verb).filter(|_| !quiet) {
                        inner.alerts.raise(failure_of(
                            &agent.agent_id,
                            plane,
                            &verb,
                            first,
                            principal,
                            raised,
                        ));
                    }
                    // **What the agent says it keeps** (Spec 7.13), whoever
                    // asked. One that is not written leaves the last word
                    // standing, with its time.
                    if let Answer::Outcome(outcome) = &answer
                        && let Some(said) = keeping::Said::of(outcome)
                    {
                        let written = inner.store.points_said(&agent.agent_id, &said);
                        let until = tokio::time::Instant::now() + inner.silence;
                        let why = match deadline::before(written, until).await {
                            Ok(Ok(())) => None,
                            Ok(Err(e)) => Some(format!("{e:#}")),
                            Err(Passed) => Some("not within the bound".to_owned()),
                        };
                        if let Some(why) = why {
                            tracing::error!(
                                "{}: what it keeps of its save points was not written: {why}",
                                agent.agent_id
                            );
                        }
                    }
                    // The admission's show is bounded by what remains of
                    // its deadline, not by a fresh bound: a show answered
                    // just before the deadline whose landing stalls would
                    // otherwise leave the connection admitted on stale
                    // facts for almost two bounds. **The deadline is kept as
                    // an instant and read here, at the await it bounds**: a
                    // remainder computed before the outcome's write above
                    // would be stale by up to a silence bound.
                    let until = match admission_show {
                        Some((ask, deadline)) if ask == id => deadline,
                        _ => tokio::time::Instant::now() + inner.silence,
                    };
                    let landing = match &answer {
                        Answer::Outcome(outcome) => match bounded_at(
                            inner.land_verb(&agent.agent_id, outcome),
                            until,
                            &mut close_rx,
                        )
                        .await
                        {
                            Bounded::Done(landing) => landing,
                            Bounded::TimedOut if is_admission => {
                                tracing::warn!(
                                    "{}: the admission's show answered but its landing did not complete by the deadline, closed so the reconnect asks again",
                                    agent.agent_id
                                );
                                send(
                                    &tx,
                                    ToClient::Refusal {
                                        reason: Refusal::AdmissionIncomplete,
                                    },
                                )
                                .await;
                                reason = "the admission's show did not answer";
                                break;
                            }
                            Bounded::TimedOut => {
                                tracing::error!(
                                    "{}: admin's {} answer was not landed within the bound",
                                    agent.agent_id,
                                    outcome.verb
                                );
                                Landing::Failed
                            }
                            Bounded::Closed => {
                                reason = if silent.load(Ordering::Relaxed) {
                                    "silent for the bound: the peer stopped reading"
                                } else {
                                    "closed by revocation, rotation or halt"
                                };
                                break;
                            }
                        },
                        Answer::Fault(_) => Landing::Nothing,
                    };
                    if landing == Landing::Failed {
                        // The answer could not be landed: the ask answers the
                        // failure and never the outcome, and the connection
                        // closes so the admission's `show` is asked again.
                        tracing::error!(
                            "{}: admin's {} answer could not be landed, closing the connection",
                            agent.agent_id,
                            match &answer {
                                Answer::Outcome(o) => o.verb.as_str(),
                                Answer::Fault(_) => "show",
                            }
                        );
                        resolve(
                            &pending,
                            id,
                            FromClient::Verb {
                                id,
                                outcome: None,
                                error: Some(VerbFault {
                                    kind: VerbFault::NOT_LANDED.into(),
                                    message: "the store could not land admin's answer; the connection is closed and the ask is owed again".into(),
                                }),
                            },
                        );
                        send(
                            &tx,
                            ToClient::Refusal {
                                reason: Refusal::StoreUnavailable,
                            },
                        )
                        .await;
                        reason = "the store was unavailable";
                        break;
                    }
                    if landing == Landing::Observation && !answer.in_transition() {
                        inner.rest.shown(&agent.agent_id, incarnation, id);
                    }
                    if is_admission {
                        if landing == Landing::Observation {
                            admission_show = None;
                            // **The server's acceptance is the one signal**
                            // that ends admin-con's hold (Spec 7.2): sent
                            // only once the store took the observation, and
                            // **delivered or the connection closes**, as an
                            // ask is. Dropped on a full write path, it would
                            // leave admin-con holding every ordinary verb for
                            // the connection's life; closed, the hold ends
                            // with it and the reconnect admits again.
                            if let Err(why) =
                                enqueue(&tx, ToClient::Landed { id }, inner.silence, &mut close_rx)
                                    .await
                            {
                                tracing::warn!(
                                    "{}: the show's landing could not be reported ({why}), closed so admin-con's hold ends with the connection",
                                    agent.agent_id
                                );
                                reason = why;
                                break;
                            }
                        } else {
                            tracing::warn!(
                                "{}: the admission's show answered without a usable observation ({}), closed so the reconnect asks again",
                                agent.agent_id,
                                match &answer {
                                    Answer::Fault(e) => e.message.as_str(),
                                    Answer::Outcome(_) => "no state in the answer",
                                }
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::AdmissionIncomplete,
                                },
                            )
                            .await;
                            reason = "the admission's show did not answer";
                            break;
                        }
                    }
                    // **The close's `show` answered** (Spec 7.2): where it
                    // says `in_transition` and re-asks remain, the next is
                    // due a gap from now; any other answer, or the last
                    // re-ask's, ends them, the row keeping what landed.
                    if close_show.as_ref().is_some_and(|c| c.id == id) {
                        close_show = close_show.take().and_then(|c| {
                            (answer.in_transition() && c.reasks < CLOSE_REASKS).then(|| CloseShow {
                                due: Some(tokio::time::Instant::now() + inner.close_reask()),
                                ..c
                            })
                        });
                    }
                    resolve(&pending, id, answer.into_frame(id));
                }
                (
                    Plane::Admin,
                    FromClient::Door {
                        open,
                        wall_ms,
                        tail,
                    },
                ) => {
                    // **Every opening of the door is an admission of the
                    // trace** (Spec 7.2): it carries its boundary, events
                    // until the next `caught_up` are its replay, and `show`
                    // is asked where the ceiling grants it, the opening
                    // complete only when both have arrived. A closing ends
                    // any replay: nothing is behind a closed door. A door
                    // and boundary that disagree are malformed.
                    let tail = match (open, tail) {
                        // **The feed's door carries no boundary** (Spec
                        // 7.11): its replay is the catch's, by line number.
                        (true, None) if feeds => None,
                        (true, Some(tail)) if !feeds => Some(tail),
                        (false, None) => None,
                        _ => {
                            tracing::warn!(
                                "link from {peer}: {} (admin) sent a door frame whose state and boundary disagree, refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    let at = i64::try_from(wall_ms)
                        .ok()
                        .and_then(DateTime::<Utc>::from_timestamp_millis)
                        .unwrap_or_else(Utc::now);
                    // **An opened door overtakes the reading before its write**
                    // (Spec 2.14), so a write that fails leaves none.
                    if open {
                        inner.rest.overtaken(&agent.agent_id);
                    }
                    // **Bound to the connection like a link-state write**
                    // (Spec 2.12): it lands only while this incarnation is
                    // the row's live admin connection.
                    match bounded(
                        inner
                            .store
                            .land_door(&agent.agent_id, incarnation, open, at),
                        inner.silence,
                        &mut close_rx,
                    )
                    .await
                    {
                        Bounded::Done(Ok(true)) => {}
                        // **The row names another connection**: a rotation,
                        // revocation or replacement committed and its
                        // notification has not closed this socket yet. That
                        // is definitive, so this connection closes now, as a
                        // credential no longer live, before anything more it
                        // carries can write the row.
                        Bounded::Done(Ok(false)) => {
                            tracing::warn!(
                                "{}: the door's state was not landed: the row names another connection, closed",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::NotLive,
                                },
                            )
                            .await;
                            reason = "the row names another connection";
                            break;
                        }
                        Bounded::Done(Err(_)) | Bounded::TimedOut => {
                            tracing::error!(
                                "{}: the door's state could not be landed, closing the connection",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::StoreUnavailable,
                                },
                            )
                            .await;
                            reason = "the store was unavailable";
                            break;
                        }
                        Bounded::Closed => {
                            reason = if silent.load(Ordering::Relaxed) {
                                "silent for the bound: the peer stopped reading"
                            } else {
                                "closed by revocation, rotation or halt"
                            };
                            break;
                        }
                    }
                    caught_up = !open || feeds;
                    boundary = tail;
                    close_show = None;
                    // An opening asks where the ceiling grants `show`; a
                    // close only of a connection that takes one.
                    let asks_show = if open {
                        ceiling.as_deref().is_some_and(|c| c.contains("show"))
                    } else {
                        close_shows
                    };
                    if asks_show {
                        match ask_show(&inner, &agent.agent_id, &tx, &asks, &mut close_rx).await {
                            Ok(id) if open => {
                                admission_show =
                                    Some((id, tokio::time::Instant::now() + inner.silence))
                            }
                            // **Every close of the door asks `show`** (Spec
                            // 2.12, 7.2): a run's end need not reach the
                            // server as a trace event (a stream ended before
                            // the run's `unload`, a run ended from the box's
                            // shell, a crash), and no event can move the
                            // state once the door is closed. The server's
                            // own ask, audited as the opening's is, and it
                            // holds nothing: no deadline, no landing frame.
                            Ok(id) => {
                                close_show = Some(CloseShow {
                                    id,
                                    reasks: 0,
                                    due: None,
                                })
                            }
                            Err(why) => {
                                reason = why;
                                break;
                            }
                        }
                    }
                }
                (
                    Plane::Admin,
                    FromClient::Event {
                        position,
                        replayed,
                        event,
                    },
                ) => {
                    // **Acknowledged only once every write the event owed the
                    // register landed** (Spec 7.2): an ack is the server's word
                    // that it holds the event, and a reconnection resumes past
                    // it. An observation the store refused is not acknowledged;
                    // admin-con resends from its last acknowledged position,
                    // which is the replay doing its job.
                    let landed = match bounded(
                        inner.land_event(
                            &agent.agent_id,
                            boundary.as_ref(),
                            caught_up,
                            &position,
                            replayed,
                            event,
                        ),
                        inner.silence,
                        &mut close_rx,
                    )
                    .await
                    {
                        Bounded::Done(Ok(landed)) => landed,
                        Bounded::TimedOut => {
                            tracing::error!(
                                "{}: the event at {}:{} was not landed within the bound",
                                agent.agent_id,
                                position.generation,
                                position.offset
                            );
                            false
                        }
                        Bounded::Closed => {
                            reason = if silent.load(Ordering::Relaxed) {
                                "silent for the bound: the peer stopped reading"
                            } else {
                                "closed by revocation, rotation or halt"
                            };
                            break;
                        }
                        Bounded::Done(Err(refusal)) => {
                            tracing::warn!(
                                "{}: an event beyond the boundary arrived before the replay was caught up, refused",
                                agent.agent_id
                            );
                            send(&tx, ToClient::Refusal { reason: refusal }).await;
                            break;
                        }
                    };
                    if landed {
                        inner
                            .acknowledged
                            .lock()
                            .unwrap()
                            .insert(agent.agent_id.clone(), position.clone());
                        // **An ack never blocks the read loop** (Spec 7.2):
                        // admin-con reads acks only between its replay steps,
                        // so a backfill of many small records fills the write
                        // queue with acks while it is still sending, and an
                        // enqueue that waited would stop this loop reading
                        // the events that would let it drain: both ends
                        // blocked until the silence bound. An ack is dropped
                        // where the queue is full. Nothing is lost by it:
                        // each ack names a later position than the last, the
                        // position the hello's answer resumes from is the one
                        // recorded above and not the frames sent, and
                        // admin-con keeps no state from acks.
                        if let Err(mpsc::error::TrySendError::Closed(_)) =
                            tx.try_send(ToClient::Ack { position })
                        {
                            reason = "the write path is gone";
                            break;
                        }
                    } else {
                        // Closed rather than skipped: a later ack would name a
                        // position past the event the store does not hold.
                        tracing::error!(
                            "{}: the event at {}:{} was not landed on the row, closing the connection at the last acknowledged position",
                            agent.agent_id,
                            position.generation,
                            position.offset
                        );
                        send(
                            &tx,
                            ToClient::Refusal {
                                reason: Refusal::StoreUnavailable,
                            },
                        )
                        .await;
                        reason = "the store was unavailable";
                        break;
                    }
                }
                (
                    plane,
                    FromClient::Entry {
                        run,
                        seq,
                        source,
                        entry,
                    },
                ) => {
                    // **An entry is checked once, here at the door** (Spec
                    // 2.14): its identity, its source on the plane's
                    // allow-list and its shape and bound; anything else is
                    // the peer's protocol violation, refused as malformed
                    // as any frame of the wrong shape is. Nothing past the
                    // door sees an unchecked entry.
                    let checked = match CheckedEntry::of(plane, &run, seq, &source, entry) {
                        Ok(checked) => checked,
                        Err(why) => {
                            tracing::warn!(
                                "link from {peer}: {} ({plane}) sent an entry outside its shape ({why}), refused",
                                agent.agent_id
                            );
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::Malformed,
                                },
                            )
                            .await;
                            reason = "refused as malformed";
                            break;
                        }
                    };
                    // **Taken once** (Spec 2.14): a resend, after a lost
                    // acknowledgement, a reconnection or a server restart,
                    // is acknowledged and nothing more. **An entry the
                    // store did not take closes the connection**, as an
                    // event's failed landing does: a later entry taken past
                    // it would move the run's mark beyond it, and its
                    // resend would be taken for a duplicate. Closed, every
                    // entry not acknowledged is resent in order.
                    let take = async {
                        #[cfg(test)]
                        if inner.fault_next_entry.swap(false, Ordering::Relaxed) {
                            return Err(anyhow::anyhow!(
                                "a test fault made this entry's take fail"
                            ));
                        }
                        inner
                            .store
                            .take_entry(&TakenEntry {
                                run: &run,
                                seq,
                                agent: &agent.agent_id,
                                plane: plane.as_str(),
                                source: checked.source,
                                entry: &checked.entry,
                                quiet: checked.quiet(own_close),
                            })
                            .await
                    };
                    let taken = tokio::time::timeout(inner.silence, take).await;
                    match taken {
                        Ok(Ok(new)) => {
                            // **Acknowledged only once durable** (Spec
                            // 2.14): the entry stands in the inbox, written
                            // with its run's mark, before the ack leaves;
                            // the drainer, woken and never waited on,
                            // applies it from that copy.
                            if new {
                                inner.alerts.wake_inbox();
                            }
                            // **An acknowledgement never blocks the read
                            // loop**, as an event's, and is dropped where the
                            // write queue is full. A connector whose window
                            // then waits a silence bound unacknowledged sends
                            // its entries again, which the mark takes once
                            // and acknowledges again: no window waits for
                            // good on an acknowledgement dropped here.
                            #[cfg(test)]
                            let dropped = inner
                                .drop_entry_acks
                                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                                    n.checked_sub(1)
                                })
                                .is_ok();
                            #[cfg(not(test))]
                            let dropped = false;
                            if !dropped
                                && let Err(mpsc::error::TrySendError::Closed(_)) =
                                    tx.try_send(ToClient::EntryAck { run, seq })
                            {
                                reason = "the write path is gone";
                                break;
                            }
                        }
                        failed => {
                            match failed {
                                Ok(Err(e)) => tracing::error!(
                                    "{}: an entry could not be taken, closing so it is resent in order: {e:#}",
                                    agent.agent_id
                                ),
                                _ => tracing::error!(
                                    "{}: an entry was not taken within {:?}, closing so it is resent in order",
                                    agent.agent_id,
                                    inner.silence
                                ),
                            }
                            send(
                                &tx,
                                ToClient::Refusal {
                                    reason: Refusal::StoreUnavailable,
                                },
                            )
                            .await;
                            reason = "the store was unavailable";
                            break;
                        }
                    }
                }
                (_, FromClient::Setup { .. }) => {
                    // **A setup ask is a connection's first frame alone**
                    // (Spec 8.3), never one inside an admitted plane's.
                    tracing::warn!(
                        "link from {peer}: {} ({plane}) sent a setup ask mid-stream, refused",
                        agent.agent_id
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::Malformed,
                        },
                    )
                    .await;
                    reason = "refused as malformed";
                    break;
                }
                (_, other) => {
                    // **A frame on the wrong plane is refused and logged
                    // against the row** (Spec 8): a tuple or load state can
                    // only arrive by admin-con, and a turn only by gate-con.
                    tracing::warn!(
                        "link from {peer}: {} ({plane}) sent a {} frame that belongs to the other plane, refused",
                        agent.agent_id,
                        frame_name(&other)
                    );
                    send(
                        &tx,
                        ToClient::Refusal {
                            reason: Refusal::WrongPlane,
                        },
                    )
                    .await;
                    reason = "refused on the wrong plane";
                    break;
                }
            }
        }
    }
    // **A close that reads the grants again is named so** (Spec 7.2):
    // every site that saw the close pulled names it as a revocation's, and
    // the flag set before the pull renames it here, where the teardown
    // takes its reason.
    if reason == "closed by revocation, rotation or halt" && regrant.load(Ordering::Relaxed) {
        reason = GRANTS_READ_AGAIN;
        // Before the uninstall, so the redial finds it.
        let mut own = inner.own_closes.lock().unwrap();
        own.insert(key.clone(), tokio::time::Instant::now());
    }
    if reason.starts_with("silent") {
        send(
            &tx,
            ToClient::Refusal {
                reason: Refusal::Silence,
            },
        )
        .await;
    }
    // **A transfer ends with the connection that carried it** (Spec 8.3),
    // and its ticket with it. The entry is marked torn first, under the
    // live map's lock, which `ask_transfer` holds across its check and its
    // begin: a transfer begun before the mark is taken by the loss below,
    // and none begins after it.
    if plane == Plane::Admin {
        inner.mark_torn(&key, incarnation);
    }
    if plane == Plane::Admin
        && let Some((transfer, waiter)) = inner
            .asked_transfers
            .lost(agent.agent_id.as_str(), incarnation)
    {
        let why = format!("the admin link ended ({reason})");
        end_transfer_row(&inner.store, &transfer, &why).await;
        let _ = waiter.send(crate::link::transfers::TransferEnd::Lost(why));
    }
    #[cfg(test)]
    if plane == Plane::Admin {
        inner.pause_at(AskPoint::AfterTransferLoss).await;
    }

    // **Contact lost, raised where the entry comes out, under the row's
    // lock** (Spec 2.14): a new admission of this plane is decided under
    // that lock too, so its restoration is queued after this loss and the
    // one worker applies them in that order. Not for the server's own
    // closes, and **not for an agent at rest** (the Planner's answer of
    // 2026-12-30): one that is not loaded loses nothing with its machine,
    // which a person shuts down by hand. The row's word counts only where it
    // is known to be the present one (`link::rest`).
    let removed = std::sync::atomic::AtomicBool::new(false);
    let lose = |at_rest: bool| {
        if SERVERS_OWN_CLOSES.contains(&reason) {
            return;
        }
        if at_rest && inner.rest.known(&agent.agent_id, inner.silence * 2) {
            return;
        }
        let connector = match plane {
            Plane::Admin => "admin-con",
            Plane::Gate => "gate-con",
        };
        inner.alerts.raise(failure_of(
            &agent.agent_id,
            plane,
            plane.as_str(),
            None,
            "server".to_owned(),
            Raised {
                kind: AlertKind::LostContact,
                summary: format!(
                    "contact with {connector} lost ({reason}); the agent may still be running"
                ),
                detail: String::new(),
                reason: serde_json::json!({ "teardown": reason }),
                options: Vec::new(),
                outcome: "lost_contact",
            },
        ));
    };
    let uninstall = |at_rest: bool| {
        let mine = inner.remove_if_mine(&key, incarnation);
        removed.store(mine, Ordering::Relaxed);
        if mine {
            lose(at_rest);
            if plane == Plane::Admin {
                inner.rest.left(&agent.agent_id);
            }
        }
    };
    // **Teardown bound to the incarnation, under the row's lock** (Spec 8):
    // the uninstall runs under the lock on every outcome, and the
    // disconnected write lands only while this incarnation is the live one.
    #[cfg(test)]
    let torn = if inner.fault_next_teardown.swap(false, Ordering::Relaxed) {
        Err(anyhow::anyhow!(
            "a test fault made this teardown's store write fail"
        ))
    } else {
        inner
            .store
            .teardown(&agent.agent_id, plane, incarnation, uninstall)
            .await
    };
    #[cfg(not(test))]
    let torn = inner
        .store
        .teardown(&agent.agent_id, plane, incarnation, uninstall)
        .await;
    match torn {
        Ok(true) => {}
        Ok(false) => {
            // A revocation or a replacement already wrote this plane; the
            // entry came out under the lock and nothing else is owed.
        }
        Err(e) => {
            // The row may still record this incarnation as connected: the
            // entry comes out of the live map, and the disconnected write
            // is reconciled rather than forgotten.
            tracing::error!(
                "link from {peer}: teardown could not be written, deferred until the store answers: {e:#}"
            );
            // The row was not read, so the agent is not known to be at rest.
            let lose = || {
                lose(false);
                if plane == Plane::Admin {
                    inner.rest.left(&agent.agent_id);
                }
            };
            if inner.remove_after_error(&key, incarnation, &lose).await {
                removed.store(true, Ordering::Relaxed);
            }
            inner.defer_teardown(agent.agent_id.clone(), plane, incarnation);
        }
    }
    #[cfg(test)]
    inner.pause_at(AskPoint::AfterTeardown).await;
    // **The window is marked whenever this connection actually left the
    // live map**, whatever the row's write answered: a revoked or rotated
    // credential has its incarnation cleared before the close, and a store
    // error removes the entry without a write, and in both the link is
    // gone and the window owes its reader the discontinuity.
    if plane == Plane::Admin && removed.load(Ordering::Relaxed) {
        inner.windows.mark(
            agent.agent_id.as_str(),
            &format!("{}{reason}", crate::traceview::LINK_LOST),
        );
    }
    // **An act left in flight is an alert, its outcome unknown here**, and
    // **contact lost for any reason but the server's own act** is one too,
    // the agent possibly still running (Spec 2.14), each raised without
    // waiting. **The server's own `show` is left out**: it acts on nothing,
    // so its outcome cannot matter, and the teardown's lost contact already
    // stands for the connection. **So is its own `trace_full`** (Spec 7.11):
    // it is asked again at the next opening of the trace connection, and
    // its row says it not confirmed meanwhile.
    let in_flight: Vec<Asked> = asks
        .lock()
        .unwrap()
        .drain()
        .map(|(_, asked)| asked)
        .filter(|asked| {
            !(asked.principal == "server" && (asked.verb == "show" || asked.verb == TRACE_FULL))
        })
        .collect();
    for asked in in_flight {
        inner.alerts.raise(failure_of(
            &agent.agent_id,
            plane,
            &asked.verb,
            asked.first,
            asked.principal,
            Raised {
                kind: AlertKind::Unknown,
                summary: format!(
                    "{}: the connection ended with it in flight, so whether it ran is unknown here",
                    asked.verb
                ),
                detail: reason.to_owned(),
                reason: serde_json::json!({ "teardown": reason }),
                options: Vec::new(),
                outcome: "unknown",
            },
        ));
    }
    pending.lock().unwrap().clear();
    // **The catch no longer acknowledges by this connection.**
    if feeds && let Some(catch) = inner.catch() {
        catch.unlink(&agent.agent_id, &tx);
    }
    drop(tx);
    drain_writer(writer).await;
    tracing::info!(
        "link from {peer}: {} ({plane}) incarnation {incarnation} closed",
        agent.agent_id
    );
}

/// The instance a feed report names.
fn feed_instance(frame: &FromClient) -> Option<&str> {
    match frame {
        FromClient::FeedInstance { instance }
        | FromClient::FeedIdle { instance, .. }
        | FromClient::FeedGone { instance, .. } => Some(instance),
        _ => None,
    }
}

fn frame_name(frame: &FromClient) -> &'static str {
    match frame {
        FromClient::Hello { .. } => "hello",
        FromClient::Heartbeat => "heartbeat",
        FromClient::CaughtUp => "caught_up",
        FromClient::TraceFull { .. } => "trace_full",
        FromClient::Turn { .. } => "turn",
        FromClient::Verb { .. } => "verb",
        FromClient::Loop { .. } => "loop",
        FromClient::Prompt { .. } => "prompt",
        FromClient::Door { .. } => "door",
        FromClient::Event { .. } => "event",
        FromClient::Entry { .. } => "entry",
        FromClient::Setup { .. } => "setup",
        FromClient::TransferProgress { .. } => "transfer_progress",
        FromClient::TransferDone { .. } => "transfer_done",
        FromClient::FeedAsk => "feed_ask",
        FromClient::FeedInstance { .. } => "feed_instance",
        FromClient::Feed { .. } => "feed",
        FromClient::FeedIdle { .. } => "feed_idle",
        FromClient::FeedGone { .. } => "feed_gone",
        FromClient::ReplayHeld { .. } => "replay_held",
    }
}

fn resolve(
    pending: &Arc<Mutex<HashMap<u64, oneshot::Sender<FromClient>>>>,
    id: u64,
    answer: FromClient,
) {
    if let Some(reply) = pending.lock().unwrap().remove(&id) {
        let _ = reply.send(answer);
    }
}

/// A trace event's own time, from the envelope's `wall_ms`.
fn event_time(event: &TraceEvent) -> Option<DateTime<Utc>> {
    event
        .raw
        .get("wall_ms")
        .and_then(|v| v.as_i64())
        .and_then(DateTime::<Utc>::from_timestamp_millis)
}

impl Inner {
    /// **A `show` answer is admin's word** (Spec 7.2, 2.12) and lands on
    /// the row under the arrival sequence, naming `show` as its source. Any
    /// other verb's answer lands nothing. **The date is the receipt's**, a
    /// gap section 2.12 names: admin's answer carries no time of its own.
    async fn land_verb(&self, agent: &AgentId, outcome: &VerbOutcome) -> Landing {
        // **Only admin's answer is an observation**: a refusal (exit 1) is
        // never admin's word on the state, whatever its object says.
        let Some(answer) = outcome
            .answer
            .as_ref()
            .filter(|_| outcome.exit_code == Some(0))
        else {
            return Landing::Nothing;
        };
        let kind = answer.get("kind").and_then(|k| k.as_str());
        // **A `show` in transition claims no state** (Spec 2.12, 7.2;
        // `toddwbucy/WeaverWeb#38`): another invocation holds the agent, a
        // run starting or ending, or an ended run's processes still being
        // ended, which the wire does not tell apart. The row keeps its last
        // state, its source and its tuple, and records the transition beside
        // them, with the constituents the answer names, read as a state's.
        if outcome.verb == "show" && kind == Some("in_transition") {
            self.run_is(agent, None);
            let observation = Observation {
                load_state: None,
                tuple: TupleWrite::Keep,
                at: Utc::now(),
                source: "show",
                constituents: ConstituentsWrite::Write(Self::constituents_of(answer)),
                transition: TransitionWrite::Record,
            };
            return if self.land(agent, observation).await {
                Landing::Observation
            } else {
                Landing::Failed
            };
        }
        let summary = match outcome.verb.as_str() {
            "show" if kind == Some("state") => Some(answer.clone()),
            _ => None,
        };
        let Some(summary) = summary else {
            return Landing::Nothing;
        };
        let observation = Observation {
            load_state: summary
                .get("state")
                .and_then(|s| s.as_str())
                .map(str::to_owned),
            tuple: TupleWrite::Write(summary.get("load").cloned().filter(|l| !l.is_null())),
            at: Utc::now(),
            source: "show",
            // **The run's constituents, as this answer names them** (Spec
            // 2.12): admin's pids of the worker, the state member and the
            // relay where a run holds the lock, absent otherwise. A pid that
            // does not fit the column is not a pid, and the answer's
            // constituents are then recorded as none rather than guessed.
            constituents: ConstituentsWrite::Write(Self::constituents_of(&summary)),
            transition: TransitionWrite::End,
        };
        if self.land(agent, observation).await {
            Landing::Observation
        } else {
            Landing::Failed
        }
    }

    /// What the agent says of a replay, kept as the last word.
    fn saw_replay(&self, agent: &AgentId, replay: crate::replay_ask::Named, run: Option<String>) {
        self.run_is(agent, run.as_deref());
        self.replays_seen.send_modify(|all| {
            let seen = crate::replay_ask::Seen::after(all.get(agent), replay, run);
            all.insert(agent.clone(), seen);
        });
    }

    /// **What a line of a replay's own trace says of the one that stands**
    /// (Spec 7.16), so that nobody need ask the agent for a turn's count.
    fn told_of_replay(&self, agent: &AgentId, event: &TraceEvent) {
        self.replays_seen.send_if_modified(|all| {
            let Some(seen) = all.get_mut(agent) else {
                return false;
            };
            let Some(told) = seen.told(event.kind.as_deref(), &event.raw) else {
                return false;
            };
            *seen = told;
            true
        });
    }

    /// **The run that is loaded, by the agent's own word**, or that its name is
    /// not known (Spec 2.18).
    fn run_is(&self, agent: &AgentId, named: Option<&str>) {
        let mut runs = self.runs.lock().unwrap();
        let of = runs.entry(agent.clone()).or_default();
        of.named = named.map(str::to_owned);
        if let Some(named) = named
            && of.newest.as_deref().is_none_or(|newest| newest < named)
        {
            of.newest = Some(named.to_owned());
        }
    }

    /// **What the live `load` and `unload` of an agent's own run say of it.** A
    /// line that landed late says nothing: a `load` counts only for a run newer
    /// than every one heard of, by the names' own times, and an `unload` only
    /// of the run that is named.
    fn told_of_run(&self, agent: &AgentId, event: &TraceEvent) {
        let Some(run) = event.run.as_deref() else {
            return;
        };
        let (newest, named) = {
            let runs = self.runs.lock().unwrap();
            let of = runs.get(agent).cloned().unwrap_or_default();
            (of.newest, of.named)
        };
        match event.kind.as_deref() {
            Some("load") if newest.is_none_or(|newest| newest.as_str() < run) => {
                self.run_is(agent, Some(run));
            }
            Some("unload") if named.as_deref() == Some(run) => self.run_is(agent, None),
            _ => {}
        }
    }

    fn run_loaded(&self, agent: &AgentId) -> Option<String> {
        self.runs.lock().unwrap().get(agent)?.named.clone()
    }

    /// **Whether the run that is loaded takes messages** (Spec 2.18), `waits`
    /// where the first message of a talk that plays on has not gone. A run that
    /// plays on takes them once every recorded turn came out again. One that is
    /// fed again alone, or that did not come out right, never takes any.
    fn takes(&self, agent: &AgentId, waits: bool) -> Takes {
        use crate::replay_ask::Named;
        let seen = self.replays_seen.borrow();
        let talks = match seen.get(agent).map(|seen| &seen.replay) {
            None | Some(Named::None) => Takes::Messages,
            // What stands is not known, so nothing goes to it yet.
            Some(Named::Unread) => Takes::Later,
            Some(Named::Stands(stands)) if !stands.plays_on() => Takes::None,
            Some(Named::Stands(stands)) if stands.talks() => Takes::Messages,
            Some(Named::Stands(stands)) if stands.outcome.is_none() => Takes::Later,
            Some(Named::Stands(_)) => Takes::None,
        };
        match talks {
            Takes::Messages if waits => Takes::Later,
            talks => talks,
        }
    }

    /// **A program's message judged at its frame** (Spec 2.18): the run it was
    /// written for is the one that is loaded, `named` by the last word, and
    /// takes it.
    fn takes_message(
        &self,
        agent: &AgentId,
        message: &Message,
        named: Option<&str>,
        waits: bool,
    ) -> Result<(), NotTaken> {
        match named {
            None => return Err(NotTaken::NotLoaded),
            Some(run) if run != message.run => {
                let run = run.to_owned();
                return Err(NotTaken::AnotherRun { run });
            }
            Some(_) => {}
        }
        match self.takes(agent, waits) {
            Takes::Messages => Ok(()),
            Takes::Later => Err(NotTaken::Later),
            Takes::None => Err(NotTaken::TakesNone),
        }
    }

    /// **A person's message judged at its frame** (Spec 6.6): the run that the
    /// person's page showed is `run`, the one that is loaded by the last word.
    fn is_in(&self, agent: &AgentId, run: Option<&str>, shown: &str) -> Result<(), OtherTalk> {
        let Some(run) = run else {
            return Err(OtherTalk::NotKnown);
        };
        if run == shown {
            return Ok(());
        }
        let seen = self.replays_seen.borrow();
        use crate::replay_ask::Named;
        Err(match seen.get(agent).map(|seen| &seen.replay) {
            Some(Named::Stands(of)) if of.talks() => OtherTalk::PlaysOn(run.to_owned()),
            Some(Named::Stands(_) | Named::Unread) => OtherTalk::Replays,
            Some(Named::None) | None => OtherTalk::Another(run.to_owned()),
        })
    }

    /// The constituents a `show` answer names, `None` where it names none or
    /// names one that is not a pid the column can hold.
    fn constituents_of(summary: &serde_json::Value) -> Option<Vec<i32>> {
        let pids = summary.get("constituents")?.as_array()?;
        if pids.is_empty() {
            return None;
        }
        pids.iter()
            .map(|p| p.as_u64().and_then(|p| i32::try_from(p).ok()))
            .collect()
    }

    /// **An event feeds the window, and only a live load or unload writes
    /// the row** (Spec 7.2, 2.12). **The `caught_up` frame classifies, and
    /// the client's flag is a check**: an event before it is the replay's,
    /// in whatever generation, and one after it is live. In the boundary's
    /// generation the offset rule checks the frame, and a disagreement
    /// with the flag is logged.
    async fn land_event(
        &self,
        agent: &AgentId,
        boundary: Option<&Position>,
        caught_up: bool,
        position: &Position,
        replayed: bool,
        mut event: TraceEvent,
    ) -> Result<bool, Refusal> {
        // **The frame decides** (Spec 7.2): before `caught_up` an event is
        // the replay's, after it live. The boundary's offset rule and the
        // client's flag are checks: an event beyond the boundary in its
        // generation before the frame is a protocol fault and refused,
        // and any other disagreement is logged. The stream's order alone
        // could not decide, since a file rotated after the hello before
        // any event of the boundary's generation reached the boundary would
        // leave every live event of the new generation looking like an
        // older generation's tail.
        let behind = !caught_up;
        // **The window carries the verdict**, this one and no other: a mark
        // rides the same frame and is the replay's where a record would be,
        // and the event's own member, as admin-con sent it, is overwritten.
        event.replayed = behind;
        // **Marks are held to the offset rule as records are**: a mark
        // carries the position relaying resumes at, never past the
        // boundary before `caught_up`.
        if let Some(b) = boundary
            && b.generation == position.generation
        {
            // **A position is the byte after its record** (Spec 7.2), so the
            // event whose position equals the boundary is the last one
            // behind it, and one beyond the boundary is one whose position
            // is past it.
            let offset_says_behind = position.offset <= b.offset;
            if !caught_up && !offset_says_behind {
                return Err(Refusal::Malformed);
            }
            if caught_up && offset_says_behind {
                tracing::warn!(
                    "{agent}: an event at {}:{} is behind the boundary but arrived after caught_up, taken as live",
                    position.generation,
                    position.offset
                );
            }
        }
        if behind != replayed {
            tracing::warn!(
                "{agent}: admin-con flagged an event at {}:{} as {}, the boundary says {}",
                position.generation,
                position.offset,
                if replayed { "replayed" } else { "live" },
                if behind { "replayed" } else { "live" }
            );
        }
        Ok(self.take_event(agent, event).await.is_ok())
    }

    /// **An event, its position settled**: a loss it names raised, a hold
    /// it sets or ends observed, a live load, unload or turn landed on the
    /// row, and the event given to the window. The relay's events (above)
    /// and the catch's (Spec 7.11) take this path alike, `replayed` set on
    /// the event by the caller. A landing that failed gives the event back,
    /// not in the window.
    async fn take_event(&self, agent: &AgentId, event: TraceEvent) -> Result<(), TraceEvent> {
        let behind = event.replayed;
        let kind = event.kind.clone();
        let payload = event.raw.get("payload").cloned();
        // **A loss that already happened** (Spec 2.14, the operator's ruling
        // of 2026-10-15): the trace's `load` event carries `reset` where the
        // agent's last run did not end in a clean unload, the load having
        // reset it to its latest save point (`weaver-trace` `event.rs` at
        // `toddwbucy/WeaverAgent` `ba3eb4e`). Read by allow-list, live or
        // replayed, and raised **once ever per prior run**, so a replay or a
        // backfill of the same event raises nothing again. **The `load` of a
        // recorded run that is fed again or played on loses nothing** (Spec
        // 7.13): the agent's own next load lands what still waits.
        let own = event.run.as_deref().and_then(ReplayKind::named).is_none();
        // **A replay's own unload ends it** (Spec 7.16), whoever asked it. The
        // line of an earlier run, landed late, says nothing of the one that
        // stands.
        if kind.as_deref() == Some("unload") && !own && !behind {
            // The run's name and the replay end in one step, so no message is
            // judged between the two. The lock of the names comes first.
            let mut runs = self.runs.lock().unwrap();
            let ended = self.replays_seen.send_if_modified(|all| {
                let before = all.get(agent);
                if !before.is_none_or(|seen| seen.unloaded_with(event.run.as_deref())) {
                    return false;
                }
                let none = crate::replay_ask::Named::None;
                let seen = crate::replay_ask::Seen::after(before, none, None);
                all.insert(agent.clone(), seen);
                true
            });
            if ended && let Some(of) = runs.get_mut(agent) {
                of.named = None;
            }
        }
        if !own && !behind {
            self.told_of_replay(agent, &event);
        }
        // **A run of the agent's own is known by its `load`** until the next
        // `show` says the same.
        if own && !behind {
            self.told_of_run(agent, &event);
        }
        if kind.as_deref() == Some("load")
            && own
            && let Some(reset) = payload.as_ref().and_then(|p| p.get("reset"))
            && let Some(prior) = reset.get("prior_run").and_then(|r| r.as_str())
        {
            let why = reset
                .get("reason")
                .and_then(|r| r.as_str())
                .unwrap_or("unnamed");
            let said = match why {
                "forced-unload" => {
                    "the prior run was ended by a forced unload, without its leave save point"
                }
                "no-clean-unload" => "the prior run did not end in a clean unload",
                _ => "the prior run did not end cleanly",
            };
            // **What the load put back over the save point**, where it says so
            // (`toddwbucy/WeaverAgent`, weaver-trace-Spec section 3): an older
            // agent, or a load that landed nothing, has no `changes`, and
            // then nothing is said to have come back. What came after the
            // last change landed may be one turn or many, since the file
            // stands short where its writer stopped.
            let member = |name| payload.as_ref().and_then(|p| p.get(name));
            let to = match member("lineage") {
                Some(_) => "its latest save point",
                None => "an empty state, since no save point of it stands",
            };
            let changes = member("changes");
            let landed = changes.and_then(|c| {
                let count = c.get("count")?.as_u64().filter(|n| *n > 0)?;
                Some((count, cut(c.get("run")?.as_str()?, 48)))
            });
            let after = match &landed {
                Some((count, run)) => format!(
                    "The load then put back {count} change{} written after it, the last from run {run}. Anything later than that one is lost",
                    if *count == 1 { "" } else { "s" }
                ),
                None => "The load names nothing it put back, so what came after it may be lost"
                    .to_owned(),
            };
            let mut detail = reset.clone();
            if let (Some(members), Some(changes)) = (detail.as_object_mut(), changes) {
                members.insert("changes".to_owned(), changes.clone());
            }
            self.alerts.raise(Failure {
                raise: Raise {
                    agent: agent.clone(),
                    kind: AlertKind::DataLost,
                    subject: format!("reset of {}", cut(prior, 48)),
                    summary: format!("the load reset the agent to {to} ({why}): {said}. {after}"),
                    detail: detail.to_string(),
                    first: None,
                    options: Vec::new(),
                    source: "trace",
                    once: true,
                },
                plane: "admin",
                principal: "server".to_owned(),
                outcome: "data_lost",
                reason: serde_json::json!({ "reset": reset, "changes": changes }),
                once_granted: false,
            });
        }
        // **A held turn, read from its trace** (Spec 6.3, 7.10): a `held`
        // record sets the agent's one hold, live or replayed, so a restart
        // rebuilds it from the backfill; its `released` or `refused`, or any
        // record of another run, clears it. Nothing of it is stored.
        let seen = crate::link::hold::read(&event, Utc::now());
        if let crate::link::hold::Seen::Malformed { why, .. } = &seen {
            tracing::warn!("{agent}: {why}, read as no hold");
        }
        let said = match &seen {
            crate::link::hold::Seen::Held(h) => {
                format!("a turn held, run {} turn {}", h.run, h.turn)
            }
            crate::link::hold::Seen::Ended { how, .. } => format!("the hold ended, {how}"),
            _ => "the hold cleared by a record of a later run".to_owned(),
        };
        if self.holds.observe(agent, seen) {
            tracing::info!("{agent}: {said}");
        }
        // **Admin's date** (Spec 2.12): the event's own time, and the
        // receipt's only where the record carries none.
        let at = event_time(&event).unwrap_or_else(|| {
            tracing::warn!("{agent}: an event carried no wall_ms, dated at receipt");
            Utc::now()
        });
        let observation = match kind.as_deref() {
            // A load event means the agent was admitted and stands idle;
            // its payload is the declared tuple the trace carries, the
            // declaration's digest among it.
            Some("load") if !behind => Some(Observation {
                load_state: Some("idle".into()),
                tuple: TupleWrite::Write(payload),
                at,
                source: "event",
                constituents: ConstituentsWrite::Keep,
                transition: TransitionWrite::End,
            }),
            Some("unload") if !behind => Some(Observation {
                load_state: Some("unloaded".into()),
                tuple: TupleWrite::Write(None),
                at,
                source: "event",
                constituents: ConstituentsWrite::Keep,
                transition: TransitionWrite::End,
            }),
            // **A turn's start and close refresh the load state** (Spec
            // 2.12): an unclean stop writes no `unload`, so a state from an
            // event can outlive its process, and these two keep it no older
            // than the agent's last turn. Same rules as a load: never from
            // behind the boundary, the event's own date, source `event`. A
            // turn says nothing of the tuple, so the row keeps its own.
            Some("turn.started") if !behind => Some(Observation {
                load_state: Some("active".into()),
                tuple: TupleWrite::Keep,
                at,
                source: "event",
                constituents: ConstituentsWrite::Keep,
                transition: TransitionWrite::Keep,
            }),
            Some("turn.closed") if !behind => Some(Observation {
                load_state: Some("idle".into()),
                tuple: TupleWrite::Keep,
                at,
                source: "event",
                constituents: ConstituentsWrite::Keep,
                transition: TransitionWrite::Keep,
            }),
            _ => None,
        };
        // **A lifecycle event enters the window only after its landing
        // succeeds**: landed first and then ingested, a failed write that
        // closes the connection would leave the event in the window and the
        // replay would ingest it a second time around the reconnect mark.
        // Every other event enters as it arrives.
        if let Some(observation) = observation
            && !self.land(agent, observation).await
        {
            return Err(event);
        }
        self.show_live(agent, event);
        Ok(())
    }

    /// **What the catch answers for a line or a report** (Spec 7.11): an
    /// event taken as the relay's are, and a frame for admin-con. The
    /// catch holds the line already, and no replay brings it again, so an
    /// event whose landing failed still enters the window. Whether a run's
    /// `end` was among them.
    async fn carry_catch(
        &self,
        agent: &AgentId,
        tx: &mpsc::Sender<ToClient>,
        outs: Vec<crate::link::catch::Out>,
    ) -> bool {
        let mut ended = false;
        for out in outs {
            match out {
                crate::link::catch::Out::Event(event) => {
                    if let Err(event) = self.take_event(agent, event).await {
                        tracing::warn!(
                            "{agent}: a caught event's landing failed; the event enters the window"
                        );
                        self.show_live(agent, event);
                    }
                }
                crate::link::catch::Out::Send(frame) => send(tx, frame).await,
                crate::link::catch::Out::Ended => ended = true,
            }
        }
        ended
    }

    /// The event into the agent's live window, where the window takes it.
    fn show_live(&self, agent: &AgentId, event: TraceEvent) {
        if crate::link::catch::is_shown_live(&event) {
            self.windows.ingest(agent.as_str(), event);
        }
    }

    /// Whether the row reads `unloaded` already; one the store cannot read
    /// now does not, so its `show` is asked.
    async fn reads_unloaded(&self, agent: &AgentId) -> bool {
        #[cfg(test)]
        self.pause_at(AskPoint::AtRunsEnd).await;
        matches!(self.store.agent(agent).await,
            Ok(Some(row)) if row.load_state.as_deref() == Some("unloaded"))
    }

    /// The catch, where the server keeps one.
    fn catch(&self) -> Option<crate::link::catch::Catch> {
        self.catch.read().unwrap().clone()
    }

    /// **The feed's next line, as the catch holds it** (Spec 7.11), none
    /// where the listener's catch is not open, and an error where the catalog
    /// cannot be read, which ends the connection, each said. The server always
    /// keeps a trace store (its default
    /// where the config names none), and its catch is open before its doors
    /// accept (`start_catching`), so only a listener a test starts with no
    /// catch meets none.
    async fn feed_next(&self, agent: &AgentId) -> Result<Option<ToClient>, &'static str> {
        let Some(catch) = self.catch() else {
            let summary = "admin-con carries the trace's feed and the server's catch is not open: the agent's trace is not caught, and the agent's service holds its lines".to_owned();
            tracing::error!("{agent}: {summary}");
            self.alerts.raise(Failure {
                raise: Raise {
                    agent: agent.clone(),
                    kind: AlertKind::DataAtRisk,
                    subject: "catch not open".to_owned(),
                    summary: summary.clone(),
                    detail: summary,
                    first: None,
                    options: Vec::new(),
                    source: "server",
                    once: false,
                },
                plane: "admin",
                principal: "server".to_owned(),
                outcome: "failed",
                reason: serde_json::json!({ "trace": "catch not open" }),
                once_granted: false,
            });
            return Ok(None);
        };
        match catch.next(agent).await {
            Ok(frame) => Ok(Some(frame)),
            Err(e) => {
                tracing::error!(
                    "{agent}: the catch's catalog could not be read, the feed's next line not sent: {e:#}"
                );
                Err(CATALOG_UNREAD)
            }
        }
    }

    /// Whether the store took the observation or ordered it below the one
    /// it holds; false only where the write failed.
    async fn land(&self, agent: &AgentId, observation: Observation) -> bool {
        // **A write that does not land leaves the row behind the agent**
        // (Spec 2.14), so what was read before it stands only once it has.
        let read = self.rest.overtaken(agent);
        #[cfg(test)]
        if self.fault_next_land.swap(false, Ordering::Relaxed) {
            tracing::error!("{agent}: a test fault made this store write fail");
            return false;
        }
        #[cfg(test)]
        if self.stall_next_land.swap(false, Ordering::Relaxed) {
            tracing::error!("{agent}: a test fault made this store write stall");
            std::future::pending::<()>().await;
        }
        let arrival = self.next_arrival();
        match self
            .store
            .land_observation(agent, &observation, self.epoch, arrival)
            .await
        {
            Ok(landed) => {
                if !landed {
                    tracing::debug!("{agent}: an observation ordered below the stored one");
                } else if let Some(state) = &observation.load_state {
                    let mut all = self.stood.lock().unwrap();
                    let stood = all.entry(agent.clone()).or_default();
                    let now = Some(tokio::time::Instant::now());
                    match state == "unloaded" {
                        true => stood.unloaded = now,
                        false => stood.ran = now,
                    }
                }
                self.rest.stands(agent, read);
                true
            }
            Err(e) => {
                tracing::error!("{agent}: an observation could not be landed: {e:#}");
                false
            }
        }
    }
}

#[cfg(test)]
mod names_tests {
    use super::*;

    /// **A talk's name is one that the gate takes** (Spec 8), whatever the
    /// run is called, and two runs have two.
    ///
    /// Perturbations: leave a character as it stands, or cut a long name.
    ///
    /// conforms: web-a-message-names-its-person-its-talk-and-its-run
    #[test]
    fn a_conversation_has_a_name_that_the_gate_takes() {
        let most = "a".repeat(CONVERSATION_MOST);
        for (run, name) in [
            (
                "2026-12-31T12:11:38.684Z-karl-9d",
                "2026-12-31T12.11.38.684Z-karl-9d",
            ),
            ("a b/c\u{e9}", "a.b.c."),
            (&most, &most),
        ] {
            assert_eq!(conversation_of(run), name);
        }
        let of = |last: &str| conversation_of(&format!("{most}{last}"));
        assert_eq!(of("b").len(), CONVERSATION_MOST);
        assert_ne!(of("b"), of("c"));
    }
}

#[cfg(test)]
mod bounded_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::task::Poll;

    /// A landing that records whether it was ever polled and answers at
    /// its first poll, as a single statement whose reply is already in.
    fn watched() -> (Arc<AtomicBool>, impl Future<Output = ()>) {
        let polled = Arc::new(AtomicBool::new(false));
        let seen = polled.clone();
        let landing = std::future::poll_fn(move |_| {
            seen.store(true, Ordering::Relaxed);
            Poll::Ready(())
        });
        (polled, landing)
    }

    /// **A landing handed a deadline already past is never polled** (Spec
    /// 7.2): a poll is where a single-statement write goes out, and one
    /// that went out commits whether or not its answer is waited for, so
    /// the bound refuses it before the first poll, at the deadline itself
    /// and at one long gone. No sleep races the deadline: it has passed
    /// before the bound is asked.
    ///
    /// Perturbation: read the clock after the landing is polled, as tokio's
    /// `timeout_at` reads its deadline, and the landing answers at that poll
    /// and the bound reads it as done. Perturbation: drop the clock and keep
    /// the timer alone, and a deadline at this very instant, which the timer
    /// rounds up to its next tick, lets the landing be polled.
    #[tokio::test]
    async fn a_landing_handed_a_deadline_already_past_is_never_polled() {
        let now = tokio::time::Instant::now();
        let gone = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        for deadline in [now, gone] {
            let (polled, landing) = watched();
            let (_close, mut close_rx) = watch::channel(false);
            let ended = bounded_at(landing, deadline, &mut close_rx).await;
            assert!(
                matches!(ended, Bounded::TimedOut),
                "a deadline already past ends the bound as timed out"
            );
            assert!(
                !polled.load(Ordering::Relaxed),
                "a landing past its deadline was polled, where its write could go out"
            );
        }
    }

    /// **A landing still waiting when its deadline comes is not polled
    /// again** (Spec 7.2): one waiting on the pool for a connection could
    /// otherwise take it at the timer's own wake and send its statement past
    /// the deadline. The landing never answers, so the bound ends only at
    /// its deadline, and the timer's wake is a poll at or past it by
    /// construction: no sleep races the deadline, and the verdict does not
    /// ride on how long the wait takes.
    ///
    /// Perturbation: read the deadline only at the first poll, or bound the
    /// landing with tokio's `timeout_at`, which polls the wrapped future
    /// before its deadline at every poll. The timer's wake polls the landing
    /// past its deadline.
    #[tokio::test]
    async fn a_landing_still_waiting_when_its_deadline_comes_is_not_polled_again() {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(20);
        let late = Arc::new(AtomicBool::new(false));
        let seen = late.clone();
        let landing = std::future::poll_fn(move |_| {
            if tokio::time::Instant::now() >= deadline {
                seen.store(true, Ordering::Relaxed);
            }
            Poll::<()>::Pending
        });
        let (_close, mut close_rx) = watch::channel(false);
        let ended = bounded_at(landing, deadline, &mut close_rx).await;
        assert!(matches!(ended, Bounded::TimedOut));
        assert!(
            !late.load(Ordering::Relaxed),
            "a landing was polled at or past its deadline, where its statement could go out"
        );
    }

    /// **A close standing at a poll ends the bound before the landing is
    /// polled**: a revocation, rotation or halt cuts the connection's store
    /// work where it finds it rather than letting one more statement go out.
    ///
    /// Perturbation: poll the landing before the close signal, and the
    /// landing answers and the bound reads it as done.
    #[tokio::test]
    async fn a_close_standing_at_a_poll_ends_the_bound_before_the_landing_is_polled() {
        let (polled, landing) = watched();
        let (close, mut close_rx) = watch::channel(false);
        close.send(true).unwrap();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        let ended = bounded_at(landing, deadline, &mut close_rx).await;
        assert!(matches!(ended, Bounded::Closed));
        assert!(!polled.load(Ordering::Relaxed));
    }

    /// The bound takes nothing from a landing with time left and no close:
    /// it is polled and its answer is the bound's.
    #[tokio::test]
    async fn a_landing_with_time_left_is_polled_and_its_answer_taken() {
        let (polled, landing) = watched();
        let (_close, mut close_rx) = watch::channel(false);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
        let ended = bounded_at(landing, deadline, &mut close_rx).await;
        assert!(matches!(ended, Bounded::Done(())));
        assert!(polled.load(Ordering::Relaxed));
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;

    use crate::test_hold::{CEILING, Hold};

    /// A transfer of `bytes` of a temporary file, with `transfers` and
    /// `reads` its semaphores, and no hold.
    fn transfer(
        bytes: usize,
        head_by: tokio::time::Instant,
        transfers: &Arc<tokio::sync::Semaphore>,
        reads: &Arc<tokio::sync::Semaphore>,
    ) -> (Transfer, oneshot::Receiver<TransferEnd>, tempfile::TempDir) {
        let dir = crate::test_dir::tempdir().unwrap();
        let at = dir.path().join("blob");
        let body: Vec<u8> = (0..bytes).map(|i| (i % 251) as u8).collect();
        std::fs::write(&at, &body).unwrap();
        let (done, ended) = oneshot::channel();
        let transfer = Transfer {
            head: b"{\"serving\":true}\n".to_vec(),
            head_by,
            head_hold: None,
            file: Arc::new(std::fs::File::open(&at).unwrap()),
            offset: 0,
            len: bytes as u64,
            reads: reads.clone(),
            first_read: None,
            read_hold: None,
            permit_wait: None,
            done,
            _permit: transfers.clone().try_acquire_owned().unwrap(),
            cut_at: None,
        };
        (transfer, ended, dir)
    }

    /// **A `serving` line whose deadline has passed is never written**
    /// (Spec 8.3; #258's third review): to a sink that takes every byte at
    /// its first poll, a transfer whose line's deadline passed before the
    /// writer ran writes nothing and ends `Late`; one whose deadline is
    /// ahead writes its line and every byte, `Complete`.
    ///
    /// Perturbation: bound the line by tokio's `timeout_at`, which polls the
    /// write before its timer, and the late line is written.
    #[tokio::test]
    async fn a_serving_line_past_its_deadline_is_never_written() {
        let transfers = Arc::new(tokio::sync::Semaphore::new(1));
        let reads = Arc::new(tokio::sync::Semaphore::new(1));
        let past = tokio::time::Instant::now() - Duration::from_millis(1);
        let (late, ended, _dir) = transfer(64, past, &transfers, &reads);
        let mut sink = Vec::new();
        write_transfer(&mut sink, late, Duration::from_secs(5)).await;
        assert_eq!(ended.await.unwrap().ended, Ended::Late);
        assert!(
            sink.is_empty(),
            "{} bytes written past the deadline",
            sink.len()
        );
        let ahead = tokio::time::Instant::now() + Duration::from_secs(5);
        let (timely, ended, _dir) = transfer(64, ahead, &transfers, &reads);
        let head = timely.head.clone();
        write_transfer(&mut sink, timely, Duration::from_secs(5)).await;
        assert_eq!(
            ended.await.unwrap(),
            TransferEnd {
                sent: 64,
                ended: Ended::Complete
            }
        );
        assert_eq!(sink.len(), head.len() + 64);
        assert_eq!(transfers.available_permits(), 1);
    }

    /// **One deadline covers the read permit's wait and the read** (the
    /// Planner's point 1 of 2026-11-30; synchronised in #258's fourth
    /// review): under a bound of two seconds, the one read permit is let go
    /// 1.2 s after the transfer is seen waiting for it, and its read, kept
    /// in its thread, is let go 1.2 s after it is seen reading, so each fits
    /// the bound and the two together pass it. The holds' lengths are
    /// floors: the fixed code ends at its deadline whatever they run to, and
    /// the perturbed code is caught unless a floor overruns by 800 ms. The
    /// ending decides what the read hold must show, never the reverse
    /// (#268's review), and never which `select!` branch won: `ReadStalled`
    /// means the read was handed to the blocking pool, so its arrival comes,
    /// though perhaps after the writer has ended, and is waited for;
    /// `ReadsHeld` means the permit's floor overran the deadline and no read
    /// was handed over, so none ever arrives. Neither streams whole.
    ///
    /// Perturbation: end a read past the deadline `ReadsHeld`, and the
    /// transfer whose read was handed over ends with the wrong word.
    ///
    /// Perturbation: give the wait and the read a bound each, and the
    /// transfer streams whole.
    #[tokio::test]
    async fn one_deadline_covers_the_permits_wait_and_the_read() {
        let transfers = Arc::new(tokio::sync::Semaphore::new(1));
        let reads = Arc::new(tokio::sync::Semaphore::new(1));
        let ahead = tokio::time::Instant::now() + CEILING;
        let held = reads.clone().try_acquire_owned().unwrap();
        let (mut t, ended, _dir) = transfer(64, ahead, &transfers, &reads);
        let (wait, read) = (Hold::new("permit wait"), Hold::new("read"));
        read.keep_all();
        t.permit_wait = Some(wait.clone());
        t.read_hold = Some(read.clone());
        let mut writing = tokio::spawn(async move {
            write_transfer(&mut Vec::new(), t, Duration::from_secs(2)).await;
        });
        wait.arrival(1).await;
        tokio::time::sleep(Duration::from_millis(1200)).await;
        drop(held);
        // The branch taken says nothing of the order: the read may be
        // reached and its deadline pass before this task runs again, both
        // branches then ready. A join result taken here is kept, never
        // awaited again.
        let joined = tokio::select! {
            () = read.arrival(1) => {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                None
            }
            joined = &mut writing => Some(joined),
        };
        read.open();
        match joined {
            Some(joined) => joined.unwrap(),
            None => writing.await.unwrap(),
        }
        let ended = ended.await.unwrap().ended;
        match ended {
            // Handed to the pool: the blocking thread counts its arrival
            // when it runs, which may be after the writer's deadline, so the
            // count is waited for and never read at one instant.
            Ended::ReadStalled => read.arrival(1).await,
            // No read handed over: the count is final, nothing to come.
            Ended::ReadsHeld => assert_eq!(read.arrived(), 0, "a read with no permit"),
            other => panic!("ended {other:?}, not at the one deadline"),
        }
    }

    /// **One deadline covers a chunk's read and its write** (#258's fourth
    /// review): under a bound of two seconds, the read, kept in its thread,
    /// is let go 1.2 s after it is seen reading, and the box reads nothing
    /// until 1.2 s after that, so the chunk's write waits on a full socket.
    /// The waits are floors, as in the test above. The transfer ends at the
    /// one deadline, never streaming whole.
    ///
    /// Perturbation: give the write a bound of its own, and the transfer
    /// streams whole.
    #[tokio::test]
    async fn one_deadline_covers_a_chunks_read_and_its_write() {
        let transfers = Arc::new(tokio::sync::Semaphore::new(1));
        let reads = Arc::new(tokio::sync::Semaphore::new(1));
        let ahead = tokio::time::Instant::now() + CEILING;
        let (mut t, ended, _dir) = transfer(64, ahead, &transfers, &reads);
        let read = Hold::new("read");
        read.keep_all();
        t.read_hold = Some(read.clone());
        // Room for the line alone, so the chunk's write waits for the box.
        let (mut on_box, mut socket) = tokio::io::duplex(t.head.len());
        let writing = tokio::spawn(async move {
            write_transfer(&mut socket, t, Duration::from_secs(2)).await;
        });
        read.arrival(1).await;
        tokio::time::sleep(Duration::from_millis(1200)).await;
        read.open();
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let reading = tokio::spawn(async move {
            let mut got = Vec::new();
            let _ = tokio::io::AsyncReadExt::read_to_end(&mut on_box, &mut got).await;
        });
        writing.await.unwrap();
        let _ = reading.await;
        let ended = ended.await.unwrap().ended;
        // Two endings stand, since no hold can show which side of the
        // deadline the read's release fell: the deadline starts at the
        // chunk's start, before the read is seen, and only a clock tells
        // whether the 1.2 s floor ran past it. Within it the write waits on
        // the full socket and ends `Stalled`; past it the read ends
        // `ReadStalled`. The perturbation streams whole either way.
        assert!(
            matches!(ended, Ended::Stalled | Ended::ReadStalled),
            "{ended:?}"
        );
    }

    /// **A stalled cache read ends its transfer at the bound** (Spec 8.3;
    /// #258's third review; synchronised in its fourth): with the first read
    /// kept in its thread until the test lets it go and the bound at 200 ms,
    /// the transfer ends `ReadStalled`, its transfer permit free, while the
    /// read's permit stays with the thread, so a second transfer finds none
    /// within its bound and ends `ReadsHeld`; a third, seen waiting for the
    /// permit under a bound past the test's ceiling, gets it once the read
    /// is let go and streams whole. A healthy file of three chunks streams
    /// whole under the 200 ms bound, which covers each chunk and never the
    /// file.
    ///
    /// Perturbations: read without the bound, and the first transfer waits
    /// on the kept read past the ceiling; wait for no permit, and the third
    /// ends `ReadsHeld`.
    #[tokio::test]
    async fn a_stalled_cache_read_ends_its_transfer_at_the_bound() {
        let transfers = Arc::new(tokio::sync::Semaphore::new(2));
        let reads = Arc::new(tokio::sync::Semaphore::new(1));
        let ahead = tokio::time::Instant::now() + 2 * CEILING;
        let bound = Duration::from_millis(200);
        let read = Hold::new("read");
        read.keep(1);
        let (mut stalled, ended, _dir) = transfer(64, ahead, &transfers, &reads);
        stalled.read_hold = Some(read.clone());
        let mut sink = Vec::new();
        tokio::time::timeout(CEILING, write_transfer(&mut sink, stalled, bound))
            .await
            .expect("the transfer waited on its kept read past the bound");
        assert_eq!(ended.await.unwrap().ended, Ended::ReadStalled);
        assert_eq!(
            transfers.available_permits(),
            2,
            "the transfer's permit is free"
        );
        assert_eq!(
            reads.available_permits(),
            0,
            "the stalled read holds its own"
        );
        let (next, ended, _dir) = transfer(64, ahead, &transfers, &reads);
        write_transfer(&mut Vec::new(), next, bound).await;
        assert_eq!(
            ended.await.unwrap().ended,
            Ended::ReadsHeld,
            "no read piles up"
        );
        // A transfer seen waiting for its permit gets it when the stalled
        // read returns, and streams whole (the code review of #258's third
        // round).
        let wait = Hold::new("permit wait");
        let (mut waits, ended, _dir) = transfer(64, ahead, &transfers, &reads);
        waits.permit_wait = Some(wait.clone());
        let writing = tokio::spawn(async move {
            write_transfer(&mut Vec::new(), waits, 2 * CEILING).await;
        });
        wait.arrival(1).await;
        read.open();
        writing.await.unwrap();
        assert_eq!(
            ended.await.unwrap().ended,
            Ended::Complete,
            "it waited for the permit"
        );
        assert_eq!(reads.available_permits(), 1);
        let bytes = 2 * TRANSFER_CHUNK + 1000;
        let (healthy, ended, _dir) = transfer(bytes, ahead, &transfers, &reads);
        let mut sink = Vec::new();
        write_transfer(&mut sink, healthy, bound).await;
        assert_eq!(
            ended.await.unwrap(),
            TransferEnd {
                sent: bytes as u64,
                ended: Ended::Complete
            }
        );
    }
}
