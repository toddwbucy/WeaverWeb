//! conforms: web-a-replay-is-planned-and-not-started
//!
//! **Whether a turn that is marked Replay can be replayed** (Spec 6.7), as
//! the analysis program plans it (`weaver-analysis-web-contract` section
//! 2.8). The plan is shown and nothing is started.

use std::path::Path;

use serde::Deserialize;
use tokio::time::Instant;

use super::analysis::{Seams, wall};
use super::analysis_marks::Judged;
use super::analysis_press::{judged_of, spelled};
use super::analysis_turn::Exchange;
use super::unshown::plain;
use crate::analysis::{Failed, WAITS};
use crate::conversations::{self, Conversation};
use crate::deadline;
use crate::store::{AgentId, Store};

/// The mark that asks for a replay, by the contract.
const REPLAY: &str = "replay";
/// The name and the device that the plan is asked with. No replay begins
/// under them, so they are nobody's. The name is as long as a real one, since
/// its length counts in the size that the plan judges.
const NOBODYS: &str = crate::replay_stream::NOBODYS;
const DEVICES: [&str; 2] = ["--devices", "0"];

/// One line `replay`.
#[derive(Deserialize)]
struct Plan {
    state: String,
    reason: Option<String>,
    why: Option<String>,
    #[serde(default)]
    runs_not_held: Vec<String>,
    last_turn: Option<String>,
    /// What the program adds to a `ready` line: the turn's state was short
    /// (`weaver-analysis-web-contract`, `state_lost`).
    note: Option<String>,
}

/// What the tab says of a replay of the open turn, and whether the way to it is
/// offered: also where the trace has no end yet, which the replay's own page
/// tells of.
pub(super) struct Planned {
    pub said: String,
    pub offered: bool,
}

/// **What the page says of a replay of `turn`**, or none where nobody's
/// Replay mark is in force there. `file` is the marks file, held by the
/// caller.
pub(super) async fn planned(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    file: &Path,
    judged: &[Judged],
) -> Option<Planned> {
    let here = || judged.iter().filter(|j| j.mark.turn == turn);
    if !here().any(|j| j.stands() && j.mark.mark == REPLAY) {
        return None;
    }
    // A mark that no longer counts has a line of its own in the plan, by the
    // same word.
    let desk = Desk {
        seams,
        id,
        conversation,
        turn,
        of_marks: here().filter_map(|j| j.reason.as_deref()).collect(),
        session: NOBODYS,
    };
    let (said, offered) = match desk.plan(store, file).await {
        Ok(plan) => {
            let last = desk.last_of(&plan).await;
            (plan.said(last), plan.state == "ready" || plan.open())
        }
        Err(failed) => (
            format!(
                "Whether this turn can be replayed is not known. {}",
                failed.said()
            ),
            false,
        ),
    };
    Some(Planned {
        said: plain(&said),
        offered,
    })
}

/// **Whether `turn` can be replayed under `session`, or why not**, asked anew
/// just before a start: the marks as they stand now, the traces as they stand
/// now, and the name that the replay will have.
pub(super) async fn ready(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    session: &str,
) -> Result<(), NotReady> {
    let known = async {
        let file = deadline::before(seams.marks.read(id), Instant::now() + WAITS).await;
        let file = file.map_err(|_| Failed::Busy)?.map_err(|e| {
            tracing::error!("an agent's marks could not be read: {}", e.kind());
            Failed::NoMarks
        })?;
        let judged = judged_of(seams, id, conversation, file.path()).await?;
        Ok::<_, Failed>((file, judged))
    };
    let (file, judged) = known.await.map_err(NotReady::from)?;
    let here = || judged.iter().filter(|j| j.mark.turn == turn);
    if !here().any(|j| j.stands() && j.mark.mark == REPLAY) {
        return Err(NotReady {
            why: "This turn is not marked for a replay any more.".to_owned(),
            open: false,
        });
    }
    let desk = Desk {
        seams,
        id,
        conversation,
        turn,
        of_marks: here().filter_map(|j| j.reason.as_deref()).collect(),
        session,
    };
    let plan = desk.plan(store, file.path()).await;
    let plan = plan?;
    if plan.state == "ready" {
        return Ok(());
    }
    let last = desk.last_of(&plan).await;
    Err(NotReady {
        why: plan.said(last),
        open: plan.open(),
    })
}

/// **Why a turn cannot be replayed now.** `open` where a trace that it needs
/// has no end, which the agent's unload may give it.
pub(super) struct NotReady {
    pub why: String,
    pub open: bool,
}

impl From<Failed> for NotReady {
    fn from(failed: Failed) -> NotReady {
        NotReady {
            why: failed.said(),
            open: false,
        }
    }
}

struct Desk<'a> {
    seams: &'a Seams,
    id: &'a AgentId,
    conversation: &'a Conversation,
    turn: &'a str,
    of_marks: Vec<&'a str>,
    /// The name that the plan is asked under.
    session: &'a str,
}

impl Desk<'_> {
    /// **The plan, asked with this conversation alone**, and once more with
    /// those that hold its standing instructions where the program names
    /// them.
    async fn plan(&self, store: &Store, file: &Path) -> Result<Plan, Failed> {
        let first = self.asked(file, &[]).await?;
        if first.runs_not_held.is_empty() {
            return Ok(first);
        }
        let beside = conversations::called(store, self.id, &first.runs_not_held).await;
        let beside = beside.map_err(|e| {
            tracing::error!("the earlier conversations of a plan could not be read: {e:#}");
            Failed::Unread
        })?;
        match beside.is_empty() {
            true => Ok(first),
            false => self.asked(file, &beside).await,
        }
    }

    async fn asked(&self, file: &Path, beside: &[Conversation]) -> Result<Plan, Failed> {
        let of = beside.iter().chain([self.conversation]);
        let records = of.map(|c| c.record(&self.seams.trace_store, self.id));
        let named = ["--as", self.session];
        let options = [&self.of_turn(self.turn)[..], &named, &DEVICES].concat();
        let args = ["replay-plan", spelled(file)?];
        let program = &self.seams.program;
        let answer = program.ask_of(&args, records.collect(), &options, None);
        let plans = answer.await?.of::<Plan>("replay")?;
        let of_mark = |plan: &Plan| {
            (plan.reason.as_deref()).is_some_and(|word| self.of_marks.contains(&word))
        };
        let plan = plans.into_iter().find(|plan| !of_mark(plan));
        plan.ok_or_else(|| {
            let how = "its answer lacks the plan it was asked for";
            tracing::error!("the analysis program failed: {how}");
            Failed::Broke(how.to_owned())
        })
    }

    fn of_turn<'a>(&'a self, turn: &'a str) -> [&'a str; 4] {
        ["--run", &self.conversation.run, "--turn", turn]
    }

    /// When the last turn began that can be replayed, where the plan names it.
    async fn last_of(&self, plan: &Plan) -> Option<String> {
        self.began(plan.last_turn.as_deref()?).await
    }

    /// When `turn` began, or none where that cannot be read.
    async fn began(&self, turn: &str) -> Option<String> {
        let record = self.conversation.record(&self.seams.trace_store, self.id);
        let options = [&self.of_turn(turn)[..], &["--brief"]].concat();
        let program = &self.seams.program;
        let answer = program
            .ask_of(&["chat"], vec![record], &options, None)
            .await;
        let exchange = answer.ok()?.of::<Exchange>("exchange").ok()?.pop()?;
        Some(
            wall(exchange.started_wall_ms)?
                .format("%-d %B, %H:%M UTC")
                .to_string(),
        )
    }
}

impl Plan {
    fn open(&self) -> bool {
        self.reason.as_deref() == Some("record_open")
    }

    /// **The plan in a sentence.** `last` is when the last turn began that
    /// can be replayed. A word that this page does not know shows the
    /// program's sentence as it stands.
    fn said(&self, last: Option<String>) -> String {
        if self.state == "ready" {
            return match &self.note {
                Some(note) => format!("This turn can be replayed. {note}"),
                None => "This turn can be replayed.".to_owned(),
            };
        }
        let why = match self.reason.as_deref() {
            Some("prompt_run_not_held") => "its standing instructions were given in an earlier conversation, and the trace of that one is not kept.".to_owned(),
            Some("prompt_not_known") => "the trace does not show which standing instructions it had.".to_owned(),
            Some("not_asked") => "the model was not asked anything in it.".to_owned(),
            Some("context_not_known") => "the trace does not say what the model was given after its context was emptied.".to_owned(),
            Some("further_model") => "the agent had asked a further model by then, and a conversation in which it did cannot be replayed yet.".to_owned(),
            Some("record_open") => "the trace that it needs has no end. It gets one when the agent is unloaded, and never where the agent broke off before that.".to_owned(),
            Some("run_plays_on") => return "This conversation was cut from another, and it is not yet possible to go back in it.".to_owned(),
            Some("record_past_bound") => "the trace that it needs is larger than the analysis program can read at once.".to_owned(),
            Some("record_broken") => "a part of the trace that it needs is missing.".to_owned(),
            Some("too_long") => match (&self.last_turn, last) {
                (Some(_), Some(at)) => format!("the conversation up to here is too long. The last turn that can be began on {at}."),
                (Some(_), None) => "the conversation up to here is too long. An earlier turn can be.".to_owned(),
                (None, _) => "the conversation is too long from its first turn on, so no turn of it can be.".to_owned(),
            },
            _ => match &self.why {
                Some(why) => return format!("This turn cannot be replayed. The analysis program says: {why}"),
                None => "the analysis program does not say why.".to_owned(),
            },
        };
        format!("This turn cannot be replayed: {why}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A turn whose state was short says so beside its plan**, in the
    /// program's own words, and a plan with no `note` says nothing more.
    ///
    /// Perturbation: leave the `note` out of the sentence.
    #[test]
    fn a_ready_plan_says_what_the_program_notes() {
        let note = "The agent's state was short from turn t-2 on. The replay gives again what \
                    the model was shown, and that is not all the record holds.";
        let line = serde_json::json!({
            "line": "replay", "run": "r", "turn": "t-2", "marks": [1], "state": "ready",
            "state_lost": {"sequence": "40", "first_missing": "31", "from_turn": "t-2"},
            "note": note,
        });
        let said = |line: serde_json::Value| {
            let plan: Plan = serde_json::from_value(line).unwrap();
            plan.said(None)
        };
        assert_eq!(said(line), format!("This turn can be replayed. {note}"));
        let bare = serde_json::json!({"line": "replay", "state": "ready"});
        assert_eq!(said(bare), "This turn can be replayed.");
    }

    /// **Each word of the contract's list has a sentence of its own**, and a
    /// word that is not on it, or none, shows the program's sentence.
    #[test]
    fn every_reason_has_its_sentence() {
        let said = |line: &str, last: Option<&str>| {
            let plan: Plan = serde_json::from_str(line).unwrap();
            plan.said(last.map(str::to_owned))
        };
        let of = |word: &str| {
            let line =
                format!(r#"{{"state":"refused","reason":"{word}","why":"the program's own"}}"#);
            said(&line, None)
        };
        for (word, holds) in [
            ("prompt_run_not_held", "that one is not kept"),
            ("prompt_not_known", "which standing instructions"),
            ("not_asked", "not asked anything"),
            ("context_not_known", "after its context was emptied"),
            ("further_model", "asked a further model by then"),
            ("too_long", "no turn of it can be"),
            ("record_open", "has no end"),
            ("record_broken", "is missing"),
            ("record_past_bound", "can read at once"),
            ("run_plays_on", "cut from another"),
        ] {
            let said = of(word);
            assert!(
                said.contains(holds) && !said.contains("own"),
                "{word}: {said}"
            );
        }
        for word in ["run_in_pieces", "not_replayable", "a_later_word"] {
            assert!(of(word).ends_with("says: the program's own"), "{word}");
        }
        let long = r#"{"state":"refused","reason":"too_long","last_turn":"t-9"}"#;
        assert!(said(long, Some("2 May, 16:41 UTC")).ends_with("began on 2 May, 16:41 UTC."));
        assert!(said(long, None).ends_with("An earlier turn can be."));
        assert!(said(r#"{"state":"refused"}"#, None).ends_with("does not say why."));
    }
}
