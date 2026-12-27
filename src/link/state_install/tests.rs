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
        rules: Vec::new(),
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

pub(crate) fn approved_route(file: &SchemaFile, n: u8, position: i64) -> StateRow {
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

/// **The tables' install sends each of the nine the laid schema declares,
/// and nothing else** (Spec 7.12; the contract's section 8.18; the
/// operator's ruling of 2026-12-18, Q3): one JSON object of one member,
/// `entries`, each of the nine under its name in the schema's order, its
/// rows as Install state spells them and an empty array for a table with
/// none; a table outside the nine is left out; the digest is over the
/// bytes sent, and each table's own digest and length are kept beside.
///
/// Perturbation (measured 2026-12-18): drop the filter to the nine, and
/// `notes` is sent.
#[test]
fn the_tables_install_sends_the_nine_and_nothing_else() {
    let mut file = nine();
    let mut notes = file.tables[0].clone();
    notes.name = "notes".into();
    file.tables.push(notes);
    let mut rows = BTreeMap::new();
    rows.insert(
        "routes".to_owned(),
        vec![approved_route(&file, 1, 0), approved_route(&file, 2, 1)],
    );
    let sent = TablesInstall::new("sv-0000000000000001", &file, &rows).expect("the tables");
    assert_eq!(sent.laid_version_id(), "sv-0000000000000001");
    assert_eq!(sent.sha256(), admin_service::sha256_hex(&sent.bytes));
    assert_eq!(sent.size(), sent.bytes.len());
    admin_service::check_tables(&sent.bytes).expect("admin-con's own check");

    let frame: Value = serde_json::from_slice(&sent.bytes).unwrap();
    let object = frame.as_object().unwrap();
    assert_eq!(object.len(), 1, "{frame}");
    let entries = object["entries"].as_array().unwrap();
    let names: Vec<&str> = entries.iter().map(|e| e["key"].as_str().unwrap()).collect();
    let nine: Vec<&str> = NINE.iter().map(|s| s.name).collect();
    assert_eq!(
        names, nine,
        "the nine in the schema's order, notes left out"
    );
    for entry in entries {
        let value = entry["value"].as_array().expect("an array");
        if entry["key"] == "routes" {
            assert_eq!(value.len(), 2);
        } else {
            assert!(value.is_empty(), "{entry}");
        }
    }

    assert_eq!(sent.entries().len(), 9);
    let text = std::str::from_utf8(&sent.bytes).unwrap();
    for (entry, json) in sent.entries().iter().zip(entries) {
        assert_eq!(json["key"], entry.table.as_str());
        // The table's spelling as sent, after its key.
        let at = text
            .find(&format!("{{\"key\":\"{}\",\"value\":", entry.table))
            .expect("the table's entry")
            + entry.table.len()
            + 18;
        let spelling = &text[at..at + entry.bytes as usize];
        assert_eq!(entry.sha256, admin_service::sha256_hex(spelling.as_bytes()));
        assert_eq!(
            serde_json::from_str::<Value>(spelling).unwrap(),
            json["value"]
        );
        let expected = if entry.table == "routes" { 2 } else { 0 };
        assert_eq!(
            (entry.table_rows, entry.rows.len()),
            (expected, expected as usize)
        );
    }
    assert_eq!(sent.row_keys()["routes"].len(), 2, "{:?}", sent.row_keys());
}

/// **The tables' install judges the rows as Install state judges them**
/// (Spec 7.12; Q3 of 2026-12-18): an empty `routes` and a route not
/// approved are refused alike, and a schema that declares no `routes` is
/// refused before any row is judged, since the root program refuses it.
///
/// Perturbation (measured 2026-12-18): drop the `routes` test, and the
/// schema without it is sent.
#[test]
fn the_tables_install_judges_its_rows_as_install_state_does() {
    let file = nine();
    let mut rows = BTreeMap::new();
    assert_eq!(
        TablesInstall::new("sv-0000000000000001", &file, &rows).err(),
        Some(InstallUnfit::RoutesEmpty)
    );
    let mut typed = approved_route(&file, 3, 0);
    typed.source = RowSource::Typed;
    let key = typed.key.clone();
    rows.insert("routes".to_owned(), vec![typed]);
    assert_eq!(
        TablesInstall::new("sv-0000000000000001", &file, &rows).err(),
        Some(InstallUnfit::NotApproved {
            table: "routes".into(),
            key
        })
    );

    let mut bare = nine();
    bare.tables.retain(|t| t.name != "routes");
    assert_eq!(
        TablesInstall::new("sv-0000000000000001", &bare, &BTreeMap::new()).err(),
        Some(InstallUnfit::Frame(TABLES_NEED_ROUTES.into()))
    );
}

/// **A table a rule names is left out of Install state, empty or not**, and
/// named among those left out; the others are sent as before, and a keyed
/// entry named as the rule's table is refused still.
///
/// Perturbation: send every table of the version laid, and the entry `seen`
/// stands among those sent.
#[test]
fn a_table_a_rule_fills_is_left_out() {
    let mut file = nine();
    let ruled = crate::schema_file::parse(crate::schema_file::filter_tests::RULE.as_bytes())
        .expect("the agent's fixture");
    file.tables.extend(ruled.tables);
    file.rules = ruled.rules;
    let mut rows = BTreeMap::from([("routes".to_owned(), vec![approved_route(&file, 1, 1)])]);
    let sent = |rows: &BTreeMap<String, Vec<StateRow>>| {
        let install = StateInstall::new("sv-0000000000000001", &file, 1, "p", &[], rows)
            .unwrap_or_else(|e| panic!("sent: {e:?}"));
        assert_eq!(install.left_out(), ["seen"]);
        install
            .entries()
            .iter()
            .map(|e| e.key.clone())
            .collect::<Vec<_>>()
    };
    let expected: Vec<String> = NINE
        .iter()
        .map(|s| s.name.to_owned())
        .chain(["notes".to_owned()])
        .collect();
    assert_eq!(sent(&rows), expected);
    let seen = json!({"id": 1, "event_run": "r", "event_sequence": "1", "origin": "filter"});
    rows.insert(
        "seen".to_owned(),
        vec![row(&file, "seen", 2, seen, RowSource::Typed)],
    );
    assert_eq!(sent(&rows), expected);
}
