//! conforms: web-a-changed-row-is-said-with-its-old-and-its-new

use serde_json::{Value, json};

use super::*;
use crate::link::admin_service::sha256_hex;

/// Each column as its name, its old value and its new.
fn columns(row: &RowChange) -> Vec<(&str, Option<&str>, Option<&str>)> {
    row.columns
        .iter()
        .map(|c| (c.name.as_str(), c.was.as_deref(), c.now.as_deref()))
        .collect()
}

/// WeaverAgent's own spelling of the three, a note's.
fn record(before: Value) -> Value {
    json!({ "table": "notes", "write": "change_note",
        "values": { "id": 7, "note": "In the drawer.", "about": null, "turn": "r-1/t-1",
            "at": "2026-12-29T00:00:00Z", "origin": "loop" },
        "before": before, "origin": "loop" })
}

/// **What a row was and what it was to be** (Spec 6.6): an added row's
/// values, a removed row's old ones, and of a change what stayed, first, and
/// then what moved with both. The columns the harness fills are left out, and
/// so is an empty one of a row added or removed. Another kind is no row.
///
/// Perturbations (each measured 2026-12-29): show the filled columns; take a
/// change's old value where it did not move; leave out what a write did not
/// take; each fails here.
#[test]
fn a_rows_old_and_new_are_read() {
    let before = json!({ "id": 7, "note": "Under the mat.", "about": "the key",
        "turn": "r-1/t-0", "at": "2026-12-28T00:00:00Z", "origin": "person" });
    let read = |kind| RowChange::read(kind, &record(before.clone()), Came::Landed).unwrap();
    assert_eq!(
        columns(&read("state.append")),
        [
            ("id", None, Some("7")),
            ("note", None, Some("In the drawer."))
        ]
    );
    assert_eq!(
        columns(&read("state.change")),
        [
            ("id", None, Some("7")),
            ("about", Some("the key"), Some("nothing")),
            ("note", Some("Under the mat."), Some("In the drawer.")),
        ]
    );
    assert_eq!(
        columns(&read("state.remove")),
        [
            ("about", Some("the key"), None),
            ("id", Some("7"), None),
            ("note", Some("Under the mat."), None),
        ]
    );
    // A write that takes the key and one column alone.
    let part = json!({ "table": "tasks", "values": { "id": 2, "done": true },
        "before": { "id": 2, "title": "The lemon tree", "done": false, "note": null } });
    let row = RowChange::read("state.change", &part, Came::Landed).unwrap();
    assert_eq!(
        columns(&row),
        [
            ("id", None, Some("2")),
            ("title", None, Some("The lemon tree")),
            ("done", Some("false"), Some("true")),
        ]
    );
    assert!(RowChange::read("state.write", &record(before), Came::Landed).is_none());

    let long = "\u{e9}".repeat(VALUE_MOST + 1);
    let of = json!({ "table": "notes", "values": { "note": long, "none": "" } });
    let row = RowChange::read("state.append", &of, Came::Landed).unwrap();
    let cut = format!(
        "{} [cut: the whole stands in the trace]",
        "\u{e9}".repeat(VALUE_MOST)
    );
    assert_eq!(
        columns(&row),
        [
            ("none", None, Some("an empty text")),
            ("note", None, Some(cut.as_str()))
        ]
    );
}

/// **A row is said changed only where its ask says it landed**, in each form
/// the ask's value takes, a digest beside long arguments among them.
///
/// Perturbation (measured 2026-12-29): read an ask with no value as landed,
/// and a change nobody knows of is said as done.
#[test]
fn a_change_is_said_as_done_only_where_it_landed() {
    let digest = |text: &str| json!({ "value_sha256": sha256_hex(text.as_bytes()) });
    for (ask, came, said) in [
        (
            json!({ "value": { "landed": true } }),
            Came::Landed,
            "Removed a row from notes.",
        ),
        (
            digest(r#"{"landed":true}"#),
            Came::Landed,
            "Removed a row from notes.",
        ),
        (
            json!({ "value": { "refused": "landing-refused" } }),
            Came::Refused,
            "Asked to remove a row from notes. It was refused, and nothing changed.",
        ),
        (
            digest(r#"{"refused":"landing-refused"}"#),
            Came::Refused,
            "Asked to remove a row from notes. It was refused, and nothing changed.",
        ),
        (
            json!({ "value": null }),
            Came::Unknown,
            "Asked to remove a row from notes. The trace does not say whether it was done.",
        ),
        (
            digest("null"),
            Came::Unknown,
            "Asked to remove a row from notes. The trace does not say whether it was done.",
        ),
        (
            json!({}),
            Came::Unknown,
            "Asked to remove a row from notes. The trace does not say whether it was done.",
        ),
    ] {
        assert_eq!(Came::of(&ask), came, "{ask}");
        let row = RowChange::read("state.remove", &record(json!({})), came).unwrap();
        assert_eq!(row.sentence(), said);
    }
    let of = |kind| {
        RowChange::read(kind, &record(json!({})), Came::Landed)
            .unwrap()
            .sentence()
    };
    assert_eq!(of("state.append"), "Added a row to notes.");
    assert_eq!(of("state.change"), "Changed a row of notes.");
    let named = json!({ "written": { "run": "r", "sequence": 12 } });
    assert_eq!((written(&named), written(&json!({}))), (Some(12), None));
}
