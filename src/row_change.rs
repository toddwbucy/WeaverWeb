//! conforms: web-a-changed-row-is-said-with-its-old-and-its-new
//!
//! **A row the agent's loop added, changed or removed** (Spec 6.6), as its
//! trace holds it: the `state.append`, `state.change` or `state.remove` the
//! harness wrote before the change ran, and what came of it, which its
//! `change_state` ask names (`weaver-trace-Spec` section 3 at WeaverAgent's
//! `60c253e3`). Nothing here asks the agent: a page says what the record
//! says.
//!
//! A row's values are a turn's text, so no type that holds one derives
//! `Debug`.

use serde_json::{Map, Value};

use crate::link::admin_service::sha256_hex;

/// The columns the harness fills in a prepared write, which say when and by
/// what a row was written and nothing of what the loop asked.
const FILLED: [&str; 3] = ["at", "origin", "turn"];
/// The most characters of one value a page draws.
const VALUE_MOST: usize = 400;
/// The most rows of one turn a page draws.
pub const ROWS_MOST: usize = 20;

/// What a record asks of its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Did {
    Add,
    Change,
    Remove,
}

impl Did {
    /// The kind's, none for any other kind.
    pub fn of(kind: &str) -> Option<Did> {
        match kind {
            "state.append" => Some(Did::Add),
            "state.change" => Some(Did::Change),
            "state.remove" => Some(Did::Remove),
            _ => None,
        }
    }

    /// "add a row to notes", as it was asked.
    pub fn asked(self, table: &str) -> String {
        match self {
            Did::Add => format!("add a row to {table}"),
            Did::Change => format!("change a row of {table}"),
            Did::Remove => format!("remove a row from {table}"),
        }
    }
}

/// **What came of a change**, on its `change_state` ask alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Came {
    Landed,
    Refused,
    /// The agent did not learn it, or the record holds no such ask.
    Unknown,
}

impl Came {
    /// The ask's value, or the digest that stands for it beside long
    /// arguments.
    pub fn of(ask: &Value) -> Came {
        if let Some(value) = ask.get("value") {
            return match (value.get("landed"), value.get("refused")) {
                (Some(Value::Bool(true)), _) => Came::Landed,
                (_, Some(_)) => Came::Refused,
                _ => Came::Unknown,
            };
        }
        let digest = ask.get("value_sha256").and_then(Value::as_str);
        let is = |text: &str| digest == Some(sha256_hex(text.as_bytes()).as_str());
        if is(r#"{"landed":true}"#) {
            Came::Landed
        } else if is(r#"{"refused":"landing-refused"}"#) {
            Came::Refused
        } else {
            Came::Unknown
        }
    }
}

/// **The sequence of the record a `change_state` ask is of**, none where the
/// change was refused before a record of it stood.
pub fn written(ask: &Value) -> Option<u64> {
    sequence(ask.get("written")?.get("sequence")?)
}

/// A sequence, which the trace spells as a string.
pub fn sequence(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

/// One column: what it held and what it was to hold, one of them none where
/// the row was added or removed or the column stayed as it was.
pub struct Column {
    pub name: String,
    pub was: Option<String>,
    pub now: Option<String>,
}

impl Column {
    /// Both its old value and its new one stand.
    pub fn moved(&self) -> bool {
        self.was.is_some() && self.now.is_some()
    }

    /// The one value where one stands.
    pub fn only(&self) -> &str {
        self.now.as_deref().or(self.was.as_deref()).unwrap_or("")
    }
}

/// One row, as one record holds it.
pub struct RowChange {
    pub did: Did,
    pub came: Came,
    pub table: String,
    /// Those that stayed, which say which row it is, then those that moved.
    pub columns: Vec<Column>,
}

impl RowChange {
    /// The record `payload` of `kind`; none where it is no such record.
    pub fn read(kind: &str, payload: &Value, came: Came) -> Option<RowChange> {
        let did = Did::of(kind)?;
        let object = |name: &str| payload.get(name).and_then(Value::as_object);
        let none = Map::new();
        let values = object("values").unwrap_or(&none);
        let before = object("before").unwrap_or(&none);
        let own = |(name, _): &(&String, &Value)| !FILLED.contains(&name.as_str());
        let held = |(name, value): (&String, &Value)| {
            (!value.is_null()).then(|| (name.clone(), said(value)))
        };
        let mut columns: Vec<Column> = match did {
            Did::Add => values
                .iter()
                .filter(own)
                .filter_map(held)
                .map(|(name, now)| Column {
                    name,
                    was: None,
                    now: Some(now),
                })
                .collect(),
            Did::Remove => before
                .iter()
                .filter(own)
                .filter_map(held)
                .map(|(name, was)| Column {
                    name,
                    was: Some(was),
                    now: None,
                })
                .collect(),
            // The old row is whole, and a write may take a few of its columns.
            Did::Change => {
                let left = before
                    .iter()
                    .filter(|(name, _)| !values.contains_key(*name));
                let stayed = left.chain(
                    values
                        .iter()
                        .filter(|(name, now)| before.get(*name).is_none_or(|was| was == *now)),
                );
                let moved = values
                    .iter()
                    .filter_map(|(name, now)| Some((name, before.get(name)?, now)))
                    .filter(|(name, was, now)| was != now && own(&(name, now)))
                    .map(|(name, was, now)| Column {
                        name: name.clone(),
                        was: Some(said(was)),
                        now: Some(said(now)),
                    });
                let stayed = stayed
                    .filter(own)
                    .filter_map(held)
                    .map(|(name, now)| Column {
                        name,
                        was: None,
                        now: Some(now),
                    });
                stayed.chain(moved).collect()
            }
        };
        columns.sort_by(|a, b| (a.moved(), &a.name).cmp(&(b.moved(), &b.name)));
        let table = payload.get("table").and_then(Value::as_str);
        Some(RowChange {
            did,
            came,
            table: table
                .unwrap_or("a table the trace does not name")
                .to_owned(),
            columns,
        })
    }

    pub fn landed(&self) -> bool {
        self.came == Came::Landed
    }

    /// **What was done, in one sentence**, and never that a row changed
    /// where the record does not say so.
    pub fn sentence(&self) -> String {
        let table = &self.table;
        match (self.came, self.did) {
            (Came::Landed, Did::Add) => format!("Added a row to {table}."),
            (Came::Landed, Did::Change) => format!("Changed a row of {table}."),
            (Came::Landed, Did::Remove) => format!("Removed a row from {table}."),
            (Came::Refused, did) => format!(
                "Asked to {}. It was refused, and nothing changed.",
                did.asked(table)
            ),
            (Came::Unknown, did) => format!(
                "Asked to {}. The trace does not say whether it was done.",
                did.asked(table)
            ),
        }
    }
}

/// A value in words, cut where it is long.
fn said(value: &Value) -> String {
    let text = match value {
        Value::Null => return "nothing".to_owned(),
        Value::String(text) if text.is_empty() => return "an empty text".to_owned(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    };
    match text.char_indices().nth(VALUE_MOST) {
        Some((end, _)) => format!("{} [cut: the whole stands in the trace]", &text[..end]),
        None => text,
    }
}

#[cfg(test)]
mod tests;
