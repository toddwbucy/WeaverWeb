//! admin-con against a fake trace relay serving a temporary trace file
//! (`fake_relay`) and the real listener, with the fake weaver-admin service
//! (`fake_service`) behind admin-con's real client of it where a verb must
//! run, and against a fake server where the real one cannot be made to ask
//! outside the ceiling. No agent is reached and no verb is invoked for
//! real.

use super::admin_con::{self, AdminConConfig, Invoker, NoVerbs};
use super::admin_service::{LogEvent, Purpose, word};
use super::client::{Backoff, LinkStatus};
use super::client_tests::{FAST, FakeServer};
use super::entries::Entries;
use super::fake_relay::FakeRelay;
use super::fake_service::{Act, FakeService, Script};
use super::frames::{FromClient, Line, Plane, Principal, ToClient, VerbFault, VerbOutcome};
use super::listener::{Listener, VerbError};
use super::relay::Dial;
use super::service_invoker::ServiceInvoker;
use super::tests::{Lab, SILENCE, SOON, lab_config, operator, saved_install};
use crate::store::AgentId;
use crate::traceview::TraceEvent;
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// Long enough for anything admin-con would wrongly send to have arrived.
const SETTLE: Duration = Duration::from_millis(400);

/// A person's identity a fake server's ask frame names: a claim the box
/// never reads (Spec 8).
const ADA: &str = "pe-00000000000000ad";

/// The stop's grace in these tests, where the service's default covers a
/// load at the box's bound and would hold every stop for minutes.
pub(super) const GRACE: Duration = Duration::from_secs(5);

/// A trace file in a temporary directory, the fake relay that serves it,
/// and the fake weaver-admin service whose trace connections splice to
/// that relay: the door admin-con reads it through.
pub(super) struct Trace {
    _dir: tempfile::TempDir,
    pub(super) path: PathBuf,
    pub(super) relay: FakeRelay,
    /// The fake service the trace is opened on.
    pub(super) service: FakeService,
    /// The service's socket, the config's `admin_socket`.
    pub(super) socket: PathBuf,
}

/// One trace record: its kind, and `n` in its payload to tell events apart.
pub(super) fn record(n: u64, kind: &str) -> String {
    format!(
        "{}\n",
        json!({
            "kind": kind, "run": "run-1", "wall_ms": 1_790_000_000_000i64 + n as i64,
            "payload": {"n": n, "declaration": format!("sha-{n}")}
        })
    )
}

impl Trace {
    /// An empty trace whose relay runs: the door open.
    pub(super) fn new() -> Self {
        Self::with(|relay| relay)
    }

    /// An empty trace whose relay is shaped by `shape` and runs.
    pub(super) fn with(shape: impl FnOnce(FakeRelay) -> FakeRelay) -> Self {
        let mut trace = Self::closed_with(shape);
        trace.relay.start();
        trace
    }

    /// An empty trace whose relay does not run: the door closed.
    pub(super) fn closed() -> Self {
        Self::closed_with(|relay| relay)
    }

    fn closed_with(shape: impl FnOnce(FakeRelay) -> FakeRelay) -> Self {
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("trace.ndjson");
        std::fs::write(&path, "").unwrap();
        let relay = shape(FakeRelay::new(&path));
        let service = FakeService::start(&["show"], "idle");
        service.with(|s| s.relay = Some(relay.socket.clone()));
        let socket = service.socket.clone();
        // Beside the socket, where `installed` names it.
        Self {
            _dir: dir,
            path,
            relay,
            service,
            socket,
        }
    }

    fn append_raw(&self, bytes: &[u8]) {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.path)
            .unwrap();
        f.write_all(bytes).unwrap();
        f.sync_all().unwrap();
    }

    pub(super) fn append(&self, n: u64, kind: &str) {
        self.append_raw(record(n, kind).as_bytes());
    }

    fn len(&self) -> u64 {
        std::fs::metadata(&self.path).unwrap().len()
    }
}

/// One scripted invocation, as the fake service runs it.
#[derive(Default)]
pub(super) struct Step {
    pub(super) delay: Duration,
    /// Written to the trace file before the snapshot, as admin would have
    /// written it just ahead of the invocation.
    pub(super) first_append: Option<(PathBuf, String)>,
    /// Written to the trace file after the snapshot, as admin would while
    /// the verb ran.
    pub(super) then_append: Option<(PathBuf, String)>,
    pub(super) then_state: Option<String>,
}

/// Append one line to a file and sync it.
fn append_line(path: &Path, line: &str) {
    let mut f = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    f.write_all(line.as_bytes()).unwrap();
    f.sync_all().unwrap();
}

/// **The fake weaver-admin service, and admin-con's real client of it**
/// (`link::fake_service`, `link::service_invoker`): the service grants a
/// configured set, answers `show` with the state it holds as the verb
/// starts, and records what ran; admin-con's verbs reach it over its
/// socket exactly as they reach the box's.
pub(super) struct Service {
    pub(super) fake: FakeService,
    invoker: ServiceInvoker,
}

impl Service {
    pub(super) fn new(grants: &[&str], state: &str) -> Arc<Self> {
        let fake = FakeService::start(grants, state);
        let invoker = ServiceInvoker::new(&fake.socket, "karl", admin_con::VERB_BOUND);
        Arc::new(Self { fake, invoker })
    }

    /// The next `n` runs of `show` answer `in_transition`.
    pub(super) fn in_transition_for(&self, n: usize) {
        self.fake.with(|s| s.in_transition = n);
    }

    fn fail(&self, verb: &str) {
        self.fake.with(|s| s.fails = Some(verb.to_owned()));
    }

    pub(super) fn slow(&self, verb: &str, delay: Duration) {
        self.fake.with(|s| s.slow = Some((verb.to_owned(), delay)));
    }

    pub(super) fn script(&self, step: Step) {
        let mut script = Script::of(None, Act::State);
        script.delay = step.delay;
        script.then_state = step.then_state;
        script.before = step
            .first_append
            .map(|(path, line)| Box::new(move || append_line(&path, &line)) as _);
        script.after = step
            .then_append
            .map(|(path, line)| Box::new(move || append_line(&path, &line)) as _);
        self.fake.script(script);
    }

    pub(super) fn set_state(&self, state: &str) {
        self.fake.with(|s| s.show_state = state.to_owned());
    }

    /// The verbs the service ran, in order.
    pub(super) fn ran(&self) -> Vec<String> {
        self.fake
            .with(|s| s.ran.iter().map(|(verb, _)| verb.clone()).collect())
    }
}

impl Invoker for Service {
    fn attach(&self, entries: &crate::link::entries::Entries) {
        self.invoker.attach(entries);
    }

    fn speaks_loop(&self) -> bool {
        self.invoker.speaks_loop()
    }

    fn speaks_gate(&self) -> bool {
        self.invoker.speaks_gate()
    }

    fn speaks_prompt(&self) -> bool {
        self.invoker.speaks_prompt()
    }

    fn speaks_check(&self) -> bool {
        self.invoker.speaks_check()
    }

    fn speaks_seed(&self) -> bool {
        self.invoker.speaks_seed()
    }

    async fn seed_state(
        &self,
        agent: &str,
        sha256: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::seed_state(&self.invoker, agent, sha256, bytes, principal).await
    }

    fn speaks_move(&self) -> bool {
        self.invoker.speaks_move()
    }

    async fn lay_schema(
        &self,
        agent: &str,
        sha256: &str,
        version: u64,
        origin: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::lay_schema(
            &self.invoker,
            agent,
            sha256,
            version,
            origin,
            bytes,
            principal,
        )
        .await
    }

    async fn install_state(
        &self,
        agent: &str,
        sha256: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::install_state(&self.invoker, agent, sha256, bytes, principal).await
    }

    fn speaks_hold(&self) -> bool {
        self.invoker.speaks_hold()
    }

    async fn held_turn(
        &self,
        agent: &str,
        answer: super::admin_service::HeldAnswer,
        run: &str,
        turn: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::held_turn(&self.invoker, agent, answer, run, turn, principal).await
    }

    async fn install_tables(
        &self,
        agent: &str,
        sha256: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::install_tables(&self.invoker, agent, sha256, bytes, principal).await
    }

    fn speaks_conversation(&self) -> bool {
        self.invoker.speaks_conversation()
    }

    async fn set_conversation(
        &self,
        agent: &str,
        channel: u64,
        conversation: Option<&str>,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::set_conversation(&self.invoker, agent, channel, conversation, principal).await
    }

    fn speaks_named(&self) -> bool {
        self.invoker.speaks_named()
    }

    async fn install_named_loop(
        &self,
        agent: &str,
        name: &str,
        max_decodes: Option<u64>,
        sha256: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::install_named_loop(
            &self.invoker,
            agent,
            name,
            max_decodes,
            sha256,
            bytes,
            principal,
        )
        .await
    }

    async fn read_named_loop(
        &self,
        agent: &str,
        name: &str,
        principal: &Principal,
    ) -> Result<super::service_invoker::LoopRead, VerbFault> {
        Invoker::read_named_loop(&self.invoker, agent, name, principal).await
    }

    async fn list_loops(
        &self,
        agent: &str,
        principal: &Principal,
    ) -> Result<super::service_invoker::LoopsRead, VerbFault> {
        Invoker::list_loops(&self.invoker, agent, principal).await
    }

    async fn remove_loop(
        &self,
        agent: &str,
        name: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::remove_loop(&self.invoker, agent, name, principal).await
    }

    async fn check_model(
        &self,
        agent: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::check_model(&self.invoker, agent, principal).await
    }

    async fn install_prompt(
        &self,
        agent: &str,
        sha256: &str,
        bytes: &[u8],
        moves: bool,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::install_prompt(&self.invoker, agent, sha256, bytes, moves, principal).await
    }

    async fn read_prompt(
        &self,
        agent: &str,
        principal: &Principal,
    ) -> Result<super::service_invoker::PromptRead, VerbFault> {
        Invoker::read_prompt(&self.invoker, agent, principal).await
    }

    async fn save_points(
        &self,
        agent: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::save_points(&self.invoker, agent, principal).await
    }

    async fn restore_named(
        &self,
        agent: &str,
        save_point: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::restore_named(&self.invoker, agent, save_point, principal).await
    }

    async fn gate_request(
        &self,
        agent: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::gate_request(&self.invoker, agent, principal).await
    }

    async fn gate_adopt(
        &self,
        agent: &str,
        sha256: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::gate_adopt(&self.invoker, agent, sha256, bytes, principal).await
    }

    async fn install_loop(
        &self,
        agent: &str,
        sha256: &str,
        bytes: &[u8],
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        Invoker::install_loop(&self.invoker, agent, sha256, bytes, principal).await
    }

    async fn read_loop(
        &self,
        agent: &str,
        principal: &Principal,
    ) -> Result<super::service_invoker::LoopRead, VerbFault> {
        Invoker::read_loop(&self.invoker, agent, principal).await
    }

    async fn grants(&self) -> anyhow::Result<Vec<String>> {
        self.invoker.grants().await
    }

    async fn run(
        &self,
        agent: &str,
        verb: &str,
        principal: &Principal,
    ) -> Result<VerbOutcome, VerbFault> {
        self.invoker.run(agent, verb, principal).await
    }
}

/// admin-con run in-process.
pub(super) struct Running {
    stop: watch::Sender<bool>,
    status: watch::Receiver<LinkStatus>,
    task: JoinHandle<anyhow::Result<()>>,
}

impl Running {
    pub(super) fn start<I: Invoker>(cfg: AdminConConfig, invoker: Arc<I>) -> Self {
        Self::start_with(cfg, invoker, FAST)
    }

    fn start_with<I: Invoker>(cfg: AdminConConfig, invoker: Arc<I>, backoff: Backoff) -> Self {
        Self::launch(cfg, invoker, None, backoff)
    }

    /// From the installed config at its path, re-read at a capped retry.
    fn from_file(path: &Path) -> Self {
        Self::launch(config(path), Arc::new(NoVerbs), Some(path.to_owned()), FAST)
    }

    /// As the binary runs it: `admin_con::run_as_configured`, whose invoker the config
    /// chooses (Spec 7.2).
    fn serving(cfg: AdminConConfig) -> Self {
        let (stop, shutdown) = watch::channel(false);
        let (status_tx, status) = watch::channel(LinkStatus::default());
        let task = tokio::spawn(async move {
            admin_con::run_as_configured(cfg, None, FAST, shutdown, &status_tx).await
        });
        Self { stop, status, task }
    }

    fn launch<I: Invoker>(
        cfg: AdminConConfig,
        invoker: Arc<I>,
        source: Option<PathBuf>,
        backoff: Backoff,
    ) -> Self {
        let (stop, shutdown) = watch::channel(false);
        let (status_tx, status) = watch::channel(LinkStatus::default());
        let task = tokio::spawn(async move {
            admin_con::run(cfg, invoker, source, backoff, shutdown, &status_tx).await
        });
        Self { stop, status, task }
    }

    pub(super) fn status(&self) -> LinkStatus {
        self.status.borrow().clone()
    }

    pub(super) async fn wait(
        &mut self,
        what: &str,
        cond: impl Fn(&LinkStatus) -> bool,
    ) -> LinkStatus {
        self.wait_for(SOON, what, cond).await
    }

    /// As `wait`, for up to `bound`.
    pub(super) async fn wait_for(
        &mut self,
        bound: Duration,
        what: &str,
        cond: impl Fn(&LinkStatus) -> bool,
    ) -> LinkStatus {
        let reached = tokio::time::timeout(bound, self.status.wait_for(|s| cond(s)))
            .await
            .ok()
            .and_then(|r| r.ok().map(|s| s.clone()));
        match reached {
            Some(s) => s,
            None => panic!("admin-con never reached {what}: {:?}", self.status()),
        }
    }

    pub(super) async fn stop(self) {
        let _ = self.stop.send(true);
        tokio::time::timeout(SOON * 2, self.task)
            .await
            .expect("admin-con stops on shutdown")
            .unwrap()
            .unwrap();
    }
}

/// An agent registered by the verbs, and its admin config as `register`
/// wrote it with `admin_socket` (and a backfill bound, where given)
/// added.
pub(super) async fn installed(
    lab: &Lab,
    socket: &Path,
    out: &Path,
    backfill: Option<u64>,
) -> (AgentId, PathBuf) {
    installed_as(lab, "karl", socket, out, backfill).await
}

async fn installed_as(
    lab: &Lab,
    name: &str,
    socket: &Path,
    out: &Path,
    backfill: Option<u64>,
) -> (AgentId, PathBuf) {
    let r#box = format!("box-{}", uuid::Uuid::new_v4().simple());
    let answer = super::verbs::register(
        &lab.store,
        &lab_config(lab),
        &lab.authority,
        &r#box,
        name,
        out,
        Some("lab"),
    )
    .await;
    assert!(answer.ok, "{}", answer.value);
    let id: AgentId = answer.value["agent"].as_str().unwrap().parse().unwrap();
    let path = PathBuf::from(answer.value["configs"][1].as_str().unwrap());
    assert!(path.ends_with("admin-con.toml"));
    let mut extra = format!(
        "key_file = {}\nadmin_socket = {}\n",
        toml::Value::String(answer.value["keys"][1].as_str().unwrap().to_owned()),
        toml::Value::String(socket.display().to_string())
    );
    if let Some(bytes) = backfill {
        extra.push_str(&format!("backfill_bytes = {bytes}\n"));
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(extra.as_bytes())
        .unwrap();
    (id, path)
}

pub(super) fn config(path: &Path) -> AdminConConfig {
    let mut cfg = AdminConConfig::load(path).unwrap();
    cfg.stop_grace = GRACE;
    cfg
}

pub(super) fn window(lab: &Lab, id: &AgentId) -> Vec<TraceEvent> {
    lab.listener
        .windows()
        .snapshot(id.as_str())
        .unwrap_or_default()
}

/// The `n` of every relayed record, in window order.
pub(super) fn ns(events: &[TraceEvent]) -> Vec<u64> {
    events
        .iter()
        .filter(|e| e.mark.is_none())
        .filter_map(|e| e.raw["payload"]["n"].as_u64())
        .collect()
}

/// The `n` of every relayed record with the listener's verdict on it, in
/// window order.
fn verdicts(events: &[TraceEvent]) -> Vec<(u64, bool)> {
    events
        .iter()
        .filter(|e| e.mark.is_none())
        .filter_map(|e| e.raw["payload"]["n"].as_u64().map(|n| (n, e.replayed)))
        .collect()
}

/// admin-con's own marks: the server's reconnect and link-loss marks are
/// left out.
fn marks(events: &[TraceEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| e.mark.clone())
        .filter(|m| !m.starts_with("admin-con reconnected") && !m.starts_with("link to admin-con"))
        .collect()
}

async fn wait_window(lab: &Lab, id: &AgentId, what: &str, cond: impl Fn(&[TraceEvent]) -> bool) {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let events = window(lab, id);
        if cond(&events) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the window never reached {what}: {:?} marks {:?}",
            ns(&events),
            marks(&events)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Wait until the server has acknowledged through the file's current end.
async fn wait_acknowledged(lab: &Lab, id: &AgentId, trace: &Trace) {
    let until = tokio::time::Instant::now() + SOON;
    while lab.listener.acknowledged(id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

pub(super) async fn verb(
    listener: &Listener,
    id: &AgentId,
    verb: &str,
) -> Result<VerbOutcome, VerbError> {
    tokio::time::timeout(
        Duration::from_secs(20),
        // The tests' driving asks are a person's, holding `operator` on
        // the agent: the server asks `show` only (Spec 2.13).
        listener.verb_for_person(&operator(listener.store(), id).await, id, verb),
    )
    .await
    .unwrap_or_else(|_| panic!("the verb {verb} was never answered"))
}

/// **admin-con relays the trace, and a live load or unload lands on the
/// row** with the trace as its source; the row records the empty ceiling
/// the shipped invoker declares.
#[tokio::test]
async fn admin_con_relays_the_trace_and_lands_live_events() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;

    trace.append(4, "load");
    let row = lab
        .wait_for(&id, "idle from the trace", |a| {
            a.load_state.as_deref() == Some("idle")
        })
        .await;
    assert_eq!(row.state_source.as_deref(), Some("event"));
    assert_eq!(row.tuple.unwrap()["n"], 4);
    trace.append(5, "unload");
    lab.wait_for(&id, "unloaded from the trace", |a| {
        a.load_state.as_deref() == Some("unloaded")
    })
    .await;
    let row = lab.agent(&id).await;
    assert_eq!(
        row.ceiling,
        Some(Vec::new()),
        "the empty ceiling is recorded"
    );
    assert!(row.ceiling_at.is_some());
    assert!(marks(&window(&lab, &id)).is_empty());
    con.stop().await;
}

/// **The admission's `show` is asked only where the ceiling grants it**:
/// with the empty ceiling the shipped invoker declares, nothing is asked,
/// the connection stays admitted past the silence bound on one admission,
/// and every verb is refused on the server before a frame leaves it.
#[tokio::test]
async fn an_empty_ceiling_admits_without_show_and_refuses_every_verb() {
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let status = con.status();
    assert!(status.admitted, "{status:?}");
    assert_eq!(status.admissions, 1, "one admission throughout: {status:?}");
    assert!(lab.agent(&id).await.admin.connected);
    assert_eq!(lab.agent(&id).await.state_source, None, "no show was asked");
    for v in ["show", "stop", "load"] {
        match verb(&lab.listener, &id, v).await {
            Err(VerbError::OutsideCeiling { ceiling, .. }) => assert!(ceiling.is_empty()),
            other => panic!("{v}: expected the server's refusal, got {other:?}"),
        }
    }
    con.stop().await;
}

/// **The server never asks a verb outside the ceiling, and asks `show` at
/// admission where it is granted.** With `show` granted, the admission's
/// `show` runs and lands as the row's source; `stop` is refused on the
/// server and never reaches the invoker; a second `show` runs.
#[tokio::test]
async fn the_server_never_asks_a_verb_outside_the_ceiling() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show landed", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(row.load_state.as_deref(), Some("idle"));
    assert_eq!(row.ceiling, Some(vec!["show".to_owned()]));
    assert_eq!(invoker.ran(), ["show"]);

    match verb(&lab.listener, &id, "stop").await {
        Err(VerbError::OutsideCeiling { ceiling, .. }) => assert_eq!(ceiling, ["show"]),
        other => panic!("expected the server's refusal, got {other:?}"),
    }
    assert_eq!(invoker.ran(), ["show"], "stop never reached the invoker");
    verb(&lab.listener, &id, "show").await.unwrap();
    assert_eq!(invoker.ran(), ["show", "show"]);
    con.stop().await;
}

/// **A ceiling naming a save-point verb is carried** (WeaverAgent's A3.2):
/// the listener admits a hello whose ceiling names `force-unload`, the row
/// holds it, and a verb outside it is still refused on the server, the
/// refusal naming the whole ceiling.
#[tokio::test]
async fn a_ceiling_naming_force_unload_is_carried() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "force-unload"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show landed", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    let mut ceiling = row.ceiling.expect("the ceiling is on the row");
    ceiling.sort();
    assert_eq!(ceiling, ["force-unload", "show"]);
    match verb(&lab.listener, &id, "restore").await {
        Err(VerbError::OutsideCeiling { mut ceiling, .. }) => {
            ceiling.sort();
            assert_eq!(ceiling, ["force-unload", "show"]);
        }
        other => panic!("expected the server's refusal, got {other:?}"),
    }
    assert_eq!(invoker.ran(), ["show"], "restore never reached the invoker");
    con.stop().await;
}

/// **admin-con answers an ask outside its ceiling with a typed error, runs
/// nothing, and keeps the connection** (Spec 8): a fake server asks `stop`
/// of a connector whose ceiling is `show`, then asks `show`.
#[tokio::test]
async fn admin_con_answers_an_ask_outside_its_ceiling_and_keeps_the_connection() {
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let invoker = Service::new(&["show"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    let ask = |id: u64, verb: &str| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.to_owned(),
            principal: Principal::Server,
        })
        .unwrap();
        line.push(b'\n');
        line
    };
    let answer = async |reader: &mut super::frames::LineReader<_>, want: u64| loop {
        match tokio::time::timeout(SOON, reader.next())
            .await
            .expect("an answer")
        {
            Line::Frame(line) => {
                if let FromClient::Verb { id, outcome, error } =
                    serde_json::from_str::<FromClient>(&line).unwrap()
                    && id == want
                {
                    return (outcome, error);
                }
            }
            other => panic!("the connection ended: {other:?}"),
        }
    };
    write.write_all(&ask(1, "stop")).await.unwrap();
    let (outcome, error) = answer(&mut reader, 1).await;
    assert!(outcome.is_none());
    let error = error.expect("a typed error");
    assert_eq!(error.kind, VerbFault::OUTSIDE_CEILING);
    assert!(error.message.contains("show"), "{}", error.message);
    write.write_all(&ask(2, "show")).await.unwrap();
    let (outcome, error) = answer(&mut reader, 2).await;
    assert!(
        error.is_none() && outcome.is_some(),
        "the connection was kept"
    );
    assert_eq!(invoker.ran(), ["show"], "stop ran nothing");
    con.stop().await;
}

/// **The trace is replayed from the acknowledged position**: admin-con
/// stops after the server acknowledged three events, two more land while it
/// is down, and the restarted admin-con relays exactly those two, marking
/// nothing: same file, same generation, no hole and no repeat.
#[tokio::test]
async fn the_trace_is_replayed_from_the_acknowledged_position() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;

    trace.append(4, "turn");
    trace.append(5, "turn");
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted again", |s| s.admitted).await;
    wait_window(&lab, &id, "all five once", |e| ns(e) == [1, 2, 3, 4, 5]).await;
    assert!(
        marks(&window(&lab, &id)).is_empty(),
        "an unchanged file reads as the same generation: {:?}",
        marks(&window(&lab, &id))
    );
    con.stop().await;
}

/// **A file rotated between runs is a new identity**, named by the next
/// run's header: marked, and relayed from its start, even where it grew
/// past the old offset. The relay holds the run's file by descriptor, so
/// the rotation is seen at the next run, a restart of the relay.
#[tokio::test]
async fn a_rotation_while_the_link_is_down_is_marked_and_relayed_from_the_start() {
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    con.stop().await;

    std::fs::rename(&trace.path, trace.path.with_extension("1")).unwrap();
    std::fs::write(&trace.path, "").unwrap();
    for n in 10..=16 {
        trace.append(n, "turn");
    }
    trace.relay.restart().await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted again", |s| s.admitted).await;
    wait_window(&lab, &id, "the new file whole", |e| {
        ns(e).ends_with(&[10, 11, 12, 13, 14, 15, 16])
    })
    .await;
    let marks = marks(&window(&lab, &id));
    assert!(marks.iter().any(|m| m.contains("replaced")), "{marks:?}");
    con.stop().await;
}

/// **A file truncated in place and regrown past the offset is caught by the
/// digest**: same device, inode and birth time, and records of the same
/// lengths, so a record ends at the acknowledged offset again and only the
/// digest of the record before it tells; it is marked and relayed from its
/// start.
#[tokio::test]
async fn a_truncation_regrown_past_the_offset_is_marked() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    con.stop().await;

    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(&trace.path)
        .unwrap();
    for n in 4..=9 {
        trace.append(n, "turn");
    }
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted again", |s| s.admitted).await;
    wait_window(&lab, &id, "the regrown file whole", |e| {
        ns(e) == [1, 2, 3, 4, 5, 6, 7, 8, 9]
    })
    .await;
    let marks = marks(&window(&lab, &id));
    assert!(
        marks.iter().any(|m| m.contains("truncated or rewritten")),
        "{marks:?}"
    );
    con.stop().await;
}

/// **After a server restart the hello's answer names no position**, and
/// admin-con relays a bounded tail of the file with a mark at its front
/// saying what was not relayed, never resuming from a position the new
/// server never acknowledged.
#[tokio::test]
async fn a_server_restart_relays_a_bounded_tail_with_a_mark() {
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let trace = Trace::new();
    for n in 1..=30 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let bound = 5 * record(30, "turn").len() as u64;
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(bound)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the bounded tail", |e| ns(e).last() == Some(&30)).await;
    let first = window(&lab, &id);
    assert!(!ns(&first).contains(&1), "{:?}", ns(&first));
    assert!(
        marks(&first).iter().any(|m| m.contains("backfill starts")),
        "{:?}",
        marks(&first)
    );
    wait_acknowledged(&lab, &id, &trace).await;

    // The server goes and comes back on its address; its window is new.
    restart_on_its_address(&mut lab, || trace.append(31, "turn")).await;
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    wait_window(&lab, &id, "the bounded tail again", |e| {
        ns(e).last() == Some(&31)
    })
    .await;
    let second = window(&lab, &id);
    assert!(
        marks(&second).iter().any(|m| m.contains("backfill starts")),
        "the restart's window begins at a marked discontinuity: {:?}",
        marks(&second)
    );
    assert!(
        ns(&second).len() >= 4,
        "a bounded tail, not only what came after: {:?}",
        ns(&second)
    );
    con.stop().await;
}

/// **After a server restart the backfill is bounded at the header's
/// length** (Spec 7.2): the hello's opening dials at admin-con's position,
/// the length, and reads nothing; a `load` completed after the relay's
/// size read lies past it; the tail relayed is the records within
/// `backfill_bytes` before the length, the mark at its front, and the
/// `load` is not replayed but lands live.
///
/// Perturbation: `measure` ignoring the header's length, and the `load` is
/// read into the backfill and never writes the row.
#[tokio::test]
async fn a_server_restart_bounds_its_backfill_at_the_length() {
    use std::sync::atomic::Ordering;
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let trace = Trace::new();
    for n in 1..=30 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let bound = 5 * record(30, "turn").len() as u64;
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(bound)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the bounded tail", |e| ns(e).last() == Some(&30)).await;
    wait_acknowledged(&lab, &id, &trace).await;

    let counts = trace.relay.counts.clone();
    let sized = counts.sized.load(Ordering::SeqCst);
    restart_on_its_address(&mut lab, || {
        counts.header_delay_ms.store(1_000, Ordering::SeqCst);
    })
    .await;
    let until = tokio::time::Instant::now() + SOON;
    while counts.sized.load(Ordering::SeqCst) == sized {
        assert!(
            tokio::time::Instant::now() < until,
            "the hello's opening never dialed"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    trace.append(31, "load");
    counts.header_delay_ms.store(0, Ordering::SeqCst);
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    let row = lab
        .wait_for(&id, "the load past the length, live", |a| {
            a.load_state.as_deref() == Some("idle")
        })
        .await;
    assert_eq!(row.state_source.as_deref(), Some("event"), "{row:?}");
    let second = window(&lab, &id);
    assert_eq!(ns(&second), [26, 27, 28, 29, 30, 31]);
    assert_eq!(
        verdicts(&second),
        [
            (26, true),
            (27, true),
            (28, true),
            (29, true),
            (30, true),
            (31, false)
        ]
    );
    assert!(
        second.iter().any(|e| e
            .mark
            .as_deref()
            .is_some_and(|m| m.contains("backfill starts"))
            && e.replayed),
        "the backfill's mark is the replay's"
    );
    assert!(
        marks(&second).iter().any(|m| m.contains("backfill starts")),
        "{:?}",
        marks(&second)
    );
    con.stop().await;
}

/// The server stopped and started again on its address, so admin-con's
/// config still reaches it; `between` runs while it is down.
pub(super) async fn restart_on_its_address(lab: &mut Lab, between: impl FnOnce()) {
    let address = lab.listener.address();
    lab.listener.stop().await;
    between();
    let until = tokio::time::Instant::now() + SOON;
    lab.listener = loop {
        match Listener::start(
            lab.store.clone(),
            &lab.authority,
            &address.to_string(),
            SILENCE,
            lab.models(),
        )
        .await
        {
            Ok(listener) => break listener,
            Err(_) if tokio::time::Instant::now() < until => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => panic!("the listener restarts on its address: {e:#}"),
        }
    };
}

/// **A record is relayed only whole**: an unterminated record at the tail
/// is left until its delimiter lands, then relayed once, and never as half
/// a record that fails to parse. The record is longer than the relay's
/// chunk, so the relay sends its first part mid-line and admin-con's reader
/// holds it. (Under a header naming no length the relay heartbeats only
/// at the file's end, so an opening taken while the file ends in a
/// fragment waits for the fragment's end: the record is written here once
/// the link stands.)
#[tokio::test]
async fn an_unterminated_record_is_relayed_only_whole() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let second = format!(
        "{}\n",
        json!({
            "kind": "turn", "run": "run-1", "wall_ms": 1_790_000_000_002i64,
            "payload": {"n": 2, "pad": "x".repeat(100 * 1024)}
        })
    );
    let (head, rest) = second.as_bytes().split_at(70 * 1024);
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first", |e| ns(e) == [1]).await;
    trace.append_raw(head);
    tokio::time::sleep(SETTLE).await;
    assert_eq!(ns(&window(&lab, &id)), [1], "the half record waits");
    trace.append_raw(rest);
    wait_window(&lab, &id, "the second, whole", |e| ns(e) == [1, 2]).await;
    let marks = marks(&window(&lab, &id));
    assert!(
        marks.is_empty(),
        "no half record, no parse failure: {marks:?}"
    );
    con.stop().await;
}

/// **An answer takes its place in the stream at the invocation** (Spec
/// 7.2): an unload written while `show` runs is read after the answer, so
/// the older snapshot cannot overwrite it and the row reads unloaded.
#[tokio::test]
async fn an_answer_takes_its_place_at_the_invocation() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    invoker.script(Step {
        delay: Duration::from_millis(500),
        then_append: Some((trace.path.clone(), record(1, "unload"))),
        then_state: Some("unloaded".into()),
        ..Step::default()
    });
    verb(&lab.listener, &id, "show").await.unwrap();
    tokio::time::sleep(Duration::from_millis(600)).await;
    let row = lab.agent(&id).await;
    assert_eq!(row.load_state.as_deref(), Some("unloaded"), "{row:?}");
    assert_eq!(row.state_source.as_deref(), Some("event"));
    con.stop().await;
}

/// **The drain runs before the invocation** (Spec 7.2): a load event the
/// relay has not sent yet is read to the relay's next heartbeat and
/// emitted ahead of the answer, so a `show` taken after an unload cannot be
/// followed by the older load. The relay holds its stream while the ask
/// arrives, as a busy box's relay is behind.
#[tokio::test]
async fn the_drain_runs_before_the_invocation() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "unloaded");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;

    trace.relay.hold(true);
    trace.append(1, "load");
    let listener = lab.listener.clone();
    let asked = id.clone();
    let shown = tokio::spawn(async move { verb(&listener, &asked, "show").await });
    tokio::time::sleep(SETTLE).await;
    trace.relay.hold(false);
    shown.await.unwrap().unwrap();
    tokio::time::sleep(SETTLE).await;
    let row = lab.agent(&id).await;
    assert_eq!(row.load_state.as_deref(), Some("unloaded"), "{row:?}");
    assert_eq!(row.state_source.as_deref(), Some("show"));
    con.stop().await;
}

/// **One verb at a time per connection** (Spec 7.2): a slow `show` taken
/// while the agent was idle, then an unload, then a fast `show`; run one at
/// a time the newer answer lands last and the row reads unloaded.
#[tokio::test]
async fn one_verb_runs_at_a_time() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    invoker.script(Step {
        delay: Duration::from_millis(700),
        ..Step::default()
    });
    let listener = lab.listener.clone();
    let asked = id.clone();
    let slow = tokio::spawn(async move { verb(&listener, &asked, "show").await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    invoker.set_state("unloaded");
    let fast = verb(&lab.listener, &id, "show").await;
    slow.await.unwrap().unwrap();
    fast.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let row = lab.agent(&id).await;
    assert_eq!(row.load_state.as_deref(), Some("unloaded"), "{row:?}");
    con.stop().await;
}

/// **An admin-con config that is minted for the gate plane, lacks its trace
/// socket or names it relatively, or names a backfill past the bound is
/// refused at start.**
#[tokio::test]
async fn an_admin_con_config_that_is_not_trusted_is_refused_at_start() {
    use std::os::unix::fs::PermissionsExt;
    let server = FakeServer::start().await;
    let dir = crate::test_dir::tempdir().unwrap();
    let text = |plane: Plane, extra: &str| {
        let link = server.link(plane);
        let key_file = super::client_tests::key_file_in(dir.path(), &link);
        let mut table = toml::Table::new();
        table.insert("server".into(), link.server.into());
        table.insert("server_name".into(), link.server_name.into());
        table.insert("agent".into(), link.agent.into());
        table.insert("agent_id".into(), link.agent_id.into());
        table.insert("plane".into(), plane.as_str().into());
        table.insert("server_certificate".into(), link.server_certificate.into());
        table.insert("key_file".into(), key_file.into());
        table.insert("certificate".into(), link.certificate.into());
        format!("{}{extra}", toml::to_string(&table).unwrap())
    };
    let write = |name: &str, content: String| {
        let path = dir.path().join(name);
        std::fs::write(&path, content).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        path
    };
    let good = write("good.toml", text(Plane::Admin, "admin_socket = \"/w\"\n"));
    let cfg = AdminConConfig::load(&good).unwrap();
    assert_eq!(cfg.backfill_bytes, admin_con::DEFAULT_BACKFILL_BYTES);
    let refused = |path: &Path| AdminConConfig::load(path).unwrap_err().to_string();
    let gate = write("gate.toml", text(Plane::Gate, "admin_socket = \"/w\"\n"));
    assert!(refused(&gate).contains("gate plane"));
    // With no agent laid the two box facts are absent, and the config
    // loads (Spec 7.2).
    let bare = write("bare.toml", text(Plane::Admin, ""));
    let bare = AdminConConfig::load(&bare).unwrap();
    assert_eq!(bare.admin_socket, None);
    let relative = write(
        "relative.toml",
        text(Plane::Admin, "admin_socket = \"admin.sock\"\n"),
    );
    assert!(refused(&relative).contains("admin_socket"));
    let unnamed = write(
        "unnamed.toml",
        text(Plane::Admin, "admin_socket = \"/w\"\n")
            .lines()
            .filter(|l| !l.starts_with("agent_id"))
            .map(|l| format!("{l}\n"))
            .collect(),
    );
    assert!(refused(&unnamed).contains("agent_id"));
    let big = write(
        "big.toml",
        text(
            Plane::Admin,
            &format!(
                "admin_socket = \"/w\"\nbackfill_bytes = {}\n",
                admin_con::MAX_BACKFILL_BYTES + 1
            ),
        ),
    );
    assert!(refused(&big).contains("backfill_bytes"));
}

/// A record past `RECORD_BOUND`: one JSON line of `bytes` bytes, delimiter
/// included.
fn oversized(bytes: usize) -> Vec<u8> {
    let head = br#"{"kind":"turn","payload":{"pad":""#;
    let tail = b"\"}}\n";
    let mut line = head.to_vec();
    line.resize(bytes - tail.len(), b'x');
    line.extend_from_slice(tail);
    line
}

/// **A record past the bound before the boundary does not end the replay**
/// (Spec 7.2): it is skipped and marked, and the load event behind it is
/// still replayed, so it writes nothing to the row. Finished derives from
/// the file's position against the boundary, never from a step that sent
/// nothing.
#[tokio::test]
async fn a_record_past_the_bound_before_the_boundary_does_not_end_the_replay() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    trace.append_raw(&oversized(admin_con::RECORD_BOUND + 4096));
    trace.append(2, "load");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(16 * 1024 * 1024)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the replay", |e| ns(e) == [1, 2]).await;
    trace.append(3, "turn");
    wait_window(&lab, &id, "a live event", |e| ns(e) == [1, 2, 3]).await;
    let row = lab.agent(&id).await;
    assert_eq!(
        row.load_state, None,
        "the replayed load wrote the row: {row:?}"
    );
    let marks = marks(&window(&lab, &id));
    assert!(
        marks.iter().any(|m| m.contains("passed the")),
        "the record past the bound is marked: {marks:?}"
    );
    con.stop().await;
}

/// **The mark for a record past the bound carries the digest the file has
/// there**, over the whole record: acknowledged at the mark, a reconnection
/// whose opening cannot hold the outage asks the relay for that position,
/// the relay verifies the digest, and the replay resumes with no false
/// truncation.
#[tokio::test]
async fn a_reconnection_at_a_marked_record_resumes_without_a_false_truncation() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let bound = 4 * record(10, "turn").len() as u64;
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(bound)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first", |e| ns(e) == [1]).await;
    trace.append_raw(&oversized(admin_con::RECORD_BOUND + 70 * 1024));
    wait_acknowledged(&lab, &id, &trace).await;
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;

    for n in 2..=12 {
        trace.append(n, "turn");
    }
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted again", |s| s.admitted).await;
    wait_window(&lab, &id, "the outage", |e| {
        ns(e) == (1..=12).collect::<Vec<u64>>()
    })
    .await;
    let marks = marks(&window(&lab, &id));
    assert!(
        !marks.iter().any(|m| m.contains("truncated or rewritten")),
        "a false truncation: {marks:?}"
    );
    assert_eq!(
        marks.iter().filter(|m| m.contains("passed the")).count(),
        1,
        "{marks:?}"
    );
    con.stop().await;
}

/// **A record is measured as the frame that carries it**: a 1 MiB record
/// of NUL bytes is under the record bound raw and six times larger encoded,
/// so it is marked rather than sent past the line bound, and the link
/// stands.
#[tokio::test]
async fn a_record_that_encodes_past_the_line_bound_is_marked() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let mut nul = vec![0u8; 1024 * 1024];
    nul.push(b'\n');
    trace.append_raw(&nul);
    trace.append(2, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(16 * 1024 * 1024)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "both records", |e| ns(e) == [1, 2]).await;
    let marks = marks(&window(&lab, &id));
    assert!(
        marks.iter().any(|m| m.contains("encodes to a frame")),
        "{marks:?}"
    );
    let status = con.status();
    assert_eq!(status.admissions, 1, "the link stood: {status:?}");
    con.stop().await;
}

/// **An ack never blocks the server's read**: a backfill of many small
/// records, its acks outrunning admin-con's reads between replay steps,
/// is landed on one admission with no stall to the silence bound.
#[tokio::test]
async fn a_backfill_of_small_records_lands_on_one_admission() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(2 * 1024 * 1024)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end: {:?}",
            con.status()
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.attempts, 1, "{status:?}");
    assert_eq!(ns(&window(&lab, &id)).last(), Some(&n));
    con.stop().await;
}

/// **A verb that passes its bound answers `unknown`**: the invocation was
/// ended and whether admin acted is not known, one shape for one fact.
#[tokio::test]
async fn a_verb_past_its_bound_answers_unknown() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut cfg = config(&path);
    cfg.verb_bound = Duration::from_millis(300);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;
    invoker.script(Step {
        delay: Duration::from_secs(2),
        ..Step::default()
    });
    match verb(&lab.listener, &id, "show").await {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::UNKNOWN),
        other => panic!("expected the unknown fault, got {other:?}"),
    }
    con.stop().await;
}

/// **The `grants` ask is bounded**: an invoker that never answers declares
/// the empty ceiling at the hello's bound, and the link comes up.
#[tokio::test]
async fn a_grants_ask_that_never_answers_declares_the_empty_ceiling() {
    struct Hung;
    impl Invoker for Hung {
        async fn grants(&self) -> anyhow::Result<Vec<String>> {
            std::future::pending().await
        }
        async fn run(&self, _: &str, _: &str, _: &Principal) -> Result<VerbOutcome, VerbFault> {
            unreachable!("nothing is inside the empty ceiling")
        }
    }
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut cfg = config(&path);
    cfg.grants_bound = Duration::from_millis(300);
    let mut con = Running::start(cfg, Arc::new(Hung));
    con.wait("admitted", |s| s.admitted).await;
    assert_eq!(lab.agent(&id).await.ceiling, Some(Vec::new()));
    con.stop().await;
}

/// **A config for another agent re-installed at the path is refused**, as
/// gate-con refuses it, the agent told by its row's identity: admin-con's
/// tailer and invoker stay bound to the agent it started for, so dialing as
/// another would file this trace under that agent's row. Another box's
/// agent of the same name, then another name: the capped retries refuse
/// each and keep the credential in hand, and neither window gets an event.
#[tokio::test]
async fn a_reinstalled_config_for_another_agent_is_refused() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let twin_trace = Trace::new();
    let twin_out = crate::test_dir::tempdir().unwrap();
    let (twin, twin_path) =
        installed_as(&lab, "karl", &twin_trace.socket, twin_out.path(), None).await;
    let other_trace = Trace::new();
    let other_out = crate::test_dir::tempdir().unwrap();
    let (other, other_path) =
        installed_as(&lab, "kevin", &other_trace.socket, other_out.path(), None).await;
    let mut con = Running::from_file(&path);
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first", |e| ns(e) == [1]).await;

    let row = lab.agent(&id).await;
    lab.store
        .revoke_credential(&row, Plane::Admin, Some("lab"))
        .await
        .unwrap();
    con.wait("refused not_live", |s| {
        s.last_refusal == Some(super::frames::Refusal::NotLive)
    })
    .await;
    trace.append(2, "load");
    for (foreign, foreign_path) in [(&twin, &twin_path), (&other, &other_path)] {
        let staged = path.with_extension("installing");
        std::fs::write(&staged, std::fs::read_to_string(foreign_path).unwrap()).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::rename(&staged, &path).unwrap();
        let attempts = con.status().attempts;
        con.wait("three capped retries", |s| s.attempts >= attempts + 3)
            .await;
        let status = con.status();
        assert!(!status.admitted, "{status:?}");
        assert_eq!(status.admissions, 1, "{status:?}");
        assert!(!lab.agent(foreign).await.admin.connected);
        assert!(
            window(&lab, foreign).is_empty(),
            "this trace filed under another row"
        );
        assert_eq!(lab.agent(foreign).await.load_state, None);
    }
    con.stop().await;
}

/// **An ask that arrives during the replay is served at once**, between
/// replay steps and with no drain: with `show` granted and a backfill that
/// outlasts the silence bound, the admission's `show` is answered within
/// its deadline, the admission completes once, and the replay goes on to
/// the file's end.
#[tokio::test]
async fn the_admissions_show_is_answered_during_a_long_replay() {
    let silence = Duration::from_secs(4);
    let Some(lab) = Lab::open_with(silence).await else {
        return;
    };
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 6 * 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(8 * 1024 * 1024)).await;
    let invoker = Service::new(&["show"], "idle");
    let started = tokio::time::Instant::now();
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let until = started + Duration::from_secs(120);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end: {:?}",
            con.status()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        started.elapsed() > silence,
        "the replay must outlast the silence bound for this test to say anything: {:?}",
        started.elapsed()
    );
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.last_refusal, None, "{status:?}");
    let row = lab.agent(&id).await;
    assert_eq!(row.state_source.as_deref(), Some("show"), "{row:?}");
    assert_eq!(row.load_state.as_deref(), Some("idle"));
    assert_eq!(invoker.ran(), ["show"]);
    con.stop().await;
}

/// **A backfill whose start falls inside a record past the bound starts at
/// that record's delimiter**, the first record boundary within the bound of
/// the end: the backfill's mark names it, the record before it is not
/// relayed, and the complete records after it arrive.
#[tokio::test]
async fn a_backfill_starting_inside_a_record_past_the_bound_keeps_what_follows() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let head = trace.len();
    trace.append_raw(&oversized(admin_con::RECORD_BOUND + 64 * 1024));
    for n in 4..=6 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let backfill = trace.len() - (head + 100);
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(backfill)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the records after it", |e| ns(e) == [4, 5, 6]).await;
    let starts = format!(
        "backfill starts {} bytes",
        trace.len() - 3 * record(4, "turn").len() as u64
    );
    let marks = marks(&window(&lab, &id));
    assert!(
        marks.iter().any(|m| m.contains(&starts)),
        "{starts}: {marks:?}"
    );
    assert!(!marks.iter().any(|m| m.contains("passed the")), "{marks:?}");
    con.stop().await;
}

/// **An ask during the replay waits behind at most one frame, never a
/// step, and behind no more than the link's unsent bound**: a fake server
/// with a small receive buffer reads the replay slowly, a millisecond every
/// four lines, so a megabyte of records, the step a reader might batch,
/// takes longer to cross than the shortest admission deadline, and asks
/// `show` once the replay is under way. The answer comes back within a
/// tenth of such a step and inside that deadline.
#[tokio::test]
async fn an_ask_during_the_replay_waits_behind_one_frame_not_a_step() {
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 12 * 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let per_step = 1024 * 1024 / format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n").len();
    // A millisecond every four lines: slow enough that a step outlasts the
    // deadline, fast enough that admin-con's own write bound, a cadence,
    // never takes the reader for a server that is gone.
    let throttle = Duration::from_millis(1);
    let throttle_every = 4usize;
    let deadline = Duration::from_secs(4);
    assert!(
        throttle * (per_step / throttle_every) as u32 > deadline,
        "one step must outlast the shortest deadline for this test to say anything"
    );
    let invoker = Service::new(&["show"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: 16 * 1024 * 1024,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let status = con.status.clone();
    let (mut reader, mut write) = server.admit_with(15, Some(64 * 1024)).await;
    let lines = std::cell::Cell::new(0usize);
    let next = async |reader: &mut super::frames::LineReader<_>| {
        let line = match tokio::time::timeout(SOON * 4, reader.next())
            .await
            .expect("a frame")
        {
            Line::Frame(line) => line,
            other => {
                tokio::time::sleep(Duration::from_millis(500)).await;
                panic!(
                    "the connection ended: {other:?} {:?}",
                    status.borrow().clone()
                )
            }
        };
        lines.set(lines.get() + 1);
        if lines.get().is_multiple_of(throttle_every) {
            tokio::time::sleep(throttle).await;
        }
        serde_json::from_str::<FromClient>(&line).unwrap()
    };
    // The step is under way: its first frames have crossed.
    let mut read = 0usize;
    while read < 200 {
        if let FromClient::Event { .. } = next(&mut reader).await {
            read += 1;
        }
    }
    let mut ask = serde_json::to_vec(&ToClient::Verb {
        id: 1,
        verb: "show".into(),
        principal: Principal::Server,
    })
    .unwrap();
    ask.push(b'\n');
    write.write_all(&ask).await.unwrap();
    let asked = tokio::time::Instant::now();
    let mut behind = 0usize;
    loop {
        match next(&mut reader).await {
            FromClient::Event { .. } => behind += 1,
            FromClient::Verb { id: 1, outcome, .. } => {
                assert!(outcome.is_some());
                break;
            }
            _ => {}
        }
        assert!(
            behind < per_step,
            "the answer waits behind the step: {behind} events since the ask"
        );
    }
    let answered = asked.elapsed();
    assert!(
        behind < per_step / 10,
        "{behind} events crossed ahead of the answer, of a step of {per_step}"
    );
    assert!(answered < deadline, "answered after {answered:?}");
    assert_eq!(invoker.ran(), ["show"]);
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **An ordinary verb asked during the replay waits for `caught_up` and the
/// drain**: only a `show` the server asked is served during the replay. A
/// fake server asks the admission's `show` and then a `show` for a person
/// right behind the hello's answer, and a record is appended after the
/// hello, live and unread: the admission's answer comes before `caught_up`,
/// and the ordinary answer after `caught_up` and after that record.
#[tokio::test]
async fn an_ordinary_verb_asked_during_the_replay_waits_for_caught_up_and_the_drain() {
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 2 * 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let invoker = Service::new(&["show"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: 4 * 1024 * 1024,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    // Live and unread: after the hello, beyond the boundary, and the poll
    // too slow to read it on its own.
    trace.append(999_999, "unload");
    let mut asks = Vec::new();
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    for (id, principal) in [(1u64, Principal::Server), (2, person)] {
        asks.extend(
            serde_json::to_vec(&ToClient::Verb {
                id,
                verb: "show".into(),
                principal,
            })
            .unwrap(),
        );
        asks.push(b'\n');
    }
    write.write_all(&asks).await.unwrap();

    let mut order = Vec::new();
    while !order.contains(&"ordinary") {
        let line = match tokio::time::timeout(SOON * 4, reader.next())
            .await
            .expect("a frame")
        {
            Line::Frame(line) => line,
            other => panic!("the connection ended: {other:?}"),
        };
        match serde_json::from_str::<FromClient>(&line).unwrap() {
            FromClient::CaughtUp => order.push("caught_up"),
            FromClient::Verb { id: 1, .. } => {
                write.write_all(&landed(1)).await.unwrap();
                order.push("admission")
            }
            FromClient::Verb { id: 2, .. } => order.push("ordinary"),
            FromClient::Event { event, .. } if event.raw["payload"]["n"] == 999_999 => {
                order.push("live")
            }
            _ => {}
        }
    }
    assert_eq!(order, ["admission", "caught_up", "live", "ordinary"]);
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **The admission's `show` converges on its snapshot**: a load written
/// after the hello and before the `show`'s invocation is live, relayed
/// after the answer, and the row ends on the snapshot's state.
#[tokio::test]
async fn the_admissions_show_converges_on_its_snapshot() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "unload");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    invoker.script(Step {
        first_append: Some((trace.path.clone(), record(2, "load"))),
        ..Step::default()
    });
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the load, live", |e| ns(e) == [1, 2]).await;
    let row = lab.agent(&id).await;
    assert_eq!(row.load_state.as_deref(), Some("idle"), "{row:?}");
    assert_eq!(row.state_source.as_deref(), Some("event"), "{row:?}");
    assert_eq!(invoker.ran(), ["show"]);
    con.stop().await;
}

/// **A stop is bounded by its grace even against a server that stopped
/// reading**: a fake server admits admin-con and never reads, the replay's
/// sends back up, and the stop returns within the grace rather than after
/// a send's cadence and a close's cadence more.
#[tokio::test]
async fn a_stop_against_a_server_that_stopped_reading_returns_within_the_grace() {
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 16 * 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: 32 * 1024 * 1024,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, Arc::new(NoVerbs));
    // Admitted on a cadence far past the grace, then never read: the
    // replay fills the path and its sends wait.
    let (reader, write) = server.admit(60).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let Running { stop, task, .. } = con;
    let started = tokio::time::Instant::now();
    let _ = stop.send(true);
    let finished = tokio::time::timeout(GRACE * 2, task).await;
    let took = started.elapsed();
    assert!(
        finished.is_ok(),
        "the stop was still waiting after {took:?}"
    );
    assert!(
        took <= GRACE + Duration::from_millis(500),
        "the stop took {took:?}, past the {:?} grace",
        GRACE
    );
    drop(reader);
    drop(write);
}

/// **An opening that waits on its read is interrupted by a stop**: the
/// relay sends its header, naming a length past the opening's position,
/// and then nothing, so the hello's opening waits, within its bound; the
/// runtime stays free, and a stop asked meanwhile returns within the grace,
/// nothing admitted.
#[tokio::test]
async fn a_stop_during_an_opening_that_waits_on_its_read_returns_within_the_grace() {
    let server = FakeServer::start().await;
    let trace = Trace::new();
    trace.append(1, "turn");
    trace.relay.hold(true);
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let begun = std::time::Instant::now();
    let con = Running::start(cfg, Arc::new(NoVerbs));
    tokio::time::sleep(Duration::from_secs(1)).await;
    // The runtime stayed free while the opening waited.
    let asked = begun.elapsed();
    assert!(
        asked < Duration::from_secs(2),
        "the runtime was held for {asked:?} by the opening"
    );
    let Running {
        stop, status, task, ..
    } = con;
    let started = tokio::time::Instant::now();
    let _ = stop.send(true);
    let finished = tokio::time::timeout(GRACE * 3, task).await;
    let took = started.elapsed();
    assert!(
        finished.is_ok(),
        "the stop was still waiting after {took:?}"
    );
    assert!(
        took < GRACE,
        "the stop took {took:?}, past the {:?} grace",
        GRACE
    );
    assert_eq!(
        status.borrow().admissions,
        0,
        "the opening was still waiting"
    );
    assert!(
        trace
            .relay
            .counts
            .connections
            .load(std::sync::atomic::Ordering::Relaxed)
            >= 1
    );
}

/// **A verb whose link ends with it in flight has an unknown outcome**: a
/// slow invocation is still running when admin-con stops and its grace
/// ends, the connection closes with the verb sent and unanswered, and the
/// caller is answered `Unanswered`, never `NotConnected`: the verb may have
/// run on the box, and admin's trace and next `show` hold what it did.
#[tokio::test]
async fn a_verb_whose_link_ends_in_flight_is_answered_as_unknown() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    invoker.script(Step {
        delay: GRACE + Duration::from_secs(5),
        ..Step::default()
    });
    let listener = lab.listener.clone();
    let asked = id.clone();
    let pending = tokio::spawn(async move { verb(&listener, &asked, "show").await });
    let until = tokio::time::Instant::now() + SOON;
    while invoker.ran().len() < 2 {
        assert!(tokio::time::Instant::now() < until, "the verb never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    con.stop().await;
    match pending.await.unwrap() {
        Err(VerbError::Unanswered) => {}
        other => panic!("expected the unknown outcome, got {other:?}"),
    }
}

/// **A verb still waiting at shutdown is answered `not_started`**: a slow
/// verb runs and one waits behind it; admin-con stops, the waiting caller
/// is told its verb was never invoked, and the verb running finishes within
/// the grace with its answer.
#[tokio::test]
async fn a_verb_still_waiting_at_shutdown_is_answered_not_started() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    invoker.script(Step {
        delay: Duration::from_millis(1500),
        ..Step::default()
    });
    let listener = lab.listener.clone();
    let asked = id.clone();
    let running = tokio::spawn(async move { verb(&listener, &asked, "show").await });
    let until = tokio::time::Instant::now() + SOON;
    while invoker.ran().len() < 2 {
        assert!(tokio::time::Instant::now() < until, "the verb never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let listener = lab.listener.clone();
    let asked = id.clone();
    let queued = tokio::spawn(async move { verb(&listener, &asked, "show").await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    con.stop().await;

    match queued.await.unwrap() {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::NOT_STARTED),
        other => panic!("expected not_started, got {other:?}"),
    }
    running.await.unwrap().unwrap();
    assert_eq!(invoker.ran().len(), 2, "the waiting verb was never invoked");
}

/// **A verb taken from the queue and still draining is answered
/// `not_started` at a stop**: a verb counts as started only once its
/// invocation begins. The relay holds its stream, so the drain waits on a
/// heartbeat that does not come; a stop comes during it, and the caller is
/// told at once that the verb did not run, and the invoker never runs it.
#[tokio::test]
async fn a_verb_still_draining_at_a_stop_is_answered_not_started() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let con = Running::start(config(&path), invoker.clone());
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while lab.agent(&id).await.state_source.as_deref() != Some("show") {
        assert!(
            tokio::time::Instant::now() < until,
            "the admission's show never landed"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    trace.relay.hold(true);
    let listener = lab.listener.clone();
    let asked = id.clone();
    let pending = tokio::spawn(async move { verb(&listener, &asked, "show").await });
    tokio::time::sleep(Duration::from_millis(500)).await;
    let Running { stop, task, .. } = con;
    let _ = stop.send(true);
    match tokio::time::timeout(SOON, pending)
        .await
        .expect("the caller is answered within the grace")
        .unwrap()
    {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::NOT_STARTED),
        other => panic!("expected not_started, got {other:?}"),
    }
    assert_eq!(invoker.ran(), ["show"], "only the admission's show ran");
    tokio::time::timeout(SOON * 2, task)
        .await
        .expect("admin-con stops")
        .unwrap()
        .unwrap();
}

/// Wait until the row reads the trace door as `open`.
async fn wait_door(lab: &Lab, id: &AgentId, open: bool) -> super::register::Agent {
    lab.wait_for(
        id,
        if open {
            "the door open"
        } else {
            "the door closed"
        },
        |a| a.trace_door == Some(open),
    )
    .await
}

/// **A file truncated while the stream follows it is marked by the relay's
/// `truncated`** and relayed from its start; nothing is smoothed.
#[tokio::test]
async fn a_live_truncation_is_marked_and_relayed_from_the_start() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;

    std::fs::write(&trace.path, record(7, "turn")).unwrap();
    wait_window(&lab, &id, "the shrunk file from its start", |e| {
        ns(e) == [1, 2, 3, 7]
    })
    .await;
    let marks = marks(&window(&lab, &id));
    assert!(
        marks.iter().any(|m| m.contains("was truncated to")),
        "{marks:?}"
    );
    con.stop().await;
}

/// **A header with no birth time reads as the same file across admin-con's
/// restarts**: the identity is the header's, `-` for the birth time, never
/// zero and never process state, so nothing is marked.
#[tokio::test]
async fn a_header_without_a_birth_time_resumes_without_a_mark() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::with(FakeRelay::without_birth);
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first", |e| ns(e) == [1]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    let acked = lab.listener.acknowledged(&id).unwrap();
    assert!(acked.generation.ends_with(":-"), "{acked:?}");
    con.stop().await;

    trace.append(2, "turn");
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted again", |s| s.admitted).await;
    wait_window(&lab, &id, "both once", |e| ns(e) == [1, 2]).await;
    assert!(marks(&window(&lab, &id)).is_empty());
    con.stop().await;
}

/// **A stream the relay replaced resumes from its position**: another
/// connection from the reader replaces admin-con's, admin-con redials from
/// where it read, replacing that one in turn, and nothing is lost, repeated
/// or marked; the door stays open throughout.
#[tokio::test]
async fn a_replaced_stream_resumes_from_its_position() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first", |e| ns(e) == [1]).await;
    let opened_at = wait_door(&lab, &id, true).await.trace_door_at;
    let before = trace
        .relay
        .counts
        .connections
        .load(std::sync::atomic::Ordering::Relaxed);

    let mut other = tokio::net::UnixStream::connect(&trace.relay.socket)
        .await
        .unwrap();
    other.write_all(b"{\"offset\":0}\n").await.unwrap();
    tokio::time::sleep(SETTLE).await;
    trace.append(2, "turn");
    wait_window(&lab, &id, "the second", |e| ns(e) == [1, 2]).await;
    assert!(
        trace
            .relay
            .counts
            .connections
            .load(std::sync::atomic::Ordering::Relaxed)
            >= before + 2,
        "admin-con redialed after it was replaced"
    );
    assert!(marks(&window(&lab, &id)).is_empty());
    let row = lab.agent(&id).await;
    assert_eq!(row.trace_door, Some(true));
    assert_eq!(row.trace_door_at, opened_at, "the door never closed");
    con.stop().await;
}

/// **An outage longer than what an opening holds is replayed by a second
/// read** from the acknowledged position: the opening's read keeps only
/// the backfill bound's worth, so it cannot hold the span, and the replay
/// reads again from the position the server holds, losing nothing.
#[tokio::test]
async fn a_long_outage_is_replayed_by_a_second_read() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let bound = 4 * record(10, "turn").len() as u64;
    let (id, path) = installed(&lab, &trace.socket, out.path(), Some(bound)).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;

    for n in 4..=20 {
        trace.append(n, "turn");
    }
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted again", |s| s.admitted).await;
    wait_window(&lab, &id, "everything once", |e| {
        ns(e) == (1..=20).collect::<Vec<u64>>()
    })
    .await;
    assert!(
        marks(&window(&lab, &id)).is_empty(),
        "{:?}",
        marks(&window(&lab, &id))
    );
    con.stop().await;
}

/// **A closed door is admitted at once** (Spec 7.2): the hello carries no
/// boundary and the server takes `caught_up` as sent, the admission's
/// `show` lands at receipt, the row reads the door closed, and `load` is
/// askable while the agent is unloaded. **Its opening is an admission of
/// the trace**: the relay comes up, the row reads the door open, and `show`
/// is asked again at the opening.
#[tokio::test]
async fn a_closed_door_is_admitted_at_once_and_its_opening_asks_show() {
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::closed();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "load"], "unloaded");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(row.trace_door, Some(false), "{row:?}");
    assert!(row.trace_door_at.is_some());
    let loaded = verb(&lab.listener, &id, "load").await.unwrap();
    assert_eq!(loaded.verb, "load");

    invoker.set_state("idle");
    trace.relay.start();
    let row = wait_door(&lab, &id, true).await;
    assert!(row.trace_door_at > Some(row.registered_at));
    let until = tokio::time::Instant::now() + SOON;
    while invoker.ran() != ["show", "load", "show"] {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening never asked show: {:?}",
            invoker.ran()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    lab.wait_for(&id, "the opening's show", |a| {
        a.load_state.as_deref() == Some("idle")
    })
    .await;
    let status = con.status();
    assert_eq!(status.admissions, 1, "one admission throughout: {status:?}");
    con.stop().await;
}

/// **Nothing written while the door was closed writes the row** (Spec
/// 7.2): with a ceiling that grants no `show`, so the row stands on live
/// events alone, a load written while the door is closed is replayed at
/// the opening, feeding the window and never the row; a record written
/// after the opening is live and does.
#[tokio::test]
async fn an_opening_replays_the_closed_interval_and_writes_no_row() {
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::closed();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_door(&lab, &id, false).await;

    trace.append(1, "load");
    trace.relay.start();
    wait_window(&lab, &id, "the closed interval, replayed", |e| ns(e) == [1]).await;
    wait_door(&lab, &id, true).await;
    tokio::time::sleep(SETTLE).await;
    let row = lab.agent(&id).await;
    assert_eq!(
        row.load_state, None,
        "an event from the closed interval wrote the row: {row:?}"
    );

    trace.append(2, "unload");
    lab.wait_for(&id, "the live unload", |a| {
        a.load_state.as_deref() == Some("unloaded")
    })
    .await;
    con.stop().await;
}

/// **The door's closing lands on the row**, dated, and a later run opens
/// it again on the same connection, relaying what the new run wrote.
#[tokio::test]
async fn the_doors_closing_and_reopening_land_on_the_row() {
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    let opened = wait_door(&lab, &id, true).await.trace_door_at;
    wait_window(&lab, &id, "the first", |e| ns(e) == [1]).await;

    trace.relay.stop().await;
    let closed = wait_door(&lab, &id, false).await.trace_door_at;
    assert!(closed > opened, "{closed:?} after {opened:?}");
    trace.append(2, "turn");
    trace.relay.start();
    wait_door(&lab, &id, true).await;
    wait_window(&lab, &id, "the second", |e| ns(e) == [1, 2]).await;
    assert!(marks(&window(&lab, &id)).is_empty());
    assert_eq!(con.status().admissions, 1);
    con.stop().await;
}

/// **An opening is taken only while no invocation is in flight** (Spec
/// 7.2): a `load` passes its bound and runs on, holding the slot, and the
/// relay comes up during it. The opening waits for the load's process to
/// end, so its `show` is asked only once the slot is free and the
/// connection is never closed `admission_incomplete`, though the load
/// outlasts the silence bound.
#[tokio::test]
async fn an_opening_waits_for_the_invocation_in_flight() {
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let mut trace = Trace::closed();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "load"], "unloaded");
    let mut cfg = config(&path);
    cfg.verb_bound = Duration::from_millis(500);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    invoker.script(Step {
        delay: Duration::from_secs(7),
        then_state: Some("idle".into()),
        ..Step::default()
    });
    match verb(&lab.listener, &id, "load").await {
        Err(VerbError::Fault(fault)) => assert_eq!(fault.kind, VerbFault::UNKNOWN),
        other => panic!("expected the unknown fault, got {other:?}"),
    }
    trace.relay.start();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        lab.agent(&id).await.trace_door,
        Some(false),
        "the opening was taken while the load ran"
    );
    wait_door(&lab, &id, true).await;
    lab.wait_for(&id, "the opening's show after the load", |a| {
        a.load_state.as_deref() == Some("idle")
    })
    .await;
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.last_refusal, None, "{status:?}");
    con.stop().await;
}

/// **A relay that admits and drops every stream is backed off**: a stream
/// redialed after its run's relay restarted ends before it carries
/// anything, so the door is taken as closed and redialed on the connector's
/// backoff, never in a loop without pause.
#[tokio::test]
async fn a_relay_that_drops_every_stream_is_redialed_on_the_backoff() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::new();
    trace.append(1, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_door(&lab, &id, true).await;

    trace
        .relay
        .counts
        .end_after_header
        .store(true, Ordering::SeqCst);
    trace.relay.restart().await;
    wait_door(&lab, &id, false).await;
    let before = trace.relay.counts.connections.load(Ordering::Relaxed);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let dialed = trace.relay.counts.connections.load(Ordering::Relaxed) - before;
    assert!(dialed < 30, "{dialed} dials in a second and a half");
    con.stop().await;
}

/// A writer that never idles: a record every 20 ms, faster than the fake
/// relay's heartbeat, so the relay never heartbeats while it runs.
fn never_idle(trace: &Trace) -> JoinHandle<()> {
    never_idle_as(trace, "turn")
}

/// As `never_idle`, each record of the given kind.
fn never_idle_as(trace: &Trace, kind: &'static str) -> JoinHandle<()> {
    let path = trace.path.clone();
    tokio::spawn(async move {
        for n in 1_000.. {
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .unwrap();
            f.write_all(record(n, kind).as_bytes()).unwrap();
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
}

/// **Under an older relay's header, naming no length, a writer that never
/// idles is admitted at the boundary's bound** (Spec 7.2): no heartbeat
/// comes, the opening takes its boundary at the position read so far once
/// its bound passes, and the link comes up with the trace relayed live
/// behind it.
#[tokio::test]
async fn a_never_idle_writer_is_admitted_at_the_boundarys_bound() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.relay.counts.omit_length.store(true, Ordering::SeqCst);
    let writer = never_idle(&trace);
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(1);
    let mut con = Running::start(cfg, Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_door(&lab, &id, true).await;
    let seen = ns(&window(&lab, &id)).len();
    wait_window(&lab, &id, "live records past the boundary", |e| {
        ns(e).len() > seen + 10
    })
    .await;
    writer.abort();
    con.stop().await;
}

/// **A verb behind a writer that never idles runs at the drain's bound**
/// (Spec 7.2): no heartbeat dated after the drain's start comes, and the
/// verb is invoked once the bound passes rather than held behind the
/// writer, so an operator can still unload a runaway agent.
#[tokio::test]
async fn a_verb_behind_a_never_idle_writer_runs_at_the_drains_bound() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let writer = never_idle(&trace);
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "unload"], "idle");
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(1);
    cfg.drain_bound = Duration::from_secs(1);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;
    let unloaded = tokio::time::timeout(
        Duration::from_secs(8),
        lab.listener
            .verb_for_person(&operator(&lab.store, &id).await, &id, "unload"),
    )
    .await
    .expect("the unload ran behind the writer");
    assert_eq!(unloaded.unwrap().verb, "unload");
    assert!(invoker.ran().contains(&"unload".to_owned()));
    writer.abort();
    con.stop().await;
}

/// **A writer that never idles is admitted at the header's length** (Spec
/// 7.2): the relay never heartbeats, and the opening ends its read at the
/// length, well inside its bound, the record behind it replayed and the
/// writer's records after the size read live, each relayed once, in order.
///
/// Perturbation: `measure` ignoring the header's length, and the admission
/// waits to the bound.
#[tokio::test]
async fn a_never_idle_writer_is_admitted_at_the_length() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let writer = never_idle_as(&trace, "turn.started");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(10);
    let mut con = Running::start(cfg, Arc::new(NoVerbs));
    con.wait_for(Duration::from_secs(3), "admitted inside the bound", |s| {
        s.admitted
    })
    .await;
    let row = lab
        .wait_for(&id, "a live record of the writer's", |a| {
            a.load_state.as_deref() == Some("active")
        })
        .await;
    assert_eq!(row.state_source.as_deref(), Some("event"), "{row:?}");
    writer.abort();
    let seen = ns(&window(&lab, &id));
    assert_eq!(seen.first(), Some(&1), "{seen:?}");
    assert!(
        seen.windows(2).all(|w| w[0] < w[1]),
        "each record once, in order: {seen:?}"
    );
    assert!(marks(&window(&lab, &id)).is_empty());
    con.stop().await;
}

/// Start admin-con over a relay held between its size read and its
/// header, and append `kind` as record 2 in that gap, once the hello's
/// opening has taken its size read.
async fn start_with_a_record_in_the_gap(
    lab: &Lab,
    trace: &Trace,
    kind: &str,
) -> (AgentId, Running, tempfile::TempDir) {
    use std::sync::atomic::Ordering;
    let counts = &trace.relay.counts;
    counts.header_delay_ms.store(1_000, Ordering::SeqCst);
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(lab, &trace.socket, out.path(), None).await;
    let con = Running::start(config(&path), Arc::new(NoVerbs));
    let until = tokio::time::Instant::now() + SOON;
    while counts.sized.load(Ordering::SeqCst) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening never dialed"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    trace.append(2, kind);
    counts.header_delay_ms.store(0, Ordering::SeqCst);
    (id, con, out)
}

/// **A record completed after the relay's size read is live** (Spec 7.2;
/// the length is a lower bound): the relay is held between its size read
/// and its header, a `load` appended in that gap lies past the header's
/// length, and it lands on the row as a live event, so `caught_up` went
/// before it; the record behind the length is replayed.
///
/// Perturbation: `measure` ignoring the header's length, and the `load` is
/// read to the heartbeat behind the boundary and never writes the row.
#[tokio::test]
async fn a_record_completed_after_the_size_read_is_live() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    let (id, mut con, _out) = start_with_a_record_in_the_gap(&lab, &trace, "load").await;
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the load in the gap, live", |a| {
            a.load_state.as_deref() == Some("idle")
        })
        .await;
    assert_eq!(row.state_source.as_deref(), Some("event"), "{row:?}");
    assert_eq!(ns(&window(&lab, &id)), [1, 2]);
    assert_eq!(verdicts(&window(&lab, &id)), [(1, true), (2, false)]);
    assert!(marks(&window(&lab, &id)).is_empty());
    con.stop().await;
}

/// **A header naming no length takes the boundary at the heartbeat** (Spec
/// 7.2), as an older relay's does: under the same gap as the test above,
/// the `load` appended after the size read is read before the first
/// heartbeat, so it is replayed and writes nothing; a record after the
/// heartbeat is live and does.
///
/// Perturbation: a header naming no length read as one at the dialed
/// position, and the `load` is live and writes the row.
#[tokio::test]
async fn a_header_naming_no_length_takes_the_boundary_at_the_heartbeat() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.relay.counts.omit_length.store(true, Ordering::SeqCst);
    trace.append(1, "turn");
    let (id, mut con, _out) = start_with_a_record_in_the_gap(&lab, &trace, "load").await;
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "both, replayed", |e| ns(e) == [1, 2]).await;
    wait_door(&lab, &id, true).await;
    tokio::time::sleep(SETTLE).await;
    let row = lab.agent(&id).await;
    assert_eq!(
        row.load_state, None,
        "the load behind the heartbeat wrote the row: {row:?}"
    );
    trace.append(3, "unload");
    lab.wait_for(&id, "the live unload", |a| {
        a.load_state.as_deref() == Some("unloaded")
    })
    .await;
    con.stop().await;
}

/// **An opening whose position is at the header's length is admitted with
/// nothing read** (Spec 7.2): the door closes with the relay's run and
/// opens again at admin-con's position, the file's end, while the relay
/// holds its stream, sending neither a record nor a heartbeat; the opening
/// takes its boundary there at once, `caught_up` behind its door frame,
/// and the next record is live.
///
/// Perturbation: `measure` ignoring the header's length, and the held
/// relay keeps the opening waiting to its bound.
#[tokio::test]
async fn an_opening_at_the_length_is_admitted_with_nothing_read() {
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(10);
    let mut con = Running::start(cfg, Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    let opened_at = wait_door(&lab, &id, true).await.trace_door_at;

    trace.relay.stop().await;
    wait_door(&lab, &id, false).await;
    trace.relay.hold(true);
    trace.relay.start();
    let until = tokio::time::Instant::now() + Duration::from_secs(3);
    loop {
        let row = lab.agent(&id).await;
        if row.trace_door == Some(true) && row.trace_door_at > opened_at {
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the opening at the length waited on the held relay: {row:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    trace.relay.hold(false);
    trace.append(4, "load");
    lab.wait_for(&id, "the live load", |a| {
        a.load_state.as_deref() == Some("idle")
    })
    .await;
    assert_eq!(ns(&window(&lab, &id)), [1, 2, 3, 4]);
    assert!(marks(&window(&lab, &id)).is_empty());
    assert_eq!(con.status().admissions, 1);
    con.stop().await;
}

/// **A truncation met during an opening's read is marked** (Spec 7.2,
/// nothing is smoothed): with no position on the server, the opening reads
/// a long file toward the header's length, a chunk at a time, and the file
/// is truncated below the opening's offset and rewritten short; the relay
/// answers `truncated`, the opening reads the new file from its start to
/// the new header's length, and the backfill it relays carries the
/// truncation's mark at its front.
#[tokio::test]
async fn a_truncation_during_an_opening_is_marked_at_the_replays_front() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 1_000;
    while body.len() < 4 * 64 * 1024 {
        n += 1;
        body.push_str(&record(n, "turn"));
    }
    trace.append_raw(body.as_bytes());
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(300, Ordering::SeqCst);
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    let until = tokio::time::Instant::now() + SOON;
    while trace.relay.counts.sent.load(Ordering::Relaxed) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening never read"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // Rewritten short while the relay holds, so it meets the whole of it.
    trace.relay.hold(true);
    let short: String = (1..=3).map(|n| record(n, "turn")).collect();
    std::fs::write(&trace.path, short).unwrap();
    trace.relay.counts.chunk_pause_ms.store(0, Ordering::SeqCst);
    trace.relay.hold(false);
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the file", |e| ns(e) == [1, 2, 3]).await;
    let events = window(&lab, &id);
    let marks = marks(&events);
    assert!(
        marks.iter().any(|m| m.contains("while an opening read it")),
        "{marks:?}"
    );
    assert!(
        events.first().is_some_and(|e| e.mark.is_some()),
        "the mark leads the replay: {events:?}"
    );
    con.stop().await;
}

/// Stop the server, run `between` once admin-con has seen the link go, and
/// start the server again on its address with no positions held.
async fn restart_after(lab: &mut Lab, con: &mut Running, between: impl AsyncFnOnce()) {
    let address = lab.listener.address();
    lab.listener.stop().await;
    con.wait("the link down", |s| !s.admitted).await;
    between().await;
    let until = tokio::time::Instant::now() + SOON;
    lab.listener = loop {
        match Listener::start(
            lab.store.clone(),
            &lab.authority,
            &address.to_string(),
            SILENCE,
            lab.models(),
        )
        .await
        {
            Ok(listener) => break listener,
            Err(_) if tokio::time::Instant::now() < until => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => panic!("the listener restarts on its address: {e:#}"),
        }
    };
}

/// **A position the relay refuses at an opening is marked** under a server
/// that holds no position: the file is rewritten in place while the link
/// is down, the opening's read from admin-con's last position is refused
/// and starts again from zero, and the window's first event is the mark.
#[tokio::test]
async fn a_refused_position_at_an_opening_is_marked_under_no_server_position() {
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    restart_after(&mut lab, &mut con, async || {
        std::fs::write(&trace.path, "").unwrap();
        for n in 4..=6 {
            trace.append(n, "turn");
        }
    })
    .await;
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    wait_window(&lab, &id, "the rewritten file", |e| ns(e) == [4, 5, 6]).await;
    let events = window(&lab, &id);
    let first = events
        .first()
        .and_then(|e| e.mark.clone())
        .unwrap_or_default();
    assert!(
        first.contains("the relay refused offset"),
        "{:?}",
        marks(&events)
    );
    assert_eq!(marks(&events).len(), 1, "one mark: {:?}", marks(&events));
    con.stop().await;
}

/// **A new file at an opening is marked** under a server that holds no
/// position: while the link is down the file is replaced by a copy grown
/// past it, a new file whose bytes still verify admin-con's last position,
/// and a new run's relay serves it; the header names the new identity, the
/// opening reads it from zero, and the window's first event is the mark.
#[tokio::test]
async fn a_new_file_at_an_opening_is_marked_under_no_server_position() {
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let mut trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    restart_after(&mut lab, &mut con, async || {
        let old = trace.path.with_extension("1");
        std::fs::rename(&trace.path, &old).unwrap();
        std::fs::copy(&old, &trace.path).unwrap();
        for n in 7..=9 {
            trace.append(n, "turn");
        }
        trace.relay.restart().await;
    })
    .await;
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    wait_window(&lab, &id, "the new file", |e| ns(e) == [1, 2, 3, 7, 8, 9]).await;
    let events = window(&lab, &id);
    let first = events
        .first()
        .and_then(|e| e.mark.clone())
        .unwrap_or_default();
    assert!(first.contains("the relay serves"), "{:?}", marks(&events));
    assert_eq!(marks(&events).len(), 1, "one mark: {:?}", marks(&events));
    con.stop().await;
}

/// **The boundary's bound covers the opening whole, its dials included**:
/// a relay that holds its header past the bound leaves the hello's door
/// closed at the bound, so admin-con is admitted then, not when the header
/// comes.
#[tokio::test]
async fn a_header_held_past_the_bound_leaves_the_door_closed() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    trace
        .relay
        .counts
        .header_delay_ms
        .store(6_000, Ordering::SeqCst);
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(1);
    let started = tokio::time::Instant::now();
    let mut con = Running::start(cfg, Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "admitted after {:?}",
        started.elapsed()
    );
    assert_eq!(lab.agent(&id).await.trace_door, Some(false));
    con.stop().await;
}

/// **One mark per discontinuity**: the server keeps its position while the
/// link drops, the file was rewritten in place while admin-con was not
/// reading, the opening's read is refused at admin-con's last position and
/// marks it, and the replay from the server's position, standing before the
/// same discontinuity, adds no second mark.
#[tokio::test]
async fn a_refused_position_is_marked_once_under_the_servers_position() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut cfg = config(&path);
    cfg.drain_bound = Duration::from_millis(300);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    wait_acknowledged(&lab, &id, &trace).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    // The relay sends nothing while the file is rewritten, and the show's
    // answer cannot land, so the server closes the link holding its
    // position.
    trace.relay.hold(true);
    std::fs::write(&trace.path, "").unwrap();
    for n in 4..=6 {
        trace.append(n, "turn");
    }
    lab.listener.fail_next_land();
    let _ = verb(&lab.listener, &id, "show").await;
    trace.relay.hold(false);
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    wait_window(&lab, &id, "the rewritten file", |e| {
        ns(e) == [1, 2, 3, 4, 5, 6]
    })
    .await;
    tokio::time::sleep(SETTLE).await;
    let refused: Vec<String> = marks(&window(&lab, &id))
        .into_iter()
        .filter(|m| m.contains("refused offset"))
        .collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    con.stop().await;
}

/// **An opening serves its own `show` before any ordinary verb** (Spec
/// 7.2): a person's slow `validate` is queued while the opening reads to
/// its boundary, and the replay behind it is empty. The opening's `show`
/// is served first, inside the opening's deadline, then the `validate`;
/// both answers land and the connection is never closed
/// `admission_incomplete`.
#[tokio::test]
async fn an_opening_serves_its_show_before_a_verb_queued_at_it() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let mut trace = Trace::closed();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "validate"], "unloaded");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    // The relay comes up holding its stream over a record, so the opening
    // waits on its read to the header's length while the person's ask
    // arrives.
    trace.append(1, "turn");
    trace.relay.hold(true);
    trace.relay.start();
    let until = tokio::time::Instant::now() + SOON;
    while trace.relay.counts.connections.load(Ordering::Relaxed) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening never dialed"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // The `validate` takes longer than the opening's deadline.
    invoker.slow("validate", Duration::from_secs(6));
    let listener = lab.listener.clone();
    let asked = id.clone();
    let person = operator(&lab.store, &id).await;
    let validated = tokio::spawn(async move {
        tokio::time::timeout(
            Duration::from_secs(20),
            listener.verb_for_person(&person, &asked, "validate"),
        )
        .await
    });
    tokio::time::sleep(SETTLE).await;
    trace.relay.hold(false);

    let answered = validated.await.unwrap().expect("the validate was answered");
    assert_eq!(answered.unwrap().verb, "validate");
    assert_eq!(invoker.ran(), ["show", "show", "validate"]);
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.last_refusal, None, "{status:?}");
    con.stop().await;
}

/// **A `show` the server asks is never answered `busy`** (Spec 7.2): the
/// queue's bound of ordinary asks fills while an opening reads to its
/// boundary, and the opening's `show` is still taken, served first, and
/// completes the opening; every queued ask is answered after it.
#[tokio::test]
async fn an_openings_show_is_taken_past_a_full_queue() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let mut trace = Trace::closed();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "validate"], "unloaded");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    // The relay comes up holding its stream over a record, so the opening
    // waits on its read to the header's length while the asks arrive.
    trace.append(1, "turn");
    trace.relay.hold(true);
    trace.relay.start();
    let until = tokio::time::Instant::now() + SOON;
    while trace.relay.counts.connections.load(Ordering::Relaxed) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening never dialed"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // A person per ask, so no person's share of the server's outstanding
    // asks stops the queue filling.
    let mut operators = Vec::new();
    for _ in 0..admin_con::VERB_QUEUE {
        operators.push(operator(&lab.store, &id).await);
    }
    let asks: Vec<_> = operators
        .into_iter()
        .map(|person| {
            let listener = lab.listener.clone();
            let asked = id.clone();
            tokio::spawn(async move {
                tokio::time::timeout(
                    Duration::from_secs(20),
                    listener.verb_for_person(&person, &asked, "validate"),
                )
                .await
            })
        })
        .collect();
    tokio::time::sleep(SETTLE).await;
    trace.relay.hold(false);

    for ask in asks {
        let answered = ask.await.unwrap().expect("the ask was answered");
        assert_eq!(answered.unwrap().verb, "validate");
    }
    let ran = invoker.ran();
    assert_eq!(&ran[..2], ["show", "show"], "{ran:?}");
    assert_eq!(ran.len(), 2 + admin_con::VERB_QUEUE, "{ran:?}");
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.last_refusal, None, "{status:?}");
    con.stop().await;
}

/// **A position the server holds past a boundary taken at its bound is
/// caught up already** (Spec 7.2): admin-con relays a long trace and stops;
/// restarted against a relay slower than the opening's bound, it takes its
/// boundary short of what the server acknowledged, and the opening sends
/// `caught_up` at once and resumes live from the server's position. The
/// connection is admitted once, a verb runs, and a record written after is
/// relayed.
#[tokio::test]
async fn an_acknowledgement_past_a_bounded_boundary_is_caught_up() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 2 * 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;

    // A chunk every 200 ms: the opening's 500 ms bound reads a few chunks.
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(200, Ordering::SeqCst);
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_millis(500);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted again", |s| s.admitted).await;
    trace.relay.counts.chunk_pause_ms.store(0, Ordering::SeqCst);
    verb(&lab.listener, &id, "show").await.unwrap();
    trace.append(n + 1, "turn");
    wait_window(&lab, &id, "the record after", |e| {
        ns(e).last() == Some(&(n + 1))
    })
    .await;
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.last_refusal, None, "{status:?}");
    con.stop().await;
}

/// **Only a clean end before a header is a refused position**: a relay
/// that sends half a header and drops, at a redial from a position past
/// zero, is a broken door, not a verdict on the position. The door closes
/// and reopens as an admission, and nothing is marked refused or relayed
/// again from zero.
#[tokio::test]
async fn a_half_header_at_a_redial_closes_the_door_rather_than_refusing() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    let opened = wait_door(&lab, &id, true).await.trace_door_at;

    trace
        .relay
        .counts
        .half_header_next
        .store(true, Ordering::SeqCst);
    trace.relay.kick();
    lab.wait_for(&id, "the door closed and opened again", |a| {
        a.trace_door == Some(true) && a.trace_door_at > opened
    })
    .await;
    trace.append(4, "turn");
    wait_window(&lab, &id, "the fourth", |e| ns(e) == [1, 2, 3, 4]).await;
    let marks = marks(&window(&lab, &id));
    assert!(!marks.iter().any(|m| m.contains("refused")), "{marks:?}");
    con.stop().await;
}

/// **A position the server holds past a bounded boundary is verified before
/// the replay ends** (Spec 7.2): the file is rewritten in place below the
/// acknowledged position while admin-con is down, the restarted opening's
/// boundary falls short of that position, the relay refuses it, and the
/// replacement is replayed behind the boundary with the refusal's mark at
/// its front: its old load writes nothing, and the row stands on the
/// opening's `show`.
#[tokio::test]
async fn a_rewritten_file_below_an_acknowledgement_past_the_boundary_is_replayed() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let filler = |from: u64, bytes: usize| {
        let mut body = String::new();
        let mut n = from;
        while body.len() < bytes {
            body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
            n += 1;
        }
        body
    };
    trace.append_raw(filler(1, 2 * 1024 * 1024).as_bytes());
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "unloaded");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;

    // Rewritten in place, same file: a load at its front, then more than
    // the bound reads, all of it inside the window's ring.
    std::fs::write(&trace.path, record(9_000_000, "load")).unwrap();
    trace.append_raw(filler(10_000_000, 250 * 1024).as_bytes());
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(200, Ordering::SeqCst);
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_millis(500);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted again", |s| s.admitted).await;
    trace.relay.counts.chunk_pause_ms.store(0, Ordering::SeqCst);
    wait_window(&lab, &id, "the rewritten file", |e| {
        ns(e).contains(&9_000_000)
    })
    .await;
    tokio::time::sleep(SETTLE).await;
    let row = lab.agent(&id).await;
    assert_eq!(row.load_state.as_deref(), Some("unloaded"), "{row:?}");
    assert_eq!(row.state_source.as_deref(), Some("show"), "{row:?}");
    let marks = marks(&window(&lab, &id));
    assert!(
        marks
            .iter()
            .any(|m| m.contains("refused the acknowledged offset")),
        "{marks:?}"
    );
    con.stop().await;
}

/// **The verification gets only what remains of the opening's bound**: a
/// restarted admin-con's opening uses its whole bound reading a slow relay,
/// its boundary falls short of the server's position, and the relay then
/// holds the verification dial's header. The verification fails at once,
/// the door reported closed within one bound of the start, not two.
#[tokio::test]
async fn the_verification_gets_only_what_remains_of_the_openings_bound() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < 2 * 1024 * 1024 {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;

    // The opening reads a chunk every 400 ms and gets no heartbeat in its
    // 2 s bound; the verification dial after it meets a held header.
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(400, Ordering::SeqCst);
    let dialed = trace.relay.counts.connections.load(Ordering::SeqCst);
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(2);
    let started = tokio::time::Instant::now();
    let con = Running::start(cfg, Arc::new(NoVerbs));
    while trace.relay.counts.connections.load(Ordering::SeqCst) == dialed {
        assert!(started.elapsed() < SOON, "the opening never dialed");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    trace
        .relay
        .counts
        .header_delay_ms
        .store(10_000, Ordering::SeqCst);
    let row = lab
        .wait_for(&id, "the door reported closed", |a| {
            a.admin.connected && a.trace_door == Some(false)
        })
        .await;
    assert!(
        started.elapsed() < Duration::from_millis(3200),
        "the opening took {:?}: {row:?}",
        started.elapsed()
    );
    con.stop().await;
}

/// **No new opening while an opening's hold stands**: a fake server takes
/// an opening's door frame and holds back its `show`; the relay closes and
/// comes back, and admin-con does not open the door again until that
/// `show` is asked and served, so the earlier opening's `show` can never
/// clear a later opening's hold.
#[tokio::test]
async fn no_opening_is_taken_while_an_openings_hold_stands() {
    let server = FakeServer::start().await;
    let mut trace = Trace::closed();
    let invoker = Service::new(&["show"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    admission_show(&mut reader, &mut write).await;
    // The next frame that is not a heartbeat, or none within `wait`.
    let next = async |reader: &mut super::frames::LineReader<_>, wait: Duration| loop {
        match tokio::time::timeout(wait, reader.next()).await {
            Err(_) => return None,
            Ok(Line::Frame(line)) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Heartbeat => continue,
                frame => return Some(frame),
            },
            Ok(other) => panic!("the connection ended: {other:?}"),
        }
    };

    trace.relay.start();
    match next(&mut reader, SOON).await {
        Some(FromClient::Door { open: true, .. }) => {}
        other => panic!("expected the door opening, got {other:?}"),
    }
    // The opening's `show` is not asked yet. The relay closes and returns.
    trace.relay.stop().await;
    loop {
        match next(&mut reader, SOON).await {
            Some(FromClient::Door { open: false, .. }) => break,
            Some(FromClient::CaughtUp) => continue,
            other => panic!("expected the door closing, got {other:?}"),
        }
    }
    trace.relay.start();
    let early = next(&mut reader, Duration::from_millis(1500)).await;
    assert!(
        early.is_none(),
        "the door opened again while the hold stood: {early:?}"
    );

    let mut ask = serde_json::to_vec(&ToClient::Verb {
        id: 1,
        verb: "show".into(),
        principal: Principal::Server,
    })
    .unwrap();
    ask.push(b'\n');
    write.write_all(&ask).await.unwrap();
    match next(&mut reader, SOON).await {
        Some(FromClient::Verb { id: 1, outcome, .. }) => assert!(outcome.is_some()),
        other => panic!("expected the show's answer, got {other:?}"),
    }
    write.write_all(&landed(1)).await.unwrap();
    match next(&mut reader, SOON).await {
        Some(FromClient::Door { open: true, .. }) => {}
        other => panic!("expected the door opening again, got {other:?}"),
    }
    drop(reader);
    drop(write);
    con.stop().await;
}

/// A trace of `bytes` of small records, acknowledged through its end by an
/// admin-con that then stops: the server holds a position far ahead of
/// where a restarted admin-con's first opening can read to.
async fn acknowledged_long_trace(
    lab: &Lab,
    trace: &Trace,
    bytes: usize,
) -> (AgentId, PathBuf, tempfile::TempDir) {
    let mut body = String::new();
    let mut n = 0u64;
    while body.len() < bytes {
        n += 1;
        body.push_str(&format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n"));
    }
    trace.append_raw(body.as_bytes());
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    con.stop().await;
    lab.wait_for(&id, "admin down", |a| !a.admin.connected)
        .await;
    (id, path, out)
}

/// **The opening's bound keeps a reserve for verifying the server's
/// position**: a restarted admin-con's opening reads a relay too slow to
/// reach the server's far position within the bound, takes its boundary
/// short of it before the reserve, and verifies that position inside what
/// remains, so the door opens on the first attempt and a verb runs.
#[tokio::test]
async fn the_openings_bound_keeps_a_reserve_for_the_verification() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let (id, path, _out) = acknowledged_long_trace(&lab, &trace, 2 * 1024 * 1024).await;
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(300, Ordering::SeqCst);
    let invoker = Service::new(&["show"], "idle");
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(2);
    let started = tokio::time::Instant::now();
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted again", |s| s.admitted).await;
    // A record written now reaches the window live only once an opening has
    // caught up at the server's position.
    trace.append(9_999_999, "turn");
    wait_window(&lab, &id, "the record after the restart", |e| {
        ns(e).contains(&9_999_999)
    })
    .await;
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "caught up after {:?}",
        started.elapsed()
    );
    trace.relay.counts.chunk_pause_ms.store(0, Ordering::SeqCst);
    verb(&lab.listener, &id, "show").await.unwrap();
    con.stop().await;
}

/// **A failed verification moves the next opening forward**: every dial's
/// header is held past the reserve, so each verification fails, but each
/// opening reads on from the boundary the last one measured, until a
/// boundary reaches the server's position and the door opens with nothing
/// to verify; a verb runs.
#[tokio::test]
async fn failed_verifications_move_the_openings_toward_the_servers_position() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let (id, path, _out) = acknowledged_long_trace(&lab, &trace, 512 * 1024).await;
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(100, Ordering::SeqCst);
    trace
        .relay
        .counts
        .header_delay_ms
        .store(1_000, Ordering::SeqCst);
    let invoker = Service::new(&["show"], "idle");
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(2);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted again", |s| s.admitted).await;
    // A record written now reaches the window live only once an opening has
    // caught up at the server's position.
    trace.append(9_999_999, "turn");
    let until = tokio::time::Instant::now() + Duration::from_secs(20);
    while !ns(&window(&lab, &id)).contains(&9_999_999) {
        assert!(
            tokio::time::Instant::now() < until,
            "never caught up after {} dials",
            trace.relay.counts.connections.load(Ordering::SeqCst)
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    trace
        .relay
        .counts
        .header_delay_ms
        .store(0, Ordering::SeqCst);
    trace.relay.counts.chunk_pause_ms.store(0, Ordering::SeqCst);
    verb(&lab.listener, &id, "show").await.unwrap();
    con.stop().await;
}

/// **An opening's `show` asked late is still served first**: a fake server
/// on a one-second cadence takes the door frame, asks a person's slow
/// `validate` at once, and asks the opening's `show` 4.5 s after the frame.
/// The hold on ordinary asks runs on no clock of admin-con's, so the `show`
/// is served first.
#[tokio::test]
async fn an_openings_show_asked_late_is_still_served_first() {
    let server = FakeServer::start().await;
    let mut trace = Trace::closed();
    let invoker = Service::new(&["show", "validate"], "idle");
    invoker.slow("validate", Duration::from_secs(3));
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(1).await;
    admission_show(&mut reader, &mut write).await;
    let next = async |reader: &mut super::frames::LineReader<_>, wait: Duration| loop {
        match tokio::time::timeout(wait, reader.next()).await {
            Err(_) => return None,
            Ok(Line::Frame(line)) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Heartbeat => continue,
                frame => return Some(frame),
            },
            Ok(other) => panic!("the connection ended: {other:?}"),
        }
    };
    let ask = |id: u64, verb: &str, principal: Principal| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.into(),
            principal,
        })
        .unwrap();
        line.push(b'\n');
        line
    };

    trace.relay.start();
    match next(&mut reader, SOON).await {
        Some(FromClient::Door { open: true, .. }) => {}
        other => panic!("expected the door opening, got {other:?}"),
    }
    let opened = tokio::time::Instant::now();
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    write.write_all(&ask(2, "validate", person)).await.unwrap();
    match next(&mut reader, SOON).await {
        Some(FromClient::CaughtUp) => {}
        other => panic!("expected caught_up, got {other:?}"),
    }
    tokio::time::sleep_until(opened + Duration::from_millis(4500)).await;
    write
        .write_all(&ask(1, "show", Principal::Server))
        .await
        .unwrap();
    let mut answered = Vec::new();
    while answered.len() < 2 {
        match next(&mut reader, SOON * 2).await {
            Some(FromClient::Verb { id, .. }) => {
                if id == 1 {
                    write.write_all(&landed(1)).await.unwrap();
                }
                answered.push(id)
            }
            Some(_) => {}
            None => panic!("the answers never came: {answered:?}"),
        }
    }
    assert_eq!(answered, [1, 2], "the opening's show was served first");
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **A new file is marked at a position standing at offset zero**: a live
/// truncation leaves admin-con's position at zero of the file, the link
/// drops and the server restarts holding no position, and meanwhile the
/// file is rotated and a new run's relay serves it before any record is
/// read. The header names a file the position does not, so the window's
/// first event is the replaced-file mark.
#[tokio::test]
async fn a_new_file_at_offset_zero_is_marked() {
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let mut trace = Trace::new();
    for n in 1..=3 {
        trace.append(n, "turn");
    }
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first three", |e| ns(e) == [1, 2, 3]).await;
    std::fs::write(&trace.path, "").unwrap();
    wait_window(&lab, &id, "the truncation's mark", |e| {
        marks(e).iter().any(|m| m.contains("was truncated to"))
    })
    .await;
    restart_after(&mut lab, &mut con, async || {
        std::fs::rename(&trace.path, trace.path.with_extension("1")).unwrap();
        std::fs::write(&trace.path, "").unwrap();
        for n in 7..=9 {
            trace.append(n, "turn");
        }
        trace.relay.restart().await;
    })
    .await;
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    wait_window(&lab, &id, "the new file", |e| ns(e) == [7, 8, 9]).await;
    let events = window(&lab, &id);
    let first = events
        .first()
        .and_then(|e| e.mark.clone())
        .unwrap_or_default();
    assert!(first.contains("the relay serves"), "{:?}", marks(&events));
    con.stop().await;
}

/// **The opening's hold covers whatever deadline the server keeps**: a
/// fake server with a seven-second silence bound, so a one-second cadence,
/// takes the door frame, asks a person's slow `validate`, and asks the
/// opening's `show` six seconds after the frame. No bound admin-con could
/// compute from the cadence holds that long; the hold has none, and the
/// `show` is served first.
#[tokio::test]
async fn the_openings_hold_covers_the_servers_deadline() {
    let server = FakeServer::start().await;
    let mut trace = Trace::closed();
    let invoker = Service::new(&["show", "validate"], "idle");
    invoker.slow("validate", Duration::from_secs(3));
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit_answering(1, Some(7), None).await;
    admission_show(&mut reader, &mut write).await;
    let next = async |reader: &mut super::frames::LineReader<_>, wait: Duration| loop {
        match tokio::time::timeout(wait, reader.next()).await {
            Err(_) => return None,
            Ok(Line::Frame(line)) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Heartbeat => continue,
                frame => return Some(frame),
            },
            Ok(other) => panic!("the connection ended: {other:?}"),
        }
    };
    let ask = |id: u64, verb: &str, principal: Principal| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.into(),
            principal,
        })
        .unwrap();
        line.push(b'\n');
        line
    };

    trace.relay.start();
    match next(&mut reader, SOON).await {
        Some(FromClient::Door { open: true, .. }) => {}
        other => panic!("expected the door opening, got {other:?}"),
    }
    let opened = tokio::time::Instant::now();
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    write.write_all(&ask(2, "validate", person)).await.unwrap();
    tokio::time::sleep_until(opened + Duration::from_secs(6)).await;
    write
        .write_all(&ask(1, "show", Principal::Server))
        .await
        .unwrap();
    let mut answered = Vec::new();
    while answered.len() < 2 {
        match next(&mut reader, SOON * 2).await {
            Some(FromClient::Verb { id, .. }) => {
                if id == 1 {
                    write.write_all(&landed(1)).await.unwrap();
                }
                answered.push(id)
            }
            Some(_) => {}
            None => panic!("the answers never came: {answered:?}"),
        }
    }
    assert_eq!(answered, [1, 2], "the opening's show was served first");
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **The server connection's time is not charged to the hello's opening**:
/// the opening reads a slow relay for its whole read bound, its boundary
/// falling short of the server's position, and the server answers the hello
/// only after a delay longer than the reserve. The verification still has
/// what the measurement left it, so the door stays open and the replay
/// ends, rather than the door closing at once after admission.
#[tokio::test]
async fn a_hello_answered_late_still_leaves_the_verification_its_reserve() {
    use std::os::unix::fs::MetadataExt;
    use std::sync::atomic::Ordering;
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut body = String::new();
    let mut n = 0u64;
    let mut last = String::new();
    while body.len() < 1024 * 1024 {
        n += 1;
        last = format!("{{\"wall_ms\":1,\"payload\":{{\"n\":{n}}}}}\n");
        body.push_str(&last);
    }
    trace.append_raw(body.as_bytes());
    // The server holds the file's end, as the relay names it.
    let meta = std::fs::metadata(&trace.path).unwrap();
    let birth = meta
        .created()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let acknowledged = super::frames::Position {
        generation: format!("{}:{}:{birth}", meta.dev(), meta.ino()),
        offset: trace.len(),
        digest: super::relay::digest(last.as_bytes()),
    };
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(300, Ordering::SeqCst);
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: Duration::from_secs(2),
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, Arc::new(NoVerbs));
    let (mut reader, write) = server
        .admit_late(15, Some(acknowledged), Duration::from_secs(1))
        .await;
    let mut frames = Vec::new();
    let until = tokio::time::Instant::now() + Duration::from_secs(3);
    while let Ok(line) = tokio::time::timeout_at(until, reader.next()).await {
        match line {
            Line::Frame(line) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Heartbeat => {}
                frame => frames.push(frame),
            },
            other => panic!("the connection ended: {other:?}"),
        }
    }
    assert!(
        frames.iter().any(|f| matches!(f, FromClient::CaughtUp)),
        "the replay never ended: {frames:?}"
    );
    assert!(
        !frames
            .iter()
            .any(|f| matches!(f, FromClient::Door { open: false, .. })),
        "the door closed after admission: {frames:?}"
    );
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **The hello's verification runs beside the connection**: the server
/// asks its admission `show` at once, with the silence bound as its
/// deadline, while admin-con verifies a server position past a boundary
/// taken at its bound and the relay holds that dial's header longer than
/// the bound. The `show` is served meanwhile, the admission completes, and
/// the connection is never closed `admission_incomplete`.
#[tokio::test]
async fn the_hellos_verification_runs_beside_the_admissions_show() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let trace = Trace::new();
    let (id, path, _out) = acknowledged_long_trace(&lab, &trace, 6 * 1024 * 1024).await;
    // The opening reads a chunk every 300 ms through its 15 s read, short
    // of the server's position; the relay then holds the verification's
    // header for 5 s, past the 4 s bound.
    trace
        .relay
        .counts
        .chunk_pause_ms
        .store(300, Ordering::SeqCst);
    trace
        .relay
        .counts
        .resume_header_delay_ms
        .store(5_000, Ordering::SeqCst);
    let invoker = Service::new(&["show"], "idle");
    let mut cfg = config(&path);
    cfg.boundary_bound = Duration::from_secs(20);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait_for(Duration::from_secs(25), "admitted again", |s| s.admitted)
        .await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let status = con.status();
    assert_eq!(status.admissions, 1, "{status:?}");
    assert_eq!(status.last_refusal, None, "{status:?}");
    con.stop().await;
}

/// **The admission's `show`, asked, answered and reported landed** as the
/// listener does at every admission where the ceiling grants it: a fake
/// server owes admin-con this before anything else, since the hello holds
/// ordinary asks until the server reports that `show` landed.
/// The frame by which a fake server reports a `show` it asked landed.
fn landed(id: u64) -> Vec<u8> {
    let mut line = serde_json::to_vec(&ToClient::Landed { id }).unwrap();
    line.push(b'\n');
    line
}

async fn admission_show<R, W>(reader: &mut super::frames::LineReader<R>, write: &mut W)
where
    R: tokio::io::AsyncRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    let id = u64::MAX;
    let mut ask = serde_json::to_vec(&ToClient::Verb {
        id,
        verb: "show".into(),
        principal: Principal::Server,
    })
    .unwrap();
    ask.push(b'\n');
    write.write_all(&ask).await.unwrap();
    let until = tokio::time::Instant::now() + SOON;
    loop {
        match tokio::time::timeout_at(until, reader.next()).await {
            Ok(Line::Frame(line)) => {
                if let FromClient::Verb { id: answered, .. } = serde_json::from_str(&line).unwrap()
                    && answered == id
                {
                    write.write_all(&landed(id)).await.unwrap();
                    return;
                }
            }
            Ok(other) => panic!("the connection ended: {other:?}"),
            Err(_) => panic!("the admission's show was never answered"),
        }
    }
}

/// **A `show` that faults keeps the opening's hold**: the opening's `show`
/// answers with a fault, which the listener will not land, so it is about
/// to close the connection; a person's `load` queued at the opening waits
/// rather than running in that window, and the hold ends only with the
/// connection.
#[tokio::test]
async fn a_faulting_openings_show_keeps_the_hold() {
    let server = FakeServer::start().await;
    let mut trace = Trace::closed();
    let invoker = Service::new(&["show", "load"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    admission_show(&mut reader, &mut write).await;
    invoker.fail("show");
    let next = async |reader: &mut super::frames::LineReader<_>, wait: Duration| loop {
        match tokio::time::timeout(wait, reader.next()).await {
            Err(_) => return None,
            Ok(Line::Frame(line)) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Heartbeat => continue,
                frame => return Some(frame),
            },
            Ok(other) => panic!("the connection ended: {other:?}"),
        }
    };
    let ask = |id: u64, verb: &str, principal: Principal| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.into(),
            principal,
        })
        .unwrap();
        line.push(b'\n');
        line
    };

    trace.relay.start();
    match next(&mut reader, SOON).await {
        Some(FromClient::Door { open: true, .. }) => {}
        other => panic!("expected the door opening, got {other:?}"),
    }
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    write.write_all(&ask(2, "load", person)).await.unwrap();
    write
        .write_all(&ask(1, "show", Principal::Server))
        .await
        .unwrap();
    let mut answered = Vec::new();
    while let Some(frame) = next(&mut reader, Duration::from_secs(2)).await {
        if let FromClient::Verb { id, .. } = frame {
            answered.push(id);
        }
    }
    assert_eq!(answered, [1], "only the faulting show was answered");
    assert_eq!(
        invoker.ran(),
        ["show", "show"],
        "the load ran under the hold"
    );
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **A server slow to ask the opening's `show` still finds it first**: the
/// server lands the door slowly and asks the `show` seven seconds after the
/// frame, past any bound of a four-second silence's, with a person's verb
/// queued at the frame. The verb waits.
#[tokio::test]
async fn a_late_openings_show_still_runs_before_a_queued_verb() {
    let server = FakeServer::start().await;
    let mut trace = Trace::closed();
    let invoker = Service::new(&["show", "validate"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(1).await;
    admission_show(&mut reader, &mut write).await;
    let next = async |reader: &mut super::frames::LineReader<_>, wait: Duration| loop {
        match tokio::time::timeout(wait, reader.next()).await {
            Err(_) => return None,
            Ok(Line::Frame(line)) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Heartbeat => continue,
                frame => return Some(frame),
            },
            Ok(other) => panic!("the connection ended: {other:?}"),
        }
    };
    let ask = |id: u64, verb: &str, principal: Principal| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.into(),
            principal,
        })
        .unwrap();
        line.push(b'\n');
        line
    };

    trace.relay.start();
    match next(&mut reader, SOON).await {
        Some(FromClient::Door { open: true, .. }) => {}
        other => panic!("expected the door opening, got {other:?}"),
    }
    let opened = tokio::time::Instant::now();
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    write.write_all(&ask(2, "validate", person)).await.unwrap();
    tokio::time::sleep_until(opened + Duration::from_secs(7)).await;
    assert_eq!(invoker.ran(), ["show"], "the verb ran under the hold");
    write
        .write_all(&ask(1, "show", Principal::Server))
        .await
        .unwrap();
    let mut answered = Vec::new();
    while answered.len() < 2 {
        match next(&mut reader, SOON).await {
            Some(FromClient::Verb { id, .. }) => {
                if id == 1 {
                    write.write_all(&landed(1)).await.unwrap();
                }
                answered.push(id)
            }
            Some(_) => {}
            None => panic!("the answers never came: {answered:?}"),
        }
    }
    assert_eq!(answered, [1, 2], "the opening's show was served first");
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **A closed door's hello holds ordinary asks until its `show` is
/// answered** (Spec 7.2), at the hello as at every opening: the relay is
/// down, a person's `load` is queued, and the admission's `show` faults, so
/// the listener will close the connection. Only the `show` runs; the `load`
/// never starts in that window.
#[tokio::test]
async fn a_closed_door_hello_holds_ordinary_asks_until_its_show() {
    let server = FakeServer::start().await;
    let trace = Trace::closed();
    let invoker = Service::new(&["show", "load"], "idle");
    invoker.fail("show");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    let ask = |id: u64, verb: &str, principal: Principal| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.into(),
            principal,
        })
        .unwrap();
        line.push(b'\n');
        line
    };
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    write.write_all(&ask(2, "load", person)).await.unwrap();
    write
        .write_all(&ask(1, "show", Principal::Server))
        .await
        .unwrap();
    let mut answered = Vec::new();
    let until = tokio::time::Instant::now() + Duration::from_secs(2);
    while let Ok(line) = tokio::time::timeout_at(until, reader.next()).await {
        match line {
            Line::Frame(line) => {
                if let FromClient::Verb { id, .. } = serde_json::from_str(&line).unwrap() {
                    answered.push(id);
                }
            }
            other => panic!("the connection ended: {other:?}"),
        }
    }
    assert_eq!(answered, [1], "only the faulting show was answered");
    assert_eq!(
        invoker.ran(),
        ["show"],
        "the load ran under the hello's hold"
    );
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **The hold ends when the server reports the `show` landed, and not when
/// its answer is sent** (Spec 7.2): a fake server reads the admission's
/// `show`, answered with a state, and reports nothing landed, with a
/// person's `load` queued. The `load` does not run; a `landed` for another
/// id releases nothing; the `landed` for the `show` releases the hold.
#[tokio::test]
async fn a_show_answered_but_not_landed_keeps_the_hold() {
    let server = FakeServer::start().await;
    let trace = Trace::closed();
    let invoker = Service::new(&["show", "load"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        models_dir: None,
        transfer_pace: Default::default(),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    let ask = |id: u64, verb: &str, principal: Principal| {
        let mut line = serde_json::to_vec(&ToClient::Verb {
            id,
            verb: verb.into(),
            principal,
        })
        .unwrap();
        line.push(b'\n');
        line
    };
    let answers = async |reader: &mut super::frames::LineReader<_>, wait: Duration| {
        let mut answered = Vec::new();
        let until = tokio::time::Instant::now() + wait;
        while let Ok(line) = tokio::time::timeout_at(until, reader.next()).await {
            match line {
                Line::Frame(line) => {
                    if let FromClient::Verb { id, outcome, .. } =
                        serde_json::from_str(&line).unwrap()
                    {
                        answered.push((id, outcome.is_some()));
                    }
                }
                other => panic!("the connection ended: {other:?}"),
            }
        }
        answered
    };
    write
        .write_all(&ask(1, "show", Principal::Server))
        .await
        .unwrap();
    let person = Principal::Person {
        person_id: ADA.into(),
    };
    write.write_all(&ask(2, "load", person)).await.unwrap();
    assert_eq!(
        answers(&mut reader, Duration::from_secs(2)).await,
        [(1, true)],
        "the show answered with a state, and nothing else"
    );
    assert_eq!(invoker.ran(), ["show"], "the load ran before the landing");

    write.write_all(&landed(99)).await.unwrap();
    assert_eq!(
        answers(&mut reader, Duration::from_secs(1)).await,
        [],
        "another id's landing released the hold"
    );
    assert_eq!(invoker.ran(), ["show"], "the load ran on another landing");

    write.write_all(&landed(1)).await.unwrap();
    assert_eq!(
        answers(&mut reader, Duration::from_secs(2)).await,
        [(2, true)],
        "the show's landing released the hold"
    );
    assert_eq!(invoker.ran(), ["show", "load"]);
    drop(reader);
    drop(write);
    con.stop().await;
}

/// **An opening's `show` the store does not land keeps the hold until the
/// connection closes** (Spec 7.2), against the real listener: the opening's
/// `show` is answered with a state and its landing stalls, so the listener
/// sends no `landed` and closes the connection at the opening's deadline; a
/// person's `load` queued at the opening never runs on that connection. A
/// stall rather than a failure, since a failed landing closes the
/// connection within milliseconds, before the replay's end and the drain
/// would let the `load` start even without the hold, and so tells the two
/// apart less than a store slow past the opening's deadline does.
#[tokio::test]
async fn an_openings_show_the_store_does_not_land_keeps_the_hold() {
    use std::sync::atomic::Ordering;
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let mut trace = Trace::closed();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "load"], "unloaded");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;

    // The relay comes up holding its stream over a record, so the opening
    // waits on its read to the header's length while the person's ask
    // arrives.
    trace.append(1, "turn");
    trace.relay.hold(true);
    trace.relay.start();
    let until = tokio::time::Instant::now() + SOON;
    while trace.relay.counts.connections.load(Ordering::Relaxed) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening never dialed"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    lab.listener.stall_next_land();
    let listener = lab.listener.clone();
    let asked = id.clone();
    let person = operator(&lab.store, &id).await;
    let loaded = tokio::spawn(async move {
        tokio::time::timeout(
            Duration::from_secs(20),
            listener.verb_for_person(&person, &asked, "load"),
        )
        .await
    });
    tokio::time::sleep(SETTLE).await;
    trace.relay.hold(false);

    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    let answer = loaded.await.unwrap().expect("the load was answered");
    assert!(answer.is_err(), "the load was answered as run: {answer:?}");
    assert!(
        !invoker.ran().iter().any(|v| v == "load"),
        "the load ran before the close: {:?}",
        invoker.ran()
    );
    con.stop().await;
}

/// **admin-con is a conduit: its shutdown asks nothing of the agent**
/// (Spec 8; the operator's ruling of 2026-10-14): with `unload` in the
/// ceiling, a shutdown invokes nothing, the agent left exactly as it stands.
///
/// Perturbation: restore the orderly stop's `unload`, and the shutdown
/// invokes it.
#[tokio::test]
async fn a_shutdown_invokes_nothing_though_the_ceiling_grants_unload() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show", "unload"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    lab.wait_for(&id, "the admission's show", |a| {
        a.state_source.as_deref() == Some("show")
    })
    .await;
    assert_eq!(invoker.ran(), ["show"]);
    con.stop().await;
    assert_eq!(invoker.ran(), ["show"], "the shutdown invoked nothing");
}

/// **admin-con sends the box's `admin.log` upstream, end to end** (Spec
/// 2.14): a line another party's act appended reaches the server through
/// admin-con's log connection on the service, its backlog and its
/// connection's pump, and raises its alert from the box, an `unload`
/// stopped at its save point raising the prompt; a line the service judges
/// came through its own account raises nothing.
#[tokio::test]
async fn admin_con_sends_another_partys_line_upstream() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    log_open(&trace).await;
    let line = |verb: &str, own: bool, outcome: serde_json::Value| LogEvent::Line {
        line: json!({"wall_ms": 1, "command": format!("weaver-admin {verb} karl"), "uid": 1001,
            "verb": verb, "agent": "karl", "outcome": outcome.to_string()}),
        through_service: own,
    };
    trace
        .service
        .log(&line("load", true, json!({"kind": "config_invalid"})));
    trace.service.log(&line(
        "unload",
        false,
        json!({"kind": "save_point_not_taken", "missed": "finished"}),
    ));
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    let found = loop {
        let found = lab.store.alerts_on(&id, 10).await.unwrap();
        if !found.is_empty() {
            break found;
        }
        assert!(tokio::time::Instant::now() < until, "no alert from the box");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    tokio::time::sleep(Duration::from_millis(500)).await;
    let found = if found.len() == 1 {
        lab.store.alerts_on(&id, 10).await.unwrap()
    } else {
        found
    };
    let kinds: Vec<_> = found
        .iter()
        .map(|a| (a.kind.as_str(), a.subject.as_str(), a.source.as_str()))
        .collect();
    assert_eq!(kinds, [("save_point_missed", "unload", "admin")]);
    con.stop().await;
}

/// **A word of the service's outside a kind's shape never holds the plane
/// refused** (Spec 2.14): the log connection closed with a refusal whose
/// word the server's door would refuse as a kind (`Log-Unread`) raises a
/// connector failure of the fixed kind `service_word_unknown`, the word
/// quoted in its message; the server takes it and raises its alert, and a
/// line after it still lands, so the link stood.
///
/// Perturbation (measured 2026-11-27): give `service_<word>` for any word
/// again, and the door refuses the entry and closes the link at every
/// reconnection, so neither alert lands.
#[tokio::test]
async fn a_word_outside_a_kinds_shape_is_a_fixed_kind_and_the_link_stands() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    log_open(&trace).await;
    let mut line = serde_json::to_vec(&json!({"refused": super::admin_service::Refused::new(
        "Log-Unread",
        "a word outside the contract"
    )}))
    .unwrap();
    line.push(b'\n');
    trace.service.log_raw(&line);
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    let failed = loop {
        let found = lab.store.alerts_on(&id, 10).await.unwrap();
        if let Some(a) = found.iter().find(|a| a.subject == "service_word_unknown") {
            break a.clone();
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no alert of the fixed kind: {found:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(
        failed.summary.contains("\"Log-Unread\""),
        "the word quoted: {}",
        failed.summary
    );
    // The log connection is reopened on the backoff.
    let until = tokio::time::Instant::now() + SOON;
    while trace
        .service
        .with(|s| s.opened.iter().filter(|p| **p == Purpose::Log).count())
        < 2
    {
        assert!(
            tokio::time::Instant::now() < until,
            "the log never reopened"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
    trace.service.log(&LogEvent::Line {
        line: json!({"wall_ms": 1, "command": "weaver-admin unload karl", "uid": 1001,
            "verb": "unload", "agent": "karl",
            "outcome": json!({"kind": "save_point_not_taken", "missed": "finished"}).to_string()}),
        through_service: false,
    });
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let found = lab.store.alerts_on(&id, 10).await.unwrap();
        if found.iter().any(|a| a.kind == "save_point_missed") {
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the line after it never landed: {found:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    con.stop().await;
}

/// **No window waits for good on an acknowledgement the server dropped**:
/// with the server dropping the acknowledgements of a full window, as a
/// full write queue does, admin-con's pump sends that window again after
/// a silence bound, the server takes it once and acknowledges it, and the
/// entries behind it follow.
///
/// Perturbation: drop the resend, and the pump stalls on its full window.
#[tokio::test]
async fn a_window_whose_acks_were_dropped_is_sent_again() {
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    log_open(&trace).await;
    lab.listener.drop_entry_acks(crate::link::entries::WINDOW);
    let lines = crate::link::entries::WINDOW as i64 + 8;
    for n in 0..lines {
        trace.service.log(&LogEvent::Line {
            line: json!({"wall_ms": n, "uid": 1001, "verb": "show", "agent": "karl",
                "outcome": json!({"kind": "state", "state": "idle"}).to_string()}),
            through_service: true,
        });
    }
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let taken: Option<i64> =
            sqlx::query_scalar("SELECT max(last_seq) FROM entry_run WHERE agent_id = $1")
                .bind(id.as_str())
                .fetch_one(&lab.store.pool)
                .await
                .unwrap();
        if taken.unwrap_or(0) >= lines {
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the pump stalled at {taken:?} of {lines}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    con.stop().await;
}

/// **A steady stream of entries never postpones the resend**: with the
/// server dropping a full window's acknowledgements and admin-con pushing
/// a line every quarter of the silence bound, the window is sent again
/// within a bound of its last progress, while the stream goes on.
///
/// Perturbation: restart the resend's timer at every wake, and the stream
/// postpones it for as long as it lasts.
#[tokio::test]
async fn a_steady_stream_never_postpones_the_resend() {
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&["show"], "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    log_open(&trace).await;
    let window = crate::link::entries::WINDOW;
    lab.listener.drop_entry_acks(window);
    let service = &trace.service;
    let append = |n: usize| {
        service.log(&LogEvent::Line {
            line: json!({"wall_ms": n, "uid": 1001, "verb": "show", "agent": "karl",
                "outcome": json!({"kind": "state", "state": "idle"}).to_string()}),
            through_service: true,
        });
    };
    for n in 0..window {
        append(n);
    }
    let started = tokio::time::Instant::now();
    // A line every quarter of the bound, for three bounds.
    let stream = async {
        for n in window..window + 12 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            append(n);
        }
    };
    let until = started + Duration::from_secs(8);
    let check = async {
        loop {
            let taken: Option<i64> =
                sqlx::query_scalar("SELECT max(last_seq) FROM entry_run WHERE agent_id = $1")
                    .bind(id.as_str())
                    .fetch_one(&lab.store.pool)
                    .await
                    .unwrap();
            if taken.unwrap_or(0) > window as i64 {
                break;
            }
            assert!(
                tokio::time::Instant::now() < until,
                "the stream postponed the resend: taken through {taken:?}"
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    tokio::select! {
        _ = check => {}
        _ = stream => panic!("the stream ended before the resend"),
    }
    con.stop().await;
}

/// **admin-con with no box fact is admitted with the door closed and no
/// alert** (Spec 7.2): a config holding no `admin_socket`, as the
/// pairing's `adopt` leaves it, on a
/// row whose gate is not enrolled, as a pairing writes it, loads and is run
/// as the binary runs it (`admin_con::run_as_configured`, which chooses its invoker); it
/// is admitted on the admin plane against the real listener, declares an
/// empty ceiling, reads the door closed, and raises no entry, so the agent
/// carries no alert.
///
/// Perturbation: choose the service's invoker with no agent laid, and its
/// unanswered grants raise an alert (measured 2026-11-27).
#[tokio::test]
async fn admin_con_with_no_box_fact_is_admitted_with_the_door_closed_and_no_alert() {
    let Some(lab) = Lab::open().await else { return };
    let out = crate::test_dir::tempdir().unwrap();
    let r#box = format!("box-{}", uuid::Uuid::new_v4().simple());
    let answer = super::verbs::register(
        &lab.store,
        &lab_config(&lab),
        &lab.authority,
        &r#box,
        "karl",
        out.path(),
        Some("lab"),
    )
    .await;
    assert!(answer.ok, "{}", answer.value);
    let id: AgentId = answer.value["agent"].as_str().unwrap().parse().unwrap();
    let path = PathBuf::from(answer.value["configs"][1].as_str().unwrap());
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(
            format!(
                "key_file = {}\n",
                toml::Value::String(answer.value["keys"][1].as_str().unwrap().to_owned())
            )
            .as_bytes(),
        )
        .unwrap();
    sqlx::query(
        "UPDATE agent SET gate_fingerprint = NULL, gate_authority = NULL, gate_state = 'none' \
         WHERE agent_id = $1",
    )
    .bind(id.as_str())
    .execute(&lab.store.pool)
    .await
    .unwrap();
    let cfg = config(&path);
    assert!(cfg.laid().is_none());
    let con = Running::serving(cfg);
    lab.wait_for(&id, "admin-con admitted, the door closed", |a| {
        a.admin.connected && a.trace_door == Some(false)
    })
    .await;
    let row = lab.store.agent(&id).await.unwrap().unwrap();
    assert_eq!(row.ceiling, Some(Vec::new()), "an empty ceiling");
    // An entry raised at the start would have crossed and been applied by
    // now: the pump sends at once, and the drainer polls within a second.
    tokio::time::sleep(Duration::from_secs(3)).await;
    let alerts: i64 = sqlx::query_scalar("SELECT count(*) FROM alert WHERE agent_id = $1")
        .bind(id.as_str())
        .fetch_one(&lab.store.pool)
        .await
        .unwrap();
    assert_eq!(
        alerts, 0,
        "an appliance with no agent laid carries no alert"
    );
    con.stop().await;
}

/// **One box fact, `admin_socket`, chooses** (Spec 7.2): a config without
/// it loads with no agent laid and chooses no invoker; one with it chooses
/// the service's invoker; one naming a retired member, `weaver_admin`,
/// `trace_socket` or `admin_log`, is refused naming it; and a door with no
/// agent laid is closed for that reason, the service never dialed.
///
/// Perturbation: drop the empty path's branch in `dial_relay`, and the door
/// answers the relay's dial error instead (measured 2026-11-25); drop the
/// refusal of a retired member, and the old config loads (measured
/// 2026-11-27).
#[tokio::test]
async fn one_box_fact_chooses_the_invoker_and_retired_members_are_refused() {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::test_dir::tempdir().unwrap();
    let authority =
        crate::link::authority::Authority::init(&dir.path().join("authority"), "weaver-web", &[])
            .unwrap();
    let credential = authority.mint_client("karl", Plane::Admin).unwrap();
    let key_file = dir.path().join("admin-con.key");
    super::client_tests::write_mode(&key_file, &credential.key_pem, 0o640);
    let key_file = key_file.display().to_string();
    let mut table = toml::Table::new();
    for (k, v) in [
        ("server", "127.0.0.1:1"),
        ("server_name", "weaver-web"),
        ("agent", "karl"),
        ("agent_id", "ag-0000000000000001"),
        ("plane", "admin"),
        ("server_certificate", authority.certificate_pem()),
        ("certificate", &credential.certificate_pem),
        ("key_file", &key_file),
    ] {
        table.insert(k.into(), v.into());
    }
    let base = toml::to_string(&table).unwrap();
    let write = |name: &str, extra: &str| {
        let path = dir.path().join(name);
        std::fs::write(&path, format!("{base}{extra}")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        AdminConConfig::load(&path)
    };
    let bare = write("bare.toml", "").unwrap();
    assert!(bare.laid().is_none());
    assert!(matches!(
        admin_con::invoking(&bare).unwrap(),
        admin_con::Invoking::NoAgentLaid
    ));
    let all = write("all.toml", "admin_socket = \"/w\"\n").unwrap();
    assert_eq!(all.laid().unwrap().admin_socket, Path::new("/w"));
    assert!(matches!(
        admin_con::invoking(&all).unwrap(),
        admin_con::Invoking::Service(_)
    ));
    let log = write(
        "log.toml",
        "admin_socket = \"/w\"\nadmin_log = \"/a.log\"\n",
    )
    .unwrap_err()
    .to_string();
    assert!(
        log.ends_with(
            "log.toml: admin_log is retired; admin-con reads the admin log through the service at admin_socket"
        ),
        "{log}"
    );
    // **A retired member is refused by name**, so a config laid for the
    // sudo invoker never starts silently unlaid.
    let old = write("old.toml", "weaver_admin = \"/w\"\n")
        .unwrap_err()
        .to_string();
    assert!(
        old.ends_with(
            "old.toml: weaver_admin is retired; admin-con asks the service at admin_socket"
        ),
        "{old}"
    );
    let older = write(
        "older.toml",
        "trace_socket = \"/t.sock\"\nadmin_socket = \"/w\"\n",
    )
    .unwrap_err()
    .to_string();
    assert!(
        older.ends_with(
            "older.toml: trace_socket is retired; admin-con reads the trace through the service at admin_socket"
        ),
        "{older}"
    );
    let unlaid = admin_con::Reach::new(PathBuf::new(), "karl", None);
    match admin_con::dial_relay(&unlaid, &super::tests::position(0), None).await {
        crate::link::relay::Dial::Closed(why) => assert_eq!(why, admin_con::NO_AGENT_LAID),
        _ => panic!("a door with no agent laid is closed"),
    }
}

/// **A mistyped `local_address` is refused naming the member** (Spec 8):
/// the member is appended after every adopt, so it is a likely error, and
/// both connectors' loads name it; a well-formed one loads.
///
/// Perturbation: drop `local_address` from admin-con's member list, and its
/// refusal names no member; drop the check by name in `client::parse_config`,
/// and the refusal names the file's first member, since serde's flatten
/// drops the member's place (each measured 2026-11-25).
#[tokio::test]
async fn a_mistyped_local_address_is_refused_naming_the_member() {
    use std::os::unix::fs::PermissionsExt;
    let dir = crate::test_dir::tempdir().unwrap();
    let authority =
        crate::link::authority::Authority::init(&dir.path().join("authority"), "weaver-web", &[])
            .unwrap();
    for (plane, extra) in [
        (Plane::Admin, ""),
        (Plane::Gate, "gate_socket = \"/g.sock\"\n"),
    ] {
        let credential = authority.mint_client("karl", plane).unwrap();
        let key_file = dir.path().join(format!("{}-con.key", plane.as_str()));
        super::client_tests::write_mode(&key_file, &credential.key_pem, 0o640);
        let key_file = key_file.display().to_string();
        let mut table = toml::Table::new();
        for (k, v) in [
            ("server", "127.0.0.1:1"),
            ("server_name", "weaver-web"),
            ("agent", "karl"),
            ("agent_id", "ag-0000000000000001"),
            ("plane", plane.as_str()),
            ("server_certificate", authority.certificate_pem()),
            ("certificate", &credential.certificate_pem),
            ("key_file", &key_file),
        ] {
            table.insert(k.into(), v.into());
        }
        let base = format!("{}{extra}", toml::to_string(&table).unwrap());
        let load = |local: &str| {
            let path = dir.path().join(format!("{}.toml", plane.as_str()));
            std::fs::write(&path, format!("{base}local_address = \"{local}\"\n")).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            match plane {
                Plane::Admin => AdminConConfig::load(&path).map(|c| c.link.local_address),
                Plane::Gate => {
                    super::gate_con::GateConConfig::load(&path).map(|c| c.link.local_address)
                }
            }
        };
        assert_eq!(
            load("10.0.0.7").unwrap(),
            Some("10.0.0.7".parse().unwrap()),
            "{plane:?}"
        );
        let why = load("10.0.0.300").unwrap_err().to_string();
        assert!(why.contains("the member local_address"), "{plane:?}: {why}");
        assert!(
            !why.contains("10.0.0.300"),
            "the value is never quoted: {why}"
        );
    }
}

/// **A trace the service closes before its header, as a relay whose window
/// passed, is opened once more** (Spec 7.2;
/// `weaver-admin-operator-contract` section 8.5): the second opening is
/// admitted at the same offset, and the stream resumes with no mark.
///
/// Perturbation (measured 2026-11-27): drop the confirmation, and the close
/// is read as the relay's refusal of the offset, marked, and the file is
/// relayed again from its start.
#[tokio::test]
async fn a_close_before_the_header_is_opened_once_more_and_a_passed_window_admits_it() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    trace.append(2, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first two", |e| ns(e) == [1, 2]).await;
    trace.service.window_passes_next();
    trace
        .relay
        .counts
        .kicks
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    tokio::time::sleep(SETTLE).await;
    trace.append(3, "turn");
    wait_window(&lab, &id, "the third", |e| ns(e).last() == Some(&3)).await;
    tokio::time::sleep(SETTLE).await;
    let events = window(&lab, &id);
    assert_eq!(ns(&events), [1, 2, 3]);
    assert!(marks(&events).is_empty(), "{:?}", marks(&events));
    assert!(
        trace.service.with(|s| !s.window_next),
        "the passed window was met"
    );
    con.stop().await;
}

/// **A relay that died after the service dialed it closes the door, and is
/// never read as a refusal of the position** (Spec 7.2;
/// `weaver-admin-operator-contract` section 8.5): the service's `open`, a
/// close before the header, and a second opening refused
/// `relay_unreachable`, a closed door with no mark and no alert.
///
/// Perturbation (measured 2026-11-27): map `relay_unreachable` to the
/// relay's refusal, and the offset's refusal is marked.
#[tokio::test]
async fn a_relay_that_died_closes_the_door_with_no_mark_and_no_alert() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    trace.append(1, "turn");
    trace.append(2, "turn");
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut con = Running::start(config(&path), Arc::new(NoVerbs));
    con.wait("admitted", |s| s.admitted).await;
    wait_window(&lab, &id, "the first two", |e| ns(e) == [1, 2]).await;
    wait_door(&lab, &id, true).await;
    trace.service.relay_dies_next();
    trace
        .relay
        .counts
        .kicks
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    wait_door(&lab, &id, false).await;
    tokio::time::sleep(SETTLE).await;
    let events = window(&lab, &id);
    assert_eq!(ns(&events), [1, 2]);
    assert!(marks(&events).is_empty(), "{:?}", marks(&events));
    let alerts: i64 = sqlx::query_scalar("SELECT count(*) FROM alert WHERE agent_id = $1")
        .bind(id.as_str())
        .fetch_one(&lab.store.pool)
        .await
        .unwrap();
    assert_eq!(alerts, 0, "a relay that died raises no alert");
    con.stop().await;
}

/// **A refusal of the trace opening is a closed door, and a word that says
/// admin-con or its config is at fault raises one entry per change of
/// word** (Spec 7.2), not one at every retry on the backoff: three openings
/// refused `version_unknown` raise one; an admission clears it, and the
/// same word after it raises one more; `relay_unreachable` and `full`
/// raise none.
#[tokio::test]
async fn a_refused_trace_opening_is_a_closed_door_with_one_entry_per_change() {
    let trace = Trace::new();
    let entries = Entries::new("admin-con");
    let reach = admin_con::Reach::new(trace.socket.clone(), "karl", Some(entries.clone()));
    let at = super::tests::position(0);
    let kinds = |entries: &Entries| -> Vec<String> {
        entries
            .pending()
            .iter()
            .filter_map(|(_, e)| e["kind"].as_str().map(str::to_owned))
            .collect()
    };
    trace
        .service
        .refuse(Some(Purpose::Trace), word::VERSION_UNKNOWN);
    for _ in 0..3 {
        match admin_con::dial_relay(&reach, &at, None).await {
            Dial::Shut { word: w, .. } => assert_eq!(w, word::VERSION_UNKNOWN),
            _ => panic!("a refused opening is a closed door"),
        }
    }
    assert_eq!(kinds(&entries), ["service_version_unknown"]);
    trace.service.with(|s| s.refuse = None);
    assert!(matches!(
        admin_con::dial_relay(&reach, &at, None).await,
        Dial::Open(_)
    ));
    trace
        .service
        .refuse(Some(Purpose::Trace), word::VERSION_UNKNOWN);
    let _ = admin_con::dial_relay(&reach, &at, None).await;
    for quiet in [word::FULL, word::RELAY_UNREACHABLE] {
        trace.service.refuse(Some(Purpose::Trace), quiet);
        assert!(matches!(
            admin_con::dial_relay(&reach, &at, None).await,
            Dial::Shut { .. }
        ));
    }
    assert_eq!(
        kinds(&entries),
        ["service_version_unknown", "service_version_unknown"]
    );
}

/// The trace openings the trace's fake service has admitted.
fn trace_openings(trace: &Trace) -> usize {
    trace
        .service
        .with(|s| s.opened.iter().filter(|p| **p == Purpose::Trace).count())
}

/// **A close before the header is confirmed under a deadline only where
/// the deadline leaves room** (Spec 7.2; the brief's decision 5), the arm
/// `measure` and `verify` take with their opening's deadline: with room, a
/// relay whose window passed admits the second opening; with too little,
/// the first close is the refusal of the position and no second opening is
/// made.
///
/// Perturbation (measured 2026-11-27): drop the room's check, and a second
/// opening is made with too little room and admitted.
#[tokio::test]
async fn a_close_under_a_deadline_is_confirmed_only_with_room() {
    let trace = Trace::new();
    trace.append(1, "turn");
    let reach = admin_con::Reach::new(trace.socket.clone(), "karl", None);
    let at = super::tests::position(0);
    trace.service.window_passes_next();
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    assert!(matches!(
        admin_con::dial_relay(&reach, &at, Some(until)).await,
        Dial::Open(_)
    ));
    assert_eq!(trace_openings(&trace), 2);
    trace.service.window_passes_next();
    let until = tokio::time::Instant::now() + Duration::from_millis(1500);
    assert!(matches!(
        admin_con::dial_relay(&reach, &at, Some(until)).await,
        Dial::Refused
    ));
    assert_eq!(trace_openings(&trace), 3, "no second opening without room");
}

/// **A confirming opening that runs out of time is a closed door, not the
/// relay's refusal** (Spec 7.2; `weaver-admin-operator-contract` section
/// 8.5): a first opening closes before the header, the second is admitted
/// by the service and sends no header, and it is cut `CONFIRM_MARGIN`
/// short of the deadline as `Dial::Closed`, so the caller places no mark
/// and keeps its position.
///
/// Perturbation (measured 2026-11-27): read the timeout as `Dial::Refused`
/// again, and the slow relay is a refusal of the position; drop the
/// margin, and the second opening runs to the caller's own deadline.
#[tokio::test]
async fn a_confirming_opening_that_runs_out_of_time_is_a_closed_door() {
    let trace = Trace::new();
    trace.append(1, "turn");
    let reach = admin_con::Reach::new(trace.socket.clone(), "karl", None);
    let at = super::tests::position(7);
    trace.service.window_passes_then_stalls();
    let started = tokio::time::Instant::now();
    let until = started + Duration::from_secs(3);
    match admin_con::dial_relay(&reach, &at, Some(until)).await {
        Dial::Closed(why) => assert!(why.contains("position kept"), "{why}"),
        Dial::Refused => panic!("a timeout read as the relay's refusal"),
        _ => panic!("a stalled confirmation is a closed door"),
    }
    let took = started.elapsed();
    assert!(
        took < Duration::from_millis(2600),
        "cut short of the deadline by its margin, took {took:?}"
    );
    assert_eq!(trace_openings(&trace), 2);
}

/// **Every word the service can refuse a trace opening with is a closed
/// door**, each spelled as the contract's table has it (the brief's trace
/// column), and the words that say admin-con or its config is at fault
/// each raise one entry; `opening_late`, `full` and `relay_unreachable`
/// raise none.
#[tokio::test]
async fn every_word_refusing_a_trace_opening_is_a_closed_door() {
    let trace = Trace::new();
    let at = super::tests::position(0);
    for (refusal, raises) in [
        ("opening_malformed", true),
        ("opening_late", false),
        ("version_unknown", true),
        ("purpose_unknown", true),
        ("name_refused", true),
        ("full", false),
        ("relay_unreachable", false),
    ] {
        let entries = Entries::new("admin-con");
        let reach = admin_con::Reach::new(trace.socket.clone(), "karl", Some(entries.clone()));
        trace.service.refuse(Some(Purpose::Trace), refusal);
        match admin_con::dial_relay(&reach, &at, None).await {
            Dial::Shut { word: w, .. } => assert_eq!(w, refusal),
            _ => panic!("{refusal}: a refused opening is a closed door"),
        }
        let kinds: Vec<String> = entries
            .pending()
            .iter()
            .filter_map(|(_, e)| e["kind"].as_str().map(str::to_owned))
            .collect();
        let expected: Vec<String> = if raises {
            vec![format!("service_{refusal}")]
        } else {
            vec![]
        };
        assert_eq!(kinds, expected, "{refusal}");
    }
}

/// Wait until admin-con holds its log connection on the trace's service.
async fn log_open(trace: &Trace) {
    let until = tokio::time::Instant::now() + SOON;
    while !trace.service.with(|s| s.opened.contains(&Purpose::Log)) {
        assert!(tokio::time::Instant::now() < until, "no log connection");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(50)).await;
}

// **The loop through admin-con** (Spec 7.4; the loop's carry, child 3).

/// The ten lines of the operator contract's version 2.
const LOOP_TEN: [&str; 10] = [
    "show",
    "validate",
    "load",
    "unload",
    "stop",
    "save-point",
    "restore",
    "force-unload",
    "install-loop",
    "read-loop",
];

/// The ceiling on the row, sorted.
fn sorted(mut verbs: Vec<String>) -> Vec<String> {
    verbs.sort();
    verbs
}

/// **A loop goes in from a person's ask and reads back, through the real
/// listener, admin-con and its service** (Spec 7.4): the service speaks
/// version 2, so admin-con's hello declares the ten lines and states
/// `loop`; before any install the read answers none; the install lays the
/// bytes as saved, the service answering `loop_installed`; the read answers
/// those bytes and their digest; each reached the service for the person.
///
/// Perturbation (measured 2026-12-01): state no `loop` in admin-con's
/// hello, and the install is refused outside the ceiling.
#[tokio::test]
async fn a_loop_goes_in_and_reads_back_through_admin_con() {
    use super::listener::LoopBack;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&LOOP_TEN, "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(
        sorted(row.ceiling.expect("the ceiling is on the row")),
        sorted(LOOP_TEN.map(String::from).to_vec())
    );
    assert_eq!(lab.listener.takes_loops(&id), Some(true));
    let person = operator(&lab.store, &id).await;
    let read = tokio::time::timeout(SOON, lab.listener.read_loop_for_person(&person, &id))
        .await
        .expect("the read was answered in time");
    assert!(matches!(read, Ok(LoopBack::None)), "{read:?}");
    let bytes = b"loop = compose()\n".to_vec();
    let sha = super::admin_service::sha256_hex(&bytes);
    let install = saved_install(&lab.store, &id, &person.person_id, &bytes).await;
    let done = tokio::time::timeout(
        SOON,
        lab.listener.install_loop_for_person(&person, &id, install),
    )
    .await
    .expect("the install was answered in time")
    .unwrap();
    assert_eq!(done.exit_code, Some(0), "{done:?}");
    assert_eq!(done.answer.as_ref().unwrap()["sha256"], sha);
    assert_eq!(
        invoker.fake.with(|s| s.installs.clone()),
        vec![bytes.clone()]
    );
    match tokio::time::timeout(SOON, lab.listener.read_loop_for_person(&person, &id))
        .await
        .expect("the read was answered in time")
    {
        Ok(LoopBack::Laid {
            sha256,
            bytes: back,
            ..
        }) => {
            assert_eq!(sha256, sha);
            assert_eq!(back, bytes);
        }
        other => panic!("{other:?}"),
    }
    let mine = Principal::Person {
        person_id: person.person_id.clone(),
    };
    let ran: Vec<(String, Principal)> = invoker.fake.with(|s| s.ran.clone());
    let loops: Vec<&str> = ran
        .iter()
        .filter(|(_, p)| *p == mine)
        .map(|(v, _)| v.as_str())
        .collect();
    assert_eq!(loops, ["read-loop", "install-loop", "read-loop"]);
    con.stop().await;
}

/// **A version 1 service: admin-con states no `loop`, declares the eight,
/// and a person's loop ask is refused at the server** (Spec 7.4): the
/// service grants all ten, admin-con opens it at 1, and the hello carries
/// neither line nor the capability, so the install never leaves the server.
///
/// Perturbation (measured 2026-12-01): let the service invoker say it
/// speaks the loop at every version, and the listener reads the connection
/// as taking loops.
#[tokio::test]
async fn a_version_1_service_states_no_loop_and_is_asked_none() {
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let invoker = Service::new(&LOOP_TEN, "idle");
    invoker.fake.with(|s| s.speaks = 1);
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(
        sorted(row.ceiling.expect("the ceiling is on the row")),
        sorted(LOOP_TEN[..8].iter().map(|v| (*v).to_owned()).collect())
    );
    assert_eq!(lab.listener.takes_loops(&id), Some(false));
    let person = operator(&lab.store, &id).await;
    let install = saved_install(&lab.store, &id, &person.person_id, b"loop = compose()\n").await;
    let refused = tokio::time::timeout(
        SOON,
        lab.listener.install_loop_for_person(&person, &id, install),
    )
    .await
    .expect("the install was answered in time");
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "install-loop"),
        "{refused:?}"
    );
    assert!(invoker.fake.with(|s| s.installs.is_empty()));
    con.stop().await;
}

// **Gate-con at the loop's install through admin-con** (Spec 7.4; the
// loop's carry, child 5).

/// The twelve lines of the operator contract's version 3.
#[cfg(feature = "enrollment")]
const GATE_TWELVE: [&str; 12] = [
    "show",
    "validate",
    "load",
    "unload",
    "stop",
    "save-point",
    "restore",
    "force-unload",
    "install-loop",
    "read-loop",
    "gate-request",
    "gate-adopt",
];

/// The row's gate as an appliance's pairing leaves it: not enrolled.
#[cfg(feature = "enrollment")]
async fn gate_none(lab: &Lab, id: &AgentId) {
    sqlx::query(
        "UPDATE agent SET gate_state = 'none', gate_fingerprint = NULL, gate_authority = NULL \
         WHERE agent_id = $1",
    )
    .bind(id.as_str())
    .execute(&lab.store.pool)
    .await
    .unwrap();
}

/// **Gate-con is enrolled at a person's loop install, through the real
/// listener, admin-con and its service** (Spec 7.4, 8.2, 2.12): the service
/// speaks version 3, so admin-con declares the twelve lines and states
/// `gate`; the install answers `loop_installed`, the service makes gate-con's
/// key and request with this repository's `request`, the console signs it
/// and moves the row's gate to `live`, and the service adopts the console's
/// answer with this repository's `adopt`, laying the config with its gate
/// socket appended. The config names the gate plane, the agent, and the
/// certificate whose fingerprint the row holds; the answer carried no
/// admin-con certificate; a later install asks nothing of gate-con. Each
/// ask reached the service as the person's.
///
/// Perturbations: state no `gate` in admin-con's hello, and the install
/// enrolls nothing; let the service invoker open every service at version 2,
/// and admin-con states no `gate`.
#[cfg(feature = "enrollment")]
#[tokio::test]
async fn gate_con_is_enrolled_at_the_loops_install_through_admin_con() {
    use super::gate_enrollment::{Console, Gate};
    use super::register::CredentialState;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    gate_none(&lab, &id).await;
    let invoker = Service::new(&GATE_TWELVE, "idle");
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(
        sorted(row.ceiling.expect("the ceiling is on the row")),
        sorted(GATE_TWELVE.map(String::from).to_vec())
    );
    assert_eq!(lab.listener.takes_gates(&id), Some(true));
    let person = operator(&lab.store, &id).await;
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let done = tokio::time::timeout(
        SOON,
        console.install_loop(
            &person,
            &id,
            saved_install(&lab.store, &id, &person.person_id, b"loop = compose()\n").await,
        ),
    )
    .await
    .expect("the install was answered in time")
    .unwrap();
    assert_eq!(done.outcome.exit_code, Some(0), "{done:?}");
    let Gate::Enrolled {
        fingerprint,
        config_sha256,
    } = done.gate
    else {
        panic!("gate-con was not enrolled: {:?}", done.gate);
    };
    let row = lab.agent(&id).await;
    assert_eq!(row.gate.state, CredentialState::Live);
    assert_eq!(row.gate.fingerprint.as_deref(), Some(fingerprint.as_str()));

    // The box's config: the console's answer adopted, its socket appended.
    let laid = invoker.fake.with(|s| super::fake_service::gate_paths(s).2);
    let text = std::fs::read_to_string(&laid).unwrap();
    assert_eq!(
        super::admin_service::sha256_hex(text.as_bytes()),
        config_sha256
    );
    let table: toml::Table = text.parse().unwrap();
    assert_eq!(table["plane"].as_str(), Some("gate"));
    assert_eq!(table["agent_id"].as_str(), Some(id.as_str()));
    assert_eq!(
        table["gate_socket"].as_str(),
        Some(super::fake_service::FAKE_GATE_SOCKET)
    );
    assert_eq!(table["server"].as_str(), Some(cfg.gate_address()));
    let certificate = table["certificate"].as_str().unwrap();
    let der = rustls_pemfile::certs(&mut certificate.as_bytes())
        .next()
        .unwrap()
        .unwrap();
    assert_eq!(super::authority::fingerprint(der.as_ref()), fingerprint);
    let adopts = invoker.fake.with(|s| s.adopts.clone());
    assert_eq!(adopts.len(), 1);
    let answer: serde_json::Value = serde_json::from_slice(&adopts[0]).unwrap();
    assert!(
        answer.get("gate").is_some() && answer.get("admin").is_none(),
        "the gate plane's answer alone: {answer}"
    );

    // Enrolled once: a later install asks nothing of gate-con.
    let again = tokio::time::timeout(
        SOON,
        console.install_loop(
            &person,
            &id,
            saved_install(&lab.store, &id, &person.person_id, b"loop = compose()\n").await,
        ),
    )
    .await
    .expect("the install was answered in time")
    .unwrap();
    assert!(
        matches!(again.gate, Gate::AlreadyEnrolled(CredentialState::Live)),
        "{again:?}"
    );
    let mine = Principal::Person {
        person_id: person.person_id.clone(),
    };
    let ran: Vec<(String, Principal)> = invoker.fake.with(|s| s.ran.clone());
    let asked: Vec<&str> = ran
        .iter()
        .filter(|(_, p)| *p == mine)
        .map(|(v, _)| v.as_str())
        .collect();
    assert_eq!(
        asked,
        ["install-loop", "gate-request", "gate-adopt", "install-loop"]
    );
    con.stop().await;
}

/// **A version 2 service: admin-con states `loop` and no `gate`, and an
/// install enrolls nothing** (Spec 7.4): the service grants all twelve and
/// speaks 2, so admin-con opens it at 2, declares the ten and states `loop`
/// alone; the install lands and gate-con is not asked, the row's gate still
/// `none` for a later install.
///
/// Perturbation: let the service invoker say it speaks the enrollment at
/// version 2, and the listener reads the connection as taking it.
#[cfg(feature = "enrollment")]
#[tokio::test]
async fn a_version_2_service_states_no_gate_and_an_install_enrolls_nothing() {
    use super::gate_enrollment::{Console, Gate};
    use super::register::CredentialState;
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    gate_none(&lab, &id).await;
    let invoker = Service::new(&GATE_TWELVE, "idle");
    invoker.fake.with(|s| s.speaks = 2);
    let mut con = Running::start(config(&path), invoker.clone());
    con.wait("admitted", |s| s.admitted).await;
    let row = lab
        .wait_for(&id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(
        sorted(row.ceiling.expect("the ceiling is on the row")),
        sorted(LOOP_TEN.map(String::from).to_vec())
    );
    assert_eq!(lab.listener.takes_loops(&id), Some(true));
    assert_eq!(lab.listener.takes_gates(&id), Some(false));
    let person = operator(&lab.store, &id).await;
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let install = saved_install(&lab.store, &id, &person.person_id, b"loop = compose()\n").await;
    let done = tokio::time::timeout(SOON, console.install_loop(&person, &id, install))
        .await
        .expect("the install was answered in time")
        .unwrap();
    assert_eq!(done.outcome.exit_code, Some(0), "{done:?}");
    assert!(matches!(done.gate, Gate::NotCarried), "{done:?}");
    assert_eq!(lab.agent(&id).await.gate.state, CredentialState::None);
    assert!(
        !invoker.ran().iter().any(|v| v.starts_with("gate-")),
        "{:?}",
        invoker.ran()
    );
    con.stop().await;
}

/// **admin-con answers a loop frame it may not run without running it**
/// (Spec 7.4, 8): an install whose bytes are not the digest it names is
/// answered `not_started` as malformed; an install and a read outside the
/// ceiling are answered `outside_ceiling`, the read in a `loop` frame; a
/// `verb` frame naming a loop's line is answered `not_started`. Nothing
/// reaches the service, and the connection is kept.
///
/// Perturbation (measured 2026-12-01): drop the digest check at the frame,
/// and the first install is answered `outside_ceiling` rather than as
/// malformed.
#[tokio::test]
async fn admin_con_answers_a_loop_frame_it_may_not_run_without_running_it() {
    use super::frames::WireBytes;
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let invoker = Service::new(&["show"], "idle");
    let cfg = AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
        models_dir: None,
        transfer_pace: Default::default(),
    };
    let con = Running::start(cfg, invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    let line = |frame: &ToClient| {
        let mut line = serde_json::to_vec(frame).unwrap();
        line.push(b'\n');
        line
    };
    let answer = async |reader: &mut super::frames::LineReader<_>, want: u64| loop {
        match tokio::time::timeout(SOON, reader.next())
            .await
            .expect("an answer")
        {
            Line::Frame(line) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                FromClient::Verb { id, error, .. } if id == want => return ("verb", error),
                FromClient::Loop { id, error, .. } if id == want => return ("loop", error),
                _ => {}
            },
            other => panic!("the connection ended: {other:?}"),
        }
    };
    let bytes = b"loop = 1\n".to_vec();
    let sha = super::admin_service::sha256_hex(&bytes);
    let other = super::admin_service::sha256_hex(b"loop = 2\n");
    let asks = [
        (
            ToClient::InstallLoop {
                id: 1,
                principal: Principal::Server,
                sha256: other,
                bytes: WireBytes::of(&bytes),
                name: None,
                max_decodes: None,
            },
            "verb",
            VerbFault::NOT_STARTED,
            "malformed",
        ),
        (
            ToClient::InstallLoop {
                id: 2,
                principal: Principal::Server,
                sha256: sha,
                bytes: WireBytes::of(&bytes),
                name: None,
                max_decodes: None,
            },
            "verb",
            VerbFault::OUTSIDE_CEILING,
            "install-loop",
        ),
        (
            ToClient::ReadLoop {
                id: 3,
                principal: Principal::Server,
                name: None,
            },
            "loop",
            VerbFault::OUTSIDE_CEILING,
            "read-loop",
        ),
        (
            ToClient::Verb {
                id: 4,
                verb: "read-loop".into(),
                principal: Principal::Server,
            },
            "verb",
            VerbFault::NOT_STARTED,
            "own frame",
        ),
    ];
    for (n, (ask, frame, kind, says)) in asks.into_iter().enumerate() {
        write.write_all(&line(&ask)).await.unwrap();
        let (came, error) = answer(&mut reader, n as u64 + 1).await;
        let error = error.expect("a typed error");
        assert_eq!(came, frame, "ask {}", n + 1);
        assert_eq!(error.kind, kind, "ask {}: {error:?}", n + 1);
        assert!(error.message.contains(says), "ask {}: {error:?}", n + 1);
    }
    write
        .write_all(&line(&ToClient::Verb {
            id: 5,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    let (_, error) = answer(&mut reader, 5).await;
    assert!(error.is_none(), "the connection was kept");
    assert_eq!(invoker.ran(), ["show"], "nothing of the loop ran");
    assert!(invoker.fake.with(|s| s.installs.is_empty()));
    con.stop().await;
}

/// The fifteen lines of the operator contract's version 4.
const PROMPT_FIFTEEN: [&str; 15] = [
    "show",
    "validate",
    "load",
    "unload",
    "stop",
    "save-point",
    "restore",
    "force-unload",
    "install-loop",
    "read-loop",
    "gate-request",
    "gate-adopt",
    "seed",
    "read-prompt",
    "list-save-points",
];

/// admin-con's config for a fake server and a fake relay.
fn prompt_config(server: &FakeServer, trace: &Trace) -> AdminConConfig {
    AdminConConfig {
        link: server.link(Plane::Admin),
        admin_socket: Some(trace.socket.clone()),
        backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
        verb_bound: admin_con::VERB_BOUND,
        check_bound: admin_con::CHECK_BOUND,
        stop_grace: GRACE,
        grants_bound: Duration::from_secs(super::client::HELLO_SECS),
        boundary_bound: admin_con::BOUNDARY_BOUND,
        drain_bound: admin_con::DRAIN_BOUND,
        models_dir: None,
        transfer_pace: Default::default(),
    }
}

/// A frame as one line.
fn frame_line(frame: &ToClient) -> Vec<u8> {
    let mut line = serde_json::to_vec(frame).unwrap();
    line.push(b'\n');
    line
}

/// The next `verb`, `prompt` or `loop` frame answering `want`, others
/// passed over.
async fn answer_to(
    reader: &mut super::frames::LineReader<impl tokio::io::AsyncRead + Unpin>,
    want: u64,
) -> FromClient {
    loop {
        match tokio::time::timeout(SOON, reader.next())
            .await
            .expect("an answer")
        {
            Line::Frame(line) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                answer @ (FromClient::Verb { id, .. }
                | FromClient::Prompt { id, .. }
                | FromClient::Loop { id, .. })
                    if id == want =>
                {
                    return answer;
                }
                _ => {}
            },
            other => panic!("the connection ended: {other:?}"),
        }
    }
}

/// **admin-con carries the prompt and a previous state at version 4**
/// (Spec 7.4, 8; the contract's section 8.12): its hello states `prompt`
/// beside a ceiling carrying `seed`, `read-prompt` and `list-save-points`;
/// an `install_prompt` reaches the service as sent and is answered by a
/// `verb` frame carrying `prompt_seeded`; a `read_prompt` is answered by a
/// `prompt` frame carrying the prompt kept and its bytes; a `verb` frame
/// naming `list-save-points` is answered with the listing; and a
/// `restore_named` reaches the service by name and is answered by a `verb`
/// frame. On a version 3 service the hello states no `prompt`.
///
/// Perturbation (measured 2026-12-05): drop `prompts` from the hello's
/// capabilities, and the first assertion fails.
#[tokio::test]
async fn admin_con_carries_the_prompt_and_a_previous_state_at_version_4() {
    use super::frames::WireBytes;
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let invoker = Service::new(&PROMPT_FIFTEEN, "unloaded");
    invoker.fake.with(|s| {
        // Version 4's prompt at a service of version 7, whose prompt runs
        // on `seed`; version 8's is the next test's.
        s.speaks = 7;
        s.bytes_wait = Duration::from_millis(500);
        s.save_points = serde_json::json!({"kind": "save_points", "lines": [{
            "name": "0001-a.save-point",
            "sha256": super::admin_service::sha256_hex(b"0001"),
            "ordinal": 1,
            "taken": "2026-12-04T23:15:00Z",
            "how": "published",
            "prompt": null,
            "loadable": true,
        }]});
    });
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, mut reader, mut write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::PROMPT.to_owned()),
        "the hello states prompt"
    );
    let ceiling = ceiling.expect("a ceiling");
    for line in ["seed", "read-prompt", "list-save-points"] {
        assert!(ceiling.contains(&line.to_owned()), "{line}: {ceiling:?}");
    }

    // **The opening's `show`, as the server asks it, and its landing**:
    // every other ask waits for the replay's end, which follows them.
    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 100,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    assert!(matches!(
        answer_to(&mut reader, 100).await,
        FromClient::Verb { error: None, .. }
    ));
    write.write_all(&landed(100)).await.unwrap();
    let bytes = b"You are a careful agent.\n".to_vec();
    let sha = super::admin_service::sha256_hex(&bytes);
    write
        .write_all(&frame_line(&ToClient::InstallPrompt {
            id: 1,
            principal: Principal::Server,
            sha256: sha.clone(),
            bytes: WireBytes::of(&bytes),
        }))
        .await
        .unwrap();
    let published = match answer_to(&mut reader, 1).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            let answer = outcome.answer.expect("an answer");
            assert_eq!(answer["kind"], "prompt_seeded");
            assert_eq!(answer["sha256"], sha);
            answer["save_point"].as_str().unwrap().to_owned()
        }
        other => panic!("{other:?}"),
    };
    write
        .write_all(&frame_line(&ToClient::ReadPrompt {
            id: 2,
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 2).await {
        FromClient::Prompt {
            kept: Some(kept),
            none: false,
            unkept: None,
            unknown: None,
            outcome: None,
            error: None,
            ..
        } => {
            assert_eq!(kept.sha256, sha);
            assert_eq!(kept.save_point, published);
            assert_eq!(kept.bytes.decode().unwrap(), bytes);
        }
        other => panic!("{other:?}"),
    }
    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 3,
            verb: "list-save-points".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 3).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            let answer = outcome.answer.expect("an answer");
            assert_eq!(answer["kind"], "save_points");
            assert_eq!(answer["lines"][0]["name"], "0001-a.save-point");
        }
        other => panic!("{other:?}"),
    }
    write
        .write_all(&frame_line(&ToClient::RestoreNamed {
            id: 4,
            principal: Principal::Server,
            save_point: "0001-a.save-point".into(),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 4).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            assert_eq!(outcome.answer.expect("an answer")["kind"], "restore_named");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(invoker.fake.with(|s| s.prompts.clone()), vec![bytes]);
    assert_eq!(
        invoker.fake.with(|s| s.restores.clone()),
        vec!["0001-a.save-point"]
    );
    let ran: Vec<String> = invoker.ran().into_iter().filter(|v| v != "show").collect();
    assert_eq!(ran, ["seed", "read-prompt", "list-save-points", "restore"]);
    con.stop().await;

    let server = FakeServer::start().await;
    let invoker = Service::new(&PROMPT_FIFTEEN, "unloaded");
    invoker.fake.with(|s| s.speaks = 3);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, _reader, _write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        !capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::PROMPT.to_owned()),
        "a version 3 service: no prompt stated"
    );
    assert!(!ceiling.unwrap_or_default().contains(&"seed".to_owned()));
    con.stop().await;
}

/// **admin-con asks the model's check at version 5, under its own bound**
/// (Spec 7.6, 7.2, 8; the contract's section 8.13): its hello states `check`
/// beside a ceiling of sixteen carrying `check-model`; a `verb` frame naming
/// `check-model` that runs past the verb's bound but within the check's is
/// answered with `model_checked` as the service wrote it, while a verb
/// running as long answers `unknown`. On a version 4 service the hello
/// states no `check` and the ceiling carries no `check-model`.
///
/// Perturbation (measured 2026-12-10): take the verb's bound for every ask,
/// and the check is answered `unknown`.
#[tokio::test]
async fn admin_con_asks_the_models_check_at_version_5_under_its_own_bound() {
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut sixteen = PROMPT_FIFTEEN.to_vec();
    sixteen.push("check-model");
    let invoker = Service::new(&sixteen, "unloaded");
    let mut cfg = prompt_config(&server, &trace);
    cfg.verb_bound = Duration::from_millis(300);
    cfg.check_bound = Duration::from_secs(10);
    let con = Running::start(cfg, invoker.clone());
    let (hello, mut reader, mut write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::CHECK.to_owned()),
        "the hello states check"
    );
    let ceiling = ceiling.expect("a ceiling");
    assert_eq!(ceiling.len(), 16, "{ceiling:?}");
    assert!(ceiling.contains(&"check-model".to_owned()), "{ceiling:?}");

    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 100,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    assert!(matches!(
        answer_to(&mut reader, 100).await,
        FromClient::Verb { error: None, .. }
    ));
    write.write_all(&landed(100)).await.unwrap();

    invoker.slow("check-model", Duration::from_millis(1500));
    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 1,
            verb: "check-model".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 1).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.verb, "check-model");
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            let answer = outcome.answer.expect("an answer");
            assert_eq!(answer["kind"], "model_checked");
            assert_eq!(answer["artifact"], super::fake_service::FAKE_ARTIFACT);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(invoker.fake.with(|s| s.checks), 1);

    invoker.slow("validate", Duration::from_millis(1500));
    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 2,
            verb: "validate".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 2).await {
        FromClient::Verb {
            error: Some(fault), ..
        } => assert_eq!(fault.kind, VerbFault::UNKNOWN, "{fault:?}"),
        other => panic!("{other:?}"),
    }
    con.stop().await;

    let server = FakeServer::start().await;
    let invoker = Service::new(&sixteen, "unloaded");
    invoker.fake.with(|s| s.speaks = 4);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, _reader, _write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        !capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::CHECK.to_owned()),
        "a version 4 service: no check stated"
    );
    let ceiling = ceiling.unwrap_or_default();
    assert_eq!(ceiling.len(), 15, "{ceiling:?}");
    assert!(!ceiling.contains(&"check-model".to_owned()));
    con.stop().await;
}

/// **admin-con carries the state's seed at version 6** (Spec 7.7, 8; the
/// contract's section 8.14): its hello states `seed` where its service
/// opened at 6 or later; a `seed_state` frame reaches the service as its own ask,
/// the frame's bytes exactly, answered `state_seeded` in a `verb` frame;
/// a frame whose bytes are not the digest it names, or whose frame is not
/// of the seed's rules, is answered `not_started` as malformed, nothing of
/// it reaching the service; and a service of version 5 leaves `seed` out
/// of the hello.
///
/// Perturbation (measured 2026-12-11): drop the frame's rule at admin-con's
/// intake, and the frame whose value is null reaches the invoker, which
/// answers `not_started` naming its own check rather than the frame's
/// malformation.
#[tokio::test]
async fn admin_con_carries_the_states_seed_at_version_6() {
    use super::frames::WireBytes;
    let example = crate::state_value::tests::EXAMPLE_FRAME.as_bytes();
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut sixteen = PROMPT_FIFTEEN.to_vec();
    sixteen.push("check-model");
    let invoker = Service::new(&sixteen, "unloaded");
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, mut reader, mut write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::SEED.to_owned()),
        "the hello states seed"
    );
    let ceiling = ceiling.expect("a ceiling");
    assert!(ceiling.contains(&"seed".to_owned()), "{ceiling:?}");

    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 100,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    assert!(matches!(
        answer_to(&mut reader, 100).await,
        FromClient::Verb { error: None, .. }
    ));
    write.write_all(&landed(100)).await.unwrap();

    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    write
        .write_all(&frame_line(&ToClient::SeedState {
            id: 1,
            principal: person.clone(),
            sha256: super::admin_service::sha256_hex(example),
            bytes: WireBytes::of(example),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 1).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.verb, "seed");
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            let answer = outcome.answer.expect("an answer");
            assert_eq!(answer["kind"], "state_seeded");
            assert_eq!(answer["entries"].as_array().map(Vec::len), Some(2));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        invoker.fake.with(|s| s.seeds.clone()),
        vec![example.to_vec()]
    );

    let null = br#"{"prompt":"p","entries":[{"key":"k","value":null}]}"#;
    for (id, sha256, bytes) in [
        (2, "a".repeat(64), example),
        (3, super::admin_service::sha256_hex(null), &null[..]),
    ] {
        write
            .write_all(&frame_line(&ToClient::SeedState {
                id,
                principal: person.clone(),
                sha256,
                bytes: WireBytes::of(bytes),
            }))
            .await
            .unwrap();
        match answer_to(&mut reader, id).await {
            FromClient::Verb {
                error: Some(fault), ..
            } => {
                assert_eq!(fault.kind, VerbFault::NOT_STARTED, "{fault:?}");
                assert!(
                    fault.message.contains("seed_state frame was malformed"),
                    "{fault:?}"
                );
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        invoker.fake.with(|s| s.seeds.len()),
        1,
        "nothing more reached the service"
    );
    con.stop().await;

    let server = FakeServer::start().await;
    let invoker = Service::new(&sixteen, "unloaded");
    invoker.fake.with(|s| s.speaks = 5);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, _reader, _write) = server.admit_hello(15).await;
    let FromClient::Hello { capabilities, .. } = hello else {
        panic!("{hello:?}");
    };
    let capabilities = capabilities.unwrap_or_default();
    assert!(
        !capabilities.contains(&super::frames::capability::SEED.to_owned()),
        "a version 5 service: no seed stated"
    );
    assert!(capabilities.contains(&super::frames::capability::CHECK.to_owned()));
    con.stop().await;
}

/// **admin-con lays the schema and installs the state at version 8**
/// (Spec 7.5; the contract's section 8.16): its hello states `move` where
/// its service opened at 8; a `lay_schema` frame reaches the service as its
/// own ask, the file's bytes exactly with the frame's version and origin,
/// answered `schema_laid` in a `verb` frame; an `install_state` frame is
/// run on `install-state` and answered `state_seeded`; an `install_prompt`
/// is run on `install-state` too and answered under `seed`, the server's
/// line for it; a frame whose bytes are not the digest it names, a file the
/// grammar refuses or an origin outside its rule is answered `not_started`
/// as malformed, nothing of it reaching the service. A version 8 service
/// that grants neither new line has the lay and the prompt's install
/// answered `outside_ceiling`, and a service of version 7 leaves `move` out
/// of the hello.
///
/// Perturbation (measured 2026-12-15): drop the schema's check at
/// admin-con's intake, and the file the grammar refuses reaches the
/// invoker, which answers `not_started` naming its own check rather than
/// the frame's malformation. Perturbation (measured 2026-12-15): admit the
/// prompt's install under `seed` at version 8, and the service granting
/// sixteen is asked it and the `outside_ceiling` answer never comes.
/// Perturbation (measured 2026-12-15): leave the prompt's outcome named as
/// the service's `ran` names it, and the answer names `install-state`, not
/// `seed`.
///
/// Perturbation (measured 2026-12-15): admit the prompt's install as if
/// every hello stated `move`, and a hello at 7 lets the upgraded service
/// run it on `install-state`. Perturbation (measured 2026-12-15): let a
/// hello below 8 take the version 8 refusal, and its words name version 8.
#[tokio::test]
async fn admin_con_lays_the_schema_and_installs_the_state_at_version_8() {
    use super::frames::WireBytes;
    let schema = super::service_transcript_tests::SCHEMA_EXAMPLE;
    let example = crate::state_value::tests::EXAMPLE_FRAME.as_bytes();
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let mut sixteen = PROMPT_FIFTEEN.to_vec();
    sixteen.push("check-model");
    let mut eighteen = sixteen.clone();
    eighteen.extend(super::admin_service::MOVE_LINES);
    let invoker = Service::new(&eighteen, "unloaded");
    // A version 8 service: at 9 the lay of a file declaring no `routes`
    // is refused, and this test's file declares none.
    invoker.fake.with(|s| s.speaks = 8);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, mut reader, mut write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::MOVE.to_owned()),
        "the hello states move"
    );
    let ceiling = ceiling.expect("a ceiling");
    assert_eq!(ceiling.len(), 18, "{ceiling:?}");

    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 100,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    assert!(matches!(
        answer_to(&mut reader, 100).await,
        FromClient::Verb { error: None, .. }
    ));
    write.write_all(&landed(100)).await.unwrap();

    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    let lay = |id: u64, sha256: String, version: u64, origin: &str, bytes: &[u8]| {
        frame_line(&ToClient::LaySchema {
            id,
            principal: person.clone(),
            sha256,
            version,
            origin: origin.to_owned(),
            bytes: WireBytes::of(bytes),
        })
    };
    let schema_sha = super::admin_service::sha256_hex(schema);
    write
        .write_all(&lay(
            1,
            schema_sha.clone(),
            3,
            "sv-0123456789abcdef",
            schema,
        ))
        .await
        .unwrap();
    match answer_to(&mut reader, 1).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.verb, "lay-schema");
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            let answer = outcome.answer.expect("an answer");
            assert_eq!(answer["kind"], "schema_laid");
            assert_eq!(answer["version"], 3);
            assert_eq!(answer["origin"], "sv-0123456789abcdef");
            assert_eq!(answer["again"], false);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(invoker.fake.with(|s| s.lays.clone()), vec![schema.to_vec()]);

    write
        .write_all(&frame_line(&ToClient::InstallState {
            id: 2,
            principal: person.clone(),
            sha256: super::admin_service::sha256_hex(example),
            bytes: WireBytes::of(example),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 2).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.verb, "install-state");
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            assert_eq!(outcome.answer.expect("an answer")["kind"], "state_seeded");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        invoker.fake.with(|s| s.seed_lines.clone()),
        ["install-state"]
    );

    let prompt = b"a prompt\n";
    write
        .write_all(&frame_line(&ToClient::InstallPrompt {
            id: 3,
            principal: person.clone(),
            sha256: super::admin_service::sha256_hex(prompt),
            bytes: WireBytes::of(prompt),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 3).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.verb, "seed");
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(invoker.fake.with(|s| s.prompts.len()), 1);

    let refused = b"[[table]]\nname = 1\n";
    for (id, frame) in [
        (4, lay(4, "a".repeat(64), 3, "o", schema)),
        (
            5,
            lay(
                5,
                super::admin_service::sha256_hex(refused),
                3,
                "o",
                refused,
            ),
        ),
        (6, lay(6, schema_sha.clone(), 3, "a\tb", schema)),
        (7, lay(7, schema_sha.clone(), 0, "o", schema)),
    ] {
        write.write_all(&frame).await.unwrap();
        match answer_to(&mut reader, id).await {
            FromClient::Verb {
                error: Some(fault), ..
            } => {
                assert_eq!(fault.kind, VerbFault::NOT_STARTED, "{fault:?}");
                assert!(
                    fault.message.contains("lay_schema frame was malformed"),
                    "{id}: {fault:?}"
                );
            }
            other => panic!("{other:?}"),
        }
    }
    write
        .write_all(&frame_line(&ToClient::InstallState {
            id: 8,
            principal: person.clone(),
            sha256: "a".repeat(64),
            bytes: WireBytes::of(example),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 8).await {
        FromClient::Verb {
            error: Some(fault), ..
        } => {
            assert_eq!(fault.kind, VerbFault::NOT_STARTED, "{fault:?}");
            assert!(
                fault.message.contains("install_state frame was malformed"),
                "{fault:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        invoker.fake.with(|s| (s.lays.len(), s.seeds.len())),
        (1, 1),
        "nothing more reached the service"
    );
    con.stop().await;

    // **A version 8 service granting neither new line**: the lay and the
    // prompt's install are outside the ceiling, the prompt's naming the
    // line it runs on.
    let server = FakeServer::start().await;
    let invoker = Service::new(&sixteen, "unloaded");
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    write
        .write_all(&lay(1, schema_sha.clone(), 3, "o", schema))
        .await
        .unwrap();
    write
        .write_all(&frame_line(&ToClient::InstallPrompt {
            id: 2,
            principal: person.clone(),
            sha256: super::admin_service::sha256_hex(prompt),
            bytes: WireBytes::of(prompt),
        }))
        .await
        .unwrap();
    for (id, names) in [(1, "lay-schema"), (2, "install-state")] {
        match answer_to(&mut reader, id).await {
            FromClient::Verb {
                error: Some(fault), ..
            } => {
                assert_eq!(fault.kind, VerbFault::OUTSIDE_CEILING, "{fault:?}");
                assert!(fault.message.contains(names), "{fault:?}");
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        invoker.fake.with(|s| (s.lays.len(), s.prompts.len())),
        (0, 0)
    );
    con.stop().await;

    // **A hello at 7, then the service upgraded to 8**: the hello's ceiling
    // judged `seed` alone, so a prompt's install on a connection the
    // restarted service opens at 8, where it would run on `install-state`,
    // is refused before a byte is written, though the service grants it.
    let server = FakeServer::start().await;
    let mut granted = sixteen.clone();
    granted.push("install-state");
    let invoker = Service::new(&granted, "unloaded");
    invoker.fake.with(|s| s.speaks = 7);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, mut reader, mut write) = server.admit_hello(15).await;
    let FromClient::Hello { capabilities, .. } = hello else {
        panic!("{hello:?}");
    };
    let capabilities = capabilities.unwrap_or_default();
    assert!(
        !capabilities.contains(&super::frames::capability::MOVE.to_owned()),
        "a version 7 service: no move stated"
    );
    assert!(capabilities.contains(&super::frames::capability::SEED.to_owned()));
    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 100,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    assert!(matches!(
        answer_to(&mut reader, 100).await,
        FromClient::Verb { error: None, .. }
    ));
    write.write_all(&landed(100)).await.unwrap();
    // A new `instance` alone, the service's start, so the trace's relay,
    // which the fake's restart would also close, stays open.
    invoker.fake.with(|s| {
        s.speaks = 8;
        s.instance = "fedcba9876543210".into();
    });
    let prompt = b"a prompt\n".to_vec();
    write
        .write_all(&frame_line(&ToClient::InstallPrompt {
            id: 1,
            principal: Principal::Server,
            sha256: super::admin_service::sha256_hex(&prompt),
            bytes: WireBytes::of(&prompt),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 1).await {
        FromClient::Verb { error, .. } => {
            let fault = error.expect("refused");
            assert_eq!(fault.kind, VerbFault::NOT_STARTED, "{fault:?}");
            assert!(fault.message.contains("next hello"), "{fault:?}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        invoker.fake.with(|s| s.prompts.is_empty()),
        "nothing of the prompt ran"
    );
    con.stop().await;

    // **Below 8 the prompt's line is `seed`**, judged by `admit` in its own
    // words, which name no version 8.
    let server = FakeServer::start().await;
    let invoker = Service::new(&["show"], "unloaded");
    invoker.fake.with(|s| s.speaks = 7);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    write
        .write_all(&frame_line(&ToClient::InstallPrompt {
            id: 1,
            principal: Principal::Server,
            sha256: super::admin_service::sha256_hex(&prompt),
            bytes: WireBytes::of(&prompt),
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 1).await {
        FromClient::Verb { error, .. } => {
            let fault = error.expect("refused");
            assert_eq!(fault.kind, VerbFault::OUTSIDE_CEILING, "{fault:?}");
            assert!(fault.message.contains("seed"), "{fault:?}");
            assert!(!fault.message.contains("version 8"), "{fault:?}");
        }
        other => panic!("{other:?}"),
    }
    con.stop().await;
}

/// **admin-con takes a held turn's answer and the tables at version 9**
/// (the contract's sections 8.17 and 8.18): a service of version 9 granting
/// the twenty-two has the hello state `hold` and a ceiling of twenty-two; a
/// `held_turn` frame is its own ask on the line of its answer, the run and
/// turn reaching the service as sent, answered `turn_released` or
/// `turn_refused` in a `verb` frame naming that line; an `install_tables`
/// frame is run on `install-tables` and answered `tables_installed`; a
/// held turn whose turn passes 256 bytes or holds a control character, and
/// tables whose bytes are not the digest they name or are not one object of
/// one member, are answered `not_started` as malformed, and a `verb` frame
/// naming either answer's line `not_started`, nothing of them reaching the
/// service. A version 9 service granting the eighteen alone has both asks
/// answered `outside_ceiling`, and a service of version 8 leaves `hold` out
/// of the hello.
///
/// Perturbation (measured 2026-12-16): drop the run and turn's check at
/// admin-con's intake, and the turn past 256 bytes reaches the invoker,
/// which answers `not_started` naming its own check rather than the frame's
/// malformation. Perturbation (measured 2026-12-16): state `hold` at every
/// hello, and the version 8 service's hello names it.
#[tokio::test]
async fn admin_con_takes_a_held_turns_answer_and_the_tables_at_version_9() {
    use super::admin_service::HeldAnswer;
    use super::frames::WireBytes;
    let tables = br#"{"entries":{"tools":[],"rules":[]}}"#;
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let twenty_two = super::admin_service::lines(9);
    let invoker = Service::new(&twenty_two, "unloaded");
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, mut reader, mut write) = server.admit_hello(15).await;
    let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = hello
    else {
        panic!("{hello:?}");
    };
    assert!(
        capabilities
            .unwrap_or_default()
            .contains(&super::frames::capability::HOLD.to_owned()),
        "the hello states hold"
    );
    let ceiling = ceiling.expect("a ceiling");
    assert_eq!(ceiling.len(), 22, "{ceiling:?}");

    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 100,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    assert!(matches!(
        answer_to(&mut reader, 100).await,
        FromClient::Verb { error: None, .. }
    ));
    write.write_all(&landed(100)).await.unwrap();

    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    let held = |id: u64, answer: HeldAnswer, turn: &str| {
        frame_line(&ToClient::HeldTurn {
            id,
            principal: person.clone(),
            answer,
            run: "0123456789abcdef".into(),
            turn: turn.to_owned(),
        })
    };
    for (id, answer, line, kind) in [
        (1, HeldAnswer::Release, "release-turn", "turn_released"),
        (2, HeldAnswer::Refuse, "refuse-turn", "turn_refused"),
    ] {
        write.write_all(&held(id, answer, "t-7")).await.unwrap();
        match answer_to(&mut reader, id).await {
            FromClient::Verb {
                outcome: Some(outcome),
                error: None,
                ..
            } => {
                assert_eq!(outcome.verb, line);
                assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
                let answer = outcome.answer.expect("an answer");
                assert_eq!(answer["kind"], kind);
                assert_eq!(answer["run"], "0123456789abcdef");
                assert_eq!(answer["turn"], "t-7");
            }
            other => panic!("{other:?}"),
        }
    }
    let tables_frame = |id: u64, sha256: String, bytes: &[u8]| {
        frame_line(&ToClient::InstallTables {
            id,
            principal: person.clone(),
            sha256,
            bytes: WireBytes::of(bytes),
        })
    };
    write
        .write_all(&tables_frame(
            3,
            super::admin_service::sha256_hex(tables),
            tables,
        ))
        .await
        .unwrap();
    match answer_to(&mut reader, 3).await {
        FromClient::Verb {
            outcome: Some(outcome),
            error: None,
            ..
        } => {
            assert_eq!(outcome.verb, "install-tables");
            assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
            assert_eq!(
                outcome.answer.expect("an answer")["kind"],
                "tables_installed"
            );
        }
        other => panic!("{other:?}"),
    }

    let long = "t".repeat(257);
    let two = br#"{"entries":{},"prompt":"p"}"#;
    for (id, frame, says) in [
        (
            4,
            held(4, HeldAnswer::Release, &long),
            "held_turn frame was malformed",
        ),
        (
            5,
            held(5, HeldAnswer::Refuse, "t\u{7}"),
            "held_turn frame was malformed",
        ),
        (
            6,
            tables_frame(6, "a".repeat(64), tables),
            "install_tables frame was malformed",
        ),
        (
            7,
            tables_frame(7, super::admin_service::sha256_hex(two), two),
            "install_tables frame was malformed",
        ),
        (
            8,
            frame_line(&ToClient::Verb {
                id: 8,
                verb: "release-turn".into(),
                principal: person.clone(),
            }),
            "own frame",
        ),
    ] {
        write.write_all(&frame).await.unwrap();
        match answer_to(&mut reader, id).await {
            FromClient::Verb {
                error: Some(fault), ..
            } => {
                assert_eq!(fault.kind, VerbFault::NOT_STARTED, "{fault:?}");
                assert!(fault.message.contains(says), "{id}: {fault:?}");
            }
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(
        invoker.fake.with(|s| s.holds.clone()),
        vec![
            (
                "release-turn",
                "0123456789abcdef".to_owned(),
                "t-7".to_owned()
            ),
            (
                "refuse-turn",
                "0123456789abcdef".to_owned(),
                "t-7".to_owned()
            ),
        ]
    );
    assert_eq!(
        invoker.fake.with(|s| s.tables.clone()),
        vec![tables.to_vec()],
        "nothing more reached the service"
    );
    con.stop().await;

    // **A version 9 service granting the eighteen alone**: both asks are
    // outside the ceiling, each naming its line.
    let server = FakeServer::start().await;
    let invoker = Service::new(&super::admin_service::lines(8), "unloaded");
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    write
        .write_all(&held(1, HeldAnswer::Release, "t-7"))
        .await
        .unwrap();
    write
        .write_all(&tables_frame(
            2,
            super::admin_service::sha256_hex(tables),
            tables,
        ))
        .await
        .unwrap();
    for (id, names) in [(1, "release-turn"), (2, "install-tables")] {
        match answer_to(&mut reader, id).await {
            FromClient::Verb {
                error: Some(fault), ..
            } => {
                assert_eq!(fault.kind, VerbFault::OUTSIDE_CEILING, "{fault:?}");
                assert!(fault.message.contains(names), "{fault:?}");
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(
        invoker
            .fake
            .with(|s| s.holds.is_empty() && s.tables.is_empty())
    );
    con.stop().await;

    // **A version 8 service**: no `hold` stated, `move` standing.
    let server = FakeServer::start().await;
    let invoker = Service::new(&super::admin_service::lines(8), "unloaded");
    invoker.fake.with(|s| s.speaks = 8);
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (hello, _reader, _write) = server.admit_hello(15).await;
    let FromClient::Hello { capabilities, .. } = hello else {
        panic!("{hello:?}");
    };
    let capabilities = capabilities.unwrap_or_default();
    assert!(
        !capabilities.contains(&super::frames::capability::HOLD.to_owned()),
        "a version 8 service: no hold stated"
    );
    assert!(capabilities.contains(&super::frames::capability::MOVE.to_owned()));
    con.stop().await;
}

/// **admin-con answers a prompt frame it may not run without running it**
/// (Spec 7.4, 8): an `install_prompt` whose bytes are not the digest it
/// names, and a `restore_named` naming no save point of its shape, are
/// answered `not_started` as malformed; an install, a read, a listing and
/// a restore outside the ceiling are answered `outside_ceiling`, the read
/// in a `prompt` frame, the install's at version 8 naming `seed`, the line
/// it runs on and the ceiling; a `verb` frame naming `seed`, `read-prompt`,
/// `lay-schema` or `install-state` is answered `not_started`. Nothing
/// reaches the service, and the connection is kept.
///
/// Perturbation (measured 2026-12-05): drop the save point's shape check at
/// the frame, and the empty name is answered `outside_ceiling` rather than
/// as malformed. Perturbation (measured 2026-12-15): leave `lay-schema` out
/// of the lines a `verb` frame may not name, and it is admitted as a plain
/// verb.
#[tokio::test]
async fn admin_con_answers_a_prompt_frame_it_may_not_run_without_running_it() {
    use super::frames::WireBytes;
    let server = FakeServer::start().await;
    let trace = Trace::new();
    let invoker = Service::new(&["show"], "unloaded");
    let con = Running::start(prompt_config(&server, &trace), invoker.clone());
    let (mut reader, mut write) = server.admit(15).await;
    let bytes = b"a prompt\n".to_vec();
    let sha = super::admin_service::sha256_hex(&bytes);
    let other = super::admin_service::sha256_hex(b"another prompt\n");
    let asks = [
        (
            ToClient::InstallPrompt {
                id: 1,
                principal: Principal::Server,
                sha256: other,
                bytes: WireBytes::of(&bytes),
            },
            "verb",
            VerbFault::NOT_STARTED,
            "malformed",
        ),
        (
            ToClient::InstallPrompt {
                id: 2,
                principal: Principal::Server,
                sha256: sha,
                bytes: WireBytes::of(&bytes),
            },
            "verb",
            VerbFault::OUTSIDE_CEILING,
            "seed",
        ),
        (
            ToClient::ReadPrompt {
                id: 3,
                principal: Principal::Server,
            },
            "prompt",
            VerbFault::OUTSIDE_CEILING,
            "read-prompt",
        ),
        (
            ToClient::Verb {
                id: 4,
                verb: "list-save-points".into(),
                principal: Principal::Server,
            },
            "verb",
            VerbFault::OUTSIDE_CEILING,
            "list-save-points",
        ),
        (
            ToClient::RestoreNamed {
                id: 5,
                principal: Principal::Server,
                save_point: String::new(),
            },
            "verb",
            VerbFault::NOT_STARTED,
            "malformed",
        ),
        (
            ToClient::RestoreNamed {
                id: 6,
                principal: Principal::Server,
                save_point: "0001-a.save-point".into(),
            },
            "verb",
            VerbFault::OUTSIDE_CEILING,
            "restore",
        ),
        (
            ToClient::Verb {
                id: 7,
                verb: "seed".into(),
                principal: Principal::Server,
            },
            "verb",
            VerbFault::NOT_STARTED,
            "own frame",
        ),
        (
            ToClient::Verb {
                id: 8,
                verb: "read-prompt".into(),
                principal: Principal::Server,
            },
            "verb",
            VerbFault::NOT_STARTED,
            "own frame",
        ),
        (
            ToClient::Verb {
                id: 9,
                verb: "lay-schema".into(),
                principal: Principal::Server,
            },
            "verb",
            VerbFault::NOT_STARTED,
            "own frame",
        ),
        (
            ToClient::Verb {
                id: 10,
                verb: "install-state".into(),
                principal: Principal::Server,
            },
            "verb",
            VerbFault::NOT_STARTED,
            "own frame",
        ),
    ];
    for (n, (ask, frame, kind, says)) in asks.into_iter().enumerate() {
        write.write_all(&frame_line(&ask)).await.unwrap();
        let (came, error) = match answer_to(&mut reader, n as u64 + 1).await {
            FromClient::Verb { error, .. } => ("verb", error),
            FromClient::Prompt { error, .. } => ("prompt", error),
            other => panic!("{other:?}"),
        };
        let error = error.expect("a typed error");
        assert_eq!(came, frame, "ask {}", n + 1);
        assert_eq!(error.kind, kind, "ask {}: {error:?}", n + 1);
        assert!(error.message.contains(says), "ask {}: {error:?}", n + 1);
    }
    write
        .write_all(&frame_line(&ToClient::Verb {
            id: 11,
            verb: "show".into(),
            principal: Principal::Server,
        }))
        .await
        .unwrap();
    match answer_to(&mut reader, 11).await {
        FromClient::Verb { error, .. } => assert!(error.is_none(), "the connection was kept"),
        other => panic!("{other:?}"),
    }
    assert_eq!(invoker.ran(), ["show"], "nothing of the prompt ran");
    assert!(
        invoker
            .fake
            .with(|s| s.prompts.is_empty() && s.restores.is_empty())
    );
    con.stop().await;
}

/// **admin-con carries the faces' frames at version 10** (the operator
/// contract's sections 8.9 and 8.19, as WeaverAgent's main `1d869a61`
/// states them; Spec 7.12): over the fake service at version 10 its hello
/// states `named` and `conversation` and a ceiling of twenty-three; an
/// install named `triage` at cap 3 is laid under that name, read back by
/// name with its cap, listed beside `default`, and removed, the read after
/// the removal answering none; and a channel's conversation set is answered
/// `conversation_kept`. At version 9 the hello states `conversation` and no
/// `named`.
///
/// Perturbation (measured 2026-12-18): state `named` at every hello, and the
/// version 9 service's hello names it.
#[tokio::test]
async fn admin_con_carries_the_faces_frames_at_version_10() {
    use super::frames::{WireBytes, capability};
    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    for (version, named) in [(9, false), (10, true)] {
        let server = FakeServer::start().await;
        let trace = Trace::new();
        let lines = super::admin_service::lines(version);
        let invoker = Service::new(&lines, "unloaded");
        invoker.fake.with(|s| s.speaks = version);
        let _con = Running::start(prompt_config(&server, &trace), invoker.clone());
        let (hello, mut reader, mut write) = server.admit_hello(15).await;
        let FromClient::Hello {
            ceiling,
            capabilities,
            ..
        } = hello
        else {
            panic!("{hello:?}");
        };
        let capabilities = capabilities.unwrap_or_default();
        assert!(
            capabilities.contains(&capability::CONVERSATION.to_owned()),
            "{capabilities:?}"
        );
        assert_eq!(
            capabilities.contains(&capability::NAMED.to_owned()),
            named,
            "{version}: {capabilities:?}"
        );
        assert_eq!(ceiling.expect("a ceiling").len(), lines.len());
        write
            .write_all(&frame_line(&ToClient::Verb {
                id: 100,
                verb: "show".into(),
                principal: Principal::Server,
            }))
            .await
            .unwrap();
        assert!(matches!(
            answer_to(&mut reader, 100).await,
            FromClient::Verb { error: None, .. }
        ));
        write.write_all(&landed(100)).await.unwrap();

        write
            .write_all(&frame_line(&ToClient::SetConversation {
                id: 1,
                principal: person.clone(),
                channel: 0,
                conversation: Some("c-1".into()),
            }))
            .await
            .unwrap();
        match answer_to(&mut reader, 1).await {
            FromClient::Verb {
                outcome: Some(outcome),
                error: None,
                ..
            } => {
                assert_eq!(outcome.verb, "set-conversation");
                assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
                let answer = outcome.answer.expect("an answer");
                assert_eq!(answer["kind"], "conversation_kept");
                assert_eq!(
                    (answer["channel"].as_u64(), answer["conversation"].as_str()),
                    (Some(0), Some("c-1"))
                );
            }
            other => panic!("{other:?}"),
        }
        if !named {
            continue;
        }

        let bytes = b"loop = 1\n";
        let sha = super::admin_service::sha256_hex(bytes);
        write
            .write_all(&frame_line(&ToClient::InstallLoop {
                id: 2,
                principal: person.clone(),
                sha256: sha.clone(),
                bytes: WireBytes::of(bytes),
                name: Some("triage".into()),
                max_decodes: Some(3),
            }))
            .await
            .unwrap();
        match answer_to(&mut reader, 2).await {
            FromClient::Verb {
                outcome: Some(outcome),
                error: None,
                ..
            } => {
                assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
                let answer = outcome.answer.expect("an answer");
                assert_eq!(
                    (answer["name"].as_str(), answer["max_decodes"].as_u64()),
                    (Some("triage"), Some(3))
                );
            }
            other => panic!("{other:?}"),
        }
        write
            .write_all(&frame_line(&ToClient::ReadLoop {
                id: 3,
                principal: person.clone(),
                name: Some("triage".into()),
            }))
            .await
            .unwrap();
        match answer_to(&mut reader, 3).await {
            FromClient::Loop {
                laid: Some(laid), ..
            } => {
                assert_eq!(
                    (laid.name.as_deref(), laid.max_decodes),
                    (Some("triage"), Some(3))
                );
                assert_eq!(laid.sha256, sha);
            }
            other => panic!("{other:?}"),
        }
        write
            .write_all(&frame_line(&ToClient::ListLoops {
                id: 4,
                principal: person.clone(),
            }))
            .await
            .unwrap();
        match answer_to(&mut reader, 4).await {
            FromClient::Loop {
                loops: Some(loops), ..
            } => {
                let names: Vec<&str> = loops.iter().map(|l| l.name.as_str()).collect();
                assert!(names.contains(&"triage"), "{names:?}");
            }
            other => panic!("{other:?}"),
        }
        write
            .write_all(&frame_line(&ToClient::RemoveLoop {
                id: 5,
                principal: person.clone(),
                name: "triage".into(),
            }))
            .await
            .unwrap();
        match answer_to(&mut reader, 5).await {
            FromClient::Verb {
                outcome: Some(outcome),
                error: None,
                ..
            } => {
                assert_eq!(outcome.verb, "remove-loop");
                assert_eq!(outcome.exit_code, Some(0), "{outcome:?}");
                assert_eq!(outcome.answer.expect("an answer")["kind"], "loop_removed");
            }
            other => panic!("{other:?}"),
        }
        write
            .write_all(&frame_line(&ToClient::ReadLoop {
                id: 6,
                principal: person.clone(),
                name: Some("triage".into()),
            }))
            .await
            .unwrap();
        assert!(
            matches!(
                answer_to(&mut reader, 6).await,
                FromClient::Loop { none: true, .. }
            ),
            "the read after the removal answers none"
        );
    }
}
