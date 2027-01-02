//! **admin-con against this server** (Spec 7.2, 7.4, 8.2): the real listener,
//! the real admin-con and a fake service. What the two hold of a trace is in
//! `on_the_feed_tests` and `catch_tests`; here stand the config admin-con
//! starts on, the log it reads, its entries' window and the lines it carries.
//! No agent is reached.

use super::admin_con::{self, AdminConConfig, Invoker};
use super::admin_service::{LogEvent, Purpose};
use super::feed_agent_tests::Agent;
use super::frames::{Plane, Principal, VerbFault, VerbOutcome};
use super::listener::{Asker, Listener, VerbError};
use super::tests::{Lab, SILENCE, SOON, lab_config, operator, saved_install};
use crate::store::AgentId;
use crate::traceview::TraceEvent;
use chrono::{DateTime, Utc};
use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use weaver_connectors::link::admin_con_rig::*;

/// An agent registered by the verbs, and its admin config as `register`
/// wrote it with `admin_socket` added.
pub(super) async fn installed(lab: &Lab, socket: &Path, out: &Path) -> (AgentId, PathBuf) {
    installed_as(lab, "karl", socket, out).await
}

async fn installed_as(lab: &Lab, name: &str, socket: &Path, out: &Path) -> (AgentId, PathBuf) {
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
    let extra = format!(
        "key_file = {}\nadmin_socket = {}\n",
        toml::Value::String(answer.value["keys"][1].as_str().unwrap().to_owned()),
        toml::Value::String(socket.display().to_string())
    );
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
            Ok(listener) => {
                let under = super::tests::catching(lab._dir.path());
                listener.catch_into(under).await.unwrap();
                break listener;
            }
            Err(_) if tokio::time::Instant::now() < until => {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            Err(e) => panic!("the listener restarts on its address: {e:#}"),
        }
    };
}

/// A `show` the server asked of its own: its first record's date, and the
/// outcome naming it and that record's date, the answer's, if one has
/// landed.
#[derive(Debug, sqlx::FromRow)]
pub(super) struct Shown {
    pub(super) at: DateTime<Utc>,
    pub(super) outcome: Option<String>,
    pub(super) answered: Option<DateTime<Utc>>,
}

/// The server's own `show` asks the audit holds on `id`, oldest first.
pub(super) async fn server_shows(lab: &Lab, id: &AgentId) -> Vec<Shown> {
    sqlx::query_as::<_, Shown>(
        "SELECT f.at, o.outcome, o.at AS answered FROM audit f LEFT JOIN audit o \
         ON o.answers = f.audit_id WHERE f.target_id = $1 AND f.action = 'show' \
         AND f.principal = 'server' AND f.answers IS NULL AND f.refusal IS NULL \
         ORDER BY f.at, f.audit_id",
    )
    .bind(id.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap()
}

/// Wait until the audit holds `n` of the server's `show` asks, each
/// answered.
pub(super) async fn wait_shows(lab: &Lab, id: &AgentId, n: usize) -> Vec<Shown> {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let shows = server_shows(lab, id).await;
        if shows.len() == n && shows.iter().all(|s| s.outcome.is_some()) {
            return shows;
        }
        assert!(
            shows.len() <= n,
            "more than {n} of the server's shows: {shows:?}"
        );
        assert!(
            tokio::time::Instant::now() < until,
            "never {n} answered shows of the server's: {shows:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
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
        fn speaks_feed(&self) -> bool {
            true
        }
    }
    let Some(lab) = Lab::open().await else { return };
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, Path::new("/nowhere"), out.path()).await;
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
    let Some(mut a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    let nowhere = Path::new("/nowhere");
    let twin_out = crate::test_dir::tempdir().unwrap();
    let (twin, twin_path) = installed_as(&a.lab, "karl", nowhere, twin_out.path()).await;
    let other_out = crate::test_dir::tempdir().unwrap();
    let (other, other_path) = installed_as(&a.lab, "kevin", nowhere, other_out.path()).await;
    a.feed.event(1, "turn");
    window_holds(&a.lab, &a.id, &[1]).await;

    let row = a.lab.agent(&a.id).await;
    a.lab
        .store
        .revoke_credential(&row, Plane::Admin, Some("lab"))
        .await
        .unwrap();
    a.con
        .wait("refused not_live", |s| {
            s.last_refusal == Some(super::frames::Refusal::NotLive)
        })
        .await;
    a.feed.event(2, "load");
    for (foreign, foreign_path) in [(&twin, &twin_path), (&other, &other_path)] {
        let staged = a.path.with_extension("installing");
        std::fs::write(&staged, std::fs::read_to_string(foreign_path).unwrap()).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::rename(&staged, &a.path).unwrap();
        let attempts = a.con.status().attempts;
        a.con
            .wait("three capped retries", |s| s.attempts >= attempts + 3)
            .await;
        let status = a.con.status();
        assert!(!status.admitted, "{status:?}");
        assert_eq!(status.admissions, 1, "{status:?}");
        assert!(!a.lab.agent(foreign).await.admin.connected);
        assert!(
            window(&a.lab, foreign).is_empty(),
            "this trace filed under another row"
        );
        assert_eq!(a.lab.agent(foreign).await.load_state, None);
    }
    a.con.stop().await;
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
    let Some(a) = Agent::standing(&["show"], "idle").await else {
        return;
    };
    log_open(&a.feed.service.fake).await;
    let mut line = serde_json::to_vec(&json!({"refused": super::admin_service::Refused::new(
        "Log-Unread",
        "a word outside the contract"
    )}))
    .unwrap();
    line.push(b'\n');
    a.feed.service.fake.log_raw(&line);
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    let failed = loop {
        let found = a.lab.store.alerts_on(&a.id, 10).await.unwrap();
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
    while a
        .feed
        .service
        .fake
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
    a.feed.service.fake.log(&LogEvent::Line {
        line: json!({"wall_ms": 1, "command": "weaver-admin unload karl", "uid": 1001,
            "verb": "unload", "agent": "karl",
            "outcome": json!({"kind": "save_point_not_taken", "missed": "finished"}).to_string()}),
        through_service: false,
    });
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let found = a.lab.store.alerts_on(&a.id, 10).await.unwrap();
        if found.iter().any(|a| a.kind == "save_point_missed") {
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the line after it never landed: {found:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    a.con.stop().await;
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
    let silence = Duration::from_secs(4);
    let Some(a) = Agent::shaped(silence, &["show"], "idle", |_| {}).await else {
        return;
    };
    log_open(&a.feed.service.fake).await;
    a.lab.listener.drop_entry_acks(crate::link::entries::WINDOW);
    let lines = crate::link::entries::WINDOW as i64 + 8;
    for n in 0..lines {
        a.feed.service.fake.log(&LogEvent::Line {
            line: json!({"wall_ms": n, "uid": 1001, "verb": "show", "agent": "karl",
                "outcome": json!({"kind": "state", "state": "idle"}).to_string()}),
            through_service: true,
        });
    }
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let taken: Option<i64> =
            sqlx::query_scalar("SELECT max(last_seq) FROM entry_run WHERE agent_id = $1")
                .bind(a.id.as_str())
                .fetch_one(&a.lab.store.pool)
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
    a.con.stop().await;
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
    let silence = Duration::from_secs(4);
    let Some(a) = Agent::shaped(silence, &["show"], "idle", |_| {}).await else {
        return;
    };
    log_open(&a.feed.service.fake).await;
    let window = crate::link::entries::WINDOW;
    a.lab.listener.drop_entry_acks(window);
    let service = &a.feed.service.fake;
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
                    .bind(a.id.as_str())
                    .fetch_one(&a.lab.store.pool)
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
    a.con.stop().await;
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
/// `trace_socket` or `admin_log`, is refused naming it.
///
/// Perturbation (measured 2026-11-27): drop the refusal of a retired member,
/// and the old config loads.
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
}

/// The eight verbs and the two lines of a loop.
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
/// listener, admin-con and its service** (Spec 7.4): admin-con's
/// hello declares the ten lines and states `loop`; before any install the read answers none; the install lays the
/// bytes as saved, the service answering `loop_installed`; the read answers
/// those bytes and their digest; each reached the service for the person.
///
/// Perturbation (measured 2026-12-01): state no `loop` in admin-con's
/// hello, and the install is refused outside the ceiling.
#[tokio::test]
async fn a_loop_goes_in_and_reads_back_through_admin_con() {
    use super::listener::LoopBack;
    let Some(a) = Agent::standing(&LOOP_TEN, "idle").await else {
        return;
    };
    let row = a
        .lab
        .wait_for(&a.id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(
        sorted(row.ceiling.expect("the ceiling is on the row")),
        sorted(LOOP_TEN.map(String::from).to_vec())
    );
    assert_eq!(a.lab.listener.takes_loops(&a.id), Some(true));
    let person = operator(&a.lab.store, &a.id).await;
    let read = tokio::time::timeout(SOON, a.lab.listener.read_loop_for_person(&person, &a.id))
        .await
        .expect("the read was answered in time");
    assert!(matches!(read, Ok(LoopBack::None)), "{read:?}");
    let bytes = b"loop = compose()\n".to_vec();
    let sha = super::admin_service::sha256_hex(&bytes);
    let install = saved_install(&a.lab.store, &a.id, &person.person_id, &bytes).await;
    let done = tokio::time::timeout(
        SOON,
        a.lab
            .listener
            .install_loop_for_person(&person, &a.id, install),
    )
    .await
    .expect("the install was answered in time")
    .unwrap();
    assert_eq!(done.exit_code, Some(0), "{done:?}");
    assert_eq!(done.answer.as_ref().unwrap()["sha256"], sha);
    assert_eq!(
        a.feed.service.fake.with(|s| s.installs.clone()),
        vec![bytes.clone()]
    );
    match tokio::time::timeout(SOON, a.lab.listener.read_loop_for_person(&person, &a.id))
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
    let ran: Vec<(String, Principal)> = a.feed.service.fake.with(|s| s.ran.clone());
    let loops: Vec<&str> = ran
        .iter()
        .filter(|(_, p)| *p == mine)
        .map(|(v, _)| v.as_str())
        .collect();
    assert_eq!(loops, ["read-loop", "install-loop", "read-loop"]);
    a.con.stop().await;
}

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
    let Some(a) = Agent::standing(&GATE_TWELVE, "idle").await else {
        return;
    };
    gate_none(&a.lab, &a.id).await;
    let row = a
        .lab
        .wait_for(&a.id, "the admission's show", |a| {
            a.state_source.as_deref() == Some("show")
        })
        .await;
    assert_eq!(
        sorted(row.ceiling.expect("the ceiling is on the row")),
        sorted(GATE_TWELVE.map(String::from).to_vec())
    );
    assert_eq!(a.lab.listener.takes_gates(&a.id), Some(true));
    let person = operator(&a.lab.store, &a.id).await;
    let cfg = lab_config(&a.lab);
    let console = Console {
        listener: &a.lab.listener,
        store: &a.lab.store,
        authority: &a.lab.authority,
        cfg: &cfg,
    };
    let done = tokio::time::timeout(
        SOON,
        console.install_loop(
            &person,
            &a.id,
            saved_install(
                &a.lab.store,
                &a.id,
                &person.person_id,
                b"loop = compose()\n",
            )
            .await,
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
    let row = a.lab.agent(&a.id).await;
    assert_eq!(row.gate.state, CredentialState::Live);
    assert_eq!(row.gate.fingerprint.as_deref(), Some(fingerprint.as_str()));

    // The box's config: the console's answer adopted, its socket appended.
    let laid = a
        .feed
        .service
        .fake
        .with(|s| super::fake_service::gate_paths(s).2);
    let text = std::fs::read_to_string(&laid).unwrap();
    assert_eq!(
        super::admin_service::sha256_hex(text.as_bytes()),
        config_sha256
    );
    let table: toml::Table = text.parse().unwrap();
    assert_eq!(table["plane"].as_str(), Some("gate"));
    assert_eq!(table["agent_id"].as_str(), Some(a.id.as_str()));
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
    let adopts = a.feed.service.fake.with(|s| s.adopts.clone());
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
            &a.id,
            saved_install(
                &a.lab.store,
                &a.id,
                &person.person_id,
                b"loop = compose()\n",
            )
            .await,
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
    let ran: Vec<(String, Principal)> = a.feed.service.fake.with(|s| s.ran.clone());
    let asked: Vec<&str> = ran
        .iter()
        .filter(|(_, p)| *p == mine)
        .map(|(v, _)| v.as_str())
        .collect();
    assert_eq!(
        asked,
        ["install-loop", "gate-request", "gate-adopt", "install-loop"]
    );
    a.con.stop().await;
}
