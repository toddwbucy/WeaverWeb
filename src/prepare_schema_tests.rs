//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **The page of rows and install** (Spec 6.4): the link to the data
//! cycle's schema column, the shown version's tables, the staged pill, the
//! rows pane and the move, for every grant holder; no schema edited here; a
//! person without a grant meeting the unknown agent, and an observer offered
//! no write. The schema's saves, stagings and templates are the column's
//! tests (`cycle_schema_tests`). Against the real router and store; no test
//! reaches an agent.

use axum::http::{HeaderMap, StatusCode, header};

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::schema_file::{self, TEMPLATE_1_V2};
use crate::store::schema::{NEW, SAVE, STAGE, TEMPLATE_1_SCHEMA, TEMPLATE_1_V2_VERSION};
use crate::store::{AgentId, Store};
use crate::surfaces::cycle_schema::{FILE_PATH, STAGE_PATH};
use crate::surfaces::prepare_schema::{NONE_STAGED, OBSERVER_SAID, ROWS_LATER, UNREADABLE};
use crate::verbs_tests::{Operated, operated};

/// karl operated, bea holding `operator` on it, cay `observer`, and dee a
/// person holding no grant on it: the rig and the two sessions added.
pub(crate) async fn prepared() -> Option<(Operated, String, String)> {
    let o = operated(&["show"]).await?;
    let s = o.rig.store().clone();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, dee_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    Some((o, cay_session, dee_session))
}

/// A plain request, its body's entities decoded.
pub(crate) async fn plain(
    app: &axum::Router,
    method: &str,
    uri: &str,
    form: Option<String>,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, body) = send_as(app, method, uri, form, session).await;
    (status, headers, decoded(&body))
}

fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn page_of(agent: &str) -> String {
    format!("/agents/{agent}/prepare/schema")
}

/// The data cycle's schema column on `version`, as the page links it.
fn column_of(agent: &str, version: &str) -> String {
    format!("/agents/{agent}/cycle?open=schema&version={version}")
}

/// The schema's records, counted.
async fn records(o: &Operated) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE action IN ($1, $2, $3)")
        .bind(NEW)
        .bind(SAVE)
        .bind(STAGE)
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

/// **A version of template 1 that today's rules refuse**, stored as it was
/// saved before them: version 3, declaring a table named `turn`.
pub(crate) async fn saved_before_the_rules(s: &Store) -> String {
    let old = TEMPLATE_1_V2.replace("name = \"routes\"", "name = \"turn\"");
    assert!(schema_file::parse(old.as_bytes()).is_err());
    stored(s, &old).await
}

/// `text` kept as version 3 of template 1, judged by nothing.
pub(crate) async fn stored(s: &Store, text: &str) -> String {
    let kept = "sv-00000000000000aa";
    sqlx::query(
        "INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, source) \
         SELECT $1, $2, 3, t, encode(sha256(convert_to(t, 'UTF8')), 'hex'), octet_length(t), \
         'template' FROM (SELECT $3::text AS t) x",
    )
    .bind(kept)
    .bind(TEMPLATE_1_SCHEMA)
    .bind(text)
    .execute(&s.pool)
    .await
    .unwrap();
    kept.to_owned()
}

/// **Stage a version from the column**, which the page of rows then shows.
async fn staged_from_the_column(o: &Operated, version: &str, read: &str) {
    let at = STAGE_PATH.replace("{agent}", &o.karl);
    let form = format!("version={version}&read={read}");
    let (status, _, body) = plain(&o.rig.app, "POST", &at, Some(form), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **Save a version from the column's whole file**, over `read`; its
/// identity.
async fn saved_from_the_column(o: &Operated, version: &str, read: i64, text: &str) -> String {
    let at = FILE_PATH.replace("{agent}", &o.karl);
    let form = format!("version={version}&read={read}&text={}", encoded(text));
    let (status, headers, body) = plain(&o.rig.app, "POST", &at, Some(form), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let to = headers[header::LOCATION].to_str().unwrap();
    let version = to.split("version=").nth(1).expect("a version");
    version.split('&').next().unwrap().to_owned()
}

/// **The page carries the link to the column, template 1's tables, the rows
/// pane and Claude Code, and none of a schema's editing** for an agent with
/// nothing staged; loading it writes nothing, a version not of its shape is
/// 400 and an unknown one 404, and the addresses that edited a schema here
/// answer no more.
///
/// Perturbation (measured 2026-12-30): in `prepare_schema::routes`, take
/// POST at the old File save again, and it no longer answers 404.
#[tokio::test]
async fn the_page_links_the_column_and_edits_no_schema() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let at = page_of(&o.karl);
    let (status, headers, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        page.contains(&format!(
            "<a href=\"{at}\" class=\"here\" aria-current=\"page\">Rows and install</a>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<span class=\"absent\" id=\"staged-pill\">{NONE_STAGED}</span>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<a href=\"{}\">Edit the schema on the data cycle</a>",
            column_of(&o.karl, TEMPLATE_1_V2_VERSION)
        )),
        "{page}"
    );
    assert!(page.contains("<h2>Template 1 v2</h2>"), "{page}");
    for table in ["entries", "routes"] {
        assert!(
            page.contains(&format!("<span class=\"mono\">{table}</span></a>")),
            "{table}: {page}"
        );
    }
    assert!(page.contains("<h2>Rows of entries</h2>"), "{page}");
    assert!(page.contains("<section id=\"rows-pane\""), "{page}");
    assert!(page.contains(ROWS_LATER), "{page}");
    assert!(
        page.contains("<details class=\"schema-claude\" id=\"claude\">"),
        "{page}"
    );
    // Nothing that edits a schema.
    for gone in [
        "Load this version",
        "New table",
        "Save as the next version",
        "Add routes",
        "Make the template",
        "id=\"library\"",
        "id=\"structure\"",
        "id=\"file\"",
        "id=\"queries\"",
        "id=\"status-strip\"",
        "prepare/schema/stage",
    ] {
        assert!(!page.contains(gone), "{gone}: {page}");
    }
    for removed in ["file", "structure", "stage", "new", "fixed"] {
        let uri = format!("{at}/{removed}");
        for method in ["GET", "POST"] {
            let form = (method == "POST").then(String::new);
            let (status, _, _) = plain(app, method, &uri, form, &o.bea_session).await;
            assert!(
                matches!(
                    status,
                    StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
                ),
                "{method} {removed}: {status}"
            );
        }
    }
    let asked = |v: &str| format!("{at}?version={v}");
    let (status, _, _) = plain(
        app,
        "GET",
        &asked("sv-00000000000000ff"),
        None,
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = plain(app, "GET", &asked("v1"), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(records(&o).await, 0, "loading writes nothing");
}

/// **The staged pill names the version staged, what it is based on and its
/// proof**, and the page shows that version and links the column on it.
///
/// Perturbation (measured 2026-12-30): in `prepare_schema::answered`, show
/// template 1's newest whatever is staged, and the link names version 2
/// after version 3 is staged.
#[tokio::test]
async fn the_staged_pill_follows_a_staging() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let at = page_of(&o.karl);
    staged_from_the_column(&o, TEMPLATE_1_V2_VERSION, "").await;
    let (_, _, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert!(
        page.contains(
            "<span class=\"pill\" id=\"staged-pill\">Staged: Template 1 v2, based on v1</span>"
        ),
        "{page}"
    );
    #[cfg(feature = "schema")]
    assert!(
        page.contains("<span class=\"status ok\" id=\"staged-proof\">all 1 queries proved</span>"),
        "{page}"
    );
    let two = format!("{TEMPLATE_1_V2}# two\n");
    let v3 = saved_from_the_column(&o, TEMPLATE_1_V2_VERSION, 2, &two).await;
    staged_from_the_column(&o, &v3, TEMPLATE_1_V2_VERSION).await;
    let (_, _, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert!(
        page.contains("Staged: Template 1 v3, based on v2"),
        "{page}"
    );
    assert!(
        page.contains(&format!("href=\"{}\"", column_of(&o.karl, &v3))),
        "{page}"
    );
}

/// **A version saved before today's rules loads**: a stored version
/// declaring a table named `turn`, which the grammar took until the store
/// reserved the name, lists its tables and selects the one asked for.
///
/// Perturbation (measured 2026-12-30): in `prepare_schema::shown_view`, read
/// a stored version by today's rules, and the page lists no table of it.
#[tokio::test]
async fn a_version_saved_before_todays_rules_loads() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let kept = saved_before_the_rules(o.rig.store()).await;
    let at = format!("{}?version={kept}&table=1", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("<h2>Rows of turn</h2>"), "{page}");
    assert!(
        page.contains("<span class=\"mono\">turn</span></a>"),
        "{page}"
    );
}

/// **A version that no longer reads says so**: stored bytes that are no
/// schema file list no table, and the page says why.
///
/// Perturbation (measured 2026-12-30): in `prepare_schema::shown_view`,
/// leave the sentence out, and the list is empty with no reason.
#[tokio::test]
async fn a_version_that_does_not_read_says_so() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let kept = stored(o.rig.store(), "no schema at all").await;
    let at = format!("{}?version={kept}", page_of(&o.karl));
    let (status, _, page) = plain(&o.rig.app, "GET", &at, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let said = format!("<p class=\"note read\" role=\"alert\" id=\"unreadable\">{UNREADABLE}</p>");
    assert!(page.contains(&said), "{page}");
    let reads = format!("{}?version={TEMPLATE_1_V2_VERSION}", page_of(&o.karl));
    let (_, _, page) = plain(&o.rig.app, "GET", &reads, None, &o.bea_session).await;
    assert!(!page.contains("id=\"unreadable\""), "{page}");
}

/// **A version that does not read, staged for `agent`** as one staged before
/// a rule tightened is; its identity.
pub(crate) async fn staged_unread(s: &Store, agent: &str) -> String {
    let kept = stored(s, "no schema at all").await;
    sqlx::query(
        "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
         SELECT s.agent_id, $1, s.person_id, a.audit_id FROM agent_schema_staged s, audit a \
         WHERE s.agent_id = $2 \
           AND a.audit_id NOT IN (SELECT first_record FROM agent_schema_staged) LIMIT 1",
    )
    .bind(&kept)
    .bind(agent)
    .execute(&s.pool)
    .await
    .unwrap();
    kept
}

/// **The page of rows offers no post on a version that does not read**,
/// even where that version is the one staged, as a version staged before a
/// rule tightened is: no row's form and no import, and the Move pane's
/// buttons disabled. It holds no good version back.
///
/// Perturbations: in `prepare_schema::shown_view`, read a version that does
/// not parse as template 1, and the page is no longer drawn; in
/// `prepare_rows::resolved` or the import, answer a fault where the staged
/// version does not read, and that post is not 409; in
/// `state_row::misfits_under`, ask that the staged version parses, and the
/// next staging answers 500.
#[tokio::test]
async fn a_version_that_does_not_read_offers_no_post_where_it_is_staged() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let s = o.rig.store().clone();
    staged_from_the_column(&o, TEMPLATE_1_V2_VERSION, "").await;
    let kept = staged_unread(&s, &o.karl).await;
    for at in [page_of(&o.karl), format!("{}?move=open", page_of(&o.karl))] {
        let (status, _, page) = plain(&o.rig.app, "GET", &at, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(page.contains("id=\"unreadable\""), "{page}");
        let rows = format!("action=\"/agents/{}/prepare/schema/tables/", o.karl);
        assert!(!page.contains(&rows), "{page}");
        for label in ["Lay schema", "Install state"] {
            let enabled = format!("class=\"verb\">{label}</button>");
            assert!(!page.contains(&enabled), "{label}: {page}");
        }
    }
    // The forms of a page drawn before are refused in words.
    let table = format!("/agents/{}/prepare/schema/tables/node", o.karl);
    for (path, form, says) in [
        (
            "clear",
            format!("staged={kept}&read={}", "0".repeat(64)),
            "that this page was drawn from was saved under an older rule",
        ),
        (
            "import",
            format!("staged={kept}&csv=id%0A1%0A"),
            "staged for this agent",
        ),
    ] {
        let at = format!("{table}/{path}");
        let (status, _, page) = plain(&o.rig.app, "POST", &at, Some(form), &o.bea_session).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}: {page}");
        assert!(page.contains(says), "{page}");
        assert!(page.contains("oad the page of rows again."), "{page}");
    }
    // A version that reads is staged over it.
    staged_from_the_column(&o, TEMPLATE_1_V2_VERSION, &kept).await;
}

/// **The rows pane's import form**: a person who may write meets the
/// selected table's CSV import on the staged version alone; an observer,
/// and a version loaded that is not the one staged, meet none, since an
/// import is judged by the staged version's table.
#[tokio::test]
async fn the_import_form_stands_on_the_staged_version_alone() {
    let Some((o, cay_session, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let import_at = format!(
        "action=\"/agents/{}/prepare/schema/tables/entries/import\"",
        o.karl
    );
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(!page.contains(&import_at), "nothing staged: {page}");
    staged_from_the_column(&o, TEMPLATE_1_V2_VERSION, "").await;
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(page.contains(&import_at), "{page}");
    assert!(
        page.contains(&format!(
            "name=\"staged\" value=\"{TEMPLATE_1_V2_VERSION}\""
        )),
        "{page}"
    );
    assert!(
        page.contains(crate::surfaces::prepare_import::TRAVELS),
        "{page}"
    );
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &cay_session).await;
    assert!(!page.contains(&import_at), "an observer: {page}");
    // A second version saved and loaded, not staged: no import over it.
    let two = format!("{TEMPLATE_1_V2}# two\n");
    let v2 = saved_from_the_column(&o, TEMPLATE_1_V2_VERSION, 2, &two).await;
    let (_, _, page) = plain(
        app,
        "GET",
        &format!("{}?version={v2}", page_of(&o.karl)),
        None,
        &o.bea_session,
    )
    .await;
    assert!(!page.contains(&import_at), "a version not staged: {page}");
}

/// **A person without a grant meets the unknown agent, and an observer is
/// offered no write**: dee's read answers 404; cay reads the page, is told
/// why, and meets no row form.
///
/// Perturbation (measured 2026-12-30): in `prepare_schema::answered`, take
/// every reader as carrying `seed`, and cay is told nothing.
#[tokio::test]
async fn no_grant_is_unknown_and_an_observer_is_offered_no_write() {
    let Some((o, cay, dee)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let at = page_of(&o.karl);
    let (status, _, _) = plain(app, "GET", &at, None, &dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let unknown = page_of("ag-0000000000000000");
    let (status, _, _) = plain(app, "GET", &unknown, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    staged_from_the_column(&o, TEMPLATE_1_V2_VERSION, "").await;
    let (status, _, page) = plain(app, "GET", &at, None, &cay).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(OBSERVER_SAID), "{page}");
    assert!(!page.contains("/tables/entries/rows\""), "{page}");
    let (_, _, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert!(!page.contains(OBSERVER_SAID), "{page}");
    assert!(page.contains("/tables/entries/rows\""), "{page}");
}

/// **The page says a table's search index, and a rule's table**: the list
/// names the index, and the rows pane of the staged version's rule table
/// says Install state leaves the table out, and no other table's does. That
/// both are kept by a save is the column's test
/// (`cycle_schema_tests::a_forms_save_keeps_the_search_index_and_the_rules`).
///
/// Perturbation: in `rows_pane`, drop the note, and the rule's table says
/// nothing.
#[tokio::test]
async fn a_search_index_and_a_rule_are_said() {
    use crate::surfaces::prepare_rows::RULE_SAID;
    use weaver_link::examples::{RULE, SEARCH};
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let text = format!("{SEARCH}\n{RULE}");
    let v1 = crate::prepare_move_tests::template(&s, &o.bea, &karl, "Filter", &text).await;
    let at = |table: usize| format!("{}?version={v1}&table={table}", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at(0), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("3 columns, searched by docs_search over title, body"),
        "{page}"
    );
    crate::prepare_rows_tests::stage(&s, &o.bea, &karl, &v1, None).await;
    for (table, ruled) in [(0, false), (1, true), (2, false)] {
        let (_, _, page) = plain(app, "GET", &at(table), None, &o.bea_session).await;
        assert_eq!(page.contains(RULE_SAID), ruled, "table {table}: {page}");
    }
}

/// **Each table's `access` is said beside it** (Spec 6.4): the words of each
/// of the four, an unmarked table read only, or adding where the file lays
/// an append for it. That a save keeps them is the column's test
/// (`cycle_schema_tests::the_editor_says_each_tables_access`).
///
/// Perturbation (measured 2026-12-29): read an unmarked table as `read`
/// alone, and the file of an append does not parse.
#[tokio::test]
async fn each_tables_access_is_said() {
    use weaver_link::examples::MARKED;
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = crate::prepare_move_tests::template(&s, &o.bea, &karl, "Marked", MARKED).await;
    let at = format!("{}?version={v1}&table=1", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for (name, said) in [
        (
            "rules",
            "hidden: no query reads its rows, and the running agent writes none",
        ),
        (
            "notes",
            "open: the running agent may add, change, remove and read its rows",
        ),
        ("log", "adds: the running agent may add rows and read them"),
        (
            "plain",
            "read only: the running agent may read its rows and writes none",
        ),
    ] {
        let from = page
            .find(&format!("<span class=\"mono\">{name}</span></a>"))
            .unwrap();
        let line = &page[from..from + page[from..].find("</li>").unwrap()];
        assert!(line.contains(said), "{name}: {line}");
    }
}
