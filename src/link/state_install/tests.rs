//! **Install state and the nine tables' rows** (Spec 6.4 and 7.9): an
//! install of a schema declaring the nine refuses a row its table's check
//! refuses, a row of `routes`, `supervisory` or `tools` not approved, an
//! empty `routes` and a chained pair no `state_output` row holds; an
//! install that sends keeps each row by its place in its table.

use std::collections::BTreeMap;

use chrono::Utc;
use serde_json::{Value, json};

use super::*;
use crate::schema_file::fixed::NINE;
use crate::schema_file::row::judge_object;
use crate::store::state_row::RowSource;

const BEA: &str = "pe-00000000000000b0";

fn nine() -> SchemaFile {
    SchemaFile {
        about: None,
        tables: NINE.iter().map(|s| s.table()).collect(),
        election: None,
        queries: Vec::new(),
        appends: Vec::new(),
    }
}

/// A live row of `table` holding `value`, written by `source`.
fn row(file: &SchemaFile, table: &str, n: u8, value: Value, source: RowSource) -> StateRow {
    let Value::Object(object) = value else {
        unreachable!("an object")
    };
    let judged = judge_object(file.table(table).unwrap(), &object).expect("a row of its columns");
    StateRow {
        row_id: format!("sr-00000000000000{n:02x}"),
        version: 1,
        table_name: table.to_owned(),
        key: judged.key().to_owned(),
        value: Some(judged.spelling().to_owned()),
        sha256: Some(judged.sha256()),
        bytes: Some(judged.spelling().len() as i32),
        version_id: "sv-0000000000000001".to_owned(),
        source,
        import_id: None,
        person_id: BEA.to_owned(),
        saved_at: Utc::now(),
    }
}

fn approved_route(file: &SchemaFile, n: u8, position: i64) -> StateRow {
    row(
        file,
        "routes",
        n,
        json!({"position": position, "caller_kind": "uid", "caller": 1001, "loop": "main",
               "approved_by": BEA, "approved_at": "2026-12-17T01:02:03Z"}),
        RowSource::Approve,
    )
}

fn behaviour(chains: Value) -> Value {
    json!({"verb": "go", "noun_kind": "place", "action_kind": "named-query", "action": "q", "receives": "none",
           "side_effects": [], "chains_to": chains})
}

fn install(
    file: &SchemaFile,
    rows: &BTreeMap<String, Vec<StateRow>>,
) -> Result<StateInstall, InstallUnfit> {
    StateInstall::new("sv-0000000000000001", file, 1, "You answer.", &[], rows)
}

#[test]
fn install_judges_the_nine_tables_rows() {
    let file = nine();
    let mut rows = BTreeMap::new();
    assert_eq!(install(&file, &rows).err(), Some(InstallUnfit::RoutesEmpty));

    rows.insert(
        "routes".to_owned(),
        vec![approved_route(&file, 1, 0), approved_route(&file, 2, 1)],
    );
    let sent = install(&file, &rows).expect("approved routes install");
    let routes = sent.entries().iter().find(|e| e.key == "routes").unwrap();
    assert_eq!(
        routes.rows,
        [
            ("sr-0000000000000001".to_owned(), 1),
            ("sr-0000000000000002".to_owned(), 1)
        ]
    );
    assert!(
        sent.entries()
            .iter()
            .all(|e| e.key == "routes" || e.rows.is_empty())
    );

    // Typed, or approved by another person than the version's writer.
    let mut typed = approved_route(&file, 3, 2);
    typed.source = RowSource::Typed;
    let mut other = approved_route(&file, 4, 3);
    other.person_id = "pe-00000000000000c0".to_owned();
    for unapproved in [typed, other] {
        let key = unapproved.key.clone();
        let mut held = rows.clone();
        held.get_mut("routes").unwrap().push(unapproved);
        assert_eq!(
            install(&file, &held).err(),
            Some(InstallUnfit::NotApproved {
                table: "routes".into(),
                key
            })
        );
    }

    // A value its table's check refuses.
    let mut held = rows.clone();
    let mut far = approved_route(&file, 5, 4);
    far.value = Some(far.value.unwrap().replace("1001", "4294967296"));
    held.get_mut("routes").unwrap().push(far);
    assert!(
        matches!(install(&file, &held).err(), Some(InstallUnfit::Row { table, why, .. }) if table == "routes" && why.starts_with("caller:")),
    );

    // A chained pair no state_output row holds, then held.
    let mut held = rows.clone();
    held.insert(
        "gate_input".to_owned(),
        vec![row(
            &file,
            "gate_input",
            6,
            behaviour(json!([{"verb": "saved", "noun_kind": "note"}])),
            RowSource::Typed,
        )],
    );
    assert!(matches!(
        install(&file, &held).err(),
        Some(InstallUnfit::Unchained(u)) if u.table == "gate_input" && u.verb == "saved"
    ));
    let mut output = behaviour(json!([]));
    output["verb"] = json!("saved");
    output["noun_kind"] = json!("note");
    held.insert(
        "state_output".to_owned(),
        vec![row(&file, "state_output", 7, output, RowSource::Typed)],
    );
    assert!(install(&file, &held).is_ok());
}

/// **The 16 `group` routes are counted in `routes` alone**: a table a named
/// append names, holding a `caller_kind` column of its own, sends 17 rows
/// whose `caller_kind` is `group`, each with `origin` `operator`.
///
/// Perturbation (measured 2026-12-17): count every appended table's
/// `group` rows (the `routes` condition dropped from `StateInstall::new`),
/// and the seventeenth row is refused.
#[test]
fn group_rows_are_counted_in_routes_alone() {
    let text = format!(
        "{}\n[[table]]\nname = \"callers\"\nkey = \"id\"\n\n\
         [[table.column]]\nname = \"id\"\ntype = \"integer\"\nrequired = true\n\n\
         [[table.column]]\nname = \"origin\"\ntype = \"text\"\nrequired = true\n\n\
         [[table.column]]\nname = \"caller_kind\"\ntype = \"text\"\nrequired = true\n\n\
         [[append]]\nname = \"keep\"\ntable = \"callers\"\n\
         binding = [{{ column = \"origin\", input = \"origin\" }}, {{ column = \"caller_kind\", input = \"received\" }}]\n",
        crate::link::service_transcript_tests::ROUTED
    );
    let file = crate::schema_file::parse(text.as_bytes()).expect("the schema reads");
    assert!(file.appended("callers"), "an append names the table");
    let callers: Vec<StateRow> = (0..17u8)
        .map(|n| {
            row(
                &file,
                "callers",
                n + 2,
                json!({"id": n, "origin": "operator", "caller_kind": "group"}),
                RowSource::Typed,
            )
        })
        .collect();
    let rows = BTreeMap::from([
        ("routes".to_owned(), vec![approved_route(&file, 1, 0)]),
        ("callers".to_owned(), callers),
    ]);
    let sent = install(&file, &rows).expect("seventeen group rows outside routes are sent");
    assert_eq!(
        sent.row_keys()["callers"].len(),
        17,
        "every row of callers sent"
    );
    assert_eq!(sent.row_keys()["routes"].len(), 1);
}
