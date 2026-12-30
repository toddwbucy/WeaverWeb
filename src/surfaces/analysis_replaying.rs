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
use super::analysis_replay::{
    Begin, NO_UNLOAD, NOT_YOURS, begin, carried, hear, load_again, not_offered,
};
use super::reading::{fault, live_ceiling, readable, readable_in_background};
use super::setup::workbench::{Go, PartState};
use super::talk::drawn_html;
use super::unshown::plain;
use crate::conversations::{self, Conversation};
use crate::link::listener::{Admission, Asker, Listener, VerbError};
use crate::link::register::Agent;
use crate::replay_ask::{Again, Came, Named, Outcome, Reload, Report, Seen, Stage, Stands, Step};
use crate::replay_stream::NOBODYS;
use crate::store::identity::Author;
use crate::store::{AgentId, Store};

const REPLAY: &str = "Replay to here";
const UNLOAD_AND_REPLAY: &str = "Unload the agent and replay";
const AGAIN: &str = "Load the agent again";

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
}

#[derive(Deserialize)]
struct Press {
    act: String,
    run: Option<String>,
    turn: Option<String>,
    /// The page said that the agent is unloaded first.
    unloads: Option<String>,
    /// The replay that the page showed as standing, by its session.
    shown: Option<String>,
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
    /// What the main button does, `replay` or `again`.
    act: &'static str,
    unloads: bool,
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
    now: Now,
    go: Go,
    swapped: bool,
}

struct Now {
    agent_id: String,
    run: String,
    turn: String,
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
    act: &'static str,
    unloads: bool,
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
        let read = async {
            let admin = store.is_admin(&session.person_id).await?;
            let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
            let (row, view) = self.view(&store, &session.person_id, &id, &ask).await?;
            Ok::<_, anyhow::Error>((admin, chrome, row, view))
        };
        let (admin, chrome, row, mut view) = match read.await {
            Ok(read) => read,
            Err(e) => return fault(e),
        };
        let mut status = StatusCode::OK;
        if let Some((of, why)) = refused {
            status = of;
            view.said.insert(0, plain(&why));
        }
        let (now, go) = Now::of(&id, &ask, view);
        let page = ReplayPage {
            here: if admin { "workbench" } else { "agents" },
            who: session.name,
            admin,
            chrome,
            agent: row.name,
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
        let view = match self.view(&store, &session.person_id, &id, &ask).await {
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
        };
        let to = address(&id, "", &ask, None);
        let by = Asker {
            session_id: session.session_id,
            person_id: session.person_id,
            hooks: None,
        };
        let Some(admission) = self.asker.admit_ask(&by.person_id) else {
            let shed = VerbError::Shed.to_string();
            return (StatusCode::SERVICE_UNAVAILABLE, shed).into_response();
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
                    Err(e) => return fault(e),
                };
                match conversation {
                    None => Err(NOT_KEPT.to_owned()),
                    Some(conversation) => {
                        let begins = Begin {
                            store: store.clone(),
                            seams: self.seams.clone(),
                            asker: self.asker.clone(),
                            by,
                            agent: id.clone(),
                            conversation,
                            turn: turn.clone(),
                            unloads: press.unloads.is_some(),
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
        let mut stands = self.stands(id);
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
            stands = self.stands(id);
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
        let unloads = stands != Named::None;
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

    async fn view(
        &self,
        store: &Store,
        person: &str,
        id: &AgentId,
        ask: &Ask,
    ) -> anyhow::Result<(Agent, View)> {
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
                begins || matches!(stands, Named::Stands(s) if report.names(&s.session))
            });
            let mut view = View::of_replay(ours, stands, begins);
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
                .question(store, &granted, &row, id, ask, report.as_ref())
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
                Some(outcome) => format!("The last replay: {}", said_of(outcome).1),
                None => "The last replay was unloaded before this server heard how it came out. Its conversation on the Analysis tab says what its trace holds.".to_owned(),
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
        id: &AgentId,
        ask: &Ask,
        report: Option<&Report>,
    ) -> anyhow::Result<View> {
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
        let words = if runs { UNLOAD_AND_REPLAY } else { REPLAY };
        view.unloads = runs;
        // A start that stopped is told with its steps, and may be asked anew.
        if let Some(report) = report.filter(|r| r.run == *run && r.turn == *turn)
            && let Step::Came(_, Came::Refused(_) | Came::NotKnown) = &*report.step.borrow()
        {
            view.steps = steps(Some(report), &Named::None);
        }
        let conversation = conversations::called(store, id, std::slice::from_ref(run)).await?;
        let held = match conversation.first() {
            _ if !granted.contains("replay") => Some(NOT_YOURS.to_owned()),
            _ if runs && !granted.contains("unload") => Some(NO_UNLOAD.to_owned()),
            None => Some(NOT_KEPT.to_owned()),
            Some(conversation) => match not_offered(&self.asker, id) {
                Some(why) => Some(why.to_owned()),
                None => {
                    let of = (id, conversation, turn.as_str());
                    self.not_ready(store, &mut view, runs, of).await?
                }
            },
        };
        if held.is_none() {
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
        (id, conversation, turn): (&AgentId, &Conversation, &str),
    ) -> anyhow::Result<Option<String>> {
        let ready = analysis_plan::ready(store, &self.seams, id, conversation, turn, NOBODYS);
        let Err(not) = ready.await else {
            return Ok(None);
        };
        if not.open && runs {
            let newest = store.runs_newest(id, None, 1).await?;
            let newest = newest.first().and_then(|(_, run)| run.run_id.as_deref());
            if newest == Some(&conversation.run) {
                view.said.push("This conversation is the one in progress. Whether this turn can be replayed is known for certain only once it has ended.".to_owned());
                return Ok(None);
            }
        }
        Ok(Some(not.why))
    }
}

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
        seen: None,
    };
    address(id, "", &ask, None)
}

/// Whether a replay stands on the agent, by its own last word.
pub(super) fn stands(asker: &Listener, id: &AgentId) -> bool {
    let seen = asker.replays_seen();
    let seen = seen.borrow();
    seen.get(id).is_some_and(|seen| seen.replay != Named::None)
}

fn address(id: &AgentId, under: &str, ask: &Ask, seen: Option<&str>) -> String {
    let pair = |name: &'static str, value: Option<&str>| value.map(|v| (name, v.to_owned()));
    let query = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(pair("run", ask.run.as_deref()))
        .extend_pairs(pair("turn", ask.turn.as_deref()))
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
            again: address(id, "/now", ask, Some(&seen)),
            view: Drawn {
                heading: view.heading,
                said: view.said,
                steps: view.steps,
                ended: view.ended,
                beside: view.beside,
                act: view.act,
                unloads: view.unloads,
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
            act: "replay",
            unloads: false,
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
            "{}{:?}{:?}{:?}{:?}{go}",
            self.heading, self.said, self.steps, self.ended, self.beside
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
