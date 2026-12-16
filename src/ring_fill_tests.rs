//! conforms: web-the-selection-fills-the-columns-with-its-rows
//!
//! **The selection fills the columns** (Spec 6.3, 6.4; act 3b), against the
//! real router and store: what each selection draws in the tables column
//! and the Details column, for a person whose grant carries `seed`, an
//! observer and a person with no grant; each write in the Details column
//! answered there; and a layout kept before the Details column read with
//! it.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::form;
use crate::loop_tests::decoded;
use crate::passkeys_tests::ORIGIN;
use crate::prepare_rows_tests::{nodes_named, prepared, row_form, save, stage};
use crate::state_value::Shape;
use crate::store::AgentId;
use crate::store::state::PersonSource;
use crate::store::state_tests::{declare, save as save_entry};
use crate::surfaces::agent_columns::{STYLESHEET_PATH, WRITE_PATH};
use crate::surfaces::prepare_rows::ROWS_NOT_STAGED;
use crate::surfaces::ring_fill::{DETAILS_NONE, ENTRIES_SAID, NOT_STAGED, ROWS_SAID};
use crate::verbs_tests::Operated;

/// A request as the page's browser sends it: the session, htmx's header
/// where `htmx` names the element it targets (`Some("")` for none); the
/// body with its entities decoded.
async fn send(
    o: &Operated,
    method: &str,
    uri: &str,
    body: Option<String>,
    session: &str,
    htmx: Option<&str>,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, raw) = send_raw(o, method, uri, body, session, htmx).await;
    (status, headers, decoded(&raw))
}

/// [`send`], the body as the server wrote it, its escaping read.
async fn send_raw(
    o: &Operated,
    method: &str,
    uri: &str,
    body: Option<String>,
    session: &str,
    htmx: Option<&str>,
) -> (StatusCode, HeaderMap, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"));
    if let Some(target) = htmx {
        request = request.header("hx-request", "true");
        if !target.is_empty() {
            request = request.header("hx-target", target);
        }
    }
    let body = match body {
        Some(body) => {
            request = request.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(body)
        }
        None => Body::empty(),
    };
    let response = o
        .rig
        .app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 22)
        .await
        .unwrap();
    (
        status,
        headers,
        std::str::from_utf8(&bytes).unwrap().to_owned(),
    )
}

async fn page(o: &Operated, session: &str, query: &str) -> (StatusCode, String) {
    let at = format!("/agents/{}/loop{query}", o.karl);
    let (status, _, page) = send(o, "GET", &at, None, session, None).await;
    (status, page)
}

/// The tables column's aside and the Details column's, each as drawn.
fn column<'p>(page: &'p str, id: &str) -> &'p str {
    let at = page
        .find(&format!("id=\"{id}\""))
        .unwrap_or_else(|| panic!("{id}: {page}"));
    let start = page[..at].rfind("<aside").unwrap();
    let end = page[at..].find("</aside>").unwrap();
    &page[start..at + end]
}

/// The row a 303 answered names, from its `Location`.
fn row_of(headers: &HeaderMap) -> String {
    let to = headers[header::LOCATION].to_str().unwrap();
    to.split("row=").nth(1).unwrap().to_owned()
}

/// **What each selection fills the columns with**, for each reader: the
/// whole database with nothing selected; the system prompt's box; the
/// entries' list and an entry's box in the Details column, or the declare
/// form; a staged table's rows and a row's form, or a new row's; and none
/// of a form for an observer, nothing for a person with no grant. A name
/// the agent does not hold answers 404.
///
/// Perturbations (measured 2026-12-16): read no entry from the query
/// (`fill_of`'s `entry` member dropped), and the entry's selection draws
/// neither its list nor its box; link every row whatever is staged (in
/// `ring_fill::rows_list`), and the table no staged schema declares lists
/// no unlinked key; draw a cell `|safe` in `ring_rows_list.html`, and the
/// body holds the raw tag.
#[tokio::test]
async fn the_selection_fills_the_columns_with_its_rows() {
    let Some((o, v1, cay, dee)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (status, headers, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "1"), ("label", "one")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let r1 = row_of(&headers);
    let (status, _, body) = save(
        &o,
        &o.bea_session,
        row_form(&v1, "", 0, &[("id", "2"), ("label", "<b>two</b>")]),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (notes, _) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    save_entry(
        &s,
        &o.bea,
        &karl,
        &notes,
        0,
        "\"a note\"",
        PersonSource::Typed,
    )
    .await;
    let at = |q: &str| format!("/agents/{}/loop?{q}", o.karl);

    // **Nothing selected**: what Weaver Web keeps, beside the twelve, and
    // the Details column its rail with nothing in it.
    let (status, whole) = page(&o, &o.bea_session, "").await;
    assert_eq!(status, StatusCode::OK, "{whole}");
    let kept = whole.split("id=\"ring-kept\"").nth(1).expect(&whole);
    for (href, holds) in [
        (at("table=prompts"), "its box and the save points"),
        (at("entries=open"), "1 of 32 live entries"),
        (at("rows=node"), "2 live rows"),
    ] {
        assert!(
            kept.contains(&format!("<a href=\"{href}\">")),
            "{href}: {kept}"
        );
        assert!(kept.contains(holds), "{holds}: {kept}");
    }
    let details = column(&whole, "ring-details-title");
    assert!(details.contains(" folded\""), "{details}");
    assert!(details.contains("data-empty"), "{details}");
    assert!(details.contains(DETAILS_NONE), "{details}");
    assert!(!details.contains("col-gap"), "{details}");

    // **The system prompt**: its box, loaded from its own address.
    let (_, prompt) = page(&o, &o.bea_session, "?table=prompts").await;
    assert!(
        column(&prompt, "ring-tables-title").contains(&format!(
            "<div id=\"prompt-box\" hx-get=\"/agents/{}/prepare/prompt\" hx-trigger=\"load\"",
            o.karl
        )),
        "{prompt}"
    );
    let (_, step) = page(&o, &o.bea_session, "?step=prompt").await;
    assert!(step.contains("id=\"prompt-box\""), "{step}");
    let (_, other) = page(&o, &o.bea_session, "?step=classin").await;
    assert!(!other.contains("id=\"prompt-box\""), "{other}");

    // **The entries' list**, each a link selecting it; nothing in Details.
    let (status, list) = page(&o, &o.bea_session, "?entries=open").await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let tables = column(&list, "ring-tables-title");
    assert!(tables.contains(ENTRIES_SAID), "{tables}");
    assert!(
        tables.contains(&format!(
            "<td class=\"mono\"><a href=\"{}\">notes</a></td><td>text</td><td class=\"mono\">\"a note\"</td>",
            at(&format!("entry={notes}"))
        )),
        "{tables}"
    );
    assert!(
        tables.contains(&format!(
            "<a href=\"{}\" id=\"entries-new\">",
            at("entry=new")
        )),
        "{tables}"
    );
    assert!(
        column(&list, "ring-details-title").contains("data-empty"),
        "{list}"
    );

    // **An entry selected**: its box in Details, its forms answering there.
    let (status, one) = page(&o, &o.bea_session, &format!("?entry={notes}")).await;
    assert_eq!(status, StatusCode::OK, "{one}");
    assert!(
        column(&one, "ring-tables-title").contains("aria-current=\"true\">notes</a>"),
        "{one}"
    );
    let details = column(&one, "ring-details-title");
    assert!(!details.contains("data-empty"), "{details}");
    assert!(details.contains("The entry notes"), "{details}");
    assert!(details.contains("<div id=\"entry-details\">"), "{details}");
    assert!(
        details.contains(&format!("id=\"entry-{notes}\"")),
        "{details}"
    );
    assert!(
        details.contains(&format!(
            "hx-post=\"/agents/{}/prepare/entries/{notes}/drafts\" hx-target=\"#entry-details\"",
            o.karl
        )),
        "{details}"
    );
    assert!(!details.contains("Declare an entry"), "{details}");
    assert!(!details.contains("live entries."), "{details}");
    // The declare form, for a person who may write.
    let (status, new) = page(&o, &o.bea_session, "?entry=new").await;
    assert_eq!(status, StatusCode::OK, "{new}");
    let details = column(&new, "ring-details-title");
    assert!(details.contains("A new entry"), "{details}");
    assert!(details.contains("<h3>Declare an entry</h3>"), "{details}");
    assert!(
        details.contains(&format!(
            "hx-post=\"/agents/{}/prepare/entries\" hx-target=\"#entry-details\"",
            o.karl
        )),
        "{details}"
    );

    // **A staged table's rows**, by key, each a link selecting it.
    let (status, rows) = page(&o, &o.bea_session, "?rows=node").await;
    assert_eq!(status, StatusCode::OK, "{rows}");
    let tables = column(&rows, "ring-tables-title");
    assert!(tables.contains(ROWS_SAID), "{tables}");
    assert!(tables.contains("Rows of node"), "{tables}");
    assert!(
        tables.contains(&format!(
            "<td class=\"mono\"><a href=\"{}\">1</a></td>",
            at(&format!("rows=node&row={r1}"))
        )),
        "{tables}"
    );
    // Every cell is escaped, read in the body as the server wrote it.
    let (_, _, raw) = send_raw(&o, "GET", &at("rows=node"), None, &o.bea_session, None).await;
    let raw_tables = column(&raw, "ring-tables-title");
    assert!(
        raw_tables.contains("&#60;b&#62;two&#60;/b&#62;"),
        "{raw_tables}"
    );
    assert!(!raw_tables.contains("<b>two</b>"), "{raw_tables}");
    assert!(tables.contains("id=\"rows-new\""), "{tables}");
    // **A row selected**: its form and versions in Details, posting back
    // here, and no list of its own.
    let (status, row) = page(&o, &o.bea_session, &format!("?rows=node&row={r1}")).await;
    assert_eq!(status, StatusCode::OK, "{row}");
    let details = column(&row, "ring-details-title");
    assert!(details.contains("A row of node"), "{details}");
    assert!(details.contains("<div id=\"row-details\">"), "{details}");
    assert!(
        details.contains("<input type=\"hidden\" name=\"back\" value=\"loop\">"),
        "{details}"
    );
    assert!(details.contains("id=\"row-remove\""), "{details}");
    assert!(details.contains("id=\"row-versions\""), "{details}");
    assert!(!details.contains("id=\"rows-list\""), "{details}");
    assert!(!details.contains("id=\"rows-clear\""), "{details}");
    let (status, new_row) = page(&o, &o.bea_session, "?rows=node&row=new").await;
    assert_eq!(status, StatusCode::OK, "{new_row}");
    assert!(
        column(&new_row, "ring-details-title").contains("A new row of node"),
        "{new_row}"
    );

    // **A table no staged schema declares, still holding rows** (which no
    // staging leaves, since a staging that drops a table holding live rows
    // is refused; written here directly): its rows are listed by key alone,
    // unlinked, with no new row's link, and a row of it opens nothing.
    let gone = format!("sr-{}", "1".repeat(16));
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, \
         bytes, removed, version_id, source, import_id, person_id, first_record) \
         SELECT $1, 1, agent_id, 'gone', key, value, sha256, bytes, removed, version_id, \
         source, import_id, person_id, first_record FROM state_row \
         WHERE row_id = $2 AND version = 1",
    )
    .bind(&gone)
    .bind(&r1)
    .execute(&s.pool)
    .await
    .unwrap();
    let (status, unstaged) = page(&o, &o.bea_session, "?rows=gone").await;
    assert_eq!(status, StatusCode::OK, "{unstaged}");
    let tables = column(&unstaged, "ring-tables-title");
    assert!(tables.contains(NOT_STAGED), "{tables}");
    assert!(tables.contains("<td class=\"mono\">1</td>"), "{tables}");
    assert!(!tables.contains("rows=gone&row="), "{tables}");
    assert!(!tables.contains("id=\"rows-new\""), "{tables}");
    let (status, _) = page(&o, &o.bea_session, &format!("?rows=gone&row={gone}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // **An observer reads and is offered no form.**
    let (status, observed) = page(&o, &cay, &format!("?entry={notes}")).await;
    assert_eq!(status, StatusCode::OK, "{observed}");
    assert!(!observed.contains("id=\"entries-new\""), "{observed}");
    assert!(
        !observed.contains("hx-target=\"#entry-details\""),
        "{observed}"
    );
    let (status, observed) = page(&o, &cay, &format!("?rows=node&row={r1}")).await;
    assert_eq!(status, StatusCode::OK, "{observed}");
    assert!(!observed.contains("id=\"row-form\""), "{observed}");
    assert!(!observed.contains("id=\"rows-new\""), "{observed}");
    for refused in ["?entry=new", "?rows=node&row=new"] {
        let (status, body) = page(&o, &cay, refused).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}: {body}");
    }

    // **A name the agent does not hold** answers 404, and a person with no
    // grant meets the unknown agent.
    let unknown_entry = format!("se-{}", "0".repeat(16));
    let unknown_row = format!("sr-{}", "0".repeat(16));
    for query in [
        format!("?entry={unknown_entry}"),
        format!("?rows=node&row={unknown_row}"),
        "?rows=nowhere".to_owned(),
    ] {
        let (status, body) = page(&o, &o.bea_session, &query).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{query}: {body}");
    }
    let (status, _) = page(&o, &dee, "?entries=open").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **A write in the Details column answers there** (act 3b): an entry's
/// draft posted through htmx at the Details column answers that entry's
/// box alone, the outcome in it, and the entries' list again out of band,
/// while the same post at the database view's box answers the whole box; a
/// row saved with `back=loop` answers 303 to this page at the row, a
/// refusal draws this page again with the fields as typed, and a removal
/// answers 303 to the table's rows.
///
/// Perturbations (measured 2026-12-16): answer every htmx write with the
/// whole box (the Details branch of `prepare::answered` never taken), and
/// the answer's forms target the database view's box; send a landed row back to the
/// Schema tab whatever the form names (`RowWrote::Done(_) if form.to_loop`
/// dropped), and the 303 names the Schema tab; draw a refusal's redraw
/// under the version staged now (`ring::fill_columns` ignoring the
/// `RowRedraw`), and the form's hidden version is the later one; insert no
/// `HX-Replace-Url` in `prepare::answered`, and the answer carries none.
#[tokio::test]
async fn a_write_in_the_details_column_answers_there() {
    let Some((o, v1, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (notes, _) = declare(&s, &o.bea, &karl, "notes", Shape::Text).await;
    let drafts = format!("/agents/{}/prepare/entries/{notes}/drafts", o.karl);
    let draft = || form(&[("value", "\"first\""), ("source", "typed"), ("read", "0")]);
    let (status, headers, scoped) = send(
        &o,
        "POST",
        &drafts,
        Some(draft()),
        &o.bea_session,
        Some("entry-details"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{scoped}");
    assert!(
        scoped.contains(&format!("id=\"entry-{notes}\"")),
        "{scoped}"
    );
    assert!(scoped.contains("hx-target=\"#entry-details\""), "{scoped}");
    let (scoped_box, oob) = scoped
        .split_once("<div id=\"entries-list\" hx-swap-oob=\"true\">")
        .expect(&scoped);
    assert!(!scoped_box.contains("live entries."), "{scoped_box}");
    assert!(!scoped_box.contains("Declare an entry"), "{scoped_box}");
    assert!(oob.contains("\"first\""), "{oob}");
    assert!(oob.contains("aria-current=\"true\">notes</a>"), "{oob}");
    // The column's title and the page's address follow the scope.
    let entry_at = |e: &str| format!("/agents/{}/loop?entry={e}", o.karl);
    assert!(
        oob.contains("<h2 id=\"ring-details-title\" hx-swap-oob=\"true\">The entry notes</h2>"),
        "{oob}"
    );
    assert_eq!(headers["hx-replace-url"], entry_at(&notes).as_str());
    // The same write at the database view's box answers the whole box.
    let next = form(&[("value", "\"second\""), ("source", "typed"), ("read", "1")]);
    let (status, headers, whole) = send(
        &o,
        "POST",
        &drafts,
        Some(next),
        &o.bea_session,
        Some("state-entries"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{whole}");
    assert!(!headers.contains_key("hx-replace-url"), "{headers:?}");
    assert!(whole.contains("1 of 32 live entries."), "{whole}");
    assert!(whole.contains("hx-target=\"#state-entries\""), "{whole}");
    assert!(!whole.contains("id=\"entries-list\""), "{whole}");
    // A declaration from the Details column answers the declare form.
    let (status, _, declared) = send(
        &o,
        "POST",
        &format!("/agents/{}/prepare/entries", o.karl),
        Some(form(&[
            ("key", "notes"),
            ("sentence", "Again."),
            ("shape", "text"),
        ])),
        &o.bea_session,
        Some("entry-details"),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{declared}");
    assert!(declared.contains("already has the key notes"), "{declared}");
    assert!(declared.contains("<h3>Declare an entry</h3>"), "{declared}");
    assert!(declared.contains("value=\"Again.\""), "{declared}");
    // A retirement leaves the declare form, titled and addressed as one,
    // so a reload never asks for the entry retired.
    let (status, headers, retired) = send(
        &o,
        "POST",
        &format!("/agents/{}/prepare/entries/{notes}", o.karl),
        Some(form(&[("act", "retire"), ("version", "1")])),
        &o.bea_session,
        Some("entry-details"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{retired}");
    assert!(
        !retired.contains(&format!("id=\"entry-{notes}\"")),
        "{retired}"
    );
    assert!(retired.contains("<h3>Declare an entry</h3>"), "{retired}");
    assert!(
        retired.contains("<h2 id=\"ring-details-title\" hx-swap-oob=\"true\">A new entry</h2>"),
        "{retired}"
    );
    assert_eq!(headers["hx-replace-url"], entry_at("new").as_str());

    // **A row saved from the Details column** answers here.
    let rows_at = format!("/agents/{}/prepare/schema/tables/node/rows", o.karl);
    let new_row = format!(
        "{}&back=loop",
        row_form(&v1, "", 0, &[("id", "7"), ("label", "seven")])
    );
    let (status, headers, body) =
        send(&o, "POST", &rows_at, Some(new_row), &o.bea_session, None).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let to = headers[header::LOCATION].to_str().unwrap().to_owned();
    assert!(
        to.starts_with(&format!("/agents/{}/loop?rows=node&row=sr-", o.karl)),
        "{to}"
    );
    let row = to.split("row=").nth(1).unwrap().to_owned();
    // A refusal draws this page again, the fields as typed.
    let refused = format!(
        "{}&back=loop",
        row_form(&v1, &row, 1, &[("id", "not a number"), ("label", "typed")])
    );
    let (status, _, again) = send(&o, "POST", &rows_at, Some(refused), &o.bea_session, None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{again}");
    assert!(again.contains("class=\"ring-grid\""), "{again}");
    let details = column(&again, "ring-details-title");
    assert!(details.contains("id=\"rows-outcome\""), "{details}");
    assert!(details.contains("Refused: the column id"), "{details}");
    assert!(details.contains("value=\"not a number\""), "{details}");
    assert!(
        details.contains("<input type=\"hidden\" name=\"read\" value=\"1\">"),
        "{details}"
    );
    // The removal answers the table's rows.
    let (status, headers, body) = send(
        &o,
        "POST",
        &format!(
            "/agents/{}/prepare/schema/tables/node/rows/{row}/remove",
            o.karl
        ),
        Some(format!("staged={v1}&read=1&back=loop")),
        &o.bea_session,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers[header::LOCATION],
        format!("/agents/{}/loop?rows=node", o.karl).as_str()
    );
    // **A refusal draws the version posted**, as the Schema tab does: once
    // another version is staged, the form keeps the one posted and what was
    // typed, and says it is no longer staged, so a second press is refused
    // again and nothing is written under a schema unread.
    let v2 = nodes_named(&s, &o.bea, &karl, "Nodes again").await;
    stage(&s, &o.bea, &karl, &v2, Some(&v1)).await;
    let stale = format!(
        "{}&back=loop",
        row_form(&v1, "", 0, &[("id", "9"), ("label", "nine")])
    );
    let (status, _, again) = send(&o, "POST", &rows_at, Some(stale), &o.bea_session, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{again}");
    let details = column(&again, "ring-details-title");
    assert!(
        details.contains(&format!(
            "moved since the page was read: version {v2} is staged now."
        )),
        "{details}"
    );
    assert!(
        details.contains(&format!("name=\"staged\" value=\"{v1}\"")),
        "{details}"
    );
    assert!(details.contains("value=\"nine\""), "{details}");
    assert!(details.contains(ROWS_NOT_STAGED), "{details}");
    // Any other way back refuses the form.
    let odd = format!(
        "{}&back=elsewhere",
        row_form(&v1, "", 0, &[("id", "8"), ("label", "x")])
    );
    let (status, _, _) = send(&o, "POST", &rows_at, Some(odd), &o.bea_session, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// **A layout kept before the Details column is read with it**: a row of
/// `0074`'s three columns stands, is drawn with the Details column just
/// after the tables column, and the next change keeps a row of the four,
/// the first left as it was.
///
/// Perturbation (measured 2026-12-16): read a stored order as the write's
/// (`stored_order_of` taken as `order_of` in `Layout::from_stored`), and
/// the kept row of three draws the default.
#[tokio::test]
async fn a_layout_kept_before_the_details_column_is_read_with_it() {
    let Some((o, _, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    sqlx::query(
        "INSERT INTO agent_page_columns (person_id, page, arrangement, tables_width, \
         chat_width, tables_folded, chat_folded, opened) \
         VALUES ($1, 'agent', 'chat,tables,ring', 500, NULL, false, true, 'tables,chat')",
    )
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .unwrap();
    let (_, drawn) = page(&o, &o.bea_session, "").await;
    assert!(
        drawn.contains("data-order=\"chat,tables,details,ring\""),
        "{drawn}"
    );
    let (status, _, css) = send(&o, "GET", STYLESHEET_PATH, None, &o.bea_session, None).await;
    assert_eq!(status, StatusCode::OK, "{css}");
    assert!(
        css.contains(".ring-tables { --ring-order: 1; --ring-col-w: 500px; }"),
        "{css}"
    );
    assert!(css.contains(".ring-details { --ring-order: 2; }"), "{css}");
    let (status, _, body) = send(
        &o,
        "POST",
        WRITE_PATH,
        Some(form(&[("act", "fold"), ("column", "details")])),
        &o.bea_session,
        Some(""),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let rows: Vec<(String, bool)> = sqlx::query_as(
        "SELECT arrangement, details_folded FROM agent_page_columns \
         WHERE person_id = $1 ORDER BY layout_seq",
    )
    .bind(&o.bea)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            ("chat,tables,ring".to_owned(), false),
            ("chat,tables,details,ring".to_owned(), true),
        ]
    );
}
