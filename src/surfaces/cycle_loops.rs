//! conforms: web-the-loop-lane-lays-reads-and-removes-loops-by-name
//! conforms: web-a-staged-request-is-carried-out-by-a-persons-click-alone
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
//!   (`remove-loop`);
//! - `POST /agents/{agent}/cycle/loops/dismiss`, `request`: a staged
//!   request dismissed (Spec 2.17), a person's audited write.
//!
//! **A request a session staged is carried out here alone** (Spec 2.17; the
//! operator's ruling of 2026-12-24): the install's and the removal's forms
//! drawn beside an open request carry its identity, `request`; the request
//! is resolved under the agent before any ask, one not open or whose stored
//! fields differ from the posted ones refused 409 with nothing sent and no
//! record, and the try asks the stored fields and names the request on its
//! row beside its first record, so the listener's outcome write ends it.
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
//! retire (the operator's ruling of 2026-12-18), as did [`views`], which
//! offers Install and Read back or says why not, with its sentences.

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
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_request::{Kind, Refused, Request as LoopRequest, is_request_id};
use crate::surfaces::ask::{
    Admitted, Came, Heads, admitted, asked_already, in_its_words, refused_answer, unconfirmed,
};
use crate::surfaces::reading::{Seams, fault, refusal_status, session_of};
use crate::surfaces::unshown::unshown;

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

/// Why a read is not offered: the person's grants.
pub(crate) const READ_NOT_GRANTED: &str = "Your grants on this agent do not carry read-loop.";
/// Why neither is offered: no admin-con.
pub(crate) const NOT_CONNECTED: &str = crate::surfaces::ADMIN_CON_AWAY_SAID;
/// **"Not here yet"** (Spec 7.4): admin-con's service speaks the operator
/// contract's version 1, which carries no loop, so this is no failure.
pub(crate) const NOT_HERE_YET: &str = "The loop is not here yet on this agent: its admin service speaks an earlier version of the operator contract, which carries no loop.";
/// Why an install is not offered: the ceiling.
pub(crate) const INSTALL_NOT_CEILING: &str =
    "The connection's ceiling does not grant install-loop.";
/// Why a read is not offered: the ceiling.
pub(crate) const READ_NOT_CEILING: &str = "The connection's ceiling does not grant read-loop.";

/// **An ask's pane on the loop page**: offered, or disabled with its
/// reason, since a page offers or disables an ask and never hides one.
/// Presentation alone: each ask checks everything again.
pub struct AskView {
    pub offered: bool,
    pub reason: &'static str,
}

impl AskView {
    fn of(reason: Option<&'static str>) -> Self {
        Self {
            offered: reason.is_none(),
            reason: reason.unwrap_or(""),
        }
    }
}

/// **The Install and Read back panes**, by the first condition that fails:
/// the grant, a saved version (Install alone), the connection, the
/// connection's `loop`, the ceiling.
pub(crate) fn views(
    granted: &std::collections::BTreeSet<String>,
    saved: bool,
    takes_loops: Option<bool>,
    ceiling: &[String],
) -> (AskView, AskView) {
    let reason = |line: &str, not_granted, not_ceiling, needs_saved: bool| {
        if !granted.contains(line) {
            Some(not_granted)
        } else if needs_saved && !saved {
            Some(NOTHING_SAVED)
        } else if takes_loops.is_none() {
            Some(NOT_CONNECTED)
        } else if takes_loops == Some(false) {
            Some(NOT_HERE_YET)
        } else if !ceiling.iter().any(|c| c == line) {
            Some(not_ceiling)
        } else {
            None
        }
    };
    (
        AskView::of(reason(
            "install-loop",
            INSTALL_NOT_GRANTED,
            INSTALL_NOT_CEILING,
            true,
        )),
        AskView::of(reason(
            "read-loop",
            READ_NOT_GRANTED,
            READ_NOT_CEILING,
            false,
        )),
    )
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
        Gate::Enrolled { .. } => "gate-con: enrolled. Messages can reach the agent once gate-con connects.".to_owned(),
        Gate::Stopped { step, .. } => stopped_said(*step).to_owned(),
    }
}

/// **One sentence for each step an enrollment stops at** (Spec 7.4; issue
/// #521): what stopped, what stands and what the person does next. The
/// list is closed, and no error's text is in it.
#[cfg(feature = "enrollment")]
fn stopped_said(step: Step) -> &'static str {
    match step {
        Step::Row => {
            "gate-con: not confirmed enrolled. The loop is installed. Weaver Web could not read the agent's row, so it asked nothing of gate-con and wrote nothing. Ask an admin to read the agent on the Register page. Where its gate reads live, nothing more is needed. Where it reads not enrolled, install again."
        }
        Step::Ceiling => {
            "gate-con: not enrolled. The loop is installed, but the appliance does not let admin-con ask for both gate-request and gate-adopt, so nothing was written and its credential still reads none. Ask whoever keeps the appliance to grant both and to start admin-con again, since it reads its grants as it connects. Then install again."
        }
        Step::Busy => {
            "gate-con: not enrolled. The loop is installed, but too many asks were open to ask for gate-con, so nothing was written and its credential still reads none. Wait for the open asks to end, then install again."
        }
        Step::Grant => {
            "gate-con: not enrolled. The loop is installed, but your session or your grant to install on this agent ended meanwhile, so nothing was written and its credential still reads none. Sign in again, or ask an admin for the grant, then install again."
        }
        Step::Refused => {
            "gate-con: not enrolled. The loop is installed, but admin on the appliance refused to make gate-con's request, so nothing was written and its credential still reads none. Ask an admin to read the reason in Weaver Web's log, then install again."
        }
        Step::Unasked => {
            "gate-con: not enrolled. The loop is installed, but Weaver Web could not record the ask for gate-con's request, so nothing was asked or written and its credential still reads none. Install again, and if it stops here again, ask an admin to read Weaver Web's log."
        }
        Step::Request => {
            "gate-con: not enrolled. The loop is installed, but the ask for gate-con's request got no usable answer, so nothing was written and its credential still reads none. See that the appliance is connected, then install again."
        }
        Step::Verify => {
            "gate-con: not enrolled. The loop is installed, but the appliance's request did not pass its check, so nothing was written and its credential still reads none. Install again, and if it stops here again, ask an admin to read Weaver Web's log."
        }
        Step::AuthorityBusy => {
            "gate-con: not enrolled. The loop is installed, but another write to the register held the signing authority, so nothing was written and its credential still reads none. Wait a minute, then install again."
        }
        Step::Authority => {
            "gate-con: not enrolled. The loop is installed, but Weaver Web cannot sign with the authority it loaded, so nothing was written and its credential still reads none. Ask an admin to check the authority and restart Weaver Web, then install again."
        }
        Step::Sign => {
            "gate-con: not enrolled. The loop is installed, but Weaver Web could not sign and record gate-con's certificate, so nothing was written and its credential still reads none. Install again, and if it stops here again, ask an admin to read Weaver Web's log."
        }
        Step::Moved => {
            "gate-con: not enrolled by this install. The agent's row changed in the register while the install ran, so this install wrote nothing for gate-con. Ask an admin to read the agent on the Register page, and install again where its admin reads live and its gate reads not enrolled."
        }
        Step::WriteUnknown => {
            "gate-con: not confirmed enrolled. The loop is installed, but the store did not say whether gate-con's row was written. Ask an admin to read the agent on the Register page. Where its gate reads not enrolled, install again. Where it reads live and the agent reads connected, a later install has enrolled it, and nothing is left to do. Where the agent reads not connected, see first that its appliance runs. Where it reads live and the agent goes on reading gate-con down, gate-con's config was not laid, and no later install lays it: retire the agent, make its machine again from the appliance file, and pair that as a new agent."
        }
        Step::Adopt => {
            "gate-con: its credential is live, and its config is not confirmed laid. The loop is installed and gate-con's row is written, but Weaver Web does not know that the appliance laid the config. A later install asks nothing of gate-con, so where the agent takes no message, ask an admin to retire it, then make its machine again from the appliance file, and pair that as a new agent."
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NameForm {
    name: String,
}

/// **The removal's form**: the name, and the request it is asked from
/// where the form is drawn beside one (Spec 2.17).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveForm {
    name: String,
    #[serde(default)]
    request: Option<String>,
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
    /// The request the form is drawn beside, if any (Spec 2.17).
    #[serde(default)]
    request: Option<String>,
}

/// **A Dismiss's form**: the request's identity alone.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DismissForm {
    request: String,
}

/// A Dismiss's first record's action.
pub const DISMISS_ACTION: &str = crate::store::loop_request::DISMISS_ACTION;
/// **A request the agent holds none of**, said.
pub const NO_SUCH_REQUEST: &str = "No staged request of this agent has that identity.";
/// **A post whose fields differ from its request's stored ones**, said.
pub const NOT_THE_REQUEST: &str = "The form's fields are not the request's stored ones, so nothing was sent; draw the Loop lane again.";
/// **A Dismiss for want of the grant its kind takes**, said.
pub const DISMISS_NOT_GRANTED: &str = "Your grants on this agent do not carry the line this request's kind takes, and you did not stage it.";
/// The heading of a Dismiss refused.
pub const DISMISS_REFUSED: &str = "A staged request not dismissed";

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
    let (list_seams, read_seams, remove_seams, dismiss_seams) =
        (seams.clone(), seams.clone(), seams.clone(), seams.clone());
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
                            Ok(Form(f)) => judged_install(
                                &f.name,
                                f.max_decodes,
                                &f.loop_id,
                                f.request.as_deref(),
                            ),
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
                      form: Result<Form<RemoveForm>, FormRejection>| {
                    let seams = remove_seams.clone();
                    async move {
                        let which = match form {
                            Ok(Form(f)) => judged_removal(&f.name, f.request.as_deref()),
                            Err(_) => Err(NOT_THE_FORM.to_owned()),
                        };
                        ask(store, &seams, headers, agent, which).await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/cycle/loops/dismiss",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<DismissForm>, FormRejection>| {
                    let seams = dismiss_seams.clone();
                    async move {
                        let request = match form {
                            Ok(Form(f)) if is_request_id(&f.request) => Ok(f.request),
                            _ => Err(NOT_THE_FORM.to_owned()),
                        };
                        dismiss(store, &seams, headers, agent, request).await
                    }
                },
            ),
        )
}

/// **The ask a form names.**
enum Which {
    List,
    Read(LoopName),
    /// The name, and the request it is asked from.
    Remove(LoopName, Option<String>),
    /// The name, the cap, the saved version's identity and the request.
    #[cfg_attr(not(feature = "enrollment"), allow(dead_code))]
    Install(LoopName, u64, String, Option<String>),
}

impl Which {
    fn action(&self) -> &'static str {
        match self {
            Which::List => LIST_ACTION,
            Which::Read(_) => READ_ACTION,
            Which::Remove(..) => REMOVE_ACTION,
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
fn judged_install(
    name: &str,
    cap: u64,
    loop_id: &str,
    request: Option<&str>,
) -> Result<Which, String> {
    let name = LoopName::new(name)?;
    if !crate::link::admin_service::MAX_DECODES.contains(&cap) {
        return Err(CAP_OUTSIDE.to_owned());
    }
    if !is_loop_id(loop_id) {
        return Err(NOT_THE_FORM.to_owned());
    }
    Ok(Which::Install(
        name,
        cap,
        loop_id.to_owned(),
        judged_request(request)?,
    ))
}

/// A removal form's loop and request, judged.
fn judged_removal(name: &str, request: Option<&str>) -> Result<Which, String> {
    Ok(Which::Remove(
        LoopName::new(name)?,
        judged_request(request)?,
    ))
}

/// A form's request, of its identity's shape where it names one.
fn judged_request(request: Option<&str>) -> Result<Option<String>, String> {
    match request {
        None => Ok(None),
        Some(r) if is_request_id(r) => Ok(Some(r.to_owned())),
        Some(_) => Err(NOT_THE_FORM.to_owned()),
    }
}

/// **The request a post names, resolved under the agent before any ask**
/// (Spec 2.17): none, 404; one no longer open, 409 saying how it ended;
/// one of another kind or whose stored fields differ from the posted ones,
/// 409. Nothing is sent and no record written for any of them.
async fn resolved(
    store: &Store,
    agent: &crate::store::key::AgentId,
    request: &str,
    kind: Kind,
    name: &str,
    install: Option<(u64, &str)>,
) -> Result<Result<LoopRequest, (StatusCode, String)>, Response> {
    let found = store.loop_request(agent, request).await.map_err(fault)?;
    let Some(found) = found else {
        return Ok(Err((StatusCode::NOT_FOUND, NO_SUCH_REQUEST.to_owned())));
    };
    if let Some(end) = found.end_said() {
        return Ok(Err((
            StatusCode::CONFLICT,
            format!("This request ended {end}, so nothing was sent."),
        )));
    }
    let same = found.kind == kind
        && found.name == name
        && match install {
            Some((cap, loop_id)) => {
                found.max_decodes == Some(cap) && found.loop_id.as_deref() == Some(loop_id)
            }
            None => true,
        };
    if !same {
        return Ok(Err((StatusCode::CONFLICT, NOT_THE_REQUEST.to_owned())));
    }
    Ok(Ok(found))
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
    /// The characters of that text that do not show, counted.
    unshown: Option<String>,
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
            unshown: None,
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
        Which::Read(name) | Which::Remove(name, _) | Which::Install(name, ..) => {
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
        Which::Remove(loop_name, request) => {
            // **A removal from a request asks the stored name** (Spec 2.17),
            // the request resolved first.
            if let Some(request) = &request {
                match resolved(
                    &store,
                    &id,
                    request,
                    Kind::Removal,
                    loop_name.as_str(),
                    None,
                )
                .await
                {
                    Ok(Ok(_)) => {}
                    Ok(Err((status, why))) => {
                        return refused_form(&store, seams, &headers, agent, status, why).await;
                    }
                    Err(answer) => return answer,
                }
            }
            let (listener, task_agent) = (seams.asker.clone(), id.clone());
            (
                REMOVED,
                tokio::spawn(async move {
                    let (_admission, asked) = listener
                        .ask_under(
                            admission,
                            &asker,
                            &task_agent,
                            Act::RemoveLoop(loop_name, request),
                        )
                        .await;
                    asked?.answer().await.map(Back::Removed)
                }),
            )
        }
        Which::Install(loop_name, cap, loop_id, request) => {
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
                // **An install from a request asks the stored version, name
                // and cap** (Spec 2.17), the request resolved after the grant
                // and before the version, as every post's fields are.
                let (loop_name, cap, loop_id) = match &request {
                    None => (loop_name, cap, loop_id),
                    Some(request) => match resolved(
                        &store,
                        &id,
                        request,
                        Kind::Install,
                        loop_name.as_str(),
                        Some((cap, &loop_id)),
                    )
                    .await
                    {
                        Ok(Ok(found)) => {
                            match (LoopName::new(&found.name), found.max_decodes, found.loop_id) {
                                (Ok(name), Some(cap), Some(loop_id)) => (name, cap, loop_id),
                                _ => {
                                    return fault(anyhow::anyhow!("a stored request is not whole"));
                                }
                            }
                        }
                        Ok(Err((status, why))) => {
                            return refused_form(&store, seams, &headers, agent, status, why).await;
                        }
                        Err(answer) => return answer,
                    },
                };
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
                .and_then(|i| match &request {
                    Some(request) => i.from_request(request),
                    None => Ok(i),
                }) {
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
                let _ = (loop_name, cap, loop_id, request, admission, asker);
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
                asked_already(&refused).unwrap_or_else(|| format!("not asked: {refused}")),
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
        unshown: text.as_deref().and_then(unshown),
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

/// **A person's Dismiss of a staged request** (Spec 2.17), in the admin
/// writes' order: the identities parsed (400, no record); the session; a
/// live grant on the agent, none answered as an unknown agent with one
/// refusal record; the request resolved under the agent (unknown 404, no
/// record); the grant its kind takes, `install-loop` or `remove-loop`,
/// unless the person staged it (403, one refusal record); then its first
/// record, `loop dismiss` on the staging's target, and its `ok` outcome
/// committed with the end in one identity transaction that checks the
/// session and the grant again. A request no longer open is 409 saying how
/// it ended, its first record `failed`. A Dismiss sends nothing.
async fn dismiss(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    request: Result<String, String>,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let request = match request {
        Ok(request) => request,
        Err(why) => {
            return refused_form(&store, seams, &headers, agent, StatusCode::BAD_REQUEST, why)
                .await;
        }
    };
    let id: crate::store::key::AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let principal = || Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    let granted = match store.roles_on(&session.person_id, &id).await {
        Ok(roles) => !roles.is_empty(),
        Err(e) => return fault(e),
    };
    if !granted {
        return match store
            .audit_refusal(
                principal(),
                Target::Agent(id.as_str()),
                DISMISS_ACTION,
                "no grant on the agent",
            )
            .await
        {
            Ok(_) => super::reading::not_found(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    let found = match store.loop_request(&id, &request).await {
        Ok(Some(found)) => found,
        Ok(None) => {
            return refused_form(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::NOT_FOUND,
                NO_SUCH_REQUEST.to_owned(),
            )
            .await;
        }
        Err(e) => return fault(e),
    };
    if found.person_id != session.person_id {
        let verbs = match store.verbs_on(&session.person_id, &id).await {
            Ok(verbs) => verbs,
            Err(e) => return fault(e),
        };
        if !verbs.contains(found.kind.verb()) {
            if let Err(e) = store
                .audit_refusal(
                    principal(),
                    Target::Agent(id.as_str()),
                    DISMISS_ACTION,
                    "the roles held on the agent do not carry the verb",
                )
                .await
            {
                return fault(e.context("the refusal could not be recorded"));
            }
            return refused_form(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::FORBIDDEN,
                DISMISS_NOT_GRANTED.to_owned(),
            )
            .await;
        }
    }
    let target = match (&found.kind, &found.loop_id) {
        (Kind::Install, Some(loop_id)) => Target::Loop(loop_id),
        _ => Target::Agent(id.as_str()),
    };
    let first = match store.audit_first(principal(), target, DISMISS_ACTION).await {
        Ok(first) => first,
        Err(e) => return fault(e),
    };
    // **The write runs in a task the request cannot cut**, so its outcome
    // stands as it ended.
    let (task_store, task_person, task_request, task_first, task_id) = (
        store.clone(),
        session.person_id.clone(),
        request.clone(),
        first.clone(),
        id.clone(),
    );
    let session_id = session.session_id;
    let written = seams
        .policy
        .steps
        .spawn(async move {
            let written = task_store
                .dismiss_loop_request(
                    session_id,
                    &task_person,
                    &task_id,
                    &task_request,
                    &task_first,
                )
                .await;
            let unknown = crate::store::commit::outcome_unknown(&written);
            if !unknown
                && !matches!(written, Ok(Ok(())))
                && let Err(e) = task_store.audit_outcome(&task_first, false).await
            {
                tracing::error!("the outcome record of {task_first} was not written: {e:#}");
            }
            written
        })
        .await;
    match written {
        Ok(Ok(Ok(()))) => (
            StatusCode::SEE_OTHER,
            [
                (
                    header::LOCATION,
                    format!("/agents/{}/cycle?open=staged", id.as_str()),
                ),
                (header::CACHE_CONTROL, "no-store".to_owned()),
            ],
        )
            .into_response(),
        Ok(Ok(Err(Refused::Ended(end)))) => {
            refused_form(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::CONFLICT,
                format!("This request ended {end}, so it was not dismissed."),
            )
            .await
        }
        Ok(Ok(Err(Refused::NotFound))) => {
            refused_form(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::NOT_FOUND,
                NO_SUCH_REQUEST.to_owned(),
            )
            .await
        }
        Ok(Ok(Err(_))) => {
            refused_form(
                &store,
                seams,
                &headers,
                agent,
                StatusCode::FORBIDDEN,
                format!("{DISMISS_REFUSED}: your session or your grant ended before the write."),
            )
            .await
        }
        Ok(Err(e)) => fault(e),
        Err(e) => fault(anyhow::anyhow!("a Dismiss's task ended: {e}")),
    }
}

/// **The staged requests' column** (`open=staged`; Spec 2.17 and 6.5): the
/// agent's open requests, then the latest ended, each with its tries and
/// what came of each, drawn to every grant holder; beside an open request,
/// Install or Remove by the grant its kind takes, and Dismiss by that grant
/// or to the person who staged it. Drawing it asks nothing.
pub(crate) struct StagedColumn {
    pub(crate) note: &'static str,
    pub(crate) open: Vec<StagedRow>,
    pub(crate) ended: Vec<StagedRow>,
    pub(crate) replaces: &'static str,
}

/// One request on the column.
pub(crate) struct StagedRow {
    pub(crate) request: String,
    pub(crate) said: String,
    pub(crate) staged: String,
    /// Said against the latest load the window holds, as the laid loops
    /// are.
    pub(crate) status: &'static str,
    pub(crate) end: Option<String>,
    pub(crate) tries: Vec<String>,
    /// An install request's form: the name, the cap and the version.
    pub(crate) install: Option<(String, u64, String)>,
    /// A removal request's form: the name.
    pub(crate) remove: Option<String>,
    pub(crate) dismiss: bool,
    /// An open install request's saved version, to read before it is
    /// carried out.
    pub(crate) text: Option<StagedText>,
}

/// **The saved version an open install request names, its own text** (Spec
/// 6.5; the Planner's review of #531): a person decides on what a session
/// wrote, so the text stands beside the Install that lays it.
pub(crate) struct StagedText {
    pub(crate) version: i32,
    pub(crate) text: String,
    /// Said where a later version is saved, so this one is not the head.
    pub(crate) later: Option<String>,
    /// The characters of the text that do not show, counted.
    pub(crate) unshown: Option<String>,
}

/// **What the column says first**: a session stages, and a person carries
/// it out here.
pub const STAGED_NOTE: &str = "A Claude Code session through the hooks stages an install or a removal; a person carries it out here, under their own session, or dismisses it. One request of a loop's name is open at a time, the latest staging replacing the one before.";

/// **A try that ran on after its request ended**, said beside it (Spec
/// 2.17) where its outcome was written after the end.
pub const RAN_ON: &str = "ran on after its request ended, and ended nothing";

/// **A removal request said against the latest load**: whether that load
/// runs a loop of its name.
fn removal_status(load: Option<&crate::traceview::TraceEvent>, name: &str) -> &'static str {
    let Some(load) = load else {
        return crate::cycle::LOOP_NO_LOAD;
    };
    let runs = load
        .raw
        .get("payload")
        .and_then(|p| p.get("loops"))
        .and_then(serde_json::Value::as_array)
        .is_some_and(|loops| {
            loops
                .iter()
                .any(|l| l.get("name").and_then(serde_json::Value::as_str) == Some(name))
        });
    if runs {
        REMOVAL_RUNS
    } else {
        REMOVAL_NOT_LOADED
    }
}

/// A removal request whose loop the latest load runs.
pub const REMOVAL_RUNS: &str = "the latest load runs a loop of this name";
/// One whose loop it does not.
pub const REMOVAL_NOT_LOADED: &str = "the latest load runs no loop of this name";

/// The ended requests the column draws.
pub const STAGED_ENDED_MOST: i64 = 10;

/// **The column**, by the person's grants on the agent.
pub(crate) async fn staged(
    store: &Store,
    agent: &crate::store::key::AgentId,
    granted: &BTreeSet<String>,
    person: &str,
    load: Option<&crate::traceview::TraceEvent>,
) -> anyhow::Result<StagedColumn> {
    let (open, ended) = store.loop_requests_listed(agent, STAGED_ENDED_MOST).await?;
    let head = store.loop_head(agent).await?.map_or(0, |h| h.version);
    let mut rows = Vec::new();
    for (request, is_open) in open
        .into_iter()
        .map(|r| (r, true))
        .chain(ended.into_iter().map(|r| (r, false)))
    {
        let tries = store.loop_request_tries(&request.request_id).await?;
        let ended_at = request
            .end
            .as_ref()
            .filter(|e| e.word != "installed" && e.word != "removed")
            .map(|e| e.at);
        let tries = tries
            .iter()
            .map(|t| {
                let came = t.outcome.as_deref().unwrap_or("no outcome yet");
                // **Only an outcome written after the end says the try ran
                // on** (CodeRabbit's review of #531): one with no outcome
                // may have ended with its connection before the request
                // did, so it is said as having none, and no more.
                let ran_on = matches!((ended_at, t.outcome_at), (Some(end), Some(at)) if at > end);
                format!(
                    "{} by {} at {}{}: {came}",
                    match request.kind {
                        Kind::Install => "Install asked",
                        Kind::Removal => "Remove asked",
                    },
                    t.person,
                    t.asked_at.format("%Y-%m-%d %H:%M:%S UTC"),
                    if ran_on {
                        format!(", {RAN_ON}")
                    } else {
                        String::new()
                    }
                )
            })
            .collect();
        // **The text is the request's own version's, never the head's**: it
        // is read by the identity the request stores, which is what an
        // Install of it lays.
        let text = match (is_open, request.loop_id.as_deref()) {
            (true, Some(loop_id)) => {
                let saved = store.loop_version(agent, loop_id).await?.ok_or_else(|| {
                    anyhow::anyhow!("the staged version {loop_id} is no saved version")
                })?;
                Some(StagedText {
                    later: (head > saved.version).then(|| {
                        format!(
                            "Version {head} is saved after it. This request installs version {}, whose text is here, and not the latest.",
                            saved.version
                        )
                    }),
                    version: saved.version,
                    unshown: unshown(&saved.text),
                    text: saved.text,
                })
            }
            _ => None,
        };
        let carries = granted.contains(request.kind.verb());
        let install =
            (is_open && carries && cfg!(feature = "enrollment") && request.kind == Kind::Install)
                .then(|| {
                    Some((
                        request.name.clone(),
                        request.max_decodes?,
                        request.loop_id.clone()?,
                    ))
                })
                .flatten();
        let remove =
            (is_open && carries && request.kind == Kind::Removal).then(|| request.name.clone());
        rows.push((
            is_open,
            StagedRow {
                said: request.said(),
                staged: format!(
                    "staged by {} through the hooks, the session naming itself {}, at {}",
                    request.person,
                    request.claimed_session,
                    request.staged_at.format("%Y-%m-%d %H:%M:%S UTC")
                ),
                status: match (request.kind, request.sha256.as_deref()) {
                    (Kind::Install, Some(sha256)) => loop_status(load, &request.name, sha256),
                    _ => removal_status(load, &request.name),
                },
                end: request.end_said(),
                tries,
                install,
                remove,
                dismiss: is_open && (carries || request.person_id == person),
                text,
                request: request.request_id,
            },
        ));
    }
    let (open, ended): (Vec<_>, Vec<_>) = rows.into_iter().partition(|(o, _)| *o);
    Ok(StagedColumn {
        note: STAGED_NOTE,
        open: open.into_iter().map(|(_, r)| r).collect(),
        ended: ended.into_iter().map(|(_, r)| r).collect(),
        replaces: INSTALL_REPLACES,
    })
}

#[cfg(all(test, feature = "enrollment"))]
mod tests {
    use super::*;
    use crate::link::gate_enrollment::Why;

    /// Every step an enrollment stops at. The match beside it stops the
    /// build where a step is added and not listed here.
    const EVERY_STEP: [Step; 14] = [
        Step::Row,
        Step::Ceiling,
        Step::Busy,
        Step::Grant,
        Step::Refused,
        Step::Unasked,
        Step::Request,
        Step::Verify,
        Step::AuthorityBusy,
        Step::Authority,
        Step::Sign,
        Step::Moved,
        Step::WriteUnknown,
        Step::Adopt,
    ];

    fn said(step: Step) -> String {
        gate_said(&Gate::Stopped {
            step,
            why: Why::new("a telling why"),
        })
    }

    /// **gate-con's words promise only what is known** (Spec 7.4): a stop
    /// before the write says the credential still reads none; a stop at the
    /// row's read, at a row that moved or at a write that answered unknown
    /// does not.
    ///
    /// Perturbation: say a write that answered unknown as a failed
    /// signature, and its words claim the credential still reads none.
    #[test]
    fn gate_cons_words_promise_only_what_is_known() {
        for step in EVERY_STEP {
            let words = said(step);
            match step {
                Step::Row | Step::Moved | Step::WriteUnknown | Step::Adopt => {
                    assert!(!words.contains("still reads none"), "{words}");
                }
                Step::Ceiling
                | Step::Busy
                | Step::Grant
                | Step::Refused
                | Step::Unasked
                | Step::Request
                | Step::Verify
                | Step::AuthorityBusy
                | Step::Authority
                | Step::Sign => assert!(words.contains("still reads none"), "{words}"),
            }
        }
        // A machine that is paired does not pair a second time.
        for step in [Step::WriteUnknown, Step::Adopt] {
            let words = said(step);
            assert!(
                words.contains("make its machine again from the appliance file"),
                "{words}"
            );
        }
        for step in [Step::Row, Step::WriteUnknown] {
            assert!(said(step).contains("not confirmed"), "{}", said(step));
        }
        // A credential that is live may be a later install's, whose gate-con
        // stands: the agent is retired only where none connects.
        let words = said(Step::WriteUnknown);
        let (stands, not) = (
            words.find("live and the agent reads connected"),
            words.find("live and the agent goes on reading gate-con down"),
        );
        assert!(
            stands.is_some() && not > stands && words.find("retire") > not,
            "{words}"
        );
    }

    /// **Every step has a sentence of its own, and none holds why** (Spec
    /// 7.4; issue #521).
    ///
    /// Perturbation: say the ceiling's stop by the request's sentence, and
    /// two steps say the same.
    #[test]
    fn every_step_has_a_sentence_of_its_own() {
        let mut seen = BTreeSet::new();
        for step in EVERY_STEP {
            let words = said(step);
            assert!(words.starts_with("gate-con: "), "{words}");
            // The row may name another box by then, which holds no loop.
            assert_eq!(
                words.contains("The loop is installed"),
                step != Step::Moved,
                "{words}"
            );
            assert!(!words.contains("a telling why"), "{words}");
            assert!(seen.insert(words.clone()), "said twice: {words}");
        }
    }

    /// The ceiling of a service speaking version 2, as far as these pages ask.
    const LOOP_CEILING: [&str; 3] = ["show", "install-loop", "read-loop"];

    /// **The two panes, by the first condition that fails** (Spec 7.4): the
    /// grant, a saved version (Install alone), the connection, its `loop`, the
    /// ceiling. A service of version 1 reads "not here yet", never a failure.
    ///
    /// Perturbation: test the ceiling before the capability, and a connection
    /// that stated no `loop` reads the ceiling's reason, not "not here yet".
    #[test]
    fn each_pane_says_the_first_reason_it_is_not_offered() {
        let all: BTreeSet<String> = ["install-loop", "read-loop"]
            .iter()
            .map(|v| (*v).to_owned())
            .collect();
        let ceiling: Vec<String> = LOOP_CEILING.iter().map(|v| (*v).to_owned()).collect();
        let reasons = |granted: &BTreeSet<String>, saved, takes, ceiling: &[String]| {
            let (install, read) = views(granted, saved, takes, ceiling);
            (install.reason, read.reason)
        };
        assert_eq!(reasons(&all, true, Some(true), &ceiling), ("", ""));
        assert_eq!(
            reasons(&BTreeSet::new(), true, Some(true), &ceiling),
            (INSTALL_NOT_GRANTED, READ_NOT_GRANTED)
        );
        assert_eq!(
            reasons(&all, false, Some(true), &ceiling),
            (NOTHING_SAVED, "")
        );
        assert_eq!(
            reasons(&all, true, None, &ceiling),
            (NOT_CONNECTED, NOT_CONNECTED)
        );
        assert_eq!(
            reasons(&all, true, Some(false), &[]),
            (NOT_HERE_YET, NOT_HERE_YET)
        );
        assert_eq!(
            reasons(&all, true, Some(true), &[]),
            (INSTALL_NOT_CEILING, READ_NOT_CEILING)
        );
    }
}
