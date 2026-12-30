//! conforms: web-the-analysis-tab-shows-what-the-program-says
//!
//! **The Analysis tab** (Spec 6.7): on the left an agent's conversations and
//! the turns of the open one, in the middle the open turn as a talk, for
//! every person holding a live grant on the agent. Everything said of a turn
//! is the analysis program's ([`crate::analysis`]), drawn as plain text; the
//! list alone is the catalog's ([`crate::conversations`]).
//!
//! **On the right are the marks** ([`super::analysis_marks`]), which a press
//! makes ([`super::analysis_press`]), and whether a turn marked Replay can be
//! replayed ([`super::analysis_plan`]). The page starts no replay and asks the
//! agent nothing, so it works for an agent that is unloaded, away or retired.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use askama::Template;
use axum::Router;
use axum::extract::rejection::FormRejection;
use axum::extract::{DefaultBodyLimit, Form, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use chrono::{DateTime, Datelike, Utc};
use serde::Deserialize;
use tokio::sync::Semaphore;
use tokio::time::Instant;

use super::analysis_marks::{Judged, Listed as Marked, MarksView, Pressed};
use super::analysis_plan::planned;
use super::analysis_press::{every, judged_of, press};
use super::analysis_turn::{Act, Exchange, RunLine, Standing, TurnView};
use super::gate::{Policy, Session};
use super::reading::{fault, readable};
use super::setup::workbench::Go;
use crate::analysis::{Answer, Failed, MarkKind, Program, Record};
use crate::conversations::{self, COUNTED, Conversation, Listed};
use crate::deadline;
use crate::marks::Marks;
use crate::store::{AgentId, Store};

/// **The pages drawn at once.** A page holds its answers while it reads them,
/// each as large as the program may give, so this bounds the memory they take.
const PAGES: usize = 4;
/// How long a page waits for its place, and for the marks file while a press
/// holds it.
pub(super) const WAITS: Duration = Duration::from_secs(10);

/// Where a conversation is asked for that the trace does not hold.
const NOT_KEPT: &str = "The trace that Weaver Web keeps holds no such conversation. It was dropped, or the address is wrong.";
/// Where an agent has none.
const NO_CONVERSATION: &str = "No conversation of this agent is kept yet. One begins each time the agent is loaded, once its appliance is connected.";
const NO_TURN: &str = "Nobody has talked in this conversation.";
const NOT_ITS_TURN: &str = "This conversation holds no such turn.";

/// The template's own filter: a text of the trace made plain.
mod filters {
    pub fn plain(text: &str, _: &dyn askama::Values) -> askama::Result<String> {
        Ok(crate::surfaces::unshown::plain(text))
    }
}

/// What the tab is given.
#[derive(Clone)]
pub struct Seams {
    pub policy: Policy,
    pub program: Program,
    pub trace_store: PathBuf,
    pub marks: Marks,
    pages: Arc<Semaphore>,
}

impl Seams {
    pub fn new(policy: Policy, program: Program, trace_store: PathBuf, marks: Marks) -> Seams {
        Seams {
            policy,
            program,
            trace_store,
            marks,
            pages: Arc::new(Semaphore::new(PAGES)),
        }
    }
}

/// The most that a press sends: the words of a mark twice, as typed and as
/// drawn, each letter written as nine at the worst.
const FORM_MOST: usize = 1024 * 1024;

pub fn routes(seams: Seams) -> Router<Store> {
    let marking = seams.clone();
    Router::new()
        .route(
            "/workbench/analysis/{agent}",
            get(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      Query(ask): Query<Ask>| {
                    let seams = seams.clone();
                    async move { page(store, &seams, headers, agent, ask).await }
                },
            ),
        )
        .route(
            "/workbench/analysis/{agent}/mark",
            post(
                move |State(store): State<Store>,
                      headers: HeaderMap,
                      Path(agent): Path<String>,
                      form: Result<Form<HashMap<String, String>>, FormRejection>| {
                    let seams = marking.clone();
                    async move {
                        let script = headers.contains_key("hx-request");
                        match begun(store, seams, headers, agent, form).await {
                            Ok(drawn) => drawn,
                            Err(refused) if script => beside(refused),
                            Err(refused) => refused,
                        }
                    }
                },
            )
            .layer(DefaultBodyLimit::max(FORM_MOST)),
        )
}

/// The conversation and the turn that are asked for.
#[derive(Deserialize)]
struct Ask {
    run: Option<String>,
    turn: Option<String>,
}

/// One conversation of the list.
struct Row {
    href: String,
    began: String,
    /// How many turns, where they were counted.
    turns: Option<String>,
    /// How many of them are marked.
    marked: String,
    /// The open one's turns.
    open: Option<Vec<TurnRow>>,
}

struct TurnRow {
    href: String,
    at: String,
    label: String,
    note: Option<String>,
    /// The marks in force on it, whoever made them.
    marks: String,
    here: bool,
}

/// The open turn.
struct Open {
    heading: String,
    turn: TurnView,
    standing: Standing,
}

#[derive(Template)]
#[template(path = "analysis.html")]
struct AnalysisPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    agent: String,
    agent_id: String,
    rows: Vec<Row>,
    older: Option<String>,
    newer: Option<String>,
    open: Option<Open>,
    /// Why no turn is drawn, or why some of the page is missing.
    said: Vec<String>,
    go: Go,
    /// The right column, where a turn is open.
    side: Option<Side>,
    swapped: bool,
}

/// The marks beside the open turn, as the page and a press draw them.
#[derive(Template)]
#[template(path = "analysis_marks.html")]
struct Side {
    to: String,
    run: String,
    turn: String,
    marks: MarksView,
    /// What the list says of the open turn, and of its conversation.
    here: String,
    marked: String,
    /// Drawn alone, in the place of the one that stands.
    swapped: bool,
}

fn marked_words(turns: usize) -> String {
    match turns {
        0 => String::new(),
        n => format!("{n} marked"),
    }
}

fn address(agent: &str, run: &str, turn: Option<&str>) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", run)
        .extend_pairs(turn.map(|turn| ("turn", turn)))
        .finish();
    format!("/workbench/analysis/{agent}?{query}")
}

/// "28 Dec, 16:39", with its year where that is not this one.
fn began(at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
    match at {
        None => "At a time the trace does not say".to_owned(),
        Some(at) if at.year() == now.year() => at.format("%-d %b, %H:%M").to_string(),
        Some(at) => at.format("%-d %b %Y, %H:%M").to_string(),
    }
}

pub(super) fn wall(ms: Option<i64>) -> Option<DateTime<Utc>> {
    ms.and_then(DateTime::from_timestamp_millis)
}

async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    ask: Ask,
) -> Response {
    let (session, id, _) = match readable(&store, &seams.policy, &headers, &agent).await {
        Ok(read) => read,
        Err(answer) => return answer,
    };
    let place = deadline::before(seams.pages.acquire(), Instant::now() + WAITS).await;
    let Ok(_place) = place else {
        return no_place();
    };
    whole_page(store, seams, session, id, ask, None).await
}

fn no_place() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, Failed::Busy.said()).into_response()
}

/// **A press runs to its end once it began**, though the person has gone on
/// to another page and nobody waits for its answer.
async fn begun(
    store: Store,
    seams: Seams,
    headers: HeaderMap,
    agent: String,
    form: Result<Form<HashMap<String, String>>, FormRejection>,
) -> Result<Response, Response> {
    let Form(form) = form.map_err(FormRejection::into_response)?;
    let press = async move { mark(store, &seams, headers, agent, form).await };
    match tokio::spawn(press).await {
        Ok(done) => done,
        Err(_) => Err(fault(anyhow::anyhow!("the task of a press ended early"))),
    }
}

/// **An answer that draws no marks, put in the column's own line for it**, as
/// text: in the column's place it would take the words that were typed. One
/// that is a page of its own, or that the browser would not draw, is said in
/// a sentence.
fn beside(refused: Response) -> Response {
    let said = match refused.status() {
        StatusCode::UNAUTHORIZED => Some((
            StatusCode::UNAUTHORIZED,
            "You are signed out, so this is not saved. Sign in again in another window, and then press again: what you typed still stands here.",
        )),
        StatusCode::PAYLOAD_TOO_LARGE => Some((
            StatusCode::CONFLICT,
            "These words are too long, so nothing is saved. Shorten them, and press again.",
        )),
        StatusCode::INTERNAL_SERVER_ERROR => Some((
            StatusCode::SERVICE_UNAVAILABLE,
            "Weaver Web failed at this, so it may not be saved. Its own log says why: ask who keeps the server.",
        )),
        _ => None,
    };
    let mut refused = said.map_or(refused, |said| said.into_response());
    let headers = refused.headers_mut();
    headers.insert("hx-retarget", HeaderValue::from_static("#look-said"));
    headers.insert("hx-reswap", HeaderValue::from_static("textContent"));
    refused
}

/// **A press beside a turn** (Spec 6.7), by whoever may read it. Answered
/// with the marks alone where the page's own script asked, and else with the
/// whole page. An `Err` draws no marks.
async fn mark(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    form: HashMap<String, String>,
) -> Result<Response, Response> {
    let (session, id, _) = readable(&store, &seams.policy, &headers, &agent).await?;
    let (Some(run), Some(turn)) = (form.get("run"), form.get("turn")) else {
        return Err((StatusCode::BAD_REQUEST, "the form names no turn").into_response());
    };
    let place = deadline::before(seams.pages.acquire(), Instant::now() + WAITS).await;
    let Ok(_place) = place else {
        return Err(no_place());
    };
    let found = conversations::called(&store, &id, std::slice::from_ref(run)).await;
    let conversation = found.map_err(fault)?.pop();
    let conversation =
        conversation.ok_or_else(|| (StatusCode::NOT_FOUND, NOT_KEPT).into_response())?;
    let kinds = seams
        .program
        .mark_kinds()
        .await
        .map_err(|failed| (StatusCode::SERVICE_UNAVAILABLE, failed.said()).into_response())?;
    let done = press(seams, &id, &conversation, turn, &session, &kinds, &form).await;
    let Some((status, pressed)) = done else {
        return Err((StatusCode::BAD_REQUEST, "the form names no mark there is").into_response());
    };
    if !headers.contains_key("hx-request") {
        let ask = Ask {
            run: Some(run.clone()),
            turn: Some(turn.clone()),
        };
        return Ok(whole_page(store, seams, session, id, ask, Some((status, pressed))).await);
    }
    let open = Some((&conversation, turn.as_str()));
    let Beside { judged, list, plan } = marks_of(&store, seams, &id, &kinds, open).await;
    let mut side = Side::of(&id, run, turn, &list);
    side.marks = drawn(&kinds, judged, turn, &session, None, pressed);
    side.marks.plan = plan;
    side.swapped = true;
    Ok(answered(status, side.render()))
}

fn answered(status: StatusCode, html: askama::Result<String>) -> Response {
    match html {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(anyhow::Error::new(e)),
    }
}

impl Side {
    /// The column with nothing in it yet.
    fn of(id: &AgentId, run: &str, turn: &str, list: &Marked) -> Side {
        Side {
            to: format!("/workbench/analysis/{}/mark", id.as_str()),
            run: run.to_owned(),
            turn: turn.to_owned(),
            marks: MarksView::default(),
            here: list.on(run, turn).unwrap_or_default(),
            marked: marked_words(list.marked(run)),
            swapped: false,
        }
    }
}

/// The marks as they stand beside a turn, or why they cannot be read.
fn drawn(
    kinds: &[MarkKind],
    judged: Result<Vec<Judged>, Failed>,
    turn: &str,
    person: &Session,
    none: Option<String>,
    pressed: Pressed,
) -> MarksView {
    match judged {
        Ok(judged) => MarksView::of(kinds, &judged, turn, &person.person_id, none, pressed),
        Err(failed) => MarksView::failed(kinds, &failed, pressed),
    }
}

/// **What the marks file says beside the open turn**: the marks of its
/// conversation, held to the trace; what the list says of every one, by the
/// file alone; and the plan of a replay, where the turn is marked so. A list
/// without marks says nothing of them: the column says why.
struct Beside {
    judged: Result<Vec<Judged>, Failed>,
    list: Marked,
    plan: Option<String>,
}

impl Beside {
    fn failed(failed: Failed) -> Beside {
        Beside {
            judged: Err(failed),
            list: Marked::default(),
            plan: None,
        }
    }
}

async fn marks_of(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    kinds: &[MarkKind],
    open: Option<(&Conversation, &str)>,
) -> Beside {
    let file = deadline::before(seams.marks.read(id), Instant::now() + WAITS).await;
    let file = match file {
        Ok(Ok(file)) => file,
        Err(_) => return Beside::failed(Failed::Busy),
        Ok(Err(e)) => {
            tracing::error!("an agent's marks could not be read: {}", e.kind());
            return Beside::failed(Failed::NoMarks);
        }
    };
    let list = every(seams, file.path()).await;
    let list = list.map_or(Marked::default(), |all| Marked::of(kinds, &all));
    let Some((conversation, turn)) = open else {
        return Beside {
            judged: Ok(Vec::new()),
            list,
            plan: None,
        };
    };
    let judged = judged_of(seams, id, conversation, file.path()).await;
    let plan = match &judged {
        Ok(judged) => planned(store, seams, id, conversation, turn, file.path(), judged).await,
        Err(_) => None,
    };
    Beside { judged, list, plan }
}

/// **How many turns of `run` are marked**, by whomever, or why that is not
/// known. The marks file alone says it, and an agent without a mark needs no
/// program.
pub(super) async fn turns_marked(seams: &Seams, id: &AgentId, run: &str) -> Result<usize, Failed> {
    let file = deadline::before(seams.marks.read(id), Instant::now() + WAITS).await;
    let broke = |e: std::io::Error| {
        tracing::error!("an agent's marks could not be read: {}", e.kind());
        Failed::NoMarks
    };
    let file = file.map_err(|_| Failed::Busy)?.map_err(broke)?;
    let held = tokio::fs::metadata(file.path()).await.map_err(broke)?;
    if held.len() == 0 {
        return Ok(0);
    }
    let all = every(seams, file.path()).await?;
    let turns = all.iter().filter(|j| j.stands() && j.mark.run == run);
    let turns: HashSet<&str> = turns.map(|j| j.mark.turn.as_str()).collect();
    Ok(turns.len())
}

/// The page, with what a press left to say.
async fn whole_page(
    store: Store,
    seams: &Seams,
    session: Session,
    id: AgentId,
    ask: Ask,
    pressed: Option<(StatusCode, Pressed)>,
) -> Response {
    let agent = id.as_str().to_owned();
    let read = async {
        let row = store
            .agent(&id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
        let drawn = draw(&store, seams, &id, &ask, &session, pressed).await?;
        Ok::<_, anyhow::Error>((row, admin, chrome, drawn))
    };
    let (row, admin, chrome, drawn) = match read.await {
        Ok(read) => read,
        Err(e) => return fault(e),
    };
    let page = AnalysisPage {
        here: if admin { "workbench" } else { "agents" },
        who: session.name,
        admin,
        chrome,
        agent: row.name,
        agent_id: agent,
        rows: drawn.rows,
        older: drawn.older,
        newer: drawn.newer,
        open: drawn.open,
        said: drawn.said,
        go: drawn.go,
        side: drawn.side,
        swapped: false,
    };
    answered(drawn.status, page.render())
}

/// What the page draws beside its frame.
struct Drawn {
    status: StatusCode,
    rows: Vec<Row>,
    older: Option<String>,
    newer: Option<String>,
    open: Option<Open>,
    said: Vec<String>,
    go: Go,
    side: Option<Side>,
}

/// **The main button where there is no turn to go to**, with its reason.
fn no_next(why: &str) -> Go {
    Go::Held {
        words: NEXT,
        why: why.to_owned(),
    }
}
const NEXT: &str = "Next turn";

async fn draw(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    ask: &Ask,
    person: &Session,
    pressed: Option<(StatusCode, Pressed)>,
) -> anyhow::Result<Drawn> {
    let agent = id.as_str();
    let held = conversations::listed(store, id, ask.run.as_deref()).await?;
    let (mut status, asked, listed) = match held {
        Some(listed) => (StatusCode::OK, true, listed),
        // The newest page beside the word that the one asked for is not kept.
        None => {
            let newest = conversations::listed(store, id, None).await?;
            let newest = newest.ok_or_else(|| anyhow::anyhow!("the newest page is always one"))?;
            (StatusCode::NOT_FOUND, false, newest)
        }
    };
    let Listed {
        conversations,
        older,
        newer,
    } = listed;
    let open = match (&ask.run, asked) {
        (Some(run), true) => conversations.iter().find(|c| c.run == *run),
        (None, true) => conversations.first(),
        (_, false) => None,
    };
    let mut said = Vec::new();
    let read = async {
        // Asked first: a program that does not know this ask is too old for
        // the page (Spec 7.14).
        let kinds = seams.program.mark_kinds().await?;
        let of_run = read_turns(seams, id, &conversations, open).await?;
        Ok((kinds, of_run))
    };
    let (kinds, mut of_run) = match read.await {
        Ok(read) => read,
        Err(failed) => {
            let failed: Failed = failed;
            said.push(failed.said());
            Default::default()
        }
    };
    let counts: HashMap<String, usize> = of_run
        .iter()
        .map(|(run, turns)| (run.clone(), turns.len()))
        .collect();
    let turns = open.and_then(|c| of_run.remove(&c.run));
    drop(of_run);
    let mut place = None;
    match (open, &turns) {
        (None, _) if !asked => said.push(NOT_KEPT.to_owned()),
        (None, _) => said.push(NO_CONVERSATION.to_owned()),
        // The failure is said already.
        (Some(_), None) if !said.is_empty() => {}
        (Some(_), None) => said.push(NO_TURN.to_owned()),
        (Some(_), Some(turns)) => {
            place = match &ask.turn {
                Some(turn) => turns.iter().position(|t| t.turn == *turn),
                None => (!turns.is_empty()).then_some(0),
            };
            if place.is_none() {
                let empty = turns.is_empty();
                said.push(if empty { NO_TURN } else { NOT_ITS_TURN }.to_owned());
            }
        }
    }
    let now = Utc::now();
    let picked = turns.as_ref().zip(place);
    let picked = picked.map(|(turns, place)| turns[place].turn.as_str());
    let Beside { judged, list, plan } = match kinds.is_empty() {
        true => Beside {
            judged: Ok(Vec::new()),
            list: Marked::default(),
            plan: None,
        },
        false => marks_of(store, seams, id, &kinds, open.zip(picked)).await,
    };
    let mut side = None;
    let mut opened = None;
    if let (Some(conversation), Some(turns), Some(place)) = (open, &turns, place) {
        let turn = &turns[place];
        let mut beside = Side::of(id, &conversation.run, &turn.turn, &list);
        let pressed = pressed.map_or(Pressed::default(), |(of_press, pressed)| {
            status = of_press;
            pressed
        });
        beside.marks = drawn(&kinds, judged, &turn.turn, person, turn.no_mark(), pressed);
        beside.marks.plan = plan;
        side = Some(beside);
        match read_turn(store, seams, id, conversation, &turn.turn).await? {
            Ok((standing, exchange)) => {
                let ran = conversation.ran(&seams.trace_store, id, &turn.turn).await;
                opened = Some(Open {
                    heading: match wall(turn.started_wall_ms) {
                        Some(at) => at.format("%-d %B %Y, %H:%M UTC").to_string(),
                        None => "A turn with no time".to_owned(),
                    },
                    turn: exchange.view(ran),
                    standing,
                });
            }
            Err(failed) => said.push(failed.said()),
        }
    }
    let at = open.and_then(|o| conversations.iter().position(|c| c.run == o.run));
    let next = turns
        .as_ref()
        .zip(place)
        .and_then(|(turns, place)| turns.get(place + 1));
    // Past its last turn the next conversation of the list that holds one.
    let after = || {
        let rest = conversations.iter().skip(at? + 1);
        rest.clone()
            .find(|c| counts.get(&c.run).is_none_or(|n| *n > 0))
    };
    let go = match (open, next) {
        (Some(open), Some(next)) => Go::Link {
            words: NEXT,
            href: address(agent, &open.run, Some(&next.turn)),
        },
        // At the page's end the first conversation of the page after it.
        (Some(_), None) => match after().map(|c| &c.run).or(older.as_ref()) {
            Some(next) => Go::Link {
                words: "Next conversation",
                href: address(agent, next, None),
            },
            None if turns.is_none() => no_next("Its turns could not be read."),
            None => no_next("This is the last turn of the list."),
        },
        (None, _) => no_next("There is no turn here."),
    };
    let rows = conversations.iter().map(|c| Row {
        href: address(agent, &c.run, None),
        began: began(c.began, now),
        turns: counts.get(&c.run).map(|n| match n {
            1 => "1 turn".to_owned(),
            n => format!("{n} turns"),
        }),
        marked: marked_words(list.marked(&c.run)),
        open: (open.is_some_and(|o| o.run == c.run)).then(|| {
            let each = turns.iter().flatten().enumerate();
            each.map(|(n, t)| TurnRow {
                href: address(agent, &c.run, Some(&t.turn)),
                at: wall(t.started_wall_ms)
                    .map_or(String::new(), |at| at.format("%H:%M").to_string()),
                label: t.label(),
                note: t.ended_so(),
                marks: list.on(&c.run, &t.turn).unwrap_or_default(),
                here: place == Some(n),
            })
            .collect()
        }),
    });
    Ok(Drawn {
        status,
        rows: rows.collect(),
        older: older.map(|run| address(agent, &run, None)),
        newer: newer.then(|| format!("/workbench/analysis/{agent}")),
        open: opened,
        said,
        go,
        side,
    })
}

/// **The turns of the list's conversations, by their run**: in one ask of
/// those that fit [`COUNTED`], the open one always among them. Where that is
/// refused, by a trace of an older one that the program cannot read, or
/// passes a bound, the open one is asked alone and the others stand without
/// their count.
async fn read_turns(
    seams: &Seams,
    id: &AgentId,
    conversations: &[Conversation],
    open: Option<&Conversation>,
) -> Result<HashMap<String, Vec<Exchange>>, Failed> {
    let mut left = COUNTED.saturating_sub(open.map_or(0, |c| c.committed));
    let of_page = conversations.iter().filter(|c| {
        let is_open = open.is_some_and(|o| o.run == c.run);
        let fits = is_open || c.committed <= left;
        if fits && !is_open {
            left -= c.committed;
        }
        fits
    });
    // The program reads a run after the run that landed before it.
    let mut of_page: Vec<&Conversation> = of_page.collect();
    of_page.reverse();
    if of_page.is_empty() {
        return Ok(HashMap::new());
    }
    let brief = async |of: &[&Conversation]| {
        let records: Vec<Record> = of
            .iter()
            .map(|c| c.record(&seams.trace_store, id))
            .collect();
        let answer = seams.program.ask_of(&["chat"], records, &["--brief"], None);
        answer.await
    };
    let answer = match (brief(&of_page).await, open) {
        (Err(Failed::Refused { .. } | Failed::Unread | Failed::PastBounds), Some(open))
            if of_page.len() > 1 =>
        {
            of_page = vec![open];
            brief(&of_page).await?
        }
        (answer, _) => answer?,
    };
    let mut turns: HashMap<String, Vec<Exchange>> = of_page
        .iter()
        .map(|c| (c.run.clone(), Vec::new()))
        .collect();
    for exchange in answer.of::<Exchange>("exchange")? {
        if let Some(of_run) = turns.get_mut(&exchange.run) {
            of_run.push(exchange);
        }
    }
    Ok(turns)
}

/// **One turn whole, and what its conversation opened under.** The words of
/// the standing instructions may stand in an earlier run, which the program
/// then names: it is asked once more with those runs beside this one.
async fn read_turn(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
) -> anyhow::Result<Result<(Standing, Exchange), Failed>> {
    let options = ["--run", &conversation.run, "--turn", turn, "--unsure"];
    let asked = async |of: Vec<&Conversation>| {
        let records = of.iter().map(|c| c.record(&seams.trace_store, id));
        let records = records.collect();
        let answer = seams.program.ask_of(&["chat"], records, &options, None);
        answer.await.and_then(|answer| one_turn(&answer))
    };
    let (run, exchange) = match asked(vec![conversation]).await {
        Ok(read) => read,
        Err(failed) => return Ok(Err(failed)),
    };
    if run.runs_not_held.is_empty() {
        return Ok(Ok((run.instructions(), exchange)));
    }
    let beside = conversations::called(store, id, &run.runs_not_held).await?;
    if beside.is_empty() {
        return Ok(Ok((run.instructions(), exchange)));
    }
    let of = beside.iter().chain([conversation]).collect();
    // The turn itself is read already, so a failure here costs the
    // instructions alone.
    Ok(Ok(match asked(of).await {
        Ok((run, exchange)) => (run.instructions(), exchange),
        Err(failed) => {
            let standing = Standing {
                missing: Some(failed.said()),
                ..run.instructions()
            };
            (standing, exchange)
        }
    }))
}

fn one_turn(answer: &Answer) -> Result<(RunLine, Exchange), Failed> {
    let run = answer.of::<RunLine>("run")?.pop();
    let exchange = answer.of::<Exchange>("exchange")?.pop();
    run.zip(exchange).ok_or_else(|| {
        let how = "its answer lacks the turn it was asked for";
        tracing::error!("the analysis program failed: {how}");
        Failed::Broke(how.to_owned())
    })
}
