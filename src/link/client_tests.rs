//! Act 3: gate-con against a fake gate and the real listener, and the
//! client half against a fake server where the real one cannot be made to
//! misbehave. No agent is reached: the gate is a `UnixListener` in a
//! temporary directory speaking the gate's line shapes.

use super::Authority;
use super::client::{Connect, Link};
use super::frames::{FromClient, Plane, Refusal};
use super::gate_con::{self, GateConConfig};
use super::listener::{Act, Asker, Listener, TurnError, TurnText};
use super::tests::{Lab, SILENCE, SOON, lab_config, operator, sent};
use crate::adapters::gate::{GateClose, LINE_BOUND};
use crate::store::AgentId;
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;
use weaver_connectors::link::gate_con_rig::*;

/// An agent registered by the verbs, and its gate config as `register`
/// wrote it with `gate_socket` (and a bound, where given) added the way an
/// install would.
async fn installed(
    lab: &Lab,
    name: &str,
    gate: &Path,
    out: &Path,
    turns_in_flight: Option<usize>,
) -> (AgentId, PathBuf) {
    let cfg = lab_config(lab);
    let r#box = format!("box-{}", uuid::Uuid::new_v4().simple());
    let answer = super::verbs::register(
        &lab.store,
        &cfg,
        &lab.authority,
        &r#box,
        name,
        out,
        Some("lab"),
    )
    .await;
    assert!(answer.ok, "{}", answer.value);
    let id: AgentId = answer.value["agent"].as_str().unwrap().parse().unwrap();
    let path = PathBuf::from(answer.value["configs"][0].as_str().unwrap());
    assert!(path.ends_with("gate-con.toml"));
    let mut extra = format!(
        "key_file = {}\ngate_socket = {}\n",
        toml::Value::String(answer.value["keys"][0].as_str().unwrap().to_owned()),
        toml::Value::String(gate.display().to_string())
    );
    if let Some(n) = turns_in_flight {
        extra.push_str(&format!("turns_in_flight = {n}\n"));
    }
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut file, extra.as_bytes()).unwrap();
    (id, path)
}

/// A turn through the listener, a person's, each its own fixture person so
/// no share of the server's outstanding asks stops a test's concurrent
/// turns; bounded so a test that would hang fails instead, holding no
/// serial guard forever.
async fn turn(listener: &Listener, id: &AgentId, text: &str) -> Result<GateClose, TurnError> {
    let asker = operator(listener.store(), id).await;
    turn_by(listener, &asker, id, text).await
}

/// [`turn`] by a person made before it, for a test that times the ask.
async fn turn_by(
    listener: &Listener,
    asker: &Asker,
    id: &AgentId,
    text: &str,
) -> Result<GateClose, TurnError> {
    tokio::time::timeout(
        Duration::from_secs(20),
        listener.turn_for_person(asker, id, text),
    )
    .await
    .unwrap_or_else(|_| panic!("the turn {text:?} was never answered"))
}

/// The first turn after an admission: the server routes asks only to a
/// connection whose hello it has answered, which the client can see a
/// moment before the server marks it, so a not-connected answer is asked
/// again within the bound.
async fn first_turn(lab: &Lab, id: &AgentId, text: &str) -> Result<GateClose, TurnError> {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        match turn(&lab.listener, id, text).await {
            Err(TurnError::NotConnected) if tokio::time::Instant::now() < until => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            other => return other,
        }
    }
}

fn fault_kind(result: Result<GateClose, TurnError>) -> String {
    match result {
        Err(TurnError::Gate(f)) => f.kind,
        other => panic!("expected a typed fault, got {other:?}"),
    }
}

/// **A turn crosses the link through gate-con and the close comes back
/// intact, and each gate failure comes back as its typed fault.** The
/// answered close keeps its members and the whole line as `raw`; a cut one
/// carries `finish`; the agent's stop naming no turn carries its `reason`;
/// a malformed close, a hang-up, a close past the buffer
/// cap, a request past the gate's bound and an absent socket each answer
/// their kind. Nothing of the interior is reported: the row's tuple and
/// load state stay empty.
#[tokio::test]
async fn gate_con_relays_a_turn_and_each_gate_failure_as_its_typed_fault() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;

    let close = first_turn(&lab, &id, "hello there").await.unwrap();
    assert_eq!(close.kind, "answered");
    assert_eq!(close.run.as_deref(), Some("run-1"));
    assert_eq!(close.turn.as_deref(), Some("turn-1"));
    assert_eq!(close.text.as_deref(), Some("hello there"));
    assert_eq!(close.finish, None);
    assert_eq!(
        close.raw,
        json!({"kind": "answered", "run": "run-1", "turn": "turn-1", "text": "hello there"})
    );

    let cut = turn(&lab.listener, &id, "length").await.unwrap();
    assert_eq!(cut.finish.as_deref(), Some("length"));
    assert_eq!(cut.turn.as_deref(), Some("turn-2"));

    // The agent's own stop, naming no turn, carries its `reason` across the
    // link in place of `text` (WeaverAgent#59).
    let stopped = turn(&lab.listener, &id, "stopped").await.unwrap();
    assert_eq!(stopped.kind, "stopped");
    assert_eq!(stopped.turn, None);
    assert_eq!(stopped.text, None);
    assert_eq!(
        stopped.reason.as_deref(),
        Some("the working structure holds a hole")
    );

    for (text, kind) in [
        ("malformed", "bad_close"),
        ("nonutf8", "bad_close"),
        ("cut", "bad_close"),
        ("hangup", "delivery_lost"),
        ("toolong", "close_too_long"),
    ] {
        assert_eq!(
            fault_kind(turn(&lab.listener, &id, text).await),
            kind,
            "{text}"
        );
    }
    // The text alone is the bound, so its request line is past it.
    let long = "x".repeat(LINE_BOUND);
    assert_eq!(
        fault_kind(turn(&lab.listener, &id, &long).await),
        "line_too_long"
    );
    assert!(
        !gate.seen.started.lock().unwrap().contains(&long),
        "a request past the bound never reaches the gate"
    );
    std::fs::remove_file(&gate.path).unwrap();
    assert_eq!(
        fault_kind(turn(&lab.listener, &id, "answer").await),
        "unloaded"
    );

    let row = lab.agent(&id).await;
    assert!(row.tuple.is_none(), "gate-con reports no tuple");
    assert!(row.load_state.is_none(), "gate-con reports no load state");
    con.stop().await;
}

/// **A revoked credential retries at the cap and never faster, and gate-con
/// does not exit.** The revocation closes the link; the reconnection is
/// refused `not_live`; every attempt after it waits at least the cap.
#[tokio::test]
async fn a_revoked_gate_con_retries_at_the_cap() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;

    let row = lab.agent(&id).await;
    lab.store
        .revoke_credential(&row, Plane::Gate, Some("lab"))
        .await
        .unwrap();
    let status = con
        .wait("refused not_live", |s| {
            s.last_refusal == Some(Refusal::NotLive)
        })
        .await;
    assert!(!status.admitted);
    assert!(
        status.next_delay.unwrap() >= FAST.cap,
        "{:?}",
        status.next_delay
    );
    let before = con.status().attempts;
    tokio::time::sleep(FAST.cap * 3 + FAST.cap / 4).await;
    let after = con.status();
    let attempts = after.attempts - before;
    assert!(
        (1..=3).contains(&attempts),
        "{attempts} attempts in three caps: at the cap, never faster"
    );
    assert_eq!(after.last_refusal, Some(Refusal::NotLive));
    assert!(
        after.next_delay.unwrap() >= FAST.cap,
        "{:?}",
        after.next_delay
    );
    assert!(!con.task.is_finished(), "gate-con never exits on a refusal");
    con.stop().await;
}

/// **A restarted listener is reconnected to and answers the next turn, and
/// the turn in flight when the link dropped does not outlive it**: its
/// gate exchange is closed, which the fake gate sees as its client gone.
#[tokio::test]
async fn gate_con_reconnects_after_the_listener_restarts() {
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "answer").await.unwrap();

    let listener = lab.listener.clone();
    let asked = id.clone();
    let pending = tokio::spawn(async move { turn(&listener, &asked, "hold:5000").await });
    let until = tokio::time::Instant::now() + SOON;
    while gate.now() == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the held turn reached the gate"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // The server goes with the turn in flight.
    // Stopped rather than crashed: its connections are torn down, so the
    // ask in flight fails rather than waiting on a process that is gone,
    // and it fails as sent and unanswered, its outcome unknown.
    let address = lab.listener.address();
    lab.listener.stop().await;
    assert!(matches!(pending.await.unwrap(), Err(TurnError::Unanswered)));
    let until = tokio::time::Instant::now() + SOON;
    while gate.seen.abandoned.load(Ordering::SeqCst) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the gate exchange outlived its link"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // The same address again, as a supervisor's restart would bring it.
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
            Err(e) if tokio::time::Instant::now() < until => {
                let _ = e;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => panic!("the listener restarts on its address: {e:#}"),
        }
    };
    con.wait("admitted again", |s| s.admitted && s.admissions >= 2)
        .await;
    let close = first_turn(&lab, &id, "after the restart").await.unwrap();
    assert_eq!(close.text.as_deref(), Some("after the restart"));
    con.stop().await;
}

/// **A second gate-con on one credential is refused `already_connected`
/// while the first stands, and keeps retrying rather than exiting**; the
/// first still relays.
#[tokio::test]
async fn a_second_gate_con_on_one_credential_is_refused_and_keeps_retrying() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut first = Running::from_file(&path, FAST);
    first.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "answer").await.unwrap();

    let mut second = Running::from_file(&path, FAST);
    second
        .wait("refused already_connected", |s| {
            s.last_refusal == Some(Refusal::AlreadyConnected)
        })
        .await;
    let before = second.status().attempts;
    second
        .wait("a further attempt", |s| s.attempts > before)
        .await;
    assert!(!second.task.is_finished(), "never exits on a refusal");
    assert_eq!(second.status().admissions, 0);
    let close = turn(&lab.listener, &id, "still the first").await.unwrap();
    assert_eq!(close.text.as_deref(), Some("still the first"));
    second.stop().await;
    first.stop().await;
}

/// **Turns past the in-flight bound are promoted in the order their frames
/// reached the link, and all answer.** Eight asks against a bound of two,
/// each enqueued only once the one before it is: `ask_as_person` returns
/// after its frame is in the connection's channel, which is FIFO to
/// gate-con, so the link carries them in ask order by construction and no
/// delay has to outlast an ask's database work. The fake gate answers a
/// `wait:` exchange only when the test frees one, so one slot frees at a
/// time and each promotion is seen alone before the next: what is asserted
/// is gate-con's promotion order, and two promoted turns never race to the
/// gate. Each asker is made before the first ask, a person holding at most
/// `PERSON_SHARE` asks.
#[tokio::test]
async fn turns_past_the_in_flight_bound_wait_in_arrival_order() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), Some(2)).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "warm").await.unwrap();
    gate.seen.started.lock().unwrap().clear();
    gate.seen.max.store(0, Ordering::SeqCst);

    let started = |n: usize| {
        let seen = gate.seen.clone();
        async move {
            let until = tokio::time::Instant::now() + SOON;
            loop {
                let now = seen.started.lock().unwrap().clone();
                if now.len() >= n {
                    return now;
                }
                assert!(
                    tokio::time::Instant::now() < until,
                    "the gate saw {now:?}, waiting for {n}"
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        }
    };

    let mut askers = Vec::new();
    for _ in 0..8 {
        askers.push(operator(lab.listener.store(), &id).await);
    }
    let texts: Vec<String> = (0..8).map(|i| format!("wait:{i}")).collect();
    let mut closes = Vec::new();
    for (i, (asker, text)) in askers.iter().zip(&texts).enumerate() {
        let admission = lab
            .listener
            .admit_ask(&asker.person_id)
            .expect("admitted, under every bound");
        let enqueued = lab
            .listener
            .ask_as_person(
                admission,
                asker,
                &id,
                Act::Turn(TurnText::new(text.clone())),
            )
            .await
            .expect("enqueued");
        closes.push(tokio::spawn(enqueued.close()));
        // The first two go straight to the gate: each is seen there before
        // the next is asked, so their two exchanges never race either.
        if i < 2 {
            started(i + 1).await;
        }
    }
    assert_eq!(*started(2).await, texts[..2], "the first two, in order");

    for n in 3..=8 {
        gate.seen.answers.add_permits(1);
        let seen = started(n).await;
        assert_eq!(
            seen,
            texts[..n],
            "the turn promoted when a slot freed is the earliest waiting"
        );
    }
    gate.seen.answers.add_permits(2);
    // One deadline over every close: a reply that stalls fails the test
    // rather than holding the suite.
    let until = tokio::time::Instant::now() + SOON;
    for (i, (close, text)) in closes.into_iter().zip(&texts).enumerate() {
        let close = tokio::time::timeout_at(until, close)
            .await
            .unwrap_or_else(|_| {
                panic!("turn {i} did not close within {SOON:?} of the last permits")
            })
            .unwrap()
            .unwrap();
        assert_eq!(close.text.as_deref(), Some(text.as_str()));
    }
    assert_eq!(gate.seen.max.load(Ordering::SeqCst), 2, "the bound held");
    con.stop().await;
}

/// **Shutdown lets a turn in flight finish, then closes the link.**
#[tokio::test]
async fn shutdown_lets_a_turn_in_flight_finish() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "answer").await.unwrap();

    let listener = lab.listener.clone();
    let asked = id.clone();
    let pending = tokio::spawn(async move { turn(&listener, &asked, "hold:600").await });
    let until = tokio::time::Instant::now() + SOON;
    while gate.now() == 0 {
        assert!(tokio::time::Instant::now() < until);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let _ = con.stop.send(true);
    let close = pending.await.unwrap().unwrap();
    assert_eq!(close.text.as_deref(), Some("hold:600"));
    tokio::time::timeout(SOON, con.task)
        .await
        .expect("gate-con returns after the grace")
        .unwrap()
        .unwrap();
    assert_eq!(gate.seen.abandoned.load(Ordering::SeqCst), 0);
    lab.wait_for(&id, "gate down", |a| !a.gate.connected).await;
}

/// **A turn abandoned at gate-con's shutdown has an unknown outcome**: a
/// turn held past the grace is aborted when gate-con stops, and its caller
/// is answered `Unanswered`, never `NotConnected`, since its request
/// crossed to the gate and the agent runs it to its end.
#[tokio::test]
async fn a_turn_abandoned_at_shutdown_is_answered_as_unknown() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "answer").await.unwrap();

    let listener = lab.listener.clone();
    let asked = id.clone();
    let held = format!(
        "hold:{}",
        (gate_con::SHUTDOWN_GRACE + Duration::from_secs(5)).as_millis()
    );
    let pending = tokio::spawn(async move { turn(&listener, &asked, &held).await });
    let until = tokio::time::Instant::now() + SOON;
    while gate.now() == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the turn reached the gate"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let _ = con.stop.send(true);
    let answered = tokio::time::timeout(SOON * 2, pending)
        .await
        .expect("the caller is answered after the grace")
        .unwrap();
    assert!(
        matches!(answered, Err(TurnError::Unanswered)),
        "{answered:?}"
    );
    tokio::time::timeout(SOON, con.task)
        .await
        .expect("gate-con returns after the grace")
        .unwrap()
        .unwrap();
}

/// **An ask still waiting at shutdown is answered `not_started`**: one
/// turn in flight fills the bound and one waits behind it; gate-con stops,
/// the waiting caller is told its turn never reached the gate, and the
/// turn in flight finishes within the grace with its close.
#[tokio::test]
async fn a_turn_still_waiting_at_shutdown_is_answered_not_started() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), Some(1)).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "answer").await.unwrap();

    let person = operator(lab.listener.store(), &id).await;
    let waits = person.person_id.clone();
    let listener = lab.listener.clone();
    let asked = id.clone();
    let running = tokio::spawn(async move { turn(&listener, &asked, "hold:4000").await });
    let until = tokio::time::Instant::now() + SOON;
    while gate.now() == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "the turn reached the gate"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let listener = lab.listener.clone();
    let asked = id.clone();
    let queued = tokio::spawn(async move { turn_by(&listener, &person, &asked, "never").await });
    sent(&lab.listener, &waits, &id, Plane::Gate).await;
    // It waits at gate-con once a later turn is answered: gate-con takes its
    // frames in their order, and answers one past the gate's bound as it takes
    // it.
    let too_long = "x".repeat(LINE_BOUND);
    let later = turn(&lab.listener, &id, &too_long).await;
    assert_eq!(fault_kind(later), "line_too_long");
    let _ = con.stop.send(true);

    match queued.await.unwrap() {
        Err(TurnError::Gate(fault)) => assert_eq!(fault.kind, gate_con::NOT_STARTED),
        other => panic!("expected not_started, got {other:?}"),
    }
    let close = running.await.unwrap().unwrap();
    assert_eq!(close.text.as_deref(), Some("hold:4000"));
    assert!(
        !gate
            .seen
            .started
            .lock()
            .unwrap()
            .contains(&"never".to_owned()),
        "the waiting turn never reached the gate"
    );
    tokio::time::timeout(SOON, con.task)
        .await
        .expect("gate-con returns after the grace")
        .unwrap()
        .unwrap();
}

/// **The console's own authority and the tests' stand-in are one to the
/// client**: the same client that every test here dials the stand-in with takes
/// a server certified by the real authority, and that server takes the client
/// certificate the real authority mints. A certificate the console makes that
/// a connector would refuse is seen here, though the stand-in still passes.
///
/// Perturbation (measured 2026-12-29): have `Authority` make the admin plane's
/// certificate for server authentication. The authority's own check tries the
/// gate plane's alone and passes, and this fails on the admin plane.
#[tokio::test]
async fn the_consoles_own_certificates_are_taken_by_the_same_client() {
    let dir = crate::test_dir::tempdir().unwrap();
    let real = Authority::init(&dir.path().join("authority"), "weaver-web", &[]).unwrap();
    for plane in [Plane::Gate, Plane::Admin] {
        let mut server = FakeServer::start().await;
        server.tls = real.server_tls().unwrap();
        let credential = real.mint_client("karl", plane).unwrap();
        let mut link = server.link(plane);
        link.server_certificate = real.certificate_pem().to_owned();
        link.certificate = credential.certificate_pem;
        link.key = credential.key_pem;
        let link = Link::new(link).unwrap();
        let dialed = link.connect(FromClient::Hello {
            agent: "karl".into(),
            plane,
            tail: None,
            ceiling: None,
            door: None,
            no_transfer: None,
            uid: None,
            capabilities: None,
        });
        let (dialed, (hello, _reader, _write)) =
            tokio::time::timeout(SOON, async { tokio::join!(dialed, server.admit_hello(15)) })
                .await
                .expect("the client and the server meet within the bound");
        assert!(matches!(dialed, Connect::Admitted(_)), "{plane:?}");
        assert!(matches!(hello, FromClient::Hello { plane: p, .. } if p == plane));
    }
}

/// **The heartbeat keeps an idle link admitted past the server's silence
/// bound.** With a four-second bound the cadence is one second; gate-con
/// stays on one admission through six idle seconds and still relays.
#[tokio::test]
async fn heartbeats_keep_an_idle_link_up() {
    let Some(lab) = Lab::open_with(Duration::from_secs(4)).await else {
        return;
    };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;
    tokio::time::sleep(Duration::from_secs(6)).await;
    let status = con.status();
    assert!(status.admitted, "{status:?}");
    assert_eq!(status.admissions, 1, "one admission throughout: {status:?}");
    // Its hello said the uid it runs as, which the agent's first route
    // names (Spec 6.6, 8).
    let own = unsafe { libc::geteuid() };
    assert_eq!(lab.listener.gate_uid(&id), Some(Some(own)));
    let close = turn(&lab.listener, &id, "still up").await.unwrap();
    assert_eq!(close.text.as_deref(), Some("still up"));
    con.stop().await;
}

/// **A config re-installed at its path is picked up at the next retry at
/// the cap, with no restart.** The credential is revoked and gate-con
/// retries at the cap; the agent is rotated and its new config, with the
/// gate socket added as an install would, is written over the file; the
/// next capped attempt reads it and is admitted.
#[tokio::test]
async fn a_reinstalled_config_is_picked_up_at_the_next_capped_retry() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;

    let row = lab.agent(&id).await;
    lab.store
        .revoke_credential(&row, Plane::Gate, Some("lab"))
        .await
        .unwrap();
    con.wait("refused not_live", |s| {
        s.last_refusal == Some(Refusal::NotLive)
    })
    .await;

    let rotated = crate::test_dir::tempdir().unwrap();
    let answer = super::verbs::rotate(
        &lab.store,
        &lab_config(&lab),
        &lab.authority,
        id.as_str(),
        rotated.path(),
        Some("lab"),
    )
    .await;
    assert!(answer.ok, "{}", answer.value);
    let fresh = PathBuf::from(answer.value["configs"][0].as_str().unwrap());
    let content = format!(
        "{}key_file = {}\ngate_socket = {}\n",
        std::fs::read_to_string(&fresh).unwrap(),
        toml::Value::String(answer.value["keys"][0].as_str().unwrap().to_owned()),
        toml::Value::String(gate.path.display().to_string())
    );
    let staged = path.with_extension("installing");
    write_mode(&staged, &content, 0o600);
    std::fs::rename(&staged, &path).unwrap();

    con.wait("admitted on the re-installed credential", |s| {
        s.admitted && s.admissions >= 2
    })
    .await;
    let close = first_turn(&lab, &id, "on the new credential")
        .await
        .unwrap();
    assert_eq!(close.text.as_deref(), Some("on the new credential"));
    con.stop().await;
}

/// **A config for another agent re-installed at the path is refused**:
/// only the link's members change at a re-install, and the agent is told
/// by its row's identity. gate-con's credential is revoked and it retries
/// at the cap; another box's agent of the same name, then another name,
/// has its gate config written over the file; the capped retries read
/// each, refuse it, and keep dialing with the credential in hand, so
/// neither other row is ever connected through a gate-con bound to this
/// one's socket.
#[tokio::test]
async fn a_reinstalled_config_for_another_agent_is_refused() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), None).await;
    let twin_out = crate::test_dir::tempdir().unwrap();
    let (twin, twin_path) = installed(&lab, "karl", &gate.path, twin_out.path(), None).await;
    let other_out = crate::test_dir::tempdir().unwrap();
    let (other, other_path) = installed(&lab, "kevin", &gate.path, other_out.path(), None).await;
    let mut con = Running::from_file(&path, FAST);
    con.wait("admitted", |s| s.admitted).await;

    let row = lab.agent(&id).await;
    lab.store
        .revoke_credential(&row, Plane::Gate, Some("lab"))
        .await
        .unwrap();
    con.wait("refused not_live", |s| {
        s.last_refusal == Some(Refusal::NotLive)
    })
    .await;
    for (foreign, foreign_path) in [(&twin, &twin_path), (&other, &other_path)] {
        let staged = path.with_extension("installing");
        write_mode(
            &staged,
            &std::fs::read_to_string(foreign_path).unwrap(),
            0o600,
        );
        std::fs::rename(&staged, &path).unwrap();
        let attempts = con.status().attempts;
        con.wait("three capped retries", |s| s.attempts >= attempts + 3)
            .await;
        let status = con.status();
        assert!(!status.admitted, "{status:?}");
        assert_eq!(status.last_refusal, Some(Refusal::NotLive), "{status:?}");
        assert_eq!(status.admissions, 1, "{status:?}");
        assert!(!lab.agent(foreign).await.gate.connected);
    }
    con.stop().await;
}

/// **An ask past the waiting bound is answered `busy` at once**, gate-con's
/// own back-pressure: one turn in flight and two waiting, so of five held
/// asks three answer and two are refused `busy` without reaching the gate.
/// Each ask is enqueued only once the one before it is, as in
/// `turns_past_the_in_flight_bound_wait_in_arrival_order`: `ask_as_person`
/// returns after its frame is in the connection's channel, so the link
/// carries the five in ask order by construction, and no delay has to
/// outlast an ask's database work. The fake gate answers a `wait:` exchange
/// only when the test frees one, so no turn ends and no slot frees before
/// two asks have been answered at the bound. Each asker is made before the
/// first ask.
#[tokio::test]
async fn asks_past_the_waiting_bound_are_answered_busy() {
    let Some(lab) = Lab::open().await else { return };
    let gate = FakeGate::start();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, "karl", &gate.path, out.path(), Some(1)).await;
    let mut cfg = GateConConfig::load_by(&path, &crate::link::client::Trust::invoking()).unwrap();
    cfg.waiting_bound = 2;
    let mut con = Running::start(
        cfg,
        Some(crate::link::client::Source {
            path: path.to_owned(),
            trust: crate::link::client::Trust::invoking(),
        }),
        FAST,
    );
    con.wait("admitted", |s| s.admitted).await;
    first_turn(&lab, &id, "warm").await.unwrap();
    gate.seen.started.lock().unwrap().clear();

    let mut askers = Vec::new();
    for _ in 0..5 {
        askers.push(operator(lab.listener.store(), &id).await);
    }
    let mut closes = Vec::new();
    for (i, asker) in askers.iter().enumerate() {
        let admission = lab
            .listener
            .admit_ask(&asker.person_id)
            .expect("admitted, under every bound");
        let enqueued = lab
            .listener
            .ask_as_person(
                admission,
                asker,
                &id,
                Act::Turn(TurnText::new(format!("wait:{i}"))),
            )
            .await
            .expect("enqueued");
        closes.push(tokio::spawn(enqueued.close()));
    }
    // No slot frees until two asks have met the bound and been answered:
    // the gate holds every `wait:` exchange, so the one in flight and the
    // two waiting cannot end first.
    let met = tokio::time::Instant::now() + SOON;
    while closes.iter().filter(|c| c.is_finished()).count() < 2 {
        assert!(
            tokio::time::Instant::now() < met,
            "two asks answered at the bound, the gate seeing {:?}",
            gate.seen.started.lock().unwrap()
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    gate.seen.answers.add_permits(3);
    // One deadline over every close: a reply that stalls fails the test
    // rather than holding the suite.
    let until = tokio::time::Instant::now() + SOON;
    let mut kinds = Vec::new();
    for (i, close) in closes.into_iter().enumerate() {
        let closed = tokio::time::timeout_at(until, close)
            .await
            .unwrap_or_else(|_| panic!("ask {i} did not close within {SOON:?}"))
            .unwrap();
        kinds.push(match closed {
            Ok(_) => "answered".to_owned(),
            Err(TurnError::Gate(f)) => f.kind,
            Err(e) => panic!("{e}"),
        });
    }
    assert_eq!(
        kinds,
        ["answered", "answered", "answered", "busy", "busy"],
        "one in flight, two waiting, the rest busy"
    );
    assert_eq!(
        *gate.seen.started.lock().unwrap(),
        ["wait:0", "wait:1", "wait:2"],
        "the three admitted reached the gate in ask order"
    );
    con.stop().await;
}
