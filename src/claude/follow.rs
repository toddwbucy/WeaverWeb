//! **The server's follow of a turn** (Spec 2.16, migration `0052`): from
//! the send's commit to the run's end, the server reads the run's events
//! from weaver-claude, every [`FOLLOW_EVERY`] while the run runs and at once
//! while it answers more, and copies each into the store
//! (`store::claude_conversation`), so the transcript outlives
//! weaver-claude's memory of the run. At the run's end it writes the turn's
//! end, with the files the run's last answer listed, and the follow's
//! outcome together.
//!
//! **The follow is one audited act**, the server its principal and the turn
//! its target: its first record commits with the turn, its outcome with the
//! turn's end, `ok` where the run's end was read and `failed` where the run
//! was lost. Its reads are the act's own, each unrecorded, as a page's
//! re-reads of the store are; a person's asks stay one record each.
//!
//! **A run weaver-claude no longer holds is lost**: weaver-claude keeps its
//! runs in memory, so after it restarts it answers `unknown_run`, and the
//! turn ends `lost`. While weaver-claude cannot be reached the follow waits,
//! up to [`FOLLOW_AT_MOST`] between reads, since a service coming back
//! answers either the run or its loss. **A server's start takes up every
//! turn with no end** ([`resume`]), from the count of its events already
//! copied, so a restart of the server loses no event weaver-claude still
//! holds.

use std::time::Duration;

use crate::claude::asks::{Answer, Ask, ConsoleAsk, RunState};
use crate::claude::client::Client;
use crate::store::Store;
use crate::store::claude_conversation::{OpenTurn, TurnEnd};

/// How often a running turn's events are read: a second, and under test a
/// twentieth of one, so a test's turn ends within its bound.
pub const FOLLOW_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(1)
};
/// The longest wait between reads while weaver-claude cannot be reached or
/// the store cannot take a write.
pub const FOLLOW_AT_MOST: Duration = Duration::from_secs(10);

/// **Follow `turn` in a task of its own**, reading every `every`.
pub fn spawn(store: Store, client: Client, turn: OpenTurn, every: Duration) {
    tokio::spawn(follow(store, client, turn, every));
}

/// **Take up every turn with no end**, each in a task of its own: a
/// server's start. Answers how many were taken up.
pub async fn resume(store: &Store, client: &Client, every: Duration) -> anyhow::Result<usize> {
    let open = store.claude_open_turns().await?;
    let count = open.len();
    for turn in open {
        spawn(store.clone(), client.clone(), turn, every);
    }
    Ok(count)
}

fn end_of(state: RunState) -> Option<TurnEnd> {
    match state {
        RunState::Running => None,
        RunState::Done => Some(TurnEnd::Done),
        RunState::Failed => Some(TurnEnd::Failed),
        RunState::Cut => Some(TurnEnd::Cut),
        RunState::Stopped => Some(TurnEnd::Stopped),
    }
}

/// **The follow itself**, to the turn's end.
pub async fn follow(store: Store, client: Client, turn: OpenTurn, every: Duration) {
    let mut since = turn.events;
    let mut wait = every;
    loop {
        let ask = ConsoleAsk::Claude(Ask::Run {
            run: turn.run_id.clone(),
            since,
        });
        let (end, dropped, more, files) = match client.ask(&ask).await {
            Ok(Answer::Run {
                state,
                events,
                events_next,
                events_dropped,
                files,
                ..
            }) => {
                if !events.is_empty() {
                    if let Err(e) = store.claude_events(&turn.turn_id, since, &events).await {
                        tracing::error!(
                            "the events of {} from {since} were not copied, read again: {e:#}",
                            turn.turn_id
                        );
                        wait = (wait * 2).min(FOLLOW_AT_MOST);
                        tokio::time::sleep(wait).await;
                        continue;
                    }
                    since = events_next.max(since);
                }
                (end_of(state), events_dropped, !events.is_empty(), files)
            }
            Ok(Answer::Refused { word, .. }) if word == "unknown_run" => {
                (Some(TurnEnd::Lost), 0, false, Vec::new())
            }
            Ok(other) => {
                tracing::error!(
                    "weaver-claude answered the run of {} with another kind of answer: {other:?}",
                    turn.turn_id
                );
                wait = (wait * 2).min(FOLLOW_AT_MOST);
                tokio::time::sleep(wait).await;
                continue;
            }
            Err(unanswered) => {
                tracing::warn!(
                    "the run of {} was not read, read again: {unanswered}",
                    turn.turn_id
                );
                wait = (wait * 2).min(FOLLOW_AT_MOST);
                tokio::time::sleep(wait).await;
                continue;
            }
        };
        wait = every;
        match end {
            // **The end is written once every event is read**: an ended
            // run that answered events is read again at once.
            // A failed write is written again with the end read, never read
            // again: weaver-claude may let the ended run go meanwhile.
            Some(end) if !more => loop {
                match store.claude_turn_end(&turn, end, dropped, &files).await {
                    Ok(_) => return,
                    Err(e) => {
                        tracing::error!(
                            "the end of {} was not written, written again: {e:#}",
                            turn.turn_id
                        );
                        tokio::time::sleep(FOLLOW_AT_MOST).await;
                    }
                }
            },
            Some(_) => {}
            None if more => {}
            None => tokio::time::sleep(every).await,
        }
    }
}
