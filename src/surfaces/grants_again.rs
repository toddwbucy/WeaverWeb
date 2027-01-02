//! conforms: web-the-grants-are-read-again-at-the-next-hello
//!
//! **Read the grants again** (Spec 7.2, 2.13; the walk of 2026-12-11).
//! admin-con declares its ceiling in its hello, from the weaver-admin
//! service's `grants` answer, and reads it at no other time. An appliance's
//! admin-con can say hello before the agent's rules stand on the box, and
//! then declares an empty ceiling for as long as that connection lasts.
//! `POST /agents/{ag}/grants` closes the agent's admin connection so
//! admin-con's next hello, a second or two later, asks the service again;
//! the listener writes the new ceiling at that admission, as it writes every
//! one.
//!
//! - **The admin writes' order**: the identity parsed first (400); the
//!   gate, a live grant on the agent (404 as unknown otherwise, one refusal
//!   record) carrying an admin line outside the connection's ceiling (403,
//!   one record), the admin connection standing (503, one record) and
//!   nothing outstanding on it (409, one record); then the first record,
//!   the close, and the outcome. The close is checked again under the live
//!   map's lock as it is pulled, so an ask that arrived since is never cut.
//! - **The close is the server's own** (`listener::GRANTS_READ_AGAIN`), so
//!   no lost-contact alert is raised.
//! - **The answer is the page the form came from**, `back`, one of a closed
//!   set of the same agent's pages (its page, its run, its Prepare state
//!   page) or a setup's Build step, and the agent's page otherwise.

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;

use crate::link::listener::GrantsAgain;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::{is_agent_id, is_setup_id};
use crate::store::{AgentId, Store};
use crate::surfaces::reading::{Seams, fault, not_found, session_of};

/// The form's one field, the page to go back to.
#[derive(Debug, Deserialize)]
pub struct GrantsForm {
    #[serde(default)]
    pub back: Option<String>,
}

/// The audit's word for the act.
pub const ACTION: &str = "read grants again";

/// **What the form says beside it**: what it does and when to look again.
pub const SAID: &str = "admin-con reads the grants from the agent's admin service at each hello. Reading them again closes its connection, and it says hello again within a few seconds; draw the page again then.";

/// The form, as every page that offers it draws it.
#[derive(Template)]
#[template(path = "grants_again_form.html")]
struct FormView<'a> {
    agent: &'a str,
    back: &'a str,
    said: &'static str,
}

/// **The form, rendered**, for `agent`, going back to `back` (one of
/// [`back_of`]'s pages). `None` only where it cannot be rendered, which a
/// page reads as no form.
pub fn form(agent: &str, back: &str) -> Option<String> {
    FormView {
        agent,
        back,
        said: SAID,
    }
    .render()
    .inspect_err(|e| tracing::error!("{agent}: the grants' form did not render: {e}"))
    .ok()
}

/// **The form where one of `reasons` names the ceiling**, else none.
pub fn form_beside(agent: &str, back: &str, reasons: &[Option<&str>]) -> Option<String> {
    reasons
        .iter()
        .flatten()
        .any(|why| CEILING_REASONS.contains(why))
        .then(|| form(agent, back))
        .flatten()
}

/// **Every reason a page gives that names the connection's ceiling**, the
/// reasons the form stands beside.
pub const CEILING_REASONS: [&str; 4] = [
    crate::surfaces::prompt_box::why::INSTALL_STATE_NOT_CEILING,
    crate::surfaces::prompt_box::why::READ_NOT_CEILING,
    crate::surfaces::prompt_box::why::LIST_NOT_CEILING,
    crate::surfaces::prompt_box::why::RESTORE_NOT_CEILING,
];

/// **The page to go back to**: one of the agent's own pages or a setup's
/// Build step (Spec 6.6), else the agent's page.
pub fn back_of(agent: &str, back: Option<&str>) -> String {
    let page = format!("/agents/{agent}");
    let Some(back) = back else {
        return page;
    };
    // **The Prepare state address** stays one, a form drawn before the
    // agent page took its place going back there and answered 303 on
    // (Spec 6.3).
    let own = [
        page.clone(),
        format!("{page}/run"),
        format!("{page}/prepare"),
        crate::surfaces::prepare::database_href(agent),
    ];
    if own.iter().any(|p| p == back) {
        return back.to_owned();
    }
    match back
        .strip_prefix("/workbench/make/")
        .and_then(|rest| rest.strip_suffix("?step=build"))
    {
        Some(setup) if is_setup_id(setup) => back.to_owned(),
        _ => page,
    }
}

/// `POST /agents/{agent}/grants`.
pub async fn read_again(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    form: GrantsForm,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent is not of its identity's shape",
        )
            .into_response();
    }
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    let granted = match store.verbs_on(&session.person_id, &id).await {
        Ok(granted) => granted,
        Err(e) => return fault(e),
    };
    // **The grant, before the connection is looked at**: none answers as an
    // unknown agent, so the route is no oracle.
    if granted.is_empty() {
        return refused(
            &store,
            principal,
            &id,
            StatusCode::NOT_FOUND,
            "no grant on the agent",
        )
        .await;
    }
    let incarnation = match seams.asker.grants_again_offered(&id, &granted) {
        Ok(incarnation) => incarnation,
        Err(why) => return refused(&store, principal, &id, status_of(why), &why.to_string()).await,
    };
    let first = match store
        .audit_first(principal, Target::Agent(id.as_str()), ACTION)
        .await
    {
        Ok(first) => first,
        Err(e) => return fault(e.context("the first record could not be written")),
    };
    match seams.asker.read_grants_again(&id, incarnation) {
        Ok(()) => {
            if let Err(e) = store.audit_outcome(&first, true).await {
                tracing::error!("{agent}: the grants' close {first} has no outcome: {e:#}");
            }
            (
                StatusCode::SEE_OTHER,
                [(header::LOCATION, back_of(&agent, form.back.as_deref()))],
            )
                .into_response()
        }
        Err(why) => {
            let _ = store.audit_outcome(&first, false).await;
            (status_of(why), why.to_string()).into_response()
        }
    }
}

/// **One refusal, one record**, answered as its status says: a 404 as for
/// an unknown agent.
async fn refused(
    store: &Store,
    principal: Principal<'_>,
    id: &AgentId,
    status: StatusCode,
    why: &str,
) -> Response {
    match store
        .audit_refusal(principal, Target::Agent(id.as_str()), ACTION, why)
        .await
    {
        Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
        Ok(_) => (status, why.to_owned()).into_response(),
        Err(e) => fault(e.context("the refusal could not be recorded")),
    }
}

/// Each refusal's status.
fn status_of(why: GrantsAgain) -> StatusCode {
    match why {
        GrantsAgain::NotConnected => StatusCode::SERVICE_UNAVAILABLE,
        GrantsAgain::NothingOutside => StatusCode::FORBIDDEN,
        GrantsAgain::Busy => StatusCode::CONFLICT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AGENT: &str = "ag-0123456789abcdef";

    /// **The way back is one of the agent's pages or a setup's Build
    /// step**, the agent's database among them (Spec 6.3) and the Prepare
    /// address it replaced, and the agent's page for anything else: never
    /// another agent's page, another site or another query.
    #[test]
    fn the_way_back_is_a_closed_set() {
        let page = format!("/agents/{AGENT}");
        for own in [
            page.clone(),
            format!("{page}/run"),
            format!("{page}/prepare"),
            format!("{page}/loop?database=open"),
            "/workbench/make/st-0123456789abcdef?step=build".to_owned(),
        ] {
            assert_eq!(back_of(AGENT, Some(&own)), own);
        }
        for other in [
            None,
            Some("/agents/ag-fedcba9876543210/prepare"),
            Some("https://elsewhere.example/"),
            Some("//elsewhere.example/"),
            Some(&format!("{page}/prepare?x=1")),
            Some(&format!("{page}/loop")),
            Some(&format!("{page}/loop?database=open&x=1")),
            Some("/agents/ag-fedcba9876543210/loop?database=open"),
            Some("/workbench/make/st-zz?step=build"),
            Some("/workbench/make/st-0123456789abcdef?step=build&x=1"),
            Some("/workbench/make/st-0123456789abcdef?step=load"),
            Some("/setup/st-0123456789abcdef/confirm"),
        ] {
            assert_eq!(back_of(AGENT, other), page, "{other:?}");
        }
    }

    /// **The form stands beside a ceiling's reason and no other.**
    #[test]
    fn the_form_stands_beside_a_ceilings_reason() {
        let back = format!("/agents/{AGENT}/prepare");
        assert!(form_beside(AGENT, &back, &[None, Some("not granted")]).is_none());
        let form = form_beside(AGENT, &back, &[None, Some(CEILING_REASONS[0])]).unwrap();
        assert!(
            form.contains(&format!("action=\"/agents/{AGENT}/grants\"")),
            "{form}"
        );
        assert!(form.contains(&format!("value=\"{back}\"")), "{form}");
    }
}
