//! conforms: web-one-replay-is-made-at-a-time
//!
//! **The replays that this server asks, and those that its agents name**
//! (Spec 7.16). One replay is made and asked at a time in the whole server,
//! since its stream stands in memory until it is answered. What an agent says
//! of a replay that stands is read from its `show`, whoever asked it.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::watch;
use tokio::time::Instant;

use crate::store::AgentId;

/// **A replay under way**: whose it is, of what, and how far it came.
#[derive(Debug, Clone)]
pub struct Report {
    pub agent: AgentId,
    pub person_id: String,
    pub at: DateTime<Utc>,
    /// The run and the turn it goes back to.
    pub run: String,
    pub turn: String,
    /// The second trace's session. A stream made anew has another, which
    /// [`Came::Stands`] names.
    pub session: String,
    pub step: watch::Receiver<Step>,
}

/// **How far a replay's ask came.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The analysis program plans it and makes its stream.
    Making,
    /// It is asked of the agent, whose model loads once the stream is there.
    Asked,
    /// Its answer was lost, and the agent's next `show` tells what became of
    /// it.
    Lost,
    Came(Came),
}

/// **What became of the ask**, which is not how the replay ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Came {
    /// The replay stands. The run is the second trace's, or none where the
    /// answer was lost and `show` told it.
    Stands {
        session: String,
        run: Option<String>,
        turns: u64,
    },
    /// Nothing stands, and why, in a sentence for the page.
    Refused(String),
    /// Whether it stands could not be learned.
    NotKnown,
}

/// **The server's one place for a replay**, and the last one of each agent, in
/// memory alone.
#[derive(Clone, Default)]
pub struct Replays(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    now: Option<AgentId>,
    last: HashMap<AgentId, Report>,
}

/// The place, given back when it is dropped.
pub struct Place(Replays);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().now = None;
    }
}

impl Replays {
    /// **The place for the replay `report`**, or the one that has it.
    pub fn take(&self, report: &Report) -> Result<Place, Box<Report>> {
        let mut held = self.0.lock().unwrap();
        if let Some(now) = held.now.as_ref().and_then(|agent| held.last.get(agent)) {
            return Err(Box::new(now.clone()));
        }
        held.now = Some(report.agent.clone());
        held.last.insert(report.agent.clone(), report.clone());
        Ok(Place(self.clone()))
    }

    /// The last replay asked of `agent` since this server started.
    pub fn last(&self, agent: &AgentId) -> Option<Report> {
        self.0.lock().unwrap().last.get(agent).cloned()
    }
}

/// **What an agent last said of a replay**, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub at: Instant,
    pub replay: Named,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Named {
    /// None stands.
    None,
    Stands(Stands),
    /// It names one that does not read, so one stands and no more is known.
    Unread,
}

/// **A replay that stands**, `show`'s member `replay` (the operator contract's
/// section 8.21).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Stands {
    pub session: String,
    pub source: crate::link::replay::Source,
    pub turns: u64,
    pub done: u64,
    pub outcome: Option<Outcome>,
}

/// How a replay ended, by the contract's word, with what stands beside it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Outcome {
    pub kind: String,
    pub divergence: Option<Value>,
    pub reason: Option<Value>,
}

/// **What admin's answer to `verb` at exit 0 says of a replay**, or none where
/// it says nothing. A `show` in transition claims no state and says nothing.
pub(crate) fn said_of(verb: &str, answer: &Value) -> Option<Named> {
    let kind = answer.get("kind").and_then(Value::as_str);
    let read = |of: &Value| match Stands::deserialize(of) {
        Ok(stands) => Named::Stands(stands),
        Err(_) => Named::Unread,
    };
    match (verb, kind) {
        ("show", Some("state")) => Some(match answer.get("replay") {
            None | Some(Value::Null) => Named::None,
            Some(of) => read(of),
        }),
        ("replay", Some("replaying")) => {
            let mut of = answer.clone();
            of["done"] = 0.into();
            Some(read(&of))
        }
        ("unload" | "force-unload", _) => Some(Named::None),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(agent: &str) -> Report {
        Report {
            agent: agent.parse().unwrap(),
            person_id: "pe-0123456789abcdef".to_owned(),
            at: Utc::now(),
            run: "r".to_owned(),
            turn: "t-1".to_owned(),
            session: "replay-0000000000000001".to_owned(),
            step: watch::channel(Step::Making).1,
        }
    }

    /// **The server has one place**, whichever agent is asked, and the one who
    /// comes second learns who has it. It is free again once it is given back,
    /// and the last replay of an agent is still found.
    ///
    /// Perturbation: give a place for each agent, or give none back.
    #[test]
    fn one_replay_has_the_place() {
        let replays = Replays::default();
        let (first, second) = ("ag-0000000000000001", "ag-0000000000000002");
        let place = replays.take(&report(first)).ok().unwrap();
        for agent in [first, second] {
            let has = replays.take(&report(agent)).err().unwrap();
            assert_eq!(has.agent.as_str(), first);
        }
        assert!(replays.last(&second.parse().unwrap()).is_none());
        drop(place);
        assert!(replays.take(&report(second)).is_ok());
        assert!(replays.last(&first.parse().unwrap()).is_some());
    }

    /// **An agent's answers say whether a replay stands**, by the contract's
    /// own examples. A `show` in transition says nothing, and a member that
    /// does not read is a replay that stands.
    ///
    /// Perturbation: read a member that does not read as no replay.
    #[test]
    fn an_answer_says_whether_a_replay_stands() {
        let source = json!({"session": "s-a1", "run": "r", "through": 1});
        let shown = |replay: Value| json!({"kind": "state", "state": "active", "replay": replay});
        let stands = |outcome: Value| {
            json!({"session": "s-a1.replay-1", "source": source, "turns": 40, "done": 17,
                   "outcome": outcome})
        };
        match said_of("show", &shown(stands(Value::Null))) {
            Some(Named::Stands(s)) => {
                assert_eq!(
                    (s.session.as_str(), s.turns, s.done),
                    ("s-a1.replay-1", 40, 17)
                );
                assert_eq!((s.source.through, s.outcome), (1, None));
            }
            other => panic!("{other:?}"),
        }
        match said_of("show", &shown(stands(json!({"kind": "certified"})))) {
            Some(Named::Stands(s)) => assert_eq!(s.outcome.unwrap().kind, "certified"),
            other => panic!("{other:?}"),
        }
        let replaying = json!({"kind": "replaying", "run": "r-replay", "session": "s-a1.replay-1",
                               "source": source, "turns": 1});
        match said_of("replay", &replaying) {
            Some(Named::Stands(s)) => assert_eq!((s.turns, s.done, s.outcome), (1, 0, None)),
            other => panic!("{other:?}"),
        }
        assert_eq!(
            said_of("show", &shown(json!({"a": 1}))),
            Some(Named::Unread)
        );
        let unloaded = json!({"kind": "state", "state": "unloaded"});
        assert_eq!(said_of("show", &unloaded), Some(Named::None));
        assert_eq!(
            said_of("unload", &json!({"kind": "left"})),
            Some(Named::None)
        );
        assert_eq!(said_of("show", &json!({"kind": "in_transition"})), None);
        assert_eq!(said_of("load", &json!({"kind": "ready"})), None);
    }
}
