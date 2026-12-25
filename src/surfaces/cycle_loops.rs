//! conforms: web-the-loop-lane-lays-reads-and-removes-loops-by-name
//! conforms: web-the-console-installs-a-saved-version-and-reads-it-back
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
//! - `POST /agents/{agent}/cycle/loops/install`, `name`, `max_decodes` and
//!   `loop_id`: the saved version the button named laid as that loop at
//!   that cap (`install-loop`), never a version saved after the page was
//!   drawn, through `gate_enrollment::Console` as the Loop tab's install, so
//!   gate-con's enrollment after it stands and the answer says what came of
//!   it;
//! - `POST /agents/{agent}/cycle/loops/remove`, `name`: the loop removed
//!   (`remove-loop`).
//!
//! The steps are every ask's (`surfaces::ask`): the agent's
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
//!
//! **A loop's install, said**: the sentences an install says here, on the
//! board's Install while it stands and through the hooks' door
//! ([`NO_SUCH_VERSION`], [`NOTHING_SAVED`], [`INSTALL_NOT_GRANTED`],
//! [`NOT_CONFIRMED`], [`GATE_NOT_ASKED_UNCONFIRMED`]), the `lp-` identity's
//! shape ([`is_loop_id`]) and what came of gate-con (`gate_said`). They
//! stood in `surfaces::loop_install` until the three old views began to
//! retire (the operator's ruling of 2026-12-18).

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
#[cfg(feature = "enrollment")]
use crate::link::gate_enrollment::{Gate, Installed, Step};
use crate::link::listener::{Act, LoopBack, LoopName, LoopsBack};
#[cfg(feature = "enrollment")]
use crate::link::register::CredentialState;
use crate::store::Store;
use crate::store::identity::is_agent_id;
use crate::surfaces::ask::{
    Admitted, Came, Heads, admitted, in_its_words, refused_answer, unconfirmed,
};
use crate::surfaces::reading::{Seams, fault, refusal_status, session_of};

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
/// **An install under a name already laid** (the contract's section 8.9,
/// version 10), said beside the install's form and on its answer.
pub const INSTALL_REPLACES: &str = "An install under a name already laid replaces that loop alone.";
/// **A loop's name, as the browser is told it** beside the input's
/// pattern, the contract's grammar (section 8.9).
pub const NAME_RULE: &str = "1 to 64 of a to z, 0 to 9 and -, other than wires";
/// A cap, as the browser is told it.
pub const CAP_RULE: &str = "a whole number from 1 to 63";
/// An ask still running when the page answers.
pub const PAST_THE_WAIT: &str =
    "The ask runs on past the page's wait; list the loops again for what it did.";
/// The heading of a form refused before any ask.
pub const FORM_REFUSED: &str = "A loop's form refused";

/// A version not among the agent's.
pub const NO_SUCH_VERSION: &str = "No saved version of this agent has that identity.";
/// Why an ask is not offered: the person's grants.
pub const INSTALL_NOT_GRANTED: &str = "Your grants on this agent do not carry install-loop.";
/// Why an install is not offered: nothing saved.
pub const NOTHING_SAVED: &str =
    "No version is saved for this agent; save one, and Install lays that version.";
/// **An install sent and not answered**: admin may have laid the file.
pub const NOT_CONFIRMED: &str = "The install was not confirmed: admin may have laid the file with no answer of it read here, so Read back shows what is laid";
/// gate-con, where the install was not confirmed.
pub const GATE_NOT_ASKED_UNCONFIRMED: &str =
    "gate-con: nothing asked, since the install was not confirmed.";
/// **gate-con, where another install held the agent's enrollment lock past
/// this one's wait** (Spec 7.4, 8.2): a fixed sentence, since this install
/// read no row and asked nothing, and so has nothing of its own to quote.
pub const GATE_ANOTHER_ENROLLING: &str = "gate-con: not asked, since another install was enrolling this agent's gate-con and had not ended within this install's wait; this install asked nothing and wrote nothing, and a later install that lands enrolls it where that one left its credential none.";

/// The `lp-` identity's shape: `lp-` and sixteen lowercase hex digits.
pub(crate) fn is_loop_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("lp-")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **What came of gate-con, said** (Spec 7.4, 8.2).
#[cfg(feature = "enrollment")]
pub fn gate_said(gate: &Gate) -> String {
    match gate {
        Gate::NotAsked => "gate-con: nothing asked, since the install did not land.".to_owned(),
        Gate::AlreadyEnrolled(state) => format!(
            "gate-con: enrolled already, its credential {}; nothing asked.",
            match state {
                CredentialState::Live => "live",
                CredentialState::Revoked => "revoked",
                CredentialState::None => "none",
            }
        ),
        Gate::AnotherEnrolling => GATE_ANOTHER_ENROLLING.to_owned(),
        Gate::NotFromHooks => "gate-con: not enrolled from the hooks, since a session mints no credential; a person's install on the agent page enrolls it.".to_owned(),
        Gate::NotCarried => "gate-con: not enrolled here, since admin's service speaks an earlier version of the operator contract; a later install enrolls it.".to_owned(),
        Gate::Enrolled {
            fingerprint,
            config_sha256,
        } => format!(
            "gate-con: enrolled, its certificate's fingerprint {fingerprint}; the box laid its config, sha256 {config_sha256}."
        ),
        Gate::Stopped { step, why } => match step {
            Step::Adopt => format!(
                "gate-con: its credential is live and the box did not lay its config ({why}); from now on the register's verbs alone move it."
            ),
            // **Nothing was written**: the row read `none` and the
            // enrollment stopped before its write.
            Step::Request | Step::Verify => format!(
                "gate-con: not enrolled, stopped at {} ({why}); nothing was written, so its credential still reads none, and a later install that lands where admin-con states gate enrolls it.",
                if matches!(step, Step::Request) {
                    "its request"
                } else {
                    "the request's signature"
                }
            ),
            // **Not confirmed**: the row was not read, or the write's
            // outcome may be unknown, so the page promises nothing.
            Step::Row | Step::Sign => format!(
                "gate-con: not confirmed enrolled, stopped at {} ({why}); whether its credential moved is not confirmed here, so read it on the Register page: where it reads none, a later install that lands where admin-con states gate enrolls it.",
                if matches!(step, Step::Row) {
                    "the agent's row"
                } else {
                    "the signature and the register's write"
                }
            ),
        },
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameForm {
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
pub struct InstallForm {
    name: String,
    max_decodes: u64,
    /// The saved version the button names, so a version saved after the
    /// page was drawn is never the one laid.
    loop_id: String,
}

/// **The saved version an install form offers**: its number and its
/// identity, which the form carries.
pub(crate) struct Offered {
    pub(crate) version: i32,
    pub(crate) loop_id: String,
}

/// **The left column's forms** (`open=loops`), each by its grant.
pub(crate) struct LoopForms {
    pub(crate) note: &'static str,
    /// `read-loop`: the list and a read by name.
    pub(crate) read: bool,
    /// `install-loop`: the saved head's version, or why it is not offered.
    pub(crate) install: Option<Result<Offered, &'static str>>,
    pub(crate) replaces: &'static str,
    pub(crate) name_rule: &'static str,
    pub(crate) cap_rule: &'static str,
    /// `remove-loop`.
    pub(crate) remove: bool,
    pub(crate) none: Option<&'static str>,
}

/// **The forms a person's grants carry**, the install's by the saved head.
pub(crate) fn forms(granted: &BTreeSet<String>, head: Option<Offered>) -> LoopForms {
    let read = granted.contains("read-loop");
    let install = (cfg!(feature = "enrollment") && granted.contains("install-loop"))
        .then(|| head.ok_or(NOTHING_SAVED));
    let remove = granted.contains("remove-loop");
    LoopForms {
        note: LOOPS_NOTE,
        read,
        none: (!read && install.is_none() && !remove).then_some(NO_LOOP_GRANT),
        install,
        replaces: INSTALL_REPLACES,
        name_rule: NAME_RULE,
        cap_rule: CAP_RULE,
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
                            Ok(Form(f)) => judged_install(&f.name, f.max_decodes, &f.loop_id),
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
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: axum::body::Bytes| {
                    let seams = list_seams.clone();
                    async move {
                        // **The list's form carries no field**: any body is
                        // a form of another shape, refused before any ask.
                        let which = if body.is_empty() {
                            Ok(Which::List)
                        } else {
                            Err(NOT_THE_FORM.to_owned())
                        };
                        ask(store, &seams, headers, agent, which).await
                    }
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
    /// The name, the cap and the saved version's identity.
    #[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
    Install(LoopName, u64, String),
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

/// An install form's loop, cap and saved version, judged.
#[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
fn judged_install(name: &str, cap: u64, loop_id: &str) -> Result<Which, String> {
    let name = LoopName::new(name)?;
    if !crate::link::admin_service::MAX_DECODES.contains(&cap) {
        return Err(CAP_OUTSIDE.to_owned());
    }
    if !is_loop_id(loop_id) {
        return Err(NOT_THE_FORM.to_owned());
    }
    Ok(Which::Install(name, cap, loop_id.to_owned()))
}

/// **The answer page's headings**, each ask's four by what came of it
/// (#486's review round 2: a heading never says the ask happened where the
/// answer does not). The first of each is the ask's own, said only where
/// admin answered it.
const LISTED: &str = "The laid loops";
const READ: &str = "A loop read by name";
const INSTALLED: &str = "A loop installed by name";
const REMOVED: &str = "A loop removed";
pub(crate) const LIST_HEADS: Heads = Heads {
    landed: LISTED,
    answered: "The laid loops' read answered",
    unanswered: "The laid loops' read asked, its answer not read",
    not_asked: "The laid loops not read",
};
pub(crate) const READ_HEADS: Heads = Heads {
    landed: READ,
    answered: "A loop's read answered",
    unanswered: "A loop's read asked, its answer not read",
    not_asked: "A loop not read",
};
pub(crate) const INSTALL_HEADS: Heads = Heads {
    landed: INSTALLED,
    answered: "A loop's install answered",
    unanswered: "A loop's install asked, its answer not read",
    not_asked: "A loop not installed",
};
pub(crate) const REMOVE_HEADS: Heads = Heads {
    landed: REMOVED,
    answered: "A loop's removal answered",
    unanswered: "A loop's removal asked, its answer not read",
    not_asked: "A loop not removed",
};

/// The headings of the ask whose own heading is `what`.
fn heads(what: &str) -> &'static Heads {
    match what {
        INSTALLED => &INSTALL_HEADS,
        REMOVED => &REMOVE_HEADS,
        READ => &READ_HEADS,
        _ => &LIST_HEADS,
    }
}

/// Landed where admin answered exit 0, answered otherwise.
fn landed_at(outcome: &VerbOutcome) -> Came {
    if outcome.exit_code == Some(0) {
        Came::Landed
    } else {
        Came::Answered
    }
}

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
    #[cfg(feature = "enrollment")]
    Installed(Installed),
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
    /// A form refused before any ask: its reason is drawn as a refusal.
    refused: bool,
    /// What came of gate-con, on an install's answer.
    gate: Option<String>,
    /// The install's sentence on a name already laid, on its answer.
    replaces: Option<&'static str>,
}

/// The page, served under `status` and never cached.
fn served(status: StatusCode, page: LoopsPage) -> Response {
    match page.render() {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **A form refused before any ask** (Spec 6.5, act d): `status` and its
/// reason on the framed page, with the way back to the loops. The session
/// is read for the frame alone: no record is written and nothing is sent,
/// whatever the person's grants.
async fn refused_form(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: String,
    status: StatusCode,
    why: String,
) -> Response {
    let session = match session_of(store, &seams.policy, headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    served(
        status,
        LoopsPage {
            here: "agents",
            who: session.name,
            admin,
            chrome,
            agent_id: agent,
            what: FORM_REFUSED,
            pending: false,
            said: why,
            rows: Vec::new(),
            text: None,
            read: false,
            remove: false,
            note: LOOPS_NOTE,
            refused: true,
            gate: None,
            replaces: None,
        },
    )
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
        Err(why) => {
            return refused_form(&store, seams, &headers, agent, StatusCode::BAD_REQUEST, why)
                .await;
        }
    };
    // **The name asked**, by which a read's status is said, whatever name
    // admin's answer carries.
    let asked_name = match &which {
        Which::Read(name) | Which::Remove(name) | Which::Install(name, ..) => {
            Some(name.as_str().to_owned())
        }
        Which::List => None,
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
    // The saved version an install lays, named on its answer.
    #[cfg_attr(not(feature = "enrollment"), allow(unused_mut, unused_variables))]
    let mut saved_version: Option<i32> = None;
    let (what, task) = match which {
        Which::List => {
            let (listener, task_agent) = (seams.asker.clone(), id.clone());
            (
                LISTED,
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
                READ,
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
                REMOVED,
                tokio::spawn(async move {
                    let (_admission, asked) = listener
                        .ask_under(admission, &asker, &task_agent, Act::RemoveLoop(loop_name))
                        .await;
                    asked?.answer().await.map(Back::Removed)
                }),
            )
        }
        Which::Install(loop_name, cap, loop_id) => {
            #[cfg(feature = "enrollment")]
            {
                // **The grant of `install-loop` before the version** (#489):
                // a person whose roles do not carry the line learns nothing
                // of which versions are saved; 403, one refusal record.
                match super::ask::carried(
                    &store,
                    &asker,
                    &id,
                    "install-loop",
                    INSTALL_ACTION,
                    INSTALL_NOT_GRANTED,
                )
                .await
                {
                    Ok(None) => {}
                    Ok(Some(why)) => {
                        return refused_form(
                            &store,
                            seams,
                            &headers,
                            agent,
                            StatusCode::FORBIDDEN,
                            why.to_owned(),
                        )
                        .await;
                    }
                    Err(answer) => return answer,
                }
                // **The version the button named**, never the head at post
                // time: a version saved since the page was drawn is not laid.
                let version = match store.loop_version(&id, &loop_id).await {
                    Ok(Some(version)) => version,
                    Ok(None) => {
                        return refused_form(
                            &store,
                            seams,
                            &headers,
                            agent,
                            StatusCode::NOT_FOUND,
                            NO_SUCH_VERSION.to_owned(),
                        )
                        .await;
                    }
                    Err(e) => return fault(e),
                };
                saved_version = Some(version.version);
                let install = match crate::link::listener::LoopInstall::new(
                    &version.loop_id,
                    &version.sha256,
                    version.text.into_bytes(),
                )
                .and_then(|i| i.named(loop_name.as_str(), Some(cap)))
                {
                    Ok(install) => install,
                    Err(why) => {
                        return fault(anyhow::anyhow!("a saved version is not installable: {why}"));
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
                        .map(Back::Installed)
                    }),
                )
            }
            #[cfg(not(feature = "enrollment"))]
            {
                let _ = (loop_name, cap, loop_id, admission, asker);
                return (StatusCode::NOT_FOUND, "no install here").into_response();
            }
        }
    };
    let mut rows = Vec::new();
    let mut text = None;
    #[cfg_attr(not(feature = "enrollment"), allow(unused_mut))]
    let mut gate = None;
    let waited = tokio::time::timeout(seams.asker.silence(), task).await;
    // **The latest load is read once the ask has answered**, so a load
    // landing during the ask is the one compared with.
    let load = Reader::new(seams.windows.clone()).latest_load(id.as_str());
    let (status, pending, said, came) = match waited {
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
            (StatusCode::OK, false, said, Came::Landed)
        }
        Ok(Ok(Ok(Back::Listed(LoopsBack::Refused(outcome)))))
        | Ok(Ok(Ok(Back::Read(LoopBack::Refused(outcome))))) => (
            StatusCode::OK,
            false,
            format!("admin's refusal, in its words: {}", in_its_words(&outcome)),
            Came::Answered,
        ),
        Ok(Ok(Ok(Back::Read(LoopBack::Laid {
            sha256,
            laid,
            bytes,
            name: laid_name,
            max_decodes,
        })))) => {
            // The status is said by the name asked; admin's answer names
            // the same loop, the door having checked it.
            let loop_name = asked_name.clone().or(laid_name).unwrap_or_default();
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
            (StatusCode::OK, false, said, Came::Landed)
        }
        Ok(Ok(Ok(Back::Read(LoopBack::None)))) => (
            StatusCode::OK,
            false,
            NO_SUCH_LOOP.to_owned(),
            Came::Answered,
        ),
        Ok(Ok(Ok(Back::Removed(outcome)))) => {
            let said = if outcome.exit_code == Some(0) {
                format!("admin removed the loop {}.", member(&outcome, "name"))
            } else {
                format!("admin's refusal, in its words: {}", in_its_words(&outcome))
            };
            (StatusCode::OK, false, said, landed_at(&outcome))
        }
        #[cfg(feature = "enrollment")]
        Ok(Ok(Ok(Back::Installed(Installed { outcome, gate: g })))) => {
            let said = if outcome.exit_code == Some(0) {
                format!(
                    "admin laid the loop {} at max_decodes {}: sha256 {}, {} bytes, the saved version {}.",
                    member(&outcome, "name"),
                    member(&outcome, "max_decodes"),
                    member(&outcome, "sha256"),
                    member(&outcome, "bytes"),
                    saved_version.map(|v| v.to_string()).unwrap_or_default()
                )
            } else {
                format!("admin's refusal, in its words: {}", in_its_words(&outcome))
            };
            gate = Some(gate_said(&g));
            (StatusCode::OK, false, said, landed_at(&outcome))
        }
        // **Sent and not confirmed is no refusal**: an install or a
        // removal may have happened with no answer read here.
        Ok(Ok(Err(refused))) if unconfirmed(&refused) => {
            #[cfg(feature = "enrollment")]
            if what == INSTALLED {
                gate = Some(GATE_NOT_ASKED_UNCONFIRMED.to_owned());
            }
            (
                StatusCode::BAD_GATEWAY,
                false,
                if what == INSTALLED {
                    format!("{NOT_CONFIRMED} ({refused})")
                } else {
                    format!("sent and not confirmed: {refused}")
                },
                Came::Unanswered,
            )
        }
        Ok(Ok(Err(refused))) => {
            if let Some(answer) = refused_answer(&refused) {
                return answer;
            }
            #[cfg(feature = "enrollment")]
            if what == INSTALLED {
                gate = Some(gate_said(&Gate::NotAsked));
            }
            (
                refusal_status(&refused),
                false,
                format!("not asked: {refused}"),
                Came::NotAsked,
            )
        }
        Ok(Err(e)) => return fault(anyhow::anyhow!("the loop's ask's task ended: {e}")),
        Err(_) => (
            StatusCode::ACCEPTED,
            true,
            PAST_THE_WAIT.to_owned(),
            Came::Unanswered,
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
        what: heads(what).of(came),
        pending,
        said,
        rows,
        text,
        read: granted.contains("read-loop"),
        remove: granted.contains("remove-loop"),
        note: LOOPS_NOTE,
        refused: false,
        gate,
        replaces: (what == INSTALLED).then_some(INSTALL_REPLACES),
    };
    served(status, page)
}

#[cfg(all(test, feature = "enrollment"))]
mod tests {
    use super::*;

    /// **gate-con's words promise only what is known** (Spec 7.4): a stop
    /// before the write says the credential still reads none; a stop at the
    /// row or the write says nothing of the credential is confirmed.
    ///
    /// Perturbation: say a stop at the write as a stop before it, and its
    /// words claim the credential still reads none.
    #[test]
    fn gate_cons_words_promise_only_what_is_known() {
        let said = |step| {
            gate_said(&Gate::Stopped {
                step,
                why: "why".into(),
            })
        };
        for step in [Step::Request, Step::Verify] {
            let words = said(step);
            assert!(words.contains("still reads none"), "{words}");
        }
        for step in [Step::Row, Step::Sign] {
            let words = said(step);
            assert!(!words.contains("still reads none"), "{words}");
            assert!(words.contains("not confirmed"), "{words}");
        }
    }
}
