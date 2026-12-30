//! conforms: web-a-selected-fixtures-contract-reaches-claude-code
//! conforms: web-claude-code-pages-make-no-ask-at-their-load
//! conforms: web-claude-code-answers-are-drawn-in-the-pane-that-asked
//! conforms: web-claude-code-a-tokens-check-says-it-spends-a-turn
//!
//! **Claude Code's two pages** (Spec 2.16), mounted with the ask's route
//! where the switch is on and nowhere else, for a session whose person
//! holds a live admin grant:
//!
//! - `GET /admin/claude-code`, **the panel**: that the switch is on, read
//!   from the config, which no page writes; that Claude Code is asked from
//!   the conversation of each agent's Loop page (`claude_conversation`),
//!   whose turns' Stop and Read post to this module's routes; and the
//!   credential's link.
//! - `GET /admin/claude-code/credential`, **the credential**: its status,
//!   set, check and clear.
//!
//! **A page's load makes no ask and dials nothing.** Every ask is a form's
//! post through [`super::claude_code::asked`], the one core the JSON route
//! takes too, so each is the admin's write in section 2.13's order and is
//! recorded; the credential's status is read by the page's own post at its
//! load, which htmx makes, and by a button without it.
//!
//! **Each answer is drawn where it was asked**, the strip's row for it or
//! the credential's pane: through htmx, a
//! fragment at 200, a refusal or a failure among them naming its status,
//! since the page's htmx swaps no 413 or 502 and the admin would see
//! nothing; without htmx, the answer's page at 200, or the bare words at
//! their status as every other surface's refusal. A 401 is left as it
//! came, which the page's frame draws as the way to sign in.
//!
//! **The credential's value enters no page**: the form posts it once, the
//! core passes it to `weaver-claude`, and the answer drawn is the status,
//! which never carries it.

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use base64::Engine;
use serde::Deserialize;

use super::claude_code::{Seams, asked};
use crate::claude::asks::{
    Answer, Ask, ConsoleAsk, Context, Primitive, RunState, TestAsk, TestState, Written,
};
use crate::claude::credential::{Kind, Outcome, Secret, Status};
use crate::claude::tester;
use crate::link::register::Agent;
use crate::store::Store;
use crate::surfaces::admin::{NOT_AN_ADMIN, admin_session, fault};
use crate::surfaces::claude_conversation::talk_href;
use crate::surfaces::gate;
use crate::surfaces::hugging_face::bytes;
use crate::surfaces::record::NoSession;

/// **What the page says of the switch** (the Planner's answer of
/// 2026-12-03): the config is the switch, read at the start, and no page
/// writes it. The page stands only where the switch is on, so it says on.
pub const SWITCH_ON: &str = "Claude Code is on: this server's config sets claude_code on. The config is the switch, read at the server's start; no page changes it.";
/// **Where the asks are** (Spec 2.16): on each agent's talk page, for a
/// person holding the admin grant.
pub const ASKS_WHERE: &str = "Claude Code is asked on each agent's own Claude Code page, listed here for the agents you hold a grant on: each message is a turn of the agent's conversation, and a turn's Stop and its files' Read are offered on its box.";

/// **What does not hold for a hooks session, and the admin's page says so**
/// (Spec 2.17).
pub const HOOKS_SAID: &str = "What does not hold for a hooks session: the column's walls, its safe mode, its tool limits, no shell and no web, are weaver-claude's, and a hooks session runs under the operator's own Claude Code and account, outside them. Weaver Web keeps every save's and every install's checks and records what changed. It does not run, limit or watch the session.";

/// The panel's path, and the credential page's.
pub const PANEL: &str = "/admin/claude-code";
pub const CREDENTIAL: &str = "/admin/claude-code/credential";

/// **The fixed pieces and ports a selection may name**, in the board's
/// order (the board as the harness): the gate, the SPU and its ports (the
/// decoder's, an adapter's and STE100's), the tee and state. A word this
/// board does not draw, the harness's or an old connector's among them,
/// selects nothing.
pub(crate) const SELECTABLE: [&str; 7] = [
    "gate", "spu", "decoder", "adapter", "ste100", "tee", "state",
];

/// The pages' routes, each answer kept by no cache.
pub(super) fn routes(seams: Seams) -> Router<Store> {
    macro_rules! page {
        ($which:expr) => {{
            let seams = seams.clone();
            move |State(store): State<Store>, headers: HeaderMap| {
                let seams = seams.clone();
                async move { no_store(page(store, &seams, headers, $which).await) }
            }
        }};
    }
    macro_rules! posted {
        ($form:ty, $back:expr) => {{
            let seams = seams.clone();
            move |State(store): State<Store>,
                  headers: HeaderMap,
                  form: Result<Form<$form>, FormRejection>| {
                let seams = seams.clone();
                async move {
                    let answer = match form {
                        Ok(Form(form)) => match (form.scope(), form.ask()) {
                            (scope, Ok(ask)) => {
                                post_ask(store, &seams, headers, ask, $back, scope).await
                            }
                            (_, Err(why)) => (StatusCode::BAD_REQUEST, why).into_response(),
                        },
                        // The rejection's words could name what was posted,
                        // a credential among it, so they are not carried.
                        Err(_) => (StatusCode::BAD_REQUEST, NOT_OF_THE_FORM).into_response(),
                    };
                    no_store(answer)
                }
            }
        }};
    }
    macro_rules! bare {
        ($ask:expr, $back:expr) => {{
            let seams = seams.clone();
            move |State(store): State<Store>, headers: HeaderMap| {
                let seams = seams.clone();
                async move { no_store(post_ask(store, &seams, headers, $ask, $back, None).await) }
            }
        }};
    }
    Router::new()
        .route(PANEL, get(page!(Which::Panel)))
        .route(CREDENTIAL, get(page!(Which::Credential)))
        .route(
            "/admin/claude-code/send",
            post(posted!(SendForm, Which::Panel)),
        )
        .route(
            "/admin/claude-code/run",
            post(posted!(RunForm, Which::Panel)),
        )
        .route(
            "/admin/claude-code/stop",
            post(posted!(StopForm, Which::Panel)),
        )
        .route(
            "/admin/claude-code/read",
            post(posted!(ReadForm, Which::Panel)),
        )
        .route(
            "/admin/claude-code/test",
            post(posted!(TestForm, Which::Panel)),
        )
        .route(
            "/admin/claude-code/missing",
            post(posted!(MissingForm, Which::Panel)),
        )
        .route(
            "/admin/claude-code/credential/set",
            post(posted!(SetForm, Which::Credential)),
        )
        .route(
            "/admin/claude-code/credential/check",
            post(bare!(
                || ConsoleAsk::Claude(Ask::CredentialCheck),
                Which::Credential
            )),
        )
        .route(
            "/admin/claude-code/credential/clear",
            post(bare!(
                || ConsoleAsk::Claude(Ask::CredentialClear),
                Which::Credential
            )),
        )
        .route(
            "/admin/claude-code/credential/status",
            post(bare!(
                || ConsoleAsk::Claude(Ask::CredentialStatus),
                Which::Credential
            )),
        )
}

fn no_store(mut response: Response) -> Response {
    response.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

/// The answer to a post whose fields are not the form's.
pub(super) const NOT_OF_THE_FORM: &str = "the post is not of its form's fields";

/// Which page a post belongs to, for its answer's page and the way back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Panel,
    Credential,
}

impl Which {
    fn path(self) -> &'static str {
        match self {
            Which::Panel => PANEL,
            Which::Credential => CREDENTIAL,
        }
    }
}

/// A form's post, made an ask.
trait Asked {
    /// The agent whose folder a run's files are of, where the form names
    /// one, so the file forms its answer draws stay in that folder.
    fn scope(&self) -> Option<String> {
        None
    }
    fn ask(self) -> Result<ConsoleAsk, &'static str>;
}

#[derive(Deserialize)]
struct SendForm {
    message: String,
    /// Paths of the drafts folder, one a line.
    #[serde(default)]
    context: String,
    /// **The object the send is tied to** (Spec 6.3, act J3, child 3): the
    /// name of the object or drawn card selected on the Loop page's board,
    /// or none.
    #[serde(default)]
    object: String,
    /// Its card in the card's own grammar, sent with the message as the
    /// text [`card_text_name`] names.
    #[serde(default)]
    card: String,
    /// The piece of the platform the send is tied to, by its word, or none.
    #[serde(default)]
    part: String,
}

/// The refusal of a tie: a name not of an object's shape, a card without a
/// name or a name without a card.
pub const NOT_A_TIE: &str = "A send tied to an object names the object by an object's rule and carries its card, or carries neither; a send tied to a piece of the platform names one of the board's pieces and no object.";

/// **The name a tied piece of the platform's card goes under**, in the
/// run's context.
pub fn part_text_name(part: &str) -> String {
    format!("{PART_TEXT}{part}")
}

const PART_TEXT: &str = "the contract card of the platform's ";

/// **The piece of the platform a turn rides with**: the one a tied send's
/// contract card names, first in its context.
pub fn part_of(context: &[Context]) -> Option<&'static str> {
    match context.first()? {
        Context::Text { name, .. } => {
            let part = name.strip_prefix(PART_TEXT)?;
            SELECTABLE.iter().find(|p| **p == part).copied()
        }
        Context::File(_) => None,
    }
}

/// **The name a tied send's card goes under**, in the run's context.
pub fn card_text_name(object: &str) -> String {
    format!("{CARD_TEXT}{object}")
}

const CARD_TEXT: &str = "the card of the object ";

/// **The chip a turn rides with** (Spec 6.3): the object a tied send's
/// card names, first in its context, where the name is an object's.
pub fn chip_of(context: &[Context]) -> Option<String> {
    match context.first()? {
        Context::Text { name, .. } => name
            .strip_prefix(CARD_TEXT)
            .filter(|object| crate::store::loop_object::check_name(object).is_ok())
            .map(str::to_owned),
        Context::File(_) => None,
    }
}

/// **A send as the strip's forms make it**: the message, the drafts
/// folder's files one a line, and the selection's tie, the card first in
/// the context; `agent` the agent whose conversation it is a turn of.
pub(crate) fn send_ask(
    message: String,
    files: &str,
    object: &str,
    card: &str,
    part: &str,
    agent: Option<String>,
) -> Result<ConsoleAsk, &'static str> {
    let mut context: Vec<Context> = files
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|path| Context::File(path.to_owned()))
        .collect();
    match (object, card, part) {
        ("", "", "") => {}
        // **A piece of the platform**: its contract card is the server's
        // own, built from the carried copies, never the browser's text.
        ("", "", part) => {
            let part = SELECTABLE.iter().find(|p| **p == part).ok_or(NOT_A_TIE)?;
            context.insert(
                0,
                Context::Text {
                    name: part_text_name(part),
                    text: super::claude_context::part_card(part),
                },
            );
        }
        (object, card, "") if !card.trim().is_empty() => {
            crate::store::loop_object::check_name(object).map_err(|_| NOT_A_TIE)?;
            context.insert(
                0,
                Context::Text {
                    name: card_text_name(object),
                    text: card.replace("\r\n", "\n"),
                },
            );
        }
        _ => return Err(NOT_A_TIE),
    }
    Ok(ConsoleAsk::Claude(Ask::Send {
        message,
        context,
        agent,
        session: None,
        continues: false,
        app_prompt: None,
        mode: crate::claude::config::Mode::App,
    }))
}

impl Asked for SendForm {
    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        send_ask(
            self.message,
            &self.context,
            &self.object,
            &self.card,
            &self.part,
            None,
        )
    }
}

#[derive(Deserialize)]
struct RunForm {
    run: String,
    /// The agent whose turn's run it is, from a run read in that scope;
    /// absent, the panel's.
    #[serde(default)]
    agent: String,
}

impl Asked for RunForm {
    fn scope(&self) -> Option<String> {
        Some(self.agent.clone()).filter(|agent| crate::store::identity::is_agent_id(agent))
    }

    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        if !self.agent.is_empty() && !crate::store::identity::is_agent_id(&self.agent) {
            return Err("an agent is ag- and sixteen lowercase hex");
        }
        Ok(ConsoleAsk::Claude(Ask::Run {
            run: self.run.trim().to_owned(),
            since: 0,
        }))
    }
}

#[derive(Deserialize)]
struct StopForm {
    run: String,
    /// The agent whose turn's run it is, from a turn's box; absent, the
    /// panel's.
    #[serde(default)]
    agent: String,
}

impl Asked for StopForm {
    fn scope(&self) -> Option<String> {
        Some(self.agent.clone()).filter(|agent| crate::store::identity::is_agent_id(agent))
    }

    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        if !self.agent.is_empty() && !crate::store::identity::is_agent_id(&self.agent) {
            return Err("an agent is ag- and sixteen lowercase hex");
        }
        Ok(ConsoleAsk::Claude(Ask::Stop {
            run: self.run.trim().to_owned(),
        }))
    }
}

#[derive(Deserialize)]
struct ReadForm {
    path: String,
    /// The agent whose folder the file is in, from a turn's file; absent,
    /// the drafts folder itself.
    #[serde(default)]
    agent: String,
}

impl Asked for ReadForm {
    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        // **A turn's file is read by its own path**, as the listing named
        // it; a path typed into the panel is trimmed.
        let agent = Some(self.agent).filter(|agent| !agent.is_empty());
        Ok(ConsoleAsk::Claude(Ask::Read {
            path: if agent.is_some() {
                self.path
            } else {
                self.path.trim().to_owned()
            },
            agent,
        }))
    }
}

/// The missing-primitives report's form: the agent whose folder holds it,
/// from a turn that wrote it; absent, the drafts folder itself.
#[derive(Deserialize)]
struct MissingForm {
    #[serde(default)]
    agent: String,
}

impl Asked for MissingForm {
    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        Ok(ConsoleAsk::Claude(Ask::Missing {
            agent: Some(self.agent).filter(|agent| !agent.is_empty()),
        }))
    }
}

#[derive(Deserialize)]
struct TestForm {
    draft: String,
    /// The agent whose folder the draft is in, from a turn's run; absent,
    /// the drafts folder itself.
    #[serde(default)]
    agent: String,
}

impl Asked for TestForm {
    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        Ok(ConsoleAsk::Test(TestAsk::Test {
            draft: self.draft.trim().to_owned(),
            agent: Some(self.agent).filter(|agent| !agent.is_empty()),
        }))
    }
}

/// The credential's form: its kind and its value, which prints redacted.
#[derive(Deserialize)]
struct SetForm {
    kind: Kind,
    value: Secret,
}

impl Asked for SetForm {
    fn ask(self) -> Result<ConsoleAsk, &'static str> {
        Ok(ConsoleAsk::Claude(Ask::CredentialSet {
            kind: self.kind,
            value: self.value,
        }))
    }
}

/// **An answer as a pane draws it**, carried from the core's `draw` to the
/// post's handler on the answer's extensions, so the core stays one.
#[derive(Clone)]
enum Shown {
    Sent(String),
    Run(RunView),
    File(FileView),
    Missing(Vec<Primitive>),
    Credential(CredentialView),
    Tested(TestedView),
    Refused {
        word: String,
        message: String,
    },
    /// Not answered by the service: refused before the ask, or the
    /// service not reached, at its status.
    Failed {
        status: u16,
        words: String,
    },
}

#[derive(Clone)]
struct FileRow {
    path: String,
    size: String,
    sha256: String,
    /// The draft's name, where the file is a draft whose test the runner
    /// takes: `<name>.py` at the folder's root.
    draft: Option<String>,
}

#[derive(Clone)]
struct RunView {
    run: String,
    state: &'static str,
    hue: &'static str,
    running: bool,
    exit: Option<i32>,
    files: Vec<FileRow>,
    /// The agent whose folder the files are in, where the run is a turn's;
    /// its file forms carry it.
    agent: Option<String>,
}

#[derive(Clone)]
struct FileView {
    path: String,
    size: String,
    /// The file as text, where it is UTF-8 with no NUL.
    text: Option<String>,
}

#[derive(Clone)]
struct TestedView {
    draft: String,
    state: &'static str,
    hue: &'static str,
    exit: Option<i32>,
    millis: u64,
    output: String,
    /// Where the output shown is its tail: every byte it wrote.
    cut: Option<String>,
}

#[derive(Clone)]
struct CredentialView {
    /// `not_set`, `set` or `unreadable`.
    state: &'static str,
    kind: &'static str,
    token: bool,
    set_at: String,
    check: Option<(&'static str, &'static str, String)>,
    warn: bool,
    reason: String,
}

fn when(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

/// The draft a file of a run is, where it is one: `<name>.py` at the
/// folder's root, whose name the runner takes.
fn draft_of(path: &str) -> Option<String> {
    let name = path.strip_suffix(".py")?;
    tester::is_draft_name(name).then(|| name.to_owned())
}

fn file_row(w: Written) -> FileRow {
    FileRow {
        draft: draft_of(&w.path),
        size: bytes(w.size),
        sha256: w.sha256.unwrap_or_default(),
        path: w.path,
    }
}

impl Shown {
    fn of(answer: Answer) -> Shown {
        match answer {
            Answer::Sent { run, .. } => Shown::Sent(run),
            Answer::Run {
                run,
                state,
                exit,
                files,
                ..
            } => Shown::Run(RunView {
                run,
                state: match state {
                    RunState::Running => "running",
                    RunState::Done => "done",
                    RunState::Failed => "failed",
                    RunState::Cut => "cut at its bound",
                    RunState::Stopped => "stopped",
                },
                hue: match state {
                    RunState::Done => "ok",
                    RunState::Running => "warn flight",
                    RunState::Stopped => "warn",
                    RunState::Failed | RunState::Cut => "fail",
                },
                running: state == RunState::Running,
                exit,
                files: files.into_iter().map(file_row).collect(),
                agent: None,
            }),
            Answer::File { path, size, bytes } => {
                let text = base64::engine::general_purpose::STANDARD
                    .decode(bytes.as_bytes())
                    .ok()
                    .and_then(|raw| String::from_utf8(raw).ok())
                    .filter(|text| !text.contains('\0'));
                Shown::File(FileView {
                    path,
                    size: self::bytes(size),
                    text,
                })
            }
            Answer::Missing { missing } => Shown::Missing(missing),
            Answer::Credential(answer) => Shown::Credential(credential(answer.status)),
            Answer::Tested {
                draft,
                state,
                exit,
                millis,
                output,
                output_bytes,
                ..
            } => Shown::Tested(TestedView {
                draft,
                state: match state {
                    TestState::Passed => "passed",
                    TestState::Failed => "failed",
                    TestState::Cut => "cut at its bound",
                },
                hue: match state {
                    TestState::Passed => "ok",
                    TestState::Failed | TestState::Cut => "fail",
                },
                exit,
                millis,
                cut: (output_bytes > output.len() as u64).then(|| {
                    format!(
                        "the last {} of the {} it wrote",
                        self::bytes(output.len() as u64),
                        self::bytes(output_bytes)
                    )
                }),
                output,
            }),
            Answer::Refused { word, message } => Shown::Refused { word, message },
            // **A laying is the server's own ask**, never a panel form's.
            Answer::Laid { .. } | Answer::Referenced { .. } => Shown::Refused {
                word: "other".to_owned(),
                message: "the service answered a laying, which no form asks".to_owned(),
            },
            // **The hooks' asks are the server's own** (Spec 2.17), and no
            // form asks them.
            Answer::Listed(_) | Answer::HooksFolder { .. } | Answer::HooksForceClosed { .. } => {
                Shown::Refused {
                    word: "other".to_owned(),
                    message: "the service answered one of the hooks' asks, which no form asks"
                        .to_owned(),
                }
            }
            // **A person's write is the draft page's own ask**
            // (`loop_hand`), never a panel form's.
            Answer::Written { .. } => Shown::Refused {
                word: "other".to_owned(),
                message: "weaver-claude answered a write, which no panel form asks".to_owned(),
            },
            // **The memory is drawn by its own views** (`claude_memory`),
            // never through a panel form.
            Answer::Memory { .. } => Shown::Refused {
                word: "other".to_owned(),
                message: "weaver-claude answered with its memory, which this form does not draw"
                    .to_owned(),
            },
        }
    }
}

fn credential(status: Status) -> CredentialView {
    let mut view = CredentialView {
        state: "not_set",
        kind: "",
        token: false,
        set_at: String::new(),
        check: None,
        warn: false,
        reason: String::new(),
    };
    match status {
        Status::NotSet => {}
        Status::Set {
            kind,
            set_at,
            check,
            warn,
        } => {
            view.state = "set";
            view.token = kind == Kind::OauthToken;
            view.kind = match kind {
                Kind::ApiKey => "API key",
                Kind::OauthToken => "long-lived token",
            };
            view.set_at = when(set_at);
            view.check = check.map(|c| {
                let (word, hue) = match c.outcome {
                    Outcome::Accepted => ("accepted", "ok"),
                    Outcome::Refused => ("refused", "fail"),
                    Outcome::Unreachable => ("unreachable", "warn"),
                };
                (word, hue, when(c.at))
            });
            view.warn = warn;
        }
        Status::Unreadable { reason } => {
            view.state = "unreadable";
            view.reason = reason;
        }
    }
    view
}

#[derive(Template)]
#[template(path = "claude_code_answer.html")]
struct AnswerFragment {
    shown: Shown,
}

#[derive(Template)]
#[template(path = "claude_code_answer_page.html")]
struct AnswerPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    shown: Shown,
    back: &'static str,
}

#[derive(Template)]
#[template(path = "claude_code.html")]
struct PanelPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    switch_on: &'static str,
    asks_where: &'static str,
    /// The agents whose talk page this person reads: box/name and address.
    talks: Vec<(String, String)>,
    /// Claude Code's mode and its switch (Spec 2.16).
    mode: super::app_prompt::ModeView,
    /// Each mode's app prompt editor, app first (Spec 2.16).
    apps: Vec<super::app_prompt::View>,
    /// **Which path holds each agent**, with its switch (Spec 2.17).
    paths: Vec<super::agent_path::PathRow>,
    /// What does not hold for a hooks session (Spec 2.17).
    hooks_said: &'static str,
    /// What a force-closed agent's row says, with the remedy (Spec 2.17).
    closed_said: &'static str,
}

/// Each agent's name and its talk page, with its identity where two share the
/// name, one of them retired.
fn talks_of(agents: &[Agent]) -> Vec<(String, String)> {
    let label = |a: &Agent| format!("{}/{}", a.r#box, a.name);
    let named = |a: &Agent| {
        let shared = agents.iter().filter(|b| label(b) == label(a)).count() > 1;
        match shared {
            true => format!("{} ({})", label(a), a.agent_id),
            false => label(a),
        }
    };
    let href = |a: &Agent| talk_href(a.agent_id.as_str());
    agents.iter().map(|a| (named(a), href(a))).collect()
}

#[derive(Template)]
#[template(path = "claude_code_credential.html")]
struct CredentialPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    value_bound: usize,
}

/// **A page's load**: the admin's session, the page, and no ask.
async fn page(store: Store, seams: &Seams, headers: HeaderMap, which: Which) -> Response {
    let session = match admin_session(&store, &seams.policy, &headers).await {
        Ok(Ok(session)) => session,
        Ok(Err(_)) => return (StatusCode::FORBIDDEN, NOT_AN_ADMIN).into_response(),
        Err(answer) => return answer,
    };
    let chrome = match super::Chrome::of(&store, &session.person_id).await {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    let rendered = match which {
        Which::Panel => PanelPage {
            here: "claude-code",
            who: session.name,
            admin: true,
            chrome,
            switch_on: SWITCH_ON,
            asks_where: ASKS_WHERE,
            talks: match store.readable_agents(&session.person_id).await {
                Ok(agents) => talks_of(&agents),
                Err(e) => return fault(e),
            },
            mode: match super::app_prompt::mode_view(&store).await {
                Ok(mode) => mode,
                Err(e) => return fault(e),
            },
            apps: match super::app_prompt::views(&store).await {
                Ok(apps) => apps,
                Err(e) => return fault(e),
            },
            paths: match super::agent_path::rows(&store).await {
                Ok(paths) => paths,
                Err(e) => return fault(e),
            },
            hooks_said: HOOKS_SAID,
            closed_said: super::agent_path::CLOSED_SAID,
        }
        .render(),
        Which::Credential => CredentialPage {
            here: "claude-code",
            who: session.name,
            admin: true,
            chrome,
            value_bound: crate::claude::credential::VALUE_BOUND,
        }
        .render(),
    };
    match rendered {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// **A form's post, asked and drawn**: the core's answer carried as
/// [`Shown`], then drawn in place or as the answer's page.
async fn post_ask<A: IntoAsk>(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    ask: A,
    back: Which,
    scope: Option<String>,
) -> Response {
    let htmx = super::reading::in_place(&headers);
    let mut answer = asked(store.clone(), seams, &headers, ask.into_ask(), |answer| {
        let mut drawn = StatusCode::OK.into_response();
        let mut shown = Shown::of(answer);
        if let Shown::Run(run) = &mut shown {
            run.agent = scope;
        }
        drawn.extensions_mut().insert(shown);
        drawn
    })
    .await;
    let shown = match answer.extensions_mut().remove::<Shown>() {
        Some(shown) => shown,
        // A 401 is the frame's to draw, and a bare post's refusal is its
        // words at its status, as every surface's is.
        None if answer.status() == StatusCode::UNAUTHORIZED || !htmx => return answer,
        None => {
            let status = answer.status().as_u16();
            let words = match axum::body::to_bytes(answer.into_body(), WORDS_BOUND).await {
                Ok(words) => String::from_utf8_lossy(&words).into_owned(),
                Err(_) => "the answer could not be read".to_owned(),
            };
            Shown::Failed { status, words }
        }
    };
    if htmx {
        return match (AnswerFragment { shown }).render() {
            Ok(html) => Html(html).into_response(),
            Err(e) => fault(e),
        };
    }
    let session = match gate::session_in_background(&store, &seams.policy, &headers).await {
        Ok(Some(session)) => session,
        Ok(None) => return NoSession.into_response(),
        Err(e) => return fault(e),
    };
    let chrome = match super::Chrome::of(&store, &session.person_id).await {
        Ok(chrome) => chrome,
        Err(e) => return fault(e),
    };
    let page = AnswerPage {
        here: "claude-code",
        who: session.name,
        admin: true,
        chrome,
        shown,
        back: back.path(),
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// The most of a refusal's words a pane reads: every refusal of the core
/// is a sentence.
const WORDS_BOUND: usize = 16 << 10;

/// What [`post_ask`] asks: a form's ask, or a bare post's.
trait IntoAsk {
    fn into_ask(self) -> ConsoleAsk;
}

impl IntoAsk for ConsoleAsk {
    fn into_ask(self) -> ConsoleAsk {
        self
    }
}

impl<F: Fn() -> ConsoleAsk> IntoAsk for F {
    fn into_ask(self) -> ConsoleAsk {
        self()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A tied send carries the card as a named text**, first in the
    /// context; a send with neither field is untied; a name without a card,
    /// a card without a name or a name of another shape is refused.
    ///
    /// Perturbation: send the card after the files, and it is not first.
    #[test]
    fn a_tied_send_carries_the_objects_card() {
        let send = |object: &str, card: &str| {
            SendForm {
                message: "Write it.".into(),
                context: "notes.md\n".into(),
                object: object.into(),
                card: card.into(),
                part: String::new(),
            }
            .ask()
        };
        let Ok(ConsoleAsk::Claude(Ask::Send { context, .. })) =
            send("put_turn", "process gate decoder\r\nleg\r\n")
        else {
            panic!("a tied send is an ask");
        };
        assert!(
            matches!(&context[0], Context::Text { name, text }
                if *name == card_text_name("put_turn") && text == "process gate decoder\nleg\n"),
            "{context:?}"
        );
        assert!(matches!(&context[1], Context::File(path) if path == "notes.md"));
        let Ok(ConsoleAsk::Claude(Ask::Send { context, .. })) = send("", "") else {
            panic!("an untied send is an ask");
        };
        assert_eq!(context.len(), 1);
        for (object, card) in [("put_turn", ""), ("", "a card"), ("Put", "a card")] {
            assert!(
                matches!(send(object, card), Err(NOT_A_TIE)),
                "{object} {card}"
            );
        }
    }
}
