//! conforms: web-a-selection-ties-claude-code-to-its-object
//! conforms: web-a-drawn-cards-empty-ends-are-its-wires
//!
//! **A selection on the Loop page ties Claude Code to its object** (Spec
//! 6.3; act J3, child 3), against the real router with the switch on and
//! the services one fake at its socket: the strip's composer carries the
//! selected object's or drawn card's name and card, which a send carries
//! as a named text; the panel's save of the drafts, its card the selection's,
//! lands the object selected on the board, where it stands unassembled with
//! its Test; a passed test brings it into the Assemble form, in the board's
//! order; each stands only for the grants a save and an ask take. No test
//! starts a service, Claude Code or a Python.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::claude::asks::TestState;
use crate::claude::client::Client;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::loop_object_surface_tests::{LEGS, PYTHON, RUN, TEST, tested, url_encoded, written};
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::loop_assembly_tests::object;
use crate::store::loop_object::{Card, Symbol};
use crate::store::loop_sketch_tests::draw;
use crate::store::{AgentId, Store};
use crate::surfaces::claude_code_pages::card_text_name;
use crate::surfaces::loop_grid::{PANEL_NOT_ON_BOARD, SAVE_DRAFT_NEEDS};
use crate::verbs_tests::{Operated, operated};

/// The rig: ada holding admin and operator on karl, bea operator alone.
async fn rigged() -> Option<Operated> {
    let o = operated(&["show"]).await?;
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some(o)
}

/// Both services at one socket: a send starts [`RUN`], which wrote the
/// pair; the pair reads as [`PYTHON`] and [`TEST`]; a test passes.
async fn serving() -> Fake {
    Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        let file = |path: &str, text: &str| {
            let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, text);
            serde_json::json!({"file": {"path": path, "size": text.len(), "bytes": encoded}})
                .to_string()
        };
        match (asked["ask"].as_str(), asked["path"].as_str()) {
            (Some("send"), _) => format!(r#"{{"sent":{{"run":"{RUN}"}}}}"#),
            (Some("lay_state"), _) => r#"{"laid":{"written":0,"removed":0}}"#.to_owned(),
            (Some("read"), Some("put_turn.py")) => file("put_turn.py", PYTHON),
            (Some("read"), Some("test_put_turn.py")) => file("test_put_turn.py", TEST),
            (Some("run"), _) => serde_json::to_string(&written(
                &[("put_turn.py", PYTHON), ("test_put_turn.py", TEST)],
                true,
            ))
            .unwrap(),
            (Some("test"), _) => {
                serde_json::to_string(&tested(TestState::Passed, 0, Some("3.13"), TEST)).unwrap()
            }
            _ => panic!("an ask the fake does not answer: {line}"),
        }
    })
    .await
}

fn switched_on(o: &Operated, fake: &Fake) -> axum::Router {
    o.rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()))
}

/// The card [`PYTHON`] answers: a process from the gate to the decoder with
/// [`LEGS`].
fn card() -> Card {
    Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: crate::surfaces::loop_object::legs_of(LEGS).unwrap(),
    }
}

/// The grid page at `query` for `session` on `app`, decoded.
async fn grid(app: &axum::Router, o: &Operated, session: &str, query: &str) -> String {
    let (status, _, page) = send_as(
        app,
        "GET",
        &format!(
            "/agents/{}/loop{}",
            o.karl,
            if query.is_empty() {
                "?board=open"
            } else {
                query
            }
        ),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The value of the field `name` in the form posting to `action`.
fn field(page: &str, action: &str, name: &str) -> String {
    let at = page
        .find(&format!("action=\"{action}\""))
        .unwrap_or_else(|| panic!("a form posting {action}: {page}"));
    let form = &page[at..at + page[at..].find("</form>").unwrap()];
    let mark = format!("name=\"{name}\" value=\"");
    let from = form
        .find(&mark)
        .unwrap_or_else(|| panic!("{name} in {form}"))
        + mark.len();
    form[from..from + form[from..].find('"').unwrap()].to_owned()
}

/// The first `ob-` identity after `mark` in a location.
fn object_in(location: &str) -> String {
    let at = location.find("object=ob-").expect("an object selected") + "object=".len();
    location[at..at + 19].to_owned()
}

/// **A selection ties the strip's send to its card**: with a drawn card
/// selected, the composer carries its name and its card's text, and a
/// send from it gives Claude Code the card first in the run's context,
/// under its name, the person's own context after it; with nothing selected the composer carries no tie, and a
/// person without the admin grant has no composer to carry one.
///
/// Perturbation: leave the card out of the composer, and the tie carries
/// no card.
#[tokio::test]
async fn a_selection_ties_the_strips_send_to_its_card() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (sketch, _, _) = draw(&s, &o.bea, &karl, 0, "put_turn", &card()).await;
    let fake = serving().await;
    let app = switched_on(&o, &fake);

    let page = grid(&app, &o, &o.ada_session, "").await;
    assert!(!page.contains("name=\"object\""), "{page}");
    let page = grid(&app, &o, &o.ada_session, &format!("?object={sketch}")).await;
    let text = card().text().unwrap();
    let turn = format!("/agents/{}/claude/turn", o.karl);
    assert_eq!(field(&page, &turn, "object"), "put_turn");
    assert_eq!(field(&page, &turn, "card"), text);
    assert!(
        page.contains(
            "<span class=\"kind\">Drawn card</span> <span class=\"mono\">put_turn</span>"
        ) && page.contains("About put_turn: its card goes with the message."),
        "{page}"
    );
    // The chip's removal is a plain link to the page with no selection;
    // Talk to the agent's tab carries no chip.
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{}/loop?board=open#strip\" aria-label=\"Remove put_turn: its card no longer goes with the message\">x</a>",
            o.karl
        )),
        "{page}"
    );
    let talk = grid(
        &app,
        &o,
        &o.ada_session,
        &format!("?strip=talk&object={sketch}"),
    )
    .await;
    assert!(
        !talk.contains("class=\"chip\"") && !talk.contains("name=\"object\""),
        "{talk}"
    );

    let body = format!(
        "message=Write+its+Python+and+test.&context=notes.md&object=put_turn&card={}",
        url_encoded(&text)
    );
    let (status, _, answer) = send_as(&app, "POST", &turn, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    // The turn rides with the selection's chip (child 5c).
    let chip: Option<String> = sqlx::query_scalar("SELECT chip FROM claude_turn")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(chip.as_deref(), Some("put_turn"));
    // The prepared state is laid before the send (Spec 6.4).
    let seen = fake.seen();
    let laid: serde_json::Value = serde_json::from_str(&seen[0]).unwrap();
    assert_eq!(laid["ask"], "lay_state");
    let asked: serde_json::Value = serde_json::from_str(&seen[1]).unwrap();
    assert_eq!(asked["ask"], "send");
    assert_eq!(
        asked["context"][0]["text"]["name"],
        card_text_name("put_turn")
    );
    assert_eq!(asked["context"][0]["text"]["text"], text.as_str());
    // The person's own context stays, after the card (the review of
    // 2026-12-04).
    assert_eq!(asked["context"][1]["file"], "notes.md");
    // Then the agent's facts (Spec 2.16).
    assert_eq!(
        asked["context"][2]["text"]["name"],
        crate::surfaces::claude_context::AGENT_TEXT
    );
    assert_eq!(asked["context"].as_array().unwrap().len(), 3);

    let page = grid(&app, &o, &o.bea_session, &format!("?object={sketch}")).await;
    assert!(!page.contains("name=\"object\""), "{page}");
}

/// **From a drawn card to an assembled loop, on the Loop page alone**: the
/// drawn card's panel saves the drafts as its object with its card, the
/// version read 0; the save lands the object selected, drawn unassembled,
/// its panel holding Test and the save of its next version; a passed test
/// brings its name into the Assemble form, whose post assembles it, and
/// the board then draws it numbered.
///
/// The save's two reads and the test name the agent, whose folder holds
/// the drafts (child 5d).
///
/// Perturbations: answer an object's save 303 to the board with nothing
/// selected, and the save does not land on its panel; let Assemble take
/// every head whether its test passed, and the untested object is not left
/// out; name no agent in the object's test, and its ask names none
/// (measured 2026-12-05).
#[tokio::test]
async fn a_drawn_card_becomes_an_assembled_object_on_the_loop_page() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (sketch, _, _) = draw(&s, &o.bea, &karl, 0, "put_turn", &card()).await;
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let objects = format!("/agents/{}/loop/objects", o.karl);

    let page = grid(&app, &o, &o.ada_session, &format!("?object={sketch}")).await;
    let mut body = String::new();
    for (name, want) in [
        ("name", "put_turn"),
        ("symbol", "process"),
        ("from", "gate"),
        ("to", "decoder"),
        ("legs", LEGS),
        ("version", "0"),
    ] {
        let value = field(&page, &objects, name);
        assert_eq!(value, want, "{name}");
        body.push_str(&format!("{name}={}&", url_encoded(&value)));
    }
    body.push_str(&format!("run={RUN}"));
    let (status, headers, answer) =
        send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let location = headers[axum::http::header::LOCATION]
        .to_str()
        .unwrap()
        .to_owned();
    let saved = object_in(&location);
    assert_eq!(
        location,
        format!("/agents/{}/loop?object={saved}#board", o.karl)
    );

    let page = grid(&app, &o, &o.ada_session, &format!("?object={saved}")).await;
    assert!(
        page.contains("aria-label=\"saved object put_turn, process, from gate to decoder, not assembled, its test not passed, selected\""),
        "{page}"
    );
    assert!(!page.contains(&sketch), "the drawn card gives way: {page}");
    let test = format!("/agents/{}/loop/objects/{saved}/test", o.karl);
    assert!(page.contains(&format!("action=\"{test}\"")), "{page}");
    assert_eq!(field(&page, &objects, "version"), "1");
    let assemble = format!("/agents/{}/loop/assemble", o.karl);
    assert!(
        page.contains(crate::surfaces::loop_grid::ASSEMBLE_NONE_PASSED)
            && !page.contains(&format!("action=\"{assemble}\"")),
        "Assemble waits for a pass: {page}"
    );

    let (status, headers, answer) = send_as(&app, "POST", &test, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(
        headers[axum::http::header::LOCATION],
        format!("/agents/{}/loop?object={saved}#board", o.karl).as_str()
    );
    let page = grid(&app, &o, &o.ada_session, "").await;
    let at = page.find(&format!("action=\"{assemble}\"")).unwrap();
    let form = &page[at..at + page[at..].find("</form>").unwrap()];
    assert!(form.contains("name=\"version\" value=\"0\""), "{form}");
    assert!(
        form.contains("<input type=\"hidden\" name=\"order\" value=\"put_turn\">"),
        "{form}"
    );

    let (status, _, answer) = send_as(
        &app,
        "POST",
        &assemble,
        Some("version=0&order=put_turn".to_owned()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let page = grid(&app, &o, &o.ada_session, "").await;
    assert!(
        page.contains("aria-label=\"object 1, put_turn, process, from gate to decoder\""),
        "{page}"
    ); // **The drafts' save and the object's test read the agent's folder**
    // (act of 2026-12-05, child 5d): every read and test names karl.
    let asked: Vec<serde_json::Value> = fake
        .seen()
        .iter()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|ask: &serde_json::Value| ask["ask"] == "read" || ask["ask"] == "test")
        .collect();
    assert_eq!(asked.len(), 3, "{asked:?}");
    for ask in &asked {
        assert_eq!(ask["agent"], o.karl.as_str(), "{ask}");
    }
}

/// **Test, the drafts' save and Assemble stand by grant**: with the switch
/// off, Assemble stands for an operator and neither Test nor the save; with
/// it on, a person holding operator without the admin grant is told why no
/// save stands; an observer is offered none of the three. An assembled
/// object with a later version saved shows that version, and its Test and
/// save are the later version's; Assemble leaves out a name whose latest
/// version has not passed, and with no name left it waits, disabled with
/// its reason.
///
/// Perturbations: offer the save whatever the admin grant, and the operator
/// without it is offered a save its asks would refuse; carry the panel's
/// own version rather than the latest's, and the save is stale; run Test on
/// the panel's version, and the later version is never tested from it.
#[tokio::test]
async fn the_drafts_save_test_and_assemble_stand_by_grant() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let first = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    assembled(&s, &o, "put_turn").await;
    let later = later_version(&s, &o, &karl, &first).await;
    let fake = serving().await;
    let on = switched_on(&o, &fake);
    let selected = format!("?object={}", first.object_id);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let assemble = format!("action=\"/agents/{}/loop/assemble\"", o.karl);

    let page = grid(&on, &o, &o.ada_session, &selected).await;
    assert!(
        page.contains("Version 2, saved since the loop was assembled, is its latest"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "action=\"/agents/{}/loop/objects/{later}/test\"",
            o.karl
        )),
        "the latest version's test: {page}"
    );
    assert_eq!(field(&page, &objects, "version"), "2");
    let waits = format!(
        "disabled aria-describedby=\"assemble-why\">Assemble</button><span class=\"why\" id=\"assemble-why\">{}</span>",
        crate::surfaces::loop_grid::ASSEMBLE_NONE_PASSED
    );
    assert!(page.contains(&waits), "{page}");

    let page = grid(&on, &o, &o.bea_session, &selected).await;
    assert!(page.contains(SAVE_DRAFT_NEEDS), "{page}");
    assert!(!page.contains(&format!("action=\"{objects}\"")), "{page}");
    assert!(!page.contains("/test\""), "{page}");
    assert!(page.contains(&waits), "{page}");

    let page = grid(&o.rig.app, &o, &o.ada_session, &selected).await;
    assert!(!page.contains(&format!("action=\"{objects}\"")), "{page}");
    assert!(!page.contains("/test\""), "{page}");
    assert!(!page.contains(SAVE_DRAFT_NEEDS), "{page}");
    assert!(page.contains(&waits), "{page}");

    let (cara, cara_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cara").await;
    let granted = host::grant_add(&s, &cara, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = grid(&on, &o, &cara_session, &selected).await;
    assert!(!page.contains(&format!("action=\"{objects}\"")), "{page}");
    assert!(!page.contains("/test\""), "{page}");
    assert!(!page.contains(&assemble), "{page}");
    assert!(
        page.contains(crate::surfaces::loop_grid::ASSEMBLE_NOT_OPERATOR),
        "{page}"
    );
}

/// **A later version selected reads as itself** (the review of
/// 2026-12-04): a save or a passed test of a later version of an assembled
/// object selects that version, and the page shows its own panel, Test and
/// template, the board marking its name's row, which stays the assembly's
/// version in calling order.
///
/// Perturbation: find the selection among the board's rows alone, and the
/// later version's page says no object on the board has its identity.
#[tokio::test]
async fn a_later_version_selected_reads_as_itself() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let first = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    assembled(&s, &o, "put_turn").await;
    let later = later_version(&s, &o, &karl, &first).await;
    let fake = serving().await;
    let on = switched_on(&o, &fake);
    let objects = format!("/agents/{}/loop/objects", o.karl);

    let page = grid(&on, &o, &o.ada_session, &format!("?object={later}")).await;
    assert!(!page.contains(PANEL_NOT_ON_BOARD), "{page}");
    assert!(
        page.contains("put_turn's legs leave"),
        "its own template: {page}"
    );
    assert!(
        page.contains(&format!(
            "action=\"/agents/{}/loop/objects/{later}/test\"",
            o.karl
        )),
        "its own Test: {page}"
    );
    assert_eq!(field(&page, &objects, "version"), "2");
    assert!(
        !page.contains("saved since the loop was assembled"),
        "it is the latest: {page}"
    );
    assert!(
        page.contains("aria-label=\"object 1, put_turn, process, from gate to decoder, selected\""),
        "the board marks its name's row, the assembly's: {page}"
    );
    assert!(
        page.contains(&format!("&object={}#board", first.object_id)),
        "the row stays the assembly's version: {page}"
    );
}

/// **Assemble leaves a version 1 card out of its order** (the review of
/// 2026-12-04): a name whose latest card was written for version 1 of the
/// loop contract is not in the order, passed or not, since Assemble refuses
/// it. Its panel says why
/// (`a_version_1_object_on_the_board_carries_the_mark_in_its_panel`);
/// Build holds the button alone (Todd's walk of 2026-12-04).
///
/// Perturbation: take a passed head whatever its card's version, and the
/// version 1 card stands in the order Assemble refuses.
#[tokio::test]
async fn assemble_leaves_a_version_1_card_out_of_its_order() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    crate::store::loop_assembly_tests::object_for_version_1(&s, &o.bea, &karl, "old_turn").await;
    let page = grid(&o.rig.app, &o, &o.bea_session, "").await;
    let assemble = format!("action=\"/agents/{}/loop/assemble\"", o.karl);
    let at = page.find(&assemble).expect("the Assemble form");
    let form = &page[at..at + page[at..].find("</form>").unwrap()];
    assert!(
        form.contains("<input type=\"hidden\" name=\"order\" value=\"put_turn\">"),
        "{form}"
    );
    assert!(!form.contains("old_turn"), "{form}");
}

/// **A selection keeps the strip's tab** (the review of 2026-12-04): on
/// Talk to the agent's tab, each link selecting an object or a drawn card,
/// on the board and in the table, carries `strip=talk`, so the page it
/// names shows the same tab; on Claude Code's tab, none does.
///
/// Perturbation: build the links from the page's address alone, and the
/// Talk tab's links name Claude Code's.
#[tokio::test]
async fn a_selection_keeps_the_strips_tab() {
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let (sketch, _, _) = draw(
        &s,
        &o.bea,
        &karl,
        0,
        "keep_note",
        &crate::store::loop_sketch_tests::card("none"),
    )
    .await;
    // The strip's tab is a board member of its own (act 2b).
    let page_href = format!("/agents/{}/loop", o.karl);
    let talk = grid(&o.rig.app, &o, &o.ada_session, "?strip=talk").await;
    let plain = grid(&o.rig.app, &o, &o.ada_session, "").await;
    for id in [&put.object_id, &sketch] {
        let kept = format!("href=\"{page_href}?strip=talk&object={id}#board\"");
        assert_eq!(
            talk.matches(&kept).count(),
            2,
            "the board's and the table's: {talk}"
        );
        let bare = format!("href=\"{page_href}?board=open&object={id}#board\"");
        assert!(!talk.contains(&bare), "{bare}: {talk}");
        assert_eq!(plain.matches(&bare).count(), 2, "{plain}");
    }
    assert!(!plain.contains("strip=talk&object="), "{plain}");
}

/// The loop assembled from `order` as the panes' form would.
async fn assembled(s: &Store, o: &Operated, order: &str) {
    let karl: AgentId = o.karl.parse().unwrap();
    let read = s.loop_head(&karl).await.unwrap().map_or(0, |h| h.version);
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/assemble", o.karl),
        Some(format!("version={read}&order={order}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// A second version of `first`, untested: its `ob-` identity.
async fn later_version(
    s: &Store,
    o: &Operated,
    karl: &AgentId,
    first: &crate::store::loop_object::LoopObject,
) -> String {
    let python = format!("{}# again\n", first.python);
    let new = crate::store::loop_object::NewObject {
        name: &first.name,
        card: &first.card,
        python: &python,
        test: &first.test,
        prompt_sha256: None,
    };
    let (object_id, _, saved) =
        crate::store::loop_object_tests::save(s, &o.bea, karl, 1, &new).await;
    assert_eq!(saved, crate::store::loop_text::Saved::Done { version: 2 });
    object_id
}

/// **A drawn card not yet complete as an object's offers no drafts' save**
/// (CodeRabbit on #370): a step saved on its name and symbol alone, with
/// no ends and no legs, shows ada, who may save drafts, why it cannot take
/// one yet and no save form; a complete card selected offers the form.
///
/// Perturbation: offer the save for any drawn card, and the bare step's
/// panel holds a form its save would refuse.
#[tokio::test]
async fn a_bare_step_offers_no_drafts_save() {
    use crate::surfaces::loop_grid::SAVE_DRAFT_CARD_INCOMPLETE;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let bare = Card {
        symbol: Symbol::Decision,
        from: String::new(),
        to: String::new(),
        legs: Vec::new(),
    };
    let (step, _, _) = draw(&s, &o.bea, &karl, 0, "check_room", &bare).await;
    let (whole, _, _) = draw(&s, &o.bea, &karl, 0, "put_turn", &card()).await;
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let objects = format!("action=\"/agents/{}/loop/objects\"", o.karl);

    let page = grid(&app, &o, &o.ada_session, &format!("?object={step}")).await;
    assert!(page.contains(SAVE_DRAFT_CARD_INCOMPLETE), "{page}");
    assert!(!page.contains(&objects), "{page}");
    let page = grid(&app, &o, &o.ada_session, &format!("?object={whole}")).await;
    assert!(page.contains(&objects), "{page}");
    assert!(!page.contains(SAVE_DRAFT_CARD_INCOMPLETE), "{page}");
}

/// **A step placed by the name box takes its draft by its wires**
/// (CodeRabbit on #384, round 3; Spec 6.3): a step placed with no ends,
/// then its asks drawn in its next version, offers no drafts' save and says
/// it lacks its start and its end, and a save posted anyway is refused with
/// both, before any read; a flow wire from turn in into it gives its start,
/// and its panel then says it lacks its end alone; a flow wire out of it to
/// turn ends gives its end, and its panel offers the save, its form still
/// carrying the card's own empty ends, which the save reads from the wires
/// standing: the object lands with its ends from turn in to turn ends.
/// A bare card, no ends and no leg, posted anyway is refused 422 with its
/// start, its end and a leg together (round 4). After the save, the step's
/// own latest drawn card, read where a name an object bears is kept, still
/// writes no ends.
///
/// Perturbations: offer the save by the card's own ends, as before, and
/// the wired step's panel holds no form; take no end from the wires at the
/// save, and the save the panel offers is refused; check a draft's leg at
/// the form, as round 3 did, and the bare card answers 400 on its leg
/// alone; write the filled ends onto a new version of the step's card at
/// the save, and the step's card holds ends.
#[tokio::test]
async fn a_placed_step_takes_its_draft_by_its_wires() {
    use crate::admin_tests::form;
    use crate::store::loop_object::{LACKS_END, LACKS_LEG, LACKS_START};
    use crate::surfaces::loop_grid::SAVE_DRAFT_CARD_INCOMPLETE;
    use crate::surfaces::loop_object::DRAFT_LACKS;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let sketches = format!("/agents/{}/loop/sketches", o.karl);
    let wires = format!("/agents/{}/loop/wires", o.karl);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let action = format!("action=\"{objects}\"");
    let mut sketch = String::new();
    for (legs, version, x, y) in [("", "0", "300", "120"), (LEGS, "1", "", "")] {
        let body = form(&[
            ("name", "put_turn"),
            ("symbol", "process"),
            ("from", ""),
            ("to", ""),
            ("legs", legs),
            ("version", version),
            ("x", x),
            ("y", y),
        ]);
        let (status, headers, said) =
            send_as(&app, "POST", &sketches, Some(body), &o.ada_session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
        let location = headers[axum::http::header::LOCATION].to_str().unwrap();
        let at = location.find("object=dr-").expect("a drawn card") + "object=".len();
        sketch = location[at..at + 19].to_owned();
    }
    let draft = |from: &str, to: &str| {
        form(&[
            ("name", "put_turn"),
            ("symbol", "process"),
            ("from", from),
            ("to", to),
            ("legs", LEGS),
            ("version", "0"),
            ("run", ""),
        ])
    };

    let page = grid(&app, &o, &o.ada_session, &format!("?object={sketch}")).await;
    assert!(page.contains(SAVE_DRAFT_CARD_INCOMPLETE), "{page}");
    assert!(
        page.contains(LACKS_START) && page.contains(LACKS_END),
        "{page}"
    );
    assert!(!page.contains(&action), "{page}");
    // **A bare card says all it lacks together** (CodeRabbit on #384, round
    // 4; Spec 6.3): no ends and no leg is of the form's shape, and the save
    // answers 422 with its start, its end and a leg, never 400 on the leg
    // alone.
    let bare = form(&[
        ("name", "put_turn"),
        ("symbol", "process"),
        ("from", ""),
        ("to", ""),
        ("legs", ""),
        ("version", "0"),
        ("run", ""),
    ]);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(bare), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.starts_with(DRAFT_LACKS), "{said}");
    for lack in [LACKS_START, LACKS_END, LACKS_LEG] {
        assert!(said.contains(lack), "{lack}: {said}");
    }
    let (status, _, said) =
        send_as(&app, "POST", &objects, Some(draft("", "")), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.starts_with(DRAFT_LACKS), "{said}");
    assert!(
        said.contains(LACKS_START) && said.contains(LACKS_END),
        "{said}"
    );

    for (from, to, lacks) in [
        ("turn-in", "put_turn", Some(LACKS_END)),
        ("put_turn", "turn-ends", None),
    ] {
        let body = form(&[("from", from), ("to", to), ("label", "")]);
        let (status, _, said) = send_as(&app, "POST", &wires, Some(body), &o.ada_session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
        let page = grid(&app, &o, &o.ada_session, &format!("?object={sketch}")).await;
        assert!(!page.contains(LACKS_START), "{page}");
        match lacks {
            Some(lack) => {
                assert!(page.contains(lack), "{page}");
                assert!(!page.contains(&action), "{page}");
            }
            None => {
                assert!(!page.contains(SAVE_DRAFT_CARD_INCOMPLETE), "{page}");
                assert!(page.contains(&action), "{page}");
                assert_eq!(field(&page, &objects, "from"), "");
                assert_eq!(field(&page, &objects, "to"), "");
            }
        }
    }
    let (status, headers, said) =
        send_as(&app, "POST", &objects, Some(draft("", "")), &o.ada_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let saved = object_in(headers[axum::http::header::LOCATION].to_str().unwrap());
    let heads = s.object_heads(&karl).await.unwrap();
    let put = heads
        .iter()
        .find(|h| h.object_id == saved)
        .expect("the object");
    assert_eq!(
        (put.card.from.as_str(), put.card.to.as_str()),
        ("turn-in", "turn-ends")
    );
    // **The step's own card keeps its ends empty** (CodeRabbit on #384,
    // round 4): read through `drawn_steps`, which keeps a name an object
    // bears, where `sketch_heads` leaves it out and so checks nothing.
    let drawn = s.drawn_steps(&karl).await.unwrap();
    let step: Vec<_> = drawn.iter().filter(|k| k.name == "put_turn").collect();
    assert_eq!(step.len(), 1, "the step put_turn is drawn once: {drawn:?}");
    assert_eq!(step[0].sketch_id, sketch, "its latest drawn card");
    assert!(
        step[0].card.no_ends(),
        "the step's card keeps its ends empty: {:?}",
        step[0].card
    );
}

/// **A card whose wires would take an end from a step named for a fixed
/// piece is refused** (CodeRabbit on #384, round 5; Spec 6.3): a step
/// named `gate`, kept from before the rule that refuses the name, wired to
/// `put_turn`, would give `put_turn`'s card the start `gate`, which the
/// board draws to the fixed gate and not the step. `put_turn`'s panel
/// offers no save and says why, a save posted anyway answers 422 with the
/// same sentence and writes nothing, and the step `gate` itself offers no
/// save and says its name's sentence.
///
/// Perturbation: take every end the wires give, as round 4 did, and the
/// panel offers the save (measured 2026-12-08).
#[tokio::test]
async fn a_card_wired_from_a_step_named_for_a_fixed_piece_is_refused() {
    use crate::admin_tests::form;
    use crate::store::loop_object::{fixed_piece_name, wired_end_fixed};
    use crate::surfaces::loop_grid::SAVE_DRAFT_REFUSED;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let sketches = format!("/agents/{}/loop/sketches", o.karl);
    let wires = format!("/agents/{}/loop/wires", o.karl);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let action = format!("action=\"{objects}\"");
    let mut sketch = String::new();
    for (legs, version, x, y) in [("", "0", "300", "120"), (LEGS, "1", "", "")] {
        let body = form(&[
            ("name", "put_turn"),
            ("symbol", "process"),
            ("from", ""),
            ("to", ""),
            ("legs", legs),
            ("version", version),
            ("x", x),
            ("y", y),
        ]);
        let (status, headers, said) =
            send_as(&app, "POST", &sketches, Some(body), &o.ada_session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
        let location = headers[axum::http::header::LOCATION].to_str().unwrap();
        let at = location.find("object=dr-").expect("a drawn card") + "object=".len();
        sketch = location[at..at + 19].to_owned();
    }
    // **The step `gate`, kept from before the rule**: a row as the save
    // wrote one then, its card complete.
    let gate: String = sqlx::query_scalar(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         SELECT weaver_key('dr'), agent_id, 'gate', 1, card, card_sha256, saved_by \
         FROM loop_sketch WHERE agent_id = $1 AND name = 'put_turn' AND version = 2 \
         RETURNING sketch_id",
    )
    .bind(karl.as_str())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    for (from, to) in [("gate", "put_turn"), ("put_turn", "turn-ends")] {
        let body = form(&[("from", from), ("to", to), ("label", "")]);
        let (status, _, said) = send_as(&app, "POST", &wires, Some(body), &o.ada_session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{from} to {to}: {said}");
    }
    let refused = wired_end_fixed("start", "gate");
    let page = grid(&app, &o, &o.ada_session, &format!("?object={sketch}")).await;
    assert!(!page.contains(&action), "{page}");
    assert!(page.contains(SAVE_DRAFT_REFUSED), "{page}");
    assert!(page.contains(&refused), "{page}");
    let draft = form(&[
        ("name", "put_turn"),
        ("symbol", "process"),
        ("from", ""),
        ("to", ""),
        ("legs", LEGS),
        ("version", "0"),
        ("run", ""),
    ]);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(draft), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.contains(&refused), "{said}");
    assert!(
        s.object_heads(&karl).await.unwrap().is_empty(),
        "nothing saved"
    );
    let page = grid(&app, &o, &o.ada_session, &format!("?object={gate}")).await;
    assert!(!page.contains(&action), "{page}");
    assert!(page.contains(&fixed_piece_name("gate")), "{page}");
}

/// **A card too long once its wires fill it is refused as input**
/// (CodeRabbit on #384, round 4; Spec 6.3): a step whose card is within
/// the card's bound with its ends empty, wired from and to two steps of
/// 64-byte names, is past the bound once filled. Its panel offers no save
/// and says the bound, and a save posted anyway answers 422 with the
/// bound's sentence and writes nothing, never a fault.
///
/// Perturbation: take the filled card at the save without checking it
/// whole, as round 3 did, and the save answers 500.
#[tokio::test]
async fn a_card_too_long_once_its_wires_fill_it_is_refused_as_input() {
    use crate::admin_tests::form;
    use crate::store::loop_object::CARD_MOST;
    use crate::surfaces::loop_grid::SAVE_DRAFT_REFUSED;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let wires = format!("/agents/{}/loop/wires", o.karl);
    let objects = format!("/agents/{}/loop/objects", o.karl);
    let action = format!("action=\"{objects}\"");
    let field = "a".repeat(251);
    let leg = |ask: &str| format!("{field} | {field} | {field} | {ask} | {field}");
    let mut legs: Vec<String> = vec![leg("fullness"), leg("end")];
    legs.extend(std::iter::repeat_n(leg("decode"), 14));
    let legs = legs.join("\n");
    let big = Card {
        symbol: Symbol::Decision,
        from: String::new(),
        to: String::new(),
        legs: crate::surfaces::loop_object::legs_of(&legs).unwrap(),
    };
    let (sketch, _, _) = draw(&s, &o.bea, &karl, 0, "put_turn", &big).await;
    let (a, b) = (
        format!("a{}", "1".repeat(63)),
        format!("b{}", "2".repeat(63)),
    );
    let bare = Card {
        symbol: Symbol::Process,
        from: String::new(),
        to: String::new(),
        legs: Vec::new(),
    };
    for name in [&a, &b] {
        draw(&s, &o.bea, &karl, 0, name, &bare).await;
    }
    for (from, to) in [(a.as_str(), "put_turn"), ("put_turn", b.as_str())] {
        let body = form(&[("from", from), ("to", to), ("label", "")]);
        let (status, _, said) = send_as(&app, "POST", &wires, Some(body), &o.ada_session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    }
    let filled = Card {
        from: a.clone(),
        to: b.clone(),
        ..big.clone()
    };
    assert!(
        big.check_step().is_ok(),
        "within the bound with its ends empty"
    );
    assert!(filled.check().is_err(), "past the bound once filled");
    let bound = format!("The card is longer than {CARD_MOST} bytes.");

    let page = grid(&app, &o, &o.ada_session, &format!("?object={sketch}")).await;
    assert!(!page.contains(&action), "{page}");
    assert!(page.contains(SAVE_DRAFT_REFUSED), "{page}");
    assert!(page.contains(&bound), "{page}");

    let body = form(&[
        ("name", "put_turn"),
        ("symbol", "decision"),
        ("from", ""),
        ("to", ""),
        ("legs", &legs),
        ("version", "0"),
        ("run", ""),
    ]);
    let (status, _, said) = send_as(&app, "POST", &objects, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{said}");
    assert!(said.starts_with(&bound), "{said}");
    assert!(
        s.object_heads(&karl).await.unwrap().is_empty(),
        "nothing saved"
    );
}

/// **A step or object kept under a fixed piece's name offers no save**
/// (CodeRabbit on #384, round 4): a drawn card named `state` and an object
/// named `tee`, each stored before the rule that refuses those names and
/// each complete, offer no drafts' save, which the route would refuse 400,
/// and each panel says the name's sentence.
///
/// Perturbation: offer the save by the card alone, as round 3 did, and
/// each panel holds the form.
#[tokio::test]
async fn a_step_kept_under_a_fixed_pieces_name_offers_no_save() {
    use crate::store::loop_object::fixed_piece_name;
    use crate::surfaces::loop_grid::SAVE_DRAFT_REFUSED;
    let Some(o) = rigged().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card()).await;
    object(&s, &o.bea, &karl, "check_room", "decode", true).await;
    let fake = serving().await;
    let app = switched_on(&o, &fake);
    let action = format!("action=\"/agents/{}/loop/objects\"", o.karl);
    let state: String = sqlx::query_scalar(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         SELECT weaver_key('dr'), agent_id, 'state', 1, card, card_sha256, saved_by \
         FROM loop_sketch WHERE agent_id = $1 AND name = 'put_turn' RETURNING sketch_id",
    )
    .bind(karl.as_str())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    let tee: String = sqlx::query_scalar(
        "INSERT INTO loop_object (object_id, agent_id, name, version, card, card_sha256, \
         python, python_sha256, test, test_sha256, prompt_sha256, sha256, saved_by) \
         SELECT weaver_key('ob'), agent_id, 'tee', 1, card, card_sha256, python, python_sha256, \
         test, test_sha256, prompt_sha256, sha256, saved_by \
         FROM loop_object WHERE agent_id = $1 AND name = 'check_room' RETURNING object_id",
    )
    .bind(karl.as_str())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    // The two kept rows are complete cards: only their names hold the save.
    for (id, name) in [(&state, "state"), (&tee, "tee")] {
        let page = grid(&app, &o, &o.ada_session, &format!("?object={id}")).await;
        assert!(!page.contains(&action), "{name}: {page}");
        assert!(page.contains(SAVE_DRAFT_REFUSED), "{name}: {page}");
        assert!(page.contains(&fixed_piece_name(name)), "{name}: {page}");
    }
}
