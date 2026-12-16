//! conforms: web-the-selection-fills-the-columns-with-its-rows
//!
//! **The selection fills the columns** (Spec 6.3, 6.4; act 3b, the plan the
//! Planner accepted on 2026-12-15). The page's query is the one selection
//! every column reads, as act 2b built it; this module reads what it asks
//! of the rows Weaver Web keeps for the agent:
//!
//! - **The system prompt** (the Prompts tile, or a step whose tables hold
//!   it): its box in the tables column, loaded through htmx from its own
//!   address (`surfaces::prompt_box`), a plain link drawing it on a page of
//!   its own without script.
//! - **The state entries** (`entries=open`, or `entry=` naming one, or
//!   `entry=new`): their list in the tables column, each entry's key, shape
//!   and head, each a link selecting it; the entry selected opens its box
//!   in the Details column, with its forms (`surfaces::prepare`'s, scoped),
//!   and `entry=new` the declare form. Each form answers in the column
//!   through htmx, the list drawn again beside it out of band; without
//!   script it answers on the database view, which keeps the whole box.
//! - **A staged table's rows** (`rows=<table>`, `row=` naming one, or
//!   `row=new`): its first rows in the tables column, by key, each a link
//!   selecting it; the row selected opens its form and its versions in the
//!   Details column (`surfaces::prepare_rows`'s, scoped), and `row=new` a new
//!   row's form. A landed write answers 303 to this page at the row, a
//!   refusal draws this page again with the fields as typed and the version
//!   read kept.
//! - **Nothing selected**: the whole database, the twelve tables of the
//!   loop and, beside them, what Weaver Web keeps: the system prompt, the
//!   entries' count and each table of the staged schema with its live rows'
//!   count, each a link selecting it.
//!
//! A step or a ring table selected wins over these, and a value of none of
//! these shapes selects nothing. Reading is every grant holder's; a form is
//! drawn only for a person whose grant carries `seed`, and every write
//! checks it again.

use std::collections::HashMap;

use crate::schema_file;
use crate::store::Store;
use crate::store::key::AgentId;

use super::ring::{Held, Selected, member, tables_of};

/// The query member that selects the state entries.
pub const ENTRIES_OPEN: &str = "entries=open";
/// The most rows the tables column lists of a table; the wide view and the
/// Schema tab list more.
pub const ROWS_LISTED: i64 = 200;
/// The most characters a cell of a column's list shows.
pub const CELL_LISTED: usize = 80;
/// The most columns a row's line shows beside its key.
pub const COLUMNS_LISTED: usize = 2;
/// What the Details column's rail says while the selection names no row.
pub const DETAILS_NONE: &str = "Select an entry or a row: its form opens here.";
/// What the entries' list says of itself.
pub const ENTRIES_SAID: &str = "Each entry holds one value of its shape. Select one to read its versions and change it in the Details column.";
/// What a staged table's list says of itself.
pub const ROWS_SAID: &str = "The table's live rows, by key. Select one to read its versions and change it in the Details column.";
/// A table no longer in the staged schema.
pub const NOT_STAGED: &str = "No schema staged for the agent now declares this table, so its rows are listed by key alone and no form is offered. The Schema tab stages one.";

/// **A row picked**: one by its identity, or a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    One(String),
    New,
}

/// **What the selection asks of the rows Weaver Web keeps.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fill {
    None,
    Prompt,
    Entries(Option<Pick>),
    Rows { table: String, row: Option<Pick> },
}

/// **The fill the query asks for**, under the ring's selection, which wins.
pub fn fill_of(query: Option<&str>, selected: Selected) -> Fill {
    let prompts = |tables: &[&'static super::ring::Table]| {
        tables.iter().any(|t| t.held == Held::SystemPrompt)
    };
    match selected {
        Selected::Table(t) if t.held == Held::SystemPrompt => return Fill::Prompt,
        Selected::Step(s) if prompts(&tables_of(s)) => return Fill::Prompt,
        Selected::Table(_) | Selected::Step(_) => return Fill::None,
        Selected::Nothing => {}
    }
    if let Some(entry) = member(query, "entry") {
        return match entry {
            "new" => Fill::Entries(Some(Pick::New)),
            e if crate::store::state_proposal::is_entry_id(e) => {
                Fill::Entries(Some(Pick::One(e.to_owned())))
            }
            _ => Fill::None,
        };
    }
    if member(query, "entries") == Some("open") {
        return Fill::Entries(None);
    }
    if let Some(table) = member(query, "rows").filter(|t| schema_file::is_identifier(t)) {
        let row = match member(query, "row") {
            None => None,
            Some("new") => Some(Pick::New),
            Some(r) if super::prepare_rows::is_row_id(r) => Some(Pick::One(r.to_owned())),
            Some(_) => return Fill::None,
        };
        return Fill::Rows {
            table: table.to_owned(),
            row,
        };
    }
    Fill::None
}

/// The agent page at a query.
pub fn loop_href(agent: &str, query: &str) -> String {
    format!("/agents/{agent}/loop?{query}")
}

/// A value cut to [`CELL_LISTED`] characters on one line, `...` where cut.
fn listed(value: &str) -> String {
    let one = value.replace(['\n', '\r'], " ");
    match one.char_indices().nth(CELL_LISTED) {
        Some((at, _)) => format!("{}...", &one[..at]),
        None => one,
    }
}

/// One entry in the tables column's list.
pub struct EntryLine {
    pub href: String,
    pub key: String,
    pub shape: &'static str,
    pub head: String,
    pub here: bool,
}

/// **The entries' list** (`ring_entries_list.html`, included with this
/// named `l`), in the tables column and again out of band after a write.
pub struct EntriesList {
    pub lines: Vec<EntryLine>,
    pub count_said: String,
    pub said: &'static str,
    pub none: &'static str,
    /// The declare form's address on this page, for a person who may
    /// write, and whether it is the one picked.
    pub new_href: Option<String>,
    pub new_here: bool,
    pub wide_href: Option<String>,
}

/// **The agent's live entries, listed**: each its key, shape and head, cut,
/// read in two reads (an agent declares at most `ENTRIES_MOST`); `here` the
/// entry picked, `Some("")` the declare form, none for neither.
pub async fn entries_list(
    store: &Store,
    agent: &str,
    id: &AgentId,
    may_write: bool,
    here: Option<&str>,
) -> anyhow::Result<EntriesList> {
    let entries = store.state_entries(id).await?;
    let ids: Vec<String> = entries.iter().map(|e| e.entry_id.clone()).collect();
    let heads = store.state_draft_heads(&ids).await?;
    let lines = entries
        .iter()
        .map(|e| EntryLine {
            href: loop_href(agent, &format!("entry={}", e.entry_id)),
            key: e.key.clone(),
            shape: e.shape.word(),
            head: heads
                .get(&e.entry_id)
                .map_or_else(|| "no value".to_owned(), |h| listed(&h.value)),
            here: here == Some(e.entry_id.as_str()),
        })
        .collect::<Vec<_>>();
    Ok(EntriesList {
        count_said: format!(
            "{} of {} live entries.",
            lines.len(),
            crate::state_value::ENTRIES_MOST
        ),
        wide_href: (!lines.is_empty()).then(|| super::wide::entries_href(agent)),
        lines,
        said: ENTRIES_SAID,
        none: super::prepare::NONE_DECLARED,
        new_href: may_write.then(|| loop_href(agent, "entry=new")),
        new_here: here == Some(""),
    })
}

/// One row in the tables column's list.
pub struct RowLine {
    /// The row's link, none where no staged schema declares the table: its
    /// form could not be drawn, so the row is listed by key alone.
    pub href: Option<String>,
    pub cells: Vec<String>,
    pub here: bool,
}

/// **A staged table's rows, listed** (`ring_rows_list.html`, named `l`).
pub struct RowsList {
    pub table: String,
    pub heads: Vec<String>,
    pub lines: Vec<RowLine>,
    pub count_said: String,
    pub more_said: Option<String>,
    pub said: &'static str,
    pub not_staged: Option<&'static str>,
    pub new_href: Option<String>,
    pub new_here: bool,
    pub wide_href: Option<String>,
}

/// **The staged schema's table of that name**, with its place, where one
/// is staged and declares it.
pub async fn staged_table(
    store: &Store,
    id: &AgentId,
    table: &str,
) -> anyhow::Result<Option<(String, usize, schema_file::Table)>> {
    let Some(staged) = store.staged_schema(id).await? else {
        return Ok(None);
    };
    let file = schema_file::parse_saved(staged.version.text.as_bytes())
        .map_err(|r| anyhow::anyhow!("a staged version does not parse: {r}"))?;
    Ok(file
        .tables
        .iter()
        .position(|t| t.name == table)
        .map(|place| {
            (
                staged.version.version_id.clone(),
                place,
                file.tables[place].clone(),
            )
        }))
}

/// **A table of a version posted**: the table at `place` of the schema
/// version `version_id`, where it is named `table`, else none.
pub async fn posted_table(
    store: &Store,
    version_id: &str,
    place: usize,
    table: &str,
) -> anyhow::Result<Option<schema_file::Table>> {
    let Some(version) = store.schema_version(version_id).await? else {
        return Ok(None);
    };
    let file = schema_file::parse_saved(version.text.as_bytes())
        .map_err(|r| anyhow::anyhow!("a saved version does not parse: {r}"))?;
    Ok(file.tables.get(place).filter(|t| t.name == table).cloned())
}

/// **A table's first live rows, listed**: the key, then the first columns
/// the staged schema declares beside it, each cut; none where the table is
/// neither staged nor holds a live row, unless `always` (a refused write's
/// redraw, which keeps what was typed whatever stands now).
#[allow(clippy::too_many_arguments)]
pub async fn rows_list(
    store: &Store,
    agent: &str,
    id: &AgentId,
    table: &str,
    may_write: bool,
    here: Option<&Pick>,
    always: bool,
) -> anyhow::Result<Option<RowsList>> {
    let staged = staged_table(store, id, table).await?;
    let (live, all) = store.state_rows_first(id, table, ROWS_LISTED).await?;
    if staged.is_none() && all == 0 && !always {
        return Ok(None);
    }
    let columns: Vec<String> = staged.as_ref().map_or_else(Vec::new, |(_, _, t)| {
        t.columns
            .iter()
            .filter(|c| !t.key.holds(&c.name))
            .take(COLUMNS_LISTED)
            .map(|c| c.name.clone())
            .collect()
    });
    let mut heads = vec!["Key".to_owned()];
    heads.extend(columns.iter().cloned());
    let lines = live
        .iter()
        .map(|r| {
            let object: serde_json::Map<String, serde_json::Value> =
                serde_json::from_str(r.value.as_deref().unwrap_or("{}")).unwrap_or_default();
            let mut cells = vec![listed(&r.key)];
            cells.extend(columns.iter().map(|c| match object.get(c) {
                None | Some(serde_json::Value::Null) => String::new(),
                Some(serde_json::Value::String(s)) => listed(s),
                Some(v) => listed(&v.to_string()),
            }));
            RowLine {
                href: staged
                    .is_some()
                    .then(|| loop_href(agent, &format!("rows={table}&row={}", r.row_id))),
                cells,
                here: here == Some(&Pick::One(r.row_id.clone())),
            }
        })
        .collect();
    let count_said = match all {
        0 => "The table holds no live row.".to_owned(),
        1 => "The table holds 1 live row.".to_owned(),
        n => format!("The table holds {n} live rows, in the order of their keys."),
    };
    let more_said = (all > ROWS_LISTED).then(|| {
        format!(
            "{} more live rows are not listed here: the first {ROWS_LISTED} are. The wide view and the Schema tab list more.",
            all - ROWS_LISTED
        )
    });
    Ok(Some(RowsList {
        table: table.to_owned(),
        heads,
        lines,
        count_said,
        more_said,
        said: ROWS_SAID,
        not_staged: staged.is_none().then_some(NOT_STAGED),
        new_href: (may_write && staged.is_some())
            .then(|| loop_href(agent, &format!("rows={table}&row=new"))),
        new_here: here == Some(&Pick::New),
        wide_href: (all > 0).then(|| super::wide::rows_href(agent, table)),
    }))
}

/// One line of what Weaver Web keeps, in the whole database.
pub struct KeptLine {
    pub href: String,
    pub what: String,
    pub holds: String,
}

/// **What Weaver Web keeps for the agent**, beside the loop's twelve tables
/// where nothing is selected: the system prompt, the entries' count and each
/// table of the staged schema, or holding live rows, with its count.
pub async fn kept_lines(store: &Store, agent: &str, id: &AgentId) -> anyhow::Result<Vec<KeptLine>> {
    let mut lines = vec![KeptLine {
        href: loop_href(agent, "table=prompts"),
        what: "The system prompt".to_owned(),
        holds: "its box and the save points".to_owned(),
    }];
    let entries = store.state_entries_count(id).await?;
    lines.push(KeptLine {
        href: loop_href(agent, ENTRIES_OPEN),
        what: "The state entries".to_owned(),
        holds: format!(
            "{entries} of {} live entries",
            crate::state_value::ENTRIES_MOST
        ),
    });
    let counts = store.state_row_counts(id).await?;
    let mut tables: Vec<String> = match store.staged_schema(id).await? {
        Some(staged) => schema_file::parse_saved(staged.version.text.as_bytes())
            .map(|f| f.tables.iter().map(|t| t.name.clone()).collect())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    for name in counts.keys() {
        if !tables.contains(name) {
            tables.push(name.clone());
        }
    }
    let counts: HashMap<String, i64> = counts.into_iter().collect();
    for table in tables {
        let n = counts.get(&table).copied().unwrap_or(0);
        lines.push(KeptLine {
            href: loop_href(agent, &format!("rows={table}")),
            holds: match n {
                1 => "1 live row".to_owned(),
                n => format!("{n} live rows"),
            },
            what: format!("The table {table}"),
        });
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::ring::selected_of;

    fn fill(query: &str) -> Fill {
        fill_of(Some(query), selected_of(Some(query)))
    }

    /// **The query's fill**: a step or a ring table wins, the Prompts tile
    /// and the Prompt step fill the system prompt, and a value of none of
    /// the shapes selects nothing.
    #[test]
    fn the_query_names_what_fills_the_columns() {
        assert_eq!(fill("table=prompts"), Fill::Prompt);
        assert_eq!(fill("step=prompt"), Fill::Prompt);
        assert_eq!(fill("step=classin"), Fill::None);
        assert_eq!(fill("table=scratch"), Fill::None);
        assert_eq!(fill("entries=open"), Fill::Entries(None));
        assert_eq!(fill("entry=new"), Fill::Entries(Some(Pick::New)));
        assert_eq!(fill("entry=nope"), Fill::None);
        assert_eq!(
            fill("rows=node"),
            Fill::Rows {
                table: "node".to_owned(),
                row: None
            }
        );
        assert_eq!(
            fill("rows=node&row=new"),
            Fill::Rows {
                table: "node".to_owned(),
                row: Some(Pick::New)
            }
        );
        assert_eq!(fill("rows=node&row=x"), Fill::None);
        assert_eq!(fill("rows=no%20de"), Fill::None);
        assert_eq!(
            fill("table=prompts&rows=node"),
            Fill::Prompt,
            "a table wins"
        );
        assert_eq!(fill(""), Fill::None);
    }

    /// A cell of a list is one line, cut at its characters.
    #[test]
    fn a_listed_cell_is_one_line_cut_at_its_characters() {
        assert_eq!(listed("a\nb"), "a b");
        let long = "e\u{301}".repeat(CELL_LISTED);
        let cut = listed(&long);
        assert!(cut.ends_with("..."));
        assert_eq!(cut.chars().count(), CELL_LISTED + 3);
    }
}
