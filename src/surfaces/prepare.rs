//! conforms: web-the-prepared-state-is-kept-in-weaver-web
//!
//! **The Prepare state page** (Spec 6.4; the operator's ruling of
//! 2026-12-10: an agent's path is pairing, then Prepare state, then the
//! loop). `GET /agents/{agent}/prepare` carries three panes for every person
//! holding a grant on the agent, read as every reading page is, no grant
//! answered exactly as an unknown agent:
//!
//! - **The system prompt box**, moved whole from the Loop page with its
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
//! - **Seed**, whose wire is WeaverAgent's widened seed and is built on its
//!   merged text alone: this version offers no button and says why, and
//!   says beside it that a seed replaces all of the agent's state.

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};

use crate::state_value::{ENTRIES_MOST, Shape, check_key, written};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::Author;
use crate::store::state::{
    DECLARE, Draft, Entry, NOT_A_SENTENCE, RETIRE, REVISE, Revision, WRITE_LINE, Wrote,
    sentence_fits,
};
use crate::store::{AgentId, Store};
use crate::surfaces::prompt_box::{strict, version_of};
use crate::surfaces::reading::{Seams, fault, not_found, readable, session_of};
use crate::surfaces::setup::{RailStep, prepare_rail};

/// The page's address.
pub const PAGE_PATH: &str = "/agents/{agent}/prepare";
/// Declaring an entry's address.
pub const DECLARE_PATH: &str = "/agents/{agent}/prepare/entries";
/// Revising or retiring an entry's address.
pub const ENTRY_PATH: &str = "/agents/{agent}/prepare/entries/{entry}";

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
/// Why Seed is not offered in this version.
pub const SEED_NOT_YET: &str = "Seed waits for the agent's widened seed.";
/// A write's outcome where the page could not be read again after it.
pub const NOT_READ_AGAIN: &str = "The entries could not be read again; read the page again.";

/// The page's routes and the system prompt box's, merged into the reading
/// surface's.
pub fn routes(seams: Seams) -> Router<Store> {
    let (page_seams, declare_seams, entry_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (prompt_seams, seed_seams, restore_seams) = (seams.clone(), seams.clone(), seams.clone());
    let prompt_save_seams = seams;
    Router::new()
        .route(
            PAGE_PATH,
            axum::routing::get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = page_seams.clone();
                    async move { page(store, &seams, headers, agent).await }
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

/// **The fields of a form**, each named in `names` and given at most once,
/// decoded strictly; any other field, or one given twice, refuses the form.
fn fields<const N: usize>(body: &[u8], names: [&str; N]) -> Option<[Option<String>; N]> {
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
}

/// **One declared entry as its box draws it.**
struct Row {
    entry_id: String,
    version: i64,
    key: String,
    sentence: String,
    shape: &'static str,
    saved_said: String,
    head_said: String,
    /// Where the head is not of the entry's shape, that sentence.
    misfit: Option<String>,
    /// A write's outcome on this entry.
    said: Option<String>,
    /// The revise form's sentence, shape and version: the entry's own, or
    /// a refused revision's as typed with the version it was read at.
    form_sentence: String,
    form_shape: String,
    form_version: i64,
}

/// **The entries' box.**
struct EntriesView {
    agent_id: String,
    rows: Vec<Row>,
    count_said: String,
    may_write: bool,
    observer_said: &'static str,
    declare_offered: bool,
    declare_why: String,
    outcome: Option<String>,
    typed: Typed,
    shapes: Vec<&'static str>,
    none_declared: &'static str,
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
    seed_replaces: &'static str,
    seed_why: &'static str,
    e: EntriesView,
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
fn author_words(author: Author) -> String {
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
    let mut rows = Vec::with_capacity(entries.len());
    for entry in &entries {
        let head = store.state_draft_head(&entry.entry_id).await?;
        let (head_said, misfit) = head_of(entry, head.as_ref());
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
        });
    }
    let full = entries.len() >= ENTRIES_MOST;
    let top = said.at.is_none().then_some(said.outcome).flatten();
    Ok(EntriesView {
        agent_id: agent.to_owned(),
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
    })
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
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **The page read** (`GET`).
pub async fn page(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    answered(
        &store,
        seams,
        &headers,
        &agent,
        StatusCode::OK,
        Said::default(),
    )
    .await
}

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
    let wrote = said.outcome.clone();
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
    let e = match entries_view(store, agent, &reader, said).await {
        Ok(e) => e,
        Err(e) => return not_read(status, wrote, e),
    };
    if headers.contains_key("hx-request") {
        return finished(status, Fragment { e }.render());
    }
    let read = async {
        let admin = store.is_admin(&reader.person).await?;
        let chrome = super::Chrome::of(store, &reader.person).await?;
        // **The rail shows the setup as it stands now**, for an admin, as
        // the Loop page's does.
        let setup = if admin {
            store.setup_of_agent(reader.id.as_str()).await?
        } else {
            None
        };
        Ok::<_, anyhow::Error>((admin, chrome, setup))
    };
    let (admin, chrome, setup) = match read.await {
        Ok(read) => read,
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
            steps: setup.as_ref().map(prepare_rail).unwrap_or_default(),
            seed_replaces: SEED_REPLACES,
            seed_why: SEED_NOT_YET,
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
/// refusal record naming the entry's identity.
async fn granted(
    store: &Store,
    person: &str,
    id: &AgentId,
    entry_id: &str,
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
        match store
            .audit_refusal(principal, Target::StateEntry(entry_id), action, why)
            .await
        {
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
    if let Err(answer) = granted(&store, &session.person_id, &id, &entry_id, DECLARE).await {
        return answer;
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    let step_store = store.clone();
    let key = typed.key.clone();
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
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, said).await
}

/// **A write's outcome, its refusals' records closed**: `said` maps each
/// outcome the write may answer to its status, its words and whether what
/// was typed is kept; the session's or grant's end answers 403 and any
/// other a fault. A refused write's first record is answered as failed.
async fn written_or_refused(
    store: &Store,
    first: &str,
    wrote: anyhow::Result<Wrote>,
    said: impl Fn(&Wrote) -> Option<(StatusCode, String, bool)>,
) -> Result<(StatusCode, String, bool), Response> {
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
    if let Err(answer) = granted(&store, &session.person_id, &id, &entry_id, action).await {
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
                format!(
                    "Retired {key}: it leaves the page and the seed, and its key is free for a new entry."
                ),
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
        at: (!gone).then_some(entry_id),
        revising,
        ..Said::default()
    };
    answered(&store, seams, &headers, &agent, status, said).await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The forms are read strictly**: each field once, no other field, a
    /// version from 1, a retirement carrying no sentence or shape.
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
            b"act=retire",
        ] {
            assert_eq!(parse_entry(refused), Err(NOT_THE_FORM), "{refused:?}");
        }
        assert!(is_entry_id("se-0123456789abcdef"));
        for refused in ["se-0123456789ABCDEF", "sd-0123456789abcdef", "se-0123"] {
            assert!(!is_entry_id(refused), "{refused}");
        }
    }
}
