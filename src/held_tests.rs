//! conforms: web-a-held-turns-panel-draws-each-button-only-where-every-condition-holds
//!
//! **A held turn in the agent's chat** (Spec 6.3, 2.14, 7.10; s107c): the
//! panel above the composer while a hold stands in the server's view, its
//! buttons each disabled with why where a condition fails, its fragment
//! re-fetched by the chat, the banner, and the route a button posts.
//! Against the real router, store and listener, and a fake admin-con
//! sending the trace's `turn.path` records; no test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use std::time::Duration;

use axum::http::StatusCode;
use serde_json::json;

use crate::admin_tests::{form, send_as, signed_in};
use crate::host;
use crate::link::frames::{FromClient, Position, ToClient, VerbOutcome, capability};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, operated_saying, send_hx};

const RUN: &str = "0123456789abcdef";
const TURN: &str = "t-7";
const HOLD_CEILING: &[&str] = &["show", "release-turn", "refuse-turn"];
const SOON: Duration = Duration::from_secs(5);

/// A `turn.path` record of the held turn in `run`, live, at `offset`.
fn turn_path(offset: u64, run: &str, payload: serde_json::Value) -> FromClient {
    FromClient::Event {
        position: Position {
            generation: "g1".into(),
            offset,
            digest: format!("d{offset}"),
        },
        replayed: false,
        event: TraceEvent {
            seq: offset,
            mark: None,
            run: Some(run.into()),
            turn: Some(TURN.into()),
            kind: Some("turn.path".into()),
            raw: json!({"kind": "turn.path", "run": run, "turn": TURN, "wall_ms": 1, "payload": payload}),
            replayed: false,
        },
    }
}

/// A `held` record's payload, its English holding markup to escape.
fn held(ste: bool) -> serde_json::Value {
    let mut payload = json!({
        "state": "held",
        "by": "tripwire",
        "risky": [{"word": "wipe", "risky_verb": "remove"}],
        "english": "Please wipe the <b>logs</b>",
        "ste": "Clean the logs",
        "hold_ms": 300000,
        "deadline_ns": 1,
        "deadline_wall_ms": 4_102_444_800_000_u64
    });
    if !ste {
        let p = payload.as_object_mut().unwrap();
        p.remove("ste");
        p.remove("risky");
    }
    payload
}

/// karl operated, admin-con stating `hold` where `holds` says so, its
/// ceiling `ceiling`; bea holding `operator` on it.
async fn operated_holding(ceiling: &[&str], holds: bool) -> Option<Operated> {
    let mut stated = vec![
        capability::LOOP,
        capability::GATE,
        capability::PROMPT,
        capability::CHECK,
        capability::SEED,
        capability::MOVE,
    ];
    if holds {
        stated.push(capability::HOLD);
    }
    operated_saying(ceiling, &stated).await
}

/// The hold sent, and waited for until the listener holds it.
async fn hold_sent(o: &mut Operated, offset: u64, payload: serde_json::Value) {
    o.admin_con.send(turn_path(offset, RUN, payload)).await;
    let id: AgentId = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + SOON;
    while o.rig.listener.hold(&id).is_none() {
        assert!(tokio::time::Instant::now() < until, "the hold never stood");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The agent's page with its chat, as `session` reads it, decoded.
async fn chat(o: &Operated, session: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

/// The chat column alone.
fn chat_of(page: &str) -> &str {
    page.split("id=\"chat\"")
        .nth(1)
        .and_then(|r| r.split("</aside>").next())
        .expect("the chat")
}

/// The opening tag of the button whose text is `text`, through its end.
fn button<'a>(panel: &'a str, text: &str) -> &'a str {
    let end = panel
        .find(&format!(">{text}</button>"))
        .unwrap_or_else(|| panic!("{text}: {panel}"));
    let start = panel[..end].rfind("<button").expect("its tag");
    &panel[start..end]
}

/// **The panel stands above the composer while a hold stands** (Spec
/// 6.3): the English with its risky word marked and every text escaped,
/// the STE beside it with the expected verb it lacks, the deadline as
/// text, and Release and Refuse as two plain forms carrying the hold's run
/// and turn, both drawn. The chat's door says "turn held", and the banner
/// above the page names the hold and links to the chat. Its end clears
/// the panel, the door and the banner.
///
/// Perturbations (each measured 2026-12-16): draw the panel below the
/// chat's own words, and the order check fails; give the chat's door no
/// note, and the door's check fails; drop the refresher's sync, and the
/// sync check fails.
#[tokio::test]
async fn the_panel_stands_above_the_composer_while_a_hold_stands() {
    let Some(mut o) = operated_holding(HOLD_CEILING, true).await else {
        return;
    };
    let before = chat(&o, &o.bea_session).await;
    assert!(
        !before.contains("Turn held, waiting for an answer"),
        "{before}"
    );
    assert!(!before.contains("turn held, waiting for an answer"));

    hold_sent(&mut o, 200, held(true)).await;
    let page = chat(&o, &o.bea_session).await;
    let column = chat_of(&page);
    let said = decoded(column);
    let panel_at = said
        .find("Turn held, waiting for an answer")
        .expect("the panel");
    let chat_at = said
        .find(crate::surfaces::cycle::CHAT_SAID)
        .expect("the chat's own words, above its composer");
    assert!(panel_at < chat_at, "the panel stands above the composer");
    assert!(!column.contains("<b>logs"), "the English is escaped");
    assert!(
        said.contains("Please <mark>wipe</mark> the <b>logs</b>"),
        "{said}"
    );
    assert!(said.contains("Clean the logs"), "{said}");
    assert!(
        said.contains("expected \"remove\" (for \"wipe\"), not in the STE"),
        "{said}"
    );
    assert!(said.contains("held until 00:00:00 UTC"), "{said}");
    for (answer, text) in [("release", "Release"), ("refuse", "Refuse")] {
        assert!(
            column.contains(&format!(
                "<form method=\"post\" action=\"/agents/{}/held/{answer}\"",
                o.karl
            )),
            "{answer}"
        );
        assert!(!button(column, text).contains("disabled"), "{text}");
    }
    assert!(column.contains(&format!("name=\"run\" value=\"{RUN}\"")));
    // **A press is never swapped away** (the Planner's review of #459, m2):
    // the refresher and both forms share `#held`'s sync, so the refresh is
    // dropped while a press is in flight and a second click is dropped.
    assert!(
        column.contains(&format!(
            "<div id=\"held\" hx-get=\"/agents/{}/held\" hx-trigger=\"every 5s\" hx-swap=\"innerHTML\" hx-sync=\"this:drop\">",
            o.karl
        )),
        "{column}"
    );
    assert_eq!(column.matches("hx-sync=\"#held:drop\"").count(), 2);
    assert!(column.contains(&format!("name=\"turn\" value=\"{TURN}\"")));
    assert!(column.contains("Open the chat, turn held"), "{column}");
    assert!(
        page.contains(&format!("<a href=\"/agents/{}/loop#chat\">", o.karl))
            && page.contains("turn held, waiting for an answer"),
        "the banner"
    );

    o.admin_con
        .send(turn_path(
            210,
            RUN,
            json!({"state": "released", "line": "release-turn", "uid": 0}),
        ))
        .await;
    let id: AgentId = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + SOON;
    while o.rig.listener.hold(&id).is_some() {
        assert!(
            tokio::time::Instant::now() < until,
            "the hold never cleared"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let after = chat(&o, &o.bea_session).await;
    assert!(!after.contains("Turn held, waiting for an answer"));
    assert!(!after.contains("turn held"));
}

/// **A hold shows what its record carries** (the Planner's word of
/// 2026-12-16; WeaverAgent #814): a tripwire's hold with no STE shows the
/// English alone, no marks and no expected verbs; a loop's hold step,
/// carrying no text, says the step held the turn and shows no texts, its
/// buttons drawn as any hold's.
///
/// Perturbations (each measured 2026-12-16): require the STE in
/// `hold::read`, and the hold never stands; require the English, and the
/// hold step's record sets no hold.
#[tokio::test]
async fn a_hold_shows_what_its_record_carries() {
    let Some(mut o) = operated_holding(HOLD_CEILING, true).await else {
        return;
    };
    hold_sent(&mut o, 200, held(false)).await;
    let page = chat(&o, &o.bea_session).await;
    let column = chat_of(&page);
    assert!(
        column.contains("Turn held, waiting for an answer"),
        "{column}"
    );
    assert!(decoded(column).contains("Please wipe the <b>logs</b>"));
    assert!(!column.contains("<mark>"));
    assert!(!column.contains("Its STE"));
    assert!(!column.contains("not in the STE"));
    assert!(decoded(column).contains("The agent's tripwire held this turn"));

    o.admin_con
        .send(turn_path(
            210,
            RUN,
            json!({"state": "refused", "cause": "hold_ms"}),
        ))
        .await;
    let id: AgentId = o.karl.parse().unwrap();
    let until = tokio::time::Instant::now() + SOON;
    while o.rig.listener.hold(&id).is_some() {
        assert!(
            tokio::time::Instant::now() < until,
            "the hold never cleared"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    hold_sent(
        &mut o,
        220,
        json!({
            "state": "held",
            "by": "hold",
            "risky": [],
            "hold_ms": 300000,
            "deadline_ns": 1,
            "deadline_wall_ms": 4_102_444_800_000_u64
        }),
    )
    .await;
    let page = chat(&o, &o.bea_session).await;
    let column = chat_of(&page);
    let said = decoded(column);
    assert!(said.contains("Turn held, waiting for an answer"), "{said}");
    assert!(
        said.contains("A hold step of the agent's loop held this turn"),
        "{said}"
    );
    assert!(!column.contains("held-texts"));
    assert!(!column.contains("The English"));
    for text in ["Release", "Refuse"] {
        assert!(!button(column, text).contains("disabled"), "{text}");
    }
}

/// **Each button is disabled with why where a condition fails** (Spec
/// 6.3): the ceiling not naming its line, apart for each; the person's
/// grant not carrying it; admin-con not stating `hold`.
///
/// Perturbation (measured 2026-12-16): drop the ceiling's check in
/// `held::why_not`, and Refuse is drawn outside the ceiling.
#[tokio::test]
async fn each_button_is_disabled_with_why_where_a_condition_fails() {
    let Some(mut o) = operated_holding(&["show", "release-turn"], true).await else {
        return;
    };
    hold_sent(&mut o, 200, held(true)).await;
    let page = chat(&o, &o.bea_session).await;
    let column = chat_of(&page);
    assert!(!button(column, "Release").contains("disabled"));
    assert!(button(column, "Refuse").contains("disabled"));
    assert!(
        decoded(column).contains("the connection's ceiling does not name refuse-turn"),
        "{column}"
    );

    let s = o.rig.store().clone();
    let (dee, dee_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    let granted = host::grant_add(&s, &dee, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = chat(&o, &dee_session).await;
    let column = chat_of(&page);
    assert!(button(column, "Release").contains("disabled"));
    assert!(
        decoded(column).contains("your roles on this agent do not carry release-turn"),
        "{column}"
    );

    let Some(mut o) = operated_holding(HOLD_CEILING, false).await else {
        return;
    };
    hold_sent(&mut o, 200, held(true)).await;
    let page = chat(&o, &o.bea_session).await;
    let column = chat_of(&page);
    assert!(button(column, "Release").contains("disabled"));
    assert!(
        decoded(column).contains("admin-con did not state the hold capability"),
        "{column}"
    );
}

/// **The chat re-fetches the panel, and the banners carry the hold**
/// (Spec 6.3, 2.14): `GET /agents/{ag}/held` answers the panel while a
/// hold stands and nothing otherwise, a person without a grant 404 as an
/// unknown agent; the banners' re-fetch names the hold.
///
/// Perturbation (measured 2026-12-16): read no hold in the banners'
/// re-fetch, and the banner check fails.
#[tokio::test]
async fn the_panel_and_the_banner_are_re_fetched() {
    let Some(mut o) = operated_holding(HOLD_CEILING, true).await else {
        return;
    };
    let uri = format!("/agents/{}/held", o.karl);
    let (status, _, none) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!none.contains("held-panel"), "{none}");
    let banners = format!("/availability?agent={}", o.karl);
    let (_, _, quiet) = send_as(&o.rig.app, "GET", &banners, None, &o.bea_session).await;
    assert!(!quiet.contains("turn held"), "{quiet}");

    hold_sent(&mut o, 200, held(true)).await;
    let (status, _, panel) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        panel.contains("Turn held, waiting for an answer"),
        "{panel}"
    );
    assert_eq!(panel.matches("hx-sync=\"#held:drop\"").count(), 2);
    let (_, _, said) = send_as(&o.rig.app, "GET", &banners, None, &o.bea_session).await;
    assert!(said.contains("turn held, waiting for an answer"), "{said}");
    assert!(said.contains(&format!("/agents/{}/loop#chat", o.karl)));

    let s = o.rig.store().clone();
    let (_, dee_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    let (status, _, _) = send_as(&o.rig.app, "GET", &uri, None, &dee_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, _, unseen) = send_as(&o.rig.app, "GET", &banners, None, &dee_session).await;
    assert!(!unseen.contains("turn held"), "{unseen}");
}

/// **A button posts the held ask, parsed first** (Spec 6.3, 7.10): an
/// answer other than release or refuse, and a run outside its shape, are
/// refused 400 with nothing sent; a release reaches admin-con as a
/// `held_turn` naming the hold, and its `turn_released` is said in the
/// panel.
///
/// Perturbation (measured 2026-12-16): take "approve" as a release, and
/// it is not refused 400.
#[tokio::test]
async fn a_button_posts_the_held_ask_parsed_first() {
    let Some(mut o) = operated_holding(HOLD_CEILING, true).await else {
        return;
    };
    hold_sent(&mut o, 200, held(true)).await;
    let body = form(&[("run", RUN), ("turn", TURN)]);
    let (status, _, said) = send_hx(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/held/approve", o.karl),
        Some(body.clone()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    let (status, _, said) = send_hx(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/held/release", o.karl),
        Some(form(&[("run", ""), ("turn", TURN)])),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");

    let asked = {
        let (app, uri, session) = (
            o.rig.app.clone(),
            format!("/agents/{}/held/release", o.karl),
            o.bea_session.clone(),
        );
        tokio::spawn(async move { send_hx(&app, "POST", &uri, Some(body), &session).await })
    };
    let id = loop {
        match tokio::time::timeout(SOON, o.admin_con.recv())
            .await
            .expect("the held turn")
        {
            Some(ToClient::HeldTurn { id, run, turn, .. }) => {
                assert_eq!((run.as_str(), turn.as_str()), (RUN, TURN));
                break id;
            }
            Some(ToClient::Ack { .. }) => {}
            other => panic!("expected a held_turn, got {other:?}"),
        }
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(VerbOutcome {
                verb: "release-turn".into(),
                agent: "karl".into(),
                exit_code: Some(0),
                answer: Some(json!({"kind": "turn_released", "run": RUN, "turn": TURN})),
                raw_stdout: None,
                stderr: None,
                took: None,
            }),
            error: None,
        })
        .await;
    let (status, _, said) = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        decoded(&said)
            .contains("the turn is released: the panel clears on the trace's record of it"),
        "{said}"
    );
}
