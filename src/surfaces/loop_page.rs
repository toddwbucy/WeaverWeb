//! conforms: web-the-wire-file-is-empty-with-no-loop-saved
//! conforms: web-the-prepare-address-answers-the-agents-loop-address
//! conforms: web-the-loop-page-says-a-saved-loop-is-not-on-the-appliance
//! conforms: web-a-wire-file-is-refused-past-its-bound-empty-with-a-nul-or-not-utf8
//! conforms: web-only-an-operator-holder-saves-a-loop
//! conforms: web-a-reload-asks-load-only-after-unload-exits-0
//!
//! **The loop page** (Spec 6.3; the operator's words of 2026-11-25, "The
//! loop page for January is a text editor on the wire file, plus reload"):
//! one page per agent, for every person holding a grant on it, read as
//! every reading page is (`reading::readable`: the identity parsed first,
//! no grant answered exactly as an unknown agent). Reads are not audited.
//!
//! **The wire file** is the agent's stored head, or, where none is saved,
//! empty: Weaver Web carries no default loop (the operator's ruling of
//! 2026-12-08). **One sentence says what a save does not do**:
//! a saved loop is kept here and is not on the appliance until it is
//! installed. **Install and Read back** are `surfaces::loop_install`'s
//! (Spec 7.4), offered here or disabled with the reason. **Which loop ran** is the register row's member,
//! written wherever the tuple is written with a load, from a live load
//! event's `composer` or a `show` answer's (Spec 2.12), never a guess at
//! what the appliance holds now.
//!
//! **A save** (`POST /agents/{agent}/loop`) takes the admin writes' one
//! order (Spec 2.13, 6.3): the form parsed from its raw bytes with no
//! record, the session, the version's `lp-` identity minted, the grant
//! with one refusal record, the agent resolved, the first record, then the
//! store's transaction (`Store::save_loop`). The text enters no record,
//! log line or error.
//!
//! **Reload** (`POST /agents/{agent}/loop/reload`) is today's `unload`
//! then `load`, two of the person's own asks under one admission, run in a
//! task the request cannot cut, as "save point, then unload" runs (Spec
//! 2.14): `load` is asked only where `unload` exits 0. Each ask passes every
//! gate a verb passes and is recorded and audited as one.

use askama::Template;
use axum::Router;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;

use crate::link::listener::{Act, Admission, Asker, Listener, VerbError};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_assembly::assembled_said;
use crate::store::loop_text::{LoopVersion, Saved, WIRE_FILE_MOST, action, digest};
use crate::store::{AgentId, Store};
use crate::surfaces::alerts::Step;
use crate::surfaces::reading::{
    NO_SUCH_AGENT, Seams, fault, live_ceiling, not_found, readable, refusal_status, session_of,
    when,
};

/// **What a save does not do**, beside the stored digest (the Planner's
/// read of 2026-11-26): a save lays nothing, and an install changes no
/// running agent (Spec 7.4), so a reload runs what the appliance holds.
/// **The mark of an object written for version 1 of the loop contract**
/// (the Planner's answers of 2026-12-03 and 2026-12-04): the same words on
/// the objects pane and on the grid's panel, where the object is drawn.
pub const VERSION_1_MARK: &str = "Written for version 1 of the loop contract: a leg names an ask versions 2 and 3 do not have. Assemble refuses it; save a new version of it without that ask.";

/// **The mark of an object written for version 3 of the loop contract**
/// (the Planner's answer of 2026-12-04): Assemble takes it, and an agent
/// whose loop runner is older refuses it at load, which Weaver Web cannot
/// see, so the pane and the panel say so.
pub const VERSION_3_MARK: &str = "Written for version 3 of the loop contract: a leg names write or read. It needs an agent whose loop runner is at weaver-loop/3; an agent on an older carry refuses it at load.";

/// **A card's version mark**: version 1's or version 3's words, or none
/// for a version 2 card.
pub fn version_mark(card: &crate::store::loop_object::Card) -> Option<&'static str> {
    match card.contract_version() {
        1 => Some(VERSION_1_MARK),
        3 => Some(VERSION_3_MARK),
        _ => None,
    }
}

pub const NOT_ON_THE_APPLIANCE: &str = "A saved loop is kept in Weaver Web and is not on the appliance until it is installed. An install changes no running agent: a reload runs the loop the appliance holds, the one the last install laid.";

/// What the pane says where no version is saved.
pub const NO_LOOP_SAVED: &str = "No loop is saved for this agent. Write its wire file below, or build its first loop on the board.";

/// **The bound the save's form is read under** (Spec 6.3): 2 MiB. The
/// largest file the contract admits, in its longest form, is 262,144 line
/// breaks, each one stored byte sent as `%0D%0A`: 1,572,864 bytes of value,
/// with the field names and the largest version beside it. A body past
/// the bound is the framework's 413.
pub const LOOP_FORM_MOST: usize = 2 * 1024 * 1024;

/// The most a version read may be: a Postgres `integer`.
const VERSION_MOST: i64 = i32::MAX as i64;

/// **Today's panes** (Spec 6.3): the wire file, the objects, Install,
/// Read back and Reload, one plain link from the Loop page's grid, which
/// holds `/agents/{agent}/loop` from act J2 and Claude Code's strip from act
/// J4. The forms' routes do not change.
pub const PANES_PATH: &str = "/agents/{agent}/loop/panes";

/// The loop page's routes, merged into the reading surface's.
pub fn routes(seams: Seams) -> Router<Store> {
    let (save_seams, reload_seams) = (seams.clone(), seams.clone());
    let (read_seams, assemble_seams) = (seams.clone(), seams.clone());
    let (panes_seams, sketch_seams) = (seams.clone(), seams.clone());
    let place_seams = seams.clone();
    let (wire_seams, remove_seams, undo_seams) = (seams.clone(), seams.clone(), seams.clone());
    let proposal_seams = seams.clone();
    let (sheet_policy, write_policy) = (seams.policy.clone(), seams.policy.clone());
    // **Install signs gate-con's request** (Spec 8.2): its route stands
    // where the `enrollment` feature does, the server's build.
    #[cfg(feature = "enrollment")]
    let router = {
        let install_seams = seams.clone();
        Router::new().route(
            "/agents/{agent}/loop/install",
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = install_seams.clone();
                    async move {
                        super::loop_install::install(store, &seams, headers, agent, body).await
                    }
                },
            ),
        )
    };
    #[cfg(not(feature = "enrollment"))]
    let router = Router::new();
    router
        .route(
            "/agents/{agent}/loop/read",
            axum::routing::post(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = read_seams.clone();
                    async move { super::loop_install::read(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            super::loop_assemble::ASSEMBLE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = assemble_seams.clone();
                    async move {
                        super::loop_assemble::assemble_and_save(store, &seams, headers, agent, body)
                            .await
                    }
                },
            ),
        )
        .route(
            "/agents/{agent}/loop/reload",
            axum::routing::post(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = reload_seams.clone();
                    async move { reload(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            super::loop_sketch::SKETCHES_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = sketch_seams.clone();
                    async move { super::loop_sketch::save(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::loop_place::PLACE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = place_seams.clone();
                    async move { super::loop_place::place(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::loop_diagram::WIRES_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = wire_seams.clone();
                    async move { super::loop_diagram::add_wire(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::loop_diagram::REMOVE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = remove_seams.clone();
                    async move { super::loop_diagram::remove(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::loop_diagram::UNDO_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = undo_seams.clone();
                    async move { super::loop_diagram::undo(store, &seams, headers, agent, body).await }
                },
            ),
        )
        .route(
            super::loop_diagram::PROPOSAL_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = proposal_seams.clone();
                    async move {
                        super::loop_diagram::act_on_proposal(store, &seams, headers, agent, body)
                            .await
                    }
                },
            ),
        )
        // **The agent page's columns, kept per person** (Spec 6.3, act 3a):
        // the layout's stylesheet and its one write.
        .route(
            super::agent_columns::STYLESHEET_PATH,
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let policy = sheet_policy.clone();
                async move { super::agent_columns::stylesheet(store, policy, headers).await }
            }),
        )
        .route(
            super::agent_columns::WRITE_PATH,
            axum::routing::post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      form: axum::Form<super::agent_columns::ColumnsAsk>| {
                    let policy = write_policy.clone();
                    async move { super::agent_columns::set(store, policy, headers, form).await }
                },
            ),
        )
        .route(
            PANES_PATH,
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = panes_seams.clone();
                    async move { page(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            "/agents/{agent}/loop",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      RawQuery(query): RawQuery| {
                    let seams = seams.clone();
                    async move {
                        // **A table opened wide** (Spec 6.3, act 3a).
                        if let Some(wide) = super::wide::wide_of(query.as_deref()) {
                            return super::wide::page(store, &seams, headers, agent, wide).await;
                        }
                        // **The database open** (Spec 6.3): what the
                        // Prepare state page drew, on the agent page.
                        if super::prepare::database_open(query.as_deref()) {
                            return super::prepare::database(
                                store,
                                &seams,
                                headers,
                                agent,
                                query.as_deref(),
                            )
                            .await;
                        }
                        // **The board** (Spec 6.3, act 2b) where the query
                        // opens it, until act 7; else the ring.
                        if super::ring::board_open(query.as_deref()) {
                            return super::loop_grid::page(store, &seams, headers, agent, query)
                                .await;
                        }
                        super::ring::page(store, &seams, headers, agent, query).await
                    }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      body: Bytes| {
                    let seams = save_seams.clone();
                    async move { save(store, &seams, headers, agent, body).await }
                },
            )
            .layer(DefaultBodyLimit::max(LOOP_FORM_MOST)),
        )
}

/// A number with its thousands grouped by commas, as the refusals say it.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// One form value percent-decoded to its bytes, `+` a space; `None` where
/// a `%` is not followed by two hex digits.
pub(crate) fn percent_decoded(raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            b'+' => out.push(b' '),
            b'%' => {
                // **Two hex digits, each checked**: `from_str_radix` takes a
                // leading sign, so `%+5` would decode as the byte 0x05.
                let hex = raw.get(i + 1..i + 3)?;
                if !hex.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                let hex = std::str::from_utf8(hex).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    Some(out)
}

/// What the form must hold, sent by any client.
pub const NOT_THE_FORM: &str =
    "The form is not the loop page's: it carries the text and the version once each.";
/// A carriage return that is not part of a line break.
pub const CARRIAGE_RETURN: &str =
    "The file holds a carriage return that is not part of a line break.";
/// The version's refusal.
pub const NOT_A_VERSION: &str = "The version is not a whole number of at most 2,147,483,647.";

/// **The save's form, parsed with no record** (Spec 6.3): from the raw
/// bytes, each value percent-decoded and then read as UTF-8 strictly, never
/// lossily; each CRLF stored as LF; the text refused empty, past 262,144
/// bytes, holding a NUL or not UTF-8; the version a whole number of at
/// most 2^31 - 1. Each refusal is one sentence.
pub fn parse_save(body: &[u8]) -> Result<(String, i32), String> {
    let (mut text, mut version) = (None, None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let slot = match name {
            b"text" => &mut text,
            b"version" => &mut version,
            _ => return Err(NOT_THE_FORM.to_owned()),
        };
        if slot.is_some() {
            return Err(NOT_THE_FORM.to_owned());
        }
        *slot = Some(percent_decoded(value).ok_or_else(|| NOT_THE_FORM.to_owned())?);
    }
    let (Some(text), Some(version)) = (text, version) else {
        return Err(NOT_THE_FORM.to_owned());
    };
    let version = version_of(&version)?;
    Ok((judged(text)?, version))
}

/// **A version read**, as a form carries it: a whole number of at most
/// 2^31 - 1, or the version's refusal.
pub(crate) fn version_of(raw: &[u8]) -> Result<i32, String> {
    std::str::from_utf8(raw)
        .ok()
        .filter(|v| !v.is_empty() && v.len() <= 10 && v.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|v| *v <= VERSION_MOST)
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| NOT_A_VERSION.to_owned())
}

/// **A wire file judged as a save judges it** (Spec 6.3, 7.4): read as
/// UTF-8 strictly, never lossily; each CRLF stored as LF; refused empty,
/// past 262,144 bytes, holding a NUL, or holding a carriage return left
/// after the fold. A save's text and a draft of Claude Code's are judged
/// here alike. Each refusal is one sentence.
pub fn judged(raw: Vec<u8>) -> Result<String, String> {
    judged_as(raw, WIRE_FILE_MOST, "a wire file")
}

/// **[`judged`], under another bound**: an object's test is judged as a
/// wire file is, within a draft file's 1 MiB (Spec 6.3), its bound named
/// as `kind`'s.
pub fn judged_as(raw: Vec<u8>, most: usize, kind: &str) -> Result<String, String> {
    let text = String::from_utf8(raw).map_err(|_| "The file is not UTF-8.".to_owned())?;
    let text = text.replace("\r\n", "\n");
    if text.is_empty() {
        return Err("The file is empty.".to_owned());
    }
    if text.len() > most {
        return Err(format!(
            "The file is {} bytes; {kind} is at most {}.",
            grouped(text.len()),
            grouped(most)
        ));
    }
    if text.contains('\0') {
        return Err("The file holds a NUL byte.".to_owned());
    }
    // **A carriage return left after the fold is refused, never folded**
    // (the Planner's decision of 2026-11-26): a browser's parser turns a
    // lone one into a line feed in the textarea, so a save with no edit
    // would change the digest.
    if text.contains('\r') {
        return Err(CARRIAGE_RETURN.to_owned());
    }
    Ok(text)
}

/// **A save, ready for its task**: every step before the first record
/// passed (Spec 2.13, 6.3), for the board's wire file and the cycle page's
/// loop editor alike (Spec 6.5, act c).
pub(crate) struct Ready {
    pub(crate) id: AgentId,
    pub(crate) session: super::gate::Session,
    pub(crate) loop_id: String,
    pub(crate) text: String,
    pub(crate) read: i32,
}

/// **A save's steps before its first record**, in the admin writes' one
/// order (Spec 2.13): the identity's shape, then the form, parsed with no
/// record, then the session, then the grant, each refusal one record, then
/// the agent resolved. Each answer it refuses with is the request's.
pub(crate) async fn ready(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    body: &[u8],
) -> Result<Ready, Response> {
    if !is_agent_id(agent) {
        return Err((
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response());
    }
    let (text, read) = match parse_save(body) {
        Ok(parsed) => parsed,
        Err(why) => return Err((StatusCode::BAD_REQUEST, why).into_response()),
    };
    let id: AgentId = agent.parse().map_err(|e| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, &seams.policy, headers).await?;
    let loop_id = store.mint_key("lp").await.map_err(fault)?;
    let said = action(&digest(&text), text.len());
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    // **The grant, before the agent is resolved**: no grant answers as an
    // unknown agent, a grant without `operator` is 403, each one refusal
    // record, so the page is no oracle.
    let roles = store
        .roles_on(&session.person_id, &id)
        .await
        .map_err(fault)?;
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent saves its loop",
        ))
    } else {
        None
    };
    if let Some((status, why)) = refused {
        return Err(
            match store
                .audit_refusal(principal, Target::Loop(&loop_id), &said, why)
                .await
            {
                Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
                Ok(_) => (status, why).into_response(),
                Err(e) => fault(e.context("the refusal could not be recorded")),
            },
        );
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    }
    Ok(Ready {
        id,
        session,
        loop_id,
        text,
        read,
    })
}

/// **A save's first record and its write**, the task's two steps: the
/// first record written, then the version saved over the head read.
pub(crate) async fn first_and_save(
    store: &Store,
    ready: &Ready,
) -> Result<(String, anyhow::Result<Saved>), Response> {
    let first = store
        .loop_save_first(&ready.session.person_id, &ready.loop_id, &ready.text)
        .await
        .map_err(|e| fault(e.context("the first record could not be written")))?;
    let landed = store
        .save_loop(
            ready.session.session_id,
            &ready.session.person_id,
            &ready.id,
            ready.read,
            &ready.loop_id,
            &ready.text,
            &first,
        )
        .await;
    Ok((first, landed))
}

/// **A save**, in the admin writes' one order (Spec 2.13, 6.3).
async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    let ready = match ready(&store, seams, &headers, &agent, &body).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    // **From its first record to its outcome in a task the request cannot
    // cut, bounded until its COMMIT is sent** (Spec 2.13), as an admin's
    // write and a draft's save run: a closed tab leaves no first record
    // without its outcome, and a save still short of its COMMIT at the
    // silence bound is never made, the request answered so.
    super::admin::step_four(&seams.policy, async move {
        let (first, landed) = match first_and_save(&store, &ready).await {
            Ok(done) => done,
            Err(answer) => return answer,
        };
        landed_answer(&store, &agent, &first, landed).await
    })
    .await
}

/// **A save's answer from how it landed**, for a save of the form and a
/// draft's alike: the page again where it landed; a `failed` outcome and
/// the refusal where the authority went or the head moved; and **no
/// outcome where the commit's fate is unknown** (Spec 2.13).
pub(crate) async fn landed_answer(
    store: &Store,
    agent: &str,
    first: &str,
    landed: anyhow::Result<Saved>,
) -> Response {
    let unknown = crate::store::commit::outcome_unknown(&landed);
    match landed {
        Ok(Saved::Done { .. }) => (
            StatusCode::SEE_OTHER,
            [(header::LOCATION, super::ring::board_href(agent))],
        )
            .into_response(),
        Ok(Saved::AuthorityGone) => {
            let _ = store.audit_outcome(first, false).await;
            (
                StatusCode::FORBIDDEN,
                "your session or your operator grant ended before the save",
            )
                .into_response()
        }
        Ok(Saved::Stale) => {
            let _ = store.audit_outcome(first, false).await;
            (
                StatusCode::CONFLICT,
                "A newer version was saved since you read the loop; read it again. Nothing was saved.",
            )
                .into_response()
        }
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(first, false).await;
            }
            fault(e)
        }
    }
}

#[derive(Template)]
#[template(path = "agent_loop.html")]
struct LoopPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    label: String,
    roles: String,
    head: Option<HeadView>,
    /// The person holds `operator` on the agent: the wire file is a form.
    operator: bool,
    /// The version read, 0 where none is saved: the form's.
    version: i32,
    text: String,
    /// The reload pane: offered, or disabled with its reason.
    reload: ReloadView,
    /// The Install pane, and the saved version it lays.
    install: super::loop_install::AskView,
    install_loop: String,
    /// The Read back pane.
    read_back: super::loop_install::AskView,
    /// The From a draft pane, drawn where Claude Code's switch is on:
    /// offered, or its reason.
    drafts: bool,
    draft: super::loop_install::AskView,
    no_loop_saved: &'static str,
    not_on_the_appliance: &'static str,
    ran: String,
    ran_at: String,
    /// The object versions the loop that ran was assembled from, said, or
    /// empty.
    ran_from: String,
    /// The object versions the saved head was assembled from, said, or
    /// empty where it was saved as text.
    head_from: String,
    /// The objects pane (C4): each object's head, its card and its tests.
    objects: Vec<ObjectRow>,
    /// The names the Assemble form starts with: the head's assembly's, or
    /// every object's.
    order: String,
}

/// **An object's head, as the objects pane shows it** (Spec 6.3).
struct ObjectRow {
    object_id: String,
    name: String,
    version: i32,
    symbol: &'static str,
    from: String,
    to: String,
    /// Each leg as `condition | verb | noun | ask | keeps entry`.
    legs: Vec<String>,
    sha256: String,
    /// Its last test and its last pass, said.
    tested: String,
    passed: bool,
    /// **Written for version 1 or version 3 of the loop contract**: a leg
    /// names an ask version 2 does not have. Assemble refuses version 1
    /// and takes version 3, and the pane says which (the Planner's answers
    /// of 2026-12-03 and 2026-12-04; nothing is migrated): the mark
    /// ([`version_mark`]) where it is, else none.
    version_mark: Option<&'static str>,
}

/// **An object's tests, said**: its last pass, and its last test where
/// that is not a pass, each with its Python and its time (Spec 6.3). The
/// last test is the pass where it passed, whatever its time, since two
/// tests can share a millisecond.
pub fn tested_said(
    last: Option<&crate::store::loop_object::Tested>,
    passed: Option<&crate::store::loop_object::Tested>,
) -> String {
    match (last, passed) {
        (None, _) => "Never tested.".to_owned(),
        (Some(last), Some(pass)) if last.state == "passed" => {
            format!("Passed under Python {}, {}.", pass.python, when(pass.at))
        }
        (Some(last), Some(pass)) => format!(
            "Last test {} under Python {}, {}; last passed under Python {}, {}.",
            last.state,
            last.python,
            when(last.at),
            pass.python,
            when(pass.at)
        ),
        (Some(last), None) => format!(
            "Last test {} under Python {}, {}; never passed.",
            last.state,
            last.python,
            when(last.at)
        ),
    }
}

/// **The reload pane** (Spec 6.3): offered where the person holds
/// `operator`, their grants carry `unload` and `load`, and the live
/// connection's ceiling grants both; otherwise disabled with the reason,
/// since a page offers or disables a verb and never hides one. Presentation
/// alone: each ask checks everything again.
pub(crate) struct ReloadView {
    pub(crate) offered: bool,
    pub(crate) reason: &'static str,
}

/// **The reload pane's offer**, by the first condition that fails, for
/// today's panes and the Loop page's Apply and reload alike.
pub(crate) fn reload_view(
    operator: bool,
    granted: &std::collections::BTreeSet<String>,
    row: &crate::link::register::Agent,
) -> ReloadView {
    let ceiling = live_ceiling(row);
    let reason = if !operator {
        RELOAD_NOT_OPERATOR
    } else if !(granted.contains("unload") && granted.contains("load")) {
        RELOAD_NOT_GRANTED
    } else if !row.admin.connected {
        RELOAD_NOT_CONNECTED
    } else if !["unload", "load"]
        .iter()
        .all(|v| ceiling.iter().any(|c| c == v))
    {
        RELOAD_NOT_CEILING
    } else {
        ""
    };
    ReloadView {
        offered: reason.is_empty(),
        reason,
    }
}

/// Why reload is not offered, by the first condition that fails.
pub const RELOAD_NOT_OPERATOR: &str = "Reload is for a person holding operator on the agent.";
/// Why reload is not offered: the grants.
pub const RELOAD_NOT_GRANTED: &str = "Your grants on this agent do not carry both unload and load.";
/// Why reload is not offered: no connection.
pub const RELOAD_NOT_CONNECTED: &str = "admin-con is not connected, so no verb can be asked.";
/// Why reload is not offered: the ceiling.
pub const RELOAD_NOT_CEILING: &str =
    "The connection's ceiling does not grant both unload and load.";

/// The stored head as the pane says it.
struct HeadView {
    version: i32,
    bytes: i32,
    sha256: String,
    saved_by: String,
    saved_at: String,
}

/// **Which loop ran, said** (Spec 6.3): from the row's member and its
/// date's presence, and the saved version whose digest it names.
pub fn ran_said(member: Option<&str>, landed: bool, version: Option<i32>) -> String {
    match (member, landed) {
        (None, false) => "No load event is recorded for this agent.".to_owned(),
        (None, true) => "The last load named no loop this page reads.".to_owned(),
        (Some("compiled"), _) => "The compiled loop ran at the last load.".to_owned(),
        (Some(sha256), _) => match version {
            Some(n) => {
                format!("The wires ran at the last load, sha256 {sha256}, the saved version {n}.")
            }
            None => format!(
                "The wires ran at the last load, sha256 {sha256}, a digest no saved version here has."
            ),
        },
    }
}

/// A draft's save without `operator` on the agent.
pub const DRAFT_NOT_OPERATOR: &str =
    "Saving a draft as the loop is for a person holding operator on the agent.";
/// A draft's save without the admin grant Claude Code's asks take.
pub const DRAFT_NOT_ADMIN: &str =
    "Reading a draft of Claude Code's is for a person holding the admin grant.";

/// **The From a draft pane** (Spec 7.4): offered to a person holding
/// `operator` on the agent, which a save takes, and the admin grant, which
/// Claude Code's `read` takes; else the first of the two it lacks.
pub fn draft_view(operator: bool, admin: bool) -> super::loop_install::AskView {
    let reason = if !operator {
        DRAFT_NOT_OPERATOR
    } else if !admin {
        DRAFT_NOT_ADMIN
    } else {
        ""
    };
    super::loop_install::AskView {
        offered: reason.is_empty(),
        reason,
    }
}

async fn page(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let (session, id, roles) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    };
    let (head, ran, ran_at, ran_from) = match read_loop(&store, &id).await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let (objects, order, head_from) = match read_objects(&store, &id, head.as_ref()).await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    let granted = match store.verbs_on(&session.person_id, &id).await {
        Ok(granted) => granted,
        Err(e) => return fault(e),
    };
    let ceiling = live_ceiling(&row);
    let operator = roles.iter().any(|r| r == "operator");
    let reload = reload_view(operator, &granted, &row);
    let text = head.as_ref().map(|h| h.text.clone()).unwrap_or_default();
    let version = head.as_ref().map(|h| h.version).unwrap_or(0);
    let (install, read_back) = super::loop_install::views(
        &granted,
        head.is_some(),
        seams.asker.takes_loops(&id),
        &ceiling,
    );
    let install_loop = head.as_ref().map(|h| h.loop_id.clone()).unwrap_or_default();
    let draft = draft_view(operator, admin);
    let page = LoopPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        label: format!("{}/{}", row.r#box, row.name),
        operator,
        reload,
        install,
        install_loop,
        read_back,
        // **The From a draft pane wherever the drafts' paths stand** (the
        // operator's ruling 2 of 2026-12-12), its route mounted with them.
        drafts: matches!(seams.cfg.drafts_sockets(), Ok(Some(_))),
        draft,
        version,
        roles: roles.join(", "),
        head: head.map(|h| HeadView {
            version: h.version,
            bytes: h.bytes,
            sha256: h.sha256,
            saved_by: h.saved_by,
            saved_at: when(h.saved_at),
        }),
        text,
        no_loop_saved: NO_LOOP_SAVED,
        not_on_the_appliance: NOT_ON_THE_APPLIANCE,
        ran,
        ran_at,
        ran_from,
        head_from,
        objects,
        order,
    };
    match page.render() {
        Ok(html) => Html(html).into_response(),
        Err(e) => fault(e),
    }
}

/// The head, and which loop ran said with its date.
async fn read_loop(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<(Option<LoopVersion>, String, String, String)> {
    let head = store.loop_head(id).await?;
    let (member, at) = store.loop_ran(id).await?;
    let (version, ran_from) = match member.as_deref() {
        Some(sha256) if sha256 != "compiled" => (
            store.loop_version_of(id, sha256).await?,
            store
                .assembled_from(id, sha256)
                .await?
                .map(|o| assembled_said(&o))
                .unwrap_or_default(),
        ),
        _ => (None, String::new()),
    };
    let ran = ran_said(member.as_deref(), at.is_some(), version);
    Ok((head, ran, at.map(when).unwrap_or_default(), ran_from))
}

/// **The objects pane's rows, and the order the Assemble form starts
/// with** (Spec 6.3): every object's head with its tests; the names of the
/// saved head's assembly where it has one, else every object's by name.
async fn read_objects(
    store: &Store,
    id: &AgentId,
    head: Option<&LoopVersion>,
) -> anyhow::Result<(Vec<ObjectRow>, String, String)> {
    let heads = store.object_head_cards(id).await?;
    let mut rows = Vec::with_capacity(heads.len());
    for h in &heads {
        let (last, passed) = store.object_tested(&h.object_id).await?;
        rows.push(ObjectRow {
            object_id: h.object_id.clone(),
            name: h.name.clone(),
            version: h.version,
            symbol: h.card.symbol.word(),
            from: h.card.from.clone(),
            to: h.card.to.clone(),
            legs: h
                .card
                .legs
                .iter()
                .map(|l| {
                    format!(
                        "{} | {} | {} | {} | {}",
                        l.when, l.verb, l.noun, l.ask, l.keeps
                    )
                })
                .collect(),
            sha256: h.sha256.clone(),
            tested: tested_said(last.as_ref(), passed.as_ref()),
            passed: passed.is_some(),
            version_mark: version_mark(&h.card),
        });
    }
    let made = match head {
        Some(head) => store.assembled_from(id, &head.sha256).await?,
        None => None,
    };
    let head_from = made.as_ref().map(|o| assembled_said(o)).unwrap_or_default();
    let order = match made {
        Some(objects) => objects
            .into_iter()
            .map(|(_, name, _)| name)
            .collect::<Vec<_>>()
            .join("\n"),
        None => heads
            .iter()
            .map(|h| h.name.as_str())
            .collect::<Vec<_>>()
            .join("\n"),
    };
    Ok((rows, order, head_from))
}

/// **A reload's steps as a page** (Spec 6.3): each step's ask and how it
/// was answered, or that the reload runs on past the page's wait.
#[derive(Template)]
#[template(path = "loop_reload.html")]
struct ReloadPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent_id: String,
    steps: Vec<Step>,
    pending: bool,
}

/// What admin answered, as a step says it: its answer, or its refusal in
/// its words, its kind and each member as it came
/// ([`super::loop_install::in_its_words`]), so a `load` refused
/// `ConfigInvalid` names what to fix.
fn answer_said(outcome: &crate::link::frames::VerbOutcome) -> String {
    if outcome.exit_code == Some(0) {
        return "admin's answer".to_owned();
    }
    format!(
        "admin's refusal, in its words: {}",
        super::loop_install::in_its_words(outcome)
    )
}

/// **The reload, `unload` then `load`** (Spec 6.3), run in the task the
/// request detaches: `unload` asked as the person's, then `load` **only
/// where `unload` exits 0**; any other answer, a refusal or no answer, ends
/// the reload with no `load`. The one admission is held across both asks.
pub async fn unload_then_load(
    listener: Listener,
    admission: Admission,
    asker: Asker,
    agent: AgentId,
) -> Vec<Step> {
    let mut steps = Vec::new();
    let (admission, asked) = listener
        .ask_under(admission, &asker, &agent, Act::Verb("unload".into()))
        .await;
    let (first, answered) = match asked {
        Ok(enqueued) => {
            let first = enqueued.first.clone();
            (first, enqueued.answer().await)
        }
        Err(refused) => {
            steps.push(Step {
                verb: "unload".into(),
                first: String::new(),
                status: format!("not asked: {refused}"),
                refused: Some(refused),
            });
            return steps;
        }
    };
    let unloaded = matches!(&answered, Ok(outcome) if outcome.exit_code == Some(0));
    let unload_first = first.clone();
    steps.push(Step {
        verb: "unload".into(),
        first,
        status: match &answered {
            Ok(outcome) if unloaded => answer_said(outcome),
            Ok(outcome) => format!("{}; no load sent", answer_said(outcome)),
            Err(e) => format!("{e}; no load sent"),
        },
        refused: None,
    });
    if !unloaded {
        return steps;
    }
    let Some(admission) = admission else {
        let refused = VerbError::Server("the unload's ask ended abnormally".into());
        half_done(&listener, &asker, &agent, &unload_first, &refused);
        steps.push(Step {
            verb: "load".into(),
            first: String::new(),
            status: format!("not asked: {refused}"),
            refused: Some(refused),
        });
        return steps;
    };
    let (_admission, asked, door_raised) = listener
        .ask_under_raising(admission, &asker, &agent, Act::Verb("load".into()))
        .await;
    // **The agent stands unloaded with no load sent**: an alert, unless the
    // door raised one for this refusal, or a `load` of the person's is
    // already under way (Spec 2.14, 6.3).
    if let Err(refused) = &asked
        && !door_raised
        && !matches!(refused, VerbError::AlreadyAsked { .. })
    {
        half_done(&listener, &asker, &agent, &unload_first, refused);
    }
    steps.push(match asked {
        Ok(enqueued) => {
            let first = enqueued.first.clone();
            Step {
                verb: "load".into(),
                first,
                status: match enqueued.answer().await {
                    Ok(outcome) => answer_said(&outcome),
                    Err(e) => e.to_string(),
                },
                refused: None,
            }
        }
        Err(refused) => Step {
            verb: "load".into(),
            first: String::new(),
            status: format!("not asked: {refused}"),
            refused: Some(refused),
        },
    });
    steps
}

/// **A reload left half done raises an alert** (Spec 2.14, 6.3): the
/// `unload` exited 0 and no `load` was sent, so the agent stands unloaded.
/// Its summary names the reason the load was not sent.
fn half_done(
    listener: &Listener,
    asker: &Asker,
    agent: &AgentId,
    unload_first: &str,
    refused: &VerbError,
) {
    listener.alerts().raise(crate::alerting::Failure {
        raise: crate::store::alerts::Raise {
            agent: agent.clone(),
            kind: crate::store::alerts::AlertKind::Failed,
            subject: "reload".into(),
            summary: format!("the reload unloaded the agent and the load was not sent: {refused}"),
            detail: String::new(),
            first: Some(unload_first.to_owned()),
            options: Vec::new(),
            source: "server",
            once: false,
        },
        plane: "admin",
        principal: asker.person_id.clone(),
        outcome: "failed",
        reason: serde_json::json!({ "load_not_sent": refused.to_string() }),
    });
}

/// The refusals' words and their action, the reload's own records.
const RELOAD_ACTION: &str = "loop reload";
/// A reload by a person holding no grant on the agent.
const RELOAD_NO_GRANT: &str = "no grant on the agent";
/// A reload by a person whose grants hold no `operator`.
const RELOAD_NO_OPERATOR: &str = "only a person holding operator on the agent reloads it";

/// **A reload** (Spec 6.3): the identity parsed, the session, the
/// admission (shed: 503, no record), then the role, decision 6 of the
/// loop page's brief: no grant answered as an unknown agent (404), no
/// `operator` refused (403), each with one refusal record naming the agent
/// with the action `loop reload`, before any frame leaves; then the two
/// asks in a task the request cannot cut. The page shows each step, or that
/// the reload runs on past the silence bound (202).
async fn reload(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let Some(admission) = seams.asker.admit_ask(&session.person_id) else {
        return (StatusCode::SERVICE_UNAVAILABLE, VerbError::Shed.to_string()).into_response();
    };
    let roles = match store.roles_on(&session.person_id, &id).await {
        Ok(roles) => roles,
        Err(e) => return fault(e),
    };
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, RELOAD_NO_GRANT))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((StatusCode::FORBIDDEN, RELOAD_NO_OPERATOR))
    } else {
        None
    };
    if let Some((status, why)) = refused {
        let principal = Principal::Person {
            person_id: &session.person_id,
            method: PersonMethod::Session,
        };
        return match store
            .audit_refusal(principal, Target::Agent(id.as_str()), RELOAD_ACTION, why)
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        };
    }
    let asker = Asker {
        session_id: session.session_id,
        person_id: session.person_id.clone(),
        hooks: None,
    };
    let (listener, task_agent) = (seams.asker.clone(), id.clone());
    let sequence =
        tokio::spawn(async move { unload_then_load(listener, admission, asker, task_agent).await });
    // **A refusal at its own status** (Spec 2.8): the reload stops at its
    // first refusal, so the steps carry at most one; no grant answers as an
    // unknown agent. **A step asked before the refusal is drawn**, at the
    // refusal's status, 500 included, so the page never hides an unload
    // that ran; a 500 with nothing asked before it is a fault. admin's own
    // refusal is an asked verb answering, 200.
    let (status, steps, pending) = match tokio::time::timeout(seams.asker.silence(), sequence).await
    {
        Ok(Ok(steps)) => match steps.iter().find_map(|s| s.refused.as_ref()) {
            None => (StatusCode::OK, steps, false),
            Some(refusal) => match refusal_status(refusal) {
                StatusCode::NOT_FOUND => {
                    return (StatusCode::NOT_FOUND, NO_SUCH_AGENT).into_response();
                }
                StatusCode::INTERNAL_SERVER_ERROR if !steps.iter().any(|s| s.refused.is_none()) => {
                    return fault(anyhow::anyhow!("a reload's step was not asked: {refusal}"));
                }
                status => (status, steps, false),
            },
        },
        Ok(Err(e)) => return fault(anyhow::anyhow!("the reload's task ended: {e}")),
        Err(_) => (StatusCode::ACCEPTED, Vec::new(), true),
    };
    let (admin, chrome) = match (
        store.is_admin(&session.person_id).await,
        super::Chrome::for_agent(&store, &session.person_id, &agent).await,
    ) {
        (Ok(admin), Ok(chrome)) => (admin, chrome),
        (Err(e), _) | (_, Err(e)) => return fault(e),
    };
    match (ReloadPage {
        here: "agents",
        who: session.name,
        admin,
        chrome,
        agent_id: agent,
        steps,
        pending,
    })
    .render()
    {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}
