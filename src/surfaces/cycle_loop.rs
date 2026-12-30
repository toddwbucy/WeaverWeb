//! conforms: web-the-loops-text-is-saved-in-place-over-the-head-read
//! conforms: web-a-wire-file-is-refused-past-its-bound-empty-with-a-nul-or-not-utf8
//! conforms: web-only-an-operator-holder-saves-a-loop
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
//! ([`ready`], [`first_and_save`]): the identity's shape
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
//!
//! **The wire file's save, its steps**: the form parsed from its raw bytes
//! ([`parse_save`]), a wire file judged ([`judged`]), the steps before the
//! first record ([`ready`]), the first record and the write
//! ([`first_and_save`]) and the answer from how it landed
//! ([`landed_answer`]). The panes page's wire file, its drafts and objects take
//! them here, and the hooks' door judges a session's
//! file by [`judged`]. They stood in `surfaces::loop_page` until the three
//! old views began to retire (the operator's ruling of 2026-12-18).

use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::post;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_text::{Saved, WIRE_FILE_MOST, action, digest};
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{Seams, fault, not_found, session_of};
use crate::surfaces::unshown::unshown;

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
    /// The characters of its text that do not show, counted.
    pub unshown: Option<String>,
}

/// **The loop editor in the left column.**
pub struct LoopEditor {
    /// The version the form carries: the head's, 0 where none is saved.
    pub version: i32,
    /// The box's text: the head's, or the person's own over a moved head.
    pub text: String,
    /// **The characters of the box's text that do not show**, counted as
    /// the page is drawn.
    pub unshown: Option<String>,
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
                unshown: unshown(&h.text),
                text: h.text,
            }),
        ),
        (Some(mine), None) => (mine, None),
        (None, Some(h)) => (h.text, None),
        (None, None) => (String::new(), None),
    };
    Ok(LoopEditor {
        version,
        unshown: unshown(&text),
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

/// **The bound the save's form is read under** (Spec 6.3): 2 MiB. The
/// largest file the contract admits, in its longest form, is 262,144 line
/// breaks, each one stored byte sent as `%0D%0A`: 1,572,864 bytes of value,
/// with the field names and the largest version beside it. A body past
/// the bound is the framework's 413.
pub const LOOP_FORM_MOST: usize = 2 * 1024 * 1024;

/// The most a version read may be: a Postgres `integer`.
const VERSION_MOST: i64 = i32::MAX as i64;

/// A number with its thousands grouped by commas, as the refusals say it.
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

/// One form value percent-decoded to its bytes, `+` a space; `None` where
/// a `%` is not followed by two hex digits.
pub(crate) fn percent_decoded(raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            b'+' => out.push(b' '),
            b'%' => {
                // **Two hex digits, each checked**: `from_str_radix` takes a
                // leading sign, so `%+5` would decode as the byte 0x05.
                let hex = raw.get(i + 1..i + 3)?;
                if !hex.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                let hex = std::str::from_utf8(hex).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    Some(out)
}

/// What the form must hold, sent by any client.
pub const NOT_THE_FORM: &str =
    "The form is not the loop page's: it carries the text and the version once each.";
/// A carriage return that is not part of a line break.
pub const CARRIAGE_RETURN: &str =
    "The file holds a carriage return that is not part of a line break.";
/// The version's refusal.
pub const NOT_A_VERSION: &str = "The version is not a whole number of at most 2,147,483,647.";

/// **The save's form, parsed with no record** (Spec 6.3): from the raw
/// bytes, each value percent-decoded and then read as UTF-8 strictly, never
/// lossily; each CRLF stored as LF; the text refused empty, past 262,144
/// bytes, holding a NUL or not UTF-8; the version a whole number of at
/// most 2^31 - 1. Each refusal is one sentence.
pub fn parse_save(body: &[u8]) -> Result<(String, i32), String> {
    let (mut text, mut version) = (None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let slot = match name {
            b"text" => &mut text,
            b"version" => &mut version,
            _ => return Err(NOT_THE_FORM.to_owned()),
        };
        if slot.is_some() {
            return Err(NOT_THE_FORM.to_owned());
        }
        *slot = Some(percent_decoded(value).ok_or_else(|| NOT_THE_FORM.to_owned())?);
    }
    let (Some(text), Some(version)) = (text, version) else {
        return Err(NOT_THE_FORM.to_owned());
    };
    let version = version_of(&version)?;
    Ok((judged(text)?, version))
}

/// **A version read**, as a form carries it: a whole number of at most
/// 2^31 - 1, or the version's refusal.
pub(crate) fn version_of(raw: &[u8]) -> Result<i32, String> {
    std::str::from_utf8(raw)
        .ok()
        .filter(|v| !v.is_empty() && v.len() <= 10 && v.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v <= VERSION_MOST)
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| NOT_A_VERSION.to_owned())
}

/// **A wire file judged as a save judges it** (Spec 6.3, 7.4): read as
/// UTF-8 strictly, never lossily; each CRLF stored as LF; refused empty,
/// past 262,144 bytes, holding a NUL, or holding a carriage return left
/// after the fold. A save's text and a draft of Claude Code's are judged
/// here alike. Each refusal is one sentence.
pub fn judged(raw: Vec<u8>) -> Result<String, String> {
    judged_as(raw, WIRE_FILE_MOST, "a wire file")
}

/// **[`judged`], under another bound**: an object's test is judged as a
/// wire file is, within a draft file's 1 MiB (Spec 6.3), its bound named
/// as `kind`'s.
pub fn judged_as(raw: Vec<u8>, most: usize, kind: &str) -> Result<String, String> {
    let text = String::from_utf8(raw).map_err(|_| "The file is not UTF-8.".to_owned())?;
    let text = text.replace("\r\n", "\n");
    if text.is_empty() {
        return Err("The file is empty.".to_owned());
    }
    if text.len() > most {
        return Err(format!(
            "The file is {} bytes; {kind} is at most {}.",
            grouped(text.len()),
            grouped(most)
        ));
    }
    if text.contains('\0') {
        return Err("The file holds a NUL byte.".to_owned());
    }
    // **A carriage return left after the fold is refused, never folded**
    // (the Planner's decision of 2026-11-26): a browser's parser turns a
    // lone one into a line feed in the textarea, so a save with no edit
    // would change the digest.
    if text.contains('\r') {
        return Err(CARRIAGE_RETURN.to_owned());
    }
    Ok(text)
}

/// **A save, ready for its task**: every step before the first record
/// passed (Spec 2.13, 6.3), for the board's wire file and the cycle page's
/// loop editor alike (Spec 6.5, act c).
pub(crate) struct Ready {
    pub(crate) id: AgentId,
    pub(crate) session: super::gate::Session,
    pub(crate) loop_id: String,
    pub(crate) text: String,
    pub(crate) read: i32,
}

/// **A save's steps before its first record**, in the admin writes' one
/// order (Spec 2.13): the identity's shape, then the form, parsed with no
/// record, then the session, then the grant, each refusal one record, then
/// the agent resolved. Each answer it refuses with is the request's.
pub(crate) async fn ready(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    body: &[u8],
) -> Result<Ready, Response> {
    if !is_agent_id(agent) {
        return Err((
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response());
    }
    let (text, read) = match parse_save(body) {
        Ok(parsed) => parsed,
        Err(why) => return Err((StatusCode::BAD_REQUEST, why).into_response()),
    };
    let id: AgentId = agent.parse().map_err(|e| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, &seams.policy, headers).await?;
    let loop_id = store.mint_key("lp").await.map_err(fault)?;
    let said = action(&digest(&text), text.len());
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    // **The grant, before the agent is resolved**: no grant answers as an
    // unknown agent, a grant without `operator` is 403, each one refusal
    // record, so the page is no oracle.
    let roles = store
        .roles_on(&session.person_id, &id)
        .await
        .map_err(fault)?;
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent saves its loop",
        ))
    } else {
        None
    };
    if let Some((status, why)) = refused {
        return Err(
            match store
                .audit_refusal(principal, Target::Loop(&loop_id), &said, why)
                .await
            {
                Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
                Ok(_) => (status, why).into_response(),
                Err(e) => fault(e.context("the refusal could not be recorded")),
            },
        );
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    }
    Ok(Ready {
        id,
        session,
        loop_id,
        text,
        read,
    })
}

/// **A save's first record and its write**, the task's two steps: the
/// first record written, then the version saved over the head read.
pub(crate) async fn first_and_save(
    store: &Store,
    ready: &Ready,
) -> Result<(String, anyhow::Result<Saved>), Response> {
    let first = store
        .loop_save_first(&ready.session.person_id, &ready.loop_id, &ready.text)
        .await
        .map_err(|e| fault(e.context("the first record could not be written")))?;
    let landed = store
        .save_loop(
            ready.session.session_id,
            &ready.session.person_id,
            &ready.id,
            ready.read,
            &ready.loop_id,
            &ready.text,
            &first,
        )
        .await;
    Ok((first, landed))
}

/// **A save's answer from how it landed**, for a save of the form and a
/// draft's alike: the page again where it landed; a `failed` outcome and
/// the refusal where the authority went or the head moved; and **no
/// outcome where the commit's fate is unknown** (Spec 2.13).
pub(crate) async fn landed_answer(
    store: &Store,
    agent: &str,
    first: &str,
    landed: anyhow::Result<Saved>,
) -> Response {
    let unknown = crate::store::commit::outcome_unknown(&landed);
    match landed {
        Ok(Saved::Done { .. }) => (
            StatusCode::SEE_OTHER,
            [(
                header::LOCATION,
                super::loop_page::PANES_PATH.replace("{agent}", agent),
            )],
        )
            .into_response(),
        Ok(Saved::AuthorityGone) => {
            let _ = store.audit_outcome(first, false).await;
            (
                StatusCode::FORBIDDEN,
                "your session or your operator grant ended before the save",
            )
                .into_response()
        }
        Ok(Saved::Stale) => {
            let _ = store.audit_outcome(first, false).await;
            (
                StatusCode::CONFLICT,
                "A newer version was saved since you read the loop; read it again. Nothing was saved.",
            )
                .into_response()
        }
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(first, false).await;
            }
            fault(e)
        }
    }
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
