//! admin-con against a fake trace relay serving a temporary trace file
//! (`fake_relay`) and the real listener, with the fake weaver-admin service
//! (`fake_service`) behind admin-con's real client of it where a verb must
//! run, and against a fake server where the real one cannot be made to ask
//! outside the ceiling. No agent is reached and no verb is invoked for
//! real.

use super::admin_con::{self, AdminConConfig, Invoker, NoVerbs};
use super::admin_service::{LogEvent, Purpose, word};
use super::entries::Entries;
use super::fake_relay::FakeRelay;
use super::frames::{Plane, Principal, VerbFault, VerbOutcome};
use super::listener::{Asker, Listener, VerbError};
use super::relay::Dial;
use super::tests::{Lab, SILENCE, SOON, lab_config, operator, saved_install, sent};
use crate::store::AgentId;
use crate::traceview::TraceEvent;
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::task::JoinHandle;
use weaver_connectors::link::admin_con_rig::*;

/// Long enough for anything admin-con would wrongly send to have arrived.
const SETTLE: Duration = Duration::from_millis(400);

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

pub(super) fn window(lab: &Lab, id: &AgentId) -> Vec<TraceEvent> {
    lab.listener
        .windows()
        .snapshot(id.as_str())
        .unwrap_or_default()
}

/// **The window holds just the records `expected`**, waited for: a lifecycle
/// event enters it after its landing on the row, so one that reads the row first
/// may be there before it.
pub(super) async fn window_holds(lab: &Lab, id: &AgentId, expected: &[u64]) {
    let until = tokio::time::Instant::now() + SOON;
    while ns(&window(lab, id)) != expected && tokio::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(ns(&window(lab, id)), expected);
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
    // The tests' driving asks are a person's, holding `operator` on
    // the agent: the server asks `show` only (Spec 2.13).
    let asker = operator(listener.store(), id).await;
    verb_by(listener, &asker, id, verb).await
}

/// [`verb`] by a person made before it, for a test that times the ask.
pub(super) async fn verb_by(
    listener: &Listener,
    asker: &Asker,
    id: &AgentId,
    verb: &str,
) -> Result<VerbOutcome, VerbError> {
    tokio::time::timeout(
        Duration::from_secs(20),
        listener.verb_for_person(asker, id, verb),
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
    window_holds(&lab, &id, &[26, 27, 28, 29, 30, 31]).await;
    let second = window(&lab, &id);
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
    let until = tokio::time::Instant::now() + SOON;
    while invoker.ran().len() < 2 {
        assert!(tokio::time::Instant::now() < until, "the verb never ran");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    invoker.set_state("unloaded");
    let fast = verb(&lab.listener, &id, "show").await;
    slow.await.unwrap().unwrap();
    fast.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let row = lab.agent(&id).await;
    assert_eq!(row.load_state.as_deref(), Some("unloaded"), "{row:?}");
    con.stop().await;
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

/// **An admin-con that has no answer to `grants` is not connected**, and no
/// ceiling is written for its agent: each ask ends at the hello's bound, and no
/// hello is said. The first one that is answered brings the link up with the
/// ceiling it named.
///
/// Perturbation: end no ask at its bound, and the link never comes up.
#[tokio::test]
async fn a_grants_ask_that_never_answers_says_no_hello() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Hung {
        asked: AtomicUsize,
        silent: usize,
    }
    impl Invoker for Hung {
        async fn grants(&self) -> anyhow::Result<Vec<String>> {
            if self.asked.fetch_add(1, Ordering::SeqCst) < self.silent {
                std::future::pending::<()>().await;
            }
            Ok(vec!["load".to_owned()])
        }
        async fn run(&self, _: &str, _: &str, _: &Principal) -> Result<VerbOutcome, VerbFault> {
            unreachable!("nobody asks for a load, and no `show` is granted")
        }
    }
    let Some(lab) = Lab::open().await else { return };
    let trace = Trace::new();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &trace.socket, out.path(), None).await;
    let mut cfg = config(&path);
    cfg.grants_bound = Duration::from_millis(300);
    let hung = Hung {
        asked: AtomicUsize::new(0),
        silent: 3,
    };
    let mut con = Running::start(cfg, Arc::new(hung));
    let status = con.wait("a second ask", |s| s.attempts >= 2).await;
    assert_eq!(status.admissions, 0, "{status:?}");
    let end = status.last_end.unwrap();
    assert!(end.contains("passed its 300ms bound"), "{end}");
    assert_eq!(lab.agent(&id).await.ceiling, None);
    con.wait("admitted", |s| s.admitted).await;
    assert_eq!(lab.agent(&id).await.ceiling, Some(vec!["load".to_owned()]));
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
    let until = started + Duration::from_secs(120);
    while lab.listener.acknowledged(&id).map(|p| p.offset) != Some(trace.len()) {
        assert!(
            tokio::time::Instant::now() < until,
            "never acknowledged through the end: {:?}",
            con.status()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Read once the replay is through: the hello follows the opening's read
    // of the whole file, which no short wait of the test's covers.
    con.wait("admitted", |s| s.admitted).await;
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

    let person = operator(lab.listener.store(), &id).await;
    let waits = person.person_id.clone();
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
    let queued = tokio::spawn(async move { verb_by(&listener, &person, &asked, "show").await });
    sent(&lab.listener, &waits, &id, Plane::Admin).await;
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

    let person = operator(lab.listener.store(), &id).await;
    let waits = person.person_id.clone();
    trace.relay.hold(true);
    let listener = lab.listener.clone();
    let asked = id.clone();
    let pending = tokio::spawn(async move { verb_by(&listener, &person, &asked, "show").await });
    sent(&lab.listener, &waits, &id, Plane::Admin).await;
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
    // The load had started when its ask was answered, so it has ended this
    // long after.
    let load_over = tokio::time::Instant::now() + Duration::from_secs(7);
    trace.relay.start();
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert_eq!(
        lab.agent(&id).await.trace_door,
        Some(false),
        "the opening was taken while the load ran"
    );
    tokio::time::sleep_until(load_over).await;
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
    window_holds(&lab, &id, &[1, 2]).await;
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
    window_holds(&lab, &id, &[1, 2, 3, 4]).await;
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
/// the door reported closed within one bound of the start, not two. **The
/// server's own time to admit the connector is left out**, as the bound
/// leaves it out: a suite whose database stood still for two seconds there
/// failed this test once (2026-12-30).
///
/// Perturbation (measured 2026-12-30): give the opening a bound of 4 s, and
/// it reads for 3 s and verifies for 1 s.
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
    let (started, began) = (tokio::time::Instant::now(), chrono::Utc::now());
    let mut con = Running::start(cfg, Arc::new(NoVerbs));
    while trace.relay.counts.connections.load(Ordering::SeqCst) == dialed {
        assert!(started.elapsed() < SOON, "the opening never dialed");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    trace
        .relay
        .counts
        .header_delay_ms
        .store(10_000, Ordering::SeqCst);
    con.wait("admitted again", |s| s.admitted).await;
    // Read after it happened, by what the scheduler takes to wake this task:
    // on a slow machine `verified` comes out shorter and never longer. The
    // fault it is for lies 800 ms past the bound below.
    let admitted = chrono::Utc::now();
    let row = lab
        .wait_for(&id, "the door reported closed", |a| {
            a.admin.connected && a.trace_door == Some(false)
        })
        .await;
    // The hello's arrival at the server, before its admission is written.
    let read = row.admin.link_at.expect("a connected plane has a time") - began;
    let verified = row.trace_door_at.expect("the door's word has a time") - admitted;
    assert!(
        read + verified < chrono::TimeDelta::milliseconds(3200),
        "the opening read for {read} and verified for {verified}: {row:?}"
    );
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
    let dials = trace.relay.counts.connections.load(Ordering::SeqCst);
    let mut con = Running::start(cfg, invoker.clone());
    con.wait("admitted again", |s| s.admitted).await;
    // A record written now reaches the window live only once an opening has
    // caught up at the server's position.
    trace.append(9_999_999, "turn");
    wait_window(&lab, &id, "the record after the restart", |e| {
        ns(e).contains(&9_999_999)
    })
    .await;
    // The first attempt is two dials, the read and the verification; a
    // failed one dials again.
    assert_eq!(
        trace.relay.counts.connections.load(Ordering::SeqCst) - dials,
        2,
        "the door did not open on the first attempt"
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
    let con = Running::start(cfg, invoker.clone());
    // A record written now lies past the server's position, so it reaches
    // the window only once an opening has caught up there.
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
    log_open(&trace.service).await;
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
    log_open(&trace.service).await;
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
    log_open(&trace.service).await;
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
    log_open(&trace.service).await;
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
    let authority = super::fake_server::FakeAuthority::new("weaver-web");
    let credential = authority.mint_client("karl", Plane::Admin);
    let key_file = dir.path().join("admin-con.key");
    weaver_connectors::link::gate_con_rig::write_mode(&key_file, &credential.key_pem, 0o640);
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
        AdminConConfig::load_by(&path, &crate::link::client::Trust::invoking())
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
pub(super) async fn log_open(service: &super::fake_service::FakeService) {
    let until = tokio::time::Instant::now() + SOON;
    while !service.with(|s| s.opened.contains(&Purpose::Log)) {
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
