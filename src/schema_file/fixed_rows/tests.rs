use serde_json::json;

use super::*;

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => unreachable!("an object"),
    }
}

fn route() -> Value {
    json!({"position": 0, "caller_kind": "uid", "caller": 1001, "loop": "main"})
}

fn with(mut base: Value, column: &str, value: Value) -> Map<String, Value> {
    base[column] = value;
    object(base)
}

fn column_of(table: &str, row: Map<String, Value>) -> Option<String> {
    judge_values(table, &row).err().and_then(|r| r.column)
}

/// **A route's values**, each refused naming its column, the edges of
/// each range admitted.
#[test]
fn a_routes_values_are_judged_by_their_column() {
    assert_eq!(judge_values("routes", &object(route())), Ok(()));
    for (column, value, fits) in [
        ("position", json!(-1), false),
        ("position", json!(0), true),
        ("caller_kind", json!("user"), false),
        ("caller_kind", json!("group"), true),
        ("caller", json!(-1), false),
        ("caller", json!(4_294_967_296_i64), false),
        ("caller", json!(4_294_967_295_i64), true),
        ("caller", json!(0), true),
        ("loop", json!(""), false),
        ("loop", json!("Main"), false),
        ("loop", json!("a".repeat(65)), false),
        ("loop", json!("a".repeat(64)), true),
        ("loop", json!("turn-loop-2"), true),
    ] {
        let found = column_of("routes", with(route(), column, value.clone()));
        let want = (!fits).then(|| column.to_owned());
        assert_eq!(found, want, "{column} = {value}");
    }
}

/// **`chains_to`** is a list of exactly `verb` and `noun_kind`, on each
/// behaviour table.
#[test]
fn chains_to_is_a_list_of_pairs() {
    let row =
        |chains: Value| object(json!({"verb": "go", "noun_kind": "place", "chains_to": chains}));
    for table in BEHAVIOUR {
        assert_eq!(judge_values(table, &row(json!([]))), Ok(()));
        assert_eq!(
            judge_values(table, &row(json!([{"verb": "a", "noun_kind": "b"}]))),
            Ok(())
        );
        for bad in [
            json!({"verb": "a", "noun_kind": "b"}),
            json!(["a", "b"]),
            json!([{"verb": "a"}]),
            json!([{"verb": "a", "noun_kind": "b", "side": "x"}]),
            json!([{"verb": 1, "noun_kind": "b"}]),
        ] {
            assert_eq!(
                column_of(table, row(bad.clone())).as_deref(),
                Some("chains_to"),
                "{table}: {bad}"
            );
        }
    }
}

/// **A rule's `conditions`**: two or three, each on its own side.
#[test]
fn a_rules_conditions_are_two_or_three_on_distinct_sides() {
    let c = |side: &str| json!({"side": side, "verb": "v", "noun_kind": "k"});
    let row = |list: Value| object(json!({"id": "r1", "conditions": list}));
    assert_eq!(
        judge_values(
            "supervisory",
            &row(json!([c("gate_input"), c("model_output")]))
        ),
        Ok(())
    );
    assert_eq!(
        judge_values(
            "supervisory",
            &row(json!([
                c("gate_input"),
                c("state_output"),
                c("model_output")
            ]))
        ),
        Ok(())
    );
    for bad in [
        json!([c("gate_input")]),
        json!([c("gate_input"), c("gate_input")]),
        json!([c("gate_input"), c("tools")]),
        json!([
            c("gate_input"),
            c("state_output"),
            c("model_output"),
            c("gate_input")
        ]),
        json!([c("gate_input"), {"side": "state_output", "verb": "v"}]),
        json!({"side": "gate_input"}),
    ] {
        assert_eq!(
            column_of("supervisory", row(bad.clone())).as_deref(),
            Some("conditions"),
            "{bad}"
        );
    }
}

/// **An approval's form**, and a save refusing either column typed.
#[test]
fn an_approval_is_judged_and_never_typed() {
    assert!(approved_at_admitted("2026-12-17T01:02:03Z"));
    for bad in [
        "2026-12-17T01:02:03",
        "2026-12-17T01:02:03.5Z",
        "2026-02-30T01:02:03Z",
        "2026-12-17 01:02:03Z",
        "2026-12-17T24:00:00Z",
    ] {
        assert!(!approved_at_admitted(bad), "{bad}");
    }
    assert!(approved_by_admitted("pe-0000000000000001"));
    assert!(!approved_by_admitted(""));
    assert!(!approved_by_admitted(&"a".repeat(256)));
    assert!(!approved_by_admitted("a\tb"));
    let approved = with(route(), APPROVED_BY, json!("pe-0000000000000001"));
    let mut approved = Value::Object(approved);
    approved[APPROVED_AT] = json!("2026-12-17T01:02:03Z");
    let approved = object(approved);
    assert_eq!(judge_values("routes", &approved), Ok(()));
    let refused = judge_saved("routes", &approved).expect_err("typed approval");
    assert_eq!(refused.column.as_deref(), Some(APPROVED_BY));
    assert_eq!(
        judge_values("tools", &object(json!({"approved_at": "yesterday"})))
            .err()
            .and_then(|r| r.column)
            .as_deref(),
        Some(APPROVED_AT)
    );
    assert_eq!(
        judge_saved("settings", &object(json!({"approved_by": "x"}))),
        Ok(())
    );
    assert_eq!(
        approved_at(chrono::DateTime::from_timestamp(1_797_469_323, 900_000_000).unwrap()),
        "2026-12-17T01:02:03Z"
    );
}

/// **The check across tables** finds each pair no `state_output` row
/// holds, and none where every pair is held.
#[test]
fn a_chained_pair_must_name_a_state_output_row() {
    let output = |v: &str, k: &str| {
        (
            format!("[\"{v}\",\"{k}\"]"),
            object(json!({"verb": v, "noun_kind": k, "chains_to": []})),
        )
    };
    let chaining = |pairs: Value| {
        (
            "[\"go\",\"place\"]".to_owned(),
            object(json!({"verb": "go", "noun_kind": "place", "chains_to": pairs})),
        )
    };
    let mut rows = BTreeMap::new();
    rows.insert("state_output".to_owned(), vec![output("saved", "note")]);
    rows.insert(
        "gate_input".to_owned(),
        vec![chaining(json!([{"verb": "saved", "noun_kind": "note"}]))],
    );
    assert_eq!(unchained(&rows), Vec::new());
    rows.insert(
        "model_output".to_owned(),
        vec![chaining(json!([{"verb": "lost", "noun_kind": "note"}]))],
    );
    assert_eq!(
        unchained(&rows),
        vec![Unchained {
            table: "model_output".into(),
            key: "[\"go\",\"place\"]".into(),
            verb: "lost".into(),
            noun_kind: "note".into(),
        }]
    );
}
