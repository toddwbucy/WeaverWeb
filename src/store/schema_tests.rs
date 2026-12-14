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
use crate::store::loop_object_tests::session_of;
use crate::store::schema::{
    self, SchemaWrote, StageWrote, TEMPLATE_1_SCHEMA, TEMPLATE_1_VERSION, VersionSource,
};
use crate::store::state_row::{self, RowWrote};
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
            .any(|t| t.schema_id == TEMPLATE_1_SCHEMA && t.name == "Template 1" && t.newest == 1)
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
/// row of key 1 lands.
#[tokio::test]
async fn a_row_is_kept_under_the_staged_version() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (_, v1, _) = new_schema(&s, &o.bea, &karl, "Nodes", NODES).await;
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
    // Named by another agent, the row is none of its.
    let other: AgentId = "ag-00000000000000ff".parse().unwrap();
    assert!(s.state_row_versions(&other, &a).await.unwrap().is_empty());
    stage(&s, &o.bea, &karl, TEMPLATE_1_VERSION, Some(&v1)).await;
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
        RowWrote::StagingMoved(Some(TEMPLATE_1_VERSION.to_owned()))
    );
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
/// changed, half land as next versions. Each import reads the table's live
/// rows once, so it stays well inside the write's bound.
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
    let started = std::time::Instant::now();
    for (changed, expected) in [(false, 20_000), (false, 0), (true, 10_000)] {
        let file = texts(changed);
        let file: Vec<&str> = file.iter().map(String::as_str).collect();
        assert_eq!(
            import(&s, &o.bea, &karl, &v1, &file).await,
            RowWrote::Done(expected)
        );
    }
    let took = started.elapsed();
    println!("three imports of 20,000 rows took {took:?}");
    assert!(took < std::time::Duration::from_secs(30), "{took:?}");
    let rows = s.state_rows(&karl, "node").await.unwrap();
    assert_eq!(rows.len(), 20_000);
    assert_eq!(rows.iter().filter(|r| r.version == 2).count(), 10_000);
}
