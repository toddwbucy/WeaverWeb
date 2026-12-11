//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//!
//! **The Prepare state page** (Spec 6.4): three panes for every grant
//! holder; declaring, revising and retiring an entry for a person whose
//! grant carries `seed`, each answered in the entries' box, refused before
//! any record where its form or fields do not fit, and refused with one
//! record where the grant lacks `seed`; a head not of its entry's shape
//! marked. Against the real router and store; no test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::state_value::{ENTRIES_MOST, NOT_A_KEY, Shape};
use crate::store::AgentId;
use crate::store::state::{DECLARE, NOT_A_SENTENCE, PersonSource, REVISE};
use crate::store::state_tests::{declare, save};
use crate::surfaces::prepare::{
    NO_VALUE, NONE_DECLARED, NOT_A_SHAPE, NOT_GRANTED, NOT_THE_FORM, OBSERVER_SAID, SEED_NOT_YET,
    SEED_REPLACES, full_said,
};
use crate::verbs_tests::{Operated, operated};

/// karl operated, bea holding `operator` on it, cay `observer`, and dee a
/// person holding no grant on it: the rig and the two sessions added.
async fn prepared() -> Option<(Operated, String, String)> {
    let o = operated(&["show"]).await?;
    let s = o.rig.store().clone();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, dee_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    Some((o, cay_session, dee_session))
}

/// A post as htmx makes it.
async fn htmx(
    app: &axum::Router,
    uri: &str,
    body: &str,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header("hx-request", "true")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .unwrap();
    (
        status,
        headers,
        decoded(std::str::from_utf8(&bytes).unwrap()),
    )
}

/// A plain request, its body's entities decoded.
async fn plain(
    app: &axum::Router,
    method: &str,
    uri: &str,
    form: Option<String>,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, body) = send_as(app, method, uri, form, session).await;
    (status, headers, decoded(&body))
}

/// The page's address for `agent`.
fn page_of(agent: &str) -> String {
    format!("/agents/{agent}/prepare")
}

/// The records of the prepared state's entries: each action, its outcome
/// and its refusal, oldest first.
async fn records(o: &Operated) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE target_kind = 'state_entry' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **The page carries three panes for every grant holder** (Spec 6.4): the
/// system prompt box loaded from its own address under the page's, the
/// entries, and Seed with what a seed does beside it, offered in no
/// version before the widened seed. bea, whose grant carries `seed`, is
/// offered the declare form; cay, an observer, reads, offered no form; dee,
/// holding no grant, meets the unknown agent.
///
/// Perturbation: offer the forms whatever the grant, and cay's page carries
/// the declare form.
#[tokio::test]
async fn the_page_carries_three_panes_for_every_grant_holder() {
    let Some((o, cay, dee)) = prepared().await else {
        return;
    };
    let page = page_of(&o.karl);
    let (status, headers, bea_page) = plain(&o.rig.app, "GET", &page, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{bea_page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        bea_page.contains(&format!(
            "id=\"prompt-box\" hx-get=\"/agents/{0}/prepare/prompt\" hx-trigger=\"load\" hx-swap=\"innerHTML\"><p class=\"note read\"><a href=\"/agents/{0}/prepare/prompt\">",
            o.karl
        )),
        "{bea_page}"
    );
    let (prompt, entries, seed) = (
        bea_page.find("id=\"system-prompt\"").expect("the prompt"),
        bea_page.find("id=\"entries\"").expect("the entries"),
        bea_page.find("id=\"seed\"").expect("seed"),
    );
    assert!(prompt < entries && entries < seed, "{bea_page}");
    assert!(bea_page.contains(SEED_REPLACES), "{bea_page}");
    assert!(
        bea_page.contains(&format!(
            "<button type=\"button\" class=\"verb\" disabled aria-describedby=\"seed-why\">Seed</button><span class=\"why\" id=\"seed-why\">{SEED_NOT_YET}</span>"
        )),
        "{bea_page}"
    );
    assert!(bea_page.contains(NONE_DECLARED), "{bea_page}");
    let declare_form = format!("action=\"/agents/{}/prepare/entries\"", o.karl);
    assert!(bea_page.contains(&declare_form), "{bea_page}");
    assert!(!bea_page.contains(OBSERVER_SAID), "{bea_page}");

    let (status, _, cay_page) = plain(&o.rig.app, "GET", &page, None, &cay).await;
    assert_eq!(status, StatusCode::OK, "{cay_page}");
    assert!(!cay_page.contains(&declare_form), "{cay_page}");
    assert!(cay_page.contains(OBSERVER_SAID), "{cay_page}");

    let (status, _, _) = plain(&o.rig.app, "GET", &page, None, &dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let unknown = page_of("ag-0000000000000000");
    let (status, _, _) = plain(&o.rig.app, "GET", &unknown, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = plain(&o.rig.app, "GET", &page_of("karl"), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// **Declaring, revising and retiring answer in the entries' box** (Spec
/// 6.4): each through htmx answers the box alone with its outcome, and a
/// plain post the whole page; each landed write has its first record and
/// its outcome. A key taken, a revision over a version since moved, and a
/// revision changing nothing are refused, keeping what was typed with the
/// version it was read at; a retired entry leaves the page, and is unknown
/// to a revision after it, which writes no record.
///
/// Perturbations: keep the version a stale revision was read at out of its
/// form, and the form carries the head's; drop the outcome's record of a
/// refused declaration, and its first record stands unanswered.
#[tokio::test]
async fn declaring_revising_and_retiring_answer_in_the_box() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let declare_at = format!("/agents/{}/prepare/entries", o.karl);
    let (status, _, said) = htmx(
        app,
        &declare_at,
        "key=greeting&sentence=The+first+line+said.&shape=text",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        !said.starts_with("<!doctype html>"),
        "the box alone: {said}"
    );
    assert!(
        said.contains("<p class=\"note\" role=\"status\">Declared greeting: version 1.</p>"),
        "{said}"
    );
    assert!(said.contains("1 of 32 live entries."), "{said}");
    assert!(
        said.contains("<span class=\"mono\">greeting</span> <span class=\"pill\">text</span>"),
        "{said}"
    );
    assert!(said.contains(NO_VALUE), "{said}");
    let karl: AgentId = o.karl.parse().unwrap();
    let entries = o.rig.store().state_entries(&karl).await.unwrap();
    assert_eq!(entries.len(), 1);
    let entry = entries[0].entry_id.clone();
    assert_eq!(
        records(&o).await,
        vec![
            (DECLARE.to_owned(), None, None),
            (DECLARE.to_owned(), Some("ok".to_owned()), None),
        ]
    );

    // A key taken: refused, the typed key kept, the first record answered.
    let (status, _, said) = htmx(
        app,
        &declare_at,
        "key=greeting&sentence=Another.&shape=list",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains("A live entry of this agent already has the key greeting."),
        "{said}"
    );
    assert!(said.contains("value=\"Another.\""), "{said}");
    assert!(said.contains("<option value=\"list\" selected>"), "{said}");
    assert_eq!(
        records(&o).await[2..],
        [
            (DECLARE.to_owned(), None, None),
            (DECLARE.to_owned(), Some("failed".to_owned()), None),
        ]
    );

    // Revised, said in the entry's own box.
    let entry_at = format!("/agents/{}/prepare/entries/{entry}", o.karl);
    let (status, _, said) = htmx(
        app,
        &entry_at,
        "act=revise&version=1&sentence=The+greeting%27s+words.&shape=list",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let own = said
        .split(&format!("id=\"entry-{entry}\""))
        .nth(1)
        .expect("the entry's box");
    assert!(
        own.contains("<p class=\"note\" role=\"status\">Revised greeting: version 2.</p>"),
        "{said}"
    );
    assert!(said.contains("<span class=\"pill\">list</span>"), "{said}");

    // Over version 1 again: stale, the typed sentence kept with version 1.
    let (status, _, said) = htmx(
        app,
        &entry_at,
        "act=revise&version=1&sentence=Stale+words.&shape=object",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains(
            "greeting was revised since the page was read: version 2 stands now. Read the page again to revise it."
        ),
        "{said}"
    );
    assert!(
        said.contains("name=\"version\" value=\"1\">")
            && said.contains("value=\"Stale words.\"")
            && said.contains("<option value=\"object\" selected>"),
        "{said}"
    );

    // Over version 2, the same sentence and shape: nothing changed.
    let (status, _, said) = htmx(
        app,
        &entry_at,
        "act=revise&version=2&sentence=The+greeting%27s+words.&shape=list",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains("Nothing changed: greeting's sentence and shape are the ones standing."),
        "{said}"
    );

    // Retired by a plain post: the whole page, the entry gone.
    let (status, _, said) = plain(
        app,
        "POST",
        &entry_at,
        Some("act=retire&version=2".to_owned()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(said.starts_with("<!doctype html>"), "the page: {said}");
    assert!(
        said.contains("Retired greeting: it leaves the page and the seed, and its key is free for a new entry."),
        "{said}"
    );
    assert!(!said.contains(&format!("id=\"entry-{entry}\"")), "{said}");
    assert!(said.contains("0 of 32 live entries."), "{said}");

    // A retired entry is unknown to a revision, which writes no record.
    let before = records(&o).await.len();
    let (status, _, _) = htmx(
        app,
        &entry_at,
        "act=revise&version=3&sentence=Again.&shape=text",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(records(&o).await.len(), before);
}

/// **A write whose form or fields do not fit is refused before any
/// record** (Spec 6.4): a form not the entry form, a key outside its
/// bound, a sentence on two lines and a shape outside the closed set, each
/// one sentence, a declaration's typed fields kept in its form.
///
/// Perturbation: leave the sentence to the store's check, and a sentence on
/// two lines answers a fault after its first record.
#[tokio::test]
async fn a_write_whose_fields_do_not_fit_is_refused_before_any_record() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let declare_at = format!("/agents/{}/prepare/entries", o.karl);
    for (body, why) in [
        ("key=a&sentence=b", NOT_THE_FORM),
        ("key=a&sentence=b&shape=text&shape=text", NOT_THE_FORM),
    ] {
        let (status, _, said) = htmx(app, &declare_at, body, &o.bea_session).await;
        assert_eq!((status, said.as_str()), (StatusCode::BAD_REQUEST, why));
    }
    let long = "k".repeat(256);
    for (body, why) in [
        (
            "key=&sentence=Holds+a+key.&shape=text".to_owned(),
            NOT_A_KEY,
        ),
        (format!("key={long}&sentence=Holds.&shape=text"), NOT_A_KEY),
        (
            "key=notes&sentence=Two%0Alines.&shape=text".to_owned(),
            NOT_A_SENTENCE,
        ),
        (
            "key=notes&sentence=Holds+notes.&shape=prose".to_owned(),
            NOT_A_SHAPE,
        ),
    ] {
        let (status, _, said) = htmx(app, &declare_at, &body, &o.bea_session).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {said}");
        assert!(
            said.contains(&format!("<p class=\"note\" role=\"status\">{why}</p>")),
            "{body}: {said}"
        );
    }
    let (_, _, said) = htmx(
        app,
        &declare_at,
        "key=notes&sentence=Holds+notes.&shape=prose",
        &o.bea_session,
    )
    .await;
    assert!(
        said.contains("name=\"key\" class=\"mono\" value=\"notes\"")
            && said.contains("value=\"Holds notes.\""),
        "{said}"
    );
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(o.rig.store(), &o.bea, &karl, "notes", Shape::Text).await;
    let entry_at = format!("/agents/{}/prepare/entries/{entry}", o.karl);
    let before = records(&o).await.len();
    for body in [
        "act=revise&version=1&sentence=Two%0Dlines.&shape=text",
        "act=revise&version=1&sentence=Holds.&shape=prose",
        "act=retire&version=0",
    ] {
        let (status, _, _) = htmx(app, &entry_at, body, &o.bea_session).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let (status, _, _) = htmx(
        app,
        &format!("/agents/{}/prepare/entries/se-0123", o.karl),
        "act=retire&version=1",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(records(&o).await.len(), before, "no record");
    assert_eq!(
        o.rig.store().state_entries(&karl).await.unwrap().len(),
        1,
        "nothing declared"
    );
}

/// **The grant carrying `seed` is checked with one refusal record** (Spec
/// 6.4): cay, an observer, is refused declaring and revising (403), dee,
/// holding no grant, meets the unknown agent (404), each with one refusal
/// record naming the action and no first record, and nothing is written.
///
/// Perturbation: check any grant rather than one carrying `seed`, and cay's
/// declaration writes a first record before the store refuses it.
#[tokio::test]
async fn the_grant_carrying_seed_is_checked_with_one_refusal_record() {
    let Some((o, cay, dee)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let declare_at = format!("/agents/{}/prepare/entries", o.karl);
    let body = "key=notes&sentence=Holds+notes.&shape=text";
    let (status, _, said) = htmx(app, &declare_at, body, &cay).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    );
    let (status, _, _) = htmx(app, &declare_at, body, &dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(o.rig.store(), &o.bea, &karl, "verbs", Shape::List).await;
    let entry_at = format!("/agents/{}/prepare/entries/{entry}", o.karl);
    let (status, _, said) = htmx(
        app,
        &entry_at,
        "act=revise&version=1&sentence=Changed.&shape=list",
        &cay,
    )
    .await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    );
    let refused: Vec<_> = records(&o)
        .await
        .into_iter()
        .filter(|(_, _, refusal)| refusal.is_some())
        .collect();
    assert_eq!(
        refused,
        vec![
            (DECLARE.to_owned(), None, Some(NOT_GRANTED.to_owned())),
            (
                DECLARE.to_owned(),
                None,
                Some("no grant on the agent".to_owned())
            ),
            (REVISE.to_owned(), None, Some(NOT_GRANTED.to_owned())),
        ]
    );
    // bea's declaration's first record and outcome alone stand beside them.
    assert_eq!(records(&o).await.len(), 5);
    let entries = o.rig.store().state_entries(&karl).await.unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].version, 1);
}

/// **The agent full offers no Declare** (Spec 6.4; WeaverAgent's planned
/// bound of 32 entries): with 32 live, Declare is disabled with its reason,
/// and a declaration posted anyway is refused with the same sentence.
///
/// Perturbation: offer Declare whatever the count, and the full page
/// offers it.
#[tokio::test]
async fn the_agent_full_offers_no_declare() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let karl: AgentId = o.karl.parse().unwrap();
    for n in 0..ENTRIES_MOST {
        declare(o.rig.store(), &o.bea, &karl, &format!("k{n}"), Shape::Text).await;
    }
    let (_, _, page) = plain(&o.rig.app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(page.contains("32 of 32 live entries."), "{page}");
    assert!(
        page.contains(&format!(
            "<button type=\"submit\" class=\"verb\" disabled aria-describedby=\"declare-why\">Declare</button><span class=\"why\" id=\"declare-why\">{}</span>",
            full_said()
        )),
        "{page}"
    );
    let (status, _, said) = htmx(
        &o.rig.app,
        &format!("/agents/{}/prepare/entries", o.karl),
        "key=one-more&sentence=Too+many.&shape=text",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(said.contains(&full_said()), "{said}");
}

/// **A head not of its entry's shape is marked** (Spec 6.4): a shape
/// revised leaves the drafts as they stand, and the entry's box says its
/// value is not of its shape; a head of its shape is not marked.
///
/// Perturbation: mark no head, and the revised entry's box carries no mark.
#[tokio::test]
async fn a_head_not_of_its_shape_is_marked() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(s, &o.bea, &karl, "greeting", Shape::Text).await;
    save(
        s,
        &o.bea,
        &karl,
        &entry,
        0,
        "\"hello\"",
        PersonSource::Typed,
    )
    .await;
    let (_, _, page) = plain(&o.rig.app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("Value: version 1, sha256 ") && page.contains(", 7 bytes, typed."),
        "{page}"
    );
    assert!(!page.contains("not of its shape"), "{page}");
    let (status, _, said) = htmx(
        &o.rig.app,
        &format!("/agents/{}/prepare/entries/{entry}", o.karl),
        "act=revise&version=1&sentence=What+greeting+holds.&shape=number",
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        said.contains(&format!(
            "<span class=\"status hold\">not of its shape</span> {}",
            Shape::Number.misfit()
        )),
        "{said}"
    );
}
