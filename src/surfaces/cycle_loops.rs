//! conforms: web-the-loop-lane-lays-reads-and-removes-loops-by-name
//!
//! **The Loop lane's loops** (Spec 6.5, act d; the operator's approval of
//! s115 on 2026-12-18): the agent's laid loops, asked of admin through
//! admin-con at the operator contract's version 10. The cycle page's left
//! column (`open=loops`) draws the forms by the person's grants and asks
//! nothing itself: a GET sends no frame and writes no record. Each form's
//! POST is one person's held ask, audited as the listener audits it:
//!
//! - `POST /agents/{agent}/cycle/loops/list`: the laid loops (`read-loop`);
//! - `POST /agents/{agent}/cycle/loops/read`, `name`: one loop's text
//!   (`read-loop`);
//! - `POST /agents/{agent}/cycle/loops/install`, `name` and `max_decodes`:
//!   the console's saved head laid as that loop at that cap
//!   (`install-loop`), through `gate_enrollment::Console` as the Loop tab's
//!   install, so gate-con's enrollment after it stands;
//! - `POST /agents/{agent}/cycle/loops/remove`, `name`: the loop removed
//!   (`remove-loop`).
//!
//! The steps are the Loop tab's (`surfaces::loop_install`): the agent's
//! identity and the form parsed (400, no record: a name out of the
//! contract's grammar or `wires`, a cap outside 1 to 63), the session, the
//! admission (shed: 503, no record), the grant (none: 404 as an unknown
//! agent, one refusal record), then the ask in a task the request cannot
//! cut, answered at the silence bound (202 past it). The listener checks
//! the grant's line, the ceiling and the `named` capability, each refusal
//! one record. The answer page says each laid loop against the latest
//! `load` the window holds, by name and digest (`cycle::loop_status`). An
//! install or a removal changes no running agent: the next load runs what
//! is laid, and the page says so. The old Loop tab keeps installing and
//! reading `default` alone (the operator's answer Q4).

use std::collections::BTreeSet;

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::post;
use serde::Deserialize;

use crate::cycle::{Reader, loop_status};
use crate::link::frames::VerbOutcome;
use crate::link::listener::{Act, LoopBack, LoopName, LoopsBack};
use crate::store::Store;
use crate::store::identity::is_agent_id;
use crate::surfaces::loop_install::{
    Admitted, NOT_CONFIRMED, NOTHING_SAVED, admitted, in_its_words, refused_answer, unconfirmed,
};
use crate::surfaces::reading::{Seams, fault, refusal_status};

/// The list's refusal records' action.
pub const LIST_ACTION: &str = "loops list";
/// A read by name's.
pub const READ_ACTION: &str = "loop read by name";
/// A named install's.
pub const INSTALL_ACTION: &str = "loop install by name";
/// A removal's.
pub const REMOVE_ACTION: &str = "loop remove";

/// **What an install or a removal changes**, said beside every form and on
/// every answer.
pub const LOOPS_NOTE: &str =
    "An install or a removal changes no running agent: the next load runs what is laid.";
/// No grant the person holds carries a loop's ask.
pub const NO_LOOP_GRANT: &str = "No grant you hold on this agent carries a loop's ask.";
/// A read answered `none`.
pub const NO_SUCH_LOOP: &str = "admin has no loop of that name laid.";
/// A form not of its shape.
pub const NOT_THE_FORM: &str =
    "the form is not this ask's: a loop's name, and for an install a cap from 1 to 63";
/// A cap outside the contract's range.
pub const CAP_OUTSIDE: &str = "the cap is outside 1 to 63";

#[derive(Debug, Deserialize)]
pub struct NameForm {
    name: String,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
pub struct InstallForm {
    name: String,
    max_decodes: u64,
}

/// **The left column's forms** (`open=loops`), each by its grant.
pub(crate) struct LoopForms {
    pub(crate) note: &'static str,
    /// `read-loop`: the list and a read by name.
    pub(crate) read: bool,
    /// `install-loop`: the saved head's version, or why it is not offered.
    pub(crate) install: Option<Result<i32, &'static str>>,
    /// `remove-loop`.
    pub(crate) remove: bool,
    pub(crate) none: Option<&'static str>,
}

/// **The forms a person's grants carry**, the install's by the saved head.
pub(crate) fn forms(granted: &BTreeSet<String>, head: Option<i32>) -> LoopForms {
    let read = granted.contains("read-loop");
    let install = (cfg!(feature = "enrollment") && granted.contains("install-loop"))
        .then(|| head.ok_or(NOTHING_SAVED));
    let remove = granted.contains("remove-loop");
    LoopForms {
        note: LOOPS_NOTE,
        read,
        none: (!read && install.is_none() && !remove).then_some(NO_LOOP_GRANT),
        install,
        remove,
    }
}

/// The cycle's loops' routes, taking the reading surface's seams.
pub fn routes(seams: Seams) -> Router<Store> {
    let (list_seams, read_seams, remove_seams) = (seams.clone(), seams.clone(), seams.clone());
    #[cfg(feature = "enrollment")]
    let router = {
        let install_seams = seams.clone();
        Router::new().route(
            "/agents/{agent}/cycle/loops/install",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<InstallForm>, FormRejection>| {
                    let seams = install_seams.clone();
                    async move {
                        let which = match form {
                            Ok(Form(f)) => judged_install(&f.name, f.max_decodes),
                            Err(_) => Err(NOT_THE_FORM.to_owned()),
                        };
                        ask(store, &seams, headers, agent, which).await
                    }
                },
            ),
        )
    };
    #[cfg(not(feature = "enrollment"))]
    let router = {
        let _ = seams;
        Router::new()
    };
    router
        .route(
            "/agents/{agent}/cycle/loops/list",
            post(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = list_seams.clone();
                    async move { ask(store, &seams, headers, agent, Ok(Which::List)).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/cycle/loops/read",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<NameForm>, FormRejection>| {
                    let seams = read_seams.clone();
                    async move {
                        let which = named(form).map(Which::Read);
                        ask(store, &seams, headers, agent, which).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/cycle/loops/remove",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<NameForm>, FormRejection>| {
                    let seams = remove_seams.clone();
                    async move {
                        let which = named(form).map(Which::Remove);
                        ask(store, &seams, headers, agent, which).await
                    }
                },
            ),
        )
}

/// **The ask a form names.**
enum Which {
    List,
    Read(LoopName),
    Remove(LoopName),
    #[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
    Install(LoopName, u64),
}

impl Which {
    fn action(&self) -> &'static str {
        match self {
            Which::List => LIST_ACTION,
            Which::Read(_) => READ_ACTION,
            Which::Remove(_) => REMOVE_ACTION,
            Which::Install(..) => INSTALL_ACTION,
        }
    }
}

/// A name form's loop, judged by the contract's grammar.
fn named(form: Result<Form<NameForm>, FormRejection>) -> Result<LoopName, String> {
    match form {
        Ok(Form(f)) => LoopName::new(&f.name),
        Err(_) => Err(NOT_THE_FORM.to_owned()),
    }
}

/// An install form's loop and cap, judged.
#[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
fn judged_install(name: &str, cap: u64) -> Result<Which, String> {
    let name = LoopName::new(name)?;
    if !crate::link::admin_service::MAX_DECODES.contains(&cap) {
        return Err(CAP_OUTSIDE.to_owned());
    }
    Ok(Which::Install(name, cap))
}

/// The install's answer page's heading.
const INSTALLED: &str = "A loop installed by name";

/// A member of admin's answer, said as it came.
fn member(outcome: &VerbOutcome, key: &str) -> String {
    outcome
        .answer
        .as_ref()
        .and_then(|a| a.get(key))
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        })
        .unwrap_or_default()
}

/// **What came back.**
enum Back {
    Listed(LoopsBack),
    Read(LoopBack),
    Removed(VerbOutcome),
    #[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
    Installed(VerbOutcome),
}

/// One laid loop on the answer page.
struct LoopRow {
    name: String,
    max_decodes: String,
    sha256: String,
    bytes: String,
    laid: String,
    status: &'static str,
}

#[derive(Template)]
#[template(path = "cycle_loops.html")]
struct LoopsPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    what: &'static str,
    pending: bool,
    said: String,
    rows: Vec<LoopRow>,
    text: Option<String>,
    read: bool,
    remove: bool,
    note: &'static str,
}

/// **One ask of the loops** (Spec 6.5, act d).
async fn ask(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    which: Result<Which, String>,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let which = match which {
        Ok(which) => which,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let Admitted {
        id,
        asker,
        name,
        admission,
    } = match admitted(&store, seams, &headers, &agent, which.action()).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    let person = asker.person_id.clone();
    let (what, task) = match which {
        Which::List => {
            let (listener, task_agent) = (seams.asker.clone(), id.clone());
            (
                "The laid loops",
                tokio::spawn(async move {
                    let (_admission, asked) = listener
                        .ask_under(admission, &asker, &task_agent, Act::ListLoops)
                        .await;
                    asked?.loops_read().await.map(Back::Listed)
                }),
            )
        }
        Which::Read(loop_name) => {
            let (listener, task_agent) = (seams.asker.clone(), id.clone());
            (
                "A loop read by name",
                tokio::spawn(async move {
                    let (_admission, asked) = listener
                        .ask_under(
                            admission,
                            &asker,
                            &task_agent,
                            Act::ReadNamedLoop(loop_name),
                        )
                        .await;
                    asked?.loop_read().await.map(Back::Read)
                }),
            )
        }
        Which::Remove(loop_name) => {
            let (listener, task_agent) = (seams.asker.clone(), id.clone());
            (
                "A loop removed",
                tokio::spawn(async move {
                    let (_admission, asked) = listener
                        .ask_under(admission, &asker, &task_agent, Act::RemoveLoop(loop_name))
                        .await;
                    asked?.answer().await.map(Back::Removed)
                }),
            )
        }
        Which::Install(loop_name, cap) => {
            #[cfg(feature = "enrollment")]
            {
                let head = match store.loop_head(&id).await {
                    Ok(Some(head)) => head,
                    Ok(None) => return (StatusCode::CONFLICT, NOTHING_SAVED).into_response(),
                    Err(e) => return fault(e),
                };
                let install = match crate::link::listener::LoopInstall::new(
                    &head.loop_id,
                    &head.sha256,
                    head.text.into_bytes(),
                )
                .and_then(|i| i.named(loop_name.as_str(), Some(cap)))
                {
                    Ok(install) => install,
                    Err(why) => {
                        return fault(anyhow::anyhow!("the saved head is not installable: {why}"));
                    }
                };
                let (listener, task_store, authority, cfg, task_agent) = (
                    seams.asker.clone(),
                    store.clone(),
                    seams.authority.clone(),
                    seams.cfg.clone(),
                    id.clone(),
                );
                (
                    INSTALLED,
                    tokio::spawn(async move {
                        crate::link::gate_enrollment::Console {
                            listener: &listener,
                            store: &task_store,
                            authority: &authority,
                            cfg: &cfg,
                        }
                        .install_loop_admitted(admission, &asker, &task_agent, install)
                        .await
                        .map(|installed| Back::Installed(installed.outcome))
                    }),
                )
            }
            #[cfg(not(feature = "enrollment"))]
            {
                let _ = (loop_name, cap, admission, asker);
                return (StatusCode::NOT_FOUND, "no install here").into_response();
            }
        }
    };
    let mut rows = Vec::new();
    let mut text = None;
    let load = Reader::new(seams.windows.clone()).latest_load(id.as_str());
    let (status, pending, said) = match tokio::time::timeout(seams.asker.silence(), task).await {
        Ok(Ok(Ok(Back::Listed(LoopsBack::Listed(loops))))) => {
            rows = loops
                .iter()
                .map(|l| LoopRow {
                    name: l.name.clone(),
                    max_decodes: l.max_decodes.to_string(),
                    sha256: l.sha256.clone(),
                    bytes: l.bytes.to_string(),
                    laid: l.laid.clone(),
                    status: loop_status(load.as_ref(), &l.name, &l.sha256),
                })
                .collect();
            let said = format!("admin lists {} laid loops.", loops.len());
            (StatusCode::OK, false, said)
        }
        Ok(Ok(Ok(Back::Listed(LoopsBack::Refused(outcome)))))
        | Ok(Ok(Ok(Back::Read(LoopBack::Refused(outcome))))) => (
            StatusCode::OK,
            false,
            format!("admin's refusal, in its words: {}", in_its_words(&outcome)),
        ),
        Ok(Ok(Ok(Back::Read(LoopBack::Laid {
            sha256,
            laid,
            bytes,
            name: laid_name,
            max_decodes,
        })))) => {
            let loop_name = laid_name.unwrap_or_default();
            let size = bytes.len();
            text = String::from_utf8(bytes).ok();
            rows.push(LoopRow {
                status: loop_status(load.as_ref(), &loop_name, &sha256),
                name: loop_name,
                max_decodes: max_decodes.map(|c| c.to_string()).unwrap_or_default(),
                sha256,
                bytes: size.to_string(),
                laid,
            });
            let said = if text.is_some() {
                "admin read the loop laid.".to_owned()
            } else {
                "admin read the loop laid; its file is not UTF-8, so its text is not drawn."
                    .to_owned()
            };
            (StatusCode::OK, false, said)
        }
        Ok(Ok(Ok(Back::Read(LoopBack::None)))) => (StatusCode::OK, false, NO_SUCH_LOOP.to_owned()),
        Ok(Ok(Ok(Back::Removed(outcome)))) => {
            let said = if outcome.exit_code == Some(0) {
                format!("admin removed the loop {}.", member(&outcome, "name"))
            } else {
                format!("admin's refusal, in its words: {}", in_its_words(&outcome))
            };
            (StatusCode::OK, false, said)
        }
        Ok(Ok(Ok(Back::Installed(outcome)))) => {
            let said = if outcome.exit_code == Some(0) {
                format!(
                    "admin laid the loop {} at max_decodes {}: sha256 {}, {} bytes, the saved head.",
                    member(&outcome, "name"),
                    member(&outcome, "max_decodes"),
                    member(&outcome, "sha256"),
                    member(&outcome, "bytes")
                )
            } else {
                format!("admin's refusal, in its words: {}", in_its_words(&outcome))
            };
            (StatusCode::OK, false, said)
        }
        // **Sent and not confirmed is no refusal**: an install or a
        // removal may have happened with no answer read here.
        Ok(Ok(Err(refused))) if unconfirmed(&refused) => (
            StatusCode::BAD_GATEWAY,
            false,
            if what == INSTALLED {
                format!("{NOT_CONFIRMED} ({refused})")
            } else {
                format!("sent and not confirmed: {refused}")
            },
        ),
        Ok(Ok(Err(refused))) => {
            if let Some(answer) = refused_answer(&refused) {
                return answer;
            }
            (
                refusal_status(&refused),
                false,
                format!("not asked: {refused}"),
            )
        }
        Ok(Err(e)) => return fault(anyhow::anyhow!("the loop's ask's task ended: {e}")),
        Err(_) => (
            StatusCode::ACCEPTED,
            true,
            "The ask runs on past the page's wait; list the loops again for what it did."
                .to_owned(),
        ),
    };
    let read = async {
        let admin = store.is_admin(&person).await?;
        let chrome = super::Chrome::for_agent(&store, &person, &agent).await?;
        let granted = store.verbs_on(&person, &id).await?;
        Ok::<_, anyhow::Error>((admin, chrome, granted))
    };
    let (admin, chrome, granted) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let page = LoopsPage {
        here: "agents",
        who: name,
        admin,
        chrome,
        agent_id: agent,
        what,
        pending,
        said,
        rows,
        text,
        read: granted.contains("read-loop"),
        remove: granted.contains("remove-loop"),
        note: LOOPS_NOTE,
    };
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
