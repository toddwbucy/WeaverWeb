//! conforms: web-the-ring-draws-the-twelve-steps-around-the-database
//! conforms: web-a-step-opens-its-tables-and-a-table-lights-its-steps
//! conforms: web-a-table-the-agent-does-not-define-is-drawn-empty-and-said
//! conforms: web-the-chat-places-a-turn-and-records-no-text
//!
//! **The ring** (Spec 6.3, act 2b): the agent page's loop drawn by the
//! server around the agent's database, the selection the page's query, and
//! the tables the agent does not define drawn empty and said. **The agent's
//! chat** (act 2c), its far column, places a turn through the gate and
//! records none of its text. Against the real router and store, and a fake
//! gate-con; no test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::link::frames::FromClient;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::surfaces::cycle::{CHAT_SAID, TALK_NOT_CARRIED, TALK_NOT_CONNECTED, TALK_SHARED};
use crate::surfaces::loop_grid::RECORD_NOT_ADMIN;
use crate::surfaces::ring::{CHAT_HREF, COVERS_NONE, NOT_DEFINED, PROMPTS_SAID, STEPS, TABLES};
use crate::verbs_tests::{
    Operated, SAID, assert_fragment, close, dial_gate, operated, place_hx, take_turn, wait_records,
};

/// karl operated, bea holding `operator` on it, and dee a person holding no
/// grant on it.
async fn ringed() -> Option<(Operated, String)> {
    let o = operated(&["show"]).await?;
    let s = o.rig.store().clone();
    let (_, dee) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    Some((o, dee))
}

/// The agent page at `query` as bea reads it, its entities decoded.
async fn read(o: &Operated, query: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop{query}", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{query}: {page}");
    decoded(&page)
}

/// The ring's drawing alone, the SVG.
fn ring_of(page: &str) -> &str {
    page.split("<svg class=\"ring\"")
        .nth(1)
        .and_then(|r| r.split("</svg>").next())
        .expect("the ring")
}

/// The tables column alone.
fn column_of(page: &str) -> &str {
    page.split("id=\"ring-tables\"")
        .nth(1)
        .and_then(|r| r.split("</aside>").next())
        .expect("the tables column")
}

/// The agent's chat alone, the far column.
fn chat_of(page: &str) -> &str {
    page.split("id=\"chat\"")
        .nth(1)
        .and_then(|r| r.split("</aside>").next())
        .expect("the chat")
}

/// The chat's composer's opening tag, where one stands: the form posting
/// to the turn route, past the column's own controls (act 3a).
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

/// The opening tag of the step or tile whose label begins `aria`.
fn tag_of<'a>(ring: &'a str, aria: &str) -> &'a str {
    let at = ring
        .find(&format!("aria-label=\"{aria}"))
        .unwrap_or_else(|| panic!("{aria}: {ring}"));
    let start = ring[..at].rfind("<a ").expect("its link");
    let end = at + ring[at..].find('>').expect("its end");
    &ring[start..end]
}

/// **The ring draws the twelve steps around the database** (Spec 6.3, act
/// 2b): the loop's address draws, for a grant holder, the SVG with the
/// twelve steps in the loop's order, each a link, the database a link to
/// the database view, and the twelve tables inside it, under the Agent tab
/// with the loop marked among the views. The board stands at `?board=open`,
/// and a board's own member still opens it; a person holding no grant is
/// answered 404 and an identity of another shape 400.
///
/// Perturbations (measured 2026-12-15): draw the steps in reverse in
/// `drawing`, and they are out of order; send the bare loop address to
/// the board, and no ring is drawn; open the board on `board=open` alone,
/// and a link with `object` draws the ring.
#[tokio::test]
async fn the_ring_draws_the_twelve_steps_around_the_database() {
    let Some((o, dee)) = ringed().await else {
        return;
    };
    let page = read(&o, "").await;
    let ring = ring_of(&page);
    let order = [
        "Person, plain English",
        "Gate in, gate",
        "English to STE, STE adapter",
        "Classify the STE, lookup",
        "State calls, state",
        "Build the prompt, re-rank",
        "Model, in STE",
        "Classify the output, lookup",
        "Supervisory, once a turn",
        "STE to English, STE adapter",
        "Check, compare",
        "Gate out, gate",
    ];
    let mut last = 0;
    for aria in order {
        let at = ring
            .find(&format!("aria-label=\"{aria}\""))
            .unwrap_or_else(|| panic!("{aria}: {ring}"));
        assert!(at > last, "{aria} out of order");
        last = at;
    }
    assert_eq!(ring.matches(" data-step ").count(), 12, "{ring}");
    assert_eq!(ring.matches(" data-table ").count(), 12, "{ring}");
    for s in &STEPS {
        assert!(
            ring.contains(&format!(
                "<a href=\"/agents/{}/loop?step={}\"",
                o.karl, s.id
            )),
            "{}",
            s.id
        );
    }
    // The database is drawn after the steps and holds the tiles, a link to
    // the database view.
    let db = ring
        .find(&format!(
            "<a href=\"/agents/{}/loop?database=open\" class=\"db\"",
            o.karl
        ))
        .expect("the database");
    assert!(db > last, "the database inside the ring");
    for t in &TABLES {
        let tile = ring
            .find(&format!("aria-label=\"{},", t.full))
            .unwrap_or_else(|| panic!("{}", t.id));
        assert!(tile > db, "{} inside the database", t.id);
    }
    assert!(!page.contains("class=\"loop-page"), "no board");
    assert!(
        page.contains(&format!(
            "<span class=\"views\" id=\"agent-views\"><a href=\"/agents/{0}/cycle\">The data cycle</a><a href=\"/agents/{0}/loop\" class=\"here\" aria-current=\"page\">The loop</a><a href=\"/agents/{0}/loop?database=open\">The database</a><a href=\"/agents/{0}/loop?board=open\">The board</a></span>",
            o.karl
        )),
        "{page}"
    );
    // **The board stands until act 7**, at its own address and wherever a
    // member of its own is in the query.
    for board in ["?board=open", "?object=ob-0000000000000001", "?strip=talk"] {
        let page = read(&o, board).await;
        assert!(page.contains("class=\"loop-page"), "{board}: {page}");
        assert!(!page.contains("<svg class=\"ring\""), "{board}");
        assert!(
            page.contains(&format!(
                "<a href=\"/agents/{}/loop?board=open\" class=\"here\" aria-current=\"page\">The board</a>",
                o.karl
            )),
            "{board}"
        );
    }
    let (status, _, _) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop", o.karl),
        None,
        &dee,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, said) =
        send_as(&o.rig.app, "GET", "/agents/karl/loop", None, &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
}

/// **A step opens its tables, and a table lights its steps** (Spec 6.3, act
/// 2b): `step` marks the step, lights the tiles of the tables it reads and
/// draws a link to each, and the column holds each table; a model pass
/// holds the model and its contexts; a step with no table says so. `table`
/// marks the tile, lights the steps it covers with a link to each, and the
/// column names them, the tools lighting the three steps where an action
/// can fire and a table that covers no step saying so. With nothing
/// selected, or a name of no step or table, the column holds the whole
/// database. `links=all` draws every link, faint, and the selection's links
/// keep it.
///
/// Perturbations (measured 2026-12-15): light no step for a selected table,
/// and Classify the STE is not lit for the tools; let a step's tables be its own
/// reads alone, and Classify the STE opens no Tools; draw no faint links,
/// and `links=all` draws only the selection's.
#[tokio::test]
async fn a_step_opens_its_tables_and_a_table_lights_its_steps() {
    let Some((o, _)) = ringed().await else {
        return;
    };
    let k = &o.karl;
    let page = read(&o, "?step=classin").await;
    let (ring, column) = (ring_of(&page), column_of(&page));
    let step = tag_of(ring, "Classify the STE");
    assert!(step.contains("class=\"step k-harness selected\""), "{step}");
    assert!(step.contains("aria-current=\"true\""), "{step}");
    for (aria, lit) in [
        ("Gate-input behaviour table", true),
        ("Vocabulary", true),
        ("Risky words", true),
        ("Tools", true),
        ("Prompts", false),
        ("Settings", false),
        ("Supervisory table", false),
    ] {
        let tile = tag_of(ring, &format!("{aria},"));
        assert_eq!(tile.contains(" cover"), lit, "{aria}: {tile}");
    }
    assert_eq!(ring.matches("<path class=\"link\"").count(), 4, "{ring}");
    assert!(
        column.contains("<h2 id=\"ring-tables-title\">Classify the STE</h2>"),
        "{column}"
    );
    let mut last = 0;
    for full in [
        "Gate-input behaviour table",
        "Vocabulary",
        "Risky words",
        "Tools",
    ] {
        let at = column
            .find(&format!("\">{full}</a></h3>"))
            .unwrap_or_else(|| panic!("{full}: {column}"));
        assert!(at > last, "{full} in order");
        last = at;
    }

    let page = read(&o, "?table=tools").await;
    let (ring, column) = (ring_of(&page), column_of(&page));
    assert!(
        tag_of(ring, "Tools,").contains(" selected"),
        "the tile marked"
    );
    for (aria, lit) in [
        ("Classify the STE", true),
        ("State calls", true),
        ("Classify the output", true),
        ("Gate in", false),
        ("Model", false),
    ] {
        let step = tag_of(ring, &format!("{aria},"));
        assert_eq!(step.contains(" cover"), lit, "{aria}: {step}");
    }
    assert_eq!(ring.matches("<path class=\"link\"").count(), 3, "{ring}");
    assert!(
        column.contains(&format!(
            "Covers: <a href=\"/agents/{k}/loop?step=classin\">Classify the STE</a>, <a href=\"/agents/{k}/loop?step=state\">State calls</a>, <a href=\"/agents/{k}/loop?step=classout\">Classify the output</a>"
        )),
        "{column}"
    );
    let page = read(&o, "?table=samples").await;
    assert!(column_of(&page).contains(COVERS_NONE), "{page}");
    assert_eq!(ring_of(&page).matches("<path class=\"link").count(), 0);

    // **A model pass holds the model and its contexts**, as the deployment
    // record holds them, for a person holding the admin grant.
    let page = read(&o, "?step=model").await;
    let column = column_of(&page);
    assert!(column.contains("id=\"ring-model\""), "{column}");
    assert!(
        column.contains("This pass runs in the plain context."),
        "{column}"
    );
    assert!(column.contains(RECORD_NOT_ADMIN), "{column}");
    let page = read(&o, "?step=en2ste").await;
    assert!(column_of(&page).contains("This pass runs in the adapter's context."));
    let page = read(&o, "?step=check").await;
    assert!(column_of(&page).contains("This step has no table. It always runs."));

    // **Nothing selected**: the whole database, every table a link.
    for nothing in ["", "?step=nope", "?table=%3Cb%3E"] {
        let page = read(&o, nothing).await;
        let (ring, column) = (ring_of(&page), column_of(&page));
        assert!(
            column.contains("The agent's database"),
            "{nothing}: {column}"
        );
        for t in &TABLES {
            assert!(
                column.contains(&format!(
                    "<a href=\"/agents/{k}/loop?table={}\">{}</a>",
                    t.id, t.full
                )),
                "{nothing}: {}",
                t.id
            );
        }
        assert!(column.contains(&format!(
            "<a href=\"/agents/{k}/loop?database=open\" id=\"open-database\">"
        )));
        assert!(!ring.contains(" selected\""), "{nothing}: nothing marked");
        assert!(!ring.contains("<path class=\"link"), "{nothing}: no link");
    }

    // **Draw every link**: fifteen faint, the selection's on top, and the
    // links keep it.
    let page = read(&o, "?step=classin&links=all").await;
    let ring = ring_of(&page);
    assert_eq!(
        ring.matches("<path class=\"link faint\"").count(),
        15,
        "{ring}"
    );
    assert_eq!(ring.matches("<path class=\"link\"").count(), 4, "{ring}");
    assert!(ring.contains(&format!("href=\"/agents/{k}/loop?step=state&links=all\"")));
    assert!(page.contains(&format!(
        "<a href=\"/agents/{k}/loop?step=classin\" id=\"every-link\" aria-pressed=\"true\">"
    )));
    let page = read(&o, "?step=classin").await;
    assert!(page.contains(&format!(
        "<a href=\"/agents/{k}/loop?step=classin&links=all\" id=\"every-link\">"
    )));
}

/// **A table the agent does not define is drawn empty and said** (Spec 6.3,
/// act 2b): every table but the prompts is drawn named, its tile saying
/// "not defined", and the column says the agent defines no such table yet,
/// selected alone or among a step's tables; the prompts read the system
/// prompt now, linked in the agent's database.
///
/// Perturbation (measured 2026-12-15): hold the vocabulary as the system
/// prompt is held, and its tile and column say nothing of its absence.
#[tokio::test]
async fn a_table_the_agent_does_not_define_is_drawn_empty_and_said() {
    let Some((o, _)) = ringed().await else {
        return;
    };
    let k = &o.karl;
    let page = read(&o, "").await;
    let ring = ring_of(&page);
    for t in &TABLES {
        let tile = tag_of(ring, &format!("{},", t.full));
        if t.id == "prompts" {
            assert!(
                tile.contains("aria-label=\"Prompts, system prompt\""),
                "{tile}"
            );
            assert!(!tile.contains(" empty"), "{tile}");
        } else {
            assert!(
                tile.contains(&format!("aria-label=\"{}, not defined\"", t.full)),
                "{tile}"
            );
            assert!(tile.contains(" empty\""), "{tile}");
        }
    }
    assert_eq!(ring.matches(">not defined</text>").count(), 11, "{ring}");
    for t in TABLES.iter().filter(|t| t.id != "prompts") {
        let page = read(&o, &format!("?table={}", t.id)).await;
        let column = column_of(&page);
        assert!(column.contains(NOT_DEFINED), "{}: {column}", t.id);
        assert!(column.contains("class=\"ring-table empty\""), "{}", t.id);
        assert!(!column.contains("<table"), "{}: no rows", t.id);
    }
    let page = read(&o, "?table=prompts").await;
    let column = column_of(&page);
    assert!(column.contains(PROMPTS_SAID), "{column}");
    assert!(!column.contains(NOT_DEFINED), "{column}");
    assert!(column.contains(&format!(
        "<a href=\"/agents/{k}/loop?database=open#system-prompt\">Read the system prompt</a>"
    )));
    let page = read(&o, "?step=classin").await;
    assert_eq!(column_of(&page).matches(NOT_DEFINED).count(), 4, "{page}");
}

/// **The agent's chat holds the composer where `turn` is carried and
/// gate-con is connected** (Spec 6.3, act 2c): the far column says what it
/// holds; where the person's grants carry `turn` and gate-con is connected
/// its form posts to the agent's turn route and appends the answer to the
/// chat's log, which is empty at the page's load; otherwise it says why, in
/// the board's words, and holds no form. The shared-conversation note
/// stands only where a second person holds `turn`. The Person step reads
/// the chat.
///
/// Perturbations (measured 2026-12-15): draw the composer whatever the
/// grants and gate-con, and the chat without gate-con says no reason; swap
/// the answer into the log's place instead of appending it, and the
/// composer's tag fails; link the Person step to the agent's page, and it
/// fails; drop the field's `autocomplete="off"`, and it fails.
#[tokio::test]
async fn the_chat_holds_the_composer_where_turn_is_carried_and_gate_con_is_connected() {
    let Some((o, _)) = ringed().await else {
        return;
    };
    let page = read(&o, "").await;
    let chat = chat_of(&page);
    assert!(chat.contains(CHAT_SAID), "{chat}");
    assert!(chat.contains(TALK_NOT_CONNECTED), "no gate-con: {chat}");
    assert!(compose_of(chat).is_none(), "{chat}");
    assert!(
        page.contains("<script type=\"module\" src=\"/assets/surfaces/chat.js\"></script>"),
        "{page}"
    );

    let _gate = dial_gate(&o).await;
    let page = read(&o, "").await;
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

    // The Person step reads the chat.
    let person = read(&o, "?step=person").await;
    assert!(
        person.contains(&format!("<a href=\"{CHAT_HREF}\">The agent's chat</a>")),
        "{person}"
    );

    let s = o.rig.store().clone();
    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop", o.karl),
        None,
        &cara_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    let chat = chat_of(&page);
    assert!(chat.contains(TALK_NOT_CARRIED), "{chat}");
    assert!(compose_of(chat).is_none(), "{chat}");

    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = read(&o, "").await;
    let chat = chat_of(&page);
    assert!(chat.contains(TALK_SHARED), "two holders: the note: {chat}");
    assert!(compose_of(chat).is_some(), "{chat}");
}

/// **The chat places a turn and records no text** (Spec 6.3, act 2c): a
/// turn posted as the chat's composer posts it, through htmx, reaches
/// gate-con as a turn frame carrying the text; its answer is a fragment for
/// the chat's log drawing the agent's answer and nothing of the text; its
/// records, the first and the outcome, hold nothing of it; and the page
/// read again draws an empty log.
///
/// Perturbation (measured 2026-12-15): draw anything in the log at the
/// load, and the reload's log is not empty. That the answer carries none
/// of the text is the turn route's own, pinned by `verbs_tests` and
/// `loop_strip_tests`.
#[tokio::test]
async fn the_chat_places_a_turn_and_records_no_text() {
    let Some((o, _)) = ringed().await else {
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

    let page = read(&o, "").await;
    let chat = chat_of(&page);
    assert_eq!(log_of(chat), "", "a reload starts the chat empty: {chat}");
    assert!(!page.contains(SAID), "{page}");
}

/// **The chat's module draws the person's words as text and keeps and
/// sends nothing** (Spec 6.3, act 2c): it is served as a module at its own
/// route; it writes the words through `textContent` alone, never as markup;
/// it opens no request and touches no storage, so a reload starts the chat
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
    let Some((o, _)) = ringed().await else {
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
