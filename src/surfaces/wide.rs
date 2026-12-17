//! conforms: web-a-table-opens-wide
//!
//! **A table opens wide** (Spec 6.3, act 3a; the Planner's ruling of
//! 2026-12-15): whatever has rows now opens in a wide, centred view of its
//! own, for long rows: the agent's state entries, and each table of the
//! staged schema that holds live rows. The tables column links them where
//! nothing is selected, and the database links them beside its entries and
//! its rows. The behaviour tables open the same way once they exist.
//!
//! The view is the agent page's address with `wide=entries`, or
//! `wide=rows&of=<table>`: the same grant check as every reading page,
//! nothing written, every value escaped as the page draws it. A member
//! named twice is read at its first, as the ring's are; a view of no table
//! the agent's rows stand in is 404.

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::store::{AgentId, Store};
use crate::surfaces::prepare::author_words;
use crate::surfaces::reading::{Seams, fault, not_found, readable};
use crate::surfaces::setup::{RailStep, agent_rail};

/// The longest value head a cell draws, in characters; the rest is cut and
/// said, since the database view holds the whole value.
pub const CELL_MOST: usize = 160;

/// What the entries' view says of itself.
pub const ENTRIES_SAID: &str = "Every state entry the agent declares, one row each, its head's value cut at 160 characters. The database view holds each whole value and its versions.";
/// What a table's view says of itself.
pub const ROWS_SAID: &str = "Every live row of this table, one row each, in the order of their keys, each value cut at 160 characters. The Schema tab holds each row whole and its versions.";
/// **The most rows a table's view lists**, the first in the order of their
/// keys; the view says how many more there are (the Planner's review of
/// #454). The entries need no bound of their own: an agent declares at most
/// `ENTRIES_MOST` live entries, and their heads and authors are read in
/// one read each.
pub const ROWS_MOST: i64 = 500;

/// The entries' view where none is declared.
pub const NO_ENTRIES: &str = "The agent declares no state entry yet.";

/// **The view a query names.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wide {
    Entries,
    Rows(String),
}

/// The value of the query's member `name`, its first.
fn member<'q>(query: &'q str, name: &str) -> Option<&'q str> {
    query
        .split('&')
        .find_map(|m| m.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
}

/// **Whether the query opens a wide view**, and which: none where it names
/// no `wide`; `Err` where it names one this module does not draw.
pub fn wide_of(query: Option<&str>) -> Option<Result<Wide, ()>> {
    let query = query?;
    let wide = member(query, "wide")?;
    Some(match wide {
        "entries" => Ok(Wide::Entries),
        "rows" => match member(query, "of") {
            Some(table) if crate::schema_file::is_identifier(table) => {
                Ok(Wide::Rows(table.to_owned()))
            }
            _ => Err(()),
        },
        _ => Err(()),
    })
}

/// The entries' wide view's address.
pub fn entries_href(agent: &str) -> String {
    format!("/agents/{agent}/loop?wide=entries")
}

/// A table's wide view's address.
pub fn rows_href(agent: &str, table: &str) -> String {
    format!("/agents/{agent}/loop?wide=rows&of={table}")
}

/// A value cut to [`CELL_MOST`] characters, said where cut.
fn cell(value: &str) -> String {
    match value.char_indices().nth(CELL_MOST) {
        Some((at, _)) => format!("{} (cut)", &value[..at]),
        None => value.to_owned(),
    }
}

/// A row's column's value as the view draws it: a string as written, a
/// null or a missing one empty, anything else its compact spelling.
fn column_value(value: Option<&serde_json::Value>) -> String {
    match value {
        None | Some(serde_json::Value::Null) => String::new(),
        Some(serde_json::Value::String(s)) => cell(s),
        Some(other) => cell(&other.to_string()),
    }
}

#[derive(Template)]
#[template(path = "ring_wide.html")]
struct WidePage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    name: String,
    label: String,
    roles: String,
    steps: Vec<RailStep>,
    title: String,
    said: &'static str,
    none: &'static str,
    heads: Vec<String>,
    rows: Vec<Vec<String>>,
    more: Option<String>,
    database_href: String,
}

/// **The wide view** for every grant holder, as every reading page is.
pub(crate) async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    wide: Result<Wide, ()>,
) -> Response {
    let (session, id, roles) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let Ok(wide) = wide else {
        return not_found();
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let drawn = match &wide {
        Wide::Entries => entries(&store, &id).await,
        Wide::Rows(table) => rows(&store, &id, table).await,
    };
    let (title, said, none, heads, rows, more) = match drawn {
        Ok(Some(drawn)) => drawn,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let read = async {
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
        let setup = if admin {
            store.setup_of_agent(id.as_str()).await?
        } else {
            None
        };
        Ok::<_, anyhow::Error>((admin, chrome, setup))
    };
    let (admin, chrome, setup) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let page = WidePage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        name: row.name.clone(),
        label: format!("{}/{}", row.r#box, row.name),
        roles: roles.join(", "),
        steps: setup.as_ref().map(agent_rail).unwrap_or_default(),
        title,
        said,
        none,
        heads,
        rows,
        more,
        database_href: crate::surfaces::prepare::database_href(&agent),
        agent_id: agent,
    };
    match page.render() {
        Ok(html) => (
            StatusCode::OK,
            [(header::CACHE_CONTROL, "no-store")],
            Html(html),
        )
            .into_response(),
        Err(e) => fault(e),
    }
}

type Drawn = (
    String,
    &'static str,
    &'static str,
    Vec<String>,
    Vec<Vec<String>>,
    Option<String>,
);

/// **The entries, one row each**: its key, shape, sentence, version, head
/// and value head, and who saved it when.
async fn entries(store: &Store, id: &AgentId) -> anyhow::Result<Option<Drawn>> {
    let heads = [
        "Key", "Shape", "Sentence", "Version", "Head", "Value", "Saved by", "At",
    ];
    let listed = store.state_entries(id).await?;
    let ids: Vec<String> = listed.iter().map(|e| e.entry_id.clone()).collect();
    let drafts = store.state_draft_heads(&ids).await?;
    let mut authors: std::collections::HashMap<String, String> = Default::default();
    let mut rows = Vec::new();
    for entry in listed {
        let head = drafts.get(&entry.entry_id);
        let by = match authors.get(&entry.person_id) {
            Some(by) => by.clone(),
            None => {
                let by = author_words(store.author(Some(&entry.person_id)).await?);
                authors.insert(entry.person_id.clone(), by.clone());
                by
            }
        };
        rows.push(vec![
            entry.key.clone(),
            entry.shape.word().to_owned(),
            entry.sentence.clone(),
            entry.version.to_string(),
            head.map_or("none".to_owned(), |h| h.version.to_string()),
            head.map_or(String::new(), |h| cell(&h.value)),
            by,
            entry.saved_at.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
        ]);
    }
    Ok(Some((
        "State entries".to_owned(),
        ENTRIES_SAID,
        NO_ENTRIES,
        heads.map(str::to_owned).to_vec(),
        rows,
        None,
    )))
}

/// **A table's live rows, one row each**: its key, each column the staged
/// schema declares in its order (else the rows' own, by name), its version
/// and when it was saved. None where the agent's rows stand in no table of
/// that name.
async fn rows(store: &Store, id: &AgentId, table: &str) -> anyhow::Result<Option<Drawn>> {
    if !store
        .state_tables_with_rows(id)
        .await?
        .iter()
        .any(|t| t == table)
    {
        return Ok(None);
    }
    let (live, all) = store.state_rows_first(id, table, ROWS_MOST).await?;
    let objects: Vec<serde_json::Map<String, serde_json::Value>> = live
        .iter()
        .map(|r| serde_json::from_str(r.value.as_deref().unwrap_or("{}")).unwrap_or_default())
        .collect();
    let declared: Option<Vec<String>> = match store.staged_schema(id).await? {
        Some(staged) => crate::schema_file::parse_saved(staged.version.text.as_bytes())
            .ok()
            .and_then(|file| {
                file.table(table)
                    .map(|t| t.columns.iter().map(|c| c.name.clone()).collect())
            }),
        None => None,
    };
    let columns = declared.unwrap_or_else(|| {
        let mut names: Vec<String> = objects.iter().flat_map(|o| o.keys().cloned()).collect();
        names.sort();
        names.dedup();
        names
    });
    let mut heads = vec!["Key".to_owned()];
    heads.extend(columns.iter().cloned());
    heads.extend(["Version".to_owned(), "At".to_owned()]);
    let rows = live
        .iter()
        .zip(&objects)
        .map(|(r, object)| {
            let mut cells = vec![cell(&r.key)];
            cells.extend(columns.iter().map(|c| column_value(object.get(c))));
            cells.push(r.version.to_string());
            cells.push(r.saved_at.format("%Y-%m-%d %H:%M:%S UTC").to_string());
            cells
        })
        .collect();
    let more = (all > ROWS_MOST).then(|| {
        format!(
            "{} more live rows are not listed: the first {ROWS_MOST} are.",
            all - ROWS_MOST
        )
    });
    Ok(Some((
        format!("Rows of {table}"),
        ROWS_SAID,
        "",
        heads,
        rows,
        more,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The query names the view**: entries, or a table's rows by an
    /// identifier; a member named twice is read at its first; anything
    /// else is no view this module draws.
    #[test]
    fn the_query_names_the_view() {
        assert_eq!(wide_of(None), None);
        assert_eq!(wide_of(Some("step=classin")), None);
        assert_eq!(wide_of(Some("wide=entries")), Some(Ok(Wide::Entries)));
        assert_eq!(
            wide_of(Some("wide=rows&of=grader_runs")),
            Some(Ok(Wide::Rows("grader_runs".to_owned())))
        );
        assert_eq!(wide_of(Some("wide=rows&of=Grader")), Some(Err(())));
        assert_eq!(wide_of(Some("wide=rows")), Some(Err(())));
        assert_eq!(wide_of(Some("wide=nope")), Some(Err(())));
        assert_eq!(wide_of(Some("wide=nope&wide=entries")), Some(Err(())));
        assert_eq!(
            wide_of(Some("wide=rows&of=a&of=%3Cb%3E")),
            Some(Ok(Wide::Rows("a".to_owned())))
        );
    }

    /// **A cell is cut at its bound and says so.**
    #[test]
    fn a_cell_is_cut_at_its_bound_and_says_so() {
        let long = "x".repeat(CELL_MOST + 5);
        assert_eq!(cell(&long), format!("{} (cut)", "x".repeat(CELL_MOST)));
        assert_eq!(cell("short"), "short");
        assert_eq!(column_value(None), "");
        assert_eq!(column_value(Some(&serde_json::json!(null))), "");
        assert_eq!(column_value(Some(&serde_json::json!("a b"))), "a b");
        assert_eq!(column_value(Some(&serde_json::json!(3))), "3");
    }
}
