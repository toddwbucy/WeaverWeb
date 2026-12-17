//! **The server's checks of the nine tables' rows** (Spec 6.4): the part of
//! the floor's save-time checks a row can be judged by alone, and the one
//! check across tables a person is told of before Install state.
//! WeaverAgent's `state-management-spec-15` states them, sections 1, 3 and
//! 4, as its B1b wrote them (WeaverAgent's act-branch commit
//! `86eab8a1321f6af83fd7d253a289fcb20c1d80f0`), and
//! the agent runs the whole set again at the laying and at load, so these
//! are the page's early word and never the last one:
//!
//! - `routes`: `position` 0 or more; `caller_kind` `uid` or `group`;
//!   `caller` 0 to 4294967295, which every uid and gid lies within; `loop`
//!   a loop's name, `[a-z0-9-]{1,64}`, judged for its form alone until the
//!   operator contract's version 10 lays loops by name.
//! - `gate_input`, `state_output` and `model_output`: `chains_to` a list,
//!   `[]` for none, each member an object of exactly `verb` and
//!   `noun_kind`, each text.
//! - `supervisory`: `conditions` a list of two or three objects of exactly
//!   `side`, `verb` and `noun_kind`, each text, `side` one of the three
//!   behaviour tables and no two on one side.
//! - **An approval** (`routes`, `supervisory` and `tools`): `approved_by`
//!   1 to 255 printable ASCII bytes and `approved_at`
//!   `YYYY-MM-DDTHH:MM:SSZ`, a real time in UTC. **Approval is given by the
//!   Approve press alone**, by a person holding `operator` on the agent,
//!   which writes the row's next version with the source `approve`, the
//!   person's `pe-` identity and the time of the write. A typed or imported
//!   value in either column is refused, so an edit is never an approval and
//!   a file never carries one in. A row of these tables is saved without
//!   its approval, the two columns being the only required ones a save may
//!   leave absent, and Install state sends no row whose head is not an
//!   approval.
//!
//! **What the rules do to rows stored before them** (the repository's rule
//! for a tightened check): a row saved under the older rules loads and
//! shows as stored, and can be edited, approved or removed. A value these
//! checks refuse is said on its row, and Install state refuses while it
//! stands, naming the table and the row; a row whose approval was typed
//! before this rule reads as not approved, since nothing shows who gave it.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::row::RowRefused;

/// The approval's two columns.
pub const APPROVED_BY: &str = "approved_by";
pub const APPROVED_AT: &str = "approved_at";

/// The three tables whose rows carry an approval.
pub const APPROVING: [&str; 3] = ["routes", "supervisory", "tools"];

/// The three behaviour tables, whose rows chain.
pub const BEHAVIOUR: [&str; 3] = ["gate_input", "state_output", "model_output"];

/// Whether `table`'s rows carry an approval.
pub fn approves(table: &str) -> bool {
    APPROVING.contains(&table)
}

/// Whether `column` of `table` is an approval's, which a save leaves
/// absent.
pub fn is_approval_column(table: &str, column: &str) -> bool {
    approves(table) && (column == APPROVED_BY || column == APPROVED_AT)
}

/// **A loop's name**, 1 to 64 bytes of `a` to `z`, `0` to `9` and `-`.
pub fn loop_name_admitted(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

/// **An approval's `approved_by`**, 1 to 255 printable ASCII bytes.
pub fn approved_by_admitted(by: &str) -> bool {
    (1..=255).contains(&by.len()) && by.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// **An approval's `approved_at`**, `YYYY-MM-DDTHH:MM:SSZ`, exactly 20
/// bytes and a real calendar time.
pub fn approved_at_admitted(at: &str) -> bool {
    at.len() == 20
        && at.is_ascii()
        && chrono::NaiveDateTime::parse_from_str(at, "%Y-%m-%dT%H:%M:%SZ")
            .is_ok_and(|t| t.format(APPROVED_AT_FORM).to_string() == at)
}

/// The spelling an approval's time is written in.
pub const APPROVED_AT_FORM: &str = "%Y-%m-%dT%H:%M:%SZ";

/// **The time of an approval**, spelled.
pub fn approved_at(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format(APPROVED_AT_FORM).to_string()
}

fn refused(column: &str, why: impl Into<String>) -> RowRefused {
    RowRefused {
        column: Some(column.to_owned()),
        why: why.into(),
    }
}

/// **A row's values judged by its table's checks**, where the table is one
/// of the nine; any other table's row passes. The row has passed its
/// columns' rules first ([`super::row::judge_object`]).
pub fn judge_values(table: &str, row: &Map<String, Value>) -> Result<(), RowRefused> {
    match table {
        "routes" => routes(row)?,
        "supervisory" => {
            conditions(row)?;
        }
        t if BEHAVIOUR.contains(&t) => {
            chains_to(row)?;
        }
        _ => {}
    }
    if approves(table) {
        if let Some(by) = row.get(APPROVED_BY).and_then(Value::as_str)
            && !approved_by_admitted(by)
        {
            return Err(refused(APPROVED_BY, "holds 1 to 255 printable ASCII bytes"));
        }
        if let Some(at) = row.get(APPROVED_AT).and_then(Value::as_str)
            && !approved_at_admitted(at)
        {
            return Err(refused(
                APPROVED_AT,
                "holds a time in UTC as YYYY-MM-DDTHH:MM:SSZ",
            ));
        }
    }
    Ok(())
}

/// **A row a person saves or imports**: [`judge_values`], and no value in
/// an approval's column, since approval is given by Approve alone.
pub fn judge_saved(table: &str, row: &Map<String, Value>) -> Result<(), RowRefused> {
    for column in [APPROVED_BY, APPROVED_AT] {
        if is_approval_column(table, column) && row.get(column).is_some_and(|v| !v.is_null()) {
            return Err(refused(
                column,
                "is given by Approve on the rows pane, and is never typed or imported",
            ));
        }
    }
    judge_values(table, row)
}

fn routes(row: &Map<String, Value>) -> Result<(), RowRefused> {
    if row
        .get("position")
        .and_then(Value::as_i64)
        .is_some_and(|p| p < 0)
    {
        return Err(refused("position", "holds 0 or more"));
    }
    if let Some(kind) = row.get("caller_kind").and_then(Value::as_str)
        && kind != "uid"
        && kind != "group"
    {
        return Err(refused("caller_kind", "holds uid or group"));
    }
    if row
        .get("caller")
        .and_then(Value::as_i64)
        .is_some_and(|c| u32::try_from(c).is_err())
    {
        return Err(refused("caller", "holds 0 to 4294967295"));
    }
    if let Some(name) = row.get("loop").and_then(Value::as_str)
        && !loop_name_admitted(name)
    {
        return Err(refused(
            "loop",
            "holds a loop's name, 1 to 64 of a to z, 0 to 9 and -",
        ));
    }
    Ok(())
}

/// **A behaviour row's `chains_to`**, read as its `(verb, noun_kind)`
/// pairs, or refused naming the column.
pub fn chains_to(row: &Map<String, Value>) -> Result<Vec<(String, String)>, RowRefused> {
    let bad = || {
        refused(
            "chains_to",
            "holds a list of objects of exactly verb and noun_kind, [] for none",
        )
    };
    let Some(value) = row.get("chains_to") else {
        return Ok(Vec::new());
    };
    let Value::Array(list) = value else {
        return Err(bad());
    };
    list.iter()
        .map(|each| match each {
            Value::Object(pair) if pair.len() == 2 => {
                match (
                    pair.get("verb").and_then(Value::as_str),
                    pair.get("noun_kind").and_then(Value::as_str),
                ) {
                    (Some(verb), Some(kind)) => Ok((verb.to_owned(), kind.to_owned())),
                    _ => Err(bad()),
                }
            }
            _ => Err(bad()),
        })
        .collect()
}

fn conditions(row: &Map<String, Value>) -> Result<(), RowRefused> {
    let bad = || {
        refused(
            "conditions",
            "holds a list of two or three objects of exactly side, verb and noun_kind, \
             side one of gate_input, state_output and model_output, no two on one side",
        )
    };
    let Some(value) = row.get("conditions") else {
        return Ok(());
    };
    let Value::Array(list) = value else {
        return Err(bad());
    };
    if !(2..=3).contains(&list.len()) {
        return Err(bad());
    }
    let mut sides = BTreeSet::new();
    for each in list {
        let Value::Object(condition) = each else {
            return Err(bad());
        };
        let side = condition.get("side").and_then(Value::as_str);
        let fits = condition.len() == 3
            && side.is_some_and(|s| BEHAVIOUR.contains(&s))
            && condition.get("verb").is_some_and(Value::is_string)
            && condition.get("noun_kind").is_some_and(Value::is_string);
        if !fits || !sides.insert(side.unwrap_or_default().to_owned()) {
            return Err(bad());
        }
    }
    Ok(())
}

/// Each table's live rows, by name: each row's key as stored and its
/// object.
pub type KeyedRows = BTreeMap<String, Vec<(String, Map<String, Value>)>>;

/// **A chained pair that names no `state_output` row**: the behaviour
/// table, the row's key as stored, and the pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unchained {
    pub table: String,
    pub key: String,
    pub verb: String,
    pub noun_kind: String,
}

/// **The one check across tables before Install state**: each pair a
/// behaviour row's `chains_to` names is a `state_output` row's key.
/// `rows` holds each table's live rows as `(key, object)`; a row whose
/// `chains_to` does not read is the row check's, and passes here.
pub fn unchained(rows: &KeyedRows) -> Vec<Unchained> {
    let outputs: BTreeSet<(String, String)> = rows
        .get("state_output")
        .into_iter()
        .flatten()
        .filter_map(|(_, row)| {
            Some((
                row.get("verb")?.as_str()?.to_owned(),
                row.get("noun_kind")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    let mut found = Vec::new();
    for table in BEHAVIOUR {
        for (key, row) in rows.get(table).into_iter().flatten() {
            for (verb, noun_kind) in chains_to(row).unwrap_or_default() {
                if !outputs.contains(&(verb.clone(), noun_kind.clone())) {
                    found.push(Unchained {
                        table: table.to_owned(),
                        key: key.clone(),
                        verb,
                        noun_kind,
                    });
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests;
