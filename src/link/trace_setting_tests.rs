//! **The trace's two settings** (Spec 7.11, 8): the fake service against
//! WeaverAgent's recorded `trace_full` exchanges, the invoker against the
//! fake, admin-con carrying `trace_full` beside its invocation slot, the
//! listener asking it at each opening of the trace connection and landing
//! its answer, and a person's change in the store. No test reaches a
//! service or an agent.

use super::admin_con::{self, AdminConConfig, TraceFullBack};
use super::admin_service::{self, Ask, ControlLine, OnFull, TraceFull, word};
use super::fake_feed;
use super::fake_server::FakeServer;
use super::fake_service::{self, FakeService};
use super::frames::{
    FromClient, Line, LineReader, Plane, Principal, Refusal, ToClient, TraceFullRefused, VerbFault,
    capability,
};
use super::listener::{TRACE_FULL, TraceFullLanded};
use super::service_invoker::ServiceInvoker;
use super::tests::{Fake, Lab, Registered, SOON};
use crate::store::audit::{PersonMethod, Principal as AuditPrincipal, Target};
use crate::store::trace_setting::{self, Changed, Outcome, TraceSetting};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use weaver_connectors::link::admin_con_rig::{GRACE, Running};

const CEILING: u64 = 67_108_864;
const FLOOR: u64 = admin_service::BUFFER_FLOOR;
const I01: &str = "d07e4e5821f06451";

fn answer(on_full: OnFull, buffer: u64) -> TraceFull {
    TraceFull {
        on_full,
        buffer,
        ceiling: CEILING,
    }
}

/// A line as JSON, a refusal's `detail` left out: the service's prose is
/// its own, and the fake's differs.
fn judged(line: &[u8]) -> serde_json::Value {
    let mut value: serde_json::Value = serde_json::from_slice(line).unwrap();
    if let Some(refused) = value.get_mut("refused").and_then(|r| r.as_object_mut()) {
        refused.remove("detail");
    }
    value
}

/// **The fake answers every recorded `trace_full` as the service did**
/// (contract section 8.5.4): each control connection of the seven rows
/// replayed against it, its opening at the recorded version and instance,
/// each `trace_full` sent as recorded and its answer compared, a refusal's
/// prose aside and `buffer_refused`'s line byte for byte. A row's other
/// asks are not sent. A new instance is the service's restart, every agent
/// at `hold` with the ceiling again.
///
/// **This checks the fake alone**: recorded lines over a raw socket. The
/// client's codec is the next test's, and the invoker over the service's
/// own transcript is `service_transcript_tests`'.
///
/// Perturbation: in the fake's `trace_full`, apply `on_full` before the
/// size is judged. T05's reads after a refused size then answer
/// `mark_gap`, and the test fails at its first read. And in the fake's
/// `restart`, keep the trace settings: N03's read after the restart then
/// answers the last instance's, and the test fails there.
#[tokio::test]
async fn the_fake_answers_trace_full_as_the_recorded_service() {
    let rows = [
        "T01-trace_full_unknown_before_v11.ndjson",
        "T02-trace_full_read_defaults.ndjson",
        "T04-buffer_bounds_accepted.ndjson",
        "T05-buffer_refused_atomic.ndjson",
        "T07-on_full_before_feed_no_line.ndjson",
        "T12-settings_per_agent.ndjson",
        "N03-settings_reset_at_restart.ndjson",
    ];
    let mut compared = 0;
    for name in rows {
        let recorded = fake_feed::load(name);
        let fake = FakeService::start(&["show"], "idle");
        let mut instance: Option<String> = None;
        for conn in recorded.conns("control") {
            let sent = recorded.sent(&conn);
            let received = recorded.received(&conn);
            let opening: serde_json::Value = serde_json::from_slice(&sent[0]).unwrap();
            let open: serde_json::Value = serde_json::from_slice(&received[0]).unwrap();
            let version = opening["weaver_admin"]["version"].as_u64().unwrap();
            let now = open["open"]["instance"].as_str().unwrap().to_owned();
            // A new instance is the service's restart, the recorded
            // instance standing in for the one it draws.
            if instance.as_deref().is_some_and(|i| i != now) {
                fake.restart();
            }
            fake.with(|s| {
                s.instance = now.clone();
                s.speaks = version;
                s.agent = None;
            });
            instance = Some(now);
            let stream = tokio::net::UnixStream::connect(&fake.socket).await.unwrap();
            let (read, mut write) = stream.into_split();
            let mut read = tokio::io::BufReader::new(read);
            for (i, line) in sent.iter().enumerate() {
                if i > 0 && !line.starts_with(b"{\"trace_full\"") {
                    continue;
                }
                write.write_all(line).await.unwrap();
                let mut got = Vec::new();
                tokio::time::timeout(SOON, read.read_until(b'\n', &mut got))
                    .await
                    .unwrap_or_else(|_| panic!("{name} {conn}: no answer to line {i}"))
                    .unwrap();
                let want = &received[i];
                assert_eq!(
                    judged(&got),
                    judged(want),
                    "{name} {conn}: the answer to {}",
                    String::from_utf8_lossy(line).trim_end()
                );
                if want.starts_with(b"{\"trace_full\"")
                    || want.windows(14).any(|w| w == b"buffer_refused")
                {
                    assert_eq!(got, *want, "{name} {conn}: byte for byte");
                }
                compared += 1;
            }
        }
    }
    assert!(compared >= 30, "every row's asks were compared: {compared}");
}

/// **The ask is written as the recorded lines, and the answers read as
/// recorded** (contract section 8.5.4): a read, a size, a setting and both
/// serialize byte for byte as T02, T04, T07 and T12 sent them, and every
/// recorded answer reads as a `trace_full` of the contract's shape or a
/// refusal naming its ceiling.
#[test]
fn the_ask_is_written_and_the_answer_read_as_recorded() {
    let mut sends = Vec::new();
    let mut answers = Vec::new();
    for name in [
        "T02-trace_full_read_defaults.ndjson",
        "T04-buffer_bounds_accepted.ndjson",
        "T05-buffer_refused_atomic.ndjson",
        "T07-on_full_before_feed_no_line.ndjson",
        "T12-settings_per_agent.ndjson",
    ] {
        let recorded = fake_feed::load(name);
        for conn in recorded.conns("control") {
            sends.extend(recorded.sent(&conn));
            answers.extend(recorded.received(&conn).into_iter().skip(1));
        }
    }
    for ask in [
        Ask::TraceFull {
            on_full: None,
            buffer: None,
        },
        Ask::TraceFull {
            on_full: None,
            buffer: Some(FLOOR),
        },
        Ask::TraceFull {
            on_full: Some(OnFull::MarkGap),
            buffer: None,
        },
        Ask::TraceFull {
            on_full: Some(OnFull::MarkGap),
            buffer: Some(FLOOR),
        },
    ] {
        let mut line = serde_json::to_vec(&ask).unwrap();
        line.push(b'\n');
        assert!(
            sends.contains(&line),
            "{} is a recorded line",
            String::from_utf8_lossy(&line)
        );
    }
    let (mut read, mut refused) = (0, 0);
    for line in answers {
        match serde_json::from_slice::<ControlLine>(&line).unwrap() {
            ControlLine::TraceFull(answer) => {
                assert!(answer.holds(), "{answer:?}");
                read += 1;
            }
            ControlLine::Refused(refusal) => {
                assert_eq!(refusal.word, word::BUFFER_REFUSED);
                assert_eq!(refusal.ceiling, Some(CEILING));
                refused += 1;
            }
            other => panic!("not a trace_full's answer: {other:?}"),
        }
    }
    assert_eq!((read > 0, refused), (true, 6));
}

fn fake_at(version: u64, grants: &[&str]) -> FakeService {
    let fake = FakeService::start(grants, "idle");
    fake.with(|s| s.speaks = version);
    fake
}

/// **The invoker asks `trace_full` on a control connection of its own, and
/// only at version 11** (Spec 7.11): a read, a change and a refusal come
/// back as the service gave them; a service at version 10 is not asked.
#[tokio::test]
async fn the_invoker_asks_trace_full_at_version_11_alone() {
    let fake = fake_at(11, &["show"]);
    let invoker = ServiceInvoker::new(&fake.socket, "karl", admin_con::VERB_BOUND);
    assert_eq!(
        invoker.trace_full(None, None).await.unwrap(),
        TraceFullBack::Answer(answer(OnFull::Hold, CEILING))
    );
    assert_eq!(
        invoker
            .trace_full(Some(OnFull::MarkGap), Some(FLOOR))
            .await
            .unwrap(),
        TraceFullBack::Answer(answer(OnFull::MarkGap, FLOOR))
    );
    assert_eq!(
        invoker
            .trace_full(Some(OnFull::Hold), Some(FLOOR - 1))
            .await
            .unwrap(),
        TraceFullBack::Refused(TraceFullRefused {
            word: word::BUFFER_REFUSED.into(),
            ceiling: Some(CEILING),
        })
    );
    // **Nothing changed by the refusal**, `on_full` included.
    assert_eq!(
        invoker.trace_full(None, None).await.unwrap(),
        TraceFullBack::Answer(answer(OnFull::MarkGap, FLOOR))
    );
    fake.with(|s| s.trace_full_refuse = Some(word::AGENT_UNKNOWN));
    assert_eq!(
        invoker.trace_full(None, None).await.unwrap(),
        TraceFullBack::Refused(TraceFullRefused {
            word: word::AGENT_UNKNOWN.into(),
            ceiling: None,
        })
    );

    let older = fake_at(10, &["show"]);
    let invoker = ServiceInvoker::new(&older.socket, "karl", admin_con::VERB_BOUND);
    let fault = invoker.trace_full(None, None).await.unwrap_err();
    assert_eq!(fault.kind, VerbFault::NOT_STARTED, "{}", fault.message);
    assert!(older.with(|s| s.trace_full_heard.is_empty()));
}

/// admin-con against the fake server, its service the fake.
struct ConRig {
    _server: FakeServer,
    fake: FakeService,
    con: Running,
    reader: LineReader<tokio::io::ReadHalf<super::fake_server::ServerStream>>,
    write: tokio::io::WriteHalf<super::fake_server::ServerStream>,
    hello: FromClient,
}

impl ConRig {
    async fn start(version: u64) -> Self {
        let server = FakeServer::start().await;
        let fake = fake_at(version, &["show", "load"]);
        fake.with(|s| s.feed_idle = Duration::from_millis(300));
        let link = server.link(Plane::Admin);
        let invoker = Arc::new(ServiceInvoker::new(
            &fake.socket,
            &link.agent,
            admin_con::VERB_BOUND,
        ));
        let cfg = AdminConConfig {
            link,
            admin_socket: Some(fake.socket.clone()),
            models_dir: None,
            transfer_pace: Default::default(),
            backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
            verb_bound: admin_con::VERB_BOUND,
            check_bound: admin_con::CHECK_BOUND,
            stop_grace: GRACE,
            grants_bound: Duration::from_secs(super::client::HELLO_SECS),
            boundary_bound: admin_con::BOUNDARY_BOUND,
            drain_bound: admin_con::DRAIN_BOUND,
            replay_waits: Default::default(),
        };
        let con = Running::start(cfg, invoker);
        let (hello, reader, write) = server.admit_hello(15).await;
        Self {
            _server: server,
            fake,
            con,
            reader,
            write,
            hello,
        }
    }

    async fn send(&mut self, frame: ToClient) {
        let mut line = serde_json::to_vec(&frame).unwrap();
        line.push(b'\n');
        self.write.write_all(&line).await.unwrap();
        self.write.flush().await.unwrap();
    }

    /// The next frame but a heartbeat, an entry or the feed's own.
    async fn next(&mut self) -> FromClient {
        loop {
            match tokio::time::timeout(SOON * 3, self.reader.next())
                .await
                .expect("a frame")
            {
                Line::Frame(line) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                    FromClient::Heartbeat
                    | FromClient::Entry { .. }
                    | FromClient::Door { .. }
                    | FromClient::FeedInstance { .. }
                    | FromClient::FeedIdle { .. }
                    | FromClient::Feed { .. } => {}
                    frame => return frame,
                },
                other => panic!("the connection ended: {other:?}"),
            }
        }
    }

    /// The admission's `show`, asked and landed, and the feed opened.
    async fn admitted(&mut self) {
        self.send(ToClient::Verb {
            id: 1,
            verb: "show".into(),
            principal: Principal::Server,
        })
        .await;
        loop {
            if let FromClient::Verb { id: 1, .. } = self.next().await {
                break;
            }
        }
        self.send(ToClient::Landed { id: 1 }).await;
        self.send(ToClient::FeedNext {
            instance: None,
            next: 1,
        })
        .await;
    }

    async fn trace_full(&mut self, id: u64, on_full: Option<OnFull>, buffer: Option<u64>) {
        self.send(ToClient::TraceFull {
            id,
            on_full,
            buffer,
        })
        .await;
    }

    async fn heard(&self, count: usize) {
        let by = tokio::time::Instant::now() + SOON;
        while self.fake.with(|s| s.trace_full_heard.len()) < count {
            assert!(
                tokio::time::Instant::now() < by,
                "the fake never heard {count}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

fn stated_feed(hello: &FromClient) -> bool {
    matches!(hello, FromClient::Hello { capabilities: Some(c), .. } if c.iter().any(|c| c == capability::FEED))
}

/// **A change goes through while a held load runs** (Spec 7.11): the load
/// holds admin-con's one invocation, and a `trace_full` the server asks
/// meanwhile is carried on a control connection of its own and answered
/// before the load ends.
///
/// Perturbation: have the worker wait for the invocation slot to free
/// before it asks. The ask then waits behind the load until its bound, and
/// the test fails on the fault that comes in place of the answer.
///
/// conforms: web-admin-con-carries-trace-full-outside-the-verb-slot
#[tokio::test]
async fn a_change_goes_through_while_a_held_load_runs() {
    let mut rig = ConRig::start(11).await;
    assert!(stated_feed(&rig.hello), "{:?}", rig.hello);
    rig.admitted().await;
    let release = Arc::new(tokio::sync::Notify::new());
    let mut script = fake_service::Script::of(Some("load"), fake_service::Act::State);
    script.release = Some(release.clone());
    rig.fake.script(script);
    rig.send(ToClient::Verb {
        id: 2,
        verb: "load".into(),
        principal: Principal::Server,
    })
    .await;
    let by = tokio::time::Instant::now() + SOON;
    while !rig.fake.with(|s| s.runs.contains(&"start load".to_owned())) {
        assert!(tokio::time::Instant::now() < by, "the load never started");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    rig.trace_full(3, Some(OnFull::MarkGap), None).await;
    match rig.next().await {
        FromClient::TraceFull {
            id: 3,
            answer: Some(got),
            refused: None,
            error: None,
        } => assert_eq!(got, answer(OnFull::MarkGap, CEILING)),
        other => panic!("expected trace_full's answer while the load holds, got {other:?}"),
    }
    release.notify_one();
    loop {
        if let FromClient::Verb { id: 2, .. } = rig.next().await {
            break;
        }
    }
    rig.con.stop().await;
}

/// **Past four waiting, a `trace_full` is answered a fault and never
/// asked**, and the four are asked in the order received (Spec 7.11).
///
/// Perturbation: make the worker's queue hold five. The sixth ask is then
/// asked, and the fault never comes.
#[tokio::test]
async fn past_four_waiting_a_trace_full_is_answered_a_fault_and_never_asked() {
    let mut rig = ConRig::start(11).await;
    rig.admitted().await;
    rig.fake
        .with(|s| s.trace_full_delay = Duration::from_millis(300));
    rig.trace_full(10, None, Some(FLOOR)).await;
    rig.heard(1).await;
    for id in 11..=15 {
        rig.trace_full(id, None, Some(FLOOR + id)).await;
    }
    let mut answered = Vec::new();
    while answered.len() < 6 {
        if let FromClient::TraceFull {
            id, answer, error, ..
        } = rig.next().await
        {
            answered.push((id, answer.map(|a| a.buffer), error.map(|e| e.kind)));
        }
    }
    assert_eq!(answered[0], (15, None, Some(VerbFault::BUSY.to_owned())));
    let asked: Vec<_> = answered[1..].iter().map(|(id, b, _)| (*id, *b)).collect();
    let want: Vec<_> = (10..=14)
        .map(|id| (id, Some(if id == 10 { FLOOR } else { FLOOR + id })))
        .collect();
    assert_eq!(asked, want, "the four asked in the order received");
    assert_eq!(rig.fake.with(|s| s.trace_full_heard.len()), 5);
    rig.con.stop().await;
}

/// **No answer within the bound is a fault**, `unknown` (Spec 7.11).
///
/// Perturbation: drop the worker's `timeout_at`. The ask then waits on
/// the service past the bound, and no fault comes.
#[tokio::test]
async fn no_answer_within_the_bound_is_answered_unknown() {
    let mut rig = ConRig::start(11).await;
    rig.admitted().await;
    rig.fake
        .with(|s| s.trace_full_delay = admin_con::TRACE_FULL_BOUND + Duration::from_secs(2));
    let asked = tokio::time::Instant::now();
    rig.trace_full(4, Some(OnFull::Hold), None).await;
    loop {
        if let FromClient::TraceFull { id: 4, error, .. } = rig.next().await {
            let fault = error.expect("a fault");
            assert_eq!(fault.kind, VerbFault::UNKNOWN, "{}", fault.message);
            break;
        }
    }
    let took = asked.elapsed();
    assert!(
        took >= admin_con::TRACE_FULL_BOUND - Duration::from_millis(100)
            && took < admin_con::TRACE_FULL_BOUND + Duration::from_secs(2),
        "{took:?}"
    );
    rig.con.stop().await;
}

/// **Below version 11 the hello states no feed, and a `trace_full` is
/// answered and never asked** (Spec 7.11).
#[tokio::test]
async fn below_version_11_a_trace_full_is_answered_and_never_asked() {
    let mut rig = ConRig::start(10).await;
    assert!(!stated_feed(&rig.hello), "{:?}", rig.hello);
    rig.trace_full(5, None, None).await;
    loop {
        if let FromClient::TraceFull { id: 5, error, .. } = rig.next().await {
            assert_eq!(error.expect("a fault").kind, VerbFault::NOT_STARTED);
            break;
        }
    }
    assert!(rig.fake.with(|s| s.trace_full_heard.is_empty()));
    rig.con.stop().await;
}

// ---- The listener's half, against a fake admin-con ----

fn hello(agent: &str, feed: bool) -> FromClient {
    FromClient::Hello {
        agent: agent.into(),
        plane: Plane::Admin,
        tail: None,
        ceiling: Some(Vec::new()),
        door: Some(false),
        no_transfer: None,
        uid: None,
        capabilities: Some(if feed {
            vec![capability::FEED.into()]
        } else {
            Vec::new()
        }),
    }
}

async fn connected(lab: &Lab, karl: &Registered, feed: bool) -> Fake {
    let mut fake = lab.connect(&karl.admin).await;
    fake.send(hello(&karl.name, feed)).await;
    assert!(matches!(
        fake.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    fake
}

/// The next `trace_full` the server sends, other frames passed over.
async fn asked(fake: &mut Fake) -> (u64, Option<OnFull>, Option<u64>) {
    loop {
        match tokio::time::timeout(SOON, fake.recv())
            .await
            .expect("a trace_full")
        {
            Some(ToClient::TraceFull {
                id,
                on_full,
                buffer,
            }) => return (id, on_full, buffer),
            Some(_) => {}
            None => panic!("the connection ended"),
        }
    }
}

async fn answered(fake: &mut Fake, id: u64, got: TraceFull) {
    fake.send(FromClient::TraceFull {
        id,
        answer: Some(got),
        refused: None,
        error: None,
    })
    .await;
}

async fn row_until(
    lab: &Lab,
    karl: &Registered,
    what: &str,
    cond: impl Fn(&TraceSetting) -> bool,
) -> TraceSetting {
    let by = tokio::time::Instant::now() + SOON;
    loop {
        if let Some(row) = lab.store.trace_setting(&karl.id).await.unwrap()
            && cond(&row)
        {
            return row;
        }
        assert!(
            tokio::time::Instant::now() < by,
            "the row never showed {what}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The server's `trace_full` records of the agent: each first's principal
/// and its outcome, in order.
async fn records(lab: &Lab, karl: &Registered) -> Vec<(String, Option<String>)> {
    sqlx::query_as(
        "SELECT f.principal, o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
         WHERE f.action = $1 AND f.target_id = $2 AND f.answers IS NULL ORDER BY f.at, f.audit_id",
    )
    .bind(TRACE_FULL)
    .bind(karl.id.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap()
}

/// The agent's alerts of `trace_full`: each kind and how often it was raised.
async fn alerts_of(lab: &Lab, karl: &Registered) -> Vec<(String, i32)> {
    sqlx::query_as("SELECT kind, occurrences FROM alert WHERE agent_id = $1 AND subject = $2")
        .bind(karl.id.as_str())
        .bind(TRACE_FULL)
        .fetch_all(&lab.store.pool)
        .await
        .unwrap()
}

/// **Each opening of the trace connection is asked `trace_full` with the
/// store's values, audited as the server's own, and its answer lands on
/// the agent's row** (Spec 7.11): a read where nothing is set; after a
/// person's change, the change asked at once; and the next opening, of the
/// same instance, asked the same values again.
///
/// Perturbation: in the listener's feed arm, ask only at an instance the
/// catch has not met. The third opening, of the same instance, is then
/// not asked, and the test fails waiting for it.
///
/// conforms: web-the-server-asks-trace-full-at-every-opening-of-the-trace
#[tokio::test]
async fn each_opening_is_asked_trace_full_with_the_stores_values() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!(
        (on_full, buffer),
        (None, None),
        "a read where nothing is set"
    );
    answered(&mut fake, id, answer(OnFull::Hold, CEILING)).await;
    let row = row_until(&lab, &karl, "the answer", |r| r.answered.is_some()).await;
    assert_eq!(row.answered.unwrap().0, answer(OnFull::Hold, CEILING));
    assert!(matches!(row.outcome, Some(Outcome::Answered { .. })));

    // A person holding `operator` changes both; the server asks at once.
    let bea = super::tests::operator(&lab.store, &karl.id).await;
    let first = lab
        .store
        .audit_first(
            AuditPrincipal::Person {
                person_id: &bea.person_id,
                method: PersonMethod::Session,
            },
            Target::Agent(karl.id.as_str()),
            "trace_setting",
        )
        .await
        .unwrap();
    let changed = trace_setting::change(
        &lab.store,
        bea.session_id().unwrap(),
        &bea.person_id,
        &karl.id,
        Some(OnFull::MarkGap),
        Some(FLOOR),
        row.version,
        &first,
    )
    .await
    .unwrap();
    assert_eq!(changed, Changed::Done);
    let (listener, id_of) = (lab.listener.clone(), karl.id.clone());
    let asking = tokio::spawn(async move { listener.ask_trace_full(&id_of).await });
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!((on_full, buffer), (Some(OnFull::MarkGap), Some(FLOOR)));
    answered(&mut fake, id, answer(OnFull::MarkGap, FLOOR)).await;
    assert_eq!(
        asking.await.unwrap().unwrap(),
        TraceFullLanded::Answered(answer(OnFull::MarkGap, FLOOR))
    );

    // The trace connection opens again, the same instance: asked again.
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!((on_full, buffer), (Some(OnFull::MarkGap), Some(FLOOR)));
    answered(&mut fake, id, answer(OnFull::MarkGap, FLOOR)).await;
    row_until(
        &lab,
        &karl,
        "the third answer",
        |r| matches!(&r.outcome, Some(Outcome::Answered { record, .. }) if *record != first),
    )
    .await;
    let records = {
        let by = tokio::time::Instant::now() + SOON;
        loop {
            let found = records(&lab, &karl).await;
            if found.iter().filter(|(_, o)| o.is_some()).count() == 3
                || tokio::time::Instant::now() >= by
            {
                break found;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    assert_eq!(
        records,
        vec![("server".to_owned(), Some("ok".to_owned())); 3],
        "each the server's own, answered"
    );
    assert!(alerts_of(&lab, &karl).await.is_empty());
}

/// **A size the service refuses against its ceiling is asked again with
/// its setting alone** (Spec 7.11), so `mark_gap` stands while the size
/// waits; the refusal is an alert.
///
/// Perturbation: in `Inner::ask_trace_full`, return the first landing.
/// The second ask never comes, and the test fails waiting for it.
#[tokio::test]
async fn a_size_refused_against_the_ceiling_is_asked_again_with_its_setting_alone() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let bea = super::tests::operator(&lab.store, &karl.id).await;
    let first = lab
        .store
        .audit_first(
            AuditPrincipal::Person {
                person_id: &bea.person_id,
                method: PersonMethod::Session,
            },
            Target::Agent(karl.id.as_str()),
            "trace_setting",
        )
        .await
        .unwrap();
    let changed = trace_setting::change(
        &lab.store,
        bea.session_id().unwrap(),
        &bea.person_id,
        &karl.id,
        Some(OnFull::MarkGap),
        Some(CEILING),
        0,
        &first,
    )
    .await
    .unwrap();
    assert_eq!(changed, Changed::Done);
    let mut fake = connected(&lab, &karl, true).await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!((on_full, buffer), (Some(OnFull::MarkGap), Some(CEILING)));
    fake.send(FromClient::TraceFull {
        id,
        answer: None,
        refused: Some(TraceFullRefused {
            word: word::BUFFER_REFUSED.into(),
            ceiling: Some(FLOOR),
        }),
        error: None,
    })
    .await;
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!((on_full, buffer), (Some(OnFull::MarkGap), None));
    let lower = TraceFull {
        on_full: OnFull::MarkGap,
        buffer: FLOOR,
        ceiling: FLOOR,
    };
    answered(&mut fake, id, lower).await;
    let row = row_until(&lab, &karl, "the second answer", |r| {
        matches!(r.outcome, Some(Outcome::Answered { .. }))
    })
    .await;
    assert_eq!(row.answered.unwrap().0, lower);
    assert_eq!(row.buffer, Some(CEILING), "the operator's size kept");
    let by = tokio::time::Instant::now() + SOON;
    while alerts_of(&lab, &karl).await != vec![("refused".to_owned(), 1)] {
        assert!(
            tokio::time::Instant::now() < by,
            "the refusal raised no alert"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **A service that knows no such agent raises no alert until the agent has
/// declared a grant** (Spec 2.14): an appliance is paired before its agent
/// is made. The operations log keeps the refusal, and another word raises
/// an alert as ever.
///
/// Perturbations (measured 2026-12-30): raise it whatever the agent
/// declared, and the first is an alert; hold back every refused setting, and
/// the other word is none.
#[tokio::test]
async fn a_service_that_knows_no_such_agent_raises_no_alert_before_the_first_grant() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let grant = "UPDATE agent SET first_granted_at = now() WHERE agent_id = $1";
    for (name, word, granted, raised) in [
        ("karl", "agent_unknown", false, false),
        ("lena", "agent_unknown", true, true),
        ("mia", "not_configured", false, true),
    ] {
        let agent = lab.register(name).await;
        let mut fake = connected(&lab, &agent, true).await;
        if granted {
            let was = sqlx::query(grant).bind(agent.id.as_str());
            was.execute(&lab.store.pool).await.unwrap();
        }
        fake.send(FromClient::FeedInstance {
            instance: I01.into(),
        })
        .await;
        let (id, _, _) = asked(&mut fake).await;
        fake.send(FromClient::TraceFull {
            id,
            answer: None,
            refused: Some(TraceFullRefused {
                word: word.into(),
                ceiling: None,
            }),
            error: None,
        })
        .await;
        row_until(&lab, &agent, "the refusal", |r| {
            matches!(r.outcome, Some(Outcome::Refused { .. }))
        })
        .await;
        // The one worker applies in order, so once the lost contact stands
        // the refusal before it has been applied.
        drop(fake);
        let lost = "SELECT count(*) FROM alert WHERE agent_id = $1 AND kind = 'lost_contact'";
        let by = tokio::time::Instant::now() + SOON;
        while sqlx::query_scalar::<_, i64>(lost)
            .bind(agent.id.as_str())
            .fetch_one(&lab.store.pool)
            .await
            .unwrap()
            == 0
        {
            assert!(tokio::time::Instant::now() < by, "no contact was lost");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let wanted = if raised {
            vec![("refused".to_owned(), 1)]
        } else {
            vec![]
        };
        assert_eq!(alerts_of(&lab, &agent).await, wanted, "{name} {word}");
    }
}

/// **An ask that is never answered is written not confirmed**, a fault an
/// alert and a teardown none (Spec 7.11): admin-con's fault lands as not
/// confirmed and raises `unknown`; the connection ending with an ask in
/// flight leaves it not confirmed and raises nothing of `trace_full`, since
/// the next opening asks again.
///
/// Perturbation: in the teardown, leave the server's `trace_full` among
/// the asks in flight. An `unknown` of it is then raised again at the cut,
/// the fault's alert counting two, and the last assertion fails.
#[tokio::test]
async fn an_ask_never_answered_is_written_not_confirmed() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, _, _) = asked(&mut fake).await;
    fake.send(FromClient::TraceFull {
        id,
        answer: None,
        refused: None,
        error: Some(VerbFault {
            kind: VerbFault::UNKNOWN.into(),
            message: "no answer within 10s".into(),
        }),
    })
    .await;
    row_until(&lab, &karl, "the fault not confirmed", |r| {
        matches!(r.outcome, Some(Outcome::Unconfirmed { .. }))
    })
    .await;
    let by = tokio::time::Instant::now() + SOON;
    while alerts_of(&lab, &karl).await != vec![("unknown".to_owned(), 1)] {
        assert!(
            tokio::time::Instant::now() < by,
            "the fault raised no alert"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    asked(&mut fake).await;
    let before = lab.store.trace_setting(&karl.id).await.unwrap().unwrap();
    drop(fake);
    row_until(&lab, &karl, "the cut ask not confirmed", |r| {
        matches!(&r.outcome, Some(Outcome::Unconfirmed { at, .. })
            if Some(*at) != before.outcome.as_ref().map(|o| match o {
                Outcome::Unconfirmed { at, .. } | Outcome::Answered { at, .. } | Outcome::Refused { at, .. } => *at,
            }))
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        alerts_of(&lab, &karl).await,
        vec![("unknown".to_owned(), 1)],
        "the fault's alert alone, never raised again at the cut"
    );
}

/// **An answer outside the contract's shape is refused as malformed**
/// (Spec 7.11): both an answer and a fault, and an answer to no ask.
#[tokio::test]
async fn an_answer_outside_its_shape_closes_the_connection() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, _, _) = asked(&mut fake).await;
    fake.send(FromClient::TraceFull {
        id,
        answer: Some(answer(OnFull::Hold, CEILING)),
        refused: None,
        error: Some(VerbFault {
            kind: VerbFault::UNKNOWN.into(),
            message: "both".into(),
        }),
    })
    .await;
    fake.expect_refusal(Refusal::Malformed).await;

    let mut fake = connected(&lab, &karl, true).await;
    answered(&mut fake, 999_999, answer(OnFull::Hold, CEILING)).await;
    fake.expect_refusal(Refusal::Malformed).await;
}

/// **A connection whose hello stated no feed is never asked** (Spec
/// 7.11): the ask answers not connected and writes no record.
#[tokio::test]
async fn a_connection_stating_no_feed_is_never_asked() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let _fake = connected(&lab, &karl, false).await;
    assert!(matches!(
        lab.listener.ask_trace_full(&karl.id).await,
        Err(super::listener::VerbError::NotConnected)
    ));
    assert!(records(&lab, &karl).await.is_empty());
}

/// **A person's change is the `operator` holder's, at the version read**
/// (Spec 7.11, 2.13): a stale version is refused, a grant without
/// `operator` and a closed session leave nothing written, and the first
/// change moves a row an ask made.
#[tokio::test]
async fn a_change_is_an_operators_at_the_version_read() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    lab.store
        .trace_asked(&karl.id, "au-0000000000000001")
        .await
        .unwrap();
    let change = |person: super::listener::Asker, version: i64| {
        let store = lab.store.clone();
        let agent = karl.id.clone();
        async move {
            let first = store
                .audit_first(
                    AuditPrincipal::Person {
                        person_id: &person.person_id,
                        method: PersonMethod::Session,
                    },
                    Target::Agent(agent.as_str()),
                    "trace_setting",
                )
                .await
                .unwrap();
            trace_setting::change(
                &store,
                person.session_id().unwrap(),
                &person.person_id,
                &agent,
                Some(OnFull::MarkGap),
                None,
                version,
                &first,
            )
            .await
            .unwrap()
        }
    };
    let cara = super::tests::person_as(&lab.store, &karl.id, Some("observer")).await;
    assert_eq!(change(cara, 0).await, Changed::AuthorityGone);
    let bea = super::tests::operator(&lab.store, &karl.id).await;
    let again = super::listener::Asker::session(bea.session_id().unwrap(), bea.person_id.clone());
    assert_eq!(change(bea, 0).await, Changed::Done);
    let row = lab.store.trace_setting(&karl.id).await.unwrap().unwrap();
    assert_eq!(
        (row.on_full, row.buffer, row.version),
        (Some(OnFull::MarkGap), None, 1)
    );
    assert!(
        row.asked_at.is_some(),
        "the ask's row was moved, not replaced"
    );
    assert_eq!(change(again, 0).await, Changed::Stale);
}

/// **What the server asks, and a person's size judged** (Spec 7.11): the
/// store's values where set; a size cleared by a person asked as the
/// ceiling last answered; neither a read; and a size from the floor to the
/// ceiling last answered, none judged before a ceiling is known.
#[test]
fn what_is_asked_and_a_size_judged() {
    let at = chrono::Utc::now();
    let mut row = TraceSetting {
        agent_id: "ag-0000000000000001".into(),
        on_full: None,
        buffer: None,
        version: 0,
        set_by: None,
        set_at: None,
        asked_at: None,
        answered: Some((answer(OnFull::Hold, CEILING), at)),
        outcome: None,
    };
    assert_eq!(row.ask(), (None, None));
    row.version = 1;
    row.on_full = Some(OnFull::MarkGap);
    assert_eq!(row.ask(), (Some(OnFull::MarkGap), Some(CEILING)));
    row.buffer = Some(FLOOR);
    assert_eq!(row.ask(), (Some(OnFull::MarkGap), Some(FLOOR)));

    let known = answer(OnFull::Hold, CEILING);
    assert!(trace_setting::judge_buffer(FLOOR, Some(&known)).is_ok());
    assert!(trace_setting::judge_buffer(CEILING, Some(&known)).is_ok());
    assert!(trace_setting::judge_buffer(FLOOR - 1, Some(&known)).is_err());
    assert!(trace_setting::judge_buffer(CEILING + 1, Some(&known)).is_err());
    assert!(trace_setting::judge_buffer(FLOOR, None).is_err());
}

/// The row's last ask, by its first record, read as the store holds it.
async fn last_asked(lab: &Lab, karl: &Registered) -> Option<String> {
    sqlx::query_scalar("SELECT asked_record::text FROM trace.setting WHERE agent_id = $1")
        .bind(karl.id.as_str())
        .fetch_optional(&lab.store.pool)
        .await
        .unwrap()
        .flatten()
}

/// The server's latest `trace_full` first record of the agent.
async fn latest_first(lab: &Lab, karl: &Registered) -> String {
    sqlx::query_scalar(
        "SELECT audit_id::text FROM audit WHERE action = $1 AND target_id = $2 \
         AND answers IS NULL AND refusal IS NULL ORDER BY at DESC, audit_id DESC LIMIT 1",
    )
    .bind(TRACE_FULL)
    .bind(karl.id.as_str())
    .fetch_one(&lab.store.pool)
    .await
    .unwrap()
}

/// The server asks `trace_full` of karl in a task of its own.
fn ask_in_task(
    lab: &Lab,
    karl: &Registered,
) -> tokio::task::JoinHandle<Result<TraceFullLanded, super::listener::VerbError>> {
    let (listener, id) = (lab.listener.clone(), karl.id.clone());
    tokio::spawn(async move { listener.ask_trace_full(&id).await })
}

/// **An older answer never writes over a later ask's outcome** (Spec 7.11):
/// ask B is answered admin-con's fault at once, past the four waiting,
/// while ask A still waits for the service; A's answer then lands on the
/// values alone, and the row's outcome stays B's, not confirmed, naming
/// B. And **each ask is on the row before its frame is sent**, so B's fault,
/// at once, meets a row naming B.
///
/// Perturbation: write an answer's outcome whatever ask it answers, as
/// before. A's answer then lands its outcome over B's, the outcome names
/// A, and the test fails on it. And write the ask on the row only once the
/// frame is in the channel, holding that write 200 ms: the row read at the
/// frame's receipt then names A, and the test fails there.
#[tokio::test]
async fn an_older_answer_never_writes_over_a_later_asks_outcome() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    let a = ask_in_task(&lab, &karl);
    let (a_id, _, _) = asked(&mut fake).await;
    let a_first = latest_first(&lab, &karl).await;
    assert_eq!(
        last_asked(&lab, &karl).await,
        Some(a_first.clone()),
        "A on the row at its frame"
    );
    let b = ask_in_task(&lab, &karl);
    let (b_id, _, _) = asked(&mut fake).await;
    let b_first = latest_first(&lab, &karl).await;
    assert_ne!(a_first, b_first);
    assert_eq!(
        last_asked(&lab, &karl).await,
        Some(b_first.clone()),
        "B on the row before its frame was sent"
    );
    fake.send(FromClient::TraceFull {
        id: b_id,
        answer: None,
        refused: None,
        error: Some(VerbFault {
            kind: VerbFault::BUSY.into(),
            message: "admin-con holds 4 trace_full asks waiting".into(),
        }),
    })
    .await;
    assert!(matches!(
        b.await.unwrap().unwrap(),
        TraceFullLanded::Unconfirmed(_)
    ));
    row_until(
        &lab,
        &karl,
        "B not confirmed",
        |r| matches!(&r.outcome, Some(Outcome::Unconfirmed { record, .. }) if *record == b_first),
    )
    .await;
    answered(&mut fake, a_id, answer(OnFull::MarkGap, FLOOR)).await;
    assert!(matches!(
        a.await.unwrap().unwrap(),
        TraceFullLanded::Answered(_)
    ));
    let row = row_until(&lab, &karl, "A's values", |r| r.answered.is_some()).await;
    assert_eq!(
        row.answered.unwrap().0,
        answer(OnFull::MarkGap, FLOOR),
        "A's values land"
    );
    assert!(
        matches!(&row.outcome, Some(Outcome::Unconfirmed { record, .. }) if *record == b_first),
        "the outcome stays B's: {:?}",
        row.outcome
    );
}

/// **Past the server's own wait an ask is not confirmed, and an answer
/// that comes after still lands; an older ask's not confirmed never writes
/// over a later ask's outcome** (Spec 7.11): the server's wait set short,
/// A unanswered past it is written not confirmed and its late answer then
/// lands, values and outcome; then A2 waits while B is answered at once,
/// and A2's not confirmed past the wait leaves B's outcome.
///
/// Perturbation: drop the last-ask guard from `trace_unconfirmed`. A2's
/// not confirmed then writes over B's answer, and the last assertion
/// fails. And land a late answer's outcome only where none of its ask
/// stands: A's answer after its not confirmed then leaves it, and the
/// first part fails.
#[tokio::test]
async fn past_the_servers_wait_an_ask_is_not_confirmed_and_a_late_answer_lands() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    lab.listener.trace_full_wait(Duration::from_millis(400));
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    let a = ask_in_task(&lab, &karl);
    let (a_id, _, _) = asked(&mut fake).await;
    let a_first = latest_first(&lab, &karl).await;
    match a.await.unwrap().unwrap() {
        TraceFullLanded::Unconfirmed(why) => assert!(why.contains("400 ms"), "{why}"),
        other => panic!("expected not confirmed, got {other:?}"),
    }
    let row = lab.store.trace_setting(&karl.id).await.unwrap().unwrap();
    assert!(
        matches!(&row.outcome, Some(Outcome::Unconfirmed { record, .. }) if *record == a_first),
        "{:?}",
        row.outcome
    );
    answered(&mut fake, a_id, answer(OnFull::Hold, CEILING)).await;
    let row = row_until(
        &lab,
        &karl,
        "the late answer",
        |r| matches!(&r.outcome, Some(Outcome::Answered { record, .. }) if *record == a_first),
    )
    .await;
    assert_eq!(row.answered.unwrap().0, answer(OnFull::Hold, CEILING));

    let a2 = ask_in_task(&lab, &karl);
    let _ = asked(&mut fake).await;
    let b = ask_in_task(&lab, &karl);
    let (b_id, _, _) = asked(&mut fake).await;
    let b_first = latest_first(&lab, &karl).await;
    answered(&mut fake, b_id, answer(OnFull::MarkGap, CEILING)).await;
    assert!(matches!(
        b.await.unwrap().unwrap(),
        TraceFullLanded::Answered(_)
    ));
    assert!(matches!(
        a2.await.unwrap().unwrap(),
        TraceFullLanded::Unconfirmed(_)
    ));
    let row = lab.store.trace_setting(&karl.id).await.unwrap().unwrap();
    assert!(
        matches!(&row.outcome, Some(Outcome::Answered { record, .. }) if *record == b_first),
        "B's answer stands past A2's not confirmed: {:?}",
        row.outcome
    );
}

/// **A cleared size refused against a lower ceiling is read again** (Spec
/// 7.11): a size a person cleared is asked as the ceiling last answered; a
/// new instance with a lower ceiling refuses it `buffer_refused`, the server
/// asks again as a read, and the row takes the new ceiling, so the next
/// opening asks it and is not refused again.
///
/// Perturbation: drop the read asked again. No ask comes after the
/// refusal, the row keeping the old ceiling for the next opening, and the
/// test fails waiting for the read.
#[tokio::test]
async fn a_cleared_size_refused_against_a_lower_ceiling_is_read_again() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, _, _) = asked(&mut fake).await;
    answered(&mut fake, id, answer(OnFull::Hold, CEILING)).await;
    let row = row_until(&lab, &karl, "the answer", |r| r.answered.is_some()).await;
    // A person clears both: the size then stands in as the ceiling.
    let bea = super::tests::operator(&lab.store, &karl.id).await;
    let first = lab
        .store
        .audit_first(
            AuditPrincipal::Person {
                person_id: &bea.person_id,
                method: PersonMethod::Session,
            },
            Target::Agent(karl.id.as_str()),
            "trace_setting",
        )
        .await
        .unwrap();
    let changed = trace_setting::change(
        &lab.store,
        bea.session_id().unwrap(),
        &bea.person_id,
        &karl.id,
        None,
        None,
        row.version,
        &first,
    )
    .await
    .unwrap();
    assert_eq!(changed, Changed::Done);
    const LOWER: u64 = 41_943_040;
    fake.send(FromClient::FeedInstance {
        instance: "a1b2c3d4e5f60718".into(),
    })
    .await;
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!(
        (on_full, buffer),
        (None, Some(CEILING)),
        "the cleared size, as the ceiling"
    );
    fake.send(FromClient::TraceFull {
        id,
        answer: None,
        refused: Some(TraceFullRefused {
            word: word::BUFFER_REFUSED.into(),
            ceiling: Some(LOWER),
        }),
        error: None,
    })
    .await;
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!((on_full, buffer), (None, None), "asked again as a read");
    let lower = TraceFull {
        on_full: OnFull::Hold,
        buffer: LOWER,
        ceiling: LOWER,
    };
    answered(&mut fake, id, lower).await;
    row_until(&lab, &karl, "the lower ceiling", |r| {
        r.answered.as_ref().is_some_and(|(a, _)| a.ceiling == LOWER)
    })
    .await;
    fake.send(FromClient::FeedInstance {
        instance: "a1b2c3d4e5f60718".into(),
    })
    .await;
    let (_, on_full, buffer) = asked(&mut fake).await;
    assert_eq!(
        (on_full, buffer),
        (None, Some(LOWER)),
        "the next opening asks the new ceiling"
    );
}

/// **admin-con carries no refusal outside the contract's shape** (Spec
/// 7.11): a word not of `[a-z_]`, or a ceiling on a word other than
/// `buffer_refused`, is answered `unknown`, as a bad answer is, so the
/// server's door never closes the connection for the service's defect.
///
/// Perturbation: carry every refusal as the service gave it. Each case
/// then comes back a refusal, and the test fails on the first.
#[tokio::test]
async fn a_refusal_outside_the_contracts_shape_is_answered_unknown() {
    let fake = fake_at(11, &["show"]);
    let invoker = ServiceInvoker::new(&fake.socket, "karl", admin_con::VERB_BOUND);
    for (refuse, ceiling) in [
        ("Not-A-Word", None),
        ("", None),
        (word::BUFFER_FULL, Some(CEILING)),
    ] {
        fake.with(|s| {
            s.trace_full_refuse = Some(refuse);
            s.trace_full_refuse_ceiling = ceiling;
        });
        let fault = invoker.trace_full(None, None).await.unwrap_err();
        assert_eq!(
            fault.kind,
            VerbFault::UNKNOWN,
            "{refuse:?} {ceiling:?}: {}",
            fault.message
        );
    }
    fake.with(|s| s.trace_full_refuse_ceiling = None);
    fake.with(|s| s.trace_full_refuse = Some(word::BUFFER_FULL));
    assert_eq!(
        invoker.trace_full(None, None).await.unwrap(),
        TraceFullBack::Refused(TraceFullRefused {
            word: word::BUFFER_FULL.into(),
            ceiling: None,
        }),
        "a refusal of the shape is carried"
    );
}

/// **One agent's waiting send never holds another agent's ask** (Spec
/// 7.11): the order of the server's asks is one agent's, so while karl's
/// `trace_full` waits at its send, its connection's channel full, lena's is
/// asked, answered and landed; karl's then goes once its send completes.
///
/// Perturbation: one lock for every agent, as in the first round. Lena's
/// ask then waits behind karl's send, no frame reaches lena's connection,
/// and the test fails waiting for it.
#[tokio::test]
async fn one_agents_waiting_send_never_holds_another_agents_ask() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let lena = lab.register("lena").await;
    let mut karl_fake = connected(&lab, &karl, true).await;
    let mut lena_fake = connected(&lab, &lena, true).await;
    let held = lab.listener.trace_full_stall(&karl.id);
    let karls = ask_in_task(&lab, &karl);
    // Karl's ask is on its row, so it holds its order and waits at the send.
    let until = tokio::time::Instant::now() + SOON;
    while last_asked(&lab, &karl).await.is_none() {
        assert!(
            tokio::time::Instant::now() < until,
            "karl's ask never reached its send"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let lenas = ask_in_task(&lab, &lena);
    let (id, _, _) = asked(&mut lena_fake).await;
    answered(&mut lena_fake, id, answer(OnFull::MarkGap, CEILING)).await;
    assert!(matches!(
        tokio::time::timeout(SOON, lenas)
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        TraceFullLanded::Answered(_)
    ));
    assert!(!karls.is_finished(), "karl's send still waits");
    held.notify_one();
    let (id, _, _) = asked(&mut karl_fake).await;
    answered(&mut karl_fake, id, answer(OnFull::Hold, CEILING)).await;
    assert!(matches!(
        tokio::time::timeout(SOON, karls)
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        TraceFullLanded::Answered(_)
    ));
}

/// karl connected stating `feed`, its first opening asked and answered
/// `hold` and the ceiling; the row as it then stands.
async fn first_answered(lab: &Lab, karl: &Registered) -> (Fake, TraceSetting) {
    let mut fake = connected(lab, karl, true).await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    let (id, _, _) = asked(&mut fake).await;
    answered(&mut fake, id, answer(OnFull::Hold, CEILING)).await;
    let row = row_until(lab, karl, "the first answer", |r| r.answered.is_some()).await;
    (fake, row)
}

/// **An ask reads the setting under the order its send takes** (Spec
/// 7.11): an ask waiting behind another for the agent's order sends what
/// the store holds when it takes the order, never a value read before it
/// that a person's change has replaced meanwhile.
///
/// Perturbation: in `trace_full_once`, read the store's values before the
/// order is taken. The ask then sends the read it made before the change,
/// and the test fails on the values asked.
#[tokio::test]
async fn an_ask_reads_the_setting_under_the_order_its_send_takes() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let (mut fake, row) = first_answered(&lab, &karl).await;
    let held = lab.listener.hold_trace_full_order(&karl.id).await;
    let (listener, id_of) = (lab.listener.clone(), karl.id.clone());
    let asking = tokio::spawn(async move { listener.ask_trace_full(&id_of).await });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let bea = super::tests::operator(&lab.store, &karl.id).await;
    let first = lab
        .store
        .audit_first(
            AuditPrincipal::Person {
                person_id: &bea.person_id,
                method: PersonMethod::Session,
            },
            Target::Agent(karl.id.as_str()),
            "trace_setting",
        )
        .await
        .unwrap();
    let changed = trace_setting::change(
        &lab.store,
        bea.session_id().unwrap(),
        &bea.person_id,
        &karl.id,
        Some(OnFull::MarkGap),
        Some(FLOOR),
        row.version,
        &first,
    )
    .await
    .unwrap();
    assert_eq!(changed, Changed::Done);
    drop(held);
    let (id, on_full, buffer) = asked(&mut fake).await;
    assert_eq!(
        (on_full, buffer),
        (Some(OnFull::MarkGap), Some(FLOOR)),
        "the change's values, read once the order was taken"
    );
    answered(&mut fake, id, answer(OnFull::MarkGap, FLOOR)).await;
    assert_eq!(
        asking.await.unwrap().unwrap(),
        TraceFullLanded::Answered(answer(OnFull::MarkGap, FLOOR))
    );
}

/// **An answer that cannot be kept is not confirmed** (Spec 7.11): the
/// row keeps the last answer, so the ask is written not confirmed, its
/// outcome failed, its asker told it is not confirmed and the fault's alert
/// raised, never an answer the agent's page does not show.
///
/// Perturbation: at the door, answer the asker with the service's answer
/// whether it landed or not. The ask is then answered, and the test fails
/// on what it came to.
#[tokio::test]
async fn an_answer_that_cannot_be_kept_is_not_confirmed() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let (mut fake, _) = first_answered(&lab, &karl).await;
    let (listener, id_of) = (lab.listener.clone(), karl.id.clone());
    let asking = tokio::spawn(async move { listener.ask_trace_full(&id_of).await });
    let (id, _, _) = asked(&mut fake).await;
    crate::store::trace_setting::FAIL_TRACE_ANSWERED.with(|f| f.set(true));
    answered(&mut fake, id, answer(OnFull::Hold, CEILING)).await;
    let landed = asking.await.unwrap().unwrap();
    assert!(
        matches!(&landed, TraceFullLanded::Unconfirmed(why) if why.contains("could not be kept")),
        "{landed:?}"
    );
    row_until(&lab, &karl, "the ask not confirmed", |r| {
        matches!(r.outcome, Some(Outcome::Unconfirmed { .. }))
    })
    .await;
    let by = tokio::time::Instant::now() + SOON;
    loop {
        let found = records(&lab, &karl).await;
        if found
            == vec![
                ("server".to_owned(), Some("ok".to_owned())),
                ("server".to_owned(), Some("failed".to_owned())),
            ]
        {
            break;
        }
        assert!(tokio::time::Instant::now() < by, "{found:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    while alerts_of(&lab, &karl).await != vec![("unknown".to_owned(), 1)] {
        assert!(
            tokio::time::Instant::now() < by,
            "the fault raised no alert"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Nothing the listener spawned for a connection writes after its stop has
/// returned (#498).
///
/// Perturbation: spawn the ask at a feed's opening with `tokio::spawn`, tied
/// to nothing, and it writes after the stop.
#[tokio::test]
async fn no_record_is_written_after_the_listeners_stop() {
    let Some(lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    let mut fake = connected(&lab, &karl, true).await;
    let held = lab.listener.trace_full_stall(&karl.id);
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    // The opening's ask is on its row, so its task waits at the send.
    let until = tokio::time::Instant::now() + SOON;
    while last_asked(&lab, &karl).await.is_none() {
        assert!(
            tokio::time::Instant::now() < until,
            "the opening's ask never reached its send"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let listener = lab.listener.clone();
    let stopping = listener.stop();
    tokio::pin!(stopping);
    // A stop that ends the task returns here; one that waits for it
    // returns only once the send is released.
    let stopped = tokio::time::timeout(Duration::from_secs(8), &mut stopping).await;
    let stopped_first = stopped.is_ok();
    if stopped_first {
        // An ended task's own last write is let land.
        tokio::time::sleep(Duration::from_millis(500)).await;
    } else {
        held.notify_one();
        tokio::time::timeout(SOON, &mut stopping)
            .await
            .expect("the stop ends once the send is released");
    }
    let at_stop = records(&lab, &karl).await;
    assert_eq!(at_stop.len(), 1, "the opening's first record: {at_stop:?}");
    if stopped_first {
        held.notify_one();
    }
    let until = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut later = records(&lab, &karl).await;
    while later == at_stop && tokio::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
        later = records(&lab, &karl).await;
    }
    assert_eq!(later, at_stop, "written after the listener had stopped");
}
