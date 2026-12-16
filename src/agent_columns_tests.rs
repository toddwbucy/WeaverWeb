//! conforms: web-a-columns-place-and-width-are-kept-per-person
//! conforms: web-a-table-opens-wide
//!
//! **The agent page's columns, kept per person** (Spec 6.3, act 3a): each
//! change is a row of the person's own (migration `0074`), the latest drawn
//! at the page's draw and as `/agent-page/columns.css`, the browser's copy
//! drawn only where the person has kept none. **A table opens wide**: the
//! state entries and each table holding live rows, for every grant holder.
//! Against the real router and store; no test reaches an agent.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::{form, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::prepare_rows_tests::{prepared, row_form, save};
use crate::state_value::Shape;
use crate::store::state::PersonSource;
use crate::store::state_tests::{declare, save as save_entry};
use crate::store::{AgentId, Store};
use crate::surfaces::agent_columns::{COOKIE, REFUSED, STYLESHEET_PATH, WRITE_PATH};
use crate::surfaces::wide::{CELL_MOST, ENTRIES_SAID, NO_ENTRIES, ROWS_SAID};
use crate::verbs_tests::{Operated, operated};

/// A request under a session's cookie where one is named, the layout's
/// cookie where one is named, htmx's header where asked, and a form's body
/// where one is given.
pub(crate) async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<String>,
    session: Option<&str>,
    layout: Option<&str>,
    htmx: bool,
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN);
    let mut cookies = Vec::new();
    if let Some(session) = session {
        cookies.push(format!("__Host-weaver_session={session}"));
    }
    if let Some(layout) = layout {
        cookies.push(format!("{COOKIE}={layout}"));
    }
    if !cookies.is_empty() {
        request = request.header(header::COOKIE, cookies.join("; "));
    }
    if htmx {
        request = request.header("hx-request", "true");
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(body)
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (
        status,
        headers,
        decoded(std::str::from_utf8(&bytes).unwrap()),
    )
}

/// The stylesheet as `session` (and the layout's cookie) reads it.
async fn sheet(o: &Operated, session: Option<&str>, layout: Option<&str>) -> String {
    let (status, headers, css) = send(
        &o.rig.app,
        "GET",
        STYLESHEET_PATH,
        None,
        session,
        layout,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{css}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        headers[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/css"),
        "{headers:?}"
    );
    css
}

/// The agent page at `query` as `session` reads it.
pub(crate) async fn page(o: &Operated, session: &str, query: &str) -> (StatusCode, String) {
    let (status, _, page) = send(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop{query}", o.karl),
        None,
        Some(session),
        None,
        false,
    )
    .await;
    (status, page)
}

/// A side column's opening tag on the agent page.
pub(crate) fn aside_of<'p>(page: &'p str, id: &str) -> &'p str {
    let at = page
        .find(&format!("id=\"{id}\" data-col"))
        .unwrap_or_else(|| panic!("{id}: {page}"));
    let start = page[..at].rfind("<aside").unwrap();
    &page[start..at + page[at..].find('>').unwrap()]
}

/// How many layouts `person` has kept.
async fn kept(s: &Store, person: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM agent_page_columns WHERE person_id = $1")
        .bind(person)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The default as the stylesheet draws it: the ring, the tables column,
/// the Details column, the chat, and no width kept.
const DEFAULT_SHEET: [&str; 4] = [
    ".ring-drawing { --ring-order: 0; }",
    ".ring-tables { --ring-order: 1; }",
    ".ring-details { --ring-order: 2; }",
    ".ring-chat { --ring-order: 3; }",
];

/// **A change is kept for its person and drawn on their next page**: a
/// move from the form answers 303 to the agent page it names, its query
/// kept, and the layout's cookie; the person's stylesheet and page draw
/// the tables column first and its move left drawn off; another person's
/// stylesheet is still the default, and a second change starts from the
/// first. Perturbation (measured 2026-12-15): read the default in place of
/// the person's row (`store.page_columns(..)` taken as `Ok(None)` in
/// `agent_columns::drawn`), and the stylesheet after the move draws the
/// default.
#[tokio::test]
async fn a_change_is_kept_for_its_person_and_drawn_on_their_next_page() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let moved = form(&[
        ("act", "move"),
        ("column", "tables"),
        ("to", "left"),
        ("agent", &o.karl),
        ("query", "step=classin"),
    ]);
    let (status, headers, body) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(moved),
        Some(&o.bea_session),
        None,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers[header::LOCATION],
        format!("/agents/{}/loop?step=classin", o.karl).as_str()
    );
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    assert!(
        cookie.starts_with(&format!("{COOKIE}=trdc.-.-.-.-.-;")),
        "{cookie}"
    );
    for attribute in [
        "Path=/",
        "Secure",
        "HttpOnly",
        "SameSite=Strict",
        "Max-Age=",
    ] {
        assert!(cookie.contains(attribute), "{attribute}: {cookie}");
    }
    assert_eq!(kept(&s, &o.bea).await, 1);
    let css = sheet(&o, Some(&o.bea_session), None).await;
    assert!(css.contains(".ring-tables { --ring-order: 0; }"), "{css}");
    assert!(css.contains(".ring-drawing { --ring-order: 1; }"), "{css}");
    assert!(css.contains(".ring-details { --ring-order: 2; }"), "{css}");
    assert!(css.contains(".ring-chat { --ring-order: 3; }"), "{css}");
    assert!(!css.contains("--ring-col-w"), "{css}");
    // The page draws the order, the tables column's left move drawn off.
    let (status, bea_page) = page(&o, &o.bea_session, "").await;
    assert_eq!(status, StatusCode::OK, "{bea_page}");
    assert!(
        bea_page.contains("data-order=\"tables,ring,details,chat\""),
        "{bea_page}"
    );
    assert!(
        bea_page.contains("aria-label=\"Move the tables column left\" disabled"),
        "{bea_page}"
    );
    assert!(
        !bea_page.contains("aria-label=\"Move the tables column right\" disabled"),
        "{bea_page}"
    );
    assert!(
        bea_page.contains("<link rel=\"stylesheet\" href=\"/agent-page/columns.css\">"),
        "{bea_page}"
    );
    // Another person's layout is their own.
    let css = sheet(&o, Some(&cay_session), None).await;
    for rule in DEFAULT_SHEET {
        assert!(css.contains(rule), "{rule}: {css}");
    }
    let (_, cay_page) = page(&o, &cay_session, "").await;
    assert!(
        cay_page.contains("data-order=\"ring,tables,details,chat\""),
        "{cay_page}"
    );
    // A second change starts from the first: the chat moved left stands
    // before the Details column.
    let (status, _, body) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(form(&[("act", "move"), ("column", "chat"), ("to", "left")])),
        Some(&o.bea_session),
        None,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(kept(&s, &o.bea).await, 2);
    let css = sheet(&o, Some(&o.bea_session), None).await;
    assert!(css.contains(".ring-tables { --ring-order: 0; }"), "{css}");
    assert!(css.contains(".ring-drawing { --ring-order: 1; }"), "{css}");
    assert!(css.contains(".ring-chat { --ring-order: 2; }"), "{css}");
    assert!(css.contains(".ring-details { --ring-order: 3; }"), "{css}");
    // A form naming no agent goes back to the Agents list.
    let (_, headers, _) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(form(&[("act", "reset"), ("agent", "/elsewhere")])),
        Some(&o.bea_session),
        None,
        false,
    )
    .await;
    assert_eq!(headers[header::LOCATION], "/agents");
}

/// **The browser's copy is the first visit's fallback, and a kept row
/// wins**: a person with no row is drawn from their cookie; once they keep
/// a change (applied over the cookie's layout), a different cookie is not
/// read; a request with no session is drawn from the cookie alone, and a
/// cookie this module did not write is the default. Perturbation (measured
/// 2026-12-15): read the cookie before the row (the `.or_else` order
/// swapped in `agent_columns::drawn`), and the stylesheet under the later
/// cookie draws the cookie.
#[tokio::test]
async fn the_browsers_copy_is_the_first_visits_fallback_and_a_kept_row_wins() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let css = sheet(&o, Some(&o.bea_session), Some("ctrd.-.-.500.-.-")).await;
    assert!(
        css.contains(".ring-chat { --ring-order: 0; --ring-col-w: 500px; }"),
        "{css}"
    );
    assert!(css.contains(".ring-drawing { --ring-order: 2; }"), "{css}");
    // The change applies over the cookie's layout, and is a row.
    let (status, headers, body) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(form(&[("act", "fold"), ("column", "tables")])),
        Some(&o.bea_session),
        Some("ctrd.-.-.500.-.-"),
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert!(headers.get(header::LOCATION).is_none(), "{headers:?}");
    assert!(
        headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .starts_with(&format!("{COOKIE}=ctrd.-.-.500.t.-;")),
        "{headers:?}"
    );
    assert_eq!(kept(&s, &o.bea).await, 1);
    let stored = s.page_columns(&o.bea, "agent").await.unwrap().unwrap();
    assert_eq!(stored.arrangement, "chat,tables,ring,details");
    assert_eq!(stored.chat_width, Some(500));
    assert!(stored.tables_folded && !stored.chat_folded, "{stored:?}");
    // The row wins over a later cookie.
    let css = sheet(&o, Some(&o.bea_session), Some("rtdc.-.-.-.-.-")).await;
    assert!(
        css.contains(".ring-chat { --ring-order: 0; --ring-col-w: 500px; }"),
        "{css}"
    );
    // No session: the cookie alone, and a cookie not of this shape the
    // default.
    let css = sheet(&o, None, Some("trdc.400.-.-.-.-")).await;
    assert!(
        css.contains(".ring-tables { --ring-order: 0; --ring-col-w: 400px; }"),
        "{css}"
    );
    // A copy of act 3a's three columns is not of this shape: the default.
    for odd in [
        "rrdc.-.-.-.-.-",
        "rtdc.100.-.-.-.-",
        "rtdc.-.-.-.x.-",
        "rtdc.-.-.-.-.r",
        "rtdc.-.-.-.-",
        "rtc.-.-.-.-",
        "<b>",
    ] {
        let css = sheet(&o, None, Some(odd)).await;
        for rule in DEFAULT_SHEET {
            assert!(css.contains(rule), "{odd}: {rule}: {css}");
        }
    }
}

/// **An ask this module does not write is refused, 400, with no row**,
/// and a request with no session is refused as every surface refuses one,
/// with no row. Perturbation (measured 2026-12-15): take an unknown act as
/// a reset (`_ => return None` taken as `_ => next = Layout::default()` in
/// `agent_columns::applied`), and the unknown act is kept as a row.
#[tokio::test]
async fn an_ask_this_module_does_not_write_is_refused_with_no_row() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let asks: &[&[(&str, &str)]] = &[
        &[("act", "drop")],
        &[("act", "home"), ("column", "ring")],
        &[("act", "move"), ("column", "ring"), ("to", "left")],
        &[("act", "move"), ("column", "tables"), ("to", "up")],
        &[("act", "move"), ("column", "tables")],
        &[("act", "fold"), ("column", "ring")],
        &[("act", "open"), ("column", "nope")],
        &[("act", "width"), ("column", "chat"), ("px", "-5")],
        &[("act", "width"), ("column", "chat"), ("px", "")],
        &[("act", "width"), ("column", "chat"), ("px", "123456")],
        &[("act", "width"), ("column", "ring"), ("px", "400")],
        &[("act", "arrange"), ("order", "ring,ring,chat")],
        &[("act", "arrange"), ("order", "ring,tables")],
        &[],
    ];
    for ask in asks {
        let (status, headers, body) = send(
            &o.rig.app,
            "POST",
            WRITE_PATH,
            Some(form(ask)),
            Some(&o.bea_session),
            None,
            false,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{ask:?}: {body}");
        assert_eq!(body, REFUSED, "{ask:?}");
        assert!(headers.get(header::SET_COOKIE).is_none(), "{ask:?}");
    }
    assert_eq!(kept(&s, &o.bea).await, 0);
    let (status, headers, _) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(form(&[("act", "reset")])),
        None,
        None,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(headers.get(header::SET_COOKIE).is_none(), "{headers:?}");
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM agent_page_columns")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(total, 0);
}

/// **A fold draws the column's rail, an opening draws it again, and a width
/// is the hub's**: the page's aside carries `folded` and its rail's open
/// form; a width past the ceiling is kept at it; a width under the floor
/// folds the column and keeps its width; Home opens it at its default
/// width; an opening, a width and Home each mark the column opened last,
/// which the page hands the module; an arrangement is kept whole, and each
/// side column is drawn on its side of the ring. Perturbations (measured
/// 2026-12-15): keep a width as asked (`px.min(WIDTH.1)` taken as `px` in
/// `agent_columns::applied`), and the width 5000 meets the store's CHECK as
/// a fault; draw no fold on the chat's aside in `ring_page.html`, and its
/// aside lacks `folded`; leave an opening unmarked (`next.mark_opened(col)`
/// dropped from the `open` arm), and the opened order lacks the chat.
#[tokio::test]
async fn a_fold_draws_its_rail_and_a_width_is_the_hubs() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let post = |ask: Vec<(&'static str, String)>| {
        let fields: Vec<(&str, &str)> = ask.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let body = form(&fields);
        let app = o.rig.app.clone();
        let session = o.bea_session.clone();
        async move {
            let (status, _, body) = send(
                &app,
                "POST",
                WRITE_PATH,
                Some(body),
                Some(&session),
                None,
                true,
            )
            .await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        }
    };
    let latest = || async { s.page_columns(&o.bea, "agent").await.unwrap().unwrap() };
    post(vec![("act", "fold".into()), ("column", "chat".into())]).await;
    let (_, folded) = page(&o, &o.bea_session, "").await;
    let chat = aside_of(&folded, "chat");
    assert!(
        chat.contains("class=\"ring-chat ring-col folded\""),
        "{chat}"
    );
    assert!(chat.contains("data-side=\"right\""), "{chat}");
    assert!(
        !aside_of(&folded, "ring-tables").contains("folded"),
        "{folded}"
    );
    assert!(folded.contains("aria-label=\"Open the chat\""), "{folded}");
    assert_eq!(latest().await.opened, "", "a fold opens nothing");
    post(vec![("act", "open".into()), ("column", "chat".into())]).await;
    let (_, opened) = page(&o, &o.bea_session, "").await;
    assert!(!aside_of(&opened, "chat").contains("folded"), "{opened}");
    assert_eq!(latest().await.opened, "chat");
    post(vec![
        ("act", "width".into()),
        ("column", "tables".into()),
        ("px", "5000".into()),
    ])
    .await;
    assert_eq!(latest().await.opened, "chat,tables", "the latest last");
    let css = sheet(&o, Some(&o.bea_session), None).await;
    assert!(
        css.contains(".ring-tables { --ring-order: 1; --ring-col-w: 4096px; }"),
        "{css}"
    );
    let (_, widened) = page(&o, &o.bea_session, "").await;
    assert!(widened.contains("aria-valuenow=\"4096\""), "{widened}");
    assert!(widened.contains("data-opened=\"chat,tables\""), "{widened}");
    // Under the floor: folded, its width kept.
    post(vec![
        ("act", "width".into()),
        ("column", "tables".into()),
        ("px", "12".into()),
    ])
    .await;
    let under = latest().await;
    assert!(under.tables_folded, "{under:?}");
    assert_eq!(under.tables_width, Some(4096));
    // Home: open at the default width, opened last.
    post(vec![("act", "home".into()), ("column", "tables".into())]).await;
    let home = latest().await;
    assert!(
        !home.tables_folded && home.tables_width.is_none(),
        "{home:?}"
    );
    let (_, homed) = page(&o, &o.bea_session, "").await;
    assert!(
        homed.contains("aria-valuenow=\"416\" data-default=\"416\""),
        "{homed}"
    );
    post(vec![
        ("act", "width".into()),
        ("column", "chat".into()),
        ("px", "500".into()),
    ])
    .await;
    post(vec![
        ("act", "arrange".into()),
        ("order", "chat,ring,tables,details".into()),
    ])
    .await;
    let css = sheet(&o, Some(&o.bea_session), None).await;
    assert!(
        css.contains(".ring-chat { --ring-order: 0; --ring-col-w: 500px; }"),
        "{css}"
    );
    assert!(css.contains(".ring-tables { --ring-order: 2; }"), "{css}");
    let (_, arranged) = page(&o, &o.bea_session, "").await;
    assert!(
        aside_of(&arranged, "chat").contains("data-side=\"left\""),
        "{arranged}"
    );
}

/// **Two changes at once are both kept** (the Planner's review of #454):
/// the latest row is read and the new one written under one lock of the
/// person's, so a change posted while another is in flight is applied over
/// it rather than over the row both read. Each round posts two changes to
/// the two side columns at once, and the latest row carries both.
/// Perturbation (measured 2026-12-16): take no lock in
/// `Store::change_page_columns`, and a round's latest row carries one.
#[tokio::test]
async fn two_changes_at_once_are_both_kept() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let post = |act: &'static str, column: &'static str| {
        let app = o.rig.app.clone();
        let session = o.bea_session.clone();
        async move {
            let (status, _, body) = send(
                &app,
                "POST",
                WRITE_PATH,
                Some(form(&[("act", act), ("column", column)])),
                Some(&session),
                None,
                true,
            )
            .await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        }
    };
    for (round, act) in ["fold", "open", "fold", "open"].into_iter().enumerate() {
        tokio::join!(post(act, "tables"), post(act, "chat"));
        let latest = s.page_columns(&o.bea, "agent").await.unwrap().unwrap();
        let folded = act == "fold";
        assert_eq!(
            (latest.tables_folded, latest.chat_folded),
            (folded, folded),
            "round {round}: {latest:?}"
        );
        assert_eq!(kept(&s, &o.bea).await, 2 * (round as i64 + 1));
    }
}

/// **A change that leaves the layout as it stands keeps no row** (the
/// Planner's review of #454): a move at the edge, a fold of a folded
/// column, the same width again and the default asked of the default each
/// answer as a change does, the cookie set, and add no row. Perturbation
/// (measured 2026-12-16): keep every change (the `next == from` arm dropped
/// in `agent_columns::set`), and the fold of the folded column is a row.
#[tokio::test]
async fn a_change_that_changes_nothing_keeps_no_row() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let post = |fields: Vec<(&'static str, &'static str)>| {
        let app = o.rig.app.clone();
        let session = o.bea_session.clone();
        async move {
            let (status, headers, body) = send(
                &app,
                "POST",
                WRITE_PATH,
                Some(form(&fields)),
                Some(&session),
                None,
                true,
            )
            .await;
            assert_eq!(status, StatusCode::NO_CONTENT, "{fields:?}: {body}");
            assert!(headers.get(header::SET_COOKIE).is_some(), "{fields:?}");
        }
    };
    post(vec![("act", "reset")]).await;
    post(vec![("act", "move"), ("column", "chat"), ("to", "right")]).await;
    assert_eq!(kept(&s, &o.bea).await, 0, "the default and the edge");
    post(vec![("act", "fold"), ("column", "tables")]).await;
    post(vec![("act", "fold"), ("column", "tables")]).await;
    assert_eq!(kept(&s, &o.bea).await, 1, "a fold of a folded column");
    post(vec![("act", "width"), ("column", "chat"), ("px", "500")]).await;
    post(vec![("act", "width"), ("column", "chat"), ("px", "500")]).await;
    assert_eq!(kept(&s, &o.bea).await, 2, "the same width");
}

/// **A kept layout is never changed**: an update, a delete and a truncate
/// of the rows are each refused by the store. Perturbation (measured
/// 2026-12-15): drop the update trigger from `0074`, and the update stands.
#[tokio::test]
async fn a_kept_layout_is_never_changed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let (status, _, body) = send(
        &o.rig.app,
        "POST",
        WRITE_PATH,
        Some(form(&[("act", "fold"), ("column", "tables")])),
        Some(&o.bea_session),
        None,
        true,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    for statement in [
        "UPDATE agent_page_columns SET tables_folded = false",
        "DELETE FROM agent_page_columns",
        "TRUNCATE agent_page_columns",
    ] {
        let refused = sqlx::query(statement)
            .execute(&s.pool)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains("append-only"), "{statement}: {refused}");
    }
    assert_eq!(kept(&s, &o.bea).await, 1);
}

/// **A table opens wide**: the entries and a table holding live rows, each
/// in its own wide view, linked from the tables column, the database's
/// entries and the table's rows; an observer reads them, a person with no
/// grant reads 404 as for an unknown agent; a view of no table with rows,
/// or of a name not an identifier, is 404; a long value is cut and said;
/// every value is escaped. Perturbation (measured 2026-12-15): open any
/// table named (the `state_tables_with_rows` check taken as passing in
/// `wide::rows`), and the view of a table with no rows answers 200; link
/// the entries whether any is declared (in `ring::page`), and the column
/// links them before the first.
#[tokio::test]
async fn a_table_opens_wide() {
    let Some((o, v1, cay, dee)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    // No entry yet: the view says so and the column links no entries.
    let (status, empty) = page(&o, &o.bea_session, "?wide=entries").await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert!(empty.contains(NO_ENTRIES), "{empty}");
    let (_, ring) = page(&o, &o.bea_session, "").await;
    assert!(!ring.contains("id=\"open-wide\""), "{ring}");
    assert!(!s.state_entries_exist(&karl).await.unwrap());
    let long = "y".repeat(CELL_MOST + 40);
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "1"), ("label", &long)]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "2"), ("label", "<b>two</b>")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    // The bounded read: the first rows asked, and how many there are.
    let (first, all) = s.state_rows_first(&karl, "node", 1).await.unwrap();
    assert_eq!((first.len(), all), (1, 2));
    assert_eq!(first[0].key, "1");
    let (notes, _) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    assert!(s.state_entries_exist(&karl).await.unwrap());
    save_entry(
        &s,
        &o.bea,
        &karl,
        &notes,
        1,
        "\"a note\"",
        PersonSource::Typed,
    )
    .await;
    // The tables column links both.
    let (_, ring) = page(&o, &o.bea_session, "").await;
    let links = ring.split("id=\"open-wide\"").nth(1).expect(&ring);
    assert!(
        links.contains(&format!("/agents/{}/loop?wide=entries", o.karl)),
        "{links}"
    );
    assert!(
        links.contains(&format!("/agents/{}/loop?wide=rows&of=node", o.karl)),
        "{links}"
    );
    // The entries' view.
    let (status, entries) = page(&o, &o.bea_session, "?wide=entries").await;
    assert_eq!(status, StatusCode::OK, "{entries}");
    assert!(entries.contains(ENTRIES_SAID), "{entries}");
    assert!(
        entries.contains("<table class=\"wide-table\">"),
        "{entries}"
    );
    assert!(entries.contains("<td>notes</td><td>text</td>"), "{entries}");
    // The table's view, its columns in the staged schema's order.
    let (status, raw_headers, raw) = send(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop?wide=rows&of=node", o.karl),
        None,
        Some(&o.bea_session),
        None,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{raw}");
    assert_eq!(raw_headers[header::CACHE_CONTROL], "no-store");
    assert!(raw.contains(ROWS_SAID), "{raw}");
    assert!(
        raw.contains("<th scope=\"col\">Key</th><th scope=\"col\">label</th><th scope=\"col\">id</th><th scope=\"col\">tags</th>"),
        "{raw}"
    );
    assert!(
        raw.contains(&format!("{} (cut)", "y".repeat(CELL_MOST))),
        "{raw}"
    );
    assert!(!raw.contains(&"y".repeat(CELL_MOST + 1)), "{raw}");
    // Escaped: the raw body holds no tag of the value's.
    let (_, _, undecoded) = crate::admin_tests::send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop?wide=rows&of=node", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert!(!undecoded.contains("<b>two</b>"), "{undecoded}");
    // An observer reads them; a person with no grant reads 404.
    let (status, _) = page(&o, &cay, "?wide=rows&of=node").await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = page(&o, &dee, "?wide=entries").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for query in [
        "?wide=rows&of=other",
        "?wide=rows&of=Node",
        "?wide=rows",
        "?wide=all",
    ] {
        let (status, body) = page(&o, &o.bea_session, query).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{query}: {body}");
    }
    // The database's entries and the table's rows link their wide views.
    let (_, database) = page(&o, &o.bea_session, "?database=open").await;
    assert!(database.contains("id=\"entries-wide\""), "{database}");
    let (_, _, schema) = crate::admin_tests::send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/prepare/schema?version={v1}&table=0", o.karl),
        None,
        &o.bea_session,
    )
    .await;
    assert!(
        decoded(&schema).contains(&format!(
            "<a href=\"/agents/{}/loop?wide=rows&of=node\" id=\"rows-wide\">",
            o.karl
        )),
        "{schema}"
    );
}

/// **The columns' module draws a change and keeps it by the one write
/// alone** (Spec 6.3, act 3a): it is served as a module at its own route;
/// its one request is htmx's post to the write, of the bounds the server
/// holds; a form's change goes by that one write, in turn after any width
/// the keys set, and is drawn only once the server answered 2xx; it writes
/// no markup and touches no storage, the server keeping the layout.
/// Perturbations (measured 2026-12-15): draw a form's change whatever the
/// answer (the status check dropped), and it fails; post a width to any
/// other address, and it fails; and on CodeRabbit's review of #453
/// (measured 2026-12-16): let htmx post a form beside the one write, keep
/// a width the keys set for one column when another's keys are pressed, or
/// keep a released width unclamped, and it fails.
#[tokio::test]
async fn the_columns_module_keeps_a_change_by_the_one_write_alone() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let (status, headers, served) = send(
        &o.rig.app,
        "GET",
        "/assets/surfaces/agent_columns.js",
        None,
        Some(&o.bea_session),
        None,
        false,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get("content-type").and_then(|v| v.to_str().ok()),
        Some("text/javascript; charset=utf-8")
    );
    let module = include_str!("../assets/surfaces/agent_columns.js");
    assert_eq!(served, decoded(module));
    let code: String = module
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        code.contains(&format!("const WRITE = \"{WRITE_PATH}\";")),
        "{code}"
    );
    let (floor, ceiling) = crate::surfaces::agent_columns::WIDTH;
    assert!(code.contains(&format!("const FLOOR = {floor};")), "{code}");
    assert!(
        code.contains(&format!("const CEILING = {ceiling};")),
        "{code}"
    );
    // The hub's measures: the rail, the gap, the step, and the ring's floor
    // as the page hands it.
    for pin in [
        "const RAIL = 44;",
        "const GAP = 16;",
        "const STEP = 16;",
        "const GIVE_WAY = [\"chat\", \"tables\", \"details\"];",
        "const SIDES = [\"tables\", \"details\", \"chat\"];",
        "  let ring = total - SIDES.length * GAP - SIDES.reduce((sum, id) => sum + sides[id].width, 0);",
        "keep({ act: \"home\", column: id });",
    ] {
        assert!(code.contains(pin), "{pin}: {code}");
    }
    let (_, page) = page(&o, &o.bea_session, "").await;
    assert!(
        page.contains(&format!(
            "data-ring-floor=\"{}\"",
            crate::surfaces::agent_columns::RING_FLOOR
        )),
        "{page}"
    );
    assert_eq!(code.matches(".ajax(").count(), 1, "{code}");
    assert!(
        code.contains(
            ".ajax(\"POST\", WRITE, { source: grid, values: { ...back, ...values }, swap: \"none\" })"
        ),
        "{code}"
    );
    // The Planner's review of #454: a held gap's preview is not drawn over
    // by a resize; the writes go one at a time, each answered before the
    // next; one not answered 2xx is said and ends the writing; a width the
    // keys set is sent before a fold.
    for pin in [
        "      if (!holding) draw();",
        "    chain = chain.then(async () => {",
        "      if (!(await send(values))) {",
        "        if (unkept) unkept.hidden = false;",
        "    done(status >= 200 && status < 300);",
        "        flush();\n        kept.folded[id] = true;",
    ] {
        assert!(code.contains(pin), "{pin}: {code}");
    }
    assert!(
        page.contains(&format!(
            "<p class=\"note\" id=\"columns-unkept\" role=\"status\" hidden>{}</p>",
            crate::surfaces::agent_columns::UNKEPT
        )),
        "{page}"
    );
    // A form's change is drawn on a 2xx alone: it goes by the one write,
    // htmx's own post of the form stopped, after the width the keys set,
    // and is drawn by the write's answer once kept. Once a write is not
    // kept, no form is sent (CodeRabbit's review of #453).
    for pin in [
        "      event.preventDefault();\n      event.stopPropagation();",
        "      if (broken || !SIDES.includes(id)) return;",
        "      flush();\n      keep(values, () => {",
        "      } else if (onKept) {\n        onKept();",
        "        if (!holding) draw();",
        "    true,\n  );",
        // A width the keys set for one column is sent before another's.
        "    if (pending && pending.values.column !== values.column) flush();",
        // The gap says the width drawn, and a rail says it is folded.
        "        const width = shown && !folded ? shown.sides[id].width : kept.widths[id];",
        "        if (folded) gaps[id].setAttribute(\"aria-valuetext\", `Folded, ${width} pixels when open`);",
        // A released width is held under what the ring can give then.
        "      const width = Math.min(was.width, Math.min(CEILING, Math.max(now + room(), now < FLOOR ? FLOOR : 0)));",
        "        keep({ act: \"width\", column: id, px: String(width) });",
    ] {
        assert!(code.contains(pin), "{pin}: {code}");
    }
    let gate = code
        .find("if (!(await send(values))) {")
        .expect("the status gate");
    let applied = code
        .find("const at = kept.order.indexOf(id);")
        .expect("the draw");
    assert!(gate < applied, "{code}");
    assert!(
        !code.contains("htmx:afterRequest\", (event) => {\n    const form"),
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
        "localStorage",
        "sessionStorage",
        "indexedDB",
        "document.cookie",
    ] {
        assert!(!code.contains(never), "the columns' module uses {never}");
    }
}
