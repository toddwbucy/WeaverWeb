//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//!
//! **The schema page** (Spec 6.4, layout B): the library, template 1, the
//! two panes over one version, the rows pane and the status strip for every
//! grant holder; Load this version a GET that changes nothing; a File save
//! and a Structure save each landing as the template's next version, a
//! refused file naming its line, a save over a moved newest refused;
//! staging and staging again over the version read; a person without a
//! grant meeting the unknown agent, and an observer refused every write
//! with one record. Against the real router and store; no test reaches an
//! agent.

use axum::http::{HeaderMap, StatusCode, header};

use crate::admin_tests::{send_as, signed_in};
use crate::host;
use crate::loop_tests::decoded;
use crate::passkeys_tests::authenticator;
use crate::schema_file::{self, TEMPLATE_1_V2, lines::line_of};
use crate::store::AgentId;
use crate::store::schema::{
    NEW, SAVE, STAGE, TEMPLATE_1_SCHEMA, TEMPLATE_1_V2_VERSION, VersionSource,
};
use crate::surfaces::prepare_schema::{
    CLONE_LATER, NONE_STAGED, NOT_GRANTED, OBSERVER_SAID, ROWS_LATER, SAVE_SAID, STRUCTURE_KEEPS,
};
use crate::verbs_tests::{Operated, operated};

/// karl operated, bea holding `operator` on it, cay `observer`, and dee a
/// person holding no grant on it.
async fn prepared() -> Option<(Operated, String, String)> {
    let o = operated(&["show"]).await?;
    let s = o.rig.store().clone();
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, dee_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    Some((o, cay_session, dee_session))
}

/// A request, its body's entities decoded.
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

fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn page_of(agent: &str) -> String {
    format!("/agents/{agent}/prepare/schema")
}

type Record = (String, Option<String>, Option<String>);

/// The schema page's records: each action, its outcome and its refusal,
/// oldest first.
async fn records(o: &Operated) -> Vec<Record> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE action IN ($1, $2, $3) \
         ORDER BY at, audit_id",
    )
    .bind(NEW)
    .bind(SAVE)
    .bind(STAGE)
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

fn record(action: &str, outcome: Option<&str>, refusal: Option<&str>) -> Record {
    (
        action.to_owned(),
        outcome.map(str::to_owned),
        refusal.map(str::to_owned),
    )
}

/// The File pane's form: the version shown, the newest read, the text.
fn file_form(version: &str, read: i64, text: &str) -> String {
    format!("version={version}&read={read}&text={}", encoded(text))
}

/// The version identity a 303 leads to.
fn led_to(headers: &HeaderMap) -> String {
    let at = headers[header::LOCATION].to_str().unwrap();
    let version = at.split("version=").nth(1).expect("a version");
    version.split('&').next().unwrap().to_owned()
}

/// **The page carries the library, template 1, both panes, the rows pane
/// and the status strip** for an agent with nothing staged; loading it
/// writes nothing.
#[tokio::test]
async fn the_page_carries_the_library_the_panes_and_the_strip() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let (status, headers, page) =
        plain(&o.rig.app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    // The top bar: the tabs, and nothing staged.
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{}/prepare/schema\" class=\"here\" aria-current=\"page\">Schema</a>",
            o.karl
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<span class=\"absent\" id=\"staged-pill\">{NONE_STAGED}</span>"
        )),
        "{page}"
    );
    // The library: template 1 at v2, its newest, its picker and Load this
    // version.
    let library = &page[page.find("id=\"library\"").unwrap()..];
    assert!(
        library.contains("<span>Template 1</span> <span class=\"pill\">v2</span>"),
        "{page}"
    );
    assert!(
        library.contains(&format!(
            "<option value=\"{TEMPLATE_1_V2_VERSION}\" selected>v2</option>"
        )),
        "{page}"
    );
    assert!(library.contains("Load this version"), "{page}");
    assert!(page.contains(CLONE_LATER), "{page}");
    // Template 1 declares no named append, so the note of the two query
    // forms admin's reading refuses is not drawn (Spec 7.9).
    assert!(!page.contains("id=\"query-forms\""), "{page}");
    // The parts: the table, the query, the election.
    assert!(
        page.contains("<span class=\"mono\">entries</span>"),
        "{page}"
    );
    assert!(page.contains("<span class=\"mono\">entry</span>"), "{page}");
    assert!(page.contains("Election: what the tee keeps"), "{page}");
    // Both panes over template 1, the File pane its bytes whole.
    let (structure, file, rows) = (
        page.find("id=\"structure\"").expect("Structure"),
        page.find("id=\"file\"").expect("File"),
        page.find("id=\"rows\"").expect("the rows"),
    );
    assert!(structure < file && file < rows, "{page}");
    assert!(
        page.contains(&format!(">\n{TEMPLATE_1_V2}</textarea>")),
        "{page}"
    );
    assert!(
        page.contains("name=\"c1_name\" class=\"mono\" value=\"value\""),
        "{page}"
    );
    assert!(page.contains("placeholder=\"Add column\""), "{page}");
    assert!(
        page.contains(SAVE_SAID) && page.contains(STRUCTURE_KEEPS),
        "{page}"
    );
    assert!(page.contains("<section id=\"rows-pane\""), "{page}");
    assert!(page.contains(ROWS_LATER), "{page}");
    // Claude Code folded at the edge.
    assert!(
        page.contains("<details class=\"schema-claude\" id=\"claude\">"),
        "{page}"
    );
    // The strip.
    let strip = &page[page.find("id=\"status-strip\"").expect("the strip")..];
    assert!(strip.contains("Tables: 2 of 32"), "{strip}");
    #[cfg(feature = "schema")]
    assert!(strip.contains("Queries proved: 1 of 1"), "{strip}");
    assert!(
        strip.contains(&format!(
            "File: {} bytes of 65536 (64 KiB)",
            TEMPLATE_1_V2.len()
        )),
        "{strip}"
    );
    assert!(records(&o).await.is_empty(), "loading writes nothing");
}

/// **A File save lands as the next version, its bytes as written; Load
/// this version shows either; a refused file names its line** (Spec 6.4).
///
/// Perturbation (measured 2026-12-14): name the refusal's field without its line, and the 422's
/// sentence lacks "line N".
#[tokio::test]
async fn a_file_save_lands_and_a_refused_one_names_its_line() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let save_at = format!("{}/file", page_of(&o.karl));
    let changed = format!("# Kept, as written.\n{TEMPLATE_1_V2}");
    // The browser's CR LF read as the line feeds the field showed.
    let posted = changed.replace('\n', "\r\n");
    let (status, headers, body) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_V2_VERSION, 2, &posted)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v3 = led_to(&headers);
    let saved = o.rig.store().schema_version(&v3).await.unwrap().unwrap();
    assert_eq!(saved.version, 3);
    assert_eq!(saved.schema_id, TEMPLATE_1_SCHEMA);
    assert_eq!(saved.text, changed);
    assert_eq!(saved.based_on.as_deref(), Some(TEMPLATE_1_V2_VERSION));
    assert_eq!(saved.source, VersionSource::File);
    assert_eq!(
        records(&o).await,
        vec![record(SAVE, None, None), record(SAVE, Some("ok"), None)]
    );

    // Load this version: v3 its bytes, v2 its own, nothing written.
    let at = |v: &str| format!("{}?version={v}", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at(&v3), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(&format!(">\n{changed}</textarea>")), "{page}");
    assert!(
        page.contains("<span>Template 1</span> <span class=\"pill\">v3</span>"),
        "{page}"
    );
    assert!(page.contains("based on v2"), "{page}");
    let (_, _, page) = plain(app, "GET", &at(TEMPLATE_1_V2_VERSION), None, &o.bea_session).await;
    assert!(
        page.contains(&format!(">\n{TEMPLATE_1_V2}</textarea>")),
        "{page}"
    );
    assert_eq!(records(&o).await.len(), 2, "loading writes nothing");
    let (status, _, _) = plain(app, "GET", &at("sv-00000000000000ff"), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = plain(app, "GET", &at("v1"), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Refused: the line named, the text kept, no record.
    let bad = changed.replacen("type = \"json\"", "type = \"float\"", 1);
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(&v3, 3, &bad)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    let line = line_of(&bad, "table.0.column.1.type");
    assert_eq!(
        bad.lines().nth(line - 1),
        Some("type = \"float\""),
        "the line is the one that fails"
    );
    assert!(
        page.contains(&format!(
            "Refused at line {line} (table.0.column.1.type): BadValue: is text, integer, boolean or json."
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(">\n{bad}</textarea>")),
        "kept: {page}"
    );
    assert_eq!(
        records(&o).await.len(),
        2,
        "a refused file writes no record"
    );
    let versions = o.rig.store().schema_versions(TEMPLATE_1_SCHEMA).await;
    assert_eq!(versions.unwrap().len(), 3);

    // A text that is not TOML names its error's line.
    let broken = changed.replacen("name = \"entries\"", "name = \"entries", 1);
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(&v3, 3, &broken)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    let line = line_of(&broken, "");
    assert!(line > 1, "the error's own line");
    assert!(
        page.contains(&format!("Refused at line {line}: Malformed")),
        "{page}"
    );
}

/// **A Structure save of an added column lands as the next version**,
/// written whole from the structure, based on the version shown; a refused
/// structure keeps what was typed.
///
/// Perturbation (measured 2026-12-14): drop the Add column row from the form's columns, and the
/// saved version has two columns.
#[tokio::test]
async fn a_structure_save_of_an_added_column_lands() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let at = format!("{}/structure", page_of(&o.karl));
    let base = format!(
        "version={TEMPLATE_1_V2_VERSION}&read=2&table=0&name=entries&about={}&key=0\
         &c0_name=key&c0_type=text&c0_required=on&c0_about={}\
         &c1_name=value&c1_type=json&c1_required=on&c1_about={}",
        encoded("One value under each key."),
        encoded("The entry's name."),
        encoded("The entry's value, in its compact spelling."),
    );
    let form = format!("{base}&c2_name=noted&c2_type=boolean&c2_about=");
    let (status, headers, body) = plain(app, "POST", &at, Some(form), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let location = headers[header::LOCATION].to_str().unwrap();
    assert!(location.ends_with("&table=0"), "{location}");
    let v3 = led_to(&headers);
    let saved = o.rig.store().schema_version(&v3).await.unwrap().unwrap();
    assert_eq!(saved.version, 3);
    assert_eq!(saved.source, VersionSource::Form);
    assert_eq!(saved.based_on.as_deref(), Some(TEMPLATE_1_V2_VERSION));
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let template = schema_file::parse(TEMPLATE_1_V2.as_bytes()).unwrap();
    let table = &file.tables[0];
    assert_eq!(table.columns.len(), 3);
    assert_eq!(table.columns[2].name, "noted");
    assert!(!table.columns[2].required);
    assert_eq!(table.columns[..2], template.tables[0].columns[..]);
    assert_eq!(file.about, template.about);
    assert_eq!(file.queries, template.queries);
    assert_eq!(file.election, template.election);
    assert_eq!(
        records(&o).await,
        vec![record(SAVE, None, None), record(SAVE, Some("ok"), None)]
    );

    // Refused: a column named twice, the form kept as typed, no record.
    let form = format!(
        "version={v3}&read=3&table=0&name=entries&key=0&c0_name=key&c0_type=text\
         &c0_required=on&c1_name=key&c1_type=json"
    );
    let (status, _, page) = plain(app, "POST", &at, Some(form), &o.bea_session).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains(
            "Refused: BadValue at table.0.column.1.name: names a column an earlier one of the table names."
        ),
        "{page}"
    );
    assert!(
        page.contains("name=\"c1_name\" class=\"mono\" value=\"key\""),
        "{page}"
    );
    assert_eq!(records(&o).await.len(), 2);
}

/// **A key of two columns is marked on the Structure form**: the key and
/// a second key column, saved as the list of the two in that order and
/// drawn back with both marks; both marks on one column are refused by the
/// parse's words, the form kept.
///
/// Perturbation: read the form's key alone, and the saved table is keyed
/// by one column.
#[tokio::test]
async fn a_structure_save_of_a_two_column_key_lands() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let at = format!("{}/structure", page_of(&o.karl));
    let form = |key2: &str| {
        format!(
            "version={TEMPLATE_1_V2_VERSION}&read=2&table=new&name=pairs&about=&key=1&key2={key2}\
             &c0_name=verb&c0_type=text&c0_required=on&c0_about=\
             &c1_name=kind&c1_type=text&c1_required=on&c1_about=\
             &c2_name=note&c2_type=text&c2_about="
        )
    };
    let (status, headers, body) = plain(app, "POST", &at, Some(form("0")), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let saved = o.rig.store().schema_version(&led_to(&headers)).await;
    let saved = saved.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let pairs = file.table("pairs").unwrap();
    assert_eq!(
        pairs.key,
        schema_file::TableKey::Two(["kind".to_owned(), "verb".to_owned()])
    );
    assert!(
        saved.text.contains("key = [\"kind\", \"verb\"]"),
        "{}",
        saved.text
    );
    let location = headers[header::LOCATION].to_str().unwrap().to_owned();
    let (_, _, page) = plain(app, "GET", &location, None, &o.bea_session).await;
    assert!(
        page.contains("name=\"key\" value=\"1\" checked")
            && page.contains("name=\"key2\" value=\"0\" checked")
            && !page.contains("name=\"key2\" value=\"\" checked"),
        "{page}"
    );

    let (status, _, page) = plain(
        app,
        "POST",
        &at,
        Some(form("1").replace("read=2", "read=3")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("BadValue at table.2.key: names a column once."),
        "{page}"
    );
    assert!(
        page.contains("name=\"key2\" value=\"1\" checked"),
        "kept: {page}"
    );
}

/// **A version saved before today's rules loads, and a save from it meets
/// them**: a stored version declaring a table named `turn`, which the
/// grammar took until the store reserved the name, shows its tables and its
/// bytes; a Structure save from it is refused with today's sentence and no
/// record, since what the new rule refuses is left out of any new write.
///
/// Perturbation: read a stored version by today's rules, and the page
/// shows no structure for it.
#[tokio::test]
async fn a_version_saved_before_todays_rules_loads() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let old = TEMPLATE_1_V2.replace("name = \"routes\"", "name = \"turn\"");
    assert!(schema_file::parse(old.as_bytes()).is_err());
    let kept = "sv-00000000000000aa";
    sqlx::query(
        "INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, source) \
         SELECT $1, $2, 3, t, encode(sha256(convert_to(t, 'UTF8')), 'hex'), octet_length(t), \
         'template' FROM (SELECT $3::text AS t) x",
    )
    .bind(kept)
    .bind(TEMPLATE_1_SCHEMA)
    .bind(&old)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let at = format!("{}?version={kept}&table=1", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("name=\"name\" class=\"mono\" value=\"turn\""),
        "{page}"
    );
    let form = format!(
        "version={kept}&read=3&table=1&name=turn&about=&key=0\
         &c0_name=position&c0_type=integer&c0_required=on&c0_about="
    );
    let (status, _, page) = plain(
        app,
        "POST",
        &format!("{}/structure", page_of(&o.karl)),
        Some(form),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("Refused: BadValue at table.1.name: is a name"),
        "{page}"
    );
    assert!(records(&o).await.is_empty(), "no record");
}

/// **Add routes and Add the vocabulary tables save the next version** with
/// the fixed tables appended in their one shape: offered where the version
/// lacks them, each a SAVE record, routes with its columns said; offered no
/// more once added, a second press refused 422 with no record, and an
/// observer refused 403.
///
/// Perturbation: add `routes` whatever the file declares, and the page of
/// version 2, which declares it, offers Add routes.
#[tokio::test]
async fn the_fixed_tables_are_added_in_their_shape() {
    let Some((o, cay, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let first = crate::store::schema::TEMPLATE_1_VERSION;
    let at = |v: &str| format!("{}?version={v}", page_of(&o.karl));
    let (_, _, page) = plain(app, "GET", &at(first), None, &o.bea_session).await;
    assert!(page.contains("Add routes</button>"), "{page}");
    assert!(
        page.contains("Add the vocabulary tables</button>"),
        "{page}"
    );
    let (_, _, page) = plain(app, "GET", &at(TEMPLATE_1_V2_VERSION), None, &o.bea_session).await;
    assert!(!page.contains("Add routes</button>"), "{page}");
    assert!(
        page.contains("Add the vocabulary tables</button>"),
        "{page}"
    );

    let fixed_at = format!("{}/fixed", page_of(&o.karl));
    let add = |version: &str, read: i64, which: &str| {
        format!("version={version}&read={read}&which={which}")
    };
    let (status, headers, body) = plain(
        app,
        "POST",
        &fixed_at,
        Some(add(first, 2, "routes")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(
        headers[header::LOCATION]
            .to_str()
            .unwrap()
            .ends_with("&table=1")
    );
    let v3 = led_to(&headers);
    let saved = o.rig.store().schema_version(&v3).await.unwrap().unwrap();
    assert_eq!((saved.version, saved.source), (3, VersionSource::Form));
    assert_eq!(saved.based_on.as_deref(), Some(first));
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let template = schema_file::parse(TEMPLATE_1_V2.as_bytes()).unwrap();
    assert_eq!(file.tables, template.tables);
    assert_eq!(
        records(&o).await,
        vec![record(SAVE, None, None), record(SAVE, Some("ok"), None)]
    );

    let (status, _, page) = plain(
        app,
        "POST",
        &fixed_at,
        Some(add(&v3, 3, "routes")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("This version declares routes already."),
        "{page}"
    );
    assert_eq!(records(&o).await.len(), 2, "no record");

    let (status, headers, body) = plain(
        app,
        "POST",
        &fixed_at,
        Some(add(&v3, 3, "vocabulary")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v4 = led_to(&headers);
    let saved = o.rig.store().schema_version(&v4).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.tables.len(), 10);
    // `queries` is a template's to declare, and the pane adds it to none.
    for shape in schema_file::fixed::FIXED {
        let added = shape.name != schema_file::fixed::QUERIES;
        assert_eq!(file.table(shape.name).is_some(), added, "{}", shape.name);
    }
    let (_, _, page) = plain(app, "GET", &at(&v4), None, &o.bea_session).await;
    assert!(!page.contains("Add routes</button>"), "{page}");
    assert!(
        !page.contains("Add the vocabulary tables</button>"),
        "{page}"
    );

    let (status, _, body) =
        plain(app, "POST", &fixed_at, Some(add(first, 4, "routes")), &cay).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _, _) = plain(
        app,
        "POST",
        &fixed_at,
        Some(add(first, 4, "everything")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// **A save over a moved newest answers 409** with the newest now, its
/// first record answered as failed, nothing saved.
///
/// Perturbation (measured 2026-12-14): send the store the newest number rather than the one the
/// form read, and the second save lands as v4.
#[tokio::test]
async fn a_save_over_a_moved_newest_answers_409() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let save_at = format!("{}/file", page_of(&o.karl));
    let first = format!("{TEMPLATE_1_V2}# one\n");
    let (status, _, body) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_V2_VERSION, 2, &first)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let second = format!("{TEMPLATE_1_V2}# two\n");
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_V2_VERSION, 2, &second)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("v3 is the newest now"), "{page}");
    assert!(
        page.contains(&format!(">\n{second}</textarea>")),
        "kept: {page}"
    );
    // The redrawn forms carry the newest the refused save read, not the
    // newest now: a second press meets the same check, and only a fresh read
    // of the page moves it forward.
    assert!(page.contains("name=\"read\" value=\"2\""), "{page}");
    assert!(!page.contains("name=\"read\" value=\"3\""), "{page}");
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_V2_VERSION, 2, &second)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "pressed again: {page}");
    assert_eq!(
        records(&o).await[2..],
        [
            record(SAVE, None, None),
            record(SAVE, Some("failed"), None),
            record(SAVE, None, None),
            record(SAVE, Some("failed"), None),
        ]
    );
    let versions = o.rig.store().schema_versions(TEMPLATE_1_SCHEMA).await;
    assert_eq!(versions.unwrap().len(), 3);
}

/// **Stage, and stage again over the version read** (Spec 6.4): staged,
/// the pill names it; a staging over a staged version moved since is
/// refused 409, as is the version staged already.
///
/// Perturbation (measured 2026-12-14): send the store no `read` whatever the form names, and the
/// re-staging over v2 is refused as stale.
#[tokio::test]
async fn stage_and_stage_again() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let karl: AgentId = o.karl.parse().unwrap();
    let stage_at = format!("{}/stage", page_of(&o.karl));
    let stage = |version: &str, read: &str| format!("version={version}&read={read}");
    let (status, headers, body) = plain(
        app,
        "POST",
        &stage_at,
        Some(stage(TEMPLATE_1_V2_VERSION, "")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(led_to(&headers), TEMPLATE_1_V2_VERSION);
    let staged = o.rig.store().staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(staged.version.version_id, TEMPLATE_1_V2_VERSION);
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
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
    assert!(page.contains("This version is the one staged."), "{page}");

    // A third version, saved and staged over v2.
    let save_at = format!("{}/file", page_of(&o.karl));
    let two = format!("{TEMPLATE_1_V2}# two\n");
    let (status, headers, _) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_V2_VERSION, 2, &two)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let v3 = led_to(&headers);
    // Over none staged, as a page read before the first staging: stale.
    let (status, _, page) =
        plain(app, "POST", &stage_at, Some(stage(&v3, "")), &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("Template 1 v2 is staged now"), "{page}");
    // The redrawn Stage form keeps the staging it read, none.
    assert!(
        !page.contains(&format!("name=\"read\" value=\"{TEMPLATE_1_V2_VERSION}\"")),
        "{page}"
    );
    let (status, _, body) = plain(
        app,
        "POST",
        &stage_at,
        Some(stage(&v3, TEMPLATE_1_V2_VERSION)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let staged = o.rig.store().staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(staged.version.version_id, v3);
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("Staged: Template 1 v3, based on v2"),
        "{page}"
    );
    // The one staged already.
    let (status, _, page) = plain(
        app,
        "POST",
        &stage_at,
        Some(stage(&v3, &v3)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains("That version is the one staged already."),
        "{page}"
    );
    let stages: Vec<_> = records(&o)
        .await
        .into_iter()
        .filter(|r| r.0 == STAGE)
        .collect();
    assert_eq!(
        stages,
        vec![
            record(STAGE, None, None),
            record(STAGE, Some("ok"), None),
            record(STAGE, None, None),
            record(STAGE, Some("failed"), None),
            record(STAGE, None, None),
            record(STAGE, Some("ok"), None),
            record(STAGE, None, None),
            record(STAGE, Some("failed"), None),
        ]
    );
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
    let (status, _, body) = plain(
        app,
        "POST",
        &format!("{}/stage", page_of(&o.karl)),
        Some(format!("version={TEMPLATE_1_V2_VERSION}&read=")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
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
    let (status, headers, _) = plain(
        app,
        "POST",
        &format!("{}/file", page_of(&o.karl)),
        Some(file_form(
            TEMPLATE_1_V2_VERSION,
            2,
            &format!("{TEMPLATE_1_V2}# two\n"),
        )),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let v2 = led_to(&headers);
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

/// **New template from the version loaded**: made, its version 1 the
/// version's bytes; a name taken refused 409, the name kept.
#[tokio::test]
async fn a_new_template_starts_from_the_version_loaded() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let new_at = format!("{}/new", page_of(&o.karl));
    let (status, headers, body) = plain(
        app,
        "POST",
        &new_at,
        Some(format!("name=Nodes&from={TEMPLATE_1_V2_VERSION}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let made = o.rig.store().schema_version(&led_to(&headers)).await;
    let made = made.unwrap().unwrap();
    assert_eq!(made.version, 1);
    assert_eq!(made.text, TEMPLATE_1_V2);
    assert_eq!(made.based_on.as_deref(), Some(TEMPLATE_1_V2_VERSION));
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("<span>Nodes</span> <span class=\"pill\">v1</span>"),
        "{page}"
    );
    let (status, _, page) = plain(
        app,
        "POST",
        &new_at,
        Some(format!("name=nodes&from={TEMPLATE_1_V2_VERSION}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("value=\"nodes\""), "kept: {page}");
    assert_eq!(
        records(&o).await,
        vec![
            record(NEW, None, None),
            record(NEW, Some("ok"), None),
            record(NEW, None, None),
            record(NEW, Some("failed"), None),
        ]
    );
    // From a revision that is not the default (CodeRabbit on #443): its
    // bytes and its identity, never Template 1's.
    let text = format!("{TEMPLATE_1_V2}# a revision\n");
    let (status, headers, body) = plain(
        app,
        "POST",
        &format!("{}/file", page_of(&o.karl)),
        Some(file_form(TEMPLATE_1_V2_VERSION, 2, &text)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let revision = led_to(&headers);
    assert_ne!(revision, TEMPLATE_1_V2_VERSION);
    let (status, headers, body) = plain(
        app,
        "POST",
        &new_at,
        Some(format!("name=Revised&from={revision}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let made = o.rig.store().schema_version(&led_to(&headers)).await;
    let made = made.unwrap().unwrap();
    assert_eq!(made.text, text);
    assert_eq!(made.based_on.as_deref(), Some(revision.as_str()));
}

/// **A person without a grant meets the unknown agent, and an observer
/// writes nothing**: dee's read and write answer 404, the write with one
/// refusal record; cay reads the page offered no save, and each write is
/// refused 403 with one record.
///
/// Perturbation (measured 2026-12-14): check the grant after the version is resolved, and dee's
/// save over an unknown version answers 404 with no record.
#[tokio::test]
async fn no_grant_is_unknown_and_an_observer_cannot_write() {
    let Some((o, cay, dee)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let page = page_of(&o.karl);
    let (status, _, _) = plain(app, "GET", &page, None, &dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let unknown = page_of("ag-0000000000000000");
    let (status, _, _) = plain(app, "GET", &unknown, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let save_at = format!("{page}/file");
    let text = format!("{TEMPLATE_1_V2}# mine\n");
    let (status, _, _) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form("sv-00000000000000ff", 1, &text)),
        &dee,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        records(&o).await,
        vec![record(SAVE, None, Some("no grant on the agent"))]
    );

    let (status, _, cay_page) = plain(app, "GET", &page, None, &cay).await;
    assert_eq!(status, StatusCode::OK, "{cay_page}");
    assert!(cay_page.contains(OBSERVER_SAID), "{cay_page}");
    assert!(!cay_page.contains("Save as the next version"), "{cay_page}");
    assert!(!cay_page.contains("/prepare/schema/stage"), "{cay_page}");
    for (at, form) in [
        (save_at.clone(), file_form(TEMPLATE_1_V2_VERSION, 2, &text)),
        (
            format!("{page}/stage"),
            format!("version={TEMPLATE_1_V2_VERSION}&read="),
        ),
        (
            format!("{page}/new"),
            format!("name=Mine&from={TEMPLATE_1_V2_VERSION}"),
        ),
    ] {
        let (status, _, body) = plain(app, "POST", &at, Some(form), &cay).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{at}: {body}");
        assert_eq!(body, NOT_GRANTED);
    }
    let refused: Vec<_> = records(&o).await.into_iter().skip(1).collect();
    assert_eq!(
        refused,
        vec![
            record(SAVE, None, Some(NOT_GRANTED)),
            record(STAGE, None, Some(NOT_GRANTED)),
            record(NEW, None, Some(NOT_GRANTED)),
        ]
    );
    let versions = o.rig.store().schema_versions(TEMPLATE_1_SCHEMA).await;
    assert_eq!(versions.unwrap().len(), 2);
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(o.rig.store().staged_schema(&karl).await.unwrap().is_none());
}

/// **The Schema tab keeps and says a search index and a rule** (Spec 6.4):
/// the parts name both and say the query forms beside a rule; Add routes
/// and a Structure save each land with both as saved; the rows pane of the
/// staged version's rule table says Install state leaves the table out, and
/// no other table's does.
///
/// Perturbations: in `schema_file::write::write`, leave out the rules or
/// the index, and Add routes drops it; in `rows_pane`, drop the note, and
/// the rule's table says nothing.
#[tokio::test]
async fn a_search_index_and_a_rule_are_said_and_kept() {
    use crate::schema_file::filter_tests::{RULE, SEARCH};
    use crate::surfaces::prepare_rows::RULE_SAID;
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let text = format!("{SEARCH}\n{RULE}");
    let before = schema_file::parse(text.as_bytes()).unwrap();
    let v1 = crate::prepare_move_tests::template(&s, &o.bea, &karl, "Filter", &text).await;
    let at = |v: &str, table: usize| format!("{}?version={v}&table={table}", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at(&v1, 0), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for said in [
        "3 columns, searched by docs_search over title, body",
        "each turn.started whose loop is \"chat\" fills seen: request from request",
        "id=\"structure-search\"",
        "id=\"query-forms\"",
    ] {
        assert!(page.contains(said), "{said}: {page}");
    }

    let (status, headers, body) = plain(
        app,
        "POST",
        &format!("{}/fixed", page_of(&o.karl)),
        Some(format!("version={v1}&read=1&which=routes")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    let saved = s.schema_version(&v2).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert!(file.declares_routes());
    assert_eq!(file.rules, before.rules);
    assert_eq!(file.tables[..3], before.tables[..]);

    let form = format!(
        "version={v2}&read=2&table=0&name=papers&about=&key=0&c0_name=id&c0_type=integer\
         &c0_required=on&c1_name=title&c1_type=text&c1_required=on\
         &c2_name=body&c2_type=text&c2_required=on"
    );
    let (status, headers, body) = plain(
        app,
        "POST",
        &format!("{}/structure", page_of(&o.karl)),
        Some(form),
        &o.bea_session,
    )
    .await;
    // The query names the table by its old name, which the parse does not
    // read: the save lands and the page says the query does not prove.
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v3 = led_to(&headers);
    let saved = s.schema_version(&v3).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.tables[0].name, "papers");
    assert_eq!(file.tables[0].search, before.tables[0].search);
    assert_eq!(file.rules, before.rules);

    crate::prepare_rows_tests::stage(&s, &o.bea, &karl, &v2, None).await;
    for (table, ruled) in [(0, false), (1, true), (2, false)] {
        let (_, _, page) = plain(app, "GET", &at(&v2, table), None, &o.bea_session).await;
        assert_eq!(page.contains(RULE_SAID), ruled, "table {table}: {page}");
    }
}

/// **Each table's `access` is said beside it, and each prepared write
/// listed, and a form's save keeps both** (Spec 6.4): the words of each of
/// the four, an unmarked table read only, or adding where the file lays an
/// append for it.
///
/// Perturbations (measured 2026-12-29): keep no `access` in
/// `schema_edit::with_table`, and the saved file loses it; read an unmarked
/// table as `read` alone, and the file of an append does not parse.
#[tokio::test]
async fn each_tables_access_is_said_and_kept() {
    use crate::schema_file::access_tests::MARKED;
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let before = schema_file::parse(MARKED.as_bytes()).unwrap();
    let v1 = crate::prepare_move_tests::template(&s, &o.bea, &karl, "Marked", MARKED).await;
    let at = |table: &str| format!("{}?version={v1}&table={table}", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at("1"), None, &o.bea_session).await;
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
    for said in [
        "id=\"writes\"",
        "id=\"query-forms\"",
        "changes one row of notes, given id, rule",
        "Another text for one note.",
        "The table is open: the running agent may add, change, remove and read its rows. This form",
    ] {
        assert!(page.contains(said), "{said}: {page}");
    }
    let (_, _, fresh) = plain(app, "GET", &at("new"), None, &o.bea_session).await;
    assert!(fresh.contains("id=\"structure-form\""), "{fresh}");
    assert!(!fresh.contains("id=\"structure-access\""), "{fresh}");

    let form = format!(
        "version={v1}&read=1&table=0&name=rules&about=Ours&key=0&c0_name=id&c0_type=integer\
         &c0_required=on&c1_name=rule&c1_type=text&c1_required=on"
    );
    let uri = format!("{}/structure", page_of(&o.karl));
    let (status, headers, body) = plain(app, "POST", &uri, Some(form), &o.bea_session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let saved = s.schema_version(&led_to(&headers)).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.tables[0].about.as_deref(), Some("Ours"));
    assert_eq!(file.tables[0].access, before.tables[0].access);
    assert_eq!(file.tables[1..], before.tables[1..]);
    assert_eq!(file.writes, before.writes);
}
