//! conforms: web-a-game-is-listed-as-the-analysis-program-reads-it
//!
//! **The games of a benchmark** (Spec 6.9): the runs in which a program talked
//! to an agent, and what the analysis program reads of one from its messages
//! (`weaver-analysis-web-contract` section 2.9). Which rules a game has is the
//! program's to know; none of them stands here.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use tokio::time::Instant;

use crate::analysis::{Answer, Failed, Program, Record};
use crate::deadline;
use crate::run_bytes::RunBytes;
use crate::store::catch::RunRow;
use crate::store::{AgentId, Store};

/// The program's word for a run that holds no game.
const NO_GAME: &str = "no_game";
/// The games that are kept as they were read.
const KEPT: usize = 512;

/// **What a list says of a game.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Game {
    /// What is to be done, by the last message that says it.
    pub goal: Goal,
    /// Whether the task was done, where the game said that it is over.
    pub reached: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Goal {
    #[serde(rename = "do")]
    pub act: String,
    pub what: String,
}

/// **The game of a run by its lines, as it stands now**: its last task, and
/// whether it is done. A program may play another in the same run, so an end
/// counts until a message of a game comes after it.
pub(crate) fn game_of(lines: &[Line]) -> Option<Game> {
    let goal = lines.iter().rev().find_map(|line| match line {
        Line::Game { goal } => Some(goal.clone()),
        _ => None,
    })?;
    let last = lines.iter().rev().find_map(|line| match line {
        Line::State(_) => Some(None),
        Line::End(end) => Some(Some(end.reached)),
        _ => None,
    });
    Some(Game {
        goal,
        reached: last.flatten(),
    })
}

/// A trace as far as it was read: its agent, its run and its bytes.
type Trace = (String, String, u64);

fn trace_of(agent: &AgentId, run: &RunRow) -> Option<Trace> {
    let name = run.run_id.clone()?;
    Some((agent.to_string(), name, run.file_bytes))
}

#[derive(Default)]
struct Held {
    games: HashMap<Trace, Option<Game>>,
    /// Those that could not be read the last time.
    failed: HashSet<Trace>,
}

/// **The games as they were read.** A trace that has grown is read again, and
/// no other.
#[derive(Clone, Default)]
pub(crate) struct Games(Arc<Mutex<Held>>);

impl Games {
    /// **The game of a run where it is known already**, and none in it where
    /// the program knew none.
    pub(crate) fn held(&self, agent: &AgentId, run: &RunRow) -> Option<Option<Game>> {
        let trace = trace_of(agent, run)?;
        self.0.lock().unwrap().games.get(&trace).cloned()
    }

    pub(crate) fn failed_before(&self, agent: &AgentId, run: &RunRow) -> bool {
        let failed = |trace| self.0.lock().unwrap().failed.contains(&trace);
        trace_of(agent, run).is_some_and(failed)
    }

    /// **The game of one run, read until `until` at the latest**, none where
    /// the program knows none in it. One that fails is remembered, so that the
    /// next page reads the others before it.
    pub(crate) async fn of(
        &self,
        program: &Program,
        store: &Store,
        dir: &Path,
        (agent, run): (&AgentId, &RunRow),
        until: Instant,
    ) -> anyhow::Result<Result<Option<Game>, Failed>> {
        let Some(trace) = trace_of(agent, run) else {
            return Ok(Ok(None));
        };
        let lines = deadline::before(whole(program, store, dir, agent, run), until).await;
        let read = match lines {
            Ok(lines) => lines?.map(|lines| lines.and_then(|lines| game_of(&lines))),
            Err(deadline::Passed) => Err(Failed::Busy),
        };
        let mut held = self.0.lock().unwrap();
        if held.games.len() + held.failed.len() >= KEPT {
            *held = Held::default();
        }
        held.failed.remove(&trace);
        match &read {
            Ok(game) => drop(held.games.insert(trace, game.clone())),
            Err(_) => drop(held.failed.insert(trace)),
        }
        Ok(read)
    }
}

/// **One message of a game**, as the program reads it.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct State {
    pub run: String,
    pub turn: Option<String>,
    /// Whether the turn has its answer, absent where the record does not say.
    pub answered: Option<bool>,
    /// The answer is there, and no message says yet what came of it.
    #[serde(default)]
    pub waits: bool,
    pub last: Last,
    pub at: (i64, i64),
    pub health: Option<i64>,
    #[serde(default)]
    pub bag: Vec<(String, i64)>,
    pub worn: Option<Vec<(String, String)>>,
    #[serde(default)]
    pub levels: Vec<(String, i64)>,
    /// The tiles that it told of anew: where, what is there, and how.
    #[serde(default)]
    pub seen: Vec<(i64, i64, Option<String>, String)>,
    /// What a person put into it.
    #[serde(default)]
    pub beside: Vec<String>,
}

/// What a message says of the action before it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Last {
    pub what: String,
    pub action: Option<String>,
    pub why: Option<String>,
    pub actions: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct At {
    pub run: String,
    pub turn: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct End {
    pub run: String,
    pub turn: Option<String>,
    pub reached: bool,
    pub last: Last,
}

/// **One line of a game**, in the record's order.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub(crate) enum Line {
    Game {
        goal: Goal,
    },
    State(Box<State>),
    Flush {},
    Other(At),
    End(End),
    Break {},
    /// One that this server does not know is passed over (contract section
    /// 2.8).
    #[serde(other)]
    Unknown,
}

/// **The whole of one game**, none where the program knows none in the run.
pub(crate) async fn whole(
    program: &Program,
    store: &Store,
    dir: &Path,
    agent: &AgentId,
    run: &RunRow,
) -> anyhow::Result<Result<Option<Vec<Line>>, Failed>> {
    Ok(match read(program, store, dir, agent, run).await? {
        Ok(Some(answer)) => answer.each().map(Some),
        Ok(None) => Ok(None),
        Err(failed) => Err(failed),
    })
}

/// The program's answer to `herobench` of one run.
async fn read(
    program: &Program,
    store: &Store,
    dir: &Path,
    agent: &AgentId,
    run: &RunRow,
) -> anyhow::Result<Result<Option<Answer>, Failed>> {
    let Some(name) = run.run_id.as_deref() else {
        return Ok(Ok(None));
    };
    let mut runs = Vec::new();
    // One that plays on is read after the run that it left.
    if let Some((from, _)) = run.facts.replay.as_ref().and_then(|r| r.source.as_ref()) {
        let from = store.run_named(agent, from).await?;
        runs.extend(from.filter(|from| from.dropped.is_none()));
    }
    runs.push(run.clone());
    let records = runs.iter().map(|run| Record {
        bytes: RunBytes::of(dir, agent.as_str(), run),
        committed: run.file_bytes,
    });
    let answer = program
        .ask_of(&["herobench"], records.collect(), &["--run", name], None)
        .await;
    Ok(match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(failed) if failed.is(NO_GAME) => Ok(None),
        Err(failed) => Err(failed),
    })
}
