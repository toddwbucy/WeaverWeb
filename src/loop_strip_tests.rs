//! conforms: web-claude-codes-strip-stands-on-the-loop-page-for-an-admin
//!
//! **Claude Code's strip on the Loop page** (Spec 2.16 and 6.3; act J4):
//! the grid's bottom strip, two tabs that are plain links carrying the
//! query member `strip`. Claude Code's tab, where the switch is on and for
//! a person holding the admin grant, holds the composer and two rows, the
//! run and the drafts folder, its five forms posting to Claude Code's own
//! routes; with the switch off it says so, and for any other person it
//! says why, with no form. A page's load asks nothing, every answer lands
//! in a row the strip holds, and a send from the strip is the panel's
//! send, recorded. Today's panes hold no strip. Talk to the agent's tab
//! (act J4, child 2) holds the turn's composer where the person's grants
//! carry `turn` and gate-con is connected, else why not; a turn from it is
//! the reading surface's turn, its answer drawn in the tab's row and its
//! text in no record. The services are fakes at their sockets.

use std::sync::{Arc, Mutex};

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, panel_answers, post_form, tested_answers};
use crate::host;
use crate::link::frames::FromClient;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::surfaces::loop_grid::{
    STRIP_NOT_ADMIN, STRIP_OFF, TALK_NO_GATE, TALK_NOT_CARRIED, TALK_NOT_CONNECTED, TALK_SHARED,
    talk_said,
};
use crate::verbs_tests::{
    Operated, SAID, assert_fragment, close, dial_gate, operated, place_hx, take_turn, wait_records,
};

/// The rig, ada holding admin and operator on karl, bea operator alone.
async fn rigged() -> Option<Operated> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some(o)
}

/// weaver-claude and weaver-wire-test, as the panel's fakes answer.
async fn fakes() -> (Fake, Fake) {
    let status = Arc::new(Mutex::new(
        r#"{"credential":{"state":"not_set"}}"#.to_owned(),
    ));
    (
        Fake::start(panel_answers(status)).await,
        Fake::start(tested_answers).await,
    )
}

/// The strip's five forms: the route each posts to, and the row its answer
/// lands in.
const FORMS: [(&str, &str); 5] = [
    ("send", "run-answer"),
    ("run", "run-answer"),
    ("read", "read-answer"),
    ("test", "read-answer"),
    ("missing", "read-answer"),
];

/// Whether the page holds a form posting to one of Claude Code's routes.
fn holds_a_form(page: &str) -> bool {
    page.contains("action=\"/admin/claude-code/")
}

/// The opening tag of the form posting to `route`.
fn form_tag<'p>(page: &'p str, route: &str) -> &'p str {
    let from = page
        .find(&format!(
            "<form method=\"post\" action=\"/admin/claude-code/{route}\""
        ))
        .unwrap_or_else(|| panic!("a form posting {route}: {page}"));
    let to = from + page[from..].find('>').expect("the tag's end");
    &page[from..to]
}

/// Every `hx-target` an answer names.
fn targets(answer: &str) -> Vec<String> {
    answer
        .split("hx-target=\"#")
        .skip(1)
        .map(|rest| rest[..rest.find('"').unwrap()].to_owned())
        .collect()
}

/// **The strip's Claude Code tab stands for an admin where the switch is
/// on**: off, it says the switch is off and holds no form; on, ada's page
/// holds the five forms, each posting to Claude Code's own route with its
/// answer drawn in the strip's row for it, and both rows; bea, who holds no
/// admin grant, reads the strip's reason and no form; a page's load asks
/// nothing; today's panes hold no strip.
///
/// Perturbation: draw the forms whatever the admin grant, and bea's page
/// holds them; draw them whatever the switch, and the page off holds them.
#[tokio::test]
async fn the_strip_stands_for_an_admin_where_the_switch_is_on() {
    let Some(o) = rigged().await else {
        return;
    };
    let uri = format!("/agents/{}/loop", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(
        page.contains("<section class=\"loop-strip\" id=\"strip\""),
        "{page}"
    );
    assert!(page.contains(STRIP_OFF), "{page}");
    assert!(!holds_a_form(&page), "{page}");

    let (claude, tester) = fakes().await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    for (route, target) in FORMS {
        let tag = form_tag(&page, route);
        assert!(
            tag.contains(&format!("hx-post=\"/admin/claude-code/{route}\"")),
            "{tag}"
        );
        assert!(tag.contains(&format!("hx-target=\"#{target}\"")), "{tag}");
    }
    assert!(
        form_tag(&page, "send").contains("class=\"strip-compose\""),
        "the send is the composer"
    );
    for target in ["run-answer", "read-answer"] {
        assert!(
            page.contains(&format!("<div id=\"{target}\"></div>")),
            "{page}"
        );
    }
    assert!(!page.contains(STRIP_NOT_ADMIN), "{page}");
    assert!(!page.contains(STRIP_OFF), "{page}");

    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(page.contains(STRIP_NOT_ADMIN), "{page}");
    assert!(!holds_a_form(&page), "{page}");

    let panes = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&app, "GET", &panes, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page.contains("claude-code-strip"), "{page}");
    assert!(
        !page.contains("action=\"/admin/claude-code/send\""),
        "{page}"
    );
    assert!(claude.seen().is_empty(), "a page's load asks nothing");
    assert!(tester.seen().is_empty(), "a page's load asks nothing");
}

/// What the Talk tab's band says after the agent's name.
const TALK_BAND: &str = "Nothing here edits the loop. Every turn lands in the trace.";

/// The gate's symbol on Talk to the agent's tab (the unified design's
/// LoopWide), the staged part's double side bars.
const GATE_MARK: &str = "<svg class=\"gate-mark\" viewBox=\"0 0 26 18\" aria-hidden=\"true\"><rect x=\"1\" y=\"1\" width=\"24\" height=\"16\"/><path d=\"M5 1v16M21 1v16\"/></svg>";

/// **The strip's tabs are links**: Claude Code's is shown by default, the
/// query member `strip=talk` shows Talk to the agent's, which with no
/// gate-con connected says so and holds no form, and each tab's link keeps
/// the selected object. Claude Code's says its rule under its title; Talk
/// to the agent's is marked apart, the gate's symbol and "through the
/// gate" on its tab and a band saying it edits nothing.
///
/// Perturbations: read no `strip` member, and the page asked for Talk to
/// the agent shows Claude Code's tab; draw the band on both tabs, and
/// Claude Code's holds it.
#[tokio::test]
async fn the_strips_tabs_are_links_that_keep_the_selected_object() {
    let Some(o) = rigged().await else {
        return;
    };
    let (claude, tester) = fakes().await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    let page_of = |query: &str| format!("/agents/{}/loop{query}", o.karl);
    let (_, _, page) = send_as(&app, "GET", &page_of(""), None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{k}/loop#strip\" class=\"here\" aria-current=\"page\">Claude Code <span class=\"pill\">edits the loop</span></a><a href=\"/agents/{k}/loop?strip=talk#strip\">{GATE_MARK}Talk to the agent <span class=\"pill\">through the gate</span></a>",
            k = o.karl
        )),
        "{page}"
    );
    // Claude Code's tab says its rule under its title, and no band.
    assert!(
        page.contains(crate::surfaces::loop_grid::CLAUDE_RULES) && !page.contains(TALK_BAND),
        "{page}"
    );

    let (_, _, page) = send_as(&app, "GET", &page_of("?strip=talk"), None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{k}/loop?strip=talk#strip\" class=\"here\" aria-current=\"page\">{GATE_MARK}Talk to the agent <span class=\"pill\">through the gate</span></a>",
            k = o.karl
        )),
        "{page}"
    );
    assert!(page.contains(TALK_NOT_CONNECTED), "{page}");
    assert!(!holds_a_form(&page) && !page.contains("/turn\""), "{page}");
    // Talk to the agent's is marked apart: the band saying it edits
    // nothing, and not Claude Code's rule.
    assert!(
        page.contains(
            "<p class=\"strip-band\"><span class=\"status hold\">test turn</span> A test chat with "
        ) && page.contains(&format!("itself, through its gate. {TALK_BAND}"))
            && !page.contains(crate::surfaces::loop_grid::CLAUDE_RULES),
        "{page}"
    );

    let object = "ob-0000000000000001";
    let (_, _, page) = send_as(
        &app,
        "GET",
        &page_of(&format!("?object={object}")),
        None,
        &o.ada_session,
    )
    .await;
    let page = decoded(&page);
    for href in [
        format!("/agents/{}/loop?object={object}#strip", o.karl),
        format!("/agents/{}/loop?strip=talk&object={object}#strip", o.karl),
    ] {
        assert!(
            page.contains(&format!("<a href=\"{href}\"")),
            "{href}: {page}"
        );
    }
    assert!(claude.seen().is_empty() && tester.seen().is_empty());
}

/// **Every answer lands in a row the strip holds**: each of the five asks,
/// posted as the strip posts it, answers a fragment whose every chained
/// form targets its own row on the Loop page: Read the run, Read again and
/// Stop (a running run's) the run's, Read and Run its test the drafts
/// folder's. The run names
/// its draft, `board`, and that draft's Test answers that it passed.
///
/// Perturbations: leave a fragment's test target as the panel's old
/// `#test-answer`, and the run's answer names a row the strip does not
/// hold; point Run its test at `#run-answer`, and its row is not the
/// drafts folder's (the review of 2026-12-04).
#[tokio::test]
async fn every_answer_lands_in_a_row_the_strip_holds() {
    let Some(o) = rigged().await else {
        return;
    };
    let (claude, tester) = fakes().await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    let uri = format!("/agents/{}/loop", o.karl);
    let (_, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    let page = decoded(&page);
    let mut named: Vec<String> = Vec::new();
    for (route, fields) in [
        (
            "send",
            vec![("message", "Write the pair board."), ("context", "")],
        ),
        ("run", vec![("run", "cr-0123456789abcdef")]),
        ("read", vec![("path", "board.py")]),
        ("test", vec![("draft", "board")]),
        ("missing", vec![]),
    ] {
        let (status, answer) = post_form(
            &app,
            &format!("/admin/claude-code/{route}"),
            &fields,
            &o.ada_session,
            true,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{route}: {answer}");
        for target in targets(&answer) {
            assert!(
                page.contains(&format!("id=\"{target}\"")),
                "{route}'s answer targets #{target}, which the strip does not hold: {answer}"
            );
        }
        let forms = chained(&answer);
        for (label, target) in &forms {
            let row = match label.as_str() {
                "Read the run" | "Read again" | "Stop" => "run-answer",
                "Read" | "Run its test" => "read-answer",
                other => panic!("{route}'s answer holds an unexpected form {other}: {answer}"),
            };
            assert_eq!(target, row, "{route}'s {label}: {answer}");
        }
        named.extend(
            forms
                .into_iter()
                .map(|(label, _)| format!("{route}: {label}")),
        );
        match route {
            "run" => assert!(
                answer.contains("name=\"draft\" value=\"board\""),
                "the run names its draft: {answer}"
            ),
            "test" => assert!(
                answer.contains("passed") && answer.contains("42 ms"),
                "the draft's test passed: {answer}"
            ),
            _ => {}
        }
    }
    for expected in [
        "send: Read the run",
        "run: Read again",
        "run: Read",
        "run: Run its test",
    ] {
        assert!(named.iter().any(|n| n == expected), "{expected}: {named:?}");
    }
}

/// Each chained form of an answer: its button's words and its `hx-target`
/// row, `#` taken off.
fn chained(answer: &str) -> Vec<(String, String)> {
    answer
        .split("<form ")
        .skip(1)
        .map(|form| {
            let form = &form[..form.find("</form>").expect("the form's close")];
            let target = form
                .split("hx-target=\"#")
                .nth(1)
                .and_then(|t| t.split('"').next())
                .expect("a chained form's target");
            let label = form
                .rsplit("</button>")
                .nth(1)
                .and_then(|b| b.rsplit('>').next())
                .expect("a chained form's button");
            (label.to_owned(), target.to_owned())
        })
        .collect()
}

/// **A send from the strip is the panel's send**: the strip's form posts to
/// the panel's route, the service is asked `send` with the message, and the
/// ask is one row and one first record with its outcome, as the panel's
/// asks are.
#[tokio::test]
async fn a_send_from_the_strip_is_the_panels_send() {
    let Some(o) = rigged().await else {
        return;
    };
    let (fake, tester) = fakes().await;
    let app = o
        .rig
        .with_claude_code(Client::new(fake.socket.clone(), tester.socket.clone()));
    let (status, _, body) = send_as(
        &app,
        "POST",
        "/admin/claude-code/send",
        Some("message=Write+the+pair+put_turn.&context=".to_owned()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let seen = fake.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    let asked: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(asked["ask"], "send");
    assert_eq!(asked["message"], "Write the pair put_turn.");
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT a.action, a.outcome FROM audit a WHERE a.action = 'claude-code send' ORDER BY at",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap();
    assert!(
        rows.iter().any(|(_, outcome)| outcome.is_none()),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|(_, outcome)| outcome.as_deref() == Some("ok")),
        "{rows:?}"
    );
}

/// The opening tag of the strip's turn form on agent `karl`'s grid page.
fn turn_tag<'p>(page: &'p str, karl: &str) -> Option<&'p str> {
    let from = page.find(&format!(
        "<form method=\"post\" action=\"/agents/{karl}/turn\""
    ))?;
    let to = from + page[from..].find('>').expect("the tag's end");
    Some(&page[from..to])
}

/// **Why Talk to the agent's tab holds no composer**, in the agent page's
/// order (Spec 2.13): gate-con not made first, then no `turn`, then
/// gate-con not connected; with all three met, the composer.
#[test]
fn the_talk_tabs_reasons_take_the_agent_pages_order() {
    assert_eq!(talk_said(true, false, false), Some(TALK_NO_GATE));
    assert_eq!(talk_said(true, true, true), Some(TALK_NO_GATE));
    assert_eq!(talk_said(false, false, true), Some(TALK_NOT_CARRIED));
    assert_eq!(talk_said(false, false, false), Some(TALK_NOT_CARRIED));
    assert_eq!(talk_said(false, true, false), Some(TALK_NOT_CONNECTED));
    assert_eq!(talk_said(false, true, true), None);
}

/// **Talk to the agent's tab holds the turn's composer** where the
/// person's grants carry `turn` and gate-con is connected, whatever the
/// admin grant and whatever Claude Code's switch: its form posts to the
/// agent's turn route and its answer lands in the tab's own row. An
/// observer, whose grant carries no `turn`, is told why and given no form;
/// the shared-conversation note stands only where a second enabled person
/// holds `turn`.
///
/// Perturbations: draw the composer whatever the person's grants, and the
/// observer's page holds the form; draw the shared note whatever the
/// holders, and the lone holder's page carries it.
#[tokio::test]
async fn the_talk_tab_holds_the_composer_where_turn_is_carried_and_gate_con_is_connected() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let uri = format!("/agents/{}/loop?strip=talk", o.karl);
    let page_as = |session: String| {
        let (app, uri) = (o.rig.app.clone(), uri.clone());
        async move {
            let (status, _, page) = send_as(&app, "GET", &uri, None, &session).await;
            assert_eq!(status, StatusCode::OK, "{page}");
            decoded(&page)
        }
    };
    let page = page_as(o.bea_session.clone()).await;
    assert!(page.contains(TALK_NOT_CONNECTED), "no gate-con: {page}");
    assert!(turn_tag(&page, &o.karl).is_none(), "{page}");

    let _gate = dial_gate(&o).await;
    let page = page_as(o.bea_session.clone()).await;
    let tag = turn_tag(&page, &o.karl).unwrap_or_else(|| panic!("the composer: {page}"));
    assert!(
        tag.contains(&format!("hx-post=\"/agents/{}/turn\"", o.karl))
            && tag.contains("hx-target=\"#talk-answer\"")
            && tag.contains("hx-indicator=\"#talk-asked\""),
        "{tag}"
    );
    assert!(page.contains("id=\"talk-answer\""), "{page}");
    assert!(page.contains("name=\"text\""), "{page}");
    assert!(!page.contains(TALK_SHARED), "one holder: no note: {page}");
    assert!(
        !holds_a_form(&page),
        "no Claude Code form on this tab: {page}"
    );

    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = page_as(cara_session).await;
    assert!(page.contains(TALK_NOT_CARRIED), "{page}");
    assert!(turn_tag(&page, &o.karl).is_none(), "{page}");

    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = page_as(o.bea_session.clone()).await;
    assert!(page.contains(TALK_SHARED), "two holders: the note: {page}");
    assert!(turn_tag(&page, &o.karl).is_some(), "{page}");
}

/// **A turn from the strip is the agent's turn**: posted as the tab posts
/// it, through htmx, it reaches gate-con as a turn frame carrying the text,
/// its answer is a fragment for the tab's row drawing the agent's answer,
/// and its records, the first and the outcome, hold nothing of the text. Nothing is saved: the
/// loop's head is as it was.
#[tokio::test]
async fn a_turn_from_the_strip_is_the_agents_turn() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    let head = o
        .rig
        .store()
        .loop_head(&o.karl.parse::<crate::store::AgentId>().unwrap())
        .await
        .unwrap()
        .map(|h| h.sha256);
    let placed = place_hx(&o.rig, &o.bea_session, &o.karl, SAID);
    let (id, text) = take_turn(&mut gate).await;
    assert_eq!(text, SAID);
    gate.send(FromClient::Turn {
        id,
        close: Some(close("answered", Some("a reply"), None, None)),
        error: None,
    })
    .await;
    let (status, _, body) = placed.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_fragment(&body);
    assert!(
        decoded(&body).contains("the agent's answer") && body.contains("a reply"),
        "{body}"
    );
    assert!(!body.contains(SAID), "{body}");
    let records = wait_records(&o, "the first record and its outcome", |r| r.len() == 2).await;
    assert!(records.iter().all(|r| r.action == "turn"), "{records:#?}");
    assert!(!format!("{records:?}").contains(SAID), "{records:#?}");
    let after = o
        .rig
        .store()
        .loop_head(&o.karl.parse::<crate::store::AgentId>().unwrap())
        .await
        .unwrap()
        .map(|h| h.sha256);
    assert_eq!(head, after, "a turn saves no loop");
}
