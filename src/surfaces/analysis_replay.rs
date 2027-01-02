//! conforms: web-a-replay-is-asked-as-the-link-says
//!
//! **A replay, from its plan to the agent's answer** (Spec 7.16;
//! `weaver-link-Spec` section 5). It runs apart from the request that began it,
//! so a page may be left and what became of it is found again. An agent that
//! runs is unloaded first, only where the person was asked, and is loaded again
//! only on a press of its own ([`super::analysis_replaying`]).

use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use tokio::sync::watch;
use tokio::time::Instant;

use super::analysis::Seams;
use super::analysis_plan::{self, NotReady};
use super::analysis_play_on::{self, Kept, NO_TURN};
use super::ask::{in_its_words, runs_already, unconfirmed};
use super::unshown::plain;
use crate::analysis::Failed;
use crate::conversations::{self, Conversation};
use crate::link::frames::{Plane, VerbFault, VerbOutcome};
use crate::link::listener::{Act, Admission, Asker, Listener, VerbError, stopped_at_save_point};
use crate::link::replay_crossing::ReplayAsk;
use crate::replay_ask::{
    Again, Came, Named, Place, PlaysOn, Replays, Report, Sent, Stage, Stands, Step, Taken, Words,
};
use crate::replay_stream::{self, Stream};
use crate::store::audit::Target;
use crate::store::identity::Author;
use crate::store::{AgentId, Store};

/// **How long a lost answer waits for the agent's next `show`**, which its
/// appliance gives only once the replay's own start has ended: past the bound
/// that admin-con holds a verb to.
const LOST: Duration = Duration::from_secs(22 * 60);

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
    /// The agent runs, and the person said yes to its unload.
    pub unloads: bool,
    /// The run that the page showed as loaded, which that unload ends.
    pub loaded: Option<String>,
    /// The talk goes on after the turn, with this message in place of the one
    /// that followed it.
    pub on: Option<Words>,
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
            "This agent was made before replays came, so its appliance does not allow one yet. Whoever keeps the appliance must first renew what it allows this server to ask.",
        ),
        (Some(true), Some(true)) => None,
    }
}

/// What a person is told whose roles carry no replay.
pub(super) const NOT_YOURS: &str = "Your roles on this agent do not carry a replay.";
/// What a person is told whose roles carry a replay and no unload.
pub(super) const NO_UNLOAD: &str =
    "The agent runs, and your roles on it do not carry the unload that a replay needs.";

/// What a person is told of an agent that was refused for its further model
/// (#686).
pub(super) const FURTHER_MODEL: &str = "This agent uses a further model, and an agent that has one cannot be replayed yet. Nothing was loaded.";

const LOADS: &str =
    "The agent is being loaded now, so no replay was begun. Ask again when that has ended.";

/// **How long a conversation that the unload has just ended waits for the end
/// of its trace**, which the feed brings after the unload's answer.
const ENDS: Duration = Duration::from_secs(60);

/// **An agent refused for its further model takes no replay** (#686), for any
/// turn, until it ran again, since it may then have none. What it says at rest
/// is no load. `last` is the last replay asked of it.
pub(super) fn further(
    asker: &Listener,
    last: Option<&Report>,
    agent: &AgentId,
) -> Option<&'static str> {
    let report = last?;
    let ran = asker.stood(agent).ran;
    if ran.is_some_and(|ran| Some(&ran) >= report.came.get()) {
        return None;
    }
    match &*report.step.borrow() {
        Step::Came(_, Came::Refused(why)) if why == FURTHER_MODEL => Some(FURTHER_MODEL),
        _ => None,
    }
}

/// **Begin a replay**, or say why not. The report says how far it comes. The
/// person's grant is read first, since a stream is large and the server has one
/// place, and it is read again at the ask, as every ask's is.
pub async fn begin(admission: Admission, begin: Begin) -> Result<Report, String> {
    let (store, by) = (&begin.store, &begin.by);
    let unload = begin.unloads.then_some(("unload", NO_UNLOAD));
    let talks = begin.on.is_some().then_some(("turn", NO_TURN));
    let needs = [Some(("replay", NOT_YOURS)), talks, unload];
    carried(store, by, &begin.agent, &needs).await?;
    if let Some(why) = not_offered(&begin.asker, &begin.agent) {
        return Err(why.to_owned());
    }
    if begin.on.is_some()
        && let Some(why) = analysis_play_on::not_offered(&begin.asker, &begin.agent)
    {
        return Err(why.to_owned());
    }
    let last = begin.seams.replays.last(&begin.agent);
    // An old page's press too, so the answer that says it stays the last one.
    if let Some(why) = further(&begin.asker, last.as_ref(), &begin.agent) {
        return Err(why.to_owned());
    }
    // The same press made twice leads to the replay that it began.
    let begins = |report: &Report| !matches!(*report.step.borrow(), Step::Came(..));
    if let Some(report) = last.filter(|report| begin.is_of(report) && begins(report)) {
        return Ok(report);
    }
    if begin.seams.replays.loads(&begin.agent) {
        return Err(LOADS.to_owned());
    }
    if let Some(report) = begin.stands_already()? {
        return Ok(report);
    }
    let session = replay_stream::drawn().map_err(|failed| failed.said())?;
    // **Nothing is unloaded for a turn that cannot be replayed.** A trace with
    // no end gets one by the unload, where the conversation is the one that
    // runs.
    if let Err(not) = begin.planned(&session).await {
        let ends = not.open && begin.unloads && begin.runs_now().await?;
        if !ends {
            return Err(not.why);
        }
    }
    // Nor for a talk whose save point the agent no longer has.
    if begin.on.is_some() {
        let (of, within) = (&begin.conversation, analysis_play_on::PRESS_WAITS);
        let kept = analysis_play_on::kept(store, &begin.asker, by, &begin.agent, of, within);
        if let Kept::Gone(why) = kept.await {
            return Err(why.to_owned());
        }
    }
    // **What stands is not unloaded for another**, whatever an old page says,
    // and the agent is asked last, since its last word may be old too.
    if begin.unloads {
        begin.hear().await?;
    }
    if let Some(report) = begin.stands_already()? {
        return Ok(report);
    }
    let (step, seen) = watch::channel(match begin.unloads {
        true => Step::Unloading,
        false => Step::Making,
    });
    let (sent, sent_seen) = watch::channel(Sent::Waits);
    let report = Report {
        agent: begin.agent.clone(),
        person_id: begin.by.person_id.clone(),
        at: Utc::now(),
        run: begin.conversation.run.clone(),
        turn: begin.turn.clone(),
        session: session.clone(),
        unloads: begin.unloads,
        step: seen,
        came: Arc::default(),
        on: begin.on.clone().map(|words| PlaysOn {
            words,
            sent: sent_seen,
        }),
    };
    // **Looked at once more as the place is given**, since another press may
    // have been refused meanwhile (#775).
    let withheld = |last: Option<&Report>| further(&begin.asker, last, &begin.agent);
    let place = match begin.seams.replays.take(&report, withheld) {
        Ok(place) => place,
        Err(Taken::Withheld(why)) => return Err(why.to_owned()),
        Err(Taken::Loads) => return Err(LOADS.to_owned()),
        Err(Taken::By(has)) if begin.is_of(&has) => return Ok(*has),
        Err(Taken::By(has)) => {
            let who = match begin.store.author(Some(&has.person_id)).await {
                Ok(Author::Person { name, .. }) => plain(&name),
                _ => "Another person".to_owned(),
            };
            return Err(format!(
                "{who} has a replay made ready on this server now, and it takes one at a time. Ask again when that one has begun."
            ));
        }
    };
    let ours = report.clone();
    tokio::spawn(async move {
        let came = begin.run(admission, place, session, &step).await;
        let stage = step.borrow().stage();
        // As after a load.
        if begin.unloads && stage != Stage::Unload && matches!(came, Came::Refused(_)) {
            let _ = begin.asker.verb(&begin.agent, "show").await;
        }
        let stands = matches!(came, Came::Stands { .. });
        let _ = ours.came.set(tokio::time::Instant::now());
        step.send_replace(Step::Came(stage, came));
        if stands {
            begin.plays_on(&ours, &sent).await;
        }
    });
    Ok(report)
}

/// **The agent says how it stands now**, or why that is not known.
pub(super) async fn hear(asker: &Listener, agent: &AgentId) -> Result<(), String> {
    let seen = || asker.replays_seen().borrow().get(agent).map(|seen| seen.at);
    let before = seen();
    match asker.verb(agent, "show").await {
        Ok(_) if seen() != before => Ok(()),
        Ok(_) => Err(
            "The agent is being loaded or unloaded now. Ask again when that has ended.".to_owned(),
        ),
        Err(e) => Err(format!(
            "The agent did not say how it stands, so nothing was asked of it: {e}."
        )),
    }
}

/// **The person's grants carry each verb of `needs`**, read before anything is
/// done. One that they do not carry is one refusal record, and its sentence.
pub(super) async fn carried(
    store: &Store,
    by: &Asker,
    agent: &AgentId,
    needs: &[Option<(&str, &str)>],
) -> Result<(), String> {
    let verbs = store.verbs_on(&by.person_id, agent).await;
    let verbs = verbs.map_err(|e| unread(agent, e))?;
    for (verb, said) in needs.iter().flatten() {
        if !verbs.contains(*verb) {
            let target = Target::Agent(agent.as_str());
            let why = "the roles held on the agent do not carry the verb";
            let record = store.audit_refusal(by.principal(), target, verb, why);
            record.await.map_err(|e| unread(agent, e))?;
            return Err((*said).to_owned());
        }
    }
    Ok(())
}

pub(super) fn unread(agent: &AgentId, e: anyhow::Error) -> String {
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
    /// Whether `report` is this same press, made twice.
    fn is_of(&self, report: &Report) -> bool {
        report.agent == self.agent
            && report.person_id == self.by.person_id
            && (&report.run, &report.turn) == (&self.conversation.run, &self.turn)
            && report.on.as_ref().map(|on| &on.words) == self.on.as_ref()
    }

    async fn hear(&self) -> Result<(), String> {
        hear(&self.asker, &self.agent).await
    }

    /// **The report of this press where its replay stands already**, or why
    /// none can be begun where another does.
    fn stands_already(&self) -> Result<Option<Report>, String> {
        let seen = self.asker.replays_seen();
        let said = seen.borrow().get(&self.agent).cloned();
        let Some(said) = said.filter(|said| said.replay != Named::None) else {
            return Ok(None);
        };
        let last = self
            .seams
            .replays
            .last(&self.agent)
            .filter(|r| self.is_of(r));
        let ours = last.filter(|report| report.is_the_one(&said));
        match ours {
            Some(report) => Ok(Some(report)),
            None => Err("Nothing was begun, since a replay stands on this agent already. Load the agent again before the next one.".to_owned()),
        }
    }

    async fn run(
        &self,
        mut admission: Admission,
        place: Place,
        mut session: String,
        step: &watch::Sender<Step>,
    ) -> Came {
        let known = match self.known().await {
            Ok(known) => known,
            Err(why) => return Came::Refused(why),
        };
        let mut ends = Instant::now();
        if self.unloads {
            admission =
                match unload(&self.asker, admission, &self.by, &self.agent, &self.loaded).await {
                    Ok(admission) => admission,
                    Err(why) => return Came::Refused(why),
                };
            ends = Instant::now() + ENDS;
            step.send_replace(Step::Making);
        }
        let first = loop {
            match self.made(session.clone()).await {
                Err(not) if not.open && Instant::now() < ends => tokio::time::sleep(LOOK).await,
                made => break made,
            }
        };
        let mut stream = match first {
            Ok(stream) => Arc::new(stream),
            Err(not) => return Came::Refused(not.why),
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
                        self.made(session.clone()).await.map_err(|not| not.why)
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
                self.settled(&session, known).await
            }
        }
    }

    /// **The stream, planned anew under the name that it stands under**, since
    /// the page's plan was asked under another and may be old. A stream does
    /// not say itself that its turn can be replayed.
    async fn made(&self, session: String) -> Result<Stream, NotReady> {
        if self.on.is_none() {
            self.planned(&session).await?;
        }
        self.stream(session).await
    }

    async fn stream(&self, session: String) -> Result<Stream, NotReady> {
        // **Its trace as it stands now**: an unload has added to it.
        let conversation = &self.as_it_stands().await?;
        let (store, turn, agent) = (&self.store, &self.turn, &self.agent);
        let program = &self.seams.program;
        let dir = &self.seams.trace_store;
        let was = match self.on {
            Some(_) => {
                Some(analysis_play_on::ready(store, &self.seams, agent, conversation, turn).await?)
            }
            None => None,
        };
        let of = replay_stream::Of {
            conversation,
            turn,
            session,
            plays_on: was.is_some(),
        };
        let stream = replay_stream::make(program, store, dir, agent, of).await;
        let not = |failed| {
            match failed {
            Failed::PastBounds => NotReady {
                why: "The conversation up to here could not be made ready within the time and the size that a replay is held to.".to_owned(),
                open: false,
            },
            failed if self.on.is_some() => analysis_play_on::why_not(failed),
            failed => failed.into(),
        }
        };
        let stream = stream.map_err(not)?;
        if let (Some(on), Some(was)) = (&stream.on, &was) {
            analysis_play_on::is_the_one(on, was)?;
        }
        Ok(stream)
    }

    /// **Whether it can be made ready, and why not**, before anything is
    /// unloaded. A talk that plays on has no plan to ask, so both its streams
    /// are made and let go.
    async fn planned(&self, session: &str) -> Result<(), NotReady> {
        if self.on.is_some() {
            return self.stream(session.to_owned()).await.map(drop);
        }
        let conversation = &self.as_it_stands().await?;
        let (store, seams, agent) = (&self.store, &self.seams, &self.agent);
        analysis_plan::ready(store, seams, agent, conversation, &self.turn, session).await
    }

    async fn as_it_stands(&self) -> Result<Conversation, NotReady> {
        let run = [self.conversation.run.clone()];
        let found = conversations::called(&self.store, &self.agent, &run).await;
        let found = found.map_err(|e| NotReady {
            why: unread(&self.agent, e),
            open: false,
        })?;
        found.into_iter().next().ok_or_else(|| NotReady {
            why: "The trace of this conversation is not kept any more.".to_owned(),
            open: false,
        })
    }

    /// Whether the conversation is the agent's newest, which an unload ends.
    async fn runs_now(&self) -> Result<bool, String> {
        let newest = self.store.runs_newest(&self.agent, None, 1).await;
        let newest = newest.map_err(|e| unread(&self.agent, e))?;
        let run = newest.first().and_then(|(_, run)| run.run_id.as_deref());
        Ok(run == Some(&self.conversation.run))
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

    /// **The run that played on from this turn before**, where one is known.
    async fn known(&self) -> Result<Option<String>, String> {
        let Some(through) = self.turn.strip_prefix("t-").and_then(|n| n.parse().ok()) else {
            return Ok(None);
        };
        if self.on.is_none() {
            return Ok(None);
        }
        let run = &self.conversation.run;
        let last = self.store.played_on(&self.agent, run, through).await;
        let last = last.map_err(|e| unread(&self.agent, e))?;
        Ok(last.and_then(|run| run.run_id))
    }

    /// **What the agent's next `show` says of a lost answer**: the replay
    /// stands where `show` names it by the name that this server drew, and
    /// where it names another, or none, it does not. A talk that plays on
    /// has its source's name, so it stands where `show` names that source and
    /// a run that was not `known` when it was asked (`weaver-link-Spec`).
    async fn settled(&self, session: &str, known: Option<String>) -> Came {
        let ours = |stands: &Stands, run: &Option<String>| match self.on {
            None => stands.session == session,
            Some(_) => {
                stands.plays_on()
                    && stands.source.run == self.conversation.run
                    && self.turn == format!("t-{}", stands.source.through)
                    && run.is_some()
                    && *run != known
            }
        };
        let lost = Instant::now();
        let seen = self.asker.replays_seen();
        let told = async {
            loop {
                if self.asker.connected(&self.agent, Plane::Admin) {
                    let _ = self.asker.verb(&self.agent, "show").await;
                }
                let said = seen.borrow().get(&self.agent).cloned();
                if let Some(said) = said.filter(|said| said.at > lost) {
                    return (said.replay, said.run);
                }
                tokio::time::sleep(AGAIN).await;
            }
        };
        match tokio::time::timeout(LOST, told).await {
            Ok((Named::Stands(stands), run)) if ours(&stands, &run) => Came::Stands {
                session: stands.session,
                run,
                turns: stands.turns,
            },
            Ok((Named::Stands(_) | Named::None, _)) => Came::Refused(
                "The answer was lost, and the agent says that no such replay stands. Ask again."
                    .to_owned(),
            ),
            Ok((Named::Unread, _)) | Err(_) => Came::NotKnown,
        }
    }
}

/// How often a trace that has no end yet is read again.
const LOOK: Duration = match cfg!(test) {
    true => Duration::from_millis(50),
    false => Duration::from_secs(2),
};

/// **The person's own `unload`**, its admission kept for what they ask next, or
/// why the agent is not known to be down.
async fn unload(
    asker: &Listener,
    admission: Admission,
    by: &Asker,
    agent: &AgentId,
    run: &Option<String>,
) -> Result<Admission, String> {
    let (kept, asked) = asker
        .ask_under(admission, by, agent, Act::pressed("unload", run.clone()))
        .await;
    let answer = match asked {
        Ok(asked) => asked.answer().await,
        Err(refused) => Err(refused),
    };
    let outcome = answer.map_err(|e| not_done("unload", &e))?;
    if outcome.exit_code != Some(0) {
        return Err(unload_refused(&outcome));
    }
    kept.or_else(|| asker.admit_ask(&by.person_id)).ok_or_else(|| {
        "The agent is unloaded, and this server takes no more asks at this moment. Ask again soon.".to_owned()
    })
}

/// **Why the person's `unload` did not go through.** The agent's page asks
/// what to do next only where the prompt is raised, by the listener's own
/// reading; a save point that did not publish ends the run and asks nothing.
fn unload_refused(outcome: &VerbOutcome) -> String {
    let of = |key: &str| {
        let answer = outcome.answer.as_ref();
        answer.and_then(|a| a.get(key)).and_then(|v| v.as_str())
    };
    if stopped_at_save_point("unload", outcome).is_some() {
        return "The agent's last save point could not be taken, so its unload stopped. The agent's page says how it stands and asks you what to do next.".to_owned();
    }
    match (of("kind"), of("missed")) {
        (Some("save_point_not_taken"), Some("published")) => "The agent's run has ended, but its last save point was not published. The agent's page says how it stands.".to_owned(),
        (Some("activity_not_at_rest"), _) => "An answer is being written, so the agent was not unloaded. Wait for its end, or stop it on Talk, and ask again.".to_owned(),
        _ => format!(
            "The agent was not unloaded. It says: {}",
            in_its_words(outcome)
        ),
    }
}

/// Why `verb` brought no answer.
fn not_done(verb: &str, e: &VerbError) -> String {
    match e {
        e if unconfirmed(e) => format!(
            "The {verb} was asked, and how it ended is not known. Look at the agent's page before you ask again."
        ),
        VerbError::NotGranted { .. } => {
            format!("Your roles on this agent do not carry the {verb}.")
        }
        e => format!("The {verb} did not run: {e}."),
    }
}

/// **The agent loaded again after its replay**, on a press of its own: the
/// replay's run is unloaded first where it still stands.
pub(super) fn load_again(
    replays: &Replays,
    asker: &Listener,
    admission: Admission,
    by: Asker,
    agent: AgentId,
    unloads: Option<Option<String>>,
    of: (Option<String>, Option<String>),
) {
    // The one that runs already is what the page shows.
    let Some(step) = replays.load_again(&agent, unloads.is_some(), of) else {
        return;
    };
    let asker = asker.clone();
    tokio::spawn(async move {
        let came = loaded(&asker, admission, &by, &agent, (&step, unloads.flatten())).await;
        // **How the agent stands is heard before its end is told**, since the
        // row may still say what stood before.
        let _ = asker.verb(&agent, "show").await;
        step.send_replace((came, Instant::now()));
    });
}

/// The unload where one is due, and the load.
async fn loaded(
    asker: &Listener,
    mut admission: Admission,
    by: &Asker,
    agent: &AgentId,
    (step, stood): (&watch::Sender<(Again, Instant)>, Option<String>),
) -> Again {
    let unloads = step.borrow().0 == Again::Unloading;
    if unloads {
        admission = match unload(asker, admission, by, agent, &stood).await {
            Ok(admission) => admission,
            Err(why) => return Again::Failed(Stage::Unload, why),
        };
        step.send_replace((Again::Loading, Instant::now()));
    }
    let act = Act::Verb("load".to_owned());
    let answer = match asker.ask_as_person(admission, by, agent, act).await {
        Ok(asked) => asked.answer().await,
        Err(refused) => Err(refused),
    };
    match answer {
        Ok(outcome) if outcome.exit_code == Some(0) => Again::Loaded,
        Ok(outcome) => {
            let said = in_its_words(&outcome);
            Again::Failed(
                Stage::Load,
                format!("The agent did not load. It says: {said}"),
            )
        }
        Err(e) => Again::Failed(Stage::Load, not_done("load", &e)),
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
                    "The agent's appliance does not allow a replay any more. Whoever keeps it must first renew what it allows this server to ask.",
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
    // A replay alone stands on no save point.
    if text("kind") == Some("no_save_point") {
        return said(analysis_play_on::REFUSED_FOR_IT);
    }
    if text("kind") == Some("config_invalid") && text("field") == Some("spu-instruction.consults") {
        return said(FURTHER_MODEL);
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

    /// **A refused `unload` promises a question only where one is asked**: a
    /// save point that missed a leg with the run at rest, or the agent's
    /// files. One that did not publish says that the run has ended.
    ///
    /// Perturbation: say the question's sentence for every
    /// `save_point_not_taken`.
    #[test]
    fn a_refused_unload_promises_the_question_only_where_it_is_asked() {
        let said = |missed: serde_json::Value| {
            let object = json!({"kind": "save_point_not_taken", "missed": missed});
            unload_refused(&outcome(1, object).unwrap())
        };
        let files = json!({"files": {"word": "store_full"}});
        for missed in [
            json!("answer"),
            json!("finished"),
            json!("member_dead"),
            files,
        ] {
            let said = said(missed);
            assert!(said.ends_with("asks you what to do next."), "{said}");
        }
        let published = said(json!("published"));
        assert!(published.contains("run has ended"), "{published}");
        assert!(!published.contains("asks you"), "{published}");
        let later = said(json!("a_later_leg"));
        assert!(later.contains("It says: save_point_not_taken"), "{later}");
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
            (fault("not_granted"), "must first renew"),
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
            (
                outcome(1, json!({"kind": "no_save_point"})),
                "no longer has the save point",
            ),
            (
                outcome(
                    1,
                    json!({"kind": "config_invalid", "field": "spu-instruction.consults"}),
                ),
                "uses a further model",
            ),
            (
                outcome(1, json!({"kind": "config_invalid", "field": "model"})),
                "config_invalid (field model)",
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
