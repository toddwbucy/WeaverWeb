//! conforms: web-one-replay-is-made-at-a-time
//!
//! **The replays that this server asks, and those that its agents name**
//! (Spec 7.16). One replay is made and asked at a time in the whole server,
//! since its stream stands in memory until it is answered. What an agent says
//! of a replay that stands is read from its `show`, whoever asked it.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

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
    /// The agent ran, and the person was told that it is unloaded first.
    pub unloads: bool,
    pub step: watch::Receiver<Step>,
    /// When the agent's answer came, set before the step tells it.
    pub came: Arc<OnceLock<Instant>>,
    /// The talk goes on after it with a message of the person's.
    pub on: Option<PlaysOn>,
}

/// **The message that a talk goes on with**, and how far it came.
#[derive(Debug, Clone)]
pub struct PlaysOn {
    pub words: Words,
    pub sent: watch::Receiver<Sent>,
}

/// **What a person wrote for the agent**, which stands in memory until it is
/// sent and enters no log, no record and no address. Its `Debug` names no part
/// of it.
#[derive(Clone, PartialEq, Eq)]
pub struct Words(pub String);

impl std::fmt::Debug for Words {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Words(..)")
    }
}

/// **How far the message of a talk that plays on came.** It goes only once the
/// agent says that every earlier turn came out again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sent {
    Waits,
    /// The agent takes messages, and this one is on its way.
    Going,
    /// The agent's gate has it, and the agent has not closed the turn yet.
    Given,
    Sent,
    /// It did not reach the agent, and why.
    Failed(String),
    /// It left, and its answer was lost: the agent may have it.
    NotKnown,
    /// The talk did not open, so nothing was sent. The replay's own outcome
    /// says why.
    NotOpened,
}

/// **How far a replay's ask came.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The agent is unloaded, since a replay needs its model.
    Unloading,
    /// The analysis program plans it and makes its stream.
    Making,
    /// It is asked of the agent, whose model loads once the stream is there.
    Asked,
    /// Its answer was lost, and the agent's next `show` tells what became of
    /// it.
    Lost,
    /// What became of it, and the stage it had come to.
    Came(Stage, Came),
}

/// **The stages of a replay's start**, in their order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Unload,
    Make,
    Load,
}

impl Report {
    /// The run that stands for it, once the agent took it.
    pub fn new_run(&self) -> Option<String> {
        match &*self.step.borrow() {
            Step::Came(_, Came::Stands { run, .. }) => run.clone(),
            _ => None,
        }
    }

    /// Whether what it came to will be told shortly. One whose task is gone is
    /// told no more.
    fn is_not_told(&self) -> bool {
        !matches!(*self.step.borrow(), Step::Came(..) | Step::Lost)
            && self.step.has_changed().is_ok()
    }

    /// **What its person wrote and nobody received**, for them alone.
    pub fn unsent(&self, person: &str) -> Option<&Words> {
        let on = self.on.as_ref().filter(|_| self.person_id == person)?;
        let over = matches!(&*self.step.borrow(), Step::Came(_, came) if !matches!(came, Came::Stands { .. }));
        match &*on.sent.borrow() {
            Sent::Failed(_) | Sent::NotOpened => Some(&on.words),
            Sent::Waits if over => Some(&on.words),
            _ => None,
        }
    }
}

impl Step {
    pub fn stage(&self) -> Stage {
        match self {
            Step::Unloading => Stage::Unload,
            Step::Making => Stage::Make,
            Step::Asked | Step::Lost => Stage::Load,
            Step::Came(stage, _) => *stage,
        }
    }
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

/// **An agent loaded again after its replay**, and how far that came.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Again {
    /// The replay's run ends first.
    Unloading,
    Loading,
    Loaded,
    /// It stopped, at the unload or at the load, and why.
    Failed(Stage, String),
}

impl Again {
    fn ended(&self) -> bool {
        matches!(self, Again::Loaded | Again::Failed(..))
    }
}

/// **A load after a replay**, as its page follows it.
#[derive(Debug, Clone)]
pub struct Reload {
    /// A replay was unloaded first.
    pub unloads: bool,
    /// The conversation's run and turn that the page stood on, where it named
    /// one.
    pub of: (Option<String>, Option<String>),
    step: watch::Receiver<(Again, Instant)>,
}

impl Reload {
    /// How far it came, and since when.
    pub fn step(&self) -> (Again, Instant) {
        self.step.borrow().clone()
    }
}

/// **When an agent was last heard to run, and when to be unloaded**, so that
/// what a load came to is told no longer than it is true.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stood {
    pub ran: Option<Instant>,
    pub unloaded: Option<Instant>,
}

/// Why no place is given for a replay.
#[derive(Debug)]
pub enum Taken {
    /// The replay that has the place.
    By(Box<Report>),
    /// The agent is being loaded after its last one.
    Loads,
    /// None may be begun on the agent now, and why.
    Withheld(&'static str),
}

/// **The server's one place for a replay**, the last one of each agent, and
/// the load that follows it, in memory alone.
#[derive(Clone, Default)]
pub struct Replays(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    now: Option<AgentId>,
    last: HashMap<AgentId, Report>,
    again: HashMap<AgentId, Reload>,
    heard: HashMap<AgentId, Instant>,
}

/// The place, given back when it is dropped.
pub struct Place(Replays);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().now = None;
    }
}

impl Replays {
    /// **The place for the replay `report`**, or the one that has it. What the
    /// agent's last one came to is looked at as the place is given, since a
    /// press may have looked before that could be read (#775): one whose answer
    /// is there and not told yet has its agent still, and `withheld` judges one
    /// that is told. One whose answer was lost has it no more.
    pub fn take(
        &self,
        report: &Report,
        withheld: impl FnOnce(Option<&Report>) -> Option<&'static str>,
    ) -> Result<Place, Taken> {
        let mut held = self.0.lock().unwrap();
        if let Some(now) = held.now.as_ref().and_then(|agent| held.last.get(agent)) {
            return Err(Taken::By(Box::new(now.clone())));
        }
        if held.again.get(&report.agent).is_some_and(runs) {
            return Err(Taken::Loads);
        }
        let last = held.last.get(&report.agent);
        if let Some(last) = last.filter(|last| last.is_not_told()) {
            return Err(Taken::By(Box::new(last.clone())));
        }
        if let Some(why) = withheld(last) {
            return Err(Taken::Withheld(why));
        }
        held.now = Some(report.agent.clone());
        held.last.insert(report.agent.clone(), report.clone());
        held.again.remove(&report.agent);
        Ok(Place(self.clone()))
    }

    /// The last replay asked of `agent` since this server started.
    pub fn last(&self, agent: &AgentId) -> Option<Report> {
        self.0.lock().unwrap().last.get(agent).cloned()
    }

    /// Whether a replay is made ready for `agent` now.
    pub fn makes(&self, agent: &AgentId) -> bool {
        self.0.lock().unwrap().now.as_ref() == Some(agent)
    }

    /// **The load after a replay begins**, or none where one runs or a replay is
    /// made ready for the agent. One whose task is gone has ended, whatever it
    /// said last.
    pub fn load_again(
        &self,
        agent: &AgentId,
        unloads: bool,
        of: (Option<String>, Option<String>),
    ) -> Option<watch::Sender<(Again, Instant)>> {
        let mut held = self.0.lock().unwrap();
        if held.now.as_ref() == Some(agent) || held.again.get(agent).is_some_and(runs) {
            return None;
        }
        let from = match unloads {
            true => Again::Unloading,
            false => Again::Loading,
        };
        let (step, seen) = watch::channel((from, Instant::now()));
        let reload = Reload {
            unloads,
            of,
            step: seen,
        };
        held.again.insert(agent.clone(), reload);
        Some(step)
    }

    /// The last load after a replay.
    pub fn again(&self, agent: &AgentId) -> Option<Reload> {
        self.0.lock().unwrap().again.get(agent).cloned()
    }

    /// Whether such a load runs now.
    pub fn loads(&self, agent: &AgentId) -> bool {
        self.0.lock().unwrap().again.get(agent).is_some_and(runs)
    }

    /// **Whether the agent may be asked anew how it stands**, once in each
    /// `every`, whoever reads the page.
    pub fn asks_anew(&self, agent: &AgentId, every: Duration) -> bool {
        let mut held = self.0.lock().unwrap();
        let due = held.heard.get(agent).is_none_or(|at| at.elapsed() >= every);
        if due {
            held.heard.insert(agent.clone(), Instant::now());
        }
        due
    }
}

fn runs(reload: &Reload) -> bool {
    !reload.step.borrow().0.ended() && reload.step.has_changed().is_ok()
}

/// **What an agent last said of a replay**, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub at: Instant,
    pub replay: Named,
    /// The replay that stood last and stands no more. Without an outcome, how
    /// it came out was not heard before it was unloaded.
    pub ended: Option<Stands>,
    /// The run that the agent named as loaded, none where it named none.
    pub run: Option<String>,
}

impl Seen {
    /// What the agent says now, after what it said before.
    pub(crate) fn after(before: Option<&Seen>, replay: Named, run: Option<String>) -> Seen {
        let replay = match replay {
            Named::Stands(stands) => {
                // What its lines said stays with the same replay.
                let mut heard = match before.map(|before| &before.replay) {
                    Some(Named::Stands(was))
                        if was.session == stands.session && was.heard.run == run =>
                    {
                        was.heard.clone()
                    }
                    _ => Box::new(Heard {
                        run: run.clone(),
                        ..Heard::default()
                    }),
                };
                heard.word = stands.done;
                Named::Stands(Stands { heard, ..stands })
            }
            other => other,
        };
        let ended = match (&replay, before) {
            (Named::Stands(_), _) | (_, None) => None,
            (_, Some(before)) => match &before.replay {
                Named::Stands(stood) => Some(stood.clone()),
                _ => before.ended.clone(),
            },
        };
        Seen {
            at: Instant::now(),
            replay,
            ended,
            run,
        }
    }

    /// **Whether the unload of `run` ended what stands**, which a line of an
    /// earlier replay, landed late, does not say. Where the agent named no run
    /// the two cannot be told apart.
    pub(crate) fn unloaded_with(&self, run: Option<&str>) -> bool {
        self.run.is_none() || self.run.as_deref() == run
    }

    /// What a line of a replay's trace adds: to the one that stands, or to the
    /// last one where its end lands after its unload.
    pub(crate) fn told(&self, kind: Option<&str>, raw: &Value) -> Option<Seen> {
        let mut seen = self.clone();
        match (&self.replay, &self.ended) {
            (Named::Stands(stands), _) => seen.replay = Named::Stands(stands.told(kind, raw)?),
            (_, Some(ended)) => seen.ended = Some(ended.told(kind, raw)?),
            _ => return None,
        }
        seen.at = Instant::now();
        Some(seen)
    }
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
    /// What this server heard beside it, which is no part of the member.
    #[serde(skip)]
    pub heard: Box<Heard>,
}

/// **What this server heard of a replay beside the agent's own word of it.**
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Heard {
    /// The run that the agent named beside it.
    pub run: Option<String>,
    /// The turns that its lines have said closed, by their numbers, but for the
    /// one at which it ended.
    pub closed: BTreeSet<u64>,
    /// The turns fed, as the agent itself last counted them.
    pub word: u64,
}

impl Stands {
    /// **Whether it plays on**: it stands then under its source's own session,
    /// where a replay alone has a name that was drawn for it (the operator
    /// contract's section 8.21.1).
    pub fn plays_on(&self) -> bool {
        self.session == self.source.session
    }

    /// **The agent talks**: it plays on, and every turn that it was fed came
    /// out again.
    pub fn talks(&self) -> bool {
        let certified = self.outcome.as_ref().map(|o| o.kind == "certified");
        self.plays_on() && certified == Some(true)
    }

    /// **How many turns are known to be fed**, once `turn` closed, itself among
    /// them where it was fed `whole`. Counted, and not read off the turn's
    /// number: `turns` and `done` are counts, and a turn that never reached the
    /// model holds a number that neither counts. It is the greatest of three: the
    /// agent's own word, the turns whose lines were heard, and **what the turn's
    /// place before the cut leaves**. The turns are fed in their order, and those
    /// still to come are at most the numbers after this one, up to the cut, so
    /// the rest were fed. A line that lands late, of a turn that the agent had
    /// counted, adds nothing to any of them (#769). Where turns without a model's
    /// call stand after this one, fewer may be said than were fed.
    fn fed(&self, turn: u64, whole: bool) -> u64 {
        let after = self.source.through.saturating_sub(turn);
        let open = after.saturating_add((!whole).into());
        let by_place = self.turns.saturating_sub(open);
        let heard = (self.heard.closed.len() as u64).min(self.turns);
        self.heard.word.max(heard).max(by_place)
    }

    /// **What a line of its own trace says of it**: a turn that closed was fed
    /// whole unless it was stopped or the replay ended there, and `replay.closed`
    /// holds the outcome (`weaver-diagnostic-Spec` section 3). None where the line changes nothing, or is another's.
    /// **A line of a talk that plays on is known by its run alone**, since two
    /// that go on from one conversation have its session both: where the agent
    /// named no run, only the agent itself says how that one comes out.
    pub(crate) fn told(&self, kind: Option<&str>, raw: &Value) -> Option<Stands> {
        if raw.get("session")?.as_str()? != self.session || self.outcome.is_some() {
            return None;
        }
        let run = raw.get("run").and_then(Value::as_str);
        if self.plays_on() && (run.is_none() || run != self.heard.run.as_deref()) {
            return None;
        }
        let mut told = self.clone();
        match kind? {
            "turn.closed" => {
                let turn = raw.get("turn")?.as_str()?.strip_prefix("t-")?;
                let turn = turn.parse().ok()?;
                let close = raw.pointer("/payload/close").and_then(Value::as_str);
                let whole = close != Some("stopped");
                if whole && !told.heard.closed.insert(turn) {
                    return None;
                }
                told.done = told.done.max(told.fed(turn, whole));
            }
            "replay.closed" => {
                let outcome = raw.pointer("/payload/outcome")?;
                let outcome = Outcome::deserialize(outcome).ok()?;
                // Every turn up to the cut came out again, so each was fed.
                // Otherwise the last one that closed is where it ended (#777),
                // which the agent does not count. An end between two turns reads
                // the same here, and says one fewer until the agent's next word.
                if outcome.kind == "certified" {
                    told.done = told.turns;
                } else if let Some(last) = told.heard.closed.pop_last() {
                    told.done = told.fed(last, false);
                }
                told.outcome = Some(outcome);
            }
            _ => return None,
        }
        (told != *self).then_some(told)
    }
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
            unloads: false,
            step: watch::channel(Step::Making).1,
            came: Arc::default(),
            on: None,
        }
    }

    /// **The server has one place**, whichever agent is asked, and the one who
    /// comes second learns who has it. It is free again once it is given back,
    /// and the last replay of an agent is still found.
    ///
    /// Perturbation: give a place for each agent, give none back, or give one
    /// while the agent is being loaded.
    #[test]
    fn one_replay_has_the_place() {
        let replays = Replays::default();
        let (first, second) = ("ag-0000000000000001", "ag-0000000000000002");
        let takes = |agent: &str| replays.take(&report(agent), |_| None);
        let place = takes(first).ok().unwrap();
        for agent in [first, second] {
            match takes(agent).err().unwrap() {
                Taken::By(has) => assert_eq!(has.agent.as_str(), first),
                other => panic!("{other:?}"),
            }
        }
        assert!(replays.last(&second.parse().unwrap()).is_none());
        let agent: AgentId = first.parse().unwrap();
        assert!(replays.load_again(&agent, true, (None, None)).is_none());
        drop(place);
        assert!(takes(second).is_ok());
        assert!(replays.last(&agent).is_some());
        // An agent that is being loaded is not taken for a replay.
        let load = replays.load_again(&agent, true, (None, None)).unwrap();
        assert!(replays.load_again(&agent, true, (None, None)).is_none());
        assert!(matches!(takes(first), Err(Taken::Loads)));
        load.send_replace((Again::Loaded, Instant::now()));
        assert!(takes(first).is_ok());
    }

    /// **An agent is given no new replay before its last one is told** (#775),
    /// though the place is free for another agent's. What was told is judged as
    /// the place is given. A lost answer holds nothing, and neither does a
    /// replay whose task is gone.
    ///
    /// Perturbations: give the agent's place whatever its last one says; hold it
    /// while a lost answer is looked for; or judge what was told only as a press
    /// begins.
    #[test]
    fn an_agents_last_replay_is_looked_at_as_the_place_is_given() {
        let replays = Replays::default();
        let (agent, other) = ("ag-0000000000000001", "ag-0000000000000002");
        let takes = |agent: &str| replays.take(&report(agent), |_| None).map(drop);
        let (step, seen) = watch::channel(Step::Asked);
        let mut last = report(agent);
        last.step = seen;
        drop(replays.take(&last, |_| None).ok().unwrap());
        // The answer is there, and nobody can read it yet.
        assert!(matches!(takes(agent), Err(Taken::By(_))));
        assert!(takes(other).is_ok());

        let came = Came::Refused("no".to_owned());
        step.send_replace(Step::Came(Stage::Load, came));
        let withheld = |last: Option<&Report>| last.map(|_| "not now");
        let refused = replays.take(&report(agent), withheld);
        assert!(matches!(refused, Err(Taken::Withheld("not now"))));
        assert!(!replays.makes(&agent.parse().unwrap()));

        step.send_replace(Step::Lost);
        assert!(takes(agent).is_ok());
        // That one's task is gone.
        assert!(takes(agent).is_ok());
    }

    /// **A replay's lines are counted, as the agent counts the turns fed**: a
    /// turn that never reached the model holds a number and is not among
    /// them, and a line of a turn that `show` has counted adds nothing.
    ///
    /// Perturbations: take the turn's number for the count, count each closed
    /// turn as one more, keep no line over the agent's next `show`, count from
    /// nothing a replay that was under way when it was first heard of, or add
    /// each line to what the agent had counted by then.
    #[test]
    fn a_replays_lines_are_counted_and_not_read_off_their_numbers() {
        let stands = |done: u64| {
            let stands = json!({"session": "s", "turns": 2, "done": done, "outcome": null,
                "source": {"session": "s-a1", "run": "r", "through": 3}});
            Named::Stands(serde_json::from_value(stands).unwrap())
        };
        let run = || Some("r-replay".to_owned());
        let closed = |seen: &Seen, turn: &str| {
            let line = json!({"session": "s", "run": "r-replay", "turn": turn});
            seen.told(Some("turn.closed"), &line)
        };
        let done = |seen: &Seen| match &seen.replay {
            Named::Stands(stands) => stands.done,
            other => panic!("{other:?}"),
        };

        // The first turn of the run never reached the model.
        let begun = Seen::after(None, stands(0), run());
        let second = closed(&begun, "t-2").unwrap();
        assert_eq!(done(&second), 1);
        let shown = Seen::after(Some(&second), stands(1), run());
        assert_eq!(closed(&shown, "t-2"), None);
        assert_eq!(done(&closed(&shown, "t-3").unwrap()), 2);

        // A line that lands after the agent's word of its turn.
        let shown = Seen::after(Some(&begun), stands(1), run());
        assert_eq!(done(&closed(&shown, "t-2").unwrap()), 1);

        // One turn was fed before this server heard of the replay.
        let shown = Seen::after(None, stands(1), run());
        assert_eq!(done(&closed(&shown, "t-3").unwrap()), 2);

        // That turn's own line lands after the first word (#769), and the turn
        // after it is still one more.
        let late = closed(&shown, "t-2").unwrap();
        assert_eq!(done(&late), 1);
        assert_eq!(done(&closed(&late, "t-3").unwrap()), 2);
    }

    /// **No line of a turn that was fed makes the count greater than that** (#769),
    /// whichever turns never reached the model, whatever the agent had counted
    /// as it was first heard of, and however late the lines land. Once it is
    /// certified, every turn is counted.
    ///
    /// Perturbations: add each line to what the agent had counted by then; take a
    /// turn's number for the count; or leave the count at the certified end.
    #[test]
    fn no_late_line_counts_a_turn_that_the_agent_had_counted() {
        const THROUGH: u64 = 5;
        for reached in 1..1u64 << THROUGH {
            let fed: Vec<u64> = (1..=THROUGH)
                .filter(|n| reached & (1 << (n - 1)) != 0)
                .collect();
            for (known, landed) in
                (0..=fed.len()).flat_map(|k| (0..=k).map(move |landed| (k, landed)))
            {
                let source = json!({"session": "s-a1", "run": "r", "through": THROUGH});
                let stands = json!({"session": "s", "turns": fed.len(), "done": known,
                    "outcome": null, "source": source});
                let stands = Named::Stands(serde_json::from_value(stands).unwrap());
                let mut seen = Seen::after(None, stands, Some("r-replay".to_owned()));
                // The lines of the turns from `landed` on are heard after it.
                for (before, turn) in fed.iter().enumerate().skip(landed) {
                    let line = json!({"session": "s", "run": "r-replay",
                        "turn": format!("t-{turn}")});
                    seen = seen.told(Some("turn.closed"), &line).unwrap();
                    let Named::Stands(told) = &seen.replay else {
                        panic!("{seen:?}");
                    };
                    let truly = known.max(before + 1) as u64;
                    let said = format!("{fed:?} {known} {landed} {turn}");
                    assert!((known as u64..=truly).contains(&told.done), "{said}");
                    // Exact where every later turn reached the model.
                    if fed.len() - before - 1 == (THROUGH - turn) as usize {
                        assert_eq!(told.done, truly, "{said}");
                    }
                }
                let end = json!({"session": "s", "run": "r-replay",
                    "payload": {"outcome": {"kind": "certified"}}});
                let ended = seen.told(Some("replay.closed"), &end).unwrap();
                let Named::Stands(told) = &ended.replay else {
                    panic!("{ended:?}");
                };
                assert_eq!(told.done, told.turns, "{fed:?} {known} {landed}");
            }
        }
    }

    /// **The turn at which a replay ends is not counted** (#777), unless it is
    /// certified: the agent closes it and counts the turns before it alone. So it
    /// is with a turn that is stopped, whose replay has no end. That holds
    /// whichever turns never reached the model and whatever the agent had counted
    /// as it was first heard of. A lost line makes the count smaller and never
    /// greater, and never smaller than the agent's own word.
    ///
    /// Perturbations: leave the count at such an end; leave out its turn and not
    /// its place; forget the agent's own word there; or count a stopped turn.
    #[test]
    fn the_turn_at_which_a_replay_ends_is_not_counted() {
        const THROUGH: u64 = 4;
        let line = |turn: u64, close: &str| {
            json!({"session": "s", "run": "r-replay", "turn": format!("t-{turn}"),
                "payload": {"close": close}})
        };
        let done = |seen: &Seen| match &seen.replay {
            Named::Stands(stands) => stands.done,
            other => panic!("{other:?}"),
        };
        for reached in 1..1u64 << THROUGH {
            let turns: Vec<u64> = (1..=THROUGH)
                .filter(|n| reached & (1 << (n - 1)) != 0)
                .collect();
            for (at, known) in (0..turns.len()).flat_map(|at| (0..=at).map(move |k| (at, k))) {
                let source = json!({"session": "s-a1", "run": "r", "through": THROUGH});
                let stands = json!({"session": "s", "turns": turns.len(), "done": known,
                    "outcome": null, "source": source});
                let stands = Named::Stands(serde_json::from_value(stands).unwrap());
                let first = Seen::after(None, stands, Some("r-replay".to_owned()));
                let told =
                    |seen: Seen, kind, raw: &Value| seen.told(Some(kind), raw).unwrap_or(seen);
                // Each of the lines after the agent's word is heard, or lost.
                let after = &turns[known..=at];
                for heard in 0..1u64 << after.len() {
                    let said = format!("{turns:?} {at} {known} {heard}");
                    let mut seen = first.clone();
                    for (n, turn) in after.iter().enumerate() {
                        if heard & (1 << n) != 0 && *turn != turns[at] {
                            seen = told(seen, "turn.closed", &line(*turn, "clean"));
                        }
                    }
                    // Exact where every line was heard from the start, or every
                    // later turn reached the model.
                    let later = turns.len() - at - 1 == (THROUGH - turns[at]) as usize;
                    let exact = heard + 1 == 1 << after.len() && (known == 0 || later);
                    let (mut ended, mut stopped) = (seen.clone(), seen);
                    if heard & (1 << (after.len() - 1)) != 0 {
                        ended = told(ended, "turn.closed", &line(turns[at], "clean"));
                        stopped = told(stopped, "turn.closed", &line(turns[at], "stopped"));
                    }
                    for kind in ["diverged", "abandoned"] {
                        let end = json!({"session": "s", "run": "r-replay",
                            "payload": {"outcome": {"kind": kind}}});
                        let ended = told(ended.clone(), "replay.closed", &end);
                        assert!((known..=at).contains(&(done(&ended) as usize)), "{said}");
                        assert!(!exact || done(&ended) as usize == at, "{said}");
                    }
                    assert!((known..=at).contains(&(done(&stopped) as usize)), "{said}");
                    assert!(!exact || done(&stopped) as usize == at, "{said}");
                }
            }
        }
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
