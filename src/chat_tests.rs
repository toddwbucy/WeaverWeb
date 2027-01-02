//! conforms: web-the-chat-places-a-turn-and-records-no-text
//!
//! **The agent's chat** (Spec 6.5; act 2c of section 6.3 built it, and R1
//! of act (e) moved its tests here with the ring's removal): the data
//! cycle's right column places a turn through the gate and records none of
//! its text. Against the real router and store, and a fake gate-con; no
//! test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::link::frames::FromClient;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::surfaces::cycle::{CHAT_SAID, TALK_NOT_CARRIED, TALK_NOT_CONNECTED, TALK_SHARED};
use crate::verbs_tests::{
    Operated, SAID, assert_fragment, close, dial_gate, operated, place_hx, take_turn, wait_records,
};

/// The data cycle as `session` reads it, its entities decoded.
async fn read_as(o: &Operated, session: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/cycle", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The data cycle as bea reads it.
async fn read(o: &Operated) -> String {
    read_as(o, &o.bea_session).await
}

/// The agent's chat alone, the right column.
pub(crate) fn chat_of(page: &str) -> &str {
    page.split("id=\"chat\"")
        .nth(1)
        .and_then(|r| r.split("</aside>").next())
        .expect("the chat")
}

/// The chat's composer's opening tag, where one stands: the form posting
/// to the turn route.
fn compose_of(chat: &str) -> Option<&str> {
    let at = chat.find("<form method=\"post\" action=\"/agents/")?;
    Some(&chat[at..at + chat[at..].find('>')?])
}

/// The chat's log as the page draws it, between its tags.
fn log_of(chat: &str) -> &str {
    chat.split("id=\"chat-log\" aria-live=\"polite\">")
        .nth(1)
        .and_then(|r| r.split("</div>").next())
        .expect("the chat's log")
}

/// **The agent's chat holds the composer where `turn` is carried and
/// gate-con is connected** (Spec 6.5): the right column says what it
/// holds; where the person's grants carry `turn` and gate-con is connected
/// its form posts to the agent's turn route and appends the answer to the
/// chat's log, which is empty at the page's load; otherwise it says why, in
/// the board's words, and holds no form. The shared-conversation note
/// stands only where a second person holds `turn`.
///
/// Perturbations (measured 2026-12-15 on the ring, which drew the same
/// body): draw the composer whatever the grants and gate-con, and the
/// chat without gate-con says no reason; swap the
/// answer into the log's place instead of appending it, and the composer's
/// tag fails; drop the field's `autocomplete="off"`, and it fails.
#[tokio::test]
async fn the_chat_holds_the_composer_where_turn_is_carried_and_gate_con_is_connected() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let page = read(&o).await;
    let chat = chat_of(&page);
    assert!(chat.contains(CHAT_SAID), "{chat}");
    assert!(chat.contains(TALK_NOT_CONNECTED), "no gate-con: {chat}");
    assert!(compose_of(chat).is_none(), "{chat}");
    assert!(
        page.contains("<script type=\"module\" src=\"/assets/surfaces/chat.js\"></script>"),
        "{page}"
    );

    let _gate = dial_gate(&o).await;
    let page = read(&o).await;
    let chat = chat_of(&page);
    let tag = compose_of(chat).unwrap_or_else(|| panic!("the composer: {chat}"));
    for part in [
        format!("action=\"/agents/{}/turn\"", o.karl),
        format!("hx-post=\"/agents/{}/turn\"", o.karl),
        "hx-target=\"#chat-log\"".to_owned(),
        "hx-swap=\"beforeend\"".to_owned(),
        "hx-indicator=\"#chat-asked\"".to_owned(),
    ] {
        assert!(tag.contains(&part), "{part}: {tag}");
    }
    assert_eq!(log_of(chat), "", "the log is empty at the load");
    // **A reload starts the chat empty**, its field too: the browser is
    // told not to restore unsent text (the Planner's review of #452).
    assert!(
        chat.contains("<textarea name=\"text\" rows=\"3\" required autocomplete=\"off\""),
        "{chat}"
    );
    assert!(!chat.contains(TALK_SHARED), "one holder: no note: {chat}");

    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = read_as(&o, &cara_session).await;
    let chat = chat_of(&page);
    assert!(chat.contains(TALK_NOT_CARRIED), "{chat}");
    assert!(compose_of(chat).is_none(), "{chat}");

    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = read(&o).await;
    let chat = chat_of(&page);
    assert!(chat.contains(TALK_SHARED), "two holders: the note: {chat}");
    assert!(compose_of(chat).is_some(), "{chat}");
}

/// **The chat places a turn and records no text** (Spec 6.5): a turn
/// posted as the chat's composer posts it, through htmx, reaches gate-con
/// as a turn frame carrying the text; its answer is a fragment for the
/// chat's log drawing the agent's answer and nothing of the text; its
/// records, the first and the outcome, hold nothing of it; and the page
/// read again draws an empty log.
///
/// Perturbation (measured 2026-12-15 on the ring): draw anything in the
/// log at the load, and the reload's log is not empty. That the answer
/// carries none of the text is the turn route's own, pinned by
/// `verbs_tests` and `loop_strip_tests`.
#[tokio::test]
async fn the_chat_places_a_turn_and_records_no_text() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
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

    let page = read(&o).await;
    let chat = chat_of(&page);
    assert_eq!(log_of(chat), "", "a reload starts the chat empty: {chat}");
    assert!(!page.contains(SAID), "{page}");
}

/// **The chat's module draws the person's words as text and keeps and
/// sends nothing** (Spec 6.5): it is served as a module at its own route;
/// it writes the words through `textContent` alone, never as markup; it
/// opens no request and touches no storage, so a reload starts the chat
/// empty.
///
/// The field is cleared only on a 2xx answer, since the page's htmx swaps
/// a refusal (400, 403, 409, 503) without its error flag and calls it
/// successful; a turn the server did not answer leaves a line in the log
/// (the Planner's review of #452).
///
/// Perturbations (measured 2026-12-15): write the words through
/// `innerHTML`, and it fails; clear the field on htmx's `successful`, and
/// it fails; drop the no-answer line, and it fails; clear the field
/// whatever it holds, and it fails.
#[tokio::test]
async fn the_chats_module_draws_words_as_text_and_keeps_nothing() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let (status, headers, served) = send_as(
        &o.rig.app,
        "GET",
        "/assets/surfaces/chat.js",
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get("content-type").and_then(|v| v.to_str().ok()),
        Some("text/javascript; charset=utf-8")
    );
    let module = include_str!("../assets/surfaces/chat.js");
    assert_eq!(served, module);
    let code: String = module
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    // The words sent are the field's as the turn leaves, drawn as text.
    assert!(code.contains("    sent = field.value;"), "{code}");
    assert!(code.contains("words.textContent = sent;"), "{code}");
    // The field cleared on a 2xx alone, while it still holds the words
    // sent (CodeRabbit on #449: a draft typed in flight stays), and the
    // only clear.
    let clear = code.find("field.value = \"\";").expect("the clear");
    let held = code[..clear].rfind("if (").expect("its condition");
    assert_eq!(
        &code[held..clear].trim_end(),
        &"if (field.value === sent) {",
        "{code}"
    );
    let gate = code[..held].rfind("if (").expect("the status");
    assert_eq!(
        &code[gate..held].trim_end(),
        &"if (status >= 200 && status < 300) {",
        "{code}"
    );
    assert_eq!(code.matches("field.value = \"\";").count(), 1, "{code}");
    assert!(
        code.contains("const status = event.detail.xhr ? event.detail.xhr.status : 0;"),
        "{code}"
    );
    // A turn left unanswered is said in the log, as text.
    assert!(
        code.contains("No answer came back for this turn.")
            && code.contains("none.textContent = NO_ANSWER;")
            && code.contains("log.append(none);"),
        "{code}"
    );
    for never in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "createContextualFragment",
        "DOMParser",
        "document.write",
        "fetch(",
        "XMLHttpRequest",
        "sendBeacon",
        "WebSocket",
        "EventSource",
        "htmx.ajax",
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "document.cookie",
    ] {
        assert!(!code.contains(never), "the chat's module uses {never}");
    }
}
