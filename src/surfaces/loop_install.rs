//! conforms: web-the-console-installs-a-saved-version-and-reads-it-back
//!
//! **Install and Read back on the loop page** (Spec 6.3, 7.4; the loop's
//! carry, child 4), on the operator's words of 2026-11-29, "On the loop
//! one, it needs to be in and out".
//!
//! **Install** (`POST /agents/{agent}/loop/install`, the form's `loop`)
//! takes one saved version by its `lp-` identity, never free text: the
//! identity parsed (400), the session, the admission (shed: 503, no
//! record), then the grant, no grant answered as an unknown agent (404)
//! with one refusal record naming the agent with the action `loop
//! install`; then the version resolved among the agent's own (none: 404,
//! no record), and the install asked through the console
//! (`gate_enrollment::Console`), which enrolls gate-con after it where the
//! install landed and the gate reads `none`. The held ask checks the
//! person's `install-loop` grant, the connection's ceiling and its `loop`
//! capability, each refusal one record, and writes the install's first
//! record with its `loop_install` row, which migration `0045`'s trigger
//! checks at insert against the saved version itself.
//!
//! **Read back** (`POST /agents/{agent}/loop/read`) takes the same steps
//! up to the grant and asks `read-loop`. The page sets what is laid beside
//! the console's saved head and what ran at the last load, by their three
//! digests.
//!
//! Each ask runs in a task the request cannot cut, and the page answers at
//! the refusal's status, or that the ask runs on past the silence bound
//! (202). The wire file's text enters no record, log line or error.

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::link::frames::VerbOutcome;
use crate::link::listener::{Act, Asker, LoopBack, VerbError};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::{AgentId, Store};
// **Install signs gate-con's request** (Spec 8.2), so it stands where the
// `enrollment` feature does: the server's build, never a connector's.
#[cfg(feature = "enrollment")]
use crate::link::gate_enrollment::{Console, Gate, Installed, Step};
#[cfg(feature = "enrollment")]
use crate::link::listener::LoopInstall;
#[cfg(feature = "enrollment")]
use crate::link::register::CredentialState;
#[cfg(feature = "enrollment")]
use crate::store::loop_text::LoopVersion;
use crate::surfaces::reading::{
    NO_SUCH_AGENT, Seams, fault, not_found, refusal_status, session_of,
};
#[cfg(feature = "enrollment")]
use axum::body::Bytes;

/// An install's refusals' action, its own records.
pub const INSTALL_ACTION: &str = "loop install";
/// A read's refusals' action.
pub const READ_ACTION: &str = "loop read";
/// The form's refusal.
pub const NOT_THE_INSTALL_FORM: &str =
    "The form is not the loop page's install: it names one saved version, once.";
/// A version not among the agent's.
pub const NO_SUCH_VERSION: &str = "No saved version of this agent has that identity.";

/// Why an ask is not offered: the person's grants.
pub const INSTALL_NOT_GRANTED: &str = "Your grants on this agent do not carry install-loop.";
/// Why a read is not offered: the person's grants.
pub const READ_NOT_GRANTED: &str = "Your grants on this agent do not carry read-loop.";
/// Why an install is not offered: nothing saved.
pub const NOTHING_SAVED: &str =
    "No version is saved for this agent; save one, and Install lays that version.";
/// Why neither is offered: no admin-con.
pub const NOT_CONNECTED: &str = "admin-con is not connected, so nothing can be asked.";
/// **"Not here yet"** (Spec 7.4): admin-con's service speaks the operator
/// contract's version 1, which carries no loop, so this is no failure.
pub const NOT_HERE_YET: &str = "The loop is not here yet on this agent: its admin service speaks an earlier version of the operator contract, which carries no loop.";
/// Why an install is not offered: the ceiling.
pub const INSTALL_NOT_CEILING: &str = "The connection's ceiling does not grant install-loop.";
/// Why a read is not offered: the ceiling.
pub const READ_NOT_CEILING: &str = "The connection's ceiling does not grant read-loop.";

/// What a read finds where no loop is laid (Spec 7.4).
pub const NONE_LAID: &str = "No loop is laid on the appliance. A serving load is refused ConfigInvalid naming loop until one is installed.";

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
pub fn views(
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

/// The `lp-` identity's shape: `lp-` and sixteen lowercase hex digits.
pub(crate) fn is_loop_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("lp-")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **The install's form, parsed with no record**: one field, `loop`, once,
/// an identity of the `lp-` shape. Nothing in it is percent-encoded.
pub fn parse_install(body: &[u8]) -> Result<String, String> {
    let mut found = None;
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let Some(value) = pair.strip_prefix(b"loop=") else {
            return Err(NOT_THE_INSTALL_FORM.to_owned());
        };
        if found.is_some() {
            return Err(NOT_THE_INSTALL_FORM.to_owned());
        }
        found = Some(value);
    }
    found
        .and_then(|v| std::str::from_utf8(v).ok())
        .filter(|v| is_loop_id(v))
        .map(str::to_owned)
        .ok_or_else(|| NOT_THE_INSTALL_FORM.to_owned())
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

/// **An install sent and not answered**: admin may have laid the file.
pub const NOT_CONFIRMED: &str = "The install was not confirmed: admin may have laid the file with no answer of it read here, so Read back shows what is laid";
/// gate-con, where the install was not confirmed.
pub const GATE_NOT_ASKED_UNCONFIRMED: &str =
    "gate-con: nothing asked, since the install was not confirmed.";
/// **gate-con, where another install held the agent's enrollment lock past
/// this one's wait** (Spec 7.4, 8.2): a fixed sentence, since this install
/// read no row and asked nothing, and so has nothing of its own to quote.
pub const GATE_ANOTHER_ENROLLING: &str = "gate-con: not asked, since another install was enrolling this agent's gate-con and had not ended within this install's wait; this install asked nothing and wrote nothing, and a later install that lands enrolls it where that one left its credential none.";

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

#[cfg(feature = "enrollment")]
#[derive(Template)]
#[template(path = "loop_install.html")]
struct InstallPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    version: i32,
    sha256: String,
    bytes: i32,
    pending: bool,
    /// The install's answer, said.
    answer: String,
    /// Whether it landed.
    landed: bool,
    /// Sent and not confirmed: neither installed nor not.
    unconfirmed: bool,
    /// What came of gate-con.
    gate: String,
}

/// **An install** (Spec 7.4): the form parsed (400); the session, the
/// admission and any grant (none answered as an unknown agent, one refusal
/// record naming [`INSTALL_ACTION`]); then the grant of `install-loop`
/// (403, one refusal record naming it, before the saved version is read);
/// then the version the form names (404 where none is saved), installed
/// through the held ask.
#[cfg(feature = "enrollment")]
pub async fn install(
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
    let loop_id = match parse_install(&body) {
        Ok(loop_id) => loop_id,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let a = match admitted(&store, seams, &headers, &agent, INSTALL_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    // **The grant of `install-loop` before any store fact** (#489): a person
    // holding some role on the agent but not the line learns nothing of
    // what the store holds; 403, one refusal record naming it.
    match carried(
        &store,
        &a.asker,
        &a.id,
        "install-loop",
        INSTALL_ACTION,
        INSTALL_NOT_GRANTED,
    )
    .await
    {
        Ok(None) => {}
        Ok(Some(why)) => return (StatusCode::FORBIDDEN, why).into_response(),
        Err(answer) => return answer,
    }
    let version: LoopVersion = match store.loop_version(&a.id, &loop_id).await {
        Ok(Some(version)) => version,
        Ok(None) => return (StatusCode::NOT_FOUND, NO_SUCH_VERSION).into_response(),
        Err(e) => return fault(e),
    };
    let (number, sha256, bytes) = (version.version, version.sha256.clone(), version.bytes);
    let install =
        match LoopInstall::new(&version.loop_id, &version.sha256, version.text.into_bytes()) {
            Ok(install) => install,
            Err(why) => return fault(anyhow::anyhow!("a saved version is not installable: {why}")),
        };
    let (listener, task_store, authority, cfg) = (
        seams.asker.clone(),
        store.clone(),
        seams.authority.clone(),
        seams.cfg.clone(),
    );
    let Admitted {
        id,
        asker,
        name,
        admission,
    } = a;
    let person = asker.person_id.clone();
    let task_agent = id.clone();
    let task = tokio::spawn(async move {
        Console {
            listener: &listener,
            store: &task_store,
            authority: &authority,
            cfg: &cfg,
        }
        .install_loop_admitted(admission, &asker, &task_agent, install)
        .await
    });
    let (status, pending, answer, landed, gate) = match tokio::time::timeout(
        seams.asker.silence(),
        task,
    )
    .await
    {
        Ok(Ok(Ok(Installed { outcome, gate }))) => {
            let landed = outcome.exit_code == Some(0);
            let answer = if landed {
                format!(
                    "Installed: admin laid sha256 {sha256}, {bytes} bytes, the saved version {number}'s digest."
                )
            } else {
                format!("admin's refusal, in its words: {}", in_its_words(&outcome))
            };
            (StatusCode::OK, false, answer, landed, gate_said(&gate))
        }
        Ok(Ok(Err(refused))) => {
            // **Sent and not confirmed is no refusal**: admin may have
            // laid the file, so the page says so before any refusal's
            // mapping, which would say it was not asked.
            if unconfirmed(&refused) {
                (
                    StatusCode::BAD_GATEWAY,
                    false,
                    format!("{NOT_CONFIRMED} ({refused})"),
                    false,
                    GATE_NOT_ASKED_UNCONFIRMED.to_owned(),
                )
            } else {
                if let Some(answer) = refused_answer(&refused) {
                    return answer;
                }
                (
                    refusal_status(&refused),
                    false,
                    format!("not installed: {refused}"),
                    false,
                    gate_said(&Gate::NotAsked),
                )
            }
        }
        Ok(Err(e)) => return fault(anyhow::anyhow!("the install's task ended: {e}")),
        Err(_) => (
            StatusCode::ACCEPTED,
            true,
            String::new(),
            false,
            String::new(),
        ),
    };
    let (admin, chrome) = match (
        store.is_admin(&person).await,
        super::Chrome::for_agent(&store, &person, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let unconfirmed = answer.starts_with(NOT_CONFIRMED);
    match (InstallPage {
        here: "agents",
        who: name,
        admin,
        chrome,
        agent_id: agent,
        version: number,
        sha256,
        bytes,
        pending,
        answer,
        landed,
        unconfirmed,
        gate,
    })
    .render()
    {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// One of the three digests a read sets side by side.
struct Digest {
    what: &'static str,
    sha256: String,
    note: String,
    /// Whether it is what is laid.
    agrees: Option<bool>,
}

#[derive(Template)]
#[template(path = "loop_read.html")]
struct ReadPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    pending: bool,
    /// What the read found, said: laid, none, or the refusal.
    found: String,
    digests: Vec<Digest>,
    /// The laid file's text where it is UTF-8, drawn read only.
    text: Option<String>,
}

/// **A read back** (Spec 7.4).
pub async fn read(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let a = match admitted(&store, seams, &headers, &agent, READ_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    let Admitted {
        id,
        asker,
        name,
        admission,
    } = a;
    let person = asker.person_id.clone();
    let (listener, task_agent) = (seams.asker.clone(), id.clone());
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &asker, &task_agent, Act::ReadLoop)
            .await;
        asked?.loop_read().await
    });
    let mut text = None;
    let mut known = true;
    let (status, pending, found, laid_sha) = match tokio::time::timeout(seams.asker.silence(), task)
        .await
    {
        Ok(Ok(Ok(LoopBack::Laid {
            sha256,
            laid,
            bytes,
            ..
        }))) => {
            let size = bytes.len();
            text = String::from_utf8(bytes).ok();
            (
                StatusCode::OK,
                false,
                format!(
                    "Laid {laid}: sha256 {sha256}, {size} bytes{}.",
                    if text.is_some() { "" } else { ", not UTF-8" }
                ),
                Some(sha256),
            )
        }
        Ok(Ok(Ok(LoopBack::None))) => (StatusCode::OK, false, NONE_LAID.to_owned(), None),
        Ok(Ok(Ok(LoopBack::Refused(outcome)))) => {
            // **A refusal establishes nothing of what is laid**.
            known = false;
            (
                StatusCode::OK,
                false,
                format!(
                    "admin's refusal, in its words: {}. A load would refuse on the same ground.",
                    in_its_words(&outcome)
                ),
                None,
            )
        }
        // **A read sent and not answered** changed nothing and read
        // nothing: said so, never as an ask not made.
        Ok(Ok(Err(refused))) if unconfirmed(&refused) => (
            StatusCode::BAD_GATEWAY,
            false,
            format!("not read: {refused}"),
            None,
        ),
        Ok(Ok(Err(refused))) => {
            if let Some(answer) = refused_answer(&refused) {
                return answer;
            }
            (
                refusal_status(&refused),
                false,
                format!("not read: {refused}"),
                None,
            )
        }
        Ok(Err(e)) => return fault(anyhow::anyhow!("the read's task ended: {e}")),
        Err(_) => (StatusCode::ACCEPTED, true, String::new(), None),
    };
    let digests = if pending || status != StatusCode::OK {
        Vec::new()
    } else {
        let laid = match (&laid_sha, known) {
            (Some(sha256), _) => Laid::Known(sha256),
            (None, true) => Laid::None,
            (None, false) => Laid::Unknown,
        };
        match three_digests(&store, &id, laid).await {
            Ok(digests) => digests,
            Err(e) => return fault(e),
        }
    };
    let (admin, chrome) = match (
        store.is_admin(&person).await,
        super::Chrome::for_agent(&store, &person, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    match (ReadPage {
        here: "agents",
        who: name,
        admin,
        chrome,
        agent_id: agent,
        pending,
        found,
        digests,
        text,
    })
    .render()
    {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **What admin's read established of the appliance's loop**: a digest,
/// none laid, or nothing, where admin refused the read.
#[derive(Debug, Clone, Copy)]
enum Laid<'a> {
    Known(&'a str),
    None,
    Unknown,
}

/// **The three digests side by side** (Spec 7.4): what is laid, the
/// console's saved head, and what ran at the last load, each of the last
/// two marked against the first. Where the read was refused, what is laid
/// is said unknown and nothing is marked against it.
async fn three_digests(
    store: &Store,
    id: &AgentId,
    laid_read: Laid<'_>,
) -> anyhow::Result<Vec<Digest>> {
    let head = store.loop_head(id).await?;
    let (ran, _) = store.loop_ran(id).await?;
    let laid = match laid_read {
        Laid::Known(sha256) => Some(sha256),
        Laid::None | Laid::Unknown => None,
    };
    let laid_version = match laid {
        Some(sha256) => store.loop_version_of(id, sha256).await?,
        None => None,
    };
    let agrees = |sha256: &str| laid.map(|l| l == sha256);
    Ok(vec![
        Digest {
            what: "laid on the appliance",
            sha256: match laid_read {
                Laid::Known(sha256) => sha256.to_owned(),
                Laid::None => "none".to_owned(),
                Laid::Unknown => "unknown".to_owned(),
            },
            note: match (laid_read, laid_version) {
                (Laid::None, _) => "no loop is laid".to_owned(),
                (Laid::Unknown, _) => "not read: admin refused the read".to_owned(),
                (Laid::Known(_), Some(n)) => format!("the saved version {n}"),
                (Laid::Known(_), None) => "a digest no saved version here has".to_owned(),
            },
            agrees: None,
        },
        match head {
            Some(head) => Digest {
                what: "saved here, the head",
                agrees: agrees(&head.sha256),
                note: format!("version {}", head.version),
                sha256: head.sha256,
            },
            None => Digest {
                what: "saved here, the head",
                sha256: "none".to_owned(),
                note: "no version is saved".to_owned(),
                agrees: None,
            },
        },
        match ran.as_deref() {
            Some("compiled") => Digest {
                what: "ran at the last load",
                sha256: "compiled".to_owned(),
                note: "the compiled loop".to_owned(),
                agrees: laid.map(|_| false),
            },
            Some(sha256) => Digest {
                what: "ran at the last load",
                agrees: agrees(sha256),
                sha256: sha256.to_owned(),
                note: "the wires".to_owned(),
            },
            None => Digest {
                what: "ran at the last load",
                sha256: "none".to_owned(),
                note: "no load named a loop this page reads".to_owned(),
                agrees: None,
            },
        },
    ])
}

/// The digest's mark against what is laid, as the page says it.
impl Digest {
    pub fn mark(&self) -> &'static str {
        match self.agrees {
            Some(true) => "the same as laid",
            Some(false) => "differs from laid",
            None => "",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **gate-con's words promise only what is known** (Spec 7.4): a stop
    /// before the write says the credential still reads none; a stop at the
    /// row or the write says nothing of the credential is confirmed.
    ///
    /// Perturbation: say a stop at the write as a stop before it, and its
    /// words claim the credential still reads none.
    #[cfg(feature = "enrollment")]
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

    #[test]
    fn the_install_form_names_one_saved_version_once() {
        assert_eq!(
            parse_install(b"loop=lp-0123456789abcdef").as_deref(),
            Ok("lp-0123456789abcdef")
        );
        for body in [
            &b""[..],
            b"loop=",
            b"loop=lp-0123456789ABCDEF",
            b"loop=lp-0123456789abcde",
            b"loop=lp-0123456789abcdef&loop=lp-0123456789abcdef",
            b"loop=lp-0123456789abcdef&text=x",
            b"version=1",
        ] {
            assert_eq!(
                parse_install(body),
                Err(NOT_THE_INSTALL_FORM.to_owned()),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
    }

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
