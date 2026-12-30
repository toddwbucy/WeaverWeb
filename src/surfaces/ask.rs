//! conforms: web-the-console-installs-a-saved-version-and-reads-it-back
//!
//! **What a person's ask shares, whichever page posts it** (Spec 2.13,
//! 7.4): the steps up to the ask, and what came of it, said. The Loop
//! lane's loops, the channels and the tables' install on the data cycle
//! (Spec 6.5, act d) take them, as the board's Install and Read back, the
//! System prompt box, Seed and the schema's move do while those pages
//! stand, and the hooks' door reads [`unconfirmed`].
//!
//! - **The steps** ([`admitted`]): the agent's identity, the session, the
//!   admission (shed: 503, no record), then any grant on the agent, none
//!   answered as an unknown agent (404) with one refusal record. Then
//!   **the verb's grant before the form's facts** ([`carried`]), one
//!   refusal record where the roles held do not carry it.
//! - **What came of it**: admin's answer in its own words
//!   ([`in_its_words`]), so no refusal is renamed here; an ask sent and not
//!   answered told from a refusal ([`unconfirmed`]), since it may have run;
//!   a refusal before anything was asked answered at its own status
//!   ([`refused_answer`]); and a write's outcome by its class
//!   ([`written`], [`Came`], [`Heads`]), so a page's heading never says an
//!   ask happened where its answer does not.
//!
//! These stood in `surfaces::loop_install` and `surfaces::prompt_box` until
//! the three old views began to retire (the operator's ruling of
//! 2026-12-18).

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::link::frames::VerbOutcome;
use crate::link::listener::{Asker, VerbError};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{
    NO_SUCH_AGENT, Seams, fault, not_found, refusal_status, session_of,
};

/// The steps both asks share, up to the ask: the identity, the session,
/// the admission, and any grant on the agent, with its refusal record.
pub(super) struct Admitted {
    pub(super) id: AgentId,
    pub(super) asker: Asker,
    pub(super) name: String,
    pub(super) admission: crate::link::listener::Admission,
}

pub(super) async fn admitted(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    action: &str,
) -> Result<Admitted, Response> {
    let id: AgentId = agent
        .parse()
        .map_err(|e: String| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, &seams.policy, headers).await?;
    let Some(admission) = seams.asker.admit_ask(&session.person_id) else {
        return Err((StatusCode::SERVICE_UNAVAILABLE, VerbError::Shed.to_string()).into_response());
    };
    let roles = store
        .roles_on(&session.person_id, &id)
        .await
        .map_err(fault)?;
    if roles.is_empty() {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        return Err(
            match store
                .audit_refusal(
                    principal,
                    Target::Agent(id.as_str()),
                    action,
                    "no grant on the agent",
                )
                .await
            {
                Ok(_) => not_found(),
                Err(e) => fault(e.context("the refusal could not be recorded")),
            },
        );
    }
    Ok(Admitted {
        id,
        asker: Asker {
            session_id: session.session_id,
            person_id: session.person_id,
            hooks: None,
        },
        name: session.name,
        admission,
    })
}

/// **The verb's grant before the form's facts** (Spec 2.13; CodeRabbit on
/// #486): a person whose roles on the agent do not carry `verb` is refused
/// with one record naming `action`, before the store's install is read, so
/// a stale form or an install that cannot be made now is never said to
/// them. Answers `why` where it refused, and the ask checks again.
pub(super) async fn carried(
    store: &Store,
    asker: &Asker,
    id: &AgentId,
    verb: &str,
    action: &str,
    why: &'static str,
) -> Result<Option<&'static str>, Response> {
    let granted = store.verbs_on(&asker.person_id, id).await.map_err(fault)?;
    if granted.contains(verb) {
        return Ok(None);
    }
    match store
        .audit_refusal(
            asker.principal(),
            Target::Agent(id.as_str()),
            action,
            "the roles held on the agent do not carry the verb",
        )
        .await
    {
        Ok(_) => Ok(Some(why)),
        Err(e) => Err(fault(e.context("the refusal could not be recorded"))),
    }
}

/// A refusal before anything was asked, at its own status: no grant as an
/// unknown agent, and a server's refusal a fault.
pub(super) fn refused_answer(refused: &VerbError) -> Option<Response> {
    match refusal_status(refused) {
        StatusCode::NOT_FOUND => Some((StatusCode::NOT_FOUND, NO_SUCH_AGENT).into_response()),
        StatusCode::INTERNAL_SERVER_ERROR => Some(fault(anyhow::anyhow!(
            "a loop's ask was not asked: {refused}"
        ))),
        _ => None,
    }
}

/// **A press that met one of the same person's not yet answered** (Spec
/// 2.13), said with what to do: this one sent nothing, and the page read
/// again shows whether the first did it. `None` for any other refusal.
pub(super) fn asked_already(refused: &VerbError) -> Option<String> {
    let VerbError::AlreadyAsked { at, .. } = refused else {
        return None;
    };
    Some(format!(
        "This was asked already at {}, and its answer has not come yet. This press sent nothing. Load the page again in a few seconds, and press once more if it is still to do.",
        at.format("%Y-%m-%d %H:%M:%S UTC")
    ))
}

/// **Whether admin refused since the agent runs** (WeaverAgent's operator
/// contract, section 4.1): a run stands, or what a broken one left does. An
/// `unload` ends either.
pub(super) fn runs_already(outcome: &VerbOutcome) -> bool {
    outcome.exit_code == Some(1)
        && outcome
            .answer
            .as_ref()
            .and_then(|a| a.get("kind"))
            .and_then(|k| k.as_str())
            == Some("agent_running")
}

/// **The root program's answer in its words** (Spec 7.4): its `kind`,
/// then each other member as it came, so no refusal is renamed here.
pub fn in_its_words(outcome: &VerbOutcome) -> String {
    let Some(answer) = outcome.answer.as_ref().and_then(|a| a.as_object()) else {
        return format!("an answer naming nothing, exit {:?}", outcome.exit_code);
    };
    let kind = answer
        .get("kind")
        .and_then(|k| k.as_str())
        .unwrap_or("unnamed");
    let members: Vec<String> = answer
        .iter()
        .filter(|(name, _)| name.as_str() != "kind")
        .map(|(name, value)| match value.as_str() {
            Some(s) => format!("{name} {s}"),
            None => format!("{name} {value}"),
        })
        .collect();
    if members.is_empty() {
        kind.to_owned()
    } else {
        format!("{kind} ({})", members.join(", "))
    }
}

/// **Whether an ask's error leaves its outcome unknown**: sent and not
/// answered; answered `unknown` by admin-con at its bound; `fault`, the
/// verb having ended with no answer to read, so the next `show` holds what
/// it did; or `not_landed`, admin having answered and the store not
/// landing it. Every other error, `not_started` among them, is a refusal
/// before the ask ran.
pub fn unconfirmed(refused: &VerbError) -> bool {
    use crate::link::frames::VerbFault;
    match refused {
        VerbError::Unanswered => true,
        VerbError::Fault(fault) => [VerbFault::UNKNOWN, VerbFault::FAULT, VerbFault::NOT_LANDED]
            .contains(&fault.kind.as_str()),
        _ => false,
    }
}

/// **What came of an ask, by class**, for its page's heading (#486's
/// review: a heading never says the ask happened where the answer does
/// not).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Came {
    /// admin answered exit 0.
    Landed,
    /// admin answered otherwise: refused, or not known.
    Answered,
    /// Sent and not confirmed (502), or past the server's wait (202).
    Unanswered,
    /// Refused here before any ask reached admin-con.
    NotAsked,
}

/// **The four headings of one ask**, by what came of it.
pub(crate) struct Heads {
    pub(crate) landed: &'static str,
    pub(crate) answered: &'static str,
    pub(crate) unanswered: &'static str,
    pub(crate) not_asked: &'static str,
}

impl Heads {
    pub(crate) fn of(&self, came: Came) -> &'static str {
        match came {
            Came::Landed => self.landed,
            Came::Answered => self.answered,
            Came::Unanswered => self.unanswered,
            Came::NotAsked => self.not_asked,
        }
    }
}

/// **What came of a write, said**, at its status: `Ok(words)` to draw,
/// `Err(answer)` for a refusal answered at its own status alone. A write
/// sent and not answered may have run, so it is said not confirmed before
/// any refusal's mapping.
pub(crate) fn written(
    asked: Result<
        Result<Result<VerbOutcome, VerbError>, tokio::task::JoinError>,
        tokio::time::error::Elapsed,
    >,
    landed: impl Fn(&VerbOutcome) -> String,
    refused_said: impl Fn(&VerbOutcome) -> String,
    not_confirmed: &str,
    pending: &str,
) -> Result<(StatusCode, Came, String), Box<Response>> {
    match asked {
        Ok(Ok(Ok(outcome))) if outcome.exit_code == Some(0) => {
            Ok((StatusCode::OK, Came::Landed, landed(&outcome)))
        }
        Ok(Ok(Ok(outcome))) => Ok((StatusCode::OK, Came::Answered, refused_said(&outcome))),
        Ok(Ok(Err(refused))) if unconfirmed(&refused) => Ok((
            StatusCode::BAD_GATEWAY,
            Came::Unanswered,
            format!("{not_confirmed} ({refused})"),
        )),
        Ok(Ok(Err(refused))) => match refused_answer(&refused) {
            Some(answer) => Err(Box::new(answer)),
            None => Ok((
                refusal_status(&refused),
                Came::NotAsked,
                asked_already(&refused).unwrap_or_else(|| format!("Not asked: {refused}")),
            )),
        },
        Ok(Err(e)) => Err(Box::new(fault(anyhow::anyhow!(
            "the ask's task ended: {e}"
        )))),
        Err(_) => Ok((StatusCode::ACCEPTED, Came::Unanswered, pending.to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_said_in_its_own_words() {
        let outcome = |answer| VerbOutcome {
            verb: "install-loop".into(),
            agent: "karl".into(),
            exit_code: Some(1),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
            took: None,
        };
        assert_eq!(
            in_its_words(&outcome(
                serde_json::json!({"kind": "loop_refused", "cause": "digest"})
            )),
            "loop_refused (cause digest)"
        );
        assert_eq!(
            in_its_words(&outcome(
                serde_json::json!({"kind": "invocation_in_flight"})
            )),
            "invocation_in_flight"
        );
    }
}
