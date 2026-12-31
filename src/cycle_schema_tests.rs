//! conforms: web-the-schema-is-edited-in-place-as-its-next-version
//! conforms: web-a-rule-saved-says-first-it-makes-a-new-agent
//!
//! **The schema, edited in place on the data cycle** (Spec 6.5, act c, item
//! 2; `src/surfaces/cycle_schema.rs`), against the real router with the
//! verbs' rig: an admin `ada`, the agent `karl`, `bea` holding `operator`
//! on it, `cay` holding `observer`, and `dee`, who holds nothing. No name
//! is a real one. A save and a staging write the store alone; the lay's
//! tests answer as admin-con from a fake connector holding minted
//! credentials, and no test reaches an agent.

use axum::http::{HeaderMap, StatusCode, header};
use serde_json::json;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{FromClient, ToClient, VerbOutcome, capability};
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::prepare_move_tests::{MOVED, laid, template};
use crate::prepare_rows_tests::stage;
use crate::schema_file;
use crate::store::schema::{
    NEW, SAVE, STAGE, TEMPLATE_1_SCHEMA, TEMPLATE_1_V2_VERSION, TEMPLATE_1_VERSION, VersionSource,
};
use crate::store::{AgentId, Store};
use crate::surfaces::cycle_schema::{
    FILE_KEEPS, FILE_PATH, FIXED_PATH, FORM_KEEPS, LAID, LAY_ACT, LAY_PATH, LOADED, NEW_AGENT_SAID,
    NEW_PATH, NO_SUCH_PART, NONE_LAID, NONE_STAGED, NOT_IN_ROLES, QUERY_PATH, REFUSED_HERE,
    REFUSED_NOW, RULES_IN_THE_FILE, SAVE_ACT, STAGE_ACT, STAGE_PATH, STAGED_ALREADY, TABLE_PATH,
    TRANSLATES, UNREADABLE,
};
use crate::surfaces::cycle_tables::UNLOAD_THERE;
use crate::surfaces::prepare_move::{LAY_STALE, why};
use crate::surfaces::schema_edit::{Fixed, NOT_GRANTED};
use crate::surfaces::tables_refused::QUERY_FORMS;
use crate::verbs_tests::{Operated, operated, operated_saying};

/// **A schema written for these tests**, no agent's: the move tests' node
/// table, `routes` and their query `by_label`, then a table `note` with a
/// named append and an election.
fn fixture() -> String {
    format!(
        "{MOVED}\n[[table]]\nname = \"note\"\nkey = \"id\"\n\n\
         [[table.column]]\nname = \"id\"\ntype = \"integer\"\nrequired = true\n\n\
         [[table.column]]\nname = \"origin\"\ntype = \"text\"\nrequired = true\n\n\
         [[table.column]]\nname = \"body\"\ntype = \"text\"\nrequired = true\n\n\
         [[append]]\nname = \"keep\"\ntable = \"note\"\n\
         binding = [{{ column = \"origin\", input = \"origin\" }}, {{ column = \"body\", input = \"received\" }}]\n\n\
         [election]\nall-kinds = false\nkeys = [{{ kind = \"turn.started\", paths = [\"request\"] }}]\n"
    )
}

/// The fixture with a second query that does not prove, as a version
/// saved from the whole file may hold one.
fn fixture_with_an_unproved_query() -> String {
    format!(
        "{}\n[[query]]\nname = \"nowhere\"\nsql = \"SELECT id FROM nowhere\"\n",
        fixture()
    )
}

/// karl operated, bea `operator`, cay `observer` and dee no grant; the
/// fixture saved as the template Fixture's version 1.
struct Rigged {
    o: Operated,
    cay: String,
    dee: String,
    v1: String,
}

async fn rigged_as(o: Operated, text: &str) -> Rigged {
    let s = o.rig.store().clone();
    let (cay_id, cay) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay_id, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (_, dee) = signed_in(&o.rig.app, &s, &mut authenticator(), "dee").await;
    let karl: AgentId = o.karl.parse().unwrap();
    let v1 = template(&s, &o.bea, &karl, "Fixture", text).await;
    Rigged { o, cay, dee, v1 }
}

async fn rigged() -> Option<Rigged> {
    Some(rigged_as(operated(&["show"]).await?, &fixture()).await)
}

/// An operator's admin-con stating `move`, its ceiling the move's lines,
/// the agent at rest: a lay can be asked.
async fn rigged_to_lay() -> Option<Rigged> {
    let o = operated_saying(
        &["show", "seed", "lay-schema", "install-state"],
        &[capability::PROMPT, capability::SEED, capability::MOVE],
    )
    .await?;
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    Some(rigged_as(o, &fixture()).await)
}

/// A request, its body's entities decoded.
async fn plain(
    r: &Rigged,
    method: &str,
    uri: &str,
    form: Option<String>,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let (status, headers, body) = send_as(&r.o.rig.app, method, uri, form, session).await;
    (status, headers, decoded(&body))
}

fn encoded(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// A route's address for karl.
fn at(r: &Rigged, path: &str) -> String {
    path.replace("{agent}", &r.o.karl)
}

/// The column's address on `open` of `version`.
fn column(r: &Rigged, open: &str, version: &str) -> String {
    format!(
        "/agents/{}/cycle?open={}&version={version}",
        r.o.karl,
        encoded(open)
    )
}

type Record = (String, Option<String>, Option<String>);

/// The records of the schema's saves and stagings: each action, its outcome
/// and its refusal, oldest first.
async fn records(s: &Store) -> Vec<Record> {
    records_of(s, &[SAVE, STAGE]).await
}

/// The records of these actions, the same. The rig makes a template of its
/// own, so [`NEW`] has records before a test begins.
async fn records_of(s: &Store, actions: &[&str]) -> Vec<Record> {
    sqlx::query_as(
        "SELECT action, outcome, refusal FROM audit WHERE action = ANY($1) \
         ORDER BY at, audit_id",
    )
    .bind(actions)
    .fetch_all(&s.pool)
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

/// Every record the audit holds, counted.
async fn audited(s: &Store) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit")
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// Every schema version the store holds, counted.
async fn versions(s: &Store) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM schema_version")
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The version identity a 303 leads to.
fn led_to(headers: &HeaderMap) -> String {
    let at = headers[header::LOCATION].to_str().unwrap();
    let version = at.split("version=").nth(1).expect("a version");
    version.split('&').next().unwrap().to_owned()
}

/// The table form of the fixture's `node`, table 0, with one more column
/// named `added`.
fn table_form(version: &str, read: i64, added: &str) -> String {
    format!(
        "version={version}&read={read}&table=0&name=node&about=&key=0&key2=\
         &c0_name=id&c0_type=integer&c0_required=on&c0_about=\
         &c1_name=label&c1_type=text&c1_required=on&c1_about=\
         &c2_name=tags&c2_type=json&c2_about=\
         &c3_name={added}&c3_type=integer&c3_about=&add=3"
    )
}

fn query_form(version: &str, read: i64, query: &str, sql: &str) -> String {
    format!(
        "version={version}&read={read}&query={query}&sql={}",
        encoded(sql)
    )
}

fn file_form(version: &str, read: i64, text: &str) -> String {
    format!("version={version}&read={read}&text={}", encoded(text))
}

/// A button `label` disabled with `why`, its reason's id `id`.
fn disabled(label: &str, id: &str, why: &str) -> String {
    format!(
        "<button type=\"submit\" class=\"verb\" disabled aria-describedby=\"{id}\">{label}</button><span class=\"why\" id=\"{id}\">{why}</span>"
    )
}

/// **What pressing the form `id` sends**, read from the page: its address,
/// and its hidden fields as a body.
fn drawn(page: &str, id: &str) -> (String, String) {
    let held = |tag: &str, name: &str| {
        let from = tag.split_once(&format!(" {name}=\"")).unwrap().1;
        from.split_once('"').unwrap().0.to_owned()
    };
    let mark = page.find(&format!(" id=\"{id}\"")).expect(id);
    let form = &page[page[..mark].rfind("<form").unwrap()..];
    let form = &form[..form.find("</form>").unwrap()];
    let fields: Vec<String> = form
        .split("<input type=\"hidden\"")
        .skip(1)
        .map(|tag| format!("{}={}", held(tag, "name"), held(tag, "value")))
        .collect();
    (held(form, "action"), fields.join("&"))
}

/// **Every select of a form the script keeps marks one option**, as the
/// script reads a choice against the marks: how many there are.
fn each_kept_select_marks_one(page: &str) -> usize {
    let mut selects = 0;
    for form in page.split("<form ").skip(1) {
        let form = form.split("</form>").next().unwrap();
        if !form.split('>').next().unwrap().contains("data-keep") {
            continue;
        }
        for select in form.split("<select ").skip(1) {
            let select = select.split("</select>").next().unwrap();
            assert_eq!(select.matches(" selected>").count(), 1, "{select}");
            selects += 1;
        }
    }
    selects
}

/// A query that proves on the fixture, and one that does not.
const PROVED: &str = "SELECT id, label FROM node WHERE label = :label";
const UNPROVED: &str = "SELECT id FROM nowhere WHERE label = :label";

/// **The State lane links the schema, and its column draws the library,
/// the parts and the forms, asking nothing and writing nothing** (Spec
/// 6.5, act c): the lanes carry the link alone; with nothing staged the
/// column loads template 1's newest and says none is staged and none laid;
/// Load this version is a `GET` form naming `open=schema`; a version loaded
/// draws its tables and queries as links, its appends and its election
/// said; a version not of its identity's shape is 400 and an unknown one
/// 404; a part the version does not hold is said; no grant answers as an
/// unknown agent.
///
/// The version picker is marked `data-keep`, so a version chosen and not
/// loaded is kept through a turn drawn in place, and every select of such a
/// form marks one option, so one nobody touched is not read as chosen.
///
/// The note of the query forms the lay refuses stands where a table takes a
/// running agent's rows, and not on template 1. Perturbation (measured
/// 2026-12-30): in `cycle_schema::column`, draw it whatever the file
/// declares, and template 1's column carries it; count no table in the
/// bounds' line, and the version's own numbers are not found.
///
/// Perturbations: in the page's template, draw a form in the State lane
/// beside the link, and the lanes hold a form (measured 2026-12-24); in
/// the column's template, drop the picker's `data-keep`, and the picker's
/// form is not found; mark no version of a template not loaded, or no type
/// of the Add column row, and a kept select marks none (measured
/// 2026-12-25).
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn the_schema_column_draws_the_library_and_the_parts_and_asks_nothing() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let (audit_before, versions_before) = (audited(&s).await, versions(&s).await);

    // The lane's link, and no form on the lanes.
    let page_at = format!("/agents/{}/cycle", r.o.karl);
    let (status, _, page) = plain(&r, "GET", &page_at, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{}/cycle?open=schema\">The schema</a>",
            r.o.karl
        )),
        "{page}"
    );
    let lanes = &page[page.find("<div class=\"cycle-lanes\">").unwrap()
        ..page.find("<aside class=\"ring-chat\"").unwrap()];
    assert!(!lanes.contains("<form"), "the lanes carry links alone");
    assert!(!page.contains("cycle-editing"), "{page}");

    // Nothing staged: template 1's newest, and the two sources said.
    let (status, headers, page) =
        plain(&r, "GET", &format!("{page_at}?open=schema"), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        page.contains("<h2 id=\"open-title\">Template 1 v2</h2>"),
        "{page}"
    );
    assert!(page.contains(NONE_STAGED), "{page}");
    assert!(page.contains(NONE_LAID), "{page}");
    assert!(
        page.contains("class=\"cycle-grid cycle-editing\""),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<form method=\"get\" action=\"/agents/{}/cycle\" class=\"schema-load\" data-keep>",
            r.o.karl
        )),
        "{page}"
    );
    assert!(
        page.contains("<input type=\"hidden\" name=\"open\" value=\"schema\">"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<option value=\"{TEMPLATE_1_V2_VERSION}\" selected>v2</option>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!("<option value=\"{}\" selected>v1</option>", r.v1)),
        "the fixture's picker opens on its newest, marked: {page}"
    );
    assert!(each_kept_select_marks_one(&page) >= 2, "{page}");
    let (_, _, new) = plain(
        &r,
        "GET",
        &column(&r, "schema-table:new", &r.v1),
        None,
        &bea,
    )
    .await;
    assert!(each_kept_select_marks_one(&new) >= 1, "{new}");
    let (_, _, table) = plain(&r, "GET", &column(&r, "schema-table:0", &r.v1), None, &bea).await;
    assert!(each_kept_select_marks_one(&table) >= 4, "{table}");
    for said in [STAGE_ACT, LAY_ACT, RULES_IN_THE_FILE] {
        assert!(page.contains(said), "{said}: {page}");
    }
    // Template 1 declares no named append, so the note of the query forms
    // the lay refuses is not drawn (Spec 7.9).
    assert!(!page.contains("id=\"schema-query-forms\""), "{page}");
    assert!(new.contains("placeholder=\"Add column\""), "{new}");

    // The fixture loaded: its parts.
    let (status, _, page) = plain(&r, "GET", &column(&r, "schema", &r.v1), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("<h2 id=\"open-title\">Fixture v1</h2>"),
        "{page}"
    );
    for part in ["schema-table:0", "schema-table:2", "schema-table:new"] {
        assert!(
            page.contains(&format!("href=\"{}\"", column(&r, part, &r.v1))),
            "{part}: {page}"
        );
    }
    assert!(
        page.contains(&format!(
            "href=\"{}\"",
            column(&r, "schema-query:by_label", &r.v1)
        )),
        "{page}"
    );
    #[cfg(feature = "schema")]
    assert!(page.contains("proved; reads node"), "{page}");
    assert!(
        page.contains("into note: origin from origin, body from received"),
        "{page}"
    );
    assert!(
        page.contains("only the kinds named; turn.started: request"),
        "{page}"
    );
    // The version against the file's bounds, and the way to its rows.
    let fixed = fixture();
    let file = schema_file::parse(fixed.as_bytes()).unwrap();
    assert!(
        page.contains(&format!(
            "This version holds {} of 32 tables and {} of 32 named queries, in {} of 65536 bytes.",
            file.tables.len(),
            file.queries.len(),
            fixed.len()
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "<a href=\"/agents/{}/prepare/schema\">Rows and install</a>",
            r.o.karl
        )),
        "{page}"
    );
    // The fixture lays a named append, so the note is drawn.
    assert!(
        page.contains(&format!(
            "<p class=\"note read\" id=\"schema-query-forms\">{QUERY_FORMS}</p>"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!("href=\"{}\"", column(&r, "schema-file", &r.v1))),
        "{page}"
    );

    // A version's shape, an unknown version, a part the version lacks.
    let bad = format!("{page_at}?open=schema&version=sv-1");
    let (status, _, _) = plain(&r, "GET", &bad, None, &bea).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let unknown = column(&r, "schema", "sv-00000000000000ff");
    let (status, _, _) = plain(&r, "GET", &unknown, None, &bea).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for part in ["schema-table:9", "schema-query:absent"] {
        let (status, _, page) = plain(&r, "GET", &column(&r, part, &r.v1), None, &bea).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(page.contains(NO_SUCH_PART), "{part}: {page}");
        assert!(!page.contains("Save as the next version"), "{part}: {page}");
    }
    // A part the column does not open is nothing opened, as any other.
    let (status, _, page) =
        plain(&r, "GET", &column(&r, "schema-election", &r.v1), None, &bea).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Nothing opened"), "{page}");

    // No grant: as an unknown agent.
    let (status, _, _) = plain(&r, "GET", &column(&r, "schema", &r.v1), None, &r.dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    assert_eq!(audited(&s).await, audit_before, "drawing wrote no record");
    assert_eq!(versions(&s).await, versions_before, "drawing saved nothing");
    let karl: AgentId = r.o.karl.parse().unwrap();
    assert!(s.staged_schema(&karl).await.unwrap().is_none());
}

/// **A form that does not apply is drawn disabled with its reason, never
/// hidden** (Spec 6.5, act c): an observer reads every form of the column,
/// its Save, Stage and Lay each disabled as "not in your roles".
///
/// Perturbation (measured 2026-12-24): take every reader as carrying
/// `seed` in `column`, and the observer's Stage is drawn enabled.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn an_observer_reads_the_forms_disabled_with_their_reason() {
    let Some(r) = rigged().await else {
        return;
    };
    let (status, _, page) = plain(&r, "GET", &column(&r, "schema", &r.v1), None, &r.cay).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&disabled(
            "Stage Fixture v1",
            "schema-stage-why",
            NOT_IN_ROLES
        )),
        "{page}"
    );
    assert!(
        page.contains(&disabled("Lay the schema", "schema-lay-why", NOT_IN_ROLES)),
        "{page}"
    );
    for (label, id) in [
        ("Add routes", "schema-routes-why"),
        ("Add the vocabulary tables", "schema-vocabulary-why"),
        ("Make the template", "schema-new-why"),
    ] {
        assert!(
            page.contains(&disabled(label, id, NOT_IN_ROLES)),
            "{label}: {page}"
        );
    }
    for part in ["schema-table:0", "schema-query:by_label", "schema-file"] {
        let (status, _, page) = plain(&r, "GET", &column(&r, part, &r.v1), None, &r.cay).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert!(
            page.contains(&disabled(
                "Save as the next version",
                "schema-save-why",
                NOT_IN_ROLES
            )),
            "{part}: {page}"
        );
        assert!(
            !page.contains("<button type=\"submit\" class=\"verb\">Save as the next version"),
            "{part}: {page}"
        );
    }
    // bea's are offered.
    let bea = r.o.bea_session.clone();
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema-table:0", &r.v1), None, &bea).await;
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Save as the next version</button>"),
        "{page}"
    );
}

/// **A table is saved in place as the template's next version, and the
/// sentence stands above its Save** (Spec 6.5, act c): the column's table
/// form holds the table's fields; above Save stands "Saving makes
/// the next version of this schema. A changed schema is a new agent: this
/// agent keeps the schema laid on it.", and the form says a save reaches
/// no agent; a save lands 303 on the column at the new version's table,
/// the version the next number, written from the form, based on the
/// version shown, with its first record and outcome; a refused table draws
/// the page again at 422 with the form as typed, the number it read, the
/// answer under "Refused here", the form marked `data-unsaved` and the
/// page's own address named for a turn drawn in place; no record.
///
/// Perturbations (each measured 2026-12-24): in the template, draw the
/// sentence after the button, and the order check fails; in
/// `cycle_schema::finish`, land a done save on the page of rows' address,
/// and the `Location` is not the column's; in `finish`, redraw a refusal
/// with no form kept, and the typed column is gone; in `cycle.js`, drop
/// the loop over the forms marked `data-keep`, and the script keeps no
/// schema form.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
/// conforms: web-a-rule-saved-says-first-it-makes-a-new-agent
#[tokio::test]
async fn a_table_is_saved_in_place_as_the_next_version() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let opened = column(&r, "schema-table:0", &r.v1);
    let (status, _, page) = plain(&r, "GET", &opened, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let form_at = page
        .find(&format!(
            "<form method=\"post\" action=\"{}\" id=\"schema-table-form\" data-keep>",
            at(&r, TABLE_PATH)
        ))
        .expect("the table's form");
    let form = &page[form_at..form_at + page[form_at..].find("</form>").unwrap()];
    for field in [
        format!("name=\"version\" value=\"{}\"", r.v1),
        "name=\"read\" value=\"1\"".to_owned(),
        "name=\"table\" value=\"0\"".to_owned(),
        "name=\"c1_name\" class=\"mono\" value=\"label\"".to_owned(),
        "name=\"add\" value=\"3\"".to_owned(),
    ] {
        assert!(form.contains(&field), "{field}: {form}");
    }
    let (said, save) = (
        form.find(NEW_AGENT_SAID).expect("the sentence in the form"),
        form.find("Save as the next version").expect("Save"),
    );
    assert!(said < save, "the sentence stands above Save: {form}");
    assert!(page.contains(SAVE_ACT), "{page}");
    assert!(page.contains(FORM_KEEPS), "{page}");
    assert!(!page.contains("data-unsaved"), "{page}");
    assert!(!page.contains("data-page="), "{page}");

    let (status, headers, body) = plain(
        &r,
        "POST",
        &at(&r, TABLE_PATH),
        Some(table_form(&r.v1, 1, "weight")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        column(&r, "schema-table:0", &v2)
    );
    let saved = s.schema_version(&v2).await.unwrap().unwrap();
    assert_eq!(
        (saved.version, saved.source, saved.based_on.as_deref()),
        (2, VersionSource::Form, Some(r.v1.as_str()))
    );
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let before = schema_file::parse(fixture().as_bytes()).unwrap();
    assert_eq!(file.tables[0].columns.len(), 4);
    assert_eq!(file.tables[0].columns[3].name, "weight");
    assert!(!file.tables[0].columns[3].required);
    assert_eq!(
        file.tables[0].columns[..3],
        before.tables[0].columns[..],
        "the columns not edited stand as they were"
    );
    assert_eq!(file.about, before.about);
    assert_eq!(file.tables[1..], before.tables[1..]);
    assert_eq!(
        (&file.queries, &file.appends, &file.election),
        (&before.queries, &before.appends, &before.election)
    );
    assert_eq!(
        records(&s).await,
        vec![record(SAVE, None, None), record(SAVE, Some("ok"), None)]
    );
    // The version shown is never changed.
    let shown = s.schema_version(&r.v1).await.unwrap().unwrap();
    assert_eq!(shown.text, fixture());
    // The column the save leads to draws the new version.
    let (status, _, page) = plain(&r, "GET", &column(&r, "schema-table:0", &v2), None, &bea).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        page.contains("<h2 id=\"open-title\">Fixture v2</h2>"),
        "{page}"
    );
    assert!(page.contains("value=\"weight\""), "{page}");

    // Refused: a column named twice. The form as typed, no record.
    let (status, _, page) = plain(
        &r,
        "POST",
        &at(&r, TABLE_PATH),
        Some(table_form(&v2, 2, "label")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains(
            "Refused: BadValue at table.0.column.3.name: names a column an earlier one of the table names."
        ),
        "{page}"
    );
    assert!(page.contains(REFUSED_HERE), "{page}");
    assert!(
        page.contains("name=\"c3_name\" class=\"mono\" value=\"label\""),
        "kept as typed: {page}"
    );
    assert!(page.contains("name=\"read\" value=\"2\""), "{page}");
    assert!(
        page.contains("id=\"schema-table-form\" data-keep data-unsaved>"),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "data-page=\"{}\"",
            column(&r, "schema-table:0", &v2)
        )),
        "{page}"
    );
    assert_eq!(
        records(&s).await.len(),
        2,
        "a refused table writes no record"
    );
    assert_eq!(s.schema_versions(&saved.schema_id).await.unwrap().len(), 2);
    // The script keeps a schema form through a turn drawn in place.
    let script = include_str!("../assets/surfaces/cycle.js");
    for kept in [
        "drawn.querySelectorAll(\"form[data-keep]\")",
        "form.hasAttribute(\"data-unsaved\") || form.contains(document.activeElement)",
        "if ([...form.elements].some(changed)) return true;",
        "if (field.tagName !== \"INPUT\" && field.tagName !== \"TEXTAREA\") return false;",
    ] {
        assert!(
            script.contains(kept),
            "cycle.js keeps a schema form: {kept}"
        );
    }
}

/// **A query's SQL is proved before it is saved** (Spec 6.5, act c): the
/// query form saves the SQL of the query it names; a query that does not
/// prove is refused 422 with the proof's reason, the SQL kept as typed,
/// nothing saved and no record; one that proves lands as the next version;
/// a query the version does not hold is 404 with no record. **What the
/// check does to stored versions**: a version holding another query that
/// does not prove loads, and its proving query is saved; only the query
/// the form saves is judged.
///
/// Perturbation (measured 2026-12-24): in `cycle_schema::save_query`,
/// take every query as proved, and the query reading `nowhere` is saved
/// (303).
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[cfg(feature = "schema")]
#[tokio::test]
async fn a_query_is_proved_before_it_is_saved() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let r = rigged_as(o, &fixture_with_an_unproved_query()).await;
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let opened = column(&r, "schema-query:by_label", &r.v1);
    let (status, _, page) = plain(&r, "GET", &opened, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!(
            "<form method=\"post\" action=\"{}\" id=\"schema-query-form\" data-keep>",
            at(&r, QUERY_PATH)
        )),
        "{page}"
    );
    assert!(
        page.contains(">\nSELECT id FROM node WHERE label = :label</textarea>"),
        "{page}"
    );
    assert!(
        page.contains("The saved query: proved; reads node."),
        "{page}"
    );
    assert!(page.contains(":label text"), "{page}");
    let form_at = page.find("id=\"schema-query-form\"").unwrap();
    let form = &page[form_at..form_at + page[form_at..].find("</form>").unwrap()];
    assert!(
        form.find(NEW_AGENT_SAID).unwrap() < form.find("Save as the next version").unwrap(),
        "the sentence stands above Save: {form}"
    );
    // The other query, as stored, is said refused and still opens.
    let (_, _, other) = plain(
        &r,
        "GET",
        &column(&r, "schema-query:nowhere", &r.v1),
        None,
        &bea,
    )
    .await;
    assert!(
        other.contains("The saved query does not prove: "),
        "{other}"
    );

    // Refused by the proof: nothing saved, no record, the SQL kept.
    let (status, _, page) = plain(
        &r,
        "POST",
        &at(&r, QUERY_PATH),
        Some(query_form(&r.v1, 1, "by_label", UNPROVED)),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("Refused: the query by_label does not prove: "),
        "{page}"
    );
    assert!(
        page.contains(&format!(">\n{UNPROVED}</textarea>")),
        "{page}"
    );
    assert!(
        page.contains("id=\"schema-query-form\" data-keep data-unsaved>"),
        "{page}"
    );
    assert!(
        records(&s).await.is_empty(),
        "a refused query writes no record"
    );
    assert_eq!(s.schema_version(&r.v1).await.unwrap().unwrap().version, 1);

    // A query the version does not hold: 404, no record.
    let (status, _, body) = plain(
        &r,
        "POST",
        &at(&r, QUERY_PATH),
        Some(query_form(&r.v1, 1, "absent", PROVED)),
        &bea,
    )
    .await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::NOT_FOUND, NO_SUCH_PART)
    );
    assert!(records(&s).await.is_empty());

    // Proved: saved as the next version, though `nowhere` beside it still
    // does not prove.
    let (status, headers, body) = plain(
        &r,
        "POST",
        &at(&r, QUERY_PATH),
        Some(query_form(&r.v1, 1, "by_label", PROVED)),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        column(&r, "schema-query:by_label", &v2)
    );
    let saved = s.schema_version(&v2).await.unwrap().unwrap();
    assert_eq!((saved.version, saved.source), (2, VersionSource::Form));
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.queries[0].sql, PROVED);
    assert_eq!(file.queries[0].parameters.len(), 1);
    assert_eq!(file.queries[1].sql, "SELECT id FROM nowhere");
    assert_eq!(
        records(&s).await,
        vec![record(SAVE, None, None), record(SAVE, Some("ok"), None)]
    );

    // The stored query that does not prove is not saved again unproved.
    let (status, _, page) = plain(
        &r,
        "POST",
        &at(&r, QUERY_PATH),
        Some(query_form(
            &v2,
            2,
            "nowhere",
            "SELECT id FROM nowhere LIMIT 1",
        )),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("Refused: the query nowhere does not prove: "),
        "{page}"
    );
}

/// **A query's `translate-returns` is said on its form, and a save keeps
/// it** (Spec 6.5, act c): a query that states it draws the sentence, so a
/// person changing what the query returns sees that its answer is put into
/// STE; a query that does not state it draws none; the form saves the SQL
/// and leaves `translate-returns` as saved.
///
/// Perturbation (measured 2026-12-25): in `cycle_schema::column`, read
/// every query as not translating, and the sentence is not drawn.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[cfg(feature = "schema")]
#[tokio::test]
async fn a_querys_translate_returns_is_said_and_kept() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let text = format!(
        "{}\n[[query]]\nname = \"labels\"\nsql = \"SELECT label FROM node\"\ntranslate-returns = true\n",
        fixture()
    );
    let r = rigged_as(o, &text).await;
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let opened = column(&r, "schema-query:labels", &r.v1);
    let (status, _, page) = plain(&r, "GET", &opened, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!(
            "<p class=\"note read\" id=\"schema-query-translates\">{TRANSLATES}</p>"
        )),
        "{page}"
    );
    let (_, _, other) = plain(
        &r,
        "GET",
        &column(&r, "schema-query:by_label", &r.v1),
        None,
        &bea,
    )
    .await;
    assert!(!other.contains("schema-query-translates"), "{other}");

    let (status, headers, body) = plain(
        &r,
        "POST",
        &at(&r, QUERY_PATH),
        Some(query_form(&r.v1, 1, "labels", "SELECT label, id FROM node")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let saved = s.schema_version(&led_to(&headers)).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let labels = file.queries.iter().find(|q| q.name == "labels").unwrap();
    assert_eq!(labels.sql, "SELECT label, id FROM node");
    assert!(labels.translate_returns, "the save keeps translate-returns");
    assert!(!file.queries[0].translate_returns);
}

/// **The whole file is saved in place as typed, and a refusal names its
/// line** (Spec 6.5, act c): the box holds the
/// version's text; a save lands as the next version, its bytes the text
/// typed, its source the file; a text the grammar refuses is 422 naming
/// the line, kept in the box, no record. The whole file reaches what the
/// forms do not: a named append and the election.
///
/// Perturbation (measured 2026-12-24): in `cycle_schema::save_file`, say
/// a refusal without its line, and the answer names no line.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn the_whole_file_is_saved_in_place_and_a_refusal_names_its_line() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let (status, _, page) = plain(&r, "GET", &column(&r, "schema-file", &r.v1), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!(">\n{}</textarea>", fixture())),
        "the box holds the version's text: {page}"
    );
    let form_at = page.find("id=\"schema-file-form\"").unwrap();
    let form = &page[form_at..form_at + page[form_at..].find("</form>").unwrap()];
    assert!(
        form.find(NEW_AGENT_SAID).unwrap() < form.find("Save as the next version").unwrap(),
        "the sentence stands above Save: {form}"
    );

    assert!(page.contains(FILE_KEEPS), "{page}");

    // An append's binding and the election, changed in the text.
    let text = format!("# Kept, as written.\n{}", fixture())
        .replace("input = \"received\"", "input = \"noun\"")
        .replace("paths = [\"request\"]", "paths = [\"request\", \"loop\"]");
    let posted = file_form(&r.v1, 1, &text.replace('\n', "\r\n"));
    let (status, headers, body) = plain(&r, "POST", &at(&r, FILE_PATH), Some(posted), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        column(&r, "schema-file", &v2)
    );
    let saved = s.schema_version(&v2).await.unwrap().unwrap();
    assert_eq!(
        (saved.version, saved.source, saved.text.as_str()),
        (2, VersionSource::File, text.as_str())
    );
    let shown = s.schema_version(&r.v1).await.unwrap().unwrap();
    assert_eq!(saved.based_on.as_deref(), Some(r.v1.as_str()));
    assert_eq!(saved.schema_id, shown.schema_id);
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.appends[0].binding[1].input.as_str(), "noun");
    assert_eq!(file.election.unwrap().keys[0].paths, ["request", "loop"]);

    // Load this version: each its own bytes, nothing written.
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema-file", &v2), None, &bea).await;
    assert!(page.contains(&format!(">\n{text}</textarea>")), "{page}");
    assert!(page.contains(", based on v1"), "{page}");
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema-file", &r.v1), None, &bea).await;
    assert!(
        page.contains(&format!(">\n{}</textarea>", fixture())),
        "{page}"
    );

    // Refused: a value the grammar does not take, its own line named.
    let bad = text.replacen("type = \"json\"", "type = \"float\"", 1);
    let refused = schema_file::parse(bad.as_bytes()).unwrap_err();
    let line = schema_file::lines::line_of(&bad, &refused.field);
    assert_eq!(bad.lines().nth(line - 1), Some("type = \"float\""));
    let form = file_form(&v2, 2, &bad);
    let (status, _, page) = plain(&r, "POST", &at(&r, FILE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains(&format!(
            "Refused at line {line} ({}): BadValue: is text, integer, boolean or json.",
            refused.field
        )),
        "{page}"
    );

    // Refused: a text that is not TOML names its error's line.
    let broken = text.replacen("name = \"node\"", "name = \"node", 1);
    let line = schema_file::lines::line_of(&broken, "");
    assert!(line > 1, "the error's own line");
    let form = file_form(&v2, 2, &broken);
    let (status, _, page) = plain(&r, "POST", &at(&r, FILE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains(&format!("Refused at line {line}: Malformed")),
        "{page}"
    );

    // Refused: a table with no key, named by its line.
    let bad = format!("{text}\n[[table]]\nname = \"keyless\"\n");
    let refused = schema_file::parse(bad.as_bytes()).unwrap_err();
    let line = schema_file::lines::line_of(&bad, &refused.field);
    assert!(refused.field.starts_with("table.3"), "{refused}");
    let (status, _, page) = plain(
        &r,
        "POST",
        &at(&r, FILE_PATH),
        Some(file_form(&v2, 2, &bad)),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains(&format!("Refused at line {line} ({})", refused.field)),
        "{page}"
    );
    assert!(
        page.contains(&format!(">\n{bad}</textarea>")),
        "kept: {page}"
    );
    assert!(
        page.contains("id=\"schema-file-form\" data-keep data-unsaved>"),
        "{page}"
    );
    assert_eq!(
        records(&s).await.len(),
        2,
        "a refused file writes no record"
    );
}

/// **Every save of the column is refused by the grant, and over a moved
/// newest** (Spec 6.5 act c, 2.13, 6.4), the table's, the query's and the
/// whole file's alike: a person with no grant on the agent is answered as
/// an unknown agent, one whose grant lacks `seed` 403, each with one
/// refusal record and before the version is resolved; a save over a
/// newest that moved since the page was read is 409 naming the newest now,
/// its record failed, the page drawn again with the number it read, so a
/// second press meets the same check.
///
/// Perturbations (each measured 2026-12-24): in `schema_edit::ready`,
/// resolve the version before the grant, and dee's save over an unknown
/// version writes no record; in `schema_edit::save_next`, send the store
/// the newest number rather than the one the form read, and the stale
/// saves land.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[cfg(feature = "schema")]
#[tokio::test]
async fn every_save_is_refused_by_the_grant_and_over_a_moved_newest() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let text = format!("{}# mine\n", fixture());
    let forms = |version: &str, read: i64| {
        vec![
            (TABLE_PATH, table_form(version, read, "weight")),
            (QUERY_PATH, query_form(version, read, "by_label", PROVED)),
            (FILE_PATH, file_form(version, read, &text)),
        ]
    };

    // No grant: as an unknown agent, one record each, the version unknown.
    for (path, form) in forms("sv-00000000000000ff", 1) {
        let (status, _, _) = plain(&r, "POST", &at(&r, path), Some(form), &r.dee).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
    }
    assert_eq!(
        records(&s).await,
        vec![record(SAVE, None, Some("no grant on the agent")); 3]
    );
    // No `seed`: 403, one record each.
    for (path, form) in forms(&r.v1, 1) {
        let (status, _, body) = plain(&r, "POST", &at(&r, path), Some(form), &r.cay).await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::FORBIDDEN, NOT_GRANTED),
            "{path}"
        );
    }
    assert_eq!(
        records(&s).await[3..],
        vec![record(SAVE, None, Some(NOT_GRANTED)); 3]
    );
    assert_eq!(s.schema_version(&r.v1).await.unwrap().unwrap().version, 1);
    let schema_id = s.schema_version(&r.v1).await.unwrap().unwrap().schema_id;
    assert_eq!(s.schema_versions(&schema_id).await.unwrap().len(), 1);

    // The newest moves: version 2, by the file.
    let moved = format!("{}# moved\n", fixture());
    let (status, _, body) = plain(
        &r,
        "POST",
        &at(&r, FILE_PATH),
        Some(file_form(&r.v1, 1, &moved)),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    // Each save over the number read before it: 409, twice.
    for (path, form) in forms(&r.v1, 1) {
        for press in 0..2 {
            let (status, _, page) =
                plain(&r, "POST", &at(&r, path), Some(form.clone()), &bea).await;
            assert_eq!(
                status,
                StatusCode::CONFLICT,
                "{path}, press {press}: {page}"
            );
            assert!(page.contains("v2 is the newest now"), "{path}: {page}");
            assert!(page.contains(REFUSED_HERE), "{path}: {page}");
            assert!(page.contains("name=\"read\" value=\"1\""), "{path}: {page}");
            assert!(
                !page.contains("name=\"read\" value=\"2\""),
                "{path}: {page}"
            );
            assert!(page.contains(" data-keep data-unsaved>"), "{path}: {page}");
            let kept = match path {
                TABLE_PATH => "value=\"weight\"".to_owned(),
                QUERY_PATH => format!(">\n{PROVED}</textarea>"),
                _ => format!(">\n{text}</textarea>"),
            };
            assert!(page.contains(&kept), "{path}: {kept}: {page}");
        }
    }
    let after = records(&s).await;
    assert_eq!(after.len(), 6 + 2 + 12);
    for pair in after[8..].chunks(2) {
        assert_eq!(
            pair,
            [record(SAVE, None, None), record(SAVE, Some("failed"), None)]
        );
    }
    assert_eq!(s.schema_versions(&schema_id).await.unwrap().len(), 2);
}

/// **The fixed tables are added from the column in their one shape** (Spec
/// 6.5, act c): routes, then the vocabulary tables, each saving the
/// template's next version and landing on the first table added; a version
/// that declares them offers the Add disabled with its reason and refuses
/// its post 422 with no record; an observer is refused 403 with one.
///
/// Perturbations (measured 2026-12-30): judge no version as declaring them,
/// and a second Add saves a version; offer an Add whatever is declared, and
/// the disabled one is not found.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn the_fixed_tables_are_added_from_the_column() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let fixed_at = at(&r, FIXED_PATH);
    let add = |version: &str, read: i64, which: &str| {
        Some(format!("version={version}&read={read}&which={which}"))
    };
    let first = TEMPLATE_1_VERSION;
    // Template 1's version 2 declares routes, so it offers the other Add
    // alone.
    let second = column(&r, "schema", TEMPLATE_1_V2_VERSION);
    let (_, _, page) = plain(&r, "GET", &second, None, &bea).await;
    assert!(
        page.contains(&disabled(
            "Add routes",
            "schema-routes-why",
            Fixed::Routes.held()
        )),
        "{page}"
    );
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Add the vocabulary tables</button>"),
        "{page}"
    );
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", first), None, &bea).await;
    for label in ["Add routes", "Add the vocabulary tables"] {
        let offered = format!("<button type=\"submit\" class=\"verb\">{label}</button>");
        assert!(page.contains(&offered), "{label}: {page}");
    }
    for (form, which) in [
        ("schema-routes-form", "routes"),
        ("schema-vocabulary-form", "vocabulary"),
    ] {
        let sent = (fixed_at.clone(), add(first, 2, which).unwrap());
        assert_eq!(drawn(&page, form), sent);
        let above = &page[..page.find(form).unwrap()];
        assert!(above.contains(NEW_AGENT_SAID), "{form}: {page}");
    }

    let (status, headers, body) = plain(&r, "POST", &fixed_at, add(first, 2, "routes"), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v3 = led_to(&headers);
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        column(&r, "schema-table:1", &v3)
    );
    let saved = s.schema_version(&v3).await.unwrap().unwrap();
    assert_eq!((saved.version, saved.source), (3, VersionSource::Form));
    assert_eq!(saved.based_on.as_deref(), Some(first));
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    let template = schema_file::parse(schema_file::TEMPLATE_1_V2.as_bytes()).unwrap();
    assert_eq!(file.tables, template.tables);

    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &v3), None, &bea).await;
    assert!(
        page.contains(&disabled(
            "Add routes",
            "schema-routes-why",
            Fixed::Routes.held()
        )),
        "{page}"
    );
    let (status, _, page) = plain(&r, "POST", &fixed_at, add(&v3, 3, "routes"), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains(REFUSED_HERE), "{page}");

    let (status, headers, body) =
        plain(&r, "POST", &fixed_at, add(&v3, 3, "vocabulary"), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v4 = led_to(&headers);
    let saved = s.schema_version(&v4).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.tables.len(), 10);
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &v4), None, &bea).await;
    for (label, id, which) in [
        ("Add routes", "schema-routes-why", Fixed::Routes),
        (
            "Add the vocabulary tables",
            "schema-vocabulary-why",
            Fixed::Vocabulary,
        ),
    ] {
        assert!(
            page.contains(&disabled(label, id, which.held())),
            "{label}: {page}"
        );
    }
    // `queries` is a template's to declare, and the Add writes it to none.
    for shape in schema_file::fixed::FIXED {
        let added = shape.name != schema_file::fixed::QUERIES;
        assert_eq!(file.table(shape.name).is_some(), added, "{}", shape.name);
    }
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &v4), None, &bea).await;
    let held = Fixed::Vocabulary.held();
    let off = disabled("Add the vocabulary tables", "schema-vocabulary-why", held);
    assert!(page.contains(&off), "{page}");
    let (status, _, page) = plain(&r, "POST", &fixed_at, add(&v4, 4, "vocabulary"), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains(held), "{page}");

    let (status, _, body) = plain(&r, "POST", &fixed_at, add(first, 4, "routes"), &r.cay).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    );
    let (status, _, _) = plain(&r, "POST", &fixed_at, add(first, 4, "everything"), &bea).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // Over a newest that moved since the page was read.
    let (status, _, page) = plain(&r, "POST", &fixed_at, add(first, 3, "routes"), &bea).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert_eq!(
        records(&s).await,
        vec![
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
            record(SAVE, None, None),
            record(SAVE, Some("ok"), None),
            record(SAVE, None, Some(NOT_GRANTED)),
            record(SAVE, None, None),
            record(SAVE, Some("failed"), None),
        ]
    );
}

/// **A version that does not read under today's rules offers no act that
/// would read it** (Spec 6.5, act c): both Adds and New template stand
/// disabled with the reason, and a New template of it is refused.
///
/// Perturbation (measured 2026-12-30): offer New template on such a
/// version, and the disabled one is not found.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_version_that_does_not_read_offers_no_add_and_no_template() {
    let Some(r) = rigged().await else {
        return;
    };
    let old = "sv-00000000000000aa";
    sqlx::query(
        "INSERT INTO schema_version (version_id, schema_id, version, text, sha256, bytes, source) \
         SELECT $1, $2, 3, t, encode(sha256(convert_to(t, 'UTF8')), 'hex'), octet_length(t), \
         'template' FROM (SELECT 'no schema'::text AS t) x",
    )
    .bind(old)
    .bind(TEMPLATE_1_SCHEMA)
    .execute(&r.o.rig.store().pool)
    .await
    .unwrap();
    let bea = r.o.bea_session.clone();
    let (status, _, page) = plain(&r, "GET", &column(&r, "schema", old), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(UNREADABLE), "{page}");
    let reason = schema_file::parse_saved(b"no schema").unwrap_err();
    let why = format!(
        "{NO_BASE_SAID}{reason}. Its text can be corrected in the whole file and saved as the next version."
    );
    for (label, id) in [
        ("Add routes", "schema-routes-why"),
        ("Add the vocabulary tables", "schema-vocabulary-why"),
        ("Make the template", "schema-new-why"),
    ] {
        assert!(page.contains(&disabled(label, id, &why)), "{label}: {page}");
    }
    let form = format!("name=Mine&from={old}");
    let (status, _, page) = plain(&r, "POST", &at(&r, NEW_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
}

/// What is said of a version that is no base, before the reader's reason.
const NO_BASE_SAID: &str = "This version was saved under an older rule and does not read under today's, so it cannot be staged or be the base of a new version: ";

/// **A version that does not read under today's rules is no base** (Spec
/// 6.4, 6.5 act c): the column draws every act that would start from it
/// disabled with the reader's reason and no link to a new table, and each
/// post of them is refused 409 with that reason, no record written and no
/// version saved. A person with no grant learns nothing of it. Its whole file
/// is still saved, corrected, and a version that reads keeps its forms.
///
/// Perturbations: drop `not_a_base`'s check in `save_table`, `save_query` or
/// `save_fixed`, or in `new_asked` or `stage_asked`, and that post is not 409;
/// in `SchemaColumn::no_save`, answer none always, and the enabled Save is
/// found on a table's form; answer `no_base` always, and the whole file has
/// none; link New table there too, and the link is found.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_version_that_does_not_read_is_no_base_of_any_post() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let text = schema_file::TEMPLATE_1_V2.replace("name = \"routes\"", "name = \"span\"");
    assert!(schema_file::parse_saved(text.as_bytes()).is_err());
    let old = crate::prepare_schema_tests::stored(&s, &text).await;
    let said = format!("{NO_BASE_SAID}BadValue at table.1.name: is a name");
    let no_form = |page: &str| {
        for label in [
            "Save as the next version",
            "Add routes",
            "Add the vocabulary tables",
            "Make the template",
            "Stage ",
        ] {
            let enabled = format!("class=\"verb\">{label}");
            assert!(!page.contains(&enabled), "{label}: {page}");
        }
    };

    let (status, _, page) = plain(&r, "GET", &column(&r, "schema", &old), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    no_form(&page);
    for id in [
        "schema-table-new-why",
        "schema-routes-why",
        "schema-vocabulary-why",
        "schema-stage-why",
        "schema-new-why",
    ] {
        let why = format!("id=\"{id}\">{said}");
        assert!(page.contains(&why), "{id}: {page}");
    }
    assert!(!page.contains("open=schema-table%3Anew"), "{page}");
    let open = column(&r, "schema-table:new", &old);
    let (status, _, page) = plain(&r, "GET", &open, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    no_form(&page);
    let why = format!("id=\"schema-save-why\">{said}");
    assert!(page.contains(&why), "{page}");

    let posts = [
        (TABLE_PATH, table_form(&old, 3, "added")),
        (
            TABLE_PATH,
            format!(
                "version={old}&read=3&table=new&name=more&about=&key=0&c0_name=id&c0_type=integer&c0_required=on&c0_about="
            ),
        ),
        (QUERY_PATH, query_form(&old, 3, "by_label", "SELECT 1")),
        (FIXED_PATH, format!("version={old}&read=3&which=routes")),
        (FIXED_PATH, format!("version={old}&read=3&which=vocabulary")),
        (NEW_PATH, format!("name=Mine&from={old}")),
        (STAGE_PATH, format!("version={old}&read=")),
    ];
    // Every post is made before any is judged, so a failure names each.
    let mut wrong = Vec::new();
    for (path, form) in posts {
        let before = (audited(&s).await, versions(&s).await);
        let (status, _, page) = plain(&r, "POST", &at(&r, path), Some(form), &bea).await;
        let after = (audited(&s).await, versions(&s).await);
        if status != StatusCode::CONFLICT || !page.contains(&said) || after != before {
            wrong.push(format!("{path}: {status}, {before:?} then {after:?}"));
            continue;
        }
        no_form(&page);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    let form = Some(format!("version={old}&read=3&which=routes"));
    let (status, _, page) = plain(&r, "POST", &at(&r, FIXED_PATH), form, &r.dee).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{page}");
    assert!(!page.contains("does not read"), "{page}");

    // The whole file corrects it, and a version that reads keeps its forms.
    let save = "class=\"verb\">Save as the next version";
    for (open, version) in [("schema-file", &old), ("schema-table:new", &r.v1)] {
        let (_, _, page) = plain(&r, "GET", &column(&r, open, version), None, &bea).await;
        assert!(page.contains(save), "{open}: {page}");
    }
    let mended = format!("{}# mended\n", schema_file::TEMPLATE_1_V2);
    let form = format!("version={old}&read=3&text={}", encoded(&mended));
    let (status, _, page) = plain(&r, "POST", &at(&r, FILE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
}

/// **A new template is made from the version loaded** (Spec 6.5, act c): its
/// version 1 the bytes of that version and not of the newest, and the column
/// opens on it; a name taken is refused 409 with the name kept; an observer
/// is refused 403 with one record.
///
/// Perturbations (measured 2026-12-30): keep no name on a refusal, and the
/// field is empty; take the newest version's bytes, and the template made
/// from an older one holds others; say no newest number in the library, and
/// its pills are empty.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_new_template_is_made_from_the_column() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let new_at = at(&r, NEW_PATH);
    let form = |name: &str| Some(format!("name={name}&from={TEMPLATE_1_VERSION}"));
    let before = records_of(&s, &[NEW]).await.len();
    let (_, _, page) = plain(
        &r,
        "GET",
        &column(&r, "schema", TEMPLATE_1_VERSION),
        None,
        &bea,
    )
    .await;
    let sent = (new_at.clone(), format!("from={TEMPLATE_1_VERSION}"));
    assert_eq!(drawn(&page, "schema-new-form"), sent);
    let (status, headers, body) = plain(&r, "POST", &new_at, form("Nodes"), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let made = led_to(&headers);
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        column(&r, "schema", &made)
    );
    let version = s.schema_version(&made).await.unwrap().unwrap();
    assert_eq!(
        (version.version, version.text.as_str()),
        (1, schema_file::TEMPLATE_1)
    );
    assert_eq!(version.based_on.as_deref(), Some(TEMPLATE_1_VERSION));
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &made), None, &bea).await;
    assert!(page.contains("Loaded: Nodes v1 "), "{page}");
    // The library names each template with its newest number.
    for (name, newest) in [("Nodes", "v1"), ("Template 1", "v2")] {
        assert!(
            page.contains(&format!(
                "<span>{name}</span> <span class=\"pill\">{newest}</span>"
            )),
            "{name}: {page}"
        );
    }

    let (status, _, page) = plain(&r, "POST", &new_at, form("nodes"), &bea).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains("name=\"name\" value=\"nodes\""),
        "kept: {page}"
    );
    assert!(
        page.contains("id=\"schema-new-form\" data-keep data-unsaved"),
        "{page}"
    );
    let (status, _, page) = plain(&r, "POST", &new_at, form("%0A"), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    let (status, _, _) = plain(&r, "POST", &new_at, form("Mine"), &r.cay).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        records_of(&s, &[NEW]).await[before..],
        vec![
            record(NEW, None, None),
            record(NEW, Some("ok"), None),
            record(NEW, None, None),
            record(NEW, Some("failed"), None),
            record(NEW, None, Some(NOT_GRANTED)),
        ]
    );
}

/// **Stage this version, from the column** (Spec 6.5 act c, 6.4): the
/// stage form names the version loaded and the staging the page read;
/// staged, 303 to the column on it, which says it staged and draws Stage
/// disabled for it; the version staged already, and a staging that moved,
/// are each 409 drawn on the page; a grant lacking `seed` is 403 with one
/// record; **once a version is laid, a staging of another is refused**
/// 409, and the column draws Stage disabled with "this agent's schema is
/// laid".
///
/// **A refused staging's page names the column's own address**
/// (`data-page`), since it is drawn at the post's, which answers no `GET`:
/// a turn drawn in place reads the page from there.
///
/// Perturbations (each measured 2026-12-24): in
/// `schema_edit::stage_asked`, send the store no `read`, and the staging
/// over the version read is refused as moved; in `cycle_schema::column`,
/// offer Stage whatever is laid, and the laid agent's Stage is drawn
/// enabled. Measured 2026-12-25: in `cycle::page_said`, name the address
/// only where a form is unsaved, and the refused staging's page names
/// none.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_version_is_staged_from_the_column() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let karl: AgentId = r.o.karl.parse().unwrap();
    let stage_at = at(&r, STAGE_PATH);
    let form = |version: &str, read: &str| format!("version={version}&read={read}");
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &r.v1), None, &bea).await;
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Stage Fixture v1</button>"),
        "{page}"
    );
    assert!(
        page.contains("<input type=\"hidden\" name=\"read\" value=\"\">"),
        "{page}"
    );

    // An observer: 403, one record.
    let (status, _, body) = plain(&r, "POST", &stage_at, Some(form(&r.v1, "")), &r.cay).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    );
    assert_eq!(
        records(&s).await,
        vec![record(STAGE, None, Some(NOT_GRANTED))]
    );

    let (status, headers, body) = plain(&r, "POST", &stage_at, Some(form(&r.v1, "")), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers[header::LOCATION].to_str().unwrap(),
        column(&r, "schema", &r.v1)
    );
    let staged = s.staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(staged.version.version_id, r.v1);
    let (_, _, page) = plain(
        &r,
        "GET",
        &format!("/agents/{}/cycle?open=schema", r.o.karl),
        None,
        &bea,
    )
    .await;
    assert!(
        page.contains("<h2 id=\"open-title\">Fixture v1</h2>"),
        "the staged version is the one loaded: {page}"
    );
    assert!(
        page.contains(&format!("Staged for this agent: Fixture v1 ({}).", r.v1)),
        "{page}"
    );
    assert!(
        page.contains(&disabled(
            "Stage Fixture v1",
            "schema-stage-why",
            STAGED_ALREADY
        )),
        "{page}"
    );

    // Staged already, and a staging that moved: 409 on the page.
    let (status, _, page) = plain(&r, "POST", &stage_at, Some(form(&r.v1, &r.v1)), &bea).await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains("That version is the one staged already."),
        "{page}"
    );
    assert!(page.contains(REFUSED_HERE), "{page}");
    // Drawn at the post's address, the page names the column's own, so a
    // turn drawn in place reads it there and never asks the post's.
    assert!(
        page.contains(&format!("data-page=\"{}\"", column(&r, "schema", &r.v1))),
        "a refused staging names the page's address: {page}"
    );
    let (status, _, page) = plain(
        &r,
        "POST",
        &stage_at,
        Some(form(TEMPLATE_1_V2_VERSION, "")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains(
            "The staged version moved since the page was read: Fixture v1 is staged now."
        ),
        "{page}"
    );
    assert!(
        page.contains("<input type=\"hidden\" name=\"read\" value=\"\">"),
        "the staging it read is kept: {page}"
    );
    assert_eq!(
        s.staged_schema(&karl)
            .await
            .unwrap()
            .unwrap()
            .version
            .version_id,
        r.v1
    );

    // Over the version the page read, the staging lands, there and back.
    for (version, read) in [
        (TEMPLATE_1_V2_VERSION, r.v1.as_str()),
        (r.v1.as_str(), TEMPLATE_1_V2_VERSION),
    ] {
        let posted = Some(form(version, read));
        let (status, _, body) = plain(&r, "POST", &stage_at, posted, &bea).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        let staged = s.staged_schema(&karl).await.unwrap().unwrap();
        assert_eq!(staged.version.version_id, version);
    }
    let asked = records(&s).await;
    let outcomes: Vec<_> = asked[1..].iter().map(|r| r.1.as_deref()).collect();
    assert_eq!(
        outcomes,
        [
            None,
            Some("ok"),
            None,
            Some("failed"),
            None,
            Some("failed"),
            None,
            Some("ok"),
            None,
            Some("ok"),
        ]
    );

    // Once laid, a staging of another version is refused.
    laid(&r.o, &r.v1).await;
    let (status, _, page) = plain(
        &r,
        "POST",
        &stage_at,
        Some(form(TEMPLATE_1_V2_VERSION, &r.v1)),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains(
            "is laid on the agent, so no other version is staged: a changed schema is a new agent."
        ),
        "{page}"
    );
    let other = column(&r, "schema", TEMPLATE_1_V2_VERSION);
    let (_, _, page) = plain(&r, "GET", &other, None, &bea).await;
    assert!(
        page.contains(&disabled("Stage Template 1 v2", "schema-stage-why", LAID)),
        "{page}"
    );
    assert!(
        page.contains(&format!(
            "Laid on this agent: version 1 ({}), digest ",
            r.v1
        )),
        "{page}"
    );
    assert_eq!(
        s.staged_schema(&karl)
            .await
            .unwrap()
            .unwrap()
            .version
            .version_id,
        r.v1
    );
    assert!(
        s.schema_versions(TEMPLATE_1_SCHEMA).await.unwrap().len() >= 2,
        "template 1 stands"
    );
}

/// The next frame admin-con receives, past any acknowledgement.
async fn next(c: &mut Connector) -> ToClient {
    loop {
        match c.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// No frame but acknowledgements reaches admin-con within its bound.
async fn nothing_asked(c: &mut Connector) {
    while let Some(frame) = c.recv().await {
        assert!(
            matches!(frame, ToClient::Ack { .. }),
            "a frame left the server: {frame:?}"
        );
    }
}

/// The lay's form.
fn lay_form(staged: &str, digest: &str) -> String {
    format!("staged={staged}&digest={digest}")
}

/// **An answer outlives the page it could not be drawn on** (Spec 6.5, act
/// c): with a read of the page failing, a refused save of a table, a query
/// and the whole file each answer 422 with the refusal and the text as
/// typed on a page of its own, and a lay admin confirmed answers 200 with
/// its heading and admin's object, each with a link back to the column.
///
/// Perturbation (measured 2026-12-25): in `cycle_schema::redrawn`, answer
/// the failed draw itself, and the first refused save is 500.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[cfg(feature = "schema")]
#[tokio::test]
async fn an_answer_outlives_the_page_it_could_not_be_drawn_on() {
    let Some(mut r) = rigged_to_lay().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let karl: AgentId = r.o.karl.parse().unwrap();
    stage(&s, &r.o.bea, &karl, &r.v1, None).await;
    // The page reads the tables' latest install, and no write here does.
    sqlx::query("ALTER TABLE state_install_answer RENAME TO state_install_answer_away")
        .execute(&s.pool)
        .await
        .unwrap();
    let overview = format!("/agents/{}/cycle?open=schema", r.o.karl);
    let (status, _, _) = plain(&r, "GET", &overview, None, &bea).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "the page fails");

    let bad_sql = "SELECT id FROM nowhere";
    let bad_file = format!("{}\n[[table]]\nname = \"keyless\"\n", fixture());
    for (path, form, open, typed) in [
        (
            TABLE_PATH,
            table_form(&r.v1, 1, "label"),
            "schema-table:0",
            "column 0: id, integer, required, key\ncolumn 1: label, text, required\n\
             column 2: tags, json\ncolumn 3: label, integer\n",
        ),
        (
            QUERY_PATH,
            query_form(&r.v1, 1, "by_label", bad_sql),
            "schema-query:by_label",
            bad_sql,
        ),
        (
            FILE_PATH,
            file_form(&r.v1, 1, &bad_file),
            "schema-file",
            bad_file.as_str(),
        ),
    ] {
        let (status, headers, page) = plain(&r, "POST", &at(&r, path), Some(form), &bea).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {page}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{path}");
        assert!(page.contains(REFUSED_HERE), "{path}: {page}");
        assert!(page.contains("Refused"), "{path}: {page}");
        assert!(page.contains("its read answered 500"), "{path}: {page}");
        assert!(page.contains(typed), "{path}, as typed: {page}");
        assert!(
            page.contains(&format!("<a href=\"{}\">", column(&r, open, &r.v1))),
            "{path}: {page}"
        );
    }

    let digest = sha256_hex(fixture().as_bytes());
    let (app, session) = (r.o.rig.app.clone(), bea.clone());
    let (posting, posted) = (at(&r, LAY_PATH), lay_form(&r.v1, &digest));
    let asked =
        tokio::spawn(async move { send_as(&app, "POST", &posting, Some(posted), &session).await });
    let ToClient::LaySchema { id, .. } = next(&mut r.o.admin_con).await else {
        panic!("expected the lay");
    };
    r.o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(VerbOutcome {
                verb: "lay-schema".into(),
                agent: "karl".into(),
                exit_code: Some(0),
                answer: Some(json!({
                    "kind": "schema_laid",
                    "sha256": digest,
                    "bytes": fixture().len(),
                    "version": 1,
                    "origin": r.v1,
                    "again": false,
                })),
                raw_stdout: None,
                stderr: None,
                took: None,
            }),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("The schema laid: admin-con, admin's answer"),
        "{page}"
    );
    assert!(page.contains("\"kind\": \"schema_laid\""), "{page}");
    assert!(page.contains("its read answered 500"), "{page}");
    assert!(page.contains(&format!("<a href=\"{overview}\">")), "{page}");
    assert!(!page.contains("As typed, not saved"), "{page}");
    assert!(s.schema_laid(&karl).await.unwrap().is_some());
}

/// **The schema is laid from the column, and never over a laid one** (Spec
/// 6.5 act c, 6.4, 7.9): with nothing staged Lay is disabled with its
/// reason; with a version staged the form carries its identity and its
/// file's digest and says what it sends; a form not of the page's read is
/// 409 under "Refused here", nothing asked; the lay sends the staged file
/// as the person's ask, and the page draws admin's object verbatim in
/// `pre.raw` with its sentence, under a heading that says the schema laid;
/// then Lay is drawn disabled with "this agent's schema is laid", **a save
/// still saves, for a new agent**, and **a lay of another version is
/// refused before anything is sent** (422, under "Refused here"). A person
/// whose grants lack `lay-schema` is refused 403 on the page with one
/// record, nothing asked.
///
/// Perturbations (each measured 2026-12-24): in
/// `prepare_move::lay_prepared`, drop the check of another version laid,
/// and the lay of the other version is sent; in `cycle_schema::column`, do
/// not read the lay laid, and Lay is offered on the laid agent; in
/// `cycle_schema::lay`, draw no object, and the answer holds no `pre.raw`;
/// in `prepare_move::lay_asked`, skip the grant of `lay-schema`, and the
/// person without it is answered by the store's lay (422), not 403.
/// Measured 2026-12-25: in `cycle::page_said`, name the page's address
/// only where a form is unsaved, and the refused lay's page names none. A
/// refused lay's page and a lay's answer each name the column's own
/// address (`data-page`).
/// Measured 2026-12-31: in `cycle_schema::column`, leave the link out, and
/// "unload it first" leads nowhere; draw it for every reason or none.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[cfg(feature = "schema")]
#[tokio::test]
async fn the_schema_is_laid_from_the_column_and_never_over_a_laid_one() {
    let Some(mut r) = rigged_to_lay().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let karl: AgentId = r.o.karl.parse().unwrap();
    let lay_at = at(&r, LAY_PATH);
    let overview = format!("/agents/{}/cycle?open=schema", r.o.karl);
    let (_, _, page) = plain(&r, "GET", &overview, None, &bea).await;
    assert!(
        page.contains(&disabled(
            "Lay the schema",
            "schema-lay-why",
            why::NONE_STAGED
        )),
        "{page}"
    );

    stage(&s, &r.o.bea, &karl, &r.v1, None).await;
    let text = fixture();
    let digest = sha256_hex(text.as_bytes());
    let (_, _, page) = plain(&r, "GET", &overview, None, &bea).await;
    assert!(
        page.contains(&format!(
            "<form method=\"post\" action=\"{lay_at}\" id=\"schema-lay-form\">"
        )),
        "{page}"
    );
    assert!(
        page.contains(&format!("name=\"staged\" value=\"{}\"", r.v1))
            && page.contains(&format!("name=\"digest\" value=\"{digest}\"")),
        "{page}"
    );
    assert!(
        page.contains(&format!("Lay the schema sends Fixture v1 ({}), ", r.v1)),
        "{page}"
    );
    assert!(
        page.contains("<button type=\"submit\" class=\"verb\">Lay the schema</button>"),
        "{page}"
    );

    // A loaded agent's reason leads to the page that can unload it.
    let stands = "UPDATE agent SET load_state = $2 WHERE agent_id = $1";
    let there = format!(r#"</span> <a href="/agents/{karl}">{UNLOAD_THERE}</a></form>"#);
    for (state, leads) in [("idle", true), ("unloaded", false)] {
        let set = sqlx::query(stands).bind(karl.as_str()).bind(state);
        set.execute(&s.pool).await.unwrap();
        let (_, _, page) = plain(&r, "GET", &overview, None, &bea).await;
        assert_eq!(page.contains(LOADED), leads, "{state}: {page}");
        assert_eq!(page.contains(&there), leads, "{state}: {page}");
    }

    // Not the page's read: 409, said under Refused here, nothing asked.
    let (status, _, page) = plain(
        &r,
        "POST",
        &lay_at,
        Some(lay_form(&r.v1, &"b".repeat(64))),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains(LAY_STALE), "{page}");
    assert!(page.contains(REFUSED_HERE), "{page}");
    assert!(!page.contains("<pre class=\"raw\">"), "{page}");
    assert!(
        page.contains(&format!("data-page=\"{}\"", column(&r, "schema", &r.v1))),
        "a refused lay names the page's address: {page}"
    );
    nothing_asked(&mut r.o.admin_con).await;

    // The lay: the staged file, the person's ask, admin's answer drawn.
    let (app, session, posted) = (r.o.rig.app.clone(), bea.clone(), lay_form(&r.v1, &digest));
    let posting = lay_at.clone();
    let asked =
        tokio::spawn(async move { send_as(&app, "POST", &posting, Some(posted), &session).await });
    let id = match next(&mut r.o.admin_con).await {
        ToClient::LaySchema {
            id,
            sha256,
            version,
            origin,
            bytes,
            ..
        } => {
            assert_eq!(bytes.decode().unwrap(), text.as_bytes());
            assert_eq!((sha256.as_str(), version), (digest.as_str(), 1));
            assert_eq!(origin, r.v1);
            id
        }
        other => panic!("expected the lay, got {other:?}"),
    };
    r.o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(VerbOutcome {
                verb: "lay-schema".into(),
                agent: "karl".into(),
                exit_code: Some(0),
                answer: Some(json!({
                    "kind": "schema_laid",
                    "sha256": digest,
                    "bytes": text.len(),
                    "version": 1,
                    "origin": r.v1,
                    "again": false,
                })),
                raw_stdout: None,
                stderr: None,
                took: None,
            }),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("The schema laid: admin-con, admin's answer"),
        "{page}"
    );
    assert!(
        page.contains("<p class=\"found\" role=\"status\">Laid: Fixture v1.</p>"),
        "{page}"
    );
    assert!(
        page.contains(&format!("data-page=\"{}\"", column(&r, "schema", &r.v1))),
        "a lay's answer names the page's address: {page}"
    );
    let raw_at = page.find("<pre class=\"raw\">").expect("admin's object");
    let raw = &page[raw_at..raw_at + page[raw_at..].find("</pre>").unwrap()];
    assert!(raw.contains("\"kind\": \"schema_laid\""), "{raw}");
    assert!(raw.contains(&format!("\"sha256\": \"{digest}\"")), "{raw}");
    let kept = s.schema_laid(&karl).await.unwrap().expect("a version laid");
    assert_eq!(kept.version_id, r.v1);

    // Laid: Lay is disabled with its reason, and a save still saves.
    let (_, _, page) = plain(&r, "GET", &overview, None, &bea).await;
    assert!(
        page.contains(&disabled("Lay the schema", "schema-lay-why", LAID)),
        "{page}"
    );
    assert!(!page.contains(UNLOAD_THERE), "no other reason leads there");
    let (status, headers, body) = plain(
        &r,
        "POST",
        &at(&r, TABLE_PATH),
        Some(table_form(&r.v1, 1, "weight")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "a save still saves: {body}");
    let v2 = led_to(&headers);
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &v2), None, &bea).await;
    assert!(
        page.contains(&disabled("Stage Fixture v2", "schema-stage-why", LAID)),
        "{page}"
    );
    assert!(
        page.contains(&disabled("Lay the schema", "schema-lay-why", LAID)),
        "{page}"
    );

    // **Never over a laid one**: the other version staged as a staging made
    // while the lay was in flight leaves it, its lay refused before any
    // frame.
    sqlx::query(
        "INSERT INTO agent_schema_staged (agent_id, version_id, person_id, first_record) \
         VALUES ($1, $2, $3, $4)",
    )
    .bind(&r.o.karl)
    .bind(&v2)
    .bind(&r.o.bea)
    .bind(s.mint_key("au").await.unwrap())
    .execute(&s.pool)
    .await
    .unwrap();
    let saved = s.schema_version(&v2).await.unwrap().unwrap();
    let (status, _, page) = plain(
        &r,
        "POST",
        &lay_at,
        Some(lay_form(&v2, &sha256_hex(saved.text.as_bytes()))),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains(why::LAID_OTHER), "{page}");
    assert!(page.contains(REFUSED_HERE), "{page}");
    nothing_asked(&mut r.o.admin_con).await;
    assert_eq!(
        s.schema_laid(&karl).await.unwrap().unwrap().version_id,
        r.v1,
        "the schema laid stands"
    );

    // The grant of `lay-schema`: 403 on the page, one record, nothing asked.
    sqlx::query(
        "UPDATE role SET verbs = array_remove(verbs, 'lay-schema'), \
         version = version + 1 WHERE name = 'operator'",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let before = audited(&s).await;
    let (status, _, page) = plain(&r, "POST", &lay_at, Some(lay_form(&r.v1, &digest)), &bea).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(page.contains(why::LAY_NOT_GRANTED), "{page}");
    assert!(
        page.contains(&disabled("Lay the schema", "schema-lay-why", NOT_IN_ROLES)),
        "{page}"
    );
    assert_eq!(audited(&s).await, before + 1, "one refusal record");
    nothing_asked(&mut r.o.admin_con).await;
}

/// **The page of rows reads what the column saves and stages** (Spec 6.4,
/// 6.5 act c): a version saved from the column shows on that page by its
/// `version`, with what it is based on, and a staging made in the column is
/// the one the page's pill names; the page links back to the column on the
/// version it shows.
///
/// Perturbation (measured 2026-12-30): in `prepare_schema::answered`, link
/// the column with no version, and the link is not found.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn the_page_of_rows_reads_what_the_column_saves_and_stages() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let rows = format!("/agents/{}/prepare/schema", r.o.karl);
    let form = table_form(&r.v1, 1, "weight");
    let (status, headers, body) = plain(&r, "POST", &at(&r, TABLE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    let (status, _, page) = plain(&r, "GET", &format!("{rows}?version={v2}"), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("<h2>Fixture v2</h2>"), "{page}");
    assert!(page.contains("based on v1"), "{page}");
    assert!(
        page.contains(&format!("href=\"{}\"", column(&r, "schema", &v2))),
        "{page}"
    );
    let form = Some(format!("version={v2}&read="));
    let (status, _, body) = plain(&r, "POST", &at(&r, STAGE_PATH), form, &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (_, _, page) = plain(&r, "GET", &rows, None, &bea).await;
    assert!(
        page.contains(
            "<span class=\"pill\" id=\"staged-pill\">Staged: Fixture v2, based on v1</span>"
        ),
        "{page}"
    );
    assert_eq!(s.schema_version(&v2).await.unwrap().unwrap().version, 2);
}

/// **A key of two columns is marked on the table's form**: the key and a
/// second key column, saved as the list of the two in that order and drawn
/// back with both marks; both marks on one column are refused by the parse's
/// words, the form kept.
///
/// Perturbation (measured 2026-12-30): in `schema_edit::table_of`, read the
/// form's key alone, and the saved table is keyed by one column. In the form's
/// template, leave a cell without its name.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_table_save_of_a_two_column_key_lands() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let form = |read: i64, key2: &str| {
        format!(
            "version={TEMPLATE_1_V2_VERSION}&read={read}&table=new&name=pairs&about=&key=1&key2={key2}\
             &c0_name=verb&c0_type=text&c0_required=on&c0_about=\
             &c1_name=kind&c1_type=text&c1_required=on&c1_about=\
             &c2_name=note&c2_type=text&c2_about="
        )
    };
    let posted = Some(form(2, "0"));
    let (status, headers, body) = plain(&r, "POST", &at(&r, TABLE_PATH), posted, &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let saved = s.schema_version(&led_to(&headers)).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(
        file.table("pairs").unwrap().key,
        schema_file::TableKey::Two(["kind".to_owned(), "verb".to_owned()])
    );
    assert!(
        saved.text.contains("key = [\"kind\", \"verb\"]"),
        "{}",
        saved.text
    );
    let location = headers[header::LOCATION].to_str().unwrap().to_owned();
    let (_, _, page) = plain(&r, "GET", &location, None, &bea).await;
    assert!(
        page.contains("name=\"key\" value=\"1\" checked")
            && page.contains("name=\"key2\" value=\"0\" checked")
            && !page.contains("name=\"key2\" value=\"\" checked"),
        "{page}"
    );
    // Beside its control each cell says its own name where the headings are
    // not drawn: the saved columns' and the one to add.
    let columns = page
        .split("<table class=\"schema-columns\">")
        .nth(1)
        .unwrap();
    let columns = columns.split("</table>").next().unwrap();
    for said in ["Name", "Type", "Required", "Key", "Second key", "About"] {
        let cells = columns.matches(&format!("data-said=\"{said}\"")).count();
        assert_eq!(cells, 4, "{said}: {columns}");
    }

    let posted = Some(form(3, "1"));
    let (status, _, page) = plain(&r, "POST", &at(&r, TABLE_PATH), posted, &bea).await;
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

/// **A version saved before today's rules opens in the column, and a save
/// from it meets them**: a stored version declaring a table named `turn`,
/// which the grammar took until the store reserved the name, draws its
/// table's form; a save from it is refused with today's sentence and no
/// record, since what the new rule refuses is left out of any new write. So
/// both Adds and New template are drawn disabled with that reason, and a New
/// template of it is refused.
///
/// Perturbations (measured 2026-12-30): in `cycle_schema::column`, read a
/// stored version by today's rules, and the column draws no table form; offer
/// the three wherever the version reads as saved, and they are not disabled.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_save_from_a_version_saved_before_todays_rules_meets_them() {
    let Some(r) = rigged().await else {
        return;
    };
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let kept = crate::prepare_schema_tests::saved_before_the_rules(&s).await;
    let opened = column(&r, "schema-table:1", &kept);
    let (status, _, page) = plain(&r, "GET", &opened, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("name=\"name\" class=\"mono\" value=\"turn\""),
        "{page}"
    );
    let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &kept), None, &bea).await;
    for (label, id) in [
        ("Add routes", "schema-routes-why"),
        ("Add the vocabulary tables", "schema-vocabulary-why"),
        ("Make the template", "schema-new-why"),
    ] {
        let held = disabled(label, id, REFUSED_NOW);
        assert!(page.contains(&held), "{label}: {page}");
    }
    let form = format!("name=Mine&from={kept}");
    let (status, _, page) = plain(&r, "POST", &at(&r, NEW_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    let form = format!(
        "version={kept}&read=3&table=1&name=turn&about=&key=0\
         &c0_name=position&c0_type=integer&c0_required=on&c0_about="
    );
    let (status, _, page) = plain(&r, "POST", &at(&r, TABLE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("Refused: BadValue at table.1.name: is a name"),
        "{page}"
    );
    assert!(records(&s).await.is_empty(), "no record");
}

/// The fixture with a table searched by an index and the agent's own rule
/// fixture beside it: table 3 is `docs`, table 4 the rule's `seen`.
fn searched_and_ruled() -> String {
    format!(
        "{}\n{}\n{}",
        fixture(),
        weaver_link::examples::SEARCH,
        weaver_link::examples::RULE
    )
}

/// **A form's save keeps the file's search index and its rules** (Spec
/// 6.4, 6.5): the column says both; a save of the searched table through
/// its form, of the rule's table, and of a query each lands with the index
/// and the rule as saved; a save that removes a searched column is refused
/// naming the index's entry, nothing saved.
///
/// Perturbations: in `schema_edit::with_table`, leave the index where it
/// was, and the saved table carries none; in `schema_file::write::write`,
/// leave the rules or the index out, and each save drops it.
///
/// conforms: web-the-schema-is-edited-in-place-as-its-next-version
#[tokio::test]
async fn a_forms_save_keeps_the_search_index_and_the_rules() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let r = rigged_as(o, &searched_and_ruled()).await;
    let s = r.o.rig.store().clone();
    let bea = r.o.bea_session.clone();
    let before = schema_file::parse(searched_and_ruled().as_bytes()).unwrap();
    assert_eq!(before.tables[3].name, "docs");
    let kept = |file: &schema_file::SchemaFile| {
        assert_eq!(file.rules, before.rules);
        assert_eq!(file.table("docs").unwrap().search, before.tables[3].search);
    };

    let (status, _, page) = plain(&r, "GET", &column(&r, "schema", &r.v1), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for said in [
        "searched by docs_search over title, body",
        "each turn.started whose loop is \"chat\" fills seen: request from request",
    ] {
        assert!(page.contains(said), "{said}: {page}");
    }
    let opened = column(&r, "schema-table:3", &r.v1);
    let (_, _, page) = plain(&r, "GET", &opened, None, &bea).await;
    assert!(page.contains("id=\"schema-table-search\""), "{page}");

    // The searched table, by its form, with one more column.
    let docs = |version: &str, read: i64, columns: &str| {
        format!(
            "version={version}&read={read}&table=3&name=docs&about=&key=0&key2=\
             &c0_name=id&c0_type=integer&c0_required=on&c0_about={columns}"
        )
    };
    let form = docs(
        &r.v1,
        1,
        "&c1_name=title&c1_type=text&c1_required=on&c1_about=\
         &c2_name=body&c2_type=text&c2_required=on&c2_about=\
         &c3_name=page&c3_type=integer&c3_about=&add=3",
    );
    let (status, headers, body) = plain(&r, "POST", &at(&r, TABLE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v2 = led_to(&headers);
    let read = |id: String| {
        let s = s.clone();
        async move {
            let saved = s.schema_version(&id).await.unwrap().unwrap();
            schema_file::parse(saved.text.as_bytes()).unwrap()
        }
    };
    let file = read(v2.clone()).await;
    assert_eq!(file.tables[3].columns.len(), 4);
    kept(&file);

    // A searched column removed: refused at the index's entry.
    let form = docs(
        &v2,
        2,
        "&c1_name=title&c1_type=text&c1_required=on&c1_about=",
    );
    let count = versions(&s).await;
    let (status, _, page) = plain(&r, "POST", &at(&r, TABLE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("table.3.search.columns.1"), "{page}");
    assert_eq!(versions(&s).await, count);

    // Another table, then a query.
    let (status, headers, body) = plain(
        &r,
        "POST",
        &at(&r, TABLE_PATH),
        Some(table_form(&v2, 2, "weight")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v3 = led_to(&headers);
    kept(&read(v3.clone()).await);
    let sql = "SELECT d.title FROM docs_search JOIN docs d ON d.id = docs_search.rowid WHERE docs_search MATCH :q";
    let (status, headers, body) = plain(
        &r,
        "POST",
        &at(&r, QUERY_PATH),
        Some(query_form(&v3, 3, "find_docs", sql)),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v4 = led_to(&headers);
    let file = read(v4.clone()).await;
    assert!(file.queries.iter().any(|q| q.sql == sql));
    kept(&file);

    // An Add of the fixed tables writes the file whole, both kept.
    let form = Some(format!("version={v4}&read=4&which=vocabulary"));
    let (status, headers, body) = plain(&r, "POST", &at(&r, FIXED_PATH), form, &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v5 = led_to(&headers);
    let file = read(v5.clone()).await;
    assert!(file.table("vocabulary").is_some());
    kept(&file);

    // A table a query reads, renamed: the table's form refuses no unproved
    // query, so the save lands, and the column says the query does not
    // prove.
    let form = table_form(&v5, 5, "weight").replace("name=node", "name=papers");
    let (status, headers, body) = plain(&r, "POST", &at(&r, TABLE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let v6 = led_to(&headers);
    let file = read(v6.clone()).await;
    assert_eq!(file.tables[0].name, "papers");
    kept(&file);
    #[cfg(feature = "schema")]
    {
        let (_, _, page) = plain(&r, "GET", &column(&r, "schema", &v6), None, &bea).await;
        assert!(
            page.contains("<span class=\"status fail\">refused</span>"),
            "{page}"
        );
    }
}

/// **The column says each table's `access`** (Spec 6.4, 6.5): in the list
/// and on its form, and each prepared write; a form's save keeps both.
///
/// Perturbations (measured 2026-12-30): keep no `access` in
/// `schema_edit::with_table`, and the saved file loses it; say none of it on
/// the form, and the sentence is not found; leave out what a write is for,
/// and its `about` is not found.
#[tokio::test]
async fn the_editor_says_each_tables_access() {
    use weaver_link::examples::MARKED;
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let r = rigged_as(o, MARKED).await;
    let bea = r.o.bea_session.clone();
    let (status, _, page) = plain(&r, "GET", &column(&r, "schema", &r.v1), None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for said in [
        "2 columns, key id. hidden: no query reads its rows",
        "3 columns, key id. adds: the running agent may add rows and read them",
        "2 columns, key id. read only: the running agent may read its rows",
        "id=\"schema-writes\"",
        "changes one row of notes, given id, rule",
        // What the file says the write is for.
        "<br><span class=\"note read\">Another text for one note.</span>",
    ] {
        assert!(page.contains(said), "{said}: {page}");
    }
    let opened = column(&r, "schema-table:1", &r.v1);
    let (_, _, page) = plain(&r, "GET", &opened, None, &bea).await;
    let said = "The table is open: the running agent may add, change, remove and read its rows.";
    assert!(
        page.contains(&format!("{said} This form keeps that as saved")),
        "{page}"
    );
    let (_, _, fresh) = plain(
        &r,
        "GET",
        &column(&r, "schema-table:new", &r.v1),
        None,
        &bea,
    )
    .await;
    assert!(fresh.contains("id=\"schema-table-form\""), "{fresh}");
    assert!(!fresh.contains("id=\"schema-table-access\""), "{fresh}");

    // A form's save keeps each table's access and the prepared writes.
    let s = r.o.rig.store().clone();
    let before = schema_file::parse(MARKED.as_bytes()).unwrap();
    let form = format!(
        "version={}&read=1&table=0&name=rules&about=Ours&key=0&c0_name=id&c0_type=integer\
         &c0_required=on&c1_name=rule&c1_type=text&c1_required=on",
        r.v1
    );
    let (status, headers, body) = plain(&r, "POST", &at(&r, TABLE_PATH), Some(form), &bea).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let saved = s.schema_version(&led_to(&headers)).await.unwrap().unwrap();
    let file = schema_file::parse(saved.text.as_bytes()).unwrap();
    assert_eq!(file.tables[0].about.as_deref(), Some("Ours"));
    assert_eq!(file.tables[0].access, before.tables[0].access);
    assert_eq!(file.tables[1..], before.tables[1..]);
    assert_eq!(file.writes, before.writes);
}
