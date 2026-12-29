//! **Install state and the fixed tables' rows** (Spec 6.4 and 7.9): an
//! install of a schema declaring them refuses a row its table's check
//! refuses, a row of `routes`, `supervisory` or `tools` not approved, an
//! empty `routes` and a chained pair no `state_output` row holds; an
//! install that sends keeps each row by its place in its table.

use std::collections::BTreeMap;

use chrono::Utc;
use serde_json::{Value, json};

use super::*;
use crate::schema_file::fixed::FIXED;
use crate::schema_file::row::judge_object;
use crate::store::state_row::RowSource;

const BEA: &str = "pe-00000000000000b0";

fn ten() -> SchemaFile {
    SchemaFile {
        about: None,
        tables: FIXED.iter().map(|s| s.table()).collect(),
        election: None,
        queries: Vec::new(),
        appends: Vec::new(),
        writes: Vec::new(),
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
fn install_judges_the_fixed_tables_rows() {
    let file = ten();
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

/// **The tables' install sends each of the ten the laid schema declares,
/// and nothing else** (Spec 7.12; the contract's section 8.18; the
/// operator's ruling of 2026-12-18, Q3): one JSON object of one member,
/// `entries`, each of the ten under its name in the schema's order, its
/// rows as Install state spells them and an empty array for a table with
/// none; a table outside the ten is left out; the digest is over the
/// bytes sent, and each table's own digest and length are kept beside.
///
/// Perturbation (measured 2026-12-18): drop the filter to the ten, and
/// `notes` is sent.
#[test]
fn the_tables_install_sends_the_fixed_tables_and_nothing_else() {
    let mut file = ten();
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
    let ten: Vec<&str> = FIXED.iter().map(|s| s.name).collect();
    assert_eq!(names, ten, "the ten in the schema's order, notes left out");
    for entry in entries {
        let value = entry["value"].as_array().expect("an array");
        if entry["key"] == "routes" {
            assert_eq!(value.len(), 2);
        } else {
            assert!(value.is_empty(), "{entry}");
        }
    }

    assert_eq!(sent.entries().len(), 10);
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
    let file = ten();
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

    let mut bare = ten();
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
    let mut file = ten();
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
    let expected: Vec<String> = FIXED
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

/// **A row of a table a prepared write names holds `origin` `operator`**
/// too, as the agent's laying judges it (WeaverAgent's `prompt_seed.rs` at
/// `8f84c962`), so the row is refused here and the install is not. A table
/// neither an append nor a write names holds any `origin` it likes.
///
/// Perturbation (measured 2026-12-29): hold the appends' tables alone to it,
/// and the row is sent.
#[test]
fn a_written_tables_rows_are_the_operators() {
    let marked = crate::schema_file::access_tests::MARKED.as_bytes();
    let marked = crate::schema_file::parse(marked).unwrap();
    let note =
        |origin: &str| json!({"id": 1, "rule": "a", "turn": "t", "at": "now", "origin": origin});
    for (writes, origin, stands) in [
        (true, "operator", true),
        (true, "bea", false),
        (false, "bea", true),
    ] {
        let mut file = ten();
        file.tables.extend(marked.tables.clone());
        if writes {
            file.writes = marked.writes.clone();
        }
        let held = row(&file, "notes", 2, note(origin), RowSource::Typed);
        let rows = BTreeMap::from([
            ("routes".to_owned(), vec![approved_route(&file, 1, 1)]),
            ("notes".to_owned(), vec![held]),
        ]);
        let refused = install(&file, &rows).err();
        assert_eq!(refused.is_none(), stands, "{refused:?}");
        if let Some(refused) = refused {
            assert!(
                matches!(&refused, InstallUnfit::Row { table, why, .. }
                    if table == "notes" && why.starts_with("origin:")),
                "{refused:?}"
            );
        }
    }
}

/// The state's own bytes as WeaverAgent's `tools/template-install/frame.py`
/// writes them at `e2398e3f` for the Chat template, the uid 4242, this
/// person and this time.
const CHAT_FRAME: &str = include_str!("chat-1-install.json");

/// **The install a template makes is the one WeaverAgent's own tool makes**
/// (Spec 6.6, 7.9): the prompt and each fixed table's rows, byte for byte in
/// its order. Ours names the schema's other tables too, each empty, which
/// the tool leaves out, and the store hands the queries over by name, whose
/// order says nothing. The tables' install carries the ten.
///
/// Perturbation (measured 2026-12-28): leave `frame` out of the shape of
/// `queries`, and the template's schema is refused.
#[test]
fn a_templates_install_is_the_agents_own_tools() {
    let t = &crate::template_library::TEMPLATES[0];
    let file = crate::schema_file::parse(t.schema.as_bytes()).expect("the schema parses");
    let approved = |table: &str, n: u8, object: Value| {
        let Value::Object(mut object) = object else {
            unreachable!("an object")
        };
        object.insert("approved_by".into(), json!(BEA));
        object.insert("approved_at".into(), json!("2026-12-28T00:00:00Z"));
        row(&file, table, n, object.into(), RowSource::Approve)
    };
    let route = json!({"position": 1, "caller_kind": "uid", "caller": 4242, "loop": "chat"});
    let queries = (1..).zip(t.rows().unwrap());
    let rows = BTreeMap::from([
        ("routes".to_owned(), vec![approved("routes", 0, route)]),
        (
            "queries".to_owned(),
            queries
                .map(|(n, q)| approved("queries", n, q.into()))
                .collect(),
        ),
    ]);
    let sent = StateInstall::new(t.version_id, &file, 1, t.prompt, &[], &rows).expect("installs");
    let mut kept = String::from_utf8(sent.bytes.clone()).unwrap();
    let is_fixed = |name: &str| crate::schema_file::fixed::shape(name).is_some();
    for table in file.tables.iter().filter(|t| !is_fixed(&t.name)) {
        let empty = format!("{{\"key\":\"{}\",\"value\":[]}}", table.name);
        assert!(kept.contains(&empty), "{}", table.name);
        kept = kept
            .replace(&format!("{empty},"), "")
            .replace(&format!(",{empty}"), "");
    }
    assert_eq!(kept, CHAT_FRAME);

    let tables = TablesInstall::new(t.version_id, &file, &rows).expect("its tables install");
    let names: Vec<&str> = tables.entries().iter().map(|e| e.table.as_str()).collect();
    let declared = file.tables.iter().map(|t| t.name.as_str());
    assert_eq!(names, declared.filter(|n| is_fixed(n)).collect::<Vec<_>>());
    assert_eq!(names.len(), 10);
}

/// **A query held as a row is judged, and its place is** (Spec 6.4): each
/// value the agent refuses, the name of a query the schema declares, and
/// the 65th row, each refused naming the row, with nothing sent.
///
/// Perturbations (each measured 2026-12-28): in `judge_tables`, drop
/// `query_misplaced`, and the taken name and the 65th row are sent; in
/// `fixed_rows::judge_values`, drop the arm of `queries`, and every value
/// below is sent.
#[test]
fn a_query_held_as_a_row_is_judged_before_it_is_sent() {
    let t = &crate::template_library::TEMPLATES[0];
    let file = crate::schema_file::parse(t.schema.as_bytes()).unwrap();
    let query = |n: u8, change: &[(&str, Value)]| {
        let mut object = t.rows().unwrap()[0].clone();
        object.insert("name".into(), json!(format!("q{n}")));
        // Short, so that 64 rows stay under a table's own bound.
        object.insert("sql".into(), json!("SELECT 1"));
        object.insert("purpose".into(), json!("One."));
        object.insert("approved_by".into(), json!(BEA));
        object.insert("approved_at".into(), json!("2026-12-28T00:00:00Z"));
        for (column, value) in change {
            object.insert((*column).to_owned(), value.clone());
        }
        row(&file, "queries", n, object.into(), RowSource::Approve)
    };
    let sent = |queries: Vec<StateRow>| {
        let rows = BTreeMap::from([
            ("routes".to_owned(), vec![approved_route(&file, 1, 0)]),
            ("queries".to_owned(), queries),
        ]);
        StateInstall::new(t.version_id, &file, 1, t.prompt, &[], &rows)
    };
    assert_eq!(sent((1..=64).map(|n| query(n, &[])).collect()).err(), None);
    assert!(sent(vec![query(1, &[("frame", Value::Null)])]).is_ok());
    let long = "x".repeat(1024);
    assert!(sent(vec![query(1, &[("frame", json!(long))])]).is_ok());

    let bad: [(&str, Value); 13] = [
        ("name", json!("Not One")),
        ("words", json!("note")),
        ("words", json!(["note", 1])),
        ("statement", json!("DELETE")),
        ("parameters", json!([{"name": "a", "type": "real"}])),
        (
            "parameters",
            json!([{"name": "a", "type": "text", "more": 1}]),
        ),
        (
            "parameters",
            json!([{"name": "a", "type": "text"}, {"name": "a", "type": "text"}]),
        ),
        ("most_rows", json!(0)),
        ("sql", json!("")),
        ("sql", json!("x".repeat(8193))),
        ("frame", json!("")),
        ("frame", json!("x".repeat(1025))),
        ("frame", json!("a\u{1}b")),
    ];
    for (column, value) in bad {
        let refused = sent(vec![query(1, &[(column, value.clone())])]).err();
        assert!(
            matches!(&refused, Some(InstallUnfit::Row { table, why, .. })
                if table == "queries" && why.starts_with(&format!("{column}:"))),
            "{column} {value}: {refused:?}"
        );
    }
    let taken = file.queries[0].name.clone();
    let refused = sent(vec![query(1, &[]), query(2, &[("name", json!(taken))])]).err();
    assert!(
        matches!(&refused, Some(InstallUnfit::Row { key, why, .. })
            if key.contains(&taken) && why.contains("the schema declares")),
        "{refused:?}"
    );
    let refused = sent((1..=65).map(|n| query(n, &[])).collect()).err();
    assert!(
        matches!(&refused, Some(InstallUnfit::Row { key, why, .. })
            if key.contains("q65") && why.contains("past the 64 rows")),
        "{refused:?}"
    );
}
