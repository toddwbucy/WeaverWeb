//! **The listener's bounded audit writes are never sent once their deadline
//! has come** (Spec 2.13, 7.2; `crate::deadline`): the five sites the sweep
//! of 2026-11-12 found awaiting a store write under tokio's timeouts. Each
//! test holds one write just before the statement that commits it until
//! the very deadline its site bounds it by (`deadline::hold`), drives the
//! site through the real listener and fake admin-cons, takes the caller's
//! report of the bound passing, its answer or its error line, and reads the
//! audit.
//!
//! Every perturbation is the same: bound the site's write with tokio's
//! `timeout_at` at the same deadline again. The held statement then goes
//! out at the deadline's wake, which polls the write before the bound reads
//! its deadline, and its row lands while the caller reports it unwritten.

use std::time::Duration;

use super::frames::FromClient;
use super::listener::{Act, VerbError};
use super::server_asks_tests::{admitted, hello, take_show};
use super::tests::{Lab, SOON, operator, show_answer};
use crate::deadline::hold::{self, Point};
use crate::store::AgentId;
use crate::store::audit::{FIRST_FAULT, FirstFault};
use crate::test_log::global_capture;

/// The silence bound, and so every site's bound: short, so each held
/// write waits seconds and not a minute.
const BOUND: Duration = Duration::from_secs(4);

/// The first records on the agent, oldest first.
async fn firsts(lab: &Lab, agent: &AgentId) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT audit_id FROM audit WHERE target_id = $1 AND answers IS NULL \
         AND refusal IS NULL ORDER BY at, audit_id",
    )
    .bind(agent.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap()
}

/// The outcome answering a first, where one stands.
async fn outcome_of(lab: &Lab, first: &str) -> Option<String> {
    sqlx::query_scalar::<_, Option<String>>("SELECT outcome FROM audit WHERE answers = $1")
        .bind(first)
        .fetch_optional(&lab.store.pool)
        .await
        .unwrap()
        .flatten()
}

/// The refusal records on the agent.
async fn refusals(lab: &Lab, agent: &AgentId) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE target_id = $1 AND refusal IS NOT NULL")
        .bind(agent.as_str())
        .fetch_one(&lab.store.pool)
        .await
        .unwrap()
}

/// **A person's refusal not recorded by the ask's deadline was never sent**
/// (Spec 2.13, `listener.rs`, `Inner::ask_held`): bea holds `operator` on
/// karl, whose admin-con is not connected, so her `load` is refused past
/// the grant check as not connected. The refusal's record is held to the
/// ask's one deadline, and the ask answers the bound's failure, 503 on the
/// page; the audit holds no refusal.
///
/// Perturbation: bound the refusal's record with tokio's `timeout_at`. The
/// person is told the ask was not made within its bound, and the audit
/// holds the refusal naming not connected.
#[tokio::test]
async fn a_persons_refusal_unrecorded_at_the_asks_deadline_was_never_sent() {
    let Some(lab) = Lab::open_with(BOUND).await else {
        return;
    };
    let karl = lab.register("karl").await;
    let bea = operator(&lab.store, &karl.id).await;
    let held = hold::arm(Point::Refusal);
    let admission = lab
        .listener
        .admit_ask(&bea.person_id)
        .expect("within bea's share");
    let asked = tokio::time::timeout(
        BOUND + SOON,
        lab.listener
            .ask_as_person(admission, &bea, &karl.id, Act::Verb("load".into())),
    )
    .await
    .expect("the ask answered within its bound");
    assert!(
        matches!(asked, Err(VerbError::Stalled)),
        "expected the bound's failure, got {:?}",
        asked.err()
    );
    let refusals = held.settled(|| refusals(&lab, &karl.id), |n| *n > 0).await;
    assert_eq!(
        refusals, 0,
        "the audit holds a refusal the person was told was not made"
    );
    assert!(
        !held.let_go(),
        "the refusal's statement went out at the deadline"
    );
}

/// A `refused` alert on the agent for `subject`, its summary and detail,
/// waited for.
async fn refused_alert(lab: &Lab, agent: &AgentId, subject: &str) -> (String, String) {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let alert: Option<(String, String)> = sqlx::query_as(
            "SELECT summary, detail FROM alert WHERE agent_id = $1 AND subject = $2 \
             AND kind = 'refused'",
        )
        .bind(agent.as_str())
        .bind(subject)
        .fetch_optional(&lab.store.pool)
        .await
        .unwrap();
        if let Some(alert) = alert {
            return alert;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no refused alert for {subject}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// **The not-asked alert says which bound passed** (Spec 2.14, 2.17): bea
/// holds `operator` on karl, whose admin-con is not connected, so each of
/// her asks is refused past the grant check, and its refusal's record is
/// held to the ask's deadline. Her `load` carries an asker's deadline of
/// one second, under the listener's bound of four: it answers
/// `PastAskersDeadline`, and the agent's alert says the asker's deadline
/// passed and names the listener's own bound as the one that did not. Her
/// `unload` carries none: it answers `Stalled`, and its alert reads as
/// before, with no word of an asker's deadline.
///
/// Perturbation: in `Inner::ask_held`, answer `Stalled` whichever bound
/// the deadline was (drop the `askers` branch of `stalled`). The `load`
/// then answers `Stalled`, and the first assertion fails "expected the
/// asker's deadline" (measured 2026-12-24).
///
/// conforms: web-the-not-asked-alert-says-which-bound-passed
#[tokio::test]
async fn the_not_asked_alert_says_when_the_askers_deadline_was_the_bound_that_passed() {
    let Some(lab) = Lab::open_with(BOUND).await else {
        return;
    };
    let karl = lab.register("karl").await;
    let bea = operator(&lab.store, &karl.id).await;
    {
        let _held = hold::arm(Point::Refusal);
        let admission = lab
            .listener
            .admit_ask(&bea.person_id)
            .expect("within bea's share");
        let by = tokio::time::Instant::now() + Duration::from_secs(1);
        let (_, asked) = tokio::time::timeout(
            BOUND,
            lab.listener
                .ask_under_by(admission, &bea, &karl.id, Act::Verb("load".into()), by),
        )
        .await
        .expect("the ask answered by its asker's deadline, inside the listener's bound");
        assert!(
            matches!(asked, Err(VerbError::PastAskersDeadline)),
            "expected the asker's deadline, got {:?}",
            asked.err()
        );
    }
    let (summary, detail) = refused_alert(&lab, &karl.id, "load").await;
    assert!(
        summary.starts_with("load was not asked: ")
            && summary
                .contains("by its asker's deadline, which came before the server's own bound"),
        "{summary}"
    );
    assert_eq!(
        detail,
        "the bound that passed was the deadline the ask's asker gave, its caller's, and not the server's own silence bound of 4s"
    );
    {
        let _held = hold::arm(Point::Refusal);
        let admission = lab
            .listener
            .admit_ask(&bea.person_id)
            .expect("within bea's share");
        let asked = tokio::time::timeout(
            BOUND + SOON,
            lab.listener
                .ask_as_person(admission, &bea, &karl.id, Act::Verb("unload".into())),
        )
        .await
        .expect("the ask answered within its bound");
        assert!(
            matches!(asked, Err(VerbError::Stalled)),
            "expected the listener's own bound, got {:?}",
            asked.err()
        );
    }
    let (summary, detail) = refused_alert(&lab, &karl.id, "unload").await;
    assert_eq!(
        summary,
        "unload was not asked: the ask was not made within its bound; nothing was asked"
    );
    assert_eq!(detail, "", "the listener's own bound names no asker");
}

/// **The server's refusal not recorded by its deadline was never sent**
/// (Spec 2.13, `Listener::verb`): the server's `load` is refused before any
/// frame, its record held to the silence bound, and the verb answers the
/// audit's failure; the audit holds no refusal.
///
/// Perturbation: bound the refusal's record with tokio's `timeout_at`. The
/// verb answers that the audit could not record it, and the audit holds
/// "the server asks show only".
#[tokio::test]
async fn the_servers_refusal_unrecorded_at_its_deadline_was_never_sent() {
    let Some(lab) = Lab::open_with(BOUND).await else {
        return;
    };
    let karl = lab.register("karl").await;
    let held = hold::arm(Point::Refusal);
    let refused = tokio::time::timeout(BOUND + SOON, lab.listener.verb(&karl.id, "load"))
        .await
        .expect("the verb answered within its bound");
    assert!(
        matches!(refused, Err(VerbError::Audit)),
        "expected the audit's failure, got {refused:?}"
    );
    let refusals = held.settled(|| refusals(&lab, &karl.id), |n| *n > 0).await;
    assert_eq!(
        refusals, 0,
        "the audit holds a refusal the verb answered as unrecorded"
    );
    assert!(
        !held.let_go(),
        "the refusal's statement went out at the deadline"
    );
}

/// **A verb's outcome not written by its deadline was never sent** (Spec
/// 2.13, `Inner::record_outcome`): the admission's `show` is answered, its
/// outcome held to the silence bound, and the listener logs the outcome as
/// not written; its first stands alone, the audit's unknown.
///
/// Perturbation: bound the outcome with tokio's `timeout_at`. The line says
/// the outcome was not written, and the audit holds it, `ok`.
///
/// The Planner named the listener's `delay_next_outcome` seam for this
/// site. It sleeps before the write takes a connection, which then pings
/// and prepares, two round trips, so the outcome goes out past its deadline
/// only where one of them is answered across it: a rate, not a verdict.
/// The hold sleeps after both, at the statement.
#[tokio::test]
async fn an_outcome_unwritten_at_its_deadline_was_never_sent() {
    let Some(lab) = Lab::open_with(BOUND).await else {
        return;
    };
    let capture = global_capture();
    let karl = lab.register("karl").await;
    let mut admin = hello(&lab, &karl, &["show"]).await;
    let id = take_show(&mut admin).await;
    let first = firsts(&lab, &karl.id).await;
    assert_eq!(first.len(), 1, "the admission's first: {first:?}");
    let first = first[0].clone();
    let from = capture.mark();
    let held = hold::arm(Point::Outcome);
    admin
        .send(FromClient::Verb {
            id,
            outcome: Some(show_answer("karl", "idle", None)),
            error: None,
        })
        .await;
    assert!(
        capture
            .logged(
                from,
                &[karl.id.as_str(), &first, "was not written within"],
                BOUND + SOON
            )
            .await,
        "the listener never logged the outcome as not written"
    );
    let outcome = held
        .settled(|| outcome_of(&lab, &first), Option::is_some)
        .await;
    assert_eq!(
        outcome, None,
        "the audit holds an outcome the listener logged as not written"
    );
    assert!(
        !held.let_go(),
        "the outcome's statement went out at the deadline"
    );
}

/// **A first record not written by its deadline was never committed**
/// (Spec 2.13, `Inner::record_ask`): the server's `show` takes its record
/// step, whose insert is held to its own bound before its commit; the
/// asker answers the audit's failure, the step logs the first as not
/// written, and the audit holds no first for the ask and so no outcome.
///
/// Perturbation: bound the insert with tokio's `timeout_at`. The step logs
/// the first as not written, and the audit holds it, answered `failed` by
/// the guard the step dropped.
#[tokio::test]
async fn a_first_unwritten_at_its_deadline_was_never_committed() {
    let Some(lab) = Lab::open_with(BOUND).await else {
        return;
    };
    let capture = global_capture();
    let karl = lab.register("karl").await;
    let _admin = admitted(&lab, &karl, &["show"]).await;
    let before = firsts(&lab, &karl.id).await.len();
    let from = capture.mark();
    let held = hold::arm(Point::FirstRecord);
    let asked = tokio::time::timeout(BOUND + SOON, lab.listener.verb(&karl.id, "show"))
        .await
        .expect("the ask answered within its bound");
    assert!(
        matches!(asked, Err(VerbError::Audit)),
        "expected the audit's failure, got {asked:?}"
    );
    assert!(
        capture
            .logged(
                from,
                &[
                    karl.id.as_str(),
                    "the first record",
                    "was not written within"
                ],
                BOUND + SOON
            )
            .await,
        "the record step never logged the first as not written"
    );
    let firsts = held
        .settled(|| firsts(&lab, &karl.id), |f| f.len() > before)
        .await;
    assert_eq!(
        firsts.len(),
        before,
        "the audit holds a first the record step logged as not written: {firsts:?}"
    );
    assert!(
        !held.let_go(),
        "the first's commit went out at the deadline"
    );
}

/// **A `failed` outcome not written by its deadline was never committed**
/// (Spec 2.13, `Unsent`): the server's `show` has its first committed and
/// its answer lost, so the guard answers the first `failed`, its write held
/// to the silence bound before its commit; the guard logs it as not
/// written, and the first stands alone.
///
/// Perturbation: bound the `failed` write with tokio's `timeout_at`. The
/// guard logs it as not written, and the audit holds it.
#[tokio::test]
async fn a_failed_outcome_unwritten_at_its_deadline_was_never_committed() {
    let Some(lab) = Lab::open_with(BOUND).await else {
        return;
    };
    let capture = global_capture();
    let karl = lab.register("karl").await;
    let _admin = admitted(&lab, &karl, &["show"]).await;
    let before = firsts(&lab, &karl.id).await.len();
    let from = capture.mark();
    let held = hold::arm(Point::Unsent);
    FIRST_FAULT.with(|f| f.set(Some(FirstFault::LoseAnswer)));
    assert!(matches!(
        lab.listener.verb(&karl.id, "show").await,
        Err(VerbError::Audit)
    ));
    let firsts = firsts(&lab, &karl.id).await;
    assert_eq!(
        firsts.len(),
        before + 1,
        "the lost answer's first committed"
    );
    let first = firsts.last().unwrap().clone();
    assert!(
        capture
            .logged(
                from,
                &[
                    karl.id.as_str(),
                    &first,
                    "its frame never sent, was not written within"
                ],
                BOUND + SOON
            )
            .await,
        "the guard never logged the failed outcome as not written"
    );
    let outcome = held
        .settled(|| outcome_of(&lab, &first), Option::is_some)
        .await;
    assert_eq!(
        outcome, None,
        "the audit holds a failed outcome the guard logged as not written"
    );
    assert!(
        !held.let_go(),
        "the failed outcome's commit went out at the deadline"
    );
}
