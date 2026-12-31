//! conforms: web-a-turn-is-taken-anew-where-it-is-read
//!
//! **The box of the fork, beside the open turn** (Spec 6.7): the turn's own
//! message, and one button that replays the turn or takes it anew in other
//! words. What is asked of the agent and what each step means is a replay's
//! ([`super::analysis_replay`]). Here stands what the tab shows of it: why it
//! cannot be done, what goes on now, the new answer beside the old one, and the
//! way back.

use askama::Template;
use axum::Router;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use chrono::{TimeDelta, Utc};
use serde::Deserialize;
use std::collections::BTreeSet;
use tokio::time::Instant;

use super::analysis::{
    Ask, Left, Pane, Seams, TurnRow, WAITS, address, filters, turns_of, wall, whole_page,
    whole_turn,
};
use super::analysis_fork::the_fork;
use super::analysis_play_on::{self, NO_GATE, NO_SAVE_POINT, NO_TURN};
use super::analysis_press::replay_mark;
use super::analysis_replay::{Begin, NO_UNLOAD, NOT_YOURS, begin, carried, not_offered, unread};
use super::analysis_replaying::{self as replaying, HEARD_AGAIN, NOT_KEPT, OF_A_PROGRAM, Page};
use super::analysis_turn::{Act, Exchange};
use super::gate::Session;
use super::reading::{fault, readable, readable_in_background};
use super::talk::drawn_html;
use super::unshown::plain;
use crate::analysis::Failed;
use crate::conversations::{self, Conversation, Fork};
use crate::deadline;
use crate::link::listener::{Asker, Listener, VerbError};
use crate::link::register::{Agent, CredentialState};
use crate::replay_ask::{Again, Anew, Came, Named, Report, Sent, Step, Words};
use crate::replay_stream::TOOLS_SAID;
use crate::store::{AgentId, Store};
use crate::trace_facts::ReplayKind;

const GO_ON: &str = "Go on in the fork";
const HEADING: &str = "From here, try this instead";
const REPLAY: &str = "Replay it as it was";
const TRY: &str = "Try it";
const BOTH: &str = "Replay it, or try other words";
const LOAD: &str = "Load the agent again";
const STOP: &str = "Stop the replay and load the agent again";
const END: &str = "End this talk and load the agent again";

/// What is said beside a fork of the turns that were fed for it. **The new answer
/// stands beside it**, so the line names what it is about.
const EARLIER: &str = "The earlier turns came out word for word.";

/// For how many minutes a page asks for a trace of which nothing comes.
const LATE_MINUTES: i64 = 5;
/// What a page says that keeps its box once its fork is over.
const NOT_HERE: &str = "This fork is over, so a message from here is not sent. Load this page again to see how the agent stands.";

const NOTHING_ASKED: &str =
    "The model was not asked anything here, so there is nothing to replay and nothing to try anew.";
const NO_WORDS: &str = "No person's message stands in this turn, so there is none to change.";
const THE_FIRST: &str =
    "No turn before this one asked the model, so there is none that the talk could go on from.";
const EMPTY: &str = "The message is empty. Write one, and press again.";
const FORK_OVER: &str = "This fork is over, and the agent remembers nothing of it. Its text stays here. It is not yet possible to fork a fork.";

/// The open turn, as the page's address names it.
#[derive(Clone, Default)]
pub(super) struct Of {
    pub run: String,
    pub turn: String,
    /// The last turn that is fed for this one to be taken anew
    /// ([`analysis_play_on::cut`]).
    pub cut: Option<String>,
    /// Turns lie between the two.
    pub leaves_out: bool,
}

impl Of {
    pub fn new(run: &str, turns: &[Exchange], at: usize) -> Of {
        let here = &turns[at];
        let cut = analysis_play_on::cut(turns, at).filter(|_| here.asked_the_model());
        let next = cut.and_then(|cut| analysis_play_on::after(&cut.turn));
        Of {
            run: run.to_owned(),
            turn: here.turn.clone(),
            leaves_out: next.is_some_and(|next| next != here.turn),
            cut: cut.map(|cut| cut.turn.clone()),
        }
    }

    fn is_fork(&self) -> bool {
        ReplayKind::named(&self.run) == Some(ReplayKind::PlayOn)
    }
}

fn named(through: u64) -> String {
    format!("t-{through}")
}

/// **What moves or stands on the agent**, by this server's own memory and the
/// agent's last word. Nothing is asked for it.
pub(super) struct Moves {
    /// The conversation's run, and the last turn that is fed again.
    source: Option<(String, String)>,
    /// A talk goes on after it, and does not end with its turns.
    fork: bool,
    /// The fork's own run, once the agent named it.
    run: Option<String>,
    /// Its replay was fed whole, and it takes messages.
    talks: bool,
    line: String,
    failed: bool,
    /// The button that ends it.
    back: Option<&'static str>,
    foot: &'static str,
    /// Something comes by itself.
    polls: bool,
    /// What stands ([`replaying::token`]).
    shown: String,
    report: Option<Report>,
}

impl Moves {
    /// **The way back where nothing stands**: a load after a replay may fail, and
    /// leaves the agent unloaded.
    fn unloaded() -> Moves {
        Moves {
            source: None,
            fork: false,
            run: None,
            talks: false,
            line: String::new(),
            failed: false,
            back: Some(LOAD),
            foot: "The agent is unloaded. It takes messages once it is loaded again.",
            polls: false,
            shown: replaying::token(&Named::None),
            report: None,
        }
    }

    pub fn of(seams: &Seams, asker: &Listener, id: &AgentId) -> Option<Moves> {
        let seen = asker.replays_seen().borrow().get(id).cloned();
        let stands = seen.as_ref().map_or(Named::None, |s| s.replay.clone());
        let report = seams.replays.last(id);
        let mut moves = Moves {
            source: None,
            fork: false,
            run: None,
            talks: false,
            line: String::new(),
            failed: false,
            back: None,
            foot: "",
            polls: true,
            shown: replaying::token(&stands),
            report: None,
        };
        if seams.replays.loads(id) {
            let again = seams.replays.again(id)?;
            moves.source = again.of.0.clone().zip(again.of.1.clone());
            moves.line = match again.step().0 {
                Again::Unloading => "What stood on the agent is unloaded now.".to_owned(),
                _ => format!("The agent is loaded now. {}", replaying::LOADS),
            };
            moves.foot = "The agent is loaded again. You can leave this page.";
            return Some(moves);
        }
        let step = report.as_ref().map(|r| r.step.borrow().clone());
        let begins = step.as_ref().filter(|s| !matches!(s, Step::Came(..)));
        if let (Some(report), Some(step)) = (&report, begins) {
            moves.source = Some((report.run.clone(), report.turn.clone()));
            moves.fork = report.on.is_some();
            moves.line = match step {
                Step::Unloading => {
                    "The agent is unloaded now. It takes its last save point first.".to_owned()
                }
                Step::Making => "The conversation is made ready now.".to_owned(),
                Step::Lost => "The answer was lost. The agent is asked how it stands.".to_owned(),
                _ => format!("The model loads now. {}", replaying::LOADS),
            };
            moves.foot = match moves.fork {
                true => "A fork is being made. You can leave this page.",
                false => "The turn is replayed. You can leave this page.",
            };
            moves.report = Some(report.clone());
            return Some(moves);
        }
        let of = match &stands {
            Named::None => return None,
            Named::Unread => {
                moves.line =
                    "The agent says that a replay stands, in words that this page does not know."
                        .to_owned();
                moves.back = Some(LOAD);
                return Some(moves);
            }
            Named::Stands(of) => of,
        };
        let ours = report.filter(|r| seen.as_ref().is_some_and(|seen| r.is_the_one(seen)));
        moves.source = Some((of.source.run.clone(), named(of.source.through)));
        moves.fork = of.plays_on();
        moves.run = seen.and_then(|seen| seen.run).filter(|_| of.plays_on());
        moves.talks = of.talks();
        let Some(outcome) = &of.outcome else {
            let is = if of.done == 1 { "is" } else { "are" };
            moves.line = format!(
                "The agent goes through the earlier turns again: {} of {} {is} done.",
                of.done, of.turns
            );
            moves.back = Some(STOP);
            moves.foot = match moves.fork {
                true => "A fork is being made. You can leave this page.",
                false => "The turn is replayed. You can leave this page.",
            };
            moves.report = ours;
            return Some(moves);
        };
        let (state, said) = replaying::said_of(outcome);
        moves.failed = state == super::setup::workbench::PartState::Failed;
        moves.polls = false;
        moves.back = Some(if of.talks() { END } else { LOAD });
        moves.foot = match (of.talks(), of.plays_on()) {
            (true, _) => {
                "The fork stands on the agent. It is forgotten once the agent is loaded again, and its text stays here."
            }
            (false, true) => "No fork was made. The agent takes messages once it is loaded again.",
            (false, false) => "The agent takes messages once it is loaded again.",
        };
        let sent = ours.as_ref().and_then(|r| r.on.as_ref());
        let sent = sent.map(|on| on.sent.borrow().clone());
        moves.line = match sent {
            _ if !of.plays_on() => said,
            _ if !of.talks() => {
                // The words come back a moment after the outcome.
                moves.polls = sent == Some(Sent::Waits);
                let not = match sent {
                    Some(_) => "The talk was not opened, and the message was not sent.",
                    None => "The talk was not opened.",
                };
                format!("{not} {said}")
            }
            Some(Sent::Waits | Sent::Going) => {
                moves.polls = true;
                format!("{EARLIER} Your message goes to the agent now.")
            }
            Some(Sent::Given) => {
                moves.polls = true;
                format!("{EARLIER} The agent answers now.")
            }
            Some(Sent::Failed(why)) => {
                moves.failed = true;
                plain(&why)
            }
            Some(Sent::NotKnown) => {
                moves.failed = true;
                replaying::NOT_KNOWN.to_owned()
            }
            _ => format!("{EARLIER} {TOOLS_SAID}"),
        };
        moves.report = ours;
        Some(moves)
    }

    /// Whether it is of the open turn.
    fn is_of(&self, of: &Of) -> bool {
        let Some((run, through)) = &self.source else {
            return false;
        };
        if of.is_fork() {
            return self.run.as_ref() == Some(&of.run);
        }
        let last = if self.fork {
            of.cut.as_ref()
        } else {
            Some(&of.turn)
        };
        *run == of.run && last == Some(through)
    }

    /// The turn whose message the fork takes anew, or the one that is replayed.
    /// This server knows it of its own. Of another's it knows the last turn
    /// that is fed, and takes the next.
    fn left(&self) -> Option<String> {
        let (_, through) = self.source.as_ref()?;
        let on = self.report.as_ref().and_then(|r| r.on.as_ref());
        match (self.fork, on) {
            (false, _) => Some(through.clone()),
            (true, Some(on)) => Some(on.anew.turn.clone()),
            (true, None) => analysis_play_on::after(through),
        }
    }

    /// The fork's name, where it is one that stands or is being made.
    fn makes_a_fork(&self) -> bool {
        self.fork && (self.polls || self.talks)
    }

    /// **The words of the new message**, for the one who wrote them.
    fn words(&self, person: &str) -> Option<&str> {
        let report = self.report.as_ref()?;
        let on = report.on.as_ref()?;
        (report.person_id == person).then_some(on.anew.words.0.as_str())
    }

    /// Whether the agent may have the message, so that its trace tells it.
    fn sent(&self) -> bool {
        let on = self.report.as_ref().and_then(|r| r.on.as_ref());
        on.is_none_or(|on| matches!(*on.sent.borrow(), Sent::Given | Sent::Sent | Sent::NotKnown))
    }
}

/// **The box.**
#[derive(Template, Default)]
#[template(path = "analysis_fork.html")]
struct ForkBox {
    to: String,
    /// Where it is read again, while something moves.
    again: Option<String>,
    of: Of,
    heading: &'static str,
    small: Option<&'static str>,
    /// What stands in the message's box, and what was typed there first.
    words: Option<(String, String)>,
    /// The words can be changed.
    open: bool,
    /// The button, and whether it can be pressed at all.
    button: Option<(&'static str, bool)>,
    unloads: bool,
    /// Why it cannot be replayed, and why no other words can be tried.
    not: (Option<String>, Option<String>),
    said: Vec<String>,
    line: Option<(String, bool)>,
    link: Option<(&'static str, String)>,
    /// The fork takes messages here.
    goes: Option<Goes>,
    /// Its composer can be typed in, so no answer draws it anew.
    keeps: bool,
    /// What a page that keeps its composer is told beside it.
    told: Option<String>,
}

/// **The place where a person goes on in the fork** (Spec 6.7): Talk's own
/// composer, whose message is for this fork alone.
struct Goes {
    agent: String,
    run: String,
    /// Words that the agent never got, for the one who wrote them.
    words: String,
    /// Why this person sends nothing here.
    not: Option<&'static str>,
}

/// **The places of the talk in the middle column**: the turns that are placed
/// here, a turn that is held, and what a press of Stop came to.
#[derive(Template)]
#[template(path = "analysis_go_on.html")]
struct GoOn<'a> {
    /// None while no fork takes messages, and then the place is empty.
    agent: Option<&'a str>,
    swapped: bool,
}

/// **The foot's own part**: what stands on the agent, and the way back.
#[derive(Template)]
#[template(path = "analysis_foot.html")]
struct Foot<'a> {
    to: String,
    of: &'a Of,
    moves: Option<&'a Moves>,
    /// Why the person cannot take the way back.
    not: Option<&'static str>,
    /// The Stop, where the fork that takes messages is the open turn's.
    stop: String,
    swapped: bool,
}

/// **What moves, drawn alone**: the box, the foot, the new side and the fork's
/// row, each in the place of the one that stands. One that is over goes.
#[derive(Template)]
#[template(path = "analysis_fork_now.html")]
struct Now {
    side: String,
    foot: String,
    /// The places of the talk, where the page has none yet.
    on: String,
    pane: Option<Pane>,
    t: Option<TurnRow>,
    /// The page is the fork's own, whose turn is not the new side of another.
    own: bool,
    /// The page's box takes messages, so it stays, and `again` is where the
    /// rest is asked for.
    goes: bool,
    again: Option<String>,
    told: Option<String>,
    swapped: bool,
}

/// **What the tab draws of the fork beside the open turn.**
#[derive(Default)]
pub(super) struct Drawn {
    pub side: String,
    pub foot: String,
    /// The places of the talk in the middle column.
    pub on: String,
    /// Where what moves is read again.
    again: Option<String>,
    told: Option<String>,
    /// The new side of the pair, and the time that the old one began.
    pub new: Option<Pane>,
    pub row: Option<TurnRow>,
    /// The run of the fork that stands, whose row this one takes the place of.
    pub run: Option<String>,
}

/// A press that was not taken: why, and the words that came with it.
pub(super) struct Refused {
    pub why: String,
    pub words: Option<String>,
}

/// Words that came with a press, where no box can be drawn to hold them.
pub(super) fn you_typed(words: &str) -> String {
    format!("You typed: {words}")
}

/// The turn that the box is drawn at.
pub(super) struct Here<'a> {
    pub of: Of,
    pub conversation: &'a Conversation,
    pub exchange: &'a Exchange,
    pub has: Has,
}

/// **What the page has already**, which no later answer takes from it: the places
/// of the talk, the composer with what is typed in it, and whether it asked long
/// enough for what still comes.
#[derive(Clone, Copy, Default)]
pub(super) struct Has {
    on: bool,
    goes: bool,
    late: bool,
}

struct Reader<'a> {
    store: &'a Store,
    seams: &'a Seams,
    asker: &'a Listener,
    id: &'a AgentId,
    person: &'a str,
}

/// **The box, the foot and the new side for one turn**, whole. None without
/// the link's server half.
pub(super) async fn drawn(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    person: &str,
    here: Option<&Here<'_>>,
    refused: Option<Refused>,
    swapped: bool,
) -> anyhow::Result<Drawn> {
    let Some(asker) = seams.asker() else {
        return Ok(Drawn::default());
    };
    let reader = Reader {
        store,
        seams,
        asker,
        id,
        person,
    };
    let moves = Moves::of(seams, asker, id);
    let row = store.agent(id).await?;
    let row = row.ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
    let granted = store.verbs_on(person, id).await?;
    let nowhere = Of::default();
    let of = here.map_or(&nowhere, |here| &here.of);
    let foot = reader
        .foot(of, moves.as_ref(), &granted, &row, swapped)
        .await?;
    let ours = moves.as_ref().filter(|moves| moves.is_of(of));
    let on = GoOn {
        agent: ours.filter(|moves| moves.talks).map(|_| id.as_str()),
        swapped,
    };
    let on = on.render()?;
    let Some(here) = here else {
        return Ok(Drawn {
            foot,
            on,
            ..Drawn::default()
        });
    };
    // Before the trace is read, so that what lands meanwhile is found again.
    let seen = seen(store, id, moves.as_ref(), of).await?;
    let making = ours.filter(|moves| moves.makes_a_fork() && !of.is_fork());
    let (new, over) = match making {
        Some(moves) => reader.new_side(here, moves).await?,
        None => (None, None),
    };
    // One that gives refused words back is not read again, so that they stay.
    let holds = refused.as_ref().is_some_and(|r| r.words.is_some());
    let mut shape = reader
        .shape(here, moves.as_ref(), (&granted, &row), refused)
        .await?;
    if let Some(moves) = ours.filter(|moves| moves.talks && !moves.polls && !holds) {
        // Its trace tells the turn that left it, so an earlier message that
        // went nowhere is over.
        let told = new.as_ref().is_some_and(|new| new.turn.asked.is_some());
        let went_on = of.is_fork() || told;
        reader
            .goes_on(&mut shape, moves, went_on, &granted, &row)
            .await?;
    }
    let goes = shape.goes.as_ref();
    shape.keeps = goes.is_some_and(|goes| goes.not.is_none());
    let down = goes.is_some_and(|goes| goes.not == Some(super::cycle::TALK_NOT_CONNECTED));
    let has = Has {
        on: here.has.on || ours.is_some_and(|moves| moves.talks),
        goes: here.has.goes || shape.keeps,
        late: here.has.late && shape.keeps,
    };
    shape.told = if has.late {
        let said = format!(
            "Nothing came of the fork's trace for {LATE_MINUTES} minutes. Load this page again to look for it."
        );
        Some(said)
    } else {
        (here.has.goes && shape.goes.is_none()).then(|| NOT_HERE.to_owned())
    };
    let polls = moves.as_ref().is_some_and(|m| m.polls) || over == Some(false) || down;
    if polls && !holds && !has.late {
        shape.again = Some(again(id, of, &seen, has));
    }
    Ok(Drawn {
        side: shape.render()?,
        again: shape.again.clone(),
        told: shape.told.clone(),
        foot,
        on,
        row: making.map(|moves| reader.row(of, moves, new.as_ref().filter(|_| over == Some(true)))),
        run: making.and_then(|moves| moves.run.clone()),
        new,
    })
}

/// Where it is read again, and what the page has by then: the places of the
/// talk, and the composer, whose words no answer takes away. A page with a
/// composer may wait for a trace that never comes, so it is told until when it
/// asks.
fn again(id: &AgentId, of: &Of, seen: &str, has: Has) -> String {
    let until = Utc::now() + TimeDelta::minutes(LATE_MINUTES);
    let until = has.goes.then(|| until.timestamp().to_string());
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", &of.run)
        .append_pair("turn", &of.turn)
        .extend_pairs(of.cut.as_ref().map(|cut| ("cut", cut)))
        .append_pair("seen", seen)
        .append_pair("on", if has.on { "true" } else { "false" })
        .append_pair("goes", if has.goes { "true" } else { "false" })
        .extend_pairs(until.map(|until| ("until", until)))
        .finish();
    format!("/workbench/analysis/{id}/fork/now?{query}")
}

/// **What a page showed of what moves**, the fork's trace as far as it had
/// landed among it, so that the program is asked again only once that grew.
async fn seen(
    store: &Store,
    id: &AgentId,
    moves: Option<&Moves>,
    of: &Of,
) -> anyhow::Result<String> {
    let ours = moves.filter(|moves| moves.talks && moves.is_of(of));
    let gate = match ours {
        Some(_) => store.agent(id).await?.is_some_and(|a| a.gate.connected),
        None => false,
    };
    let run = ours.filter(|_| !of.is_fork());
    let fork = match run.and_then(|moves| moves.run.as_ref()) {
        Some(run) => conversations::fork_called(store, id, run).await?,
        None => None,
    };
    let bytes = fork.map_or(0, |fork| fork.trace.committed);
    let of = moves.map(|m| (&m.line, m.back, m.polls, &m.shown, &m.source));
    let of = format!("{of:?} {bytes} {gate}");
    Ok(crate::link::admin_service::sha256_hex(of.as_bytes())[..16].to_owned())
}

impl ForkBox {
    /// **A press that was not taken while something stands**: why, and its words
    /// in a box that takes none now.
    fn not_taken(&mut self, refused: Option<Refused>) {
        let Some(Refused { why, words }) = refused else {
            return;
        };
        self.said.push(plain(&why));
        if let Some(words) = words {
            self.words = Some((words.clone(), words));
        }
    }
}

impl Reader<'_> {
    async fn foot(
        &self,
        of: &Of,
        moves: Option<&Moves>,
        granted: &BTreeSet<String>,
        row: &Agent,
        swapped: bool,
    ) -> anyhow::Result<String> {
        let stop = match moves.is_some_and(|moves| moves.talks && moves.is_of(of)) {
            true => super::talk::stop_of_fork(self.store, self.asker, self.person, row).await?,
            false => String::new(),
        };
        // Where nothing stands there is nothing to unload.
        let unloads = moves.is_some();
        // For the one who can load it alone, since the keys stand here else.
        let down = moves.is_none() && row.load_state.as_deref() == Some("unloaded");
        let down = down && replaying::may_load(granted, row, false).is_none();
        let down = down.then(Moves::unloaded);
        let moves = moves.or(down.as_ref());
        let foot = Foot {
            stop,
            to: format!("/workbench/analysis/{}/fork", self.id),
            of,
            moves,
            not: moves
                .and_then(|moves| moves.back)
                .and_then(|_| replaying::may_load(granted, row, unloads)),
            swapped,
        };
        Ok(foot.render()?)
    }

    /// **The box takes the next message**, once the first one is done with. Where
    /// the talk `went_on` since, what became of that one is no news.
    async fn goes_on(
        &self,
        shape: &mut ForkBox,
        moves: &Moves,
        went_on: bool,
        granted: &BTreeSet<String>,
        row: &Agent,
    ) -> anyhow::Result<()> {
        let Some(run) = &moves.run else {
            return Ok(());
        };
        let on = moves.report.as_ref().and_then(|r| r.on.as_ref());
        let failed = on.is_some_and(|on| matches!(*on.sent.borrow(), Sent::Failed(_)));
        let unsent = moves.words(self.person).filter(|_| failed && !went_on);
        if went_on {
            shape.line = Some((format!("{EARLIER} {TOOLS_SAID}"), false));
        }
        let turns = granted.contains("turn");
        shape.heading = GO_ON;
        shape.words = None;
        shape.goes = Some(Goes {
            agent: self.id.to_string(),
            run: run.clone(),
            words: unsent.unwrap_or_default().to_owned(),
            not: super::cycle::talk_said(row.admin_alone(), turns, row.gate.connected),
        });
        let shared = self.store.shared_turn().await?;
        shape.small = shared
            .iter()
            .any(|agent| agent == self.id.as_str())
            .then_some("Others talk with this agent too, in the same conversation.");
        Ok(())
    }

    /// The box as it stands.
    async fn shape(
        &self,
        here: &Here<'_>,
        moves: Option<&Moves>,
        (granted, row): (&BTreeSet<String>, &Agent),
        refused: Option<Refused>,
    ) -> anyhow::Result<ForkBox> {
        let of = &here.of;
        let mut shape = ForkBox {
            to: format!("/workbench/analysis/{}/fork", self.id),
            of: of.clone(),
            heading: HEADING,
            ..ForkBox::default()
        };
        if of.is_fork() {
            shape.heading = GO_ON;
            match moves.filter(|moves| moves.is_of(of)) {
                Some(moves) => {
                    shape.line = Some((moves.line.clone(), moves.failed));
                }
                None => shape.said.push(FORK_OVER.to_owned()),
            }
            shape.not_taken(refused);
            return Ok(shape);
        }
        let typed = here.exchange.typed();
        if let Some(moves) = moves {
            if !moves.is_of(of) {
                shape.said.push(match moves.fork {
                    true => "A fork of another turn stands on this agent, or is being made. One stands at a time.".to_owned(),
                    false => "Another turn is replayed on this agent, or the agent is loaded after it. One goes on at a time.".to_owned(),
                });
                let to = moves.source.as_ref().and_then(|(run, through)| {
                    let own = analysis_play_on::after(through);
                    match (&moves.run, own) {
                        (Some(fork), Some(own)) if moves.talks => Some((fork, own)),
                        _ => Some((run, moves.left()?)),
                    }
                });
                // Never to the page that it stands on.
                let to = to.filter(|(run, turn)| (*run, turn) != (&of.run, &of.turn));
                shape.link =
                    to.map(|(run, turn)| ("Go to it", address(self.id.as_str(), run, Some(&turn))));
                shape.not_taken(refused);
                return Ok(shape);
            }
            let words = match moves.fork {
                true => moves.words(self.person),
                false => typed,
            };
            shape.words = words.map(plain).map(|words| (words.clone(), words));
            shape.line = Some((moves.line.clone(), moves.failed));
            shape.not_taken(refused);
            return Ok(shape);
        }

        let runs = replaying::runs(row);
        shape.unloads = runs;
        shape.small = Some(match runs {
            true => {
                "The agent is unloaded first, so a talk in progress ends. This one stays as it is."
            }
            false => "This talk stays as it is.",
        });
        let last = self.seams.replays.last(self.id);
        let last = last.filter(|last| {
            let through = match last.on {
                Some(_) => of.cut.as_ref(),
                None => Some(&of.turn),
            };
            last.run == of.run && Some(&last.turn) == through
        });
        self.came_to(&mut shape, last.as_ref(), of);
        // What was typed stands in the box though nobody received it.
        let unsent = last.as_ref().and_then(|last| last.unsent(self.person));
        let kept = refused.as_ref().and_then(|r| r.words.clone());
        let of_press = kept.is_some();
        shape.words = typed.map(plain).map(|typed| {
            let left = kept.or(unsent.map(|words| words.0.clone()));
            (left.unwrap_or_else(|| typed.clone()), typed)
        });
        if let Some(refused) = refused {
            shape.line = Some((plain(&refused.why), true));
        }

        // **Why it cannot be done, by what is known without asking**.
        let common = if !granted.contains("replay") {
            Some(NOT_YOURS.to_owned())
        } else if runs && !granted.contains("unload") {
            Some(NO_UNLOAD.to_owned())
        } else {
            not_offered(self.asker, self.id).map(str::to_owned)
        };
        let asked = here.exchange.asked_the_model();
        // The replay needs a mark, so a turn that takes none has no replay.
        let of_replay = || {
            here.exchange
                .no_replay()
                .or_else(|| here.exchange.no_mark())
        };
        shape.not.0 = match &common {
            Some(why) => Some(why.clone()),
            None if !asked => Some(NOTHING_ASKED.to_owned()),
            None => of_replay(),
        };
        let gate = row.gate.state == CredentialState::Live;
        shape.not.1 = match common {
            Some(why) => Some(why),
            None if !asked => Some(NOTHING_ASKED.to_owned()),
            None if typed.is_none() => Some(NO_WORDS.to_owned()),
            None if of.cut.is_none() => Some(THE_FIRST.to_owned()),
            None if !granted.contains("turn") => Some(NO_TURN.to_owned()),
            None if here.conversation.began_on_nothing() => Some(NO_SAVE_POINT.to_owned()),
            None if !gate => Some(NO_GATE.to_owned()),
            None => analysis_play_on::not_offered(self.asker, self.id).map(str::to_owned),
        };
        shape.open = shape.words.is_some() && shape.not.1.is_none();
        let can = (shape.not.0.is_none(), shape.not.1.is_none());
        // A box that takes no words shows the turn's own, which its button
        // replays, or what was just refused and then no button.
        let changed = |(words, was): &(String, String)| words != was;
        let mut offers = true;
        if !shape.open && shape.words.as_ref().is_some_and(changed) {
            offers = !of_press;
            shape.words = shape.words.take().map(|(words, was)| match of_press {
                true => (words, was),
                false => (was.clone(), was),
            });
        }
        shape.button = offers.then_some(match (can, shape.open) {
            ((true, _), false) => (REPLAY, true),
            ((true, _), true) => (BOTH, true),
            ((false, true), _) => (TRY, true),
            ((false, false), _) => (TRY, false),
        });
        // One reason for both is said once.
        if shape.not.0 == shape.not.1 {
            shape.said.extend(shape.not.0.take());
            shape.not.1 = None;
        }
        if shape.open {
            if of.leaves_out {
                shape.said.push("The turns between this one and the last that asked the model before it are left out of the fork.".to_owned());
            }
            let this = [self.id.to_string()];
            let talks = self
                .store
                .talks_of_programs(&this, Some(&of.run), 1)
                .await?;
            shape
                .said
                .extend(talks.first().map(|_| OF_A_PROGRAM.to_owned()));
        }
        Ok(shape)
    }

    /// What the last press on this turn came to, where nothing stands.
    fn came_to(&self, shape: &mut ForkBox, last: Option<&Report>, of: &Of) {
        if let Some(last) = last {
            match &*last.step.borrow() {
                Step::Came(_, Came::Refused(why)) => shape.line = Some((plain(why), true)),
                Step::Came(_, Came::NotKnown) => {
                    shape.line = Some((
                        "Whether it began is not known. Look at the agent's page, and ask again once the agent is unloaded.".to_owned(),
                        true,
                    ));
                }
                _ => {}
            }
        }
        // The load after it failed, and the agent did not stand since.
        if let Some(again) = self.seams.replays.again(self.id)
            && again.of == (Some(of.run.clone()), Some(of.turn.clone()))
            && let (Again::Failed(_, why), at) = again.step()
            && self.asker.stood(self.id).ran.is_none_or(|ran| ran <= at)
        {
            shape.line = Some((plain(&why), true));
        }
        if shape.line.is_some() {
            return;
        }
        let seen = self.asker.replays_seen();
        let seen = seen.borrow();
        let ended = seen.get(self.id).and_then(|seen| seen.ended.as_ref());
        let Some(ended) = ended.filter(|ended| {
            let through = match ended.plays_on() {
                true => of.cut.as_ref(),
                false => Some(&of.turn),
            };
            ended.source.run == of.run && through == Some(&named(ended.source.through))
        }) else {
            return;
        };
        shape.line = Some(match &ended.outcome {
            _ if ended.talks() => (
                "The last fork from here is over. The agent remembers nothing of it.".to_owned(),
                false,
            ),
            Some(outcome) if ended.plays_on() => (
                format!(
                    "The last fork from here was not made. {}",
                    replaying::said_of(outcome).1
                ),
                false,
            ),
            Some(outcome) => (
                format!("The last replay: {}", replaying::said_of(outcome).1),
                false,
            ),
            None => (
                "The last replay was unloaded before this server heard how it came out.".to_owned(),
                false,
            ),
        });
    }

    /// **The new answer beside the old one**, and whether its turn is over. While the agent has no
    /// message its place is held.
    async fn new_side(
        &self,
        here: &Here<'_>,
        moves: &Moves,
    ) -> anyhow::Result<(Option<Pane>, Option<bool>)> {
        let was = here.exchange.typed().map(plain);
        let was = was.unwrap_or_default();
        let fork = match moves.run.as_ref().filter(|_| moves.talks) {
            Some(run) => conversations::fork_called(self.store, self.id, run).await?,
            None => None,
        };
        if let Some(fork) = &fork
            && let Some(turn) = analysis_play_on::after(&named(fork.through))
            && let Some((pane, over)) = self.read(fork, &turn, &was).await?
        {
            return Ok((Some(pane), Some(over)));
        }
        let mut pane = Pane::new("The fork".to_owned());
        if let Some(words) = moves.words(self.person) {
            pane.turn.changed = super::changed_words::changed(&was, &plain(words));
        }
        // One that nobody received has no answer to wait for.
        let waits = moves.polls || moves.sent();
        pane.waits = Some(match (waits, &moves.report) {
            // Begun elsewhere, or before this server started.
            (_, None) if moves.talks => "No turn of the fork is on its trace yet.",
            (true, _) => "The new answer comes here.",
            (false, _) => "The agent did not get the message.",
        });
        Ok((Some(pane), Some(!(moves.talks && moves.sent()))))
    }

    /// The fork's turn, or none where its trace does not hold it yet.
    async fn read(
        &self,
        fork: &Fork,
        turn: &str,
        was: &str,
    ) -> anyhow::Result<Option<(Pane, bool)>> {
        let (store, seams, id) = (self.store, self.seams, self.id);
        let read = whole_turn(store, seams, id, &fork.trace, Some(fork), turn).await?;
        let (exchange, _, ran) = match read {
            Ok(read) => read,
            Err(failed) => {
                // Its trace may not hold the turn yet.
                if !matches!(failed, Failed::Refused { .. }) {
                    tracing::warn!("{id}: a fork's new turn was not read: {}", failed.said());
                }
                return Ok(None);
            }
        };
        let (at, over) = (wall(exchange.started_wall_ms), exchange.is_over());
        let mut pane = Pane::new(the_fork(at, Utc::now()));
        pane.turn = exchange.view(ran);
        if let Some(asked) = &pane.turn.asked {
            pane.turn.changed = super::changed_words::changed(was, asked);
        }
        Ok(Some((pane, over)))
    }

    /// The fork's row in the list, before its own turn stands there.
    fn row(&self, of: &Of, moves: &Moves, new: Option<&Pane>) -> TurnRow {
        let told = new.and_then(|new| new.turn.asked.clone());
        let turn = moves.source.as_ref();
        let turn = turn.and_then(|(_, through)| analysis_play_on::after(through));
        let (href, note) = match (&moves.run, &told) {
            (Some(run), Some(_)) => (
                address(self.id.as_str(), run, turn.as_deref()),
                super::analysis_fork::fork_of(Some(Utc::now()), Utc::now()),
            ),
            _ => (
                address(self.id.as_str(), &of.run, Some(&of.turn)),
                match moves.talks {
                    true => "On the agent now".to_owned(),
                    false => "Being made".to_owned(),
                },
            ),
        };
        let words = told.or_else(|| moves.words(self.person).map(plain));
        TurnRow {
            href,
            at: String::new(),
            label: words.unwrap_or_else(|| "A fork".to_owned()),
            note: Some(note),
            marks: String::new(),
            here: false,
            fork: true,
            stands: true,
        }
    }
}

#[derive(Deserialize)]
struct Look {
    run: String,
    turn: String,
    cut: Option<String>,
    seen: Option<String>,
    /// The page has the places of the talk already.
    #[serde(default)]
    on: bool,
    /// It has the composer too.
    #[serde(default)]
    goes: bool,
    /// Until when it asks where nothing comes, in seconds of the epoch.
    until: Option<i64>,
}

#[derive(Deserialize)]
struct Press {
    act: String,
    run: Option<String>,
    turn: Option<String>,
    unloads: Option<String>,
    shown: Option<String>,
    words: Option<String>,
}

pub(super) fn routes(seams: Seams, asker: Listener) -> Router<Store> {
    let (page, read) = (Page::new(seams.clone(), asker.clone()), seams.clone());
    let again = Page::new(seams, asker);
    Router::new()
        .route(
            "/workbench/analysis/{agent}/fork",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(form): Form<Press>| {
                    let page = page.clone();
                    async move { press(&page, store, headers, agent, form).await }
                },
            ),
        )
        .route(
            "/workbench/analysis/{agent}/fork/now",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(ask): Query<Look>| {
                    let (seams, page) = (read.clone(), again.clone());
                    async move { now(&page, &seams, store, headers, agent, ask).await }
                },
            ),
        )
}

/// **What moves, read again** without refreshing the session's last use: 204
/// where nothing changed, and then the program is asked nothing.
async fn now(
    page: &Page,
    seams: &Seams,
    store: Store,
    headers: HeaderMap,
    agent: String,
    ask: Look,
) -> Response {
    let read = readable_in_background(&store, &seams.policy, &headers, &agent).await;
    let (session, id) = match read {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    page.hear(&id, HEARD_AGAIN, false).await;
    let drawn = again_drawn(page, seams, &store, &session.person_id, &id, ask).await;
    match drawn {
        Ok(Some(html)) => drawn_html(StatusCode::OK, Ok(html)),
        Ok(None) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => fault(e),
    }
}

async fn again_drawn(
    page: &Page,
    seams: &Seams,
    store: &Store,
    person: &str,
    id: &AgentId,
    ask: Look,
) -> anyhow::Result<Option<String>> {
    let of = Of {
        run: ask.run,
        turn: ask.turn,
        cut: ask.cut,
        leaves_out: false,
    };
    let moves = Moves::of(seams, page.asker(), id);
    let same = ask.seen == Some(seen(store, id, moves.as_ref(), &of).await?);
    let past = |until| Utc::now().timestamp() > until;
    let late = same && ask.until.is_some_and(past);
    if same && !late {
        return Ok(None);
    }
    let place = deadline::before(seams.pages.acquire(), Instant::now() + WAITS).await;
    // The next read finds what this one could not.
    let Ok(_place) = place else {
        return Ok(None);
    };
    let conversation = match conversations::fork_called(store, id, &of.run).await? {
        Some(fork) => Some(fork.trace),
        None => conversations::called(store, id, std::slice::from_ref(&of.run))
            .await?
            .pop(),
    };
    let Some(conversation) = conversation else {
        return Ok(None);
    };
    let Ok(turns) = turns_of(seams, id, &conversation).await else {
        return Ok(None);
    };
    let Some(at) = turns.iter().position(|turn| turn.turn == of.turn) else {
        return Ok(None);
    };
    let here = Here {
        of: Of::new(&of.run, &turns, at),
        conversation: &conversation,
        exchange: &turns[at],
        has: Has {
            on: ask.on,
            goes: ask.goes,
            late,
        },
    };
    let drawn = drawn(store, seams, id, person, Some(&here), None, true).await?;
    let now = Now {
        side: drawn.side,
        foot: drawn.foot,
        on: if ask.on { String::new() } else { drawn.on },
        goes: ask.goes,
        again: drawn.again,
        told: drawn.told,
        pane: drawn.new,
        t: drawn.row,
        own: here.of.is_fork(),
        swapped: true,
    };
    Ok(Some(now.render()?))
}

/// What a press failed with: the page's status, and why.
type Not = (StatusCode, String);

fn conflict(why: impl Into<String>) -> Not {
    (StatusCode::CONFLICT, why.into())
}

/// **A press at the box or in the foot**. It runs to its end once it began,
/// though nobody waits for its answer, and the tab is opened again to show what
/// it came to.
async fn press(
    page: &Page,
    store: Store,
    headers: HeaderMap,
    agent: String,
    form: Press,
) -> Response {
    let read = readable(&store, &page.seams.policy, &headers, &agent).await;
    let (session, id, _) = match read {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    if !matches!(form.act.as_str(), "try" | "again") {
        return (StatusCode::BAD_REQUEST, "no such act on this page").into_response();
    }
    let run = form.run.clone().filter(|run| !run.is_empty());
    let turn = form.turn.clone().filter(|turn| !turn.is_empty());
    let to = match &run {
        Some(run) => address(id.as_str(), run, turn.as_deref()),
        None => format!("/workbench/analysis/{id}"),
    };
    // A browser ends a line in its own way.
    let words = form.words.as_ref().map(|words| words.replace("\r\n", "\n"));
    let desk = Desk {
        page: page.clone(),
        store: store.clone(),
        session: session.clone(),
        id: id.clone(),
        run: run.clone(),
        turn: turn.clone(),
    };
    let went = tokio::spawn(async move { desk.does(form).await }).await;
    let (status, why) = match went {
        Ok(Ok(())) => return (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response(),
        Ok(Err(not)) => not,
        Err(_) => return fault(anyhow::anyhow!("the task of a press ended early")),
    };
    let place = deadline::before(page.seams.pages.acquire(), Instant::now() + WAITS).await;
    let Ok(_place) = place else {
        let typed = words.map_or(String::new(), |words| you_typed(&words));
        let why = format!("{why} {} {typed}", Failed::Busy.said());
        return (StatusCode::SERVICE_UNAVAILABLE, why).into_response();
    };
    let (ask, left) = (
        Ask { run, turn },
        Left::Fork(status, Refused { why, words }),
    );
    whole_page(store, &page.seams, session, id, ask, left).await
}

struct Desk {
    page: Page,
    store: Store,
    session: Session,
    id: AgentId,
    run: Option<String>,
    turn: Option<String>,
}

impl Desk {
    async fn does(&self, form: Press) -> Result<(), Not> {
        let (page, id) = (&self.page, &self.id);
        let by = Asker::session(self.session.session_id, self.session.person_id.clone());
        let shed = || (StatusCode::SERVICE_UNAVAILABLE, VerbError::Shed.to_string());
        if form.act == "again" {
            let admission = page.asker().admit_ask(&by.person_id).ok_or_else(shed)?;
            let (of, shown) = ((self.run.clone(), self.turn.clone()), form.shown);
            let shown = shown.unwrap_or_default();
            let again = page.again(&self.store, admission, by, id, of, &shown);
            return again.await.map_err(conflict);
        }
        let (Some(run), Some(turn)) = (&self.run, &self.turn) else {
            return Err((
                StatusCode::BAD_REQUEST,
                "The form names no turn.".to_owned(),
            ));
        };
        if ReplayKind::named(run).is_some() {
            return Err(conflict("It is not yet possible to fork a fork."));
        }
        // By the grants, before anything is read or marked.
        let unload = form.unloads.is_some().then_some(("unload", NO_UNLOAD));
        let needs = [Some(("replay", NOT_YOURS)), unload];
        let carried = carried(&self.store, &by, id, &needs).await;
        carried.map_err(conflict)?;
        if let Some(why) = not_offered(page.asker(), id) {
            return Err(conflict(why));
        }
        let found = conversations::called(&self.store, id, std::slice::from_ref(run)).await;
        let found = found.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, unread(id, e)));
        let conversation = found?.pop().ok_or_else(|| conflict(NOT_KEPT))?;
        let (through, on) = self
            .what(&conversation, turn, form.words.as_deref())
            .await?;
        let replays = on.is_none();
        let admission = page.asker().admit_ask(&by.person_id).ok_or_else(shed)?;
        let begins = Begin {
            store: self.store.clone(),
            seams: page.seams.clone(),
            asker: page.asker().clone(),
            by,
            agent: id.clone(),
            conversation: conversation.clone(),
            turn: through,
            unloads: form.unloads.is_some(),
            on,
        };
        // **The mark that a replay needs is this press's own**, and goes again
        // where nothing came of it.
        let made = match replays {
            true => self
                .mark(&conversation, turn, true)
                .await
                .map_err(conflict)?,
            false => false,
        };
        match begin(admission, begins).await {
            Ok(report) if made => {
                let (seams, id, session) = (page.seams.clone(), id.clone(), self.session.clone());
                let turn = turn.clone();
                tokio::spawn(async move {
                    let mut step = report.step.clone();
                    let came = step.wait_for(|step| matches!(step, Step::Came(..))).await;
                    let not = came.is_ok_and(|s| matches!(&*s, Step::Came(_, Came::Refused(_))));
                    if not {
                        unmark(&seams, &id, &conversation, &turn, &session).await;
                    }
                });
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(why) => {
                if made {
                    unmark(&page.seams, id, &conversation, turn, &self.session).await;
                }
                Err(conflict(why))
            }
        }
    }

    /// **What the words in the box ask for**: the turn that is fed last, and the
    /// message to take anew, or none where they are the turn's own.
    async fn what(
        &self,
        conversation: &Conversation,
        turn: &str,
        words: Option<&str>,
    ) -> Result<(String, Option<Anew>), Not> {
        let seams = &self.page.seams;
        let place = deadline::before(seams.pages.acquire(), Instant::now() + WAITS).await;
        let failed = |failed: Failed| match failed {
            Failed::Refused { .. } => conflict(failed.said()),
            failed => (StatusCode::SERVICE_UNAVAILABLE, failed.said()),
        };
        let _place = place.map_err(|_| failed(Failed::Busy))?;
        let turns = turns_of(seams, &self.id, conversation)
            .await
            .map_err(failed)?;
        let at = turns.iter().position(|t| t.turn == turn);
        let at = at.ok_or_else(|| conflict("This conversation holds no such turn."))?;
        let here = &turns[at];
        if !here.asked_the_model() {
            return Err(conflict(NOTHING_ASKED));
        }
        let same = || Ok((turn.to_owned(), None));
        let (Some(words), Some(was)) = (words, here.typed()) else {
            return same();
        };
        let was = Words(was.to_owned());
        let words = analysis_play_on::typed(words, &was).map_err(conflict)?;
        if words == was {
            return same();
        }
        if words.0.trim().is_empty() {
            return Err(conflict(EMPTY));
        }
        let cut = analysis_play_on::cut(&turns, at)
            .ok_or_else(|| conflict(format!("{THE_FIRST} It can be replayed as it was.")))?;
        let turn = turn.to_owned();
        Ok((cut.turn.clone(), Some(Anew { turn, words })))
    }

    async fn mark(
        &self,
        conversation: &Conversation,
        turn: &str,
        stands: bool,
    ) -> Result<bool, String> {
        let seams = &self.page.seams;
        replay_mark(seams, &self.id, conversation, turn, &self.session, stands).await
    }
}

/// The mark is taken back, where nothing was begun. One that a person gave
/// words meanwhile stays.
async fn unmark(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    session: &Session,
) {
    if let Err(why) = replay_mark(seams, id, conversation, turn, session, false).await {
        tracing::warn!("{id}: the mark of a replay that did not begin stays: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay_ask::PlaysOn;

    /// **A fork's turn is the one whose message it takes anew**, though turns
    /// that asked nothing lie between it and the last that is fed.
    ///
    /// Perturbation: take the next after the cut.
    #[test]
    fn a_fork_leads_to_the_turn_that_it_took_anew() {
        let on = PlaysOn {
            anew: Anew {
                turn: "t-4".to_owned(),
                words: Words("w".to_owned()),
            },
            sent: tokio::sync::watch::channel(Sent::Waits).1,
        };
        let report = Report {
            agent: "ag-0000000000000001".parse().unwrap(),
            person_id: "pe-0123456789abcdef".to_owned(),
            at: Utc::now(),
            run: "r".to_owned(),
            turn: "t-2".to_owned(),
            session: "s".to_owned(),
            unloads: false,
            step: tokio::sync::watch::channel(Step::Asked).1,
            on: Some(on),
        };
        let mut moves = Moves {
            source: Some(("r".to_owned(), "t-2".to_owned())),
            fork: true,
            run: None,
            talks: false,
            line: String::new(),
            failed: false,
            back: None,
            foot: "",
            polls: true,
            shown: String::new(),
            report: Some(report),
        };
        assert_eq!(moves.left().as_deref(), Some("t-4"));
        moves.report = None;
        assert_eq!(moves.left().as_deref(), Some("t-3"), "of another's");
        moves.fork = false;
        assert_eq!(moves.left().as_deref(), Some("t-2"));
    }
}
