//! **The trace's state, the operator's two settings and the trace store's
//! page** (`src/surfaces/trace_settings.rs`; Spec 7.11; D2 of the catch's
//! settings): the agent page's state line and what the agent's service
//! last answered; a person's change in the admin writes' order, answered
//! with the service's answer; the runs and breaks on a page of their own;
//! and a load the service refused said in Weaver Web's words. Each test
//! runs on a store of its own with a real listener and a fake admin-con. No
//! name is a real one.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::{form, send_as, signed_in};
use crate::agents_tests::Connector;
use crate::host;
use crate::link::admin_service::{OnFull, TraceFull};
use crate::link::frames::{FromClient, ToClient};
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::verbs_tests::{Operated, answer, ask, operated, take_verb};

const UNKNOWN: &str = "ag-0123456789abcdef";
const MIB: u64 = 1_048_576;

/// The service's answer kept on karl's row, as D1's landing writes it.
async fn answered(o: &Operated, on_full: OnFull, buffer: u64, ceiling: u64) {
    answered_on(o.rig.store(), &o.karl, on_full, buffer, ceiling).await;
}

async fn answered_on(
    s: &crate::store::Store,
    karl: &str,
    on_full: OnFull,
    buffer: u64,
    ceiling: u64,
) {
    let id: AgentId = karl.parse().unwrap();
    s.trace_asked(&id, "au-0000000000000001").await.unwrap();
    s.trace_answered(
        &id,
        "au-0000000000000001",
        &TraceFull {
            on_full,
            buffer,
            ceiling,
        },
    )
    .await
    .unwrap();
}

/// bea's view of karl's page.
async fn page(o: &Operated, session: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    page
}

/// A change posted from the page.
async fn post(
    o: &Operated,
    session: &str,
    setting: &str,
    fields: &[(&str, &str)],
) -> (StatusCode, String) {
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/trace/{setting}", o.karl),
        Some(form(fields)),
        session,
    )
    .await;
    (status, body)
}

/// The audit's records of the settings' action on karl, in the order
/// written: each refusal's reason, and each outcome; a first record
/// carries neither.
async fn records(o: &Operated) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT refusal, outcome FROM audit WHERE action = 'trace_setting' \
         AND target_id = $1 ORDER BY at, audit_id",
    )
    .bind(&o.karl)
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **The state line says why the trace is not caught, and the settings as
/// the service last answered them, dated**, with the operator's value where
/// it differs and waits; under `hold` while nothing is taken the unload's
/// risk is said beside the setting and beside the verbs; the forms are an
/// operator holder's alone.
///
/// Perturbation: draw the store's values as what stands. The page then
/// says the operator's `mark_gap` and 48 MiB as the answer, and the test
/// fails on the service's `hold`. And draw the risk beside the verbs
/// whatever they offer: the observer's page then says it twice.
#[tokio::test]
async fn the_page_says_the_trace_state_and_the_services_answer() {
    let Some(o) = operated(&["show", "unload"]).await else {
        return;
    };
    // Before any answer: the service's own start, and no catch.
    o.rig.listener.catch_nothing();
    let before = page(&o, &o.bea_session).await;
    for said in [
        "Trace store",
        "not caught",
        "the server&#39;s catch is not open",
        "not yet answered: the agent&#39;s service starts every agent at hold",
    ] {
        assert!(before.contains(said), "{said}: {before}");
    }
    answered(&o, OnFull::Hold, 64 * MIB, 64 * MIB).await;
    sqlx::query(
        "UPDATE trace.setting SET on_full = 'mark_gap', buffer = $2, version = 1, \
         set_by = $3, set_at = now(), set_record = 'au-0000000000000002' WHERE agent_id = $1",
    )
    .bind(&o.karl)
    .bind((48 * MIB) as i64)
    .bind(&o.bea)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let id: AgentId = o.karl.parse().unwrap();
    o.rig
        .store()
        .trace_asked(&id, "au-0000000000000003")
        .await
        .unwrap();
    o.rig
        .store()
        .trace_refused(&id, "au-0000000000000003", "buffer_refused", Some(40 * MIB))
        .await
        .unwrap();
    let now = page(&o, &o.bea_session).await;
    for said in [
        "hold: the agent takes no new turn until room returns, read ",
        "67108864 bytes (64 MiB) for the next run, of a ceiling of 67108864 bytes (64 MiB)",
        "the operator&#39;s: mark_gap",
        "the operator&#39;s: 50331648 bytes (48 MiB)",
        "the agent&#39;s service refused the size: its ceiling is 41943040 bytes (40 MiB); the size in force stays 67108864 bytes (64 MiB)",
        "The operator's values wait for the next opening of the trace connection",
        "/agents/".to_owned().as_str(),
    ] {
        assert!(now.contains(said), "{said}: {now}");
    }
    assert!(
        now.contains(&format!("/agents/{}/trace/store", o.karl)),
        "{now}"
    );
    let risk = "an unload can lose the run&#39;s last records";
    assert_eq!(
        now.matches(risk).count(),
        2,
        "beside the setting and beside the verbs: {now}"
    );
    assert!(now.contains(&format!("action=\"/agents/{}/trace/on-full\"", o.karl)));
    assert!(now.contains(&format!("action=\"/agents/{}/trace/buffer\"", o.karl)));
    assert!(
        now.contains("from 33554432 to the ceiling, 67108864"),
        "{now}"
    );

    // **An observer reads the state and no form.**
    let s = o.rig.store();
    let (cal, cal_session) = signed_in(&o.rig.app, s, &mut authenticator(), "cal").await;
    assert!(
        host::grant_add(s, &cal, "observer", Some(&o.karl), None)
            .await
            .ok
    );
    let observed = page(&o, &cal_session).await;
    assert!(
        observed.contains("the operator&#39;s: mark_gap"),
        "{observed}"
    );
    assert!(!observed.contains("/trace/on-full") && !observed.contains("/trace/buffer"));
    assert_eq!(
        observed.matches(risk).count(),
        1,
        "beside the setting alone, since no unload is offered an observer: {observed}"
    );

    // **Under mark_gap in force no risk is said.**
    answered(&o, OnFull::MarkGap, 64 * MIB, 64 * MIB).await;
    let marked = page(&o, &o.bea_session).await;
    assert!(!marked.contains(risk), "{marked}");
}

/// **A change is refused in the admin writes' order** (Spec 7.11, 2.13):
/// the form first (400), then the grant, none answered exactly as an
/// unknown agent and an observer 403, each one refusal record; the value's
/// bounds (422) before any record, a size refused while no ceiling was
/// answered; a stale version 409 after its first record. A change that goes
/// through moves the row, and where no admin-con states the feed it says
/// the setting waits.
///
/// Perturbation: judge the size after the first record is written. The
/// refused size then leaves a record, and the count of records fails.
#[tokio::test]
async fn a_change_is_refused_in_the_admin_writes_order() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let s = &o.rig.store().clone();
    let (status, _) = post(
        &o,
        &o.bea_session,
        "on-full",
        &[("version", "x"), ("on_full", "hold")],
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(&o, &o.bea_session, "buffer", &[("version", "0")]).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a form carrying no setting"
    );
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        "/agents/box-a%2Fkarl/trace/on-full",
        Some(form(&[("version", "0"), ("on_full", "hold")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        records(&o).await.is_empty(),
        "nothing recorded of a malformed form"
    );

    // No grant: as an unknown agent, one refusal record.
    let (dan, dan_session) = signed_in(&o.rig.app, s, &mut authenticator(), "dan").await;
    let _ = dan;
    let unknown = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{UNKNOWN}/trace/on-full"),
        Some(form(&[("version", "0"), ("on_full", "hold")])),
        &dan_session,
    )
    .await;
    let (status, body) = post(
        &o,
        &dan_session,
        "on-full",
        &[("version", "0"), ("on_full", "hold")],
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, unknown.2, "identical to an unknown agent's");
    // An observer: 403, one refusal record.
    let (cal, cal_session) = signed_in(&o.rig.app, s, &mut authenticator(), "cal").await;
    assert!(
        host::grant_add(s, &cal, "observer", Some(&o.karl), None)
            .await
            .ok
    );
    let (status, _) = post(
        &o,
        &cal_session,
        "on-full",
        &[("version", "0"), ("on_full", "hold")],
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let refusals = records(&o).await;
    assert_eq!(
        refusals,
        vec![
            (Some("no grant on the agent".to_owned()), None),
            (
                Some("only a person holding operator on the agent sets its trace".to_owned()),
                None
            ),
        ]
    );

    // The bounds, before any record.
    for (setting, fields, why) in [
        (
            "on-full",
            vec![("version", "0"), ("on_full", "sometimes")],
            "hold or mark_gap",
        ),
        (
            "buffer",
            vec![("version", "0"), ("buffer", "40000000")],
            "has not yet named its ceiling",
        ),
    ] {
        let (status, body) = post(&o, &o.bea_session, setting, &fields).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(body.contains(why), "{why}: {body}");
    }
    answered(&o, OnFull::Hold, 64 * MIB, 64 * MIB).await;
    for size in ["33554431", "67108865", "48 MiB", "-1"] {
        let (status, body) = post(
            &o,
            &o.bea_session,
            "buffer",
            &[("version", "0"), ("buffer", size)],
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{size}: {body}");
    }
    assert_eq!(
        records(&o).await.len(),
        2,
        "no record of a value out of its bounds"
    );

    // Through: the row moves, and with no admin-con connected the setting
    // waits, said in the pane drawn again.
    o.admin_con.shut().await;
    let id: AgentId = o.karl.parse().unwrap();
    let by = tokio::time::Instant::now() + Duration::from_secs(5);
    while s.agent(&id).await.unwrap().unwrap().admin.connected {
        assert!(tokio::time::Instant::now() < by, "admin-con never left");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, _, body) = htmx(
        &o.rig.app,
        &format!("/agents/{}/trace/on-full", o.karl),
        &form(&[("version", "0"), ("on_full", "mark_gap")]),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains("waits for the next opening of the trace connection"),
        "{body}"
    );
    let row = s.trace_setting(&id).await.unwrap().unwrap();
    assert_eq!(
        (row.on_full, row.buffer, row.version),
        (Some(OnFull::MarkGap), None, 1)
    );
    assert_eq!(row.set_by.as_deref(), Some(o.bea.as_str()));
    // A post made without htmx: 303 to the agent's page.
    let (status, headers, _) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/trace/buffer", o.karl),
        Some(form(&[("version", "1"), ("buffer", "50331648")])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(
        headers.get(axum::http::header::LOCATION).unwrap(),
        &format!("/agents/{}", o.karl)
    );
    let row = s.trace_setting(&id).await.unwrap().unwrap();
    assert_eq!(
        (row.on_full, row.buffer, row.version),
        (Some(OnFull::MarkGap), Some(48 * MIB), 2),
        "a size's change keeps the other setting"
    );
    // A stale version: 409 after its first record, which names the failure.
    let (status, body) = post(
        &o,
        &o.bea_session,
        "buffer",
        &[("version", "1"), ("buffer", "")],
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let after = records(&o).await;
    assert_eq!(
        after.len(),
        8,
        "two refusals, then each change's first and outcome: {after:?}"
    );
    let outcomes: Vec<_> = after
        .iter()
        .filter_map(|(_, outcome)| outcome.as_deref())
        .collect();
    assert_eq!(
        outcomes,
        ["ok", "ok", "failed"],
        "the stale change failed: {after:?}"
    );
    // A cleared size, at the version read.
    let (status, _) = post(
        &o,
        &o.bea_session,
        "buffer",
        &[("version", "2"), ("buffer", "")],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let row = s.trace_setting(&id).await.unwrap().unwrap();
    assert_eq!((row.buffer, row.version), (None, 3));
}

/// **A change is answered with the service's answer within the page's
/// wait** (Spec 7.11): the server asks `trace_full` of the admin-con that
/// stated the feed, with the store's values, and the page draws the answer;
/// through htmx in the pane that asked.
///
/// Perturbation: answer the page before the ask, saying it was stored. No
/// `trace_full` is then asked of the connection, and the test fails waiting
/// for it.
#[tokio::test]
async fn a_change_is_answered_with_the_services_answer() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    drop(o.admin_con);
    // Dialed again, stating the feed.
    let by = tokio::time::Instant::now() + Duration::from_secs(5);
    let mut con = loop {
        let mut con = Connector::dial_feeding(&o.admin_config, &["show"]).await;
        match con.recv().await {
            Some(ToClient::HelloAnswer { .. }) => break con,
            Some(ToClient::Refusal { reason }) if tokio::time::Instant::now() < by => {
                tracing::debug!("refused {reason:?}, dialed again");
                tokio::time::sleep(Duration::from_millis(20)).await
            }
            other => panic!("expected the hello's answer, got {other:?}"),
        }
    };
    // The opening's show, answered.
    let show = loop {
        match con.recv().await {
            Some(ToClient::Verb { id, verb, .. }) if verb == "show" => break id,
            Some(_) => {}
            None => panic!("no show at the opening"),
        }
    };
    con.send(FromClient::Verb {
        id: show,
        outcome: Some(answer("show", json!({"kind": "state", "state": "idle"}), 0)),
        error: None,
    })
    .await;
    answered_on(o.rig.store(), &o.karl, OnFull::Hold, 64 * MIB, 64 * MIB).await;
    let id: AgentId = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while !o.rig.listener.admitted(&id) {
        assert!(
            tokio::time::Instant::now() < until,
            "the feed connection was never ready"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (app, session, uri) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        format!("/agents/{}/trace/on-full", o.karl),
    );
    let posted = tokio::spawn(async move {
        htmx(
            &app,
            &uri,
            &form(&[("version", "0"), ("on_full", "mark_gap")]),
            &session,
        )
        .await
    });
    let (ask, on_full, buffer) = loop {
        match con.recv().await {
            Some(ToClient::TraceFull {
                id,
                on_full,
                buffer,
            }) => break (id, on_full, buffer),
            Some(_) => {}
            None => panic!("no trace_full asked"),
        }
    };
    assert_eq!(
        (on_full, buffer),
        (Some(OnFull::MarkGap), Some(64 * MIB)),
        "the store's values, a size none set asked as the ceiling last answered"
    );
    con.send(FromClient::TraceFull {
        id: ask,
        answer: Some(TraceFull {
            on_full: OnFull::MarkGap,
            buffer: 64 * MIB,
            ceiling: 64 * MIB,
        }),
        refused: None,
        error: None,
    })
    .await;
    let (status, _, body) = posted.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body.contains("The agent&#39;s service answered: when the buffer fills, mark_gap; the buffer 67108864 bytes (64 MiB) for the next run, of a ceiling of 67108864 bytes (64 MiB)."),
        "{body}"
    );
    assert!(
        !body.contains("<html"),
        "through htmx, the pane's fragment alone: {body}"
    );
    let row = o.rig.store().trace_setting(&id).await.unwrap().unwrap();
    assert_eq!(row.answered.map(|(a, _)| a.on_full), Some(OnFull::MarkGap));
}

/// **The trace store's page lists every feed of the agent, the latest
/// first, with its runs and breaks**, for every grant holder; no grant
/// answers exactly as an unknown agent; a malformed identity 400. The
/// agent's page reads no run and no break.
///
/// Perturbation: list the runs on the agent's page. The page then carries
/// the run's identity, and the test fails on it.
#[tokio::test]
async fn the_store_page_lists_the_feeds_runs_and_breaks() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let pool = &o.rig.store().pool;
    for (feed, place, instance, last, joined) in [
        (
            "tf-00000000000000a1",
            1,
            "00000000000000a1",
            9_i64,
            None::<&str>,
        ),
        (
            "tf-00000000000000a2",
            2,
            "00000000000000a2",
            3,
            Some("No loss: line 9 was the last"),
        ),
    ] {
        sqlx::query(
            "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash, joined, closed_at) \
             VALUES ($1, $2, $3, $4, $5, repeat('a', 64), $6, CASE WHEN $4 = 1 THEN now() END)",
        )
        .bind(feed)
        .bind(&o.karl)
        .bind(instance)
        .bind(place)
        .bind(last)
        .bind(joined)
        .execute(pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, buffer, on_full, started, run_id, first_prev, last_n, \
         end_reason, end_hash, closed, file_bytes) VALUES \
         ('tf-00000000000000a1', 2, 67108864, 'hold', '2026-12-21T10:00:00Z', 'run-ended-0001', repeat('b', 64), 8, 'unloaded', repeat('c', 64), true, 4096), \
         ('tf-00000000000000a2', 1, 50331648, 'mark_gap', NULL, 'run-open-0002', repeat('d', 64), 3, NULL, NULL, false, 512)",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trace.break (feed_id, n, kind, said) VALUES \
         ('tf-00000000000000a1', 5, 'gap', 'the agent dropped 4 lines (900 bytes) while its buffer was full')",
    )
    .execute(pool)
    .await
    .unwrap();
    let uri = format!("/agents/{}/trace/store", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    let second = page.find("Feed 2").expect("the latest feed");
    let first = page.find("Feed 1").expect("the earlier feed");
    assert!(second < first, "the latest first");
    for said in [
        "instance 00000000000000a2, line 3 the highest stored",
        "No loss: line 9 was the last",
        "run-ended-0001",
        "ended: unloaded",
        "67108864 bytes (64 MiB)",
        "run-open-0002",
        "<td>open</td>",
        "mark_gap",
        "the agent dropped 4 lines (900 bytes) while its buffer was full",
    ] {
        assert!(page.contains(said), "{said}: {page}");
    }
    let agent = page_of(&o).await;
    assert!(!agent.contains("run-open-0002") && !agent.contains("dropped 4 lines"));
    assert!(
        agent.contains("instance 00000000000000a2, line 3 the highest stored"),
        "{agent}"
    );

    let s = o.rig.store();
    let (_, dan_session) = signed_in(&o.rig.app, s, &mut authenticator(), "dan").await;
    let unknown = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{UNKNOWN}/trace/store"),
        None,
        &dan_session,
    )
    .await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    let (status, _, body) = send_as(&o.rig.app, "GET", &uri, None, &dan_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, unknown.2);
    let (status, _, _) = send_as(
        &o.rig.app,
        "GET",
        "/agents/box-a%2Fkarl/trace/store",
        None,
        &dan_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

async fn page_of(o: &Operated) -> String {
    page(o, &o.bea_session).await
}

/// **A load the agent's service refused is said in Weaver Web's words**
/// (Spec 7.11): exit 1 with `descriptors_unusable` and no member naming
/// the service's word is one sentence; a member naming `busy`, `stopping`,
/// `buffer_full` or `buffer_short` names it, `busy` by whether the catch caught the run's
/// `end`; any other answer says nothing of the feed. One naming
/// `agent_running` says to unload first (Spec 2.13).
///
/// Perturbation: read the word from the answer's `kind` alone. No member
/// then names it, every refusal is said as the one sentence, and the case
/// naming `busy` fails.
#[tokio::test]
async fn a_load_refused_is_said_in_weaver_webs_words() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let pool = o.rig.store().pool.clone();
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash) \
         VALUES ('tf-00000000000000b1', $1, '00000000000000b1', 1, 3, repeat('a', 64))",
    )
    .bind(&o.karl)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n) \
         VALUES ('tf-00000000000000b1', 1, repeat('b', 64), 3)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let cases: Vec<(serde_json::Value, i32, Option<&str>)> = vec![
        (
            json!({"kind": "descriptors_unusable"}),
            1,
            Some("The agent&#39;s service did not open the run&#39;s record."),
        ),
        (
            json!({"kind": "descriptors_unusable", "word": "busy"}),
            1,
            Some("it still holds the run&#39;s last lines"),
        ),
        (
            json!({"kind": "descriptors_unusable", "word": "stopping"}),
            1,
            Some("naming stopping: it is stopping"),
        ),
        (
            json!({"kind": "descriptors_unusable", "service": "buffer_full"}),
            1,
            Some("naming buffer_full"),
        ),
        (
            json!({"kind": "descriptors_unusable", "word": "buffer_short"}),
            1,
            Some("naming buffer_short: the room in the agent&#39;s buffer is less"),
        ),
        (json!({"kind": "not_idle", "word": "busy"}), 1, None),
        (json!({"kind": "loaded"}), 0, None),
        (
            json!({"kind": "agent_running"}),
            1,
            Some("It must be unloaded first, then loaded again."),
        ),
    ];
    for (object, exit, said) in cases.clone() {
        let asked = ask(&o.rig, &o.bea_session, &o.karl, "load");
        let (id, verb, _) = take_verb(&mut o.admin_con).await;
        assert_eq!(verb, "load");
        o.admin_con
            .send(FromClient::Verb {
                id,
                outcome: Some(answer("load", object.clone(), exit)),
                error: None,
            })
            .await;
        let (_, _, body) = asked.await.unwrap();
        match said {
            Some(said) => assert!(body.contains(said), "{object} {exit}: {said}: {body}"),
            None => assert!(
                !body.contains("The agent&#39;s service did not open")
                    && !body.contains("refused the load"),
                "{object} {exit}: {body}"
            ),
        }
    }
    // The run's end caught: `busy` is another reason.
    sqlx::query("UPDATE trace.run SET closed = true WHERE feed_id = 'tf-00000000000000b1'")
        .execute(&pool)
        .await
        .unwrap();
    let asked = ask(&o.rig, &o.bea_session, &o.karl, "load");
    let (id, _, _) = take_verb(&mut o.admin_con).await;
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer(
                "load",
                json!({"kind": "descriptors_unusable", "word": "busy"}),
                1,
            )),
            error: None,
        })
        .await;
    let (_, _, body) = asked.await.unwrap();
    assert!(
        body.contains("it is busy for another reason. Ask the load again."),
        "{body}"
    );
}

/// A post made through htmx, its `HX-Request` header set.
async fn htmx(
    app: &axum::Router,
    uri: &str,
    body: &str,
    session: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    use tower::ServiceExt;
    let request = axum::http::Request::builder()
        .method("POST")
        .uri(uri)
        .header(axum::http::header::ORIGIN, crate::passkeys_tests::ORIGIN)
        .header(
            axum::http::header::COOKIE,
            format!("__Host-weaver_session={session}"),
        )
        .header(
            axum::http::header::CONTENT_TYPE,
            "application/x-www-form-urlencoded",
        )
        .header("hx-request", "true")
        .body(axum::body::Body::from(body.to_owned()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

/// The version a pane's forms carry, read from its markup.
fn versions(pane: &str) -> Vec<String> {
    pane.match_indices(r#"name="version" value=""#)
        .map(|(at, m)| {
            pane[at + m.len()..]
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect()
        })
        .collect()
}

/// **A change through htmx is answered with the pane drawn again** (Spec
/// 7.11): its forms carry the version the change left, so a second change,
/// of either setting, goes through; a refusal once the agent is resolved
/// is the pane at 200 with its words, which the page's htmx swaps, a 422
/// among them; a refusal before it goes to the answer slot alone at its
/// status, the pane left standing.
///
/// Perturbation: answer htmx with the answer's words alone, as before. The
/// answer then carries no form and no version, and the test fails on it.
#[tokio::test]
async fn a_change_through_htmx_leaves_the_forms_at_the_version_it_wrote() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    answered(&o, OnFull::Hold, 64 * MIB, 64 * MIB).await;
    let uri = |setting: &str| format!("/agents/{}/trace/{setting}", o.karl);
    let (status, _, pane) = htmx(
        &o.rig.app,
        &uri("on-full"),
        &form(&[("version", "0"), ("on_full", "mark_gap")]),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pane}");
    assert!(pane.contains(r#"id="trace-pane""#), "{pane}");
    assert_eq!(versions(&pane), ["1", "1"], "both forms: {pane}");
    let (status, _, pane) = htmx(
        &o.rig.app,
        &uri("buffer"),
        &form(&[("version", &versions(&pane)[1]), ("buffer", "50331648")]),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pane}");
    assert!(!pane.contains("changed since you read them"), "{pane}");
    assert_eq!(versions(&pane), ["2", "2"]);
    assert!(
        pane.contains("the operator&#39;s: 50331648 bytes (48 MiB)"),
        "the values that stand: {pane}"
    );
    let id: AgentId = o.karl.parse().unwrap();
    let row = o.rig.store().trace_setting(&id).await.unwrap().unwrap();
    assert_eq!(
        (row.on_full, row.buffer, row.version),
        (Some(OnFull::MarkGap), Some(48 * MIB), 2)
    );
    // A value out of its bounds: the pane, at 200, with its words.
    let (status, headers, pane) = htmx(
        &o.rig.app,
        &uri("buffer"),
        &form(&[("version", "2"), ("buffer", "1")]),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{pane}");
    assert!(headers.get("hx-retarget").is_none());
    assert!(
        pane.contains(r#"id="trace-pane""#) && pane.contains("not asked"),
        "{pane}"
    );
    assert_eq!(versions(&pane), ["2", "2"]);
    // Before the agent is resolved: the answer slot alone, at its status.
    let s = o.rig.store();
    let (cal, cal_session) = signed_in(&o.rig.app, s, &mut authenticator(), "cal").await;
    assert!(
        host::grant_add(s, &cal, "observer", Some(&o.karl), None)
            .await
            .ok
    );
    let (status, headers, body) = htmx(
        &o.rig.app,
        &uri("on-full"),
        &form(&[("version", "2"), ("on_full", "hold")]),
        &cal_session,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(headers.get("hx-retarget").unwrap(), "#trace-setting-answer");
    assert!(!body.contains("trace-pane"), "{body}");
}

/// **The trace store's page is bounded** (Spec 7.11): the latest 20 feeds,
/// a link to older ones; each feed's latest 100 runs and 100 breaks with a
/// count of the rest; the older page links back to the latest; a `before`
/// that names no place is refused 400.
///
/// Perturbation: read every feed, with no bound. The page then draws all
/// 22, and the count of feeds fails.
#[tokio::test]
async fn the_store_page_is_bounded() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let pool = &o.rig.store().pool;
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, joined) \
         SELECT 'tf-' || lpad(to_hex(p), 16, '0'), $1, lpad(to_hex(p), 16, '0'), p, \
         CASE WHEN p = 1 THEN NULL ELSE 'joined' END FROM generate_series(1, 22) p",
    )
    .bind(&o.karl)
    .execute(pool)
    .await
    .unwrap();
    let latest = "tf-0000000000000016";
    sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n) \
         SELECT $1, r, repeat('b', 64), r FROM generate_series(1, 102) r",
    )
    .bind(latest)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trace.break (feed_id, n, kind, said) \
         SELECT $1, b, 'gap', 'break number ' || b || '.' FROM generate_series(1, 103) b",
    )
    .bind(latest)
    .execute(pool)
    .await
    .unwrap();
    let uri = format!("/agents/{}/trace/store", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    assert_eq!(page.matches("<h2>Feed ").count(), 20, "{page}");
    assert!(page.contains("<h2>Feed 22</h2>") && page.contains("<h2>Feed 3</h2>"));
    assert!(!page.contains("<h2>Feed 2</h2>"));
    assert!(page.contains(&format!("{uri}?before=3")), "{page}");
    assert!(
        page.contains("2 earlier runs of this feed are not shown"),
        "{page}"
    );
    assert!(page.contains("<td>3 to 3</td>") && !page.contains("<td>2 to 2</td>"));
    assert!(
        page.contains("3 earlier breaks of this feed are not shown"),
        "{page}"
    );
    assert!(page.contains("break number 4.") && !page.contains("break number 3."));
    assert!(page.contains("break number 103."));
    let (status, _, older) = send_as(
        &o.rig.app,
        "GET",
        &format!("{uri}?before=3"),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{older}");
    assert_eq!(older.matches("<h2>Feed ").count(), 2, "{older}");
    assert!(older.contains("<h2>Feed 2</h2>") && older.contains("<h2>Feed 1</h2>"));
    assert!(older.contains("The latest feeds") && !older.contains(">Older feeds</a>"));
    for before in ["0", "x", "-1"] {
        let (status, _, _) = send_as(
            &o.rig.app,
            "GET",
            &format!("{uri}?before={before}"),
            None,
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{before}");
    }
}

/// **A catalog that cannot be read is said as Weaver Web's fault** (Spec
/// 7.11): a load refused naming `busy` is said by whether the last run's
/// `end` was caught, and never as "another reason" where the catalog was
/// not read.
///
/// Perturbation: read a failed catalog as no run open. The sentence then
/// says another reason, and the test fails on it.
#[test]
fn a_catalog_not_read_is_said_as_weaver_webs_fault() {
    let said = crate::surfaces::trace_settings::busy_said(Err(anyhow::anyhow!("no store")));
    assert!(
        said.contains("Weaver Web could not read its trace store"),
        "{said}"
    );
    assert!(!said.contains("another reason"), "{said}");
    assert!(crate::surfaces::trace_settings::busy_said(Ok(false)).contains("another reason"));
    assert!(crate::surfaces::trace_settings::busy_said(Ok(true)).contains("last lines"));
}

/// A drop posted from the store's page, as a plain form.
async fn drop_post(
    o: &Operated,
    session: &str,
    feed: &str,
    run: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    drop_post_from(o, session, feed, run, None).await
}

/// A drop asked from the store page's `before`, where one is given.
async fn drop_post_from(
    o: &Operated,
    session: &str,
    feed: &str,
    run: &str,
    before: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut fields = vec![("feed", feed), ("run", run)];
    fields.extend(before.map(|b| ("before", b)));
    send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/trace/drop", o.karl),
        Some(form(&fields)),
        session,
    )
    .await
}

/// The audit's records of the drop's action on karl, in the order written.
pub(crate) async fn drop_records(o: &Operated) -> Vec<(Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT refusal, outcome FROM audit WHERE action = 'trace_drop' \
         AND target_id = $1 ORDER BY at, audit_id",
    )
    .bind(&o.karl)
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// Two feeds of karl's in the catalog, each with its files: `B1` closed,
/// its run 2 ended and its run 4 closed by the close with no `end`; `B2`,
/// the latest, open, its run 2 ended, its run 4 closed by run 5's `run`
/// line with no `end`, and its run 5 open.
const B1: &str = "tf-00000000000000b1";
const B2: &str = "tf-00000000000000b2";

async fn two_feeds(o: &Operated, dir: &std::path::Path) {
    let pool = &o.rig.store().pool;
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash, last_body, \
         feed_bytes, joined, closed_at) VALUES \
         ($1, $3, '00000000000000b1', 1, 6, repeat('a', 64), 'event', 5, NULL, now()), \
         ($2, $3, '00000000000000b2', 2, 9, repeat('f', 64), 'event', 3, 'No loss seen', NULL)",
    )
    .bind(B1)
    .bind(B2)
    .bind(&o.karl)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n, end_reason, end_hash, closed, \
         file_bytes) VALUES \
         ($1, 2, repeat('b', 64), 3, 'unloaded', repeat('c', 64), false, 7), \
         ($1, 4, repeat('d', 64), 6, NULL, NULL, true, 9), \
         ($2, 2, repeat('b', 64), 3, 'unloaded', repeat('c', 64), false, 6), \
         ($2, 4, repeat('c', 64), 4, NULL, NULL, true, 5), \
         ($2, 5, repeat('d', 64), 9, NULL, NULL, false, 8)",
    )
    .bind(B1)
    .bind(B2)
    .execute(pool)
    .await
    .unwrap();
    for (feed, files) in [
        (
            B1,
            [("feed.ndjson", 5), ("run-2.ndjson", 7), ("run-4.ndjson", 9)].as_slice(),
        ),
        (
            B2,
            [
                ("feed.ndjson", 3),
                ("run-2.ndjson", 6),
                ("run-4.ndjson", 5),
                ("run-5.ndjson", 8),
            ]
            .as_slice(),
        ),
    ] {
        let folder = dir.join(o.karl.as_str()).join(feed);
        std::fs::create_dir_all(&folder).unwrap();
        for &(name, len) in files {
            std::fs::write(folder.join(name), vec![b'x'; len]).unwrap();
        }
    }
}

/// The catch on karl's listener, over `dir`.
pub(crate) async fn catch_on(o: &Operated, dir: &std::path::Path) {
    o.rig
        .listener
        .catch_into_with(
            crate::link::catch::Config {
                dir: dir.to_owned(),
                agent_bytes: crate::link::catch::AGENT_BYTES,
                total_bytes: 1 << 30,
            },
            Duration::from_millis(200),
            Duration::from_millis(300),
        )
        .await
        .unwrap();
}

/// A feed's row, by its identity.
async fn feed_row(o: &Operated, feed: &str) -> crate::store::catch::FeedRow {
    o.rig
        .store()
        .every_feed()
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.feed_id == feed)
        .unwrap()
}

/// **A run in a pack is not dropped by itself** (Spec 7.13), nor one of a
/// pack that is being made: 409, and its file and its row stay. Of a sealed
/// one the page offers no drop.
///
/// Perturbation: in `Store::drop_run`, look at no pack, and the run is
/// dropped while it is packed.
///
/// conforms: web-a-stop-while-a-pack-is-made-loses-no-line
#[tokio::test]
async fn a_run_in_a_pack_is_not_dropped_by_itself() {
    use crate::store::audit::{Principal, Target};
    use crate::store::pack::{NewPack, PackedAs, draw_pack_id};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store();
    let dir = crate::test_dir::tempdir().unwrap();
    two_feeds(&o, dir.path()).await;
    catch_on(&o, dir.path()).await;
    let read = "UPDATE trace.run SET facts_read = true";
    sqlx::query(read).execute(&s.pool).await.unwrap();
    let agent: crate::store::AgentId = o.karl.parse().unwrap();
    let record = s.audit_first(Principal::Server, Target::Agent(&o.karl), "trace_pack");
    let record = record.await.unwrap();
    let pack_id = draw_pack_id();
    let new = NewPack {
        pack_id: &pack_id,
        agent: &agent,
        seal: &"5e".repeat(32),
        before: None,
        runs: &[(B1.to_owned(), 2)],
        record: &record,
        set_record: None,
    };
    assert_eq!(s.begin_pack(&new).await.unwrap(), Ok(1));
    let file = dir.path().join(&o.karl).join(B1).join("run-2.ndjson");
    let refused = async || {
        let (status, _, body) = drop_post(&o, &o.bea_session, B1, "2").await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(body.contains("the run is in a pack"), "{body}");
        assert!(file.exists());
        let run = s.run_on(&agent, B1, 2).await.unwrap().unwrap().0;
        assert_eq!(run.dropped, None);
    };
    refused().await;
    let failed = vec![(None, None), (None, Some("failed".to_owned()))];
    assert_eq!(drop_records(&o).await, failed);

    let packed = PackedAs {
        feed_id: B1.to_owned(),
        run_n: 2,
        length: 7,
        sha256: "ab".repeat(32),
        last_hash: "c".repeat(64),
    };
    let (sha256, runs) = ("cd".repeat(32), [packed]);
    assert!(s.seal_pack(&pack_id, 1024, &sha256, &runs).await.unwrap());
    refused().await;
    assert_eq!(drop_records(&o).await, failed, "refused before any record");
    // Run 4 of the feed is not in it.
    let (status, _, body) = drop_post(&o, &o.bea_session, B1, "4").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **A drop is an `operator` holder's, in the admin writes' order, and goes
/// through the catch's writer** (Spec 7.11): the form's shape 400 and an
/// unknown run 404, and a `before` not a feed's place 400, with no record;
/// the server's catch not open 503, a run not closed 409, and a run whose `end` was not
/// caught on an open feed 409, before any record; an observer 403 and no grant 404, each one
/// refusal record. Then the drop: the run's file removed and its row marked
/// with who, when and the drop's first record, and the answer back to the
/// page the drop was asked from, its `before` kept. A closed feed's own file is
/// kept while a run of it is kept, and goes with the last of them, the
/// feed naming its last line; an open feed's own file stays whole when
/// every run of it is dropped. A run dropped already is 409, with no
/// record. The store's page says who dropped a run and when, and offers an
/// operator the drop of each closed run kept, and an observer none.
///
/// Perturbation: in `trace_settings::drop_run`, leave out the refusal of a
/// run not closed. The catch's writer then refuses it in its own
/// transaction, after a first record, and the test fails on the records.
/// In `RunRow::droppable`, leave out the feed's close: `B2`'s run 4, with
/// no `end`, is then dropped, and the test fails on its 409. In the drop's
/// handler, answer with the latest page whatever the form's `before`: the
/// test fails on the answer's place.
/// And in `Store::drop_run`, take the feed's own file whether the feed is
/// closed or open: migration `0082`'s check that only a closed feed loses
/// its own file then refuses the drop of `B2`'s last run, and the test
/// fails on its answer.
///
/// conforms: web-a-drop-is-an-operators-through-the-catchs-writer
#[tokio::test]
async fn a_drop_is_an_operators_through_the_catchs_writer() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store();
    let pool = &s.pool;
    let dir = crate::test_dir::tempdir().unwrap();
    two_feeds(&o, dir.path()).await;
    let file = |feed: &str, name: &str| dir.path().join(o.karl.as_str()).join(feed).join(name);

    // The form's shape, before anything is read.
    for (feed, run) in [("tf-x", "2"), (B2, "0"), (B2, "two"), (B2, "")] {
        let (status, _, body) = drop_post(&o, &o.bea_session, feed, run).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{feed} {run}: {body}");
    }
    for before in ["0", "x"] {
        let (status, _, body) = drop_post_from(&o, &o.bea_session, B1, "2", Some(before)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{before}: {body}");
    }
    // The server's catch not open.
    o.rig.listener.catch_nothing();
    let (status, _, body) = drop_post(&o, &o.bea_session, B1, "2").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    catch_on(&o, dir.path()).await;
    // An unknown run, and a run not closed.
    let (status, _, body) = drop_post(&o, &o.bea_session, B2, "9").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, _, body) = drop_post(&o, &o.bea_session, B2, "5").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("not closed"), "{body}");
    // A run closed by the next run with no `end`, on the open feed.
    let (status, _, body) = drop_post(&o, &o.bea_session, B2, "4").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("end was not caught"), "{body}");
    assert!(drop_records(&o).await.is_empty(), "nothing recorded yet");

    // An observer, and a person holding no grant: one refusal each.
    let (cal, cal_session) = signed_in(&o.rig.app, s, &mut authenticator(), "cal").await;
    assert!(
        host::grant_add(s, &cal, "observer", Some(&o.karl), None)
            .await
            .ok
    );
    let (status, _, _) = drop_post(&o, &cal_session, B1, "2").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, dan_session) = signed_in(&o.rig.app, s, &mut authenticator(), "dan").await;
    let (status, _, _) = drop_post(&o, &dan_session, B1, "2").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        drop_records(&o).await,
        vec![
            (
                Some("only a person holding operator on the agent drops a run's trace".to_owned()),
                None
            ),
            (Some("no grant on the agent".to_owned()), None),
        ]
    );

    // B1's run 2: its file removed, its row marked, the closed feed's own
    // file kept while run 4 is kept.
    let store_page = format!("/agents/{}/trace/store", o.karl);
    let (_, _, older) = send_as(
        &o.rig.app,
        "GET",
        &format!("{store_page}?before=2"),
        None,
        &o.bea_session,
    )
    .await;
    assert!(older.contains("name=\"before\" value=\"2\""), "{older}");
    let (status, headers, body) = drop_post_from(&o, &o.bea_session, B1, "2", Some("2")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers.get(axum::http::header::LOCATION).unwrap(),
        &format!("{store_page}?before=2"),
        "back to the page the drop was asked from"
    );
    assert!(
        !file(B1, "run-2.ndjson").exists(),
        "the run's file is removed"
    );
    assert!(file(B1, "feed.ndjson").exists() && file(B1, "run-4.ndjson").exists());
    let (by, record): (Option<String>, Option<String>) = sqlx::query_as(
        "SELECT dropped_by, dropped_record FROM trace.run WHERE feed_id = $1 AND run_n = 2",
    )
    .bind(B1)
    .fetch_one(pool)
    .await
    .unwrap();
    let first: String = sqlx::query_scalar(
        "SELECT audit_id FROM audit WHERE action = 'trace_drop' AND target_id = $1 \
         AND refusal IS NULL AND outcome IS NULL ORDER BY at, audit_id LIMIT 1",
    )
    .bind(&o.karl)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!((by.as_deref(), record), (Some(o.bea.as_str()), Some(first)));
    assert_eq!(feed_row(&o, B1).await.own_dropped, None);
    // Dropped already: 409, and no record.
    let (status, _, body) = drop_post(&o, &o.bea_session, B1, "2").await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let records = drop_records(&o).await;
    assert_eq!(
        records.len(),
        4,
        "two refusals, the drop's first and outcome"
    );
    assert_eq!(records[3].1.as_deref(), Some("ok"), "{records:?}");

    // B2's run 2, and the store's page: who dropped each run; B1's run 4,
    // closed and kept, offered its drop; B2's run 5, open, not.
    let (status, _, body) = drop_post(&o, &o.bea_session, B2, "2").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(!file(B2, "run-2.ndjson").exists() && file(B2, "feed.ndjson").exists());
    let drop_form = format!("action=\"/agents/{}/trace/drop\"", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &store_page, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(!page.contains("name=\"before\""), "{page}");
    assert_eq!(page.matches("dropped by bea at ").count(), 2, "{page}");
    assert_eq!(page.matches(&drop_form).count(), 1, "{page}");
    assert!(
        page.contains(&format!(
            "name=\"feed\" value=\"{B1}\"><input type=\"hidden\" name=\"run\" value=\"4\""
        )),
        "{page}"
    );
    let (_, _, observed) = send_as(&o.rig.app, "GET", &store_page, None, &cal_session).await;
    assert_eq!(observed.matches(&drop_form).count(), 0, "{observed}");
    assert!(observed.contains("dropped by bea at "), "{observed}");

    // B1's last run: the closed feed's own file goes with it.
    let (status, _, body) = drop_post(&o, &o.bea_session, B1, "4").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(!file(B1, "run-4.ndjson").exists() && !file(B1, "feed.ndjson").exists());
    let b1 = feed_row(&o, B1).await;
    assert_eq!(
        (b1.own_dropped, b1.feed_bytes),
        (Some((6, "a".repeat(64), "event".to_owned())), 0)
    );

    // B2's last run, ended: the open feed keeps its own file whole.
    sqlx::query(
        "UPDATE trace.run SET end_reason = 'unloaded', end_hash = repeat('e', 64) \
         WHERE feed_id = $1 AND run_n = 5",
    )
    .bind(B2)
    .execute(pool)
    .await
    .unwrap();
    let (status, _, body) = drop_post(&o, &o.bea_session, B2, "5").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(!file(B2, "run-5.ndjson").exists());
    assert!(
        file(B2, "feed.ndjson").exists(),
        "an open feed's own file stays whole"
    );
    let b2 = feed_row(&o, B2).await;
    assert_eq!((b2.own_dropped, b2.feed_bytes), (None, 3));
}

/// **A drop whose file cannot be looked at says so** (Spec 7.11): the feed's
/// folder is away, the run is marked as dropped, and the file comes back with the
/// folder.
///
/// Perturbation: in `catch::take_drop`, take a folder that is not there for a file
/// that is gone.
#[tokio::test]
async fn a_drop_while_the_folder_is_away_says_that_its_file_may_stand() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let dir = crate::test_dir::tempdir().unwrap();
    two_feeds(&o, dir.path()).await;
    catch_on(&o, dir.path()).await;
    let folder = dir.path().join(o.karl.as_str()).join(B1);
    let away = folder.with_extension("away");
    std::fs::rename(&folder, &away).unwrap();
    let (status, _, body) = drop_post(&o, &o.bea_session, B1, "2").await;
    std::fs::rename(&away, &folder).unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("could not be removed"), "{body}");
    assert!(folder.join("run-2.ndjson").exists());
}

/// **A drop the writer has not taken within the page's wait is answered
/// 202, and the writer takes it after** (Spec 7.11): the row is marked and
/// the act's record closed `ok` by the writer, the page gone. The writer
/// removes the file after that record, so the test waits for both.
///
/// Perturbations: in `trace_settings::drop_run`, wait for the writer with no
/// bound, and the page answers 303 and not 202; or in `catch::take_drop`,
/// leave the file, and it is not gone within the bound.
///
/// conforms: web-a-drop-is-an-operators-through-the-catchs-writer
#[tokio::test]
async fn a_drop_not_taken_within_the_wait_is_answered_202_and_taken_after() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let dir = crate::test_dir::tempdir().unwrap();
    two_feeds(&o, dir.path()).await;
    catch_on(&o, dir.path()).await;
    crate::surfaces::trace_settings::DROP_WAIT_FOR_TEST.with(|w| w.set(Some(Duration::ZERO)));
    let (status, _, body) = drop_post(&o, &o.bea_session, B1, "2").await;
    crate::surfaces::trace_settings::DROP_WAIT_FOR_TEST.with(|w| w.set(None));
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    assert!(
        body.contains("waits behind the trace store's writes"),
        "{body}"
    );
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let records = drop_records(&o).await;
        if records
            .iter()
            .any(|(_, outcome)| outcome.as_deref() == Some("ok"))
        {
            break;
        }
        assert!(tokio::time::Instant::now() < until, "{records:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let dropped: bool = sqlx::query_scalar(
        "SELECT dropped_at IS NOT NULL FROM trace.run WHERE feed_id = $1 AND run_n = 2",
    )
    .bind(B1)
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap();
    assert!(dropped);
    let folder = dir.path().join(o.karl.as_str()).join(B1);
    while folder.join("run-2.ndjson").exists() {
        assert!(tokio::time::Instant::now() < until, "the file stands");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The trace store page's one line on its backup (Spec 8.5), as its
/// template carries it.
const ONLY_COPY_TEMPLATE: &str = "<p class=\"note\">This is the only copy of this agent's trace. Back up <code>{{ trace_store }}</code> together with Weaver Web's state, <code>{{ authority_dir }}</code> and <code>{{ dump_dir }}</code>; Weaver Web cannot see your backups.</p>";

/// The line as the page draws it, naming the trace store's folder, the
/// `authority`'s and the dumps' own, which no setting moves, each escaped
/// as the template escapes it.
fn only_copy(trace_store: &std::path::Path, authority: &std::path::Path) -> String {
    let mut line = ONLY_COPY_TEMPLATE.to_owned();
    for (member, folder) in [
        ("{{ trace_store }}", trace_store.display().to_string()),
        ("{{ authority_dir }}", authority.display().to_string()),
        ("{{ dump_dir }}", crate::config::DUMP_DIR.to_owned()),
    ] {
        assert_eq!(line.matches(member).count(), 1, "{member} once in the line");
        line = line.replace(member, &html_escaped(&folder));
    }
    line
}

/// The line a rig's page draws: its own trace store and authority.
fn only_copy_of(rig: &crate::agents_tests::Rig) -> String {
    only_copy(&rig.trace_store(), &rig.authority_dir())
}

/// `text` as askama's HTML escaper writes it: `&`, `<`, `>`, `"` and `'`.
fn html_escaped(text: &str) -> String {
    text.replace('&', "&#38;")
        .replace('<', "&#60;")
        .replace('>', "&#62;")
        .replace('"', "&#34;")
        .replace('\'', "&#39;")
}

/// Each mention of a backup in `text`, case folded: "backup" or "back up".
fn backup_mentions(text: &str) -> usize {
    let folded = text.to_lowercase();
    folded.matches("backup").count() + folded.matches("back up").count()
}

/// **The store page says once, under its lede, where the trace's only copy
/// stands and that it is backed up together with Weaver Web's state, the
/// same on every opening** (Spec 7.11 and 8.5; the operator's ruling of
/// 2026-12-22): one fixed line after the lede and before the first pane,
/// with no condition, whether the store holds no feed, holds one, or the
/// page is of older feeds.
///
/// Perturbation: drop the line from `trace_store.html`, and the page fails
/// on it at its first opening; put it inside the feeds' loop, and the page
/// holding no feed fails.
#[tokio::test]
async fn the_store_page_says_where_the_only_copy_stands_on_every_opening() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let only = only_copy_of(&o.rig);
    let uri = format!("/agents/{}/trace/store", o.karl);
    let open = |uri: String| {
        let o = &o;
        async move {
            let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
            assert_eq!(status, StatusCode::OK, "{uri}: {page}");
            page
        }
    };
    let empty = open(uri.clone()).await;
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash) \
         VALUES ('tf-00000000000000b1', $1, '00000000000000b1', 1, 2, repeat('a', 64))",
    )
    .bind(&o.karl)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let one = open(uri.clone()).await;
    let older = open(format!("{uri}?before=2")).await;
    for (opening, page) in [("no feed", &empty), ("one feed", &one), ("older", &older)] {
        assert_eq!(page.matches(&only).count(), 1, "{opening}: {page}");
        let lede = page.find("<p class=\"lede\">").expect("the lede");
        let line = page.find(&only).unwrap();
        let pane = page.find("<section class=\"pane\">").expect("a pane");
        assert!(
            lede < line && line < pane,
            "{opening}: under the lede: {page}"
        );
        assert_eq!(
            backup_mentions(page),
            backup_mentions(&only),
            "{opening}: no other word of a backup: {page}"
        );
    }
}

/// **The store page's line names the folders the config names, and the
/// dumps' own** (Spec 7.11 and 8.5): the trace and Weaver Web's state are
/// backed up and restored together, so on a server whose `trace_store` and
/// `authority_dir` are not the defaults the one fixed line prints those two
/// folders and the dumps' folder, which no setting moves. Neither default
/// appears on the page, and `/var/lib/weaver` appears once, in the dumps'
/// folder.
///
/// Perturbation: print `/var/lib/weaver` in the template in place of the
/// configured trace store, or `/var/lib/weaver/state` in place of the
/// authority's folder and the dumps', and the line naming the rig's own
/// folders is not found; drop the dumps' folder from the line, and it is
/// not found.
#[tokio::test]
async fn the_store_pages_line_names_the_configured_folders() {
    use crate::config::{DATA_ROOT, DEFAULT_AUTHORITY_DIR, DEFAULT_TRACE_STORE, DUMP_DIR};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let (trace, authority) = (o.rig.trace_store(), o.rig.authority_dir());
    for folder in [&trace, &authority] {
        assert!(
            !folder.starts_with(DATA_ROOT),
            "the rig's folder is not the default: {}",
            folder.display()
        );
    }
    assert_ne!(trace, authority);
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/trace/store", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let line = only_copy(&trace, &authority);
    for folder in [
        trace.display().to_string(),
        authority.display().to_string(),
        DUMP_DIR.to_owned(),
    ] {
        assert_eq!(
            line.matches(&format!("<code>{}</code>", html_escaped(&folder)))
                .count(),
            1,
            "{folder} once in the line: {line}"
        );
    }
    assert_eq!(page.matches(&line).count(), 1, "{page}");
    for default in [DEFAULT_TRACE_STORE, DEFAULT_AUTHORITY_DIR] {
        assert!(
            !page.contains(default),
            "{default}, a default, on a page whose folder is elsewhere: {page}"
        );
    }
    assert_eq!(
        page.matches(DATA_ROOT).count(),
        1,
        "the data's root once, in the dumps' folder: {page}"
    );
}

/// **Never forced: a server whose store has no backup starts, and draws no
/// backup notice beyond the store page's one line** (Spec 8.5): the start's
/// storage check takes a trace store and a model cache that no backup has
/// ever touched, the catch opens over the store, and then no page a grant
/// holder opens, no alert, no line of the operations log and no line of the
/// log says a word of a backup, but for the store page's fixed line, once.
/// Nothing reads a backup's state, so the test is true by construction; it
/// pins the absence against a later change.
///
/// Perturbation: draw a backup's note on the agent page (`agent_page.html`),
/// and the agent page fails on it; make `storage` refuse a store holding no
/// backup, and the start fails.
#[tokio::test]
async fn a_server_with_no_backup_starts_and_draws_no_backup_notice() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let only = only_copy_of(&o.rig);
    let mark = crate::test_log::global_capture().mark();
    let dir = crate::test_dir::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("trace")).unwrap();
    std::fs::create_dir(dir.path().join("models")).unwrap();
    let cfg = crate::agents_tests::server_config(dir.path(), "127.0.0.1:1".parse().unwrap());
    let (_cache, trace) = cfg.storage().expect("a store with no backup starts");
    o.rig
        .listener
        .catch_into_with(
            trace,
            Duration::from_millis(200),
            Duration::from_millis(300),
        )
        .await
        .unwrap();
    for (uri, expected) in [
        (format!("/agents/{}", o.karl), 0),
        ("/agents".to_owned(), 0),
        (format!("/agents/{}/availability", o.karl), 0),
        ("/availability".to_owned(), 0),
        (format!("/agents/{}/trace/store", o.karl), 1),
    ] {
        let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {page}");
        assert_eq!(page.matches(&only).count(), expected, "{uri}: {page}");
        assert_eq!(
            backup_mentions(&page),
            expected * backup_mentions(&only),
            "{uri}: a backup's word beyond the fixed line: {page}"
        );
    }
    let alerts: Vec<(String, String, String)> =
        sqlx::query_as("SELECT subject, summary, detail FROM alert WHERE agent_id = $1")
            .bind(&o.karl)
            .fetch_all(&o.rig.store().pool)
            .await
            .unwrap();
    for (subject, summary, detail) in &alerts {
        assert_eq!(
            backup_mentions(&format!("{subject} {summary} {detail}")),
            0,
            "{subject}: {summary}"
        );
    }
    for line in o.rig.operations_log() {
        assert_eq!(backup_mentions(&line.to_string()), 0, "{line}");
    }
    let logged = {
        let bytes = crate::test_log::global_capture().0.lock().unwrap();
        String::from_utf8_lossy(&bytes[mark.min(bytes.len())..]).into_owned()
    };
    for line in logged.lines() {
        assert_eq!(backup_mentions(line), 0, "{line}");
    }
}

/// **The lines of one source the backup scan reads**, each with its own
/// line number in the file: a Rust file's code before its test module,
/// outside comment lines, and a template outside its comments, a comment's
/// lines counted so the lines after it keep their numbers. None for a file
/// the scan does not read: a test file, or neither Rust nor a template.
fn scanned_lines(name: &str, text: &str) -> Option<Vec<(usize, String)>> {
    if name.ends_with(".rs") {
        if name.ends_with("_tests.rs") || name == "tests.rs" {
            return None;
        }
        // The code before the file's own test module.
        let code = text.split("#[cfg(test)]\nmod tests").next().unwrap_or("");
        Some(
            code.lines()
                .enumerate()
                .filter(|(_, l)| !l.trim_start().starts_with("//"))
                .map(|(i, l)| (i + 1, l.to_owned()))
                .collect(),
        )
    } else if name.ends_with(".html") {
        let mut kept = String::new();
        let mut rest = text;
        while let Some(at) = rest.find("{#") {
            kept.push_str(&rest[..at]);
            let (comment, after) = match rest[at..].find("#}") {
                Some(end) => (&rest[at..at + end + 2], &rest[at + end + 2..]),
                None => (&rest[at..], ""),
            };
            kept.push_str(&"\n".repeat(comment.matches('\n').count()));
            rest = after;
        }
        kept.push_str(rest);
        Some(
            kept.lines()
                .enumerate()
                .map(|(i, l)| (i + 1, l.to_owned()))
                .collect(),
        )
    } else {
        None
    }
}

/// **The scan names a line by its number in the file**: a comment line in
/// Rust and a template comment of several lines, each before a line naming
/// a backup, leave that line's number as the file gives it.
///
/// Perturbation: number the lines after dropping the comments, and each is
/// named one or two lines early.
#[test]
fn the_backup_scan_names_the_files_own_line() {
    let rust = "fn a() {}\n// a comment\nlet b = \"backup\";\n";
    assert_eq!(
        scanned_lines("x.rs", rust)
            .unwrap()
            .into_iter()
            .filter(|(_, l)| backup_mentions(l) > 0)
            .map(|(n, _)| n)
            .collect::<Vec<_>>(),
        [3]
    );
    let html = "<p>a</p>\n{# one\n   two\n   three #}\n<p>back up</p>\n";
    assert_eq!(
        scanned_lines("x.html", html)
            .unwrap()
            .into_iter()
            .filter(|(_, l)| backup_mentions(l) > 0)
            .map(|(n, _)| n)
            .collect::<Vec<_>>(),
        [5]
    );
    assert!(scanned_lines("x_tests.rs", rust).is_none());
}

/// **No code outside tests says a word of a backup, but the store page's
/// one line** (Spec 8.5): every line of the crate's sources outside its
/// tests and comments, and every template outside its comments, is read,
/// and the only mention of a backup is the trace store page's fixed line,
/// so no start refusal, alert, banner, log line or notice about a backup,
/// and no read of one, stands unseen beside it. A line found is named by
/// its file and its line number in that file.
///
/// Perturbation: log a line naming a backup in `serve`, and the scan names
/// its file and line.
#[test]
fn no_code_says_a_word_of_a_backup_but_the_store_pages_line() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    let mut stack = vec![root.join("src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let Some(lines) = scanned_lines(&name, &text) else {
                continue;
            };
            for (n, line) in lines {
                if backup_mentions(&line) > 0 && !line.contains(ONLY_COPY_TEMPLATE) {
                    found.push(format!("{}:{n}: {line}", path.display()));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// **The store's page lists a replay's run and says what it is** (Spec 7.13),
/// so a person can drop it as any other.
///
/// Perturbation: in `run_line`, leave `replay` empty, and nothing tells the
/// two runs apart.
///
/// conforms: web-a-replay-is-no-conversation
#[tokio::test]
async fn the_store_page_says_that_a_run_is_a_replay() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let pool = &o.rig.store().pool;
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash) \
         VALUES ('tf-00000000000000b1', $1, '00000000000000b1', 1, 20, repeat('a', 64))",
    )
    .bind(&o.karl)
    .execute(pool)
    .await
    .unwrap();
    let source = Some(("r1", 7));
    for (run_n, run, kind, source) in [
        (2, "r1", None, None),
        (4, "r2-replay", Some("replay"), source),
        (6, "r3-replay", Some("replay"), None),
        (8, "r4-play-on", Some("play_on"), source),
    ] {
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, run_id, first_prev, last_n, closed, replay, \
             replayed_run, replayed_through) \
             VALUES ('tf-00000000000000b1', $1, $2, repeat('0', 64), $1, true, $3, $4, $5)",
        )
        .bind(run_n)
        .bind(run)
        .bind(kind)
        .bind(source.map(|s| s.0))
        .bind(source.map(|s| s.1))
        .execute(pool)
        .await
        .unwrap();
    }
    let uri = format!("/agents/{}/trace/store", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let cell = |run: &str, said: &str| {
        let note = match said {
            "" => String::new(),
            said => format!(" <span class=\"note\">{said}</span>"),
        };
        assert!(
            page.contains(&format!("<td class=\"mono\">{run}{note}</td>")),
            "{run}: {page}"
        );
    };
    cell("r1", "");
    cell("r2-replay", "A replay of r1, up to turn 7.");
    cell("r3-replay", "A replay of an earlier conversation.");
    cell("r4-play-on", "Played on from r1 after turn 7.");
}
