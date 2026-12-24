//! conforms: web-one-path-holds-an-agent-column-or-hooks
//!
//! **One path holds an agent: `column` or `hooks`** (Spec 2.17; the
//! Planner's answer of 2026-12-12), switched on the admin's Claude Code
//! page beside the credential, never on the agent page. The page answers a
//! person holding a live admin grant alone, and the switch also takes
//! `operator` on the agent.
//!
//! **The switch takes the admin writes' order** (Spec 2.13): the form
//! parsed (an agent's `ag-` identity, a path of the two, a version never
//! under 0), then the admin gate with its one refusal record, then the
//! agent resolved by the register (unknown or retired: 404, no record),
//! then step four: the first record, the reads a switch must pass (the
//! `operator` grant, the version the page read, the path asked not the one
//! holding), then `weaver-claude`'s `hooks_open` or `hooks_close`, then the
//! row, which re-checks all of it inside its transaction. **A switch to
//! `hooks` is refused `busy` while a column run is in flight, and `planted`
//! where a planted file stands**, each with the service's sentence; a
//! switch to `column` is refused `planted` too, since an outside session
//! may have left one. Where the row is refused after the service opened or
//! closed the folder, the folder is set from the path the store holds, so
//! it follows the path that holds. **The whole switch holds the agent's
//! reservation**, the one a send holds from its path's read to its run's
//! answer, so two switches never interleave and none lands inside a send.

use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;

use super::admin::{fault, first_of, landed, step_four, writer};
use super::claude_code::Seams;
use crate::claude::asks::{Answer, Ask, ConsoleAsk};
use crate::claude::client::Client;
use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::audit::Target;
use crate::store::hooks::{PATH_ACTION, Path, PathRefusal};
use crate::store::key::AgentId;

/// **The switch's path.**
pub const SWITCH: &str = "/admin/claude-code/path/switch";

/// Where a switch lands: the admin's Claude Code page, at the paths.
const PAGE: &str = "/admin/claude-code#paths";

/// What a switch without `operator` on the agent is told.
pub const NOT_OPERATOR: &str = "Switching an agent's path takes the operator role on that agent as well as the admin grant. Nothing was switched.";
/// What a switch is told where `weaver-claude`'s `hooks_uid` is a
/// service's account.
pub const SERVICE_ACCOUNT: &str = "weaver-claude's config names one of the services' accounts as the operator's, so the agent's folder was not opened to it. Nothing was switched.";
/// What a switch is told before both services' accounts are known.
pub const SERVICES_UNKNOWN: &str = "Weaver Web has not yet read both services' accounts, so it cannot check the account the folder would open to. Nothing was switched.";
/// **What a switch cut at its bound while it waited for the agent's
/// reservation is told** (the Planner's review of #509): the true cause,
/// another act holding the agent, and never the store's.
pub const RESERVATION_HELD: &str = "Another act on this agent held it past the switch's bound: a hooks act, a column run, or another switch. Nothing was switched; try again once it ends.";
/// What a switch to the path that holds is told.
pub const UNCHANGED: &str = "That path holds the agent already. Nothing was switched.";

pub(super) fn routes(seams: Seams) -> Router<Store> {
    Router::new().route(
        SWITCH,
        post(
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  form: Result<Form<SwitchForm>, FormRejection>| {
                let seams = seams.clone();
                async move {
                    no_store(match form {
                        Ok(Form(form)) => switch(store, &seams, headers, form).await,
                        Err(rejection) => rejection.into_response(),
                    })
                }
            },
        ),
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
pub struct SwitchForm {
    agent: String,
    path: String,
    /// The version the page read, 0 where no switch was written.
    read: i64,
}

async fn switch(store: Store, seams: &Seams, headers: HeaderMap, form: SwitchForm) -> Response {
    let Ok(agent) = form.agent.parse::<AgentId>() else {
        return (
            StatusCode::BAD_REQUEST,
            "an agent is ag- and sixteen lowercase hex",
        )
            .into_response();
    };
    let Some(path) = Path::of(&form.path) else {
        return (StatusCode::BAD_REQUEST, "a path is column or hooks").into_response();
    };
    if form.read < 0 {
        return (StatusCode::BAD_REQUEST, "a version is never under 0").into_response();
    }
    let session = match writer(
        &store,
        &seams.policy,
        &headers,
        Target::Agent(agent.as_str()),
        PATH_ACTION,
    )
    .await
    {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    match store.agent_stands(&agent).await {
        Ok(true) => {}
        Ok(false) => return super::admin::refused(&Refusal::NoSuchAgent),
        Err(e) => return fault(e),
    }
    let client = seams.client.clone();
    // **A switch the deadline cut still ends as the path holds** (CodeRabbit
    // on #507): the reservation's guard and whether the service acted are
    // kept outside the bounded step, so where the write's bound drops the
    // step after the folder was opened or closed and before its COMMIT, the
    // folder is set from the stored path here, under the same reservation,
    // which is let go only after. The whole runs in a task of its own, so a
    // dropped request cuts neither.
    let switching = std::sync::Arc::new(std::sync::Mutex::new(Switching::default()));
    let kept = switching.clone();
    let policy = seams.policy.clone();
    let (after_store, after_client, after_agent) = (store.clone(), client.clone(), agent.clone());
    let task = tokio::spawn(async move {
        let answer = step_four(
            &policy,
            switched(store, client, session, agent, path, form.read, kept),
        )
        .await;
        let (guard, acted, waiting, first) = {
            let mut s = switching.lock().unwrap_or_else(|e| e.into_inner());
            (
                s.guard.take(),
                std::mem::take(&mut s.acted),
                std::mem::take(&mut s.waiting),
                s.first.take(),
            )
        };
        // **A step cut while it waited for the reservation** did nothing
        // past its first record, so its fate is known: the record takes
        // `failed` (the Planner's review of #509), and the answer says what
        // it waited for.
        let answer = if waiting {
            tracing::error!(
                "the path switch of {} was cut at its bound waiting for the agent's reservation",
                after_agent.as_str()
            );
            if let Some(first) = first
                && let Err(e) = after_store.audit_outcome(&first, false).await
            {
                tracing::error!("the outcome record of {first} was not written: {e:#}");
            }
            (StatusCode::SERVICE_UNAVAILABLE, RESERVATION_HELD).into_response()
        } else {
            answer
        };
        if acted {
            tracing::error!(
                "the path switch of {} was cut at its bound after the service acted; its folder is set from the stored path",
                after_agent.as_str()
            );
            reconcile(&after_store, &after_client, &after_agent).await;
        }
        drop(guard);
        answer
    });
    match task.await {
        Ok(answer) => answer,
        Err(e) => fault(anyhow::Error::new(e)),
    }
}

/// **What a switch holds past its bounded step**: the agent's reservation,
/// taken inside the step, whether the step is still waiting for it and its
/// first record meanwhile, and whether the service acted on the folder with
/// no outcome of the write handled yet.
#[derive(Default)]
struct Switching {
    guard: Option<tokio::sync::OwnedMutexGuard<()>>,
    waiting: bool,
    first: Option<String>,
    acted: bool,
}

/// **The switch's step four**, bounded by the write's deadline: the first
/// record, the reservation, the checks, the service's act and the write.
async fn switched(
    store: Store,
    client: Client,
    session: super::gate::Session,
    agent: AgentId,
    path: Path,
    read: i64,
    switching: std::sync::Arc<std::sync::Mutex<Switching>>,
) -> Response {
    let acted = |now: bool| {
        switching.lock().unwrap_or_else(|e| e.into_inner()).acted = now;
    };
    {
        let first =
            match first_of(&store, &session, Target::Agent(agent.as_str()), PATH_ACTION).await {
                Ok(first) => first,
                Err(answer) => return answer,
            };
        let failed = |store: Store, first: String| async move {
            if let Err(e) = store.audit_outcome(&first, false).await {
                tracing::error!("the outcome record of {first} was not written: {e:#}");
            }
        };
        // **One switch at a time for an agent, and never beside a send**
        // (the Planner's round 1 on #507): the agent's reservation, which a
        // send holds from its path's second read to its run's answer, is
        // held over the whole switch, so two switches never interleave and
        // no run starts between a send's read and a switch to the hooks.
        let reservation = super::claude_code::reserved(agent.as_str());
        {
            let mut s = switching.lock().unwrap_or_else(|e| e.into_inner());
            s.waiting = true;
            s.first = Some(first.clone());
        }
        // **Counted as waiting until it holds the lock**, so a hooks act
        // that gets it meanwhile lets it go (`hooks::door`'s `held_act`).
        let waits = super::claude_code::SwitchWaits::begin(agent.as_str());
        let held = reservation.lock_owned().await;
        drop(waits);
        {
            let mut s = switching.lock().unwrap_or_else(|e| e.into_inner());
            s.guard = Some(held);
            s.waiting = false;
            s.first = None;
        }
        // **The reads a switch must pass, before the service is asked**, so
        // a switch the row would refuse never opens or closes the folder.
        match pre_checked(&store, &session.person_id, &agent, path, read).await {
            Ok(None) => {}
            Ok(Some(answer)) => {
                failed(store, first).await;
                return answer;
            }
            Err(e) => {
                failed(store, first).await;
                return fault(e);
            }
        }
        if path == Path::Hooks {
            client.probe().await;
            if !crate::claude::client::service_uids().known() {
                failed(store, first).await;
                return (StatusCode::SERVICE_UNAVAILABLE, SERVICES_UNKNOWN).into_response();
            }
        }
        // From here the service may have acted, until the write's outcome
        // is handled: a step cut in between is reconciled by its caller.
        acted(true);
        if let Err(answer) = asked(&client, &agent, path).await {
            reconcile(&store, &client, &agent).await;
            acted(false);
            failed(store, first).await;
            return answer;
        }
        let written = store
            .agent_path_write(
                &session.person_id,
                session.session_id,
                &first,
                &agent,
                path,
                read,
            )
            .await;
        match written {
            Ok(Ok(version)) => {
                acted(false);
                landed(Ok(Ok::<i64, Refusal>(version)), PAGE)
            }
            Ok(Err(refusal)) => {
                reconcile(&store, &client, &agent).await;
                acted(false);
                failed(store, first).await;
                path_refused(&refusal)
            }
            Err(e) => {
                reconcile(&store, &client, &agent).await;
                acted(false);
                if !e.is::<crate::store::commit::OutcomeUnknown>() {
                    failed(store, first).await;
                }
                fault(e)
            }
        }
    }
}

/// **The folder set from the path the store holds** (the Planner's round 1
/// on #507), after a switch the service acted on and the row or a later
/// check refused: `hooks_open` where the hooks hold the agent, otherwise
/// `hooks_close`, never the opposite of what was asked, which a version
/// written in between would make wrong. A path that cannot be read, or a
/// service that refuses, is logged at error and the folder left as it is;
/// the next switch sets it again.
async fn reconcile(store: &Store, client: &Client, agent: &AgentId) {
    let held = match store.agent_path(agent).await {
        Ok(held) => held.path,
        Err(e) => {
            tracing::error!(
                "the path of {} was not read to set its folder after a refused switch: {e:#}",
                agent.as_str()
            );
            return;
        }
    };
    if let Err(answer) = asked(client, agent, held).await {
        tracing::error!(
            "the folder of {} was not set to its path {} after a refused switch: {}",
            agent.as_str(),
            held.word(),
            answer.status()
        );
    }
}

/// **What a switch must pass before the service is asked**: the operator
/// grant, the version the page read, and a path not the one holding. The
/// row checks each again inside its transaction.
async fn pre_checked(
    store: &Store,
    admin: &str,
    agent: &AgentId,
    path: Path,
    read: i64,
) -> anyhow::Result<Option<Response>> {
    let roles = store.roles_on(admin, agent).await?;
    if !roles.iter().any(|r| r == "operator") {
        return Ok(Some(path_refused(&PathRefusal::NotOperator)));
    }
    let held = store.agent_path(agent).await?;
    if held.version != read {
        return Ok(Some(path_refused(&PathRefusal::Admin(Refusal::Stale))));
    }
    if held.path == path {
        return Ok(Some(path_refused(&PathRefusal::Unchanged)));
    }
    Ok(None)
}

fn path_refused(refusal: &PathRefusal) -> Response {
    match refusal {
        PathRefusal::Admin(refusal) => super::admin::refused(refusal),
        PathRefusal::NotOperator => (StatusCode::FORBIDDEN, NOT_OPERATOR).into_response(),
        PathRefusal::Unchanged => (StatusCode::CONFLICT, UNCHANGED).into_response(),
    }
}

/// **`weaver-claude` asked to open or close the agent's folder**, or the
/// answer that it would not: `busy`, `planted` and `not_configured` with
/// the service's own sentence (409), anything else 503.
async fn asked(client: &Client, agent: &AgentId, path: Path) -> Result<(), Response> {
    let agent = agent.as_str().to_owned();
    let ask = match path {
        Path::Hooks => Ask::HooksOpen {
            agent,
            services: crate::claude::client::service_uids()
                .every
                .into_iter()
                .collect(),
        },
        Path::Column => Ask::HooksClose { agent },
    };
    match client.ask(&ConsoleAsk::Claude(ask)).await {
        // **A close is never refused for the account it closed** (the
        // Planner's round 1 on #507): taking an account off the folder
        // widens nothing, so only an open is checked.
        Ok(Answer::HooksFolder { .. }) if path == Path::Column => Ok(()),
        Ok(Answer::HooksFolder { uid, .. }) => {
            // **The operator's account is never a service's** (the
            // Planner's answer of 2026-12-23): `weaver-claude` refuses uid 0,
            // its own and the server's at its start, and the runner's it
            // cannot read, so the server checks the account the folder was
            // opened to against both services' uids, read at its own dial.
            let services = crate::claude::client::service_uids();
            if services.every.contains(&uid) {
                return Err((StatusCode::CONFLICT, SERVICE_ACCOUNT).into_response());
            }
            Ok(())
        }
        Ok(Answer::Refused { word, .. }) if word == "service_account" => {
            Err((StatusCode::CONFLICT, SERVICE_ACCOUNT).into_response())
        }
        // **What the session left is said with its remedy** (the Planner's
        // review of #507): a folder past the check's bounds, or holding a
        // link, stays with the hooks until the operator's account clears it.
        Ok(Answer::Refused { word, message })
            if matches!(word.as_str(), "unreadable" | "not_a_file") =>
        {
            Err((
                StatusCode::CONFLICT,
                format!(
                    "weaver-claude refused the switch ({word}): {message}. Nothing was switched. Remove what the session left in the agent's folder with the operator's account, then switch again."
                ),
            )
                .into_response())
        }
        Ok(Answer::Refused { word, message })
            if matches!(word.as_str(), "busy" | "planted" | "not_configured") =>
        {
            Err((
                StatusCode::CONFLICT,
                format!(
                    "weaver-claude refused the switch ({word}): {message}. Nothing was switched."
                ),
            )
                .into_response())
        }
        Ok(Answer::Refused { word, .. }) => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!("weaver-claude refused the switch ({word}). Nothing was switched."),
        )
            .into_response()),
        Ok(_) => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "weaver-claude answered the switch with another kind of answer. Nothing was switched.",
        )
            .into_response()),
        Err(unanswered) => Err((
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "weaver-claude did not answer the switch ({unanswered}). Nothing was switched."
            ),
        )
            .into_response()),
    }
}

/// **One agent's row on the admin's Claude Code page**: its name, the path
/// holding it and the version read, and the switch to the other.
pub struct PathRow {
    pub agent: String,
    pub name: String,
    pub path: &'static str,
    pub other: &'static str,
    pub version: i64,
}

/// **Every standing agent's row**, by box and name.
pub(super) async fn rows(store: &Store) -> anyhow::Result<Vec<PathRow>> {
    let mut out = Vec::new();
    for agent in store.agents().await? {
        if !store.agent_stands(&agent.agent_id).await? {
            continue;
        }
        let held = store.agent_path(&agent.agent_id).await?;
        out.push(PathRow {
            agent: agent.agent_id.as_str().to_owned(),
            name: agent.name,
            path: held.path.word(),
            other: match held.path {
                Path::Column => Path::Hooks.word(),
                Path::Hooks => Path::Column.word(),
            },
            version: held.version,
        });
    }
    Ok(out)
}
