//! **A press goes to the run that it was meant for** (Spec 2.13, 2.14): the
//! verbs that act on a run, each page's form for them, and the choices of a
//! prompt. Each test runs on a store of its own against a real listener and a
//! fake admin-con. No name is a real one.

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::{form, send_as};
use crate::alerts_tests::{STOOD, a_prompt, alerts};
use crate::link::frames::FromClient;
use crate::verbs_tests::{
    Operated, answer, no_frame, operated, says, says_loaded, send_hx, take_verb,
};

/// The run that is loaded after [`STOOD`].
const NEXT: &str = "2026-12-31T21:00:00.000Z-karl-00000000000000b2";
/// The verbs that act on a run, but `stop`.
const OF_A_RUN: [&str; 3] = ["unload", "force-unload", "save-point"];

const CEILING: [&str; 6] = [
    "show",
    "load",
    "unload",
    "force-unload",
    "save-point",
    "stop",
];

/// bea's press of `verb` on a page that showed `run`, in a task of its own.
fn pressed(
    o: &Operated,
    verb: &str,
    run: &str,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session) = (o.rig.app.clone(), o.bea_session.clone());
    let (uri, body) = (
        format!("/agents/{}/verb", o.karl),
        form(&[("verb", verb), ("run", run)]),
    );
    tokio::spawn(async move { send_hx(&app, "POST", &uri, Some(body), &session).await })
}

/// The press goes out as `verb`, and admin refuses it, so the run stands.
async fn goes(o: &mut Operated, verb: &str, run: &str) {
    let asked = pressed(o, verb, run);
    let (id, got, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(got, verb);
    let refusal = answer(verb, json!({"kind": "out_of_order"}), 1);
    let frame = FromClient::Verb {
        id,
        outcome: Some(refusal),
        error: None,
    };
    o.admin_con.send(frame).await;
    let (status, _, shown) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{verb}: {shown}");
}

/// The asks of `verb` that were recorded and then answered `failed`, once
/// they are `count`, within ten seconds.
async fn failed(o: &Operated, verb: &str, count: i64) {
    let by = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    while failures(o, verb).await != count {
        assert!(tokio::time::Instant::now() < by, "{verb}: {count} failed");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

async fn failures(o: &Operated, verb: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM audit a JOIN audit b ON b.answers = a.audit_id \
         WHERE a.person_id = $1 AND a.action = $2 AND b.outcome = 'failed'",
    )
    .bind(&o.bea)
    .bind(verb)
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap()
}

/// The agent's page, as bea reads it.
async fn page(o: &Operated, to: &str) -> String {
    let uri = format!("/agents/{}{to}", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {page}");
    page
}

/// **A verb that acts on a run goes to the run that the page showed, or not
/// at all** (Spec 2.13): refused where another is loaded, where the page
/// showed none and one is loaded, and where the name of the loaded one is not
/// known. The refusal sends no frame, answers the ask's first record `failed`
/// and says to load the page again. `stop` ends one answer, so it is refused
/// only where both names are known and differ, and `load` acts on no run.
///
/// Perturbations: send whatever run is loaded; take a name that is not known
/// as the page's; or judge `stop` as the others.
#[tokio::test]
async fn a_verb_goes_to_the_run_that_the_page_showed_or_not_at_all() {
    let Some(mut o) = operated(&CEILING).await else {
        return;
    };
    says_loaded(&mut o, Some(NEXT)).await;
    let mut refused = Vec::new();
    for verb in OF_A_RUN {
        refused.extend([(verb, STOOD), (verb, "")]);
    }
    refused.push(("stop", STOOD));
    for (verb, run) in refused {
        let before = failures(&o, verb).await;
        let (status, _, shown) = pressed(&o, verb, run).await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{verb} {run}: {shown}");
        assert!(
            shown.contains("another run of the agent") && shown.contains("Load the page again"),
            "{shown}"
        );
        failed(&o, verb, before + 1).await;
    }
    no_frame(&mut o.admin_con).await;
    for verb in OF_A_RUN {
        goes(&mut o, verb, NEXT).await;
    }
    goes(&mut o, "stop", "").await;
    goes(&mut o, "load", STOOD).await;

    // A run stands whose name the agent does not give.
    says_loaded(&mut o, None).await;
    for verb in OF_A_RUN {
        let (status, _, shown) = pressed(&o, verb, NEXT).await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{verb}: {shown}");
    }
    no_frame(&mut o.admin_con).await;
    for verb in OF_A_RUN {
        goes(&mut o, verb, "").await;
    }
    goes(&mut o, "stop", NEXT).await;
}

/// **Each form that acts on a run carries the run that its page shows**
/// (Spec 2.13): the agent page's verbs, in the pane that is read again too,
/// beside the form that htmx keeps, and the reload. The reload and Talk's
/// forced unload ask nothing on a press for an earlier run.
///
/// Perturbations: draw the page's run into no input; or ask the reload's
/// `unload` for whatever run is loaded.
#[tokio::test]
async fn each_form_carries_the_run_that_its_page_shows() {
    let Some(mut o) = operated(&CEILING).await else {
        return;
    };
    for run in [STOOD, NEXT] {
        says_loaded(&mut o, Some(run)).await;
        for to in ["", "/run"] {
            let page = page(&o, to).await;
            for verb in OF_A_RUN {
                let input =
                    format!(r#"<input type="hidden" name="run" form="verb-{verb}" value="{run}">"#);
                assert_eq!(page.matches(&input).count(), 1, "{to} {verb}: {page}");
            }
        }
    }
    // The forced unload of a Talk page that showed the run before.
    let uri = format!("/workbench/talk/{}/force", o.karl);
    let old = Some(form(&[("verb", "force-unload"), ("run", STOOD)]));
    let (status, _, shown) = send_hx(&o.rig.app, "POST", &uri, old, &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{shown}");
    let input = format!(r#"/loop/reload"><input type="hidden" name="run" value="{NEXT}">"#);
    let panes = page(&o, "/loop/panes").await;
    assert!(panes.contains(&input), "{panes}");
    let uri = format!("/agents/{}/loop/reload", o.karl);
    let old = Some(form(&[("run", STOOD)]));
    let (status, _, shown) = send_as(&o.rig.app, "POST", &uri, old, &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{shown}");
    assert!(shown.contains("another run of the agent"), "{shown}");
    no_frame(&mut o.admin_con).await;
}

/// **A prompt's choice goes to the run of the prompt alone** (Spec 2.14).
/// Once that run is over, another being loaded or none, the prompt is not
/// drawn, and a press of the page as it was sends no frame, whichever option it
/// is, nor does one that carries the run that is loaded. The alert stays until
/// it is acknowledged. While the loaded run is not known the prompt is drawn
/// and offers no choice. One without a run's name, as each one written before
/// migration `0101`, offers none and takes none.
///
/// Perturbations: draw the prompt whatever run is loaded, or once the agent is
/// unloaded; offer the options while the loaded run is not known; ask the
/// choice's verbs for whatever run is loaded; or take a choice on a prompt that
/// names no run, or one that carries another run than its prompt's.
#[tokio::test]
async fn a_choice_goes_to_the_run_of_its_prompt_alone() {
    let Some(mut o) = operated(&CEILING).await else {
        return;
    };
    let prompt = a_prompt(&mut o).await;
    let carries = format!(r#"<input type="hidden" name="run" value="{STOOD}"><button"#);
    let drawn = page(&o, "").await;
    assert_eq!(drawn.matches(&carries).count(), 2, "{drawn}");

    // A run stands whose name the agent does not give.
    says_loaded(&mut o, None).await;
    let drawn = page(&o, "").await;
    assert!(drawn.contains("<dialog open>"), "{drawn}");
    assert!(drawn.contains("is loaded now is not known"), "{drawn}");
    assert!(!drawn.contains(r#"name="option""#), "{drawn}");

    let acks = format!(r#"/alerts/{prompt}/ack""#);
    for state in [
        json!({"kind": "state", "state": "unloaded"}),
        json!({"kind": "state", "state": "idle", "load": {"run": NEXT}}),
    ] {
        says(&mut o, state).await;
        let drawn = page(&o, "").await;
        assert!(!drawn.contains("A decision is yours"), "{drawn}");
        assert!(!drawn.contains("<dialog open>"), "{drawn}");
        assert!(drawn.contains(&acks), "{drawn}");
    }
    let uri = format!("/agents/{}/alerts/{prompt}/choose", o.karl);
    let choose = async |option: &str, run: &str| {
        let body = Some(form(&[("option", option), ("run", run)]));
        send_hx(&o.rig.app, "POST", &uri, body, &o.bea_session).await
    };
    for option in ["force_unload", "save_point_then_unload"] {
        for (run, why) in [
            (STOOD, "another run of the agent"),
            (NEXT, "does not name the run that its prompt is about"),
            ("", "does not name the run that its prompt is about"),
        ] {
            let (status, _, shown) = choose(option, run).await;
            assert_eq!(status, StatusCode::CONFLICT, "{option} {run}: {shown}");
            assert!(shown.contains(why), "{option} {run}: {shown}");
        }
    }
    let stands = alerts(&o.rig, &o.karl).await;
    let alert = stands.iter().find(|a| a.alert_id == prompt).unwrap();
    assert!(alert.acknowledged_at.is_none());

    // A row of before the migration.
    sqlx::query("UPDATE alert SET run = NULL WHERE alert_id = $1")
        .bind(&prompt)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let drawn = page(&o, "").await;
    assert!(
        drawn.contains("does not say which run of the agent"),
        "{drawn}"
    );
    assert!(!drawn.contains(r#"name="option""#), "{drawn}");
    for run in ["", NEXT] {
        let (status, _, shown) = choose("force_unload", run).await;
        assert_eq!(status, StatusCode::CONFLICT, "{run}: {shown}");
        assert!(shown.contains("does not say which run"), "{shown}");
    }
    let version = alert.version.to_string();
    let uri = format!("/agents/{}/alerts/{prompt}/ack", o.karl);
    let body = Some(form(&[("version", &version)]));
    let (status, _, shown) = send_as(&o.rig.app, "POST", &uri, body, &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{shown}");
    let after = alerts(&o.rig, &o.karl).await;
    let alert = after.iter().find(|a| a.alert_id == prompt).unwrap();
    assert!(alert.acknowledged_at.is_some());
    no_frame(&mut o.admin_con).await;
}
