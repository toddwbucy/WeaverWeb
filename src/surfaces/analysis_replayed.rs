//! conforms: web-a-replay-stands-under-its-conversation
//!
//! **The replays of the open conversation** (Spec 6.7), each a line under its
//! turns: when it was made, up to which turn, and what the analysis program
//! says that it came to. No line holds a word that a replay wrote.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::analysis::{Seams, began};
use super::unshown::plain;
use crate::analysis::Failed;
use crate::conversations::{self, Conversation, PlayedAgain};
use crate::store::{AgentId, Store};

/// The replays that stand under a conversation. The trace store page lists
/// every one.
const SHOWN: usize = 3;
/// How long an answer that failed stands before the program is asked again, so
/// that not every turn's page waits for it.
const ANEW: Duration = Duration::from_secs(300);
/// The results that are kept. Each is asked once more past it.
const KEPT: usize = 512;

/// **What each whole replay came to**, by its run and the conversation's: two
/// traces that have ended say the same at every ask, and the page is drawn
/// anew for each turn.
#[derive(Clone, Default)]
pub(crate) struct Results(Arc<Mutex<HashMap<Of, Kept>>>);

/// The agent, the replay's run and the conversation's.
type Of = (AgentId, String, String);
/// What is said, and when it was where that is a failure.
type Kept = (String, Option<Instant>);

/// The program's line on a replay (contract section 2.8).
#[derive(Deserialize)]
struct Came {
    state: String,
    words: String,
    tied: Option<String>,
    differed: Option<Differed>,
    reason: Option<String>,
    why: Option<String>,
}

#[derive(Deserialize)]
struct Differed {
    turn: Option<String>,
    layer: Option<u64>,
}

impl Came {
    fn said(&self) -> String {
        let came = match self.state.as_str() {
            "followed" => "Every word came out again.".to_owned(),
            "differed" => match &self.differed {
                Some(Differed { layer: Some(n), .. }) => format!(
                    "Every word came out again, but the model's inner values were not the same, first in its layer {n}."
                ),
                Some(Differed { turn: Some(t), .. }) => format!(
                    "The model chose otherwise in turn {}.",
                    plain(t.strip_prefix("t-").unwrap_or(t))
                ),
                _ => "The model chose otherwise.".to_owned(),
            },
            "stopped" => {
                let why = self.why.as_ref().or(self.reason.as_ref());
                let why = why.map_or(String::new(), |why| {
                    format!(" The agent says: {}", plain(why))
                });
                format!("It could not be judged. That does not mean that the two differ.{why}")
            }
            "not_ended" => "It was stopped before its end.".to_owned(),
            _ => plain(&self.words),
        };
        match self.tied.as_deref() {
            Some("not_shown") => format!(
                "{came} Nothing in its trace shows that it was made from this conversation: only its name says so."
            ),
            _ => came,
        }
    }
}

/// **The lines under the open conversation**, newest first.
pub(super) async fn under(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    open: &Conversation,
    now: DateTime<Utc>,
) -> anyhow::Result<Vec<String>> {
    let mut found = conversations::played_again(store, id, &open.run, SHOWN + 1).await?;
    let more = found.len() > SHOWN;
    found.truncate(SHOWN);
    let mut lines = Vec::new();
    for replay in &found {
        let at = match replay.trace.began {
            Some(at) => format!(" on {}", began(Some(at), now)),
            None => String::new(),
        };
        let came = result(seams, id, open, replay).await;
        lines.push(format!(
            "Played again{at}, up to turn {}. {came}",
            replay.through
        ));
    }
    if more {
        lines.push("Its older replays are on the trace store page.".to_owned());
    }
    Ok(lines)
}

async fn result(seams: &Seams, id: &AgentId, open: &Conversation, replay: &PlayedAgain) -> String {
    if !replay.closed {
        return "It has not ended yet.".to_owned();
    }
    let of = (id.clone(), replay.trace.run.clone(), open.run.clone());
    if let Some((said, failed)) = seams.results.0.lock().unwrap().get(&of)
        && failed.is_none_or(|at| at.elapsed() < ANEW)
    {
        return said.clone();
    }
    let turn = format!("t-{}", replay.through);
    let of_both = [&replay.trace, open].map(|c| c.record(&seams.trace_store, id));
    let options = ["--run", open.run.as_str(), "--turn", &turn];
    let asked = seams
        .program
        .ask_of(&["replay-result"], of_both.into(), &options, None);
    let came = asked.await.and_then(|answer| {
        let came = answer.of::<Came>("replay_result")?.pop();
        came.ok_or_else(|| Failed::Broke("its answer holds no result".to_owned()))
    });
    let kept = match came {
        Ok(came) => (came.said(), None),
        Err(failed) => {
            let why = plain(&failed.said());
            let said = format!("What it came to is not known. {why}");
            (said, Some(Instant::now()))
        }
    };
    let mut results = seams.results.0.lock().unwrap();
    if results.len() >= KEPT {
        results.clear();
    }
    results.insert(of, kept.clone());
    kept.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// **Every state has its sentence**, a later one the program's own, and one
    /// that only its name ties to the conversation says so.
    ///
    /// Perturbations: read one that could not be judged as a difference; or
    /// say nothing of a replay that nothing ties.
    #[test]
    fn every_state_has_its_sentence() {
        let said = |of| serde_json::from_value::<Came>(of).unwrap().said();
        let layer = json!({"layer": 4});
        for (of, words) in [
            (
                json!({"state": "followed", "words": "w"}),
                "Every word came out again.",
            ),
            (
                json!({"state": "differed", "words": "w", "differed": layer}),
                "first in its layer 4",
            ),
            (
                json!({"state": "stopped", "words": "w", "reason": "identity_refused"}),
                "not mean that the two differ. The agent says: identity_refused",
            ),
            (
                json!({"state": "not_ended", "words": "w"}),
                "stopped before its end",
            ),
            (
                json!({"state": "later", "words": "Its own words."}),
                "Its own words.",
            ),
            (
                json!({"state": "followed", "words": "w", "tied": "not_shown"}),
                "only its name says so",
            ),
        ] {
            let told = said(of);
            assert!(told.contains(words), "{words}: {told}");
        }
    }
}
