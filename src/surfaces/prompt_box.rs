//! conforms: web-the-loop-page-seeds-reads-and-restores-by-name
//!
//! **The system prompt box and restore by name** (Spec 6.3, 7.5; the prompt
//! box, child 3), in Build's column of the Loop page, under the three
//! verbs. The Loop page loads the box from `GET /agents/{agent}/loop/prompt`
//! through htmx, the fragment alone where the request is htmx's, and a plain
//! link to the same address draws it on a page of its own.
//!
//! - **The box reads back** through the person's `read-prompt`, drawing one
//!   of the four answers: the prompt kept, its text in the box; none; a
//!   prompt held whose text is not kept; a save point that does not say.
//! - **Install prompt** (`POST /agents/{agent}/loop/prompt`, the form's
//!   one field `prompt`) checks the text by the carried length's rule
//!   (`admin_service::check_prompt`) before anything is recorded, then asks
//!   the person's `install_prompt`; a refusal keeps the typed text in the
//!   box.
//! - **The save points** are listed through the person's
//!   `list-save-points`, in ordinal order, newest last, the last marked as
//!   what the next load restores; a loadable row has a radio, and one that
//!   is not shows its reason in its place.
//! - **Restore this save point** (`POST /agents/{agent}/loop/restore`, the
//!   form's one field `save_point`) asks the person's `restore_named`.
//!
//! Every ask goes through the listener's held ask, which checks the grant,
//! the connection's ceiling and its `prompt` capability again, each refusal
//! one record. Each disabled verb says the first condition that fails in
//! one short line. The prompt's text enters no record, log line or error.

use askama::Template;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use std::collections::BTreeSet;

use crate::link::admin_service::PromptUnfit;
use crate::link::frames::VerbOutcome;
use crate::link::listener::{Act, Admission, Asker, Listener, VerbError};
use crate::link::prompt_box::{
    PromptBack, PromptInstall, SaveHow, SaveName, SavePoints, SavePointsBack,
};
use crate::store::{AgentId, Store};
use crate::surfaces::loop_install::{
    Admitted, admitted, in_its_words, refused_answer, unconfirmed,
};
use crate::surfaces::reading::{Seams, fault, live_ceiling, not_found, readable, refusal_status};

/// The box's address: its read (`GET`) and Install prompt (`POST`).
pub const PROMPT_PATH: &str = "/agents/{agent}/loop/prompt";
/// Restore this save point's address.
pub const RESTORE_PATH: &str = "/agents/{agent}/loop/restore";

/// A seed's refusals' action, its own records.
pub const SEED_ACTION: &str = "prompt seed";
/// A named restore's refusals' action.
pub const RESTORE_ACTION: &str = "prompt restore";

/// **Beside the box** (the Planner's ruling of 2026-12-05).
pub const BESIDE_THE_BOX: &str = "At most 32,768 bytes.";
/// The prompt holds a control character other than tab, line feed and
/// carriage return.
pub const HOLDS_CONTROL: &str = "The prompt holds a control character.";
/// The prompt's carried length passes the bound.
pub const PAST_BOUND: &str =
    "At most 32,768 bytes as the agent carries it, quotes and line breaks counted twice.";
/// admin refused the prompt as `prompt_refused` naming `frame`.
pub const TOO_LARGE_TO_CARRY: &str = "The prompt is too large for the agent to carry.";
/// The prompt is empty.
pub const EMPTY: &str = "The prompt is empty.";

/// The read found the prompt kept.
pub const KEPT: &str = "Installed. The next load seats it.";
/// The read found none.
pub const NONE_INSTALLED: &str = "No prompt is installed. The next load seats none.";
/// Where no save point is kept.
pub const NO_SAVE_POINTS: &str = "No save point is kept yet.";
/// Where older lines were left out.
pub const CUT: &str = "Older save points are left out.";
/// The last row's mark.
pub const NEXT_LOAD: &str = "the next load restores it";
/// **A connection whose service is before version 4** (Spec 7.5; the
/// operator's walk of 2026-12-08, in plain words): the box is drawn read
/// only with this line, and nothing is sent.
pub const BEFORE_FOUR: &str = "This agent's appliance runs an older admin service that cannot take a prompt from Weaver Web. A newer appliance can.";
/// The list's line on such a connection, in the same plain words.
pub const BEFORE_FOUR_SAVE_POINTS: &str = "This agent's appliance runs an older admin service that cannot list its save points to Weaver Web. A newer appliance can.";
/// The page's wait passed with the read unanswered.
pub const READ_PENDING: &str = "The read runs on past the page's wait; read the box again.";

/// The form's refusal.
pub const NOT_THE_PROMPT_FORM: &str =
    "The form is not the prompt box's: it carries one prompt, once.";
/// The restore form's refusal.
pub const NOT_THE_RESTORE_FORM: &str =
    "The form is not Restore's: it names one save point, once, of a save point's shape.";

/// **Each verb's reasons, the first condition that fails**, each at most
/// `loop_grid::WHY_MOST` characters (Spec 6.3).
pub mod why {
    pub const SEED_NOT_GRANTED: &str = "Your grants lack seed.";
    pub const READ_NOT_GRANTED: &str = "Your grants lack read-prompt.";
    pub const LIST_NOT_GRANTED: &str = "Your grants lack list-save-points.";
    pub const RESTORE_NOT_GRANTED: &str = "Your grants lack restore.";
    pub const NOT_CONNECTED: &str = "admin-con is not connected.";
    pub const BEFORE_FOUR: &str = "The appliance's admin is older.";
    pub const SEED_NOT_CEILING: &str = "The ceiling lacks seed.";
    pub const READ_NOT_CEILING: &str = "The ceiling lacks read-prompt.";
    pub const LIST_NOT_CEILING: &str = "The ceiling lacks list-save-points.";
    pub const RESTORE_NOT_CEILING: &str = "The ceiling lacks restore.";
    pub const NOT_READ: &str = "The load state is not read.";
    pub const NOT_UNLOADED: &str = "The agent is not unloaded.";
    pub const IN_TRANSITION: &str = "The agent is in transition.";
    pub const NONE_LOADABLE: &str = "No save point can be restored.";
    /// Every reason, for the test of their length.
    pub const ALL: [&str; 14] = [
        SEED_NOT_GRANTED,
        READ_NOT_GRANTED,
        LIST_NOT_GRANTED,
        RESTORE_NOT_GRANTED,
        NOT_CONNECTED,
        BEFORE_FOUR,
        SEED_NOT_CEILING,
        READ_NOT_CEILING,
        LIST_NOT_CEILING,
        RESTORE_NOT_CEILING,
        NOT_READ,
        NOT_UNLOADED,
        IN_TRANSITION,
        NONE_LOADABLE,
    ];
}

/// **What the box offers, or why not** (Spec 6.3, 7.5): each verb's first
/// failing condition, `None` where it is offered. Presentation alone: each
/// ask checks everything again, and the agent judges last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offers {
    pub install: Option<&'static str>,
    pub read: Option<&'static str>,
    pub list: Option<&'static str>,
    pub restore: Option<&'static str>,
}

/// The facts the offers are read from: the person's grants on the agent,
/// whether admin-con is connected and stated `prompt` (`None` where it is
/// not connected), its ceiling, and the register row's load state and
/// transition.
pub fn offers(
    granted: &BTreeSet<String>,
    takes: Option<bool>,
    ceiling: &[String],
    load_state: Option<&str>,
    in_transition: bool,
) -> Offers {
    let carried = |line: &str, not_granted, not_ceiling| {
        if !granted.contains(line) {
            Some(not_granted)
        } else if takes.is_none() {
            Some(why::NOT_CONNECTED)
        } else if takes == Some(false) {
            Some(why::BEFORE_FOUR)
        } else if !ceiling.iter().any(|c| c == line) {
            Some(not_ceiling)
        } else {
            None
        }
    };
    let unloaded = |transition_counts: bool| match load_state {
        None => Some(why::NOT_READ),
        Some("unloaded") if transition_counts && in_transition => Some(why::IN_TRANSITION),
        Some("unloaded") => None,
        Some(_) => Some(why::NOT_UNLOADED),
    };
    Offers {
        install: carried("seed", why::SEED_NOT_GRANTED, why::SEED_NOT_CEILING)
            .or_else(|| unloaded(true)),
        read: carried("read-prompt", why::READ_NOT_GRANTED, why::READ_NOT_CEILING),
        list: carried(
            "list-save-points",
            why::LIST_NOT_GRANTED,
            why::LIST_NOT_CEILING,
        ),
        restore: carried(
            "restore",
            why::RESTORE_NOT_GRANTED,
            why::RESTORE_NOT_CEILING,
        )
        .or_else(|| unloaded(false)),
    }
}

/// **A refused prompt in the page's sentences** (the Planner's ruling of
/// 2026-12-05).
pub fn unfit_said(unfit: &PromptUnfit) -> &'static str {
    match unfit {
        PromptUnfit::Empty => EMPTY,
        PromptUnfit::ControlCharacter => HOLDS_CONTROL,
        PromptUnfit::PastBound { .. } => PAST_BOUND,
    }
}

/// **admin's refusal of a seed, said**: `prompt_refused` naming `frame` in
/// the Planner's sentence, every other in its own words.
pub fn refusal_said(outcome: &VerbOutcome) -> String {
    let answer = outcome.answer.as_ref();
    let kind = answer.and_then(|a| a.get("kind")).and_then(|k| k.as_str());
    let cause = answer.and_then(|a| a.get("cause")).and_then(|c| c.as_str());
    if kind == Some("prompt_refused") && cause == Some("frame") {
        TOO_LARGE_TO_CARRY.to_owned()
    } else {
        format!("admin's refusal, in its words: {}", in_its_words(outcome))
    }
}

/// The first twelve of a digest, as the page says it.
fn short(sha256: &str) -> &str {
    sha256.get(..12).unwrap_or(sha256)
}

/// **The one-field form, parsed with no record**: `field`, once, and
/// nothing else, its value decoded strictly ([`strict`]).
fn one_field(body: &[u8], field: &str) -> Option<String> {
    let mut found = None;
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &b""[..]),
        };
        if strict(key)? != field || found.is_some() {
            return None;
        }
        found = Some(strict(value)?);
    }
    found
}

/// **A form member decoded strictly**: `+` a space and `%XX` its byte, as
/// a browser encodes them, a `%` not before two hex digits kept, and the
/// bytes then UTF-8 or nothing. A lossy decoder would turn bytes that are
/// not UTF-8 into U+FFFD and install what was never typed; a U+FFFD sent
/// as its own three bytes is taken.
fn strict(raw: &[u8]) -> Option<String> {
    let hex = |b: u8| char::from(b).to_digit(16);
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        match raw[at] {
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            b'%' if at + 2 < raw.len() => match (hex(raw[at + 1]), hex(raw[at + 2])) {
                (Some(high), Some(low)) => {
                    out.push((high * 16 + low) as u8);
                    at += 3;
                }
                _ => {
                    out.push(b'%');
                    at += 1;
                }
            },
            b => {
                out.push(b);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// **The prompt's form**: one field, `prompt`, once. A browser's textarea
/// sends a line break as a carriage return and a line feed, both kept.
pub fn parse_prompt(body: &[u8]) -> Result<String, &'static str> {
    one_field(body, "prompt").ok_or(NOT_THE_PROMPT_FORM)
}

/// **Restore's form**: one field, `save_point`, once, of a save point's
/// shape.
pub fn parse_restore(body: &[u8]) -> Result<SaveName, &'static str> {
    one_field(body, "save_point")
        .and_then(|name| SaveName::new(&name).ok())
        .ok_or(NOT_THE_RESTORE_FORM)
}

/// One save point as the list draws it.
pub struct Row {
    pub name: String,
    pub taken: String,
    pub how: &'static str,
    pub prompt: String,
    /// Why it cannot be restored, drawn in place of its radio; `None`
    /// where it can.
    pub not_loadable: Option<String>,
    /// The last row: what the next load restores.
    pub next: bool,
}

/// **The box and the list as drawn** (Spec 6.3, 7.5).
pub struct BoxView {
    pub agent_id: String,
    /// The box's text: what the read found kept, or the text a refused
    /// install keeps.
    pub text: String,
    /// What the read found, said, or why it was not read.
    pub read_said: String,
    pub install_offered: bool,
    pub install_why: &'static str,
    pub beside: &'static str,
    /// An install's or a restore's outcome, where one was asked.
    pub outcome: Option<String>,
    pub rows: Vec<Row>,
    pub cut: bool,
    /// What the list says in place of rows, or above them: none kept, not
    /// asked and why, or the read's refusal.
    pub list_said: Option<String>,
    pub restore_offered: bool,
    pub restore_why: &'static str,
    /// The last row's mark and the cut's line, in their constants' words.
    pub next_said: &'static str,
    pub cut_said: &'static str,
}

#[derive(Template)]
#[template(path = "prompt_box.html")]
struct Fragment {
    b: BoxView,
}

#[derive(Template)]
#[template(path = "prompt_page.html")]
struct Page {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    b: BoxView,
}

/// What a read of the box or the list came to.
pub(crate) enum Read<T> {
    /// Not offered, and why.
    NotOffered(&'static str),
    Got(T),
    Refused(VerbError),
    /// The page's wait passed first.
    Pending,
}

/// A read with no admission: shed where it is offered, else its reason.
fn shed<T>(offered: bool, why: Option<&'static str>) -> Read<T> {
    if offered {
        Read::Refused(VerbError::Shed)
    } else {
        Read::NotOffered(why.unwrap_or_default())
    }
}

/// **A read not offered keeps its reason on every path**; an offered
/// one is drawn as it ended, refused where its task ended without a
/// word, and pending where the wait passed first.
pub(crate) async fn waited<T>(
    offered: bool,
    why: Option<&'static str>,
    deadline: tokio::time::Instant,
    rx: tokio::sync::oneshot::Receiver<Result<T, VerbError>>,
) -> Read<T> {
    if !offered {
        return Read::NotOffered(why.unwrap_or_default());
    }
    match tokio::time::timeout_at(deadline, rx).await {
        Ok(Ok(Ok(back))) => Read::Got(back),
        Ok(Ok(Err(refused))) => Read::Refused(refused),
        Ok(Err(_)) => Read::Refused(VerbError::Server(
            "the read's task ended without its answer".to_owned(),
        )),
        Err(_) => Read::Pending,
    }
}

/// **The two reads**, each where it is offered, under one admission
/// handed from the first to the second, in a task the request cannot cut,
/// waited for up to the silence bound. With no admission, each offered read
/// is shed.
async fn read_both(
    listener: &Listener,
    admission: Option<Admission>,
    asker: &Asker,
    id: &AgentId,
    offers: &Offers,
) -> (Read<PromptBack>, Read<SavePointsBack>) {
    let (read_offered, list_offered) = (offers.read.is_none(), offers.list.is_none());
    if !read_offered && !list_offered {
        return (
            Read::NotOffered(offers.read.unwrap_or_default()),
            Read::NotOffered(offers.list.unwrap_or_default()),
        );
    }
    let Some(admission) = admission else {
        return (
            shed(read_offered, offers.read),
            shed(list_offered, offers.list),
        );
    };
    let (listener, asker, id) = (listener.clone(), asker.clone(), id.clone());
    let deadline = tokio::time::Instant::now() + listener.silence();
    // **Each read is published as it ends**, so one that ended is drawn
    // though the other is still waited for; the asks go on in a task the
    // request cannot cut, their audit's work with them.
    let (prompt_tx, prompt_rx) = tokio::sync::oneshot::channel();
    let (list_tx, list_rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let mut admission = Some(admission);
        // **The prompt's answer is waited for in a task of its own** as
        // soon as its ask is placed, so the listing's ask never holds a
        // prompt read that has ended.
        let prompt = if read_offered {
            let (back, asked) = listener
                .ask_under(
                    admission.take().expect("held"),
                    &asker,
                    &id,
                    Act::ReadPrompt,
                )
                .await;
            admission = back;
            Some(tokio::spawn(async move {
                let read = match asked {
                    Ok(asked) => asked.prompt_read().await,
                    Err(refused) => Err(refused),
                };
                let _ = prompt_tx.send(read);
            }))
        } else {
            None
        };
        let list = if list_offered {
            match admission.take() {
                Some(held) => Some(
                    listener
                        .ask_under(held, &asker, &id, Act::SavePoints)
                        .await
                        .1,
                ),
                None => Some(Err(VerbError::Shed)),
            }
        } else {
            None
        };
        if let Some(asked) = list {
            let read = match asked {
                Ok(asked) => asked.save_points().await,
                Err(refused) => Err(refused),
            };
            let _ = list_tx.send(read);
        }
        if let Some(prompt) = prompt {
            let _ = prompt.await;
        }
    });
    tokio::join!(
        waited(read_offered, offers.read, deadline, prompt_rx),
        waited(list_offered, offers.list, deadline, list_rx),
    )
}

/// **The box and the list drawn from the two reads**, `typed` the text a
/// refused install keeps in the box.
fn drawn(
    agent: &str,
    offers: &Offers,
    prompt: Read<PromptBack>,
    list: Read<SavePointsBack>,
    typed: Option<String>,
    outcome: Option<String>,
) -> BoxView {
    let before_four = offers.read == Some(why::BEFORE_FOUR);
    let (text, read_said) = match prompt {
        Read::Got(PromptBack::Kept {
            sha256,
            save_point,
            text,
        }) => (
            text,
            format!("{KEPT} sha256 {}, save point {save_point}.", short(&sha256)),
        ),
        Read::Got(PromptBack::None) => (String::new(), NONE_INSTALLED.to_owned()),
        Read::Got(PromptBack::Unkept { sha256, save_point }) => (
            String::new(),
            format!(
                "A prompt is installed whose text is not kept: sha256 {}, save point {save_point}. Installing a new prompt replaces it.",
                short(&sha256)
            ),
        ),
        Read::Got(PromptBack::Unknown { save_point }) => (
            String::new(),
            format!("The save point {save_point} does not say which prompt it holds."),
        ),
        Read::Got(PromptBack::Refused(outcome)) => (
            String::new(),
            format!(
                "Not read: admin's refusal, in its words: {}",
                in_its_words(&outcome)
            ),
        ),
        Read::Refused(refused) => (String::new(), format!("Not read: {refused}")),
        Read::Pending => (String::new(), READ_PENDING.to_owned()),
        Read::NotOffered(_) if before_four => (String::new(), BEFORE_FOUR.to_owned()),
        Read::NotOffered(why) => (String::new(), format!("Not read: {why}")),
    };
    let (rows, cut, list_said) = match list {
        Read::Got(SavePointsBack::Listed(SavePoints { lines, cut })) => {
            let last = lines.len().saturating_sub(1);
            let rows: Vec<Row> = lines
                .into_iter()
                .enumerate()
                .map(|(i, line)| Row {
                    name: line.name,
                    taken: line.taken.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
                    how: match line.how {
                        SaveHow::Published => "published",
                        SaveHow::Named => "named",
                    },
                    prompt: line
                        .prompt
                        .as_deref()
                        .map(|p| short(p).to_owned())
                        .unwrap_or_else(|| "none".to_owned()),
                    not_loadable: line.loadable.err(),
                    next: i == last,
                })
                .collect();
            let said = rows.is_empty().then(|| NO_SAVE_POINTS.to_owned());
            (rows, cut, said)
        }
        Read::Got(SavePointsBack::Refused(outcome)) => (
            Vec::new(),
            false,
            Some(format!(
                "Not listed: admin's refusal, in its words: {}",
                in_its_words(&outcome)
            )),
        ),
        Read::Refused(refused) => (Vec::new(), false, Some(format!("Not listed: {refused}"))),
        Read::Pending => (Vec::new(), false, Some(READ_PENDING.to_owned())),
        Read::NotOffered(_) if offers.list == Some(why::BEFORE_FOUR) => {
            (Vec::new(), false, Some(BEFORE_FOUR_SAVE_POINTS.to_owned()))
        }
        Read::NotOffered(why) => (Vec::new(), false, Some(format!("Not listed: {why}"))),
    };
    let restore_why = offers
        .restore
        .or_else(|| (!rows.iter().any(|r| r.not_loadable.is_none())).then_some(why::NONE_LOADABLE));
    BoxView {
        agent_id: agent.to_owned(),
        text: typed.unwrap_or(text),
        read_said,
        install_offered: offers.install.is_none(),
        install_why: offers.install.unwrap_or(""),
        beside: BESIDE_THE_BOX,
        outcome,
        rows,
        cut,
        list_said,
        restore_offered: restore_why.is_none(),
        restore_why: restore_why.unwrap_or(""),
        next_said: NEXT_LOAD,
        cut_said: CUT,
    }
}

/// The facts the offers are read from, for the person on the agent.
async fn offers_of(
    store: &Store,
    listener: &Listener,
    person: &str,
    id: &AgentId,
) -> anyhow::Result<Option<Offers>> {
    let Some(row) = store.agent(id).await? else {
        return Ok(None);
    };
    let granted = store.verbs_on(person, id).await?;
    Ok(Some(offers(
        &granted,
        listener.takes_prompts(id),
        &live_ceiling(&row),
        row.load_state.as_deref(),
        row.in_transition_at.is_some(),
    )))
}

/// The box answered: the fragment where htmx asked for it, else a page of
/// its own, never kept by a cache since it carries the prompt's text.
async fn answered(
    store: &Store,
    headers: &HeaderMap,
    status: StatusCode,
    person: &str,
    name: String,
    b: BoxView,
) -> Response {
    let html = if headers.contains_key("hx-request") {
        Fragment { b }.render()
    } else {
        let (admin, chrome) = match (
            store.is_admin(person).await,
            super::Chrome::of(store, person).await,
        ) {
            (Ok(admin), Ok(chrome)) => (admin, chrome),
            // **A write's outcome is never lost to the page's chrome**: a
            // write that ran is said in the box alone where the chrome
            // cannot be read.
            (Err(e), _) | (_, Err(e)) if b.outcome.is_some() => {
                tracing::error!("the prompt box's page chrome could not be read: {e:#}");
                return finished(status, Fragment { b }.render());
            }
            (Err(e), _) | (_, Err(e)) => return fault(e),
        };
        Page {
            here: "agents",
            who: name,
            admin,
            chrome,
            b,
        }
        .render()
    };
    finished(status, html)
}

/// The box's HTML at its status, never kept by a cache.
fn finished(status: StatusCode, html: Result<String, askama::Error>) -> Response {
    match html {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The box read** (`GET`): for every person holding a grant on the agent,
/// read as every reading page is, no grant answered exactly as an unknown
/// agent; each read asked where it is offered.
pub async fn page(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    box_read(&store, seams, &headers, &agent, StatusCode::OK, None, None).await
}

/// **The box read for a reader**, at `status`, `typed` kept in the box and
/// `outcome` above it: a person without a grant meets the unknown agent,
/// and nothing is recorded but the reads.
async fn box_read(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    typed: Option<String>,
    outcome: Option<String>,
) -> Response {
    let (session, id, _) = match readable(store, &seams.policy, headers, agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let offers = match offers_of(store, &seams.asker, &session.person_id, &id).await {
        Ok(Some(offers)) => offers,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let asker = Asker {
        session_id: session.session_id,
        person_id: session.person_id.clone(),
    };
    let admission = if offers.read.is_none() || offers.list.is_none() {
        seams.asker.admit_ask(&session.person_id)
    } else {
        None
    };
    let (prompt, list) = read_both(&seams.asker, admission, &asker, &id, &offers).await;
    let b = drawn(agent, &offers, prompt, list, typed, outcome);
    answered(store, headers, status, &session.person_id, session.name, b).await
}

/// The writer of an install or a restore: the agent, the asker and its name.
struct Writer {
    id: AgentId,
    asker: Asker,
    name: String,
    agent: String,
}

/// **After a write, the box and the list read again**, the write's outcome
/// above them and `typed` kept in the box where the write was refused.
async fn redrawn(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    status: StatusCode,
    w: Writer,
    typed: Option<String>,
    outcome: String,
) -> Response {
    let Writer {
        id,
        asker,
        name,
        agent,
    } = w;
    let offers = match offers_of(store, &seams.asker, &asker.person_id, &id).await {
        Ok(Some(offers)) => offers,
        Ok(None) => return not_found(),
        // **The write's outcome stands though the box cannot be read
        // again**: it is said with the failure, and nothing of the box.
        Err(e) => {
            tracing::error!("{agent}: the prompt box could not be read again after a write: {e:#}");
            return (
                status,
                [(header::CACHE_CONTROL, "no-store")],
                format!("{outcome} The box could not be read again: {e:#}"),
            )
                .into_response();
        }
    };
    let admission = seams.asker.admit_ask(&asker.person_id);
    let (prompt, list) = read_both(&seams.asker, admission, &asker, &id, &offers).await;
    let b = drawn(&agent, &offers, prompt, list, typed, Some(outcome));
    answered(store, headers, status, &asker.person_id, name, b).await
}

/// **What came of a write, said**, at its status: `Ok(words)` to draw,
/// `Err(answer)` for a refusal answered at its own status alone. A write
/// sent and not answered may have run, so it is said not confirmed before
/// any refusal's mapping.
fn written(
    asked: Result<
        Result<Result<VerbOutcome, VerbError>, tokio::task::JoinError>,
        tokio::time::error::Elapsed,
    >,
    landed: impl Fn(&VerbOutcome) -> String,
    refused_said: impl Fn(&VerbOutcome) -> String,
    not_confirmed: &str,
) -> Result<(StatusCode, bool, String), Box<Response>> {
    match asked {
        Ok(Ok(Ok(outcome))) if outcome.exit_code == Some(0) => {
            Ok((StatusCode::OK, true, landed(&outcome)))
        }
        Ok(Ok(Ok(outcome))) => Ok((StatusCode::OK, false, refused_said(&outcome))),
        Ok(Ok(Err(refused))) if unconfirmed(&refused) => Ok((
            StatusCode::BAD_GATEWAY,
            false,
            format!("{not_confirmed} ({refused})"),
        )),
        Ok(Ok(Err(refused))) => match refused_answer(&refused) {
            Some(answer) => Err(Box::new(answer)),
            None => Ok((
                refusal_status(&refused),
                false,
                format!("Not asked: {refused}"),
            )),
        },
        Ok(Err(e)) => Err(Box::new(fault(anyhow::anyhow!(
            "the ask's task ended: {e}"
        )))),
        Err(_) => Ok((
            StatusCode::ACCEPTED,
            false,
            "The ask runs on past the server's wait; read the box again for its outcome."
                .to_owned(),
        )),
    }
}

/// A seed sent and not answered.
pub const SEED_NOT_CONFIRMED: &str = "The install was not confirmed: admin may have entered the prompt with no answer of it read here, so the box reads what the next load seats";
/// A named restore sent and not answered.
pub const RESTORE_NOT_CONFIRMED: &str = "The restore was not confirmed: admin may have named the save point with no answer of it read here, so the list reads what the next load restores";

/// The answer's member `name`, as text.
fn member(outcome: &VerbOutcome, name: &str) -> String {
    outcome
        .answer
        .as_ref()
        .and_then(|a| a.get(name))
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string())
        })
        .unwrap_or_default()
}

/// **Install prompt** (`POST`, Spec 7.5): the form parsed (400), the
/// session, the admission and any grant (`loop_install::admitted`, a
/// refusal record naming [`SEED_ACTION`] for no grant), the text checked
/// before any record (400, the text kept in the box), then the person's
/// `install_prompt`. Its text enters no record, log line or error.
pub async fn install(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let text = match parse_prompt(&body) {
        Ok(text) => text,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    // **The text is checked before any record** (Spec 6.3, 7.5): one that
    // fails is drawn back in the box for a reader, and a person without a
    // grant meets the unknown agent, neither written.
    let install = match PromptInstall::new(&text) {
        Ok(install) => install,
        Err(unfit) => {
            return box_read(
                &store,
                seams,
                &headers,
                &agent,
                StatusCode::BAD_REQUEST,
                Some(text),
                Some(unfit_said(&unfit).to_owned()),
            )
            .await;
        }
    };
    let Admitted {
        id,
        asker,
        name,
        admission,
    } = match admitted(&store, seams, &headers, &agent, SEED_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    let (sha256, size) = (install.sha256().to_owned(), install.size());
    let (listener, task_asker, task_id) = (seams.asker.clone(), asker.clone(), id.clone());
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(
                admission,
                &task_asker,
                &task_id,
                Act::InstallPrompt(install),
            )
            .await;
        asked?.answer().await
    });
    let asked = tokio::time::timeout(seams.asker.silence(), task).await;
    let (status, landed, outcome) = match written(
        asked,
        |outcome| {
            format!(
                "Installed: sha256 {}, {size} bytes, save point {}.",
                short(&sha256),
                member(outcome, "save_point")
            )
        },
        refusal_said,
        SEED_NOT_CONFIRMED,
    ) {
        Ok(said) => said,
        Err(answer) => return *answer,
    };
    redrawn(
        &store,
        seams,
        &headers,
        status,
        Writer {
            id,
            asker,
            name,
            agent,
        },
        (!landed).then_some(text),
        outcome,
    )
    .await
}

/// **Restore this save point** (`POST`, Spec 7.5): the form parsed (400),
/// the session, the admission and any grant, a refusal record naming
/// [`RESTORE_ACTION`] for no grant, then the person's `restore_named`; the
/// list read again after.
pub async fn restore(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let name = match parse_restore(&body) {
        Ok(name) => name,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let Admitted {
        id,
        asker,
        name: who,
        admission,
    } = match admitted(&store, seams, &headers, &agent, RESTORE_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    let (listener, task_asker, task_id) = (seams.asker.clone(), asker.clone(), id.clone());
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &task_asker, &task_id, Act::RestoreNamed(name))
            .await;
        asked?.answer().await
    });
    let asked = tokio::time::timeout(seams.asker.silence(), task).await;
    let (status, _, outcome) = match written(
        asked,
        |outcome| {
            format!(
                "Named: the next load restores {}.",
                // admin's `RestoreNamed` carries the published name as
                // `name`, its digest as `save_point`.
                member(outcome, "name")
            )
        },
        |outcome| format!("admin's refusal, in its words: {}", in_its_words(outcome)),
        RESTORE_NOT_CONFIRMED,
    ) {
        Ok(said) => said,
        Err(answer) => return *answer,
    };
    redrawn(
        &store,
        seams,
        &headers,
        status,
        Writer {
            id,
            asker,
            name: who,
            agent,
        },
        None,
        outcome,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(lines: &[&str]) -> BTreeSet<String> {
        lines.iter().map(|l| (*l).to_owned()).collect()
    }

    const LINES: [&str; 4] = ["seed", "read-prompt", "list-save-points", "restore"];

    /// **Each verb says the first condition that fails** (Spec 6.3, 7.5):
    /// the grant, the connection, the service's version, the ceiling, then
    /// the agent's state, an install refused in transition and a restore
    /// not. Every reason holds one line in Build's column.
    ///
    /// Perturbations: test the agent's state before the grant, and an
    /// observer on a running agent reads "not unloaded" for no seed; let an
    /// install ignore the transition, and it is offered in one.
    #[test]
    fn each_verb_says_the_first_condition_that_fails() {
        let all = set(&LINES);
        let ceiling: Vec<String> = LINES.iter().map(|l| (*l).to_owned()).collect();
        let at = |granted: &BTreeSet<String>, takes, ceiling: &[String], state, moving| {
            offers(granted, takes, ceiling, state, moving)
        };
        assert_eq!(
            at(&all, Some(true), &ceiling, Some("unloaded"), false),
            Offers {
                install: None,
                read: None,
                list: None,
                restore: None
            }
        );
        let observer = at(
            &set(&["read-prompt", "list-save-points"]),
            Some(true),
            &ceiling,
            Some("running"),
            false,
        );
        assert_eq!(observer.install, Some(why::SEED_NOT_GRANTED));
        assert_eq!(observer.restore, Some(why::RESTORE_NOT_GRANTED));
        assert_eq!((observer.read, observer.list), (None, None));
        let unconnected = at(&all, None, &ceiling, Some("unloaded"), false);
        assert_eq!(unconnected.install, Some(why::NOT_CONNECTED));
        assert_eq!(unconnected.list, Some(why::NOT_CONNECTED));
        let older = at(&all, Some(false), &ceiling, Some("unloaded"), false);
        assert_eq!(older.read, Some(why::BEFORE_FOUR));
        assert_eq!(older.restore, Some(why::BEFORE_FOUR));
        let narrow = at(&all, Some(true), &[], Some("unloaded"), false);
        assert_eq!(narrow.install, Some(why::SEED_NOT_CEILING));
        assert_eq!(narrow.read, Some(why::READ_NOT_CEILING));
        assert_eq!(narrow.list, Some(why::LIST_NOT_CEILING));
        assert_eq!(narrow.restore, Some(why::RESTORE_NOT_CEILING));
        let running = at(&all, Some(true), &ceiling, Some("idle"), false);
        assert_eq!(running.install, Some(why::NOT_UNLOADED));
        assert_eq!(running.restore, Some(why::NOT_UNLOADED));
        assert_eq!((running.read, running.list), (None, None));
        let moving = at(&all, Some(true), &ceiling, Some("unloaded"), true);
        assert_eq!(moving.install, Some(why::IN_TRANSITION));
        assert_eq!(moving.restore, None);
        let unread = at(&all, Some(true), &ceiling, None, false);
        assert_eq!(unread.install, Some(why::NOT_READ));
        for reason in why::ALL {
            assert!(
                reason.chars().count() <= crate::surfaces::loop_grid::WHY_MOST,
                "{reason}"
            );
        }
    }

    /// **A refused prompt is said in the Planner's sentences**, and admin's
    /// `prompt_refused` naming `frame` in its own; any other refusal in
    /// admin's words.
    #[test]
    fn a_refused_prompt_is_said_in_the_rulings_sentences() {
        assert_eq!(unfit_said(&PromptUnfit::Empty), EMPTY);
        assert_eq!(unfit_said(&PromptUnfit::ControlCharacter), HOLDS_CONTROL);
        assert_eq!(
            unfit_said(&PromptUnfit::PastBound { carried: 40_000 }),
            PAST_BOUND
        );
        let outcome = |answer| VerbOutcome {
            verb: "seed".into(),
            agent: "karl".into(),
            exit_code: Some(1),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
        };
        assert_eq!(
            refusal_said(&outcome(
                serde_json::json!({"kind": "prompt_refused", "cause": "frame"})
            )),
            TOO_LARGE_TO_CARRY
        );
        assert_eq!(
            refusal_said(&outcome(
                serde_json::json!({"kind": "prompt_refused", "cause": "encoding"})
            )),
            "admin's refusal, in its words: prompt_refused (cause encoding)"
        );
    }

    /// **The two forms carry one field once**, the prompt's line breaks
    /// kept as sent, a save point of its shape alone.
    #[test]
    fn the_two_forms_carry_one_field_once() {
        assert_eq!(
            parse_prompt(b"prompt=be+careful%0D%0Aand+brief").as_deref(),
            Ok("be careful\r\nand brief")
        );
        assert_eq!(parse_prompt(b"prompt=").as_deref(), Ok(""));
        for body in [&b""[..], b"text=x", b"prompt=a&prompt=b", b"prompt=a&x=y"] {
            assert_eq!(parse_prompt(body), Err(NOT_THE_PROMPT_FORM));
        }
        assert_eq!(
            parse_restore(b"save_point=0003-20261204T231500Z.save-point")
                .unwrap()
                .as_str(),
            "0003-20261204T231500Z.save-point"
        );
        for body in [
            &b""[..],
            b"save_point=",
            b"save_point=a%01b",
            b"save_point=a&save_point=b",
            b"name=a",
        ] {
            assert_eq!(parse_restore(body), Err(NOT_THE_RESTORE_FORM));
        }
    }
}
