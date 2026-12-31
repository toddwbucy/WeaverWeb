//! conforms: web-a-fork-stands-beside-the-turn-it-left
//!
//! **The forks of the open conversation** (Spec 6.7): each talk that was played
//! on from one of its turns, in the list under the turn whose message was taken
//! anew, and opened beside it. What a fork was fed is its conversation's own
//! and is not drawn again.

use chrono::{DateTime, Datelike, Utc};

use super::analysis::{TurnRow, address, wall};
use super::analysis_marks::Listed as Marked;
use super::analysis_turn::Exchange;
use crate::conversations::{self, Conversation, Fork};
use crate::store::{AgentId, Store};

/// The forks that stand under one conversation, the newest ones. The trace
/// store page lists every one.
const SHOWN: usize = 10;

/// Where a fork's trace has none of its own turns, as while it is being made.
pub(super) const NO_TURN: &str = "This fork holds no turn of its own yet.";
const UNREAD: &str = "Its turns could not be read";

/// One fork of the open conversation.
pub(super) struct Forked {
    pub fork: Fork,
    /// Its own turns, which came after those that it was fed, or none where
    /// they could not be read.
    pub turns: Option<Vec<Exchange>>,
    /// The place of the turn whose message it took anew, among the
    /// conversation's.
    pub under: usize,
}

/// **The forks that are drawn under `open`**: the newest, and `asked` too where
/// it is older than those.
pub(super) async fn under(
    store: &Store,
    id: &AgentId,
    open: &Conversation,
    asked: Option<Fork>,
) -> anyhow::Result<Vec<Fork>> {
    let mut forks = conversations::forks(store, id, &open.run, SHOWN).await?;
    if let Some(asked) = asked
        && !forks.iter().any(|fork| fork.trace.run == asked.trace.run)
    {
        forks.insert(0, asked);
    }
    Ok(forks)
}

/// **The place of the turn that a fork cut after the turn `through` took
/// anew**: the first after it that asked the model. A turn that asked it
/// nothing cannot be the last that is fed, so the cut may lie before several.
fn place(turns: &[Exchange], through: u64) -> Option<usize> {
    let after = |t: &&Exchange| t.number().is_some_and(|n| n > through);
    let all = || turns.iter().enumerate().filter(|(_, t)| after(t));
    let first = all().find(|(_, t)| t.asked_the_model());
    let last = turns.len().checked_sub(1);
    first.or(all().next()).map(|(n, _)| n).or(last)
}

impl Forked {
    /// The fork with what was read of it, where its conversation has a turn.
    pub fn of(fork: Fork, all: Option<Vec<Exchange>>, turns: &[Exchange]) -> Option<Forked> {
        let own = |t: &Exchange| t.number().is_none_or(|n| n > fork.through);
        let own = all.map(|all| all.into_iter().filter(own).collect());
        Some(Forked {
            under: place(turns, fork.through)?,
            turns: own,
            fork,
        })
    }

    /// **Its rows in the list**: its first turn, and the others too where it is
    /// open. `here` is the open turn's place in it.
    pub fn rows(
        &self,
        agent: &str,
        list: &Marked,
        open: bool,
        here: Option<usize>,
        now: DateTime<Utc>,
    ) -> Vec<TurnRow> {
        let run = self.fork.trace.run.as_str();
        let turns = self.turns.as_deref().unwrap_or_default();
        let first = turns.first();
        let began = first.and_then(|t| wall(t.started_wall_ms));
        let day = fork_of(began.or(self.fork.trace.began), now);
        let none = || TurnRow {
            href: address(agent, run, None),
            at: at(self.fork.trace.began),
            label: match self.turns {
                Some(_) => NO_TURN,
                None => UNREAD,
            }
            .to_owned(),
            note: Some(day.clone()),
            marks: String::new(),
            here: open,
            fork: true,
            stands: false,
        };
        let shown = if open { turns.len() } else { 1 };
        let rows = turns.iter().take(shown).enumerate().map(|(n, t)| {
            let ended = t.ended_so();
            TurnRow {
                href: address(agent, run, Some(&t.turn)),
                at: at(wall(t.started_wall_ms)),
                label: t.label(),
                note: match (n, ended) {
                    (0, Some(ended)) => Some(format!("{day}. {ended}")),
                    (0, None) => Some(day.clone()),
                    (_, ended) => ended,
                },
                marks: list.on(run, &t.turn).unwrap_or_default(),
                here: here == Some(n),
                fork: true,
                stands: false,
            }
        });
        let rows: Vec<TurnRow> = rows.collect();
        match rows.is_empty() {
            true => vec![none()],
            false => rows,
        }
    }
}

fn at(at: Option<DateTime<Utc>>) -> String {
    at.map_or(String::new(), |at| at.format("%H:%M").to_string())
}

/// "31 December", with its year where that is not this one.
fn day(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    match at.year() == now.year() {
        true => at.format("%-d %B").to_string(),
        false => at.format("%-d %B %Y").to_string(),
    }
}

/// "Fork, 31 December".
pub(super) fn fork_of(at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    at.map_or("Fork".to_owned(), |at| format!("Fork, {}", day(at, now)))
}

/// What stands over the turn as it was, beside its fork.
pub(super) fn as_it_was(at: Option<DateTime<Utc>>) -> String {
    let of = |at: DateTime<Utc>| format!("As it was, {}", at.format("%H:%M"));
    at.map_or("As it was".to_owned(), of)
}

/// What stands over the fork's own.
pub(super) fn the_fork(at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    let of = |at: DateTime<Utc>| format!("The fork, {}, {}", day(at, now), at.format("%H:%M"));
    at.map_or("The fork".to_owned(), of)
}
