//! conforms: web-claude-codes-strip-stands-on-the-loop-page-for-an-admin
//!
//! **Claude Code's strip on today's Loop page** (Spec 2.16 and 6.3; the
//! checkpoint's act C5): drawn only where Claude Code's switch is on, its
//! three forms, send, read a run and read a file, posting to the panel's
//! own routes for a person holding the admin grant and its reason for any
//! other; a page's load asks nothing, and a send from the strip is the
//! panel's send, recorded. The service is a fake at its socket.

use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::claude::client::Client;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::loop_tests::decoded;
use crate::surfaces::loop_page::STRIP_NOT_ADMIN;
use crate::verbs_tests::{Operated, operated};

/// The rig, ada holding admin and operator on karl, bea operator alone.
async fn rigged() -> Option<Operated> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some(o)
}

async fn serving() -> Fake {
    Fake::start(|_| serde_json::json!({"sent": {"run": "cr-0123456789abcdef"}}).to_string()).await
}

/// **The strip stands only where the switch is on, its forms for an
/// admin**: with the switch off, no strip; on, ada's page holds the three
/// forms, each posting to the panel's route and drawing its answer in the
/// strip; bea, who holds no admin grant, sees the strip's reason and no
/// form; a page's load asks nothing.
///
/// Perturbation: draw the strip's forms whatever the admin grant, and
/// bea's page holds them.
#[tokio::test]
async fn the_strip_stands_for_an_admin_where_the_switch_is_on() {
    let Some(o) = rigged().await else {
        return;
    };
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page.contains("claude-code-strip"), "{page}");

    let fake = serving().await;
    let app = o
        .rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()));
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    for (route, target) in [
        ("send", "strip-send-answer"),
        ("run", "strip-run-answer"),
        ("read", "strip-read-answer"),
    ] {
        let form = format!(
            "<form method=\"post\" action=\"/admin/claude-code/{route}\" class=\"field\" hx-post=\"/admin/claude-code/{route}\" hx-target=\"#{target}\""
        );
        assert!(page.contains(&form), "{route}: {page}");
        assert!(
            page.contains(&format!("<div id=\"{target}\"></div>")),
            "{page}"
        );
    }
    assert!(!page.contains(STRIP_NOT_ADMIN), "{page}");

    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(page.contains("claude-code-strip"), "{page}");
    assert!(page.contains(STRIP_NOT_ADMIN), "{page}");
    assert!(
        !page.contains("action=\"/admin/claude-code/send\""),
        "{page}"
    );
    assert!(fake.seen().is_empty(), "a page's load asks nothing");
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
    let fake = serving().await;
    let app = o
        .rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()));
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
