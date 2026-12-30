//! conforms: web-a-loop-is-assembled-from-the-heads-named-each-passed
//!
//! **Assemble and save** (Spec 6.3; the checkpoint's act C4):
//! `POST /agents/{agent}/loop/assemble` builds the one loop file from the
//! heads of the objects the form names, in its order, and saves it as the
//! agent's next version with its record of the object versions that made
//! it (`Store::save_assembled`). It asks nothing of any service, so it
//! stands whatever Claude Code's switch says. Its order is a loop save's:
//! 1. the agent's identity and the form parsed with no record (400): the
//!    version of the loop read, and the objects' names, one a line or
//!    split by spaces, 1 to 64, each once and of a name's shape;
//! 2. the session, then a loop identity minted;
//! 3. the grant, before the agent is resolved: none answers as an unknown
//!    agent (404), one without `operator` is 403, each one refusal record
//!    naming the loop with the action `loop save assembled`;
//! 4. the agent resolved (404);
//! 5. in the save's bounded step: a name whose step is removed from the
//!    drawing refused (422, CodeRabbit on #370), each name resolved to its
//!    object's head (an unknown name 422), each head's last pass read (a head with none
//!    422, naming it), the file assembled (its refusal 422), then the first
//!    record naming the file's digest and the object versions, and the
//!    save, answered as a loop save is: 303 to the page, stale 409,
//!    authority gone 403. The record's trigger checks every pass again.

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_assembly::{OBJECTS_MOST, assemble, assembled_action};
use crate::store::loop_object::check_name;
use crate::store::loop_text::digest;
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::cycle_loop::{landed_answer, percent_decoded, version_of};
use crate::surfaces::reading::{Seams, not_found, session_of};

/// The path a loop is assembled through.
pub const ASSEMBLE_PATH: &str = "/agents/{agent}/loop/assemble";

/// The action a refusal before assembly names: the file is not yet built.
pub const ASSEMBLE_REFUSED_ACTION: &str = "loop save assembled";

/// The form's refusal: not exactly its two fields, each once.
pub const NOT_THE_ASSEMBLE_FORM: &str =
    "The form names the version of the loop you read and the objects in order, each once.";

/// **The form, parsed with no record**: the version read and the names in
/// order.
pub fn parse_assemble(body: &[u8]) -> Result<(i32, Vec<String>), String> {
    let (mut version, mut order) = (None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let slot = match name {
            b"version" => &mut version,
            b"order" => &mut order,
            _ => return Err(NOT_THE_ASSEMBLE_FORM.to_owned()),
        };
        if slot.is_some() {
            return Err(NOT_THE_ASSEMBLE_FORM.to_owned());
        }
        let decoded = percent_decoded(value).ok_or_else(|| NOT_THE_ASSEMBLE_FORM.to_owned())?;
        *slot = Some(String::from_utf8(decoded).map_err(|_| NOT_THE_ASSEMBLE_FORM.to_owned())?);
    }
    let (Some(version), Some(order)) = (version, order) else {
        return Err(NOT_THE_ASSEMBLE_FORM.to_owned());
    };
    let version = version_of(version.as_bytes())?;
    let names: Vec<String> = order.split_whitespace().map(str::to_owned).collect();
    if names.is_empty() || names.len() > OBJECTS_MOST {
        return Err(format!(
            "A loop is assembled from 1 to {OBJECTS_MOST} objects; {} were named.",
            names.len()
        ));
    }
    for (n, name) in names.iter().enumerate() {
        check_name(name).map_err(|e| e.0)?;
        if names[..n].contains(name) {
            return Err(format!(
                "The object {name} is named twice; a loop calls each object once."
            ));
        }
    }
    Ok((version, names))
}

fn unassembled(why: impl std::fmt::Display) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{why} Nothing was saved."),
    )
        .into_response()
}

pub(crate) async fn assemble_and_save(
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
    let (read, names) = match parse_assemble(&body) {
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
            .audit_refusal(
                principal,
                Target::Loop(&loop_id),
                ASSEMBLE_REFUSED_ACTION,
                why,
            )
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
    super::admin::step_four(&seams.policy, async move {
        let heads = match store.object_heads(&id).await {
            Ok(heads) => heads,
            Err(e) => return fault(e),
        };
        // **A removed step is never assembled** (CodeRabbit on #370): its
        // object stands, and the removal an earlier drawing recorded keeps
        // it out of the next loop.
        let removed = match store.removed_steps(&id).await {
            Ok(removed) => removed,
            Err(e) => return fault(e),
        };
        let mut parts = Vec::with_capacity(names.len());
        for name in &names {
            if removed.contains(name) {
                return unassembled(format!(
                    "The step {name} was removed from an earlier drawing, so it is not assembled; a whole loop can be saved as a wire file."
                ));
            }
            let Some(head) = heads.iter().find(|h| &h.name == name) else {
                return unassembled(format!("No object of this agent is named {name}."));
            };
            match store.object_tested(&head.object_id).await {
                Ok((_, Some(_))) => {}
                Ok((_, None)) => {
                    return unassembled(format!(
                        "The object {name} version {} has no passed test; test it before it is assembled.",
                        head.version
                    ));
                }
                Err(e) => return fault(e),
            }
            parts.push(head.clone());
        }
        let file = match assemble(&parts) {
            Ok(file) => file,
            Err(why) => return unassembled(why.0),
        };
        let objects: Vec<String> = parts.iter().map(|p| p.object_id.clone()).collect();
        let first = match store
            .loop_save_first_as(
                &session.person_id,
                &loop_id,
                &assembled_action(&digest(&file), file.len(), &objects),
            )
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let landed = store
            .save_assembled(
                session.session_id,
                &session.person_id,
                &id,
                read,
                &loop_id,
                &file,
                &objects,
                &first,
            )
            .await;
        landed_answer(&store, &agent, &first, landed).await
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The form names the version read and the objects in order**, one a
    /// line or split by spaces, each once and of a name's shape.
    #[test]
    fn the_assemble_form_is_parsed() {
        assert_eq!(
            parse_assemble(b"version=3&order=check_room%0D%0Aput_turn").unwrap(),
            (3, vec!["check_room".to_owned(), "put_turn".to_owned()])
        );
        assert_eq!(
            parse_assemble(b"order=put_turn&version=0").unwrap(),
            (0, vec!["put_turn".to_owned()])
        );
        for bad in [
            &b"version=0&order="[..],
            b"version=0&order=put_turn+put_turn",
            b"version=0&order=on_turn",
            b"version=0&order=Put",
            b"version=x&order=put_turn",
            b"version=0",
            b"version=0&order=a&order=b",
            b"version=0&order=a&text=b",
        ] {
            assert!(
                parse_assemble(bad).is_err(),
                "{}",
                String::from_utf8_lossy(bad)
            );
        }
    }
}
