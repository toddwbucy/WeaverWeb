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
//!
//! **An admin's force-close** (Spec 2.17; the operator's pick of
//! 2026-12-24) stands beside the switch, for a folder the switch back to the
//! column refuses as past the check's bounds (`unreadable`) or holding a link
//! (`not_a_file`). It takes the same order, its gate the admin grant alone
//! with a refusal text of its own, and the same reservation, counted as a
//! waiting switch. `weaver-claude`'s `hooks_force_close` closes the folder to
//! the operator's account at its top alone, refusing where the switch's own
//! check passes; the path stays `hooks`, marked (migration `0085`), so the
//! column never runs in the folder and the door acts on nothing of it. The
//! server opens no path in the folder. The mark ends at the next switch to
//! `column` that passes. **A force-close never sets the folder back** (the
//! Planner's review of #519): where it ends with no mark after the service
//! was asked, nothing more is asked, so the folder is never opened or
//! walked, and its answer says that the folder may be closed.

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
use crate::store::hooks::{FORCE_CLOSE_ACTION, ForceRefusal, PATH_ACTION, Path, PathRefusal};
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
/// What a force-close cut waiting for the reservation is told.
pub const FORCE_RESERVATION_HELD: &str = "Another act on this agent held it past the force-close's bound: a hooks act, a column run, or a switch. Nothing was closed; try again once it ends.";
/// What a switch to the path that holds is told.
pub const UNCHANGED: &str = "That path holds the agent already. Nothing was switched.";

/// **The force-close's path** (Spec 2.17).
pub const FORCE_CLOSE: &str = "/admin/claude-code/path/force-close";
/// **What a person holding no admin grant is told at a force-close**, a
/// text of its own (the operator's pick of 2026-12-24).
pub const FORCE_NOT_ADMIN: &str = "A force-close of an agent's hooks folder is an admin's alone, and you hold no admin grant. Nothing was closed.";
/// What a force-close is told where the column holds the agent.
pub const FORCE_NOT_HOOKS: &str =
    "The column holds this agent, so it has no hooks folder to force-close. Nothing was closed.";
/// What a force-close is told where the version that holds is closed.
pub const FORCE_ALREADY: &str = "This agent's hooks folder is force-closed already, and waits for the operator. Nothing was closed.";
/// **What a force-close is told where the switch's check passes**: the
/// switch is the way.
pub const FORCE_CLOSABLE: &str = "The agent's folder passes the switch's check, so a force-close is refused: switch the agent back to the column instead. Nothing was closed.";
/// **What a force-close that ended with no mark says of the folder**, where
/// `weaver-claude` closed it or may have (the Planner's review of #519):
/// nothing sets the folder back, since that would open and walk it, and a
/// force-close again is admitted, the close at the top being the same on a
/// folder closed already.
pub const FORCE_LEFT: &str = "The agent is not marked force-closed, and its hooks folder may be closed to the operator's account at its top all the same, since a force-close never opens the folder again. A force-close again closes it and marks the agent.";
/// What a force-close whose mark's commit went unanswered is told.
pub const FORCE_MARK_UNKNOWN: &str = "The agent's hooks folder is closed to the operator's account at its top, and the store did not answer the mark's commit, so whether the agent is marked is not known. Read the page again: where the agent is not marked, a force-close again marks it.";
/// **The words `weaver-claude` refuses a force-close with before its
/// close**, so nothing was closed: every other refusal is read as one the
/// close itself may have given.
const BEFORE_THE_CLOSE: [&str; 6] = [
    "planted",
    "not_configured",
    "not_found",
    "a_link",
    "superseded",
    "drafts_unreadable",
];
/// **What a force-closed agent's pages say, with the remedy** (Spec 2.17;
/// the Planner's review of #519). The session is ended first, since one
/// still running keeps the access it already holds inside the folder, the
/// close being of the folder's own entry alone. The switch it names takes
/// the admin grant, the page's, and `operator` on the agent
/// (`pre_checked`).
pub const CLOSED_SAID: &str = "An admin force-closed this agent's hooks folder, since the switch back to the column refused it: the folder held a link, or more than 4,096 entries or 16 folders deep, or an entry that could not be read. The operator's account no longer enters the folder, the column has not taken it, and the hooks act on nothing of it. A Claude Code session still running there keeps the access it already holds inside the folder. The agent needs the operator: the operator first ends the agent's Claude Code session, then, with root's authority on Weaver Web's host, removes what the session left in the agent's folder, and then a person with the admin grant and the operator grant on the agent switches it to the column on the admin's Claude Code page.";

pub(super) fn routes(seams: Seams) -> Router<Store> {
    let forced = seams.clone();
    Router::new()
        .route(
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
        .route(
            FORCE_CLOSE,
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      form: Result<Form<ForceForm>, FormRejection>| {
                    let seams = forced.clone();
                    async move {
                        no_store(match form {
                            Ok(Form(form)) => force_close(store, &seams, headers, form).await,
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
    let (store_in, agent_in) = (store.clone(), agent.clone());
    held_step(store, seams, agent, RESERVATION_HELD, move |kept| {
        switched(store_in, client, session, agent_in, path, form.read, kept)
    })
    .await
}

#[derive(Deserialize)]
pub struct ForceForm {
    agent: String,
    /// The version the page read.
    read: i64,
}

/// **An admin's force-close** (the module's header), in the admin writes'
/// order: the form parsed, the admin gate with its own text and one refusal
/// record, the agent resolved, then step four under the reservation.
async fn force_close(store: Store, seams: &Seams, headers: HeaderMap, form: ForceForm) -> Response {
    let Ok(agent) = form.agent.parse::<AgentId>() else {
        return (
            StatusCode::BAD_REQUEST,
            "an agent is ag- and sixteen lowercase hex",
        )
            .into_response();
    };
    if form.read < 0 {
        return (StatusCode::BAD_REQUEST, "a version is never under 0").into_response();
    }
    let session = match super::admin::writer_saying(
        &store,
        &seams.policy,
        &headers,
        Target::Agent(agent.as_str()),
        FORCE_CLOSE_ACTION,
        FORCE_NOT_ADMIN,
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
    let (store_in, agent_in) = (store.clone(), agent.clone());
    held_step(store, seams, agent, FORCE_RESERVATION_HELD, move |kept| {
        force_closed(store_in, client, session, agent_in, form.read, kept)
    })
    .await
}

/// **A switch's or a force-close's step four, run so a cut switch ends as
/// the path holds** and a cut force-close is said to have left the folder
/// as it is.
async fn held_step<S, F>(
    store: Store,
    seams: &Seams,
    agent: AgentId,
    held: &'static str,
    step: S,
) -> Response
where
    S: FnOnce(std::sync::Arc<std::sync::Mutex<Switching>>) -> F,
    F: std::future::Future<Output = Response> + Send + 'static,
{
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
    let (after_store, after_client, after_agent) = (store, client, agent);
    let step = step(kept);
    let task = seams.policy.steps.spawn(async move {
        let answer = step_four(&policy, step).await;
        let (guard, acted, closing, waiting, first) = {
            let mut s = switching.lock().unwrap_or_else(|e| e.into_inner());
            (
                s.guard.take(),
                std::mem::take(&mut s.acted),
                std::mem::take(&mut s.closing),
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
                "the path switch or force-close of {} was cut at its bound waiting for the agent's reservation",
                after_agent.as_str()
            );
            if let Some(first) = first
                && let Err(e) = after_store.audit_outcome(&first, false).await
            {
                tracing::error!("the outcome record of {first} was not written: {e:#}");
            }
            (StatusCode::SERVICE_UNAVAILABLE, held).into_response()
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
        // **A force-close cut after the service was asked sets nothing
        // back** (the Planner's review of #519): the step is cut only
        // before its COMMIT is sent, so no mark stands, and the folder is
        // left as closed as the service left it, never opened or walked.
        let answer = if closing {
            tracing::error!(
                "the force-close of {} was cut at its bound after the service was asked; no mark was written and its folder is left as it is",
                after_agent.as_str()
            );
            (
                StatusCode::SERVICE_UNAVAILABLE,
                format!(
                    "The force-close did not end within the write's bound, so its mark was not written. {FORCE_LEFT}"
                ),
            )
                .into_response()
        } else {
            answer
        };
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
/// no outcome of the write handled yet: a switch's `acted`, which a cut
/// sets back from the stored path, and a force-close's `closing`, which a
/// cut leaves as it is.
#[derive(Default)]
struct Switching {
    guard: Option<tokio::sync::OwnedMutexGuard<()>>,
    waiting: bool,
    first: Option<String>,
    acted: bool,
    closing: bool,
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
        reserve(&switching, &agent, &first).await;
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

/// **The agent's reservation taken**, kept in `switching` so a cut step
/// still holds it, and counted as a waiting switch until it is held, so a
/// hooks act that gets it meanwhile lets it go (`hooks::door`'s
/// `held_act`).
async fn reserve(
    switching: &std::sync::Arc<std::sync::Mutex<Switching>>,
    agent: &AgentId,
    first: &str,
) {
    let reservation = super::claude_code::reserved(agent.as_str());
    {
        let mut s = switching.lock().unwrap_or_else(|e| e.into_inner());
        s.waiting = true;
        s.first = Some(first.to_owned());
    }
    let waits = super::claude_code::SwitchWaits::begin(agent.as_str());
    let held = reservation.lock_owned().await;
    drop(waits);
    let mut s = switching.lock().unwrap_or_else(|e| e.into_inner());
    s.guard = Some(held);
    s.waiting = false;
    s.first = None;
}

/// **The force-close's step four**, bounded by the write's deadline: the
/// first record, the reservation, the checks (the hooks hold the version
/// the page read, not closed already), `weaver-claude`'s
/// `hooks_force_close`, then the mark's row and its `ok` outcome, which
/// check it all again.
async fn force_closed(
    store: Store,
    client: Client,
    session: super::gate::Session,
    agent: AgentId,
    read: i64,
    switching: std::sync::Arc<std::sync::Mutex<Switching>>,
) -> Response {
    let closing = |now: bool| {
        switching.lock().unwrap_or_else(|e| e.into_inner()).closing = now;
    };
    let first = match first_of(
        &store,
        &session,
        Target::Agent(agent.as_str()),
        FORCE_CLOSE_ACTION,
    )
    .await
    {
        Ok(first) => first,
        Err(answer) => return answer,
    };
    let failed = |store: Store, first: String| async move {
        if let Err(e) = store.audit_outcome(&first, false).await {
            tracing::error!("the outcome record of {first} was not written: {e:#}");
        }
    };
    // **The switch's own reservation**, so a force-close never interleaves
    // with a switch, a column send or a hooks act.
    reserve(&switching, &agent, &first).await;
    let refusal = match store.agent_path(&agent).await {
        Ok(held) if held.version != read => Some(ForceRefusal::Admin(Refusal::Stale)),
        Ok(held) if held.path != Path::Hooks => Some(ForceRefusal::NotHooks),
        Ok(held) if held.closed.is_some() => Some(ForceRefusal::Already),
        Ok(_) => None,
        Err(e) => {
            failed(store, first).await;
            return fault(e);
        }
    };
    if let Some(refusal) = refusal {
        failed(store, first).await;
        return force_refused(&refusal);
    }
    // **From here the folder may be closed, and nothing sets it back** (the
    // Planner's review of #519; the operator's pick of 2026-12-24, that a
    // force-close never walks the folder): `reconcile` would ask
    // `hooks_open` under the hooks, which walks the folder and writes the
    // operator's account back onto each entry. So a force-close that ends
    // with no mark asks nothing more. Closing more widens nothing, the
    // answer says what the folder is left as, and a force-close again
    // closes it and marks the agent.
    //
    // **`closing` stays set until the outcome's write has ended, wherever
    // the folder may be closed** (CodeRabbit's review of #519): the step's
    // bound may cut it during that write, its COMMIT never marked sent, and
    // the step's caller then reads `closing` to say what the folder is left
    // as. Where it is known that this force-close closed nothing, it is
    // cleared before the write, so a cut there is told that the write was
    // not made and never that the folder may be closed.
    closing(true);
    let reason = match force_asked(&client, &agent).await {
        Ok(reason) => reason,
        Err(unmade) => {
            if !unmade.left {
                closing(false);
            }
            failed(store, first).await;
            closing(false);
            return unmade.answer;
        }
    };
    let written = store
        .agent_path_force_close(
            &session.person_id,
            session.session_id,
            &first,
            &agent,
            read,
            &reason,
        )
        .await;
    // **Which of these ends the bound can still cut**: a refusal, and an
    // error from before the COMMIT was sent, each at its `failed` outcome's
    // write, where `closing` therefore still stands. A mark that landed, a
    // commit left unknown and one read back as absent come after the COMMIT
    // was sent, when the step's deadline is read no more
    // (`deadline::until_commit`).
    let answer = match written {
        Ok(Ok(())) => (
            StatusCode::SEE_OTHER,
            [(axum::http::header::LOCATION, PAGE)],
        )
            .into_response(),
        Ok(Err(refusal)) => {
            // A column's version and a version closed already keep their
            // own texts, their folders closed before this close
            // (`force_refused_closed`), so a cut is told no more of them.
            if !matches!(refusal, ForceRefusal::Admin(_)) {
                closing(false);
            }
            failed(store, first).await;
            force_refused_closed(&refusal)
        }
        Err(e) if e.is::<crate::store::commit::OutcomeUnknown>() => {
            tracing::error!(
                "the force-close of {} closed its folder, and its mark's commit went unanswered: {e:#}",
                agent.as_str()
            );
            (StatusCode::INTERNAL_SERVER_ERROR, FORCE_MARK_UNKNOWN).into_response()
        }
        Err(e) => {
            tracing::error!(
                "the force-close of {} closed its folder, and its mark was not written: {e:#}",
                agent.as_str()
            );
            failed(store, first).await;
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("The store failed the force-close's mark. {FORCE_LEFT}"),
            )
                .into_response()
        }
    };
    closing(false);
    answer
}

fn force_refused(refusal: &ForceRefusal) -> Response {
    match refusal {
        ForceRefusal::Admin(refusal) => super::admin::refused(refusal),
        ForceRefusal::NotHooks => (StatusCode::CONFLICT, FORCE_NOT_HOOKS).into_response(),
        ForceRefusal::Already => (StatusCode::CONFLICT, FORCE_ALREADY).into_response(),
    }
}

/// **The mark refused after `weaver-claude` closed the folder**: the
/// refusal's own status and reason, then what the folder is left as, since
/// nothing sets it back. A column's version and a version closed already
/// keep their own texts: their folders were closed before this close, which
/// changed nothing.
fn force_refused_closed(refusal: &ForceRefusal) -> Response {
    match refusal {
        ForceRefusal::Admin(refusal) => (
            super::admin::refused(refusal).status(),
            format!("The force-close's mark was refused: {refusal}. {FORCE_LEFT}"),
        )
            .into_response(),
        ForceRefusal::NotHooks | ForceRefusal::Already => force_refused(refusal),
    }
}

/// **A force-close `weaver-claude` did not make as asked**: the answer, and
/// whether the folder may be closed all the same (`left`), which is false
/// only where it is known that nothing was closed.
struct Unmade {
    answer: Response,
    left: bool,
}

/// **`weaver-claude` asked to force-close the agent's folder**: the word
/// the switch's check refused with, `unreadable` or `not_a_file`, or the
/// answer that it would not, `closable` the switch being the way. **"Nothing
/// was closed" is said only where that is known** (the Planner's review of
/// #519): a refusal the service gives before its close, and an ask whose
/// line never went out. Any other end, an ask sent and not answered among
/// them, says the folder may be closed, and is `left` (CodeRabbit's review
/// of #519), so the step keeps saying so until its outcome is written.
async fn force_asked(client: &Client, agent: &AgentId) -> Result<String, Unmade> {
    let ask = Ask::HooksForceClose {
        agent: agent.as_str().to_owned(),
    };
    let nothing = |answer: Response| Unmade {
        answer,
        left: false,
    };
    let left = |why: String| Unmade {
        answer: (
            StatusCode::SERVICE_UNAVAILABLE,
            format!("{why} {FORCE_LEFT}"),
        )
            .into_response(),
        left: true,
    };
    match client.ask(&ConsoleAsk::Claude(ask)).await {
        Ok(Answer::HooksForceClosed { reason, .. })
            if matches!(reason.as_str(), "unreadable" | "not_a_file") =>
        {
            Ok(reason)
        }
        Ok(Answer::Refused { word, .. }) if word == "closable" => Err(nothing(
            (StatusCode::CONFLICT, FORCE_CLOSABLE).into_response(),
        )),
        Ok(Answer::Refused { word, message }) if BEFORE_THE_CLOSE.contains(&word.as_str()) => Err(nothing((
            StatusCode::CONFLICT,
            format!(
                "weaver-claude refused the force-close ({word}): {message}. A force-close is only for a folder past the switch's bounds or holding a link. Nothing was closed."
            ),
        )
            .into_response())),
        Ok(Answer::Refused { word, .. }) => Err(left(format!(
            "weaver-claude refused the force-close ({word})."
        ))),
        Ok(_) => Err(left(
            "weaver-claude answered the force-close with another kind of answer.".to_owned(),
        )),
        Err(unanswered) if !unanswered.sent() => Err(nothing((
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "weaver-claude was not asked the force-close ({unanswered}). Nothing was closed."
            ),
        )
            .into_response())),
        Err(unanswered) => Err(left(format!(
            "weaver-claude did not answer the force-close ({unanswered})."
        ))),
    }
}

/// **The folder set from the path the store holds** (the Planner's round 1
/// on #507), after a switch the service acted on and the row or a later
/// check refused: `hooks_open` where the hooks hold the agent, otherwise
/// `hooks_close`, never the opposite of what was asked, which a version
/// written in between would make wrong; a force-closed version asks
/// nothing, its folder staying closed. A path that cannot be read, or a
/// service that refuses, is logged at error and the folder left as it is;
/// the next switch sets it again.
async fn reconcile(store: &Store, client: &Client, agent: &AgentId) {
    let held = match store.agent_path(agent).await {
        // **A force-closed folder stays closed** (Spec 2.17): its version
        // holds the folder shut at its top, and what a refused switch
        // asked of the service only closed more, so nothing is asked.
        Ok(held) if held.closed.is_some() => {
            tracing::warn!(
                "the folder of {} stays force-closed after a refused switch",
                agent.as_str()
            );
            return;
        }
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
                    "weaver-claude refused the switch ({word}): {message}. Nothing was switched. Remove what the session left in the agent's folder with the operator's account, then switch again; meanwhile an admin may force-close the folder, the agent's Claude Code session ended first."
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
    /// **The force-close's word on the version that holds**, none where
    /// none was made (Spec 2.17).
    pub closed: Option<String>,
    /// Whether the force-close is offered: under `hooks`, not closed.
    pub force: bool,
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
            force: held.path == Path::Hooks && held.closed.is_none(),
            closed: held.closed.map(|c| c.reason),
        });
    }
    Ok(out)
}
