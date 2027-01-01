//! **The door of the programs that talk to an agent** (Spec 2.18): the asks
//! under `/programs/v1/`, whose words are those of
//! `docs/project/contract-programs-v1.md`.
//!
//! conforms: web-a-programs-message-goes-once-or-not-at-all
//! conforms: web-a-refusal-of-a-program-has-one-word
//! conforms: web-a-lost-message-gets-the-one-turn-that-can-be-its-own
//! conforms: web-a-reply-is-read-from-the-trace-and-kept-in-no-row
//!
//! **No browser asks here.** The routes stand outside the `Origin` check and
//! read no cookie: who asks is known by the key in the header
//! `Authorization` and by nothing else.
//!
//! **A refusal is one word of the contract's table**, judged in the table's
//! order, the first that holds. What the program's own rows and its agent
//! refuse is judged here first, so that a refused ask leaves no record, and
//! once more under the ask's own hold, which decides.

use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Request, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::{Notify, OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

use crate::adapters::gate::GateClose;
use crate::link::listener::{
    Act, Asker, Enqueued, Listener, Takes, TurnError, TurnText, VerbError, fault_never_reached,
};
use crate::link::register::Agent;
use crate::past_talk::{self, End, PastTurn};
use crate::store::catch::RunRow;
use crate::store::identity::digest;
use crate::store::program_messages::{
    AsProgram, Came, Message, NUMBER_MOST, NotTaken, Numbers, Sent, State as Stage,
};
use crate::store::programs::Program;
use crate::store::{AgentId, Store};
use crate::trace_facts::ReplayKind;

use super::talk::{TOO_LONG, close_said};

/// The longest text, as the bytes of its JSON string between the quotes: the
/// gate's own line has room for it and what stands around it.
pub const TEXT_MOST: usize = 48_000;

/// The most bytes of an ask's body, well past what a good one needs, so that
/// a text that is too long is told its own length.
const BODY_MOST: usize = 1024 * 1024;

/// The asks a program may have open at once.
const ASKS_AT_ONCE: usize = 2;

/// **Wrong keys from one address**: so many in a minute are answered at once,
/// and each after them waits.
const WRONG_AT_ONCE: u32 = 5;
const WRONG_WITHIN: Duration = Duration::from_secs(60);
const WRONG_WAITS: Duration = Duration::from_secs(2);
/// The answers to wrong keys held back at once over all addresses, and the
/// addresses remembered.
const WRONG_HELD: usize = 32;
const ADDRESSES: usize = 4096;

/// The longest an ask for a message is held open, in seconds, and how often
/// a held one looks again by itself: at its message, and at whether its
/// program may still ask.
const WAIT_MOST: u64 = 30;
const LOOKS: Duration = Duration::from_secs(2);

/// **How long a message that nobody follows is looked for** from the server's
/// start before it is said not to be known: an agent's record comes some
/// time after its line stands again.
const COMES_BACK: Duration = Duration::from_secs(60);
/// How long a reply may take from its message's end into the record.
const REPLY_COMES: chrono::TimeDelta = chrono::TimeDelta::minutes(10);
/// How far the agent's clock may stand from this server's.
const CLOCKS: chrono::TimeDelta = chrono::TimeDelta::minutes(5);
/// The latest turns that a lost message is looked for among.
const TURN_BACK: chrono::TimeDelta = chrono::TimeDelta::days(1);

/// **Where a connection comes from**, as its listener took it.
#[derive(Debug, Clone, Copy)]
pub struct Peer(pub Option<IpAddr>);

impl From<std::net::SocketAddr> for Peer {
    fn from(address: std::net::SocketAddr) -> Self {
        // One host behind the two forms of an IPv4 address is one address.
        Peer(Some(address.ip().to_canonical()))
    }
}

/// What the door holds in memory: each program's places, and the wrong keys.
#[derive(Clone)]
pub struct Door {
    asker: Listener,
    /// The trace store, where the replies are read.
    traces: PathBuf,
    since: Instant,
    programs: Arc<Mutex<HashMap<String, Places>>>,
    /// The messages, by program and number, that a task of this server
    /// follows to their end.
    followed: Arc<Mutex<HashSet<(String, i64)>>>,
    wrong: Arc<Mutex<HashMap<Option<IpAddr>, Wrong>>>,
    held: Arc<Semaphore>,
}

/// A reply that the record may not hold yet: its message, its run, its text.
#[derive(Clone)]
struct Held {
    number: i64,
    run: String,
    text: String,
}

#[derive(Clone)]
struct Places {
    asks: Arc<Semaphore>,
    /// **One message at a time from its judging to its frame**: the same
    /// ask sent again waits here for what became of the first, so it is
    /// never told of a message that then does not leave.
    sends: Arc<tokio::sync::Mutex<()>>,
    /// The latest reply as the gate gave it, for the short time until the
    /// record holds it.
    reply: Arc<Mutex<Option<Held>>>,
    /// Rung when a message has its end.
    news: Arc<Notify>,
}

/// **A message that is followed**, for as long as this is held.
struct Followed {
    door: Door,
    message: (String, i64),
    /// The run it was sent to.
    run: String,
}

impl Drop for Followed {
    fn drop(&mut self) {
        self.door.followed.lock().unwrap().remove(&self.message);
        self.door.places(&self.message.0).news.notify_waiters();
    }
}

struct Wrong {
    since: Instant,
    count: u32,
}

impl Door {
    pub fn new(asker: Listener, traces: PathBuf) -> Door {
        Door {
            asker,
            traces,
            since: Instant::now(),
            followed: Arc::default(),
            programs: Arc::default(),
            wrong: Arc::default(),
            held: Arc::new(Semaphore::new(WRONG_HELD)),
        }
    }

    /// A server that started so long ago.
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn started_ago(mut self, ago: Duration) -> Door {
        self.since -= ago;
        self
    }

    fn places(&self, program: &str) -> Places {
        let mut programs = self.programs.lock().unwrap();
        let places = programs.entry(program.to_owned());
        let places = places.or_insert_with(|| Places {
            asks: Arc::new(Semaphore::new(ASKS_AT_ONCE)),
            sends: Arc::default(),
            reply: Arc::default(),
            news: Arc::default(),
        });
        places.clone()
    }

    fn follow(&self, program: &str, number: i64, run: &str) -> Followed {
        let message = (program.to_owned(), number);
        self.followed.lock().unwrap().insert(message.clone());
        Followed {
            door: self.clone(),
            message,
            run: run.to_owned(),
        }
    }

    fn follows(&self, program: &str, number: i64) -> bool {
        let followed = self.followed.lock().unwrap();
        followed.contains(&(program.to_owned(), number))
    }

    /// Whether this wrong key's answer waits: one past the few of its
    /// address in the minute.
    fn waits(&self, from: Option<IpAddr>) -> bool {
        let mut wrong = self.wrong.lock().unwrap();
        let now = Instant::now();
        if wrong.len() >= ADDRESSES && !wrong.contains_key(&from) {
            wrong.retain(|_, w| now.duration_since(w.since) < WRONG_WITHIN);
            // Full of addresses that are all of this minute: it waits.
            if wrong.len() >= ADDRESSES {
                return true;
            }
        }
        let of = wrong.entry(from).or_insert(Wrong {
            since: now,
            count: 0,
        });
        if now.duration_since(of.since) >= WRONG_WITHIN {
            *of = Wrong {
                since: now,
                count: 0,
            };
        }
        of.count = of.count.saturating_add(1);
        of.count > WRONG_AT_ONCE
    }

    /// **A wrong key's answer**, slowed for its address, and never by holding
    /// more than a few of them.
    async fn wrong_key(&self, from: Option<IpAddr>) -> No {
        if self.waits(from) {
            let Ok(_held) = self.held.try_acquire() else {
                return No::Busy;
            };
            tokio::time::sleep(WRONG_WAITS).await;
        }
        No::KeyUnknown
    }
}

/// The door's routes, for the server to merge outside the `Origin` check.
pub fn routes(door: Door) -> Router<Store> {
    let talks = door.clone();
    let sends = door.clone();
    let reads = door.clone();
    Router::new()
        .route(
            "/programs/v1/messages/{number}",
            get(
                move |State(store): State<Store>, Path(number): Path<String>, request: Request| async move {
                    answer(read(store, reads, number, request).await)
                },
            ),
        )
        .route(
            "/programs/v1/talk",
            get(
                move |State(store): State<Store>, request: Request| async move {
                    answer(talk(store, talks, request).await)
                },
            ),
        )
        .route(
            "/programs/v1/messages",
            post(
                move |State(store): State<Store>, request: Request| async move {
                    answer(send(store, sends, request).await)
                },
            ),
        )
        .layer(DefaultBodyLimit::max(BODY_MOST))
}

/// **The door beside the whole app**, whose `Origin` check stands over every
/// path but the door's own routes: one that nothing serves is the app's to
/// answer, beneath `/programs/v1/` too. Merging the two would give it to the
/// door, which checks no `Origin`.
pub fn beside(door: Router, app: Router) -> Router {
    door.fallback_service(app)
}

/// **Why an ask is refused**, in the order of the contract's section 7, which
/// is the order they are judged in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum No {
    KeyUnknown,
    Busy,
    ProgramEnded,
    OwnerMayNot,
    Malformed(String),
    TextTooLong { bytes: usize },
    NumberUnknown,
    NumberUsed,
    NumberPassed { last: i64 },
    NotConnected,
    NotLoaded,
    AnotherRun { run: String },
    Later,
    TakesNone,
    OneUnderWay { number: i64 },
    DayUsed { again_at: DateTime<Utc> },
    Unavailable,
}

impl No {
    /// The word, the status and the sentence for a person.
    fn said(&self) -> (&'static str, StatusCode, String) {
        let (word, status, say) = match self {
            No::KeyUnknown => (
                "key_unknown",
                StatusCode::UNAUTHORIZED,
                "No key came in the header Authorization, or one that is not known.",
            ),
            No::Busy => (
                "busy",
                StatusCode::SERVICE_UNAVAILABLE,
                "This program has two asks open already, or the server has no room now.",
            ),
            No::ProgramEnded => (
                "program_ended",
                StatusCode::FORBIDDEN,
                "Its owner or an admin ended this program.",
            ),
            No::OwnerMayNot => (
                "owner_may_not",
                StatusCode::FORBIDDEN,
                "The owner of this program may not talk to the agent any more.",
            ),
            No::Malformed(why) => {
                return ("malformed", StatusCode::BAD_REQUEST, why.clone());
            }
            No::TextTooLong { bytes } => {
                return (
                    "text_too_long",
                    StatusCode::BAD_REQUEST,
                    format!("The text has {bytes} bytes, and at most {TEXT_MOST} may go."),
                );
            }
            No::NumberUnknown => (
                "number_unknown",
                StatusCode::NOT_FOUND,
                "This program never sent a message of that number.",
            ),
            No::NumberUsed => (
                "number_used",
                StatusCode::CONFLICT,
                "That number stands with another run or another text.",
            ),
            No::NumberPassed { last } => {
                return (
                    "number_passed",
                    StatusCode::CONFLICT,
                    format!("That number was never sent, and {last}, a higher one, was."),
                );
            }
            No::NotConnected => (
                "not_connected",
                StatusCode::SERVICE_UNAVAILABLE,
                "The agent's machine is off, or cannot be reached.",
            ),
            No::NotLoaded => (
                "not_loaded",
                StatusCode::CONFLICT,
                "The agent is not loaded, or is on its way up or down.",
            ),
            No::AnotherRun { .. } => (
                "another_run",
                StatusCode::CONFLICT,
                "Another run is loaded now, so nothing was sent.",
            ),
            No::Later => (
                "later",
                StatusCode::CONFLICT,
                "Recorded turns are being played to the agent. It takes messages after them.",
            ),
            No::TakesNone => (
                "takes_none",
                StatusCode::CONFLICT,
                "This run never takes a message. A person must load the agent anew.",
            ),
            No::OneUnderWay { number } => {
                return (
                    "one_under_way",
                    StatusCode::CONFLICT,
                    format!("Message {number} of this program has no end yet."),
                );
            }
            No::DayUsed { .. } => (
                "day_used",
                StatusCode::TOO_MANY_REQUESTS,
                "This program sent as many messages today as its owner lets it.",
            ),
            No::Unavailable => (
                "unavailable",
                StatusCode::SERVICE_UNAVAILABLE,
                "Weaver Web cannot read or write its records now, so it sends nothing.",
            ),
        };
        (word, status, say.to_owned())
    }

    /// The members that the table names beside the word.
    fn beside(&self) -> Value {
        match self {
            No::TextTooLong { bytes } => json!({"bytes": bytes, "most": TEXT_MOST}),
            No::NumberPassed { last } => json!({"last_number": last}),
            No::AnotherRun { run } => json!({"run": run}),
            No::OneUnderWay { number } => json!({"number": number}),
            No::DayUsed { again_at } => json!({"again_at": time(*again_at)}),
            _ => json!({}),
        }
    }
}

/// The door's own failure: the store could not be read, so nothing is known.
impl From<anyhow::Error> for No {
    fn from(e: anyhow::Error) -> No {
        tracing::error!("a program's ask was not answered: {e:#}");
        No::Unavailable
    }
}

impl From<NotTaken> for No {
    /// **[`NotTaken::Stands`] is no refusal**, so whoever asks takes it out
    /// first. Here it is the number that stands.
    fn from(not: NotTaken) -> No {
        match not {
            NotTaken::Stands(_) | NotTaken::NumberUsed => No::NumberUsed,
            NotTaken::NumberPassed { last } => No::NumberPassed { last },
            NotTaken::OneUnderWay { number } => No::OneUnderWay { number },
            NotTaken::DayUsed { again_at } => No::DayUsed { again_at },
            NotTaken::NotLoaded => No::NotLoaded,
            NotTaken::AnotherRun { run } => No::AnotherRun { run },
            NotTaken::Later => No::Later,
            NotTaken::TakesNone => No::TakesNone,
        }
    }
}

fn time(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn answer(said: Result<(StatusCode, Value), No>) -> Response {
    let (status, body) = match said {
        Ok(said) => said,
        Err(no) => {
            let (word, status, say) = no.said();
            let mut body = json!({"refused": word, "say": say});
            if let (Some(all), Value::Object(more)) = (body.as_object_mut(), no.beside()) {
                all.extend(more);
            }
            (status, body)
        }
    };
    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    let mut answer = (status, headers, body.to_string()).into_response();
    if status == StatusCode::UNAUTHORIZED {
        let bearer = axum::http::HeaderValue::from_static("Bearer");
        answer
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, bearer);
    }
    answer
}

/// **The key as it came**: one header `Authorization` with the scheme
/// `Bearer`, and none else.
fn key_of(headers: &HeaderMap) -> Option<&str> {
    let mut all = headers.get_all(header::AUTHORIZATION).iter();
    let (Some(only), None) = (all.next(), all.next()) else {
        return None;
    };
    let (scheme, key) = only.to_str().ok()?.split_once(' ')?;
    (scheme.eq_ignore_ascii_case("bearer") && !key.is_empty()).then_some(key)
}

/// **Who asks**: the program of the key, a place of its two held while the
/// ask runs, and nothing of it ended.
struct Asks {
    program: Program,
    as_program: AsProgram,
    agent: AgentId,
    places: Places,
    _place: OwnedSemaphorePermit,
}

async fn asks(store: &Store, door: &Door, request: &Parts) -> Result<Asks, No> {
    let from = request.extensions.get::<ConnectInfo<Peer>>();
    let from = from.and_then(|ConnectInfo(Peer(address))| *address);
    let Some(key) = key_of(&request.headers) else {
        return Err(door.wrong_key(from).await);
    };
    let Some((program, as_program)) = store.program_of_key(key).await? else {
        return Err(door.wrong_key(from).await);
    };
    let places = door.places(&program.program_id);
    let Ok(place) = places.asks.clone().try_acquire_owned() else {
        return Err(No::Busy);
    };
    stands(&program)?;
    let agent = program.agent_id.parse().map_err(anyhow::Error::msg)?;
    Ok(Asks {
        program,
        as_program,
        agent,
        places,
        _place: place,
    })
}

fn stands(program: &Program) -> Result<(), No> {
    if program.ended_at.is_some() {
        return Err(No::ProgramEnded);
    }
    match program.owner_may {
        true => Ok(()),
        false => Err(No::OwnerMayNot),
    }
}

/// The contract's word for it (its section 3).
fn takes_word(takes: Takes) -> &'static str {
    match takes {
        Takes::Messages => "messages",
        Takes::Later => "later",
        Takes::None => "none",
    }
}

/// **How the talk stands**, in the contract's words.
struct Talk {
    state: &'static str,
    /// The run that is loaded, where one is and its name is known.
    run: Option<String>,
    takes: Option<Takes>,
}

/// **Loaded is said only while both connectors stand**, since one alone
/// either cannot say how the agent stands or cannot take a message.
fn talk_of(door: &Door, row: &Agent) -> Talk {
    let bare = |state| Talk {
        state,
        run: None,
        takes: None,
    };
    if !super::admin_up(row) || !super::gate_up(row) {
        return bare("not_connected");
    }
    match (row.in_transition_at, super::loaded(row)) {
        (Some(_), _) | (None, None) => bare("in_transition"),
        (None, Some(false)) => bare("ready"),
        (None, Some(true)) => Talk {
            state: "loaded",
            run: door.asker.run_loaded(&row.agent_id),
            takes: Some(door.asker.takes(&row.agent_id)),
        },
    }
}

/// `GET /programs/v1/talk`: how the talk stands.
async fn talk(store: Store, door: Door, request: Request) -> Result<(StatusCode, Value), No> {
    let (request, _) = request.into_parts();
    let asks = asks(&store, &door, &request).await?;
    no_query(&request)?;
    let row = row_of(&store, &asks.agent).await?;
    let talk = talk_of(&door, &row);
    let program = asks.program.program_id.as_str();
    settled(&store, &door, &asks).await?;
    let numbers = store.program_numbers(program).await?;
    let last_turn = match &talk.run {
        Some(run) => last_turn(&store, &door, &asks, run).await?,
        None => Value::Null,
    };
    Ok((
        StatusCode::OK,
        json!({
            "agent": {"name": row.name, "state": talk.state},
            "run": talk.run,
            "takes": talk.takes.map(takes_word),
            "last_number": numbers.last,
            "under_way": numbers.under_way,
            "today": {
                "sent": numbers.today,
                "most": numbers.most,
                "again_at": time(numbers.again_at),
            },
            "last_turn": last_turn,
        }),
    ))
}

async fn row_of(store: &Store, agent: &AgentId) -> anyhow::Result<Agent> {
    let row = store.agent(agent).await?;
    row.ok_or_else(|| anyhow::anyhow!("a program's agent has no row"))
}

/// An address takes nothing beside its path, so a key put there is told so.
fn no_query(request: &Parts) -> Result<(), No> {
    match request.uri.query() {
        None => Ok(()),
        Some(_) => Err(No::Malformed(
            "This ask takes nothing in its address after the path.".to_owned(),
        )),
    }
}

/// The body of a message's ask, with exactly these members.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    number: i64,
    run: String,
    text: String,
}

/// **The body, read whole and judged by the contract's section 4.** What it
/// says of a fault never repeats the text.
async fn body_of(request: Parts, body: axum::body::Body) -> Result<Body, No> {
    let malformed = |why: &str| No::Malformed(why.to_owned());
    let mut kinds = request.headers.get_all(header::CONTENT_TYPE).iter();
    let json = match (kinds.next().and_then(|v| v.to_str().ok()), kinds.next()) {
        (Some(kind), None) => kind
            .split(';')
            .next()
            .is_some_and(|k| k.trim().eq_ignore_ascii_case("application/json")),
        _ => false,
    };
    if !json {
        return Err(malformed(
            "An ask with a body has the header Content-Type: application/json.",
        ));
    }
    let Ok(bytes) = axum::body::to_bytes(body, BODY_MOST).await else {
        return Err(malformed("The body did not come whole, or is too long."));
    };
    // A list of the three values reads as the struct too, and is no object.
    let object = bytes.trim_ascii_start().starts_with(b"{");
    let body = serde_json::from_slice(&bytes).ok().filter(|_| object);
    let body: Body = body.ok_or_else(|| {
        malformed("The body is one JSON object with number, run and text, and nothing else.")
    })?;
    if !(1..=NUMBER_MOST).contains(&body.number) {
        return Err(No::Malformed(format!(
            "A number is a whole number from 1 to {NUMBER_MOST}."
        )));
    }
    if body.run.is_empty() || body.run.len() > 256 || body.run.chars().any(char::is_control) {
        return Err(malformed(
            "A run is the name that the talk gave, with at most 256 bytes.",
        ));
    }
    if body.text.is_empty() {
        return Err(malformed("The text is empty."));
    }
    let bytes = Value::from(body.text.as_str()).to_string().len() - 2;
    if bytes > TEXT_MOST {
        return Err(No::TextTooLong { bytes });
    }
    Ok(body)
}

/// **A message as the contract's section 5 draws it.**
fn drawn(stands: &Stands) -> Value {
    let Stands { sent, state, text } = stands;
    json!({
        "number": sent.number,
        "run": sent.run,
        "turn": sent.turn,
        "state": state,
        "text": text,
        "cut": sent.cut.as_ref().filter(|_| text.is_some()),
        "why": sent.why,
    })
}

/// A message as it stands now: its row, its state's word and its reply.
struct Stands {
    sent: Sent,
    state: &'static str,
    text: Option<String>,
}

impl Stands {
    fn bare(sent: Sent, state: &'static str) -> Stands {
        Stands {
            sent,
            state,
            text: None,
        }
    }

    /// Whether nothing can come after it.
    fn is_end(&self) -> bool {
        !matches!(self.state, "waiting" | "not_known")
    }
}

const WAITING: &str = "waiting";
const GONE: &str = "gone";

/// **How a message stands, its end looked for in the agent's record** where
/// no task of this server follows it: after a restart, or where the line to
/// the agent broke.
async fn how_stands(store: &Store, door: &Door, asks: &Asks, sent: Sent) -> Result<Stands, No> {
    let program = asks.program.program_id.as_str();
    let sent = match sent.state {
        Stage::Waiting | Stage::NotKnown => {
            // Judged after the row was read: a follower writes the end first
            // and goes then, so its row is read once more.
            if door.follows(program, sent.number) {
                return Ok(Stands::bare(sent, WAITING));
            }
            looked_for(store, door, &asks.agent, program, sent.number).await?
        }
        _ => sent,
    };
    match sent.state {
        Stage::Answered => with_reply(store, door, asks, sent).await,
        state => Ok(Stands::bare(sent, state.word())),
    }
}

/// **A message that nobody follows, looked for in the agent's record**, and
/// its row written as it was found.
async fn looked_for(
    store: &Store,
    door: &Door,
    agent: &AgentId,
    program: &str,
    number: i64,
) -> Result<Sent, No> {
    let again = async || match store.program_message(program, number).await? {
        Some(sent) => Ok::<Sent, No>(sent),
        None => Err(No::NumberUnknown),
    };
    let sent = again().await?;
    if sent.state.is_end() {
        return Ok(sent);
    }
    let run = store.run_named(agent, &sent.run).await?;
    let run = run.filter(|run| run.dropped.is_none());
    let turn = match &run {
        Some(run) => turn_of(store, door, agent, run, &sent).await?,
        None => None,
    };
    let first = sent.first_record.as_str();
    let over = run.is_some_and(|run| run.is_closed());
    match turn {
        Some(turn) if turn.end == End::Open && !over => {
            let turn = turn.key.turn.as_str();
            store.program_message_runs(program, first, turn).await?;
        }
        Some(turn) => {
            store.end_program_message(first, &came_of(&turn)).await?;
        }
        None if sent.state == Stage::Waiting => {
            // Its turn may only not be in the record yet.
            if !over && door.since.elapsed() < COMES_BACK {
                return Ok(sent);
            }
            store.end_program_message(first, &unheard()).await?;
        }
        None => return Ok(sent),
    }
    again().await
}

/// **The turn of a message whose answer was lost**: the one its row names, or
/// the only one of its run with its text that nobody else can have sent.
async fn turn_of(
    store: &Store,
    door: &Door,
    agent: &AgentId,
    run: &RunRow,
    sent: &Sent,
) -> anyhow::Result<Option<PastTurn>> {
    if let Some(turn) = &sent.turn {
        let read = its_turn(door, agent, run, sent, turn).await;
        // A record that cannot be read keeps no message under way for ever:
        // it is not known then, and that can still change.
        return Ok(read.unwrap_or_else(|e| {
            tracing::error!("{agent}: a program's message could not be looked for: {e:#}");
            None
        }));
    }
    let since = sent.sent_at - CLOCKS;
    let turns = past_talk::all_since(&door.traces, agent, run, since).await?;
    let Some(mut turns) = turns else {
        return Ok(None);
    };
    turns.retain(|turn| {
        let text = turn.asked.as_deref().map(digest);
        text.as_deref() == Some(sent.text_sha256.as_str())
            && turn.at.is_some_and(|at| at >= since)
            && was_asked(run, &turn.key.turn) == Asked::Now
    });
    let first = sent.first_record.as_str();
    let taken = store.turns_of_programs(agent, &sent.run, first).await?;
    turns.retain(|turn| !taken.contains(&turn.key.turn));
    let (Some(only), true) = (turns.pop(), turns.is_empty()) else {
        return Ok(None);
    };
    // The turn's own time is the agent's, and the record's are this server's.
    let at = only.at.unwrap_or(sent.sent_at);
    let began = past_talk::began(run).map(|at| at - CLOCKS);
    let other = store
        .another_asked_a_turn(
            agent,
            first,
            began,
            at - CLOCKS,
            at + CLOCKS,
            door.asker.silence(),
        )
        .await?;
    Ok((!other).then_some(only))
}

/// The turn of a message by the name that its row has.
async fn its_turn(
    door: &Door,
    agent: &AgentId,
    run: &RunRow,
    sent: &Sent,
    turn: &str,
) -> anyhow::Result<Option<PastTurn>> {
    past_talk::named(&door.traces, agent, run, turn, sent.sent_at - TURN_BACK).await
}

/// Whether a turn was asked in its own run.
#[derive(PartialEq, Eq)]
enum Asked {
    Now,
    /// The changed message with which a person played on.
    ToPlayOn,
    /// A recorded turn, played to the agent again.
    Before,
}

fn was_asked(run: &RunRow, turn: &str) -> Asked {
    let Some(replay) = &run.facts.replay else {
        return Asked::Now;
    };
    let nth: Option<u64> = turn.strip_prefix("t-").and_then(|n| n.parse().ok());
    let through = replay.source.as_ref().map(|(_, through)| *through);
    match nth.zip(through) {
        Some((nth, through)) if nth > through + 1 => Asked::Now,
        Some((nth, through)) if nth == through + 1 && replay.kind == ReplayKind::PlayOn => {
            Asked::ToPlayOn
        }
        _ => Asked::Before,
    }
}

/// **What a turn of the record says of its message.** One with no close in a
/// run that is over ended with it.
fn came_of(turn: &PastTurn) -> Came {
    let mut came = match &turn.end {
        End::Replied => Came::new(Stage::Answered),
        End::Nothing => Came::new(Stage::NoReply),
        End::Broke(why) => Came {
            why: Some(past_talk::sentence(why)),
            ..Came::new(Stage::Stopped)
        },
        End::Open => Came {
            why: Some("The agent's run ended before the turn did.".to_owned()),
            ..Came::new(Stage::Stopped)
        },
    };
    came.turn = Some(turn.key.turn.clone());
    came.cut = turn.cut().map(str::to_owned);
    came
}

/// **An answered message with its reply**: from the gate's own answer while
/// the record does not hold it yet, else from the record. A person may have
/// removed that since.
async fn with_reply(store: &Store, door: &Door, asks: &Asks, sent: Sent) -> Result<Stands, No> {
    let run = store.run_named(&asks.agent, &sent.run).await?;
    if run.as_ref().is_some_and(|run| run.dropped.is_some()) {
        // One of another run stays, and none of this one.
        let mut held = asks.places.reply.lock().unwrap();
        held.take_if(|held| held.run == sent.run);
        drop(held);
        return Ok(Stands::bare(sent, GONE));
    }
    let held = asks.places.reply.lock().unwrap().clone();
    let held = held.filter(|held| held.number == sent.number);
    let text = match (held, &run, &sent.turn) {
        (Some(held), ..) => Some(held.text),
        (None, Some(run), Some(turn)) => {
            let turn = its_turn(door, &asks.agent, run, &sent, turn).await?;
            turn.and_then(|turn| turn.reply().map(str::to_owned))
        }
        _ => None,
    };
    if text.is_some() {
        let state = sent.state.word();
        return Ok(Stands { sent, state, text });
    }
    let over = run.is_some_and(|run| run.is_closed());
    let late = sent.ended_at.is_none_or(|at| Utc::now() - at > REPLY_COMES);
    let state = if over || late { GONE } else { WAITING };
    Ok(Stands::bare(sent, state))
}

/// **The message that a program has under way, looked for where nobody
/// follows it**, so that it does not stand in the way of the next for ever.
async fn settled(store: &Store, door: &Door, asks: &Asks) -> Result<(), No> {
    let program = asks.program.program_id.as_str();
    if let Some(number) = store.program_numbers(program).await?.under_way
        && !door.follows(program, number)
    {
        match looked_for(store, door, &asks.agent, program, number).await {
            // Its frame never left meanwhile, and its number was given back.
            Ok(_) | Err(No::NumberUnknown) => {}
            Err(no) => return Err(no),
        }
    }
    Ok(())
}

/// **The last turn of the run**, whoever sent it, as far as the agent's
/// record has come, or null.
async fn last_turn(store: &Store, door: &Door, asks: &Asks, run: &str) -> Result<Value, No> {
    let row = store.run_named(&asks.agent, run).await?;
    let Some(row) = row.filter(|row| row.dropped.is_none()) else {
        return Ok(Value::Null);
    };
    let turns = past_talk::latest(&door.traces, &asks.agent, &row, 1).await?;
    let Some(turn) = turns.into_iter().next_back() else {
        return Ok(Value::Null);
    };
    let text = turn.reply();
    let state = match &turn.end {
        End::Open if row.is_closed() => Stage::Stopped.word(),
        End::Open => WAITING,
        End::Replied if text.is_none() => GONE,
        End::Replied => Stage::Answered.word(),
        End::Nothing => Stage::NoReply.word(),
        End::Broke(_) => Stage::Stopped.word(),
    };
    Ok(json!({
        "turn": turn.key.turn,
        "by": by_whom(store, asks, &row, run, &turn).await?,
        "state": state,
        "text": text,
        "cut": turn.cut().filter(|_| text.is_some()),
    }))
}

/// **Who opened a turn, naming no person.**
async fn by_whom(
    store: &Store,
    asks: &Asks,
    row: &RunRow,
    run: &str,
    turn: &PastTurn,
) -> anyhow::Result<Value> {
    let kind = |kind: &str| json!({"kind": kind});
    let name = turn.key.turn.as_str();
    if let Some((program, called, number)) = store.program_of_turn(&asks.agent, run, name).await? {
        let mut by = json!({"kind": "program", "name": called});
        if program == asks.program.program_id {
            by["number"] = json!(number);
        }
        return Ok(by);
    }
    let Some(asked) = turn.asked.as_deref().filter(|_| !turn.system) else {
        return Ok(kind("agent"));
    };
    match was_asked(row, name) {
        Asked::Now => {}
        Asked::ToPlayOn => return Ok(kind("played_on")),
        Asked::Before => return Ok(kind("not_known")),
    }
    let text = digest(asked);
    let may = store.a_program_may_have_sent(&asks.agent, run, &text);
    Ok(kind(if may.await? { "not_known" } else { "person" }))
}

/// `GET /programs/v1/messages/<number>?wait=<seconds>`: what came of a
/// message, held open until it has its end or the time is over. **It is held
/// for who may ask alone**: a key that was renewed, a program that ended or an
/// owner who lost their right closes it at the next look.
async fn read(
    store: Store,
    door: Door,
    number: String,
    request: Request,
) -> Result<(StatusCode, Value), No> {
    let (request, _) = request.into_parts();
    let mut asks = asks(&store, &door, &request).await?;
    let number = number
        .parse()
        .ok()
        .filter(|n| (1..=NUMBER_MOST).contains(n) && n.to_string() == number)
        .ok_or_else(|| {
            No::Malformed(format!(
                "A number is a whole number from 1 to {NUMBER_MOST}."
            ))
        })?;
    let until = Instant::now() + wait_of(request.uri.query())?;
    loop {
        let news = asks.places.news.clone();
        let news = news.notified();
        tokio::pin!(news);
        // From here a message's end is heard, before its row is read.
        news.as_mut().enable();
        let sent = store
            .program_message(&asks.program.program_id, number)
            .await?;
        let sent = sent.ok_or(No::NumberUnknown)?;
        let stood = how_stands(&store, &door, &asks, sent).await?;
        let now = Instant::now();
        if stood.is_end() || now >= until {
            return Ok((StatusCode::OK, drawn(&stood)));
        }
        tokio::select! {
            () = news => {}
            () = tokio::time::sleep_until(until.min(now + LOOKS)) => {}
        }
        let entry = store.program_with_key(&asks.as_program).await?;
        asks.program = entry.ok_or(No::KeyUnknown)?;
        stands(&asks.program)?;
    }
}

/// The seconds that an ask may be held open, none where it names none.
fn wait_of(query: Option<&str>) -> Result<Duration, No> {
    let Some(query) = query else {
        return Ok(Duration::ZERO);
    };
    let wait = query.strip_prefix("wait=");
    wait.filter(|w| w.len() <= 2 && w.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|w| w.parse().ok())
        .filter(|w| *w <= WAIT_MOST)
        .map(Duration::from_secs)
        .ok_or_else(|| {
            No::Malformed(format!(
                "This ask takes wait alone, a whole number of seconds from 0 to {WAIT_MOST}."
            ))
        })
}

/// `POST /programs/v1/messages`: one message sent, or how the very same one
/// stands.
async fn send(store: Store, door: Door, request: Request) -> Result<(StatusCode, Value), No> {
    let (request, body) = request.into_parts();
    let asks = asks(&store, &door, &request).await?;
    no_query(&request)?;
    let body = body_of(request, body).await?;
    // **From here nothing the program does can cut the ask**: a line that
    // breaks between a message's row and its frame would leave the row alone.
    let sending = tokio::spawn(sending(store, door, asks, body));
    match sending.await {
        Ok(said) => said,
        Err(e) => {
            tracing::error!("a program's message ended without an answer: {e}");
            Err(No::Unavailable)
        }
    }
}

async fn sending(
    store: Store,
    door: Door,
    asks: Asks,
    body: Body,
) -> Result<(StatusCode, Value), No> {
    let _sends = asks.places.sends.clone().lock_owned().await;
    let program = asks.program.program_id.as_str();
    let message = Message::new(program, body.number, &body.run, &body.text);
    settled(&store, &door, &asks).await?;
    let stands = store.program_message(program, body.number).await?;
    let numbers = store.program_numbers(program).await?;
    match numbers.of_number(&message, stands.as_ref()) {
        Ok(()) => {}
        Err(NotTaken::Stands(sent)) => {
            let stood = how_stands(&store, &door, &asks, *sent).await?;
            return Ok((StatusCode::OK, drawn(&stood)));
        }
        Err(refused) => return Err(refused.into()),
    }
    let row = row_of(&store, &asks.agent).await?;
    judged(&talk_of(&door, &row), &numbers, &body.run)?;
    let Some(admission) = door.asker.admit_ask(&asks.program.owner) else {
        return Err(No::Busy);
    };
    // Followed from before its row stands, so nobody looks for it meanwhile.
    let following = door.follow(program, body.number, &body.run);
    let asker = Asker::program(&asks.program.owner, asks.as_program.clone());
    let act = Act::Turn(TurnText::of_program(body.text, message));
    let asked = door
        .asker
        .ask_as_person(admission, &asker, &asks.agent, act)
        .await;
    let enqueued = match asked {
        Ok(enqueued) => enqueued,
        Err(VerbError::NotTaken(NotTaken::Stands(sent))) => {
            drop(following);
            let stood = how_stands(&store, &door, &asks, *sent).await?;
            return Ok((StatusCode::OK, drawn(&stood)));
        }
        Err(refused) => {
            drop(following);
            let Some(sent) = store.program_message(program, body.number).await? else {
                return Err(why_not(&store, &asks, refused).await);
            };
            // **A refused ask leaves its number free**, and this one's row
            // could not be taken back. So its message has its end here, which
            // is known: it never left, and nobody looks for it.
            let first = sent.first_record.as_str();
            store.end_program_message(first, &never_left()).await?;
            let sent = store.program_message(program, body.number).await?;
            let sent = sent.ok_or(No::Unavailable)?;
            let stood = how_stands(&store, &door, &asks, sent).await?;
            return Ok((StatusCode::OK, drawn(&stood)));
        }
    };
    let sent = json!({
        "number": body.number,
        "run": body.run,
        "turn": null,
        "state": Stage::Waiting.word(),
        "text": null,
        "cut": null,
        "why": null,
    });
    *asks.places.reply.lock().unwrap() = None;
    tokio::spawn(followed(store.clone(), enqueued, following));
    Ok((StatusCode::ACCEPTED, sent))
}

/// **What the agent and the program's own rows refuse**, in the table's order.
fn judged(talk: &Talk, numbers: &Numbers, run: &str) -> Result<(), No> {
    match (talk.state, &talk.run) {
        ("not_connected", _) => return Err(No::NotConnected),
        ("loaded", Some(loaded)) if loaded != run => {
            return Err(No::AnotherRun {
                run: loaded.clone(),
            });
        }
        ("loaded", Some(_)) => {}
        // One whose run has no name yet is on its way up.
        _ => return Err(No::NotLoaded),
    }
    match talk.takes {
        Some(Takes::Messages) => {}
        Some(Takes::None) => return Err(No::TakesNone),
        Some(Takes::Later) | None => return Err(No::Later),
    }
    Ok(numbers.of_place()?)
}

/// **The ask's own refusal in the contract's word.** Where the program may
/// not ask any more, its entry is read again for which of the reasons holds.
async fn why_not(store: &Store, asks: &Asks, refused: VerbError) -> No {
    match refused {
        VerbError::NotConnected | VerbError::Lost | VerbError::Unanswered => No::NotConnected,
        VerbError::Busy | VerbError::Shed => No::Busy,
        VerbError::FirstWaits => No::Later,
        VerbError::NotTaken(refused) => refused.into(),
        VerbError::NoGrant | VerbError::NotGranted { .. } => {
            let program = &asks.program.program_id;
            match store.program_with_key(&asks.as_program).await {
                Ok(None) => No::KeyUnknown,
                Ok(Some(now)) => match stands(&now) {
                    Err(no) => no,
                    // It was refused and may ask again by now.
                    Ok(()) => No::OwnerMayNot,
                },
                Err(e) => {
                    tracing::error!("{program}: its entry could not be read: {e:#}");
                    No::Unavailable
                }
            }
        }
        VerbError::OutsideCeiling { .. }
        | VerbError::Fault(_)
        | VerbError::ServerAsksShowOnly { .. }
        | VerbError::Audit
        | VerbError::Server(_)
        | VerbError::Stalled
        | VerbError::PastAskersDeadline
        | VerbError::Overtaken
        | VerbError::AnotherRun { .. }
        | VerbError::AlreadyAsked { .. }
        | VerbError::CheckOwed { .. } => No::Unavailable,
    }
}

/// What is said of a message whose frame never left.
fn never_left() -> Came {
    let why = "The message did not leave Weaver Web, and no turn ran.";
    Came {
        why: Some(why.to_owned()),
        ..Came::new(Stage::Refused)
    }
}

/// What is said of a message that nobody heard of again.
fn unheard() -> Came {
    let why = "Weaver Web did not hear what became of the message.";
    Came {
        why: Some(why.to_owned()),
        ..Came::new(Stage::NotKnown)
    }
}

/// **A message that nobody follows is not left waiting**, though its program
/// never asks again: looked for every minute, the first time a minute after the
/// server's start.
pub async fn tell_lost(store: Store, door: Door) {
    loop {
        tokio::time::sleep(COMES_BACK).await;
        if let Err(e) = lost_told(&store, &door).await {
            tracing::error!("the programs' messages under way could not be looked at: {e:#}");
        }
    }
}

pub(crate) async fn lost_told(store: &Store, door: &Door) -> anyhow::Result<()> {
    if door.since.elapsed() < COMES_BACK {
        return Ok(());
    }
    for (agent, program, number) in store.waiting_messages().await? {
        // Followed from before its row stands until its end is written.
        if door.follows(&program, number) {
            continue;
        }
        let agent = agent.parse().map_err(anyhow::Error::msg)?;
        let looked = looked_for(store, door, &agent, &program, number).await;
        // One that cannot be looked for keeps no other from it.
        if let Err(no) = looked
            && no != No::NumberUnknown
        {
            tracing::error!("message {number} of {program} could not be looked for");
        }
    }
    Ok(())
}

/// **A message followed to its answer**, however long the agent takes, and
/// its end written.
async fn followed(store: Store, enqueued: Enqueued, following: Followed) {
    let first = enqueued.first.clone();
    let mut close = enqueued.close().await;
    if let Ok(close) = &mut close
        && let Some(text) = close.text.take()
        && close.run.as_ref().is_none_or(|run| *run == following.run)
    {
        let (program, number) = &following.message;
        let places = following.door.places(program);
        *places.reply.lock().unwrap() = Some(Held {
            number: *number,
            run: following.run.clone(),
            text,
        });
    }
    let came = came(close, &following.run);
    if let Err(e) = store.end_program_message(&first, &came).await {
        tracing::error!("{first}: what came of a program's message could not be written: {e:#}");
    }
}

/// **What the gate's answer says of a message.** Only the agent's own close,
/// or a fault that proves the message never reached it, is an end: any other
/// leaves it not known here, and the agent's trace holds the rest.
/// **A turn of another run is not its own**: the agent had loaded one that
/// Weaver Web had not heard of.
fn came(close: Result<GateClose, TurnError>, run: &str) -> Came {
    let why = |state, why: String| Came {
        why: Some(why),
        ..Came::new(state)
    };
    match close {
        Ok(close) if close.turn.is_some() && close.run.as_deref().is_some_and(|of| of != run) => {
            why(
                Stage::NotKnown,
                "The agent had loaded another run by then, and the message went to that one."
                    .to_owned(),
            )
        }
        Ok(close) => {
            let reason = close.reason.as_deref();
            let said = || close_said(&close.kind, reason);
            let finish = close.finish.clone();
            let answered = || Came {
                cut: finish.filter(|f| matches!(f.as_str(), "length" | "capacity")),
                ..Came::new(Stage::Answered)
            };
            let came = match close.kind.as_str() {
                "answered" => answered(),
                "ended" => Came::new(Stage::NoReply),
                // The turn closed clean, and its trace holds the whole reply.
                "stopped" if reason == Some(TOO_LONG) => answered(),
                "stopped" => why(Stage::Stopped, said()),
                "refused" => why(Stage::Refused, said()),
                _ => why(
                    Stage::NotKnown,
                    "The agent's answer could not be read.".to_owned(),
                ),
            };
            Came {
                turn: close.turn,
                ..came
            }
        }
        Err(TurnError::Gate(fault)) if fault_never_reached(&fault) => why(
            Stage::Refused,
            "The message did not reach the agent, and no turn ran.".to_owned(),
        ),
        Err(_) => why(
            Stage::NotKnown,
            "The line to the agent broke before its answer came.".to_owned(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **The table's order and words**: each refusal has one word, and no two
    /// share one.
    #[test]
    fn each_refusal_has_a_word_of_its_own() {
        let all = [
            No::KeyUnknown,
            No::Busy,
            No::ProgramEnded,
            No::OwnerMayNot,
            No::Malformed("so".to_owned()),
            No::TextTooLong { bytes: 1 },
            No::NumberUnknown,
            No::NumberUsed,
            No::NumberPassed { last: 1 },
            No::NotConnected,
            No::NotLoaded,
            No::AnotherRun {
                run: "r".to_owned(),
            },
            No::Later,
            No::TakesNone,
            No::OneUnderWay { number: 1 },
            No::DayUsed {
                again_at: Utc::now(),
            },
            No::Unavailable,
        ];
        // The rows of the contract's section 7, in its order.
        let page = include_str!("../../docs/project/contract-programs-v1.md");
        let table = page.split("## 7.").nth(1).unwrap();
        let table = table.split("## 8.").next().unwrap();
        let rows: Vec<(&str, &str)> = table
            .lines()
            .filter_map(|line| line.strip_prefix("| `"))
            .map(|line| {
                let mut cells = line.split('|').map(str::trim);
                (
                    cells.next().unwrap().trim_matches('`'),
                    cells.next().unwrap(),
                )
            })
            .filter(|(word, _)| *word != "refused")
            .collect();
        let said: Vec<(&str, String)> = all
            .iter()
            .map(|no| no.said())
            .map(|(word, status, _)| (word, status.as_u16().to_string()))
            .collect();
        let said: Vec<(&str, &str)> = said.iter().map(|(w, s)| (*w, s.as_str())).collect();
        assert_eq!(rows, said);
    }

    #[test]
    fn a_key_is_read_from_its_one_header_alone() {
        let of = |values: &[&str]| {
            let mut headers = HeaderMap::new();
            for value in values {
                headers.append(header::AUTHORIZATION, value.parse().unwrap());
            }
            key_of(&headers).map(str::to_owned)
        };
        assert_eq!(of(&["Bearer wwp_1"]).as_deref(), Some("wwp_1"));
        for none in [
            &[][..],
            &["wwp_1"],
            &["Basic wwp_1"],
            &["Bearer "],
            &["Bearer wwp_1", "Bearer wwp_1"],
        ] {
            assert_eq!(of(none), None, "{none:?}");
        }
    }

    /// **Only the agent's own close or a message that never reached it is an
    /// end.**
    #[test]
    fn a_line_that_broke_is_no_end() {
        let close_of = |of: &str, kind: &str, reason: Option<&str>| {
            Ok(GateClose {
                kind: kind.to_owned(),
                run: Some(of.to_owned()),
                turn: Some("t-1".to_owned()),
                text: None,
                finish: None,
                reason: reason.map(str::to_owned),
                raw: Value::Null,
            })
        };
        let close = |kind: &str, reason: Option<&str>| close_of("r", kind, reason);
        let fault = |kind: &str| {
            Err(TurnError::Gate(crate::link::frames::TurnFault {
                kind: kind.to_owned(),
                message: String::new(),
            }))
        };
        for (said, state) in [
            (close("answered", None), Stage::Answered),
            (close("ended", None), Stage::NoReply),
            (close("stopped", Some(TOO_LONG)), Stage::Answered),
            (close("stopped", Some("directive")), Stage::Stopped),
            (close("refused", Some("full")), Stage::Refused),
            (close("another", None), Stage::NotKnown),
            (close_of("another", "answered", None), Stage::NotKnown),
            (fault("busy"), Stage::Refused),
            (fault("delivery_lost"), Stage::NotKnown),
            (Err(TurnError::Unanswered), Stage::NotKnown),
        ] {
            let shown = format!("{said:?}");
            assert_eq!(came(said, "r").state, state, "{shown}");
        }
    }
}
