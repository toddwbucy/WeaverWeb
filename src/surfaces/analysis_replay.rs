//! conforms: web-a-replay-is-asked-as-the-link-says
//!
//! **A replay, from its plan to the agent's answer** (Spec 7.16;
//! `weaver-link-Spec` section 5). It runs apart from the request that began it,
//! so a page may be left and what became of it is found again. Nothing here
//! unloads an agent, and no page begins one yet.

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::watch;
use tokio::time::Instant;

use super::analysis::Seams;
use super::analysis_plan;
use super::ask::{in_its_words, runs_already, unconfirmed};
use crate::analysis::Failed;
use crate::conversations::Conversation;
use crate::link::frames::{Plane, VerbFault, VerbOutcome};
use crate::link::listener::{Act, Admission, Asker, Listener, VerbError};
use crate::link::replay_crossing::ReplayAsk;
use crate::replay_ask::{Came, Named, Place, Report, Step};
use crate::replay_stream::{self, Stream};
use crate::store::audit::Target;
use crate::store::{AgentId, Store};

/// **How long a lost answer waits for the agent's next `show`**, which its
/// appliance gives only once the replay's own start has ended: past the bound
/// that admin-con holds a verb to.
const LOST: Duration = Duration::from_secs(20 * 60);

/// **Between two asks for that `show`**, since one that is answered in
/// transition claims no state.
const AGAIN: Duration = match cfg!(test) {
    true => Duration::from_millis(50),
    false => Duration::from_secs(30),
};

/// **A replay to begin**: the turn of a conversation, for the person `by`. That
/// they may read the conversation is the caller's to have checked.
pub struct Begin {
    pub store: Store,
    pub seams: Seams,
    pub asker: Listener,
    pub by: Asker,
    pub agent: AgentId,
    pub conversation: Conversation,
    pub turn: String,
}

/// **Why no replay can be asked of the agent now**, or none where one can.
pub fn not_offered(asker: &Listener, agent: &AgentId) -> Option<&'static str> {
    match (
        asker.takes_replays(agent),
        asker.ceiling_carries(agent, &["replay"]),
    ) {
        (None, _) | (_, None) => {
            Some("The agent's appliance is not connected, so no replay can be asked for.")
        }
        (Some(false), _) => Some(
            "The agent's appliance does not take a replay yet. It needs a newer version of the agent's programs.",
        ),
        (_, Some(false)) => Some(
            "This agent was made before replays came, so its appliance does not allow one yet. The rule that lets this server ask must be laid anew there.",
        ),
        (Some(true), Some(true)) => None,
    }
}

/// What a person is told whose roles carry no replay.
const NOT_YOURS: &str = "Your roles on this agent do not carry a replay.";

/// **Begin a replay**, or say why not. The report says how far it comes. The
/// person's grant is read first, since a stream is large and the server has one
/// place, and it is read again at the ask, as every ask's is.
pub async fn begin(admission: Admission, begin: Begin) -> Result<Report, String> {
    let (store, by) = (&begin.store, &begin.by);
    let verbs = store.verbs_on(&by.person_id, &begin.agent).await;
    let verbs = verbs.map_err(|e| unread(&begin.agent, e))?;
    if !verbs.contains("replay") {
        let target = Target::Agent(begin.agent.as_str());
        let why = "the roles held on the agent do not carry the verb";
        let record = store.audit_refusal(by.principal(), target, "replay", why);
        record.await.map_err(|e| unread(&begin.agent, e))?;
        return Err(NOT_YOURS.to_owned());
    }
    if let Some(why) = not_offered(&begin.asker, &begin.agent) {
        return Err(why.to_owned());
    }
    let session = replay_stream::drawn().map_err(|failed| failed.said())?;
    let (step, seen) = watch::channel(Step::Making);
    let report = Report {
        agent: begin.agent.clone(),
        person_id: begin.by.person_id.clone(),
        at: Utc::now(),
        run: begin.conversation.run.clone(),
        turn: begin.turn.clone(),
        session: session.clone(),
        step: seen,
    };
    let place = begin.seams.replays.take(&report).map_err(|_| {
        "Another replay is being made ready on this server. Ask again when it has begun.".to_owned()
    })?;
    tokio::spawn(async move {
        let came = begin.run(admission, place, session, &step).await;
        step.send_replace(Step::Came(came));
    });
    Ok(report)
}

fn unread(agent: &AgentId, e: anyhow::Error) -> String {
    tracing::error!("{agent}: a replay is not begun, since the store failed: {e:#}");
    "The server could not read its own records, so nothing was asked. Try again.".to_owned()
}

/// What one ask came to.
enum Read {
    Came(Came),
    /// Nothing ran, and it may go once more: the same stream, or one made
    /// `anew` where the root program read this one and refused it.
    Again {
        why: String,
        anew: bool,
    },
    /// Whether it stands is not known, and the next `show` tells it.
    Lost,
}

impl Begin {
    async fn run(
        &self,
        admission: Admission,
        place: Place,
        mut session: String,
        step: &watch::Sender<Step>,
    ) -> Came {
        let mut stream = match self.made(session.clone()).await {
            Ok(stream) => Arc::new(stream),
            Err(why) => return Came::Refused(why),
        };
        step.send_replace(Step::Asked);
        let mut read = self.asked(admission, &stream).await;
        if let Read::Again { why, anew } = read {
            tracing::warn!("{}: a replay goes once more: {why}", self.agent);
            let Some(admission) = self.asker.admit_ask(&self.by.person_id) else {
                return Came::Refused(format!(
                    "The replay did not start, and this server takes no more asks at this moment. Ask again soon. The agent's appliance says: {why}"
                ));
            };
            if anew {
                // **A name that the agent has read is not used again**.
                step.send_replace(Step::Making);
                drop(stream);
                let made = match replay_stream::drawn() {
                    Ok(name) => {
                        session = name;
                        self.made(session.clone()).await
                    }
                    Err(failed) => Err(failed.said()),
                };
                stream = match made {
                    Ok(stream) => Arc::new(stream),
                    Err(why) => return Came::Refused(why),
                };
                step.send_replace(Step::Asked);
            }
            read = self.asked(admission, &stream).await;
        }
        // The stream is let go before the next one may be made.
        drop(stream);
        drop(place);
        match read {
            Read::Came(Came::Stands { run, turns, .. }) => Came::Stands {
                session,
                run,
                turns,
            },
            Read::Came(came) => came,
            Read::Again { why, .. } => Came::Refused(format!(
                "The replay did not start, though it was asked for twice. The agent's appliance says: {why}"
            )),
            Read::Lost => {
                step.send_replace(Step::Lost);
                self.settled(&session).await
            }
        }
    }

    /// **The stream, planned anew under the name that it stands under**, since
    /// the page's plan was asked under another and may be old. A stream does
    /// not say itself that its turn can be replayed.
    async fn made(&self, session: String) -> Result<Stream, String> {
        let Begin {
            store,
            seams,
            agent,
            conversation,
            turn,
            ..
        } = self;
        analysis_plan::ready(store, seams, agent, conversation, turn, &session).await?;
        let program = &seams.program;
        let dir = &seams.trace_store;
        let stream = replay_stream::make(program, store, dir, agent, conversation, turn, session);
        stream.await.map_err(|failed| match failed {
            Failed::PastBounds => "The conversation up to here could not be made ready within the time and the size that a replay is held to.".to_owned(),
            failed => failed.said(),
        })
    }

    async fn asked(&self, admission: Admission, stream: &Arc<Stream>) -> Read {
        let act = Act::Replay(ReplayAsk::of(stream.clone()));
        let asked = self
            .asker
            .ask_as_person(admission, &self.by, &self.agent, act)
            .await;
        match asked {
            Ok(asked) => read(asked.answer().await),
            Err(refused) => read(Err(refused)),
        }
    }

    /// **What the agent's next `show` says of a lost answer**: the replay
    /// stands where `show` names it by the name that this server drew, and
    /// where it names another, or none, it does not.
    async fn settled(&self, session: &str) -> Came {
        let lost = Instant::now();
        let seen = self.asker.replays_seen();
        let told = async {
            loop {
                if self.asker.connected(&self.agent, Plane::Admin) {
                    let _ = self.asker.verb(&self.agent, "show").await;
                }
                let said = seen.borrow().get(&self.agent).cloned();
                if let Some(said) = said.filter(|said| said.at > lost) {
                    return said.replay;
                }
                tokio::time::sleep(AGAIN).await;
            }
        };
        match tokio::time::timeout(LOST, told).await {
            Ok(Named::Stands(stands)) if stands.session == session => Came::Stands {
                session: stands.session,
                run: None,
                turns: stands.turns,
            },
            Ok(Named::Stands(_) | Named::None) => Came::Refused(
                "The answer was lost, and the agent says that no such replay stands. Ask again."
                    .to_owned(),
            ),
            Ok(Named::Unread) | Err(_) => Came::NotKnown,
        }
    }
}

/// **The agent's answer to a replay's ask, read** (`weaver-link-Spec` section
/// 5.5, the operator contract's section 8.21).
fn read(answer: Result<VerbOutcome, VerbError>) -> Read {
    let said = |said: &str| Read::Came(Came::Refused(said.to_owned()));
    let outcome = match answer {
        Ok(outcome) => outcome,
        Err(refused) if unconfirmed(&refused) => return Read::Lost,
        Err(VerbError::Fault(fault)) => {
            return match fault.kind.as_str() {
                VerbFault::NOT_STARTED => Read::Again {
                    why: fault.message,
                    anew: false,
                },
                VerbFault::BUSY => said(
                    "The agent's appliance is busy with another replay or another command. Ask again when it has ended.",
                ),
                VerbFault::NOT_GRANTED => said(
                    "The agent's appliance does not allow a replay any more. The rule that lets this server ask must be laid anew there.",
                ),
                _ => Read::Came(Came::Refused(format!(
                    "The replay was not started: {}",
                    fault.message
                ))),
            };
        }
        Err(VerbError::NotGranted { .. }) => {
            return said(NOT_YOURS);
        }
        Err(refused) => {
            return Read::Came(Came::Refused(format!(
                "The replay was not started: {refused}."
            )));
        }
    };
    let of = |key: &str| outcome.answer.as_ref().and_then(|a| a.get(key));
    let text = |key: &str| of(key).and_then(|v| v.as_str());
    if outcome.exit_code == Some(0) {
        return Read::Came(Came::Stands {
            session: text("session").unwrap_or_default().to_owned(),
            run: text("run").map(str::to_owned),
            turns: of("turns").and_then(|t| t.as_u64()).unwrap_or(0),
        });
    }
    if runs_already(&outcome) {
        return said("The agent runs, and a replay needs it unloaded. Unload it and ask again.");
    }
    if text("kind") == Some("invocation_in_flight") {
        return said("Another command holds the agent. Ask again when it has ended.");
    }
    if text("kind") != Some("replay_refused") {
        let words = in_its_words(&outcome);
        return Read::Came(Came::Refused(format!(
            "The agent did not load for the replay. It says: {words}"
        )));
    }
    let two = |what: &str| {
        let plain = |key: &str| match of(key) {
            Some(serde_json::Value::String(text)) => text.clone(),
            Some(other) => other.to_string(),
            None => "one that it does not name".to_owned(),
        };
        let (recorded, declared) = (plain("recorded"), plain("declared"));
        Read::Came(Came::Refused(format!(
            "The agent was changed since this conversation, so it cannot be replayed. {what} was {recorded} then and is {declared} now."
        )))
    };
    match text("cause") {
        // What the agent was handed is not a stream as it reads one.
        Some("frame" | "digest" | "stream") => Read::Again {
            why: in_its_words(&outcome),
            anew: true,
        },
        Some("model") => two("Its model"),
        Some("context") => two("The size of its context"),
        cause => Read::Came(Came::Refused(format!(
            "The agent refused what it was sent, so nothing was started. It names: {}",
            cause.unwrap_or("nothing")
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn outcome(exit: i32, answer: serde_json::Value) -> Result<VerbOutcome, VerbError> {
        Ok(VerbOutcome {
            verb: "replay".to_owned(),
            agent: "a1".to_owned(),
            exit_code: Some(exit),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
            took: None,
        })
    }

    fn fault(kind: &str) -> Result<VerbOutcome, VerbError> {
        Err(VerbError::Fault(VerbFault {
            kind: kind.to_owned(),
            message: "its own words".to_owned(),
        }))
    }

    /// **Every answer has its own sentence**, what ran nothing goes once more,
    /// and what may stand is left to the next `show`.
    ///
    /// Perturbations: read `unknown` as a refusal, or `not_started` as lost.
    #[test]
    fn every_answer_is_read_as_the_link_says() {
        let refused = |answer| match read(answer) {
            Read::Came(Came::Refused(said)) => said,
            _ => panic!("no refusal"),
        };
        let cause = |cause: &str| outcome(1, json!({"kind": "replay_refused", "cause": cause}));
        for (answer, holds) in [
            (fault("busy"), "busy with another replay"),
            (fault("not_granted"), "laid anew"),
            (fault("outside_ceiling"), "its own words"),
            (
                outcome(1, json!({"kind": "agent_running"})),
                "needs it unloaded",
            ),
            (
                outcome(1, json!({"kind": "invocation_in_flight"})),
                "Another command",
            ),
            (
                outcome(1, json!({"kind": "gpu_busy", "card": 1})),
                "gpu_busy (card 1)",
            ),
            (cause("go_on"), "It names: go_on"),
            (
                outcome(
                    1,
                    json!({"kind": "replay_refused", "cause": "model",
                                  "recorded": "one", "declared": "two"}),
                ),
                "Its model was one then and is two now",
            ),
            (
                outcome(
                    1,
                    json!({"kind": "replay_refused", "cause": "context",
                                  "recorded": 8192, "declared": 4096}),
                ),
                "was 8192 then and is 4096 now",
            ),
            (Err(VerbError::NotConnected), "no admin-con is connected"),
            (
                Err(VerbError::NotGranted {
                    verb: "replay".to_owned(),
                }),
                "Your roles",
            ),
        ] {
            let said = refused(answer);
            assert!(said.contains(holds), "{holds}: {said}");
        }
        for (again, new) in [
            (fault("not_started"), false),
            (cause("frame"), true),
            (cause("digest"), true),
            (cause("stream"), true),
        ] {
            assert!(matches!(read(again), Read::Again { anew, .. } if anew == new));
        }
        for lost in [fault("unknown"), fault("fault"), Err(VerbError::Unanswered)] {
            assert!(matches!(read(lost), Read::Lost));
        }
        let stands = outcome(
            0,
            json!({"kind": "replaying", "run": "r-replay", "turns": 3}),
        );
        let Read::Came(Came::Stands { run, turns, .. }) = read(stands) else {
            panic!("it stands");
        };
        assert_eq!((run.as_deref(), turns), (Some("r-replay"), 3));
    }
}
