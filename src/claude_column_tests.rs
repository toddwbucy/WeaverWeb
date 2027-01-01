//! conforms: web-claude-code-conversation-is-drawn-from-the-store
//! conforms: web-a-drafts-file-names-who-last-wrote-it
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

use std::sync::{Arc, Mutex};

use axum::http::StatusCode;

use crate::admin_tests::{admin, send_as, signed_in};
use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, ask, panel_answers, post_form, tested_answers};
use crate::claude_conversation_tests::{Turns, ended};
use crate::host;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::admin::Refusal;
use crate::store::claude::AskRow;
use crate::store::draft_write::LastWriter;
use crate::surfaces::claude_code::NO_SUCH_AGENT;
use crate::surfaces::claude_conversation::{
    APP, DEVELOPMENT, MEMORY, MEMORY_SAID, MODE, NO_TURN_YET, NOT_ADMITTED, READ_ONLY, SEND_AGAIN,
    SESSION_LOST, SESSION_LOST_NEXT, SWITCHED_TO_APP, SWITCHED_TO_DEVELOPMENT,
};
use crate::verbs_tests::{Operated, operated};

/// The rig: ada holding admin and operator on karl, bea operator alone,
/// and the column over a fake weaver-claude that runs turns.
pub(crate) async fn rigged(turns: &Turns) -> Option<(Operated, axum::Router, Fake, Fake)> {
    rigged_testing(turns, tested_answers).await
}

/// As [`rigged`], weaver-wire-test answering as `tester` does.
pub(crate) async fn rigged_testing(
    turns: &Turns,
    tester: fn(&str) -> String,
) -> Option<(Operated, axum::Router, Fake, Fake)> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let answering = turns.clone();
    let claude = Fake::start(move |line| answering.answer(line)).await;
    let tester = Fake::start(tester).await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    Some((o, app, claude, tester))
}

/// A turn posted from the column through htmx, as the composer posts it.
pub(crate) async fn post_turn(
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
pub(crate) fn turn_of(answer: &str) -> String {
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
/// emptied out of band, and the first turn's answer the column's empty
/// line; once the turn ends its box carries no trigger and
/// holds the reply, the end and the files the run wrote, each with a Read
/// naming the agent. The page draws the box from the store with the
/// composer and the development line's load, and holds none of the old
/// boxes; its load asks weaver-claude nothing.
///
/// Perturbations (measured 2026-12-05): re-read an ended turn's box too,
/// and the ended box carries the trigger; derive no chip, and the box
/// names no object; empty no composer, and the answer holds no field out
/// of band; keep no files at the end, and the ended box lists none; clear
/// the empty line at no turn, and the first turn's answer leaves it.
#[tokio::test]
async fn a_turn_from_the_column_is_its_box_re_read_until_its_end() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let uri = format!("/admin/claude-code/agents/{}", o.karl);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(page.contains(NO_TURN_YET), "{page}");
    assert!(
        page.contains("<li id=\"conversation-empty\"><b>Claude Code</b>"),
        "{page}"
    );
    // The message's field is locked while its send is in flight, so no
    // edit made meanwhile is emptied with it.
    assert!(
        page.contains("hx-disabled-elt=\"find button, #composer-message\""),
        "{page}"
    );

    // The run held past its first event, so the answer draws it running.
    *turns.hold.lock().unwrap() = true;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let turn = turn_of(&answer);
    let running = tag_of(&answer, &format!("turn-{turn}"));
    assert!(
        running.contains(&format!(
            "hx-get=\"/agents/{}/claude/turns/{turn}?page=loop\" hx-trigger=\"every 1s\" hx-swap=\"outerHTML\"",
            o.karl
        )),
        "{running}"
    );
    *turns.hold.lock().unwrap() = false;
    assert!(answer.contains("<pre>Draft put_turn.</pre>"), "{answer}");
    let field = tag_of(&answer, "composer-message");
    assert!(field.contains("hx-swap-oob=\"true\""), "{field}");
    // The first turn's answer clears the column's empty line, out of band.
    const CLEARS: &str = "<li id=\"conversation-empty\" hx-swap-oob=\"delete\"></li>";
    assert!(answer.contains(CLEARS), "{answer}");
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
    assert!(
        ended_box.contains("<div class=\"reply\"><p>Drafting.</p>\n</div>"),
        "the reply drawn as markdown: {ended_box}"
    );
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

    // A later turn's answer clears nothing: the line is gone.
    let (_, later) = post_turn(
        &app,
        &o.karl,
        &[("message", "And its test."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert!(!later.contains("conversation-empty"), "{later}");
    ended(o.rig.store(), 2).await;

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

    let uri = format!("/admin/claude-code/agents/{}", o.karl);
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

/// **An ask of an agent takes a grant on it**: dora, an admin with no grant
/// on karl, is answered as for an unknown agent wherever an ask names karl
/// or reads a run of karl's, one refusal record each, and no service is
/// asked. An agent that is not in the register has no record, as no target
/// stands for one. An ask that names no agent is hers as before, and so is the stop
/// of a run. ada, who holds both, reads karl's folder.
///
/// Perturbations (measured 2026-12-31): answer every ask's agent as
/// granted, and dora's turn is sent; read no agent from a run, and she
/// reads karl's run; read the admin's grant alone in the row's
/// transaction, and the row is written.
#[tokio::test]
async fn an_ask_of_an_agent_takes_a_grant_on_it() {
    let turns = Turns::new();
    let Some((o, app, claude, tester)) = rigged(&turns).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (status, _) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    ended(&s, 1).await;
    let run: String = sqlx::query_scalar("SELECT run_id FROM claude_turn")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let (dora, session) = admin(&o.rig.app, &s, &mut authenticator(), "dora").await;
    let refusals = async || -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM audit WHERE person_id = $1 \
             AND refusal = 'no grant on the agent'",
        )
        .bind(&dora)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };

    let (seen, tests) = (asked(&claude), asked(&tester));
    let unknown = "ag-00000000000000ff";
    let mut records = 0;
    for (agent, recorded) in [(o.karl.as_str(), 1), (unknown, 0)] {
        let turn = format!("/agents/{agent}/claude/turn");
        let mut posts = vec![
            (turn.as_str(), vec![("message", "Mine."), ("context", "")]),
            (
                "/admin/claude-code/read",
                vec![("path", "put_turn.py"), ("agent", agent)],
            ),
            ("/admin/claude-code/missing", vec![("agent", agent)]),
        ];
        if agent == o.karl {
            posts.push((
                "/admin/claude-code/run",
                vec![("run", run.as_str()), ("agent", "")],
            ));
        }
        for (uri, fields) in posts {
            let (status, answer) = post_form(&app, uri, &fields, &session, false).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {answer}");
            assert!(answer.contains(NO_SUCH_AGENT), "{uri}: {answer}");
            records += recorded;
            assert_eq!(refusals().await, records, "{uri}");
        }
        for body in [
            serde_json::json!({"ask": "send", "message": "Mine.", "agent": agent}),
            serde_json::json!({"ask": "memory", "agent": agent}),
            serde_json::json!({"ask": "test", "draft": "put_turn", "agent": agent}),
        ] {
            let (status, _, answer) = ask(&app, &body.to_string(), &session).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{body}: {answer}");
            records += recorded;
            assert_eq!(refusals().await, records, "{body}");
        }
    }
    assert_eq!(
        (asked(&claude), asked(&tester)),
        (seen, tests),
        "no service was asked"
    );
    let theirs: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_ask WHERE person_id = $1")
        .bind(&dora)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(theirs, 0);

    // The ask's own transaction reads the grant again.
    let at: i64 = sqlx::query_scalar("SELECT session_id FROM session WHERE person_id = $1")
        .bind(&dora)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let karl: AgentId = o.karl.parse().unwrap();
    let row = AskRow {
        ask: "missing",
        line_bytes: 20,
        ..AskRow::default()
    };
    let (first, ask_id) = ("au-00000000000000aa", "ca-00000000000000aa");
    let written = s
        .claude_ask_row(&dora, at, first, ask_id, &row, Some(&karl))
        .await
        .unwrap();
    assert!(matches!(written, Err(Refusal::NoSuchAgent)), "{written:?}");

    // What is of no agent stays an admin's, and so does the stop.
    for body in [
        serde_json::json!({"ask": "missing"}),
        serde_json::json!({"ask": "stop", "run": run}),
    ] {
        let before = asked(&claude);
        let (status, _, answer) = ask(&app, &body.to_string(), &session).await;
        assert_ne!(status, StatusCode::NOT_FOUND, "{body}: {answer}");
        assert_eq!(asked(&claude), before + 1, "{body}");
    }
    assert_eq!(refusals().await, records);

    let (status, answer) = post_form(
        &app,
        "/admin/claude-code/read",
        &[("path", "put_turn.py"), ("agent", &o.karl)],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
}

/// **A lost session is said where it happened**: the send weaver-claude
/// refuses `session_lost` is drawn as sending again, the column then says
/// the next message begins a new session, and once it has run the notice
/// stands between the turns before and after the loss.
///
/// The turn beginning the new session is appended with the notice, and
/// the one saying the next message begins it is deleted, out of band.
///
/// Perturbations (measured 2026-12-05): say no notice between sessions, and
/// the page after the loss holds none; begin no session in an appended
/// turn's answer, and it carries no notice.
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
    let uri = format!("/admin/claude-code/agents/{}", o.karl);
    let (_, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(page.contains(SESSION_LOST_NEXT), "{page}");
    assert!(
        page.contains("<li id=\"session-next\"><b>new session</b>"),
        "{page}"
    );

    *turns.refuse_continued.lock().unwrap() = false;
    let (_, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Two, again."), ("context", "")],
        &o.ada_session,
    )
    .await;
    // **The turn beginning the new session is appended with its notice**,
    // and the one saying the next message begins it deleted, out of band.
    let answer = decoded(&answer);
    let third = turn_of(&answer);
    let (notice, turn_at) = (
        answer.find(SESSION_LOST).expect("the notice"),
        answer
            .find(&format!("id=\"turn-{third}\""))
            .expect("the turn"),
    );
    assert!(notice < turn_at, "{answer}");
    assert!(
        answer.contains("<li id=\"session-next\" hx-swap-oob=\"delete\"></li>"),
        "{answer}"
    );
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
    // A turn later in the same session is appended alone.
    let (_, fourth) = post_turn(
        &app,
        &o.karl,
        &[("message", "Three."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let fourth = decoded(&fourth);
    assert!(
        !fourth.contains(SESSION_LOST) && !fourth.contains("session-next"),
        "{fourth}"
    );
}

/// **The column says the mode in use plainly** (Spec 2.16): the column's
/// load posts the mode, one `credential_status` ask and one record each;
/// app draws the app line; development switched on where weaver-claude's
/// config does not admit it draws why a message is refused; admitted, the
/// development line. A person without the admin grant is refused before
/// any ask.
///
/// Perturbation (measured 2026-12-05): draw the line from the switch
/// alone, and development not admitted draws the development line.
#[tokio::test]
async fn the_column_says_the_mode_in_use_plainly() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let (status, line) = post_form(&app, MODE, &[], &o.ada_session, true).await;
    assert_eq!(status, StatusCode::OK, "{line}");
    assert!(decoded(&line).contains(APP), "{line}");
    let store = o.rig.store();
    let _ = host::grant_add(store, &o.ada, "admin", None, None).await;
    let (code, body) = crate::claude_code_tests::post_form(
        &app,
        crate::surfaces::app_prompt::SWITCH,
        &[("mode", "development"), ("read", "0")],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let (status, line) = post_form(&app, MODE, &[], &o.ada_session, true).await;
    assert_eq!(status, StatusCode::OK, "{line}");
    assert!(decoded(&line).contains(NOT_ADMITTED), "{line}");
    *turns.modes.lock().unwrap() = vec!["app", "development"];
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
    assert_eq!(records, 3);
    let before = asked(&claude);
    let (status, refused) = post_form(&app, MODE, &[], &o.bea_session, true).await;
    assert_eq!(status, StatusCode::OK, "{refused}");
    assert!(
        refused.contains("not read") && refused.contains("403"),
        "{refused}"
    );
    assert_eq!(asked(&claude), before);
}

/// **Claude Code's memory is shown read only, in two views** (Spec 2.16):
/// the Loop page loads the agent's memory beside the column and IAM's
/// Claude Code page the shared memory, each one `memory` ask through the
/// ask core, recorded; each file is named with its size and digest, its
/// text escaped, a file not read said as such, and the digest a turn's
/// record takes stated whole. A person holding no admin grant is refused
/// before weaver-claude is asked, and an agent not of its shape is 400.
/// Each view is a form, so without htmx its button posts it and the answer
/// is a page of its own.
///
/// Perturbations (measured 2026-12-05): draw the shared memory in the
/// agent's view, and the agent's file is missing; escape nothing, and the
/// text is markup; drop the Loop page's hook, and the page loads no view;
/// drop IAM's, and its page loads none; answer the bare fragment without
/// htmx, and the post has no page or way back.
#[tokio::test]
async fn claudes_memory_is_shown_read_only_in_two_views() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let uri = format!("/admin/claude-code/agents/{}", o.karl);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let hook = format!(
        "<form method=\"post\" action=\"{MEMORY}/{karl}\" hx-post=\"{MEMORY}/{karl}\" hx-trigger=\"load, submit\"",
        karl = o.karl
    );
    assert!(page.contains(&hook), "{page}");
    let store = o.rig.store();
    let _ = host::grant_add(store, &o.ada, "admin", None, None).await;
    let (status, _, iam) = send_as(&app, "GET", "/admin/claude-code", None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{iam}");
    assert!(
        iam.contains(&format!(
            "<form method=\"post\" action=\"{MEMORY}\" hx-post=\"{MEMORY}\" hx-trigger=\"load, submit\""
        )),
        "{iam}"
    );

    let (status, agent) = post_form(
        &app,
        &format!("{MEMORY}/{}", o.karl),
        &[],
        &o.ada_session,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{agent}");
    let said = decoded(&agent);
    assert!(said.contains(MEMORY_SAID), "{agent}");
    assert!(said.contains("MEMORY.md"), "{agent}");
    assert!(said.contains("<b>kept</b> for karl"), "{agent}");
    assert!(!agent.contains("<b>kept"), "{agent}");
    assert!(said.contains(&"d".repeat(64)), "{agent}");
    assert!(said.contains("Not a regular file"), "{agent}");
    assert!(!said.contains("Shared"), "{agent}");
    let seen = claude.seen();
    let last: serde_json::Value = serde_json::from_str(seen.last().unwrap()).unwrap();
    assert_eq!(last["ask"], "memory");
    assert_eq!(last["agent"], o.karl.as_str());

    let (status, shared) = post_form(&app, MEMORY, &[], &o.ada_session, true).await;
    assert_eq!(status, StatusCode::OK, "{shared}");
    let said = decoded(&shared);
    assert!(
        said.contains("CLAUDE.md") && said.contains("Shared"),
        "{shared}"
    );
    assert!(said.contains(&"e".repeat(64)), "{shared}");
    assert!(!said.contains("MEMORY.md"), "{shared}");
    let records: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action = 'claude-code memory' AND answers IS NULL",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    assert_eq!(records, 2);

    let before = asked(&claude);
    let (status, refused) = post_form(&app, MEMORY, &[], &o.bea_session, true).await;
    assert_eq!(status, StatusCode::OK, "{refused}");
    assert!(
        refused.contains("not read") && refused.contains("403"),
        "{refused}"
    );
    let (status, _) = post_form(&app, &format!("{MEMORY}/karl"), &[], &o.ada_session, true).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(asked(&claude), before);

    // **Without htmx, the form's post answers a page of its own** with the
    // view and the way back, under the session's frame; a refusal is its
    // words at its status.
    let (status, page) = post_form(
        &app,
        &format!("{MEMORY}/{}", o.karl),
        &[],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let said = decoded(&page);
    assert!(said.contains("<h1>Claude Code's memory</h1>"), "{page}");
    assert!(
        said.contains("MEMORY.md") && said.contains(MEMORY_SAID),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<a href=\"/admin/claude-code/agents/{}\">Back</a>",
            o.karl
        )),
        "{page}"
    );
    let (status, refused) = post_form(&app, MEMORY, &[], &o.bea_session, false).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

/// Wait until `count` tests after a turn are written.
async fn tested(store: &crate::store::Store, count: i64) {
    let waited = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let n: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn_test")
                .fetch_one(&store.pool)
                .await
                .unwrap();
            if n >= count {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(waited.is_ok(), "{count} tests were not written");
}

/// The test's act after a turn: its first record's principal, and its
/// outcome.
async fn test_act(store: &crate::store::Store, turn: &str) -> (String, Option<String>) {
    let principal: String = sqlx::query_scalar(
        "SELECT principal FROM audit WHERE action = 'claude-code test' AND target_id = $1 \
         AND answers IS NULL",
    )
    .bind(turn)
    .fetch_one(&store.pool)
    .await
    .unwrap();
    let outcome: Option<String> = sqlx::query_scalar(
        "SELECT a.outcome FROM audit a JOIN audit f ON f.audit_id = a.answers \
         WHERE f.action = 'claude-code test' AND f.target_id = $1",
    )
    .bind(turn)
    .fetch_optional(&store.pool)
    .await
    .unwrap()
    .flatten();
    (principal, outcome)
}

/// **A turn that wrote a draft pair is tested, and the next turn carries
/// the result** (child 5d): once the turn ends, weaver-wire-test is asked
/// to test the pair in the agent's folder, the server's own audited act
/// with its `ok` outcome; the box draws the result and stops re-reading;
/// the next send carries it as a named text after the person's context.
/// A run that wrote the missing-primitives report has it offered.
///
/// Perturbations (measured 2026-12-05): test no pair, and no test is
/// written; name no agent in the test, and the runner is asked at the
/// drafts folder's root; carry no test into the next turn, and its context
/// holds none.
#[tokio::test]
async fn a_turn_that_wrote_a_draft_pair_is_tested_and_the_next_turn_carries_it() {
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec![
        "put_turn.py",
        "test_put_turn.py",
        "notes.md",
        "missing.json",
    ];
    let Some((o, app, claude, tester)) = rigged(&turns).await else {
        return;
    };
    let (_, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn and its test."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let turn = turn_of(&answer);
    ended(o.rig.store(), 1).await;
    tested(o.rig.store(), 1).await;
    let asked: Vec<serde_json::Value> = tester
        .seen()
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0]["ask"], "test");
    assert_eq!(asked[0]["draft"], "put_turn");
    assert_eq!(asked[0]["agent"], o.karl.as_str());
    assert_eq!(
        test_act(o.rig.store(), &turn).await,
        ("server".to_owned(), Some("ok".to_owned()))
    );
    let (_, _, ended_box) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/claude/turns/{turn}", o.karl),
        None,
        &o.ada_session,
    )
    .await;
    let ended_box = decoded(&ended_box);
    assert!(
        ended_box.contains(
            "<span class=\"status ok\">passed</span> the test of <span class=\"mono\">put_turn</span>: exit 0, 42 ms"
        ),
        "{ended_box}"
    );
    assert!(
        !tag_of(&ended_box, &format!("turn-{turn}")).contains("hx-trigger"),
        "{ended_box}"
    );
    // The missing-primitives report the run wrote is offered, in the
    // agent's folder.
    let at = ended_box
        .find("action=\"/admin/claude-code/missing\"")
        .expect("Missing primitives offered");
    let form = &ended_box[at..at + ended_box[at..].find("</form>").unwrap()];
    assert!(
        form.contains(&format!(
            "<input type=\"hidden\" name=\"agent\" value=\"{}\">",
            o.karl
        )),
        "{form}"
    );

    let (_, _) = post_turn(
        &app,
        &o.karl,
        &[("message", "Fix it."), ("context", "notes.md")],
        &o.ada_session,
    )
    .await;
    let sends: Vec<serde_json::Value> = claude
        .seen()
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|ask| ask["ask"] == "send")
        .collect();
    let context = sends[1]["context"].as_array().expect("a context");
    assert_eq!(context[0]["file"], "notes.md", "{context:?}");
    // The agent's facts, then the tests (Spec 2.16).
    assert_eq!(
        context[1]["text"]["name"],
        crate::surfaces::claude_context::AGENT_TEXT
    );
    assert_eq!(
        context[2]["text"]["name"],
        "the test of put_turn after the last turn"
    );
    assert_eq!(
        context[2]["text"]["text"],
        "passed, exit 0, in 42 ms\nok <3 tests>"
    );
    let first = sends[0]["context"].as_array().expect("a context");
    assert_eq!(first.len(), 1, "the facts alone: {first:?}");
    assert_eq!(
        first[0]["text"]["name"],
        crate::surfaces::claude_context::AGENT_TEXT
    );
}

/// weaver-wire-test refusing every test.
fn refusing(_: &str) -> String {
    serde_json::json!({"refused": {"word": "not_found", "message": "no drafts folder stands for that agent"}})
        .to_string()
}

/// **A test the runner refuses is said, its act failed**: the row says
/// the refusal's word and message, the act's outcome is `failed`, and the
/// box says the draft was not tested.
///
/// Perturbation (measured 2026-12-05): write a refused test's outcome
/// `ok`, and its act is not failed.
#[tokio::test]
async fn a_test_the_runner_refuses_is_said_and_its_act_failed() {
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec!["put_turn.py", "test_put_turn.py"];
    let Some((o, app, _claude, _tester)) = rigged_testing(&turns, refusing).await else {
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
    tested(o.rig.store(), 1).await;
    assert_eq!(
        test_act(o.rig.store(), &turn).await,
        ("server".to_owned(), Some("failed".to_owned()))
    );
    let (_, _, ended_box) = send_as(
        &app,
        "GET",
        &format!("/agents/{}/claude/turns/{turn}", o.karl),
        None,
        &o.ada_session,
    )
    .await;
    let ended_box = decoded(&ended_box);
    assert!(
        ended_box.contains("<span class=\"status fail\">not tested</span> the test of <span class=\"mono\">put_turn</span>: not_found: no drafts folder stands for that agent"),
        "{ended_box}"
    );
}

/// weaver-wire-test busy with another test, every time it is asked.
fn busy(_: &str) -> String {
    serde_json::json!({"refused": {"word": "busy", "message": "a test is running"}}).to_string()
}

/// **A turn carries the agent's facts**: after the person's own context,
/// one named text says the agent, its record or that none is confirmed,
/// its loop or that none is saved, its objects and what is selected.
///
/// Perturbation (measured 2026-12-05): push no facts, and the send's
/// context holds none.
#[tokio::test]
async fn a_turn_carries_the_agents_facts() {
    use crate::surfaces::claude_context::{AGENT_TEXT, NO_LOOP, NO_RECORD};
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "notes.txt")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let sent = claude
        .seen()
        .into_iter()
        .find(|line| line.contains("\"send\""))
        .expect("a send");
    let sent: serde_json::Value = serde_json::from_str(&sent).unwrap();
    let context = sent["context"].as_array().expect("a context");
    let at = context
        .iter()
        .position(|c| c["text"]["name"] == AGENT_TEXT)
        .unwrap_or_else(|| panic!("no facts in {context:?}"));
    assert!(at > 0, "the facts follow the person's own context");
    let facts = context[at]["text"]["text"].as_str().unwrap();
    for words in [
        format!("({}).", o.karl),
        "Load state:".to_owned(),
        NO_RECORD.to_owned(),
        NO_LOOP.to_owned(),
        "Its objects: none yet.".to_owned(),
        "Selected: nothing.".to_owned(),
    ] {
        assert!(facts.contains(&words), "{words}: {facts}");
    }
}

/// **The agent's facts take the room the person's context leaves**: where
/// it leaves less than their floor they are left out and the send goes as
/// the person wrote it; where it leaves a little more they are cut to it,
/// saying so; and the context sent is within the run's bound either way.
///
/// Perturbation (measured 2026-12-05): give the facts their whole bound
/// whatever the room, and the context sent passes the run's.
#[tokio::test]
async fn the_agents_facts_take_the_room_the_persons_context_leaves() {
    use crate::claude::asks::Context;
    use crate::claude::run::CONTEXT_BOUND;
    use crate::surfaces::claude_code::carried;
    use crate::surfaces::claude_context::{AGENT_FLOOR, AGENT_TEXT};
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let store = o.rig.store();
    for (n, left) in [(0usize, 10usize), (1, AGENT_TEXT.len() + AGENT_FLOOR + 44)] {
        let text = "x".repeat(CONTEXT_BOUND - 1 - left);
        let ask = serde_json::json!({
            "ask": "send", "message": "m", "agent": o.karl,
            "context": [{"text": {"name": "n", "text": text}}],
        });
        let (status, _, answer) =
            crate::claude_code_tests::ask(&app, &ask.to_string(), &o.ada_session).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let sends: Vec<serde_json::Value> = claude
            .seen()
            .into_iter()
            .filter(|line| line.contains("\"send\""))
            .map(|line| serde_json::from_str(&line).unwrap())
            .collect();
        let context: Vec<Context> = serde_json::from_value(sends[n]["context"].clone()).unwrap();
        assert!(carried(&context) <= CONTEXT_BOUND, "{}", carried(&context));
        let facts = context.iter().find_map(|c| match c {
            Context::Text { name, text } if name == AGENT_TEXT => Some(text.clone()),
            _ => None,
        });
        match n {
            0 => assert_eq!(facts, None, "no room, no facts"),
            _ => {
                let facts = facts.expect("facts in the room left");
                assert!(facts.len() <= AGENT_FLOOR + 44, "{}", facts.len());
                assert!(
                    facts.ends_with("(The note is cut here, for room.)\n"),
                    "{facts}"
                );
            }
        }
        crate::claude_conversation_tests::ended(store, n as i64 + 1).await;
    }
}

/// **Every send carries the app prompt in use, and a turn records its
/// digest** (Spec 2.16): with no version saved the send carries the shipped
/// text and the turn the shipped text's digest; after an admin saves a
/// version on IAM's Claude Code page, the next turn carries that text and
/// its digest; a post that names an app prompt of its own is never what is
/// sent.
///
/// Perturbation (measured 2026-12-05): send no app prompt, and the send
/// carries none.
#[tokio::test]
async fn every_send_carries_the_app_prompt_in_use_and_a_turn_records_its_digest() {
    use crate::claude::fixtures::sha256;
    use crate::claude::run::APP_PROMPT;
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let store = o.rig.store();
    let _ = host::grant_add(store, &o.ada, "admin", None, None).await;
    let sent_with = |n: usize| {
        let sends: Vec<serde_json::Value> = claude
            .seen()
            .into_iter()
            .filter(|line| line.contains("\"send\""))
            .map(|line| serde_json::from_str(&line).unwrap())
            .collect();
        sends[n]["app_prompt"].as_str().map(str::to_owned)
    };
    let digests = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT app_prompt_sha256 FROM claude_turn ORDER BY sequence",
        )
        .fetch_all(&store.pool)
        .await
        .unwrap()
    };
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "First."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(sent_with(0).as_deref(), Some(APP_PROMPT));
    assert_eq!(digests().await, [Some(sha256(APP_PROMPT.as_bytes()))]);
    crate::claude_conversation_tests::ended(store, 1).await;

    let (code, body) = crate::claude_code_tests::post_form(
        &app,
        "/admin/claude-code/app-prompt",
        &[
            ("mode", "app"),
            ("text", "Edited for the test.\n"),
            ("read", "0"),
        ],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[
            ("message", "Second."),
            ("context", ""),
            ("app_prompt", "a text of the post's own"),
        ],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(sent_with(1).as_deref(), Some("Edited for the test.\n"));
    assert_eq!(
        digests().await,
        [
            Some(sha256(APP_PROMPT.as_bytes())),
            Some(sha256(b"Edited for the test.\n"))
        ]
    );
}

/// **weaver-claude as a fake that can hold or lose a send**: once `hold`
/// is set it answers no send until [`Held::release_once_asked`] opens its
/// gate, which waits for both turns' ask rows, each written after its turn
/// drew its session, so both turns drew their session before either
/// commits (a turn's send waits for the one before it to be answered, the
/// agent reserved from its laying to its answer); with `lose` set it closes
/// the next send's connection unanswered, as a reply lost after the run
/// began.
struct Held {
    _dir: tempfile::TempDir,
    socket: std::path::PathBuf,
    hold: std::sync::Arc<std::sync::atomic::AtomicBool>,
    gate: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Set where the gate opened on every turn's ask row, not at its bound.
    on_rows: std::sync::Arc<std::sync::atomic::AtomicBool>,
    lose: std::sync::Arc<std::sync::atomic::AtomicBool>,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Held {
    fn start(turns: &Turns) -> Held {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let dir = crate::test_dir::socket_dir().unwrap();
        let socket = dir.path().join(crate::test_dir::SOCKET);
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let hold = Arc::new(AtomicBool::new(false));
        let gate = Arc::new(AtomicBool::new(false));
        let lose = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        tokio::spawn({
            let (turns, hold, gate, lose, seen) = (
                turns.clone(),
                hold.clone(),
                gate.clone(),
                lose.clone(),
                seen.clone(),
            );
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let (turns, hold, gate, lose, seen) = (
                        turns.clone(),
                        hold.clone(),
                        gate.clone(),
                        lose.clone(),
                        seen.clone(),
                    );
                    tokio::spawn(async move {
                        let (read, mut write) = stream.into_split();
                        let mut line = String::new();
                        if BufReader::new(read).read_line(&mut line).await.is_err() {
                            return;
                        }
                        let line = line.trim_end().to_owned();
                        if line.contains("\"send\"") {
                            seen.lock().unwrap().push(line.clone());
                            if lose.swap(false, Ordering::SeqCst) {
                                return;
                            }
                            while hold.load(Ordering::SeqCst) && !gate.load(Ordering::SeqCst) {
                                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                            }
                        }
                        let mut answered = turns.answer(&line).into_bytes();
                        answered.push(b'\n');
                        let _ = write.write_all(&answered).await;
                    });
                }
            }
        });
        Held {
            _dir: dir,
            socket,
            hold,
            gate,
            on_rows: Arc::new(AtomicBool::new(false)),
            lose,
            seen,
        }
    }

    /// **Opens the held sends once each turn asking one of `messages` has
    /// its ask's row**, written after the turn drew its session; at its
    /// bound (10 s) it opens anyway, and [`Held::opened_on_rows`] says no.
    fn release_once_asked(&self, store: &crate::store::Store, messages: &'static [&'static str]) {
        let (pool, gate, on_rows) = (store.pool.clone(), self.gate.clone(), self.on_rows.clone());
        tokio::spawn(async move {
            for _ in 0..500 {
                let asked: i64 =
                    sqlx::query_scalar("SELECT count(*) FROM claude_ask WHERE message = ANY($1)")
                        .bind(messages)
                        .fetch_one(&pool)
                        .await
                        .unwrap();
                if asked >= messages.len() as i64 {
                    on_rows.store(true, std::sync::atomic::Ordering::SeqCst);
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            gate.store(true, std::sync::atomic::Ordering::SeqCst);
        });
    }

    /// Whether the gate opened on every turn's ask row: each turn drew its
    /// session while the first send was held, before any was answered.
    fn opened_on_rows(&self) -> bool {
        self.on_rows.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Each send's message and session, in arrival order.
    fn sends(&self) -> Vec<(String, String)> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|line| {
                let ask: serde_json::Value = serde_json::from_str(line).unwrap();
                (
                    ask["message"].as_str().unwrap_or_default().to_owned(),
                    ask["session"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    /// Waits until `n` sends have arrived.
    async fn arrived(&self, n: usize) {
        for _ in 0..500 {
            if self.seen.lock().unwrap().len() >= n {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("{n} sends never arrived");
    }
}

/// The rig with [`Held`] as weaver-claude, an admin and an operator.
async fn rigged_held(turns: &Turns) -> Option<(Operated, axum::Router, Held, Fake)> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let _ = host::grant_add(o.rig.store(), &o.ada, "admin", None, None).await;
    let held = Held::start(turns);
    let tester = Fake::start(busy).await;
    let app = o
        .rig
        .with_claude_code(Client::new(held.socket.clone(), tester.socket.clone()));
    Some((o, app, held, tester))
}

/// An admin's switch of the mode, `read` the version the page read.
async fn switched(app: &axum::Router, session: &str, mode: &str, read: &str) {
    let (code, body) = crate::claude_code_tests::post_form(
        app,
        crate::surfaces::app_prompt::SWITCH,
        &[("mode", mode), ("read", read)],
        session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
}

/// Each turn's message and the session it records, by the ask it was.
async fn recorded(store: &crate::store::Store) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT a.message, s.session_id::text FROM claude_turn t \
         JOIN claude_ask a ON a.ask_id = t.ask_id \
         JOIN claude_session s ON s.conversation_id = t.conversation_id \
         AND s.ordinal = t.session_ordinal ORDER BY a.message",
    )
    .fetch_all(&store.pool)
    .await
    .unwrap()
}

/// The conversation's sessions' ordinals and modes.
async fn session_modes(store: &crate::store::Store) -> Vec<(i32, Option<String>)> {
    sqlx::query_as("SELECT ordinal, mode FROM claude_session ORDER BY ordinal")
        .fetch_all(&store.pool)
        .await
        .unwrap()
}

/// **Two sends after one switch each record the session they ran in**
/// (Spec 2.16): both draw a fresh session before either commits, each its
/// own, and both run; each opens its session at the conversation's next
/// ordinal under its lock, so each turn records the session sent with its
/// own message.
///
/// Perturbations (measured 2026-12-11, against the fake's gate on both
/// turns' ask rows): send a session other than the one the turn opens, and
/// no turn records the session sent with its message; give every send that
/// opens a session one fixed session, and the two sends share it; draw the
/// session under the agent's reservation, held to the handler's end, and
/// the first held send goes unanswered as a turn.
#[tokio::test]
async fn two_sends_after_one_switch_each_record_the_session_they_ran_in() {
    let turns = Turns::new();
    let Some((o, app, held, _tester)) = rigged_held(&turns).await else {
        return;
    };
    let store = o.rig.store();
    let turn = |message: &'static str| {
        let app = app.clone();
        let (karl, session) = (o.karl.clone(), o.ada_session.clone());
        async move {
            post_turn(
                &app,
                &karl,
                &[("message", message), ("context", "")],
                &session,
            )
            .await
        }
    };
    let (status, answer) = turn("One.").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    ended(store, 1).await;
    *turns.modes.lock().unwrap() = vec!["app", "development"];
    switched(&app, &o.ada_session, "development", "0").await;
    held.hold.store(true, std::sync::atomic::Ordering::SeqCst);
    held.release_once_asked(store, &["Two.", "Three."]);
    let ((s2, a2), (s3, a3)) = tokio::join!(turn("Two."), turn("Three."));
    assert!(
        held.opened_on_rows(),
        "both turns drew their session while the first send was held"
    );
    let mut sent = held.sends();
    assert_ne!(sent[1].1, sent[2].1, "each send drew a session of its own");
    // **Each held send was answered as a turn**: a turn that could draw
    // its session only once the other's send ended leaves that send held
    // past its wait, answered as not confirmed.
    assert!(
        a2.contains("id=\"turn-") && a3.contains("id=\"turn-"),
        "each held send was answered as a turn: {a2} {a3}"
    );
    assert_eq!((s2, s3), (StatusCode::OK, StatusCode::OK), "{a2} {a3}");
    ended(store, 3).await;
    sent.sort();
    assert_eq!(
        recorded(store).await,
        sent,
        "each turn records its own send's session"
    );
    assert_eq!(
        session_modes(store).await,
        [
            (1, Some("app".to_owned())),
            (2, Some("development".to_owned())),
            (3, Some("development".to_owned()))
        ]
    );
}

/// **First turns in two modes never share a session** (Spec 2.16): the
/// conversation's first send, in development, draws a fresh session; while
/// it runs an admin switches to app, and a send in app, finding no session
/// open yet, draws its own; each opens at its turn's commit, of its mode.
///
/// Perturbations (measured 2026-12-11, against the fake's gate on both
/// turns' ask rows): give every send that opens a session one fixed
/// session, and the two first turns share it; send a session other than
/// the one the turn opens, and the turns' sessions are not the ones sent;
/// draw the session under the agent's reservation, held to the handler's
/// end, and the first held send goes unanswered as a turn.
#[tokio::test]
async fn first_turns_in_two_modes_never_share_a_session() {
    let turns = Turns::new();
    *turns.modes.lock().unwrap() = vec!["app", "development"];
    let Some((o, app, held, _tester)) = rigged_held(&turns).await else {
        return;
    };
    let store = o.rig.store();
    switched(&app, &o.ada_session, "development", "0").await;
    held.hold.store(true, std::sync::atomic::Ordering::SeqCst);
    held.release_once_asked(store, &["Dev.", "App."]);
    let first = tokio::spawn({
        let (app, karl, session) = (app.clone(), o.karl.clone(), o.ada_session.clone());
        async move {
            post_turn(
                &app,
                &karl,
                &[("message", "Dev."), ("context", "")],
                &session,
            )
            .await
        }
    });
    held.arrived(1).await;
    switched(&app, &o.ada_session, "app", "1").await;
    let (s2, a2) = post_turn(
        &app,
        &o.karl,
        &[("message", "App."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let (s1, a1) = first.await.unwrap();
    assert!(
        held.opened_on_rows(),
        "both turns drew their session while the first send was held"
    );
    let mut sent = held.sends();
    assert_ne!(
        sent[0].1, sent[1].1,
        "the app send drew a session of its own"
    );
    assert!(
        a1.contains("id=\"turn-") && a2.contains("id=\"turn-"),
        "each held send was answered as a turn: {a1} {a2}"
    );
    assert_eq!((s1, s2), (StatusCode::OK, StatusCode::OK), "{a1} {a2}");
    ended(store, 2).await;
    sent.sort();
    assert_eq!(recorded(store).await, sent);
    let modes: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.message, s.mode FROM claude_turn t \
         JOIN claude_ask a ON a.ask_id = t.ask_id \
         JOIN claude_session s ON s.conversation_id = t.conversation_id \
         AND s.ordinal = t.session_ordinal ORDER BY a.message",
    )
    .fetch_all(&store.pool)
    .await
    .unwrap();
    let want =
        [("App.", "app"), ("Dev.", "development")].map(|(m, s)| (m.to_owned(), s.to_owned()));
    assert_eq!(modes, want, "each session is of its own turn's mode");
}

/// **A session whose send's answer was lost is never resumed** (Spec
/// 2.16): the conversation's first send, in development, is given a fresh
/// session, and weaver-claude's answer never comes, so no turn commits and
/// no session is stored; after a switch to app the next send opens its own,
/// never resuming one whose file Claude Code may have written.
///
/// Two guards hold it: no session is stored before its turn commits, and a
/// stored session keeps its mode. Perturbation (measured 2026-12-05): open
/// the first session with the conversation in the mode in use and resume
/// a session where no turn ran whatever its mode, and the app send resumes
/// the session the development send was given; either guard alone holds.
#[tokio::test]
async fn a_session_whose_answer_was_lost_is_never_resumed() {
    let turns = Turns::new();
    *turns.modes.lock().unwrap() = vec!["app", "development"];
    let Some((o, app, held, _tester)) = rigged_held(&turns).await else {
        return;
    };
    let store = o.rig.store();
    switched(&app, &o.ada_session, "development", "0").await;
    held.lose.store(true, std::sync::atomic::Ordering::SeqCst);
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Lost."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(decoded(&answer).contains("not confirmed"), "{answer}");
    let turns_written: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn")
        .fetch_one(&store.pool)
        .await
        .unwrap();
    assert_eq!(turns_written, 0, "no turn ran where the answer was lost");
    switched(&app, &o.ada_session, "app", "1").await;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "App."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    ended(store, 1).await;

    let sent = held.sends();
    assert_ne!(sent[0].1, sent[1].1, "the app send never resumes it");
    let last: serde_json::Value =
        serde_json::from_str(held.seen.lock().unwrap().last().unwrap()).unwrap();
    assert!(
        !last["continues"].as_bool().unwrap_or(false),
        "begun, not continued"
    );
    assert_eq!(recorded(store).await, [sent[1].clone()]);
    assert_eq!(session_modes(store).await, [(1, Some("app".to_owned()))]);
}

/// **A refused first send opens no session** (Spec 2.16): the
/// conversation's first send, in development against a config admitting
/// app alone, is refused `mode_not_admitted`; the conversation stands with
/// no session, and after a switch to app the first turn opens the first
/// session, of app, with no notice of a switch.
///
/// Perturbation (measured 2026-12-05): open the conversation's first session
/// with the conversation, as app, and the refused send leaves a session.
#[tokio::test]
async fn a_refused_first_send_opens_no_session() {
    let turns = Turns::new();
    let Some((o, app, held, _tester)) = rigged_held(&turns).await else {
        return;
    };
    let store = o.rig.store();
    switched(&app, &o.ada_session, "development", "0").await;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Refused."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert!(
        decoded(&answer).contains("mode_not_admitted"),
        "{status} {answer}"
    );
    assert_eq!(
        session_modes(store).await,
        [],
        "the refused send opened none"
    );
    switched(&app, &o.ada_session, "app", "1").await;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "App."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer = decoded(&answer);
    for notice in [SWITCHED_TO_APP, SWITCHED_TO_DEVELOPMENT, SESSION_LOST] {
        assert!(!answer.contains(notice), "{notice}: {answer}");
    }
    ended(store, 1).await;
    let sent = held.sends();
    assert_eq!(recorded(store).await, [sent[1].clone()]);
    assert_eq!(session_modes(store).await, [(1, Some("app".to_owned()))]);
}

/// **A lost session's next and a turn's opening never wait on each other
/// in a cycle** (Spec 2.16): a turn's commit holds the conversation's lock
/// to open its session while a lost session's recovery runs; the recovery
/// waits for the lock before any session's row, so the turn's session opens
/// at the next ordinal and commits, and the recovery, finding the lost
/// session no longer the latest, opens none. The turn opens only once the
/// recovery is seen waiting on a lock, within ten seconds.
///
/// Perturbation (measured 2026-12-05): insert the lost session's next
/// without the conversation's lock, and the two deadlock, one of them
/// refused by the database.
#[tokio::test]
async fn a_lost_sessions_next_and_a_turns_opening_never_deadlock() {
    use crate::claude::config::Mode;
    use crate::store::claude_conversation::{draw_session, lock_conversation, open_session_in};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let store = o.rig.store().clone();
    let agent: crate::store::AgentId = o.karl.parse().unwrap();
    let conversation = store.claude_conversation(&agent).await.unwrap().unwrap();
    let id = conversation.conversation_id.clone();
    let mut first = store.pool.begin().await.unwrap();
    open_session_in(&mut first, &id, &draw_session(), Mode::App)
        .await
        .unwrap();
    first.commit().await.unwrap();
    let mut turn = store.pool.begin().await.unwrap();
    lock_conversation(&mut turn, &id).await.unwrap();
    let recovery = tokio::spawn({
        let (store, agent, id) = (store.clone(), agent.clone(), id.clone());
        async move { store.claude_session_lost(&agent, &id, 1, Mode::App).await }
    });
    // The recovery's request is seen waiting on a lock while the turn holds
    // the conversation's, or the test fails: a recovery that never reached
    // the store would test no order.
    let mut waiting = false;
    for _ in 0..500 {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
             AND pid <> pg_backend_pid() AND wait_event_type = 'Lock'",
        )
        .fetch_one(&store.pool)
        .await
        .unwrap();
        if n > 0 {
            waiting = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(waiting, "the recovery never waited on the turn's lock");
    let opened = open_session_in(&mut turn, &id, &draw_session(), Mode::Development).await;
    let committed = match opened {
        Ok(ordinal) => turn
            .commit()
            .await
            .map(|()| ordinal)
            .map_err(anyhow::Error::from),
        Err(e) => Err(e),
    };
    let recovered = recovery.await.unwrap();
    assert_eq!(
        committed.unwrap(),
        2,
        "the turn's session opened and committed"
    );
    let latest = recovered.unwrap().unwrap();
    assert_eq!((latest.ordinal, latest.mode), (2, Some(Mode::Development)));
    assert_eq!(
        session_modes(&store).await,
        [
            (1, Some("app".to_owned())),
            (2, Some("development".to_owned()))
        ]
    );
}

/// **A send's mode and app prompt are the store's, whatever the ask named**
/// (Spec 2.16): a send posted as JSON to the ask core, where `mode` and
/// `app_prompt` are members of its vocabulary, naming development and a
/// text of its own while app is in use, is sent in app with app's text in
/// use.
///
/// Perturbation (measured 2026-12-05): keep the mode and app prompt the
/// ask named, at the core's reset and its fill alike, and the send carries
/// development.
#[tokio::test]
async fn a_sends_mode_and_app_prompt_are_the_stores_whatever_the_ask_named() {
    use crate::claude::run::APP_PROMPT;
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    *turns.modes.lock().unwrap() = vec!["app", "development"];
    let body = serde_json::json!({
        "ask": "send",
        "message": "One.",
        "agent": o.karl,
        "mode": "development",
        "app_prompt": "a text of the caller's own",
    })
    .to_string();
    let (status, _, answer) = crate::claude_code_tests::ask(&app, &body, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    ended(o.rig.store(), 1).await;
    let sent: serde_json::Value = claude
        .seen()
        .into_iter()
        .filter(|line| line.contains("\"send\""))
        .map(|line| serde_json::from_str(&line).unwrap())
        .next_back()
        .expect("a send");
    assert_eq!(sent["mode"], "app");
    assert_eq!(sent["app_prompt"], APP_PROMPT);
}

/// **A send refused in a mode the config does not admit opens no session**
/// (Spec 2.16): the session a switch begins is opened with the first turn
/// that runs in it, so after a refused send and a switch back the latest
/// session is still the one before it, of the next send's mode, and that
/// send resumes it; the transcript says neither a lost session nor a
/// switch.
///
/// Perturbation (measured 2026-12-05): open the switch's session before the
/// send, and the turn after the switch back begins an empty session's next.
#[tokio::test]
async fn a_send_refused_in_a_mode_not_admitted_opens_no_session() {
    use crate::surfaces::app_prompt::SWITCH;
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let store = o.rig.store();
    let _ = host::grant_add(store, &o.ada, "admin", None, None).await;
    let sessions = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM claude_session")
            .fetch_one(&store.pool)
            .await
            .unwrap()
    };
    let turn = |message: &'static str| {
        let app = app.clone();
        let (karl, session) = (o.karl.clone(), o.ada_session.clone());
        async move {
            post_turn(
                &app,
                &karl,
                &[("message", message), ("context", "")],
                &session,
            )
            .await
        }
    };
    let (status, answer) = turn("One.").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    ended(store, 1).await;
    let before = sessions().await;
    let (code, body) = crate::claude_code_tests::post_form(
        &app,
        SWITCH,
        &[("mode", "development"), ("read", "0")],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let _ = turn("Refused.").await;
    let turns_written: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn")
        .fetch_one(&store.pool)
        .await
        .unwrap();
    assert_eq!(turns_written, 1, "the refused send wrote no turn");
    assert_eq!(sessions().await, before, "and opened no session");
    let (code, body) = crate::claude_code_tests::post_form(
        &app,
        SWITCH,
        &[("mode", "app"), ("read", "1")],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let (status, answer) = turn("Two.").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    ended(store, 2).await;
    let sends: Vec<serde_json::Value> = claude
        .seen()
        .into_iter()
        .filter(|line| line.contains("\"send\""))
        .map(|line| serde_json::from_str(&line).unwrap())
        .collect();
    let (first, last) = (&sends[0], sends.last().unwrap());
    assert_eq!(last["session"], first["session"]);
    assert_eq!(last["continues"], true);
    assert_eq!(sessions().await, before);
    let uri = format!("/admin/claude-code/agents/{}", o.karl);
    let (_, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    let page = decoded(&page);
    for notice in [
        SESSION_LOST,
        SESSION_LOST_NEXT,
        SWITCHED_TO_APP,
        SWITCHED_TO_DEVELOPMENT,
    ] {
        assert!(!page.contains(notice), "{notice}: {page}");
    }
}

/// **Every send carries the mode in use, and a switch begins a fresh
/// session** (Spec 2.16): turns in app mode continue one session, carrying
/// app and its app prompt; after an admin switches to development, the
/// next turn begins the conversation's next session, carrying development
/// and its app prompt, its mode on its row; the turn after continues it;
/// a switch back begins another. The transcript stands, with the switch's
/// notice where each session begins, and a post naming a mode of its own
/// is never what is sent.
///
/// Perturbations (measured 2026-12-05): continue the latest session
/// whatever its mode, and the turn after the switch continues the app
/// session; say the lost-session notice at every new session, and the
/// switch's notice is missing; record every session opened as app, and
/// the turn after the switch opens yet another session.
#[tokio::test]
async fn every_send_carries_the_mode_and_a_switch_begins_a_fresh_session() {
    use crate::claude::run::{APP_PROMPT, DEVELOPMENT_APP_PROMPT};
    use crate::surfaces::app_prompt::SWITCH;
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let store = o.rig.store();
    let _ = host::grant_add(store, &o.ada, "admin", None, None).await;
    let send = |n: usize| {
        let sends: Vec<serde_json::Value> = claude
            .seen()
            .into_iter()
            .filter(|line| line.contains("\"send\""))
            .map(|line| serde_json::from_str(&line).unwrap())
            .collect();
        let s = &sends[n];
        (
            s["mode"].as_str().unwrap_or("absent").to_owned(),
            s["app_prompt"].as_str().unwrap_or_default().to_owned(),
            s["session"].as_str().unwrap_or_default().to_owned(),
            s["continues"].as_bool().unwrap_or(false),
        )
    };
    let switch = |mode: &'static str, read: &'static str| {
        let app = app.clone();
        let session = o.ada_session.clone();
        async move {
            let (code, body) = crate::claude_code_tests::post_form(
                &app,
                SWITCH,
                &[("mode", mode), ("read", read)],
                &session,
                false,
            )
            .await;
            assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
        }
    };
    let mut ids = Vec::new();
    for (n, message) in ["One.", "Two."].into_iter().enumerate() {
        let (status, answer) = post_turn(
            &app,
            &o.karl,
            &[
                ("message", message),
                ("context", ""),
                ("mode", "development"),
            ],
            &o.ada_session,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        ids.push(turn_of(&decoded(&answer)));
        ended(store, n as i64 + 1).await;
    }
    let (m0, p0, s0, c0) = send(0);
    let (m1, _, s1, c1) = send(1);
    assert_eq!((m0.as_str(), p0.as_str(), c0), ("app", APP_PROMPT, false));
    assert_eq!((m1.as_str(), s1.as_str(), c1), ("app", s0.as_str(), true));

    *turns.modes.lock().unwrap() = vec!["app", "development"];
    switch("development", "0").await;
    for (n, message) in ["Three.", "Four."].into_iter().enumerate() {
        let (status, answer) = post_turn(
            &app,
            &o.karl,
            &[("message", message), ("context", "")],
            &o.ada_session,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let answer = decoded(&answer);
        if n == 0 {
            assert!(answer.contains(SWITCHED_TO_DEVELOPMENT), "{answer}");
        }
        ids.push(turn_of(&answer));
        ended(store, n as i64 + 3).await;
    }
    let (m2, p2, s2, c2) = send(2);
    let (m3, _, s3, c3) = send(3);
    assert_eq!(
        (m2.as_str(), p2.as_str(), c2),
        ("development", DEVELOPMENT_APP_PROMPT, false)
    );
    assert_ne!(s2, s0, "a fresh session at the switch");
    assert_eq!(
        (m3.as_str(), s3.as_str(), c3),
        ("development", s2.as_str(), true)
    );

    switch("app", "1").await;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Five."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    ids.push(turn_of(&decoded(&answer)));
    ended(store, 5).await;
    let (m4, _, s4, c4) = send(4);
    assert_eq!((m4.as_str(), c4), ("app", false));
    assert!(s4 != s0 && s4 != s2, "another fresh session");

    let rows: Vec<(i32, Option<String>)> =
        sqlx::query_as("SELECT session_ordinal, mode FROM claude_turn ORDER BY sequence")
            .fetch_all(&store.pool)
            .await
            .unwrap();
    let want: Vec<(i32, Option<String>)> = [
        (1, "app"),
        (1, "app"),
        (2, "development"),
        (2, "development"),
        (3, "app"),
    ]
    .into_iter()
    .map(|(o, m)| (o, Some(m.to_owned())))
    .collect();
    assert_eq!(rows, want);
    assert_eq!(
        session_modes(store).await,
        [
            (1, Some("app".to_owned())),
            (2, Some("development".to_owned())),
            (3, Some("app".to_owned()))
        ],
        "each session records the mode it was opened in"
    );
    let uri = format!("/admin/claude-code/agents/{}", o.karl);
    let (_, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    let page = decoded(&page);
    assert!(!page.contains(SESSION_LOST), "{page}");
    let at = |needle: &str| {
        page.find(needle)
            .unwrap_or_else(|| panic!("{needle} in {page}"))
    };
    let turn = |n: usize| at(&format!("id=\"turn-{}\"", ids[n]));
    assert!(turn(1) < at(SWITCHED_TO_DEVELOPMENT) && at(SWITCHED_TO_DEVELOPMENT) < turn(2));
    assert!(turn(3) < at(SWITCHED_TO_APP) && at(SWITCHED_TO_APP) < turn(4));
}

/// **A turn records what its run knew and draws it in one line** (Spec
/// 2.16, 6.3; migration `0055`): weaver-claude's provenance at the send
/// lands on the turn's row, the memory's digests and the source copies'
/// commits beside the mode and the app prompt's digest, and the turn's box
/// says them, each cut to twelve characters; a provenance not of its shape
/// or of another mode than the turn's, or one that does not decode at all,
/// lands nothing, and the turn stands, saying it was not readable; one not
/// named at all is said as such; an app turn records no memory.
///
/// Perturbations (measured 2026-12-05): land the provenance unchecked, and
/// the malformed one fails the turn's write; draw no line, and the box
/// says nothing of what the run knew; decode the provenance strictly, and
/// the send answered with a number is not confirmed and writes no turn;
/// bind the memory's digests in every mode, and the app turn records the
/// memory app mode never loads; draw no line for a provenance not named,
/// and the older service's turn says its memory was none.
#[tokio::test]
async fn a_turn_records_what_its_run_knew_and_draws_it_in_one_line() {
    use crate::claude::run::DEVELOPMENT_APP_PROMPT;
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let store = o.rig.store();
    let _ = host::grant_add(store, &o.ada, "admin", None, None).await;
    *turns.modes.lock().unwrap() = vec!["app", "development"];
    let (code, body) = crate::claude_code_tests::post_form(
        &app,
        crate::surfaces::app_prompt::SWITCH,
        &[("mode", "development"), ("read", "0")],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let shared = "a".repeat(64);
    let agent = "b".repeat(64);
    let commit = "0123456789abcdef0123456789abcdef01234567";
    *turns.provenance.lock().unwrap() = Some(serde_json::json!({
        "mode": "development",
        "shared_memory_sha256": shared,
        "agent_memory_sha256": agent,
        "sources": [
            {"name": "WeaverAgent", "commit": commit},
            {"name": "WeaverWeb", "commit": null}
        ]
    }));
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "One."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let row: (
        Option<String>,
        Option<String>,
        Option<String>,
        Option<serde_json::Value>,
    ) = sqlx::query_as(
        "SELECT mode, shared_memory_sha256, agent_memory_sha256, source_commits \
             FROM claude_turn ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            Some("development".to_owned()),
            Some(shared.clone()),
            Some(agent.clone()),
            Some(serde_json::json!([
                {"name": "WeaverAgent", "commit": commit},
                {"name": "WeaverWeb", "commit": null}
            ]))
        )
    );
    let line = format!(
        "development mode, app prompt {}, shared memory aaaaaaaaaaaa, agent memory bbbbbbbbbbbb, WeaverAgent 0123456789ab, WeaverWeb no commit read",
        &crate::claude::fixtures::sha256(DEVELOPMENT_APP_PROMPT.as_bytes())[..12]
    );
    assert!(decoded(&answer).contains(&line), "{answer}");
    ended(store, 1).await;

    // Not of its shape, of the other mode, then not decoding at all (a
    // number, a mode no service has): the turn stands, recording none and
    // saying so, each its own new turn, the run followed to its end.
    for (written, provenance) in [
        (
            2,
            serde_json::json!({"mode": "development", "shared_memory_sha256": "short", "sources": []}),
        ),
        (3, serde_json::json!({"mode": "app", "sources": []})),
        (4, serde_json::json!(5)),
        (5, serde_json::json!({"mode": "other", "sources": []})),
    ] {
        *turns.provenance.lock().unwrap() = Some(provenance);
        let (status, answer) = post_turn(
            &app,
            &o.karl,
            &[("message", "Again."), ("context", "")],
            &o.ada_session,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        assert_eq!(n, written, "the send wrote its own turn");
        let row: (Option<String>, Option<serde_json::Value>) = sqlx::query_as(
            "SELECT shared_memory_sha256, source_commits FROM claude_turn \
             ORDER BY sequence DESC LIMIT 1",
        )
        .fetch_one(&store.pool)
        .await
        .unwrap();
        assert_eq!(row, (None, None));
        let unreadable: bool = sqlx::query_scalar(
            "SELECT provenance_unreadable FROM claude_turn ORDER BY sequence DESC LIMIT 1",
        )
        .fetch_one(&store.pool)
        .await
        .unwrap();
        assert!(unreadable, "the turn says its provenance was not readable");
        assert!(
            decoded(&answer).contains(crate::surfaces::claude_conversation::PROVENANCE_UNREADABLE),
            "{answer}"
        );
        ended(store, written).await;
    }

    // A service that names none: the development turn records none, which
    // is not a memory of none, and its line says the service named none.
    *turns.provenance.lock().unwrap() = None;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Older."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer = decoded(&answer);
    assert!(
        answer.contains(crate::surfaces::claude_conversation::PROVENANCE_NOT_NAMED),
        "{answer}"
    );
    assert!(!answer.contains("shared memory none"), "{answer}");
    ended(store, 6).await;

    // An app turn records no memory, whatever its provenance named, since
    // app mode loads none.
    let (code, body) = crate::claude_code_tests::post_form(
        &app,
        crate::surfaces::app_prompt::SWITCH,
        &[("mode", "app"), ("read", "1")],
        &o.ada_session,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    *turns.provenance.lock().unwrap() = Some(serde_json::json!({
        "mode": "app",
        "shared_memory_sha256": shared,
        "agent_memory_sha256": agent,
        "sources": []
    }));
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "App."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let row: (Option<String>, Option<String>, Option<String>, bool) = sqlx::query_as(
        "SELECT mode, shared_memory_sha256, agent_memory_sha256, provenance_unreadable \
         FROM claude_turn ORDER BY sequence DESC LIMIT 1",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    assert_eq!(row, (Some("app".to_owned()), None, None, false));
    ended(store, 7).await;
}

/// **A send waits for the last turn's end**: while the last turn has none,
/// its run in flight or its end not yet written, a send is refused before
/// any record or ask, saying why and when sending opens; once its end is
/// written, the next send goes.
///
/// Perturbation (measured 2026-12-05): await nothing of a turn with no
/// end, and the second send reaches weaver-claude.
#[tokio::test]
async fn a_send_waits_for_the_last_turns_end() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    *turns.hold.lock().unwrap() = true;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (status, refused) = post_turn(
        &app,
        &o.karl,
        &[("message", "Too soon."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let refused = decoded(&refused);
    for words in [
        "<span class=\"status fail\">not sent</span> 409",
        crate::surfaces::claude_code::TURN_NOT_ENDED,
        "its run is in flight, or its end is being written",
        " UTC, the run's bound and 15 minutes after that turn began.",
    ] {
        assert!(refused.contains(words), "{words}: {refused}");
    }
    let sends = || {
        claude
            .seen()
            .iter()
            .filter(|line| line.contains("\"send\""))
            .count()
    };
    assert_eq!(sends(), 1, "the refused send reached weaver-claude");
    *turns.hold.lock().unwrap() = false;
    ended(o.rig.store(), 1).await;
    let (_, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Now."), ("context", "")],
        &o.ada_session,
    )
    .await;
    turn_of(&answer);
    assert_eq!(sends(), 2);
}

/// **A send waits for the last turn's tests**: while a draft pair the last
/// turn wrote awaits its test, a send is refused before any record or
/// ask, drawn as not sent; once the test is written, the next send carries
/// it.
///
/// Perturbation (measured 2026-12-05): refuse no send while tests are
/// awaited, and the second send reaches weaver-claude.
#[tokio::test]
async fn a_send_waits_for_the_last_turns_tests() {
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec!["put_turn.py", "test_put_turn.py"];
    let Some((o, app, claude, _tester)) = rigged_testing(&turns, busy).await else {
        return;
    };
    let (_, _) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    ended(o.rig.store(), 1).await;
    let (status, refused) = post_turn(
        &app,
        &o.karl,
        &[("message", "Too soon."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let refused = decoded(&refused);
    // The refusal says why and when sending opens again.
    for words in [
        "<span class=\"status fail\">not sent</span> 409",
        crate::surfaces::claude_code::TESTS_RUNNING,
        "(1 draft awaits its test)",
        "Sending opens again once its results are drawn above",
        "15 minutes after that turn ended.",
    ] {
        assert!(refused.contains(words), "{words}: {refused}");
    }
    assert!(refused.contains(" UTC, 15 minutes"), "{refused}");
    let sends = || {
        claude
            .seen()
            .iter()
            .filter(|line| line.contains("\"send\""))
            .count()
    };
    assert_eq!(sends(), 1, "the refused send reached weaver-claude");
    tested(o.rig.store(), 1).await;
    let (_, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Now."), ("context", "")],
        &o.ada_session,
    )
    .await;
    turn_of(&answer);
    assert_eq!(sends(), 2);
}

/// The rig over a fake weaver-claude answering every ask with `answer`.
async fn rigged_with(answer: fn(&str) -> String) -> Option<(Operated, axum::Router, Fake)> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let claude = Fake::start(answer).await;
    let tester = Fake::start(tested_answers).await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    Some((o, app, claude))
}

/// weaver-claude answering a stop with the stopped run and its file.
fn stopping(line: &str) -> String {
    let ask: serde_json::Value = serde_json::from_str(line).unwrap();
    match ask["ask"].as_str() {
        Some("stop" | "run") => serde_json::json!({"run": {
            "run": "cr-00000000000000aa", "state": "stopped", "exit": null,
            "files": [{"path": "wire.py", "size": 3, "sha256": "ab"}],
            "events": [], "events_next": 0, "events_dropped": 0,
        }})
        .to_string(),
        _ => serde_json::json!({"missing": {"missing": []}}).to_string(),
    }
}

/// **A turn's Stop keeps its agent's folder**: the stopped run's file
/// forms carry the agent, and so does Read again, whose answer's forms
/// carry it in turn; a turn's file is read by the path its listing named,
/// untrimmed; a path typed into the panel is trimmed.
///
/// Perturbations (measured 2026-12-05): carry no agent from Stop's form,
/// and the Read form its answer draws names none; trim every read's path,
/// and the turn's file is asked trimmed; take no agent from Read again's
/// form, and its answer's Read form names none.
#[tokio::test]
async fn a_turns_stop_keeps_its_agents_folder() {
    let Some((o, app, claude)) = rigged_with(stopping).await else {
        return;
    };
    let (status, answer) = post_form(
        &app,
        "/admin/claude-code/stop",
        &[("run", "cr-00000000000000aa"), ("agent", &o.karl)],
        &o.ada_session,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let carried = format!(
        "<input type=\"hidden\" name=\"agent\" value=\"{}\">",
        o.karl
    );
    let carries = |answer: &str| {
        for action in [
            "/admin/claude-code/run",
            "/admin/claude-code/read",
            "/admin/claude-code/test",
        ] {
            let at = answer
                .find(&format!("action=\"{action}\""))
                .unwrap_or_else(|| panic!("{action}: {answer}"));
            let form = &answer[at..at + answer[at..].find("</form>").unwrap()];
            assert!(form.contains(&carried), "{form}");
        }
    };
    carries(&answer);
    let (status, again) = post_form(
        &app,
        "/admin/claude-code/run",
        &[("run", "cr-00000000000000aa"), ("agent", &o.karl)],
        &o.ada_session,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{again}");
    carries(&again);
    for (fields, path) in [
        (
            vec![("path", " wire.py"), ("agent", o.karl.as_str())],
            " wire.py",
        ),
        (vec![("path", " wire.py")], "wire.py"),
    ] {
        let (status, _) = post_form(
            &app,
            "/admin/claude-code/read",
            &fields,
            &o.ada_session,
            true,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        let asked: serde_json::Value = serde_json::from_str(claude.seen().last().unwrap()).unwrap();
        assert_eq!(asked["path"], path, "{asked}");
    }
}

/// weaver-claude answering a send with a line that is no answer, the
/// prepared state laid before it.
fn garbled(line: &str) -> String {
    if line.contains(r#""ask":"lay_state""#) {
        return r#"{"laid":{"written":0,"removed":0}}"#.to_owned();
    }
    "not an answer".to_owned()
}

/// **An answer of unknown outcome is never said "not sent"**: a send the
/// service took and answered with no readable answer is drawn as not
/// confirmed, saying to reload before sending again.
///
/// Perturbation (measured 2026-12-05): label every refusal "not sent", and
/// the unknown outcome is said not sent.
#[tokio::test]
async fn an_answer_of_unknown_outcome_is_not_said_not_sent() {
    let Some((o, app, _claude)) = rigged_with(garbled).await else {
        return;
    };
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Hello."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let answer = decoded(&answer);
    assert!(
        answer.contains("<span class=\"status warn\">not confirmed</span>")
            && answer.contains(crate::surfaces::claude_conversation::RELOAD_FIRST),
        "{answer}"
    );
    assert!(!answer.contains("not sent"), "{answer}");
}

/// **A turn carries the tests within the room its context leaves**: the
/// person's context near the run's bound, the tests are cut to its tail
/// and the send stays within the bound.
///
/// Perturbation (measured 2026-12-05): append every test whole, and the
/// context passes the bound.
#[test]
fn a_turn_carries_the_tests_within_the_room_left() {
    use crate::claude::asks::Context;
    use crate::claude::run::CONTEXT_BOUND;
    use crate::surfaces::claude_code::{carried, carry};
    let text = |name: &str, n: usize| Context::Text {
        name: name.to_owned(),
        text: "x".repeat(n),
    };
    let mut roomy = vec![text("mine", 10)];
    carry(&mut roomy, vec![text("a", 100), text("b", 100)]);
    assert_eq!(roomy.len(), 3);
    let mut full = vec![text("mine", CONTEXT_BOUND - 4 - 1000)];
    carry(
        &mut full,
        vec![text("the test of a", 8000), text("the test of b", 8000)],
    );
    assert_eq!(full.len(), 2, "the second is not carried");
    assert!(carried(&full) <= CONTEXT_BOUND, "{}", carried(&full));
    let Context::Text { text, .. } = &full[1] else {
        panic!("a text");
    };
    assert!(!text.is_empty() && text.len() < 8000);
}

/// **A column turn's files name the turn**: the bytes a turn's run listed
/// are said written by that turn; bytes no record names are said changed
/// outside Weaver Web.
#[tokio::test]
async fn a_column_turns_files_name_the_turn() {
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec!["put_turn.py"];
    let Some((o, app, _claude, _tester)) = rigged_testing(&turns, |_| String::new()).await else {
        return;
    };
    post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    ended(o.rig.store(), 1).await;
    let karl: AgentId = o.karl.parse().unwrap();
    // The fake lists every file at the digest "ab".
    let writer = o
        .rig
        .store()
        .draft_last_writer(&karl, "put_turn.py", "ab")
        .await
        .unwrap();
    assert!(
        matches!(writer, LastWriter::Turn { sequence: 1, .. }),
        "{writer:?}"
    );
    for (path, sha) in [("put_turn.py", "cd"), ("test_put_turn.py", "ab")] {
        assert_eq!(
            o.rig
                .store()
                .draft_last_writer(&karl, path, sha)
                .await
                .unwrap(),
            LastWriter::Outside,
            "{path}"
        );
    }
}

/// Every `hx-target` an answer names.
fn targets(answer: &str) -> Vec<String> {
    answer
        .split("hx-target=\"#")
        .skip(1)
        .map(|rest| rest[..rest.find('"').unwrap()].to_owned())
        .collect()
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

/// **Every answer lands in a row the talk page holds**: each of Claude Code's
/// own routes, posted as the panel and a turn's Stop and Read post them,
/// answers a fragment whose every chained
/// form targets its own row on the page: Read the run, Read again and
/// Stop (a running run's) the run's, Read and Run its test the drafts
/// folder's. The run names
/// its draft, `board`, and that draft's Test answers that it passed.
///
/// Perturbations: leave a fragment's test target as the panel's old
/// `#test-answer`, and the run's answer names a row the page does not
/// hold; point Run its test at `#run-answer`, and its row is not the
/// drafts folder's (the review of 2026-12-04).
#[tokio::test]
async fn every_answer_lands_in_a_row_the_talk_page_holds() {
    let turns = Turns::new();
    let Some((o, _app, _claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let status = Arc::new(Mutex::new(
        r#"{"credential":{"state":"not_set"}}"#.to_owned(),
    ));
    let claude = Fake::start(panel_answers(status)).await;
    let tester = Fake::start(tested_answers).await;
    let app = o
        .rig
        .with_claude_code(Client::new(claude.socket.clone(), tester.socket.clone()));
    let uri = format!("/admin/claude-code/agents/{}", o.karl);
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
                "{route}'s answer targets #{target}, which the page does not hold: {answer}"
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
