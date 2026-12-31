//! conforms: web-a-schema-template-is-kept-as-numbered-versions
//! conforms: web-a-csv-import-lands-whole-or-not-at-all
//!
//! **Schema templates, staging and rows** (`src/store/schema.rs`,
//! `src/store/state_row.rs`, migration `0072`; Spec 6.4): template 1 made
//! byte for byte; a template made and saved as numbered versions, never
//! changed; a version staged for an agent, replaceable; a row saved, moved
//! and removed under the staged version, one live row per key; and an
//! import landing whole or not at all. On the verbs' rig (the agent
//! `karl`, `bea` holding `operator`). No name is a real one.

use crate::schema_file::{TEMPLATE_1, parse, row::judge_row};
use crate::store::audit::Target;
use crate::store::schema::{
    self, SchemaWrote, StageWrote, TEMPLATE_1_SCHEMA, TEMPLATE_1_VERSION, VersionSource,
};
use crate::store::state_row::{self, RowWrote};
use crate::store::test_rows::session_of;
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

const NODES: &str = r#"
[[table]]
name = "node"
key = "id"
[[table.column]]
name = "id"
type = "integer"
required = true
[[table.column]]
name = "label"
type = "text"
required = true
"#;

async fn new_schema(
    s: &Store,
    person: &str,
    agent: &AgentId,
    name: &str,
    text: &str,
) -> (String, String, SchemaWrote) {
    let schema_id = s.mint_key("sc").await.unwrap();
    let version_id = s.mint_key("sv").await.unwrap();
    let first = s
        .state_first(person, Target::Schema(&schema_id), schema::NEW)
        .await
        .unwrap();
    let wrote = s
        .new_schema(
            session_of(s, person).await,
            person,
            agent,
            &schema_id,
            name,
            &version_id,
            text,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    if !matches!(wrote, SchemaWrote::Done(_)) {
        s.audit_outcome(&first, false).await.unwrap();
    }
    (schema_id, version_id, wrote)
}

#[allow(clippy::too_many_arguments)]
async fn save(
    s: &Store,
    person: &str,
    agent: &AgentId,
    schema_id: &str,
    based_on: &str,
    read: i64,
    text: &str,
) -> (String, SchemaWrote) {
    let version_id = s.mint_key("sv").await.unwrap();
    let first = s
        .state_first(person, Target::SchemaVersion(&version_id), schema::SAVE)
        .await
        .unwrap();
    let wrote = s
        .save_schema_version(
            session_of(s, person).await,
            person,
            agent,
            schema_id,
            &version_id,
            text,
            VersionSource::Form,
            based_on,
            read,
            &first,
        )
        .await
        .unwrap();
    if !matches!(wrote, SchemaWrote::Done(_)) {
        s.audit_outcome(&first, false).await.unwrap();
    }
    (version_id, wrote)
}

async fn stage(
    s: &Store,
    person: &str,
    agent: &AgentId,
    version_id: &str,
    read: Option<&str>,
) -> StageWrote {
    let first = s
        .state_first(person, Target::Agent(agent.as_str()), schema::STAGE)
        .await
        .unwrap();
    let wrote = s
        .stage_schema(
            session_of(s, person).await,
            person,
            agent,
            version_id,
            read,
            &first,
        )
        .await
        .unwrap();
    if !matches!(wrote, StageWrote::Done(_)) {
        s.audit_outcome(&first, false).await.unwrap();
    }
    wrote
}

/// `person` saves `text` as a row of `node`, under `row_id` over `read`.
#[allow(clippy::too_many_arguments)]
async fn save_row(
    s: &Store,
    person: &str,
    agent: &AgentId,
    judged_by: &str,
    row_id: &str,
    read: i64,
    text: &str,
) -> RowWrote {
    let table = parse(NODES.as_bytes()).unwrap().tables.remove(0);
    let row = judge_row(&table, text).unwrap();
    let first = s
        .state_first(person, Target::StateRow(row_id), state_row::SAVE)
        .await
        .unwrap();
    let wrote = s
        .save_state_row(
            session_of(s, person).await,
            person,
            agent,
            judged_by,
            "node",
            row_id,
            read,
            &row,
            &first,
        )
        .await
        .unwrap();
    if !matches!(wrote, RowWrote::Done(_)) {
        s.audit_outcome(&first, false).await.unwrap();
    }
    wrote
}

async fn import(
    s: &Store,
    person: &str,
    agent: &AgentId,
    judged_by: &str,
    texts: &[&str],
) -> RowWrote {
    let table = parse(NODES.as_bytes()).unwrap().tables.remove(0);
    let rows: Vec<_> = texts
        .iter()
        .map(|t| judge_row(&table, t).unwrap())
        .collect();
    let import_id = s.mint_key("si").await.unwrap();
    let first = s
        .state_first(person, Target::StateImport(&import_id), state_row::IMPORT)
        .await
        .unwrap();
    let wrote = s
        .import_state_rows(
            session_of(s, person).await,
            person,
            agent,
            judged_by,
            "node",
            &import_id,
            &rows,
            &first,
        )
        .await
        .unwrap();
    if !matches!(wrote, RowWrote::Done(_)) {
        s.audit_outcome(&first, false).await.unwrap();
    }
    wrote
}

fn labels(rows: &[state_row::StateRow]) -> Vec<String> {
    rows.iter().map(|r| r.value.clone().unwrap()).collect()
}

/// **Template 1 is made by the migration**, its text the parser's
/// template 1 byte for byte, its digest that text's, in the library.
#[tokio::test]
async fn template_1_is_made_byte_for_byte() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let v = s.schema_version(TEMPLATE_1_VERSION).await.unwrap().unwrap();
    assert_eq!(v.text, TEMPLATE_1);
    assert_eq!(
        v.sha256,
        crate::link::admin_service::sha256_hex(TEMPLATE_1.as_bytes())
    );
    assert_eq!((v.schema_id.as_str(), v.version), (TEMPLATE_1_SCHEMA, 1));
    assert_eq!(v.source, VersionSource::Template);
    assert!(v.person_id.is_none());
    let library = s.schema_templates().await.unwrap();
    assert!(
        library
            .iter()
            .any(|t| t.schema_id == TEMPLATE_1_SCHEMA && t.name == "Template 1" && t.newest == 2)
    );
}

/// **A template is made and saved as numbered versions**: a name taken
/// without regard to case refused, a file the parse refuses saved
/// nowhere, a save over a moved newest number answering it, a save of the
/// version shown's bytes unchanged, a version based on another template's,
/// and no version ever changed.
///
/// Perturbation (measured 2026-12-14): drop the read check, and the save
/// over version 1 after version 2 lands as 3.
#[tokio::test]
async fn a_template_is_saved_as_numbered_versions() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (nodes, v1, wrote) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
    assert_eq!(wrote, SchemaWrote::Done(1));
    assert_eq!(
        new_schema(&s, &o.bea, &karl, "nodes", NODES).await.2,
        SchemaWrote::NameTaken
    );
    assert_eq!(
        new_schema(&s, &o.bea, &karl, "", NODES).await.2,
        SchemaWrote::BadName
    );
    // A NUL, which the store's text refuses, is refused as a bad name before
    // the write, never as a fault after its first record (perturbation,
    // measured 2026-12-14: check line breaks alone, and this answers a fault).
    assert_eq!(
        new_schema(&s, &o.bea, &karl, "a\0b", NODES).await.2,
        SchemaWrote::BadName
    );
    assert!(matches!(
        new_schema(&s, &o.bea, &karl, "Bad", "colour = 1").await.2,
        SchemaWrote::Refused(_)
    ));
    let two = format!("about = \"two\"\n{NODES}");
    let (v2, wrote) = save(&s, &o.bea, &karl, &nodes, &v1, 1, &two).await;
    assert_eq!(wrote, SchemaWrote::Done(2));
    assert_eq!(
        save(&s, &o.bea, &karl, &nodes, &v1, 1, &two).await.1,
        SchemaWrote::Stale(2)
    );
    assert_eq!(
        save(&s, &o.bea, &karl, &nodes, &v2, 2, &two).await.1,
        SchemaWrote::Unchanged
    );
    let (_, wrote) = save(&s, &o.bea, &karl, &nodes, TEMPLATE_1_VERSION, 2, TEMPLATE_1).await;
    assert_eq!(wrote, SchemaWrote::Done(3));
    let versions = s.schema_versions(&nodes).await.unwrap();
    assert_eq!(
        versions.iter().map(|v| v.version).collect::<Vec<_>>(),
        [3, 2, 1]
    );
    assert_eq!(versions[0].based_on.as_deref(), Some(TEMPLATE_1_VERSION));
    assert_eq!(versions[1].based_on.as_deref(), Some(v1.as_str()));
    assert_eq!(versions[2].text, NODES);
    let changed = sqlx::query("UPDATE schema_version SET text = 'x' WHERE version_id = $1")
        .bind(&v1)
        .execute(&s.pool)
        .await;
    assert!(changed.is_err(), "a version is never changed");
}

/// **A version is staged for an agent, replaceable**: over the staged
/// version read, a moved staging answering it.
#[tokio::test]
async fn a_version_is_staged_and_replaced() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(s.staged_schema(&karl).await.unwrap().is_none());
    assert!(matches!(
        stage(&s, &o.bea, &karl, TEMPLATE_1_VERSION, None).await,
        StageWrote::Done(_)
    ));
    assert_eq!(
        stage(
            &s,
            &o.bea,
            &karl,
            TEMPLATE_1_VERSION,
            Some(TEMPLATE_1_VERSION)
        )
        .await,
        StageWrote::Unchanged
    );
    let (_, v1, _) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
    assert_eq!(
        stage(&s, &o.bea, &karl, &v1, None).await,
        StageWrote::Stale(Some(TEMPLATE_1_VERSION.to_owned()))
    );
    assert!(matches!(
        stage(&s, &o.bea, &karl, &v1, Some(TEMPLATE_1_VERSION)).await,
        StageWrote::Done(_)
    ));
    assert_eq!(
        stage(&s, &o.bea, &karl, "sv-00000000000000ff", Some(&v1)).await,
        StageWrote::Unknown
    );
    let staged = s.staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(
        (
            staged.version.version_id.as_str(),
            staged.schema_name.as_str()
        ),
        (v1.as_str(), "Nodes")
    );
}

/// **A row is saved, moved and removed under the staged version**, one
/// live row per key, a staging moved since the row was judged answering
/// the version staged now.
///
/// Perturbation (measured 2026-12-14): drop the key check, and a second
/// row of key 1 lands. Perturbation (measured 2026-12-14): drop the staging
/// check from the removal, and a removal under a version no longer staged
/// lands.
#[tokio::test]
async fn a_row_is_kept_under_the_staged_version() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (schema_id, v1, _) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
    let a = s.mint_key("sr").await.unwrap();
    let b = s.mint_key("sr").await.unwrap();
    let one = r#"{"id": 1, "label": "one"}"#;
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &a, 0, one).await,
        RowWrote::StagingMoved(None)
    );
    stage(&s, &o.bea, &karl, &v1, None).await;
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &a, 0, one).await,
        RowWrote::Done(1)
    );
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &b, 0, one).await,
        RowWrote::KeyTaken
    );
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &a, 1, one).await,
        RowWrote::Unchanged
    );
    let renamed = r#"{"id": 1, "label": "uno"}"#;
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &a, 1, renamed).await,
        RowWrote::Done(2)
    );
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &a, 1, one).await,
        RowWrote::Stale(2)
    );
    assert_eq!(
        labels(&s.state_rows(&karl, "node").await.unwrap()),
        [r#"{"id":1,"label":"uno"}"#]
    );
    let first = s
        .state_first(&o.bea, Target::StateRow(&a), state_row::REMOVE)
        .await
        .unwrap();
    let removed = s
        .remove_state_row(
            session_of(&s, &o.bea).await,
            &o.bea,
            &karl,
            &v1,
            "node",
            &a,
            2,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(removed, RowWrote::Done(3));
    assert!(s.state_rows(&karl, "node").await.unwrap().is_empty());
    assert_eq!(
        save_row(&s, &o.bea, &karl, &v1, &b, 0, one).await,
        RowWrote::Done(1)
    );
    assert_eq!(s.state_row_versions(&karl, &a).await.unwrap().len(), 3);
    // Named by another agent, the row is none of its (perturbation, measured
    // 2026-12-14: read the versions without the agent, and they are found).
    let other: AgentId = "ag-00000000000000ff".parse().unwrap();
    assert!(s.state_row_versions(&other, &a).await.unwrap().is_empty());
    // A second version that takes the rows held, staged over v1.
    let note =
        format!("{NODES}[[table.column]]\nname = \"note\"\ntype = \"text\"\nrequired = false\n");
    let (v2, _) = save(&s, &o.bea, &karl, &schema_id, &v1, 1, &note).await;
    assert!(matches!(
        stage(&s, &o.bea, &karl, &v2, Some(&v1)).await,
        StageWrote::Done(_)
    ));
    let c = s.mint_key("sr").await.unwrap();
    assert_eq!(
        save_row(
            &s,
            &o.bea,
            &karl,
            &v1,
            &c,
            0,
            r#"{"id": 2, "label": "two"}"#
        )
        .await,
        RowWrote::StagingMoved(Some(v2.clone()))
    );
    // With no row held, Template 1 stages, and a row of a table it does not
    // hold is none.
    // A removal under the version the page showed, v1, no longer staged,
    // answers the staging moved under the lock and removes nothing.
    let first = s
        .state_first(&o.bea, Target::StateRow(&b), state_row::REMOVE)
        .await
        .unwrap();
    let removed = s
        .remove_state_row(
            session_of(&s, &o.bea).await,
            &o.bea,
            &karl,
            &v1,
            "node",
            &b,
            1,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(removed, RowWrote::StagingMoved(Some(v2.clone())));
    let first = s
        .state_first(&o.bea, Target::StateRow(&b), state_row::REMOVE)
        .await
        .unwrap();
    let removed = s
        .remove_state_row(
            session_of(&s, &o.bea).await,
            &o.bea,
            &karl,
            &v2,
            "node",
            &b,
            1,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(removed, RowWrote::Done(2));
    assert!(matches!(
        stage(&s, &o.bea, &karl, TEMPLATE_1_VERSION, Some(&v2)).await,
        StageWrote::Done(_)
    ));
    assert_eq!(
        save_row(
            &s,
            &o.bea,
            &karl,
            TEMPLATE_1_VERSION,
            &c,
            0,
            r#"{"id": 2, "label": "two"}"#
        )
        .await,
        RowWrote::NoTable
    );
}

/// **An import lands whole or not at all**: a key twice refused before
/// anything, a staging moved refusing every row, and otherwise a key held
/// written as that row's next version, an unchanged row left, and new
/// keys as new rows, all under the import.
///
/// Perturbation (measured 2026-12-14): drop the key-twice check, and the
/// file's second row of key 3 lands as the first's next version.
#[tokio::test]
async fn an_import_lands_whole_or_not_at_all() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (_, v1, _) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
    stage(&s, &o.bea, &karl, &v1, None).await;
    let a = s.mint_key("sr").await.unwrap();
    save_row(
        &s,
        &o.bea,
        &karl,
        &v1,
        &a,
        0,
        r#"{"id": 1, "label": "one"}"#,
    )
    .await;
    let b = s.mint_key("sr").await.unwrap();
    save_row(
        &s,
        &o.bea,
        &karl,
        &v1,
        &b,
        0,
        r#"{"id": 2, "label": "two"}"#,
    )
    .await;
    assert_eq!(
        import(
            &s,
            &o.bea,
            &karl,
            &v1,
            &[r#"{"id": 3, "label": "x"}"#, r#"{"id": 3, "label": "y"}"#]
        )
        .await,
        RowWrote::KeyTwice(1)
    );
    assert_eq!(
        import(
            &s,
            &o.bea,
            &karl,
            TEMPLATE_1_VERSION,
            &[r#"{"id": 3, "label": "x"}"#]
        )
        .await,
        RowWrote::StagingMoved(Some(v1.clone()))
    );
    assert_eq!(s.state_rows(&karl, "node").await.unwrap().len(), 2);
    let wrote = import(
        &s,
        &o.bea,
        &karl,
        &v1,
        &[
            r#"{"id": 1, "label": "uno"}"#,
            r#"{"id": 2, "label": "two"}"#,
            r#"{"id": 3, "label": "tres"}"#,
        ],
    )
    .await;
    assert_eq!(wrote, RowWrote::Done(2));
    let rows = s.state_rows(&karl, "node").await.unwrap();
    assert_eq!(
        labels(&rows),
        [
            r#"{"id":1,"label":"uno"}"#,
            r#"{"id":2,"label":"two"}"#,
            r#"{"id":3,"label":"tres"}"#
        ]
    );
    assert_eq!((rows[0].row_id.as_str(), rows[0].version), (a.as_str(), 2));
    assert_eq!((rows[1].row_id.as_str(), rows[1].version), (b.as_str(), 1));
    assert_eq!(rows[0].import_id, rows[2].import_id);
    assert!(rows[0].import_id.is_some() && rows[1].import_id.is_none());
}

/// **A large import lands in one read and one write** (Spec 6.4): 20,000
/// rows, about the most a file of 1 MiB holds at this table's width, land
/// as new rows; the same file again writes nothing; with every other label
/// changed, half land as next versions. Each import runs a bounded number
/// of statements whatever its rows, counted from sqlx's statement log, so
/// it stays well inside the write's bound.
///
/// Perturbation (measured 2026-12-14): mint each new row's identity in a
/// query of its own, and the first import counts 20,000 statements more.
///
/// Measured 2026-12-14 before the fix: each row looked its key up over every
/// version of the table, and the cost grew with the square of the rows.
#[tokio::test]
async fn a_large_import_lands_in_one_read_and_one_write() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (_, v1, _) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
    stage(&s, &o.bea, &karl, &v1, None).await;
    let texts = |changed: bool| -> Vec<String> {
        (1..=20_000)
            .map(|n| {
                let label = if changed && n % 2 == 0 {
                    "changed"
                } else {
                    "label"
                };
                format!(r#"{{"id": {n}, "label": "{label}"}}"#)
            })
            .collect()
    };
    let logged = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(logged.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let started = std::time::Instant::now();
    for (changed, expected) in [(false, 20_000), (false, 0), (true, 10_000)] {
        let file = texts(changed);
        let file: Vec<&str> = file.iter().map(String::as_str).collect();
        logged.0.lock().unwrap().clear();
        assert_eq!(
            import(&s, &o.bea, &karl, &v1, &file).await,
            RowWrote::Done(expected)
        );
        let text = String::from_utf8_lossy(&logged.0.lock().unwrap()).into_owned();
        let statements = text.lines().filter(|l| l.contains("sqlx::query")).count();
        println!("an import of {expected} rows written ran {statements} statements");
        assert!(statements > 0, "the statement log is read: {text}");
        assert!(statements <= 40, "{statements} statements for one import");
    }
    let took = started.elapsed();
    println!("three imports of 20,000 rows took {took:?}");
    assert!(took < std::time::Duration::from_secs(30), "{took:?}");
    let rows = s.state_rows(&karl, "node").await.unwrap();
    assert_eq!(rows.len(), 20_000);
    assert_eq!(rows.iter().filter(|r| r.version == 2).count(), 10_000);
}

/// **A version is staged only where every live row fits it** (Spec 6.4):
/// with rows held under v1, a version adding a required column names each
/// row, one keying `node` by another column names the table, and one
/// without `node` names each row, each refused with nothing staged; a
/// version adding a column not required stages, and the rows stand.
///
/// Perturbation (measured 2026-12-14): stage without judging the rows, and
/// the version adding a required column is staged over rows without it.
/// In `state_row::misfits_under`, judge no row's key, and the version keyed
/// otherwise is staged over one that does not read.
#[tokio::test]
async fn a_version_is_staged_only_where_every_row_fits() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (schema_id, v1, _) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
    stage(&s, &o.bea, &karl, &v1, None).await;
    assert_eq!(
        import(
            &s,
            &o.bea,
            &karl,
            &v1,
            &[
                r#"{"id": 1, "label": "one"}"#,
                r#"{"id": 2, "label": "two"}"#
            ]
        )
        .await,
        RowWrote::Done(2)
    );
    // Each version saved over the newest, based on v1.
    let mut newest = 1;
    let rank =
        format!("{NODES}[[table.column]]\nname = \"rank\"\ntype = \"integer\"\nrequired = true\n");
    let (v2, wrote) = save(&s, &o.bea, &karl, &schema_id, &v1, newest, &rank).await;
    assert!(matches!(wrote, SchemaWrote::Done(_)), "{wrote:?}");
    newest += 1;
    let StageWrote::Misfits(misfits) = stage(&s, &o.bea, &karl, &v2, Some(&v1)).await else {
        panic!("a required column the rows lack is staged");
    };
    assert_eq!(
        misfits.iter().map(|m| m.key.as_deref()).collect::<Vec<_>>(),
        [Some("1"), Some("2")]
    );
    assert!(misfits[0].why.starts_with("rank: "), "{misfits:?}");
    let rekeyed = NODES.replace("key = \"id\"", "key = \"label\"");
    let (v3, wrote) = save(&s, &o.bea, &karl, &schema_id, &v1, newest, &rekeyed).await;
    assert!(matches!(wrote, SchemaWrote::Done(_)), "{wrote:?}");
    newest += 1;
    let StageWrote::Misfits(misfits) = stage(&s, &o.bea, &karl, &v3, Some(&v1)).await else {
        panic!("a changed key column over held rows is staged");
    };
    assert_eq!(misfits.len(), 1, "{misfits:?}");
    assert_eq!(
        (misfits[0].table.as_str(), misfits[0].key.as_deref()),
        ("node", None)
    );
    assert!(
        misfits[0].why.contains("changes from id to label"),
        "{misfits:?}"
    );
    let (v4, wrote) = save(
        &s,
        &o.bea,
        &karl,
        &schema_id,
        &v1,
        newest,
        &NODES.replace("name = \"node\"", "name = \"edge\""),
    )
    .await;
    assert!(matches!(wrote, SchemaWrote::Done(_)), "{wrote:?}");
    newest += 1;
    let StageWrote::Misfits(misfits) = stage(&s, &o.bea, &karl, &v4, Some(&v1)).await else {
        panic!("a version without the rows' table is staged");
    };
    assert_eq!(misfits.len(), 2);
    assert!(misfits.iter().all(|m| m.why == state_row::NO_SUCH_TABLE));
    assert_eq!(
        s.staged_schema(&karl)
            .await
            .unwrap()
            .unwrap()
            .version
            .version_id,
        v1,
        "nothing staged"
    );
    let note =
        format!("{NODES}[[table.column]]\nname = \"note\"\ntype = \"text\"\nrequired = false\n");
    let (v5, wrote) = save(&s, &o.bea, &karl, &schema_id, &v1, newest, &note).await;
    assert!(matches!(wrote, SchemaWrote::Done(_)), "{wrote:?}");
    assert!(matches!(
        stage(&s, &o.bea, &karl, &v5, Some(&v1)).await,
        StageWrote::Done(_)
    ));
    assert_eq!(s.state_rows(&karl, "node").await.unwrap().len(), 2);
    // **Over a staged version that does not read no key column is compared**,
    // and each row is still held to the key it has.
    let unread = crate::prepare_schema_tests::staged_unread(&s, &o.karl).await;
    let StageWrote::Misfits(misfits) = stage(&s, &o.bea, &karl, &v3, Some(&unread)).await else {
        panic!("rows whose key reads otherwise are staged under");
    };
    assert_eq!(
        misfits.iter().map(|m| m.key.as_deref()).collect::<Vec<_>>(),
        [Some("1"), Some("2")]
    );
    assert!(
        misfits.iter().all(|m| m.why.contains("reads otherwise")),
        "{misfits:?}"
    );
    assert!(matches!(
        stage(&s, &o.bea, &karl, &v5, Some(&unread)).await,
        StageWrote::Done(_)
    ));
}

/// **Template 1's second version is made by the migration**, its text the
/// parser's `TEMPLATE_1_V2` byte for byte, based on the first, and the
/// template's newest.
#[tokio::test]
async fn template_1_v2_is_made_byte_for_byte() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let v = s
        .schema_version(schema::TEMPLATE_1_V2_VERSION)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v.text, crate::schema_file::TEMPLATE_1_V2);
    assert_eq!(
        v.sha256,
        crate::link::admin_service::sha256_hex(crate::schema_file::TEMPLATE_1_V2.as_bytes())
    );
    assert_eq!((v.schema_id.as_str(), v.version), (TEMPLATE_1_SCHEMA, 2));
    assert_eq!(v.based_on.as_deref(), Some(TEMPLATE_1_VERSION));
    assert_eq!(v.source, VersionSource::Template);
    let library = s.schema_templates().await.unwrap();
    assert!(
        library
            .iter()
            .any(|t| t.schema_id == TEMPLATE_1_SCHEMA && t.newest == 2)
    );
}
