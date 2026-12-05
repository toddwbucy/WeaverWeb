//! **The app prompts' editors and the mode switch**, on IAM's Claude Code
//! page (Spec 2.16; the operator's rulings of 2026-12-05): Claude Code's
//! mode, app or development, with the switch; and for each mode its app
//! prompt in use in a large field with Save, its earlier versions each with
//! Make current, and Back to the shipped text, for an admin alone. An app
//! prompt is Weaver Web's prose for its own Claude Code (the shipped texts
//! `src/claude/app-prompt.md` and `src/claude/app-prompt-development.md`),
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
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;

use super::admin::{fault, first_of, landed, refused, settled, step_four, writer};
use super::claude_code::Seams;
use crate::claude::config::Mode;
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
            // **A form that does not parse is answered under `no-store`
            // too**, a mode not of the two among them.
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  form: Result<Form<$form>, FormRejection>| {
                let seams = seams.clone();
                async move {
                    no_store(match form {
                        Ok(Form(form)) => $handler(store, &seams, headers, form).await,
                        Err(rejection) => rejection.into_response(),
                    })
                }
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
        .route(SWITCH, post(write!(switch, SwitchForm)))
}

/// **The mode switch's path.**
pub const SWITCH: &str = "/admin/claude-code/mode/switch";

fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

#[derive(Deserialize)]
pub struct SaveForm {
    /// The mode whose app prompt is written.
    mode: Mode,
    text: String,
    /// The version the page read, 0 where none was saved.
    read: i64,
}

#[derive(Deserialize)]
pub struct RestoreForm {
    mode: Mode,
    version: i64,
    read: i64,
}

#[derive(Deserialize)]
pub struct ReadForm {
    mode: Mode,
    read: i64,
}

#[derive(Deserialize)]
pub struct SwitchForm {
    /// The mode switched to.
    mode: Mode,
    /// The switch's version the page read, 0 where none was written.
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
    written(
        store,
        seams,
        headers,
        form.mode,
        Owned::Edited(text),
        form.read,
    )
    .await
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
        form.mode,
        Owned::Restored(form.version),
        form.read,
    )
    .await
}

async fn shipped(store: Store, seams: &Seams, headers: HeaderMap, form: ReadForm) -> Response {
    if form.read < 0 {
        return bad(StatusCode::BAD_REQUEST, NEGATIVE);
    }
    written(store, seams, headers, form.mode, Owned::Shipped, form.read).await
}

/// **The mode switched**, in the admin writes' order: the admin gate with
/// its one refusal record, then the audited switch, which re-checks the
/// session and the grant and the version the page read (stale: 409), and
/// is refused where the mode is already in use (409).
async fn switch(store: Store, seams: &Seams, headers: HeaderMap, form: SwitchForm) -> Response {
    use crate::store::claude_mode::ACTION;
    if form.read < 0 {
        return bad(StatusCode::BAD_REQUEST, NEGATIVE);
    }
    let session = match writer(&store, &seams.policy, &headers, Target::ClaudeMode, ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    step_four(&seams.policy, async move {
        let first = match first_of(&store, &session, Target::ClaudeMode, ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .claude_mode_write(
                &session.person_id,
                session.session_id,
                &first,
                form.mode,
                form.read,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, PAGE)
    })
    .await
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
    mode: Mode,
    write: Owned,
    read: i64,
) -> Response {
    let session = match writer(&store, &seams.policy, &headers, Target::AppPrompt, ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Owned::Restored(version) = write {
        match store.app_prompt_version_stands(mode, version).await {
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
            .app_prompt_write(
                &session.person_id,
                session.session_id,
                &first,
                mode,
                write,
                read,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, PAGE)
    })
    .await
}

/// **The mode switch as the page draws it.**
pub(super) struct ModeView {
    /// The switch's version a write checks it read.
    pub(super) version: i64,
    /// The mode in use, as a word.
    pub(super) mode: &'static str,
    /// The other mode, the one the switch offers.
    pub(super) other: &'static str,
    /// The mode's hue: development warns.
    pub(super) hue: &'static str,
    /// The sentence that says which mode is in use, since when.
    pub(super) said: String,
}

/// **The mode switch's view**, read from the store.
pub(super) async fn mode_view(store: &Store) -> anyhow::Result<ModeView> {
    let in_use = store.claude_mode_in_use().await?;
    let other = match in_use.mode {
        Mode::App => Mode::Development,
        Mode::Development => Mode::App,
    };
    let said = match &in_use.set {
        None => format!(
            "Claude Code is in {} mode, as a fresh install starts: no switch has been made.",
            in_use.mode.word()
        ),
        Some((person, at)) => format!(
            "Claude Code is in {} mode, switched by {} at {}.",
            in_use.mode.word(),
            name(store, person).await?,
            when(*at)
        ),
    };
    Ok(ModeView {
        version: in_use.version,
        mode: in_use.mode.word(),
        other: other.word(),
        hue: match in_use.mode {
            Mode::App => "ok",
            Mode::Development => "warn",
        },
        said,
    })
}

/// **An editor as the page draws it**, one per mode.
pub(super) struct View {
    /// The mode whose app prompt this is, as a word.
    pub(super) mode: &'static str,
    /// Whether this mode is the one in use.
    pub(super) in_use: bool,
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

/// **Each mode's editor**, app first, read from the store.
pub(super) async fn views(store: &Store) -> anyhow::Result<Vec<View>> {
    let in_use = store.claude_mode_in_use().await?.mode;
    let mut views = Vec::with_capacity(2);
    for mode in [Mode::App, Mode::Development] {
        views.push(view(store, mode, mode == in_use).await?);
    }
    Ok(views)
}

/// **The editor of `mode`'s app prompt**, read from the store.
async fn view(store: &Store, mode: Mode, mode_in_use: bool) -> anyhow::Result<View> {
    // **One read for both**: the text in use is the newest version's, so
    // the field and the list never disagree about which is current.
    let versions = store.app_prompt_versions(mode).await?;
    let in_use = crate::store::app_prompt::in_use_of(mode, versions.first());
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
        mode: mode.word(),
        in_use: mode_in_use,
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
