//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//! conforms: web-the-prepare-address-answers-the-agents-loop-address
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
use crate::page_words::decoded;
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::state_value::{ENTRIES_MOST, NOT_A_KEY, Shape};
use crate::store::AgentId;
use crate::store::state::{DECLARE, DRAFT, NOT_A_SENTENCE, PersonSource, REVISE};
use crate::store::state_tests::{declare, save};
use crate::surfaces::prepare::{
    NO_VALUE, NONE_DECLARED, NOT_A_SHAPE, NOT_GRANTED, NOT_THE_FORM, OBSERVER_SAID, SEED_REPLACES,
    full_said, seed_why,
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

/// The page's address for `agent`: the agent page with its database open
/// (Spec 6.3), where the Prepare state page stood.
fn page_of(agent: &str) -> String {
    format!("/agents/{agent}/loop?database=open")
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
            "<button type=\"submit\" class=\"verb\" disabled aria-describedby=\"state-seed-why\">Seed</button><span class=\"why\" id=\"state-seed-why\">{}</span>",
            seed_why::BEFORE_SIX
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

/// **The Prepare state address answers the agent's loop address** (Spec
/// 6.3, the Planner's ruling of 2026-12-15): `GET /agents/{agent}/prepare`
/// answers 303 to `/agents/{agent}/loop?database=open`, an entry's identity
/// in its query carried and a member of another shape dropped, for any
/// reader, since it reads nothing; the page it leads to is the database,
/// for a grant holder, under the Agent tab with the database marked among
/// the agent page's two views, and 404 for a person holding no grant. An
/// agent's identity of another shape is refused 400 in the pages' words.
///
/// Perturbations (measured 2026-12-15): answer the Prepare address 200 in
/// the place of 303, and its status is 200; take out the loop address's
/// branch on `database=open`, and the address answers 303 to the data
/// cycle in the database's place; mark the database current on the page of rows, and two links
/// carry `aria-current`.
#[tokio::test]
async fn the_prepare_address_answers_the_agents_loop_address() {
    let Some((o, _cay, dee)) = prepared().await else {
        return;
    };
    let database = format!("/agents/{}/loop?database=open", o.karl);
    let entry = "se-0123456789abcdef";
    for (asked, to) in [
        (format!("/agents/{}/prepare", o.karl), database.clone()),
        (
            format!("/agents/{}/prepare?entry={entry}", o.karl),
            format!("{database}&entry={entry}"),
        ),
        (
            format!("/agents/{}/prepare?entry=../x&y=1", o.karl),
            database.clone(),
        ),
    ] {
        for session in [&o.bea_session, &dee] {
            let (status, headers, body) = plain(&o.rig.app, "GET", &asked, None, session).await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{asked}: {body}");
            assert_eq!(headers[header::LOCATION], to.as_str(), "{asked}");
        }
    }
    let (status, _, said) = plain(
        &o.rig.app,
        "GET",
        "/agents/karl/prepare",
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    assert_eq!(said, "the agent asked for is not of its identity's shape");

    let (status, _, page) = plain(&o.rig.app, "GET", &database, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("<h1>The database</h1>"), "{page}");
    assert!(page.contains("id=\"entries\""), "{page}");
    assert!(
        page.contains(&format!(
            "<span class=\"views\" id=\"agent-views\"><a href=\"/agents/{0}/cycle\">The data cycle</a><a href=\"/agents/{0}/loop?database=open\" class=\"here\" aria-current=\"page\">The database</a></span>",
            o.karl
        )),
        "{page}"
    );
    let (status, _, _) = plain(&o.rig.app, "GET", &database, None, &dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // **The loop's address without the database** answers 303 to the data
    // cycle, bare since the ring left (Spec 6.5, act (e), R1) and at
    // `?board=open` since the Board went, so an old link leads somewhere.
    for query in ["", "?board=open"] {
        let (status, headers, said) = plain(
            &o.rig.app,
            "GET",
            &format!("/agents/{}/loop{query}", o.karl),
            None,
            &o.bea_session,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{query}: {said}");
        assert_eq!(
            headers[header::LOCATION],
            format!("/agents/{}/cycle", o.karl).as_str(),
            "{query}"
        );
    }
    // **The Rows and install tab is the one current page** on its own page:
    // the rail marks the database without `aria-current`, the strip's tab
    // carries it.
    let (status, _, schema) = plain(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/prepare/schema", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{schema}");
    let rail = schema
        .split("<nav class=\"rail\"")
        .nth(1)
        .and_then(|r| r.split("</nav>").next())
        .expect("the rail");
    let strip = schema
        .split("<nav class=\"strip-tabs\"")
        .nth(1)
        .and_then(|r| r.split("</nav>").next())
        .expect("the strip");
    assert!(
        rail.contains(&format!(
            "<a href=\"/agents/{}/loop?database=open\" class=\"here\">The database</a>",
            o.karl
        )),
        "{rail}"
    );
    assert_eq!(
        rail.matches("aria-current").count() + strip.matches("aria-current").count(),
        1,
        "{rail} {strip}"
    );
    assert!(
        strip.contains("class=\"here\" aria-current=\"page\">Rows and install</a>"),
        "{strip}"
    );
}

/// **An entry whose write may have landed is said above the forms**, and
/// what the person typed stays in them (Spec 2.13; issue #527).
///
/// Perturbation: in `Fault::saying`, name no place for the words, and they
/// come in place of the entries' box.
#[tokio::test]
async fn a_declaration_whose_outcome_is_not_known_leaves_the_forms() {
    use crate::store::commit::{FAIL_THE_READ_BACK, lose_the_commits_answer};
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let declare_at = format!("/agents/{}/prepare/entries", o.karl);
    let kind = crate::store::state::DECLARE;
    lose_the_commits_answer(kind);
    FAIL_THE_READ_BACK.with(|f| f.set(Some(kind)));
    let body = "key=greeting&sentence=The+first+line+said.&shape=text";
    let (status, headers, said) = htmx(&o.rig.app, &declare_at, body, &o.bea_session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
    assert_eq!(headers["hx-reswap"], "afterbegin");
    assert_eq!(said, crate::fault::UNKNOWN);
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
    let first = records(&o).await.len();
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
        // **A NUL**, which a `TEXT` column cannot hold, refused as the key
        // or the sentence it is in, never by the database (CodeRabbit on
        // #416).
        (
            "key=a%00b&sentence=Holds+a+key.&shape=text".to_owned(),
            NOT_A_KEY,
        ),
        (
            "key=notes&sentence=Holds%00notes.&shape=text".to_owned(),
            NOT_A_SENTENCE,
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
    // **No invalid declaration wrote a record** (CodeRabbit on #416), its
    // baseline taken before the first.
    assert_eq!(records(&o).await.len(), first, "no declaration's record");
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

/// The records of the entries' values: each action, its outcome and its
/// refusal, oldest first.
async fn draft_records(o: &Operated) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE target_kind = 'state_draft' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// A value's form, url-encoded.
fn value_form(value: &str, source: &str, read: i64) -> String {
    crate::admin_tests::form(&[
        ("value", value),
        ("source", source),
        ("read", &read.to_string()),
    ])
}

/// **A value saved lands as the entry's next version and shows in its
/// box** (Spec 6.4, child 3): typed through htmx it answers the box alone
/// with its outcome, the head indented with its members in the order
/// written, the versions listed newest first with their sources, and the
/// form read at the new head; from a file it is the next version, marked
/// so; a plain post answers the page. Each save has its first record and
/// its outcome. The page carries the module that reads a file into the
/// field, its picker hidden without script.
///
/// Perturbation (measured 2026-12-11): read the value form at the version
/// before the head, and the box after the first save carries read 0.
#[tokio::test]
async fn a_value_saved_lands_as_versions_and_shows_in_its_box() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(o.rig.store(), &o.bea, &karl, "greeting", Shape::Object).await;
    let at = format!("/agents/{}/prepare/entries/{entry}/drafts", o.karl);
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("<input type=\"hidden\" name=\"read\" value=\"0\">"),
        "{page}"
    );
    assert!(
        page.contains("<label class=\"state-file\" hidden>Or read it from a file <input type=\"file\" data-state-file"),
        "{page}"
    );
    assert!(
        page.contains("<script type=\"module\" src=\"/assets/surfaces/prepare.js\"></script>"),
        "{page}"
    );
    // **The picker stays hidden without script**, its display rule not
    // overriding the attribute.
    let sheet = include_str!("../assets/surfaces/instrument.css");
    assert!(sheet.contains(".state-file[hidden] { display: none; }"));

    let (status, _, said) = htmx(
        app,
        &at,
        &value_form("{ \"b\": 1, \"a\": [true] }", "typed", 0),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(!said.contains("id=\"seed\""), "the box alone: {said}");
    assert!(
        said.contains("Saved greeting's value: version 1."),
        "{said}"
    );
    assert!(
        said.contains("<pre class=\"mono\">{\n  \"b\": 1,\n  \"a\": [\n    true\n  ]\n}</pre>"),
        "{said}"
    );
    assert!(said.contains("<tr><td>1</td><td>typed</td>"), "{said}");
    assert!(
        said.contains("<input type=\"hidden\" name=\"read\" value=\"1\">"),
        "{said}"
    );

    let (status, _, said) = htmx(
        app,
        &at,
        &value_form("{\"b\":2}", "file", 1),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        said.contains("Saved greeting's value: version 2."),
        "{said}"
    );
    assert!(
        said.contains("<p class=\"note read\">2 versions.</p>"),
        "{said}"
    );
    let (two, one) = (
        said.find("<tr><td>2</td><td>file</td>").expect("version 2"),
        said.find("<tr><td>1</td><td>typed</td>")
            .expect("version 1"),
    );
    assert!(two < one, "newest first: {said}");

    let (status, _, page) = plain(
        app,
        "POST",
        &at,
        Some(value_form("{\"b\":3}", "typed", 2)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("id=\"seed\""), "the page: {page}");
    assert!(
        page.contains("Saved greeting's value: version 3."),
        "{page}"
    );
    let head = o
        .rig
        .store()
        .state_draft_head(&entry)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((head.version, head.value.as_str()), (3, "{\"b\":3}"));
    assert_eq!(
        draft_records(&o).await,
        [DRAFT, DRAFT, DRAFT]
            .iter()
            .flat_map(|a| [
                (a.to_string(), None, None),
                (a.to_string(), Some("ok".to_owned()), None)
            ])
            .collect::<Vec<_>>()
    );

    let (status, _, module) = plain(
        app,
        "GET",
        "/assets/surfaces/prepare.js",
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    for line in [
        "form.elements.namedItem(\"value\").value = text;",
        "form.elements.namedItem(\"source\").value = \"file\";",
        "document.body.addEventListener(\"htmx:afterSettle\", show);",
        "if (source) source.value = \"typed\";",
    ] {
        assert!(module.contains(line), "{line}");
    }
}

/// **A save over a moved head answers the difference and lands only by
/// Confirm** (Spec 6.4): a save read at no value meets version 1, answers
/// 409 with the head's lines marked `-` and the value's `+` about the
/// lines both hold, keeps what was typed, lands nothing, and answers its
/// first record as failed; Confirm, the same value over version 1, lands
/// it as version 2.
///
/// Perturbations (measured 2026-12-11): confirm over the version the box
/// first read, and Confirm meets the moved head again; draw no difference,
/// and the head's line is missing.
#[tokio::test]
async fn a_save_over_a_moved_head_answers_the_difference_and_lands_by_confirm() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(s, &o.bea, &karl, "plan", Shape::Object).await;
    let (_, wrote) = save(
        s,
        &o.bea,
        &karl,
        &entry,
        0,
        "{\"step\":1,\"keep\":true}",
        PersonSource::Typed,
    )
    .await;
    assert_eq!(wrote, crate::store::state::Wrote::Done(1));
    let at = format!("/agents/{}/prepare/entries/{entry}/drafts", o.karl);
    let yours = "{\"step\":2,\"keep\":true}";
    let (status, _, said) = htmx(app, &at, &value_form(yours, "typed", 0), &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains("plan's value moved since the box was read. The difference is"),
        "{said}"
    );
    for line in [
        "<span class=\"diff-same\">  {</span>",
        "<span class=\"diff-head\">-   \"step\": 1,</span>",
        "<span class=\"diff-yours\">+   \"step\": 2,</span>",
        "<span class=\"diff-same\">    \"keep\": true</span>",
    ] {
        assert!(said.contains(line), "{line}: {said}");
    }
    let diff = &said[said.find("class=\"state-diff\"").expect("the difference")..];
    let diff = &diff[..diff.find("</div>").unwrap()];
    assert!(
        diff.contains(&format!(
            "<input type=\"hidden\" name=\"value\" value=\"{yours}\">"
        )) && diff.contains("<input type=\"hidden\" name=\"read\" value=\"1\">")
            && diff.contains("Confirm: save yours over version 1</button>"),
        "{diff}"
    );
    assert!(
        said.contains(&format!("spellcheck=\"false\" required>{yours}</textarea>")),
        "{said}"
    );
    assert_eq!(
        s.state_draft_head(&entry).await.unwrap().unwrap().version,
        1
    );
    assert_eq!(
        draft_records(&o).await[2..],
        [
            (DRAFT.to_owned(), None, None),
            (DRAFT.to_owned(), Some("failed".to_owned()), None),
        ]
    );

    let (status, _, said) = htmx(app, &at, &value_form(yours, "typed", 1), &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(said.contains("Saved plan's value: version 2."), "{said}");
    assert!(!said.contains("class=\"state-diff\""), "{said}");
    let head = s.state_draft_head(&entry).await.unwrap().unwrap();
    assert_eq!((head.version, head.value.as_str()), (2, yours));
}

/// **A value that does not fit is refused before any record, and the grant
/// carrying seed is checked with one refusal record** (Spec 6.4): a form
/// not the value form, a value the write grammar refuses and a value not of
/// its entry's shape each answer 400 with no record, the latter two keeping
/// what was typed; an entry not live answers 404 with no record; a value
/// the same as the head's is refused with its first record answered
/// failed. cay, an observer, is offered no value form and refused with one
/// record; dee, holding no grant, meets the unknown agent with one record.
///
/// Perturbations (measured 2026-12-11): leave the shape to the store, and
/// a value not of its shape answers 409 after a record; take any grant for
/// the save, and cay's save writes a first record and is refused as an
/// ended authority.
#[tokio::test]
async fn a_value_that_does_not_fit_is_refused_before_any_record() {
    use crate::state_value::NOT_JSON;
    use crate::surfaces::prepare::NOT_THE_VALUE_FORM;
    let Some((o, cay, dee)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let karl: AgentId = o.karl.parse().unwrap();
    let (entry, _) = declare(o.rig.store(), &o.bea, &karl, "count", Shape::Number).await;
    let at = format!("/agents/{}/prepare/entries/{entry}/drafts", o.karl);
    for refused in [
        "value=1&source=paste&read=0",
        "value=1&source=typed",
        "value=1&source=typed&read=0&read=1",
    ] {
        let (status, _, said) = htmx(app, &at, refused, &o.bea_session).await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::BAD_REQUEST, NOT_THE_VALUE_FORM),
            "{refused}"
        );
    }
    let (status, _, said) =
        htmx(app, &at, &value_form("{\"a\":", "typed", 0), &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    assert!(said.contains(NOT_JSON), "{said}");
    assert!(said.contains("required>{\"a\":</textarea>"), "{said}");
    let (status, _, said) = htmx(
        app,
        &at,
        &value_form("\"seven\"", "typed", 0),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    assert!(said.contains(&Shape::Number.misfit()), "{said}");
    let elsewhere = format!(
        "/agents/{}/prepare/entries/se-0123456789abcdef/drafts",
        o.karl
    );
    let (status, _, _) = htmx(
        app,
        &elsewhere,
        &value_form("7", "typed", 0),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(draft_records(&o).await.is_empty());

    let (status, _, said) = htmx(app, &at, &value_form("7", "typed", 0), &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let (status, _, said) = htmx(app, &at, &value_form(" 7 ", "typed", 1), &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains("Nothing changed: the value is count's head."),
        "{said}"
    );
    assert_eq!(
        draft_records(&o).await[2..],
        [
            (DRAFT.to_owned(), None, None),
            (DRAFT.to_owned(), Some("failed".to_owned()), None),
        ]
    );

    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &cay).await;
    assert!(!page.contains("/drafts\""), "{page}");
    let first = draft_records(&o).await.len();
    let (status, _, said) = htmx(app, &at, &value_form("8", "typed", 1), &cay).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    );
    let (status, _, _) = htmx(app, &at, &value_form("8", "typed", 1), &dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // **The two refusals and nothing else** (CodeRabbit on #416): the whole
    // suffix since the baseline, so a first record beside a refusal fails.
    assert_eq!(
        draft_records(&o).await[first..],
        [
            (DRAFT.to_owned(), None, Some(NOT_GRANTED.to_owned())),
            (
                DRAFT.to_owned(),
                None,
                Some("no grant on the agent".to_owned())
            ),
        ]
    );
    assert_eq!(
        o.rig
            .store()
            .state_draft_head(&entry)
            .await
            .unwrap()
            .unwrap()
            .version,
        1
    );
}

/// karl operated as [`prepared`] makes it, with one turn of Claude Code's
/// conversation on it ended, asked by ada, an admin, through Claude Code's
/// surface over a fake service mounted beside the app: the rig, cay's
/// session and the turn's identity. bea holds `operator`, which carries
/// `seed`.
pub(crate) async fn turned() -> Option<(Operated, String, String)> {
    use crate::claude::client::Client;
    use crate::claude_code_tests::{Fake, ask, policy};
    use crate::claude_conversation_tests::{Turns, ended, turn};
    use crate::surfaces::claude_code::{Seams, routes};
    let (o, cay_session, _) = prepared().await?;
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let turns = Turns::new();
    let answering = turns.clone();
    let claude = Fake::start(move |line| answering.answer(line)).await;
    let wire_test =
        Fake::start(|_| serde_json::json!({"missing": {"missing": []}}).to_string()).await;
    let surface = o.rig.app.clone().merge(crate::surfaces::gate::guard(
        crate::surfaces::script_policy(routes(Seams {
            policy: policy(),
            client: Client::new(claude.socket.clone(), wire_test.socket.clone()),
        }))
        .with_state(s.clone()),
        policy(),
    ));
    let (status, _, said) = ask(&surface, &turn(&karl, "one"), &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    ended(&s, 1).await;
    let turn_id: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    Some((o, cay_session, turn_id))
}

/// **The held change's region** of a page or box: from its opening to the
/// end of its forms, so a check reads the held change's own fields and
/// never the value form's beside it.
fn held_region(said: &str) -> &str {
    let at = said
        .find("class=\"state-diff state-held\"")
        .expect("a held change");
    let region = &said[at..];
    let end = region.find("Discard it</button>").expect("Discard");
    &region[..end + "Discard it</button>".len()]
}

/// The records of held changes: each action, its outcome and its refusal,
/// oldest first.
async fn held_records(s: &crate::store::Store) -> Vec<(String, Option<String>, Option<String>)> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE target_kind = 'state_held' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap()
}

/// **A change Claude Code made over a head it did not read is held, and
/// lands only by Confirm** (Spec 6.4): its entry's box says the turn, the
/// version it read and the head then, and draws the difference against
/// the head now, for every reader; Confirm and Discard are offered where
/// the grant carries `seed`. A Confirm over a head moved since answers 409
/// with the difference drawn again, its first record failed; one over the
/// head lands the change as the next version, source `claude`, naming its
/// turn. Discard sets a change aside and nothing lands. A change acted on
/// already, or of a retired entry, answers 404 with no record; a form not
/// a held change's answers 400 with none; cay, an observer, is offered no
/// form and refused with one record.
///
/// Perturbations (measured 2026-12-11): draw the difference against the
/// head Claude Code read rather than the head now, and the moved Confirm's
/// box still offers `read` 1; resolve a held change without its entry,
/// and the retired entry's change writes a first record.
#[tokio::test]
async fn a_change_claude_code_made_over_another_head_is_held_and_lands_by_confirm() {
    use crate::store::state::{CONFIRM, DISCARD, FromClaude, Revision, Source, Wrote};
    use crate::store::state_tests::{from_claude, revise};
    let Some((o, cay_session, turn_id)) = turned().await else {
        return;
    };
    let s = o.rig.store();
    let app = &o.rig.app;
    let karl: AgentId = o.karl.parse().unwrap();
    let (ada, session) = (o.bea.clone(), o.bea_session.clone());
    let (entry, _) = declare(s, &ada, &karl, "plan", Shape::Object).await;
    let (_, wrote) = save(
        s,
        &ada,
        &karl,
        &entry,
        0,
        "{\"step\":1}",
        PersonSource::Typed,
    )
    .await;
    assert_eq!(wrote, Wrote::Done(1));
    let FromClaude::Held(held) =
        from_claude(s, &karl, &entry, 0, "{\"step\":2}", &turn_id, &ada).await
    else {
        panic!("held")
    };
    let page = page_of(karl.as_str());
    let (status, _, said) = plain(app, "GET", &page, None, &session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let at = format!("/agents/{karl}/prepare/held/{held}");
    let region = held_region(&said);
    for line in [
        "<span class=\"status hold\">held</span> Claude Code's turn 1 changed this value over no value, but version 1 stood then, so the change is held for you: it lands only by Confirm. The difference is against version 1, the head now, its lines marked - and the change's +.",
        "<span class=\"diff-head\">-   \"step\": 1</span>",
        "<span class=\"diff-yours\">+   \"step\": 2</span>",
        &format!("<form method=\"post\" action=\"{at}\""),
        "<input type=\"hidden\" name=\"read\" value=\"1\">",
        "Confirm Claude Code's change</button>",
        "Discard it</button>",
    ] {
        assert!(region.contains(line), "{line}: {region}");
    }
    let (status, _, said) = plain(app, "GET", &page, None, &cay_session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        said.contains("Claude Code's turn 1 changed this value"),
        "{said}"
    );
    assert!(!said.contains("Confirm Claude Code's change"), "{said}");

    // **A form not a held change's, or an identity not of its shape**, is
    // refused before any record.
    for (uri, body) in [
        (at.clone(), "act=confirm"),
        (at.clone(), "act=discard&read=1"),
        (at.clone(), "act=keep&read=1"),
        (
            format!("/agents/{karl}/prepare/held/sh-0123"),
            "act=discard",
        ),
    ] {
        let (status, _, said) = htmx(app, &uri, body, &session).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri} {body}: {said}");
    }
    assert!(held_records(s).await.is_empty());

    // **A Confirm over a head moved since** answers 409, its box drawing
    // the difference again against the head now.
    let (_, wrote) = save(
        s,
        &ada,
        &karl,
        &entry,
        1,
        "{\"step\":3}",
        PersonSource::Typed,
    )
    .await;
    assert_eq!(wrote, Wrote::Done(2));
    let (status, _, said) = htmx(app, &at, "act=confirm&read=1", &session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains("plan's value moved since the box was read. The difference is"),
        "{said}"
    );
    let region = held_region(&said);
    for line in [
        "<span class=\"diff-head\">-   \"step\": 3</span>",
        "<input type=\"hidden\" name=\"read\" value=\"2\">",
        "The difference is against version 2, the head now",
    ] {
        assert!(region.contains(line), "{line}: {region}");
    }
    assert_eq!(
        s.state_draft_head(&entry).await.unwrap().unwrap().version,
        2
    );

    let (status, _, said) = htmx(app, &at, "act=confirm&read=2", &session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        said.contains("Confirmed Claude Code's change to plan: version 3."),
        "{said}"
    );
    assert!(!said.contains("state-held"), "{said}");
    let head = s.state_draft_head(&entry).await.unwrap().unwrap();
    assert_eq!(
        (
            head.version,
            head.value.as_str(),
            head.source,
            head.turn_id.as_deref()
        ),
        (3, "{\"step\":2}", Source::Claude, Some(turn_id.as_str()))
    );

    // **A Discard sets a change aside**, and nothing lands; acted on, it
    // is unknown, with no record.
    let FromClaude::Held(second) =
        from_claude(s, &karl, &entry, 1, "{\"step\":4}", &turn_id, &ada).await
    else {
        panic!("held")
    };
    let at_second = format!("/agents/{karl}/prepare/held/{second}");
    let (status, _, said) = htmx(app, &at_second, "act=discard", &session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(
        said.contains("Discarded Claude Code's change to plan; nothing landed."),
        "{said}"
    );
    assert!(!said.contains("state-held"), "{said}");
    assert_eq!(
        s.state_draft_head(&entry).await.unwrap().unwrap().version,
        3
    );
    let (status, _, _) = htmx(app, &at_second, "act=discard", &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // **cay, an observer, is refused with one record.**
    let FromClaude::Held(third) =
        from_claude(s, &karl, &entry, 1, "{\"step\":5}", &turn_id, &ada).await
    else {
        panic!("held")
    };
    let at_third = format!("/agents/{karl}/prepare/held/{third}");
    let (status, _, said) = htmx(app, &at_third, "act=discard", &cay_session).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{said}");
    assert_eq!(said, NOT_GRANTED);

    // **A retired entry's change is acted on no more**: unknown, no
    // record.
    assert_eq!(
        revise(s, &ada, &karl, &entry, 1, Revision::Retire).await,
        Wrote::Done(2)
    );
    let (status, _, _) = htmx(app, &at_third, "act=confirm&read=3", &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    assert_eq!(
        held_records(s).await,
        [
            (CONFIRM.to_owned(), None, None),
            (CONFIRM.to_owned(), Some("failed".to_owned()), None),
            (CONFIRM.to_owned(), None, None),
            (CONFIRM.to_owned(), Some("ok".to_owned()), None),
            (DISCARD.to_owned(), None, None),
            (DISCARD.to_owned(), Some("ok".to_owned()), None),
            (DISCARD.to_owned(), None, Some(NOT_GRANTED.to_owned())),
        ]
    );
}

/// **The rig whose turns write the state file**: karl operated as
/// [`prepared`] makes it, Claude Code's surface over a fake weaver-claude
/// mounted beside the app, each run ending listing `proposed-state.json`
/// at the size and digest of `listed` and its read answering `body`, or
/// `unread` where that is set.
struct Stating {
    o: Operated,
    karl: AgentId,
    surface: axum::Router,
    body: std::sync::Arc<std::sync::Mutex<(String, String)>>,
    unread: std::sync::Arc<std::sync::Mutex<Option<serde_json::Value>>>,
    turns: usize,
    fake: crate::claude_conversation_tests::Turns,
    claude: crate::claude_code_tests::Fake,
    _wire_test: crate::claude_code_tests::Fake,
}

async fn stating() -> Option<Stating> {
    use crate::claude::client::Client;
    use crate::claude_code_tests::{Fake, policy};
    use crate::claude_conversation_tests::Turns;
    use crate::store::state_proposal::PROPOSED_STATE_FILE;
    use crate::surfaces::claude_code::{Seams, routes};
    use base64::Engine as _;
    use serde_json::json;
    let (o, _, _) = prepared().await?;
    let s = o.rig.store().clone();
    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec![PROPOSED_STATE_FILE];
    let fake = turns.clone();
    let body = std::sync::Arc::new(std::sync::Mutex::new((String::new(), String::new())));
    let held = body.clone();
    let unread = std::sync::Arc::new(std::sync::Mutex::new(None::<serde_json::Value>));
    let instead = unread.clone();
    let claude = Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        let (listed, read) = held.lock().unwrap().clone();
        if asked["ask"] == "read" {
            assert_eq!(asked["path"], PROPOSED_STATE_FILE);
            if let Some(answer) = instead.lock().unwrap().as_ref() {
                return answer.to_string();
            }
            return json!({"file": {
                "path": PROPOSED_STATE_FILE,
                "size": read.len(),
                "bytes": base64::engine::general_purpose::STANDARD.encode(read.as_bytes()),
            }})
            .to_string();
        }
        let answered = turns.answer(line);
        if asked["ask"] != "run" {
            return answered;
        }
        let mut answer: serde_json::Value = serde_json::from_str(&answered).unwrap();
        if let Some(files) = answer["run"]["files"].as_array_mut() {
            for f in files.iter_mut() {
                f["size"] = json!(listed.len());
                f["sha256"] = json!(crate::store::loop_text::digest(&listed));
            }
        }
        answer.to_string()
    })
    .await;
    let wire_test = Fake::start(|_| json!({"missing": {"missing": []}}).to_string()).await;
    let surface = o.rig.app.clone().merge(crate::surfaces::gate::guard(
        crate::surfaces::script_policy(routes(Seams {
            policy: policy(),
            client: Client::new(claude.socket.clone(), wire_test.socket.clone()),
        }))
        .with_state(s),
        policy(),
    ));
    let karl = o.karl.parse().unwrap();
    Some(Stating {
        o,
        karl,
        surface,
        body,
        unread,
        turns: 0,
        fake,
        claude,
        _wire_test: wire_test,
    })
}

impl Stating {
    /// One turn whose run wrote `body`, listed as `listed`, waited until it
    /// ended.
    async fn turn(&mut self, listed: &str, body: &str) {
        use crate::claude_code_tests::ask;
        use crate::claude_conversation_tests::{ended, turn};
        *self.body.lock().unwrap() = (listed.to_owned(), body.to_owned());
        let (status, _, said) = ask(
            &self.surface,
            &turn(&self.karl, "write"),
            &self.o.ada_session,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{said}");
        self.turns += 1;
        ended(self.o.rig.store(), self.turns as i64).await;
    }
}

/// **A turn's laying and its send are never split by another turn's
/// laying** (Spec 6.4; CodeRabbit on #416): two turns asked of one agent at
/// once each lay the state and send, and every laying arrives, is
/// answered and is followed by its own send before the other turn's
/// laying arrives, so a run reads the laying its own turn made.
///
/// Perturbation (measured 2026-12-11): take no reservation, and the second
/// turn's laying arrives while the first's is being laid.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_turns_laying_and_its_send_are_never_split_by_another_turn() {
    use crate::claude_code_tests::ask;
    use crate::claude_conversation_tests::turn;
    let Some(st) = stating().await else {
        return;
    };
    *st.fake.lay_delay.lock().unwrap() = Some(std::time::Duration::from_millis(300));
    let one = turn(&st.karl, "one");
    let two = turn(&st.karl, "two");
    let (a, b) = tokio::join!(
        ask(&st.surface, &one, &st.o.ada_session),
        ask(&st.surface, &two, &st.o.ada_session)
    );
    let order = st.fake.order.lock().unwrap().clone();
    assert_eq!(order.len(), 6, "{order:?}; {a:?}; {b:?}");
    for each in order.chunks(3) {
        assert_eq!(each, ["lay_begun", "lay_state", "send"], "{order:?}");
    }
}

/// **Claude Code's state file is read back at its turn's end** (Spec 6.4,
/// migration `0069`): an item made over its head lands as the next
/// version, source `claude`, naming its turn; one made over another head
/// is held; a value the grammar refuses, an entry not live and a value not
/// of its entry's shape each land nothing, and the turn keeps a sentence
/// naming each, which the page says; a file not of its shape, and one read
/// otherwise than the run listed it, are refused whole and said so.
///
/// Perturbations (measured 2026-12-11): land every item whatever head it
/// was made over, and turn 3's item lands as version 3 rather than held;
/// take a file read otherwise than listed, and turn 4's item lands.
#[tokio::test]
async fn claude_codes_state_file_lands_holds_and_says_what_landed_nothing() {
    use crate::state_value::NOT_AN_INTEGER;
    use crate::store::state::Source;
    use crate::store::state_proposal::{ALL_LANDED, Outcome};
    let Some(mut st) = stating().await else {
        return;
    };
    let s = st.o.rig.store().clone();
    let karl = st.karl.clone();
    let bea = st.o.bea.clone();
    let (plan, _) = declare(&s, &bea, &karl, "plan", Shape::Object).await;
    let (name, _) = declare(&s, &bea, &karl, "name", Shape::Text).await;
    let (count, _) = declare(&s, &bea, &karl, "count", Shape::Number).await;
    let (_, wrote) = save(&s, &bea, &karl, &plan, 0, "{\"x\":1}", PersonSource::Typed).await;
    assert_eq!(wrote, crate::store::state::Wrote::Done(1));
    let nobody = "se-00000000000000aa";
    let first = format!(
        r#"[{{"entry":"{plan}","read":1,"value":{{"x":2, "y":[1]}}}},
            {{"entry":"{name}","read":0,"value":"Karl"}},
            {{"entry":"{count}","read":0,"value":"three"}},
            {{"entry":"{nobody}","read":0,"value":1}},
            {{"entry":"{count}x","read":0,"value":1}}]"#
    );
    // The fifth item names no entry's identity, which refuses the whole.
    st.turn(&first, &first).await;
    let said = s.state_proposal_said(&karl).await.unwrap().unwrap();
    assert_eq!((said.turn_sequence, said.outcome), (1, Outcome::Refused));
    assert!(
        said.said
            .ends_with("item 5 names no entry's identity or a version under 0.")
    );
    assert_eq!(s.state_draft_head(&plan).await.unwrap().unwrap().version, 1);

    // An entry named twice refuses the whole too, so the last item names
    // another entry: the grammar's refusal is checked on a file of the
    // shape.
    let (other, _) = declare(&s, &bea, &karl, "other", Shape::Number).await;
    let second = format!(
        r#"[{{"entry":"{plan}","read":1,"value":{{"x":2, "y":[1]}}}},
            {{"entry":"{name}","read":0,"value":"Karl"}},
            {{"entry":"{count}","read":0,"value":"three"}},
            {{"entry":"{nobody}","read":0,"value":1}},
            {{"entry":"{other}","read":0,"value":1.5}}]"#
    );
    st.turn(&second, &second).await;
    let head = s.state_draft_head(&plan).await.unwrap().unwrap();
    let turn_2: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn WHERE sequence = 2")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        (
            head.version,
            head.value.as_str(),
            head.source,
            head.turn_id.as_deref()
        ),
        (
            2,
            "{\"x\":2,\"y\":[1]}",
            Source::Claude,
            Some(turn_2.as_str())
        )
    );
    assert_eq!(head.person_id, st.o.ada);
    assert_eq!(
        s.state_draft_head(&name).await.unwrap().unwrap().value,
        "\"Karl\""
    );
    assert_eq!(s.state_draft_head(&count).await.unwrap(), None);
    assert_eq!(s.state_draft_head(&other).await.unwrap(), None);
    let said = s.state_proposal_said(&karl).await.unwrap().unwrap();
    assert_eq!((said.turn_sequence, said.outcome), (2, Outcome::Read));
    assert_eq!(
        said.said,
        format!(
            "Item 3 ({count}) landed nothing: its value is not of the entry's declared shape. \
             Item 4 ({nobody}) landed nothing: no live entry of this agent has that identity. \
             Item 5 ({other}) landed nothing: {NOT_AN_INTEGER}"
        )
    );
    let (status, _, page) = plain(
        &st.o.rig.app,
        "GET",
        &page_of(karl.as_str()),
        None,
        &st.o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!(
            "<span class=\"status hold\">Claude Code</span> Claude Code's state file of turn 2 was read, and some of it landed nothing: Item 3 ({count})"
        )),
        "{page}"
    );

    // **Made over a head it did not read**, an item is held.
    let third = format!(r#"[{{"entry":"{plan}","read":1,"value":{{"x":9}}}}]"#);
    st.turn(&third, &third).await;
    assert_eq!(s.state_draft_head(&plan).await.unwrap().unwrap().version, 2);
    let held = s.state_held_open(&karl).await.unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(
        (
            held[0].entry_id.as_str(),
            held[0].base,
            held[0].head_then,
            held[0].value.as_str()
        ),
        (plan.as_str(), 1, 2, "{\"x\":9}")
    );
    let said = s.state_proposal_said(&karl).await.unwrap().unwrap();
    assert_eq!(
        (said.outcome, said.said.as_str()),
        (Outcome::Landed, ALL_LANDED)
    );

    // **A file read otherwise than its run listed it** is refused whole.
    let fourth = format!(r#"[{{"entry":"{name}","read":1,"value":"Kay"}}]"#);
    st.turn("[]", &fourth).await;
    assert_eq!(s.state_draft_head(&name).await.unwrap().unwrap().version, 1);
    let said = s.state_proposal_said(&karl).await.unwrap().unwrap();
    assert_eq!(
        (said.turn_sequence, said.outcome, said.said.as_str()),
        (
            4,
            Outcome::Refused,
            "proposed-state.json changed after the run listed it, so none of it was taken."
        )
    );
    let (_, _, page) = plain(
        &st.o.rig.app,
        "GET",
        &page_of(karl.as_str()),
        None,
        &st.o.bea_session,
    )
    .await;
    assert!(
        page.contains("Claude Code's state file of turn 4 was refused: proposed-state.json changed after the run listed it"),
        "{page}"
    );
}

/// **A state file that cannot be read back is refused whole, and said**
/// (Spec 6.4): where the service refuses the read, answers another kind of
/// answer, or answers bytes that are not base64, the turn still ends, no
/// entry changes, and the page says why.
///
/// Perturbation (measured 2026-12-30): keep nothing where the read is
/// refused, and the turn holds no sentence.
#[tokio::test]
async fn a_state_file_that_cannot_be_read_back_is_refused_and_said() {
    use crate::store::state_proposal::{Outcome, PROPOSED_STATE_FILE};
    use serde_json::json;
    let Some(mut st) = stating().await else {
        return;
    };
    let s = st.o.rig.store().clone();
    let karl = st.karl.clone();
    let bea = st.o.bea.clone();
    let (name, _) = declare(&s, &bea, &karl, "name", Shape::Text).await;
    let body = format!(r#"[{{"entry":"{name}","read":0,"value":"Kay"}}]"#);
    let why =
        "proposed-state.json could not be read back, so none of it was taken; it is at most 1 MiB.";
    for (turn, answer) in (1..).zip([
        json!({"refused": {"word": "failed", "message": "the disk said no"}}),
        json!({"missing": {"missing": []}}),
        json!({"file": {"path": PROPOSED_STATE_FILE, "size": body.len(), "bytes": "%%"}}),
    ]) {
        *st.unread.lock().unwrap() = Some(answer);
        st.turn(&body, &body).await;
        let said = s.state_proposal_said(&karl).await.unwrap().unwrap();
        assert_eq!(
            (said.turn_sequence, said.outcome, said.said.as_str()),
            (turn, Outcome::Refused, why)
        );
        assert!(s.state_draft_head(&name).await.unwrap().is_none());
    }
    let (_, _, page) = plain(
        &st.o.rig.app,
        "GET",
        &page_of(karl.as_str()),
        None,
        &st.o.bea_session,
    )
    .await;
    let said = format!("Claude Code's state file of turn 3 was refused: {why}");
    assert!(page.contains(&said), "{page}");
}

/// **A turn's agent's prepared state is laid before its send** (Spec 6.4;
/// the Planner's answer of 2026-12-11): the laying names every live entry,
/// in the order first declared, and carries each one's file, its head's
/// value as spelled or none; a retired entry is named nowhere, so the
/// service removes its file; a laying refused refuses the turn, which is
/// not sent.
///
/// Perturbation (measured 2026-12-11): send the turn whatever the laying
/// answered, and the refused laying's turn is sent.
#[tokio::test]
async fn a_turns_laying_names_every_live_entry_and_a_refused_one_stops_the_send() {
    use crate::claude::laying::file_text;
    use crate::claude_code_tests::ask;
    use crate::claude_conversation_tests::turn;
    use crate::store::state::Revision;
    use crate::store::state_tests::revise;
    let Some(mut st) = stating().await else {
        return;
    };
    let s = st.o.rig.store().clone();
    let karl = st.karl.clone();
    let bea = st.o.bea.clone();
    let (plan, _) = declare(&s, &bea, &karl, "plan", Shape::Object).await;
    let (name, _) = declare(&s, &bea, &karl, "name", Shape::Text).await;
    let (notes, _) = declare(&s, &bea, &karl, "notes", Shape::Text).await;
    let (_, wrote) = save(&s, &bea, &karl, &plan, 0, "{\"x\": 1}", PersonSource::Typed).await;
    assert_eq!(wrote, crate::store::state::Wrote::Done(1));
    assert_eq!(
        revise(&s, &bea, &karl, &notes, 1, Revision::Retire).await,
        crate::store::state::Wrote::Done(2)
    );
    st.turn("[]", "[]").await;
    let laid = st.fake.laid.lock().unwrap().clone();
    assert_eq!(laid.len(), 1, "{laid:?}");
    assert_eq!(laid[0]["agent"], karl.to_string());
    assert_eq!(laid[0]["live"], serde_json::json!([plan, name]));
    let entries = s.state_entries(&karl).await.unwrap();
    let text = |n: usize| laid[0]["heads"][n]["text"].as_str().unwrap().to_owned();
    assert_eq!(laid[0]["heads"][0]["entry"], plan);
    assert_eq!(
        text(0),
        file_text(
            &plan,
            "plan",
            &entries[0].sentence,
            "object",
            1,
            Some("{\"x\":1}")
        )
    );
    assert_eq!(laid[0]["heads"][1]["entry"], name);
    assert!(
        text(1).ends_with("\"version\":0,\"value\":null}\n"),
        "{}",
        text(1)
    );

    let sends = |st: &Stating| {
        st.claude
            .seen()
            .iter()
            .filter(|line| {
                serde_json::from_str::<serde_json::Value>(line).unwrap()["ask"] == "send"
            })
            .count()
    };
    assert_eq!(sends(&st), 1, "the first turn was sent");
    *st.fake.refuse_lay.lock().unwrap() = true;
    let (status, _, said) = ask(&st.surface, &turn(&karl, "again"), &st.o.ada_session).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{said}");
    assert!(
        said.contains("prepared state was not laid") && said.contains("not sent"),
        "{said}"
    );
    assert_eq!(st.fake.laid.lock().unwrap().len(), 2);
    let turns: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(turns, 1, "the refused laying's turn was not recorded");
    // **Claude Code never received it** (CodeRabbit on #416): no `send`
    // reached the fake beside the first.
    assert_eq!(sends(&st), 1, "the refused laying's turn was not sent");
}

/// **The turn's note carries the prepared state** (Spec 6.4, 2.16): each
/// live entry by its key, identity, shape, head version and file, the
/// change held for the person, and what became of the last state file,
/// written before the loop's line so the tail's cut reaches it late, and
/// no value in it.
///
/// Perturbation (measured 2026-12-11): write the prepared state after the
/// selection's line, at the note's tail, and it stands after the loop's.
#[tokio::test]
async fn the_turns_note_carries_the_prepared_state_early_and_no_value() {
    use crate::surfaces::claude_context::{AGENT_TEXT, NO_LOOP, PREPARED_SAID};
    let Some(mut st) = stating().await else {
        return;
    };
    let s = st.o.rig.store().clone();
    let karl = st.karl.clone();
    let bea = st.o.bea.clone();
    let (plan, _) = declare(&s, &bea, &karl, "plan", Shape::Object).await;
    let (name, _) = declare(&s, &bea, &karl, "name", Shape::Text).await;
    let (_, wrote) = save(&s, &bea, &karl, &plan, 0, "{\"x\": 1}", PersonSource::Typed).await;
    assert_eq!(wrote, crate::store::state::Wrote::Done(1));
    let over = format!(r#"[{{"entry":"{plan}","read":0,"value":{{"x":2}}}}]"#);
    st.turn(&over, &over).await;
    st.turn("[]", "[]").await;
    let sends: Vec<serde_json::Value> = st
        .claude
        .seen()
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|ask| ask["ask"] == "send")
        .collect();
    assert_eq!(sends.len(), 2);
    let note = sends[1]["context"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["text"]["name"] == AGENT_TEXT)
        .and_then(|c| c["text"]["text"].as_str())
        .expect("the agent's note")
        .to_owned();
    for line in [
        format!("- \"plan\" ({plan}): object, version 1, state/{plan}.json."),
        format!("- \"name\" ({name}): text, no value saved, state/{name}.json."),
        "Held for the person: your change to \"plan\" from turn 1, made over no value while version 1 stood; it lands only by the person's Confirm.".to_owned(),
        "Claude Code's state file of turn 1 was read: ".to_owned(),
    ] {
        assert!(note.contains(&line), "{line} in {note}");
    }
    let lead = note.find(PREPARED_SAID).expect("the lead");
    assert!(
        lead < note.find(NO_LOOP).expect("the loop's line"),
        "{note}"
    );
    assert!(!note.contains("\"x\""), "no value in the note: {note}");
}

/// **Seed is refused while a change is held** (Spec 6.4, 7.7): with the
/// system prompt saved and every entry valued, a change Claude Code made
/// over a head it did not read is held for a person's confirm, and a seed
/// posted then is refused 409 with that reason before the frame is compared
/// or any record is written; the held change stands.
///
/// Perturbation (measured 2026-12-11): drop the held change's check in
/// `prepared`, and the post is refused as stale instead.
#[tokio::test]
async fn seed_is_refused_while_a_change_is_held() {
    use crate::store::state::FromClaude;
    use crate::store::state_tests::from_claude;
    use crate::surfaces::prepare::SEED_PATH;
    let Some((o, _, turn_id)) = turned().await else {
        return;
    };
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let bea = o.bea.clone();
    crate::store::system_prompt_tests::save(s, &bea, &karl, 0, "p").await;
    let (entry, _) = declare(s, &bea, &karl, "plan", Shape::Object).await;
    save(
        s,
        &bea,
        &karl,
        &entry,
        0,
        "{\"step\":1}",
        PersonSource::Typed,
    )
    .await;
    let FromClaude::Held(_) =
        from_claude(s, &karl, &entry, 0, "{\"step\":2}", &turn_id, &bea).await
    else {
        panic!("held")
    };
    let uri = SEED_PATH.replace("{agent}", karl.as_str());
    let form = format!("prompt=1&frame={}", "a".repeat(64));
    let (status, _, said) = plain(&o.rig.app, "POST", &uri, Some(form), &o.bea_session).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::CONFLICT, seed_why::HELD)
    );
    let seeds: i64 = sqlx::query_scalar("SELECT count(*) FROM state_seed")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let held: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM state_held h WHERE NOT EXISTS \
         (SELECT 1 FROM state_held_act a WHERE a.held_id = h.held_id)",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!((seeds, held), (0, 1));
}

/// **Issue #428**: the answer to saving one entry's value does not redraw
/// another entry's value form, which may hold unsaved text.
#[tokio::test]
async fn audit_428_saving_one_entry_leaves_the_others_forms_standing() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let karl: AgentId = o.karl.parse().unwrap();
    let (a, _) = declare(o.rig.store(), &o.bea, &karl, "first", Shape::Object).await;
    let (b, _) = declare(o.rig.store(), &o.bea, &karl, "second", Shape::Object).await;
    let form_of_a = format!("/agents/{}/prepare/entries/{a}/drafts", o.karl);
    let at_b = format!("/agents/{}/prepare/entries/{b}/drafts", o.karl);
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(page.contains(&form_of_a), "A's form is on the page: {page}");

    let (status, _, said) = htmx(
        app,
        &at_b,
        &value_form("{\"marked\":\"of-b\"}", "typed", 0),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert!(said.contains("of-b"), "B's new value is answered: {said}");
    assert!(
        !said.contains(&form_of_a),
        "saving B redrew A's value form: {said}"
    );
}

/// **Issue #426**: an item of the state file lands only where its `read` is
/// the version laid for its turn; one naming a head saved during the turn
/// is held.
#[tokio::test]
async fn audit_426_an_item_naming_a_head_the_turn_was_not_laid_is_held() {
    use crate::claude_code_tests::ask;
    use crate::claude_conversation_tests::{ended, turn};
    let Some(st) = stating().await else {
        return;
    };
    let s = st.o.rig.store().clone();
    let karl = st.karl.clone();
    let bea = st.o.bea.clone();
    let (plan, _) = declare(&s, &bea, &karl, "plan", Shape::Object).await;
    let (_, wrote) = save(&s, &bea, &karl, &plan, 0, "{\"x\":1}", PersonSource::Typed).await;
    assert_eq!(wrote, crate::store::state::Wrote::Done(1));

    // The turn is laid version 1 and its run held open.
    let item = format!(r#"[{{"entry":"{plan}","read":2,"value":{{"x":9}}}}]"#);
    *st.body.lock().unwrap() = (item.clone(), item);
    *st.fake.hold.lock().unwrap() = true;
    let (status, _, said) = ask(&st.surface, &turn(&karl, "write"), &st.o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    assert_eq!(st.fake.laid.lock().unwrap().len(), 1, "the turn was laid");
    let (_, wrote) = save(&s, &bea, &karl, &plan, 1, "{\"x\":2}", PersonSource::Typed).await;
    assert_eq!(wrote, crate::store::state::Wrote::Done(2));
    let ends: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn_end")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(ends, 0, "the save was made during the turn");
    *st.fake.hold.lock().unwrap() = false;
    ended(&s, 1).await;

    let said = s.state_proposal_said(&karl).await.unwrap();
    assert!(said.is_some(), "the file was read back");
    let head = s.state_draft_head(&plan).await.unwrap().unwrap();
    assert_eq!(
        (head.version, head.value.as_str()),
        (2, "{\"x\":2}"),
        "the item landed over a value its turn was never laid: {said:?}"
    );
    assert_eq!(s.state_held_open(&karl).await.unwrap().len(), 1);
}
