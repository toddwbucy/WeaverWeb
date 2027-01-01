//! **The alerts' bounded writes are never sent once their deadline has
//! come** (Spec 2.14, 7.2; `crate::deadline`): the four sites of
//! `src/alerting.rs` the sweep of 2026-11-12 found awaiting a store write
//! under tokio's timeouts. Each test holds one write just before the
//! statement that commits it until the very deadline its site bounds it by
//! (`deadline::hold`), drives the site through the alerts' own worker or
//! drainer on a store of its own, takes the caller's report of the bound
//! passing, its operations-log line or its error line, and reads the store.
//!
//! Every perturbation is the same: bound the site's write with tokio's
//! `timeout_at` at the same deadline again. The held statement then goes
//! out at the deadline's wake, which polls the write before the bound reads
//! its deadline, and its effect lands while the caller reports it unmade.

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use tokio::time::Instant;

use crate::alerting::{Alerts, Failure, STORE_BOUND};
use crate::deadline::hold::{self, Point};
use crate::store::alerts::{AlertKind, Raise, TakenEntry};
use crate::store::read::tests::fresh_store;
use crate::store::{AgentId, Store};
use crate::test_log::global_capture;

/// The slack past a bound before a test gives up on what it waits for.
const SOON: Duration = Duration::from_secs(5);

/// A run as a connector draws one.
const RUN: &str = "0123456789abcdef";

/// An agent on the store, its fingerprints a fixture's alone.
async fn agent(store: &Store) -> AgentId {
    let (id, _) = store
        .register_agent(
            "box-a",
            "karl",
            Some("lab"),
            &"a".repeat(64),
            &"b".repeat(64),
            &"c".repeat(64),
        )
        .await
        .unwrap();
    id
}

fn raise(agent: &AgentId, kind: AlertKind, subject: &str) -> Raise {
    Raise {
        agent: agent.clone(),
        kind,
        subject: subject.into(),
        summary: format!("{subject} failed"),
        detail: String::new(),
        first: None,
        options: Vec::new(),
        run: None,
        source: "server",
        once: false,
    }
}

/// The held write has reached its hold: the drainer is inside the row's
/// work, past the look that claimed it.
async fn reached(held: &hold::Armed) {
    let until = Instant::now() + SOON;
    while !held.reached() {
        assert!(Instant::now() < until, "the write never reached its hold");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The operations log's first line, once written.
async fn first_line(log: &Path) -> serde_json::Value {
    let until = Instant::now() + STORE_BOUND + SOON;
    loop {
        if let Ok(text) = std::fs::read_to_string(log)
            && let Some(line) = text.lines().next()
        {
            return serde_json::from_str(line).expect("a JSON line");
        }
        assert!(Instant::now() < until, "the operations log stayed empty");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A connector's own failure, taken into the inbox: a row that raises a
/// `failed` alert when applied. Its identity.
async fn inbox_row(store: &Store, agent: &AgentId) -> i64 {
    let entry = json!({"kind": "probe", "message": "held"});
    assert!(
        store
            .take_entry(&TakenEntry {
                run: RUN,
                seq: 1,
                agent,
                plane: "admin",
                source: "admin-con",
                entry: &entry,
                quiet: None,
            })
            .await
            .unwrap()
    );
    sqlx::query_scalar("SELECT inbox_id FROM entry_inbox WHERE run_id = $1")
        .bind(RUN)
        .fetch_one(&store.pool)
        .await
        .unwrap()
}

/// The row's back-offs, `None` where the row is gone.
async fn attempts(store: &Store, inbox_id: i64) -> Option<i32> {
    sqlx::query_scalar("SELECT attempts FROM entry_inbox WHERE inbox_id = $1")
        .bind(inbox_id)
        .fetch_optional(&store.pool)
        .await
        .unwrap()
}

/// **An alert not raised by the worker's bound was never sent, and the
/// operations log and the store agree** (Spec 2.14, `alerting::raised`): a
/// failure is raised, its write held to the bound, and the worker logs the
/// raise as not made and appends the line naming no alert; the store holds
/// no alert.
///
/// Perturbation: bound the raise with tokio's `timeout_at`. The line names
/// no alert, and the store holds one.
#[tokio::test]
async fn an_alert_unraised_at_its_bound_was_never_sent_and_its_line_names_none() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    let dir = crate::test_dir::tempdir().unwrap();
    let log = dir.path().join("operations.log");
    let capture = global_capture();
    let from = capture.mark();
    let held = hold::arm(Point::Raise);
    let (alerts, tasks) = Alerts::start(store.clone(), Some(log.clone()));
    alerts.raise(Failure {
        raise: raise(&karl, AlertKind::Failed, "load"),
        plane: "admin",
        principal: "server".into(),
        outcome: "failed",
        reason: json!({}),
        once_granted: false,
    });
    let line = first_line(&log).await;
    assert_eq!(line["agent"], karl.as_str());
    assert!(line["alert"].is_null(), "the line names an alert: {line}");
    assert!(
        capture
            .logged(
                from,
                &[karl.as_str(), "an alert was not raised within"],
                STORE_BOUND + SOON
            )
            .await,
        "the worker never logged the raise as not made"
    );
    let raised = held
        .settled(
            || async { store.alerts_on(&karl, 10).await.unwrap() },
            |a| !a.is_empty(),
        )
        .await;
    assert!(
        raised.is_empty(),
        "the store holds an alert the operations log says was not raised: {raised:#?}"
    );
    assert!(
        !held.let_go(),
        "the raise's statement went out at the bound"
    );
    tasks.abort();
}

/// The store refuses its first `most` raises. A sequence keeps its count when
/// the statement is undone.
async fn refuses_first(store: &Store, most: u32) {
    let refuses = format!(
        "CREATE FUNCTION first_refused() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN IF nextval('raises') <= {most} THEN RAISE EXCEPTION 'refused'; \
         END IF; RETURN NEW; END $$"
    );
    for sql in [
        "CREATE SEQUENCE raises".to_owned(),
        refuses,
        "CREATE TRIGGER first_refused BEFORE INSERT ON alert \
         FOR EACH ROW EXECUTE FUNCTION first_refused()"
            .to_owned(),
    ] {
        let sql = sqlx::AssertSqlSafe(sql);
        sqlx::query(sql).execute(&store.pool).await.unwrap();
    }
}

fn failure(raise: Raise) -> Failure {
    Failure {
        raise,
        plane: "admin",
        principal: "server".into(),
        outcome: "failed",
        reason: json!({}),
        once_granted: false,
    }
}

/// **A raise that the store refuses is tried again** (Spec 2.14, #700): the
/// store refuses the first, whose line names no alert, and the alert stands after
/// the second try. A failure behind it is raised first and waits for nothing.
#[tokio::test]
async fn a_raise_that_the_store_refuses_is_tried_again() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    refuses_first(&store, 1).await;
    let dir = crate::test_dir::tempdir().unwrap();
    let log = dir.path().join("operations.log");
    let (alerts, tasks) = Alerts::start(store.clone(), Some(log.clone()));
    alerts.raise(failure(raise(&karl, AlertKind::Failed, "load")));
    alerts.raise(failure(raise(&karl, AlertKind::Failed, "unload")));
    let line = first_line(&log).await;
    assert!(line["act"] == "load" && line["alert"].is_null(), "{line}");
    // The one behind it is raised first, and then the refused one.
    let by = tokio::time::Instant::now() + Duration::from_secs(20);
    let stands = loop {
        let stands = store.alerts_on(&karl, 10).await.unwrap();
        if stands.len() == 2 {
            break stands;
        }
        assert!(tokio::time::Instant::now() < by, "{stands:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let at = |act: &str| stands.iter().find(|a| a.subject == act).unwrap().raised_at;
    assert!(at("unload") < at("load"), "{stands:#?}");
    tasks.abort();
}

/// **A failure waits for one raise that is tried again, and no more** (Spec
/// 2.14): two refused raises are due at once, and the first is refused slowly. A
/// failure that comes meanwhile is raised before the second is tried.
///
/// Perturbation: in `alerting::run`, try each raise that is due in one turn.
#[tokio::test]
async fn a_failure_waits_for_one_raise_that_is_tried_again() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    // The first two are refused. The third lands once both of them are due, and
    // the fourth, which tries the first again, is refused after a second.
    for sql in [
        "CREATE SEQUENCE raises",
        "CREATE FUNCTION slowly() RETURNS trigger LANGUAGE plpgsql AS \
         $$ DECLARE n bigint := nextval('raises'); BEGIN \
         IF n = 3 THEN PERFORM pg_sleep(1.5); END IF; \
         IF n = 4 THEN PERFORM pg_sleep(1); END IF; \
         IF n IN (1, 2, 4) THEN RAISE EXCEPTION 'refused'; END IF; \
         RETURN NEW; END $$",
        "CREATE TRIGGER slowly BEFORE INSERT ON alert FOR EACH ROW EXECUTE FUNCTION slowly()",
    ] {
        sqlx::query(sql).execute(&store.pool).await.unwrap();
    }
    let (alerts, tasks) = Alerts::start(store.clone(), None);
    for act in ["load", "unload", "stop"] {
        alerts.raise(failure(raise(&karl, AlertKind::Failed, act)));
    }
    let by = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let last: i64 = sqlx::query_scalar("SELECT last_value FROM raises")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        if last == 4 {
            break;
        }
        assert!(last < 4 && tokio::time::Instant::now() < by, "{last}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    alerts.raise(failure(raise(&karl, AlertKind::Failed, "save-point")));
    let stands = loop {
        let stands = store.alerts_on(&karl, 10).await.unwrap();
        if stands.len() == 4 {
            break stands;
        }
        assert!(tokio::time::Instant::now() < by, "{stands:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let at = |act: &str| stands.iter().find(|a| a.subject == act).unwrap().raised_at;
    assert!(at("save-point") < at("unload"), "{stands:#?}");
    assert!(at("unload") < at("load"), "{stands:#?}");
    tasks.abort();
}

/// **The stop tries a refused raise once more, and a loss that is over is not
/// raised** (Spec 2.14): of a failure and a loss of contact, both refused, the
/// failure stands once the stop is over, and the loss, restored meanwhile, does
/// not.
#[tokio::test]
async fn a_refused_raise_is_tried_at_the_stop_unless_contact_is_back() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    refuses_first(&store, 2).await;
    let (alerts, tasks) = Alerts::start(store.clone(), None);
    alerts.raise(failure(raise(&karl, AlertKind::Failed, "load")));
    alerts.raise(failure(raise(&karl, AlertKind::LostContact, "admin")));
    alerts.restored(&karl, "admin");
    tasks.stop(&alerts).await;
    let stands = store.alerts_on(&karl, 10).await.unwrap();
    let acts: Vec<&str> = stands.iter().map(|a| a.subject.as_str()).collect();
    assert_eq!(acts, ["load"], "{stands:#?}");
}

/// **A restoration not noted by the worker's bound was never sent** (Spec
/// 2.14, the worker's restoration): the open lost-contact alert stands,
/// contact is restored, the note is held to the bound, and the worker logs
/// it as not noted; the alert carries no restoration.
///
/// Perturbation: bound the note with tokio's `timeout_at`. The line says
/// the restoration was not noted, and the alert carries it.
#[tokio::test]
async fn a_restoration_unnoted_at_its_bound_was_never_sent() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    let lost = store
        .raise_alert(&raise(&karl, AlertKind::LostContact, "admin"))
        .await
        .unwrap()
        .expect("the loss raised");
    let capture = global_capture();
    let from = capture.mark();
    let held = hold::arm(Point::Restored);
    let (alerts, tasks) = Alerts::start(store.clone(), None);
    alerts.restored(&karl, "admin");
    assert!(
        capture
            .logged(
                from,
                &[karl.as_str(), "contact's restoration was not noted within"],
                STORE_BOUND + SOON
            )
            .await,
        "the worker never logged the restoration as not noted"
    );
    let restored = held
        .settled(
            || async { store.alert(&lost).await.unwrap().unwrap().restored_at },
            Option::is_some,
        )
        .await;
    assert_eq!(
        restored, None,
        "the alert carries a restoration the worker logged as not noted"
    );
    assert!(!held.let_go(), "the note's statement went out at the bound");
    tasks.abort();
}

/// **An inbox row not applied by the drainer's bound was never committed**
/// (Spec 2.14, the drainer): a connector's failure is taken, its row's
/// claim held to the bound before its commit, and the drainer logs the row
/// as not applied; the row stands, its raise rolled back with the claim.
/// The drainer is stalled at its next look, so the row's retry does not
/// apply it before the read.
///
/// Perturbation: bound the row's work with tokio's `timeout_at`. The line
/// says the row was not applied, and the row is gone and its alert raised.
#[tokio::test]
async fn an_inbox_row_unapplied_at_its_bound_was_never_committed() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    let inbox_id = inbox_row(&store, &karl).await;
    let dir = crate::test_dir::tempdir().unwrap();
    let capture = global_capture();
    let from = capture.mark();
    let held = hold::arm(Point::Apply);
    let (alerts, tasks) = Alerts::start(store.clone(), Some(dir.path().join("operations.log")));
    reached(&held).await;
    let _stalled = alerts.stall_worker().await;
    let not_applied = format!("an inbox row ({inbox_id}) was not applied within");
    assert!(
        capture
            .logged(from, &[&not_applied], STORE_BOUND + SOON)
            .await,
        "the drainer never logged the row as not applied"
    );
    let (standing, raised) = held
        .settled(
            || async {
                (
                    attempts(&store, inbox_id).await,
                    store.alerts_on(&karl, 10).await.unwrap().len(),
                )
            },
            |(standing, raised)| standing.is_none() || *raised > 0,
        )
        .await;
    assert!(
        standing.is_some() && raised == 0,
        "the store applied a row the drainer logged as not applied: row {standing:?}, {raised} alerts"
    );
    assert!(!held.let_go(), "the claim's commit went out at the bound");
    tasks.abort();
}

/// **A back-off not written by its bound was never sent** (Spec 2.14, the
/// drainer): a row of a run whose every row fails is taken, its back-off
/// held to the bound, and the drainer logs it as not backed off; the row
/// stands as it was, never backed off. The drainer is stalled at its next
/// look, so the row's retry does not back it off before the read.
///
/// Perturbation: bound the back-off with tokio's `timeout_at`. The line
/// says the row was not backed off, and the row was.
#[tokio::test]
async fn a_back_off_unwritten_at_its_bound_was_never_sent() {
    let Some(fresh) = fresh_store().await else {
        return;
    };
    let store = fresh.store.clone();
    let karl = agent(&store).await;
    let inbox_id = inbox_row(&store, &karl).await;
    let capture = global_capture();
    let from = capture.mark();
    let held = hold::arm(Point::InboxFailed);
    let (alerts, tasks) = Alerts::start(store.clone(), None);
    // Before the drainer first runs: on this runtime it runs at the test's
    // first await.
    alerts.poison_run(RUN);
    reached(&held).await;
    let _stalled = alerts.stall_worker().await;
    let not_backed_off = format!("an inbox row ({inbox_id}) was not backed off within");
    assert!(
        capture
            .logged(from, &[&not_backed_off], STORE_BOUND + SOON)
            .await,
        "the drainer never logged the row as not backed off"
    );
    let backed_off = held
        .settled(|| attempts(&store, inbox_id), |a| a.is_some_and(|a| a > 0))
        .await;
    assert_eq!(
        backed_off,
        Some(0),
        "the store backed off a row the drainer logged as not backed off"
    );
    assert!(
        !held.let_go(),
        "the back-off's statement went out at the bound"
    );
    tasks.abort();
}
