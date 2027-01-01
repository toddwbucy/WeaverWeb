//! conforms: web-a-person-asks-for-a-replay-and-reads-how-it-ended
//!
//! **The page of an agent's replay** (Spec 6.8): the question before it, its
//! four steps, how it ended, and the agent's load after it. What stands goes
//! before what is asked, so whoever may read the agent finds the replay that
//! runs, from whichever page they come. Each step says its result only once it
//! happened.

use std::collections::BTreeSet;
use std::time::Duration;

use tokio::time::Instant;

use askama::Template;
use axum::Router;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;

use super::analysis::Seams;
use super::analysis_plan;
use super::analysis_play_on::{self, Kept, NO_TURN};
use super::analysis_replay::{
    Begin, FURTHER_MODEL, NO_UNLOAD, NOT_YOURS, begin, carried, hear, load_again, not_offered,
    unread,
};
use super::reading::{fault, live_ceiling, readable, readable_in_background};
use super::setup::workbench::{Go, PartState};
use super::talk::drawn_html;
use super::unshown::plain;
use crate::conversations::{self, Conversation};
use crate::link::listener::{Admission, Asker, Listener, VerbError};
use crate::link::register::Agent;
use crate::replay_ask::{
    Again, Came, Named, Outcome, Reload, Report, Seen, Sent, Stage, Stands, Step, Words,
};
use crate::replay_stream::{NOBODYS, TOOLS_SAID};
use crate::store::identity::Author;
use crate::store::{AgentId, Store};

const REPLAY: &str = "Replay to here";
const UNLOAD_AND_REPLAY: &str = "Unload the agent and replay";
const PLAY_ON: &str = "Play on from here";
const UNLOAD_AND_PLAY_ON: &str = "Unload the agent and play on";
const AGAIN: &str = "Load the agent again";
const TALK: &str = "Go to Talk";

#[derive(Clone)]
struct Page {
    seams: Seams,
    asker: Listener,
}

/// The conversation's run and the turn that the replay goes to, and on a read
/// again what the page shows.
#[derive(Deserialize, Default, Clone)]
struct Ask {
    run: Option<String>,
    turn: Option<String>,
    seen: Option<String>,
    /// The page is of a talk that plays on after the turn.
    on: Option<String>,
    /// What stood in the message's box as a press was refused, which no address
    /// holds.
    #[serde(skip)]
    words: Option<Words>,
}

#[derive(Deserialize)]
struct Press {
    act: String,
    run: Option<String>,
    turn: Option<String>,
    /// The page said that the agent is unloaded first.
    unloads: Option<String>,
    /// The run that the page showed as loaded.
    loaded: Option<String>,
    /// The replay that the page showed as standing, by its session.
    shown: Option<String>,
    on: Option<String>,
    /// The message that a talk goes on with.
    words: Option<String>,
}

pub(super) fn routes(seams: Seams, asker: Listener) -> Router<Store> {
    let page = Page { seams, asker };
    let (pressed, read) = (page.clone(), page.clone());
    Router::new()
        .route(
            "/workbench/analysis/{agent}/replay",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(ask): Query<Ask>| {
                    let page = page.clone();
                    async move { page.whole(store, headers, agent, ask).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Form(press): Form<Press>| {
                    let page = pressed.clone();
                    async move { page.press(store, headers, agent, press).await }
                },
            ),
        )
        .route(
            "/workbench/analysis/{agent}/replay/now",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(ask): Query<Ask>| {
                    let page = read.clone();
                    async move { page.now(store, headers, agent, ask).await }
                },
            ),
        )
}

/// One step as it draws.
#[derive(Debug, PartialEq)]
struct Line {
    name: &'static str,
    state: PartState,
    said: String,
}

/// **What the page shows**, whole or read again.
struct View {
    heading: String,
    said: Vec<String>,
    steps: Vec<Line>,
    /// How the replay ended.
    ended: Option<String>,
    /// The second button, in the box: the load again, where it is not the
    /// page's main act.
    beside: Option<&'static str>,
    /// The message in its box, before a talk plays on.
    words: Option<String>,
    /// The message that did not reach the agent, for the one who wrote it.
    unsent: Option<String>,
    /// What the main button does, `replay` or `again`.
    act: &'static str,
    unloads: bool,
    /// The run that is loaded, which that unload ends.
    loaded: String,
    /// The replay that stands ([`token`]).
    shown: String,
    /// Something moves by itself, so the page reads again.
    polls: bool,
    go: Go,
}

#[derive(Template)]
#[template(path = "analysis_replay.html")]
struct ReplayPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent: String,
    /// Why a press was not taken, and the message that came with it.
    refused: Option<(String, Option<String>)>,
    now: Now,
    go: Go,
    swapped: bool,
}

struct Now {
    agent_id: String,
    run: String,
    turn: String,
    on: bool,
    again: String,
    view: Drawn,
}

/// The view without its button, which stands in the foot.
struct Drawn {
    heading: String,
    said: Vec<String>,
    steps: Vec<Line>,
    ended: Option<String>,
    beside: Option<&'static str>,
    words: Option<String>,
    unsent: Option<String>,
    act: &'static str,
    unloads: bool,
    /// The run that is loaded, which that unload ends.
    loaded: String,
    shown: String,
    polls: bool,
}

#[derive(Template)]
#[template(path = "analysis_replay_alone.html")]
struct Alone {
    now: Now,
    go: Go,
    swapped: bool,
}

impl Page {
    async fn whole(&self, store: Store, headers: HeaderMap, agent: String, ask: Ask) -> Response {
        self.drawn(store, headers, agent, ask, None).await
    }

    /// The whole page, `refused` where a press was not taken.
    async fn drawn(
        &self,
        store: Store,
        headers: HeaderMap,
        agent: String,
        ask: Ask,
        refused: Option<(StatusCode, String)>,
    ) -> Response {
        let read = readable(&store, &self.seams.policy, &headers, &agent).await;
        let (session, id, _) = match read {
            Ok(read) => read,
            Err(answer) => return answer,
        };
        self.hear(&id, HEARD, true).await;
        let told = refused.as_ref().map(|(_, why)| why.as_str());
        let read = async {
            let admin = store.is_admin(&session.person_id).await?;
            let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
            let by = Asker::session(session.session_id, session.person_id.clone());
            let (row, view) = self.view(&store, &by, told, &id, &ask).await?;
            Ok::<_, anyhow::Error>((admin, chrome, row, view))
        };
        let (admin, chrome, row, view) = match read.await {
            Ok(read) => read,
            Err(e) => return fault(e),
        };
        let mut status = StatusCode::OK;
        // **It stands beside what the page reads again**, so that it stays while
        // another replay moves there. A message that no box holds stays with it.
        let refused = refused.map(|(of, why)| {
            status = of;
            let held = [&view.words, &view.unsent];
            let words = ask.words.as_ref().map(|words| words.0.clone());
            // One that was sent as the trace has it keeps the ends of its lines.
            let drawn = |w: &str| {
                let mut held = held.iter().filter_map(|held| held.as_deref());
                held.any(|held| held.replace("\r\n", "\n") == w)
            };
            let words = words.filter(|w| !w.trim().is_empty() && !drawn(w));
            (plain(&why), words)
        });
        let (now, go) = Now::of(&id, &ask, view);
        let page = ReplayPage {
            here: if admin { "workbench" } else { "agents" },
            who: session.name,
            admin,
            chrome,
            agent: row.name,
            refused,
            now,
            go,
            swapped: false,
        };
        drawn_html(status, page.render())
    }

    /// **What moves, read again** without refreshing the session's last use:
    /// 204 where nothing changed.
    async fn now(&self, store: Store, headers: HeaderMap, agent: String, ask: Ask) -> Response {
        let read = readable_in_background(&store, &self.seams.policy, &headers, &agent).await;
        let (session, id) = match read {
            Ok(read) => read,
            Err(answer) => return answer,
        };
        self.hear(&id, HEARD_AGAIN, false).await;
        let by = Asker::session(session.session_id, session.person_id);
        let view = match self.view(&store, &by, None, &id, &ask).await {
            Ok((_, view)) => view,
            Err(e) => return fault(e),
        };
        if view.polls && Some(view.digest()) == ask.seen {
            return StatusCode::NO_CONTENT.into_response();
        }
        let (now, go) = Now::of(&id, &ask, view);
        let alone = Alone {
            now,
            go,
            swapped: true,
        };
        drawn_html(StatusCode::OK, alone.render())
    }

    /// **A press**: the replay, or the load after one. Both run on by
    /// themselves, and the page is opened again to show them.
    async fn press(
        &self,
        store: Store,
        headers: HeaderMap,
        agent: String,
        press: Press,
    ) -> Response {
        let read = readable(&store, &self.seams.policy, &headers, &agent).await;
        let (session, id, _) = match read {
            Ok(read) => read,
            Err(answer) => return answer,
        };
        let ask = Ask {
            run: press.run.clone().filter(|run| !run.is_empty()),
            turn: press.turn.clone().filter(|turn| !turn.is_empty()),
            seen: None,
            on: press.on.clone().filter(|on| !on.is_empty()),
            // A browser ends a line in its own way.
            words: press.words.map(|words| Words(words.replace("\r\n", "\n"))),
        };
        let to = address(&id, "", &ask, None);
        let by = Asker::session(session.session_id, session.person_id);
        let Some(admission) = self.asker.admit_ask(&by.person_id) else {
            let shed = (StatusCode::SERVICE_UNAVAILABLE, VerbError::Shed.to_string());
            return self.drawn(store, headers, agent, ask, Some(shed)).await;
        };
        let went = match (press.act.as_str(), &ask.run, &ask.turn) {
            ("again", ..) => {
                let shown = press.shown.unwrap_or_default();
                let again = self.again(&store, admission, by, &id, &ask, &shown);
                again.await
            }
            ("replay", Some(run), Some(turn)) => {
                let found = conversations::called(&store, &id, std::slice::from_ref(run)).await;
                let conversation = match found {
                    Ok(mut found) => found.pop(),
                    Err(e) => {
                        let why = (StatusCode::INTERNAL_SERVER_ERROR, unread(&id, e));
                        return self.drawn(store, headers, agent, ask, Some(why)).await;
                    }
                };
                match conversation {
                    None => Err(NOT_KEPT.to_owned()),
                    Some(conversation) => {
                        let on = match (&ask.on, &ask.words) {
                            (None, _) => Ok(None),
                            (Some(_), Some(words)) if !words.0.trim().is_empty() => {
                                let was = analysis_play_on::message(
                                    &self.seams,
                                    &id,
                                    &conversation,
                                    turn,
                                );
                                let was = was.await.map_err(|not| not.why);
                                was.and_then(|was| analysis_play_on::typed(&words.0, &was))
                                    .map(Some)
                            }
                            (Some(_), _) => {
                                Err("The message is empty. Write one, and press again.".to_owned())
                            }
                        };
                        let on = match on {
                            Ok(on) => on,
                            Err(why) => {
                                let refused = Some((StatusCode::CONFLICT, why));
                                return self.drawn(store, headers, agent, ask, refused).await;
                            }
                        };
                        let begins = Begin {
                            store: store.clone(),
                            seams: self.seams.clone(),
                            asker: self.asker.clone(),
                            by,
                            agent: id.clone(),
                            conversation,
                            turn: turn.clone(),
                            unloads: press.unloads.is_some(),
                            loaded: press.loaded.clone(),
                            on,
                        };
                        begin(admission, begins).await.map(|_| ())
                    }
                }
            }
            _ => return (StatusCode::BAD_REQUEST, "no such act on this page").into_response(),
        };
        match went {
            Ok(()) => (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response(),
            Err(why) => {
                let refused = Some((StatusCode::CONFLICT, why));
                self.drawn(store, headers, agent, ask, refused).await
            }
        }
    }

    /// **The agent's load on a press**: of the replay that the page showed and
    /// of no other, and only where the person's grants carry each act.
    async fn again(
        &self,
        store: &Store,
        admission: Admission,
        by: Asker,
        id: &AgentId,
        ask: &Ask,
        shown: &str,
    ) -> Result<(), String> {
        if self.seams.replays.loads(id) {
            return Ok(());
        }
        let (mut stands, mut run) = (self.stands(id), self.asker.run_loaded(id));
        let unload = (stands != Named::None).then_some(("unload", NO_LOAD));
        let needs = [Some(("load", NO_LOAD)), unload];
        carried(store, &by, id, &needs).await?;
        let other = "Nothing was asked, since this page showed something else than what stands now. Look at it as it is, and press again.";
        if token(&stands) != shown {
            return Err(other.to_owned());
        }
        // Its last word may be old, and no other replay is stopped for it.
        if stands != Named::None {
            hear(&self.asker, id).await?;
            (stands, run) = (self.stands(id), self.asker.run_loaded(id));
        }
        if token(&stands) != shown {
            return Err(other.to_owned());
        }
        if self.seams.replays.makes(id) {
            return Err(
                "A replay is made ready for this agent now, so it was not loaded.".to_owned(),
            );
        }
        let row = store.agent(id).await.ok().flatten();
        if stands == Named::None && row.is_some_and(|row| runs(&row)) {
            return Err("The agent runs already.".to_owned());
        }
        let of = (ask.run.clone(), ask.turn.clone());
        let (replays, asker) = (&self.seams.replays, &self.asker);
        // The run of the replay that was judged to be the one the page showed.
        let unloads = (stands != Named::None).then_some(run);
        load_again(replays, asker, admission, by, id.clone(), unloads, of);
        Ok(())
    }

    /// **The agent is asked how it stands** where its last word is older than
    /// `than`: a replay may be begun on its appliance, and a line of a trace may
    /// be lost. The page waits for the answer a little, or not at all.
    async fn hear(&self, id: &AgentId, than: Duration, waits: bool) {
        let old = self.seen(id).is_none_or(|seen| seen.at.elapsed() >= than);
        let asks = self.asker.ceiling_carries(id, &["show"]) == Some(true);
        if !old || !asks || !self.seams.replays.asks_anew(id, than) {
            return;
        }
        let (asker, id) = (self.asker.clone(), id.clone());
        let said = tokio::spawn(async move { asker.verb(&id, "show").await.is_ok() });
        if waits {
            let _ = tokio::time::timeout(HEARS, said).await;
        }
    }

    fn seen(&self, id: &AgentId) -> Option<Seen> {
        self.asker.replays_seen().borrow().get(id).cloned()
    }

    fn stands(&self, id: &AgentId) -> Named {
        self.seen(id).map_or(Named::None, |seen| seen.replay)
    }

    /// The page for `by`, who was just `told` why a press was not taken.
    async fn view(
        &self,
        store: &Store,
        by: &Asker,
        told: Option<&str>,
        id: &AgentId,
        ask: &Ask,
    ) -> anyhow::Result<(Agent, View)> {
        let person = by.person_id.as_str();
        let row = store.agent(id).await?;
        let row = row.ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let granted = store.verbs_on(person, id).await?;
        let (seen, report) = (self.seen(id), self.seams.replays.last(id));
        let again = self.seams.replays.again(id);
        let stands = seen.as_ref().map_or(&Named::None, |seen| &seen.replay);
        let step = report.as_ref().map(|report| report.step.borrow().clone());
        let begins = step.is_some_and(|step| !matches!(step, Step::Came(..)));
        let loads = self.seams.replays.loads(id);
        let mut view = if let Some(again) = again.as_ref().filter(|_| loads) {
            View::of_load(again)
        } else if begins || *stands != Named::None {
            // A report of an earlier replay says nothing of the one that
            // stands, which another hand may have begun.
            let ours = report.as_ref().filter(|report| {
                begins || seen.as_ref().is_some_and(|seen| report.is_the_one(seen))
            });
            let mut view = View::of_replay(ours, stands, begins);
            view.of_talk(id, ours, stands, person);
            // Another talk took the place of the one it was written for.
            let last = report.as_ref().filter(|_| ours.is_none());
            if let Some(words) = last.and_then(|last| last.unsent(person)) {
                let step = last.map(|last| last.step.borrow().clone());
                view.said.push(match step {
                    Some(Step::Came(_, Came::Refused(why))) => plain(&why),
                    Some(Step::Came(_, Came::NotKnown)) => "It was not known in time whether the talk that you asked for began, so your message was not sent.".to_owned(),
                    _ => "Your message was written for the talk before this one, and it was not sent.".to_owned(),
                });
                view.unsent = Some(words.0.clone());
            } else if ours.is_none() && matches!(stands, Named::Stands(stands) if stands.talks()) {
                view.said.push("This server holds no message for this talk, since it did not begin it or was started again. Write it on Talk.".to_owned());
            }
            view.offer_load(may_load(&granted, &row, true));
            if !row.admin.connected {
                view.said.push("The agent's appliance is not connected, so this page hears nothing of the replay until it is.".to_owned());
            }
            if let Some(Again::Failed(_, why)) = again.as_ref().map(|again| again.step().0) {
                view.said.push(plain(&why));
            }
            view
        } else {
            let mut view = self
                .question(store, &granted, &row, (by, told), ask, report.as_ref())
                .await?;
            // **The load after a replay is told until the agent stands
            // otherwise**, a failure to everyone and a success on its own page.
            if let Some(again) = &again {
                let own = again.of == (ask.run.clone(), ask.turn.clone());
                let ((step, at), stood) = (again.step(), self.asker.stood(id));
                let since = |heard: Option<Instant>| heard.is_some_and(|heard| heard > at);
                let failed = matches!(step, Again::Failed(..)) && !since(stood.ran);
                if failed || (step == Again::Loaded && !since(stood.unloaded) && own) {
                    view.steps = View::of_load(again).steps;
                }
                if failed && own {
                    view.beside = None;
                    view.act = "again";
                    view.go = Go::Submit(AGAIN);
                    view.offer_load(may_load(&granted, &row, false));
                }
            }
            if seen.is_none() {
                view.said.push(
                    "This server has not heard yet whether a replay stands on this agent."
                        .to_owned(),
                );
            }
            view
        };
        view.shown = token(stands);
        let of = match (stands, &report) {
            (Named::Stands(stands), _) => Some((stands.source.run.clone(), stands.source.through)),
            (_, Some(report)) if begins || loads => {
                Some((report.run.clone(), number(&report.turn)))
            }
            _ => ask
                .run
                .clone()
                .map(|run| (run, number(ask.turn.as_deref().unwrap_or("")))),
        };
        if let Some((run, through)) = of {
            view.heading = heading(store, id, &run, through).await?;
            let on = match stands {
                Named::Stands(stands) => stands.plays_on(),
                _ if begins || loads => report.as_ref().is_some_and(|report| report.on.is_some()),
                _ => ask.on.is_some(),
            };
            if on {
                view.heading.push_str(", and on from there");
            }
        }
        if begins && let Some(report) = &report {
            let who = match store.author(Some(&report.person_id)).await? {
                Author::Person { name, .. } => plain(&name),
                _ => "A person".to_owned(),
            };
            let at = report.at.format("%H:%M UTC");
            view.said.push(format!("{who} asked for it at {at}."));
        }
        // What the last one came to is said past its unload, on its own page.
        let ended = seen.as_ref().and_then(|seen| seen.ended.as_ref());
        let of_page = |stood: &Stands| {
            let turn = ask.turn.as_deref().map_or(0, number);
            ask.run.is_none()
                || (ask.run.as_ref(), turn) == (Some(&stood.source.run), stood.source.through)
        };
        if view.ended.is_none()
            && !begins
            && let Some(ended) = ended.filter(|ended| of_page(ended))
        {
            view.ended = Some(match &ended.outcome {
                _ if ended.talks() => "The last talk that was played on from here has ended. The agent remembers nothing of it.".to_owned(),
                Some(outcome) if ended.plays_on() => format!("The last talk from here was not opened. {}", said_of(outcome).1),
                Some(outcome) => format!("The last replay: {}", said_of(outcome).1),
                None => "The last replay was unloaded before this server heard how it came out. Open it among the agent's conversations to read what its trace holds.".to_owned(),
            });
        }
        Ok((row, view))
    }

    /// **The question before a replay**, or why none can be asked for.
    async fn question(
        &self,
        store: &Store,
        granted: &BTreeSet<String>,
        row: &Agent,
        (by, told): (&Asker, Option<&str>),
        ask: &Ask,
        report: Option<&Report>,
    ) -> anyhow::Result<View> {
        let (id, person) = (&row.agent_id, by.person_id.as_str());
        let mut view = View::empty();
        let runs = runs(row);
        if row.load_state.as_deref() == Some("unloaded") {
            view.said.push("The agent is unloaded now.".to_owned());
            if may_load(granted, row, false).is_none() {
                view.beside = Some(AGAIN);
            }
        }
        let (Some(run), Some(turn)) = (&ask.run, &ask.turn) else {
            if self.seen(id).is_some() {
                view.said.push("No replay stands on this agent.".to_owned());
            }
            view.go = Go::Link {
                words: "Pick a turn",
                href: format!("/workbench/analysis/{id}"),
            };
            return Ok(view);
        };
        let words = match (ask.on.is_some(), runs) {
            (false, false) => REPLAY,
            (false, true) => UNLOAD_AND_REPLAY,
            (true, false) => PLAY_ON,
            (true, true) => UNLOAD_AND_PLAY_ON,
        };
        view.unloads = runs;
        view.loaded = self
            .asker
            .run_loaded(id)
            .filter(|_| runs)
            .unwrap_or_default();
        // A start that stopped is told with its steps, and may be asked anew.
        let of_ask =
            |r: &&Report| r.run == *run && r.turn == *turn && r.on.is_some() == ask.on.is_some();
        if let Some(report) = report.filter(of_ask)
            && let Step::Came(_, Came::Refused(_) | Came::NotKnown) = &*report.step.borrow()
        {
            view.steps = steps(Some(report), &Named::None);
        }
        let refused_for = |report: Option<&Report>, of: &str| {
            report.is_some_and(|report| {
                matches!(&*report.step.borrow(), Step::Came(_, Came::Refused(why)) if why == of)
            })
        };
        // **An agent refused for its further model is offered none** (#686),
        // for any turn, until it ran again, since it may then have none. What
        // it says at rest is no load.
        let ran = self.asker.stood(id).ran;
        let since = |report: &&Report| ran.is_none_or(|ran| Some(&ran) < report.came.get());
        let further = refused_for(report.filter(since), FURTHER_MODEL).then_some(FURTHER_MODEL);
        let conversation = conversations::called(store, id, std::slice::from_ref(run)).await?;
        let mut held = match conversation.first() {
            _ if !granted.contains("replay") => Some(NOT_YOURS.to_owned()),
            _ if runs && !granted.contains("unload") => Some(NO_UNLOAD.to_owned()),
            _ if ask.on.is_some() && !granted.contains("turn") => Some(NO_TURN.to_owned()),
            None => Some(NOT_KEPT.to_owned()),
            Some(conversation) => {
                let on = ask
                    .on
                    .as_ref()
                    .and_then(|_| analysis_play_on::not_offered(&self.asker, id));
                match not_offered(&self.asker, id).or(on).or(further) {
                    Some(why) => Some(why.to_owned()),
                    None => {
                        let of = (id, conversation, turn.as_str());
                        self.not_ready(store, &mut view, runs, ask, of).await?
                    }
                }
            }
        };
        // **A talk whose save point is gone is not offered**, and where that is
        // not known the page says so. This is asked once for each time that the
        // question is drawn, since a page that shows it is not read again.
        if let (Some(_), None, Some(conversation)) = (&ask.on, &held, conversation.first()) {
            let kept = match told.and_then(analysis_play_on::gone) {
                Some(why) => Kept::Gone(why),
                None => {
                    let within = analysis_play_on::PAGE_WAITS;
                    analysis_play_on::kept(store, &self.asker, by, id, conversation, within).await
                }
            };
            // The agent itself may have refused the last press for it.
            let refused = refused_for(report.filter(of_ask), analysis_play_on::REFUSED_FOR_IT);
            match kept {
                Kept::Stands => {}
                Kept::NotKnown if refused => held = Some(analysis_play_on::GONE.to_owned()),
                Kept::Gone(why) => held = Some(why.to_owned()),
                Kept::NotKnown => view.said.push(analysis_play_on::not_known(runs)),
            }
        }
        if ask.on.is_some() {
            // What was typed stands in the box though the press was refused,
            // and so does what was not sent.
            let last = report.filter(of_ask).and_then(|r| r.unsent(person));
            if let Some(words) = ask.words.as_ref().or(last) {
                view.words = Some(words.0.clone());
            }
            if ask.words.is_none() && last.is_some() {
                view.said
                    .push("The box holds what you wrote last, which was not sent.".to_owned());
            }
            if held.is_none() {
                view.said.extend(of_play_on(runs));
                let this = [id.to_string()];
                let talks = store.talks_of_programs(&this, Some(run), 1).await?;
                view.said
                    .extend(talks.first().map(|_| OF_A_PROGRAM.to_owned()));
            }
        } else if held.is_none() {
            if runs {
                view.said.push("A replay needs the agent's model, so the agent is unloaded first. A conversation in progress ends.".to_owned());
            }
            view.said.push("The model then takes every turn up to here again, and each word is held against the first time's. It may take as long as the answers took the first time. The agent remembers nothing of it.".to_owned());
        }
        view.go = match held {
            None => Go::Submit(words),
            Some(why) => Go::Held {
                words,
                why: plain(&why),
            },
        };
        Ok(view)
    }

    /// Why the turn cannot be replayed. One of the conversation that runs is
    /// waited for: its unload ends its trace.
    async fn not_ready(
        &self,
        store: &Store,
        view: &mut View,
        runs: bool,
        ask: &Ask,
        (id, conversation, turn): (&AgentId, &Conversation, &str),
    ) -> anyhow::Result<Option<String>> {
        let ready = match ask.on {
            None => analysis_plan::ready(store, &self.seams, id, conversation, turn, NOBODYS).await,
            Some(_) => {
                let was = analysis_play_on::message(&self.seams, id, conversation, turn).await;
                view.words = was.ok().map(|was| was.0);
                let ready = analysis_play_on::ready(store, &self.seams, id, conversation, turn);
                ready.await.map(drop)
            }
        };
        let Err(not) = ready else {
            return Ok(None);
        };
        if not.open && runs {
            let newest = store.runs_newest(id, None, 1).await?;
            let newest = newest.first().and_then(|(_, run)| run.run_id.as_deref());
            if newest == Some(&conversation.run) {
                let what = match ask.on {
                    None => "Whether this turn can be replayed",
                    Some(_) => "Whether the talk can go on from here",
                };
                view.said.push(format!("This conversation is the one in progress. {what} is known for certain only once it has ended."));
                return Ok(None);
            }
        }
        Ok(Some(not.why))
    }
}

/// Where the gate's answer was lost: the message may have been read.
const NOT_KNOWN: &str = "The answer of the agent's gate was lost, so it is not known whether the agent got your message. Talk shows its turn if it did.";

const NOT_KEPT: &str = "The trace of this conversation is not kept any more.";

const NO_LOAD: &str =
    "Your roles on this agent do not carry its load. A person whose roles do can load it here.";

/// How old the agent's last word may be when the page is opened, and while a
/// page follows a replay.
const HEARD: Duration = Duration::from_secs(10);
const HEARD_AGAIN: Duration = Duration::from_secs(60);
/// How long the page waits for that word.
const HEARS: Duration = Duration::from_secs(2);

fn runs(row: &Agent) -> bool {
    row.load_state.as_deref().is_some_and(|s| s != "unloaded")
}

/// What a page says that it showed: the session of the replay that stands.
fn token(stands: &Named) -> String {
    match stands {
        Named::None => String::new(),
        Named::Stands(stands) => stands.session.clone(),
        Named::Unread => "not read".to_owned(),
    }
}

/// Why the person cannot load the agent again, by their roles and by what the
/// appliance takes. Each ask checks both again.
fn may_load(granted: &BTreeSet<String>, row: &Agent, unloads: bool) -> Option<&'static str> {
    let ceiling = live_ceiling(row);
    let needs = [Some("load"), unloads.then_some("unload")];
    let has = |of: &dyn Fn(&str) -> bool| needs.into_iter().flatten().all(of);
    if !has(&|verb| granted.contains(verb)) {
        Some(NO_LOAD)
    } else if !row.admin.connected {
        Some("The agent's appliance is not connected.")
    } else if !has(&|verb| ceiling.iter().any(|c| c == verb)) {
        Some("The agent's appliance does not allow its load from here.")
    } else {
        None
    }
}

fn number(turn: &str) -> u64 {
    let number = turn.strip_prefix("t-").and_then(|n| n.parse().ok());
    number.unwrap_or(0)
}

/// "The conversation of 28 December, 16:39 UTC, up to its turn 12".
async fn heading(store: &Store, id: &AgentId, run: &str, through: u64) -> anyhow::Result<String> {
    let found = conversations::called(store, id, &[run.to_owned()]).await?;
    let began: Option<DateTime<Utc>> = found.first().and_then(|c| c.began);
    let of = match began {
        Some(at) => format!("The conversation of {}", at.format("%-d %B, %H:%M UTC")),
        None => "A conversation".to_owned(),
    };
    Ok(match through {
        0 => of,
        n => format!("{of}, up to its turn {n}"),
    })
}

/// The page of a replay of `run` up to `turn`.
pub(super) fn to(id: &AgentId, run: &str, turn: &str) -> String {
    let ask = Ask {
        run: Some(run.to_owned()),
        turn: Some(turn.to_owned()),
        ..Ask::default()
    };
    address(id, "", &ask, None)
}

/// **The page on which the message of `turn` is taken anew**, or none for a
/// conversation's first.
pub(super) fn to_play_on(id: &AgentId, run: &str, turn: &str) -> Option<String> {
    let ask = Ask {
        run: Some(run.to_owned()),
        turn: Some(analysis_play_on::before(turn)?),
        on: Some("yes".to_owned()),
        ..Ask::default()
    };
    Some(address(id, "", &ask, None))
}

/// **Whether a replay holds the agent from talk**, by the agent's own last word:
/// any but one that plays on, was fed whole and has its first message.
pub(crate) fn holds_talk(asker: &Listener, id: &AgentId) -> bool {
    // A copy, since the wait has a lock that comes before the word's.
    let said = asker.replays_seen().borrow().get(id).cloned();
    said.is_some_and(|said| match &said.replay {
        Named::None => false,
        Named::Stands(stands) => !stands.talks() || asker.waits_first(id),
        Named::Unread => true,
    })
}

/// The talk that the agent plays on now, where it takes messages.
/// Its run is the one that the agent named.
pub(super) fn talk_from(asker: &Listener, id: &AgentId) -> Option<(Stands, Option<String>)> {
    let seen = asker.replays_seen();
    let seen = seen.borrow();
    let said = seen.get(id)?;
    match &said.replay {
        Named::Stands(stands) if stands.talks() => Some((stands.clone(), said.run.clone())),
        _ => None,
    }
}

/// Where a program wrote in the conversation, which has a world of its own.
const OF_A_PROGRAM: &str = "A program sent messages in this conversation. What it works on, such as a game, does not go back with the talk.";

/// What a person is told before a talk plays on.
fn of_play_on(runs: bool) -> Vec<String> {
    let unload =
        "The agent must not be in use, so it is unloaded first. A conversation in progress ends.";
    let first = runs.then(|| unload.to_owned());
    let rest = [
        "The model takes every turn before this one again, and each word is held against the first time's. Only where every word comes out again does the agent get the message below, and the talk goes on from there. It may take as long as the answers took the first time.".to_owned(),
        format!("The new talk is a run of its own, and the conversation it leaves stays as it is. {TOOLS_SAID} Files and the world are as they are now, not as they were then. Once the agent is loaded again, it remembers nothing of the new talk."),
    ];
    first.into_iter().chain(rest).collect()
}

fn address(id: &AgentId, under: &str, ask: &Ask, seen: Option<&str>) -> String {
    let pair = |name: &'static str, value: Option<&str>| value.map(|v| (name, v.to_owned()));
    let query = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pair("run", ask.run.as_deref()))
        .extend_pairs(pair("turn", ask.turn.as_deref()))
        .extend_pairs(pair("on", ask.on.as_deref()))
        .extend_pairs(pair("seen", seen))
        .finish();
    let of = format!("/workbench/analysis/{id}/replay{under}");
    match query.is_empty() {
        true => of,
        false => format!("{of}?{query}"),
    }
}

impl Now {
    fn of(id: &AgentId, ask: &Ask, view: View) -> (Now, Go) {
        let seen = view.digest();
        let now = Now {
            agent_id: id.as_str().to_owned(),
            run: ask.run.clone().unwrap_or_default(),
            turn: ask.turn.clone().unwrap_or_default(),
            on: ask.on.is_some(),
            again: address(id, "/now", ask, Some(&seen)),
            view: Drawn {
                heading: view.heading,
                said: view.said,
                steps: view.steps,
                ended: view.ended,
                beside: view.beside,
                words: view.words,
                unsent: view.unsent,
                act: view.act,
                unloads: view.unloads,
                loaded: view.loaded,
                shown: view.shown,
                polls: view.polls,
            },
        };
        (now, view.go)
    }
}

impl Report {
    /// Whether the replay under `session` is this one's, a name drawn anew
    /// among them.
    pub(super) fn names(&self, session: &str) -> bool {
        let of = match &*self.step.borrow() {
            Step::Came(_, Came::Stands { session, .. }) => session.clone(),
            _ => self.session.clone(),
        };
        of == session
    }
}

impl View {
    fn empty() -> View {
        View {
            heading: "Replay".to_owned(),
            said: Vec::new(),
            steps: Vec::new(),
            ended: None,
            beside: None,
            words: None,
            unsent: None,
            act: "replay",
            unloads: false,
            loaded: String::new(),
            shown: String::new(),
            polls: false,
            go: Go::Submit(REPLAY),
        }
    }

    /// The steps of a replay that begins or stands.
    fn of_replay(report: Option<&Report>, stands: &Named, begins: bool) -> View {
        let mut view = View::empty();
        view.steps = steps(report, stands);
        let outcome = match stands {
            Named::Stands(stands) => stands.outcome.as_ref(),
            _ => None,
        };
        view.ended = outcome.map(|outcome| said_of(outcome).1);
        view.act = "again";
        view.polls = outcome.is_none();
        view.go = match (outcome, begins) {
            (Some(_), _) => Go::Submit(AGAIN),
            (None, true) => Go::Held {
                words: AGAIN,
                why: "The replay begins by itself. You can leave this page.".to_owned(),
            },
            (None, false) => {
                view.beside = Some("Stop the replay and load the agent again");
                Go::Held {
                    words: AGAIN,
                    why: "The replay runs by itself. You can leave this page.".to_owned(),
                }
            }
        };
        view
    }

    /// **What is a play-on's own**, over the steps of its replay: the message
    /// goes after the turns, and the talk is the page's end. Where the turns did
    /// not come out again there is no talk, and that is said in its place.
    fn of_talk(&mut self, id: &AgentId, report: Option<&Report>, stands: &Named, person: &str) {
        let standing = match stands {
            Named::Stands(stands) if stands.plays_on() => Some(stands),
            _ => None,
        };
        let on = report.and_then(|report| report.on.as_ref());
        if standing.is_none() && on.is_none() {
            return;
        }
        let sent = on.map(|on| on.sent.borrow().clone());
        let talks = standing.is_some_and(|stands| stands.talks());
        if on.is_some() {
            let (state, said) = match &sent {
                Some(Sent::Going) => (PartState::Now, String::new()),
                Some(Sent::Given | Sent::Sent) => (PartState::Done, String::new()),
                Some(Sent::Failed(why)) => (PartState::Failed, plain(why)),
                Some(Sent::NotKnown) => (PartState::Failed, NOT_KNOWN.to_owned()),
                _ => (PartState::Waits, String::new()),
            };
            let name = "Your message is sent";
            self.steps.push(Line { name, state, said });
        }
        let unsent = report.and_then(|report| report.unsent(person));
        self.unsent = unsent.map(|words| words.0.clone());
        let outcome = standing.and_then(|stands| stands.outcome.as_ref());
        if talks {
            let goes = matches!(sent, Some(Sent::Waits | Sent::Going));
            self.ended =
                Some("Every word came out again, and the agent talks on from there.".to_owned());
            // One that the agent refuses is told here too.
            self.polls = goes || sent == Some(Sent::Given);
            self.beside = Some("End this talk and load the agent again");
            self.go = match goes {
                true => Go::Held {
                    words: TALK,
                    why: "Your message is on its way.".to_owned(),
                },
                false => Go::Link {
                    words: TALK,
                    href: format!("/workbench/talk/{id}"),
                },
            };
        } else if let Some(outcome) = outcome {
            // The words come back a moment after the outcome.
            self.polls = sent == Some(Sent::Waits);
            self.ended = Some(format!(
                "The talk was not opened, and your message was not sent. {}",
                said_of(outcome).1
            ));
        }
    }

    /// The load is offered only to who may ask it.
    fn offer_load(&mut self, not: Option<&'static str>) {
        let Some(why) = not else { return };
        self.beside = None;
        if let Go::Submit(words) = self.go {
            self.go = Go::Held {
                words,
                why: why.to_owned(),
            };
        }
    }

    /// The steps of the load after a replay.
    fn of_load(again: &Reload) -> View {
        let mut view = View::empty();
        view.act = "again";
        let (at, failed) = match again.step().0 {
            Again::Failed(stage, why) => (Some(stage), Some(plain(&why))),
            Again::Unloading => (Some(Stage::Unload), None),
            Again::Loading => (Some(Stage::Load), None),
            Again::Loaded => (None, None),
        };
        let line = |name, stage: Stage, waits: &str| {
            let (state, said) = match (at.map(|at| stage.cmp(&at)), &failed) {
                (None | Some(std::cmp::Ordering::Less), _) => (PartState::Done, String::new()),
                (Some(std::cmp::Ordering::Equal), Some(why)) => (PartState::Failed, why.clone()),
                (Some(std::cmp::Ordering::Equal), None) => (PartState::Now, waits.to_owned()),
                (Some(std::cmp::Ordering::Greater), _) => (PartState::Waits, String::new()),
            };
            Line { name, state, said }
        };
        if again.unloads {
            let name = "The replay is unloaded";
            view.steps.push(line(name, Stage::Unload, ""));
        }
        view.steps
            .push(line("The agent is loaded", Stage::Load, LOADS));
        view.polls = true;
        view.go = Go::Held {
            words: AGAIN,
            why: "The load runs by itself. You can leave this page.".to_owned(),
        };
        view
    }

    fn digest(&self) -> String {
        let go = match &self.go {
            Go::Submit(words) => (*words).to_owned(),
            Go::Link { words, href } => format!("{words} {href}"),
            Go::Held { words, why } => format!("{words} {why}"),
        };
        let all = format!(
            "{}{:?}{:?}{:?}{:?}{}{go}",
            self.heading, self.said, self.steps, self.ended, self.beside, self.loaded
        );
        crate::link::admin_service::sha256_hex(all.as_bytes())[..16].to_owned()
    }
}

const LOADS: &str = "The model moves into the graphics cards. This can take some minutes.";

/// **The replay's steps**: the start's as this server saw them, and the turns
/// as the agent tells them. Without a report, as after this server's own
/// restart, the turns stand alone.
fn steps(report: Option<&Report>, stands: &Named) -> Vec<Line> {
    let mut lines = Vec::new();
    let step = report.map(|report| report.step.borrow().clone());
    if let (Some(report), Some(step)) = (report, &step) {
        let (at, came) = (step.stage(), matches!(step, Step::Came(..)));
        let mut line = |name, stage: Stage, waits: &str| {
            let (state, said) = match (stage.cmp(&at), step) {
                (std::cmp::Ordering::Less, _) => (PartState::Done, String::new()),
                (std::cmp::Ordering::Greater, _) => (PartState::Waits, String::new()),
                (_, Step::Came(_, Came::Stands { .. })) => (PartState::Done, String::new()),
                (_, Step::Came(_, Came::Refused(why))) => (PartState::Failed, plain(why)),
                (_, Step::Came(_, Came::NotKnown)) => (PartState::Failed, "Whether the replay began is not known. Look at the agent's page, and ask again once the agent is unloaded.".to_owned()),
                (_, Step::Lost) => (PartState::Now, "The answer was lost. The agent is asked how it stands.".to_owned()),
                _ => (PartState::Now, waits.to_owned()),
            };
            lines.push(Line { name, state, said });
        };
        if report.unloads {
            line(
                "The agent is unloaded",
                Stage::Unload,
                "It takes its last save point first.",
            );
        }
        line("The conversation is made ready", Stage::Make, "");
        line("The model loads", Stage::Load, LOADS);
        if !came {
            lines.push(Line {
                name: PLAY,
                state: PartState::Waits,
                said: String::new(),
            });
            return lines;
        }
    }
    let (state, said) = match stands {
        Named::None => (PartState::Waits, String::new()),
        Named::Unread => (
            PartState::Now,
            "The agent says that a replay stands, in words that this page does not know."
                .to_owned(),
        ),
        Named::Stands(stands) => match &stands.outcome {
            None => (PartState::Now, count(stands)),
            Some(outcome) => (said_of(outcome).0, count(stands)),
        },
    };
    lines.push(Line {
        name: PLAY,
        state,
        said,
    });
    lines
}

const PLAY: &str = "The turns play again";

fn count(stands: &Stands) -> String {
    match stands.turns {
        1 => format!("{} of 1 turn", stands.done),
        turns => format!("{} of {turns} turns", stands.done),
    }
}

/// **How a replay ended, in a sentence** (the operator contract's section
/// 8.21). One that could not be judged is never said to differ.
fn said_of(outcome: &Outcome) -> (PartState, String) {
    let member = |of: &Option<Value>, key: &str| of.as_ref().and_then(|v| v.get(key)).cloned();
    match outcome.kind.as_str() {
        "certified" => (PartState::Done, "Every word came out again.".to_owned()),
        "diverged" => {
            let of = &outcome.divergence;
            if let Some(layer) = member(of, "layer")
                .filter(|_| member(of, "kind").as_ref().and_then(Value::as_str) == Some("readout"))
            {
                return (
                    PartState::Done,
                    format!(
                        "Every word came out again, but the model's inner values were not the same, first in its layer {layer}."
                    ),
                );
            }
            let word = |text: &str, token: &str| match member(of, text) {
                Some(Value::String(text)) => format!("\"{}\"", plain(&text)),
                _ => match member(of, token) {
                    Some(token) => format!("a piece with no text of its own (token {token})"),
                    None => "nothing more".to_owned(),
                },
            };
            let now = word("recomputed_text", "recomputed");
            let then = word("recorded_text", "recorded");
            (
                PartState::Done,
                format!(
                    "The model chose otherwise. At the first such place it wrote {now}, and the first time {then}. The conversation keeps the first time's words."
                ),
            )
        }
        "abandoned" => {
            let why = match member(&outcome.reason, "detail") {
                Some(Value::String(detail)) => format!("The agent says: {}", plain(&detail)),
                _ => match member(&outcome.reason, "kind") {
                    Some(Value::String(kind)) => {
                        format!("The agent's word for it is {}.", plain(&kind))
                    }
                    _ => "The agent does not say why.".to_owned(),
                },
            };
            (
                PartState::Failed,
                format!("It could not be judged. That does not mean that the two differ. {why}"),
            )
        }
        "stopped" => (
            PartState::Failed,
            "It was stopped before its end.".to_owned(),
        ),
        other => (
            PartState::Failed,
            format!(
                "It ended in a way that this page does not know: {}.",
                plain(other)
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// **The page of a talk that was not opened is read on until the words are
    /// back**: the outcome is heard a moment before the message is given up.
    ///
    /// Perturbation: read it no more once the outcome is known.
    #[test]
    fn a_talk_that_was_not_opened_is_read_until_its_words_are_back() {
        let source = json!({"session": "s", "run": "r", "through": 1});
        let stands = Stands {
            session: "s".to_owned(),
            source: serde_json::from_value(source).unwrap(),
            turns: 1,
            done: 1,
            outcome: Some(serde_json::from_value(json!({"kind": "stopped"})).unwrap()),
            heard: Box::new(crate::replay_ask::Heard {
                run: Some("r-play-on".to_owned()),
                ..Default::default()
            }),
        };
        let stands = Named::Stands(stands);
        for (sent, polls, unsent) in [
            (Sent::Waits, true, None),
            (Sent::NotOpened, false, Some("w")),
        ] {
            let came = Came::Stands {
                session: "s".to_owned(),
                run: Some("r-play-on".to_owned()),
                turns: 1,
            };
            let report = Report {
                agent: "ag-0000000000000001".parse().unwrap(),
                person_id: "pe-0123456789abcdef".to_owned(),
                at: chrono::Utc::now(),
                run: "r".to_owned(),
                turn: "t-1".to_owned(),
                session: "s".to_owned(),
                unloads: false,
                step: tokio::sync::watch::channel(Step::Came(Stage::Load, came)).1,
                came: Default::default(),
                on: Some(crate::replay_ask::PlaysOn {
                    words: Words("w".to_owned()),
                    sent: tokio::sync::watch::channel(sent).1,
                }),
            };
            let mut view = View::of_replay(Some(&report), &stands, false);
            view.of_talk(&report.agent, Some(&report), &stands, &report.person_id);
            assert_eq!((view.polls, view.unsent.as_deref()), (polls, unsent));
        }
    }

    /// **Each outcome of the contract has its sentence**, and one that could
    /// not be judged is told as no difference.
    ///
    /// Perturbation: read `abandoned` as `diverged`.
    #[test]
    fn every_outcome_has_its_sentence() {
        let said = |outcome: Value| said_of(&serde_json::from_value(outcome).unwrap());
        let parted = |divergence: Value| json!({"kind": "diverged", "divergence": divergence});
        let refused = json!({"kind": "identity_refused", "detail": "other weights"});
        let cases = [
            (json!({"kind": "certified"}), "Every word came out again."),
            (json!({"kind": "stopped"}), "stopped before its end"),
            (
                parted(
                    json!({"kind": "token_path", "recorded": 7, "recomputed": 8, "recomputed_text": "x"}),
                ),
                "it wrote \"x\", and the first time a piece with no text of its own (token 7)",
            ),
            (
                parted(json!({"kind": "readout", "position": 3, "layer": 12})),
                "first in its layer 12",
            ),
            (
                json!({"kind": "abandoned", "reason": refused}),
                "could not be judged. That does not mean that the two differ. The agent says: other weights",
            ),
            (
                json!({"kind": "abandoned", "reason": {"kind": "replay_ask_unanswered"}}),
                "The agent's word for it is replay_ask_unanswered.",
            ),
            (json!({"kind": "later"}), "does not know: later."),
        ];
        for (outcome, words) in cases {
            let (_, told) = said(outcome.clone());
            assert!(told.contains(words), "{outcome}: {told}");
        }
    }
}
