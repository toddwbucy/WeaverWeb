//! conforms: web-a-game-is-drawn-as-the-agent-was-told-it
//!
//! **One game of HeroBench** (Spec 6.9): its messages in their order, the
//! board as the agent was told of it up to the open one, and beside it that
//! message and the agent's answer. While the game goes on the page asks for
//! itself anew, and one that is held on an older message stays there.

use askama::Template;
use axum::Router;
use axum::extract::{Path, Query, State as Held};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use serde::Deserialize;
use tokio::time::Instant;

use super::analysis::{Seams, WAITS, address, marks_listed, no_place, play_on, read_turn, replay};
use super::analysis_home::{stands, to_do};
use super::analysis_turn::{Act, TurnView};
use super::benchmark_board::{Board, Known};
use super::gate::Session;
use super::reading::{fault, readable, readable_in_background};
use super::setup::workbench::Go;
use super::unshown::plain;
use crate::analysis::Failed;
use crate::benchmarks::{self, Last, Line, State};
use crate::conversations::Conversation;
use crate::deadline;
use crate::store::catch::RunRow;
use crate::store::{AgentId, Store};
use crate::trace_facts::ReplayKind;

/// The template's own filter: a text of the trace made plain.
mod filters {
    pub fn plain(text: &str, _: &dyn askama::Values) -> askama::Result<String> {
        Ok(crate::surfaces::unshown::plain(text))
    }
}

pub(super) fn routes(seams: Seams) -> Router<Store> {
    Router::new().route(
        "/analysis/benchmarks/{agent}/{run}",
        get(
            move |Held(store): Held<Store>,
                  headers: HeaderMap,
                  Path((agent, run)): Path<(String, String)>,
                  Query(ask): Query<Ask>| {
                let seams = seams.clone();
                async move { page(store, &seams, headers, agent, run, ask).await }
            },
        ),
    )
}

pub(super) fn game_at(agent: &str, run: &str) -> String {
    let run: String = url::form_urlencoded::byte_serialize(run.as_bytes()).collect();
    format!("/analysis/benchmarks/{agent}/{run}")
}

#[derive(Deserialize)]
struct Ask {
    /// The message that the page is held on, by its number. Without one the
    /// page follows the game.
    message: Option<usize>,
    /// The whole map, and not what the agent was told alone.
    #[serde(default)]
    map: bool,
    /// What the page that asks again has drawn already.
    drawn: Option<String>,
    /// It draws its list alone.
    #[serde(default)]
    list: bool,
}

struct Row {
    number: usize,
    /// None on a line that is no message.
    href: Option<String>,
    words: String,
    note: String,
    /// The marks in force on its turn, whoever made them.
    marks: String,
    here: bool,
}

/// The page's own part, which a re-fetch draws anew.
struct GameView {
    goal: String,
    agent: String,
    stands: &'static str,
    played: String,
    rows: Vec<Row>,
    /// Why the list says of no message that it is marked.
    marks_said: Option<String>,
    /// Where the page asks for itself anew, and what of it is drawn then.
    again: Option<(String, &'static str)>,
    /// It is on the newest message, and goes on with it.
    follows: bool,
    live: bool,
    /// The ask was for the list, and that is all that changed.
    list_alone: bool,
    /// The whole map can be drawn.
    map_known: bool,
    board: Board,
    board_title: String,
    board_words: String,
    whole: bool,
    told: String,
    all: String,
    open_title: String,
    said: Vec<String>,
    last: String,
    facts: Vec<(&'static str, String)>,
    beside: Vec<String>,
    turn: Option<TurnView>,
    turn_at: Option<String>,
    /// Once the game is over: a replay up to the open message, and the talk
    /// played on from it.
    replay: Option<String>,
    play_on: Option<String>,
    newest: Option<String>,
    follow_words: &'static str,
    go: Go,
}

#[derive(Template)]
#[template(path = "benchmark_game.html")]
struct GamePage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    g: GameView,
}

#[derive(Template)]
#[template(path = "benchmark_game_whole.html")]
struct Whole {
    g: GameView,
}

#[derive(Template)]
#[template(path = "benchmark_game_list.html")]
struct List {
    g: GameView,
}

const NOT_KEPT: &str = "Weaver Web keeps no such game of this agent.";
const NO_GAME: &str = "This conversation holds no game of HeroBench.";
const NO_PROGRAM: &str = "No program sent a message in this conversation, so these words may be a person's and not a game's.";

const PLAYED_ON: &str = "This talk was played on from an earlier turn, so it stands in no list of conversations. It takes no marks, and it is not replayed from here.";

/// A refusal of a page that asks again stands in the page's own line for it,
/// and what is drawn stays.
fn beside(refused: Response) -> Response {
    let said = match refused.status() {
        StatusCode::UNAUTHORIZED => "You are signed out, so this page does not go on.",
        StatusCode::NOT_FOUND => "This game is not here to read any more.",
        _ => "Weaver Web could not read the game anew. It tries again.",
    };
    let status = match refused.status() {
        StatusCode::INTERNAL_SERVER_ERROR => StatusCode::SERVICE_UNAVAILABLE,
        status => status,
    };
    let mut answer = (status, said).into_response();
    let headers = answer.headers_mut();
    headers.insert("hx-retarget", HeaderValue::from_static("#game-said"));
    headers.insert("hx-reswap", HeaderValue::from_static("textContent"));
    answer
}

async fn page(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    run: String,
    ask: Ask,
) -> Response {
    match ask.drawn.is_some() && headers.contains_key("hx-request") {
        true => match again(store, seams, headers, agent, run, ask).await {
            Ok(drawn) => drawn,
            Err(refused) => beside(refused),
        },
        false => first(store, seams, headers, agent, run, ask)
            .await
            .unwrap_or_else(|refused| refused),
    }
}

fn answered(html: askama::Result<String>) -> Response {
    match html {
        Ok(html) => ([(header::CACHE_CONTROL, "no-store")], Html(html)).into_response(),
        Err(e) => fault(anyhow::Error::new(e)),
    }
}

async fn first(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    run: String,
    ask: Ask,
) -> Result<Response, Response> {
    let (session, id, _) = readable(&store, &seams.policy, &headers, &agent).await?;
    let row = kept(&store, &id, &run).await?;
    let g = drawn(&store, seams, &session, &id, &run, &row, &ask).await?;
    let read = async {
        Ok::<_, anyhow::Error>(GamePage {
            here: "benchmarks",
            admin: store.is_admin(&session.person_id).await?,
            chrome: super::Chrome::of(&store, &session.person_id).await?,
            who: session.name.clone(),
            g,
        })
    };
    Ok(answered(read.await.map_err(fault)?.render()))
}

/// **The page as it asks for itself anew**, which is no use of the session,
/// and is answered with nothing where the trace has not grown.
async fn again(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    run: String,
    ask: Ask,
) -> Result<Response, Response> {
    let (session, id) = readable_in_background(&store, &seams.policy, &headers, &agent).await?;
    let row = kept(&store, &id, &run).await?;
    if ask.drawn.as_deref() == Some(&stand(&row)) {
        return Ok(StatusCode::NO_CONTENT.into_response());
    }
    let g = drawn(&store, seams, &session, &id, &run, &row, &ask).await?;
    if g.list_alone {
        return Ok(answered(List { g }.render()));
    }
    // A held page draws its list alone, until the game ends or the map that
    // it shows proves to be another game's.
    let mut answer = answered(Whole { g }.render());
    answer
        .headers_mut()
        .insert("hx-retarget", HeaderValue::from_static("#game"));
    Ok(answer)
}

/// How far a trace has come, as a page that asks again names it.
fn stand(row: &RunRow) -> String {
    format!(
        "{}{}",
        row.file_bytes,
        if row.is_closed() { "e" } else { "" }
    )
}

async fn kept(store: &Store, id: &AgentId, run: &str) -> Result<RunRow, Response> {
    let row = store.run_named(id, run).await.map_err(fault)?;
    row.filter(|row| row.dropped.is_none())
        .ok_or_else(|| (StatusCode::NOT_FOUND, NOT_KEPT).into_response())
}

/// A message of the game, or its end, with its number on the page.
enum Told<'a> {
    State(&'a State),
    End(&'a benchmarks::End),
    Other(&'a benchmarks::At),
}

impl Told<'_> {
    fn at(&self) -> (&str, Option<&str>) {
        match self {
            Told::State(s) => (&s.run, s.turn.as_deref()),
            Told::End(e) => (&e.run, e.turn.as_deref()),
            Told::Other(o) => (&o.run, o.turn.as_deref()),
        }
    }
}

async fn drawn(
    store: &Store,
    seams: &Seams,
    person: &Session,
    id: &AgentId,
    run: &str,
    row: &RunRow,
    ask: &Ask,
) -> Result<GameView, Response> {
    let place = deadline::before(seams.pages.acquire(), Instant::now() + WAITS).await;
    let Ok(_place) = place else {
        return Err(no_place());
    };
    let failed = |failed: Failed| (StatusCode::SERVICE_UNAVAILABLE, failed.said()).into_response();
    let read = benchmarks::whole(&seams.program, store, &seams.trace_store, id, row).await;
    let lines = read.map_err(fault)?.map_err(failed)?;
    let none = || (StatusCode::NOT_FOUND, NO_GAME).into_response();
    let lines = lines.ok_or_else(none)?;
    let game = benchmarks::game_of(&lines).ok_or_else(none)?;
    let told: Vec<Told> = lines
        .iter()
        .filter_map(|line| match line {
            Line::State(state) => Some(Told::State(state)),
            Line::End(end) => Some(Told::End(end)),
            Line::Other(at) => Some(Told::Other(at)),
            _ => None,
        })
        .collect();
    if told.is_empty() {
        return Err(none());
    }
    let over = row.is_closed();
    // A number that is not there yet, or is none, follows as well.
    let held = ask.message.filter(|n| (1..=told.len()).contains(n));
    let open = held.unwrap_or(told.len()).max(1) - 1;
    let agent = id.as_str();
    let to = |message: Option<usize>, map: bool| {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(message) = message {
            query.append_pair("message", &message.to_string());
        }
        if map {
            query.append_pair("map", "true");
        }
        let query = query.finish();
        let mark = if query.is_empty() { "" } else { "?" };
        format!("{}{mark}{query}", game_at(agent, run))
    };

    let all: Vec<&State> = told.iter().filter_map(state_of).collect();
    let until: Vec<&State> = told[..=open].iter().filter_map(state_of).collect();
    let gap = lines
        .iter()
        .scan(0, |number, line| {
            *number += usize::from(is_message(line));
            Some((*number, line))
        })
        .take_while(|(number, _)| *number <= open)
        .any(|(_, line)| matches!(line, Line::Break {}));
    let board = Board::of(&until, &all, seams.game_map.as_deref(), ask.map, gap);

    let mut said = Vec::new();
    let this = [agent.to_owned()];
    let talk = store.talks_of_programs(&this, Some(run), 1).await;
    let talk = talk.map_err(fault)?.pop();
    if talk.is_none() {
        said.push(NO_PROGRAM.to_owned());
    }
    let next = (open + 1 < told.len()).then_some(open + 2);
    let (of, turn) = told[open].at();
    // The name says it too, and stands before the start of the trace is read.
    let played_on = row.facts.replay.is_some() || ReplayKind::named(run).is_some();
    if played_on {
        said.push(PLAYED_ON.to_owned());
    }
    // The answer to the closing message may still be on its way.
    let mut answering = game.reached.is_some() && next.is_none();
    let disproved = ask.map && board.map != Known::Whole;
    let list_alone = ask.list && next.is_some() && !over && game.reached.is_none() && !disproved;
    let mut view = None;
    let mut typed = false;
    let conversation = Conversation::of(row.clone()).filter(|c| c.run == of && !list_alone);
    if let Some((turn, conversation)) = turn.zip(conversation) {
        let read = read_turn(store, seams, id, &conversation, turn).await;
        match read.map_err(fault)? {
            Ok((_, exchange)) => {
                let ran = conversation.ran(&seams.trace_store, id, turn).await;
                typed = exchange.typed().is_some();
                answering &= !exchange.is_over();
                let operates = store.operates(&person.person_id, id).await;
                view = Some(exchange.view(ran, operates.map_err(fault)?));
            }
            Err(failed) => said.push(failed.said()),
        }
    }
    let live = !over && (game.reached.is_none() || answering);
    // The list goes without its marks where they cannot be read, and says so.
    let (marks, marks_said) = match marks_listed(seams, id).await {
        Ok(marks) => (marks, None),
        Err(failed) => (Default::default(), Some(failed.said())),
    };
    let once_more = turn.filter(|_| over && typed && !played_on);
    let owner = store.agent(id).await.map_err(fault)?;
    let on = if ask.map { "&map=true" } else { "" };
    let again = live.then(|| {
        let drawn = stand(row);
        match (held, next) {
            (Some(held), Some(_)) => (
                format!(
                    "{}?message={held}{}&list=true&drawn={drawn}",
                    game_at(agent, run),
                    if disproved { "" } else { on }
                ),
                "#game-list",
            ),
            (Some(held), None) => (
                format!("{}?message={held}{on}&drawn={drawn}", game_at(agent, run)),
                "#game",
            ),
            (None, _) => (
                format!("{}?drawn={drawn}{on}", game_at(agent, run)),
                "#game",
            ),
        }
    });
    let number = open + 1;
    Ok(GameView {
        goal: to_do(&game.goal),
        agent: owner.map_or_else(String::new, |a| format!("{}/{}", a.r#box, a.name)),
        stands: stands(&game, over),
        played: talk.map_or_else(String::new, |t| {
            format!("played by {}", t.players.join("; "))
        }),
        rows: rows(&lines, number, live, |n| {
            let (of, turn) = told[n - 1].at();
            let marks = turn.and_then(|turn| marks.on(of, turn));
            (to(Some(n), ask.map), marks.unwrap_or_default())
        }),
        marks_said,
        again,
        follows: held.is_none(),
        live,
        list_alone,
        board_title: format!("The board at message {number}"),
        board_words: board_words(&board, ask.map, gap),
        map_known: board.map == Known::Whole,
        whole: ask.map,
        told: to(held, false),
        all: to(held, true),
        board,
        open_title: format!("Message {number}"),
        said,
        last: match &told[open] {
            Told::State(state) => whole_last(&state.last),
            Told::End(end) => format!(
                "{} {} The game is over.",
                whole_last(&end.last),
                match end.reached {
                    true => "The task is done.",
                    false => "The task is not done.",
                }
            ),
            Told::Other(_) => {
                "This message is none of the game's, or the trace does not hold its words."
                    .to_owned()
            }
        },
        facts: state_of(&told[open]).map(facts).unwrap_or_default(),
        beside: state_of(&told[open])
            .map(|state| state.beside.iter().map(|line| plain(line)).collect())
            .unwrap_or_default(),
        turn: view,
        turn_at: turn
            .filter(|_| !played_on)
            .map(|turn| address(agent, of, Some(turn))),
        replay: once_more.and_then(|turn| replay(seams, id, of, turn)),
        play_on: once_more.and_then(|turn| play_on(seams, id, of, turn)),
        newest: held
            .filter(|_| live || next.is_some())
            .map(|_| to(None, ask.map)),
        follow_words: match (held, live) {
            (None, true) => "The page follows the game. Open an older message to stay on it.",
            (Some(_), true) => "The page stays on this message while the game goes on.",
            _ => "Keys: Up and Down go to another message.",
        },
        go: match next {
            Some(next) => Go::Link {
                words: "Next message",
                href: to(Some(next), ask.map),
            },
            None => Go::Held {
                words: "Next message",
                why: match live {
                    true => "This is the newest message.",
                    false => "This is the last message.",
                }
                .to_owned(),
            },
        },
    })
}

/// Whether the line is one of those that the page numbers.
fn is_message(line: &Line) -> bool {
    matches!(line, Line::State(_) | Line::End(_) | Line::Other(_))
}

fn state_of<'a>(told: &Told<'a>) -> Option<&'a State> {
    match told {
        Told::State(state) => Some(state),
        _ => None,
    }
}

/// The list: each message by what the game told of the action before it.
fn rows(
    lines: &[Line],
    open: usize,
    live: bool,
    of: impl Fn(usize) -> (String, String),
) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut number = 0;
    let newest = lines.iter().rposition(is_message);
    for (at, line) in lines.iter().enumerate() {
        let (words, mut note) = match line {
            Line::State(state) => last(&state.last),
            Line::End(end) => (
                "The game is over".to_owned(),
                match end.reached {
                    true => "The task is done".to_owned(),
                    false => "The task is not done".to_owned(),
                },
            ),
            Line::Other(_) => (
                "Another message".to_owned(),
                "It is none of the game's".to_owned(),
            ),
            Line::Flush {} | Line::Break {} => {
                rows.push(Row {
                    number: 0,
                    href: None,
                    words: match line {
                        Line::Flush {} => "The agent's working memory was emptied here.",
                        _ => "Some of the trace is missing here, so a message may be too.",
                    }
                    .to_owned(),
                    note: String::new(),
                    marks: String::new(),
                    here: false,
                });
                continue;
            }
            Line::Game { .. } | Line::Unknown => continue,
        };
        number += 1;
        if let (true, true, Line::State(state)) = (live, newest == Some(at), line) {
            let more = match state.waits || state.answered == Some(true) {
                true => "The agent has answered",
                false => "The agent has not answered yet",
            };
            note = match note.is_empty() {
                true => more.to_owned(),
                false => format!("{note}. {more}"),
            };
        }
        let (href, marks) = of(number);
        rows.push(Row {
            number,
            href: Some(href),
            words,
            note,
            marks,
            here: number == open,
        });
    }
    rows
}

/// **What the game told of the action before**, in a few words and what came
/// of it. The action may have been told of before, so nothing here counts it.
fn last(last: &Last) -> (String, String) {
    let action = || {
        let action = last.action.as_deref().map(plain);
        action.unwrap_or_else(|| "An action that is not named".to_owned())
    };
    match last.what.as_str() {
        "new" => ("A new game".to_owned(), String::new()),
        "taken" => (action(), "It worked".to_owned()),
        "refused" => (
            action(),
            match last.why.as_deref() {
                Some(why) => format!("The game refused it: {}", plain(why)),
                None => "The game refused it".to_owned(),
            },
        ),
        "lost_fight" => (action(), "The fight was lost".to_owned()),
        "nothing_done" => ("Nothing was done".to_owned(), nothing(last)),
        other => (action(), plain(other)),
    }
}

/// Why the answer before it moved nothing.
fn nothing(last: &Last) -> String {
    match (last.why.as_deref(), last.actions) {
        (Some("no_action"), _) => "The answer named no action".to_owned(),
        (Some("no_action_after_the_word"), _) => {
            "The answer held the word for an action, and none after it".to_owned()
        }
        (Some("more_than_one_action"), Some(n)) => format!("The answer named {n} actions"),
        (Some("more_than_one_action"), None) => "The answer named more than one action".to_owned(),
        (Some("too_many_at_once"), _) => "The answer asked for too many at once".to_owned(),
        (Some("cut_off"), _) => "The answer was cut off".to_owned(),
        (Some("stopped"), _) => "The turn ended with no answer".to_owned(),
        (Some("no_reply"), _) => "The agent gave no answer".to_owned(),
        (Some(other), _) => plain(other),
        (None, _) => String::new(),
    }
}

fn whole_last(of: &Last) -> String {
    let (words, note) = last(of);
    match note.trim_end_matches('.') {
        "" => format!("{words}."),
        note => format!("{words}. {note}."),
    }
}

fn facts(state: &State) -> Vec<(&'static str, String)> {
    let (x, y) = state.at;
    let counted = |of: &[(String, i64)]| {
        let each = of.iter().map(|(name, n)| format!("{} {n}", plain(name)));
        let each: Vec<String> = each.collect();
        match each.is_empty() {
            true => "nothing".to_owned(),
            false => each.join(", "),
        }
    };
    let mut facts = vec![("It stands at", format!("{x},{y}"))];
    facts.extend(state.health.map(|health| ("Health", health.to_string())));
    facts.push(("It holds", counted(&state.bag)));
    if let Some(worn) = &state.worn {
        let each = worn
            .iter()
            .map(|(slot, item)| format!("{} {}", plain(slot), plain(item)));
        let each: Vec<String> = each.collect();
        let worn = match each.is_empty() {
            true => "nothing".to_owned(),
            false => each.join(", "),
        };
        facts.push(("It wears", worn));
    }
    if !state.levels.is_empty() {
        facts.push(("Its levels", counted(&state.levels)));
    }
    facts
}

fn board_words(board: &Board, whole: bool, gap: bool) -> String {
    let told = board.tiles.iter().filter(|t| !t.fogged).count();
    let stands = match board.stands {
        Some((x, y)) => format!("The ring is the agent, at {x},{y}. "),
        None => String::new(),
    };
    let told = match told {
        1 => "It was told of 1 tile".to_owned(),
        n => format!("It was told of {n} tiles"),
    };
    let gap = match gap {
        true => " Some of the trace is missing, so it may have been told of more.",
        false => "",
    };
    let rest = match (board.map, whole) {
        (Known::Another, _) => {
            ". This game has another map than the one Weaver Web was given, so only those are drawn."
        }
        (Known::Nothing, _) => {
            ". Weaver Web was given no map of the game, so only those are drawn."
        }
        (Known::Whole, true) => ". The pale ones are the others.",
        (Known::Whole, false) => ", and only those are drawn.",
    };
    format!("{stands}{told}{rest}{gap}")
}
