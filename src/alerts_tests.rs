//! Alerts and the operator's decisions (Spec 2.14; act 12, PR 1;
//! `src/alerting.rs`, `src/store/alerts.rs`, `src/surfaces/alerts.rs`): what
//! the listener raises and what it does not, the operations log, the
//! decision prompt and its sequence, and the acknowledgement. Each test runs
//! on a store of its own against a real listener and fake connectors
//! dialing it with minted configs. No name is a real one.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::{form, send_as, signed_in};
use crate::agents_tests::{Connector, Rig};
use crate::alerting::Failure;
use crate::host;
use crate::link::frames::{FromClient, Plane, ToClient, TurnFault, VerbOutcome};
use crate::link::listener::AskPoint;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::alerts::{Alert, AlertKind, Raise};
use crate::verbs_tests::{
    Operated, SAID, admitted_admin, answer, ask, assert_fragment, close, dial_gate, no_frame,
    operated, operated_with, place, readmitted_admin, says_loaded, send_hx, take_turn, take_verb,
};

/// The agent's alerts, open first, newest first.
pub(crate) async fn alerts(rig: &Rig, karl: &str) -> Vec<Alert> {
    let id: AgentId = karl.parse().unwrap();
    rig.store().alerts_on(&id, 50).await.unwrap()
}

/// Poll the agent's alerts until a condition holds.
pub(crate) async fn wait_alerts(
    rig: &Rig,
    karl: &str,
    what: &str,
    cond: impl Fn(&[Alert]) -> bool,
) -> Vec<Alert> {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let found = alerts(rig, karl).await;
        if cond(&found) {
            return found;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the alerts never read {what}: {found:#?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Poll the operations log until it holds `lines` lines.
pub(crate) async fn wait_log(rig: &Rig, lines: usize) -> Vec<serde_json::Value> {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let log = rig.operations_log();
        if log.len() >= lines {
            return log;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the operations log never held {lines} lines: {log:#?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// admin's refusal of a verb on karl, with its stderr.
fn refused(verb: &str, object: serde_json::Value, stderr: Option<&str>) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: "karl".into(),
        exit_code: Some(1),
        answer: Some(object),
        raw_stdout: None,
        stderr: stderr.map(Into::into),
        took: None,
    }
}

/// admin's answer to a verb on karl.
fn answered(verb: &str, object: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: "karl".into(),
        exit_code: Some(0),
        answer: Some(object),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

/// bea asks `verb` from the page and admin-con answers it with `outcome`;
/// the page's status.
async fn asked_and_answered(o: &mut Operated, verb: &str, outcome: VerbOutcome) -> StatusCode {
    asked_and_shown(o, verb, outcome).await.0
}

/// Bea asks the verb, admin-con answers it, and the verb page is shown.
async fn asked_and_shown(
    o: &mut Operated,
    verb: &str,
    outcome: VerbOutcome,
) -> (StatusCode, String) {
    let asked = ask(&o.rig, &o.bea_session, &o.karl, verb);
    let (id, got, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(got, verb);
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(outcome),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    (status, page)
}

/// **A refused `load` raises one alert carrying admin's kind, its message
/// and stderr, and one operations-log line; an identical refusal again
/// updates the same alert**, its count two and its version moved.
///
/// Perturbation: raise without resolving the open alert's conflict, and a
/// repeat adds a second alert.
#[tokio::test]
async fn a_refused_load_raises_one_alert_and_one_log_line() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    for round in 1..=2 {
        let refusal = refused(
            "load",
            json!({"kind": "config_invalid", "message": "the declaration is not whole"}),
            Some("the loader said why"),
        );
        assert_eq!(
            asked_and_answered(&mut o, "load", refusal).await,
            StatusCode::OK
        );
        let found = wait_alerts(&o.rig, &o.karl, "the refusal's alert", |a| {
            a.iter().any(|x| x.occurrences == round)
        })
        .await;
        assert_eq!(found.len(), 1, "one open alert: {found:#?}");
        let alert = &found[0];
        assert_eq!(
            (alert.kind.as_str(), alert.subject.as_str()),
            ("failed", "load")
        );
        assert!(
            alert.summary.contains("config_invalid"),
            "{}",
            alert.summary
        );
        assert!(
            alert.detail.contains("the declaration is not whole"),
            "{}",
            alert.detail
        );
        assert!(
            alert.detail.contains("the loader said why"),
            "{}",
            alert.detail
        );
        assert_eq!(alert.version, i64::from(round));
        let log = wait_log(&o.rig, round as usize).await;
        let line = log.last().unwrap();
        assert_eq!(line["agent"], o.karl.as_str());
        assert_eq!(line["act"], "load");
        assert_eq!(line["outcome"], "failed");
        assert_eq!(line["principal"], o.bea.as_str());
        assert_eq!(line["alert"], alert.alert_id.as_str());
        assert!(line["first"].as_str().is_some_and(|f| f.starts_with("au-")));
    }
}

/// **Raisers at once leave one open alert counting them all**: sixteen raises
/// of one agent, kind and subject, run concurrently on the store, leave one
/// alert whose count and version are sixteen.
///
/// Perturbation: drop the open alert's index and the insert's conflict
/// clause, and the raisers leave sixteen alerts.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn raisers_at_once_leave_one_alert_counting_them_all() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let id: AgentId = o.karl.parse().unwrap();
    let raisers: Vec<_> = (0..16)
        .map(|_| {
            let (store, agent) = (o.rig.store().clone(), id.clone());
            tokio::spawn(async move {
                store
                    .raise_alert(&Raise {
                        agent,
                        kind: AlertKind::Unknown,
                        subject: "stop".into(),
                        summary: "raised at once".into(),
                        detail: String::new(),
                        first: None,
                        options: Vec::new(),
                        run: None,
                        source: "server",
                        once: false,
                    })
                    .await
            })
        })
        .collect();
    for raiser in raisers {
        raiser.await.unwrap().unwrap();
    }
    let found = alerts(&o.rig, &o.karl).await;
    assert_eq!(found.len(), 1, "one open alert: {found:#?}");
    assert_eq!((found[0].occurrences, found[0].version), (16, 16));
}

/// **A link cut with a verb in flight raises an unknown outcome, and lost
/// contact**, the agent possibly still running.
#[tokio::test]
async fn a_link_cut_with_a_verb_in_flight_raises_unknown_and_lost_contact() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let asked = ask(&o.rig, &o.bea_session, &o.karl, "load");
    let _ = take_verb(&mut o.admin_con).await;
    let Operated {
        rig,
        karl,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    let found = wait_alerts(&rig, &karl, "unknown and lost contact", |a| a.len() == 2).await;
    let kinds: Vec<_> = found
        .iter()
        .map(|a| (a.kind.as_str(), a.subject.as_str()))
        .collect();
    assert!(kinds.contains(&("unknown", "load")), "{kinds:?}");
    assert!(kinds.contains(&("lost_contact", "admin")), "{kinds:?}");
    let (_, _, page) = asked.await.unwrap();
    assert!(page.contains("unknown here"), "{page}");
}

/// **The server's own `show` left in flight at a teardown raises no
/// `unknown`**: it acts on nothing, and the teardown's lost contact stands
/// for the connection.
///
/// Perturbation: keep the server's `show` among the in-flight unknowns, and
/// the cut raises an `unknown` for it.
#[tokio::test]
async fn the_servers_show_in_flight_at_a_cut_raises_no_unknown() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let (listener, id) = (o.rig.listener.clone(), o.karl.parse::<AgentId>().unwrap());
    let shown = tokio::spawn(async move { listener.verb(&id, "show").await });
    let (_, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "show");
    let Operated {
        rig,
        karl,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    let _ = shown.await.unwrap();
    let found = wait_alerts(&rig, &karl, "lost contact", |a| {
        a.iter().any(|x| x.kind == "lost_contact")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let found = if found.len() == 1 {
        alerts(&rig, &karl).await
    } else {
        found
    };
    let kinds: Vec<_> = found
        .iter()
        .map(|a| (a.kind.as_str(), a.subject.as_str()))
        .collect();
    assert_eq!(kinds, [("lost_contact", "admin")]);
}

/// **Lost contact raises one alert per plane, a flapping link one and not
/// many, its restoration noted; a revocation, the server's own act, raises
/// none.**
///
/// Perturbation: drop the dedupe, and a flapping link raises an alert per
/// loss.
#[tokio::test]
async fn lost_contact_raises_one_alert_and_a_revocation_none() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let gate = dial_gate(&o).await;
    drop(gate);
    let found = wait_alerts(&o.rig, &o.karl, "the gate's lost contact", |a| {
        a.iter()
            .any(|x| x.kind == "lost_contact" && x.subject == "gate")
    })
    .await;
    assert!(
        found[0].summary.contains("may still be running")
            && found[0].summary.contains("dropped by gate-con"),
        "{}",
        found[0].summary
    );
    let gate = dial_gate(&o).await;
    wait_alerts(&o.rig, &o.karl, "the restoration noted", |a| {
        a.iter()
            .any(|x| x.subject == "gate" && x.restored_at.is_some())
    })
    .await;
    drop(gate);
    let found = wait_alerts(&o.rig, &o.karl, "the second loss counted", |a| {
        a.iter().any(|x| x.subject == "gate" && x.occurrences == 2)
    })
    .await;
    assert_eq!(found.len(), 1, "one alert for a flapping link: {found:#?}");
    assert!(found[0].restored_at.is_none(), "lost again");

    let s = o.rig.store().clone();
    let id: AgentId = o.karl.parse().unwrap();
    let row = s.agent(&id).await.unwrap().unwrap();
    s.revoke_credential(&row, Plane::Admin, Some("lab"))
        .await
        .unwrap();
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while o.rig.listener.connected(&id, Plane::Admin) {
        assert!(
            tokio::time::Instant::now() < until,
            "the revocation closed it"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let found = alerts(&o.rig, &o.karl).await;
    assert!(
        !found.iter().any(|a| a.subject == "admin"),
        "a revocation raises no lost contact: {found:#?}"
    );
}

/// **An `unload` stopped at its save point raises the decision prompt**,
/// shown on the agent page as an open dialog with its two options; one
/// whose save point did not publish raises an explaining alert with none.
#[tokio::test]
async fn an_unload_stopped_at_its_save_point_raises_the_prompt() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    says_loaded(&mut o, Some(STOOD)).await;
    let refusal = refused(
        "unload",
        json!({"kind": "save_point_not_taken", "missed": "finished"}),
        None,
    );
    let (_, shown) = asked_and_shown(&mut o, "unload", refusal).await;
    assert!(
        shown.contains("<dialog open>"),
        "the verb page states the prompt: {shown}"
    );
    assert!(shown.contains("missed: finished"), "{shown}");
    let found = wait_alerts(&o.rig, &o.karl, "the prompt", |a| {
        a.iter().any(|x| x.kind == "save_point_missed")
    })
    .await;
    let prompt = found
        .iter()
        .find(|a| a.kind == "save_point_missed")
        .unwrap();
    assert_eq!(prompt.options, ["save_point_then_unload", "force_unload"]);
    assert_eq!(prompt.run.as_deref(), Some(STOOD));
    let (_, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert!(page.contains("<dialog open>"), "{page}");
    assert!(page.contains("value=\"save_point_then_unload\""), "{page}");
    assert!(page.contains("value=\"force_unload\""), "{page}");

    let refusal = refused(
        "unload",
        json!({"kind": "save_point_not_taken", "missed": "published"}),
        None,
    );
    let (_, shown) = asked_and_shown(&mut o, "unload", refusal).await;
    assert!(
        !shown.contains("<dialog"),
        "no prompt where the run ended: {shown}"
    );
    let found = wait_alerts(&o.rig, &o.karl, "the explaining alert", |a| {
        a.iter().any(|x| x.kind == "data_at_risk")
    })
    .await;
    let explaining = found.iter().find(|a| a.kind == "data_at_risk").unwrap();
    assert!(explaining.options.is_empty());
}

/// **An `unload` refused for the agent's files raises the prompt too**
/// (#683), each word said plainly and one not known shown as it stands; a
/// `save-point` refused so says why and asks nothing.
///
/// Perturbations: read `missed` as a string alone, and no dialog opens; drop
/// the `save-point`'s own sentence, and its alert names the refusal alone.
#[tokio::test]
async fn an_unload_refused_for_the_agents_files_raises_the_prompt() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    says_loaded(&mut o, Some(STOOD)).await;
    for (word, said) in [
        ("store_full", "the agent's files, since their store is full"),
        (
            "store_failed",
            "the agent's files, since their store did not take them",
        ),
        (
            "time_out",
            "the agent's files, since saving them took too long",
        ),
        (
            "shell_con_lost",
            "the agent's files, since the program that held them ended",
        ),
        ("store_odd", "the agent's files: store_odd"),
    ] {
        let object = json!({"kind": "save_point_not_taken", "missed": {"files": {"word": word}}});
        let (_, shown) = asked_and_shown(&mut o, "unload", refused("unload", object, None)).await;
        let shown = crate::page_words::decoded(&shown);
        assert!(shown.contains("<dialog open>"), "{word}: {shown}");
        assert!(
            shown.contains(&format!("(missed: {said})")),
            "{word}: {shown}"
        );
    }
    let found = wait_alerts(&o.rig, &o.karl, "the prompt", |a| {
        a.iter().any(|x| x.kind == "save_point_missed")
    })
    .await;
    let prompt = found.iter().find(|a| a.kind == "save_point_missed");
    let options = &prompt.unwrap().options;
    assert_eq!(*options, ["save_point_then_unload", "force_unload"]);

    let object = json!({"kind": "save_point_not_taken", "missed": {"files": {"word": "time_out"}}});
    let refusal = refused("save-point", object, None);
    let (_, shown) = asked_and_shown(&mut o, "save-point", refusal).await;
    assert!(!shown.contains("<dialog"), "{shown}");
    let why = "save-point refused: no save point was taken (missed: the agent's files, \
               since saving them took too long)";
    wait_alerts(&o.rig, &o.karl, "the save point's failure", |a| {
        a.iter().any(|x| x.kind == "failed" && x.summary == why)
    })
    .await;
}

/// The run that a prompt of these tests is about.
pub(crate) const STOOD: &str = "2026-12-31T20:00:00.000Z-karl-00000000000000a1";

/// The open prompt's identity, raised by an unload stopped at `finished`
/// while [`STOOD`] is loaded.
pub(crate) async fn a_prompt(o: &mut Operated) -> String {
    says_loaded(o, Some(STOOD)).await;
    let refusal = refused(
        "unload",
        json!({"kind": "save_point_not_taken", "missed": "finished"}),
        None,
    );
    asked_and_answered(o, "unload", refusal).await;
    let found = wait_alerts(&o.rig, &o.karl, "the prompt", |a| {
        a.iter().any(|x| x.kind == "save_point_missed")
    })
    .await;
    found
        .iter()
        .find(|a| a.kind == "save_point_missed")
        .unwrap()
        .alert_id
        .clone()
}

/// bea chooses an option of the prompt; the request runs as its own task.
fn choose(
    o: &Operated,
    alert: &str,
    option: &str,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri, body) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        format!("/agents/{}/alerts/{alert}/choose", o.karl),
        form(&[("option", option), ("run", STOOD)]),
    );
    tokio::spawn(async move { send_as(&app, "POST", &uri, Some(body), &session).await })
}

/// **"Save point, then unload" asks `unload` only on a hash-confirmed save
/// point**: `save_point_taken` with its digest leads to the `unload`; a
/// `save_point_not_taken`, or a `save_point_taken` with no report, sends no
/// `unload`, the last raising its own alert. Choosing leaves the prompt
/// open.
///
/// Perturbation: ask `unload` on any `save-point` answer, and a missed save
/// point is followed by an unload.
#[tokio::test]
async fn save_point_then_unload_asks_unload_only_on_a_confirmed_save_point() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;

    let chosen = choose(&o, &prompt, "save_point_then_unload");
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "save-point");
    let report = json!({"save_point": "d0c0ffee", "name": "n-1", "run": "r-1",
        "sequence": 1, "turn": 1, "event_run": "r-1", "position": 9});
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered(
                "save-point",
                json!({"kind": "save_point_taken", "report": report}),
            )),
            error: None,
        })
        .await;
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "unload", "the unload follows the confirmation");
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered(
                "unload",
                json!({"kind": "state", "state": "unloaded"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = chosen.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    assert!(
        page.contains("d0c0ffee") && page.contains("admin&#39;s answer"),
        "{page}"
    );
    let still = alerts(&o.rig, &o.karl).await;
    assert!(
        still
            .iter()
            .any(|a| a.alert_id == prompt && a.acknowledged_at.is_none()),
        "choosing does not acknowledge"
    );

    for (case, outcome) in [
        (
            "a missed save point",
            refused(
                "save-point",
                json!({"kind": "save_point_not_taken", "missed": "answer"}),
                None,
            ),
        ),
        (
            "no report",
            answered("save-point", json!({"kind": "save_point_taken"})),
        ),
    ] {
        says_loaded(&mut o, Some(STOOD)).await;
        let chosen = choose(&o, &prompt, "save_point_then_unload");
        let (id, verb, _) = take_verb(&mut o.admin_con).await;
        assert_eq!(verb, "save-point", "{case}");
        o.admin_con
            .send(FromClient::Verb {
                id,
                outcome: Some(outcome),
                error: None,
            })
            .await;
        let (status, _, page) = chosen.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{case}: {page}");
        assert!(page.contains("no unload sent"), "{case}: {page}");
        no_frame(&mut o.admin_con).await;
    }
    let found = alerts(&o.rig, &o.karl).await;
    assert!(
        found
            .iter()
            .any(|a| a.subject == "save-point" && a.summary.contains("hash-confirmed")),
        "the unconfirmed save point raised its own alert: {found:#?}"
    );
}

/// **A decision chosen through htmx is drawn in its pane** (Spec 2.14,
/// 2.13): the agent page's two options post in place, their steps drawn in
/// the decision pane's own slot as a fragment, and choosing never
/// acknowledges.
///
/// Perturbations: answer the htmx choice with the framed page, and the
/// pane draws a page inside a page; drop an option's htmx attributes, and
/// the choice leaves the page.
#[tokio::test]
async fn a_decision_chosen_through_htmx_is_drawn_in_its_pane() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;
    let (_, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    let choose_at = format!("/agents/{}/alerts/{prompt}/choose", o.karl);
    let option_form = format!(
        r##"<form method="post" action="{choose_at}" hx-post="{choose_at}" hx-target="#decision-answer" hx-swap="innerHTML" hx-sync="closest .decision:drop" hx-disabled-elt=".decision form button" hx-indicator="#decision-asked">"##
    );
    assert_eq!(page.matches(&option_form).count(), 2, "{page}");
    assert!(
        page.contains(r#"<div class="answer" id="decision-answer" aria-live="polite"></div>"#),
        "{page}"
    );
    let (app, session, body) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        form(&[("option", "force_unload"), ("run", STOOD)]),
    );
    let chosen =
        tokio::spawn(async move { send_hx(&app, "POST", &choose_at, Some(body), &session).await });
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "force-unload");
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered(
                "force-unload",
                json!({"kind": "state", "state": "unloaded"}),
            )),
            error: None,
        })
        .await;
    let (status, _, shown) = chosen.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_fragment(&shown);
    assert!(
        shown.contains("force-unload") && shown.contains("forced"),
        "{shown}"
    );
    let still = alerts(&o.rig, &o.karl).await;
    assert!(
        still
            .iter()
            .any(|a| a.alert_id == prompt && a.acknowledged_at.is_none()),
        "choosing does not acknowledge"
    );
}

/// **A decision refused through htmx is drawn at its own status** (Spec
/// 2.8, 2.14): admin-con gone, the force-unload is not asked, and the step
/// that says so is drawn in the decision pane at 503, never inside a 200.
///
/// Perturbation: answer every finished sequence 200, and the refusal is
/// drawn inside a 200.
#[tokio::test]
async fn a_decision_refused_through_htmx_is_drawn_at_its_status() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;
    let Operated {
        rig,
        karl,
        admin_con,
        bea_session,
        ..
    } = o;
    drop(admin_con);
    // Raised where the live entry comes out, so no admin-con is connected.
    wait_alerts(&rig, &karl, "lost contact", |a| {
        a.iter().any(|x| x.kind == "lost_contact")
    })
    .await;
    let (status, _, shown) = send_hx(
        &rig.app,
        "POST",
        &format!("/agents/{karl}/alerts/{prompt}/choose"),
        Some(form(&[("option", "force_unload"), ("run", STOOD)])),
        &bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{shown}");
    assert_fragment(&shown);
    assert!(
        shown.contains("force-unload")
            && shown.contains("not asked: no admin-con is connected for this agent"),
        "{shown}"
    );
}

/// **A refusal after a step that ran is drawn at the refusal's status**
/// (Spec 2.8, 2.14): bea's own unload in flight, "save point, then unload"
/// takes the save point and its unload is held as hers already asked; the
/// steps, the save point taken among them, are drawn at 409, and no unload
/// is sent.
///
/// Perturbation: answer every finished sequence 200, and the held unload
/// is drawn inside a 200.
#[tokio::test]
async fn a_decision_refused_after_its_save_point_is_drawn_at_the_refusals_status() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;
    let held = ask(&o.rig, &o.bea_session, &o.karl, "unload");
    let (held_id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "unload", "bea's own unload is in flight");
    let (app, session, uri, body) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        format!("/agents/{}/alerts/{prompt}/choose", o.karl),
        form(&[("option", "save_point_then_unload"), ("run", STOOD)]),
    );
    let chosen =
        tokio::spawn(async move { send_hx(&app, "POST", &uri, Some(body), &session).await });
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "save-point");
    let report = json!({"save_point": "d0c0ffee", "name": "n-1", "run": "r-1",
        "sequence": 1, "turn": 1, "event_run": "r-1", "position": 9});
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered(
                "save-point",
                json!({"kind": "save_point_taken", "report": report}),
            )),
            error: None,
        })
        .await;
    let (status, _, shown) = chosen.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{shown}");
    assert_fragment(&shown);
    assert!(
        shown.contains("d0c0ffee") && shown.contains("not asked: "),
        "{shown}"
    );
    no_frame(&mut o.admin_con).await;
    o.admin_con
        .send(FromClient::Verb {
            id: held_id,
            outcome: Some(answered(
                "unload",
                json!({"kind": "state", "state": "unloaded"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = held.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
}

/// **One recovery holds exactly one place for its whole life**: bea holds
/// three asks' places and chooses "save point, then unload"; the choice
/// takes the fourth and its save-point and its unload are both asked under
/// it, bea never holding more than her share of four, and the place is
/// given back once the sequence ends.
///
/// Perturbation: admit again inside the sequence, and with bea's share
/// full the save-point is shed.
#[tokio::test]
async fn one_recovery_holds_one_place_for_its_whole_life() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;
    let listener = o.rig.listener.clone();
    let held: Vec<_> = (0..3)
        .map(|_| listener.admit_ask(&o.bea).expect("a place of bea's share"))
        .collect();

    let chosen = choose(&o, &prompt, "save_point_then_unload");
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "save-point", "the save-point is asked, not shed");
    assert!(
        listener.admit_ask(&o.bea).is_none(),
        "the choice holds the fourth"
    );
    let report = json!({"save_point": "d0c0ffee", "name": "n-1", "run": "r-1",
        "sequence": 1, "turn": 1, "event_run": "r-1", "position": 9});
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered(
                "save-point",
                json!({"kind": "save_point_taken", "report": report}),
            )),
            error: None,
        })
        .await;
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "unload", "the unload is asked under the same place");
    assert!(
        listener.admit_ask(&o.bea).is_none(),
        "the place is held across the wait"
    );
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered(
                "unload",
                json!({"kind": "state", "state": "unloaded"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = chosen.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("d0c0ffee"), "{page}");
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while listener.admit_ask(&o.bea).is_none() {
        assert!(
            tokio::time::Instant::now() < until,
            "the place is given back once the sequence ends"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(held);
}

/// **Choosing without a grant answers as an unknown agent**, an alert that
/// stands and one that does not alike, and asks nothing, so the page is no
/// oracle for alert identities.
///
/// Perturbation: resolve the alert before the grant check, and a real
/// prompt answers otherwise than an unknown one.
#[tokio::test]
async fn choosing_without_a_grant_answers_as_unknown() {
    let Some(mut o) = operated(&["show", "unload", "save-point", "force-unload"]).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;
    let s = o.rig.store().clone();
    let (_, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    for alert in [prompt.as_str(), "al-0000000000000000"] {
        let (status, _, _) = send_as(
            &o.rig.app,
            "POST",
            &format!("/agents/{}/alerts/{alert}/choose", o.karl),
            Some(form(&[("option", "force_unload"), ("run", STOOD)])),
            &dan_session,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{alert}");
    }
    no_frame(&mut o.admin_con).await;
}

/// The audit's records on alerts, as (person, action, outcome, refusal).
async fn alert_records(rig: &Rig) -> Vec<(Option<String>, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT person_id, outcome, refusal FROM audit WHERE target_kind = 'alert' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&rig.store().pool)
    .await
    .unwrap()
}

/// **Who sees an alert and who acknowledges it**: an observer sees it and
/// is refused acknowledging (403, one record); a person with no grant is
/// answered as an unknown agent (404, one record); an `operator` holder's
/// acknowledgement naming a stale version is refused (409) and one naming
/// the current version lands with its audit pair.
///
/// Perturbation: drop the acknowledgement's version, and a repeat landing
/// after the page was read is acknowledged unseen.
#[tokio::test]
async fn an_alert_is_seen_by_any_grant_and_acknowledged_by_an_operator_at_its_version() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let refusal = || refused("load", json!({"kind": "config_invalid"}), None);
    asked_and_answered(&mut o, "load", refusal()).await;
    let found = wait_alerts(&o.rig, &o.karl, "the alert", |a| a.len() == 1).await;
    let (alert, read) = (found[0].alert_id.clone(), found[0].version);

    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}", o.karl),
        None,
        &cara_session,
    )
    .await;
    assert!(
        page.contains("config_invalid"),
        "the observer sees it: {page}"
    );
    assert!(
        !page.contains("/ack\""),
        "and is offered no acknowledgement"
    );
    let (app_, karl_) = (o.rig.app.clone(), o.karl.clone());
    let ack = |session: &str, version: i64| {
        let (app, session, uri, body) = (
            app_.clone(),
            session.to_owned(),
            format!("/agents/{karl_}/alerts/{alert}/ack"),
            form(&[("version", &version.to_string())]),
        );
        async move { send_as(&app, "POST", &uri, Some(body), &session).await }
    };
    assert_eq!(ack(&cara_session, read).await.0, StatusCode::FORBIDDEN);
    let (_, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    assert_eq!(ack(&dan_session, read).await.0, StatusCode::NOT_FOUND);
    let records = alert_records(&o.rig).await;
    assert_eq!(records.len(), 2, "one refusal record each: {records:#?}");
    assert!(records.iter().all(|(_, _, refusal)| refusal.is_some()));

    // A repeat after bea read the page moves the version.
    asked_and_answered(&mut o, "load", refusal()).await;
    wait_alerts(&o.rig, &o.karl, "the repeat", |a| a[0].occurrences == 2).await;
    let (status, _, body) = ack(&o.bea_session, read).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let current = alerts(&o.rig, &o.karl).await[0].version;
    let (status, _, _) = ack(&o.bea_session, current).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let acked = alerts(&o.rig, &o.karl).await;
    assert_eq!(acked[0].acknowledged_by.as_deref(), Some(o.bea.as_str()));
    let records = alert_records(&o.rig).await;
    let beas: Vec<_> = records
        .iter()
        .filter(|(person, _, _)| person.as_deref() == Some(o.bea.as_str()))
        .collect();
    assert_eq!(beas.len(), 4, "two firsts, failed and ok: {beas:#?}");
    assert!(
        beas.iter()
            .any(|(_, outcome, _)| outcome.as_deref() == Some("failed"))
    );
    assert!(
        beas.iter()
            .any(|(_, outcome, _)| outcome.as_deref() == Some("ok"))
    );
}

/// **The alerts' worker is past all that was raised before this**: it takes
/// its queue in order, so once it wrote the line of a mark raised now, what was
/// raised before has its line and its alert. The mark names an agent that the
/// store does not know, so it stands on no agent's page.
async fn queue_passed(o: &Operated) {
    const MARK: &str = "the mark of a test";
    o.rig.listener.alerts().raise(Failure {
        raise: Raise {
            agent: "ag-ffffffffffffffff".parse().unwrap(),
            kind: AlertKind::Failed,
            subject: "mark".to_owned(),
            summary: MARK.to_owned(),
            detail: MARK.to_owned(),
            first: None,
            options: Vec::new(),
            run: None,
            source: "server",
            once: false,
        },
        plane: "admin",
        principal: "server".to_owned(),
        outcome: "failed",
        reason: json!({}),
        once_granted: false,
    });
    let until = tokio::time::Instant::now() + Duration::from_secs(20);
    while !o.rig.operations_log().iter().any(|l| l["summary"] == MARK) {
        assert!(tokio::time::Instant::now() < until, "the mark has its line");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **An authorization refusal raises no alert**: it is the audit's, not an
/// operational failure.
///
/// Perturbation: raise an alert for an authorization refusal, and the
/// observer's refused `stop` raises one.
#[tokio::test]
async fn an_authorization_refusal_raises_no_alert() {
    let Some(o) = operated(&["show", "stop"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, _) = ask(&o.rig, &cara_session, &o.karl, "stop").await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN);
    queue_passed(&o).await;
    assert!(alerts(&o.rig, &o.karl).await.is_empty());
    assert_eq!(o.rig.operations_log().len(), 1, "the mark's own line");
}

/// **A person holding no grant raises no alert, even where the server
/// fails them before the check**: dan's ask, held before the hold past a
/// four-second silence bound, is the server's stall, and nothing is raised
/// on dan's behalf on an agent dan cannot see, no alert and no
/// operations-log line.
///
/// Perturbation: raise a system refusal whether or not the authorization
/// stood, and dan's stalled ask raises a `refused` alert on karl.
#[tokio::test]
async fn a_person_without_a_grant_raises_nothing_though_the_server_stalls() {
    let Some(o) = operated_with(&["show", "load"], Duration::from_secs(4)).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (_, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let (reached, release) = o.rig.listener.pause_ask_at(AskPoint::BeforeHold);
    let asked = ask(&o.rig, &dan_session, &o.karl, "load");
    reached.notified().await;
    tokio::time::sleep(Duration::from_millis(4500)).await;
    release.notify_one();
    let (status, _, _) = asked.await.unwrap();
    assert_eq!(
        status,
        StatusCode::SERVICE_UNAVAILABLE,
        "the stall answered"
    );
    queue_passed(&o).await;
    // The fake admin-con, quiet past the four-second bound, is closed as
    // a silent peer meanwhile: that lost contact is the server's own
    // observation and may stand. Nothing is raised on dan's behalf.
    let found = alerts(&o.rig, &o.karl).await;
    assert!(found.iter().all(|a| a.kind == "lost_contact"), "{found:#?}");
    let dan: Vec<_> = o
        .rig
        .operations_log()
        .into_iter()
        .filter(|l| l["principal"] != "server")
        .collect();
    assert!(dan.is_empty(), "{dan:?}");
}

/// **A turn's text reaches no alert and no operations-log line**: a turn
/// the gate stops raises its alert, with the agent's reason and nothing of
/// the person's text.
#[tokio::test]
async fn a_turns_text_reaches_no_alert_and_no_log_line() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let placed = place(&o.rig, &o.bea_session, &o.karl, SAID);
    let (id, _) = take_turn(&mut gate).await;
    gate.send(FromClient::Turn {
        id,
        close: Some(close(
            "stopped",
            None,
            Some("a hole in the structure"),
            None,
        )),
        error: None,
    })
    .await;
    assert_eq!(placed.await.unwrap().0, StatusCode::OK);
    let found = wait_alerts(&o.rig, &o.karl, "the stopped turn's alert", |a| {
        a.iter().any(|x| x.subject == "turn")
    })
    .await;
    let log = wait_log(&o.rig, 1).await;
    let everything = format!("{found:?} {log:?}");
    assert!(everything.contains("a hole in the structure"));
    for part in [SAID, "zebra", "kumquat"] {
        assert!(
            !everything.contains(part),
            "the text reached an alert or a line"
        );
    }
}

/// **A full queue drops and counts, and never holds the door**: with the
/// worker held and its queue filled, a refused verb's answer still reaches
/// its asker at once, and the drops are counted.
///
/// Perturbation: wait on the queue in the raise instead of dropping, and
/// the door holds the answer behind the stalled worker.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_full_queue_drops_and_counts_and_never_holds_the_door() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let id: AgentId = o.karl.parse().unwrap();
    let alerts_ = o.rig.listener.alerts().clone();
    let held = alerts_.stall_worker().await;
    // Raised from a task of its own and bounded, so a raise that waited on
    // the full queue fails here rather than holding the test.
    let fill = |count: usize| {
        let filler = alerts_.clone();
        let agent = id.clone();
        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::spawn(async move {
                for n in 0..count {
                    filler.raise(Failure {
                        raise: Raise {
                            agent: agent.clone(),
                            kind: AlertKind::Failed,
                            subject: format!("filler-{n}"),
                            summary: "filler".into(),
                            detail: String::new(),
                            first: None,
                            options: Vec::new(),
                            run: None,
                            source: "server",
                            once: false,
                        },
                        plane: "admin",
                        principal: "server".into(),
                        outcome: "failed",
                        reason: json!({}),
                        once_granted: false,
                    });
                }
            }),
        )
    };
    assert!(fill(300).await.is_ok(), "raising waited on the full queue");
    assert!(alerts_.dropped() > 0, "the full queue dropped");
    // The worker takes one note into its hand and stalls there, freeing a
    // slot; let it, then fill that slot, so the queue stands full.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let before = alerts_.dropped();
    assert!(fill(2).await.is_ok(), "raising waited on the full queue");
    assert!(alerts_.dropped() > before, "the queue stands full");
    let before = alerts_.dropped();
    let answered = tokio::time::timeout(
        Duration::from_secs(5),
        asked_and_answered(
            &mut o,
            "load",
            refused("load", json!({"kind": "config_invalid"}), None),
        ),
    )
    .await
    .expect("the door answered at once with the worker held");
    assert_eq!(answered, StatusCode::OK);
    assert!(
        alerts_.dropped() > before,
        "the door's failure was dropped and counted"
    );
    drop(held);
}

/// Wait until a person's fetch of `uri` answers a body for which `cond`
/// holds.
async fn wait_body(
    app: &axum::Router,
    session: &str,
    uri: &str,
    what: &str,
    cond: impl Fn(&str) -> bool,
) -> String {
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let (_, _, body) = send_as(app, "GET", uri, None, session).await;
        if cond(&body) {
            return body;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "{uri} never read {what}: {body}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// **A plane the server cannot reach is a banner on its agent's own page
/// alone, and a status on its rows** (Spec 2.14; the operator's walk of
/// 2026-12-10): gate-con never connected shows "turns unavailable,
/// gate-con down" on karl's page, which re-fetches it as karl's, and on no
/// page about no one agent; karl's row on the Agents list reads
/// "gate-con down", then "connected" once gate-con is admitted, "admin-con
/// down" once admin-con is cut, and "not connected" once both are, as the
/// register reads it to the admin; the fragment
/// says admin-con's banner and clears once it is admitted again. A person
/// holding no grant sees none of it, and a page from before the scoping,
/// re-fetching without an agent, draws no banner.
///
/// Perturbations (measured 2026-12-10): drop the grant scoping of the
/// unavailable planes, and a person holding no grant sees karl's banners;
/// draw every granted agent's banners on an agent's page, and jane's page
/// carries karl's; read "not connected" as "connected", and the row with neither
/// plane connected reads connected.
#[tokio::test]
async fn an_unreachable_plane_is_a_banner_on_its_agents_page_and_a_status_on_its_rows() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (_, dan) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let karl_page = format!("/agents/{}", o.karl);
    let banners = format!("/availability?agent={}", o.karl);
    let (_, _, page) = send_as(&o.rig.app, "GET", "/passkeys", None, &o.bea_session).await;
    assert!(
        !page.contains("unavailable") && !page.contains("id=\"availability\""),
        "no banner on a page about no one agent: {page}"
    );
    let (_, _, page) = send_as(&o.rig.app, "GET", &karl_page, None, &o.bea_session).await;
    assert!(
        page.contains("box-a/karl</a>: turns unavailable, gate-con down (never connected)"),
        "{page}"
    );
    assert!(
        page.contains(&format!("hx-get=\"{banners}\" hx-trigger=\"every 15s\"")),
        "the page re-fetches its own agent's banners: {page}"
    );
    assert!(!page.contains("admin-con down"), "{page}");
    // Another agent's page carries its own banners, and never karl's.
    let (jane, _) = o.rig.register(&o.ada_session, "box-b", "jane").await;
    let granted = host::grant_add(&s, &o.bea, "observer", Some(&jane), None).await;
    assert!(granted.ok, "{}", granted.value);
    let jane_page = format!("/agents/{jane}");
    let (_, _, page) = send_as(&o.rig.app, "GET", &jane_page, None, &o.bea_session).await;
    assert!(
        page.contains("box-b/jane</a>: agent unavailable, admin-con down"),
        "{page}"
    );
    assert!(
        !page.contains("box-a/karl</a>:"),
        "not karl's banner: {page}"
    );
    let app = o.rig.app.clone();
    let bea = o.bea_session.clone();
    let ada = o.ada_session.clone();
    // karl's row on a list, from its label to the row's end.
    let karls = |b: &str| -> String {
        let from = b.find("box-a/karl").unwrap_or(b.len());
        let rest = &b[from..];
        rest[..rest.find("</tr>").unwrap_or(rest.len())].to_owned()
    };
    let row = |b: &str, word: &str, hue: &str| {
        karls(b).contains(&format!("<span class=\"status {hue}\">{word}</span>"))
    };
    let (_, _, list) = send_as(&app, "GET", "/agents", None, &bea).await;
    assert!(row(&list, "gate-con down", "hold"), "{list}");
    assert!(
        list.contains("box-b/jane</a>") && !row(&list, "not connected", "hold"),
        "jane not connected, karl otherwise: {list}"
    );
    let (_, _, theirs) = send_as(&app, "GET", &banners, None, &dan).await;
    assert!(!theirs.contains("unavailable"), "{theirs}");
    let (_, _, unscoped) = send_as(&app, "GET", "/availability", None, &bea).await;
    assert!(!unscoped.contains("unavailable"), "{unscoped}");
    let (status, _, _) = send_as(&app, "GET", "/availability?agent=karl", None, &bea).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // On a Workbench page of the agent being made a gate-con never yet
    // connected draws none (the Load step says it), and only that one.
    let making = format!("{banners}&making=true");
    let (_, _, quiet) = send_as(&app, "GET", &making, None, &bea).await;
    assert!(!quiet.contains("unavailable"), "{quiet}");
    let janes = format!("/availability?agent={jane}&making=true");
    let (_, _, quiet) = send_as(&app, "GET", &janes, None, &bea).await;
    assert!(quiet.contains("admin-con down"), "{quiet}");
    assert!(!quiet.contains("gate-con down"), "{quiet}");

    let gate = dial_gate(&o).await;
    wait_body(&app, &bea, &banners, "the gate banner gone", |b| {
        !b.contains("gate-con down")
    })
    .await;
    wait_body(&app, &bea, "/agents", "karl connected", |b| {
        row(b, "connected", "ok")
    })
    .await;
    let Operated {
        rig,
        admin_config,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    let down = wait_body(&app, &bea, &banners, "admin-con down", |b| {
        b.contains("box-a/karl</a>: agent unavailable, admin-con down (since ")
    })
    .await;
    assert!(!down.contains("<html"), "a fragment: {down}");
    wait_body(&app, &bea, "/agents", "karl's admin-con down", |b| {
        row(b, "admin-con down", "hold")
    })
    .await;
    let (status, _, theirs) = send_as(&app, "GET", &banners, None, &dan).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!theirs.contains("unavailable"), "{theirs}");
    drop(gate);
    wait_body(&app, &bea, &making, "a gate-con that had connected", |b| {
        b.contains("gate-con down")
    })
    .await;
    wait_body(&app, &bea, "/agents", "karl not connected", |b| {
        row(b, "not connected", "hold") && karls(b).contains("</span> last heard 20")
    })
    .await;
    // The register says the same of the row, to the admin.
    let (_, _, register) = send_as(&app, "GET", "/admin/agents", None, &ada).await;
    assert!(row(&register, "not connected", "hold"), "{register}");
    // And its own page says what of it is not known, on the page and in the
    // fragment that it reads again.
    for uri in [karl_page.clone(), format!("{karl_page}/run")] {
        let (_, _, page) = send_as(&app, "GET", &uri, None, &bea).await;
        assert!(
            page.contains("<tr><th>Now</th><td><span class=\"status hold\">not connected</span> Its machine is off, or cannot be reached, or its connectors do not run. Weaver Web cannot tell which."),
            "{uri}: {page}"
        );
    }
    let again = admitted_admin(&admin_config, &["show"]).await;
    wait_body(&app, &bea, &banners, "the admin banner gone", |b| {
        !b.contains("admin-con down")
    })
    .await;
    drop((again, rig));
}

/// **The agent's connectors as the listener knows them, re-fetched by its
/// page**: "last heard" counts up while admin-con sends nothing and falls
/// back when it sends a heartbeat, then reads "admin-con down" once the
/// link is cut, each by the fragment alone; a person holding no grant is
/// answered as for an unknown agent.
///
/// Perturbation: drop the grant check from the fragment, and a person
/// holding no grant reads karl's connectors.
#[tokio::test]
async fn the_agents_connectors_show_last_heard_and_the_cut() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (_, dan) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let uri = format!("/agents/{}/availability", o.karl);
    let (app, bea) = (o.rig.app.clone(), o.bea_session.clone());
    let (_, _, first) = send_as(&app, "GET", &uri, None, &bea).await;
    // **Each connector's status is a mark whose word says it**, the hue
    // never alone. Perturbation: render the hue's class without the word,
    // and these fail.
    assert!(
        first.contains(
            r#"<th>admin-con</th><td><span class="status ok">connected</span> <span class="note read">last heard"#
        ),
        "{first}"
    );
    assert!(
        first.contains(
            r#"<th>gate-con</th><td><span class="status hold">not connected</span> <span class="note read">turns unavailable, gate-con down, never connected"#
        ),
        "{first}"
    );
    let (_, _, page) = send_as(&app, "GET", &format!("/agents/{}", o.karl), None, &bea).await;
    assert!(page.contains(&format!("hx-get=\"{uri}\"")), "{page}");
    assert!(page.contains("/assets/surfaces/htmx.min.js"), "{page}");
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let (_, _, quiet) = send_as(&app, "GET", &uri, None, &bea).await;
    assert!(
        quiet.contains("last heard 2 s ago") || quiet.contains("last heard 3 s ago"),
        "{quiet}"
    );
    o.admin_con.send(FromClient::Heartbeat).await;
    wait_body(&app, &bea, &uri, "last heard again", |b| {
        b.contains("last heard 0 s ago")
    })
    .await;
    let (status, _, theirs) = send_as(&app, "GET", &uri, None, &dan).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{theirs}");
    let Operated { rig, admin_con, .. } = o;
    drop(admin_con);
    wait_body(&app, &bea, &uri, "admin-con down", |b| {
        b.contains(
            r#"<th>admin-con</th><td><span class="status hold">not connected</span> <span class="note read">agent unavailable, admin-con down since "#,
        )
    })
    .await;
    drop(rig);
}

/// **An appliance that is too old shows one line, and nothing is asked of it**
/// (Spec 8): the agent is listed and its page stands, its admin-con's line says
/// to update the appliance, and a verb is refused.
///
/// Perturbation: say the line of a connector that is down, and nobody is told
/// what to do.
#[tokio::test]
async fn an_appliance_that_is_too_old_is_told_to_be_updated() {
    let Some(o) = operated(&["show", "load"]).await else {
        return;
    };
    let Operated {
        rig,
        karl,
        admin_config,
        bea_session: bea,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    down(&rig, &karl, Plane::Admin).await;
    let mut older = Connector::dial_saying(&admin_config, &["show", "load"], None, None).await;
    let answer = older.recv().await;
    assert!(
        matches!(answer, Some(ToClient::Refusal { .. })),
        "{answer:?}"
    );
    let uri = format!("/agents/{karl}/availability");
    let line = "its appliance is older than this server takes: update the appliance";
    let (_, _, said) = send_as(&rig.app, "GET", &uri, None, &bea).await;
    assert_eq!(said.matches(line).count(), 1, "{said}");
    let (status, _, page) = send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &bea).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page.matches(line).count(), 1, "{page}");
    let (status, _) = crate::verbs_tests::refused(&rig, &bea, &karl, "load").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);

    drop(readmitted_admin(&admin_config, &["show", "load"]).await);
    let (_, _, said) = send_as(&rig.app, "GET", &uri, None, &bea).await;
    assert!(!said.contains(line), "{said}");
}

/// **A re-fetch is not the person's use**: the fragments leave a session's
/// last use as it was, so an open tab never holds an idle session open;
/// a page refreshes it.
///
/// Perturbation: refresh the last use at a background read, and the poll
/// moves it.
#[tokio::test]
async fn a_poll_leaves_the_sessions_last_use_as_it_was() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let pool = &o.rig.store().pool;
    sqlx::query(
        "UPDATE session SET last_used_at = now() - interval '10 minutes' WHERE person_id = $1",
    )
    .bind(&o.bea)
    .execute(pool)
    .await
    .unwrap();
    let last = || async {
        sqlx::query_scalar::<_, chrono::DateTime<chrono::Utc>>(
            "SELECT max(last_used_at) FROM session WHERE person_id = $1",
        )
        .bind(&o.bea)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let before = last().await;
    for uri in [
        "/availability".to_owned(),
        format!("/agents/{}/availability", o.karl),
        format!("/agents/{}/run", o.karl),
    ] {
        let (status, _, _) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
    }
    assert_eq!(last().await, before, "a poll moved the last use");
    let (status, _, _) = send_as(&o.rig.app, "GET", "/availability", None, "no-such-bearer").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "an ended session's poll");
    send_as(&o.rig.app, "GET", "/agents", None, &o.bea_session).await;
    assert!(last().await > before, "a page refreshes it");
}

/// **An answer refused at the door leaves its act's outcome unknown, and
/// raises its alert**: admin-con answers bea's `load` naming another verb,
/// the server refuses it as malformed and closes, and the `load` is an
/// `unknown` alert naming its first record, beside the lost contact. The
/// same on the gate plane, a turn answered with both a close and a fault.
///
/// Perturbation: leave the refused answer's ask out of the teardown's
/// drain, and only the lost contact stands.
#[tokio::test]
async fn an_answer_refused_at_the_door_raises_its_acts_unknown() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let asked = ask(&o.rig, &o.bea_session, &o.karl, "load");
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "load");
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answered("stop", json!({"kind": "state", "state": "idle"}))),
            error: None,
        })
        .await;
    let found = wait_alerts(&o.rig, &o.karl, "the load's unknown", |a| {
        a.iter().any(|x| x.kind == "unknown" && x.subject == "load")
    })
    .await;
    let load = found
        .iter()
        .find(|x| x.kind == "unknown" && x.subject == "load")
        .unwrap();
    assert!(
        load.first_record
            .as_deref()
            .is_some_and(|f| f.starts_with("au-")),
        "{load:#?}"
    );
    assert!(
        found
            .iter()
            .any(|x| x.kind == "lost_contact" && x.subject == "admin"),
        "{found:#?}"
    );
    let _ = asked.await.unwrap();

    let placed = place(&o.rig, &o.bea_session, &o.karl, "a turn of the test's");
    let (id, _) = take_turn(&mut gate).await;
    gate.send(FromClient::Turn {
        id,
        close: Some(close("answered", Some("an answer"), None, Some("stop"))),
        error: Some(TurnFault {
            kind: "busy".into(),
            message: "both at once".into(),
        }),
    })
    .await;
    let found = wait_alerts(&o.rig, &o.karl, "the turn's unknown", |a| {
        a.iter().any(|x| x.kind == "unknown" && x.subject == "turn")
    })
    .await;
    let turn = found
        .iter()
        .find(|x| x.kind == "unknown" && x.subject == "turn")
        .unwrap();
    assert!(
        turn.first_record
            .as_deref()
            .is_some_and(|f| f.starts_with("au-")),
        "{turn:#?}"
    );
    assert!(
        found
            .iter()
            .any(|x| x.kind == "lost_contact" && x.subject == "gate"),
        "{found:#?}"
    );
    let _ = placed.await.unwrap();
}

/// The row's load state set as if admin's word had landed, with a
/// transition beside it where `moving`.
async fn stand(rig: &Rig, karl: &str, state: Option<&str>, moving: bool) {
    sqlx::query(
        "UPDATE agent SET load_state = $2, in_transition_at = \
         CASE WHEN $3 THEN now() END WHERE agent_id = $1",
    )
    .bind(karl)
    .bind(state)
    .bind(moving)
    .execute(&rig.store().pool)
    .await
    .unwrap();
}

/// The teardown of a plane's connection, waited for on the row.
async fn down(rig: &Rig, karl: &str, plane: Plane) {
    let id: AgentId = karl.parse().unwrap();
    for _ in 0..500 {
        let row = rig.store().agent(&id).await.unwrap().unwrap();
        let up = match plane {
            Plane::Admin => row.admin.connected,
            Plane::Gate => row.gate.connected,
        };
        if !up {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{plane} still connected");
}

/// An answer of admin's to an ask, from the fake admin-con.
async fn say(c: &mut Connector, id: u64, verb: &str, object: serde_json::Value, exit: i32) {
    c.send(FromClient::Verb {
        id,
        outcome: Some(answer(verb, object, exit)),
        error: None,
    })
    .await;
}

/// The one `lost_contact` alert on `plane`, once it counts `count` losses,
/// and never more.
async fn losses(rig: &Rig, karl: &str, plane: &str, count: i32, what: &str) {
    let one = |a: &Alert| a.kind == "lost_contact" && a.subject == plane;
    let found = wait_alerts(rig, karl, what, |a| {
        a.iter().any(|x| one(x) && x.occurrences >= count)
    })
    .await;
    let counted: Vec<_> = found.iter().filter(|a| one(a)).collect();
    assert_eq!(counted.len(), 1, "{what}: {found:#?}");
    assert_eq!(counted[0].occurrences, count, "{what}");
}

/// The trace's door opening, as a run's start opens it.
fn door_opened() -> FromClient {
    FromClient::Door {
        open: true,
        wall_ms: chrono::Utc::now().timestamp_millis() as u64,
    }
}

/// **Contact lost with an agent at rest raises nothing** (Spec 2.14; the
/// Planner's answer of 2026-12-30), on either plane, gate-con's a moment
/// after admin-con's too, and after a `load` that admin refused. The one
/// worker applies in order and the last loss is a loud one, a `load` in
/// flight, whose own `unknown` is raised after it, so once that stands every
/// loss before it was applied, and the count is exact.
///
/// Perturbations (measured 2026-12-30): raise each loss, and the agent at
/// rest raises; read no present reading, and gate-con's loss after
/// admin-con's is silent under the `load` that is loud here; pass over a
/// refusal, and the loss after the refused `load` raises.
#[tokio::test]
async fn contact_lost_with_an_agent_at_rest_raises_nothing() {
    let Some(o) = operated(&["show", "load"]).await else {
        return;
    };
    let gate = dial_gate(&o).await;
    let Operated {
        rig,
        karl,
        admin_config,
        gate_config,
        admin_con,
        bea_session,
        ..
    } = o;
    stand(&rig, &karl, Some("unloaded"), false).await;
    drop(gate);
    down(&rig, &karl, Plane::Gate).await;
    let gate = Connector::redial(&gate_config, &[], false).await;
    drop(admin_con);
    down(&rig, &karl, Plane::Admin).await;
    drop(gate);
    down(&rig, &karl, Plane::Gate).await;

    let mut c = readmitted_admin(&admin_config, &["show", "load"]).await;
    stand(&rig, &karl, Some("unloaded"), false).await;
    let asked = ask(&rig, &bea_session, &karl, "load");
    let (id, _, _) = take_verb(&mut c).await;
    say(&mut c, id, "load", json!({"kind": "not_ready"}), 1).await;
    let _ = asked.await.unwrap();
    drop(c);
    down(&rig, &karl, Plane::Admin).await;

    let mut c = readmitted_admin(&admin_config, &["show", "load"]).await;
    stand(&rig, &karl, Some("unloaded"), false).await;
    let asked = ask(&rig, &bea_session, &karl, "load");
    let _ = take_verb(&mut c).await;
    drop(c);
    let _ = asked.await.unwrap();
    let found = wait_alerts(&rig, &karl, "the load's unknown", |a| {
        a.iter().any(|x| x.kind == "unknown" && x.subject == "load")
    })
    .await;
    let lost: Vec<_> = found
        .iter()
        .filter(|a| a.kind == "lost_contact")
        .map(|a| (a.subject.as_str(), a.occurrences))
        .collect();
    assert_eq!(lost, [("admin", 1)], "{found:#?}");
}

/// **Contact lost raises its alert wherever the agent may be up** (Spec
/// 2.14): loaded; in transition; a state never read; and the row reading
/// `unloaded` where that is not known to be so: a `load` answered whose
/// state no `show` has read, an admission whose `show` did not answer, a
/// ceiling that grants no `show`, admin's word that could not be written,
/// the trace's door just opened, gate-con lost while admin-con runs a
/// `load`, a `show` that went before the `load`, a teardown the store
/// did not take, and a `replay` on its way. Each loss is counted once and every one is loud, so a count is
/// reached by its own loss alone.
///
/// Perturbations (measured 2026-12-30): take the row alone for the present
/// reading, count no `load` or no `replay`, let the door's opening or the failed write leave
/// the reading, order a `show` and a `load` by when they were asked, forget
/// that admin-con left where its teardown was not written, or read a
/// transition or a state never read as at rest, and
/// the loss of each goes unsaid.
#[tokio::test]
async fn contact_lost_where_the_agent_may_be_up_is_raised() {
    let Some(o) = operated(&["show", "load"]).await else {
        return;
    };
    let gate = dial_gate(&o).await;
    let Operated {
        rig,
        karl,
        admin_config,
        admin_con,
        bea_session,
        ..
    } = o;
    let both = ["show", "load"];
    let rest = Some("unloaded");

    // Loaded, in transition, never read.
    let mut c = admin_con;
    for (count, state, moving) in [(1, Some("idle"), false), (2, rest, true), (3, None, false)] {
        stand(&rig, &karl, state, moving).await;
        drop(c);
        losses(&rig, &karl, "admin", count, &format!("{state:?} {moving}")).await;
        c = readmitted_admin(&admin_config, &both).await;
    }

    // gate-con lost while admin-con runs a load, then the load answered and
    // no `show` after it.
    stand(&rig, &karl, rest, false).await;
    let asked = ask(&rig, &bea_session, &karl, "load");
    let (id, _, _) = take_verb(&mut c).await;
    drop(gate);
    losses(&rig, &karl, "gate", 1, "gate-con lost during a load").await;
    say(&mut c, id, "load", json!({"kind": "loaded"}), 0).await;
    let _ = asked.await.unwrap();
    drop(c);
    losses(&rig, &karl, "admin", 4, "a load answered").await;

    // An admission whose `show` did not answer.
    let mut c = Connector::redial(&admin_config, &both, false).await;
    let _ = take_verb(&mut c).await;
    drop(c);
    losses(&rig, &karl, "admin", 5, "the admission's show unanswered").await;

    // A ceiling that grants no `show`.
    drop(readmitted_admin(&admin_config, &["load"]).await);
    losses(&rig, &karl, "admin", 6, "no show granted").await;

    // Admin's word that the agent is up, which the store did not take.
    let mut c = readmitted_admin(&admin_config, &both).await;
    stand(&rig, &karl, rest, false).await;
    let (listener, id) = (rig.listener.clone(), karl.parse::<AgentId>().unwrap());
    let shown = tokio::spawn(async move { listener.verb(&id, "show").await });
    let (id, _, _) = take_verb(&mut c).await;
    rig.listener.fail_next_land();
    let up = json!({"kind": "state", "state": "idle"});
    say(&mut c, id, "show", up, 0).await;
    let _ = shown.await.unwrap();
    losses(&rig, &karl, "admin", 7, "a state that was not written").await;

    // The trace's door opened, as a run's start opens it.
    let mut c = readmitted_admin(&admin_config, &both).await;
    stand(&rig, &karl, rest, false).await;
    c.send(door_opened()).await;
    let _ = take_verb(&mut c).await;
    drop(c);
    losses(&rig, &karl, "admin", 8, "the door opened").await;

    // The same, where the store does not take the door's own write.
    let mut c = readmitted_admin(&admin_config, &both).await;
    stand(&rig, &karl, rest, false).await;
    for sql in [
        "CREATE FUNCTION no_door() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'the test refuses this write'; END $$",
        "CREATE TRIGGER no_door BEFORE UPDATE OF trace_door ON agent \
         FOR EACH ROW EXECUTE FUNCTION no_door()",
    ] {
        sqlx::query(sql).execute(&rig.store().pool).await.unwrap();
    }
    c.send(door_opened()).await;
    losses(&rig, &karl, "admin", 9, "the door opened, unwritten").await;
    drop(c);
    sqlx::query("DROP TRIGGER no_door ON agent")
        .execute(&rig.store().pool)
        .await
        .unwrap();

    // A `show` that went before the `load`, though it was asked after it.
    let mut c = readmitted_admin(&admin_config, &both).await;
    stand(&rig, &karl, rest, false).await;
    let (reached, release) = rig.listener.pause_ask_at(AskPoint::UnderHold);
    let asked = ask(&rig, &bea_session, &karl, "load");
    reached.notified().await;
    let (listener, id) = (rig.listener.clone(), karl.parse::<AgentId>().unwrap());
    let shown = tokio::spawn(async move { listener.verb(&id, "show").await });
    let (id, verb, _) = take_verb(&mut c).await;
    assert_eq!(verb, "show");
    let down = json!({"kind": "state", "state": "unloaded"});
    say(&mut c, id, "show", down, 0).await;
    let _ = shown.await.unwrap();
    release.notify_one();
    let (_, verb, _) = take_verb(&mut c).await;
    assert_eq!(verb, "load");
    drop(c);
    losses(&rig, &karl, "admin", 10, "a show that went before the load").await;
    let _ = asked.await.unwrap();

    // A teardown the store did not take: raised, and admin-con is gone, so
    // the reading grows old from there.
    let c = readmitted_admin(&admin_config, &both).await;
    stand(&rig, &karl, rest, false).await;
    let id = karl.parse::<AgentId>().unwrap();
    assert!(rig.listener.at_rest(&id, Duration::ZERO));
    rig.listener.fail_next_teardown();
    drop(c);
    losses(&rig, &karl, "admin", 11, "a teardown that was not written").await;
    assert!(!rig.listener.at_rest(&id, Duration::ZERO));

    // A replay loads the agent too.
    let c = readmitted_admin(&admin_config, &both).await;
    stand(&rig, &karl, rest, false).await;
    rig.listener.went(&id, "replay");
    drop(c);
    losses(&rig, &karl, "admin", 12, "a replay on its way").await;
}

/// **A plane's loss is ordered before the restoration that follows it**:
/// admin-con is cut, its teardown held after the row is released, and a
/// new admin-con admitted in that gap; the lost-contact alert ends
/// restored, the loss having been raised where the entry came out.
///
/// Perturbation: raise the loss after the teardown, and the restoration
/// is applied to no alert first and the loss raised unrestored after it.
#[tokio::test]
async fn a_loss_is_ordered_before_the_restoration_after_it() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let (reached, release) = o.rig.listener.pause_ask_at(AskPoint::AfterTeardown);
    let Operated {
        rig,
        karl,
        admin_config,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    reached.notified().await;
    let again = admitted_admin(&admin_config, &["show"]).await;
    release.notify_one();
    let found = wait_alerts(&rig, &karl, "the loss restored", |a| {
        a.iter()
            .any(|x| x.kind == "lost_contact" && x.restored_at.is_some())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let found = if found.len() == 1 {
        alerts(&rig, &karl).await
    } else {
        found
    };
    assert!(
        found
            .iter()
            .filter(|x| x.kind == "lost_contact")
            .all(|x| x.restored_at.is_some()),
        "{found:#?}"
    );
    drop(again);
}
