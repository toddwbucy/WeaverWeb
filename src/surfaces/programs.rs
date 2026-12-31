//! **The programs that may talk to an agent** (Spec 2.18; the operator's
//! approval of 2026-12-30): a page for each agent, for who may talk to it,
//! with the programs that stand there, whose each is, and four writes: make
//! one, give it a new key, set its day's count, end it.
//!
//! conforms: web-a-program-is-its-owners-and-no-more
//! conforms: web-a-programs-key-is-shown-once
//!
//! **Each write takes one order**, the admin writes' (Spec 2.13): the form
//! parsed to its shapes; the session; the person's right on the agent, a
//! refusal one record; the program resolved; then the audited write in a
//! task a dropped request cannot cut, whose transaction checks the right
//! again. **An owner writes their own programs alone**, and an admin may end
//! any, from the roles page, holding no grant on its agent. **A key is shown
//! once**, in the answer to the write that made it, under
//! `Cache-Control: no-store`, and stands in no address, log line or record.

use askama::Template;
use axum::Router;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::{is_agent_id, is_program_id};
use crate::store::programs::{self, By, Key, NAME_MOST, Program, Refusal};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::{fault, first_of, step_four, writer};
use crate::surfaces::gate::{Policy, Session};
use crate::surfaces::reading::{not_found, session_of, when};

/// The day's count that a new program's form offers.
const DAY_OFFERED: i32 = 500;

const NO_SUCH_PROGRAM: &str = "no such program stands on this agent";

/// The programs' surface, taking the session's policy as its own argument.
pub fn routes(policy: Policy) -> Router<Store> {
    macro_rules! on_a_program {
        ($handler:ident, $ask:ty) => {{
            let policy = policy.clone();
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, program)): Path<(String, String)>,
                      Form(ask): Form<$ask>| {
                    let policy = policy.clone();
                    async move { $handler(store, &policy, headers, agent, program, ask).await }
                },
            )
        }};
    }
    let (page_policy, make_policy, admin_policy) = (policy.clone(), policy.clone(), policy.clone());
    Router::new()
        .route(
            "/agents/{agent}/programs",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let policy = page_policy.clone();
                    async move { page(store, &policy, headers, agent).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(ask): Form<MakeAsk>| {
                    let policy = make_policy.clone();
                    async move { make(store, &policy, headers, agent, ask).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/programs/{program}/key",
            on_a_program!(renew, VersionAsk),
        )
        .route(
            "/agents/{agent}/programs/{program}/day",
            on_a_program!(set_day, DayAsk),
        )
        .route(
            "/agents/{agent}/programs/{program}/end",
            on_a_program!(end, EndAsk),
        )
        .route(
            "/admin/programs/end",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Form(ask): Form<AdminEndAsk>| {
                    let policy = admin_policy.clone();
                    async move { admin_end(store, &policy, headers, ask).await }
                },
            ),
        )
}

/// A refused write's answer, in words its asker can act on.
fn refused(refusal: Refusal) -> Response {
    match refusal {
        Refusal::AuthorityGone => (
            StatusCode::FORBIDDEN,
            "your session ended, or this is not yours to do any more; nothing was changed",
        ),
        Refusal::NameHeld => (
            StatusCode::CONFLICT,
            "a program of that name stands on this agent already; choose another name",
        ),
        Refusal::Full => (
            StatusCode::CONFLICT,
            "as many programs stand on this agent as may; end one first",
        ),
        Refusal::Stale => (
            StatusCode::CONFLICT,
            "the program changed since you read it; open the page again",
        ),
        Refusal::Ended => (
            StatusCode::CONFLICT,
            "the program was ended already; nothing was changed",
        ),
    }
    .into_response()
}

fn malformed(what: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        format!("the {what} asked for is not of its identity's shape"),
    )
        .into_response()
}

/// **A person who may talk to the agent**, or the answer that they may not:
/// with no grant on it, as for an agent that is not there; with a grant that
/// carries no `turn`, 403. A write's refusal is one record, a read's none.
async fn talker(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    agent: &str,
    write: Option<(Target<'_>, &str)>,
) -> Result<(Session, AgentId), Response> {
    if !is_agent_id(agent) {
        return Err(malformed("agent"));
    }
    let id: AgentId = agent.parse().map_err(|e| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, policy, headers).await?;
    let verbs = store
        .verbs_on(&session.person_id, &id)
        .await
        .map_err(fault)?;
    if verbs.contains("turn") {
        return Ok((session, id));
    }
    // A role may carry no verb at all, so a grant is asked for by itself.
    let granted = !store
        .roles_on(&session.person_id, &id)
        .await
        .map_err(fault)?
        .is_empty();
    let why = if granted {
        "the roles held on the agent do not carry turn"
    } else {
        "no grant on the agent"
    };
    if let Some((target, action)) = write {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        store
            .audit_refusal(principal, target, action, why)
            .await
            .map_err(fault)?;
    }
    Err(if granted {
        (
            StatusCode::FORBIDDEN,
            "a program talks for a person who may talk to the agent, and your roles do not carry that",
        )
            .into_response()
    } else {
        not_found()
    })
}

/// **The program named, on the agent named**, or the answer that none is.
async fn standing(store: &Store, agent: &AgentId, program: &str) -> Result<Program, Response> {
    match store.program(program).await {
        Ok(Some(row)) if row.agent_id == agent.as_str() && row.ended_at.is_none() => Ok(row),
        Ok(_) => Err((StatusCode::NOT_FOUND, NO_SUCH_PROGRAM).into_response()),
        Err(e) => Err(fault(e)),
    }
}

/// **A write settled**: one that did not land gets its `failed` outcome, and
/// one whose outcome is not known is left as it stands (`store::commit`).
async fn settled<T>(store: &Store, first: &str, written: &anyhow::Result<Result<T, Refusal>>) {
    if matches!(written, Ok(Ok(_))) || crate::store::commit::outcome_unknown(written) {
        return;
    }
    if let Err(e) = store.audit_outcome(first, false).await {
        tracing::error!("the outcome record of {first} was not written: {e:#}");
    }
}

/// Back to the agent's programs, the write landed.
fn landed<T>(written: anyhow::Result<Result<T, Refusal>>, back: &str) -> Response {
    match written {
        Ok(Ok(_)) => (StatusCode::SEE_OTHER, [(header::LOCATION, back.to_owned())]).into_response(),
        Ok(Err(refusal)) => refused(refusal),
        Err(e) => fault(e),
    }
}

/// A program as the page draws it.
struct Row {
    program_id: String,
    name: String,
    owner: String,
    own: bool,
    owner_may: bool,
    today: i64,
    day_most: i32,
    last: String,
    key_made: String,
    version: i64,
}

impl Row {
    fn of(p: Program, person: &str) -> Row {
        Row {
            own: p.owner == person,
            last: p.last_sent.map_or_else(|| "nothing yet".to_owned(), when),
            key_made: when(p.key_made_at),
            program_id: p.program_id,
            name: p.name,
            owner: p.owner_name,
            owner_may: p.owner_may,
            today: p.today,
            day_most: p.day_most,
            version: p.version,
        }
    }
}

#[derive(Template)]
#[template(path = "programs.html")]
struct ProgramsPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    rows: Vec<Row>,
    name_most: usize,
    day_offered: i32,
}

/// **An agent's programs**, for a person who may talk to it.
async fn page(store: Store, policy: &Policy, headers: HeaderMap, agent: String) -> Response {
    let (session, id) = match talker(&store, policy, &headers, &agent, None).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let read = async {
        let row = store.agent(&id).await?;
        let rows = store.programs_on(&id).await?;
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::of(&store, &session.person_id).await?;
        anyhow::Ok((row, rows, admin, chrome))
    };
    let (row, rows, admin, chrome) = match read.await {
        Ok((Some(row), rows, admin, chrome)) => (row, rows, admin, chrome),
        Ok((None, ..)) => return not_found(),
        Err(e) => return fault(e),
    };
    let page = ProgramsPage {
        here: "agents",
        who: session.name.clone(),
        admin,
        chrome,
        agent_id: agent,
        label: format!("{}/{}", row.r#box, row.name),
        rows: rows
            .into_iter()
            .map(|p| Row::of(p, &session.person_id))
            .collect(),
        name_most: NAME_MOST,
        day_offered: DAY_OFFERED,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Template)]
#[template(path = "program_key.html")]
struct KeyPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    name: String,
    key: String,
    renewed: bool,
}

/// **The key, shown once**: the one answer that carries it, kept from every
/// cache. **Never at the cost of what is shown once**: a line of the page's
/// frame that cannot be read is left empty.
async fn shown_once(
    store: &Store,
    session: Session,
    agent: &AgentId,
    name: String,
    key: Key,
    renewed: bool,
) -> Response {
    let chrome = super::Chrome::of(store, &session.person_id)
        .await
        .unwrap_or_else(|e| {
            tracing::error!("the page of a program's key drew no frame: {e:#}");
            super::Chrome::default()
        });
    let label = match store.agent(agent).await {
        Ok(Some(row)) => format!("{}/{}", row.r#box, row.name),
        _ => agent.as_str().to_owned(),
    };
    let page = KeyPage {
        here: "agents",
        admin: store.is_admin(&session.person_id).await.unwrap_or(false),
        who: session.name,
        chrome,
        agent_id: agent.as_str().to_owned(),
        label,
        name,
        key: key.0,
        renewed,
    };
    match page.render() {
        Ok(html) => ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

#[derive(Deserialize)]
struct MakeAsk {
    name: String,
    day_most: String,
}

/// **A program made**, its maker its owner, its key shown once.
async fn make(
    store: Store,
    policy: &Policy,
    headers: HeaderMap,
    agent: String,
    ask: MakeAsk,
) -> Response {
    const ACTION: &str = "program make";
    let given = programs::program_name(&ask.name)
        .and_then(|name| Ok((name, programs::day_most(&ask.day_most)?)));
    let (name, most) = match given {
        Ok(given) => given,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let program = match store.mint_key("pg").await {
        Ok(program) => program,
        Err(e) => return fault(e),
    };
    let write = Some((Target::Program(&program), ACTION));
    let (session, id) = match talker(&store, policy, &headers, &agent, write).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Program(&program), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let by = By {
            session_id: session.session_id,
            person: &session.person_id,
        };
        let written = store
            .make_program(by, &first, &program, &id, &name, most)
            .await;
        settled(&store, &first, &written).await;
        match written {
            Ok(Ok(key)) => shown_once(&store, session, &id, name, key, false).await,
            Ok(Err(refusal)) => refused(refusal),
            Err(e) => fault(e),
        }
    })
    .await
}

#[derive(Deserialize)]
struct VersionAsk {
    version: i64,
}

#[derive(Deserialize)]
struct DayAsk {
    version: i64,
    day_most: String,
}

/// An end carries nothing: it is never too late.
#[derive(Deserialize)]
struct EndAsk {}

/// **The three steps before an owner's write on a program that stands**: its
/// shapes, the person's right, and the program, which only its owner writes.
async fn owners(
    store: &Store,
    policy: &Policy,
    headers: &HeaderMap,
    agent: &str,
    program: &str,
    action: &str,
) -> Result<(Session, AgentId, Program), Response> {
    if !is_program_id(program) {
        return Err(malformed("program"));
    }
    let write = Some((Target::Program(program), action));
    let (session, id) = talker(store, policy, headers, agent, write).await?;
    let row = standing(store, &id, program).await?;
    if row.owner != session.person_id {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        store
            .audit_refusal(principal, Target::Program(program), action, "not its owner")
            .await
            .map_err(fault)?;
        return Err((
            StatusCode::FORBIDDEN,
            "only its owner changes a program; an admin may end it, on the roles page",
        )
            .into_response());
    }
    Ok((session, id, row))
}

/// **A new key**, shown once; the old one ends with it.
async fn renew(
    store: Store,
    policy: &Policy,
    headers: HeaderMap,
    agent: String,
    program: String,
    ask: VersionAsk,
) -> Response {
    const ACTION: &str = "program key";
    let (session, id, row) = match owners(&store, policy, &headers, &agent, &program, ACTION).await
    {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Program(&program), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let by = By {
            session_id: session.session_id,
            person: &session.person_id,
        };
        let written = store
            .renew_program_key(by, &first, &program, ask.version)
            .await;
        settled(&store, &first, &written).await;
        match written {
            Ok(Ok(key)) => shown_once(&store, session, &id, row.name, key, true).await,
            Ok(Err(refusal)) => refused(refusal),
            Err(e) => fault(e),
        }
    })
    .await
}

/// The messages a program may send in a day, set by its owner.
async fn set_day(
    store: Store,
    policy: &Policy,
    headers: HeaderMap,
    agent: String,
    program: String,
    ask: DayAsk,
) -> Response {
    const ACTION: &str = "program day";
    let most = match programs::day_most(&ask.day_most) {
        Ok(most) => most,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let (session, ..) = match owners(&store, policy, &headers, &agent, &program, ACTION).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let back = format!("/agents/{agent}/programs");
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Program(&program), ACTION).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let by = By {
            session_id: session.session_id,
            person: &session.person_id,
        };
        let written = store
            .set_program_day(by, &first, &program, ask.version, most)
            .await;
        settled(&store, &first, &written).await;
        landed(written, &back)
    })
    .await
}

/// **The audited end**, the owner's and an admin's alike.
async fn ended(
    store: Store,
    policy: &Policy,
    session: Session,
    program: String,
    back: String,
) -> Response {
    step_four(policy, async move {
        let first = match first_of(&store, &session, Target::Program(&program), END).await {
            Ok(first) => first,
            Err(answer) => return answer,
        };
        let by = By {
            session_id: session.session_id,
            person: &session.person_id,
        };
        let written = store.end_program(by, &first, &program).await;
        settled(&store, &first, &written).await;
        landed(written, &back)
    })
    .await
}

const END: &str = "program end";

/// **A program ended by its owner.**
async fn end(
    store: Store,
    policy: &Policy,
    headers: HeaderMap,
    agent: String,
    program: String,
    _ask: EndAsk,
) -> Response {
    if !is_agent_id(&agent) || !is_program_id(&program) {
        return malformed("agent or the program");
    }
    let session = match session_of(&store, policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    // Its owner ends it with or without a right on the agent. Anyone else is
    // refused as for the other writes.
    let its_owners = match store.program(&program).await {
        Ok(row) => row.filter(|p| {
            p.owner == session.person_id && p.agent_id == agent && p.ended_at.is_none()
        }),
        Err(e) => return fault(e),
    };
    // Without a right the agent's programs are no page of theirs, and the
    // Agents list is where the end was offered.
    let back = match &its_owners {
        Some(p) if !p.owner_may => "/agents".to_owned(),
        _ => format!("/agents/{agent}/programs"),
    };
    if its_owners.is_none()
        && let Err(answer) = owners(&store, policy, &headers, &agent, &program, END).await
    {
        return answer;
    }
    ended(store, policy, session, program, back).await
}

#[derive(Deserialize)]
struct AdminEndAsk {
    program: String,
}

/// **Any program ended by an admin**, who needs no grant on its agent.
async fn admin_end(
    store: Store,
    policy: &Policy,
    headers: HeaderMap,
    ask: AdminEndAsk,
) -> Response {
    if !is_program_id(&ask.program) {
        return malformed("program");
    }
    let target = Target::Program(&ask.program);
    let session = match writer(&store, policy, &headers, target, END).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    match store.program(&ask.program).await {
        Ok(Some(row)) if row.ended_at.is_none() => {}
        Ok(_) => return (StatusCode::NOT_FOUND, "no such program stands").into_response(),
        Err(e) => return fault(e),
    }
    ended(
        store,
        policy,
        session,
        ask.program,
        "/admin/grants".to_owned(),
    )
    .await
}
