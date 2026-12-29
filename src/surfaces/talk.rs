//! conforms: web-talk-stops-the-turn-in-flight-and-keeps-what-arrived
//! conforms: web-talk-opens-on-the-past-for-every-grant-holder
//!
//! **Talk** (Spec 6.6): an agent's chat in the Workbench's shape, for every
//! person holding a live grant on it. It opens on the agent's past turns,
//! read from the trace this server keeps ([`crate::past_talk`]), places a
//! turn by the agent page's own ask, and **while a turn is in flight holds a
//! Stop**, the person's own `stop`. Whether one is in flight is read from
//! the listener's window, never from the browser, so a page loaded again in
//! the middle of a turn draws the Stop too.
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
use crate::link::register::Agent;
use crate::past_talk::{self, Answer, Past, PastTurn, TurnKey};
use crate::row_change::{ROWS_MOST, RowChange};
use crate::store::Store;
use crate::traceview::TraceEvent;

/// The composer's button.
const SEND: &str = "Send";
/// What stands above the past: the page remembers more than the agent may.
const MAY_NOT_REMEMBER: &str =
    "The agent may not remember these turns: its loop decides what it keeps.";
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

pub(super) fn routes(seams: Seams) -> Router<Store> {
    let (now_seams, turn_seams, stop_seams) = (seams.clone(), seams.clone(), seams.clone());
    let force_seams = seams.clone();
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
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      ask: Result<Form<TurnAsk>, FormRejection>| {
                    let seams = turn_seams.clone();
                    async move {
                        match ask {
                            Ok(Form(ask)) => turn(store, &seams, headers, agent, ask.text).await,
                            Err(e) => (e.status(), "the turn's form is not one").into_response(),
                        }
                    }
                },
            ),
        )
        .route(
            "/workbench/talk/{agent}/stop",
            post(
                move |State(store): State<Store>, headers: HeaderMap, Path(agent): Path<String>| {
                    let seams = stop_seams.clone();
                    async move { stop(store, &seams, headers, agent).await }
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
}

#[derive(Deserialize)]
struct NowAsk {
    /// The turn the page drew unanswered, until its answer is drawn: its
    /// run, and its own name in it.
    #[serde(default)]
    run: String,
    #[serde(default)]
    drawn: String,
    /// The page placed that turn, so it drew the person's words itself.
    #[serde(default)]
    mine: bool,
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
}

/// What the notice of a lost memory says ([`lost_said`]), by one word that
/// the foot's URL carries too.
#[derive(Clone, Copy)]
struct Lost(&'static str);

/// **One turn as Talk draws it**, past or just answered.
struct TurnView {
    /// The turn unanswered as the page was drawn, whose place its answer
    /// takes.
    drawn: bool,
    swapped: bool,
    /// The system asked it, as the agent was unloaded.
    system: bool,
    /// The reply is the loop's own text, whose columns stand by its spaces.
    own: bool,
    asked: Option<String>,
    said: Option<String>,
    /// The first of the rows its loop changed, and how many there are.
    rows: Vec<RowChange>,
    rows_all: usize,
    /// How it closed where it did not answer whole, or that it runs.
    note: Option<String>,
    at: Option<String>,
}

struct RunView {
    began: Option<String>,
    turns: Vec<TurnView>,
}

/// **The foot's part that changes by itself**: whether a turn is in flight,
/// with its Stop, and the main button.
struct Now {
    agent_id: String,
    drawn: TurnKey,
    mine: bool,
    /// Swapped into its place beside a turn's own answer.
    beside: bool,
    running: bool,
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
    shared: bool,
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
    /// The turn drawn unanswered, now closed.
    t: Option<TurnView>,
    /// The strip and the panel's facts, where what they say of the agent
    /// moved since the page drew them.
    stands: Option<(Vec<Tab>, Facts)>,
    /// What stands of a lost memory, where it changed.
    lost: Option<Lost>,
}

#[derive(Template)]
#[template(path = "workbench_talk_answer.html")]
struct TurnFragment {
    t: TurnView,
    /// The foot again, naming the turn drawn, where it still runs, and the
    /// notice its URL says the page shows.
    now: Option<(Now, Lost)>,
    swapped: bool,
}

#[derive(Template)]
#[template(path = "workbench_talk_stop.html")]
struct StopFragment {
    agent_id: String,
    ok: bool,
    said: String,
    /// The forced unload, offered where the stop did not end the turn and
    /// the person may ask it.
    force: bool,
}

#[derive(Template)]
#[template(path = "workbench_talk_forced.html")]
struct ForcedFragment {
    ok: bool,
    said: String,
}

fn unloaded(row: &Agent) -> bool {
    row.load_state.as_deref() == Some("unloaded")
}

/// Loaded, its gate-con connected.
const TALKS: &str = "talks";

/// **What the strip and the panel say of the agent**: whether Load is done,
/// which takes a loaded agent and its gate-con both.
fn standing(row: &Agent) -> &'static str {
    match row.load_state.as_deref() {
        None | Some("unloaded") => "down",
        Some(_) if row.gate.connected => TALKS,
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
/// names the run, so a run it names after the lost one ends the loss.
async fn lost_said(
    store: &Store,
    person: &str,
    row: &Agent,
    events: &[TraceEvent],
) -> anyhow::Result<Lost> {
    let Some(lost) = store.state_lost(&row.agent_id).await? else {
        return Ok(Lost(""));
    };
    let lives = events.iter().rev().find_map(|e| e.run.as_deref());
    if lost.is_some() && lives.is_some() && lost.as_deref() != lives {
        return Ok(Lost(""));
    }
    Ok(Lost(if standing(row) == "down" {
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

/// A turn as the window holds it, none where it holds nothing of it.
fn in_window(events: &[TraceEvent], turn: &TurnKey) -> Option<PastTurn> {
    past_talk::turn_of(events.iter().map(|e| &e.raw), turn)
}

fn clock(at: chrono::DateTime<chrono::Utc>) -> String {
    at.format("%Y-%m-%d %H:%M UTC").to_string()
}

/// The words as a sentence, which the turn's time follows.
fn sentence(words: &str) -> String {
    let words = words.trim_end_matches('.');
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), letters.as_str()),
        None => String::new(),
    }
}

fn view(mut turn: PastTurn, drawn: Option<&TurnKey>, swapped: bool) -> TurnView {
    let here = drawn == Some(&turn.key);
    let rows_all = turn.rows.len();
    turn.rows.truncate(ROWS_MOST);
    let open = match here {
        true => "The agent has not answered yet.",
        false => "The trace holds no end of this turn.",
    };
    let (said, note) = match turn.answer {
        Answer::Said(said) => (Some(said), None),
        Answer::Cut { said, closed } => (Some(said), Some(sentence(&closed))),
        Answer::Closed(closed) => (None, Some(sentence(&closed))),
        Answer::Part(said) => (Some(said), Some(open.to_owned())),
        Answer::Open => (None, Some(open.to_owned())),
    };
    TurnView {
        drawn: here,
        swapped,
        system: turn.system,
        own: turn.own,
        asked: turn.asked,
        said,
        rows: turn.rows,
        rows_all,
        note,
        at: turn.at.map(clock),
    }
}

/// **What the person may do now**: the composer's button, and the Stop's
/// reason where it is not theirs. Presentation: each ask checks again.
async fn may(
    store: &Store,
    person: &str,
    row: &Agent,
) -> anyhow::Result<(Go, Option<&'static str>)> {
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

/// The foot as it stands, with `drawn` the turn the page drew unanswered.
fn now_of(
    row: &Agent,
    turn: Option<&TurnKey>,
    drawn: TurnKey,
    go: &Go,
    no_stop: Option<&'static str>,
    lost: Lost,
) -> Now {
    let held = match go {
        Go::Held { why, .. } => why.as_str(),
        Go::Link { href, .. } => href.as_str(),
        Go::Submit(_) => "",
    };
    let down = unloaded(row);
    let short =
        |state: String| crate::link::admin_service::sha256_hex(state.as_bytes())[..16].to_owned();
    // Why there is no Stop is drawn only while a turn runs.
    let state = turn
        .map(|t| format!("{}\n{}\n{}", t.run, t.turn, no_stop.unwrap_or("")))
        .or(down.then(|| "down".to_owned()));
    Now {
        agent_id: row.agent_id.as_str().to_owned(),
        drawn,
        mine: false,
        beside: false,
        running: turn.is_some(),
        down,
        stands: standing(row),
        lost: lost.0,
        no_stop,
        seen: short(state.unwrap_or_default()),
        go: short(held.to_owned()),
    }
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
    let read = async {
        let row = store
            .agent(&id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let past = past_talk::read(&store, &seams.cfg.trace_store, &id).await?;
        let kept = store.latest_feed(&id).await?.is_some();
        let shared = store.shared_turn().await?.iter().any(|a| a == id.as_str());
        let admin = store.is_admin(&session.person_id).await?;
        let (tabs, side) = stands(&store, &session.person_id, &row).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
        let (go, no_stop) = may(&store, &session.person_id, &row).await?;
        let granted = store.verbs_on(&session.person_id, &id).await?;
        let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
        let lost = lost_said(&store, &session.person_id, &row, &events).await?;
        Ok::<_, anyhow::Error>((
            row, past, kept, shared, admin, side, tabs, chrome, go, no_stop, granted, lost,
        ))
    };
    let (row, past, kept, shared, admin, side, tabs, chrome, go, no_stop, granted, lost) =
        match read.await {
            Ok(read) => read,
            Err(e) => return fault(e),
        };
    let events = seams.windows.snapshot(id.as_str()).unwrap_or_default();
    let running = in_flight(&events, &row);
    let (runs, past_said) = drawn_past(past, kept, running.as_ref(), &events);
    let page = TalkPage {
        here: if admin { "workbench" } else { "agents" },
        who: session.name,
        admin,
        chrome,
        agent: row.name.clone(),
        tabs,
        runs,
        past_said,
        shared: shared && matches!(go, Go::Submit(_)),
        wait: seams.asker.silence().as_secs(),
        held: super::held::panel_of(&seams.asker, &row, &granted, chrono::Utc::now()),
        now: now_of(
            &row,
            running.as_ref(),
            running.clone().unwrap_or_default(),
            &go,
            no_stop,
            lost,
        ),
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
    running: Option<&TurnKey>,
    events: &[TraceEvent],
) -> (Vec<RunView>, Vec<&'static str>) {
    let mut said = Vec::new();
    if past.earlier {
        said.push(EARLIER);
    }
    if past.unread {
        said.push(UNREAD);
    }
    if past.runs.is_empty() {
        if !kept {
            said.push(NOT_KEPT);
        }
    } else {
        said.push(MAY_NOT_REMEMBER);
    }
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
            turns: run
                .turns
                .into_iter()
                .map(|t| view(t, running, false))
                .collect(),
        })
        .collect();
    if !in_files && let Some(turn) = running.and_then(|t| in_window(events, t)) {
        let turn = view(turn, running, false);
        match runs.last_mut() {
            Some(run) if goes_on => run.turns.push(turn),
            _ => runs.push(RunView {
                began: None,
                turns: vec![turn],
            }),
        }
    }
    (runs, said)
}

/// **The foot read again every 2 seconds** without refreshing the session's
/// last use: 204 where nothing changed, so a Stop being pressed is never
/// swapped away. Once the turn the page drew unanswered closes, its answer
/// takes its place.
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
    let read = async {
        let row = store
            .agent(&id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let may = may(&store, &session.person_id, &row).await?;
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
    let running = in_flight(&events, &row);
    let drawn = TurnKey {
        run: ask.run,
        turn: ask.drawn,
    };
    // A window just begun again holds nothing yet, and ends no turn.
    let ended = !drawn.turn.is_empty() && !events.is_empty() && running.as_ref() != Some(&drawn);
    let t = ended.then(|| match in_window(&events, &drawn) {
        Some(turn) => {
            let t = view(turn, None, true);
            TurnView {
                drawn: true,
                asked: t.asked.filter(|_| !ask.mine),
                ..t
            }
        }
        None => TurnView {
            drawn: true,
            swapped: true,
            system: false,
            own: false,
            asked: None,
            said: None,
            rows: Vec::new(),
            rows_all: 0,
            note: Some(LEFT.to_owned()),
            at: None,
        },
    });
    let drawn = if ended { TurnKey::default() } else { drawn };
    let now = Now {
        mine: ask.mine && !drawn.turn.is_empty(),
        ..now_of(&row, running.as_ref(), drawn, &go, no_stop, lost)
    };
    let lost = (lost.0 != ask.lost).then_some(lost);
    let same = now.seen == ask.seen && now.go == ask.go;
    if same && !ended && stands.is_none() && lost.is_none() {
        return StatusCode::NO_CONTENT.into_response();
    }
    let go = (now.go != ask.go).then_some(go);
    drawn_html(
        StatusCode::OK,
        NowFragment {
            now,
            go,
            swapped: true,
            t,
            stands,
            lost,
        }
        .render(),
    )
}

fn drawn_html(status: StatusCode, html: askama::Result<String>) -> Response {
    match html {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(e),
    }
}

/// **A turn placed from Talk**, by the agent page's own ask with its record,
/// its answer drawn as a turn of the talk. The person's words are never
/// answered back: the page draws them itself.
async fn turn(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    text: String,
) -> Response {
    let words = text.clone();
    let before = seams.windows.snapshot(&agent).unwrap_or_default();
    let placed = match asked(&store, seams, &headers, &agent, Asking::Turn(text)).await {
        Ok(placed) => placed,
        Err(refused) => return refused,
    };
    let mut events = seams.windows.snapshot(&agent).unwrap_or_default();
    let shown = placed.shown;
    // **Whose words an answer is, and which rows the turn changed, the trace
    // alone says** (Spec 6.6), and its close comes by another way than the
    // gate's: it is waited for a second at most, and only from an agent whose
    // trace the window holds.
    let answered = shown.close.as_ref();
    let answered = answered.filter(|c| c.kind == "answered" || c.kind == "ended");
    let answered = answered.and_then(|c| {
        Some(TurnKey {
            run: c.run.clone()?,
            turn: c.turn.clone()?,
        })
    });
    for _ in 0..20 {
        let closed = |turn: &TurnKey| {
            events.iter().any(|e| {
                e.kind.as_deref() == Some("turn.closed")
                    && e.turn.as_deref() == Some(turn.turn.as_str())
                    && e.run.as_deref() == Some(turn.run.as_str())
            })
        };
        if events.is_empty() || answered.as_ref().is_none_or(closed) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        events = seams.windows.snapshot(&agent).unwrap_or_default();
    }
    let traced = answered.and_then(|turn| in_window(&events, &turn));
    let own = traced.as_ref().is_some_and(|turn| turn.own);
    let mut rows = traced.map(|turn| turn.rows).unwrap_or_default();
    let running = in_flight(&events, &placed.row);
    let late = shown.status == StatusCode::ACCEPTED;
    // **A turn that outlasts the page's wait is drawn where it stands**
    // (Spec 6.6), and the foot then names it, so its answer, or what a stop
    // left of it, takes that place. It is this one only where the window
    // holds the same words and it began after the press: another person's
    // turn may run before it. **So is one whose close came before the
    // trace's own**, since the two come by different ways: an answer is then
    // read again with whose words it is and with the rows the turn changed.
    let named = running.as_ref().filter(|turn| match &shown.close {
        Some(close) => close.turn.as_deref() == Some(turn.turn.as_str()),
        None => {
            late && in_flight(&before, &placed.row).as_ref() != Some(turn)
                && in_window(&events, turn)
                    .and_then(|t| t.asked)
                    .is_some_and(|asked| asked.trim() == words.trim())
        }
    });
    let now = match named {
        None => None,
        Some(turn) => {
            let read = async {
                let may = may(&store, &placed.person_id, &placed.row).await?;
                let lost = lost_said(&store, &placed.person_id, &placed.row, &events).await?;
                Ok::<_, anyhow::Error>((may, lost))
            };
            match read.await {
                Ok(((go, no_stop), lost)) => Some((
                    Now {
                        mine: true,
                        beside: true,
                        // A page that placed a turn drew an agent that talks.
                        stands: TALKS,
                        ..now_of(&placed.row, Some(turn), turn.clone(), &go, no_stop, lost)
                    },
                    lost,
                )),
                Err(e) => return fault(e),
            }
        }
    };
    let (said, note) = match shown.close {
        Some(close) if close.kind == "answered" => {
            let cut = match close.finish.as_deref() {
                Some("length") => Some("Cut: the answer reached its longest length."),
                Some("capacity") => Some("Cut: the agent's context is full."),
                _ => None,
            };
            (close.text, cut.map(str::to_owned))
        }
        Some(close) if close.kind == "ended" => {
            (None, Some("The agent chose to give no answer.".to_owned()))
        }
        Some(close) => {
            // **What arrived before the stop stays** (Spec 6.6): the gate's
            // close carries none of it, and the window holds it.
            let partial = last_named(&events, close.run.as_deref(), close.turn.as_deref())
                .and_then(|turn| in_window(&events, &turn))
                .and_then(|turn| {
                    rows = turn.rows;
                    match turn.answer {
                        Answer::Said(said) | Answer::Part(said) | Answer::Cut { said, .. } => {
                            Some(said)
                        }
                        _ => None,
                    }
                });
            let note = close_said(&close.kind, close.reason.as_deref());
            (partial, Some(note))
        }
        None if now.is_some() => (None, Some("The agent has not answered yet.".to_owned())),
        None if late => (
            None,
            Some(format!(
                "The agent has not answered within {} s. Another message may stand before this one. Load this page again later to read the answer.",
                seams.asker.silence().as_secs()
            )),
        ),
        None => (None, Some(no_answer(&shown.kind, &shown.detail))),
    };
    let rows_all = rows.len();
    rows.truncate(ROWS_MOST);
    let t = TurnView {
        drawn: now.is_some(),
        swapped: false,
        system: false,
        own,
        asked: None,
        said,
        rows,
        rows_all,
        note,
        at: Some(clock(chrono::Utc::now())),
    };
    drawn_html(
        shown.status,
        TurnFragment {
            t,
            now,
            swapped: true,
        }
        .render(),
    )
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
fn close_said(kind: &str, reason: Option<&str>) -> String {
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

/// The turn a close names, by the window's latest run of that name where the
/// close names no run.
fn last_named(events: &[TraceEvent], run: Option<&str>, turn: Option<&str>) -> Option<TurnKey> {
    let of =
        |e: &&TraceEvent| e.turn.as_deref() == turn && (run.is_none() || e.run.as_deref() == run);
    let turn = turn?.to_owned();
    let run = events
        .iter()
        .rev()
        .find(of)?
        .run
        .clone()
        .unwrap_or_default();
    Some(TurnKey { run, turn })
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
async fn stop(store: Store, seams: &Seams, headers: HeaderMap, agent: String) -> Response {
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
            "This answer is stopped. What had arrived of it stays.".to_owned(),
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
    // Where the turn ended by itself meanwhile there is nothing to force.
    let events = seams.windows.snapshot(&agent).unwrap_or_default();
    let force = !ok
        && in_flight(&events, &placed.row).is_some()
        && match may_force(&store, &placed.person_id, &placed.row).await {
            Ok(may) => may,
            Err(e) => return fault(e),
        };
    drawn_html(
        shown.status,
        StopFragment {
            agent_id: agent,
            ok,
            said,
            force,
        }
        .render(),
    )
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
