//! **What an install of the agent's state sends** (Spec 6.4, 7.9): the system
//! prompt's latest saved version and every live entry's head, in the order
//! first declared, or the first reason that none can be sent; and admin's
//! refusal of them, said.

use crate::state_value::written;
use crate::store::state::{Draft, Entry};
use crate::store::{AgentId, Store};

/// **Why nothing can be sent**, each short enough to stand beside the button.
pub mod why {
    /// No version of the system prompt is saved.
    pub const NO_PROMPT: &str = "No system prompt is saved yet.";
    /// A live entry has no value saved.
    pub const NO_VALUE: &str = "An entry has no value yet.";
    /// A live entry's head is not of its shape.
    pub const MISFIT: &str = "A value is not of its shape.";
    /// A change Claude Code made is held for a person's confirm.
    pub const HELD: &str = "A change is held for a confirm.";
}

/// **The prompt and the heads the store holds now, or why none can be
/// sent**: the latest saved prompt, every live entry with its head, in the
/// order first declared, each of its shape, and no change held. An install
/// (`surfaces::prepare_move`) sends these.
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

/// **admin's refusal of an install, said**: `prompt_refused` naming `entries`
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

/// admin refused the entries.
pub const ENTRIES_REFUSED: &str = "admin refused the entries: an entry is outside the write grammar or its bounds, so nothing was installed.";
