//! conforms: web-an-admins-write-to-a-role-or-grant-keeps-the-self-change-rules
//! conforms: web-an-admin-write-runs-from-its-first-record-to-its-outcome-in-a-task-the-request-cannot-cancel
//!
//! **An admin's writes to roles and grants** (Spec 2.13; act 11, PR 5b):
//! the page that lists every live grant, every role and the register's
//! agents, and granting a role, revoking a grant and setting a per-agent
//! role's verbs, each under a session whose person holds a live admin
//! grant. A plain shell, per the operator's ruling of 2026-10-09.
//!
//! **Each write takes the order `surfaces::admin` states** (Spec 2.13):
//! identities and a role's name parsed to their shapes, the first gate with
//! its one refusal record before any reference is looked up, every
//! reference resolved for the admin by the store (the role with its scope
//! checked against the agent, the person, the agent, the grant), then the
//! admin as principal by `session`, its first record before and its outcome
//! after, and one identity transaction
//! that re-checks the authority first (`store::grants`). **The self-change
//! rules are refused before any record** here and checked again by the
//! store under the exclusion: no grant whose grantee is the admin, granting
//! or revoking, and no edit of a role the admin holds on any agent. **Where
//! more than one person holds `turn` on an agent, the page says so** beside
//! it, their turns interleaving in the agent's one conversation.

use askama::Template;
use axum::Router;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::audit::Target;
use crate::store::grants::{ListedGrant, in_scope, verbs_within_vocabulary};
use crate::store::identity::{VOCABULARY, is_agent_id, is_grant_id, is_person_id};
use crate::store::key::AgentId;
use crate::store::programs::Program;
use crate::surfaces::admin::{
    NOT_AN_ADMIN, admin_session, fault, first_of, landed, refused, settled, step_four, writer,
};
use crate::surfaces::gate::Policy;

/// Where a landed write answers.
const PAGE: &str = "/admin/grants";

/// The answer to a malformed identity, naming the field and its shape.
fn malformed(what: &'static str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        format!("the {what} asked for is not of its identity's shape"),
    )
        .into_response()
}

/// **Whether `name` is of a role's name's shape**: one to sixty-four
/// lowercase ASCII letters, digits or hyphens. Not a lookup: a role is
/// named by the store at step three, after the first gate.
fn is_role_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// **Step three of a grant**, after the first gate and before any record:
/// the role named by the store (unknown: not found) with its scope checked
/// against the agent named or not (a mismatch: the ask's fault), and the
/// person and the agent resolved by their identities (unknown: not found).
async fn resolve_grant_add(
    store: &Store,
    person: &str,
    role: &str,
    agent: Option<&str>,
) -> Result<(), Response> {
    let read = async {
        let role = match store.role(role).await? {
            Some(role) => role,
            None => return anyhow::Ok(Err(Refusal::NoSuchRole)),
        };
        if let Err(refusal) = in_scope(&role.name, &role.scope, agent) {
            return Ok(Err(refusal));
        }
        if store.person(person).await?.is_none() {
            return Ok(Err(Refusal::NoSuchPerson));
        }
        if let Some(agent) = agent {
            let id: AgentId = agent.parse().map_err(anyhow::Error::msg)?;
            if store.agent(&id).await?.is_none() {
                return Ok(Err(Refusal::NoSuchAgent));
            }
        }
        Ok(Ok(()))
    };
    match read.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(refusal)) => Err(refused(&refusal)),
        Err(e) => Err(fault(e)),
    }
}

/// The roles-and-grants surface, taking the session's policy as its own
/// argument.
pub fn routes(policy: Policy) -> Router<Store> {
    macro_rules! seamed {
        ($handler:ident, $ask:ty) => {{
            let policy = policy.clone();
            move |State(store): State<Store>, headers: HeaderMap, Form(ask): Form<$ask>| {
                let policy = policy.clone();
                async move { $handler(store, &policy, headers, ask).await }
            }
        }};
    }
    let (page_policy, role_policy) = (policy.clone(), policy.clone());
    Router::new()
        .route(
            PAGE,
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let policy = page_policy.clone();
                async move { page(store, &policy, headers).await }
            }),
        )
        .route("/admin/grants/grant", post(seamed!(grant, GrantAsk)))
        .route("/admin/grants/revoke", post(seamed!(revoke, RevokeAsk)))
        .route(
            "/admin/roles/set",
            post(
                move |State(store): State<Store>, headers: HeaderMap, body: String| {
                    let policy = role_policy.clone();
                    async move { set_role(store, &policy, headers, body).await }
                },
            ),
        )
}

struct GrantRow {
    listed: ListedGrant,
    own: bool,
}

struct RoleRow {
    name: String,
    verbs: String,
    version: i64,
    /// Why the admin may not edit it, or none where they may.
    fixed: Option<&'static str>,
    checks: Vec<(&'static str, bool)>,
}

struct AgentRow {
    agent_id: String,
    label: String,
    shared_turn: bool,
}

#[derive(Template)]
#[template(path = "admin_grants.html")]
struct GrantsPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    grants: Vec<GrantRow>,
    roles: Vec<RoleRow>,
    agents: Vec<AgentRow>,
    persons: Vec<(String, String)>,
    /// Every program that stands, which an admin may end (Spec 2.18).
    programs: Vec<Program>,
}

/// **Every live grant, every role and the register's agents**, for an
/// admin; the shared conversation named beside each agent where more than
/// one person holds `turn` on it.
async fn page(store: Store, policy: &Policy, headers: HeaderMap) -> Response {
    let session = match admin_session(&store, policy, &headers).await {
        Ok(Ok(session)) => session,
        Ok(Err(_)) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(answer) => return answer,
    };
    let read = async {
        let grants = store.listed_grants().await?;
        let roles = store.roles().await?;
        let agents = store.agents().await?;
        let shared = store.shared_turn().await?;
        let persons = store.listed_persons().await?;
        let programs = store.standing_programs().await?;
        let mut held = Vec::new();
        for role in &roles {
            if store.holds_role(&session.person_id, &role.name).await? {
                held.push(role.name.clone());
            }
        }
        anyhow::Ok((grants, roles, agents, shared, persons, held, programs))
    };
    let (grants, roles, agents, shared, persons, held, programs) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let chrome = match super::Chrome::of(&store, &session.person_id).await {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    let page = GrantsPage {
        here: "grants",
        who: session.name.clone(),
        admin: true,
        chrome,
        grants: grants
            .into_iter()
            .map(|listed| GrantRow {
                own: listed.person_id == session.person_id,
                listed,
            })
            .collect(),
        roles: roles
            .into_iter()
            .map(|role| RoleRow {
                fixed: if role.name == "admin" {
                    Some("fixed by the store; it carries no agent verb")
                } else if held.contains(&role.name) {
                    Some("you hold this role, so another admin or the host's role set edits it")
                } else {
                    None
                },
                checks: VOCABULARY
                    .iter()
                    .map(|verb| (*verb, role.verbs.iter().any(|v| v == verb)))
                    .collect(),
                verbs: role.verbs.join(" "),
                version: role.version,
                name: role.name,
            })
            .collect(),
        // A retired agent answers no one, so none is offered a grant on it;
        // one that stands is a row above, marked.
        agents: agents
            .into_iter()
            .filter(|agent| !agent.retired())
            .map(|agent| {
                let agent_id = agent.agent_id.as_str().to_owned();
                AgentRow {
                    shared_turn: shared.contains(&agent_id),
                    label: format!("{}/{}", agent.r#box, agent.name),
                    agent_id,
                }
            })
            .collect(),
        persons: persons
            .into_iter()
            .filter(|p| p.person_id != session.person_id)
            .map(|p| (p.person_id, p.name))
            .collect(),
        programs,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Deserialize)]
pub struct GrantAsk {
    person: String,
    role: String,
    /// An agent's identity, or empty for a server-wide grant.
    #[serde(default)]
    agent: String,
}

/// **A role granted**: never to the admin themselves.
async fn grant(store: Store, policy: &Policy, headers: HeaderMap, ask: GrantAsk) -> Response {
    const ACTION: &str = "grant add";
    if !is_person_id(&ask.person) {
        return malformed("person");
    }
    let agent = match ask.agent.as_str() {
        "" => None,
        agent if is_agent_id(agent) => Some(agent),
        _ => return malformed("agent"),
    };
    if !is_role_name(&ask.role) {
        return malformed("role");
    }
    let grant_id = match store.mint_key("gr").await {
        Ok(id) => id,
        Err(e) => return fault(e),
    };
    let session = match writer(&store, policy, &headers, Target::Grant(&grant_id), ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = resolve_grant_add(&store, &ask.person, &ask.role, agent).await {
        return answer;
    }
    if ask.person == session.person_id {
        return refused(&Refusal::OwnGrant);
    }
    let agent = agent.map(str::to_owned);
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Grant(&grant_id), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_grant(
                &session.person_id,
                session.session_id,
                &first,
                &grant_id,
                &ask.person,
                &ask.role,
                agent.as_deref(),
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, PAGE)
    })
    .await
}

#[derive(Deserialize)]
pub struct RevokeAsk {
    grant: String,
    version: i64,
}

/// **A grant revoked**: never one of the admin's own, never the last
/// enabled admin's.
async fn revoke(store: Store, policy: &Policy, headers: HeaderMap, ask: RevokeAsk) -> Response {
    const ACTION: &str = "grant remove";
    if !is_grant_id(&ask.grant) {
        return malformed("grant");
    }
    let session = match writer(&store, policy, &headers, Target::Grant(&ask.grant), ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    match store.grant_of(&ask.grant).await {
        Ok(Some(read)) if read.person_id == session.person_id => {
            return refused(&Refusal::OwnGrant);
        }
        Ok(Some(_)) => {}
        Ok(None) => return refused(&Refusal::NoSuchGrant),
        Err(e) => return fault(e),
    }
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Grant(&ask.grant), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_revoke(
                &session.person_id,
                session.session_id,
                &first,
                &ask.grant,
                ask.version,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, PAGE)
    })
    .await
}

/// **A role's verbs set**, from a form whose `verbs` field repeats, one
/// per verb checked, which axum's form extractor does not gather: the body
/// is read as the URL Standard's form encoding by the `url` crate.
async fn set_role(store: Store, policy: &Policy, headers: HeaderMap, body: String) -> Response {
    const ACTION: &str = "role set";
    let (mut role, mut version, mut verbs) = (None, None, Vec::new());
    for (key, value) in url::form_urlencoded::parse(body.as_bytes()) {
        match key.as_ref() {
            "role" => role = Some(value.into_owned()),
            "version" => version = value.parse::<i64>().ok(),
            "verbs" => verbs.push(value.into_owned()),
            _ => {}
        }
    }
    let (Some(role), Some(version)) = (role, version) else {
        return (
            StatusCode::BAD_REQUEST,
            "a role's edit names the role and the version read",
        )
            .into_response();
    };
    // **A role's name is parsed to a name's shape**, so a request's text
    // never becomes the audit target of a non-admin's refusal, and a verb
    // outside the vocabulary is refused, both before any record.
    if !is_role_name(&role) {
        return malformed("role");
    }
    if let Err(refusal) = verbs_within_vocabulary(&verbs) {
        return refused(&refusal);
    }
    let session = match writer(&store, policy, &headers, Target::Role(&role), ACTION).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    match store.role(&role).await {
        Ok(Some(_)) => {}
        Ok(None) => return refused(&Refusal::NoSuchRole),
        Err(e) => return fault(e),
    }
    if role == "admin" {
        return refused(&Refusal::Fixed);
    }
    match store.holds_role(&session.person_id, &role).await {
        Ok(true) => return refused(&Refusal::HoldsRole),
        Ok(false) => {}
        Err(e) => return fault(e),
    }
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Role(&role), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let written = store
            .admin_set_role(
                &session.person_id,
                session.session_id,
                &first,
                &role,
                &verbs,
                version,
            )
            .await;
        settled(&store, &first, &written).await;
        landed(written, PAGE)
    })
    .await
}
