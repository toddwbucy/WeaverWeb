//! conforms: web-the-console-stands-on-the-loop-page-and-the-prepare-page-as-one-conversation
//!
//! **The Claude Code panel on the Prepare state page** (Spec 6.3, 6.4,
//! 2.16; the Prepare console, child 2, 2026-12-11): the agent's one
//! conversation drawn on both pages, each turn recording the page it was
//! asked from (migration `0070`), its facts naming that page and, on the
//! Prepare state page, the entry selected there; each box saying both
//! outcomes with the page that draws each; and on the Prepare state page an
//! ended turn's re-read saying, out of band, to read the entries again.
//! weaver-claude is a fake at its socket.

use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::claude_column_tests::{post_turn, rigged, turn_of};
use crate::claude_conversation_tests::{Turns, ended};
use crate::page_words::decoded;
use crate::store::AgentId;
use crate::surfaces::claude_code::NOT_AN_ENTRY;
use crate::surfaces::claude_conversation::{ENTRIES_NOTE, NO_TURN_YET, NOT_A_PAGE, READ_ONLY};

/// Every text a send's context carries, the last send's, joined.
fn facts_of(seen: &[String]) -> String {
    fn texts(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(items) => items.iter().for_each(|v| texts(v, out)),
            serde_json::Value::Object(map) => map.values().for_each(|v| texts(v, out)),
            _ => {}
        }
    }
    let line = seen
        .iter()
        .rev()
        .find(|line| line.contains("\"ask\":\"send\""))
        .expect("a send");
    let ask: serde_json::Value = serde_json::from_str(line).unwrap();
    let mut out = Vec::new();
    texts(&ask["context"], &mut out);
    out.join("\n")
}

/// How many sends weaver-claude was given.
fn sends(seen: &[String]) -> usize {
    seen.iter()
        .filter(|line| line.contains("\"ask\":\"send\""))
        .count()
}

/// A page read, its entities decoded.
async fn read(app: &axum::Router, uri: &str, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(app, "GET", uri, None, session).await;
    (status, decoded(&page))
}

/// The page each stored turn was asked from, oldest first.
async fn pages(s: &crate::store::Store) -> Vec<Option<String>> {
    sqlx::query_scalar("SELECT page FROM claude_turn ORDER BY sequence")
        .fetch_all(&s.pool)
        .await
        .unwrap()
}

/// **The panel stands on the Prepare state page and draws the one
/// conversation** (Spec 6.3, 6.4): the page carries the panel beside its
/// panes with its gap, its label "edits the loop and the state", and a
/// composer posting `prepare`, linking the columns' stylesheet and script;
/// a turn posted there records `prepare`, its box re-reads itself for that
/// page and says where it was asked, and its facts name the page. The Loop
/// page draws the same turn, saying it was asked from the Prepare state
/// page, and a send from a form naming no page is the Loop page's. A page
/// the console does not stand on is refused before any send. A person
/// holding no admin grant reads the panel and is offered no composer.
///
/// Perturbation (measured 2026-12-11): record every turn as the Loop
/// page's, and the turn posted from Prepare reads `loop`.
#[tokio::test]
async fn the_panel_on_prepare_draws_the_one_conversation_and_records_its_page() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let s = o.rig.store().clone();
    let prepare = format!("/agents/{}/loop?database=open", o.karl);
    let (status, page) = read(&app, &prepare, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for part in [
        "<link rel=\"stylesheet\" href=\"/loop/columns.css\">",
        "<div class=\"prepare-grid\">",
        "<div class=\"loop-gap\" data-column=\"prepare-claude\"",
        "<section class=\"prepare-claude\" id=\"claude\" aria-label=\"Claude Code\">",
        "<h2>Claude Code</h2><span class=\"pill\">edits the loop and the state</span>",
        "<input type=\"hidden\" name=\"page\" value=\"prepare\">",
        "<div id=\"entries-note\"></div>",
        "<script type=\"module\" src=\"/assets/surfaces/columns.js\"></script>",
        NO_TURN_YET,
    ] {
        assert!(page.contains(part), "{part}: {page}");
    }
    assert_eq!(sends(&claude.seen()), 0, "a page's load asks nothing");

    // **A page the console does not stand on** is refused before any send.
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Draft it."), ("page", "record")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "drawn in place: {answer}");
    assert!(decoded(&answer).contains(NOT_A_PAGE), "{answer}");
    assert_eq!(sends(&claude.seen()), 0);

    // The run held past its first event, so the answer draws it running
    // and carries its re-read's address (CodeRabbit on #431).
    *turns.hold.lock().unwrap() = true;
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Name the entries."), ("page", "prepare")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let answer = decoded(&answer);
    let turn = turn_of(&answer);
    assert!(
        answer.contains(&format!("/claude/turns/{turn}?page=prepare\"")),
        "{answer}"
    );
    assert!(
        answer.contains("asked from the Prepare state page"),
        "{answer}"
    );
    let facts = facts_of(&claude.seen());
    assert!(
        facts.contains("Asked from: the Prepare state page."),
        "{facts}"
    );
    assert!(
        facts.contains("Selected on the Prepare state page: nothing."),
        "{facts}"
    );
    assert!(!facts.contains("Selected on the Loop page"), "{facts}");
    *turns.hold.lock().unwrap() = false;
    ended(&s, 1).await;
    assert_eq!(pages(&s).await, vec![Some("prepare".to_owned())]);

    // **The Loop page draws the same turn**, its composer posting `loop`.
    let (status, page) = read(
        &app,
        &format!("/agents/{}/loop?board=open", o.karl),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(&format!("id=\"turn-{turn}\"")), "{page}");
    assert!(page.contains("asked from the Prepare state page"), "{page}");
    assert!(
        page.contains("<input type=\"hidden\" name=\"page\" value=\"loop\">"),
        "{page}"
    );
    assert!(
        page.contains("Claude Code <span class=\"pill\">edits the loop and the state</span>"),
        "{page}"
    );

    // **A form naming no page is the Loop page's**, as every form before
    // the page was carried.
    let (status, answer) =
        post_turn(&app, &o.karl, &[("message", "Draw it.")], &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        decoded(&answer).contains("asked from the Loop page or the agent's Claude Code page"),
        "{answer}"
    );
    let facts = facts_of(&claude.seen());
    assert!(
        facts.contains("Asked from: the Loop page or the agent's Claude Code page."),
        "{facts}"
    );
    assert!(
        facts.contains("Selected on the Loop page: nothing."),
        "{facts}"
    );
    ended(&s, 2).await;
    assert_eq!(
        pages(&s).await,
        vec![Some("prepare".to_owned()), Some("loop".to_owned())]
    );

    // **bea, holding no admin grant**, reads the conversation and writes
    // nothing.
    let (status, page) = read(&app, &prepare, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains(&format!("id=\"turn-{turn}\"")), "{page}");
    assert!(page.contains(READ_ONLY), "{page}");
    assert!(!page.contains("name=\"page\" value=\"prepare\""), "{page}");
}

/// **An entry selected on the Prepare state page ties the send** (Spec
/// 6.4): where the panel writes, each entry's box links the page with it
/// selected; the page so drawn carries the entry's chip and its identity in
/// the composer; the send's facts name the entry by its key, and the turn's
/// chip is the key. An entry tie from the Loop page, beside an object, or
/// naming no live entry of the agent is refused before any send.
///
/// Perturbation (measured 2026-12-11): name no page in the facts, and the
/// send carries no "Asked from" line.
#[tokio::test]
async fn an_entry_selected_on_prepare_ties_the_send_and_names_it_in_the_facts() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (status, _, said) = crate::admin_tests::send_as(
        &app,
        "POST",
        &format!("/agents/{}/prepare/entries", o.karl),
        Some("key=greeting&sentence=The+first+line+said.&shape=text".to_owned()),
        &o.ada_session,
    )
    .await;
    assert!(status.is_success(), "{status}: {said}");
    let karl: AgentId = o.karl.parse().unwrap();
    let entry = s.state_entries(&karl).await.unwrap()[0].entry_id.clone();
    let prepare = format!("/agents/{}/loop?database=open", o.karl);

    let (_, page) = read(&app, &prepare, &o.ada_session).await;
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{}/loop?database=open&entry={entry}#claude\">Ask Claude Code about greeting</a>",
            o.karl
        )),
        "{page}"
    );
    let (_, page) = read(&app, &format!("{prepare}&entry={entry}"), &o.ada_session).await;
    assert!(
        page.contains("<span class=\"kind\">Entry</span> <span class=\"mono\">greeting</span>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<input type=\"hidden\" name=\"entry\" value=\"{entry}\">"
        )),
        "{page}"
    );
    // **bea, holding no admin grant**, is offered no link.
    let (_, page) = read(&app, &prepare, &o.bea_session).await;
    assert!(!page.contains("Ask Claude Code about"), "{page}");

    // **The refusals**, each before any send.
    for (fields, why) in [
        (
            vec![
                ("message", "m"),
                ("page", "loop"),
                ("entry", entry.as_str()),
            ],
            NOT_A_PAGE,
        ),
        (
            vec![
                ("message", "m"),
                ("page", "prepare"),
                ("entry", entry.as_str()),
                ("part", "gate"),
            ],
            NOT_A_PAGE,
        ),
        (
            vec![
                ("message", "m"),
                ("page", "prepare"),
                ("entry", "se-0000000000000000"),
            ],
            NOT_AN_ENTRY,
        ),
    ] {
        let (_, answer) = post_turn(&app, &o.karl, &fields, &o.ada_session).await;
        assert!(decoded(&answer).contains(why), "{fields:?}: {answer}");
    }
    assert_eq!(sends(&claude.seen()), 0);

    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[
            ("message", "Write its first value."),
            ("page", "prepare"),
            ("entry", &entry),
        ],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        decoded(&answer)
            .contains("<span class=\"kind\">about</span> <span class=\"mono\">greeting</span>"),
        "{answer}"
    );
    let facts = facts_of(&claude.seen());
    assert!(
        facts.contains("Asked from: the Prepare state page."),
        "{facts}"
    );
    assert!(
        facts.contains(
            "Selected on the Prepare state page: the entry \"greeting\", among the prepared state below."
        ),
        "{facts}"
    );
    ended(&s, 1).await;
    // **The page and the entry open the note** (CodeRabbit on #431), so
    // in the least room a note is carried in they stand and the facts
    // after them are cut.
    use crate::claude::asks::Context;
    use crate::surfaces::claude_context::{AGENT_FLOOR, AGENT_TEXT, Asked, agent_context};
    let least = agent_context(
        &s,
        &karl,
        None,
        None,
        Asked {
            page: crate::store::claude_conversation::TurnPage::Prepare,
            entry: Some("greeting"),
        },
        AGENT_TEXT.len() + AGENT_FLOOR,
    )
    .await
    .unwrap();
    let Some(Context::Text { text, .. }) = least else {
        panic!("a note in the least room: {least:?}");
    };
    assert!(
        text.starts_with(
            "Asked from: the Prepare state page.\nSelected on the Prepare state page: the entry \"greeting\", among the prepared state below.\n"
        ),
        "{text}"
    );
    assert!(text.contains("(The note is cut here, for room.)"), "{text}");
    let chip: Option<String> = sqlx::query_scalar("SELECT chip FROM claude_turn")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(chip.as_deref(), Some("greeting"));
}

/// **A turn's box says both outcomes, each with its page, and on the
/// Prepare state page its end says to read the entries again** (Spec 6.3,
/// 6.4; the operator's answer of 2026-12-11): an ended turn whose diagram
/// was refused and whose state file landed draws both lines, linking the
/// Loop page and the Prepare state page, on either page; its re-read for
/// the Prepare state page carries the entries pane's note out of band, and
/// its re-read for the Loop page carries none. A re-read naming another
/// page is refused.
///
/// Perturbation (measured 2026-12-11): carry the note whatever the page,
/// and the Loop page's re-read carries it.
#[tokio::test]
async fn a_turns_box_says_both_outcomes_and_prepare_reads_its_entries_note() {
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = rigged(&turns).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (status, answer) = post_turn(
        &app,
        &o.karl,
        &[("message", "Prepare it."), ("page", "prepare")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let turn = turn_of(&decoded(&answer));
    ended(&s, 1).await;
    let box_of = |page: &str| format!("/agents/{}/claude/turns/{turn}?page={page}", o.karl);
    let (_, plain) = read(&app, &box_of("prepare"), &o.ada_session).await;
    assert!(!plain.contains("entries-note"), "no state file: {plain}");

    for (insert, outcome, said) in [
        (
            "INSERT INTO state_proposal_said (turn_id, agent_id, outcome, said) VALUES ($1, $2, $3, $4)",
            "landed",
            "greeting landed as its draft 1.",
        ),
        (
            "INSERT INTO loop_proposal_said (turn_id, agent_id, outcome, said) VALUES ($1, $2, $3, $4)",
            "refused",
            "a wire's label is not a way out.",
        ),
    ] {
        sqlx::query(insert)
            .bind(&turn)
            .bind(&o.karl)
            .bind(outcome)
            .bind(said)
            .execute(&s.pool)
            .await
            .unwrap();
    }
    let prepare_href = format!("/agents/{}/loop?database=open", o.karl);
    let loop_href = format!("/agents/{}/loop?board=open", o.karl);
    let (status, on_prepare) = read(&app, &box_of("prepare"), &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{on_prepare}");
    let (_, on_loop) = read(&app, &box_of("loop"), &o.ada_session).await;
    for drawn in [&on_prepare, &on_loop] {
        assert!(
            drawn.contains(&format!(
                "<span class=\"status ok\">state proposed</span> Its state file was read: greeting landed as its draft 1. <a href=\"{prepare_href}\">On the Prepare state page</a>"
            )),
            "{drawn}"
        );
        assert!(
            drawn.contains(&format!(
                "None of the proposed diagram is drawn. a wire's label is not a way out. <a href=\"{loop_href}\">On the Loop page</a>"
            )),
            "{drawn}"
        );
    }
    assert!(
        on_prepare.contains(&format!(
            "<div id=\"entries-note\" hx-swap-oob=\"true\"><p class=\"note\" role=\"status\">{ENTRIES_NOTE} <a href=\"{prepare_href}\" hx-get=\"{prepare_href}\" hx-target=\"#state-entries\" hx-swap=\"innerHTML\">Read the entries again</a></p></div>"
        )),
        "{on_prepare}"
    );
    assert!(!on_loop.contains("entries-note"), "{on_loop}");

    // **The note's link reads the entries again through htmx**: the
    // answer is the pane's content, with the note cleared out of band
    // (CodeRabbit on #431).
    let request = axum::http::Request::builder()
        .uri(&prepare_href)
        .header(
            axum::http::header::COOKIE,
            format!("__Host-weaver_session={}", o.ada_session),
        )
        .header("hx-request", "true")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(app.clone(), request)
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .unwrap();
    let read_again = decoded(std::str::from_utf8(&bytes).unwrap());
    assert!(!read_again.contains("<!doctype html>"), "{read_again}");
    assert!(read_again.contains("live entries."), "{read_again}");
    assert!(
        read_again.ends_with("<div id=\"entries-note\" hx-swap-oob=\"true\"></div>\n")
            || read_again.ends_with("<div id=\"entries-note\" hx-swap-oob=\"true\"></div>"),
        "{read_again}"
    );

    // **The page's own load** draws the box without the note.
    let (_, page) = read(&app, &prepare_href, &o.ada_session).await;
    assert!(page.contains("state proposed"), "{page}");
    assert!(!page.contains("hx-swap-oob=\"true\""), "{page}");

    let (status, _) = read(&app, &box_of("record"), &o.ada_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
