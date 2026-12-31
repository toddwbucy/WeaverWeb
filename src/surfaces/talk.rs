//! conforms: web-talk-stops-the-turn-in-flight-and-keeps-what-arrived
//! conforms: web-talk-opens-on-the-past-for-every-grant-holder
//!
//! **Talk** (Spec 6.6): an agent's chat in the Workbench's shape, for every
//! person holding a live grant on it. It opens on the agent's past turns,
//! read from the trace this server keeps ([`crate::past_talk`]), places a
//! turn by the same ask as the turn's own route, and **while a turn is in flight holds a
//! Stop**, the person's own `stop`. Whether one is in flight is read from
//! the listener's window, never from the browser, so a page loaded again in
//! the middle of a turn draws the Stop too.
//!
//! **Whatever the page waits for is known by its run and its turn, and reads
//! itself again in its own place**: a turn drawn unanswered, the changes of
//! an answer that came before its trace, and the word that a stop did not
//! end a turn. So no answer can take another's place.
//!
//! A turn's text enters no log line and no record here, and no type that
//! holds one derives `Debug`.

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use serde::Deserialize;

use super::reading::{Asking, Seams, asked, fault, live_ceiling, readable, readable_in_background};
use super::setup::workbench::{Go, Tab, side_facts, talk_tabs};
use super::unshown::plain;
use crate::link::register::Agent;
use crate::past_talk::{self, Answer, Past, PastTurn, TurnKey, sentence};
use crate::row_change::{ROWS_MOST, RowChange};
use crate::store::Store;
use crate::store::program_messages::Spoke;
use crate::trace_facts::ReplayKind;
use crate::traceview::TraceEvent;

/// The composer's button.
const SEND: &str = "Send";
/// Where no feed of the agent's trace was ever caught.
const NOT_KEPT: &str = "No past turn is drawn: this agent's appliance has not sent Weaver Web a trace yet. It does once it is connected.";
/// Where a file of the trace could not be read.
const UNREAD: &str = "Some of this agent's trace could not be read, so turns may be missing here. Weaver Web's own log says why: ask who keeps the server.";
/// Beside the word that the agent does not run, to a person who may not
/// load it.
const MAY_NOT_LOAD: &str = "A person who may load it must load it again before it can talk.";
/// Where nothing of the turn drawn unanswered is left in the live window.
const LEFT: &str = "The answer is no longer in the live view. Load this page again to read it.";
/// Where a message found an agent whose loop does not start.
const NO_LOOP: &str = "The agent did not read this message: its loop did not start. Send it again to try once more. If the loop still does not start, unload the agent, install a loop that works, and load it again.";
/// Where more stands before what is drawn.
const EARLIER: &str = "What came before this is kept in the trace.";
/// Where a stop that did not say it ended the turn finds that it is over. It
/// may have ended it all the same, so whose doing it was is not said, nor
/// whether another turn runs now.
const ENDED_ALREADY: &str = "The answer has ended.";

/// **How long a turn the gate closed is asked for its trace's close**: past
/// it the page stops asking, and keeps what the gate said.
const TRACE_LATE_SECS: i64 = 120;
/// The answer that ends an element's own polling, which htmx reads so.
const POLL_OVER: u16 = 286;

pub(super) fn routes(seams: Seams) -> Router<Store> {
    let (now_seams, turn_seams, stop_seams) = (seams.clone(), seams.clone(), seams.clone());
    let (force_seams, again_seams, stands_seams) = (seams.clone(), seams.clone(), seams.clone());
    Router::new()
        .route(
            "/workbench/talk/{agent}",
            get(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = seams.clone();
                    async move { page(store, &seams, headers, agent).await }
                },
            ),
        )
        .route(
            "/workbench/talk/{agent}/now",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(ask): Query<NowAsk>| {
                    let seams = now_seams.clone();
                    async move { now(store, &seams, headers, agent, ask).await }
                },
            ),
        )
        .route(
            "/workbench/talk/{agent}/turn",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(ask): Query<TurnAgain>| {
                    let seams = again_seams.clone();
                    async move { turn_again(store, &seams, headers, agent, ask).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      ask: Result<Form<TurnAsk>, FormRejection>| {
                    let seams = turn_seams.clone();
                    async move {
                        match ask {
                            Ok(Form(ask)) => turn(store, &seams, headers, agent, ask).await,
                            Err(e) => (e.status(), "the turn's form is not one").into_response(),
                        }
                    }
                },
            ),
        )
        .route(
            "/workbench/talk/{agent}/stop",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(of): Query<TurnKey>| {
                    let seams = stands_seams.clone();
                    async move { stop_again(store, &seams, headers, agent, of).await }
                },
            )
            .post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      of: Result<Form<TurnKey>, FormRejection>| {
                    let seams = stop_seams.clone();
                    // A page drawn by an older server names no turn.
                    let of = of.ok().map(|Form(of)| of);
                    async move { stop(store, &seams, headers, agent, of).await }
                },
            ),
        )
        .route(
            "/workbench/talk/{agent}/force",
            post(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = force_seams.clone();
                    async move { force(store, &seams, headers, agent).await }
                },
            ),
        )
}

/// The side panel's facts, by name, none where one is not fixed yet.
type Facts = Vec<(&'static str, Option<String>)>;

/// The turn's text, which goes into its frame and nowhere else.
#[derive(Deserialize)]
struct TurnAsk {
    text: String,
    /// The run of the talk that the page showed.
    #[serde(default)]
    run: String,
    /// **The page shows that talk alone**, a fork on the Analysis tab, so the
    /// message is for no other, however often it is sent.
    #[serde(default)]
    alone: bool,
}

#[derive(Deserialize)]
struct NowAsk {
    /// What the page shows, which an unchanged read answers 204.
    #[serde(default)]
    seen: String,
    /// The main button the page shows, sent again only where it changed: it
    /// is disabled while a message is on its way.
    #[serde(default)]
    go: String,
    /// What the page's strip and panel were drawn for ([`standing`]).
    #[serde(default)]
    stands: String,
    /// What the page says of a lost memory ([`lost_said`]).
    #[serde(default)]
    lost: String,
    /// The page was drawn while a replay stood, so it holds no composer.
    #[serde(default)]
    replays: bool,
    /// The turn that the page says the talk goes on from ([`on_from`]).
    #[serde(default)]
    on: String,
    /// The foot of the Analysis tab, which has no part of the talk's page but
    /// this one.
    #[serde(default)]
    tab: bool,
}

/// **A turn's place on the page asks for what became of the turn.**
#[derive(Deserialize)]
struct TurnAgain {
    run: String,
    turn: String,
    /// The page placed that turn, so it drew the person's words itself.
    #[serde(default)]
    mine: bool,
    /// **The gate closed it**, and until when its trace is asked for, in
    /// seconds of the epoch. None where no close was read.
    until: Option<i64>,
    /// The gate gave the answer itself, so the trace's text is not drawn.
    #[serde(default)]
    kept: bool,
    /// The gate closed it as [`TOO_LONG`], so this place holds the note.
    #[serde(default)]
    long: bool,
}

/// What the notice of a lost memory says ([`lost_said`]), by one word that
/// the foot's URL carries too.
#[derive(Clone, Copy)]
struct Lost(&'static str);

/// **One turn as Talk draws it**, past or just answered.
struct TurnView {
    /// Where its place reads it again: none once nothing more can come.
    again: Option<String>,
    /// The system asked it, as the agent was unloaded.
    system: bool,
    /// The program that sent it and whose it is, none where a person did.
    who: Option<String>,
    /// The reply is the loop's own text, whose columns stand by its spaces.
    own: bool,
    asked: Option<String>,
    said: Option<String>,
    did: Did,
    /// How it closed where it did not answer whole, or that it runs.
    note: Option<String>,
    at: Option<String>,
    /// Its place on the Analysis tab, once it ended and its trace is kept.
    look: Option<String>,
}

/// **What the trace alone says of a turn**: the first of the rows its loop
/// changed, and how many there are, under an answer the gate gave; and what
/// had arrived of one it did not.
#[derive(Default)]
struct Did {
    /// Where this place reads it again, under an answer that stays.
    again: Option<String>,
    /// The answer over it is the loop's own text, where the answer was drawn
    /// before the trace said so.
    own: bool,
    /// What had arrived of an answer that a close cut, whose note says how
    /// and stands under it.
    said: Option<String>,
    /// How a turn closed as [`TOO_LONG`] is said, which turns on whether the
    /// answer stands here.
    note: Option<String>,
    rows: Vec<RowChange>,
    rows_all: usize,
}

impl Did {
    fn of(mut rows: Vec<RowChange>) -> Did {
        let rows_all = rows.len();
        rows.truncate(ROWS_MOST);
        Did {
            rows,
            rows_all,
            ..Did::default()
        }
    }
}

struct RunView {
    began: Option<String>,
    /// Earlier turns of its own are kept and not drawn.
    cut: bool,
    turns: Vec<TurnView>,
}

/// **The foot's part that changes by itself**: whether a turn is in flight,
/// with its Stop, and the main button.
struct Now {
    agent_id: String,
    /// The turn in flight, which the Stop names.
    running: Option<TurnKey>,
    /// The agent does not run.
    down: bool,
    /// What the page's strip and panel are drawn for ([`standing`]).
    stands: &'static str,
    /// What the page says of a lost memory ([`lost_said`]).
    lost: &'static str,
    /// Why the person cannot stop the turn; none where they can.
    no_stop: Option<&'static str>,
    seen: String,
    go: String,
    /// The page holds no composer, since a replay stands.
    replays: bool,
    /// The turn that the talk goes on from, where the box says so.
    on: String,
    /// It stands on the Analysis tab.
    tab: bool,
}

#[derive(Template)]
#[template(path = "workbench_talk.html")]
struct TalkPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent: String,
    agent_id: String,
    tabs: Vec<Tab>,
    runs: Vec<RunView>,
    /// What the past says of itself, each line where it holds.
    past_said: Vec<&'static str>,
    /// The talk plays on from an earlier turn.
    on: Option<String>,
    shared: bool,
    /// The run of the talk that the page shows, which its form sends along.
    run: String,
    wait: u64,
    held: Option<super::held::HeldPanel>,
    lost: Lost,
    now: Now,
    go: Go,
    swapped: bool,
    side: Facts,
}

#[derive(Template)]
#[template(path = "workbench_talk_now.html")]
struct NowFragment {
    now: Now,
    /// Where it changed.
    go: Option<Go>,
    swapped: bool,
    /// The strip and the panel's facts, where what they say of the agent
    /// moved since the page drew them.
    stands: Option<(Vec<Tab>, Facts)>,
    /// What stands of a lost memory, where it changed.
    lost: Option<Lost>,
    /// Whether a replay holds the agent, and else what is said of a talk that
    /// plays on, for the box on the page, where the main button changed and the
    /// page has one.
    held: Option<(bool, Option<String>)>,
}

#[derive(Template)]
#[template(path = "workbench_talk_turn.html")]
struct TurnFragment {
    t: TurnView,
}

#[derive(Template)]
#[template(path = "workbench_talk_did.html")]
struct DidFragment {
    did: Did,
}

#[derive(Template)]
#[template(path = "workbench_talk_stop.html")]
struct StopFragment {
    agent_id: String,
    /// Where the word that the turn was not stopped reads whether it still
    /// runs.
    again: Option<String>,
    ok: bool,
    said: String,
    /// The forced unload, offered where the stop did not end the turn and
    /// the person may ask it.
    force: bool,
}

#[derive(Template)]
#[template(path = "workbench_talk_forced.html")]
pub(super) struct ForcedFragment {
    pub(super) ok: bool,
    pub(super) said: String,
}

fn unloaded(row: &Agent) -> bool {
    row.load_state.as_deref() == Some("unloaded")
}

/// **What the strip and the panel say of the agent**: whether Load is done,
/// which takes a loaded agent and its gate-con both.
fn standing(row: &Agent) -> &'static str {
    match row.load_state.as_deref() {
        None | Some("unloaded") => "down",
        Some(_) if row.gate.connected => "talks",
        Some(_) => "loaded",
    }
}

/// Whether the person may unload the agent by force, by their roles and the
/// connection's ceiling. Presentation: the ask checks again.
async fn may_force(store: &Store, person: &str, row: &Agent) -> anyhow::Result<bool> {
    Ok(lets_force(row)
        && store
            .verbs_on(person, &row.agent_id)
            .await?
            .contains("force-unload"))
}

fn lets_force(row: &Agent) -> bool {
    live_ceiling(row).iter().any(|v| v == "force-unload")
}

/// **What the talk says of an agent whose state stopped** (Spec 6.6), by the
/// agent's newest run: nothing, that it was unloaded so, or that it serves
/// on, with the forced unload where the person may ask it and otherwise why
/// it is not offered. The window holds a new run's lines before the catalog
/// names the run, so a run it names after the lost one ends the loss. **A
/// recorded run that is fed again or played on ends it only while it stands**
/// (Spec 7.13), since it leaves the agent as it was.
async fn lost_said(
    store: &Store,
    person: &str,
    row: &Agent,
    events: &[TraceEvent],
) -> anyhow::Result<Lost> {
    let Some(lost) = store.state_lost(&row.agent_id).await? else {
        return Ok(Lost(""));
    };
    let down = standing(row) == "down";
    let mut runs = events.iter().rev().filter_map(|e| e.run.as_deref());
    let lives = runs.find(|run| !down || ReplayKind::named(run).is_none());
    if lost.is_some() && lives.is_some() && lost.as_deref() != lives {
        return Ok(Lost(""));
    }
    Ok(Lost(if down {
        "down"
    } else if !row.admin.connected {
        "away"
    } else if !lets_force(row) {
        "never"
    } else if may_force(store, person, row).await? {
        "force"
    } else {
        "told"
    }))
}

/// **The turn in flight, by the window**: the latest turn named in the
/// agent's latest run, where no `turn.closed` ends it. An agent serves one
/// turn at a time (`weaver-gate-world-contract`), so an earlier one is over.
/// An agent unloaded runs none.
fn in_flight(events: &[TraceEvent], row: &Agent) -> Option<TurnKey> {
    if row.load_state.is_none() || unloaded(row) {
        return None;
    }
    // The server's own marks name no run.
    let run = events.iter().rev().find_map(|e| e.run.as_deref())?;
    let of_run = || {
        let named = events
            .iter()
            .rev()
            .filter(|e| e.run.as_deref() == Some(run));
        named.filter_map(|e| e.turn.as_deref().map(|turn| (turn, e.kind.as_deref())))
    };
    let (turn, _) = of_run().next()?;
    (!of_run().any(|(t, kind)| t == turn && kind == Some("turn.closed"))).then(|| TurnKey {
        run: run.to_owned(),
        turn: turn.to_owned(),
    })
}

/// A turn as the window holds it, none where it holds nothing of it. **A
/// place where the window lost lines is one the turn's answer is read by**,
/// as it is in a run's file.
fn in_window(events: &[TraceEvent], turn: &TurnKey) -> Option<PastTurn> {
    let lines = events.iter().filter_map(|e| match e.mark {
        Some(_) => e.lost_lines().then_some(None),
        None => Some(Some(&e.raw)),
    });
    past_talk::turn_of(lines, turn)
}

/// **The gate's reason where an answer does not fit its one message**
/// (`weaver-gate-world-contract` section 3): the turn closed clean, and the
/// trace holds the answer whole.
pub(super) const TOO_LONG: &str = "the answer is too long to send in one message";
/// How that is said where the whole answer stands above.
const WHOLE_HERE: &str = "The answer is whole here. It was too long to send to the one who asked.";

/// **What the trace holds of a turn closed as [`TOO_LONG`]**, and how the
/// close is said: as stopped until the whole answer is drawn.
fn too_long(turn: Option<PastTurn>) -> Did {
    let whole = matches!(&turn, Some(turn) if matches!(turn.answer, Answer::Said(_)));
    Did {
        note: Some(match whole {
            true => WHOLE_HERE.to_owned(),
            false => close_said("stopped", Some(TOO_LONG)),
        }),
        ..turn.map(arrived).unwrap_or_default()
    }
}

/// What the trace holds of a turn the gate closed.
fn arrived(turn: PastTurn) -> Did {
    let said = match turn.answer {
        Answer::Said(said) | Answer::Part(said) | Answer::Cut { said, .. } => Some(said),
        _ => None,
    };
    Did {
        own: turn.own,
        said,
        ..Did::of(turn.rows)
    }
}

/// Whether the window tells of any run: one just begun again holds nothing
/// yet, or the server's own marks alone.
fn tells(events: &[TraceEvent]) -> bool {
    events.iter().any(|e| e.run.is_some())
}

/// Whether the event is one of the turn's.
fn names(event: &TraceEvent, turn: &TurnKey) -> bool {
    event.turn.as_deref() == Some(turn.turn.as_str())
        && event.run.as_deref() == Some(turn.run.as_str())
}

/// Whether the window holds the turn's `turn.closed`.
fn closed_in(events: &[TraceEvent], turn: &TurnKey) -> bool {
    let closes = |e: &TraceEvent| e.kind.as_deref() == Some("turn.closed") && names(e, turn);
    events.iter().any(closes)
}

/// **Whether a turn is over for certain**: its own close stands in the
/// window, or its agent is unloaded.
fn over(events: &[TraceEvent], row: &Agent, turn: &TurnKey) -> bool {
    unloaded(row) || closed_in(events, turn)
}

/// The address at which a place on the page asks for the turn `of`.
fn address(agent: &str, at: &str, of: &TurnKey, more: &[(&str, &str)]) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", &of.run)
        .append_pair("turn", &of.turn)
        .extend_pairs(more)
        .finish();
    format!("/workbench/talk/{agent}/{at}?{query}")
}

fn clock(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M UTC").to_string()
}

/// A turn as the trace tells it, `again` where it is the one in flight.
fn view(turn: PastTurn, spoke: &Spoke, again: Option<String>) -> TurnView {
    let open = match again {
        Some(_) => "The agent has not answered yet.",
        None => "The trace holds no end of this turn.",
    };
    let (said, note) = match turn.answer {
        Answer::Said(said) => (Some(said), None),
        Answer::Cut { said, closed } => (Some(said), Some(sentence(&closed))),
        Answer::Closed(closed) => (None, Some(sentence(&closed))),
        Answer::Part(said) => (Some(said), Some(open.to_owned())),
        Answer::Open => (None, Some(open.to_owned())),
    };
    TurnView {
        again,
        who: spoke
            .who(
                &turn.key.run,
                &turn.key.turn,
                turn.asked.as_deref(),
                turn.at,
            )
            .map(|who| plain(&who)),
        system: turn.system,
        own: turn.own,
        asked: turn.asked,
        said,
        did: Did::of(turn.rows),
        note,
        at: turn.at.map(clock),
        look: None,
    }
}

/// Where the Analysis tab opens on `turn`.
fn look(agent: &str, turn: &TurnKey) -> String {
    super::analysis::address(agent, &turn.run, Some(&turn.turn))
}

/// What is said of a talk that plays on, for as long as it stands.
fn on_from(turn: u64) -> String {
    format!(
        "This talk goes on from turn {turn} of an earlier conversation. {} The agent remembers nothing of it once it is loaded again.",
        crate::replay_stream::TOOLS_SAID
    )
}

/// The turn that the agent's talk goes on from, where it takes messages.
fn goes_on(
    asker: &crate::link::listener::Listener,
    id: &crate::store::AgentId,
    replays: bool,
) -> Option<u64> {
    let on = super::analysis_replaying::talk_from(asker, id).filter(|_| !replays);
    on.map(|(stands, _)| stands.source.through)
}

/// Why nobody can talk to an agent that a replay stands on.
const REPLAYS: &str = "A replay stands on this agent, so it takes no message now.";

/// **What the person may do now**: the composer's button, and the Stop's
/// reason where it is not theirs. Presentation: each ask checks again.
async fn may(
    store: &Store,
    person: &str,
    row: &Agent,
    replays: bool,
) -> anyhow::Result<(Go, Option<&'static str>)> {
    if replays {
        let go = Go::Held {
            words: SEND,
            why: REPLAYS.to_owned(),
        };
        return Ok((go, None));
    }
    let granted = store.verbs_on(person, &row.agent_id).await?;
    let unloaded = unloaded(row);
    let go = if unloaded && granted.contains("load") && !row.admin_alone() {
        // **Where the agent does not run the next act is Load** (Spec 6.6):
        // the Workbench's own step where a confirmed setup made it, since
        // an open one, a box's replacement, has no Load step yet.
        let agent = row.agent_id.as_str();
        let href = match store.confirmed_setup_of_agent(agent).await? {
            Some(setup) if store.is_admin(person).await? => {
                format!(
                    "{}/{}?step=load",
                    super::setup::workbench::MAKE,
                    setup.setup_id
                )
            }
            _ => format!("/agents/{agent}"),
        };
        Go::Link {
            words: "Load it again",
            href,
        }
    } else {
        let held = super::cycle::talk_said(
            row.admin_alone(),
            granted.contains("turn"),
            // An agent that does not run is loaded first, whatever its gate.
            row.gate.connected || unloaded,
        );
        match held.or(unloaded.then_some(MAY_NOT_LOAD)) {
            Some(why) => Go::Held {
                words: SEND,
                why: why.to_owned(),
            },
            None => Go::Submit(SEND),
        }
    };
    let no_stop = if !granted.contains("stop") {
        Some("An answer is running. Your roles on this agent do not let you stop it.")
    } else if !row.admin.connected {
        Some(
            "An answer is running. It cannot be stopped now: the appliance's management line is down.",
        )
    } else if !live_ceiling(row).iter().any(|v| v == "stop") {
        Some("An answer is running. This appliance cannot stop it.")
    } else {
        None
    };
    Ok((go, no_stop))
}

/// The foot as it stands.
fn now_of(
    row: &Agent,
    turn: Option<&TurnKey>,
    go: &Go,
    no_stop: Option<&'static str>,
    lost: Lost,
    replays: bool,
    on: Option<u64>,
) -> Now {
    let held = match go {
        Go::Held { why, .. } => why.as_str(),
        Go::Link { href, .. } => href.as_str(),
        Go::Submit(_) => "",
    };
    let down = unloaded(row) && !replays;
    let short =
        |state: String| crate::link::admin_service::sha256_hex(state.as_bytes())[..16].to_owned();
    // Why there is no Stop is drawn only while a turn runs.
    let state = turn
        .map(|t| format!("{}\n{}\n{}", t.run, t.turn, no_stop.unwrap_or("")))
        .or(down.then(|| "down".to_owned()));
    Now {
        agent_id: row.agent_id.as_str().to_owned(),
        running: turn.cloned(),
        down,
        stands: standing(row),
        lost: lost.0,
        replays,
        on: on.map(|turn| turn.to_string()).unwrap_or_default(),
        tab: false,
        no_stop,
        seen: short(state.unwrap_or_default()),
        go: short(held.to_owned()),
    }
}

/// The part of the foot alone, as the Analysis tab holds it.
fn on_the_tab(now: Now) -> askama::Result<String> {
    let alone = NowFragment {
        now: Now { tab: true, ..now },
        go: None,
        swapped: true,
        stands: None,
        lost: None,
        held: None,
    };
    alone.render()
}

/// **The Stop of a fork's talk, for the Analysis tab's foot** (Spec 6.7), where
/// a turn is in flight.
pub(super) async fn stop_of_fork(
    store: &Store,
    asker: &crate::link::listener::Listener,
    person: &str,
    row: &Agent,
) -> anyhow::Result<String> {
    let (go, no_stop) = may(store, person, row, false).await?;
    let events = asker.windows().snapshot(row.agent_id.as_str());
    let running = in_flight(&events.unwrap_or_default(), row);
    let now = now_of(row, running.as_ref(), &go, no_stop, Lost(""), false, None);
    Ok(on_the_tab(now)?)
}

/// **Where the agent stands**: the steps' strip, for an admin, and the
/// panel's facts.
async fn stands(store: &Store, person: &str, row: &Agent) -> anyhow::Result<(Vec<Tab>, Facts)> {
    let setup = store.setup_of_agent(row.agent_id.as_str()).await?;
    let side = side_facts(store, setup.as_ref(), row).await?;
    let tabs = match &setup {
        Some(setup) if store.is_admin(person).await? => talk_tabs(store, setup).await?,
        _ => Vec::new(),
    };
    Ok((tabs, side))
}

async fn page(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let (session, id, _) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let replays = super::analysis_replaying::holds_talk(&seams.asker, &id);
    // Before the past is read, so that a load meanwhile is another talk.
    let run = seams.asker.run_loaded(&id).unwrap_or_default();
    let read = async {
        let row = store
            .agent(&id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let dir = &seams.cfg.trace_store;
        let mut past = past_talk::read(&store, dir, &id).await?;
        // A talk that plays on is in no list of conversations, so its own run
        // is read beside them, last.
        let on = super::analysis_replaying::talk_from(&seams.asker, &id);
        // Its trace may be caught late, and another may have played on from the
        // same turn before.
        let mut fed = None;
        if let Some((stands, named)) = &on {
            let of = &stands.source;
            let run = store.played_on(&id, &of.run, of.through).await?;
            if let Some(run) = run.filter(|run| run.run_id == *named) {
                past_talk::of_run(&mut past, dir, &id, &run).await?;
                fed = run.run_id.map(|run| (run, of.run.clone(), of.through));
            }
        }
        let on = on.map(|(stands, _)| on_from(stands.source.through));
        let kept = store.latest_feed(&id).await?.is_some();
        // Said of the loop that serves, and of one Weaver Web knows alone:
        // what another loop does with earlier turns is its writer's to say.
        // Its queries look through its own schema, so over another schema
        // laid nothing is said of it either.
        let (ran, _) = store.loop_ran(&id).await?;
        let laid = store.schema_laid(&id).await?.map(|laid| laid.version_id);
        let remembers = ran
            .and_then(|sha256| crate::template_library::of_loop(&sha256))
            .filter(|template| laid.as_deref() == Some(template.version_id))
            .map(|template| template.remembers);
        let shared = store.shared_turn().await?.iter().any(|a| a == id.as_str());
        let admin = store.is_admin(&session.person_id).await?;
        let (tabs, side) = stands(&store, &session.person_id, &row).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
        let (go, no_stop) = may(&store, &session.person_id, &row, replays).await?;
        let granted = store.verbs_on(&session.person_id, &id).await?;
        let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
        let lost = lost_said(&store, &session.person_id, &row, &events).await?;
        Ok::<_, anyhow::Error>((
            row, past, on, fed, kept, remembers, shared, admin, side, tabs, chrome, go, no_stop,
            granted, lost,
        ))
    };
    let (
        row,
        past,
        on,
        fed,
        kept,
        remembers,
        shared,
        admin,
        side,
        tabs,
        chrome,
        go,
        no_stop,
        granted,
        lost,
    ) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
    let running = in_flight(&events, &row).filter(|_| !replays);
    let runs = past.runs.iter().flat_map(|run| &run.turns);
    let mut runs: Vec<String> = runs.map(|turn| turn.key.run.clone()).collect();
    runs.extend(running.as_ref().map(|turn| turn.run.clone()));
    runs.sort();
    runs.dedup();
    runs.extend(fed.as_ref().map(|(_, source, _)| source.clone()));
    let mut spoke = match store.spoke_in(&id, &runs).await {
        Ok(spoke) => spoke,
        Err(e) => return fault(e),
    };
    if let Some((run, source, through)) = &fed {
        spoke.played_on(run, source, *through);
    }
    let running = running.as_ref();
    let (runs, mut past_said) = drawn_past(past, kept, id.as_str(), running, &events, &spoke);
    if !runs.is_empty() {
        past_said.extend(remembers);
    }
    let from = goes_on(&seams.asker, &id, replays);
    let page = TalkPage {
        here: if admin { "workbench" } else { "agents" },
        who: session.name,
        admin,
        chrome,
        agent: row.name.clone(),
        tabs,
        runs,
        past_said,
        on,
        shared: shared && matches!(go, Go::Submit(_)),
        run,
        wait: seams.asker.silence().as_secs(),
        held: super::held::panel_of(&seams.asker, &row, &granted, chrono::Utc::now()),
        now: now_of(&row, running, &go, no_stop, lost, replays, from),
        lost,
        go,
        swapped: false,
        side,
        agent_id: agent,
    };
    match page.render() {
        Ok(html) => ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// The past as drawn, and what stands above it. A turn in flight the files
/// do not hold yet is drawn from the window, last.
fn drawn_past(
    past: Past,
    kept: bool,
    agent: &str,
    running: Option<&TurnKey>,
    events: &[TraceEvent],
    spoke: &Spoke,
) -> (Vec<RunView>, Vec<&'static str>) {
    let mut said = Vec::new();
    if past.earlier {
        said.push(EARLIER);
    }
    if past.unread {
        said.push(UNREAD);
    }
    if past.runs.is_empty() && !kept {
        said.push(NOT_KEPT);
    }
    let drawn = |turn: PastTurn| {
        let runs = running == Some(&turn.key);
        let again = runs.then(|| address(agent, "turn", &turn.key, &[]));
        let look = (!runs).then(|| look(agent, &turn.key));
        TurnView {
            look,
            ..view(turn, spoke, again)
        }
    };
    let in_files = past
        .runs
        .iter()
        .any(|r| r.turns.iter().any(|t| Some(&t.key) == running));
    let last_run = past.runs.last().and_then(|r| r.turns.last());
    let goes_on = last_run.map(|t| t.key.run.clone()) == running.map(|t| t.run.clone());
    let mut runs: Vec<RunView> = past
        .runs
        .into_iter()
        .map(|run| RunView {
            began: run.began.map(clock),
            cut: run.cut,
            turns: run.turns.into_iter().map(drawn).collect(),
        })
        .collect();
    if !in_files && let Some(turn) = running.and_then(|t| in_window(events, t)) {
        let turn = drawn(turn);
        match runs.last_mut() {
            Some(run) if goes_on => run.turns.push(turn),
            _ => runs.push(RunView {
                began: None,
                cut: false,
                turns: vec![turn],
            }),
        }
    }
    (runs, said)
}

/// **The foot read again every 2 seconds** without refreshing the session's
/// last use: 204 where nothing changed, so a Stop being pressed is never
/// swapped away.
async fn now(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    ask: NowAsk,
) -> Response {
    let (session, id) = match readable_in_background(&store, &seams.policy, &headers, &agent).await
    {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let replays = super::analysis_replaying::holds_talk(&seams.asker, &id);
    if ask.replays && !replays {
        // The composer is back, and the page holds no typed word to lose.
        return (StatusCode::OK, [("HX-Refresh", "true")]).into_response();
    }
    let read = async {
        let row = store
            .agent(&id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let may = may(&store, &session.person_id, &row, replays).await?;
        // Read after the row: a load the row names is then in the window.
        let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
        let lost = lost_said(&store, &session.person_id, &row, &events).await?;
        Ok::<_, anyhow::Error>((row, may, lost))
    };
    let (row, (go, no_stop), lost) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let stands = match standing(&row) == ask.stands {
        true => None,
        false => match stands(&store, &session.person_id, &row).await {
            Ok(stands) => Some(stands),
            Err(e) => return fault(e),
        },
    };
    let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
    let running = in_flight(&events, &row).filter(|_| !replays);
    let on = goes_on(&seams.asker, &id, replays);
    let now = now_of(&row, running.as_ref(), &go, no_stop, lost, ask.replays, on);
    if ask.tab {
        return match now.seen == ask.seen {
            true => StatusCode::NO_CONTENT.into_response(),
            false => drawn_html(StatusCode::OK, on_the_tab(now)),
        };
    }
    let lost = (lost.0 != ask.lost).then_some(lost);
    // A replay may begin and become a talk between two reads, which leaves the
    // button as it was.
    let held = now.go != ask.go || now.on != ask.on;
    let same = now.seen == ask.seen && !held;
    if same && stands.is_none() && lost.is_none() {
        return StatusCode::NO_CONTENT.into_response();
    }
    let go = (now.go != ask.go).then_some(go);
    let held = (held && !ask.replays).then(|| (replays, on.map(on_from)));
    drawn_html(
        StatusCode::OK,
        NowFragment {
            now,
            go,
            swapped: true,
            stands,
            lost,
            held,
        }
        .render(),
    )
}

pub(super) fn drawn_html(status: StatusCode, html: askama::Result<String>) -> Response {
    match html {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **A turn placed from Talk**, by the ask of the turn's own route with its record,
/// its answer drawn as a turn of the talk. The person's words are never
/// answered back: the page draws them itself.
async fn turn(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    ask: TurnAsk,
) -> Response {
    let words = ask.text.clone();
    let before = seams.windows.snapshot(&agent).unwrap_or_default();
    let placed = match asked(
        &store,
        seams,
        &headers,
        &agent,
        Asking::turn(ask.text, ask.run, ask.alone),
    )
    .await
    {
        Ok(placed) => placed,
        Err(refused) => return refused,
    };
    let mut events = seams.windows.snapshot(&agent).unwrap_or_default();
    let shown = placed.shown;
    // **A close names its turn by the run and the turn both**
    // (`weaver-gate-world-contract` section 3); one that names no run or no
    // turn answers none that the trace could tell of.
    let closed = shown.close.as_ref().and_then(|c| {
        Some(TurnKey {
            run: c.run.clone()?,
            turn: c.turn.clone()?,
        })
    });
    // **Whose words an answer is, and which rows the turn changed, the trace
    // alone says** (Spec 6.6), and its close comes by another way than the
    // gate's: it is waited for a second at most, and only from an agent whose
    // trace the window holds.
    let clean = matches!(&shown.close, Some(c) if c.kind == "answered" || c.kind == "ended");
    for _ in 0..20 {
        if !clean || !tells(&events) || closed.as_ref().is_none_or(|t| closed_in(&events, t)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        events = seams.windows.snapshot(&agent).unwrap_or_default();
    }
    let traced = closed.as_ref().and_then(|turn| in_window(&events, turn));
    let kept = match store.latest_feed(&placed.row.agent_id).await {
        Ok(feed) => feed.is_some(),
        // The answer came, so it is shown, without the way to its place.
        Err(e) => {
            tracing::warn!("{agent}: whether a trace is kept was not read: {e:#}");
            false
        }
    };
    let look = closed.as_ref().filter(|_| kept).map(|t| look(&agent, t));
    // **A turn whose trace is not closed yet goes on asking for it**, by the
    // name its close gave and never by what runs now: another turn may.
    let late = closed.filter(|turn| tells(&events) && !closed_in(&events, turn));
    let until = (chrono::Utc::now().timestamp() + TRACE_LATE_SECS).to_string();
    let late = |more: &[(&str, &str)]| {
        let mine = [("mine", "true"), ("until", until.as_str())];
        let of = late.as_ref()?;
        Some(address(&agent, "turn", of, &[&mine, more].concat()))
    };
    let mut t = TurnView {
        again: None,
        system: false,
        who: None,
        own: false,
        asked: None,
        said: None,
        did: Did::default(),
        note: None,
        at: Some(clock(chrono::Utc::now())),
        look,
    };
    match shown.close {
        // **The gate's answer stays as it was read**, whatever the trace
        // holds of it: a long text of the loop's own is a digest there. The
        // trace adds what it alone says.
        Some(close) if clean => {
            t.own = traced.as_ref().is_some_and(|turn| turn.own);
            t.did = Did {
                again: late(&[("kept", "true")]),
                ..Did::of(traced.map(|turn| turn.rows).unwrap_or_default())
            };
            if close.kind == "ended" {
                t.note = Some("The agent chose to give no answer.".to_owned());
            } else {
                t.said = close.text;
                t.note = match close.finish.as_deref() {
                    Some("length") => Some("Cut: the answer reached its longest length."),
                    Some("capacity") => Some("Cut: the agent's context is full."),
                    _ => None,
                }
                .map(str::to_owned);
            }
        }
        // **An answer too long for the gate's one message** (Spec 6.6): the
        // trace holds it whole, and the note stands with it.
        Some(close) if close.kind == "stopped" && close.reason.as_deref() == Some(TOO_LONG) => {
            t.did = Did {
                again: late(&[("long", "true")]),
                ..too_long(traced)
            };
        }
        // **What arrived before the stop stays** (Spec 6.6): the gate's
        // close carries none of it, and the window holds it. The note is the
        // gate's own and is not drawn again: it says what to do.
        Some(close) => {
            t.note = Some(close_said(&close.kind, close.reason.as_deref()));
            t.did = Did {
                again: late(&[]),
                ..traced.map(arrived).unwrap_or_default()
            };
        }
        // **A turn that outlasts the page's wait is drawn where it stands**
        // (Spec 6.6). It is this one only where the window holds the same
        // words and it began after the press: another person's turn may run
        // before it.
        None if shown.status == StatusCode::ACCEPTED => {
            let mine = in_flight(&events, &placed.row).filter(|turn| {
                in_flight(&before, &placed.row).as_ref() != Some(turn)
                    && in_window(&events, turn)
                        .and_then(|t| t.asked)
                        .is_some_and(|asked| asked.trim() == words.trim())
            });
            t.again = mine.map(|turn| address(&agent, "turn", &turn, &[("mine", "true")]));
            t.note = Some(match &t.again {
                Some(_) => "The agent has not answered yet.".to_owned(),
                None => format!(
                    "The agent has not answered within {} s. Another message may stand before this one. Load this page again later to read the answer.",
                    seams.asker.silence().as_secs()
                ),
            });
        }
        None => t.note = Some(no_answer(&shown.kind, &shown.detail)),
    }
    drawn_html(shown.status, TurnFragment { t }.render())
}

/// **A turn's place asks what became of it** (Spec 6.6), without refreshing
/// the session's last use: 204 while there is nothing new. A turn no close
/// was read of is drawn once it runs no more, by the trace. One the gate
/// closed keeps its note, and its answer where the gate gave one, and gets
/// the rest once the trace holds its close; that may never come, so past
/// `until` the page is told to ask no more and keeps what it shows.
async fn turn_again(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    ask: TurnAgain,
) -> Response {
    let (_, id) = match readable_in_background(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fault(anyhow::anyhow!("an agent with a grant has no row")),
        Err(e) => return fault(e),
    };
    // Read after the row: a load the row names is then in the window.
    let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
    let of = TurnKey {
        run: ask.run,
        turn: ask.turn,
    };
    let over = ask.until.map(|at| chrono::Utc::now().timestamp() > at);
    let waits = match over {
        Some(_) => !closed_in(&events, &of),
        // A window just begun again holds nothing yet, and ends no turn.
        // An unloaded agent sends it nothing more.
        None => {
            (!tells(&events) && !unloaded(&row)) || in_flight(&events, &row).as_ref() == Some(&of)
        }
    };
    let ended = StatusCode::from_u16(POLL_OVER).expect("a status");
    match (waits, over) {
        (true, Some(true)) => return (ended, [("HX-Reswap", "none")]).into_response(),
        (true, _) => return StatusCode::NO_CONTENT.into_response(),
        (false, _) => {}
    }
    let turn = in_window(&events, &of);
    if over.is_some() {
        let mut did = match ask.long {
            true => too_long(turn),
            false => turn.map(arrived).unwrap_or_default(),
        };
        did.said = did.said.filter(|_| !ask.kept);
        return drawn_html(StatusCode::OK, DidFragment { did }.render());
    }
    let t = match turn {
        Some(turn) => {
            let spoke = match store.spoke_in(&id, std::slice::from_ref(&of.run)).await {
                Ok(spoke) => spoke,
                Err(e) => return fault(e),
            };
            let kept = match store.latest_feed(&id).await {
                Ok(feed) => feed.is_some(),
                Err(e) => return fault(e),
            };
            let t = view(turn, &spoke, None);
            TurnView {
                look: kept.then(|| look(&agent, &of)),
                asked: t.asked.filter(|_| !ask.mine),
                ..t
            }
        }
        None => TurnView {
            again: None,
            system: false,
            who: None,
            own: false,
            asked: None,
            said: None,
            did: Did::default(),
            note: Some(LEFT.to_owned()),
            at: None,
            look: None,
        },
    };
    drawn_html(StatusCode::OK, TurnFragment { t }.render())
}

/// The cap a stopped close names, where the loop passed it.
fn cap_of(reason: &str) -> Option<u64> {
    let rest = reason.strip_prefix("the agent's loop reached its limit of ")?;
    let (cap, unit) = rest.split_once(' ')?;
    matches!(unit, "decode in one turn" | "decodes in one turn")
        .then(|| cap.parse().ok())
        .flatten()
}

/// **How the gate's close is said** (Spec 6.6): the reasons a person meets
/// in plain words, with what to do, and any other as the agent spells it
/// (`weaver-gate-world-contract` section 3).
pub(super) fn close_said(kind: &str, reason: Option<&str>) -> String {
    if let Some(cap) = reason.filter(|_| kind == "stopped").and_then(cap_of) {
        return format!(
            "{} Ask for less at once, or install the loop again with a higher limit.",
            sentence(&past_talk::capped_words(Some(cap)))
        );
    }
    let word = match (kind, reason) {
        ("stopped", Some("the operator stopped the turn" | "directive")) => {
            return sentence(past_talk::STOPPED);
        }
        ("stopped", Some("the agent's loop failed")) => {
            return format!(
                "{} You can send the message again: the agent starts its loop afresh.",
                sentence(past_talk::LOOP_STOPPED)
            );
        }
        ("stopped", Some("the agent's loop refused the turn")) => {
            return sentence(past_talk::LOOP_REFUSED);
        }
        ("stopped", Some("the agent is unloading")) => return sentence(past_talk::UNLOADED),
        ("refused", Some("the agent's loop did not start")) => return NO_LOOP.to_owned(),
        ("stopped", _) => "Stopped",
        ("refused", _) => "The agent refused the message",
        _ => "The turn closed",
    };
    match reason {
        Some(reason) => format!("{word}: {}.", reason.trim_end_matches('.')),
        None => format!("{word}."),
    }
}

/// **A message whose answer never came**: a plain sentence and what to do,
/// the appliance's own words last (Spec 6.6).
fn no_answer(kind: &str, detail: &str) -> String {
    let words = match detail.is_empty() {
        true => kind.to_owned(),
        false => format!("{kind}: {detail}"),
    };
    format!(
        "No answer came back, and the agent may or may not have read the message. Load this page again to see what arrived before you send it again. What was said: {words}."
    )
}

/// **The Stop**: the person's own `stop`, one click, with its record. The
/// appliance answers once the turn's close is on the trace, so "stopped" is
/// said only then. Where the turn was not ended the forced unload is
/// offered in words, where the person may ask it.
async fn stop(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    of: Option<TurnKey>,
) -> Response {
    let before = seams.windows.snapshot(&agent).unwrap_or_default();
    let placed = match asked(
        &store,
        seams,
        &headers,
        &agent,
        Asking::Verb("stop".to_owned()),
    )
    .await
    {
        Ok(placed) => placed,
        Err(refused) => return refused,
    };
    let shown = &placed.shown;
    let kind = shown
        .outcome
        .as_ref()
        .and_then(|o| o.answer.as_ref())
        .and_then(|a| a.get("kind"))
        .and_then(|k| k.as_str());
    let (ok, said) = match (shown.exit, kind) {
        (Some(0), Some("turn_aborted")) => (
            true,
            "The answer that was running is stopped. What had arrived of it stays. A message that waits behind it goes on."
                .to_owned(),
        ),
        (Some(0), Some("at_rest")) => (true, "Nothing was running.".to_owned()),
        (Some(_), Some("invocation_in_flight")) => (
            false,
            "The appliance is busy with another command. Press Stop again in a moment.".to_owned(),
        ),
        (Some(_), _) => (
            false,
            format!(
                "The answer may still run. Press Stop again in a moment. The appliance's words: {}.",
                shown
                    .outcome
                    .as_ref()
                    .map(super::ask::in_its_words)
                    .unwrap_or_default()
            ),
        ),
        (None, _) if shown.status == StatusCode::ACCEPTED => (
            false,
            format!(
                "The stop is asked and not answered within {} s. The answer may still run.",
                seams.asker.silence().as_secs()
            ),
        ),
        (None, _) => (
            false,
            format!(
                "It is not known whether the answer stopped. If Stop still stands below, press it again. What was said: {}{}{}.",
                shown.kind,
                if shown.detail.is_empty() { "" } else { ": " },
                shown.detail
            ),
        ),
    };
    let row = match store.agent(&placed.row.agent_id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fault(anyhow::anyhow!("an agent with a grant has no row")),
        Err(e) => return fault(e),
    };
    // Read after the row: a load the row names is then in the window.
    let events = seams.windows.snapshot(&agent).unwrap_or_default();
    // The turn that the Stop was drawn for, else the one in flight.
    let of = of
        .or_else(|| in_flight(&before, &placed.row))
        .or_else(|| in_flight(&events, &row));
    // **Where that very turn is over meanwhile there is nothing to stop** and
    // nothing to force. A window that shows no turn in flight does not say
    // so: the turn's own lines may not have come yet.
    let ended = of.as_ref().is_some_and(|of| over(&events, &row, of)) || unloaded(&row);
    let (ok, said) = match ended && !ok {
        true => (true, ENDED_ALREADY.to_owned()),
        false => (ok, said),
    };
    let force = !ok
        && of.is_some()
        && match may_force(&store, &placed.person_id, &row).await {
            Ok(may) => may,
            Err(e) => return fault(e),
        };
    drawn_html(
        shown.status,
        StopFragment {
            again: of
                .filter(|_| !ok)
                .map(|turn| address(&agent, "stop", &turn, &[])),
            agent_id: agent,
            ok,
            said,
            force,
        }
        .render(),
    )
}

/// **The word that a turn was not stopped asks whether the turn is over**
/// (Spec 6.6), without refreshing the session's last use: 204 while nothing
/// says so, and its empty place once the turn's close, the agent's unload or
/// a later turn does.
async fn stop_again(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    of: TurnKey,
) -> Response {
    let (_, id) = match readable_in_background(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let row = match store.agent(&id).await {
        Ok(Some(row)) => row,
        Ok(None) => return fault(anyhow::anyhow!("an agent with a grant has no row")),
        Err(e) => return fault(e),
    };
    let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
    // An agent serves one turn at a time, so where the window met this turn
    // and now another runs, its close was lost.
    let met = events.iter().any(|e| names(e, &of));
    let later = met && in_flight(&events, &row).is_some_and(|turn| turn != of);
    if !over(&events, &row, &of) && !later {
        return StatusCode::NO_CONTENT.into_response();
    }
    let gone = StopFragment {
        agent_id: agent,
        again: None,
        ok: true,
        said: String::new(),
        force: false,
    };
    drawn_html(StatusCode::OK, gone.render())
}

/// **The forced unload a failed Stop offers**: the person's own
/// `force-unload`, with its record, its answer in plain words.
async fn force(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
    let verb = Asking::Verb("force-unload".to_owned());
    let shown = match asked(&store, seams, &headers, &agent, verb).await {
        Ok(placed) => placed.shown,
        Err(refused) => return refused,
    };
    let ok = shown.exit == Some(0);
    let look = "Read on the agent's page how it stands before you load it again.";
    let said = match &shown.outcome {
        _ if ok => {
            "The agent is unloaded, and no answer runs. Load it again before you talk.".to_owned()
        }
        Some(outcome) => format!(
            "The unload did not end as it should. {look} The appliance's words: {}.",
            super::ask::in_its_words(outcome)
        ),
        None if shown.status == StatusCode::ACCEPTED => format!(
            "The unload is asked and not answered within {} s. {look}",
            seams.asker.silence().as_secs()
        ),
        None => format!(
            "It is not known whether the agent was unloaded. {look} What was said: {}.",
            shown.kind
        ),
    };
    drawn_html(shown.status, ForcedFragment { ok, said }.render())
}
