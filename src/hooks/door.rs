//! conforms: web-the-hooks-door-admits-the-configured-uids-alone
//! conforms: web-a-hooks-session-is-paired-by-its-agents-folder
//! conforms: web-one-path-holds-an-agent-column-or-hooks
//! conforms: web-a-hooks-session-asks-only-the-listed-asks
//! conforms: web-a-hooks-ask-is-audited-as-its-person
//! conforms: web-a-hooks-turns-provenance-is-the-servers-own-listing
//!
//! **The hooks' door** (Spec 2.17): one AF_UNIX stream socket. A connection
//! is admitted where the peer's uid, read by `SO_PEERCRED` at the accept,
//! is one `hooks_people` names and not one either drafts service answered
//! the server's dial from, its person known and enabled, and a slot free
//! (at most [`CONNECTIONS`], [`PER_UID`] of one uid); then one request line
//! is read within its bounds and one answer line written.
//!
//! **Every ask takes one order.** Its word, then its shape; then the
//! pairing, the folder's agent standing and the person holding a live grant
//! on it, each failure the one `not_paired` line and no record; then the
//! path, an acting ask under the column one refusal record; then the first
//! record, as the person by the method `hooks` with the session's claim,
//! the act, and its outcome.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Semaphore, watch};

use super::{
    ANSWER_BOUND, ASK_BOUND, ASKS, Answer, CONNECTIONS, HooksPerson, LISTED_EVERY, NOT_PAIRED,
    PER_UID, REQUEST_BOUND, Request, TYPED_ASK_BOUND, agent_of, is_session, notes,
};
use crate::claude::asks::{Answer as ServiceAnswer, Ask, ConsoleAsk, Listed};
use crate::claude::client::{Client, ServiceUids};
use crate::store::Store;
use crate::store::audit::{Principal, Target};
use crate::store::hooks::Path;
use crate::store::key::AgentId;
use crate::surfaces::reading::Seams;

/// Where the door reads the uids the drafts services answered from.
type Services = Box<dyn Fn() -> ServiceUids + Send + Sync>;

/// **The door**: what its asks read and write, whom it admits, and its
/// slots.
pub struct Door {
    pub(super) store: Store,
    pub(super) client: Client,
    /// The listener, its windows, the authority and the config, as the
    /// agent page's surfaces hold them: what the asks through admin-con
    /// and an install's gate-con step read.
    pub(super) seams: Seams,
    people: BTreeMap<u32, String>,
    drafts: PathBuf,
    services: Services,
    slots: Arc<Semaphore>,
    per_uid: Mutex<HashMap<u32, usize>>,
    turns: Mutex<HashMap<(u32, String), Instant>>,
}

impl Door {
    /// The door over the store, `weaver-claude`'s client and the agent
    /// page's seams, admitting `people`, pairing under `drafts`; the
    /// services' uids those this process's dials read.
    pub fn new(
        store: Store,
        client: Client,
        seams: Seams,
        people: &[HooksPerson],
        drafts: PathBuf,
    ) -> Arc<Door> {
        Door::with_services(
            store,
            client,
            seams,
            people,
            drafts,
            Box::new(crate::claude::client::service_uids),
        )
    }

    /// As [`Door::new`], the services' uids read from `services`: the seam
    /// a test drives, since its fake services run as its own uid.
    pub(crate) fn with_services(
        store: Store,
        client: Client,
        seams: Seams,
        people: &[HooksPerson],
        drafts: PathBuf,
        services: Services,
    ) -> Arc<Door> {
        Arc::new(Door {
            store,
            client,
            seams,
            people: people.iter().map(|p| (p.uid, p.person.clone())).collect(),
            drafts,
            services,
            slots: Arc::new(Semaphore::new(CONNECTIONS)),
            per_uid: Mutex::new(HashMap::new()),
            turns: Mutex::new(HashMap::new()),
        })
    }
}

/// **The door's socket bound at `path`**, as the services' are: a socket
/// left by an earlier start removed, anything else refused, the socket
/// 0660 so the door's group may connect, the peer's uid deciding.
pub fn bind(path: &std::path::Path) -> anyhow::Result<UnixListener> {
    crate::claude::service::bind(path)
}

/// **Connections served until `stop`.**
pub async fn serve(listener: UnixListener, door: Arc<Door>, mut stop: watch::Receiver<bool>) {
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    // **The connections are capped at the accept** (the
                    // Planner's round 1 on #507): past [`CONNECTIONS`] a
                    // connection is answered `busy` by a write that never
                    // waits and closed, and no task is spawned for it.
                    let Ok(slot) = Arc::clone(&door.slots).try_acquire_owned() else {
                        refuse_at_once(&stream, &busy());
                        continue;
                    };
                    let door = Arc::clone(&door);
                    tokio::spawn(async move { connection(stream, door, slot).await });
                }
                Err(e) => {
                    tracing::warn!("the hooks' door's accept failed: {e}");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            },
            _ = stop.changed() => break,
        }
    }
}

/// **A refusal written without waiting**, at the accept: one line into the
/// socket's buffer, which a new connection's has room for, or nothing.
fn refuse_at_once(stream: &UnixStream, answer: &Answer) {
    if let Ok(mut line) = serde_json::to_vec(answer) {
        line.push(b'\n');
        let _ = stream.try_write(&line);
    }
}

/// **What a connection holds while its ask acts**: its place among the
/// door's connections and among its uid's, both given back only when the
/// act ends, which may be after the connection has closed (Spec 2.17).
pub(crate) struct Held {
    _slot: tokio::sync::OwnedSemaphorePermit,
    _uid: UidSlot,
}

/// A uid's slot, given back when what holds it ends.
struct UidSlot {
    door: Arc<Door>,
    uid: u32,
}

impl Drop for UidSlot {
    fn drop(&mut self) {
        let mut held = self.door.per_uid.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = held.get_mut(&self.uid) {
            *n -= 1;
            if *n == 0 {
                held.remove(&self.uid);
            }
        }
    }
}

/// **One connection**: the peer named by the config and no service's, its
/// uid's slot, then its person read from the store, so the store is read
/// only for a connection that holds both slots (the Planner's round 1 on
/// #507); then one request read and one answer written.
async fn connection(
    mut stream: UnixStream,
    door: Arc<Door>,
    slot: tokio::sync::OwnedSemaphorePermit,
) {
    let uid = match stream.peer_cred() {
        Ok(cred) => cred.uid(),
        Err(e) => {
            tracing::warn!("a hooks connection's peer could not be read, so it is closed: {e}");
            return;
        }
    };
    // **The services' uids read again at each admission** of a uid the
    // config maps (CodeRabbit on #507), so a service moved to another
    // account since the last dial is refused as a service before it is
    // taken for a person.
    if door.people.contains_key(&uid) {
        door.client.probe().await;
    }
    let person = match named(&door, uid) {
        Ok(person) => person.to_owned(),
        Err(answer) => {
            write(&mut stream, &answer).await;
            return;
        }
    };
    let Some(uid_slot) = uid_slot(&door, uid) else {
        write(&mut stream, &busy()).await;
        return;
    };
    let held = Held {
        _slot: slot,
        _uid: uid_slot,
    };
    if let Err(answer) = enabled(&door, uid, &person).await {
        write(&mut stream, &answer).await;
        return;
    }
    let answer = match read_request(&mut stream).await {
        Ok(request) => {
            tracing::info!(ask = request.word(), uid, "a hooks ask");
            answer(&door, uid, &person, request, held).await
        }
        Err(answer) => answer,
    };
    write(&mut stream, &answer).await;
}

fn busy() -> Answer {
    Answer::refused(
        "busy",
        "the door holds as many connections as it serves, from this account or all",
    )
}

fn not_admitted() -> Answer {
    Answer::refused(
        "not_admitted",
        "this door admits the accounts its config names",
    )
}

/// **The peer named, or the answer that it is not** (Spec 2.17): a uid
/// either drafts service answered the server's dial from is refused
/// whatever the config says, and so is every uid until both services have
/// answered one, so no service's account is ever taken for a person; then
/// the uid must map to a person. Nothing here reads the store.
fn named(door: &Door, uid: u32) -> Result<&str, Answer> {
    let services = (door.services)();
    if !services.known() || services.every.contains(&uid) {
        tracing::warn!(
            uid,
            "a hooks connection was refused: a service's uid, or none known yet"
        );
        return Err(not_admitted());
    }
    let Some(person) = door.people.get(&uid) else {
        tracing::warn!(
            uid,
            "a hooks connection from a uid the config names not was refused"
        );
        return Err(not_admitted());
    };
    Ok(person)
}

/// **The named person known and enabled**, read from the store.
async fn enabled(door: &Door, uid: u32, person: &str) -> Result<(), Answer> {
    match door.store.person_enabled(person).await {
        Ok(true) => Ok(()),
        Ok(false) => {
            tracing::warn!(
                uid,
                "a hooks connection whose person is disabled or unknown was refused"
            );
            Err(not_admitted())
        }
        Err(e) => {
            tracing::error!("a hooks connection's person could not be read: {e:#}");
            Err(unavailable())
        }
    }
}

fn uid_slot(door: &Arc<Door>, uid: u32) -> Option<UidSlot> {
    let mut held = door.per_uid.lock().unwrap_or_else(|e| e.into_inner());
    let n = held.entry(uid).or_insert(0);
    if *n >= PER_UID {
        return None;
    }
    *n += 1;
    Some(UidSlot {
        door: Arc::clone(door),
        uid,
    })
}

/// **The agent's listing lock**, one per agent the door has listed, kept
/// for the process's life: the register bounds them.
pub(crate) fn listing_held(agent: &str) -> std::sync::Arc<tokio::sync::Mutex<()>> {
    static HELD: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
    > = std::sync::LazyLock::new(Default::default);
    HELD.lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(agent.to_owned())
        .or_default()
        .clone()
}

pub(super) fn unavailable() -> Answer {
    Answer::refused(
        "unavailable",
        "Weaver Web could not answer this ask now; the server's log says why",
    )
}

/// **One request line**, within [`REQUEST_BOUND`] and the read's bound:
/// its word first, so a word the door does not serve is `ask_unknown`
/// whatever else the line holds, then its shape.
async fn read_request(stream: &mut UnixStream) -> Result<Request, Answer> {
    let value = crate::claude::service::read_ask::<serde_json::Value>(stream, REQUEST_BOUND)
        .await
        .map_err(|r| Answer::refused(r.word, r.message))?;
    let word = value.get("ask").and_then(serde_json::Value::as_str);
    match word {
        Some(word) if ASKS.contains(&word) => {}
        _ => {
            return Err(Answer::refused(
                "ask_unknown",
                format!("the door serves {}, and no other ask", ASKS.join(", ")),
            ));
        }
    }
    serde_json::from_value::<Request>(value)
        .map_err(|_| Answer::refused("malformed", "the ask is not of its shape"))
}

/// **One answer line**, within [`ANSWER_BOUND`]: an answer past it is
/// answered as a refusal, never cut.
async fn write(stream: &mut UnixStream, answer: &Answer) {
    let fits = serde_json::to_vec(answer).is_ok_and(|line| line.len() < ANSWER_BOUND);
    if fits {
        crate::claude::service::write_answer(stream, answer).await;
    } else {
        let past = Answer::refused("too_large", "the answer passed the door's bound");
        crate::claude::service::write_answer(stream, &past).await;
    }
}

/// **One ask answered**, in the door's order (the module's header).
async fn answer(door: &Arc<Door>, uid: u32, person: &str, request: Request, held: Held) -> Answer {
    if !is_session(request.session()) {
        return Answer::refused(
            "malformed",
            "a session is Claude Code's identifier: letters, digits and -, at most 128",
        );
    }
    if let Err(answer) = request.judged() {
        return answer;
    }
    let not_paired = || Answer::refused("not_paired", NOT_PAIRED);
    let Some(agent) = agent_of(&door.drafts, request.cwd()) else {
        return not_paired();
    };
    let paired = async {
        Ok::<_, anyhow::Error>(
            door.store.agent_stands(&agent).await?
                && !door.store.roles_on(person, &agent).await?.is_empty(),
        )
    };
    match paired.await {
        Ok(true) => {}
        Ok(false) => return not_paired(),
        Err(e) => {
            tracing::error!("a hooks ask's pairing could not be read: {e:#}");
            return unavailable();
        }
    }
    let (path, closed) = match door.store.agent_path(&agent).await {
        Ok(held) => (held.path, held.closed.is_some()),
        Err(e) => {
            tracing::error!("a hooks ask's path could not be read: {e:#}");
            return unavailable();
        }
    };
    let principal = Principal::Hooks {
        person_id: person,
        session: request.session(),
    };
    let target = Target::Agent(agent.as_str());
    let action = format!("hooks {}", request.word());
    // **A listing, a `changes` or a refusal under the column comes at most
    // once in two seconds** from one uid for one agent and ask (the
    // Planner's review of #507), answered `too_soon` with no record, so a
    // looping process grows neither the turns nor the audit.
    // **A force-closed folder is acted on by no ask** (Spec 2.17): its
    // acting asks are refused `closed` as the column's are `not_this_path`.
    let refused_here = (path == Path::Column || closed) && request.acts();
    let refusal = if closed { "closed" } else { "not_this_path" };
    let bounded = request.lists() || matches!(request, Request::Changes { .. }) || refused_here;
    let key = if refused_here {
        format!("{refusal} {}", request.word())
    } else {
        request.word().to_owned()
    };
    if bounded && too_soon(door, uid, &agent, &key) {
        return Answer::refused(
            "too_soon",
            "a brief, a turn's end, a changes or an ask the column refuses comes at most once in two seconds for one agent",
        );
    }
    if refused_here {
        if let Err(e) = door
            .store
            .audit_refusal(principal, target, &action, refusal)
            .await
        {
            tracing::error!("a hooks ask's refusal record was not written: {e:#}");
            return unavailable();
        }
        return Answer::refused(
            refusal,
            if closed {
                notes::FORCE_CLOSED
            } else {
                notes::COLUMN_HOLDS
            },
        );
    }
    let first = match door.store.audit_first(principal, target, &action).await {
        Ok(first) => first,
        Err(e) => {
            tracing::error!("a hooks ask's first record was not written: {e:#}");
            return unavailable();
        }
    };
    // **An ask a person types from the shell is bounded by its own**, a
    // hook's by the hook's.
    let bound = match request {
        Request::Facts { .. }
        | Request::SaveLoop { .. }
        | Request::StageLoop { .. }
        | Request::StageRemoval { .. }
        | Request::StageWithdraw { .. } => TYPED_ASK_BOUND,
        _ => ASK_BOUND,
    };
    let acted = Asked {
        door: door.clone(),
        agent,
        person: person.to_owned(),
        uid,
        session: request.session().to_owned(),
        first,
        path,
        closed,
        unknown: std::sync::atomic::AtomicBool::new(false),
        failed: std::sync::atomic::AtomicBool::new(false),
    };
    // **The act and its outcome record run in a task of their own**, so a
    // bound that passes cuts no write that may have committed: the act's
    // row, its laying and its outcome stand as they ended, and the session
    // is told only that its answer did not come in time.
    let (handed, hand_over) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        // **The slots are held until the act ends** (the Planner's round 1
        // on #507), so an act running on past its bound still counts against
        // the door's connections and its uid's, and work is bounded with
        // them.
        let _held = held;
        let answer = acted.held_act(&request).await;
        // **The record says what came of the act** (the Planner's reviews of
        // #507 and #509): admin's refusal, a nonzero exit, and an act that
        // failed in part are no `ok`; an act whose fate is unknown takes no
        // outcome. **An answer stands on its outcome record** (CodeRabbit on
        // #507): where the record cannot be written and is not read back as
        // landed, the session is told the server failed, and what the act
        // did stands as it ended, never done again to mend the audit.
        let ok = answer.succeeded() && !acted.failed.load(std::sync::atomic::Ordering::SeqCst);
        let answer = if acted.unknown.load(std::sync::atomic::Ordering::SeqCst) {
            answer
        } else {
            match acted.door.store.audit_outcome(&acted.first, ok).await {
                Ok(_) => answer,
                Err(e) => {
                    tracing::error!(
                        "the outcome record of {} was not written: {e:#}",
                        acted.first
                    );
                    match acted.door.store.audit_outcome_landed(&acted.first).await {
                        Ok(true) => answer,
                        _ => unrecorded(),
                    }
                }
            }
        };
        let _ = handed.send(answer);
    });
    match tokio::time::timeout(bound, hand_over).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) => unavailable(),
        Err(_) => Answer::refused(
            "unavailable",
            format!(
                "the ask was not answered within {bound:?}; it runs on, and its outcome is recorded where its end is known"
            ),
        ),
    }
}

/// **Whether a `brief` or a `turn_ended` comes too soon** after the last of
/// the same ask from the same uid for the same agent, since each lists the
/// agent's folder (the Planner's round 1 on #507); one that does not is the
/// last from now.
fn too_soon(door: &Door, uid: u32, agent: &AgentId, ask: &str) -> bool {
    let mut turns = door.turns.lock().unwrap_or_else(|e| e.into_inner());
    let now = Instant::now();
    // The map is kept to the asks of the last bound, so it holds at most
    // one entry per uid, agent and ask asked in it.
    turns.retain(|_, at| now.duration_since(*at) < LISTED_EVERY);
    let key = (uid, format!("{} {ask}", agent.as_str()));
    if turns.contains_key(&key) {
        return true;
    }
    turns.insert(key, now);
    false
}

/// **An act whose outcome could not be recorded**: what it did stands, and
/// the session is told the server failed.
fn unrecorded() -> Answer {
    Answer::refused(
        "unavailable",
        "Weaver Web could not record this ask's outcome; what it did stands, and the server's log says why",
    )
}

/// An ask past its first record: what its act reads.
pub(super) struct Asked {
    pub(super) door: Arc<Door>,
    pub(super) agent: AgentId,
    pub(super) person: String,
    pub(super) uid: u32,
    pub(super) session: String,
    pub(super) first: String,
    pub(super) path: Path,
    /// **Whether an admin force-closed the folder** (Spec 2.17): `brief`
    /// and `changes` give one line and list nothing.
    pub(super) closed: bool,
    /// **Whether the act's fate is unknown** (the Planner's review of
    /// #509): a write whose commit was sent and never answered, or a verb
    /// sent and never answered, may stand, so the door's record of the ask
    /// takes no outcome, as Spec 2.13 has it for a cut write.
    pub(super) unknown: std::sync::atomic::AtomicBool,
    /// **Whether the act failed in part** though it answers: a `brief`
    /// whose folder could not be listed, a `changes` whose facts were not
    /// laid again (the Planner's review of #507). Its outcome is `failed`.
    pub(super) failed: std::sync::atomic::AtomicBool,
}

impl Asked {
    /// **An acting ask runs under the agent's reservation, its path judged
    /// again under it** (CodeRabbit and the Planner's reviews of #507 and
    /// #509): the reservation a switch holds over its whole act and a
    /// column's send holds from its lay to its run's answer, so no switch
    /// commits between the door's read of `hooks` and the act's landing, and
    /// a switch to `column` that committed first refuses the act
    /// `not_this_path`. `brief` and `changes` answer under either path; a
    /// `changes` takes it for its laying alone (#512).
    async fn held_act(&self, request: &Request) -> Answer {
        if !request.acts() {
            return self.act(request).await;
        }
        match self.reserved_under_hooks().await {
            Ok(_held) => self.act(request).await,
            Err(answer) => answer,
        }
    }

    /// **The agent's reservation, held with the path and the mark read
    /// again under it**, or the refusal that stands instead.
    async fn reserved_under_hooks(&self) -> Result<tokio::sync::OwnedMutexGuard<()>, Answer> {
        let reservation = crate::surfaces::claude_code::reserved(self.agent.as_str());
        let held = reservation.lock_owned().await;
        // **A waiting switch goes first** (the Planner's review of #509): an
        // act that gets the lock while a person's switch waits for it lets
        // it go at once, so at most the act already holding it is ahead of
        // the switch.
        if crate::surfaces::claude_code::a_switch_waits(self.agent.as_str()) {
            drop(held);
            return Err(Answer::refused("busy", notes::SWITCH_WAITS));
        }
        match self.door.store.agent_path(&self.agent).await {
            Ok(now) if now.closed.is_some() => Err(Answer::refused("closed", notes::FORCE_CLOSED)),
            Ok(now) if now.path == Path::Hooks => Ok(held),
            Ok(_) => Err(Answer::refused("not_this_path", notes::COLUMN_HOLDS)),
            Err(e) => {
                tracing::error!("a hooks ask's path could not be read again: {e:#}");
                Err(unavailable())
            }
        }
    }

    /// The act's fate is unknown: the door's record takes no outcome.
    pub(super) fn fate_unknown(&self) {
        self.unknown
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The act failed in part: its outcome is `failed`.
    pub(super) fn failed_in_part(&self) {
        self.failed.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    async fn act(&self, request: &Request) -> Answer {
        match request {
            Request::Brief { .. } => self.brief().await,
            Request::Changes { .. } => self.changes().await,
            Request::TurnEnded { .. } => self.turn_ended().await,
            Request::SaveLoop { path, expected, .. } => self.save_loop(path, expected).await,
            Request::StageLoop {
                name, cap, version, ..
            } => self.stage_loop(name, *cap, version).await,
            Request::StageRemoval { name, .. } => self.stage_removal(name).await,
            Request::StageWithdraw { name, .. } => self.stage_withdraw(name).await,
            Request::Facts { .. } => self.facts().await,
        }
    }

    /// **The agent's folder listed** through `weaver-claude`, or why not.
    async fn listing(&self) -> Result<Listed, String> {
        let ask = ConsoleAsk::Claude(Ask::List {
            agent: self.agent.as_str().to_owned(),
        });
        match self.door.client.ask(&ask).await {
            Ok(ServiceAnswer::Listed(listed)) => Ok(listed),
            Ok(ServiceAnswer::Refused { word, message }) => Err(format!("{word}: {message}")),
            Ok(_) => Err("the service answered with another kind of answer".to_owned()),
            Err(unanswered) => Err(unanswered.to_string()),
        }
    }

    /// **The folder listed and the listing recorded under the agent's
    /// listing lock** (CodeRabbit on #507): two asks for one agent list and
    /// record one after the other, so an older listing never commits after
    /// a newer one and stands as the baseline. The server is the door's one
    /// process, so the lock is its own. A listing that failed records
    /// nothing; the record's result is `None` then.
    async fn listed_and_recorded(
        &self,
        asked: &str,
    ) -> (Result<Listed, String>, Option<anyhow::Result<bool>>) {
        let lock = listing_held(self.agent.as_str());
        let _held = lock.lock().await;
        let listed = self.listing().await;
        let recorded = match &listed {
            Ok(listed) => Some(self.recorded(listed, asked).await),
            Err(_) => None,
        };
        (listed, recorded)
    }

    /// **The listing recorded** as a hooks turn's row where it moved
    /// anything since the agent's last: whether a row was written.
    async fn recorded(&self, listed: &Listed, asked: &str) -> anyhow::Result<bool> {
        Ok(self
            .door
            .store
            .hooks_turn_record(
                &self.agent,
                &self.person,
                &self.session,
                asked,
                &self.first,
                &listed.files,
                listed.cut,
            )
            .await?
            .is_some())
    }

    async fn name(&self) -> String {
        match self.door.store.agent(&self.agent).await {
            Ok(Some(row)) => row.name,
            _ => self.agent.as_str().to_owned(),
        }
    }

    /// **Whether an admin force-closed the folder, read again** (the
    /// Planner's review of #519): `brief` takes no reservation, so a
    /// force-close may commit after the ask's first read of the mark. It
    /// reads it again just before it lists the folder, and answers the
    /// closed line where it stands. A force-close that commits after this
    /// read meets at most the one listing already asked, which the
    /// service's account makes and which gives the operator's account
    /// nothing, the folder's own entry being gone.
    async fn closed_by_now(&self) -> Result<bool, Answer> {
        match self.door.store.agent_path(&self.agent).await {
            Ok(held) => Ok(held.closed.is_some()),
            Err(e) => {
                tracing::error!("a hooks ask's path could not be read again: {e:#}");
                Err(unavailable())
            }
        }
    }

    /// **`brief`** (Spec 2.17): under the column, its one line; under
    /// hooks, the agent's folder checked first by the server's own listing,
    /// which is recorded, then what the session is given. A force-closed
    /// folder is given its one line and never listed, the mark read at the
    /// ask's first read and again just before the listing.
    async fn brief(&self) -> Answer {
        let name = self.name().await;
        if self.closed {
            return Answer::Brief {
                text: notes::closed_line(&name),
            };
        }
        if self.path == Path::Column {
            return Answer::Brief {
                text: notes::column_line(&name),
            };
        }
        match self.closed_by_now().await {
            Ok(false) => {}
            Ok(true) => {
                return Answer::Brief {
                    text: notes::closed_line(&name),
                };
            }
            Err(answer) => return answer,
        }
        let (listed, recorded) = self.listed_and_recorded("brief").await;
        // **A listing the server could not record is no brief** (CodeRabbit
        // on #507): the session is told the store did not answer, as
        // `turn_ended` tells it, and the ask's outcome is not `ok`.
        if let Some(Err(e)) = recorded {
            tracing::error!("a hooks brief's listing was not recorded: {e:#}");
            return unavailable();
        }
        if listed.is_err() {
            self.failed_in_part();
        }
        let service = (self.door.services)().claude;
        // **The agent's requests, listed** (Spec 2.17): a read that fails is
        // said in the brief, which fails in part.
        let store = &self.door.store;
        let requests = match store
            .loop_requests_listed(&self.agent, notes::ENDED_MOST)
            .await
        {
            Ok(listed) => Ok(listed),
            Err(e) => {
                tracing::error!("a hooks brief's requests were not read: {e:#}");
                self.failed_in_part();
                Err("the store did not answer".to_owned())
            }
        };
        Answer::Brief {
            text: notes::brief(&notes::Folder {
                name: &name,
                agent: self.agent.as_str(),
                operator: self.uid,
                service,
                listed: listed.as_ref().map_err(String::as_str),
                requests: requests
                    .as_ref()
                    .map(|(open, ended)| (open.as_slice(), ended.as_slice()))
                    .map_err(String::as_str),
            }),
        }
    }

    /// **`changes`** (Spec 2.17): under the column, its one line; under
    /// hooks, nothing where nothing moved since this session's last ask,
    /// else `reference/facts.md` laid again and what moved named. A
    /// force-closed folder is given its one line and nothing is laid in
    /// it. The laying runs under the agent's reservation, the path and the
    /// mark read again there (#512).
    async fn changes(&self) -> Answer {
        if self.closed {
            return Answer::Changes {
                text: notes::closed_line(&self.name().await),
            };
        }
        if self.path == Path::Column {
            return Answer::Changes {
                text: notes::column_line(&self.name().await),
            };
        }
        let since = match self
            .door
            .store
            .hooks_last_asked(&self.session, &self.person, &self.agent, &self.first)
            .await
        {
            Ok(Some(since)) => since,
            Ok(None) => {
                return Answer::Changes {
                    text: String::new(),
                };
            }
            Err(e) => {
                tracing::error!("a hooks session's last ask could not be read: {e:#}");
                return unavailable();
            }
        };
        let store = &self.door.store;
        // The acts and the ended requests are read one past the bound, which
        // says whether more moved.
        let past = notes::ACTS_MOST + 1;
        let read = async {
            Ok::<_, anyhow::Error>((
                store.hooks_moved_since(&self.agent, since, past).await?,
                store
                    .loop_tries(&self.agent, Some(since), notes::ACTS_MOST, false)
                    .await?,
                store
                    .loop_requests_ended_since(&self.agent, since, past)
                    .await?,
            ))
        };
        let (mut acts, (tries, older), mut ended) = match read.await {
            Ok(read) => read,
            Err(e) => {
                tracing::error!("what moved for a hooks session could not be read: {e:#}");
                return unavailable();
            }
        };
        let most = usize::try_from(notes::ACTS_MOST).unwrap_or(0);
        let more = older || acts.len() > most || ended.len() > most;
        acts.truncate(most);
        ended.truncate(most);
        // **A file that shuts out the service is said at each prompt** until
        // it is fixed, read from the last listing, so no listing runs here.
        let shut_out = match self.door.store.hooks_last_listing(&self.agent).await {
            Ok(listing) => listing
                .unwrap_or_default()
                .iter()
                .any(|f| f.kind == crate::claude::asks::ListedKind::Unreadable),
            Err(e) => {
                tracing::warn!("a hooks agent's last listing was not read: {e:#}");
                false
            }
        };
        let moved = notes::Moved {
            acts: &acts,
            tries: &tries,
            ended: &ended,
            more,
            shut_out,
        };
        if !moved.any() {
            return Answer::Changes {
                text: if shut_out {
                    notes::SHUT_OUT.to_owned()
                } else {
                    String::new()
                },
            };
        }
        // **The laying takes the agent's reservation, as `facts` does**
        // (#512), so no switch or force-close commits between the path's
        // read and the laying. A switch that waits for it leaves the note
        // unlaid, and what moved is still named.
        let laid = match self.reserved_under_hooks().await {
            Ok(_held) => match self.facts().await {
                Answer::Facts { .. } => None,
                Answer::Refused { message, .. } => Some(message),
                _ => Some("the facts were not laid".to_owned()),
            },
            Err(Answer::Refused { word, message }) if word == "busy" => Some(message),
            Err(Answer::Refused { word, .. }) if word == "closed" => {
                return Answer::Changes {
                    text: notes::closed_line(&self.name().await),
                };
            }
            Err(Answer::Refused { word, .. }) if word == "not_this_path" => {
                return Answer::Changes {
                    text: notes::column_line(&self.name().await),
                };
            }
            Err(answer) => return answer,
        };
        if laid.is_some() {
            self.failed_in_part();
        }
        let load = crate::cycle::Reader::new(self.door.seams.windows.clone())
            .latest_load(self.agent.as_str());
        Answer::Changes {
            text: notes::changes(&moved, load.as_ref(), laid.as_deref()),
        }
    }

    /// **`turn_ended`** (Spec 2.17): the agent's folder listed and the
    /// difference from its last listing recorded as the turn's row.
    async fn turn_ended(&self) -> Answer {
        match self.listed_and_recorded("turn_ended").await {
            (Err(why), _) => {
                tracing::warn!("a hooks turn's folder was not listed: {why}");
                Answer::refused("unavailable", format!("the folder was not listed: {why}"))
            }
            (Ok(_), Some(Ok(recorded))) => Answer::TurnEnded { recorded },
            (Ok(_), Some(Err(e))) => {
                tracing::error!("a hooks turn's row was not written: {e:#}");
                unavailable()
            }
            (Ok(_), None) => unavailable(),
        }
    }

    /// **`facts`** (Spec 2.17): `reference/facts.md` laid read only through
    /// `weaver-claude`'s `lay_reference`, then `state/` by `lay_state`.
    async fn facts(&self) -> Answer {
        let note = match notes::facts(
            &self.door.store,
            &self.door.seams.windows,
            &self.agent,
            &self.name().await,
        )
        .await
        {
            Ok(note) => note,
            Err(e) => {
                tracing::error!("a hooks facts note could not be read: {e:#}");
                return unavailable();
            }
        };
        let ask = ConsoleAsk::Claude(Ask::LayReference {
            agent: self.agent.as_str().to_owned(),
            name: notes::FACTS_FILE.to_owned(),
            text: note,
        });
        let (path, size, sha256) = match self.door.client.ask(&ask).await {
            Ok(ServiceAnswer::Referenced {
                path, size, sha256, ..
            }) => (path, size, sha256),
            Ok(ServiceAnswer::Refused { word, message }) => {
                return Answer::refused(&word, message);
            }
            Ok(_) => {
                return Answer::refused(
                    "unavailable",
                    "the service answered with another kind of answer",
                );
            }
            Err(unanswered) => return Answer::refused("unavailable", unanswered.to_string()),
        };
        if let Err(why) = crate::surfaces::claude_code::lay_state(
            &self.door.store,
            &self.door.client,
            self.agent.as_str(),
        )
        .await
        {
            tracing::warn!("a hooks facts ask's state was not laid: {why}");
            return Answer::refused(
                "unavailable",
                "reference/facts.md was laid and the agent's prepared state was not laid in state/",
            );
        }
        Answer::Facts { path, size, sha256 }
    }
}
