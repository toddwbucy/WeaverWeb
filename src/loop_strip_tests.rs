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
//! send, recorded. Today's panes hold no strip. The services are fakes at
//! their sockets.

use std::sync::{Arc, Mutex};

use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, panel_answers, post_form, tested_answers};
use crate::host;
use crate::loop_tests::decoded;
use crate::surfaces::loop_grid::{STRIP_NOT_ADMIN, STRIP_OFF, TALK_NOT_YET};
use crate::verbs_tests::{Operated, operated};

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

/// **The strip's tabs are links**: Claude Code's is shown by default, the
/// query member `strip=talk` shows Talk to the agent's, which says it comes
/// in a later act and holds no form, and each tab's link keeps the selected
/// object.
///
/// Perturbation: read no `strip` member, and the page asked for Talk to the
/// agent shows Claude Code's tab.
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
            "<a href=\"/agents/{k}/loop#strip\" class=\"here\" aria-current=\"page\">Claude Code</a><a href=\"/agents/{k}/loop?strip=talk#strip\">Talk to the agent</a>",
            k = o.karl
        )),
        "{page}"
    );

    let (_, _, page) = send_as(&app, "GET", &page_of("?strip=talk"), None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{k}/loop?strip=talk#strip\" class=\"here\" aria-current=\"page\">Talk to the agent</a>",
            k = o.karl
        )),
        "{page}"
    );
    assert!(page.contains(TALK_NOT_YET), "{page}");
    assert!(!holds_a_form(&page), "{page}");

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
/// form (Read the run, Read, Run its test, Read again) targets a row on the
/// Loop page, the run's or the drafts folder's.
///
/// Perturbation: leave a fragment's test target as the panel's old
/// `#test-answer`, and the run's answer names a row the strip does not
/// hold.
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
        ("test", vec![("draft", "board.py")]),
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
            named.push(target);
        }
    }
    for target in ["run-answer", "read-answer"] {
        assert!(named.iter().any(|n| n == target), "{named:?}");
    }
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
