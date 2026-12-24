//! conforms: web-the-loops-text-is-saved-in-place-over-the-head-read
//!
//! **The loop's text, edited in place** (Spec 6.5, act c, face 1; the
//! operator's ruling 1 of 2026-12-18 and word of 2026-12-22). Opening the
//! loop in the left column (`open=loop`) draws a text box over the saved
//! head of the agent's loop (migration `0042`) with Save, and the newest
//! versions with who saved each and when. Drawing it asks nothing and
//! writes nothing. For a person without `operator` on the agent the box is
//! read only and Save is drawn disabled with its reason, never hidden.
//!
//! `POST /agents/{agent}/cycle/loop` is the wire file's save (Spec 6.3) in
//! the admin writes' one order, its steps the board's own
//! (`loop_page::ready`, `loop_page::first_and_save`): the identity's shape
//! and the form (400, no record), the session, the grant (none: as an
//! unknown agent; no `operator`: 403; each one refusal record), the agent
//! resolved, then the first record and the save in a task the request
//! cannot cut. A save lands back on the column (303). **A save over a moved
//! head is refused 409 and draws the page again** with the head now
//! standing beside the person's text, the box holding their text over the
//! new head, so nothing typed is lost. The text enters no record; the
//! records name its digest and byte count. A save writes Weaver Web's store
//! and reaches no agent: the laid loops' install (act d) lays the version
//! it names.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;

use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};
use crate::surfaces::loop_page::{LOOP_FORM_MOST, first_and_save, landed_answer, ready};
use crate::surfaces::reading::Seams;

/// The save's path.
pub const SAVE_PATH: &str = "/agents/{agent}/cycle/loop";

/// **How many versions the column lists**, the newest first.
pub const VERSIONS_LISTED: i64 = 10;

/// **What Save does**, said beside it (Spec 6.5: every form says which of
/// two acts it is).
pub const SAVE_SAID: &str = "Save writes the next version to Weaver Web's store and reaches no agent. The laid loops install a saved version by name.";

/// **Save, disabled**, for a person without `operator` on the agent.
pub const NOT_IN_ROLES: &str = "not in your roles";

/// **A save over a moved head**, said on the page drawn again at 409.
pub const MOVED: &str = "A newer version was saved since you read the loop. It stands below, and your text is kept in the box over it. Nothing was saved.";

/// **No version saved yet.**
pub const NONE_SAVED: &str = "No version of the loop is saved for this agent yet.";

/// **Who last wrote the head's file, where the server does not know it**
/// (Spec 2.17).
pub const WRITER_UNKNOWN: &str = "writer unknown";

/// **The grammar**, said under the box.
pub const GRAMMAR: &str = "The grammar is the agent's side's: one UTF-8 Python file of at most 262,144 bytes defining on_turn(board, text). Weaver Web keeps the text and judges its bytes alone.";

/// **The version that moved the head**, and its text.
pub struct Standing {
    pub said: String,
    pub text: String,
}

/// **The loop editor in the left column.**
pub struct LoopEditor {
    /// The version the form carries: the head's, 0 where none is saved.
    pub version: i32,
    /// The box's text: the head's, or the person's own over a moved head.
    pub text: String,
    /// The person holds `operator` on the agent: the box is a form.
    pub operator: bool,
    pub why: &'static str,
    /// The head said, or that none is saved.
    pub head: String,
    /// The newest versions, each said with who saved it and when.
    pub versions: Vec<String>,
    /// **Who last wrote the file a hooks save read the head from** (Spec
    /// 2.17), where the head was saved through the hooks; none for a head
    /// saved here.
    pub writer: Option<String>,
    /// Drawn at 409: the head now standing.
    pub standing: Option<Standing>,
    pub moved: &'static str,
    pub save_said: &'static str,
    pub grammar: &'static str,
}

/// A version's line.
fn said(
    version: i32,
    bytes: i32,
    sha256: &str,
    by: &str,
    at: chrono::DateTime<chrono::Utc>,
) -> String {
    format!(
        "Version {version}, saved {} by {by}: {bytes} bytes, sha256 {sha256}",
        at.format("%Y-%m-%d %H:%M:%S UTC")
    )
}

/// A version saved through the hooks' door, its line: the session and
/// the turn said as the session's claims, and the file it was read from.
fn said_by_hooks(
    version: i32,
    bytes: i32,
    sha256: &str,
    by: &str,
    at: chrono::DateTime<chrono::Utc>,
    save: &crate::store::hooks::HooksLoopSave,
) -> String {
    format!(
        "Version {version}, saved {} by {by} through the hooks (session {}, turn {}, as the session claims them), read from {}: {bytes} bytes, sha256 {sha256}",
        at.format("%Y-%m-%d %H:%M:%S UTC"),
        save.session,
        save.turn,
        save.path
    )
}

/// **Who last wrote the bytes at a hooks save's path**, by the server's
/// own records alone (Spec 2.17): the latest of a person's save on the
/// draft page, a column turn's files and a hooks turn's listing, each
/// matched by the path and the digest; [`WRITER_UNKNOWN`] where none names
/// them.
async fn file_writer(
    store: &Store,
    id: &AgentId,
    path: &str,
    sha256: &str,
) -> anyhow::Result<String> {
    use crate::store::draft_write::LastWriter;
    let when = |at: chrono::DateTime<chrono::Utc>| at.format("%Y-%m-%d %H:%M:%S UTC").to_string();
    let known = match store.draft_last_writer(id, path, sha256).await? {
        LastWriter::Person { name, at } => Some((
            at,
            format!("saved on the draft page by {name}, {}", when(at)),
        )),
        LastWriter::Turn { sequence, at } => Some((
            at,
            format!("written by Claude Code's turn {sequence}, {}", when(at)),
        )),
        LastWriter::Running { .. } | LastWriter::Outside => None,
    };
    let hooks = store.hooks_wrote(id, path, sha256).await?.map(|h| {
        (
            h.at,
            format!(
                "written in a hooks turn of {}'s session {} (the session's claim), listed {}",
                h.name,
                h.session,
                when(h.at)
            ),
        )
    });
    let latest = match (known, hooks) {
        (Some(a), Some(b)) => {
            if b.0 >= a.0 {
                b.1
            } else {
                a.1
            }
        }
        (Some(a), None) | (None, Some(a)) => a.1,
        (None, None) => return Ok(WRITER_UNKNOWN.to_owned()),
    };
    // **The match is by content** (the Planner's rider of 2026-12-24):
    // where other records name the same path and digest, the latest is
    // shown and the others are counted, since none of them proves who
    // wrote the file.
    let others = store
        .writers_matched(id, path, sha256)
        .await?
        .saturating_sub(1);
    Ok(match others {
        0 => latest,
        n => format!(
            "{latest}; {n} other record{} name{} this path with the same content, and the latest is shown, since a writer is matched by the file's digest and not proven",
            if n == 1 { "" } else { "s" },
            if n == 1 { "s" } else { "" },
        ),
    })
}

/// **The editor, read for the column** (drawing it asks nothing). `mine`
/// is the person's text where their save met a moved head: the box then
/// holds it over the head now standing, which is drawn beside it.
pub async fn editor(
    store: &Store,
    id: &AgentId,
    roles: &[String],
    mine: Option<String>,
) -> anyhow::Result<LoopEditor> {
    let head = store.loop_head(id).await?;
    let listed = store.loop_versions(id, VERSIONS_LISTED).await?;
    let mut ids: Vec<String> = listed.iter().map(|v| v.loop_id.clone()).collect();
    if let Some(h) = &head {
        ids.push(h.loop_id.clone());
    }
    let by_hooks = store.hooks_loop_saves(id, &ids).await?;
    let line = |loop_id: &str,
                version: i32,
                bytes: i32,
                sha256: &str,
                by: &str,
                at: chrono::DateTime<chrono::Utc>| match by_hooks.get(loop_id) {
        Some(save) => said_by_hooks(version, bytes, sha256, by, at, save),
        None => said(version, bytes, sha256, by, at),
    };
    let versions = listed
        .iter()
        .map(|v| {
            line(
                &v.loop_id,
                v.version,
                v.bytes,
                &v.sha256,
                &v.saved_by,
                v.saved_at,
            )
        })
        .collect();
    let operator = roles.iter().any(|r| r == "operator");
    let head_said = head
        .as_ref()
        .map(|h| {
            line(
                &h.loop_id,
                h.version,
                h.bytes,
                &h.sha256,
                &h.saved_by,
                h.saved_at,
            )
        })
        .unwrap_or_else(|| NONE_SAVED.to_owned());
    let writer = match head
        .as_ref()
        .and_then(|h| by_hooks.get(&h.loop_id).map(|s| (h, s)))
    {
        Some((h, save)) => Some(format!(
            "The file {} the head was read from: {}.",
            save.path,
            file_writer(store, id, &save.path, &h.sha256).await?
        )),
        None => None,
    };
    let version = head.as_ref().map_or(0, |h| h.version);
    let (text, standing) = match (mine, head) {
        (Some(mine), Some(h)) => (
            mine,
            Some(Standing {
                said: head_said.clone(),
                text: h.text,
            }),
        ),
        (Some(mine), None) => (mine, None),
        (None, Some(h)) => (h.text, None),
        (None, None) => (String::new(), None),
    };
    Ok(LoopEditor {
        version,
        text,
        operator,
        why: NOT_IN_ROLES,
        head: head_said,
        versions,
        writer,
        standing,
        moved: MOVED,
        save_said: SAVE_SAID,
        grammar: GRAMMAR,
    })
}

/// The editor's route, taking the reading surface's seams.
pub fn routes(seams: Seams) -> Router<Store> {
    Router::new().route(
        SAVE_PATH,
        post(
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  Path(agent): Path<String>,
                  body: Bytes| {
                let seams = seams.clone();
                async move { save(store, &seams, headers, agent, body).await }
            },
        )
        .layer(DefaultBodyLimit::max(LOOP_FORM_MOST)),
    )
}

/// How the save's task ended, where it is the editor's to answer.
enum Landed {
    Done,
    /// The head moved: the person's text, to draw again.
    Moved(String),
}

/// **The save**, the board's steps, landing on the column.
async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let ready = match ready(&store, seams, &headers, &agent, &body).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    let task_store = store.clone();
    let task_agent = agent.clone();
    // **From its first record to its outcome in a task the request cannot
    // cut, bounded until its COMMIT is sent** (Spec 2.13), as the board's
    // save runs.
    let landed = super::admin::step_four_with(&seams.policy, async move {
        let store = task_store;
        let (first, landed) = first_and_save(&store, &ready).await?;
        match landed {
            Ok(Saved::Done { .. }) => Ok(Landed::Done),
            Ok(Saved::Stale) => {
                let _ = store.audit_outcome(&first, false).await;
                Ok(Landed::Moved(ready.text))
            }
            other => Err(landed_answer(&store, &task_agent, &first, other).await),
        }
    })
    .await;
    match landed {
        Ok(Landed::Done) => (
            StatusCode::SEE_OTHER,
            [(header::LOCATION, format!("/agents/{agent}/cycle?open=loop"))],
        )
            .into_response(),
        Ok(Landed::Moved(mine)) => {
            let drawn = super::cycle::page_with(
                store,
                seams,
                headers,
                agent,
                super::cycle::CycleQuery::opening("loop"),
                Some(mine),
            )
            .await;
            if drawn.status().is_success() {
                (StatusCode::CONFLICT, drawn).into_response()
            } else {
                drawn
            }
        }
        Err(answer) => answer,
    }
}
