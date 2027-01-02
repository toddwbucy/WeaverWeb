//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//! conforms: web-the-prepare-address-answers-the-agents-loop-address
//!
//! **The agent page with its database open** (Spec 6.3, 6.4), where the
//! Prepare state page stood (the operator's ruling of 2026-12-10: an
//! agent's path is pairing, then Prepare state, then the loop; the design
//! of 2026-12-15: one agent page). `GET /agents/{agent}/loop?database=open`
//! carries three panes for every person holding a grant on the agent, read
//! as every reading page is, no grant answered exactly as an unknown agent,
//! and the old address `GET /agents/{agent}/prepare` answers 303 there:
//!
//! - **The system prompt box**, moved whole from the old Loop page with its
//!   routes under `/agents/{agent}/prepare/...` (`surfaces::prompt_box`),
//!   loaded through htmx from its own address, a plain link drawing it on a
//!   page of its own without script.
//! - **The declared entries**, each in its own box: its key, its sentence,
//!   its shape, its version and who saved it, and its value's head where one
//!   is saved. **Declaring, revising and retiring take the grant line Save
//!   takes, `seed`**, re-checked inside the write's transaction
//!   (`store::state`), so an observer reads and no form is offered. Each
//!   write is a plain form that also posts through htmx into the entries'
//!   box and answers there, in the admin writes' order: the form and its
//!   fields checked before any record (400), the grant with one refusal
//!   record (none 404 as unknown, no `seed` 403), every reference resolved
//!   by the store (unknown 404, no record), then the first record, the write
//!   and its outcome. A refused declaration or revision keeps what was
//!   typed in its form with the version it was read at, which only a fresh
//!   read of the page advances.
//! - **An entry's value** (child 3): each box shows its head indented and
//!   its versions, and for a person whose grant carries `seed` a form
//!   saving a value typed, pasted or read from a file, over the head the
//!   box read. A save over a moved head answers the difference between the
//!   head standing and the value saved (the `similar` crate), the head's
//!   lines marked `-` and the value's `+`, with Confirm, which is the same
//!   save over the head then standing; nothing lands before it.
//! - **Claude Code's held changes** (child 4): a change Claude Code made
//!   over a head it did not read stands in its entry's box, with the turn it
//!   came from, the version it read, and the difference against the head
//!   standing now; Confirm lands it over that head, Discard sets it aside,
//!   each a plain form in the same order, its first record naming the held
//!   change. It never lands by itself.
//! - **Seed** (child 5, `seed`): one button, the person's alone, sending
//!   the system prompt's latest saved version and every live entry's head
//!   through admin-con's `seed_state` (the operator contract's section
//!   8.14, version 6), offered only where every condition holds and each
//!   refusal said, the frame's length beside it, and beside it that a seed
//!   replaces all of the agent's state.

mod seed;
pub(crate) use seed::heads as seed_heads;
pub use seed::{
    ENTRIES_REFUSED, NOT_THE_SEED_FORM, SEED_ACTION, SEED_NOT_CONFIRMED, SEED_PATH, SEED_STALE,
    carried, parse_seed, refusal_said as seed_refusal_said, why as seed_why,
};

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::state_value::{ENTRIES_MOST, Shape, check_key, indented, written};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::claude_conversation::TurnPage;
use crate::store::identity::Author;
use crate::store::state::{
    CONFIRM, DECLARE, DISCARD, DRAFT, Draft, Entry, Held, NOT_A_SENTENCE, PersonSource, RETIRE,
    REVISE, Revision, WRITE_LINE, Wrote, sentence_fits,
};
use crate::store::{AgentId, Store};
use crate::surfaces::claude_conversation::{ClaudePanel, ConversationView, Tie, conversation_of};
use crate::surfaces::prompt_box::{strict, version_of};
use crate::surfaces::reading::{Seams, fault, not_found, readable, session_of};
use crate::surfaces::setup::{RailStep, agent_rail};

/// **The Prepare state address**, which answers 303 to the agent page with
/// its database open (Spec 6.3).
pub const PAGE_PATH: &str = "/agents/{agent}/prepare";
/// **The query member that opens the database** on the agent page, at the
/// agent's loop address (Spec 6.3).
pub const DATABASE_OPEN: &str = "database=open";
/// **The agent page with its database open**, under `/agents/{agent}/`.
pub const DATABASE_TAIL: &str = "loop?database=open";

/// **The agent page with its database open** for `agent` (Spec 6.3): where
/// the Prepare state page stood.
pub fn database_href(agent: &str) -> String {
    format!("/agents/{agent}/{DATABASE_TAIL}")
}

/// **Whether a raw query opens the database**: one of its members is
/// `database=open`.
pub fn database_open(query: Option<&str>) -> bool {
    query.is_some_and(|q| q.split('&').any(|m| m == DATABASE_OPEN))
}

/// **The entry a raw query selects**, the value of its `entry` member where
/// it is an entry's identity, else none: the one member the database view
/// reads besides `database`.
fn entry_of(query: Option<&str>) -> Option<String> {
    query?
        .split('&')
        .find_map(|m| m.strip_prefix("entry="))
        .filter(|e| is_entry_id(e))
        .map(str::to_owned)
}

/// **The loop's old address**: its `database=open` leads to the database's
/// page, and any other of its queries to the data cycle.
pub const LOOP_ADDRESS: &str = "/agents/{agent}/loop";
/// Declaring an entry's address.
pub const DECLARE_PATH: &str = "/agents/{agent}/prepare/entries";
/// Revising or retiring an entry's address.
pub const ENTRY_PATH: &str = "/agents/{agent}/prepare/entries/{entry}";
/// Saving an entry's value's address.
pub const DRAFT_PATH: &str = "/agents/{agent}/prepare/entries/{entry}/drafts";

/// A held change's address: Confirm and Discard post here.
pub const HELD_PATH: &str = "/agents/{agent}/prepare/held/{held}";
/// A held change's form refused, in one sentence.
pub const NOT_THE_HELD_FORM: &str = "The form is not a held change's form.";
/// The versions a box lists, newest first.
pub const VERSIONS_SHOWN: i64 = 20;
/// The lines of a difference drawn, past which it is cut and said so.
pub const DIFF_LINES: usize = 400;
/// The form posted is not the value form, or names a field twice.
pub const NOT_THE_VALUE_FORM: &str = "The form is not the value form.";

/// The form posted is not the entry form, or names a field twice.
pub const NOT_THE_FORM: &str = "The form is not the entry form.";
/// A shape refused.
pub const NOT_A_SHAPE: &str =
    "A shape is one of text, number, true or false, list, object and any JSON.";
/// The grant lacks `seed`.
pub const NOT_GRANTED: &str = "Your grants lack seed.";
/// What an observer reads beside the entries.
pub const OBSERVER_SAID: &str =
    "A person whose grant on this agent carries seed declares, revises and retires its entries.";
/// The session or the grant ended before the write.
pub const GONE: &str =
    "Your session or the grant carrying seed ended before the write, so nothing was written.";
/// No entry is declared.
pub const NONE_DECLARED: &str = "No entry is declared yet.";
/// An entry with no value saved.
pub const NO_VALUE: &str = "No value saved yet.";
/// Beside Seed: what a seed does (WeaverAgent's planned answer 4).
pub const SEED_REPLACES: &str = "A seed replaces all of the agent's state: its system prompt and every entry, written in one act while the agent is unloaded.";
/// A write's outcome where the page could not be read again after it.
pub const NOT_READ_AGAIN: &str = "The entries could not be read again; read the page again.";

/// **The old Loop page's addresses**, kept for a bookmark alone: its panes,
/// its drafts and every answer its buttons drew. Each leads to the data cycle,
/// the loop open in it, where a loop is saved and installed.
const RETIRED_LOOP_PATH: &str = "/agents/{agent}/loop/{*rest}";

/// The page's routes and the system prompt box's, merged into the reading
/// surface's.
pub fn routes(seams: Seams) -> Router<Store> {
    let (declare_seams, entry_seams) = (seams.clone(), seams.clone());
    let (draft_seams, held_seams, state_seed_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (prompt_seams, seed_seams, restore_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (prompt_save_seams, loop_seams) = (seams.clone(), seams);
    Router::new()
        .route(RETIRED_LOOP_PATH, axum::routing::get(to_the_loop))
        .route(
            LOOP_ADDRESS,
            axum::routing::get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      RawQuery(query): RawQuery| {
                    let seams = loop_seams.clone();
                    async move { at_the_loops_address(store, &seams, headers, agent, query).await }
                },
            ),
        )
        .route(
            PAGE_PATH,
            axum::routing::get(
                |Path(agent): Path<String>, RawQuery(query): RawQuery| async move {
                    moved(&agent, query.as_deref())
                },
            ),
        )
        .route(
            DECLARE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = declare_seams.clone();
                    async move { declare(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            ENTRY_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, entry)): Path<(String, String)>,
                      body: Bytes| {
                    let seams = entry_seams.clone();
                    async move { revise(store, &seams, headers, agent, entry, body).await }
                },
            ),
        )
        .route(
            DRAFT_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, entry)): Path<(String, String)>,
                      body: Bytes| {
                    let seams = draft_seams.clone();
                    async move { draft(store, &seams, headers, agent, entry, body).await }
                },
            ),
        )
        .route(
            HELD_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path((agent, held)): Path<(String, String)>,
                      body: Bytes| {
                    let seams = held_seams.clone();
                    async move { held_act(store, &seams, headers, agent, held, body).await }
                },
            ),
        )
        .route(
            SEED_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = state_seed_seams.clone();
                    async move { seed::seed(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::prompt_box::PROMPT_PATH,
            axum::routing::get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = prompt_seams.clone();
                    async move { super::prompt_box::page(store, &seams, headers, agent).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = seed_seams.clone();
                    async move {
                        super::prompt_box::install(store, &seams, headers, agent, body).await
                    }
                },
            ),
        )
        .route(
            super::prompt_box::SAVE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = prompt_save_seams.clone();
                    async move { super::prompt_box::save(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::prompt_box::RESTORE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = restore_seams.clone();
                    async move {
                        super::prompt_box::restore(store, &seams, headers, agent, body).await
                    }
                },
            ),
        )
}

/// **A retired address of the old Loop page leads to the data cycle**, the
/// loop open in it, the agent's identity parsed first (400) and nothing read.
async fn to_the_loop(Path(at): Path<std::collections::HashMap<String, String>>) -> Response {
    match at
        .get("agent")
        .filter(|a| crate::store::identity::is_agent_id(a))
    {
        Some(agent) => axum::response::Redirect::to(&format!("/agents/{agent}/cycle?open=loop"))
            .into_response(),
        None => (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response(),
    }
}

/// **The fields of a form**, each named in `names` and given at most once,
/// decoded strictly; any other field, or one given twice, refuses the form.
pub(crate) fn fields<const N: usize>(body: &[u8], names: [&str; N]) -> Option<[Option<String>; N]> {
    let mut found: [Option<String>; N] = std::array::from_fn(|_| None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (key, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &b""[..]),
        };
        let key = strict(key)?;
        let at = names.iter().position(|n| *n == key)?;
        if found[at].is_some() {
            return None;
        }
        found[at] = Some(strict(value)?);
    }
    Some(found)
}

/// **The declare form**: `key`, `sentence` and `shape`, each once.
pub fn parse_declare(body: &[u8]) -> Result<Typed, &'static str> {
    match fields(body, ["key", "sentence", "shape"]) {
        Some([Some(key), Some(sentence), Some(shape)]) => Ok(Typed {
            key,
            sentence,
            shape,
        }),
        _ => Err(NOT_THE_FORM),
    }
}

/// **An entry's form**: `act` and `version` each once; `revise` with its
/// `sentence` and `shape`, `retire` with neither.
pub fn parse_entry(body: &[u8]) -> Result<(i64, Asked), &'static str> {
    let [act, version, sentence, shape] =
        fields(body, ["act", "version", "sentence", "shape"]).ok_or(NOT_THE_FORM)?;
    let version = version
        .as_deref()
        .and_then(version_of)
        .filter(|v| *v >= 1)
        .ok_or(NOT_THE_FORM)?;
    match (act.as_deref(), sentence, shape) {
        (Some("revise"), Some(sentence), Some(shape)) => {
            Ok((version, Asked::Revise { sentence, shape }))
        }
        (Some("retire"), None, None) => Ok((version, Asked::Retire)),
        _ => Err(NOT_THE_FORM),
    }
}

/// **A value as the form posted it**: the text, its source and the draft
/// version the box read (0 for none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drafted {
    pub value: String,
    pub source: PersonSource,
    pub read: i64,
}

/// **The value form**: `value`, `source` (`typed` or `file`) and `read`,
/// each once, `read` from 0.
pub fn parse_draft(body: &[u8]) -> Result<Drafted, &'static str> {
    let [value, source, read] =
        fields(body, ["value", "source", "read"]).ok_or(NOT_THE_VALUE_FORM)?;
    let source = match source.as_deref() {
        Some("typed") => PersonSource::Typed,
        Some("file") => PersonSource::File,
        _ => return Err(NOT_THE_VALUE_FORM),
    };
    let read = read
        .as_deref()
        .and_then(version_of)
        .ok_or(NOT_THE_VALUE_FORM)?;
    Ok(Drafted {
        value: value.ok_or(NOT_THE_VALUE_FORM)?,
        source,
        read,
    })
}

/// **What a held change's form asks**: Confirm over the draft version the
/// difference showed (0 for none), or Discard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldAsked {
    Confirm(i64),
    Discard,
}

/// **A held change's form**: `act` once; `confirm` with `read` from 0,
/// `discard` with none.
pub fn parse_held(body: &[u8]) -> Result<HeldAsked, &'static str> {
    let [act, read] = fields(body, ["act", "read"]).ok_or(NOT_THE_HELD_FORM)?;
    match (act.as_deref(), read.as_deref().map(version_of)) {
        (Some("confirm"), Some(Some(read))) => Ok(HeldAsked::Confirm(read)),
        (Some("discard"), None) => Ok(HeldAsked::Discard),
        _ => Err(NOT_THE_HELD_FORM),
    }
}

/// A person's source as its form names it.
fn source_word(source: PersonSource) -> &'static str {
    match source {
        PersonSource::Typed => "typed",
        PersonSource::File => "file",
    }
}

/// What an entry's form asks, as typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    Revise { sentence: String, shape: String },
    Retire,
}

/// **A declaration as typed**, kept in its form where it is refused.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Typed {
    pub key: String,
    pub sentence: String,
    pub shape: String,
}

/// Whether `entry` is of an entry's identity's shape, `se-` and 16 hex
/// digits, as the table holds it.
fn is_entry_id(entry: &str) -> bool {
    entry.len() == 19
        && entry.starts_with("se-")
        && entry[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Whether `held` is of a held change's identity's shape, `sh-` and 16 hex
/// digits, as the table holds it.
fn is_held_id(held: &str) -> bool {
    held.len() == 19
        && held.starts_with("sh-")
        && held[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **A typed sentence and shape, checked** before any record: the sentence
/// by the table's rule, the shape one of the closed set.
fn checked(sentence: &str, shape: &str) -> Result<Shape, &'static str> {
    if !sentence_fits(sentence) {
        return Err(NOT_A_SENTENCE);
    }
    Shape::of(shape).ok_or(NOT_A_SHAPE)
}

/// What the page reads before it answers: the agent's register row's
/// label, and the person's grants on it.
struct Reader {
    person: String,
    name: String,
    id: AgentId,
    may_write: bool,
}

/// **What a write answers in the box**: the outcome, where it stands (the
/// entry's own box, or the pane's head), and what was typed where it was
/// refused.
#[derive(Default)]
struct Said {
    outcome: Option<String>,
    at: Option<String>,
    typed: Option<Typed>,
    revising: Option<(String, String, String, i64)>,
    /// A refused value as posted, at its entry, and whether the head moved
    /// under it, so its box draws the difference and Confirm.
    drafting: Option<(String, Drafted, bool)>,
    /// A seed's outcome, said in the Seed pane.
    seed: Option<String>,
    /// **The entry selected for Claude Code**, by its identity, from the
    /// page's query: the panel's tie where it is one of the entries drawn.
    tie: Option<String>,
    /// **What a write answers htmx with**: its own part, never the other
    /// entries' forms. None where the box is read whole.
    part: Option<Part>,
}

/// The part of the entries' box one write redraws.
#[derive(Clone)]
enum Part {
    /// One entry's box, by its identity.
    Entry(String),
    /// The declare form, and under it the box of the entry it declared.
    Declare(Option<String>),
}

/// **One declared entry as its box draws it.**
pub(crate) struct Row {
    pub(crate) entry_id: String,
    pub(crate) version: i64,
    pub(crate) key: String,
    pub(crate) sentence: String,
    pub(crate) shape: &'static str,
    pub(crate) saved_said: String,
    pub(crate) head_said: String,
    /// Where the head is not of the entry's shape, that sentence.
    pub(crate) misfit: Option<String>,
    /// A write's outcome on this entry.
    pub(crate) said: Option<String>,
    /// The revise form's sentence, shape and version: the entry's own, or
    /// a refused revision's as typed with the version it was read at.
    pub(crate) form_sentence: String,
    pub(crate) form_shape: String,
    pub(crate) form_version: i64,
    /// The head's value indented, where one is saved.
    pub(crate) value_shown: Option<String>,
    /// The newest versions, newest first, and how many stand.
    pub(crate) versions: Vec<VersionRow>,
    pub(crate) versions_said: String,
    /// The value form's text, source and the version it was read at: the
    /// head's, or a refused save's as posted.
    pub(crate) form_value: String,
    pub(crate) form_source: &'static str,
    pub(crate) form_read: i64,
    /// Where a save met a moved head, the difference and Confirm.
    pub(crate) diff: Option<DiffView>,
    /// Claude Code's changes held over a head it did not read, oldest
    /// first.
    pub(crate) held: Vec<HeldView>,
}

/// **A change Claude Code made over a head it did not read**, as its
/// entry's box draws it (Spec 6.4): the turn, the version it read, the
/// head then and now, and the difference against the head now, which
/// Confirm lands over.
pub(crate) struct HeldView {
    pub(crate) held_id: String,
    pub(crate) said: String,
    pub(crate) head: i64,
    pub(crate) lines: Vec<DiffLine>,
    pub(crate) cut: Option<String>,
}

/// **One version of an entry's value** as its box lists it.
pub(crate) struct VersionRow {
    pub(crate) version: i64,
    pub(crate) source: &'static str,
    pub(crate) by: String,
    pub(crate) at: String,
    pub(crate) sha256: String,
    pub(crate) bytes: i32,
}

/// **The difference a save over a moved head answers** (Spec 6.4): the
/// head standing and the value saved, each indented, line by line; and
/// Confirm, the same save over that head.
pub(crate) struct DiffView {
    pub(crate) head: i64,
    pub(crate) lines: Vec<DiffLine>,
    pub(crate) cut: Option<String>,
    pub(crate) value: String,
    pub(crate) source: &'static str,
}

/// One line of a difference: `-` the head's, `+` the value's, a space
/// both's, and an elision between its groups.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub sign: &'static str,
    pub class: &'static str,
    pub text: String,
}

/// **The difference between the head's spelling and the value's**, each
/// indented, by lines (the `similar` crate), three lines of context about
/// each change and an elided line between groups; past [`DIFF_LINES`] it
/// is cut, with a sentence saying so.
pub fn difference(head: &str, value: &str) -> (Vec<DiffLine>, Option<String>) {
    use similar::{ChangeTag, TextDiff};
    let (head, value) = (indented(head), indented(value));
    let diff = TextDiff::from_lines(&head, &value);
    let mut lines = Vec::new();
    let mut total = 0usize;
    for (n, group) in diff.grouped_ops(3).iter().enumerate() {
        if n > 0 {
            total += 1;
            if lines.len() < DIFF_LINES {
                lines.push(DiffLine {
                    sign: " ",
                    class: "diff-gap",
                    text: "...".to_owned(),
                });
            }
        }
        for op in group {
            for change in diff.iter_changes(op) {
                total += 1;
                if lines.len() >= DIFF_LINES {
                    continue;
                }
                let (sign, class) = match change.tag() {
                    ChangeTag::Delete => ("-", "diff-head"),
                    ChangeTag::Insert => ("+", "diff-yours"),
                    ChangeTag::Equal => (" ", "diff-same"),
                };
                lines.push(DiffLine {
                    sign,
                    class,
                    text: change.value().trim_end_matches('\n').to_owned(),
                });
            }
        }
    }
    let cut = (total > lines.len())
        .then(|| format!("The difference is cut at its first {DIFF_LINES} of {total} lines."));
    (lines, cut)
}

/// **The entries' box**, the database view's whole box, or one write's part
/// of it ([`Part`]).
pub(crate) struct EntriesView {
    pub(crate) agent_id: String,
    /// The whole box, with its notices; else one write's part of it.
    pub(crate) whole: bool,
    /// Whether the declare form is drawn (for a person who may write).
    pub(crate) declaring: bool,
    pub(crate) rows: Vec<Row>,
    pub(crate) count_said: String,
    pub(crate) may_write: bool,
    pub(crate) observer_said: &'static str,
    pub(crate) declare_offered: bool,
    pub(crate) declare_why: String,
    pub(crate) outcome: Option<String>,
    pub(crate) typed: Typed,
    pub(crate) shapes: Vec<&'static str>,
    pub(crate) none_declared: &'static str,
    /// Whether no entry is declared, whatever rows are drawn.
    pub(crate) none_stands: bool,
    /// What became of Claude Code's last `proposed-state.json`: whether
    /// something of it landed nothing, and the sentence.
    pub(crate) claude_said: Option<(bool, String)>,
    /// **Whether each entry offers itself to Claude Code**, the panel's
    /// tie: where the panel writes.
    pub(crate) ask_about: bool,
}

impl EntriesView {
    /// **Cut to one write's part** (#428): the other entries' forms may
    /// hold text not yet saved, so the answer carries none of them.
    fn narrow(&mut self, part: &Part) {
        let (shown, declaring) = match part {
            Part::Entry(entry) => (Some(entry.as_str()), false),
            Part::Declare(entry) => (entry.as_deref(), true),
        };
        self.whole = false;
        self.declaring = declaring;
        self.rows.retain(|r| Some(r.entry_id.as_str()) == shown);
    }
}

/// **The panel's tie**: the entry selected, where it is one drawn, its
/// chip's removal the page with none selected.
fn tie_of(agent: &str, entry: Option<&str>, rows: &[Row]) -> Option<Tie> {
    let entry = entry?;
    let row = rows.iter().find(|r| r.entry_id == entry)?;
    Some(Tie {
        name: row.key.clone(),
        kind: "Entry",
        clear: format!("{}#claude", database_href(agent)),
        entry: row.entry_id.clone(),
    })
}

#[derive(Template)]
#[template(path = "prepare_page.html")]
struct Page {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    name: String,
    label: String,
    roles: String,
    steps: Vec<RailStep>,
    /// **The Claude Code panel** (Spec 6.3, 6.4), shared with the agent's Claude
    /// Code page.
    claude: ClaudePanel,
    s: seed::SeedView,
    e: EntriesView,
}

#[derive(Template)]
#[template(path = "prepare_seed_fragment.html")]
struct SeedFragment {
    s: seed::SeedView,
}

#[derive(Template)]
#[template(path = "prepare_entries_fragment.html")]
struct Fragment {
    e: EntriesView,
}

/// A head's digest as the page shows it.
fn short(sha256: &str) -> &str {
    sha256.get(..12).unwrap_or(sha256)
}

/// An authored row's author as the page names them.
pub(crate) fn author_words(author: Author) -> String {
    match author {
        Author::Person { name, .. } => name,
        Author::Claim(claim) => format!("{claim} (a claim)"),
        Author::Absent => "nobody named".to_owned(),
    }
}

/// **The head of an entry in words**, and where it is not of the entry's
/// shape, that sentence (Spec 6.4: a shape revised leaves the drafts as
/// they stand, and the page marks a head not of its shape).
fn head_of(entry: &Entry, head: Option<&Draft>) -> (String, Option<String>) {
    let Some(head) = head else {
        return (NO_VALUE.to_owned(), None);
    };
    let said = format!(
        "Value: version {}, sha256 {}, {} bytes, {}.",
        head.version,
        short(&head.sha256),
        head.bytes,
        head.source.word()
    );
    let fits = written(&head.value).is_ok_and(|w| entry.shape.fits(&w));
    (said, (!fits).then(|| entry.shape.misfit()))
}

/// **The entries read**, drawn with `said`.
async fn entries_view(
    store: &Store,
    agent: &str,
    reader: &Reader,
    said: Said,
) -> anyhow::Result<EntriesView> {
    let entries = store.state_entries(&reader.id).await?;
    let held_open = store.state_held_open(&reader.id).await?;
    let mut rows = Vec::with_capacity(entries.len());
    for entry in &entries {
        let drafts = store.state_drafts(&entry.entry_id, VERSIONS_SHOWN).await?;
        let head = drafts.first();
        let (head_said, misfit) = head_of(entry, head);
        let mut versions = Vec::with_capacity(drafts.len());
        for d in &drafts {
            versions.push(VersionRow {
                version: d.version,
                source: d.source.word(),
                by: author_words(store.author(Some(&d.person_id)).await?),
                at: d.saved_at.format("%Y-%m-%d %H:%M:%S UTC").to_string(),
                sha256: short(&d.sha256).to_owned(),
                bytes: d.bytes,
            });
        }
        let head_version = head.map_or(0, |h| h.version);
        let versions_said = match head_version {
            0 => NO_VALUE.to_owned(),
            n if n > VERSIONS_SHOWN => {
                format!("{n} versions; the newest {VERSIONS_SHOWN} are listed.")
            }
            1 => "1 version.".to_owned(),
            n => format!("{n} versions."),
        };
        let drafting = said
            .drafting
            .as_ref()
            .filter(|(id, _, _)| *id == entry.entry_id);
        let (form_value, form_source, form_read) = match drafting {
            Some((_, d, _)) => (d.value.clone(), source_word(d.source), d.read),
            None => (
                head.map(|h| indented(&h.value)).unwrap_or_default(),
                "typed",
                head_version,
            ),
        };
        // **The difference is drawn against the head standing now**, and
        // Confirm saves over that head, so a head moved again since the
        // save is the one the person confirms over.
        let diff = match (drafting, head) {
            (Some((_, d, true)), Some(h)) => written(&d.value).ok().map(|w| {
                let (lines, cut) = difference(&h.value, w.spelling());
                DiffView {
                    head: h.version,
                    lines,
                    cut,
                    value: d.value.clone(),
                    source: source_word(d.source),
                }
            }),
            _ => None,
        };
        let held = held_open
            .iter()
            .filter(|h| h.entry_id == entry.entry_id)
            .map(|h| held_view(h, head))
            .collect();
        let by = author_words(store.author(Some(&entry.person_id)).await?);
        let here = said.at.as_deref() == Some(entry.entry_id.as_str());
        let (form_sentence, form_shape, form_version) = match &said.revising {
            Some((id, sentence, shape, read)) if *id == entry.entry_id => {
                (sentence.clone(), shape.clone(), *read)
            }
            _ => (
                entry.sentence.clone(),
                entry.shape.word().to_owned(),
                entry.version,
            ),
        };
        rows.push(Row {
            entry_id: entry.entry_id.clone(),
            version: entry.version,
            key: entry.key.clone(),
            sentence: entry.sentence.clone(),
            shape: entry.shape.word(),
            saved_said: format!(
                "Version {}, saved by {by} at {}.",
                entry.version,
                entry.saved_at.format("%Y-%m-%d %H:%M:%S UTC")
            ),
            head_said,
            misfit,
            said: if here { said.outcome.clone() } else { None },
            form_sentence,
            form_shape,
            form_version,
            value_shown: head.map(|h| indented(&h.value)),
            versions,
            versions_said,
            form_value,
            form_source,
            form_read,
            diff,
            held,
        });
    }
    let full = entries.len() >= ENTRIES_MOST;
    // **An outcome no row owns is the pane's** (CodeRabbit on #416): one
    // said at no entry, or at one retired since it was resolved, whose box
    // the list no longer draws.
    let owned = said
        .at
        .as_deref()
        .is_some_and(|at| entries.iter().any(|e| e.entry_id == at));
    let top = (!owned).then_some(said.outcome).flatten();
    let claude_said = store
        .state_proposal_said(&reader.id)
        .await?
        .map(|s| claude_said_of(&s));
    Ok(EntriesView {
        ask_about: false,
        agent_id: agent.to_owned(),
        whole: true,
        declaring: true,
        count_said: format!("{} of {ENTRIES_MOST} live entries.", entries.len()),
        rows,
        may_write: reader.may_write,
        observer_said: OBSERVER_SAID,
        declare_offered: !full,
        declare_why: full_said(),
        outcome: top,
        typed: said.typed.unwrap_or_else(|| Typed {
            shape: Shape::Text.word().to_owned(),
            ..Typed::default()
        }),
        shapes: Shape::ALL.iter().map(|s| s.word()).collect(),
        none_declared: NONE_DECLARED,
        none_stands: entries.is_empty(),
        claude_said,
    })
}

/// **What became of Claude Code's last state file, in words** (Spec 6.4),
/// and whether something of it landed nothing.
pub(crate) fn claude_said_of(s: &crate::store::state_proposal::Said) -> (bool, String) {
    use crate::store::state_proposal::Outcome;
    let refused = s.outcome != Outcome::Landed;
    let lead = match s.outcome {
        Outcome::Refused => "was refused",
        Outcome::Read => "was read, and some of it landed nothing",
        Outcome::Landed => "was read",
    };
    (
        refused,
        format!(
            "Claude Code's state file of turn {} {lead}: {}",
            s.turn_sequence, s.said
        ),
    )
}

/// **A held change as its box draws it**: what it was made over, and the
/// difference from the head standing now (none: from nothing).
fn held_view(held: &Held, head: Option<&Draft>) -> HeldView {
    let now = head.map_or(0, |h| h.version);
    let read = match held.base {
        0 => "no value".to_owned(),
        n => format!("version {n}"),
    };
    let then = match held.head_then {
        0 => "none".to_owned(),
        n => format!("version {n}"),
    };
    let (lines, cut) = difference(head.map_or("", |h| h.value.as_str()), &held.value);
    HeldView {
        held_id: held.held_id.clone(),
        said: format!(
            "Claude Code's turn {} changed this value over {read}, but {then} stood then, so the change is held for you: it lands only by Confirm. The difference is against {}, its lines marked - and the change's +.",
            held.turn_sequence,
            match now {
                0 => "no value".to_owned(),
                n => format!("version {n}, the head now"),
            }
        ),
        head: now,
        lines,
        cut,
    }
}

/// The agent full, in one sentence.
pub fn full_said() -> String {
    format!(
        "The agent has {ENTRIES_MOST} live entries, the most a seed carries: retire one to declare another."
    )
}

/// The page's HTML at its status, never kept by a cache.
fn finished(status: StatusCode, html: Result<String, askama::Error>) -> Response {
    match html {
        Ok(html) => {
            let mut answer =
                (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response();
            answer.extensions_mut().insert(Drawn);
            answer
        }
        Err(e) => fault(e),
    }
}

/// The mark of an answer that is drawn, and not a refusal's words alone.
#[derive(Clone, Copy)]
struct Drawn;

/// **The Prepare state address, read** (Spec 6.3): 303 to the agent page
/// with its database open, its `entry` carried where it is an entry's
/// identity, reading nothing. An identity of another shape is refused 400
/// in the reading pages' words, as the page it leads to refuses it.
fn moved(agent: &str, query: Option<&str>) -> Response {
    if !crate::store::identity::is_agent_id(agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let to = match entry_of(query) {
        Some(entry) => format!("{}&entry={entry}", database_href(agent)),
        None => database_href(agent),
    };
    (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response()
}

/// **What the loop's address draws**, by its query (Spec 6.3).
async fn at_the_loops_address(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: Option<String>,
) -> Response {
    // **The database open**: what the Prepare state page drew.
    if database_open(query.as_deref()) {
        return database(store, seams, headers, agent, query.as_deref()).await;
    }
    // **Else the data cycle** (Spec 6.5, act (e), R1): the ring and the
    // board this address drew are gone, so an old link to either still
    // leads somewhere.
    to_the_cycle(&agent)
}

/// **The loop's address, where its query does not open the database**
/// (Spec 6.5, act (e), R1): 303 to the agent page, the data
/// cycle, reading nothing and carrying no member, since the ring's
/// selection (`step`, `table`, `links`, `entries`, `entry`, `rows`, `row`,
/// `wide`, `of`) names nothing there. An identity of another shape is
/// refused 400 in the reading pages' words, as the page it leads to
/// refuses it and as the Prepare state address's 303 does.
fn to_the_cycle(agent: &str) -> Response {
    if !crate::store::identity::is_agent_id(agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    (
        StatusCode::SEE_OTHER,
        [(header::LOCATION, format!("/agents/{agent}/cycle"))],
    )
        .into_response()
}

/// **The agent page with its database open** (`GET
/// /agents/{agent}/loop?database=open`, Spec 6.3), what the Prepare state
/// page drew: the system prompt box, the entries and Seed, an `entry`
/// member selecting an entry for Claude Code.
pub async fn database(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    query: Option<&str>,
) -> Response {
    answered(
        &store,
        seams,
        &headers,
        &agent,
        StatusCode::OK,
        Said {
            tie: entry_of(query),
            ..Said::default()
        },
    )
    .await
}

/// **The rule under Claude Code's title on this page** (Spec 6.4).
pub const CLAUDE_RULES: &str = "Prepares this agent's state and edits its loop's files: a change of state lands as the entry's next draft or is held here for you. Nothing reaches the agent until you press Seed, or save a version of the loop, install it and load the agent.";

/// **The page, or the entries' box where htmx asked, read for a reader**
/// at `status` with `said`: a person without a grant meets the unknown
/// agent, and nothing is recorded.
async fn answered(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    status: StatusCode,
    said: Said,
) -> Response {
    let wrote = said.outcome.clone().or_else(|| said.seed.clone());
    let seed_said = said.seed.clone();
    let (session, id, roles) = match readable(store, &seams.policy, headers, agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let read = async {
        let row = store.agent(&id).await?;
        let granted = store.verbs_on(&session.person_id, &id).await?;
        Ok::<_, anyhow::Error>((row, granted))
    };
    let (row, granted) = match read.await {
        Ok((Some(row), granted)) => (row, granted),
        Ok((None, _)) => return not_found(),
        Err(e) => return not_read(status, wrote, e),
    };
    let reader = Reader {
        person: session.person_id.clone(),
        name: session.name.clone(),
        id,
        may_write: granted.contains(WRITE_LINE),
    };
    let seeding = seed_said.is_some();
    let s = match seed::seed_view(
        store,
        &seams.asker,
        &reader.person,
        &reader.id,
        seams.cfg.install_state,
        seed_said,
    )
    .await
    {
        Ok(s) => s,
        Err(e) => return not_read(status, wrote, e),
    };
    // **A seed answers in its own pane** where htmx asked, the entries
    // standing as they were.
    if seeding && headers.contains_key("hx-request") {
        return finished(status, SeedFragment { s }.render());
    }
    let tie_entry = said.tie.clone();
    let part = said.part.clone();
    let mut e = match entries_view(store, agent, &reader, said).await {
        Ok(e) => e,
        Err(e) => return not_read(status, wrote, e),
    };
    // **Each entry is offered to Claude Code** where the panel writes:
    // the switch is on and the person holds the admin grant.
    let admin = match store.is_admin(&reader.person).await {
        Ok(admin) => admin,
        Err(err) => return not_read(status, wrote, err),
    };
    e.ask_about = seams.cfg.claude_code && admin;
    if headers.contains_key("hx-request") {
        if let Some(part) = &part {
            e.narrow(part);
        }
        return finished(status, Fragment { e }.render());
    }
    let read = async {
        let chrome = super::Chrome::of(store, &reader.person).await?;
        // **The rail shows the setup as it stands now**, for an admin.
        let setup = if admin {
            store.setup_of_agent(reader.id.as_str()).await?
        } else {
            None
        };
        // **The agent's one conversation with Claude Code** (Spec 2.16),
        // from the store alone, where the switch is on.
        let conversation = if seams.cfg.claude_code {
            conversation_of(
                store,
                &reader.person,
                &reader.id,
                agent,
                admin,
                TurnPage::Prepare,
            )
            .await?
            .unwrap_or_default()
        } else {
            ConversationView::default()
        };
        Ok::<_, anyhow::Error>((chrome, setup, conversation))
    };
    let (chrome, setup, conversation) = match read.await {
        Ok(read) => read,
        Err(err) if seeding => {
            tracing::error!("the Prepare state page's chrome could not be read: {err:#}");
            return finished(status, SeedFragment { s }.render());
        }
        Err(err) if e.outcome.is_some() || e.rows.iter().any(|r| r.said.is_some()) => {
            // **A write's outcome is never lost to the page's chrome**: it
            // is said in the box alone where the chrome cannot be read.
            tracing::error!("the Prepare state page's chrome could not be read: {err:#}");
            return finished(status, Fragment { e }.render());
        }
        Err(err) => return fault(err),
    };
    finished(
        status,
        Page {
            here: "agents",
            who: reader.name,
            admin,
            chrome,
            agent_id: agent.to_owned(),
            name: row.name.clone(),
            label: format!("{}/{}", row.r#box, row.name),
            roles: roles.join(", "),
            steps: setup.as_ref().map(agent_rail).unwrap_or_default(),
            claude: ClaudePanel::of(
                agent,
                CLAUDE_RULES,
                super::claude_conversation::STRIP_OFF,
                seams.cfg.claude_code,
                admin,
                tie_of(agent, tie_entry.as_deref(), &e.rows),
                conversation,
                TurnPage::Prepare,
            )
            .held_by_hooks(super::claude_conversation::hooks_hold(store, agent).await),
            s,
            e,
        }
        .render(),
    )
}

/// A write's outcome alone, where the entries were not read again.
#[derive(Template)]
#[template(
    source = "<div><p class=\"note\" role=\"status\">{{ said }}</p></div>",
    ext = "html"
)]
struct Unread {
    said: String,
}

/// The outcome of a write, though the page was not read again after it; a
/// fault where none was asked.
fn not_read(status: StatusCode, wrote: Option<String>, e: anyhow::Error) -> Response {
    match wrote {
        Some(outcome) => {
            tracing::error!("the entries were not read again after a write: {e:#}");
            finished(
                status,
                Unread {
                    said: format!("{outcome} {NOT_READ_AGAIN}"),
                }
                .render(),
            )
        }
        None => fault(e),
    }
}

/// **The grant on a write, before any reference is resolved**: none answers
/// as an unknown agent, one not carrying `seed` is refused, each with one
/// refusal record naming the write's target.
async fn granted(
    store: &Store,
    person: &str,
    id: &AgentId,
    target: Target<'_>,
    action: &str,
) -> Result<(), Response> {
    let verbs = store.verbs_on(person, id).await.map_err(fault)?;
    let (status, why) = if verbs.is_empty() {
        (StatusCode::NOT_FOUND, "no grant on the agent")
    } else if !verbs.contains(WRITE_LINE) {
        (StatusCode::FORBIDDEN, NOT_GRANTED)
    } else {
        return Ok(());
    };
    let principal = Principal::Person {
        person_id: person,
        method: PersonMethod::Session,
    };
    Err(
        match store.audit_refusal(principal, target, action, why).await {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        },
    )
}

/// **Declare an entry** (`POST`): the form (400), the key, sentence and
/// shape checked before any record (400, kept in the form), the session,
/// the grant, the agent, then the first record ([`DECLARE`]) and the
/// declaration under the state lock; the entries read again after.
pub async fn declare(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let typed = match parse_declare(&body) {
        Ok(typed) => typed,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let shape = match check_key(&typed.key).and_then(|()| checked(&typed.sentence, &typed.shape)) {
        Ok(shape) => shape,
        Err(why) => {
            let said = Said {
                outcome: Some(why.to_owned()),
                typed: Some(typed),
                part: Some(Part::Declare(None)),
                ..Said::default()
            };
            return answered(
                &store,
                seams,
                &headers,
                &agent,
                StatusCode::BAD_REQUEST,
                said,
            )
            .await;
        }
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let entry_id = match store.mint_key("se").await {
        Ok(entry_id) => entry_id,
        Err(e) => return fault(e),
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateEntry(&entry_id),
        DECLARE,
    )
    .await
    {
        return answer;
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    let step_store = store.clone();
    let key = typed.key.clone();
    let declared = entry_id.clone();
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&session.person_id, Target::StateEntry(&entry_id), DECLARE)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .declare_state_entry(
                session.session_id,
                &session.person_id,
                &id,
                &entry_id,
                &typed.key,
                &typed.sentence,
                shape,
                &first,
            )
            .await;
        written_or_refused(&store, &first, wrote, |wrote| match wrote {
            Wrote::Done(version) => Some((
                StatusCode::OK,
                format!("Declared {key}: version {version}."),
                false,
            )),
            Wrote::KeyTaken => Some((
                StatusCode::CONFLICT,
                format!("A live entry of this agent already has the key {key}."),
                true,
            )),
            Wrote::Full => Some((StatusCode::CONFLICT, full_said(), true)),
            _ => None,
        })
        .await
        .map(|(status, outcome, keep)| (status, outcome, keep.then_some(typed)))
    })
    .await;
    let (status, outcome, typed) = match stepped {
        Ok(stepped) => stepped,
        Err(answer) => return answer,
    };
    let said = Said {
        outcome: Some(outcome),
        typed,
        part: Some(Part::Declare(
            (status == StatusCode::OK).then_some(declared),
        )),
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, said).await
}

/// **A write's outcome, its refusals' records closed**: `said` maps each
/// outcome the write may answer to its status, its words and what of the
/// form is kept; the session's or grant's end answers 403 and any
/// other a fault. A refused write's first record is answered as failed.
async fn written_or_refused<T>(
    store: &Store,
    first: &str,
    wrote: anyhow::Result<Wrote>,
    said: impl Fn(&Wrote) -> Option<(StatusCode, String, T)>,
) -> Result<(StatusCode, String, T), Response> {
    let unknown = crate::store::commit::outcome_unknown(&wrote);
    match wrote {
        Ok(Wrote::AuthorityGone) => {
            let _ = store.audit_outcome(first, false).await;
            Err((StatusCode::FORBIDDEN, GONE).into_response())
        }
        Ok(wrote) => match said(&wrote) {
            Some(answer) => {
                if !matches!(wrote, Wrote::Done(_)) {
                    let _ = store.audit_outcome(first, false).await;
                }
                Ok(answer)
            }
            None => {
                let _ = store.audit_outcome(first, false).await;
                Err(fault(anyhow::anyhow!("a state write answered {wrote:?}")))
            }
        },
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(first, false).await;
            }
            Err(fault(e))
        }
    }
}

/// **Revise or retire an entry** (`POST`): the entry's identity and the
/// form (400), a revision's sentence and shape checked before any record
/// (400, kept in its form), the session, the grant, the entry resolved
/// among the agent's live entries (unknown 404, no record), then the first
/// record ([`REVISE`] or [`RETIRE`]) and the revision over the version
/// read; the entries read again after.
pub async fn revise(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    entry_id: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_entry_id(&entry_id) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the entry asked for is not of its identity's shape",
        )
            .into_response();
    }
    let (read, asked) = match parse_entry(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let revising = |asked: &Asked| match asked {
        Asked::Revise { sentence, shape } => {
            Some((entry_id.clone(), sentence.clone(), shape.clone(), read))
        }
        Asked::Retire => None,
    };
    let (change, action) = match &asked {
        Asked::Revise { sentence, shape } => match checked(sentence, shape) {
            Ok(shape) => (
                Revision::Revise {
                    sentence: sentence.as_str(),
                    shape,
                },
                REVISE,
            ),
            Err(why) => {
                let said = Said {
                    outcome: Some(why.to_owned()),
                    at: Some(entry_id.clone()),
                    revising: revising(&asked),
                    part: Some(Part::Entry(entry_id.clone())),
                    ..Said::default()
                };
                return answered(
                    &store,
                    seams,
                    &headers,
                    &agent,
                    StatusCode::BAD_REQUEST,
                    said,
                )
                .await;
            }
        },
        Asked::Retire => (Revision::Retire, RETIRE),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateEntry(&entry_id),
        action,
    )
    .await
    {
        return answer;
    }
    let key = match store.state_entries(&id).await {
        Ok(entries) => match entries.into_iter().find(|e| e.entry_id == entry_id) {
            Some(entry) => entry.key,
            None => return not_found(),
        },
        Err(e) => return fault(e),
    };
    let retire = matches!(asked, Asked::Retire);
    let step_store = store.clone();
    let step_entry = entry_id.clone();
    let (sentence, shape) = match change {
        Revision::Revise { sentence, shape } => (Some(sentence.to_owned()), Some(shape)),
        Revision::Retire => (None, None),
    };
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&session.person_id, Target::StateEntry(&step_entry), action)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let change = match (&sentence, shape) {
            (Some(sentence), Some(shape)) => Revision::Revise { sentence, shape },
            _ => Revision::Retire,
        };
        let wrote = store
            .revise_state_entry(
                session.session_id,
                &session.person_id,
                &id,
                &step_entry,
                read,
                change,
                &first,
            )
            .await;
        written_or_refused(&store, &first, wrote, |wrote| match wrote {
            Wrote::Done(_) if retire => Some((
                StatusCode::OK,
                // It stands on the page until the entries are read again, so it
                // says nothing of the key, which a new entry may hold by then.
                format!("Retired {key}: this entry has left the page and the seed."),
                false,
            )),
            Wrote::Done(version) => Some((
                StatusCode::OK,
                format!("Revised {key}: version {version}."),
                false,
            )),
            Wrote::Stale(head) => Some((
                StatusCode::CONFLICT,
                format!(
                    "{key} was revised since the page was read: version {head} stands now. Read the page again to revise it."
                ),
                true,
            )),
            Wrote::Unchanged => Some((
                StatusCode::CONFLICT,
                format!("Nothing changed: {key}'s sentence and shape are the ones standing."),
                true,
            )),
            Wrote::Unknown => Some((
                StatusCode::CONFLICT,
                format!("{key} was retired, so nothing was written."),
                false,
            )),
            _ => None,
        })
        .await
    })
    .await;
    let (status, outcome, keep) = match stepped {
        Ok(stepped) => stepped,
        Err(answer) => return answer,
    };
    // **A retired entry's outcome stands at the pane's head**, since its
    // own box leaves the page; every other at its entry.
    let gone = status == StatusCode::OK && retire;
    let revising = if keep { revising(&asked) } else { None };
    let said = Said {
        outcome: Some(outcome),
        at: (!gone).then(|| entry_id.clone()),
        revising,
        part: Some(Part::Entry(entry_id)),
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, said).await
}

/// What a value's save keeps of its form.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    Nothing,
    Typed,
    /// What was typed, and the difference against the moved head.
    Moved,
}

/// **Save an entry's value** (`POST`): the identities and the form (400),
/// the value checked by the write grammar before any record (400, kept in
/// its form), the session, the grant, the entry resolved among the agent's
/// live entries (unknown 404, no record) and the value of its shape (400,
/// kept, no record), then the first record ([`DRAFT`], target the draft's
/// identity) and the save over the version read. A save over a moved head
/// answers 409 with the difference and Confirm, which posts the same value
/// over the head then standing.
pub async fn draft(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    entry_id: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_entry_id(&entry_id) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the entry asked for is not of its identity's shape",
        )
            .into_response();
    }
    let drafted = match parse_draft(&body) {
        Ok(drafted) => drafted,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let refused = |why: String, drafted: Drafted| Said {
        outcome: Some(why),
        at: Some(entry_id.clone()),
        drafting: Some((entry_id.clone(), drafted, false)),
        part: Some(Part::Entry(entry_id.clone())),
        ..Said::default()
    };
    let value = match written(&drafted.value) {
        Ok(value) => value,
        Err(why) => {
            let said = refused(why.to_owned(), drafted);
            return answered(
                &store,
                seams,
                &headers,
                &agent,
                StatusCode::BAD_REQUEST,
                said,
            )
            .await;
        }
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let draft_id = match store.mint_key("sd").await {
        Ok(draft_id) => draft_id,
        Err(e) => return fault(e),
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateDraft(&draft_id),
        DRAFT,
    )
    .await
    {
        return answer;
    }
    let entry = match store.state_entries(&id).await {
        Ok(entries) => match entries.into_iter().find(|e| e.entry_id == entry_id) {
            Some(entry) => entry,
            None => return not_found(),
        },
        Err(e) => return fault(e),
    };
    if !entry.shape.fits(&value) {
        let said = refused(entry.shape.misfit(), drafted);
        return answered(
            &store,
            seams,
            &headers,
            &agent,
            StatusCode::BAD_REQUEST,
            said,
        )
        .await;
    }
    let key = entry.key.clone();
    let misfit = entry.shape.misfit();
    let step_store = store.clone();
    let step_entry = entry_id.clone();
    let (source, read) = (drafted.source, drafted.read);
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&session.person_id, Target::StateDraft(&draft_id), DRAFT)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = store
            .save_state_draft(
                session.session_id,
                &session.person_id,
                &id,
                &step_entry,
                &draft_id,
                &value,
                source,
                read,
                &first,
            )
            .await;
        written_or_refused(&store, &first, wrote, |wrote| match wrote {
            Wrote::Done(version) => Some((
                StatusCode::OK,
                format!("Saved {key}'s value: version {version}."),
                Kept::Nothing,
            )),
            // **No version named here** (CodeRabbit on #416): the
            // difference is drawn against the head read when the box is
            // drawn, which a save since may have moved past the one the
            // store refused over, and its Confirm names that head.
            Wrote::Stale(_) => Some((
                StatusCode::CONFLICT,
                format!(
                    "{key}'s value moved since the box was read. The difference is below, against the version standing now, the head's lines marked - and yours +; Confirm saves yours over it."
                ),
                Kept::Moved,
            )),
            Wrote::Unchanged => Some((
                StatusCode::CONFLICT,
                format!("Nothing changed: the value is {key}'s head."),
                Kept::Typed,
            )),
            Wrote::Misfit => Some((StatusCode::CONFLICT, misfit.clone(), Kept::Typed)),
            Wrote::Unknown => Some((
                StatusCode::CONFLICT,
                format!("{key} was retired, so nothing was written."),
                Kept::Nothing,
            )),
            _ => None,
        })
        .await
    })
    .await;
    let (status, outcome, kept) = match stepped {
        Ok(stepped) => stepped,
        Err(answer) => return answer,
    };
    let gone = status == StatusCode::CONFLICT && kept == Kept::Nothing;
    let said = Said {
        outcome: Some(outcome),
        at: (!gone).then(|| entry_id.clone()),
        drafting: (kept != Kept::Nothing).then(|| (entry_id.clone(), drafted, kept == Kept::Moved)),
        part: Some(Part::Entry(entry_id.clone())),
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, said).await
}

/// **Confirm or discard a change Claude Code made over a head it did not
/// read** (`POST`, Spec 6.4): the identities and the form (400), the
/// session, the grant with one refusal record (none 404 as unknown, no
/// `seed` 403), the held change resolved among the agent's open ones whose
/// entry is live (unknown 404, no record), then the first record
/// ([`CONFIRM`] or [`DISCARD`], target the held change) and the act. A
/// Confirm lands the change over the draft version the difference showed;
/// over a head moved since, it answers 409 and the box draws the
/// difference again against the head then standing.
pub async fn held_act(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    held_id: String,
    body: Bytes,
) -> Response {
    if !crate::store::identity::is_agent_id(&agent) || !is_held_id(&held_id) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent or the held change asked for is not of its identity's shape",
        )
            .into_response();
    }
    let asked = match parse_held(&body) {
        Ok(asked) => asked,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let action = match asked {
        HeldAsked::Confirm(_) => CONFIRM,
        HeldAsked::Discard => DISCARD,
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    if let Err(answer) = granted(
        &store,
        &session.person_id,
        &id,
        Target::StateHeld(&held_id),
        action,
    )
    .await
    {
        return answer;
    }
    // **A held change is resolved by the store**: open, the agent's, and
    // of an entry still live, since a retired entry's change is acted on
    // no more.
    let resolved = async {
        let held = store.state_held_open(&id).await?;
        let entries = store.state_entries(&id).await?;
        Ok::<_, anyhow::Error>(
            held.into_iter()
                .find(|h| h.held_id == held_id)
                .and_then(|h| {
                    entries
                        .into_iter()
                        .find(|e| e.entry_id == h.entry_id)
                        .map(|e| (h.entry_id, e.key))
                }),
        )
    };
    let (entry_id, key) = match resolved.await {
        Ok(Some(found)) => found,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let draft_id = match asked {
        HeldAsked::Confirm(_) => match store.mint_key("sd").await {
            Ok(draft_id) => Some(draft_id),
            Err(e) => return fault(e),
        },
        HeldAsked::Discard => None,
    };
    let step_store = store.clone();
    let step_held = held_id.clone();
    let stepped = super::admin::step_four_with(&seams.policy, async move {
        let store = step_store;
        let first = store
            .state_first(&session.person_id, Target::StateHeld(&step_held), action)
            .await
            .map_err(|e| fault(e.context("the first record could not be written")))?;
        let wrote = match (asked, draft_id.as_deref()) {
            (HeldAsked::Confirm(read), Some(draft_id)) => {
                store
                    .confirm_state_held(
                        session.session_id,
                        &session.person_id,
                        &id,
                        &step_held,
                        read,
                        draft_id,
                        &first,
                    )
                    .await
            }
            _ => {
                store
                    .discard_state_held(
                        session.session_id,
                        &session.person_id,
                        &id,
                        &step_held,
                        &first,
                    )
                    .await
            }
        };
        let gone = format!(
            "Claude Code's change to {key} was acted on already, or {key} was retired, so nothing was written."
        );
        written_or_refused(&store, &first, wrote, |wrote| match (asked, wrote) {
            (HeldAsked::Confirm(_), Wrote::Done(version)) => Some((
                StatusCode::OK,
                format!("Confirmed Claude Code's change to {key}: version {version}."),
                (),
            )),
            (HeldAsked::Discard, Wrote::Done(_)) => Some((
                StatusCode::OK,
                format!("Discarded Claude Code's change to {key}; nothing landed."),
                (),
            )),
            (HeldAsked::Confirm(_), Wrote::Stale(_)) => Some((
                StatusCode::CONFLICT,
                format!(
                    "{key}'s value moved since the box was read. The difference is drawn again against the version standing now; Confirm lands the change over it."
                ),
                (),
            )),
            (HeldAsked::Confirm(_), Wrote::Misfit) => Some((
                StatusCode::CONFLICT,
                format!(
                    "Claude Code's change to {key} is not of the entry's shape now, so nothing was written; discard it."
                ),
                (),
            )),
            (_, Wrote::Unknown) => Some((StatusCode::CONFLICT, gone.clone(), ())),
            _ => None,
        })
        .await
    })
    .await;
    let (status, outcome, ()) = match stepped {
        Ok(stepped) => stepped,
        Err(answer) => return answer,
    };
    let said = Said {
        outcome: Some(outcome),
        at: Some(entry_id.clone()),
        part: Some(Part::Entry(entry_id)),
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, said).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The forms are read strictly**: each field once, no other field, a
    /// version from 1, a retirement carrying no sentence or shape.
    ///
    /// Perturbation: keep a `%` not before two hex digits as it stands, in
    /// `prompt_box::strict`, and the sentence `a%QZb` is declared.
    #[test]
    fn the_forms_are_read_strictly() {
        assert_eq!(
            parse_declare(b"key=greeting&sentence=The+first+line.&shape=text"),
            Ok(Typed {
                key: "greeting".into(),
                sentence: "The first line.".into(),
                shape: "text".into(),
            })
        );
        for refused in [
            &b"key=a&sentence=b"[..],
            b"key=a&sentence=b&shape=text&shape=list",
            b"key=a&sentence=b&shape=text&value=1",
            b"key=%FF&sentence=b&shape=text",
            b"key=a&sentence=a%QZb&shape=text",
        ] {
            assert_eq!(parse_declare(refused), Err(NOT_THE_FORM), "{refused:?}");
        }
        assert_eq!(
            parse_entry(b"act=revise&version=2&sentence=s&shape=list"),
            Ok((
                2,
                Asked::Revise {
                    sentence: "s".into(),
                    shape: "list".into()
                }
            ))
        );
        assert_eq!(parse_entry(b"act=retire&version=3"), Ok((3, Asked::Retire)));
        for refused in [
            &b"act=retire&version=0"[..],
            b"act=retire&version=3&sentence=s",
            b"act=revise&version=3&sentence=s",
            b"act=drop&version=3",
            b"act=revise&version=3&sentence=a%QZb&shape=list",
            b"act=retire",
        ] {
            assert_eq!(parse_entry(refused), Err(NOT_THE_FORM), "{refused:?}");
        }
        assert_eq!(
            parse_draft(b"value=%7B%22a%22%3A1%7D&source=file&read=0"),
            Ok(Drafted {
                value: "{\"a\":1}".into(),
                source: PersonSource::File,
                read: 0,
            })
        );
        for refused in [
            &b"value=1&source=typed"[..],
            b"value=1&source=pasted&read=0",
            b"value=1&source=typed&read=-1",
            b"source=typed&read=0",
            b"value=1&source=typed&read=0&act=x",
            b"value=%22a%QZb%22&source=typed&read=0",
        ] {
            assert_eq!(parse_draft(refused), Err(NOT_THE_VALUE_FORM), "{refused:?}");
        }
        assert!(is_entry_id("se-0123456789abcdef"));
        for refused in ["se-0123456789ABCDEF", "sd-0123456789abcdef", "se-0123"] {
            assert!(!is_entry_id(refused), "{refused}");
        }
    }

    /// **A difference past its bound is cut and says so**, and lines both
    /// hold beyond three of a change are elided.
    #[test]
    fn a_difference_is_bounded_and_elides_what_both_hold() {
        let list = |change: usize| {
            let items: Vec<String> = (0..1000)
                .map(|n| {
                    if n == change {
                        "-1".to_owned()
                    } else {
                        n.to_string()
                    }
                })
                .collect();
            format!("[{}]", items.join(","))
        };
        let (lines, cut) = difference(&list(5000), &list(500));
        assert!(cut.is_none());
        assert_eq!(
            lines
                .iter()
                .filter(|l| l.sign == "-" || l.sign == "+")
                .count(),
            2
        );
        assert_eq!(lines.len(), 8, "{lines:?}");
        let (lines, cut) = difference("[1]", &format!("[{}]", vec!["2"; 1000].join(",")));
        assert_eq!(lines.len(), DIFF_LINES);
        assert_eq!(
            cut.as_deref(),
            Some("The difference is cut at its first 400 of 1003 lines.")
        );
    }
}
