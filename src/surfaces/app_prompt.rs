//! **The app prompt's editor**, on IAM's Claude Code page (Spec 2.16; the
//! operator's ruling of 2026-12-05): the app prompt in use in a large field
//! with Save, its earlier versions each with Make current, and Back to the
//! shipped text, for an admin alone. The app prompt is Weaver Web's prose
//! for its own Claude Code (`src/claude/app-prompt.md`, the shipped text),
//! distinct from an agent's system prompt, which the agent keeps.
//!
//! **Every write takes the admin writes' order** (Spec 2.13): the form
//! parsed (a text of 1 byte to `run::APP_PROMPT_BOUND`, with no NUL; a
//! version never under 1), then the admin gate with its one refusal record,
//! then a restore's version resolved by the store (unknown: 404, no
//! record), then the audited write, which re-checks the session and the
//! grant and the version the page read (stale: 409). A text's line breaks
//! are kept as line feeds, whatever the browser sent.

use axum::Router;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;

use super::admin::{fault, first_of, landed, refused, settled, step_four, writer};
use super::claude_code::Seams;
use crate::claude::run::APP_PROMPT_BOUND;
use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::app_prompt::{ACTION, VERSIONS_LISTED, Write};
use crate::store::audit::Target;
use crate::store::identity::Author;

/// Where every write lands: IAM's Claude Code page, at the editor.
const PAGE: &str = "/admin/claude-code";

/// **The bound in words**, as a refusal says it.
pub fn too_large(bytes: usize) -> String {
    format!(
        "The app prompt is at most {APP_PROMPT_BOUND} bytes (64 KiB), the room a run keeps for it beside its message (64 KiB) and its context (1 MiB); this text is {bytes} bytes. Nothing was saved."
    )
}

/// What an empty save is told.
pub const EMPTY: &str = "The app prompt is never empty. To run under the shipped text, use Back to the shipped text. Nothing was saved.";

/// What a text holding a NUL is told.
pub const NUL: &str = "The app prompt holds no NUL character. Nothing was saved.";

pub(super) fn routes(seams: Seams) -> Router<Store> {
    macro_rules! write {
        ($handler:ident, $form:ty) => {{
            let seams = seams.clone();
            move |State(store): State<Store>, headers: HeaderMap, Form(form): Form<$form>| {
                let seams = seams.clone();
                async move { no_store($handler(store, &seams, headers, form).await) }
            }
        }};
    }
    Router::new()
        .route(
            "/admin/claude-code/app-prompt",
            post(write!(save, SaveForm)),
        )
        .route(
            "/admin/claude-code/app-prompt/restore",
            post(write!(restore, RestoreForm)),
        )
        .route(
            "/admin/claude-code/app-prompt/shipped",
            post(write!(shipped, ReadForm)),
        )
}

fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

#[derive(Deserialize)]
pub struct SaveForm {
    text: String,
    /// The version the page read, 0 where none was saved.
    read: i64,
}

#[derive(Deserialize)]
pub struct RestoreForm {
    version: i64,
    read: i64,
}

#[derive(Deserialize)]
pub struct ReadForm {
    read: i64,
}

fn bad(status: StatusCode, why: impl Into<String>) -> Response {
    (status, why.into()).into_response()
}

const NEGATIVE: &str = "a version read is never negative";

async fn save(store: Store, seams: &Seams, headers: HeaderMap, form: SaveForm) -> Response {
    let text = form.text.replace("\r\n", "\n");
    if text.is_empty() {
        return bad(StatusCode::BAD_REQUEST, EMPTY);
    }
    if text.len() > APP_PROMPT_BOUND {
        return bad(StatusCode::PAYLOAD_TOO_LARGE, too_large(text.len()));
    }
    if text.contains('\0') {
        return bad(StatusCode::BAD_REQUEST, NUL);
    }
    if form.read < 0 {
        return bad(StatusCode::BAD_REQUEST, NEGATIVE);
    }
    written(store, seams, headers, Owned::Edited(text), form.read).await
}

async fn restore(store: Store, seams: &Seams, headers: HeaderMap, form: RestoreForm) -> Response {
    if form.version < 1 {
        return bad(StatusCode::BAD_REQUEST, "a version is 1 or more");
    }
    if form.read < 0 {
        return bad(StatusCode::BAD_REQUEST, NEGATIVE);
    }
    written(
        store,
        seams,
        headers,
        Owned::Restored(form.version),
        form.read,
    )
    .await
}

async fn shipped(store: Store, seams: &Seams, headers: HeaderMap, form: ReadForm) -> Response {
    if form.read < 0 {
        return bad(StatusCode::BAD_REQUEST, NEGATIVE);
    }
    written(store, seams, headers, Owned::Shipped, form.read).await
}

/// A write as the task that makes it holds it.
enum Owned {
    Edited(String),
    Restored(i64),
    Shipped,
}

/// **The write, in the admin writes' order**, after its form was parsed.
async fn written(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    write: Owned,
    read: i64,
) -> Response {
    let session = match writer(&store, &seams.policy, &headers, Target::AppPrompt, ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Owned::Restored(version) = write {
        match store.app_prompt_version_stands(version).await {
            Ok(true) => {}
            Ok(false) => return refused(&Refusal::NoSuchAppPrompt),
            Err(e) => return fault(e),
        }
    }
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::AppPrompt, ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let write = match &write {
            Owned::Edited(text) => Write::Edited(text),
            Owned::Restored(version) => Write::Restored(*version),
            Owned::Shipped => Write::Shipped,
        };
        let written = store
            .app_prompt_write(&session.person_id, session.session_id, &first, write, read)
            .await;
        settled(&store, &first, &written).await;
        landed(written, PAGE)
    })
    .await
}

/// **The editor as the page draws it.**
pub(super) struct View {
    /// The version a write checks it read.
    pub(super) version: i64,
    pub(super) text: String,
    pub(super) sha256: String,
    pub(super) bytes: usize,
    pub(super) bound: usize,
    pub(super) shipped: bool,
    /// The sentence that says which text is in use.
    pub(super) said: String,
    pub(super) rows: Vec<Row>,
    pub(super) listed: i64,
}

/// One earlier version, as the page lists it.
pub(super) struct Row {
    pub(super) version: i64,
    pub(super) said: String,
    pub(super) who: String,
    pub(super) when: String,
    pub(super) sha256: String,
    pub(super) bytes: String,
    pub(super) text: Option<String>,
    pub(super) current: bool,
}

fn when(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

async fn name(store: &Store, person_id: &str) -> anyhow::Result<String> {
    Ok(match store.author(Some(person_id)).await? {
        Author::Person { name, .. } => name,
        Author::Claim(claim) => claim,
        Author::Absent => "nobody named".to_owned(),
    })
}

/// **The editor's view**, read from the store.
pub(super) async fn view(store: &Store) -> anyhow::Result<View> {
    let in_use = store.app_prompt_in_use().await?;
    let versions = store.app_prompt_versions().await?;
    let mut rows = Vec::with_capacity(versions.len());
    for v in versions {
        let said = match (v.source.as_str(), v.restored_from) {
            ("restored", Some(from)) => format!("version {from} made current again"),
            ("shipped", _) => "back to the shipped text".to_owned(),
            _ => "edited and saved".to_owned(),
        };
        rows.push(Row {
            version: v.version,
            said,
            who: name(store, &v.person_id).await?,
            when: when(v.saved_at),
            sha256: v
                .sha256
                .as_deref()
                .map(|s| s.get(..12).unwrap_or(s).to_owned())
                .unwrap_or_else(|| "the release's".to_owned()),
            bytes: v
                .bytes
                .map(|b| format!("{b} bytes"))
                .unwrap_or_else(|| "the release's".to_owned()),
            text: v.text,
            current: v.version == in_use.version,
        });
    }
    let said = match (in_use.shipped, rows.first()) {
        (true, None) => {
            "The shipped text of this release is in use: no version has been saved.".to_owned()
        }
        (true, Some(row)) => format!(
            "The shipped text of this release is in use, since version {}, chosen by {} at {}.",
            row.version, row.who, row.when
        ),
        (false, Some(row)) => format!(
            "Version {} is in use, saved by {} at {}.",
            row.version, row.who, row.when
        ),
        (false, None) => "A saved version is in use.".to_owned(),
    };
    Ok(View {
        version: in_use.version,
        bytes: in_use.text.len(),
        text: in_use.text,
        sha256: in_use.sha256,
        bound: APP_PROMPT_BOUND,
        shipped: in_use.shipped,
        said,
        rows,
        listed: VERSIONS_LISTED,
    })
}
