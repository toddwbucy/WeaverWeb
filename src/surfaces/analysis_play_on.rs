//! conforms: web-a-talk-plays-on-only-once-it-is-fed-whole
//!
//! **A talk played on from an earlier turn** (Spec 6.8 and 7.16; the operator
//! contract's section 8.21.1): the agent is fed the turns before one, and then
//! takes that turn's message anew, in the words that the person left in the
//! box. The way there is a replay's ([`super::analysis_replay`]). What is its
//! own stands here: the message that stood there, why a talk cannot go on from
//! a turn, and the message's own way once the agent talks.

use std::time::Duration;

use tokio::sync::watch;
use tokio::time::Instant;

use super::analysis::Seams;
use super::analysis_plan::NotReady;
use super::analysis_replay::{Begin, hear, unread};
use super::analysis_turn::Exchange;
use crate::analysis::Failed;
use crate::conversations::Conversation;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::Plane;
use crate::link::listener::{
    Act, Asker, FirstWaits, Listener, TurnError, TurnText, VerbError, fault_never_reached,
    fits_the_line, for_another_run,
};
use crate::link::prompt_box::{SavePoints, SavePointsBack};
use crate::link::register::CredentialState;
use crate::replay_ask::{Named, Report, Seen, Sent, Words};
use crate::replay_stream;
use crate::store::{AgentId, Store};

/// The talk that a first message was for is over.
const ENDED_BEFORE: &str = "The talk was ended before your message went, so it was not sent.";

/// What a person is told whose roles carry no message to the agent.
pub(super) const NO_TURN: &str =
    "Your roles on this agent do not let you talk to it, so you cannot play on from here.";

const NO_MESSAGE: &str =
    "The trace does not hold a message of a person's after this turn, so there is none to change.";

/// A play-on ends in a talk, so an agent that nobody can talk to has none.
pub(super) const NO_GATE: &str =
    "This agent has no data plane, so nobody can talk to it, and no talk can go on.";

pub(super) const NO_SAVE_POINT: &str = "The agent had no save point when this conversation began, as at its first load, so its memory of then cannot be put back. Unload the agent and load it again: a conversation that begins then can be played on.";

/// A run whose row does not hold how it began, and which has not ended. Once it
/// has, the program tells it from the trace.
const NOT_READ: &str = "Weaver Web does not know how this conversation began, so it cannot tell yet whether a talk can go on from it. It can once the conversation has ended.";

pub(super) const GONE: &str = "The save point that this conversation began on is no longer kept, so it cannot be played on. It can still be replayed.";

/// Where the mark on it was not put, and may be at the next press.
pub(super) const NOT_HELD: &str = "The agent was busy, so it could not be told to keep the save point that this conversation began on. It was not unloaded. Press again.";

const NOT_LOADABLE: &str = "The agent can no longer load the save point that this conversation began on, so it cannot be played on. It can still be replayed.";

/// The agent's own refusal, where the listing did not say it before.
pub(super) const REFUSED_FOR_IT: &str = "The agent no longer has the save point that this conversation began on, so the talk did not go on. The conversation can still be replayed.";

/// **How long a listing of the save points is waited for**, whose files the
/// agent reads whole: by the page that offers, and by a press.
pub(super) const PAGE_WAITS: Duration = Duration::from_secs(5);
pub(super) const PRESS_WAITS: Duration = Duration::from_secs(30);

/// **Whether the agent still has the save point that a conversation began on**,
/// which its state is built on again. A replay alone needs none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kept {
    Stands,
    /// It was removed, or can no longer be loaded, and the sentence for it.
    Gone(&'static str),
    /// No listing came, or one that was cut and does not name it. The agent
    /// refuses then where it lacks it.
    NotKnown,
}

impl Kept {
    /// `digest` in what the agent listed.
    fn of(listed: &SavePoints, digest: &str) -> Kept {
        let mut named = listed.lines.iter().filter(|line| line.sha256 == digest);
        match (
            named.clone().any(|line| line.loadable.is_ok()),
            named.next(),
        ) {
            (true, _) => Kept::Stands,
            (false, Some(_)) => Kept::Gone(NOT_LOADABLE),
            (false, None) if listed.cut => Kept::NotKnown,
            (false, None) => Kept::Gone(GONE),
        }
    }
}

/// **The agent is asked for its save points**, by the person and before
/// anything is unloaded. It lists them whether it is loaded or not. A person
/// whose roles do not carry the listing is told nothing by it, and no refusal is
/// recorded, since they did not ask for one.
pub(super) async fn kept(
    store: &Store,
    asker: &Listener,
    by: &Asker,
    id: &AgentId,
    conversation: &Conversation,
    within: Duration,
) -> Kept {
    const LINE: &str = "list-save-points";
    let Some(digest) = conversation.began_on() else {
        return Kept::NotKnown;
    };
    let granted = store.verbs_on(&by.person_id, id).await;
    if !granted.is_ok_and(|verbs| verbs.contains(LINE))
        || asker.takes_prompts(id) != Some(true)
        || asker.ceiling_carries(id, &[LINE]) != Some(true)
    {
        return Kept::NotKnown;
    }
    // **Past the bound nothing waits for the answer any more.** The placing of
    // the ask alone goes on, so a refusal of it still raises its alert.
    let (placed, by, id) = (asker.clone(), by.clone(), id.clone());
    let placed = tokio::spawn(async move {
        let admission = placed.admit_ask(&by.person_id).ok_or(VerbError::Shed)?;
        placed
            .ask_as_person(admission, &by, &id, Act::SavePoints)
            .await
    });
    let listed = async { placed.await.ok()?.ok()?.save_points().await.ok() };
    match tokio::time::timeout(within, listed).await {
        Ok(Some(SavePointsBack::Listed(listed))) => Kept::of(&listed, digest),
        _ => Kept::NotKnown,
    }
}

/// The sentence of a save point that is gone, where `why` is one.
pub(super) fn gone(why: &str) -> Option<&'static str> {
    [GONE, NOT_LOADABLE].into_iter().find(|gone| *gone == why)
}

/// What the page says where that is not known.
pub(super) fn not_known(runs: bool) -> String {
    let unloaded = if runs {
        " The agent is unloaded by then."
    } else {
        ""
    };
    format!(
        "It is not known here whether the agent still has the save point that this conversation began on. Where it does not, it refuses, and the talk does not go on.{unloaded}"
    )
}

/// **Why the agent's appliance plays nothing on**, or none where it does or
/// where that is a replay's own to say.
pub(super) fn not_offered(asker: &Listener, agent: &AgentId) -> Option<&'static str> {
    (asker.takes_play_on(agent) == Some(false)).then_some(
        "The agent's appliance does not play on yet. It needs a newer version of the agent's programs.",
    )
}

/// **The turn whose message is taken anew**, by the last one that is fed.
pub(super) fn after(cut: &str) -> Option<String> {
    let cut: u64 = cut.strip_prefix("t-")?.parse().ok()?;
    Some(format!("t-{}", cut.checked_add(1)?))
}

/// **The turn that is fed last for the message of `turns[at]` to be taken
/// anew**: the last before it that asked the model, since the agent refuses a
/// cut at one that did not (`replay_refused`, `stream`). What lies between the
/// two is not fed. None where no turn before it asked the model.
pub(super) fn cut(turns: &[Exchange], at: usize) -> Option<&Exchange> {
    turns[..at].iter().rfind(|turn| turn.asked_the_model())
}

/// **The message of the turn `anew`, as it was typed**, where the talk can go
/// on there once it is fed through `cut`, by all that is known before the
/// agent is unloaded.
pub(super) async fn ready(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    (cut, anew): (&str, &str),
) -> Result<Words, NotReady> {
    // By the rows alone, so that no agent is unloaded to learn it.
    let never = |why: &str| NotReady {
        why: why.to_owned(),
        open: false,
    };
    if conversation.began_on_nothing() {
        return Err(never(NO_SAVE_POINT));
    }
    let row = store.agent(id).await.map_err(|e| never(&unread(id, e)))?;
    if row.is_none_or(|row| row.gate.state != CredentialState::Live) {
        return Err(never(NO_GATE));
    }
    let words = message(seams, id, conversation, anew).await?;
    if !conversation.closed() {
        if conversation.beginning_not_read() {
            return Err(never(NOT_READ));
        }
        return Err(NotReady {
            why: "The trace of this conversation has no end yet. It gets one when the agent is unloaded, and never where the agent broke off before that.".to_owned(),
            open: true,
        });
    }
    let (program, dir) = (&seams.program, &seams.trace_store);
    let on = replay_stream::plays_over(program, store, dir, id, conversation, cut).await;
    is_the_one(&on.map_err(why_not)?, &words, (cut, anew))?;
    Ok(words)
}

/// The message of the turn `turn`, by the trace.
pub(super) async fn message(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
) -> Result<Words, NotReady> {
    let none = || NotReady {
        why: NO_MESSAGE.to_owned(),
        open: false,
    };
    let options = ["--run", &conversation.run, "--turn", turn];
    let records = vec![conversation.record(&seams.trace_store, id)];
    let answer = seams.program.ask_of(&["chat"], records, &options, None);
    let told = match answer.await {
        Ok(answer) => answer.of::<Exchange>("exchange")?.pop(),
        Err(Failed::Refused { .. }) => None,
        Err(failed) => return Err(failed.into()),
    };
    let typed = told.and_then(|told| told.typed().map(str::to_owned));
    typed.map(Words).ok_or_else(none)
}

/// **The message that the page showed is the one that the ask names**, by the
/// program's own digest of it. The program gives that of the turn right after
/// the cut, so a message further on is held to nothing here.
pub(super) fn is_the_one(
    on: &replay_stream::On,
    words: &Words,
    (cut, anew): (&str, &str),
) -> Result<(), NotReady> {
    if after(cut).as_deref() != Some(anew)
        || on.from_sha256() == Some(sha256_hex(words.0.as_bytes()).as_str())
    {
        return Ok(());
    }
    Err(NotReady {
        why: NO_MESSAGE.to_owned(),
        open: false,
    })
}

/// **What the person left in the box**, over what was recorded there: a
/// browser writes a line's end in its own way, and words that were not changed
/// are sent as they were, the characters that the page left out among them.
/// One that the gate cannot take is told here, before anything is unloaded.
pub(super) fn typed(words: &str, was: &Words) -> Result<Words, String> {
    let ends = |text: &str| text.replace("\r\n", "\n");
    let words = ends(words);
    let same = words == ends(&was.0) || words == ends(&super::unshown::plain(&was.0));
    let words = if same { was.0.clone() } else { words };
    match fits_the_line(&words) {
        true => Ok(Words(words)),
        false => Err(
            "The message is longer than the agent's gate takes. Shorten it, and press again."
                .to_owned(),
        ),
    }
}

/// **Why a talk cannot go on from a turn**, in a sentence by the program's word
/// for it.
pub(super) fn why_not(failed: Failed) -> NotReady {
    let word = match &failed {
        Failed::Refused { reason, .. } => reason.as_deref(),
        _ => None,
    };
    let why = match word {
        Some("no_save_point") => NO_SAVE_POINT,
        Some("state_lost") => {
            "The agent's memory had lost a part of its record before this turn, so it cannot be put back as it was."
        }
        Some("tables_carried") => {
            "The rules of the agent's memory copy rows to other tables, and the analysis program cannot put those back yet."
        }
        Some("run_plays_on") => {
            "This conversation was itself played on from another, or went on from one that was, and it is not yet possible to go back in it."
        }
        Some("runs_overlap") => {
            "A conversation that the agent's memory goes back to began while another was still open, and the trace does not say whether it was cut from that one."
        }
        Some("context_not_known") => {
            "Before this turn the agent's context was emptied, and the trace does not say what the model was given after that."
        }
        Some("run_not_held") => {
            "The trace of an earlier conversation that the agent's memory goes back to is not kept."
        }
        Some("not_asked") => {
            "The model was not asked anything in the turn before this one, so the talk cannot go on from there."
        }
        Some("turn_not_held") => "The trace does not hold the turn before this one.",
        Some("not_ended") => "The turn before this one has no end in the trace.",
        Some("record_past_bound") => {
            "The trace is larger than the analysis program can read at once."
        }
        _ => return failed.into(),
    };
    NotReady {
        why: why.to_owned(),
        open: false,
    }
}

/// How often the agent is asked how far its turns came, at first and at most.
/// Its trace says nothing of them until they are all fed.
const ASKS: (Duration, Duration) = match cfg!(test) {
    true => (Duration::from_millis(50), Duration::from_millis(50)),
    false => (Duration::from_secs(3), Duration::from_secs(30)),
};

/// **How long the message waits for the agent's gate**, whose connector comes
/// back only once the agent stands.
const GATE: Duration = match cfg!(test) {
    true => Duration::from_secs(2),
    false => Duration::from_secs(120),
};

impl Begin {
    /// **The message goes once every earlier turn came out again**, by the
    /// agent's own `show`, and never before: the person's own turn, with its
    /// record, over the gate as any other. `report` is this replay's.
    pub(super) async fn plays_on(&self, report: &Report, step: &watch::Sender<Sent>) {
        let Some(on) = &report.on else { return };
        // Until then Talk takes no other message, which would be the first.
        let waits = self.asker.first_waits(&self.agent);
        if !self.fed(report).await {
            step.send_replace(Sent::NotOpened);
            return;
        }
        step.send_replace(Sent::Going);
        let sent = self.sends(report, &on.anew.words, step, waits).await;
        step.send_replace(match sent {
            Ok(true) => Sent::Sent,
            Ok(false) => Sent::NotKnown,
            Err(why) => Sent::Failed(why),
        });
    }

    /// **Whether the agent talks**, once that is known. What stands otherwise,
    /// or not any more, was not opened.
    async fn fed(&self, report: &Report) -> bool {
        let seen = self.asker.replays_seen();
        let mut each = ASKS.0;
        loop {
            let said = seen.borrow().get(&self.agent).cloned();
            match said.as_ref().map(|said| (&said.replay, said)) {
                Some((Named::Stands(stands), said)) if report.is_the_one(said) => {
                    if stands.outcome.is_some() {
                        return stands.talks();
                    }
                }
                // It names one that does not read, which may be this one.
                Some((Named::Unread, _)) => {}
                _ => return false,
            }
            tokio::time::sleep(each).await;
            each = (each * 5 / 4).min(ASKS.1);
            if self.asker.connected(&self.agent, Plane::Admin) {
                let _ = self.asker.verb(&self.agent, "show").await;
            }
        }
    }

    /// Whether this talk is still the one that stands.
    fn still(&self, report: &Report) -> bool {
        let seen = self.asker.replays_seen();
        let seen = seen.borrow();
        seen.get(&self.agent).is_some_and(|said| {
            let talks = matches!(&said.replay, Named::Stands(stands) if stands.talks());
            talks && report.is_the_one(said)
        })
    }

    /// Whether the agent had it is false where that is not known.
    async fn sends(
        &self,
        report: &Report,
        words: &Words,
        step: &watch::Sender<Sent>,
        waits: FirstWaits,
    ) -> Result<bool, String> {
        let until = Instant::now() + GATE;
        loop {
            // **It is for this talk and for no other**, which may stand once
            // the gate is back.
            if !self.still(report) {
                return Err(ENDED_BEFORE.to_owned());
            }
            // The last word may be old, so the agent is asked once more.
            let gate = self.asker.connected(&self.agent, Plane::Gate);
            if gate && hear(&self.asker, &self.agent).await.is_ok() {
                if self.still(report) {
                    break;
                }
                continue;
            }
            if Instant::now() >= until {
                let which = if gate {
                    "The agent did not say how it stands"
                } else {
                    "The agent's gate is not connected"
                };
                return Err(format!(
                    "{which}, so your message was not sent. Send it on Talk once it is there again."
                ));
            }
            tokio::time::sleep(ASKS.0).await;
        }
        let Some(admission) = self.asker.admit_ask(&self.by.person_id) else {
            return Err("This server takes no more asks at this moment, so your message was not sent. Send it on Talk.".to_owned());
        };
        // It goes into this talk alone, and the agent's gate judges it once more.
        let act = Act::Turn(TurnText::first(words.0.clone(), report.new_run(), &waits));
        let asked = self
            .asker
            .ask_as_person(admission, &self.by, &self.agent, act)
            .await;
        let asked = asked.map_err(|e| match e {
            VerbError::OtherTalk(_) => ENDED_BEFORE.to_owned(),
            e => format!("Your message was not sent: {e}."),
        })?;
        // The answer may take minutes, and Talk shows it.
        step.send_replace(Sent::Given);
        drop(waits);
        match asked.close().await {
            Ok(close) if for_another_run(&close) => Err(ENDED_BEFORE.to_owned()),
            Ok(close) if close.kind == "refused" => Err(format!(
                "The agent refused your message. It says: {}",
                close.reason.as_deref().unwrap_or("nothing more")
            )),
            Err(TurnError::Gate(fault)) if fault_never_reached(&fault) => Err(format!(
                "Your message did not reach the agent: {}",
                fault.message
            )),
            Err(e @ (TurnError::NotConnected | TurnError::Refused(_))) => {
                Err(format!("Your message was not sent: {e}."))
            }
            // How it ended, the trace and Talk say.
            Ok(_) => Ok(true),
            // **What may have reached the agent is not given back as unsent.**
            Err(TurnError::Unanswered | TurnError::Gate(_)) => Ok(false),
        }
    }
}

impl Report {
    /// **Whether what stands is this replay**: by the name that was drawn for
    /// it, or, where it plays on, by what it goes on from and by its own run,
    /// since the same turn may be played on from twice.
    pub(super) fn is_the_one(&self, said: &Seen) -> bool {
        let Named::Stands(stands) = &said.replay else {
            return false;
        };
        match &self.on {
            None => self.names(&stands.session),
            Some(_) => {
                stands.plays_on()
                    && stands.source.run == self.run
                    && self.turn == format!("t-{}", stands.source.through)
                    && said.run.is_some()
                    && said.run == self.new_run()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **Words that were not changed are sent as they were**, however a browser
    /// ends their lines.
    ///
    /// Perturbations: send what the browser sent; or take the words that the
    /// page showed, without what turns a text's direction, for others.
    #[test]
    fn unchanged_words_are_the_recorded_ones() {
        for was in ["one\ntwo", "one\r\ntwo"] {
            let was = Words(was.to_owned());
            for left in ["one\r\ntwo", "one\ntwo"] {
                assert_eq!(typed(left, &was).unwrap().0, was.0);
            }
            let turned = Words(format!("\u{202e}{}", was.0));
            assert_eq!(typed("one\r\ntwo", &turned).unwrap().0, turned.0);
            assert_eq!(typed("one\r\nthree", &was).unwrap().0, "one\nthree");
            assert!(typed(&"x".repeat(60_000), &was).is_err());
        }
    }

    /// **The message that is changed is the one that the page showed**, by the
    /// program's own digest of what stands there.
    ///
    /// Perturbation: take any.
    #[test]
    fn a_message_is_the_one_that_the_page_showed() {
        let shown = Words("Water them.".to_owned());
        let of = |words: &str| replay_stream::On::of_message(Some(sha256_hex(words.as_bytes())));
        let next = ("t-1", "t-2");
        assert!(is_the_one(&of("Water them."), &shown, next).is_ok());
        assert!(is_the_one(&of("Leave them."), &shown, next).is_err());
        assert!(is_the_one(&replay_stream::On::of_message(None), &shown, next).is_err());
        // The digest is of `t-2`'s message, and the talk goes on at `t-3`.
        assert!(is_the_one(&of("Leave them."), &shown, ("t-1", "t-3")).is_ok());
    }

    /// **The last turn that is fed is the last one that asked the model**, and
    /// what lies between it and the changed message is left out.
    ///
    /// Perturbations: take the turn right before; or the first that asked.
    #[test]
    fn the_cut_lies_at_a_turn_that_asked_the_model() {
        let turn = |n: u64, asked: bool| {
            let no = (!asked).then(|| serde_json::json!({"reason": "not_asked", "words": "w"}));
            let turn = serde_json::json!({"run": "r", "turn": format!("t-{n}"), "no_replay": no});
            serde_json::from_value::<Exchange>(turn).unwrap()
        };
        let turns = [
            turn(1, false),
            turn(2, true),
            turn(3, true),
            turn(4, false),
            turn(5, true),
        ];
        let of = |at: usize| cut(&turns, at).map(|turn| turn.turn.as_str());
        assert_eq!(
            [0, 1, 2, 3, 4].map(of),
            [None, None, Some("t-2"), Some("t-3"), Some("t-3")]
        );
    }

    /// **Each word of the program's has its sentence**, and one that this page
    /// does not know shows the program's own.
    #[test]
    fn every_reason_has_its_sentence() {
        let of = |word: &str| {
            why_not(Failed::Refused {
                reason: Some(word.to_owned()),
                why: "the program's own".to_owned(),
            })
            .why
        };
        for (word, holds) in [
            ("no_save_point", "no save point"),
            ("state_lost", "had lost a part"),
            ("tables_carried", "copy rows"),
            ("run_plays_on", "itself played on"),
            ("runs_overlap", "while another was still open"),
            ("context_not_known", "after that"),
            ("run_not_held", "earlier conversation"),
            ("not_asked", "not asked anything"),
            ("turn_not_held", "does not hold the turn"),
            ("not_ended", "has no end"),
            ("record_past_bound", "larger than"),
        ] {
            let said = of(word);
            assert!(
                said.contains(holds) && !said.contains("own"),
                "{word}: {said}"
            );
        }
        assert!(of("a_later_word").contains("the program's own"));
    }
}
