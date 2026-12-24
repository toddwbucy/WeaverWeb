//! conforms: web-a-draft-is-saved-as-a-loop-only-as-a-saved-version
//!
//! **A draft of Claude Code's becomes a loop only as a saved version**
//! (Spec 7.4, 2.16): `POST /agents/{agent}/loop/draft` reads a file of the
//! drafts folder through `weaver-claude`'s `read` ask and saves it as the
//! agent's next version, judged as the Loop page judges a save
//! ([`super::cycle_loop::judged`]): UTF-8, no NUL, at most 262,144 bytes.
//! Its digest is the console's own, computed here from the bytes read, and
//! never one the service named.
//!
//! **Mounted with Claude Code's asks and nowhere else** ([`routes`], from
//! [`super::claude_code::routes`]), so while the switch is off the path
//! answers 404 and nothing is dialed.
//!
//! **Its order** is the save's, then the ask's, then the save's again:
//! 1. the agent's identity and the form parsed, with no record (400);
//! 2. the session;
//! 3. the grant on the agent, as a save reads it: none answers as an
//!    unknown agent (404), one without `operator` is 403, each one refusal
//!    record, before the agent is resolved, so the path is no oracle;
//! 4. the agent resolved (404);
//! 5. the `read` ask, through Claude Code's ask core
//!    ([`super::claude_code::asked_then`]): the admin gate, the ask's
//!    first record and row, the service dialed and the ask's outcome;
//! 6. the file judged as a save, a refusal saving nothing;
//! 7. the save, its first record naming the digest, the size and the ask
//!    that read the draft (`store::loop_text::draft_action`), whose row
//!    names the draft's path, landing only where the version the person
//!    read is still the head, as every save does.
//!
//! Reading the draft and saving it are two acts and two records: the read
//! is `ok` where the service answered with the file, whatever the save
//! then makes of it.

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use base64::Engine;

use crate::claude::asks::{Answer, Ask, ConsoleAsk};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_text::{DRAFT_REFUSED_ACTION, digest, draft_action};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::claude_code::{Seams, asked_then};
use crate::surfaces::cycle_loop::{judged, landed_answer, percent_decoded, version_of};
use crate::surfaces::gate::Session;
use crate::surfaces::reading::{not_found, session_of};

/// The path a draft is saved through.
pub const DRAFT_PATH: &str = "/agents/{agent}/loop/draft";

/// The form's refusal: not exactly one `draft` and one `version`.
pub const NOT_THE_DRAFT_FORM: &str =
    "The form names one draft, a path of the drafts folder, and the version you read.";

/// The longest path a draft's form may carry: the `read` ask's own bound.
const PATH_MOST: usize = 4096;

pub(super) fn routes(seams: Seams) -> Router<Store> {
    Router::new().route(
        DRAFT_PATH,
        post(
            move |State(store): State<Store>,
                  Path(agent): Path<String>,
                  headers: HeaderMap,
                  body: Bytes| {
                let seams = seams.clone();
                async move { draft(store, &seams, headers, agent, body).await }
            },
        ),
    )
}

/// **The draft's form, parsed with no record**: one `draft`, a path of the
/// drafts folder, UTF-8, not empty, at most 4096 bytes; and one `version`,
/// the head the person read, as a save's form carries it.
pub fn parse_draft(body: &[u8]) -> Result<(String, i32), String> {
    let (mut path, mut version) = (None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let slot = match name {
            b"draft" => &mut path,
            b"version" => &mut version,
            _ => return Err(NOT_THE_DRAFT_FORM.to_owned()),
        };
        if slot.is_some() {
            return Err(NOT_THE_DRAFT_FORM.to_owned());
        }
        *slot = Some(percent_decoded(value).ok_or_else(|| NOT_THE_DRAFT_FORM.to_owned())?);
    }
    let (Some(path), Some(version)) = (path, version) else {
        return Err(NOT_THE_DRAFT_FORM.to_owned());
    };
    let version = version_of(&version)?;
    let path = String::from_utf8(path)
        .ok()
        .filter(|p| !p.is_empty() && p.len() <= PATH_MOST)
        .ok_or_else(|| NOT_THE_DRAFT_FORM.to_owned())?;
    Ok((path, version))
}

async fn draft(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let (path, read) = match parse_draft(&body) {
        Ok(parsed) => parsed,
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
    let loop_id = match store.mint_key("lp").await {
        Ok(loop_id) => loop_id,
        Err(e) => return fault(e),
    };
    // **The grant, before the agent is resolved**, as a save reads it.
    let roles = match store.roles_on(&session.person_id, &id).await {
        Ok(roles) => roles,
        Err(e) => return fault(e),
    };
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
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        return match store
            .audit_refusal(principal, Target::Loop(&loop_id), DRAFT_REFUSED_ACTION, why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    // **The draft is read from the agent's folder**, where the agent's
    // conversation writes (child 5d).
    let ask = ConsoleAsk::Claude(Ask::Read {
        path,
        agent: Some(id.as_str().to_owned()),
    });
    let saving = store.clone();
    asked_then(
        store,
        seams,
        &headers,
        ask,
        move |session, ask_id, answer| {
            Box::pin(async move {
                saved_from(saving, session, agent, id, read, loop_id, ask_id, answer).await
            })
        },
    )
    .await
}

/// **What the read answered, saved as a version**: the file's bytes
/// judged as a save's, then the save, its record naming the ask.
#[allow(clippy::too_many_arguments)]
async fn saved_from(
    store: Store,
    session: Session,
    agent: String,
    id: AgentId,
    read: i32,
    loop_id: String,
    ask_id: String,
    answer: Answer,
) -> Response {
    let raw = match answer {
        Answer::File { bytes, .. } => {
            match base64::engine::general_purpose::STANDARD.decode(bytes.as_bytes()) {
                Ok(raw) => raw,
                Err(_) => {
                    return (
                        StatusCode::BAD_GATEWAY,
                        "Claude Code's service answered the draft in a form that is not base64. Nothing was saved.",
                    )
                        .into_response();
                }
            }
        }
        Answer::Refused { word, message } => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!(
                    "Claude Code's service refused to read the draft ({word}): {message} Nothing was saved."
                ),
            )
                .into_response();
        }
        _ => {
            return (
                StatusCode::BAD_GATEWAY,
                "Claude Code's service answered the read with no file. Nothing was saved.",
            )
                .into_response();
        }
    };
    let text = match judged(raw) {
        Ok(text) => text,
        Err(why) => {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("{why} Nothing was saved."),
            )
                .into_response();
        }
    };
    let said = draft_action(&digest(&text), text.len(), &ask_id);
    let first = match store
        .loop_save_first_as(&session.person_id, &loop_id, &said)
        .await
    {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    let landed = store
        .save_loop(
            session.session_id,
            &session.person_id,
            &id,
            read,
            &loop_id,
            &text,
            &first,
        )
        .await;
    landed_answer(&store, &agent, &first, landed).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The form names one draft and one version, each once.**
    #[test]
    fn the_draft_form_names_one_draft_and_the_version_read() {
        assert_eq!(
            parse_draft(b"draft=board.py&version=3"),
            Ok(("board.py".to_owned(), 3))
        );
        assert_eq!(
            parse_draft(b"draft=wires%2Fa%20b.py&version=0"),
            Ok(("wires/a b.py".to_owned(), 0))
        );
        for body in [
            &b"draft=board.py"[..],
            b"version=1",
            b"draft=&version=1",
            b"draft=a.py&draft=b.py&version=1",
            b"draft=a.py&version=1&text=x",
            b"draft=%FF&version=1",
        ] {
            assert_eq!(
                parse_draft(body),
                Err(NOT_THE_DRAFT_FORM.to_owned()),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        assert!(parse_draft(b"draft=a.py&version=x").is_err());
        let long = format!("draft={}&version=1", "a".repeat(PATH_MOST + 1));
        assert_eq!(
            parse_draft(long.as_bytes()),
            Err(NOT_THE_DRAFT_FORM.to_owned())
        );
    }
}
