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

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::link::listener::{Act, Listener};
use crate::link::state_seed::{SeedUnfit, StateSeed};
use crate::state_value::{SEED_FRAME_BOUND, written};
use crate::store::state::{Draft, Entry};
use crate::store::{AgentId, Store};
use crate::surfaces::loop_install::{Admitted, admitted};
use crate::surfaces::prompt_box::{unfit_said, written as said_of};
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
        IN_TRANSITION, NOT_CONNECTED, NOT_READ, NOT_UNLOADED, SEED_NOT_CEILING, SEED_NOT_GRANTED,
    };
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
    /// A keyed entry is named as a table of the schema laid, or a part of
    /// one (Spec 7.9).
    pub use crate::surfaces::prepare_move::why::ENTRY_NAMES_TABLE;
}

/// **Whether the agent's connection carries Seed, or why not** (Spec 7.5):
/// the grant carrying `seed`, admin-con connected and having stated `seed`
/// (`None` where it is not connected), its ceiling carrying `seed`, and the
/// agent unloaded and not in transition. Presentation alone: the ask checks
/// everything again, and the agent judges last.
pub fn carried(
    granted: &BTreeSet<String>,
    takes: Option<bool>,
    ceiling: &[String],
    load_state: Option<&str>,
    in_transition: bool,
) -> Option<&'static str> {
    if !granted.contains("seed") {
        Some(why::SEED_NOT_GRANTED)
    } else if takes.is_none() {
        Some(why::NOT_CONNECTED)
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
/// laid while Install state is switched off (`install_on`), since a seed
/// replaces all of state and the switch keeps the tables' rows from the
/// agent (Spec 7.9); the latest saved prompt, every live entry with its
/// head, in the order first declared, each of its shape, and no change
/// held; no entry named as a laid table or a part of one, which the agent
/// would land as that table's rows; then the frame, within its bound. The
/// reason is the page's sentence, never a value.
pub(super) async fn prepared(
    store: &Store,
    id: &AgentId,
    install_on: bool,
) -> anyhow::Result<Result<StateSeed, &'static str>> {
    let tables = crate::surfaces::prepare_move::laid_tables(store, id).await?;
    if tables.is_some() && !install_on {
        return Ok(Err(why::LAID_SWITCHED_OFF));
    }
    let (prompt, heads) = match heads(store, id).await? {
        Ok(read) => read,
        Err(why) => return Ok(Err(why)),
    };
    if let Some(tables) = &tables
        && heads.iter().any(|(entry, _)| {
            crate::link::state_install::names_a_table(&entry.key, tables.iter().map(String::as_str))
        })
    {
        return Ok(Err(why::ENTRY_NAMES_TABLE));
    }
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
            &live_ceiling(row),
            row.load_state.as_deref(),
            row.in_transition_at.is_some(),
        ),
        None => Some(why::NOT_READ),
    };
    let seed = prepared(store, id, install_on).await?;
    let (total, prompt_version, frame) = match &seed {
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
    let why = carried_why.or(seed.as_ref().err().copied());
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
/// store holds now, refused before any record where a schema is laid and
/// Install state is switched off (403), where it cannot be made (422, its
/// sentence: no prompt, an entry with no value or not of its shape, an
/// entry named as a laid table or a part of one, a frame past its bound),
/// where a change is held (409), or where
/// it is not the seed the page showed (409); then the person's
/// `seed_state` through the held ask, whose grant, ceiling and capability
/// are checked under its hold, and the answer's save point kept beside the
/// seed's record. No prompt or value enters a record, a log line or an
/// error.
pub async fn seed(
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
    let seed = match prepared(&store, &id, seams.cfg.install_state).await {
        Ok(Ok(seed)) => seed,
        Ok(Err(why)) if why == why::HELD => {
            return (StatusCode::CONFLICT, why).into_response();
        }
        Ok(Err(why)) if why == why::LAID_SWITCHED_OFF => {
            return (StatusCode::FORBIDDEN, why).into_response();
        }
        Ok(Err(why)) => return (StatusCode::UNPROCESSABLE_ENTITY, why).into_response(),
        Err(e) => return fault(e),
    };
    if seed.prompt().0 != read_prompt || seed.sha256() != read_frame {
        return (StatusCode::CONFLICT, SEED_STALE).into_response();
    }
    let (version, entries) = (seed.prompt().0, seed.entries().len());
    let (listener, task_store, task_asker, task_id) = (
        seams.asker.clone(),
        store.clone(),
        asker.clone(),
        id.clone(),
    );
    // **The ask and its answer's record in a task the request cannot cut**:
    // the save point is kept beside the seed's record once admin answers
    // `state_seeded`, whatever became of the request.
    let task = tokio::spawn(async move {
        let (_admission, asked) = listener
            .ask_under(admission, &task_asker, &task_id, Act::SeedState(seed))
            .await;
        let enqueued = asked?;
        let first = enqueued.first.clone();
        let answer = enqueued.answer().await;
        if let Ok(outcome) = &answer
            && outcome.exit_code == Some(0)
            && let Some(save_point) = outcome
                .answer
                .as_ref()
                .and_then(|a| a.get("save_point"))
                .and_then(|s| s.as_str())
            && let Err(e) = task_store.state_seed_answered(&first, save_point).await
        {
            tracing::error!(
                "{task_id}: a seed's save point could not be kept beside its record {first}: {e:#}"
            );
        }
        answer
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
