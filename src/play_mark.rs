//! conforms: web-the-save-point-of-a-played-on-talk-is-held
//!
//! **The mark on the save point that a talk is played on from** (Spec 7.13).
//! The unload before a play-on makes a save point of its own, and with the
//! agent's number kept already that one may push out the save point that the
//! talk began on. So the server marks it first and lifts that mark when no
//! such talk stands any more.
//!
//! **The mark is never a person's**: its owner is a number drawn for this one
//! play-on, and the row stands before the agent is asked, so a mark whose
//! answer was lost is found again and lifted.

use std::collections::HashSet;

use chrono::{DateTime, TimeDelta, Utc};

use crate::link::frames::{VerbFault, VerbOutcome};
use crate::link::keeping::KeptBack;
use crate::link::listener::{Listener, VerbError, never_ran};
use crate::packing::Keeper;
use crate::replay_ask::Named;
use crate::store::pack::draw_pack_id;
use crate::store::play_mark::MarkRow;
use crate::store::{AgentId, Store};

/// **Past this a talk is not being begun any more**: beyond the bounds of its
/// unload and of its load together.
const BEGINS: TimeDelta = TimeDelta::hours(2);

/// **What the mark came to.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// It stands, or whether it does is not known: under this number.
    Under(String),
    /// The agent takes no such ask, or no more marks, so the talk goes on
    /// without one, as it always did.
    Not,
    /// It does not stand, and may at the next press: the agent did something
    /// else, or the ask never reached it.
    NotNow,
    /// The agent no longer has the save point.
    Gone,
}

/// **Mark `save_point` for a talk that `person_id` plays on.**
pub async fn hold(
    store: &Store,
    asker: &Listener,
    agent: &AgentId,
    person_id: &str,
    save_point: &str,
) -> anyhow::Result<Held> {
    if asker.takes_keeps(agent) != Some(true) {
        return Ok(Held::Not);
    }
    let mark_id = draw_pack_id();
    store
        .begin_play_mark(&mark_id, agent, person_id, save_point)
        .await?;
    let held = match asker.mark_for_server(agent, save_point, &mark_id).await {
        Ok(KeptBack::Kept(_)) => return Ok(Held::Under(mark_id)),
        Ok(KeptBack::NotHere) => Held::Gone,
        Ok(KeptBack::Refused(outcome)) if in_flight(&outcome) => Held::NotNow,
        Ok(KeptBack::Full | KeptBack::Refused(_)) => Held::Not,
        Err(e) => match not_asked(&e) {
            Some(held) => held,
            // The answer may be lost and the mark stand.
            None => {
                tracing::info!(
                    "{agent}: whether the save point of a talk to play on is marked is not known: {e}"
                );
                return Ok(Held::Under(mark_id));
            }
        },
    };
    tracing::info!("{agent}: the save point of a talk to play on is not marked: {held:?}");
    begun(store, agent, &mark_id, false).await;
    Ok(held)
}

/// Another command of the agent's ran, so this one did not.
fn in_flight(outcome: &VerbOutcome) -> bool {
    let kind = outcome.answer.as_ref().and_then(|a| a.get("kind"));
    kind.and_then(|kind| kind.as_str()) == Some("invocation_in_flight")
}

/// **What an ask came to that surely did not run**, or none where it may have.
fn not_asked(e: &VerbError) -> Option<Held> {
    match e {
        VerbError::OutsideCeiling { .. } => Some(Held::Not),
        VerbError::Fault(fault) if !never_ran(fault) => None,
        VerbError::Fault(fault) => Some(match fault.kind.as_str() {
            VerbFault::OUTSIDE_CEILING | VerbFault::NOT_GRANTED => Held::Not,
            _ => Held::NotNow,
        }),
        VerbError::Unanswered | VerbError::Server(_) => None,
        _ => Some(Held::NotNow),
    }
}

/// **The replay was taken**, or its try ended with nothing begun.
pub async fn begun(store: &Store, agent: &AgentId, mark_id: &str, begun: bool) {
    let written = match begun {
        true => store.play_mark_stands(mark_id).await,
        false => store.play_mark_over(mark_id).await,
    };
    if let Err(e) = written {
        tracing::error!("{agent}: the row of the mark {mark_id} was not written: {e:#}");
    }
}

/// **The server's look at every mark that is not off yet**, which stands since
/// `since`. A fault at one is a line of the log. An agent that lets go of
/// nothing now is asked once.
pub(crate) async fn lift(store: &Store, asker: &Listener, since: DateTime<Utc>) {
    let rows = match store.play_marks().await {
        Ok(rows) => rows,
        Err(e) => return tracing::error!("the marks of played-on talks could not be read: {e:#}"),
    };
    let mut keeps_on = HashSet::new();
    for row in rows {
        if keeps_on.contains(&row.agent_id) {
            continue;
        }
        let went_on = at(store, asker, &row, since).await.unwrap_or_else(|e| {
            tracing::error!("{}: the mark {}: {e:#}", row.agent_id, row.mark_id);
            false
        });
        if !went_on {
            keeps_on.insert(row.agent_id);
        }
    }
}

/// One of them: is its talk over, and does the agent let go of it? Answers
/// false where the agent was asked in vain.
async fn at(
    store: &Store,
    asker: &Listener,
    row: &MarkRow,
    since: DateTime<Utc>,
) -> anyhow::Result<bool> {
    let over = row.over
        || match asker.replays_seen().borrow().get(&row.agent_id) {
            // The agent said that none stands, after this one was taken. One
            // that this server is still beginning is its own task's, for as
            // long as a beginning may take.
            Some(seen) if seen.replay == Named::None => {
                let said = Utc::now() - seen.at.elapsed();
                row.stands.unwrap_or(row.began_at + BEGINS) < said || row.began_at < since
            }
            _ => false,
        };
    if !over {
        return Ok(true);
    }
    if !row.over {
        store.play_mark_over(&row.mark_id).await?;
    }
    let off = asker
        .let_go(&row.agent_id, &row.save_point, &row.mark_id)
        .await;
    if off {
        store.play_mark_off(&row.mark_id).await?;
    }
    Ok(off)
}
