//! conforms: web-the-loops-text-is-saved-in-place-over-the-head-read
//!
//! **The loop's text, edited in place on the data cycle** (Spec 6.5, act c,
//! face 1; `src/surfaces/cycle_loop.rs`), against the real router with the
//! verbs' rig: an admin `ada`, the agent `karl`, `bea` holding `operator`
//! on it, and `cay`, who holds nothing and then `observer`. No name is a
//! real one, and no test reaches an agent: a save writes the store alone.

use axum::http::{StatusCode, header};

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::page_words::{decoded, save_form};
use crate::passkeys_tests::authenticator;
use crate::store::loop_text::digest;
use crate::store::{AgentId, Store};
use crate::surfaces::cycle_loop::{MOVED, NOT_IN_ROLES, SAVE_SAID};
use crate::verbs_tests::{Operated, operated};

/// The box's text, decoded as a browser reads it: the line after its tag.
fn box_text(page: &str) -> String {
    let at = page
        .find("aria-label=\"the loop's text\"")
        .expect("the loop's box");
    let rest = &page[at..];
    let open = rest.find('>').expect("the tag's end") + 1;
    let close = rest.find("</textarea>").expect("the box's end");
    let inner = &rest[open..close];
    decoded(inner.strip_prefix('\n').unwrap_or(inner))
}

/// The column opened on the loop, as `session` reads it.
async fn column(o: &Operated, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/cycle?open=loop", o.karl),
        None,
        session,
    )
    .await;
    (status, page)
}

/// `session`'s save of `text` over the version `read`.
async fn save(
    o: &Operated,
    session: &str,
    text: &[u8],
    read: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/cycle/loop", o.karl),
        Some(save_form(text, read)),
        session,
    )
    .await
}

/// The loop records the audit holds: action, refusal and outcome.
async fn loop_records(s: &Store) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT action, refusal, outcome FROM audit WHERE target_kind = 'loop' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap()
}

/// **A wire file written for these tests**, no loop of any agent's.
const ONE: &str =
    "# a wire file written for this test\ndef on_turn(board, text):\n    return text\n";
const TWO: &str = "# a second\ndef on_turn(board, text):\n    return 'two <&>'\n";

/// **The loop's text is saved in place over the head read** (Spec 6.5):
/// the column draws a box over the saved head with Save and the versions
/// with who saved each; a save lands back on the column as the next
/// version, its records naming its digest and never its text; **a save over
/// a moved head is refused 409 and draws the page again** with the head
/// now standing beside the person's text, the box holding their text over
/// the new head, so a second Save from that page lands. **A turn drawn in
/// place keeps that text**: the page at 409 marks its box `data-unsaved`
/// and names its own address for the redraw, which `cycle.js` reads, keeping
/// a box so marked, typed in or focused.
///
/// Perturbations: in `cycle_loop::editor`, draw the head's text in the box
/// whatever `mine` holds, and the page at 409 holds the head where the
/// person's text was; in `cycle_loop::save`, land a done save on the
/// board's address, and the save's `Location` is not the column's (each
/// measured 2026-12-22); in the template, drop the 409 box's mark, and the
/// page at 409 does not keep it; in `cycle.js`, drop the keep from
/// `drawNext`, and the script does not keep the column (each measured
/// 2026-12-23).
///
/// conforms: web-the-loops-text-is-saved-in-place-over-the-head-read
#[tokio::test]
async fn the_loops_text_is_saved_in_place_over_the_head_read() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let action = format!("/agents/{}/cycle/loop", o.karl);

    let (status, page) = column(&o, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains(&format!("<form method=\"post\" action=\"{action}\">")),
        "{page}"
    );
    assert!(page.contains("name=\"version\" value=\"0\""));
    assert_eq!(box_text(&page), "");
    assert!(decoded(&page).contains(SAVE_SAID));
    assert!(page.contains(&format!("href=\"/agents/{}/cycle?open=loops\"", o.karl)));
    assert!(!page.contains("data-unsaved"), "{page}");
    assert!(!page.contains("data-page="), "{page}");

    let (status, headers, _) = save(&o, &o.bea_session, ONE.as_bytes(), "0").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(
        headers.get(header::LOCATION).unwrap(),
        &format!("/agents/{}/cycle?open=loop", o.karl)
    );
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!((head.version, head.text.as_str()), (1, ONE));
    assert_eq!(head.sha256, digest(ONE));
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(box_text(&page), ONE);
    assert!(page.contains("name=\"version\" value=\"1\""));
    assert!(decoded(&page).contains("Version 1, saved "), "{page}");
    assert!(decoded(&page).contains(" by bea: "), "{page}");

    // A save over the head bea read before: 409, the page drawn again.
    let (status, _, page) = save(&o, &o.bea_session, TWO.as_bytes(), "0").await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert_eq!(box_text(&page), TWO, "the person's text is kept");
    assert!(decoded(&page).contains(MOVED));
    let standing = &page[page.find("The head now standing").expect("the head")..];
    let pre = &standing[standing.find("<pre class=\"raw\">").unwrap() + 17..];
    assert_eq!(decoded(&pre[..pre.find("</pre>").unwrap()]), ONE);
    assert!(page.contains("name=\"version\" value=\"1\""));
    // A turn drawn in place keeps the person's text: the box is marked,
    // and the page names its own address, since this one is the post's.
    assert!(
        page.contains(" data-unsaved>"),
        "the box at 409 is kept: {page}"
    );
    assert!(
        page.contains(&format!("data-page=\"/agents/{}/cycle?open=loop\"", o.karl)),
        "{page}"
    );
    let script = include_str!("../assets/surfaces/cycle.js");
    for kept in [
        "if (selector === \"aside.cycle-open\" && drawn && kept(drawn)) continue;",
        "box.hasAttribute(\"data-unsaved\")",
        "box.value !== box.defaultValue",
        "first.dataset.page",
    ] {
        assert!(script.contains(kept), "cycle.js keeps the box: {kept}");
    }
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!((head.version, head.text.as_str()), (1, ONE));

    // Saved again from that page, over the head it drew.
    let (status, _, _) = save(&o, &o.bea_session, TWO.as_bytes(), "1").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!((head.version, head.text.as_str()), (2, TWO));

    let records = loop_records(&s).await;
    assert_eq!(
        records
            .iter()
            .map(|(_, refusal, outcome)| (refusal.as_deref(), outcome.as_deref()))
            .collect::<Vec<_>>(),
        // Each save's first record, then its outcome's.
        [
            (None, None),
            (None, Some("ok")),
            (None, None),
            (None, Some("failed")),
            (None, None),
            (None, Some("ok"))
        ]
    );
    for (action, _, _) in &records {
        assert!(action.starts_with("loop save sha256 "), "{action}");
        assert!(!action.contains("on_turn"), "the text entered a record");
    }
}

/// **The editor is drawn by the person's grant, and Save is an operator's
/// alone** (Spec 6.5): no grant answers the column and the save as an
/// unknown agent, the save with one refusal record; an `observer` reads the
/// box read only, Save drawn disabled with its reason, and a save posted
/// anyway is 403 with one refusal record; nothing is saved.
///
/// Perturbation: in `cycle_loop::editor`, take every grant holder as
/// holding `operator`, and the observer's column draws the box as a form,
/// not read only (measured 2026-12-22).
///
/// conforms: web-the-loops-text-is-saved-in-place-over-the-head-read
#[tokio::test]
async fn the_loop_editor_is_drawn_by_grant_and_saves_by_operator_alone() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;

    let (status, _) = column(&o, &cay_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = save(&o, &cay_session, b"# cay's\n", "0").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, page) = column(&o, &cay_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("readonly"), "{page}");
    assert!(
        page.contains("<button type=\"submit\" disabled aria-describedby=\"loop-save-why\">Save a version</button>"),
        "{page}"
    );
    assert!(page.contains(&format!("id=\"loop-save-why\">{NOT_IN_ROLES}</p>")));
    assert!(!page.contains("name=\"version\""), "{page}");
    let (status, _, _) = save(&o, &cay_session, b"# cay's\n", "0").await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let records = loop_records(&s).await;
    assert_eq!(
        records
            .iter()
            .map(|(_, refusal, outcome)| (refusal.as_deref(), outcome.as_deref()))
            .collect::<Vec<_>>(),
        [
            (Some("no grant on the agent"), None),
            (
                Some("only a person holding operator on the agent saves its loop"),
                None
            )
        ]
    );
    assert!(s.loop_head(&karl).await.unwrap().is_none());
}

/// **The editor says the characters that do not show** (Spec 6.5): of the
/// box's text, and at 409 of the head now standing too, each by its first
/// one's line; a text whose every character shows says nothing, and the
/// save takes the text as it was sent.
///
/// Perturbation: in `cycle_loop::editor`, count the box's text as empty, or
/// the standing head's, and that line is missing.
///
/// conforms: web-a-loops-text-says-the-characters-that-do-not-show
#[tokio::test]
async fn the_editor_says_the_characters_that_do_not_show() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let said = "not show";
    let head = "# one\nx\u{200b} = 1\n";
    let (status, _, _) = save(&o, &o.bea_session, head.as_bytes(), "0").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(s.loop_head(&karl).await.unwrap().unwrap().text, head);
    let one = "One character of this text does not show: U+200B, on line 2.";
    let (_, page) = column(&o, &o.bea_session).await;
    assert_eq!(page.matches(one).count(), 1, "{page}");

    let mine = "\u{2066}\u{2069}y = 2\n";
    let (status, _, page) = save(&o, &o.bea_session, mine.as_bytes(), "0").await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    let (at, two) = (
        page.find(one).expect("the head's"),
        page.find("2 characters of this text do not show, the first of them U+2066, on line 1.")
            .expect("the person's"),
    );
    let head_at = page.find("The head now standing").unwrap();
    let box_at = page.find("<textarea name=\"text\"").unwrap();
    assert!(head_at < at && at < two && two < box_at, "{page}");

    let (status, _, _) = save(&o, &o.bea_session, ONE.as_bytes(), "1").await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (_, page) = column(&o, &o.bea_session).await;
    assert!(!page.contains(said), "{page}");
}

/// **A form not of the editor's shape is 400 with no record**, before the
/// session or the grant is read (Spec 2.13): no text, no version, a value
/// twice, a version that is not a number, and an agent's identity not of
/// its shape.
#[tokio::test]
async fn a_form_not_of_the_editors_shape_is_refused_with_no_record() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let path = format!("/agents/{}/cycle/loop", o.karl);
    for form in [
        "text=x".to_owned(),
        "version=0".to_owned(),
        "text=x&version=0&version=0".to_owned(),
        "text=x&version=one".to_owned(),
        "text=&version=0".to_owned(),
    ] {
        let (status, _, body) = send_as(
            &o.rig.app,
            "POST",
            &path,
            Some(form.clone()),
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{form}: {body}");
    }
    let (status, _, _) = send_as(
        &o.rig.app,
        "POST",
        "/agents/karl/cycle/loop",
        Some("text=x&version=0".to_owned()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(loop_records(&s).await.is_empty());
}

/// **A wire file is refused one byte past 262,144, empty, holding a NUL,
/// a carriage return left after the fold (a lone one, or the first of
/// `\r\r\n`), or not UTF-8**, each with its one sentence and no record; a
/// `%` not followed by two hex digits (`%+5`) is not the form; 262,144 bytes
/// save; and **the fixture saved through the form keeps its digest**,
/// though the browser sends its line breaks as CRLF.
///
/// Perturbations: move the bound one byte, and 262,145 bytes save; decode
/// the form lossily, and a byte sequence that is not UTF-8 saves with
/// U+FFFD; drop the hex check, and `%+5` decodes; drop the carriage
/// return's refusal, and a lone one saves (each measured 2026-11-26).
#[tokio::test]
async fn a_wire_file_is_refused_past_its_bound_empty_with_a_nul_or_not_utf8() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let uri = format!("/agents/{}/cycle/loop", o.karl);
    let post = |form: String| {
        let (app, uri, session) = (o.rig.app.clone(), uri.clone(), o.bea_session.clone());
        async move { send_as(&app, "POST", &uri, Some(form), &session).await }
    };
    let past = vec![b'#'; 262_145];
    for (form, said) in [
        (save_form(b"", "0"), "The file is empty."),
        (
            save_form(&past, "0"),
            "The file is 262,145 bytes; a wire file is at most 262,144.",
        ),
        (save_form(b"a\0b\n", "0"), "The file holds a NUL byte."),
        (
            save_form(b"a\rb\n", "0"),
            "The file holds a carriage return that is not part of a line break.",
        ),
        (
            save_form(b"a\r\nb\n", "0"),
            "The file holds a carriage return that is not part of a line break.",
        ),
        (
            "text=%+5&version=0".to_owned(),
            "The form is not the loop editor's: it carries the text and the version once each.",
        ),
        (save_form(b"a\xffb\n", "0"), "The file is not UTF-8."),
        (
            format!("{}\r", save_form(b"x", "0")),
            "The version is not a whole number of at most 2,147,483,647.",
        ),
        (
            save_form(b"x", "2147483648"),
            "The version is not a whole number of at most 2,147,483,647.",
        ),
        (
            "text=x".to_owned(),
            "The form is not the loop editor's: it carries the text and the version once each.",
        ),
    ] {
        let (status, _, answer) = post(form).await;
        assert_eq!((status, answer.as_str()), (StatusCode::BAD_REQUEST, said));
    }
    assert!(
        loop_records(&s).await.is_empty(),
        "a parse refusal writes no record"
    );
    assert!(s.loop_head(&karl).await.unwrap().is_none());
    let (status, headers, answer) = post(save_form(ONE.as_bytes(), "0")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(
        headers[header::LOCATION],
        format!("/agents/{}/cycle?open=loop", o.karl).as_str()
    );
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!(head.sha256, digest(ONE), "the text keeps its digest");
    assert_eq!(head.text, ONE);
    let most = vec![b'#'; 262_144];
    let (status, _, answer) = post(save_form(&most, "1")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!((head.version, head.bytes), (2, 262_144));
}

/// **The request's bound admits the largest file the contract admits, in
/// its longest form**: 262,144 line breaks, each sent as `%0D%0A`, 1,572,864
/// bytes of value, saves; a body past the route's bound is refused 413.
#[tokio::test]
async fn the_largest_file_crosses_the_requests_bound() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let uri = format!("/agents/{}/cycle/loop", o.karl);
    let form = save_form(&[b'\n'; 262_144], "0");
    assert_eq!(form.len(), "text=&version=0".len() + 1_572_864);
    let (status, _, answer) = send_as(&o.rig.app, "POST", &uri, Some(form), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!(head.bytes, 262_144);
    assert_eq!(head.text, "\n".repeat(262_144));
    let past = format!(
        "text={}&version=1",
        "a".repeat(crate::surfaces::cycle_loop::LOOP_FORM_MOST)
    );
    let (status, _, _) = send_as(&o.rig.app, "POST", &uri, Some(past), &o.bea_session).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

/// **A save on the integer's top version is stale** (point 8): 409 with its
/// outcome failed, never a 500. The head stands at that version, so the head
/// check lets the save through and the overflow's guard alone refuses it.
///
/// Perturbation (tried 2027-01-02): `wrapping_add` in place of the guard.
#[tokio::test]
async fn a_save_at_the_top_version_is_stale() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    sqlx::query(
        "INSERT INTO agent_loop (loop_id, agent_id, version, text, bytes, sha256, saved_by) \
         VALUES ($1, $2, 2147483647, '#', 1, $3, $4)",
    )
    .bind(format!("lp-{}", "0".repeat(16)))
    .bind(&o.karl)
    .bind(digest("#"))
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .unwrap();
    let (status, _, answer) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/cycle/loop", o.karl),
        Some(save_form(b"# top\n", "2147483647")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    let last = loop_records(&s).await.pop().unwrap();
    assert_eq!(last.2.as_deref(), Some("failed"));
}

/// **A save stalled past its bound is never made** (Spec 2.13): bea's save
/// is held just before its commit until the deadline its step was placed
/// under; the request is answered 503 at the bound, the commit was never
/// sent, no version stands and the save's first record reads with no
/// outcome. The save runs in a task the request cannot cut, as an admin's
/// write does.
///
/// Perturbation: run the save in the request's own future, and the held
/// commit is not bounded, the version landing.
#[tokio::test]
async fn a_save_stalled_past_its_bound_is_never_made() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: std::time::Duration = std::time::Duration::from_millis(1500);
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
    let held = hold::arm(Point::AdminWrite);
    let asked = tokio::time::timeout(
        BOUND * 4,
        send_as(
            &o.rig.app,
            "POST",
            &format!("/agents/{}/cycle/loop", o.karl),
            Some(save_form(b"loop = 1\n", "0")),
            &o.bea_session,
        ),
    )
    .await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    let (status, _, page) = asked.expect("the save was answered at its bound");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{page}");
    assert!(page.contains("the write was not made"), "{page}");
    assert!(!held.let_go(), "the commit was never sent");
    drop(held);
    assert!(
        s.loop_head(&karl).await.unwrap().is_none(),
        "no version stands"
    );
    let records = loop_records(&s).await;
    assert_eq!(records.len(), 1, "{records:?}");
    assert_eq!(
        records[0].2, None,
        "its first record stands with no outcome"
    );
}
