//! conforms: web-the-loop-page-seeds-reads-and-restores-by-name
//! conforms: web-the-system-prompt-is-saved-in-weaver-web
//!
//! **The system prompt box and restore by name** (Spec 6.4, 7.5; the prompt
//! box, child 3), the first pane of the Prepare state page, moved there from
//! the old Loop page's Build column with its routes (the operator's ruling of
//! 2026-12-10). The page loads the box from `GET /agents/{agent}/prepare/prompt`
//! through htmx, the fragment alone where the request is htmx's, and a plain
//! link to the same address draws it on a page of its own. **Each write
//! answers in the box** where htmx posted it ([`in_place`]; the operator's
//! walk of 2026-12-10), and a plain post on the box's own page.
//!
//! - **The box takes text on every agent** (the operator's word of
//!   2026-12-08): it holds the latest version saved in Weaver Web
//!   (`store::system_prompt`), or, with none, the shipped default
//!   (`src/surfaces/system-prompt-default.txt`) marked as not saved. **Save**
//!   (`POST /agents/{agent}/prepare/prompt/save`, the fields `prompt` and
//!   `base`, each once, `base` the version the text was edited from)
//!   checks the text by the seed's rule (`admin_service::check_prompt`)
//!   before anything is recorded, then, for a person whose grant carries
//!   `seed`, writes the next version, audited, whatever the agent's admin
//!   service speaks; a refusal keeps the typed text in the box with the
//!   base it was edited from, which only a fresh read of the box advances.
//! - **The box reads back** through the person's `read-prompt`, saying one
//!   of the four answers: the prompt kept; none; a prompt held whose text is
//!   not kept; a save point that does not say. Under it, which saved
//!   version the agent holds, by its digest, and whether the latest saved
//!   version differs; where the agent cannot be read back, what was last
//!   installed from here, by the seed records (migration `0051`).
//! - **Install prompt** (`POST /agents/{agent}/prepare/prompt`, the form's
//!   one field `version`, the latest saved version the page showed) asks
//!   the person's `install_prompt` with that version's text, offered only
//!   where a version is saved and admin speaks version 4.
//! - **The save points** are listed through the person's
//!   `list-save-points`, in ordinal order, newest last, the last marked as
//!   what the next load restores; a loadable row has a radio, and one that
//!   is not shows its reason in its place.
//! - **Restore this save point** (`POST /agents/{agent}/prepare/restore`, the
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
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::system_prompt::{SaveOutcome, Saved, shipped_default};
use crate::store::{AgentId, Store};
use crate::surfaces::ask::{Admitted, admitted, in_its_words, written};
use crate::surfaces::reading::{Seams, fault, live_ceiling, not_found, readable, session_of};

/// The box's address: its read (`GET`) and Install prompt (`POST`).
pub const PROMPT_PATH: &str = "/agents/{agent}/prepare/prompt";
/// Save's address.
pub const SAVE_PATH: &str = "/agents/{agent}/prepare/prompt/save";
/// Restore this save point's address.
pub const RESTORE_PATH: &str = "/agents/{agent}/prepare/restore";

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
fn cut_said(older: u64) -> String {
    match older {
        1 => "1 older save point is left out.".to_owned(),
        n => format!("{n} older save points are left out."),
    }
}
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

/// Save's form refused.
pub const NOT_THE_PROMPT_FORM: &str = "The form is not the prompt box's: it carries one prompt and the version it was edited from, each once.";
/// Install prompt's form refused.
pub const NOT_THE_INSTALL_FORM: &str =
    "The form is not Install prompt's: it names one saved version, once.";

/// **What Install prompt takes away**, said beside its button (Spec 6.4).
pub const PROMPT_REPLACES: &str = "Install prompt replaces all of the agent's state with the prompt alone: every entry that the agent holds goes.";
/// **The mark of the shipped default** (the operator's word of
/// 2026-12-08): the box holds it where no version is saved.
pub const SHIPPED_MARK: &str = "The shipped default, not saved yet.";
/// The box holds text a save refused, as typed.
pub const TYPED_NOT_SAVED: &str = "The text above is as typed, not saved.";
/// A save whose page read an older newest version.
pub const SAVE_STALE: &str = "A newer version was saved since you read the box. Nothing was saved: copy your text, then read the box again to edit the latest.";
/// **The box not read again within its bound after a write** (#394,
/// round 2), said after the write's outcome.
pub const UNREAD: &str = "The box could not be read again in time; read it again.";
/// After a write's outcome where a store read of the box failed.
pub const NOT_READ_AGAIN: &str = "The box could not be read again; read it again.";
/// Above a refused save's text where the box was not read again.
pub const TYPED_BELOW: &str = "Your text, as typed, not saved:";
/// A save of the newest version's text again.
pub const SAVE_UNCHANGED: &str = "The text is the latest saved version's. Nothing was saved.";
/// A save whose session or grant ended before it was written.
pub const SAVE_GONE: &str = "Your session or your grant carrying seed ended before the save.";
/// An install with no saved version.
pub const NONE_SAVED: &str = "No version is saved yet: save the text, then install it.";
/// An install whose page showed an older version than the latest.
pub const INSTALL_STALE: &str =
    "A newer version was saved since you read the box; read it again. Nothing was installed.";
/// The agent holds no prompt.
pub const ON_AGENT_NONE: &str = "On the agent: no prompt.";
/// Nothing was installed from here, and the agent is not read back.
pub const NEVER_FROM_HERE: &str = "Never installed from here; the agent is not read back.";
/// The latest saved version is what the agent holds.
pub const LATEST_INSTALLED: &str = "The latest saved version is installed.";
/// The restore form's refusal.
pub const NOT_THE_RESTORE_FORM: &str =
    "The form is not Restore's: it names one save point, once, of a save point's shape.";

/// The longest a reason in Build may be, so it holds one line in the left
/// column at its floor.
pub const WHY_MOST: usize = 36;

/// **Each verb's reasons, the first condition that fails**, each at most
/// [`WHY_MOST`] characters (Spec 6.4).
pub mod why {
    pub const SEED_NOT_GRANTED: &str = "Your grants lack seed.";
    pub const READ_NOT_GRANTED: &str = "Your grants lack read-prompt.";
    pub const LIST_NOT_GRANTED: &str = "Your grants lack list-save-points.";
    pub const RESTORE_NOT_GRANTED: &str = "Your grants lack restore.";
    pub const NOT_CONNECTED: &str = "admin-con is not connected.";
    pub const BEFORE_FOUR: &str = "The appliance's admin is older.";
    pub const SEED_NOT_CEILING: &str = "The ceiling lacks seed.";
    /// At version 8 the install runs on `install-state` (Spec 7.9).
    pub const INSTALL_STATE_NOT_CEILING: &str = "The ceiling lacks install-state.";
    pub const READ_NOT_CEILING: &str = "The ceiling lacks read-prompt.";
    pub const LIST_NOT_CEILING: &str = "The ceiling lacks list-save-points.";
    pub const RESTORE_NOT_CEILING: &str = "The ceiling lacks restore.";
    pub const NOT_READ: &str = "The load state is not read.";
    pub const NOT_UNLOADED: &str = "The agent is not unloaded.";
    pub const IN_TRANSITION: &str = "The agent is in transition.";
    pub const NONE_LOADABLE: &str = "No save point can be restored.";
    pub const NOT_SAVED: &str = "No version is saved yet.";
    /// **A schema is laid** (Spec 6.4, 7.9): a prompt sent alone replaces
    /// all of state, so the routes and every row would go. Install state
    /// sends the saved prompt with them.
    pub const LAID: &str = "A schema is laid: use Install state.";
    /// Every reason, for the test of their length.
    pub const ALL: [&str; 17] = [
        SEED_NOT_GRANTED,
        READ_NOT_GRANTED,
        LIST_NOT_GRANTED,
        RESTORE_NOT_GRANTED,
        NOT_CONNECTED,
        BEFORE_FOUR,
        SEED_NOT_CEILING,
        INSTALL_STATE_NOT_CEILING,
        READ_NOT_CEILING,
        LIST_NOT_CEILING,
        RESTORE_NOT_CEILING,
        NOT_READ,
        NOT_UNLOADED,
        IN_TRANSITION,
        NONE_LOADABLE,
        NOT_SAVED,
        LAID,
    ];
}

/// **What the box offers, or why not** (Spec 6.4, 7.5): each verb's first
/// failing condition, `None` where it is offered. Presentation alone: each
/// ask checks everything again, and the agent judges last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offers {
    /// Save, a write of this server's store alone: the grant carrying
    /// `seed`, whatever admin-con and its ceiling say.
    pub save: Option<&'static str>,
    pub install: Option<&'static str>,
    pub read: Option<&'static str>,
    pub list: Option<&'static str>,
    pub restore: Option<&'static str>,
}

/// The facts the offers are read from: the person's grants on the agent,
/// whether admin-con is connected and stated `prompt` (`None` where it is
/// not connected), its ceiling, the register row's load state and
/// transition, and whether admin-con stated `move` (`at_eight`), where the
/// install runs on `install-state` and the ceiling is read for that line
/// (Spec 7.9); the grant stays `seed`, the server's line for the prompt.
pub fn offers(
    granted: &BTreeSet<String>,
    takes: Option<bool>,
    ceiling: &[String],
    load_state: Option<&str>,
    in_transition: bool,
    at_eight: bool,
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
        save: (!granted.contains(crate::store::system_prompt::SAVE_LINE))
            .then_some(why::SEED_NOT_GRANTED),
        install: if at_eight {
            // The grant is `seed`'s, the ceiling's line `install-state`'s.
            carried("seed", why::SEED_NOT_GRANTED, why::SEED_NOT_CEILING)
                .filter(|why| *why != why::SEED_NOT_CEILING)
                .or_else(|| {
                    (!ceiling.iter().any(|c| c == "install-state"))
                        .then_some(why::INSTALL_STATE_NOT_CEILING)
                })
        } else {
            carried("seed", why::SEED_NOT_GRANTED, why::SEED_NOT_CEILING)
        }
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
/// a browser encodes them, and the bytes then UTF-8 or nothing. A `%` not
/// before two hex digits is nothing too, since a browser sends a `%` as
/// `%25`. A lossy decoder would turn bytes that are not UTF-8 into U+FFFD
/// and install what was never typed; a U+FFFD sent as its own three bytes
/// is taken.
pub(crate) fn strict(raw: &[u8]) -> Option<String> {
    let hex = |b: u8| char::from(b).to_digit(16);
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        match raw[at] {
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            b'%' => {
                let high = hex(*raw.get(at + 1)?)?;
                let low = hex(*raw.get(at + 2)?)?;
                out.push((high * 16 + low) as u8);
                at += 3;
            }
            b => {
                out.push(b);
                at += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// **Save's form**: `prompt` and `base`, each once and nothing else, the
/// version the text was edited from a whole number from 0, the prompt kept
/// as sent.
pub fn parse_save(body: &[u8]) -> Result<(String, i64), &'static str> {
    let (mut prompt, mut base) = (None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &b""[..]),
        };
        let slot = match strict(key).as_deref() {
            Some("prompt") => &mut prompt,
            Some("base") => &mut base,
            _ => return Err(NOT_THE_PROMPT_FORM),
        };
        if slot.is_some() {
            return Err(NOT_THE_PROMPT_FORM);
        }
        *slot = Some(strict(value).ok_or(NOT_THE_PROMPT_FORM)?);
    }
    match (prompt, base.as_deref().and_then(version_of)) {
        (Some(prompt), Some(base)) => Ok((prompt, base)),
        _ => Err(NOT_THE_PROMPT_FORM),
    }
}

/// **Install prompt's form**: one field, `version`, once, a saved
/// version's number from 1.
pub fn parse_install(body: &[u8]) -> Result<i64, &'static str> {
    one_field(body, "version")
        .as_deref()
        .and_then(version_of)
        .filter(|v| *v >= 1)
        .ok_or(NOT_THE_INSTALL_FORM)
}

/// A version as a form carries it: ASCII digits alone, at most 18.
pub(crate) fn version_of(raw: &str) -> Option<i64> {
    (!raw.is_empty() && raw.len() <= 18 && raw.bytes().all(|b| b.is_ascii_digit()))
        .then(|| raw.parse().ok())
        .flatten()
}

/// **What the agent holds, by the version saved here**: read back from the
/// agent, a digest and the newest saved version holding it, or none held;
/// or, where it cannot be read back, the last install from here that
/// landed, by the seed records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OnAgent {
    Read(Option<(String, Option<i64>)>),
    FromHere(Option<(String, Option<i64>)>),
}

/// **Which saved version the agent holds, and whether the latest saved
/// version differs** (Spec 6.4, 7.5), in one line under the box.
pub fn installed_said(latest: Option<&Saved>, on: &OnAgent) -> String {
    let held = |sha: &str, version: &Option<i64>| match version {
        Some(v) => format!("saved version {v}"),
        None => format!("a prompt no saved version holds (sha256 {})", short(sha)),
    };
    let (lead, holding): (String, Option<Option<&str>>) = match on {
        OnAgent::Read(None) => (ON_AGENT_NONE.to_owned(), Some(None)),
        OnAgent::Read(Some((sha, version))) => (
            format!("On the agent: {}.", held(sha, version)),
            Some(Some(sha.as_str())),
        ),
        OnAgent::FromHere(None) => (NEVER_FROM_HERE.to_owned(), Some(None)),
        OnAgent::FromHere(Some((sha, version))) => (
            format!(
                "Last installed from here: {}; the agent is not read back.",
                held(sha, version)
            ),
            Some(Some(sha.as_str())),
        ),
    };
    let differs = match (latest, holding) {
        (Some(latest), Some(Some(sha))) if sha == latest.sha256 => LATEST_INSTALLED.to_owned(),
        (Some(latest), _) => format!(
            "The latest saved version, {}, differs from it.",
            latest.version
        ),
        (None, _) => return lead,
    };
    format!("{lead} {differs}")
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

/// **The box and the list as drawn** (Spec 6.4, 7.5).
pub struct BoxView {
    pub agent_id: String,
    /// The box's text: the latest saved version's, the shipped default
    /// where none is saved, or the text a refused save keeps.
    pub text: String,
    /// What the box holds, said: the version saved, the shipped default's
    /// mark, or the typed text not saved.
    pub saved_said: String,
    /// **Save's base**, the version the box's text was edited from, 0
    /// where none: the latest saved version on a fresh read, and the base a
    /// refused save was sent with where the box keeps its typed text, so a
    /// second Save of a stale edit is refused again (#394, round 1). Only a
    /// fresh read of the box, which shows the latest text, advances it.
    pub base: i64,
    /// **Install prompt's version**, the latest saved version the line
    /// under the box names, 0 where none is saved.
    pub version: i64,
    pub save_offered: bool,
    pub save_why: &'static str,
    /// What the read found, said, or why it was not read.
    pub read_said: String,
    /// Which saved version the agent holds and whether the latest differs.
    pub installed_said: String,
    pub install_offered: bool,
    pub install_why: &'static str,
    /// What an install takes away.
    pub replaces: &'static str,
    pub beside: &'static str,
    /// An install's or a restore's outcome, where one was asked.
    pub outcome: Option<String>,
    pub rows: Vec<Row>,
    /// The line of a list whose older lines were left out.
    pub cut: Option<String>,
    /// What the list says in place of rows, or above them: none kept, not
    /// asked and why, or the read's refusal.
    pub list_said: Option<String>,
    pub restore_offered: bool,
    pub restore_why: &'static str,
    /// The last row's mark, in its constant's words.
    pub next_said: &'static str,
    /// **Read the grants again**, rendered, where one of the box's reasons
    /// names the ceiling (Spec 7.2).
    pub grants_again: Option<String>,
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
            #[cfg(test)]
            if let Some(held) = LIST_HELD_FOR_TEST.with(|h| h.take()) {
                let _ = held.await;
            }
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

/// **Text a refused save keeps in the box**, with the base it was sent
/// with.
pub(crate) struct Typed {
    pub text: String,
    pub base: i64,
}

/// **The digest the agent's read names**: `Some(Some)` a prompt held,
/// `Some(None)` none held, `None` where the read does not say.
fn read_digest(prompt: &Read<PromptBack>) -> Option<Option<&str>> {
    match prompt {
        Read::Got(PromptBack::Kept { sha256, .. } | PromptBack::Unkept { sha256, .. }) => {
            Some(Some(sha256.as_str()))
        }
        Read::Got(PromptBack::None) => Some(None),
        _ => None,
    }
}

/// **What the store holds of the box**: the latest saved version, its
/// saver's name, and what the agent holds by the versions saved here.
pub(crate) struct Saves {
    pub latest: Option<Saved>,
    pub saver: Option<String>,
    pub on_agent: OnAgent,
}

/// **The box's facts from the store**, `prompt` the agent's read: the
/// digest it names mapped to the newest saved version holding it, or,
/// where it does not say, the last install from here that landed.
async fn saves_of(store: &Store, id: &AgentId, prompt: &Read<PromptBack>) -> anyhow::Result<Saves> {
    #[cfg(test)]
    if let Some(stall) = SAVES_STALL_FOR_TEST.with(|s| s.get()) {
        tokio::time::sleep(stall).await;
    }
    #[cfg(test)]
    if SAVES_FAIL_FOR_TEST.with(|f| f.get()) {
        anyhow::bail!("a test fault refused the box's saved-version read");
    }
    let latest = store.system_prompt_latest(id).await?;
    saves_at(store, id, prompt, latest).await
}

/// **The box's facts at the latest version read** (#394, round 1): the
/// digest the agent holds, or the last install's, is matched only against
/// versions up to `latest`, so a version saved after that read is never
/// named beside an older latest; such a digest is "a prompt no saved
/// version holds" until the box is read again.
pub(crate) async fn saves_at(
    store: &Store,
    id: &AgentId,
    prompt: &Read<PromptBack>,
    latest: Option<Saved>,
) -> anyhow::Result<Saves> {
    let head = latest.as_ref().map(|s| s.version).unwrap_or(0);
    let saver = match &latest {
        Some(saved) => store.person(&saved.person_id).await?.map(|p| p.name),
        None => None,
    };
    let versioned = async |sha: &str| -> anyhow::Result<(String, Option<i64>)> {
        Ok((
            sha.to_owned(),
            store.system_prompt_version_of(id, sha, head).await?,
        ))
    };
    let on_agent = match read_digest(prompt) {
        Some(Some(sha)) => OnAgent::Read(Some(versioned(sha).await?)),
        Some(None) => OnAgent::Read(None),
        None => match store.system_prompt_last_installed(id).await? {
            Some(sha) => OnAgent::FromHere(Some(versioned(&sha).await?)),
            None => OnAgent::FromHere(None),
        },
    };
    Ok(Saves {
        latest,
        saver,
        on_agent,
    })
}

/// **The box and the list drawn from the two reads**, `typed` the text a
/// refused save keeps in the box with its base.
fn drawn(
    agent: &str,
    offers: &Offers,
    prompt: Read<PromptBack>,
    list: Read<SavePointsBack>,
    saves: Saves,
    typed: Option<Typed>,
    outcome: Option<String>,
) -> BoxView {
    let before_four = offers.read == Some(why::BEFORE_FOUR);
    let read_said = match prompt {
        Read::Got(PromptBack::Kept {
            sha256, save_point, ..
        }) => format!("{KEPT} sha256 {}, save point {save_point}.", short(&sha256)),
        Read::Got(PromptBack::None) => NONE_INSTALLED.to_owned(),
        Read::Got(PromptBack::Unkept { sha256, save_point }) => format!(
            "A prompt is installed whose text is not kept: sha256 {}, save point {save_point}. Installing a new prompt replaces it.",
            short(&sha256)
        ),
        Read::Got(PromptBack::Unknown { save_point }) => {
            format!("The save point {save_point} does not say which prompt it holds.")
        }
        Read::Got(PromptBack::Refused(outcome)) => format!(
            "Not read: admin's refusal, in its words: {}",
            in_its_words(&outcome)
        ),
        Read::Refused(refused) => format!("Not read: {refused}"),
        Read::Pending => READ_PENDING.to_owned(),
        Read::NotOffered(_) if before_four => BEFORE_FOUR.to_owned(),
        Read::NotOffered(why) => format!("Not read: {why}"),
    };
    let Saves {
        latest,
        saver,
        on_agent,
    } = saves;
    let installed_said = installed_said(latest.as_ref(), &on_agent);
    let saved_said = match (&typed, &latest) {
        (Some(_), _) => TYPED_NOT_SAVED.to_owned(),
        (None, Some(saved)) => format!(
            "Saved version {}, sha256 {}, {} bytes, by {} at {}.",
            saved.version,
            short(&saved.sha256),
            saved.bytes,
            saver.as_deref().unwrap_or(&saved.person_id),
            saved.saved_at.format("%Y-%m-%dT%H:%M:%SZ")
        ),
        (None, None) => SHIPPED_MARK.to_owned(),
    };
    let version = latest.as_ref().map(|s| s.version).unwrap_or(0);
    let base = typed.as_ref().map(|t| t.base).unwrap_or(version);
    let install_why = offers
        .install
        .or_else(|| latest.is_none().then_some(why::NOT_SAVED));
    let text = match (typed, latest) {
        (Some(typed), _) => typed.text,
        (None, Some(saved)) => saved.text,
        (None, None) => shipped_default().to_owned(),
    };
    let (rows, cut, list_said) = match list {
        Read::Got(SavePointsBack::Listed(SavePoints { lines, cut, .. })) => {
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
            (rows, cut.map(cut_said), said)
        }
        Read::Got(SavePointsBack::Refused(outcome)) => (
            Vec::new(),
            None,
            Some(format!(
                "Not listed: admin's refusal, in its words: {}",
                in_its_words(&outcome)
            )),
        ),
        Read::Refused(refused) => (Vec::new(), None, Some(format!("Not listed: {refused}"))),
        Read::Pending => (Vec::new(), None, Some(READ_PENDING.to_owned())),
        Read::NotOffered(_) if offers.list == Some(why::BEFORE_FOUR) => {
            (Vec::new(), None, Some(BEFORE_FOUR_SAVE_POINTS.to_owned()))
        }
        Read::NotOffered(why) => (Vec::new(), None, Some(format!("Not listed: {why}"))),
    };
    let restore_why = offers
        .restore
        .or_else(|| (!rows.iter().any(|r| r.not_loadable.is_none())).then_some(why::NONE_LOADABLE));
    let grants_again = crate::surfaces::grants_again::form_beside(
        agent,
        &crate::surfaces::prepare::database_href(agent),
        &[offers.install, offers.read, offers.list, offers.restore],
    );
    BoxView {
        grants_again,
        agent_id: agent.to_owned(),
        text,
        saved_said,
        base,
        version,
        save_offered: offers.save.is_none(),
        save_why: offers.save.unwrap_or(""),
        read_said,
        installed_said,
        install_offered: install_why.is_none(),
        install_why: install_why.unwrap_or(""),
        replaces: PROMPT_REPLACES,
        beside: BESIDE_THE_BOX,
        outcome,
        rows,
        cut,
        list_said,
        restore_offered: restore_why.is_none(),
        restore_why: restore_why.unwrap_or(""),
        next_said: NEXT_LOAD,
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
    let mut offers = offers(
        &granted,
        listener.takes_prompts(id),
        &live_ceiling(&row),
        row.load_state.as_deref(),
        row.in_transition_at.is_some(),
        listener.takes_moves(id) == Some(true),
    );
    // **Never over a laid schema** (Spec 6.4): the prompt alone would
    // replace all of state, the routes and the tables' rows with it.
    if offers.install.is_none() && store.schema_laid(id).await?.is_some() {
        offers.install = Some(why::LAID);
    }
    Ok(Some(offers))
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
            super::Chrome::for_agent(store, person, &b.agent_id).await,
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

/// The box's HTML at its status, never kept by a cache, marked as the box
/// drawn ([`BoxDrawn`]).
fn finished(status: StatusCode, html: Result<String, askama::Error>) -> Response {
    match html {
        Ok(html) => {
            let mut answer =
                (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response();
            answer.extensions_mut().insert(BoxDrawn);
            answer
        }
        Err(e) => fault(e),
    }
}

/// The mark on an answer that is the box drawn, its fragment or its page,
/// rather than a refusal's words alone.
#[derive(Clone, Copy)]
struct BoxDrawn;

/// A refusal's words, said above the box redrawn in place.
pub const REFUSED_SAID: &str = "Refused";
/// An answer past which the write may have run, said above the box.
pub const NOT_CONFIRMED_SAID: &str = "Not confirmed: read the box again before you write again.";

/// **A write answers in the box** (Spec 6.4; the operator's walk of
/// 2026-12-10, which found Save leading to a page of its own with no way
/// back but through the agent's page): where htmx posted Save, Install
/// prompt or Restore from the box, the answer is the box drawn again in
/// place at 200, its outcome above it, so the page's htmx swaps it
/// whatever the write's status. A refusal answered by its words alone is
/// drawn the same way: the box read again with the words above it and a
/// refused Save's text kept as typed, or, where the box cannot be read,
/// the words and that text alone. An answer from a status past which the
/// write may have run (a fault, a gateway's) says it is not confirmed.
/// A 401 is the page's to draw, and a post without htmx keeps its own
/// status and page.
async fn in_place(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    typed: Option<Typed>,
    answer: Response,
) -> Response {
    if !headers.contains_key("hx-request") || answer.status() == StatusCode::UNAUTHORIZED {
        return answer;
    }
    if answer.extensions().get::<BoxDrawn>().is_some() {
        let mut answer = answer;
        *answer.status_mut() = StatusCode::OK;
        return answer;
    }
    let said = said_in_place(answer, NOT_CONFIRMED_SAID).await;
    let kept = typed.as_ref().map(|t| t.text.clone());
    // **The box read again under the redraw's bound** (CodeRabbit on
    // #411): a slow store read never holds a settled refusal; past the
    // bound, the words and the text as typed alone, as below.
    let redrawn = tokio::time::timeout(
        redraw_bound(seams),
        box_read(
            store,
            seams,
            headers,
            agent,
            StatusCode::OK,
            typed,
            Some(said.clone()),
        ),
    )
    .await;
    if let Ok(redrawn) = redrawn
        && redrawn.status() == StatusCode::OK
        && redrawn.extensions().get::<BoxDrawn>().is_some()
    {
        return redrawn;
    }
    finished(
        StatusCode::OK,
        Unread {
            said,
            kept: TYPED_BELOW,
            typed: kept,
        }
        .render(),
    )
}

/// **An answer of words alone, said above what is drawn in place**: refused,
/// or `not_confirmed` where the write may have run.
pub(super) async fn said_in_place(answer: Response, not_confirmed: &str) -> String {
    let status = answer.status();
    let not_known = crate::fault::not_known(&answer);
    let words = match axum::body::to_bytes(answer.into_body(), 16 << 10).await {
        Ok(words) => String::from_utf8_lossy(&words).into_owned(),
        Err(_) => "the answer could not be read".to_owned(),
    };
    let failed = status.is_server_error() && status != StatusCode::SERVICE_UNAVAILABLE;
    if not_known || failed {
        format!("{not_confirmed} ({} {words})", status.as_u16())
    } else {
        format!("{REFUSED_SAID} ({}): {words}", status.as_u16())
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
/// before the agent's reads and after them, and nothing is recorded but the
/// reads.
async fn box_read(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    typed: Option<Typed>,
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
    let asker = Asker::session(session.session_id, session.person_id.clone());
    let admission = if offers.read.is_none() || offers.list.is_none() {
        seams.asker.admit_ask(&session.person_id)
    } else {
        None
    };
    let (prompt, list) = read_both(&seams.asker, admission, &asker, &id, &offers).await;
    // The agent's reads can take as long as the silence bound, so the reader
    // is asked for again before the saved text is loaded.
    if let Err(answer) = readable(store, &seams.policy, headers, agent).await {
        return answer;
    }
    let saves = match saves_of(store, &id, &prompt).await {
        Ok(saves) => saves,
        Err(e) => return fault(e),
    };
    let b = drawn(agent, &offers, prompt, list, saves, typed, outcome);
    answered(store, headers, status, &session.person_id, session.name, b).await
}

/// The writer of an install or a restore: the agent, the asker and its name.
struct Writer {
    id: AgentId,
    asker: Asker,
    name: String,
    agent: String,
}

/// **The bound on each store part of a redraw after a write** (#394,
/// round 2): the silence bound, the reads' own wait, so the box read again
/// never holds the write's answer past it.
fn redraw_bound(seams: &Seams) -> std::time::Duration {
    #[cfg(test)]
    if let Some(bound) = REDRAW_BOUND_FOR_TEST.with(|b| b.get()) {
        return bound;
    }
    seams.asker.silence()
}

#[cfg(test)]
thread_local! {
    /// The next listing's ask waits until this is let go.
    pub(crate) static LIST_HELD_FOR_TEST: std::cell::Cell<Option<tokio::sync::oneshot::Receiver<()>>> =
        const { std::cell::Cell::new(None) };
    /// A test's shorter bound on a redraw's store parts.
    pub(crate) static REDRAW_BOUND_FOR_TEST: std::cell::Cell<Option<std::time::Duration>> =
        const { std::cell::Cell::new(None) };
    /// A test's stall before the box's saved-version read.
    pub(crate) static SAVES_STALL_FOR_TEST: std::cell::Cell<Option<std::time::Duration>> =
        const { std::cell::Cell::new(None) };
    /// A test's failure of the box's saved-version read.
    pub(crate) static SAVES_FAIL_FOR_TEST: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// The write's outcome where the box was not read again in time, with a
/// refused save's text as typed and nothing else of the box.
#[derive(Template)]
#[template(
    source = "<div><p class=\"note\" role=\"status\">{{ said }}</p>{% if let Some(text) = typed %}<p class=\"note\">{{ kept }}</p><textarea rows=\"6\" readonly aria-label=\"{{ kept }}\">\n{{ text }}</textarea>{% endif %}</div>",
    ext = "html"
)]
struct Unread {
    said: String,
    kept: &'static str,
    typed: Option<String>,
}

/// **A write answered though the box was not read again within its bound**
/// (#394, round 2): its status and outcome, and a refused save's text.
fn unread(status: StatusCode, agent: &str, outcome: String, typed: Option<String>) -> Response {
    tracing::error!("{agent}: the prompt box was not read again within its bound after a write");
    let said = format!("{outcome} {UNREAD}");
    finished(
        status,
        Unread {
            said,
            kept: TYPED_BELOW,
            typed,
        }
        .render(),
    )
}

/// **The write's outcome where the box could not be read again**, a store
/// read having failed: the outcome, the failure's sentence and a refused
/// save's text as typed, drawn as the box's answer at the write's status.
fn not_read_again(status: StatusCode, outcome: String, typed: Option<String>) -> Response {
    finished(
        status,
        Unread {
            said: format!("{outcome} {NOT_READ_AGAIN}"),
            kept: TYPED_BELOW,
            typed,
        }
        .render(),
    )
}

/// Said beside a write's outcome where the writer may no longer read the
/// agent, or is signed out.
pub const NO_LONGER_READ: &str =
    "The box is not shown, since you are signed out or may no longer read this agent.";

/// **After a write, the box and the list read again**, the write's outcome
/// above them and `typed` kept in the box where the write was refused.
/// **Saved text is loaded only for a person who may still read the agent**,
/// by the rule a fresh read of the box uses ([`readable`]); otherwise the
/// outcome is said with no saved text and no editor.
/// Each store part is bounded on its own ([`redraw_bound`]), apart from
/// the reads' wait; past it the write is answered by [`unread`].
async fn redrawn(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    status: StatusCode,
    w: Writer,
    typed: Option<Typed>,
    outcome: String,
) -> Response {
    let Writer {
        id,
        asker,
        name,
        agent,
    } = w;
    let bound = redraw_bound(seams);
    let kept = typed.as_ref().map(|t| t.text.clone());
    let offers =
        match tokio::time::timeout(bound, offers_of(store, &seams.asker, &asker.person_id, &id))
            .await
        {
            Ok(Ok(Some(offers))) => offers,
            Ok(Ok(None)) => return not_found(),
            Err(_) => return unread(status, &agent, outcome, kept),
            // **The write's outcome stands though the box cannot be read
            // again**: it is said with the failure, and nothing of the box,
            // drawn as the box's answer so an htmx post shows it as it is,
            // never as a refusal (CodeRabbit on #411).
            Ok(Err(e)) => {
                tracing::error!(
                    "{agent}: the prompt box could not be read again after a write: {e:#}"
                );
                return not_read_again(status, outcome, kept);
            }
        };
    let admission = seams.asker.admit_ask(&asker.person_id);
    let (prompt, list) = read_both(&seams.asker, admission, &asker, &id, &offers).await;
    let said = outcome.clone();
    let rest = async {
        // Asked after the agent's reads, so it is as close to the load of
        // the saved text as it can stand.
        if let Err(refused) = readable(store, &seams.policy, headers, &agent).await {
            if refused.status().is_server_error() {
                return not_read_again(status, outcome, kept.clone());
            }
            return finished(
                status,
                Unread {
                    said: format!("{outcome} {NO_LONGER_READ}"),
                    kept: TYPED_BELOW,
                    typed: kept.clone(),
                }
                .render(),
            );
        }
        let saves = match saves_of(store, &id, &prompt).await {
            Ok(saves) => saves,
            Err(e) => {
                tracing::error!(
                    "{agent}: the prompt box's saves could not be read after a write: {e:#}"
                );
                return not_read_again(status, outcome, kept.clone());
            }
        };
        let b = drawn(&agent, &offers, prompt, list, saves, typed, Some(outcome));
        answered(store, headers, status, &asker.person_id, name, b).await
    };
    match tokio::time::timeout(bound, rest).await {
        Ok(answer) => answer,
        Err(_) => unread(status, &agent, said, kept),
    }
}

/// A write of the box's past the server's wait.
pub const WRITE_PENDING: &str =
    "The ask runs on past the server's wait; read the box again for its outcome.";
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
/// session, the admission and any grant (`ask::admitted`, a
/// refusal record naming [`SEED_ACTION`] for no grant), then the grant of
/// `seed` (403, one refusal record naming it, before any saved version is
/// read), then the saved version the form names resolved, no record where none is saved (422)
/// or a newer one was saved since the page was read (409), then the
/// person's `install_prompt` with that version's text. Its text enters no
/// record, log line or error.
pub async fn install(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    let typed = None;
    let answer = install_asked(store.clone(), seams, headers.clone(), agent.clone(), body).await;
    in_place(&store, seams, &headers, &agent, typed, answer).await
}

/// [`install`] as asked, before its answer is drawn in place.
async fn install_asked(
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
    let read = match parse_install(&body) {
        Ok(read) => read,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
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
    // **The grant of `seed` before any store fact** (#489): a person
    // holding some role on the agent but not the line learns nothing of
    // what the store holds; 403, one refusal record naming it.
    match super::ask::carried(
        &store,
        &asker,
        &id,
        "seed",
        SEED_ACTION,
        why::SEED_NOT_GRANTED,
    )
    .await
    {
        Ok(None) => {}
        Ok(Some(why)) => return (StatusCode::FORBIDDEN, why).into_response(),
        Err(answer) => return answer,
    }
    // **A laid schema refuses it before any record** (Spec 6.4): the
    // prompt alone would replace all of state, its rows among it.
    match store.schema_laid(&id).await {
        Ok(None) => {}
        Ok(Some(_)) => return (StatusCode::CONFLICT, why::LAID).into_response(),
        Err(e) => return fault(e),
    }
    // **The latest saved version, resolved before any record** (Spec 6.4):
    // Install prompt sends what was saved, and only the version the page
    // showed.
    let latest = match store.system_prompt_latest(&id).await {
        Ok(Some(latest)) => latest,
        Ok(None) => return (StatusCode::UNPROCESSABLE_ENTITY, NONE_SAVED).into_response(),
        Err(e) => return fault(e),
    };
    if latest.version != read {
        return (StatusCode::CONFLICT, INSTALL_STALE).into_response();
    }
    let install = match PromptInstall::new(&latest.text) {
        Ok(install) => install,
        Err(unfit) => {
            return (StatusCode::UNPROCESSABLE_ENTITY, unfit_said(&unfit)).into_response();
        }
    };
    let (sha256, size, version) = (install.sha256().to_owned(), install.size(), latest.version);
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
    let (status, _, outcome) = match written(
        asked,
        |outcome| {
            format!(
                "Installed: version {version}, sha256 {}, {size} bytes, save point {}.",
                short(&sha256),
                member(outcome, "save_point")
            )
        },
        refusal_said,
        SEED_NOT_CONFIRMED,
        WRITE_PENDING,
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
        None,
        outcome,
    )
    .await
}

/// **Save** (`POST`, Spec 6.4; the operator's word of 2026-12-08), a write
/// of this server's store alone, offered on every agent whatever its admin
/// service speaks, in a write's order (Spec 2.13): the form parsed (400);
/// the text checked by the seed's rule before any record, drawn back in the
/// box (400) where it fails; the session; the grant, none answered as an
/// unknown agent (404) and one not carrying `seed` refused (403), each one
/// refusal record; the agent resolved; then the first record, the save and
/// its outcome in a task the request cannot cut. The box is read again
/// after, the save's outcome above it, a refused save keeping the typed
/// text. The text enters the saved row alone.
pub async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    let typed = parse_save(&body)
        .ok()
        .map(|(text, base)| Typed { text, base });
    let answer = save_asked(store.clone(), seams, headers.clone(), agent.clone(), body).await;
    in_place(&store, seams, &headers, &agent, typed, answer).await
}

/// [`save`] as asked, before its answer is drawn in place.
async fn save_asked(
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
    let (text, read) = match parse_save(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    // **The text is checked before any record**, by the rule an install
    // checks, so every saved version is one Install prompt can send.
    if let Err(unfit) = crate::link::admin_service::check_prompt(&text) {
        return box_read(
            &store,
            seams,
            &headers,
            &agent,
            StatusCode::BAD_REQUEST,
            Some(Typed { text, base: read }),
            Some(unfit_said(&unfit).to_owned()),
        )
        .await;
    }
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let draft_id = match store.mint_key("sp").await {
        Ok(draft_id) => draft_id,
        Err(e) => return fault(e),
    };
    // **The grant, before the agent is resolved**: none answers as an
    // unknown agent, one not carrying `seed` is refused, each with one
    // refusal record naming the row's identity.
    let verbs = match store.verbs_on(&session.person_id, &id).await {
        Ok(verbs) => verbs,
        Err(e) => return fault(e),
    };
    let refused = if verbs.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !verbs.contains(crate::store::system_prompt::SAVE_LINE) {
        Some((StatusCode::FORBIDDEN, why::SEED_NOT_GRANTED))
    } else {
        None
    };
    if let Some((status, why)) = refused {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        return match store
            .audit_refusal(
                principal,
                Target::SystemPrompt(&draft_id),
                crate::store::system_prompt::ACTION,
                why,
            )
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    // **The save's result returns from the bounded step** (#394, round 1):
    // the first record, the write, its COMMIT and its outcome run inside
    // it, so a committed write answers as made; the box is read again after
    // it returns, outside the write's bound, under the reads' own deadline,
    // so a slow read never turns a refusal into a write not made.
    let writer = Writer {
        id: id.clone(),
        asker: Asker::session(session.session_id, session.person_id.clone()),
        name: session.name.clone(),
        agent,
    };
    let step_store = store.clone();
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = match store
            .system_prompt_save_first(&session.person_id, &draft_id)
            .await
        {
            Ok(first) => first,
            Err(e) => return Err(fault(e.context("the first record could not be written"))),
        };
        let saved = store
            .save_system_prompt(
                session.session_id,
                &session.person_id,
                &id,
                &draft_id,
                &text,
                read,
                &first,
            )
            .await;
        let unknown = crate::store::commit::outcome_unknown(&saved);
        match saved {
            Ok(SaveOutcome::Done(version)) => Ok((
                StatusCode::OK,
                None,
                format!(
                    "Saved: version {version}, sha256 {}, {} bytes.",
                    short(&crate::link::admin_service::sha256_hex(text.as_bytes())),
                    text.len()
                ),
            )),
            Ok(SaveOutcome::AuthorityGone) => {
                let _ = store.audit_outcome(&first, false).await;
                Err((StatusCode::FORBIDDEN, SAVE_GONE).into_response())
            }
            // **A refused save keeps the base it was sent with** (#394,
            // round 1), so a second Save of the same stale edit is refused
            // again.
            Ok(SaveOutcome::Stale) => {
                let _ = store.audit_outcome(&first, false).await;
                Ok((
                    StatusCode::CONFLICT,
                    Some(Typed { text, base: read }),
                    SAVE_STALE.to_owned(),
                ))
            }
            Ok(SaveOutcome::Unchanged) => {
                let _ = store.audit_outcome(&first, false).await;
                Ok((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Some(Typed { text, base: read }),
                    SAVE_UNCHANGED.to_owned(),
                ))
            }
            Err(e) => {
                if !unknown {
                    let _ = store.audit_outcome(&first, false).await;
                }
                Err(fault(e))
            }
        }
    })
    .await;
    let (status, typed, outcome) = match stepped {
        Ok(said) => said,
        Err(answer) => return answer,
    };
    redrawn(&store, seams, &headers, status, writer, typed, outcome).await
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
    let typed = None;
    let answer = restore_asked(store.clone(), seams, headers.clone(), agent.clone(), body).await;
    in_place(&store, seams, &headers, &agent, typed, answer).await
}

/// [`restore`] as asked, before its answer is drawn in place.
async fn restore_asked(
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
        WRITE_PENDING,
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

    /// **Each verb says the first condition that fails** (Spec 6.4, 7.5):
    /// the grant, the connection, the service's version, the ceiling, then
    /// the agent's state, an install refused in transition and a restore
    /// not. Every reason holds one line in Build's column.
    ///
    /// Perturbations: test the agent's state before the grant, and an
    /// observer on a running agent reads "not unloaded" for no seed; let an
    /// install ignore the transition, and it is offered in one; offer Save
    /// by the connection's version (measured 2026-12-09), and an older
    /// agent's Save reads the version's reason.
    #[test]
    fn each_verb_says_the_first_condition_that_fails() {
        let all = set(&LINES);
        let ceiling: Vec<String> = LINES.iter().map(|l| (*l).to_owned()).collect();
        let at = |granted: &BTreeSet<String>, takes, ceiling: &[String], state, moving| {
            offers(granted, takes, ceiling, state, moving, false)
        };
        assert_eq!(
            at(&all, Some(true), &ceiling, Some("unloaded"), false),
            Offers {
                save: None,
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
        assert_eq!(observer.save, Some(why::SEED_NOT_GRANTED));
        assert_eq!(observer.restore, Some(why::RESTORE_NOT_GRANTED));
        assert_eq!((observer.read, observer.list), (None, None));
        let unconnected = at(&all, None, &ceiling, Some("unloaded"), false);
        assert_eq!(unconnected.save, None);
        assert_eq!(unconnected.install, Some(why::NOT_CONNECTED));
        assert_eq!(unconnected.list, Some(why::NOT_CONNECTED));
        let older = at(&all, Some(false), &ceiling, Some("unloaded"), false);
        assert_eq!(older.save, None, "the box takes text on an older admin");
        assert_eq!(older.read, Some(why::BEFORE_FOUR));
        assert_eq!(older.restore, Some(why::BEFORE_FOUR));
        let narrow = at(&all, Some(true), &[], Some("unloaded"), false);
        assert_eq!(narrow.install, Some(why::SEED_NOT_CEILING));
        assert_eq!(narrow.read, Some(why::READ_NOT_CEILING));
        assert_eq!(narrow.list, Some(why::LIST_NOT_CEILING));
        assert_eq!(narrow.restore, Some(why::RESTORE_NOT_CEILING));
        let running = at(&all, Some(true), &ceiling, Some("idle"), false);
        assert_eq!(running.save, None);
        assert_eq!(running.install, Some(why::NOT_UNLOADED));
        assert_eq!(running.restore, Some(why::NOT_UNLOADED));
        assert_eq!((running.read, running.list), (None, None));
        let moving = at(&all, Some(true), &ceiling, Some("unloaded"), true);
        assert_eq!(moving.install, Some(why::IN_TRANSITION));
        assert_eq!(moving.restore, None);
        let unread = at(&all, Some(true), &ceiling, None, false);
        assert_eq!(unread.install, Some(why::NOT_READ));
        // **At version 8 the install is read on `install-state`'s line**
        // (Spec 7.9): a ceiling carrying `seed` alone refuses it, one
        // carrying `install-state` alone offers it, and the grant stays
        // `seed`'s. Perturbation (measured 2026-12-15): read the ceiling on
        // `seed` at version 8, and the ceiling of `seed` alone offers it.
        let eight = |ceiling: &[&str]| {
            let ceiling: Vec<String> = ceiling.iter().map(|l| (*l).to_owned()).collect();
            offers(&all, Some(true), &ceiling, Some("unloaded"), false, true).install
        };
        assert_eq!(eight(&["seed"]), Some(why::INSTALL_STATE_NOT_CEILING));
        assert_eq!(eight(&["install-state"]), None);
        assert_eq!(
            offers(
                &set(&["install-state"]),
                Some(true),
                &["install-state".to_owned()],
                Some("unloaded"),
                false,
                true
            )
            .install,
            Some(why::SEED_NOT_GRANTED)
        );
        for reason in why::ALL {
            assert!(reason.chars().count() <= super::WHY_MOST, "{reason}");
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
            took: None,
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

    /// **Which saved version the agent holds, and whether the latest
    /// differs, in one line** (Spec 6.4, 7.5): read back from the agent, a
    /// held prompt named by the newest saved version holding its digest, or
    /// as no saved version's, and none held; where it is not read back,
    /// the last install from here, or never; and against the latest saved
    /// version, installed where the digests meet and differing otherwise,
    /// nothing said of it where none is saved.
    ///
    /// Perturbation (measured 2026-12-09): say the latest installed
    /// whatever digest the agent holds, and version 1 held reads as the
    /// latest installed.
    #[test]
    fn the_box_says_which_saved_version_the_agent_holds() {
        let latest = |version, text: &str| Saved {
            version,
            text: text.to_owned(),
            sha256: crate::link::admin_service::sha256_hex(text.as_bytes()),
            bytes: text.len() as i32,
            person_id: "pe-0000000000000000".to_owned(),
            saved_at: chrono::Utc::now(),
        };
        let sha = |text: &str| crate::link::admin_service::sha256_hex(text.as_bytes());
        let two = latest(2, "b");
        assert_eq!(
            installed_said(Some(&two), &OnAgent::Read(Some((sha("b"), Some(2))))),
            format!("On the agent: saved version 2. {LATEST_INSTALLED}")
        );
        assert_eq!(
            installed_said(Some(&two), &OnAgent::Read(Some((sha("a"), Some(1))))),
            "On the agent: saved version 1. The latest saved version, 2, differs from it."
        );
        // **A version saved again with the text the agent holds** is
        // installed: the digests meet, whatever the numbers.
        assert_eq!(
            installed_said(
                Some(&latest(3, "a")),
                &OnAgent::Read(Some((sha("a"), Some(3))))
            ),
            format!("On the agent: saved version 3. {LATEST_INSTALLED}")
        );
        assert_eq!(
            installed_said(Some(&two), &OnAgent::Read(Some((sha("z"), None)))),
            format!(
                "On the agent: a prompt no saved version holds (sha256 {}). The latest saved version, 2, differs from it.",
                &sha("z")[..12]
            )
        );
        assert_eq!(
            installed_said(Some(&two), &OnAgent::Read(None)),
            format!("{ON_AGENT_NONE} The latest saved version, 2, differs from it.")
        );
        assert_eq!(
            installed_said(Some(&two), &OnAgent::FromHere(Some((sha("b"), Some(2))))),
            format!(
                "Last installed from here: saved version 2; the agent is not read back. {LATEST_INSTALLED}"
            )
        );
        assert_eq!(
            installed_said(Some(&two), &OnAgent::FromHere(None)),
            format!("{NEVER_FROM_HERE} The latest saved version, 2, differs from it.")
        );
        assert_eq!(
            installed_said(None, &OnAgent::FromHere(None)),
            NEVER_FROM_HERE
        );
        assert_eq!(installed_said(None, &OnAgent::Read(None)), ON_AGENT_NONE);
    }

    /// **The two forms carry one field once**, the prompt's line breaks
    /// kept as sent, a save point of its shape alone.
    #[test]
    fn the_two_forms_carry_one_field_once() {
        assert_eq!(
            parse_save(b"prompt=be+careful%0D%0Aand+brief&base=2"),
            Ok(("be careful\r\nand brief".to_owned(), 2))
        );
        assert_eq!(parse_save(b"prompt=&base=0"), Ok((String::new(), 0)));
        for body in [
            &b""[..],
            b"text=x",
            b"prompt=a",
            b"prompt=a&prompt=b&base=0",
            b"prompt=a&base=0&x=y",
            b"prompt=a&base=0&base=1",
            b"prompt=a&version=0",
        ] {
            assert_eq!(parse_save(body), Err(NOT_THE_PROMPT_FORM));
        }
        assert_eq!(parse_install(b"version=3"), Ok(3));
        for body in [&b""[..], b"version=0", b"version=a", b"prompt=x"] {
            assert_eq!(parse_install(body), Err(NOT_THE_INSTALL_FORM));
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
