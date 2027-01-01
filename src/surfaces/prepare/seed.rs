//! conforms: web-the-state-is-seeded-at-version-6
//!
//! **Seed on the Prepare state page** (Spec 6.4, 7.5; the operator's ruling
//! of 2026-12-10 and the operator contract's section 8.14, version 6): one
//! button, the person's alone, offered only where every condition holds and
//! each refusal said in its first failing condition. It sends the system
//! prompt's latest saved version and every live entry's head, in the order
//! first declared, as one held ask (`Act::SeedState`), and keeps the
//! answer's save point beside the seed's record. **A seed over the frame's
//! bound is refused before it is sent, and said**, with the frame's length
//! beside Seed. No path from Claude Code reaches it: the route is a person's
//! form under the session gate, and weaver-claude's asks carry no seed.

use std::collections::BTreeSet;

use askama::Template;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::link::listener::{Act, Listener};
use crate::link::state_seed::{SeedUnfit, StateSeed};
use crate::state_value::{SEED_FRAME_BOUND, written};
use crate::store::state::{Draft, Entry};
use crate::store::{AgentId, Store};
use crate::surfaces::ask::{Admitted, admitted, written as said_of};
use crate::surfaces::prompt_box::{WRITE_PENDING, said_in_place, unfit_said};
use crate::surfaces::reading::{Seams, fault, live_ceiling};

/// Seed's address.
pub const SEED_PATH: &str = "/agents/{agent}/prepare/seed";
/// The action a seed's refusal record names where the person holds no
/// grant on the agent.
pub const SEED_ACTION: &str = "state seed";
/// The seed form refused.
pub const NOT_THE_SEED_FORM: &str =
    "The form is not Seed's: it names the prompt's version and the seed's digest, once each.";
/// The prompt or an entry moved since the page was read.
pub const SEED_STALE: &str = "The system prompt or an entry changed since the page was read; read the page again and seed what it shows.";
/// A seed sent and not answered.
pub const SEED_NOT_CONFIRMED: &str =
    "The seed was not confirmed: admin may have seeded the state with no answer of it read here";

/// **Seed's reasons, the first condition that fails**, each short enough
/// to stand beside the button.
pub mod why {
    pub use crate::surfaces::prompt_box::why::{
        IN_TRANSITION, LAID, NOT_CONNECTED, NOT_READ, NOT_UNLOADED, SEED_NOT_CEILING,
        SEED_NOT_GRANTED,
    };
    /// The agent takes Install state, and none with no schema laid.
    pub const LAY_FIRST: &str = "Lay a schema, then Install state.";
    /// admin-con's service speaks no version 6.
    pub const BEFORE_SIX: &str = "The appliance's admin is older.";
    /// No version of the system prompt is saved.
    pub const NO_PROMPT: &str = "No system prompt is saved yet.";
    /// A live entry has no value saved.
    pub const NO_VALUE: &str = "An entry has no value yet.";
    /// A live entry's head is not of its shape.
    pub const MISFIT: &str = "A value is not of its shape.";
    /// A change Claude Code made is held for a person's confirm.
    pub const HELD: &str = "A change is held for a confirm.";
    /// The frame passes its bound.
    pub const PAST_BOUND: &str = "The seed passes 262,144 bytes.";
    /// The frame read back is refused.
    pub const REFUSED: &str = "The seed's frame is refused.";
    /// A schema is laid and Install state is switched off (Spec 7.9): a
    /// seed replaces all of state, the tables' rows among it.
    pub const LAID_SWITCHED_OFF: &str = "A schema is laid, and Install state is switched off.";
}

/// **Whether the agent's connection carries Seed, or why not** (Spec 7.5):
/// the grant carrying `seed`, admin-con connected and having stated `seed`
/// (`takes`, `None` where it is not connected) and no `move` (`moves`), its
/// ceiling carrying `seed`, and the agent unloaded and not in transition.
/// Presentation alone: the ask checks everything again, and the agent judges
/// last.
///
/// **An agent that takes Install state is sent no seed** (Spec 6.4): from
/// version 8 it refuses one while no schema is laid, and with one laid
/// Install state sends the prompt and every entry.
pub fn carried(
    granted: &BTreeSet<String>,
    takes: Option<bool>,
    moves: Option<bool>,
    ceiling: &[String],
    load_state: Option<&str>,
    in_transition: bool,
) -> Option<&'static str> {
    if !granted.contains("seed") {
        Some(why::SEED_NOT_GRANTED)
    } else if takes.is_none() {
        Some(why::NOT_CONNECTED)
    } else if moves == Some(true) {
        Some(why::LAY_FIRST)
    } else if takes == Some(false) {
        Some(why::BEFORE_SIX)
    } else if !ceiling.iter().any(|c| c == "seed") {
        Some(why::SEED_NOT_CEILING)
    } else {
        match load_state {
            None => Some(why::NOT_READ),
            Some("unloaded") if in_transition => Some(why::IN_TRANSITION),
            Some("unloaded") => None,
            Some(_) => Some(why::NOT_UNLOADED),
        }
    }
}

/// **The seed the store holds now, or why none can be sent**: no schema
/// laid, since a seed replaces all of state, the routes and the tables'
/// rows among it (Spec 7.9), and Install state sends the prompt and every
/// entry with them; where Install state is switched off (`install_on`) the
/// reason says that too. Then the latest saved prompt, every live entry
/// with its head, in the order first declared, each of its shape, and no
/// change held; then the frame, within its bound. The reason is the page's
/// sentence, never a value.
pub(super) async fn prepared(
    store: &Store,
    id: &AgentId,
    install_on: bool,
) -> anyhow::Result<Result<StateSeed, &'static str>> {
    if store.schema_laid(id).await?.is_some() {
        return Ok(Err(if install_on {
            why::LAID
        } else {
            why::LAID_SWITCHED_OFF
        }));
    }
    let (prompt, heads) = match heads(store, id).await? {
        Ok(read) => read,
        Err(why) => return Ok(Err(why)),
    };
    Ok(
        StateSeed::new(prompt.version, &prompt.text, &heads).map_err(|unfit| match unfit {
            SeedUnfit::Prompt(unfit) => unfit_said(&unfit),
            SeedUnfit::TooMany(_) | SeedUnfit::Frame(_) => why::REFUSED,
            SeedUnfit::PastBound(_) => why::PAST_BOUND,
        }),
    )
}

/// **The prompt and the heads the store holds now, or why none can be
/// sent**: the latest saved prompt, every live entry with its head, in the
/// order first declared, each of its shape, and no change held. A seed and
/// an install (`surfaces::prepare_move`) send these alike.
pub(crate) async fn heads(
    store: &Store,
    id: &AgentId,
) -> anyhow::Result<Result<(crate::store::system_prompt::Saved, Vec<(Entry, Draft)>), &'static str>>
{
    let Some(prompt) = store.system_prompt_latest(id).await? else {
        return Ok(Err(why::NO_PROMPT));
    };
    let entries = store.state_entries(id).await?;
    let mut heads: Vec<(Entry, Draft)> = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(head) = store.state_draft_head(&entry.entry_id).await? else {
            return Ok(Err(why::NO_VALUE));
        };
        if !written(&head.value).is_ok_and(|w| entry.shape.fits(&w)) {
            return Ok(Err(why::MISFIT));
        }
        heads.push((entry, head));
    }
    if !store.state_held_open(id).await?.is_empty() {
        return Ok(Err(why::HELD));
    }
    Ok(Ok((prompt, heads)))
}

/// **The Seed pane as it draws.**
pub(super) struct SeedView {
    pub(super) agent_id: String,
    pub(super) replaces: &'static str,
    /// What a seed sends now, or none where none can be made.
    pub(super) total: Option<String>,
    pub(super) offered: bool,
    pub(super) why: &'static str,
    /// The form's fields: the prompt's version and the frame's digest.
    pub(super) prompt_version: i64,
    pub(super) frame: String,
    pub(super) outcome: Option<String>,
    /// **Read the grants again**, rendered, where the reason names the
    /// ceiling (Spec 7.2).
    pub(super) grants_again: Option<String>,
}

/// **The pane read** for `person`, with a seed's `outcome` where one was
/// asked.
pub(super) async fn seed_view(
    store: &Store,
    listener: &Listener,
    person: &str,
    id: &AgentId,
    install_on: bool,
    outcome: Option<String>,
) -> anyhow::Result<SeedView> {
    let granted = store.verbs_on(person, id).await?;
    let row = store.agent(id).await?;
    let carried_why = match &row {
        Some(row) => carried(
            &granted,
            listener.takes_seeds(id),
            listener.takes_moves(id),
            &live_ceiling(row),
            row.load_state.as_deref(),
            row.in_transition_at.is_some(),
        ),
        None => Some(why::NOT_READ),
    };
    let seed = prepared(store, id, install_on).await?;
    let (total, prompt_version, frame) = match &seed {
        // Nothing is sent to an agent that takes none.
        Ok(_) if carried_why == Some(why::LAY_FIRST) => (None, 0, String::new()),
        Ok(seed) => (
            Some(format!(
                "The seed: the system prompt's version {} and {} {}, {} of {} bytes.",
                seed.prompt().0,
                seed.entries().len(),
                if seed.entries().len() == 1 {
                    "entry"
                } else {
                    "entries"
                },
                thousands(seed.size()),
                thousands(SEED_FRAME_BOUND)
            )),
            seed.prompt().0,
            seed.sha256().to_owned(),
        ),
        Err(_) => (None, 0, String::new()),
    };
    let why = match (carried_why, seed.as_ref().err().copied()) {
        // With a schema laid, that is said, and not that one is wanted.
        (Some(why::LAY_FIRST), Some(laid @ (why::LAID | why::LAID_SWITCHED_OFF))) => Some(laid),
        (carried, refused) => carried.or(refused),
    };
    let grants_again = crate::surfaces::grants_again::form_beside(
        id.as_str(),
        &crate::surfaces::prepare::database_href(id.as_str()),
        &[why],
    );
    Ok(SeedView {
        agent_id: id.as_str().to_owned(),
        replaces: super::SEED_REPLACES,
        total,
        offered: why.is_none(),
        why: why.unwrap_or(""),
        prompt_version,
        frame,
        outcome,
        grants_again,
    })
}

/// A count with its thousands marked by commas.
fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// **The seed form**: `prompt`, the system prompt's version the page read,
/// and `frame`, the digest of the seed it showed, each once.
pub fn parse_seed(body: &[u8]) -> Result<(i64, String), &'static str> {
    match super::fields(body, ["prompt", "frame"]) {
        Some([Some(prompt), Some(frame)]) => {
            let prompt = crate::surfaces::prompt_box::version_of(&prompt)
                .filter(|v| *v >= 1)
                .ok_or(NOT_THE_SEED_FORM)?;
            if !crate::link::admin_service::is_sha256(&frame) {
                return Err(NOT_THE_SEED_FORM);
            }
            Ok((prompt, frame))
        }
        _ => Err(NOT_THE_SEED_FORM),
    }
}

/// **Seed** (`POST`, Spec 6.4, 7.5): the form parsed (400); the session,
/// the admission and any grant on the agent (none answered as an unknown
/// agent, one refusal record naming [`SEED_ACTION`]); then the seed the
/// store holds now, refused before any record where a schema is laid (409,
/// or 403 where Install state is switched off too), where the agent takes
/// Install state in a seed's place (409), where it cannot be
/// made (422, its sentence: no prompt, an entry with no value or not of
/// its shape, a frame past its bound), where a change is held (409), or
/// where it is not the seed the page showed (409); then the person's
/// `seed_state` through the held ask, whose grant, ceiling and capability
/// are checked under its hold, and the answer's save point kept beside the
/// seed's record. No prompt or value enters a record, a log line or an
/// error.
///
/// **Where htmx posted it, the answer is the pane drawn again at 200** with
/// the outcome above it, whatever the seed's status, as the prompt box
/// answers, so the page draws each of them (Spec 6.4).
pub async fn seed(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: axum::body::Bytes,
) -> Response {
    let answer = seed_asked(store.clone(), seams, headers.clone(), agent.clone(), body).await;
    in_pane(&store, seams, &headers, &agent, answer).await
}

/// **A seed's answer, drawn in its pane** where htmx posted it: a refusal's
/// words stand above the pane read again, or alone where it cannot be read
/// or is not read in time. A 401 is the page's to draw, and a post without
/// htmx keeps its own status.
async fn in_pane(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    mut answer: Response,
) -> Response {
    if !headers.contains_key("hx-request") || answer.status() == StatusCode::UNAUTHORIZED {
        return answer;
    }
    if answer.extensions().get::<super::Drawn>().is_some() {
        *answer.status_mut() = StatusCode::OK;
        return answer;
    }
    let said = said_in_place(answer, READ_BEFORE_SEED).await;
    let with = super::Said {
        seed: Some(said.clone()),
        ..Default::default()
    };
    let redrawn = tokio::time::timeout(
        seams.asker.silence(),
        super::answered(store, seams, headers, agent, StatusCode::OK, with),
    )
    .await;
    match redrawn {
        Ok(redrawn) if redrawn.extensions().get::<super::Drawn>().is_some() => redrawn,
        _ => super::finished(StatusCode::OK, super::Unread { said }.render()),
    }
}

/// A seed that may have run, said above its pane.
const READ_BEFORE_SEED: &str = "Not confirmed: read the page again before you seed again.";

/// [`seed`] as asked, before its answer is drawn in its pane.
async fn seed_asked(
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
    let (read_prompt, read_frame) = match parse_seed(&body) {
        Ok(read) => read,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let Admitted {
        id,
        asker,
        admission,
        ..
    } = match admitted(&store, seams, &headers, &agent, SEED_ACTION).await {
        Ok(a) => a,
        Err(answer) => return answer,
    };
    let takes_install = seams.asker.takes_moves(&id) == Some(true);
    let seed = match prepared(&store, &id, seams.cfg.install_state).await {
        Ok(Err(why)) if why == why::HELD || why == why::LAID => {
            return (StatusCode::CONFLICT, why).into_response();
        }
        Ok(Err(why)) if why == why::LAID_SWITCHED_OFF => {
            return (StatusCode::FORBIDDEN, why).into_response();
        }
        Ok(_) if takes_install => return (StatusCode::CONFLICT, why::LAY_FIRST).into_response(),
        Ok(Ok(seed)) => seed,
        Ok(Err(why)) => return (StatusCode::UNPROCESSABLE_ENTITY, why).into_response(),
        Err(e) => return fault(e),
    };
    if seed.prompt().0 != read_prompt || seed.sha256() != read_frame {
        return (StatusCode::CONFLICT, SEED_STALE).into_response();
    }
    let (version, entries) = (seed.prompt().0, seed.entries().len());
    let (listener, task_asker, task_id) = (seams.asker.clone(), asker.clone(), id.clone());
    // **The ask and its answer in a task the request cannot cut**. The
    // save point is kept beside the seed's record with its `ok` outcome,
    // by the connection that took admin's `state_seeded` (#472), whatever
    // became of the request.
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &task_asker, &task_id, Act::SeedState(seed))
            .await;
        asked?.answer().await
    });
    let asked = tokio::time::timeout(seams.asker.silence(), task).await;
    let (status, _, outcome) = match said_of(
        asked,
        |outcome| {
            format!(
                "Seeded: the system prompt's version {version} and {entries} {}, save point {}.",
                if entries == 1 { "entry" } else { "entries" },
                outcome
                    .answer
                    .as_ref()
                    .and_then(|a| a.get("save_point"))
                    .and_then(|s| s.as_str())
                    .unwrap_or("not named")
            )
        },
        refusal_said,
        SEED_NOT_CONFIRMED,
        WRITE_PENDING,
    ) {
        Ok(said) => said,
        Err(answer) => return *answer,
    };
    super::answered(
        &store,
        seams,
        &headers,
        &agent,
        status,
        super::Said {
            seed: Some(outcome),
            ..Default::default()
        },
    )
    .await
}

/// **admin's refusal of a seed, said**: `prompt_refused` naming `entries`
/// in Weaver Web's sentence, `frame` in the install's, and every other in
/// its own words.
pub fn refusal_said(outcome: &crate::link::frames::VerbOutcome) -> String {
    let answer = outcome.answer.as_ref();
    let kind = answer.and_then(|a| a.get("kind")).and_then(|k| k.as_str());
    let cause = answer.and_then(|a| a.get("cause")).and_then(|c| c.as_str());
    if kind == Some("prompt_refused") && cause == Some("entries") {
        ENTRIES_REFUSED.to_owned()
    } else {
        crate::surfaces::prompt_box::refusal_said(outcome)
    }
}

/// admin refused the seed's entries.
pub const ENTRIES_REFUSED: &str = "admin refused the seed's entries: an entry is outside the write grammar or its bounds, so nothing was seeded.";
