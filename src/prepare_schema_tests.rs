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
use crate::schema_file::{self, TEMPLATE_1, lines::line_of};
use crate::store::AgentId;
use crate::store::schema::{
    NEW, SAVE, STAGE, TEMPLATE_1_SCHEMA, TEMPLATE_1_VERSION, VersionSource,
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
    // The library: template 1 at v1, its picker and Load this version.
    let library = &page[page.find("id=\"library\"").unwrap()..];
    assert!(
        library.contains("<span>Template 1</span> <span class=\"pill\">v1</span>"),
        "{page}"
    );
    assert!(
        library.contains(&format!(
            "<option value=\"{TEMPLATE_1_VERSION}\" selected>v1</option>"
        )),
        "{page}"
    );
    assert!(library.contains("Load this version"), "{page}");
    assert!(page.contains(CLONE_LATER), "{page}");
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
        page.contains(&format!(">\n{TEMPLATE_1}</textarea>")),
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
    assert!(strip.contains("Tables: 1 of 32"), "{strip}");
    #[cfg(feature = "schema")]
    assert!(strip.contains("Queries proved: 1 of 1"), "{strip}");
    assert!(
        strip.contains(&format!(
            "File: {} bytes of 65536 (64 KiB)",
            TEMPLATE_1.len()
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
    let changed = format!("# Kept, as written.\n{TEMPLATE_1}");
    // The browser's CR LF read as the line feeds the field showed.
    let posted = changed.replace('\n', "\r\n");
    let (status, headers, body) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_VERSION, 1, &posted)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    let saved = o.rig.store().schema_version(&v2).await.unwrap().unwrap();
    assert_eq!(saved.version, 2);
    assert_eq!(saved.schema_id, TEMPLATE_1_SCHEMA);
    assert_eq!(saved.text, changed);
    assert_eq!(saved.based_on.as_deref(), Some(TEMPLATE_1_VERSION));
    assert_eq!(saved.source, VersionSource::File);
    assert_eq!(
        records(&o).await,
        vec![record(SAVE, None, None), record(SAVE, Some("ok"), None)]
    );

    // Load this version: v2 its bytes, v1 its own, nothing written.
    let at = |v: &str| format!("{}?version={v}", page_of(&o.karl));
    let (status, _, page) = plain(app, "GET", &at(&v2), None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(&format!(">\n{changed}</textarea>")), "{page}");
    assert!(
        page.contains("<span>Template 1</span> <span class=\"pill\">v2</span>"),
        "{page}"
    );
    assert!(page.contains("based on v1"), "{page}");
    let (_, _, page) = plain(app, "GET", &at(TEMPLATE_1_VERSION), None, &o.bea_session).await;
    assert!(
        page.contains(&format!(">\n{TEMPLATE_1}</textarea>")),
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
        Some(file_form(&v2, 2, &bad)),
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
    assert_eq!(versions.unwrap().len(), 2);

    // A text that is not TOML names its error's line.
    let broken = changed.replacen("name = \"entries\"", "name = \"entries", 1);
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(&v2, 2, &broken)),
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
        "version={TEMPLATE_1_VERSION}&read=1&table=0&name=entries&about={}&key=0\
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
    let v2 = led_to(&headers);
    let saved = o.rig.store().schema_version(&v2).await.unwrap().unwrap();
    assert_eq!(saved.version, 2);
    assert_eq!(saved.source, VersionSource::Form);
    assert_eq!(saved.based_on.as_deref(), Some(TEMPLATE_1_VERSION));
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let template = schema_file::parse(TEMPLATE_1.as_bytes()).unwrap();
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
        "version={v2}&read=2&table=0&name=entries&key=0&c0_name=key&c0_type=text\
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

/// **A save over a moved newest answers 409** with the newest now, its
/// first record answered as failed, nothing saved.
///
/// Perturbation (measured 2026-12-14): send the store the newest number rather than the one the
/// form read, and the second save lands as v3.
#[tokio::test]
async fn a_save_over_a_moved_newest_answers_409() {
    let Some((o, _, _)) = prepared().await else {
        return;
    };
    let app = &o.rig.app;
    let save_at = format!("{}/file", page_of(&o.karl));
    let first = format!("{TEMPLATE_1}# one\n");
    let (status, _, body) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_VERSION, 1, &first)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let second = format!("{TEMPLATE_1}# two\n");
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_VERSION, 1, &second)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("v2 is the newest now"), "{page}");
    assert!(
        page.contains(&format!(">\n{second}</textarea>")),
        "kept: {page}"
    );
    // The redrawn forms carry the newest the refused save read, not the
    // newest now: a second press meets the same check, and only a fresh read
    // of the page moves it forward.
    assert!(page.contains("name=\"read\" value=\"1\""), "{page}");
    assert!(!page.contains("name=\"read\" value=\"2\""), "{page}");
    let (status, _, page) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_VERSION, 1, &second)),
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
    assert_eq!(versions.unwrap().len(), 2);
}

/// **Stage, and stage again over the version read** (Spec 6.4): staged,
/// the pill names it; a staging over a staged version moved since is
/// refused 409, as is the version staged already.
///
/// Perturbation (measured 2026-12-14): send the store no `read` whatever the form names, and the
/// re-staging over v1 is refused as stale.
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
        Some(stage(TEMPLATE_1_VERSION, "")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(led_to(&headers), TEMPLATE_1_VERSION);
    let staged = o.rig.store().staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(staged.version.version_id, TEMPLATE_1_VERSION);
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("<span class=\"pill\" id=\"staged-pill\">Staged: Template 1 v1</span>"),
        "{page}"
    );
    #[cfg(feature = "schema")]
    assert!(
        page.contains("<span class=\"status ok\" id=\"staged-proof\">all 1 queries proved</span>"),
        "{page}"
    );
    assert!(page.contains("This version is the one staged."), "{page}");

    // A second version, saved and staged over v1.
    let save_at = format!("{}/file", page_of(&o.karl));
    let two = format!("{TEMPLATE_1}# two\n");
    let (status, headers, _) = plain(
        app,
        "POST",
        &save_at,
        Some(file_form(TEMPLATE_1_VERSION, 1, &two)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let v2 = led_to(&headers);
    // Over none staged, as a page read before the first staging: stale.
    let (status, _, page) =
        plain(app, "POST", &stage_at, Some(stage(&v2, "")), &o.bea_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("Template 1 v1 is staged now"), "{page}");
    // The redrawn Stage form keeps the staging it read, none.
    assert!(
        !page.contains(&format!("name=\"read\" value=\"{TEMPLATE_1_VERSION}\"")),
        "{page}"
    );
    let (status, _, body) = plain(
        app,
        "POST",
        &stage_at,
        Some(stage(&v2, TEMPLATE_1_VERSION)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let staged = o.rig.store().staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(staged.version.version_id, v2);
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("Staged: Template 1 v2, based on v1"),
        "{page}"
    );
    // The one staged already.
    let (status, _, page) = plain(
        app,
        "POST",
        &stage_at,
        Some(stage(&v2, &v2)),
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
        Some(format!("version={TEMPLATE_1_VERSION}&read=")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(page.contains(&import_at), "{page}");
    assert!(
        page.contains(&format!("name=\"staged\" value=\"{TEMPLATE_1_VERSION}\"")),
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
            TEMPLATE_1_VERSION,
            1,
            &format!("{TEMPLATE_1}# two\n"),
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
        Some(format!("name=Nodes&from={TEMPLATE_1_VERSION}")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let made = o.rig.store().schema_version(&led_to(&headers)).await;
    let made = made.unwrap().unwrap();
    assert_eq!(made.version, 1);
    assert_eq!(made.text, TEMPLATE_1);
    assert_eq!(made.based_on.as_deref(), Some(TEMPLATE_1_VERSION));
    let (_, _, page) = plain(app, "GET", &page_of(&o.karl), None, &o.bea_session).await;
    assert!(
        page.contains("<span>Nodes</span> <span class=\"pill\">v1</span>"),
        "{page}"
    );
    let (status, _, page) = plain(
        app,
        "POST",
        &new_at,
        Some(format!("name=nodes&from={TEMPLATE_1_VERSION}")),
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
    let text = format!("{TEMPLATE_1}# a revision\n");
    let (status, headers, body) = plain(
        app,
        "POST",
        &format!("{}/file", page_of(&o.karl)),
        Some(file_form(TEMPLATE_1_VERSION, 1, &text)),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let revision = led_to(&headers);
    assert_ne!(revision, TEMPLATE_1_VERSION);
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
    let text = format!("{TEMPLATE_1}# mine\n");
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
        (save_at.clone(), file_form(TEMPLATE_1_VERSION, 1, &text)),
        (
            format!("{page}/stage"),
            format!("version={TEMPLATE_1_VERSION}&read="),
        ),
        (
            format!("{page}/new"),
            format!("name=Mine&from={TEMPLATE_1_VERSION}"),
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
    assert_eq!(versions.unwrap().len(), 1);
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(o.rig.store().staged_schema(&karl).await.unwrap().is_none());
}
