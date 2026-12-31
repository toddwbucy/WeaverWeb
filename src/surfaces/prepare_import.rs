//! conforms: web-a-csv-import-lands-whole-or-not-at-all
//!
//! **A table's rows imported from one CSV file** (Spec 6.4): `POST
//! /agents/{agent}/prepare/schema/tables/{table}/import`, a plain form of
//! two fields, `csv` (the file's text, read into the field by
//! `prepare_import.js` or pasted) and `staged` (the staged schema version
//! the page showed). Every row of the file is judged by the column rules a
//! person's edit meets ([`crate::schema_file::csv`]); **the file is kept
//! whole or refused whole**, naming the first bad line, so nothing is ever
//! half-loaded. A kept import is one new row version per row it changes,
//! recorded as an import by the person.
//!
//! The write takes the Prepare state page's order (Spec 2.13): the
//! identities and the form checked before any record (400); the session;
//! the grant, with one refusal record (none 404 as an unknown agent, no
//! `seed` 403); every reference resolved by the store with no record (the
//! agent, the staged schema and its table, unknown 404; a staging moved
//! since the page was read 409, naming the version staged now); the file
//! judged with no record (422, naming the line, the column and why); then
//! the import's first record ([`IMPORT`], target the import), the import
//! in one transaction, and its outcome. Kept, it answers 303 back to the
//! table on the schema pane; a refusal past the first record answers its
//! record as failed.

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Redirect, Response};

use crate::schema_file::csv::{CSV_BOUND, CsvRefused, lined_rows_from_csv};
use crate::schema_file::{self, is_identifier};
use crate::state_value::WRITTEN_BOUND;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::state::WRITE_LINE;
use crate::store::state_row::{IMPORT, RowWrote, StateRow};
use crate::store::{AgentId, Store};
use crate::surfaces::prepare::{GONE, NOT_GRANTED};
use crate::surfaces::prompt_box::strict;
use crate::surfaces::reading::{Seams, fault, not_found, session_of};

/// The import's address.
pub const IMPORT_PATH: &str = "/agents/{agent}/prepare/schema/tables/{table}/import";

/// **The most bytes an import's request carries**: a file of
/// [`CSV_BOUND`] posted by the browser's form at its worst, a line break
/// sent as CR LF and percent-encoded (`%0D%0A`), six bytes for the file's
/// one, and the `staged` field and the names beside it. The file's own
/// bound is judged on its decoded text, so a file within it never meets a
/// bare 413.
pub const IMPORT_FORM_MOST: usize = 6 * CSV_BOUND + 4096;

/// The form posted is not the import form, or names a field twice.
pub const NOT_THE_IMPORT_FORM: &str = "The form is not the import form.";
/// No staged schema declares the table asked for.
pub const NO_SUCH_TABLE: &str = "No schema staged for this agent declares a table of that name.";
/// What the form says before the upload is kept.
pub const TRAVELS: &str = "A table travels to the agent in parts of at most 61,440 bytes each, which land together in one Install state run.";
/// Beside every refusal of the file.
pub const NOTHING_IMPORTED: &str = "Nothing was imported.";

/// **The import's route**, merged into the reading surface's, its body
/// bounded at [`IMPORT_FORM_MOST`].
pub fn routes(seams: Seams) -> Router<Store> {
    Router::new().route(
        IMPORT_PATH,
        axum::routing::post(
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  Path((agent, table)): Path<(String, String)>,
                  body: Bytes| {
                let seams = seams.clone();
                async move { import(store, &seams, headers, agent, table, body).await }
            },
        )
        .layer(DefaultBodyLimit::max(IMPORT_FORM_MOST)),
    )
}

/// **The import form as posted**: the file's text and the staged version
/// the page showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub csv: String,
    pub staged: String,
}

/// **The import form**: `csv` and `staged`, each once and nothing else,
/// decoded strictly. **The file's line breaks are taken back to LF**: a
/// browser posts every line break of a textarea as CR LF, so a file read
/// in by the picker would otherwise reach the rows with CR LF inside its
/// quoted cells, and grow a byte a line against the file's bound; as the
/// whole file's text is (`schema_edit`). A lone CR is taken to LF too, as
/// a browser takes it to CR LF, so no text cell holds a CR and a row's form
/// gives its value back byte for byte ([`super::prepare_rows::line_feeds`]).
pub fn parse_import(body: &[u8]) -> Result<Imported, &'static str> {
    let (mut csv, mut staged) = (None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &b""[..]),
        };
        let slot = match strict(key).as_deref() {
            Some("csv") => &mut csv,
            Some("staged") => &mut staged,
            _ => return Err(NOT_THE_IMPORT_FORM),
        };
        if slot.is_some() {
            return Err(NOT_THE_IMPORT_FORM);
        }
        *slot = Some(strict(value).ok_or(NOT_THE_IMPORT_FORM)?);
    }
    match (csv, staged) {
        (Some(csv), Some(staged)) if !staged.is_empty() => Ok(Imported {
            csv: super::prepare_rows::line_feeds(&csv),
            staged,
        }),
        _ => Err(NOT_THE_IMPORT_FORM),
    }
}

/// **The bytes a table spells as it travels**: the compact JSON array of
/// its live rows, each row's spelling as kept.
pub fn spelled_bytes(rows: &[StateRow]) -> usize {
    let values: usize = rows
        .iter()
        .map(|r| r.value.as_deref().map_or(0, str::len))
        .sum();
    2 + values + rows.len().saturating_sub(1)
}

/// **The upload form's values** (`prepare_import_form.html`): the agent,
/// the table, the staged version the page read, and the table's spelled
/// size now against one part's bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportForm {
    pub agent_id: String,
    pub table: String,
    pub staged: String,
    pub travels: &'static str,
    pub size_said: String,
}

impl ImportForm {
    /// The form for `table` of `agent`, under the staged version `staged`,
    /// its live `rows` read.
    pub fn of(agent: &str, table: &str, staged: &str, rows: &[StateRow]) -> ImportForm {
        let bytes = spelled_bytes(rows);
        let count = match rows.len() {
            0 => "The table holds no live row, so it spells".to_owned(),
            1 => "The 1 live row of the table spells".to_owned(),
            n => format!("The {n} live rows of the table spell"),
        };
        ImportForm {
            agent_id: agent.to_owned(),
            table: table.to_owned(),
            staged: staged.to_owned(),
            travels: TRAVELS,
            size_said: format!(
                "{count} {} bytes now, as one compact JSON array, against the {} bytes of one part.",
                grouped(bytes),
                grouped(WRITTEN_BOUND)
            ),
        }
    }
}

/// **The upload form alone**, for a page that draws it in its rows pane
/// (`<section id="rows-pane">`): render it, or include
/// `prepare_import_form.html` with an [`ImportForm`] named `i` in scope.
#[derive(Template)]
#[template(path = "prepare_import_form.html")]
pub struct ImportFormFragment {
    pub i: ImportForm,
}

/// A count with its thousands grouped by commas.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// **An import refused, as a page of its own** (the form posts without
/// htmx): the sentence, the line, the column and why where the file was
/// refused, and the way back to the table.
#[derive(Template)]
#[template(path = "prepare_import_refused.html")]
struct Refused {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    table: String,
    /// The page of rows to go back to: the staged version with the table
    /// selected by its place, where it is known.
    back: String,
    said: String,
    line: Option<usize>,
    column: Option<String>,
    why: Option<String>,
}

/// What the refusal page says.
struct Said {
    said: String,
    line: Option<usize>,
    column: Option<String>,
    why: Option<String>,
}

impl Said {
    fn of_file(refused: CsvRefused) -> Said {
        Said {
            said: format!(
                "The file was refused at line {}. {NOTHING_IMPORTED}",
                refused.line
            ),
            line: Some(refused.line),
            column: refused.column,
            why: Some(refused.why),
        }
    }

    fn moved(now: Option<&str>) -> Said {
        Said {
            said: match now {
                Some(now) => format!(
                    "The schema staged for this agent moved since the page was read: version {now} is staged now. {NOTHING_IMPORTED} Read the page again to import under it."
                ),
                None => format!("No schema is staged for this agent now. {NOTHING_IMPORTED}"),
            },
            line: None,
            column: None,
            why: None,
        }
    }
}

/// **The refusal page at `status`**, never kept by a cache; where the
/// page's chrome cannot be read, its sentence alone.
#[allow(clippy::too_many_arguments)]
async fn refused_page(
    store: &Store,
    person: &str,
    name: String,
    agent: &str,
    table: &str,
    back: String,
    status: StatusCode,
    said: Said,
) -> Response {
    let chrome = async {
        let admin = store.is_admin(person).await?;
        let chrome = super::Chrome::of(store, person).await?;
        Ok::<_, anyhow::Error>((admin, chrome))
    };
    let (admin, chrome) = match chrome.await {
        Ok(read) => read,
        Err(e) => {
            tracing::error!("the import's refusal page's chrome could not be read: {e:#}");
            let words = match (&said.line, &said.column, &said.why) {
                (Some(line), Some(column), Some(why)) => {
                    format!("{} Line {line}, column {column}: {why}", said.said)
                }
                (Some(line), None, Some(why)) => format!("{} Line {line}: {why}", said.said),
                _ => said.said,
            };
            return (status, [(header::CACHE_CONTROL, "no-store")], words).into_response();
        }
    };
    let page = Refused {
        here: "agents",
        who: name,
        admin,
        chrome,
        agent_id: agent.to_owned(),
        table: table.to_owned(),
        back,
        said: said.said,
        line: said.line,
        column: said.column,
        why: said.why,
    };
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The grant on the import, before any reference is resolved**: none
/// answers as an unknown agent, one not carrying `seed` is refused, each
/// with one refusal record naming the import.
async fn granted(
    store: &Store,
    person: &str,
    id: &AgentId,
    import_id: &str,
) -> Result<(), Response> {
    let verbs = store.verbs_on(person, id).await.map_err(fault)?;
    let (status, why) = if verbs.is_empty() {
        (StatusCode::NOT_FOUND, "no grant on the agent")
    } else if !verbs.contains(WRITE_LINE) {
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    } else {
        return Ok(());
    };
    let principal = Principal::Person {
        person_id: person,
        method: PersonMethod::Session,
    };
    Err(
        match store
            .audit_refusal(principal, Target::StateImport(import_id), IMPORT, why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        },
    )
}

/// What the import's write answered, past its first record.
enum Landed {
    Done,
    KeyTwice(usize),
    Moved(Option<String>),
    NoTable,
}

/// **Import a table's rows** (`POST`): see the module's order.
pub async fn import(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    table: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_identifier(&table) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the table asked for is not of its name's shape",
        )
            .into_response();
    }
    let form = match parse_import(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let import_id = match store.mint_key("si").await {
        Ok(import_id) => import_id,
        Err(e) => return fault(e),
    };
    if let Err(answer) = granted(&store, &session.person_id, &id, &import_id).await {
        return answer;
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    let staged = match store.staged_schema(&id).await {
        Ok(Some(staged)) => staged,
        Ok(None) => return (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response(),
        Err(e) => return fault(e),
    };
    let refuse = |back: String, status: StatusCode, said: Said| {
        refused_page(
            &store,
            &session.person_id,
            session.name.clone(),
            &agent,
            &table,
            back,
            status,
            said,
        )
    };
    // **Where the person goes back to**: the page of rows, which shows the
    // version staged; once the table's place in it is read, that version
    // with the table selected, since the page selects a table by its place.
    let page_path = format!("/agents/{agent}/prepare/schema");
    if staged.version.version_id != form.staged {
        return refuse(
            page_path,
            StatusCode::CONFLICT,
            Said::moved(Some(&staged.version.version_id)),
        )
        .await;
    }
    let file = match schema_file::parse_saved(staged.version.text.as_bytes()) {
        Ok(file) => file,
        Err(r) => return fault(anyhow::anyhow!("a staged version does not parse: {r}")),
    };
    let Some(place) = file.tables.iter().position(|t| t.name == table) else {
        return (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response();
    };
    let declared = &file.tables[place];
    let back = format!(
        "{page_path}?version={}&table={place}",
        staged.version.version_id
    );
    let (lines, rows): (Vec<usize>, Vec<_>) =
        match lined_rows_from_csv(declared, file.marks_origin(&table), &form.csv) {
            Ok(lined) => lined.into_iter().unzip(),
            Err(refused) => {
                return refuse(
                    back,
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Said::of_file(refused),
                )
                .await;
            }
        };
    // **At most 16 `group` routes** (Spec 6.4): the live rows the file
    // leaves standing, then the file's in its order; the first past the
    // bound refuses its line. Two writes at once may both pass, and
    // Install state counts again before it sends.
    if table == schema_file::fixed::ROUTES {
        let past = match group_past_bound(&store, &id, &lines, &rows).await {
            Ok(past) => past,
            Err(e) => return fault(e),
        };
        if let Some(line) = past {
            let said = Said::of_file(CsvRefused {
                line,
                column: Some("caller_kind".to_owned()),
                why: schema_file::fixed_rows::GROUP_ROUTES_SAID.to_owned(),
            });
            return refuse(back, StatusCode::UNPROCESSABLE_ENTITY, said).await;
        }
    }
    let key = declared.key.clone();
    let step_store = store.clone();
    let (step_person, step_session) = (session.person_id.clone(), session.session_id);
    let (step_table, judged_by) = (table.clone(), form.staged.clone());
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&step_person, Target::StateImport(&import_id), IMPORT)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .import_state_rows(
                step_session,
                &step_person,
                &id,
                &judged_by,
                &step_table,
                &import_id,
                &rows,
                &first,
            )
            .await;
        let unknown = crate::store::commit::outcome_unknown(&wrote);
        let landed = match wrote {
            Ok(RowWrote::Done(_)) => return Ok(Landed::Done),
            Ok(RowWrote::KeyTwice(n)) => Landed::KeyTwice(n),
            Ok(RowWrote::StagingMoved(now)) => Landed::Moved(now),
            Ok(RowWrote::NoTable) => Landed::NoTable,
            Ok(RowWrote::AuthorityGone) => {
                let _ = store.audit_outcome(&first, false).await;
                return Err((StatusCode::FORBIDDEN, GONE).into_response());
            }
            Ok(other) => {
                let _ = store.audit_outcome(&first, false).await;
                return Err(fault(anyhow::anyhow!("an import answered {other:?}")));
            }
            Err(e) => {
                if !unknown {
                    let _ = store.audit_outcome(&first, false).await;
                }
                return Err(fault(e));
            }
        };
        let _ = store.audit_outcome(&first, false).await;
        Ok(landed)
    })
    .await;
    match stepped {
        Ok(Landed::Done) => Redirect::to(&back).into_response(),
        Ok(Landed::KeyTwice(n)) => {
            let line = lines.get(n).copied().unwrap_or(1);
            let said = Said::of_file(schema_file::csv::key_twice(
                line,
                &key,
                "an earlier line holds",
            ));
            refuse(back, StatusCode::UNPROCESSABLE_ENTITY, said).await
        }
        Ok(Landed::Moved(now)) => {
            refuse(page_path, StatusCode::CONFLICT, Said::moved(now.as_deref())).await
        }
        Ok(Landed::NoTable) => (StatusCode::NOT_FOUND, NO_SUCH_TABLE).into_response(),
        Err(answer) => answer,
    }
}

/// **The line of the first `group` route an import of `routes` would
/// make past the agent's 16**: the table's live `group` rows whose keys
/// the file does not name, then the file's rows at `lines`, in order. The
/// count is advisory, read outside the agent's state lock as a save's is;
/// Install state, which counts again before it sends, is the gate.
async fn group_past_bound(
    store: &Store,
    id: &AgentId,
    lines: &[usize],
    rows: &[crate::schema_file::row::RowValue],
) -> anyhow::Result<Option<usize>> {
    use schema_file::fixed_rows::{GROUP_ROUTES_BOUND, is_group_route};
    type Object = serde_json::Map<String, serde_json::Value>;
    let named: std::collections::HashSet<&str> = rows.iter().map(|r| r.key()).collect();
    let standing = store
        .state_rows(id, schema_file::fixed::ROUTES)
        .await?
        .iter()
        .filter(|r| !named.contains(r.key.as_str()))
        .filter_map(|r| r.value.as_deref())
        .filter_map(|v| serde_json::from_str::<Object>(v).ok())
        .filter(is_group_route)
        .count();
    let mut held = standing;
    for (line, row) in lines.iter().zip(rows) {
        let object: Object = serde_json::from_str(row.spelling())?;
        if is_group_route(&object) {
            held += 1;
            if held > GROUP_ROUTES_BOUND {
                return Ok(Some(*line));
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The import form is read strictly**: each field once, no other,
    /// `staged` not empty.
    ///
    /// Perturbation: keep a `%` not before two hex digits as it stands, in
    /// `prompt_box::strict`, and the file `a%QZb` is imported.
    #[test]
    fn the_import_form_is_read_strictly() {
        assert_eq!(
            parse_import(
                b"csv=id%2Clabel%0D%0A1%2C%22line+one%0D%0Aline+two%22&staged=sv-0000000000000001"
            ),
            Ok(Imported {
                csv: "id,label\n1,\"line one\nline two\"".into(),
                staged: "sv-0000000000000001".into(),
            })
        );
        for refused in [
            &b"csv=a"[..],
            b"staged=sv-1",
            b"csv=a&staged=",
            b"csv=a&staged=sv-1&staged=sv-2",
            b"csv=a&staged=sv-1&other=1",
            b"csv=%FF&staged=sv-1",
            b"csv=a%QZb&staged=sv-1",
        ] {
            assert_eq!(
                parse_import(refused),
                Err(NOT_THE_IMPORT_FORM),
                "{refused:?}"
            );
        }
    }

    /// **The form says how a table travels and its spelled size now.**
    #[test]
    fn the_form_says_the_tables_size() {
        let row = |value: &str| StateRow {
            row_id: "sr-0000000000000001".into(),
            version: 1,
            table_name: "node".into(),
            key: "1".into(),
            value: Some(value.into()),
            sha256: None,
            bytes: None,
            version_id: "sv-0000000000000001".into(),
            source: crate::store::state_row::RowSource::Typed,
            import_id: None,
            person_id: "pe-0000000000000001".into(),
            saved_at: chrono::Utc::now(),
        };
        assert_eq!(spelled_bytes(&[]), 2);
        let rows = [row(r#"{"id":1}"#), row(r#"{"id":22}"#)];
        assert_eq!(spelled_bytes(&rows), r#"[{"id":1},{"id":22}]"#.len());
        let html = ImportFormFragment {
            i: ImportForm::of("ag-0000000000000001", "node", "sv-0000000000000001", &rows),
        }
        .render()
        .unwrap();
        assert!(html.contains(TRAVELS), "{html}");
        assert!(
            html.contains("The 2 live rows of the table spell 20 bytes now, as one compact JSON array, against the 61,440 bytes of one part."),
            "{html}"
        );
        assert!(
            html.contains(
                "action=\"/agents/ag-0000000000000001/prepare/schema/tables/node/import\""
            ),
            "{html}"
        );
        assert!(
            html.contains("<input type=\"hidden\" name=\"staged\" value=\"sv-0000000000000001\">"),
            "{html}"
        );
        assert!(html.contains("name=\"csv\""), "{html}");
        assert!(
            html.contains(
                "<script type=\"module\" src=\"/assets/surfaces/prepare_import.js\"></script>"
            ),
            "{html}"
        );
        assert!(!html.contains("hx-on"), "{html}");
    }
}
