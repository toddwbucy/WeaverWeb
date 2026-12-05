//! conforms: web-claude-code-conversation-is-drawn-from-the-store
//!
//! **The agent's conversation in the Loop page's Claude column**
//! (`src/surfaces/claude_conversation.rs`; Spec 6.3, 2.16; act of
//! 2026-12-05, child 5c): a turn posted from the column is its box, which
//! re-reads itself until the turn's end and then stops; the column draws
//! the conversation from the store, so a page's load asks weaver-claude
//! nothing; every grant holder reads it, a person holding the admin grant
//! alone writes it, and a person holding no grant learns nothing; a lost
//! session is said where it happened; the development line says the mode
//! weaver-claude answers. weaver-claude is a fake at its socket.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, post_form, tested_answers};
use crate::claude_conversation_tests::{Turns, ended};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::surfaces::claude_conversation::{
    DEVELOPMENT, MODE, NO_TURN_YET, READ_ONLY, SEND_AGAIN, SESSION_LOST, SESSION_LOST_NEXT,
};
use crate::verbs_tests::{Operated, operated};

/// The rig: ada holding admin and operator on karl, bea operator alone,
/// and the column over a fake weaver-claude that runs turns.
async fn rigged(turns: &Turns) -> Option<(Operated, axum::Router, Fake, Fake)> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let answering = turns.clone();
    let claude = Fake::start(move |line| answering.answer(line)).await;
    let tester = Fake::start(tested_answers).await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    Some((o, app, claude, tester))
}

/// A turn posted from the column through htmx, as the composer posts it.
async fn post_turn(
    app: &axum::Router,
    karl: &str,
    fields: &[(&str, &str)],
    session: &str,
) -> (StatusCode, String) {
    post_form(
        app,
        &format!("/agents/{karl}/claude/turn"),
        fields,
        session,
        true,
    )
    .await
}

/// The `ct-` identity of the first turn's box an answer holds.
fn turn_of(answer: &str) -> String {
    let from = answer
        .find("id=\"turn-ct-")
        .unwrap_or_else(|| panic!("a turn's box: {answer}"))
        + "id=\"turn-".len();
    answer[from..from + 19].to_owned()
}

/// The opening tag of the element whose id is `id`.
fn tag_of<'p>(page: &'p str, id: &str) -> &'p str {
    let at = page
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("an element {id}: {page}"));
    let from = page[..at].rfind('<').expect("the tag's start");
    let to = at + page[at..].find('>').expect("the tag's end");
    &page[from..to]
}

/// How many asks weaver-claude was given.
fn asked(claude: &Fake) -> usize {
    claude.seen().len()
}

/// **A turn from the column is its box, re-read until its end**: the
/// composer posts the core's send naming the agent, its answer the turn's
/// box, running and re-reading itself every second, with the writer, the
/// message, the chip of the object it rode with, and the composer's field
/// emptied out of band; once the turn ends its box carries no trigger and
/// holds the reply, the end and the files the run wrote, each with a Read
/// naming the agent. The page draws the box from the store with the
/// composer and the development line's load, and holds none of the old
/// boxes; its load asks weaver-claude nothing.
///
/// Perturbations (measured 2026-12-05): re-read an ended turn's box too,
/// and the ended box carries the trigger; derive no chip, and the box
/// names no object; empty no composer, and the answer holds no field out
/// of band; keep no files at the end, and the ended box lists none.
#[tokio::test]
async fn a_turn_from_the_column_is_its_box_re_read_until_its_end() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let uri = format!("/agents/{}/loop", o.karl);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(page.contains(NO_TURN_YET), "{page}");

    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[
            ("message", "Draft put_turn."),
            ("context", ""),
            ("object", "put_turn"),
            ("card", "process gate decoder\r\n"),
        ],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let turn = turn_of(&answer);
    let running = tag_of(&answer, &format!("turn-{turn}"));
    assert!(
        running.contains(&format!(
            "hx-get=\"/agents/{}/claude/turns/{turn}\" hx-trigger=\"every 1s\" hx-swap=\"outerHTML\"",
            o.karl
        )),
        "{running}"
    );
    assert!(answer.contains("<pre>Draft put_turn.</pre>"), "{answer}");
    assert!(
        answer.contains("<span class=\"kind\">about</span> <span class=\"mono\">put_turn</span>"),
        "{answer}"
    );
    let field = tag_of(&answer, "composer-message");
    assert!(field.contains("hx-swap-oob=\"true\""), "{field}");
    let sent: serde_json::Value = serde_json::from_str(
        claude
            .seen()
            .iter()
            .find(|line| line.contains("\"send\""))
            .expect("a send"),
    )
    .unwrap();
    assert_eq!(sent["agent"], o.karl.as_str());

    ended(o.rig.store(), 1).await;
    let (status, _, ended_box) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/claude/turns/{turn}", o.karl),
        None,
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ended_box}");
    let ended_box = decoded(&ended_box);
    assert!(
        !tag_of(&ended_box, &format!("turn-{turn}")).contains("hx-trigger"),
        "{ended_box}"
    );
    assert!(ended_box.contains("<pre>Drafting.</pre>"), "{ended_box}");
    assert!(
        ended_box.contains("<span class=\"status ok\">done</span>"),
        "{ended_box}"
    );
    assert!(
        ended_box.contains("<span class=\"mono\">put_turn.py</span>")
            && ended_box.contains(&format!(
                "<input type=\"hidden\" name=\"agent\" value=\"{}\">",
                o.karl
            )),
        "{ended_box}"
    );

    let before = asked(&claude);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert_eq!(asked(&claude), before, "a page's load asks nothing");
    assert!(page.contains(&format!("id=\"turn-{turn}\"")), "{page}");
    assert!(!page.contains(NO_TURN_YET), "{page}");
    let compose = page
        .find(&format!("action=\"/agents/{}/claude/turn\"", o.karl))
        .map(|at| &page[at..at + page[at..].find('>').unwrap()])
        .expect("the composer");
    assert!(
        compose.contains("hx-target=\"#conversation\" hx-swap=\"beforeend\""),
        "{compose}"
    );
    assert!(
        page.contains(&format!("hx-post=\"{MODE}\" hx-trigger=\"load\"")),
        "{page}"
    );
    for gone in ["send", "run", "test", "missing"] {
        assert!(
            !page.contains(&format!("action=\"/admin/claude-code/{gone}\"")),
            "the box posting {gone} is gone: {page}"
        );
    }
}

/// **Every grant holder reads the conversation; the admin grant writes
/// it**: bea, operator on karl without the admin grant, reads the turns
/// and the read-only line, with no composer, no development line and no
/// Stop or Read, and her post is refused before any ask; cara, holding no
/// grant, is answered as for an unknown agent on the page and on the box;
/// a turn not of the conversation is unknown and one not of a turn's
/// shape refused.
///
/// Perturbation (measured 2026-12-05): give the composer to every grant
/// holder, and bea's page holds it.
#[tokio::test]
async fn every_grant_holder_reads_and_the_admin_grant_writes() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let (_, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let turn = turn_of(&answer);
    ended(o.rig.store(), 1).await;

    let uri = format!("/agents/{}/loop", o.karl);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(page.contains(&format!("id=\"turn-{turn}\"")), "{page}");
    assert!(page.contains(READ_ONLY), "{page}");
    assert!(!page.contains("/claude/turn\""), "no composer: {page}");
    assert!(!page.contains(MODE), "no development line: {page}");
    assert!(
        !page.contains("/admin/claude-code/"),
        "no Stop or Read: {page}"
    );
    let box_uri = format!("/agents/{}/claude/turns/{turn}", o.karl);
    let (status, _, _) = send_as(&app, "GET", &box_uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let before = asked(&claude);
    let (status, refused) = post_turn(
        &app,
        &o.karl,
        &[("message", "Mine."), ("context", "")],
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "drawn in place: {refused}");
    assert!(
        refused.contains("not sent") && refused.contains("403"),
        "{refused}"
    );
    assert_eq!(asked(&claude), before, "refused before any ask");

    let s = o.rig.store().clone();
    let (_, cara) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let (status, _, page) = send_as(&app, "GET", &uri, None, &cara).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!page.contains("Draft put_turn."), "{page}");
    let (status, _, body) = send_as(&app, "GET", &box_uri, None, &cara).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!body.contains("Draft put_turn."), "{body}");

    let (status, _, _) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/claude/turns/ct-0000000000000000", o.karl),
        None,
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/claude/turns/cr-0000000000000000", o.karl),
        None,
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// **A lost session is said where it happened**: the send weaver-claude
/// refuses `session_lost` is drawn as sending again, the column then says
/// the next message begins a new session, and once it has run the notice
/// stands between the turns before and after the loss.
///
/// Perturbation (measured 2026-12-05): say no notice between sessions, and
/// the page after the loss holds none.
#[tokio::test]
async fn a_lost_session_is_said_where_it_happened() {
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let (_, first) = post_turn(
        &app,
        &o.karl,
        &[("message", "One."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let first = turn_of(&first);
    ended(o.rig.store(), 1).await;
    *turns.refuse_continued.lock().unwrap() = true;
    let (status, refused) = post_turn(
        &app,
        &o.karl,
        &[("message", "Two."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(decoded(&refused).contains(SEND_AGAIN), "{refused}");
    let uri = format!("/agents/{}/loop", o.karl);
    let (_, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(page.contains(SESSION_LOST_NEXT), "{page}");

    *turns.refuse_continued.lock().unwrap() = false;
    let (_, third) = post_turn(
        &app,
        &o.karl,
        &[("message", "Two, again."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let third = turn_of(&third);
    ended(o.rig.store(), 2).await;
    let (_, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(!page.contains(SESSION_LOST_NEXT), "{page}");
    let (a, notice, b) = (
        page.find(&format!("id=\"turn-{first}\""))
            .expect("the first"),
        page.find(SESSION_LOST).expect("the notice"),
        page.find(&format!("id=\"turn-{third}\""))
            .expect("the third"),
    );
    assert!(a < notice && notice < b, "{page}");
}

/// **The development line says the mode weaver-claude answers**: the
/// column's load posts the mode, one `credential_status` ask and one
/// record each; contained draws nothing, development draws the line; a
/// person without the admin grant is refused before any ask.
///
/// Perturbation (measured 2026-12-05): draw nothing whatever the mode,
/// and development draws no line.
#[tokio::test]
async fn the_development_line_says_the_mode_weaver_claude_answers() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let (status, contained) = post_form(&app, MODE, &[], &o.ada_session, true).await;
    assert_eq!(status, StatusCode::OK, "{contained}");
    assert!(contained.trim().is_empty(), "{contained}");
    *turns.tools.lock().unwrap() = "development";
    let (status, development) = post_form(&app, MODE, &[], &o.ada_session, true).await;
    assert_eq!(status, StatusCode::OK, "{development}");
    assert!(decoded(&development).contains(DEVELOPMENT), "{development}");
    let records: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action = 'claude-code credential_status' \
         AND answers IS NULL",
    )
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap();
    assert_eq!(records, 2);
    let before = asked(&claude);
    let (status, refused) = post_form(&app, MODE, &[], &o.bea_session, true).await;
    assert_eq!(status, StatusCode::OK, "{refused}");
    assert!(
        refused.contains("not read") && refused.contains("403"),
        "{refused}"
    );
    assert_eq!(asked(&claude), before);
}
