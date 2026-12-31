//! conforms: web-the-bar-stands-in-two-rows
//! conforms: web-a-game-is-listed-as-the-analysis-program-reads-it
//!
//! **Analysis, by the menu at the top** (Spec 6.9): the agents whose past
//! conversations a person may look at, each opening its Analysis tab, and the
//! games that a program played with them.

use askama::Template;
use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use chrono::Utc;
use tokio::time::Instant;

use super::analysis::{Seams, WAITS, began, no_place};
use super::reading::{fault, session_of};
use crate::analysis::Failed;
use crate::benchmarks::{Game, Goal};
use crate::conversations;
use crate::deadline;
use crate::store::{AgentId, Store};

/// One agent of the list.
struct Row {
    href: String,
    label: String,
    /// When its latest conversation began, none where it has had none.
    latest: Option<String>,
}

#[derive(Template)]
#[template(path = "analysis_home.html")]
struct HomePage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    rows: Vec<Row>,
}

pub(super) fn routes(seams: Seams) -> Router<Store> {
    let games = seams.clone();
    super::benchmark_game::routes(seams.clone())
        .route(
            "/analysis",
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = seams.clone();
                async move { home(store, &seams, headers).await }
            }),
        )
        .route(
            "/analysis/benchmarks",
            get(move |State(store): State<Store>, headers: HeaderMap| {
                let seams = games.clone();
                async move { benchmarks(store, &seams, headers).await }
            }),
        )
}

/// **The agents a person holds a grant on, and no other**, a retired one left
/// out (Spec 2.8): one who holds none
/// is told that alone, and not that there are agents.
async fn home(store: Store, seams: &Seams, headers: HeaderMap) -> Response {
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let read = async {
        let now = Utc::now();
        let mut rows = Vec::new();
        for agent in store.standing_agents(&session.person_id).await? {
            let id: AgentId = agent
                .agent_id
                .as_str()
                .parse()
                .map_err(anyhow::Error::msg)?;
            let latest = conversations::listed(&store, &id, None).await?;
            let latest = latest.and_then(|page| page.conversations.into_iter().next());
            rows.push(Row {
                href: format!("/workbench/analysis/{}", id.as_str()),
                label: format!("{}/{}", agent.r#box, agent.name),
                latest: latest.map(|latest| began(latest.began, now)),
            });
        }
        Ok::<_, anyhow::Error>(HomePage {
            here: "conversations",
            admin: store.is_admin(&session.person_id).await?,
            chrome: super::Chrome::of(&store, &session.person_id).await?,
            who: session.name.clone(),
            rows,
        })
    };
    let drawn = read.await.and_then(|page| Ok(page.render()?));
    drawn.map_or_else(fault, |html| Html(html).into_response())
}

/// The talks of programs that the list looks at.
const LISTED: usize = 30;
/// **How long a page looks for games.** What it has not read by then it says,
/// and what it has read is kept, so the next page goes on from there.
const LOOKS: std::time::Duration = std::time::Duration::from_secs(8);

struct GameRow {
    href: String,
    began: String,
    agent: String,
    players: String,
    goal: String,
    messages: i64,
    stands: &'static str,
}

#[derive(Template)]
#[template(path = "benchmarks.html")]
struct BenchmarksPage {
    here: &'static str,
    who: String,
    admin: bool,
    chrome: super::Chrome,
    rows: Vec<GameRow>,
    /// What the list does not show, and why.
    said: Vec<String>,
    /// This server's address for the command, where it is configured.
    web: String,
}

/// `GET /analysis/benchmarks`: the games of HeroBench that programs played
/// with the agents a person may read, and how to start one.
async fn benchmarks(store: Store, seams: &Seams, headers: HeaderMap) -> Response {
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let place = deadline::before(seams.pages.acquire(), Instant::now() + WAITS).await;
    let Ok(_place) = place else {
        return no_place();
    };
    let read = async {
        let (rows, said) = games(&store, seams, &session.person_id).await?;
        Ok::<_, anyhow::Error>(BenchmarksPage {
            here: "benchmarks",
            admin: store.is_admin(&session.person_id).await?,
            chrome: super::Chrome::of(&store, &session.person_id).await?,
            who: session.name.clone(),
            rows,
            said,
            web: seams
                .policy
                .origin
                .clone()
                .unwrap_or_else(|| "URL".to_owned()),
        })
    };
    let drawn = read.await.and_then(|page| Ok(page.render()?));
    drawn.map_or_else(fault, |html| Html(html).into_response())
}

/// What is known of one talk.
enum Look {
    /// The time was over before it.
    Later,
    Unread,
    At(Option<Game>),
}

async fn games(
    store: &Store,
    seams: &Seams,
    person: &str,
) -> anyhow::Result<(Vec<GameRow>, Vec<String>)> {
    let agents = store.standing_agents(person).await?;
    let ids: Vec<String> = agents.iter().map(|a| a.agent_id.to_string()).collect();
    let mut talks = store
        .talks_of_programs(&ids, None, LISTED as i64 + 1)
        .await?;
    let older = talks.len() > LISTED;
    talks.truncate(LISTED);
    let (now, until) = (Utc::now(), Instant::now() + LOOKS);
    let (mut rows, mut said) = (Vec::new(), Vec::new());
    let (mut dropped, mut untraced) = (0, 0);
    let mut traced = Vec::new();
    for talk in talks {
        let id: AgentId = talk.agent_id.parse().map_err(anyhow::Error::msg)?;
        match store.run_named(&id, &talk.run).await? {
            None => untraced += 1,
            Some(run) if run.dropped.is_some() => dropped += 1,
            Some(run) => traced.push((talk, id, run)),
        }
    }
    // What is known already costs nothing, and one that failed the last time
    // waits for the others.
    let games = &seams.games;
    let known = |(_, id, run): &(_, AgentId, _)| games.held(id, run).map_or(Look::Later, Look::At);
    let mut looks: Vec<Look> = traced.iter().map(known).collect();
    let later = |look: &Look| matches!(look, Look::Later);
    let mut due: Vec<usize> = (0..traced.len()).filter(|n| later(&looks[*n])).collect();
    due.sort_by_key(|n| games.failed_before(&traced[*n].1, &traced[*n].2));
    for n in due {
        if Instant::now() >= until {
            break;
        }
        let (_, id, run) = &traced[n];
        let game = games.of(&seams.program, store, &seams.trace_store, (id, run), until);
        looks[n] = match game.await? {
            Ok(game) => Look::At(game),
            Err(Failed::Busy) if Instant::now() >= until => Look::Later,
            Err(failed) => {
                let failed = failed.said();
                if !said.contains(&failed) {
                    said.push(failed);
                }
                Look::Unread
            }
        };
    }
    let count = |of: fn(&Look) -> bool| looks.iter().filter(|look| of(look)).count();
    let others = count(|look| matches!(look, Look::At(None)));
    let unread = count(|look| matches!(look, Look::Unread));
    let later = count(|look| matches!(look, Look::Later));
    for ((talk, id, run), look) in traced.iter().zip(&looks) {
        let Look::At(Some(game)) = look else {
            continue;
        };
        let agent = agents.iter().find(|a| a.agent_id == *id);
        rows.push(GameRow {
            href: super::benchmark_game::game_at(id.as_str(), &talk.run),
            began: began(Some(talk.began), now),
            agent: agent.map_or_else(String::new, |a| format!("{}/{}", a.r#box, a.name)),
            players: talk.players.join("; "),
            goal: to_do(&game.goal),
            messages: talk.messages,
            stands: stands(game, run.is_closed()),
        });
    }
    let counted = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(one.to_owned()),
        n => Some(format!("{n} {many}")),
    };
    said.extend(counted(
        unread,
        "1 talk of a program could not be read.",
        "talks of programs could not be read.",
    ));
    said.extend(counted(
        others,
        "1 other talk of a program is no game of HeroBench.",
        "other talks of programs are no games of HeroBench.",
    ));
    said.extend(counted(
        dropped,
        "The trace of 1 talk was removed, so nothing is known of it.",
        "talks had their trace removed, so nothing is known of them.",
    ));
    said.extend(counted(
        untraced,
        "Weaver Web holds no trace of 1 talk, so nothing is known of it.",
        "talks have no trace on Weaver Web, so nothing is known of them.",
    ));
    said.extend(counted(
        later,
        "1 talk is not read yet. Open this page again in a moment.",
        "talks are not read yet. Open this page again in a moment.",
    ));
    if older {
        said.push(format!(
            "Only the latest {LISTED} talks of programs are looked at."
        ));
    }
    Ok((rows, said))
}

/// What is to be done, in words. A word of the program's that this page does
/// not know stands as it is.
pub(super) fn to_do(goal: &Goal) -> String {
    let what = super::unshown::plain(&goal.what);
    match goal.act.as_str() {
        "craft" => format!("Make {what}"),
        "fight" => format!("Defeat {what}"),
        other => format!("{} {what}", super::unshown::plain(other)),
    }
}

pub(super) fn stands(game: &Game, over: bool) -> &'static str {
    match (game.reached, over) {
        (Some(true), _) => "Done",
        (Some(false), _) => "Over, and not done",
        (None, true) => "Broken off",
        (None, false) => "Under way, or broken off",
    }
}
