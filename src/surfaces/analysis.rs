//! conforms: web-the-analysis-tab-shows-what-the-program-says
//!
//! **The Analysis tab** (Spec 6.7): on the left an agent's conversations and
//! the turns of the open one, in the middle the open turn as a talk, for
//! every person holding a live grant on the agent. Everything said of a turn
//! is the analysis program's ([`crate::analysis`]), drawn as plain text; the
//! list alone is the catalog's ([`crate::conversations`]).
//!
//! **On the right are the marks** ([`super::analysis_marks`]), which a press
//! makes ([`super::analysis_press`]), and below them the box that replays the
//! turn or takes it anew ([`super::analysis_fork_box`]). The page asks the agent
//! nothing before a press there, so it works for an agent that is unloaded,
//! away or retired.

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

use super::analysis_fork::{self, Forked};
use super::analysis_fork_box::{self, Has, Here, Of, Refused};
use super::analysis_marks::{Judged, Listed as Marked, MarksView, Pressed};
use super::analysis_press::{every, judged_of, press};
use super::analysis_turn::{Act, Exchange, RunLine, Standing, TurnView};
use super::gate::{Policy, Session};
use super::reading::{fault, readable};
use super::setup::workbench::Go;
use crate::analysis::{Answer, Failed, MarkKind, Program, Record};
use crate::conversations::{self, COUNTED, Conversation, Fork, Listed, Ran};
use crate::deadline;
use crate::link::listener::Listener;
use crate::marks::Marks;
use crate::replay_ask::Replays;
use crate::store::catch::{Looked, RunRow};
use crate::store::program_messages::EITHER;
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
const NO_TURN: &str = "The trace holds no turn of this conversation.";
/// Below the list, where one that is not open has marks, or where no mark
/// could be held to a trace.
const UNCHECKED: &str = "Only the marks of the open conversation are checked against its trace.";
const OTHERS_UNREAD: &str = "The marks of the other conversations could not be read, so this list does not say which of them have any.";
const NONE_READ: &str =
    "The marks could not be read, so this list does not say which conversations have any.";
const NONE_CHECKED: &str = "The marks in this list are not checked against their traces.";
const NOT_ITS_TURN: &str = "This conversation holds no such turn.";

/// The template's own filter: a text of the trace made plain.
pub(super) mod filters {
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
    pub(crate) replays: Replays,
    pub(crate) results: super::analysis_replayed::Results,
    pub(super) games: crate::benchmarks::Games,
    /// The map of HeroBench, where the operator gave one.
    pub(super) game_map: Option<Arc<super::benchmark_board::Map>>,
    pub(super) pages: Arc<Semaphore>,
    /// The link's server half, which says what an agent's appliance takes.
    /// [`routes`] gives it.
    asker: Option<Listener>,
}

impl Seams {
    /// The link's server half, where the page has one.
    pub(super) fn asker(&self) -> Option<&Listener> {
        self.asker.as_ref()
    }

    pub fn new(policy: Policy, program: Program, trace_store: PathBuf, marks: Marks) -> Seams {
        Seams {
            policy,
            program,
            trace_store,
            marks,
            replays: Replays::default(),
            results: Default::default(),
            games: Default::default(),
            game_map: None,
            pages: Arc::new(Semaphore::new(PAGES)),
            asker: None,
        }
    }

    /// The same, with the map of the game that `file` holds.
    pub fn with_map(mut self, file: Option<&std::path::Path>) -> anyhow::Result<Seams> {
        let map = file.map(super::benchmark_board::Map::read).transpose()?;
        self.game_map = map.map(Arc::new);
        Ok(self)
    }
}

/// The most that a press sends: the words of a mark twice, as typed and as
/// drawn, each letter written as nine at the worst.
const FORM_MOST: usize = 1024 * 1024;

pub fn routes(seams: Seams, asker: Listener) -> Router<Store> {
    let seams = Seams {
        asker: Some(asker.clone()),
        ..seams
    };
    let marking = seams.clone();
    super::analysis_replaying::routes(seams.clone(), asker.clone())
        .merge(super::analysis_fork_box::routes(seams.clone(), asker))
        .merge(super::analysis_home::routes(seams.clone()))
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
pub(super) struct Ask {
    pub run: Option<String>,
    pub turn: Option<String>,
}

/// **What a press left to say on the whole page**, with the page's status.
pub(super) enum Left {
    Nothing,
    Mark(StatusCode, Pressed),
    Fork(StatusCode, Refused),
}

/// One conversation of the list.
struct Row {
    href: String,
    began: String,
    /// How many turns, where they were counted.
    turns: Option<String>,
    /// How many of them are marked.
    marked: String,
    /// The open one's turns, and its replays.
    open: Option<(Vec<TurnRow>, Vec<String>)>,
}

pub(super) struct TurnRow {
    pub href: String,
    pub at: String,
    pub label: String,
    pub note: Option<String>,
    /// The marks in force on it, whoever made them.
    pub marks: String,
    pub here: bool,
    /// It is a turn of a fork, which stands under the turn that it left.
    pub fork: bool,
    /// It is the first of the fork that stands on the agent, whose row is
    /// drawn again while that moves.
    pub stands: bool,
}

/// **A turn that is drawn**: the open one, or it and the fork that left it.
pub(super) struct Pane {
    /// Which of the two it is.
    pub side: Option<String>,
    pub turn: TurnView,
    pub standing: Standing,
    /// It is the fork's, beside the turn that it left.
    pub new: bool,
    /// What stands here while there is no turn to draw.
    pub waits: Option<&'static str>,
}

impl Pane {
    /// The fork's side, with nothing in it yet.
    pub fn new(side: String) -> Pane {
        Pane {
            side: Some(side),
            turn: TurnView::default(),
            standing: Standing::default(),
            new: true,
            waits: None,
        }
    }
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
    heading: Option<String>,
    panes: Vec<Pane>,
    /// Why no turn is drawn, or why some of the page is missing.
    said: Vec<String>,
    unchecked: Option<&'static str>,
    go: Go,
    /// The marks, where a turn is open, and the box below them.
    side: Option<Side>,
    fork: String,
    foot: String,
    /// The places of a fork's talk in the middle column.
    on: String,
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

pub(super) fn address(agent: &str, run: &str, turn: Option<&str>) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", run)
        .extend_pairs(turn.map(|turn| ("turn", turn)))
        .finish();
    format!("/workbench/analysis/{agent}?{query}")
}

/// "28 Dec, 16:39", with its year where that is not this one.
pub(super) fn began(at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> String {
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
    whole_page(store, seams, session, id, ask, Left::Nothing).await
}

pub(super) fn no_place() -> Response {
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
    // A fork's own turns take marks as any other's.
    let (conversation, of) = match found.map_err(fault)?.pop() {
        Some(conversation) => (Some(conversation), None),
        None => match conversations::fork_called(&store, &id, run).await {
            Ok(Some(fork)) if !fork.owns(turn) => {
                return Err((StatusCode::NOT_FOUND, NOT_ITS_TURN).into_response());
            }
            Ok(fork) => fork.map(|fork| (fork.trace, fork.of)).unzip(),
            Err(e) => return Err(fault(e)),
        },
    };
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
        let left = Left::Mark(status, pressed);
        return Ok(whole_page(store, seams, session, id, ask, left).await);
    }
    // The marks of the conversation that a fork left are held to its trace too,
    // as the whole page holds them.
    let left = match of.as_ref().map(std::slice::from_ref) {
        Some(of) => conversations::called(&store, &id, of).await,
        None => Ok(Vec::new()),
    };
    let left = left.map_err(fault)?;
    let open: Vec<&Conversation> = std::iter::once(&conversation).chain(&left).collect();
    let Beside { judged, list, .. } = marks_of(seams, &id, &kinds, &open).await;
    let mut side = Side::of(&id, run, turn, &list);
    if let Some(of) = &of {
        side.marked = marked_words(list.marked(of));
    }
    side.marks = drawn(&kinds, judged, turn, &session, None, pressed);
    side.swapped = true;
    Ok(answered(status, side.render()))
}

fn answered(status: StatusCode, html: askama::Result<String>) -> Response {
    match html {
        Ok(html) => (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(anyhow::Error::new(e)),
    }
}

/// The tab at the turn, where the agent's appliance takes a replay and the box
/// below the marks can so be used.
pub(super) fn replay(seams: &Seams, id: &AgentId, run: &str, turn: &str) -> Option<String> {
    let none = super::analysis_replay::not_offered(seams.asker()?, id);
    none.is_none()
        .then(|| address(id.as_str(), run, Some(turn)))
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
/// conversation, held to the trace, and what the list says of every one, by
/// the file alone but for those that are open.
struct Beside {
    judged: Result<Vec<Judged>, Failed>,
    list: Marked,
    /// Whether the file alone could not be read, so that `list` holds none
    /// but the open conversation's.
    unread: bool,
    /// Whether `list` holds the marks of what is open to its trace.
    held: bool,
}

impl Beside {
    fn failed(failed: Failed) -> Beside {
        Beside {
            judged: Err(failed),
            list: Marked::default(),
            unread: true,
            held: false,
        }
    }
}

/// `open` begins with the one whose turn is open, and holds the conversation
/// that it left where that is a fork.
async fn marks_of(
    seams: &Seams,
    id: &AgentId,
    kinds: &[MarkKind],
    open: &[&Conversation],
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
    let all = every(seams, file.path()).await;
    let unread = all.is_err();
    let all = all.unwrap_or_default();
    let Some((conversation, others)) = open.split_first() else {
        return Beside {
            judged: Ok(Vec::new()),
            list: Marked::of(kinds, all.iter()),
            unread,
            held: false,
        };
    };
    let judged = judged_of(seams, id, conversation, file.path()).await;
    let mut held = judged.is_ok();
    // What is open is held to its trace, and the others are as the file alone
    // tells them.
    let mut told: HashMap<&str, Vec<Judged>> = HashMap::new();
    for one in others {
        match judged_of(seams, id, one, file.path()).await {
            Ok(judged) => drop(told.insert(&one.run, judged)),
            Err(_) => held = false,
        }
    }
    let of_open = judged.iter().flatten().chain(told.values().flatten());
    let whole = |run: &str| told.contains_key(run) || judged.is_ok() && conversation.run == run;
    let rest = all.iter().filter(|j| !whole(&j.mark.run));
    let list = Marked::of(kinds, rest.chain(of_open));
    Beside {
        held,
        judged,
        list,
        unread,
    }
}

/// **How many turns of `runs` are marked**, by whomever, or why that is not
/// known. The marks file alone says it, and an agent without a mark needs no
/// program.
pub(super) async fn turns_marked(
    seams: &Seams,
    id: &AgentId,
    runs: &[&str],
) -> Result<usize, Failed> {
    let read = async {
        let file = seams.marks.read(id).await?;
        let held = tokio::fs::metadata(file.path()).await?;
        Ok((file, held.len()))
    };
    let read = deadline::before(read, Instant::now() + WAITS).await;
    let read = read.map_err(|_| Failed::Busy)?;
    let (file, held) = read.map_err(|e: std::io::Error| {
        tracing::error!("an agent's marks could not be read: {}", e.kind());
        Failed::NoMarks
    })?;
    if held == 0 {
        return Ok(0);
    }
    let all = every(seams, file.path()).await?;
    let turns = all
        .iter()
        .filter(|j| j.stands() && runs.contains(&j.mark.run.as_str()));
    let turns: HashSet<_> = turns.map(|j| (&j.mark.run, &j.mark.turn)).collect();
    Ok(turns.len())
}

/// The conversations that [`stand_under`] looks among.
const LOOKED: i64 = 200;

/// **The later conversations that need a trace that is to go.**
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Later {
    /// Their names, the oldest first.
    pub names: Vec<String>,
    /// Whether some were not looked at, past a bound.
    pub unread: bool,
}

/// **Which later conversations stand under instructions whose words stand in
/// `gone`** (Spec 7.13), by the program's own word: the first `identity` recall
/// of a run names the runs whose words it opened under, and a replay asks for
/// just those. The program's `runs_not_held` would not do: it is silent where
/// another run handed over holds the same words. The newest are looked at first,
/// up to [`COUNTED`] bytes. With no program here nothing can be replayed at all,
/// so there is nothing to say.
///
/// `looked` takes all that this was read from, so that the drop sees what began
/// since: also where the program gives no answer, which the person is told, and
/// where there is none here, which nobody is told.
pub(super) async fn stand_under(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    gone: &[(i32, RunRow)],
    looked: &mut Option<Looked>,
) -> Result<Later, Failed> {
    #[derive(Deserialize)]
    struct OfRun {
        run: String,
    }
    #[derive(Deserialize)]
    struct Between {
        run: String,
        step: Step,
    }
    #[derive(Deserialize)]
    struct Step {
        kind: String,
        ask: Option<Ask>,
        #[serde(default)]
        returned: Vec<Named>,
    }
    #[derive(Deserialize)]
    struct Ask {
        verb: Option<String>,
    }
    #[derive(Deserialize)]
    struct Named {
        run: Option<String>,
    }
    impl Step {
        fn opens(&self) -> bool {
            let verb = self.ask.as_ref().and_then(|ask| ask.verb.as_deref());
            self.kind == "recall" && verb == Some("identity")
        }
    }
    let of = |(place, row): &(i32, RunRow)| (*place, row.run_n);
    let Some(oldest) = gone.iter().map(of).min() else {
        return Ok(Later::default());
    };
    let goes: HashSet<_> = gone.iter().map(of).collect();
    let rows = store.runs_newest(id, None, LOOKED).await.map_err(|e| {
        tracing::error!("the later conversations could not be read: {e:#}");
        Failed::Unread
    })?;
    let whole = rows.len() < LOOKED as usize || rows.last().is_some_and(|row| of(row) <= oldest);
    let after = rows.last().filter(|_| !whole).map_or(oldest, of);
    let mut seen = Looked {
        after,
        runs: goes.iter().map(|run| (*run, None)).collect(),
    };
    let (mut left, mut later) = (COUNTED, Later::default());
    later.unread = !whole;
    let mut stay = Vec::new();
    for row in rows.into_iter().filter(|row| of(row) > oldest) {
        if goes.contains(&of(&row)) {
            continue;
        }
        let (at, last_n) = (of(&row), row.1.last_n);
        // One that the program is not asked of may say it yet.
        seen.runs.insert(at, Some(last_n));
        match Conversation::of(row.1) {
            Some(c) if c.committed <= left => {
                left -= c.committed;
                stay.push((at, c));
            }
            Some(_) => {
                later.unread = true;
                // The person is told that it was not looked at.
                seen.runs.insert(at, None);
            }
            None => {}
        }
    }
    if stay.is_empty() {
        *looked = Some(seen);
        return Ok(later);
    }
    let mut unanswered = seen.clone();
    let of_stay = stay.iter().map(|(at, _)| (*at, None));
    unanswered.runs.extend(of_stay);
    *looked = Some(unanswered);
    // The program reads a run after the run that landed before it.
    let records = stay
        .iter()
        .rev()
        .map(|(_, c)| c.record(&seams.trace_store, id));
    let asked = seams
        .program
        .ask_of(&["chat"], records.collect(), &["--brief"], None);
    let answer = match asked.await {
        Err(Failed::NotHere) => return Ok(Later::default()),
        answer => answer?,
    };
    let between = answer.of::<Between>("between")?;
    let turns = answer.of::<OfRun>("exchange")?;
    let mut settled: HashSet<String> = turns.into_iter().map(|turn| turn.run).collect();
    let names: HashSet<&str> = gone
        .iter()
        .filter_map(|(_, row)| row.run_id.as_deref())
        .collect();
    let needs = |step: &Step| {
        let mut runs = step
            .returned
            .iter()
            .filter_map(|named| named.run.as_deref());
        runs.any(|run| names.contains(run))
    };
    let mut opened = HashSet::new();
    for line in between.into_iter().filter(|line| line.step.opens()) {
        if opened.insert(line.run.clone()) && needs(&line.step) {
            later.names.push(line.run);
        }
    }
    settled.extend(opened);
    for (at, _) in stay.iter().filter(|(_, c)| settled.contains(&c.run)) {
        seen.runs.insert(*at, None);
    }
    *looked = Some(seen);
    Ok(later)
}

/// **The marks of the agent's turns by the file alone**, not held to a trace.
/// An agent without a mark needs no program.
pub(super) async fn marks_listed(seams: &Seams, id: &AgentId) -> Result<Marked, Failed> {
    let file = deadline::before(seams.marks.read(id), Instant::now() + WAITS).await;
    let file = file.map_err(|_| Failed::Busy)?.map_err(|e| {
        tracing::error!("an agent's marks could not be read: {}", e.kind());
        Failed::NoMarks
    })?;
    if tokio::fs::metadata(file.path())
        .await
        .is_ok_and(|held| held.len() == 0)
    {
        return Ok(Marked::default());
    }
    let all = every(seams, file.path()).await?;
    let kinds = seams.program.mark_kinds().await?;
    Ok(Marked::of(&kinds, all.iter()))
}

/// The page, with what a press left to say.
pub(super) async fn whole_page(
    store: Store,
    seams: &Seams,
    session: Session,
    id: AgentId,
    ask: Ask,
    left: Left,
) -> Response {
    let agent = id.as_str().to_owned();
    let read = async {
        let row = store
            .agent(&id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("an agent with a grant has no row"))?;
        let admin = store.is_admin(&session.person_id).await?;
        let chrome = super::Chrome::for_agent(&store, &session.person_id, &agent).await?;
        let drawn = draw(&store, seams, &id, &ask, &session, left).await?;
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
        heading: drawn.heading,
        panes: drawn.panes,
        said: drawn.said,
        unchecked: drawn.unchecked,
        go: drawn.go,
        side: drawn.side,
        fork: drawn.fork,
        foot: drawn.foot,
        on: drawn.on,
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
    heading: Option<String>,
    panes: Vec<Pane>,
    said: Vec<String>,
    unchecked: Option<&'static str>,
    go: Go,
    side: Option<Side>,
    fork: String,
    foot: String,
    on: String,
}

/// **The way on where there is no turn to go to**, with its reason.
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
    left: Left,
) -> anyhow::Result<Drawn> {
    let agent = id.as_str();
    // **A fork stands under the conversation that it left**, so that is what
    // its address opens the list on.
    let fork = match &ask.run {
        Some(run) => conversations::fork_called(store, id, run).await?,
        None => None,
    };
    let of_ask = fork.as_ref().map(|fork| fork.of.clone());
    let of_ask = of_ask.or(ask.run.clone());
    let held = conversations::listed(store, id, of_ask.as_deref()).await?;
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
    let open = match (&of_ask, asked) {
        (Some(run), true) => conversations.iter().find(|c| c.run == *run),
        (None, true) => conversations.first(),
        (_, false) => None,
    };
    let forks = match open {
        Some(open) => analysis_fork::under(store, id, open, fork).await?,
        None => Vec::new(),
    };
    let mut said = Vec::new();
    let read = async {
        // Asked first: a program that does not know this ask is too old for
        // the page (Spec 7.14).
        let kinds = seams.program.mark_kinds().await?;
        let fork = forks
            .iter()
            .find(|f| Some(&f.trace.run) == ask.run.as_ref());
        let always = open.into_iter().chain(fork.map(|fork| &fork.trace));
        let always: Vec<&Conversation> = always.collect();
        let read = read_turns(seams, id, &conversations, &forks, &always).await;
        Ok((kinds, read))
    };
    let mut failed = |failed: Failed| said.push(failed.said());
    let (kinds, (mut of_run, between)) = match read.await {
        Ok((kinds, Ok(of_run))) => (kinds, of_run),
        // One trace that cannot be read takes no mark from the list. Past the
        // other failures the program is not asked again.
        Ok((kinds, Err(why @ (Failed::Unread | Failed::Refused { .. })))) => {
            failed(why);
            (kinds, Default::default())
        }
        Ok((_, Err(why))) | Err(why) => {
            failed(why);
            Default::default()
        }
    };
    let counts: HashMap<String, usize> = of_run
        .iter()
        .map(|(run, turns)| (run.clone(), turns.len()))
        .collect();
    let turns = open.and_then(|c| of_run.remove(&c.run));
    let forks: Vec<Forked> = forks
        .into_iter()
        .filter_map(|fork| {
            let own = of_run.remove(&fork.trace.run);
            Forked::of(fork, own, turns.as_deref()?)
        })
        .collect();
    drop(of_run);
    let in_fork = forks
        .iter()
        .find(|f| Some(&f.fork.trace.run) == ask.run.as_ref());
    // The turns among which the open one stands.
    let among = match in_fork {
        Some(fork) => fork.turns.as_ref(),
        None => turns.as_ref(),
    };
    let mut place = None;
    match (open, among) {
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
                said.push(match (turns.is_empty(), in_fork) {
                    (true, Some(_)) => analysis_fork::NO_TURN.to_owned(),
                    (true, None) => no_turn(&between, open.map(|c| c.run.as_str())),
                    (false, _) => NOT_ITS_TURN.to_owned(),
                });
            }
        }
    }
    let now = Utc::now();
    let picked = among.zip(place).map(|(turns, place)| &turns[place]);
    let beside = match kinds.is_empty() {
        true => Beside {
            judged: Ok(Vec::new()),
            list: Marked::default(),
            unread: false,
            held: false,
        },
        // A trace that could not be read holds no mark to it either.
        false => {
            let fork = in_fork.filter(|_| among.is_some());
            let of_open = fork.map(|fork| &fork.fork.trace).into_iter();
            let of_open: Vec<&Conversation> =
                of_open.chain(open.filter(|_| turns.is_some())).collect();
            marks_of(seams, id, &kinds, &of_open).await
        }
    };
    let Beside {
        judged,
        list,
        unread,
        held,
    } = beside;
    let (mut side, mut heading, mut panes) = (None, None, Vec::new());
    let (mut pressed, mut refused) = (Pressed::default(), None);
    match left {
        Left::Nothing => {}
        // One that is of no turn here has its own status and sentence.
        Left::Mark(of_press, of) if picked.is_some() => (status, pressed) = (of_press, of),
        Left::Mark(..) => {}
        Left::Fork(of_press, of) => {
            status = of_press;
            match picked {
                Some(_) => refused = Some(of),
                None => {
                    said.push(of.why);
                    said.extend(of.words.map(|words| analysis_fork_box::you_typed(&words)));
                }
            }
        }
    }
    let here = open.zip(among).zip(place);
    let here = here.map(|((conversation, turns), place)| {
        let own = in_fork.map_or(conversation, |fork| &fork.fork.trace);
        Here {
            of: Of::new(&own.run, turns, place),
            conversation: own,
            exchange: &turns[place],
            has: Has::default(),
        }
    });
    let person_id = &person.person_id;
    let beside =
        analysis_fork_box::drawn(store, seams, id, person_id, here.as_ref(), refused, false);
    let analysis_fork_box::Drawn {
        side: fork_box,
        foot,
        on,
        new,
        row: being_made,
        run: standing_run,
        ..
    } = beside.await?;
    if let (Some(conversation), Some(turn)) = (open, picked) {
        let own = in_fork.map_or(conversation, |fork| &fork.fork.trace);
        let mut beside = Side::of(id, &own.run, &turn.turn, &list);
        beside.marked = marked_words(list.marked(&conversation.run));
        beside.marks = drawn(&kinds, judged, &turn.turn, person, turn.no_mark(), pressed);
        // **The first turn of a fork stands beside the one that it took anew**,
        // and those after it alone.
        let left = in_fork.filter(|_| place == Some(0));
        let left = left.and_then(|fork| turns.as_ref()?.get(fork.under));
        let began = wall(left.unwrap_or(turn).started_wall_ms);
        heading = Some(match (began, in_fork) {
            (Some(at), Some(_)) if left.is_none() => {
                format!("The fork, {}", at.format("%-d %B %Y, %H:%M UTC"))
            }
            (Some(at), _) => at.format("%-d %B %Y, %H:%M UTC").to_string(),
            (None, _) => "A turn with no time".to_owned(),
        });
        let mut typed = None;
        if let Some(left) = left {
            match whole_turn(store, seams, id, conversation, None, &left.turn).await? {
                Ok((exchange, standing, ran)) => {
                    typed = exchange.typed().map(super::unshown::plain);
                    panes.push(Pane {
                        side: Some(analysis_fork::as_it_was(began)),
                        turn: exchange.view(ran),
                        standing,
                        new: false,
                        waits: None,
                    });
                }
                Err(failed) => said.push(failed.said()),
            }
        }
        let fork = in_fork.map(|fork| &fork.fork);
        match whole_turn(store, seams, id, own, fork, &turn.turn).await? {
            Ok((exchange, standing, ran)) => {
                let mut view = exchange.view(ran);
                if let (Some(was), Some(asked)) = (&typed, &view.asked) {
                    view.changed = super::changed_words::changed(was, asked);
                }
                let at = wall(turn.started_wall_ms);
                let as_it_was = || new.as_ref().map(|_| analysis_fork::as_it_was(at));
                panes.push(Pane {
                    side: left
                        .map(|_| analysis_fork::the_fork(at, now))
                        .or_else(as_it_was),
                    new: left.is_some(),
                    waits: None,
                    turn: view,
                    // They are the conversation's, which stands beside it.
                    standing: match panes.is_empty() {
                        true => standing,
                        false => Standing::default(),
                    },
                });
            }
            Err(failed) => said.push(failed.said()),
        }
        // The fork that stands, or is being made, beside the open turn.
        panes.extend(new);
        side = Some(beside);
    }
    let mut being_made = being_made;
    // **The turns of the open conversation as the list draws them**, each fork
    // under the turn that it left.
    let mut picks: Vec<TurnRow> = Vec::new();
    for (n, t) in turns.iter().flatten().enumerate() {
        let run = open.map_or("", |open| open.run.as_str());
        picks.push(TurnRow {
            href: address(agent, run, Some(&t.turn)),
            at: wall(t.started_wall_ms).map_or(String::new(), |at| at.format("%H:%M").to_string()),
            label: t.label(),
            note: t.ended_so(),
            marks: list.on(run, &t.turn).unwrap_or_default(),
            here: in_fork.is_none() && place == Some(n),
            fork: false,
            stands: false,
        });
        for fork in forks.iter().filter(|fork| fork.under == n) {
            let is_open = in_fork.is_some_and(|f| f.fork.trace.run == fork.fork.trace.run);
            let here = place.filter(|_| is_open);
            let stands = Some(&fork.fork.trace.run) == standing_run.as_ref();
            // One with no turn of its own yet has the row of what is being made.
            if stands && fork.turns.as_ref().is_some_and(Vec::is_empty) {
                continue;
            }
            let mut rows = fork.rows(agent, &list, is_open, here, now);
            if let Some(first) = rows.first_mut() {
                first.stands = stands;
            }
            picks.extend(rows);
        }
        if in_fork.is_none() && place == Some(n) && !picks.iter().any(|row| row.stands) {
            picks.extend(being_made.take());
        }
    }
    let at = open.and_then(|o| conversations.iter().position(|c| c.run == o.run));
    let next = picks.iter().position(|row| row.here);
    let next = next.and_then(|here| picks.get(here + 1));
    // Past its last turn the next conversation of the list that holds one.
    let after = || {
        let rest = conversations.iter().skip(at? + 1);
        rest.clone()
            .find(|c| counts.get(&c.run).is_none_or(|n| *n > 0))
    };
    let go = match (open, next) {
        (Some(_), Some(next)) => Go::Link {
            words: NEXT,
            href: next.href.clone(),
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
    let replays = match open.filter(|_| turns.is_some()) {
        Some(open) => super::analysis_replayed::under(store, seams, id, open, now).await?,
        None => Vec::new(),
    };
    // What is open is held to its trace, and nothing else is.
    let of_open = |run: &str| {
        let fork = in_fork.map(|fork| fork.fork.trace.run.as_str());
        held && (open.is_some_and(|o| o.run == run) || fork == Some(run))
    };
    let of_forks = forks.iter().map(|fork| &fork.fork.trace);
    let mut others = conversations.iter().chain(of_forks);
    let unheld = others.any(|c| !of_open(&c.run) && list.marked(&c.run) > 0);
    let mut under = Some((picks, replays));
    let rows = conversations.iter().map(|c| Row {
        href: address(agent, &c.run, None),
        began: began(c.began, now),
        turns: counts.get(&c.run).map(|n| match n {
            1 => "1 turn".to_owned(),
            n => format!("{n} turns"),
        }),
        marked: marked_words(list.marked(&c.run)),
        open: match open.is_some_and(|o| o.run == c.run) {
            true => under.take(),
            false => None,
        },
    });
    let rows = rows.collect();
    Ok(Drawn {
        status,
        rows,
        older: older.map(|run| address(agent, &run, None)),
        newer: newer.then(|| format!("/workbench/analysis/{agent}")),
        heading,
        panes,
        said,
        unchecked: match (unread, held) {
            (true, true) => Some(OTHERS_UNREAD),
            (true, false) => Some(NONE_READ),
            (false, true) => unheld.then_some(UNCHECKED),
            (false, false) => unheld.then_some(NONE_CHECKED),
        },
        go,
        side,
        fork: fork_box,
        foot,
        on,
    })
}

/// **One turn read whole, with who sent it and what it ran on.** `fork` is the
/// fork whose turn it is, where it is one's.
pub(super) async fn whole_turn(
    store: &Store,
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    fork: Option<&Fork>,
    turn: &str,
) -> anyhow::Result<Result<(Exchange, Standing, Ran), Failed>> {
    let read = read_turn(store, seams, id, conversation, turn).await?;
    let (standing, mut exchange) = match read {
        Ok(read) => read,
        Err(failed) => return Ok(Err(failed)),
    };
    let runs = [Some(&conversation.run), fork.map(|fork| &fork.of)];
    let runs: Vec<String> = runs.into_iter().flatten().cloned().collect();
    let mut spoke = store.spoke_in(id, &runs).await?;
    if let Some(fork) = fork {
        spoke.played_on(&conversation.run, &fork.of, fork.through);
    }
    let at = wall(exchange.started_wall_ms);
    let who = spoke.who(&conversation.run, turn, exchange.typed(), at);
    exchange.program = who.map(|who| match who == EITHER {
        true => "A person or a program".to_owned(),
        false => format!("{who},"),
    });
    let ran = conversation.ran(&seams.trace_store, id, turn).await;
    Ok(Ok((exchange, standing, ran)))
}

/// **The turns of the list's conversations and of the open one's forks, by
/// their run**: in one ask of those that fit [`COUNTED`], those of `always`
/// among them, which are the open ones. Where that is refused, by a trace of
/// another that the program cannot read, or passes a bound, the open ones are
/// asked alone and the others stand without their count.
async fn read_turns(
    seams: &Seams,
    id: &AgentId,
    conversations: &[Conversation],
    forks: &[Fork],
    always: &[&Conversation],
) -> Result<(HashMap<String, Vec<Exchange>>, Vec<Between>), Failed> {
    let is_open = |c: &Conversation| always.iter().any(|open| open.run == c.run);
    let of_open: u64 = always.iter().map(|c| c.committed).sum();
    let mut left = COUNTED.saturating_sub(of_open);
    let of_forks = forks.iter().rev().map(|fork| &fork.trace);
    let of_page = of_forks.chain(conversations).filter(|c| {
        let fits = is_open(c) || c.committed <= left;
        if fits && !is_open(c) {
            left -= c.committed;
        }
        fits
    });
    // The program reads a run after the run that landed before it.
    let mut of_page: Vec<&Conversation> = of_page.collect();
    of_page.reverse();
    if of_page.is_empty() {
        return Ok(Default::default());
    }
    let brief = async |of: &[&Conversation]| {
        let records: Vec<Record> = of
            .iter()
            .map(|c| c.record(&seams.trace_store, id))
            .collect();
        let answer = seams.program.ask_of(&["chat"], records, &["--brief"], None);
        answer.await
    };
    let answer = match brief(&of_page).await {
        Err(Failed::Refused { .. } | Failed::Unread | Failed::PastBounds)
            if !always.is_empty() && of_page.len() > always.len() =>
        {
            of_page = always.to_vec();
            brief(&of_page).await?
        }
        answer => answer?,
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
    Ok((turns, answer.of("between")?))
}

/// The turns of one conversation, in brief.
pub(super) async fn turns_of(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
) -> Result<Vec<Exchange>, Failed> {
    let one = std::slice::from_ref(conversation);
    let (mut turns, _) = read_turns(seams, id, one, &[], &[]).await?;
    Ok(turns.remove(&conversation.run).unwrap_or_default())
}

/// A Replay mark by the person of `session`, as the press that begins a replay
/// makes it.
#[cfg(all(test, feature = "passkeys"))]
pub(crate) async fn replay_mark_for_tests(
    seams: &Seams,
    id: &AgentId,
    conversation: &Conversation,
    turn: &str,
    session: &Session,
    stands: bool,
) -> Result<bool, String> {
    super::analysis_press::replay_mark(seams, id, conversation, turn, session, stands).await
}

/// What happened between two turns of a run.
#[derive(Deserialize)]
struct Between {
    run: String,
    step: Beyond,
}

#[derive(Deserialize)]
struct Beyond {
    kind: String,
    seam: Option<String>,
    case: Option<String>,
}

/// **Why `run` holds no turn**, where the record says it: what came was
/// turned away before a turn began (contract section 2.8, a refusal at the seam
/// `world`). A report of an answer is no message.
fn no_turn(between: &[Between], run: Option<&str>) -> String {
    let refused = between.iter().filter(|b| {
        Some(b.run.as_str()) == run
            && b.step.kind == "refusal"
            && b.step.seam.as_deref() == Some("world")
    });
    let mut whys: Vec<String> = Vec::new();
    let (mut came, mut more) = (0, false);
    for case in refused.map(|b| b.step.case.as_deref()) {
        let why = match case {
            Some("report_other_run" | "report_unknown") => continue,
            Some("more") => {
                more = true;
                continue;
            }
            Some("unreadable") => "the agent could not read it".to_owned(),
            Some("load_refused") => "the agent's load had failed".to_owned(),
            Some("no_model") => "the agent had no model".to_owned(),
            Some("no_loop") => "the agent had no loop to answer it".to_owned(),
            Some("prompt_hole") => {
                "a part of the agent's standing instructions was missing".to_owned()
            }
            Some(other) => super::unshown::plain(other),
            None => "the trace does not say why".to_owned(),
        };
        came += 1;
        if !whys.contains(&why) {
            whys.push(why);
        }
    }
    let least = if more { "At least " } else { "" };
    let came = match came {
        // What the one line stands for may all be such reports.
        0 if more => "The agent turned away more than its trace keeps.".to_owned(),
        0 => return NO_TURN.to_owned(),
        1 => format!(
            "{least}1 message came and was turned away: {}.",
            whys.join(", ")
        ),
        n => format!(
            "{least}{n} messages came and were turned away: {}.",
            whys.join(", ")
        ),
    };
    format!("No turn began in this conversation. {came}")
}

/// **One turn whole, and what its conversation opened under.** The words of
/// the standing instructions may stand in an earlier run, which the program
/// then names: it is asked once more with those runs beside this one.
pub(super) async fn read_turn(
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
