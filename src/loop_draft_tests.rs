//! conforms: web-a-draft-is-saved-as-a-loop-only-as-a-saved-version
//!
//! **A draft of Claude Code's saved as a loop** (Spec 7.4; the loop's
//! carry, child 6): read through `weaver-claude`'s `read` ask and saved as
//! the agent's next version, judged as a save, its digest the console's
//! own, its record naming the ask that read it; refused with no read where
//! the person holds no grant, no `operator` or no admin grant; and the
//! pane drawn only where Claude Code's switch is on. The service is a fake
//! at its socket; no test starts a service or Claude Code.

use axum::http::StatusCode;
use base64::Engine;

use crate::admin_tests::{send_as, signed_in};
use crate::claude::client::Client;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_text::{DRAFT_REFUSED_ACTION, digest, draft_action};
use crate::store::test_rows::saved;
use crate::surfaces::loop_page::{DRAFT_NOT_ADMIN, DRAFT_NOT_OPERATOR, draft_view};
use crate::verbs_tests::{Operated, operated};

const PATH: &str = "wires/board.py";

/// A fake `weaver-claude` answering every `read` with `bytes` as the file.
async fn serving(bytes: Vec<u8>) -> Fake {
    Fake::start(move |_line| {
        let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
        serde_json::json!({"file": {"path": PATH, "size": bytes.len(), "bytes": encoded}})
            .to_string()
    })
    .await
}

/// The rig, ada holding admin and, unless `operator` is false, operator on
/// karl.
async fn rigged(operator: bool) -> Option<Operated> {
    let o = operated(&["show"]).await?;
    if operator {
        let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
        assert!(granted.ok, "{}", granted.value);
    }
    Some(o)
}

fn switched_on(o: &Operated, claude: &Fake) -> axum::Router {
    // The tester's socket is never dialed by these tests.
    o.rig
        .with_claude_code(Client::new(claude.socket.clone(), claude.socket.clone()))
}

async fn post_draft(
    app: &axum::Router,
    o: &Operated,
    session: &str,
    version: i32,
) -> (StatusCode, String) {
    let (status, _, body) = send_as(
        app,
        "POST",
        &format!("/agents/{}/loop/draft", o.karl),
        Some(format!("draft=wires%2Fboard.py&version={version}")),
        session,
    )
    .await;
    (status, body)
}

/// The loop's audit records, oldest first: target, action, refusal, outcome.
async fn loop_records(
    o: &Operated,
) -> Vec<(Option<String>, String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT target_id, action, refusal, outcome FROM audit WHERE target_kind = 'loop' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// The `read` asks' rows: identity, path.
async fn reads(o: &Operated) -> Vec<(String, Option<String>)> {
    sqlx::query_as(
        "SELECT ask_id, path FROM claude_ask WHERE ask = 'read' ORDER BY asked_at, ask_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **A draft is saved as the next version, its record naming the read**
/// (Spec 7.4): the service is asked `read` for the path the form names;
/// the version holds the bytes read, CRLF stored as LF, its digest the one
/// Weaver Web computes; the save's first record names that digest, the
/// size and the `read` ask whose row names the path, and its outcome is
/// `ok`; the text enters no audit record.
///
/// Perturbations: write the save's record with a form save's action, and
/// the record names no ask; read the draft at the drafts folder's root
/// (measured 2026-12-05), and its read names no agent.
#[tokio::test]
async fn a_draft_is_saved_as_the_next_version_its_record_naming_the_read() {
    let Some(o) = rigged(true).await else {
        return;
    };
    let text = "def on_turn(board, text):\r\n    return text  # drafted\r\n";
    let claude = serving(text.as_bytes().to_vec()).await;
    let app = switched_on(&o, &claude);
    let (status, body) = post_draft(&app, &o, &o.ada_session, 0).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");

    let seen = claude.seen();
    assert_eq!(seen.len(), 1, "{seen:?}");
    let asked: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    // The draft is read from the agent's folder (child 5d).
    assert_eq!(
        asked,
        serde_json::json!({"ask": "read", "path": PATH, "agent": o.karl.as_str()})
    );

    let karl: AgentId = o.karl.parse().unwrap();
    let head = o
        .rig
        .store()
        .loop_head(&karl)
        .await
        .unwrap()
        .expect("saved");
    let stored = text.replace("\r\n", "\n");
    assert_eq!((head.version, head.text.as_str()), (1, stored.as_str()));
    assert_eq!(head.sha256, digest(&stored));

    let reads = reads(&o).await;
    assert_eq!(reads.len(), 1);
    assert_eq!(reads[0].1.as_deref(), Some(PATH));
    let records = loop_records(&o).await;
    let said = draft_action(&head.sha256, stored.len(), &reads[0].0);
    assert!(
        records
            .iter()
            .any(|(target, action, refusal, outcome)| target.as_deref()
                == Some(head.loop_id.as_str())
                && *action == said
                && refusal.is_none()
                && outcome.is_none()),
        "the first record names the read: {records:?}"
    );
    assert!(
        records
            .iter()
            .any(|(_, action, _, outcome)| *action == said && outcome.as_deref() == Some("ok")),
        "{records:?}"
    );
    let leaked: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit WHERE action LIKE '%drafted%'")
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap();
    assert_eq!(leaked, 0, "the text entered an audit record");
}

/// **A draft is judged as a save** (Spec 7.4): past 262,144 bytes, empty,
/// holding a NUL, a lone carriage return or bytes that are not UTF-8, it is
/// refused with the save's own sentence and nothing is saved; the read was
/// asked and stands recorded, and no save record is written. 262,144 bytes
/// save.
///
/// Perturbation: save the bytes read lossily, unjudged, and the refusals
/// save.
#[tokio::test]
async fn a_draft_is_judged_as_a_save() {
    let Some(o) = rigged(true).await else {
        return;
    };
    let karl: AgentId = o.karl.parse().unwrap();
    for (bytes, said) in [
        (vec![b'a'; 262_145], "262,145 bytes"),
        (Vec::new(), "The file is empty."),
        (b"a\0b\n".to_vec(), "The file holds a NUL byte."),
        (b"a\rb\n".to_vec(), "carriage return"),
        (vec![b'a', 0xff, b'\n'], "The file is not UTF-8."),
    ] {
        let claude = serving(bytes).await;
        let app = switched_on(&o, &claude);
        let (status, body) = post_draft(&app, &o, &o.ada_session, 0).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            body.contains(said) && body.contains("Nothing was saved."),
            "{body}"
        );
        assert_eq!(claude.seen().len(), 1, "the read was asked");
        assert!(o.rig.store().loop_head(&karl).await.unwrap().is_none());
    }
    assert!(loop_records(&o).await.is_empty(), "no save record");
    assert_eq!(reads(&o).await.len(), 5);

    let claude = serving(vec![b'a'; 262_144]).await;
    let app = switched_on(&o, &claude);
    let (status, body) = post_draft(&app, &o, &o.ada_session, 0).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let head = o
        .rig
        .store()
        .loop_head(&karl)
        .await
        .unwrap()
        .expect("saved");
    assert_eq!(head.bytes, 262_144);
}

/// **No read without the save's grant and the ask's** (Spec 7.4, 2.16): a
/// person holding no grant on the agent is answered as for an unknown
/// agent and one holding no `operator` is 403, each with one refusal
/// record and no read; one holding `operator` and no admin grant is
/// refused by Claude Code's admin gate, with no read. Nothing is saved.
///
/// Perturbation: drop the `operator` check, and the admin holding only
/// `observer` has the draft read.
#[tokio::test]
async fn a_draft_is_read_for_an_operator_holding_admin_alone() {
    let Some(o) = rigged(false).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let claude = serving(b"loop = 1\n".to_vec()).await;
    let app = switched_on(&o, &claude);

    let (_, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let (status, _) = post_draft(&app, &o, &cay_session, 0).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let granted = host::grant_add(&s, &o.ada, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, body) = post_draft(&app, &o, &o.ada_session, 0).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    let refusals: Vec<_> = loop_records(&o)
        .await
        .into_iter()
        .filter(|(_, action, refusal, _)| action == DRAFT_REFUSED_ACTION && refusal.is_some())
        .collect();
    assert_eq!(refusals.len(), 2, "{refusals:?}");

    // bea holds operator and no admin grant.
    let (status, body) = post_draft(&app, &o, &o.bea_session, 0).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");

    assert!(
        claude.seen().is_empty(),
        "a draft was read: {:?}",
        claude.seen()
    );
    assert!(reads(&o).await.is_empty());
    assert!(s.loop_head(&karl).await.unwrap().is_none());
}

/// **A refused read and a stale head save nothing** (Spec 7.4): the
/// service's refusal is drawn in its words, the read's outcome `failed`;
/// a draft saved against a head that moved is stale, 409, its save
/// `failed`.
#[tokio::test]
async fn a_refused_read_or_a_moved_head_saves_nothing() {
    let Some(o) = rigged(true).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let claude = Fake::start(|_| {
        r#"{"refused":{"word":"outside","message":"the path leaves the drafts folder."}}"#.into()
    })
    .await;
    let app = switched_on(&o, &claude);
    let (status, body) = post_draft(&app, &o, &o.ada_session, 0).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body.contains("(outside): the path leaves the drafts folder."),
        "{body}"
    );
    assert!(s.loop_head(&karl).await.unwrap().is_none());

    saved(&s, &o.ada, &karl, 0, "loop = 1\n").await;
    let claude = serving(b"loop = 2\n".to_vec()).await;
    let app = switched_on(&o, &claude);
    let (status, body) = post_draft(&app, &o, &o.ada_session, 0).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!((head.version, head.text.as_str()), (1, "loop = 1\n"));
    let records = loop_records(&o).await;
    assert!(
        records.iter().any(|(_, action, _, outcome)| action
            .contains(" from the draft read by ca-")
            && outcome.as_deref() == Some("failed")),
        "{records:?}"
    );
}

/// **The pane, where the switch is on, and its reasons** (Spec 7.4): off,
/// the loop page draws no From a draft pane and the path is not served;
/// on, an operator holding admin is offered it at the version read, and an
/// operator without admin sees it disabled with the reason.
///
/// Perturbation: draw the pane offered whatever its reason, and bea's form
/// is enabled.
#[tokio::test]
async fn the_draft_pane_is_drawn_where_the_switch_is_on() {
    assert_eq!(draft_view(true, true).reason, "");
    assert_eq!(draft_view(false, true).reason, DRAFT_NOT_OPERATOR);
    assert_eq!(draft_view(false, false).reason, DRAFT_NOT_OPERATOR);
    assert_eq!(draft_view(true, false).reason, DRAFT_NOT_ADMIN);

    let Some(o) = rigged(true).await else {
        return;
    };
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page.contains("from-a-draft"), "{page}");
    let (status, _) = post_draft(&o.rig.app, &o, &o.ada_session, 0).await;
    assert!(
        matches!(
            status,
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
        ),
        "{status}"
    );

    let claude = serving(b"loop = 1\n".to_vec()).await;
    let app = switched_on(&o, &claude);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    let form = format!(
        "<form method=\"post\" action=\"/agents/{}/loop/draft\">\n  <input type=\"hidden\" name=\"version\" value=\"0\">",
        o.karl
    );
    assert!(page.contains(&form), "{page}");
    assert!(
        page.contains("<button type=\"submit\">Save the draft</button>"),
        "{page}"
    );
    assert!(!page.contains(DRAFT_NOT_ADMIN), "{page}");

    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(page.contains(DRAFT_NOT_ADMIN), "{page}");
    assert!(page.contains(" disabled>Save the draft</button>"), "{page}");
    assert!(claude.seen().is_empty(), "a page's load asks nothing");
}
