//! conforms: web-a-game-is-listed-as-the-analysis-program-reads-it
//!
//! **The list of games** (Spec 6.9), against the analysis program itself. The
//! messages are the driver's own words for a task that is made up
//! (`tests/fixtures/herobench-messages.ndjson`, eight lines of the file that
//! WeaverAnalysis holds its reading to at `0bd6ef94`).

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::{send_as, signed_in};
use crate::analysis_press_tests::{answered, form_of, seams_of};
use crate::analysis_tab_tests::{chained, holds, lacks, laid, words};
use crate::analysis_tests::installed;
use crate::link::frames::capability;
use crate::passkeys_tests::authenticator;
use crate::program_door_tests::made;
use crate::verbs_tests::{Operated, operated, operated_saying};

const MESSAGES: &str = include_str!("../tests/fixtures/herobench-messages.ndjson");

fn said(name: &str) -> String {
    let read = |line: &str| serde_json::from_str::<Value>(line).unwrap();
    let line = MESSAGES.lines().map(read).find(|line| line["name"] == name);
    line.unwrap()["text"].as_str().unwrap().to_owned()
}

/// A run that was asked `messages`, one to a turn, each answered.
fn talk(run: &str, messages: &[&str]) -> String {
    talk_with(run, messages, None)
}

/// The same, where `wrong` happened in each turn.
fn talk_with(run: &str, messages: &[&str], wrong: Option<(&str, Value)>) -> String {
    let mut events = vec![json!({"kind": "load", "payload": {}})];
    for (n, text) in messages.iter().enumerate() {
        let turn = format!("t-{}", n + 1);
        let steps = [
            ("turn.started", json!({"request": text})),
            (
                "message.user",
                json!({"content": [{"type": "text", "text": text}]}),
            ),
        ];
        let closed = json!({"close": "clean", "reply": {"decode": 1}});
        let steps = steps.into_iter().chain(wrong.clone());
        for (kind, payload) in steps.chain([("turn.closed", closed)]) {
            events.push(json!({"turn": turn, "kind": kind, "payload": payload}));
        }
    }
    let whole = events.into_iter().enumerate().map(|(n, mut event)| {
        event["session"] = json!("s");
        event["run"] = json!(run);
        event["sequence"] = json!(n.to_string());
        event["wall_ms"] = json!(1_798_000_000_000_i64 + n as i64);
        event.to_string()
    });
    let events: Vec<String> = whole.collect();
    let events: Vec<&str> = events.iter().map(String::as_str).collect();
    chained(run, &events, true)
}

/// `messages` of the program in `run`, sent `ago`.
async fn sent(o: &Operated, program: &str, run: &str, messages: i64, state: &str, ago: &str) {
    let number: i64 = sqlx::query_scalar("SELECT count(*) FROM program_message")
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap();
    for n in 1..=messages {
        sqlx::query(
            "INSERT INTO program_message (program_id, number, run, text_sha256, text_bytes, \
             first_record, state, sent_at, ended_at) SELECT $1, $2, $3, repeat('0', 64), 1, \
             'au-' || lpad(to_hex($2), 16, '0'), $4, now() - $5::interval, now()",
        )
        .bind(program)
        .bind(number + n)
        .bind(run)
        .bind(state)
        .bind(ago)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    }
}

async fn listed(o: &Operated, session: &str) -> String {
    let uri = "/analysis/benchmarks";
    let (status, _, page) = send_as(&o.rig.app, "GET", uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    page
}

const RUNS: [&str; 5] = [
    "2026-12-20T09:15:00.000Z-a1-0000000000000001",
    "2026-12-21T09:15:00.000Z-a1-0000000000000002",
    "2026-12-22T09:15:00.000Z-a1-0000000000000003",
    "2026-12-23T09:15:00.000Z-a1-0000000000000004",
    "2026-12-24T09:15:00.000Z-a1-0000000000000005",
];

/// **A game stands in the list as the analysis program reads it**, the newest
/// first: its task, how many messages it took and how it stands. A program's
/// talk that is none, or whose trace a person removed, is counted and not
/// drawn, and nobody is told of a game of an agent that they may not read.
#[tokio::test]
async fn a_game_is_listed_as_the_program_reads_it() {
    let Some(_) = installed("a_game_is_listed") else {
        return;
    };
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    holds(&listed(&o, &o.bea_session).await, &["No game is here yet."]);
    let (program, _) = made(&o, 100).await;
    let (new, taken) = (said("new"), said("taken"));
    for (n, messages) in [
        vec![new.as_str(), &taken, &said("reached")],
        vec![&new, &said("not reached")],
        vec![&new, &taken],
        vec!["Good morning."],
        vec![&new],
    ]
    .iter()
    .enumerate()
    {
        let trace = talk(RUNS[n], messages);
        laid(&o, n as u64 + 1, RUNS[n], &trace, "").await;
        let ago = format!("{} days", 9 - n);
        sent(
            &o,
            &program,
            RUNS[n],
            messages.len() as i64,
            "answered",
            &ago,
        )
        .await;
    }
    // A message that never reached the agent began no game.
    sent(&o, &program, "never", 1, "refused", "1 day").await;
    // And of this one no trace came.
    sent(&o, &program, "unheld", 1, "answered", "1 day").await;
    sqlx::query("ALTER TABLE trace.run DISABLE TRIGGER USER")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let dropped = "UPDATE trace.run SET dropped_by = $1, dropped_at = now(), \
                   dropped_record = (SELECT max(audit_id::text) FROM audit) WHERE run_n = 5";
    sqlx::query(dropped)
        .bind(&o.bea)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let page = listed(&o, &o.bea_session).await;
    holds(
        &page,
        &[
            "Make plum_spoon 2 Broken off example, of bea",
            "Make plum_spoon 2 Over, and not done example, of bea",
            "Make plum_spoon 3 Done example, of bea",
            "1 other talk of a program is no game of HeroBench.",
            "The trace of 1 talk was removed, so nothing is known of it.",
            "Weaver Web holds no trace of 1 talk, so nothing is known of it.",
        ],
    );
    let drawn = words(&page);
    assert!(drawn.find("Broken off") < drawn.find("Over, and not done"));
    assert!(drawn.find("Over, and not done") < drawn.find(" 3 Done"));
    assert_eq!(drawn.matches("plum_spoon").count(), 3, "{drawn}");
    let first = format!(
        "/analysis/benchmarks/{}/{}",
        o.karl,
        RUNS[0].replace(':', "%3A")
    );
    assert!(page.contains(&first), "{page}");
    holds(
        &page,
        &["python3 play.py start GAME.jsonl", "add --ca CERTIFICATE"],
    );

    let app = &o.rig.app;
    let (_, eve) = signed_in(app, o.rig.store(), &mut authenticator(), "eve").await;
    let hers = listed(&o, &eve).await;
    lacks(&hers, &["plum_spoon", "karl", "example, of"]);
    holds(&hers, &["No game is here yet."]);

    // A retired agent's games leave the list, and the address of each still
    // answers (Spec 2.8; the operator's word of 2026-12-31).
    sqlx::query("UPDATE agent SET gate_state = 'revoked', admin_state = 'revoked'")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    lacks(&listed(&o, &o.bea_session).await, &["plum_spoon"]);
    let (status, page) = opened(&o, RUNS[0], "", false).await;
    assert_eq!(status, StatusCode::OK, "{page}");
}

async fn opened(o: &Operated, run: &str, query: &str, polled: bool) -> (StatusCode, String) {
    let uri = format!("/analysis/benchmarks/{}/{run}{query}", o.karl);
    let mut request = axum::http::Request::get(uri)
        .header("cookie", format!("__Host-weaver_session={}", o.bea_session));
    if polled {
        request = request.header("hx-request", "true");
    }
    let request = request.body(axum::body::Body::empty()).unwrap();
    let answer = tower::ServiceExt::oneshot(o.rig.app.clone(), request).await;
    let answer = answer.unwrap();
    let status = answer.status();
    let body = axum::body::to_bytes(answer.into_body(), 4 * 1024 * 1024).await;
    (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
}

/// The page over a map of the made-up game, nine tiles by ten, with `rocks`
/// where the game has its rocks.
fn with_map(o: &mut Operated, rocks: &str) {
    let mut tiles = Vec::new();
    for (x, y) in (-4..=4).flat_map(|x| (-4..=5).map(move |y| (x, y))) {
        let content = match (x, y) {
            (-3, 4) => json!({"type": "grand_exchange", "code": "grand_exchange"}),
            (1, -1) => json!({"type": "resource", "code": rocks}),
            (2, 0) => json!({"type": "workshop", "code": "weaponcrafting"}),
            (3, 3) => json!({"type": "monster", "code": "bog_rat"}),
            _ => Value::Null,
        };
        tiles.push(json!({"name": "Forest", "x": x, "y": y, "content": content}));
    }
    let dir = crate::test_dir::tempdir().unwrap();
    let file = dir.path().join("maps.json");
    std::fs::write(&file, Value::from(tiles).to_string()).unwrap();
    let program = std::env::var("WEAVER_ANALYSIS").unwrap();
    let seams = seams_of(o, std::path::Path::new(&program));
    let seams = seams.with_map(Some(&file)).unwrap();
    o.rig.app = crate::surfaces::analysis::routes(seams, o.rig.listener.clone())
        .with_state(o.rig.store().clone());
}

/// **The board is what the agent was told up to the open message**: a tile
/// that it was not told of is drawn on the whole map alone, and pale. A
/// message is told of as the game told it, and the page goes from one to the
/// next.
#[tokio::test]
async fn a_game_is_drawn_as_the_agent_was_told_it() {
    let Some(_) = installed("a_game_is_drawn") else {
        return;
    };
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let (program, _) = made(&o, 100).await;
    let of = ["new", "taken", "refused", "on a resource", "with a bag"];
    let of = [&of[..], &["three actions", "reached"]].concat();
    let texts: Vec<String> = of.into_iter().map(said).collect();
    let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    laid(&o, 1, RUNS[0], &talk(RUNS[0], &texts), "").await;
    sent(&o, &program, RUNS[0], 7, "answered", "1 day").await;

    // Without the game's own file there is no whole map.
    let (status, page) = opened(&o, RUNS[0], "?message=1&map=true", false).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    holds(
        &page,
        &[
            "Make plum_spoon",
            "Done",
            "played by example, of bea",
            "The board at message 1",
            "It was told of 4 tiles. Weaver Web was given no map of the game",
            "The game told it A new game.",
            "Health 120",
        ],
    );
    lacks(&page, &["The whole map", "ogre"]);
    assert_eq!(page.matches("<g class=\"tile").count(), 4, "{page}");

    let (_, page) = opened(&o, RUNS[0], "?message=3", false).await;
    holds(
        &page,
        &[
            "move 3 0. The game refused it: Destination (3,0) is not adjacent. Move one tile.",
            "It was told of 5 tiles",
            "Next message",
            "It stands at 1,0",
        ],
    );
    let (_, page) = opened(&o, RUNS[0], "", false).await;
    holds(
        &page,
        &[
            "Message 7",
            "craft plum_spoon 1. It worked. The task is done. The game is over.",
            "The answer named 3 actions",
            "This is the last message.",
        ],
    );
    lacks(&page, &["The page follows the game"]);
    assert!(
        !page.contains("every 3s"),
        "a game that is over asks no more"
    );

    // With the game's map the rest of it can be drawn, and is named as such.
    let whole_app = o.rig.app.clone();
    for (rocks, known) in [("plum_rocks", true), ("fig_rocks", false)] {
        with_map(&mut o, rocks);
        let (_, page) = opened(&o, RUNS[0], "?message=1&map=true", false).await;
        if !known {
            holds(&page, &["This game has another map"]);
            lacks(&page, &["The whole map", "bog_rat"]);
            continue;
        }
        holds(&page, &["The whole map", "bog_rat at 3,3 (not told)"]);
        assert_eq!(page.matches("<g class=\"tile").count(), 90, "{page}");
        assert_eq!(page.matches(" fogged\"").count(), 86, "{page}");
        let (_, page) = opened(&o, RUNS[0], "?message=1", false).await;
        holds(&page, &["The whole map", "and only those are drawn."]);
        lacks(&page, &["bog_rat"]);
    }

    o.rig.app = whole_app;

    // Another person's agent answers as one that is not there.
    let (_, eve) = signed_in(&o.rig.app, o.rig.store(), &mut authenticator(), "eve").await;
    let uri = format!("/analysis/benchmarks/{}/{}", o.karl, RUNS[0]);
    let (status, _, _) = send_as(&o.rig.app, "GET", &uri, None, &eve).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = opened(&o, "none", "", false).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **A game that is over is marked, replayed and played on from**, and the
/// page says that the game does not go back. While it goes on, or where the
/// agent's appliance takes neither, nothing is offered.
#[tokio::test]
async fn a_game_that_is_over_is_looked_into() {
    let Some(_) = installed("a_game_that_is_over") else {
        return;
    };
    let both = [capability::REPLAY, capability::PLAY_ON];
    for (states, offered) in [(&both[..], true), (&[][..], false)] {
        let lines = ["show", "replay", "unload", "load"];
        let Some(o) = operated_saying(&lines, states).await else {
            return;
        };
        let (program, _) = made(&o, 100).await;
        let texts = [said("new"), said("taken"), said("reached")];
        let texts = texts.each_ref().map(String::as_str);
        laid(&o, 1, RUNS[0], &talk(RUNS[0], &texts), "").await;
        sent(&o, &program, RUNS[0], 3, "answered", "1 day").await;
        lacks(&opened(&o, RUNS[0], "", false).await.1, &["Marked:"]);
        let form = form_of(RUNS[0], "t-2", &[("press", "correct")]);
        let (status, _, column) = answered(&o, &o.bea_session, form).await;
        assert_eq!(status, StatusCode::OK, "{column}");

        let (_, second) = opened(&o, RUNS[0], "?message=2", false).await;
        let drawn = words(&second);
        assert_eq!(drawn.matches("Marked:").count(), 1, "{drawn}");
        let offers = [
            "Replay to here",
            "Play on from here",
            "The game does not go back.",
        ];
        if !offered {
            lacks(&second, &offers);
            continue;
        }
        holds(&second, &offers);
        // The page keeps the focus on a link by its name when it is drawn anew.
        let game = second.split_once("<div id=\"game\"").unwrap().1;
        for link in game.split("<a ").skip(1) {
            let link = link.split_once('>').unwrap().0;
            assert!(link.contains("id=\""), "{link}");
        }
        let (_, first) = opened(&o, RUNS[0], "?message=1", false).await;
        holds(&first, &offers[..1]);
        lacks(&first, &offers[1..]);

        sqlx::query("ALTER TABLE trace.run DISABLE TRIGGER USER")
            .execute(&o.rig.store().pool)
            .await
            .unwrap();
        sqlx::query("UPDATE trace.run SET end_reason = NULL, end_hash = NULL")
            .execute(&o.rig.store().pool)
            .await
            .unwrap();
        let (_, open) = opened(&o, RUNS[0], "?message=2", false).await;
        lacks(&open, &offers);
    }
}

/// **What may hold a path of the operator's machine is shown to an operator of the
/// agent alone** (Spec 6.7), on a game's page as on the Analysis tab.
///
/// Perturbation: in `benchmark_game::drawn`, take every reader for an operator.
#[tokio::test]
async fn what_went_wrong_in_a_game_is_shown_whole_to_an_operator_alone() {
    let Some(_) = installed("what_went_wrong_in_a_game") else {
        return;
    };
    let Some(o) = operated_saying(&["show"], &[]).await else {
        return;
    };
    let (program, _) = made(&o, 100).await;
    let refused = json!({"seam": "decode", "asked": {"ask": "open"},
        "refusal": {"kind": "overflow", "resident": 9, "requested": 8, "capacity": 7}});
    let trace = talk_with(RUNS[0], &[&said("new")], Some(("refusal", refused)));
    laid(&o, 1, RUNS[0], &trace, "").await;
    sent(&o, &program, RUNS[0], 1, "answered", "1 day").await;
    let more = "More is recorded of it, and a person who operates this agent can read it here.";
    let (_, operated) = opened(&o, RUNS[0], "", false).await;
    holds(&operated, &["decode, overflow.", "capacity 7"]);
    lacks(&operated, &[more]);

    let store = o.rig.store().clone();
    let (cal, cals) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = crate::host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let uri = format!("/analysis/benchmarks/{}/{}", o.karl, RUNS[0]);
    let (status, _, read) = send_as(&o.rig.app, "GET", &uri, None, &cals).await;
    assert_eq!(status, StatusCode::OK, "{read}");
    holds(&read, &["decode, overflow.", more]);
    lacks(&read, &["capacity"]);
}

/// **A second game in the same talk stands for itself**, and one in a talk
/// that was played on is read by its own run, takes no mark and leads to no
/// page that knows no such conversation.
#[tokio::test]
async fn a_second_game_and_a_played_on_one_are_read() {
    let Some(_) = installed("a_second_game") else {
        return;
    };
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let (program, _) = made(&o, 100).await;
    let texts = [said("new"), said("taken"), said("reached"), said("new")];
    let texts = texts.each_ref().map(String::as_str);
    laid(&o, 1, RUNS[0], &talk(RUNS[0], &texts), "").await;
    sent(&o, &program, RUNS[0], 4, "answered", "1 day").await;
    let (_, page) = opened(&o, RUNS[0], "", false).await;
    holds(&page, &["Broken off", "Message 4"]);
    lacks(&page, &["Done"]);
    assert_eq!(page.matches("class=\"way\" points=\"16,16\"").count(), 1);
    let list = listed(&o, &o.bea_session).await;
    holds(&list, &["Broken off"]);
    let turn = "The whole turn, and your marks";
    let answered = "What the agent did with it";
    holds(&page, &[turn, answered]);

    // Its name says so before its start is read.
    let named = format!("{}-play-on", RUNS[0]);
    laid(&o, 2, &named, &talk(&named, &texts), "").await;
    let (_, page) = opened(&o, &named, "", false).await;
    holds(&page, &["This talk was played on from an earlier turn"]);
    lacks(&page, &[turn, "Replay to here", "Play on from here"]);

    let facts = "UPDATE trace.run SET replay = 'play_on', replayed_run = 'before', \
                 replayed_through = 1";
    sqlx::query("ALTER TABLE trace.run DISABLE TRIGGER USER")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let facts = sqlx::query(facts).execute(&o.rig.store().pool).await;
    facts.unwrap();
    let (_, page) = opened(&o, RUNS[0], "", false).await;
    holds(
        &page,
        &["This talk was played on from an earlier turn", answered],
    );
    lacks(&page, &[turn, "Replay to here"]);
}

/// **A page follows its game, and one that is held stays**: it asks for itself
/// anew while the game goes on, is answered with nothing until the trace has
/// grown, and draws its list alone where an older message is open.
#[tokio::test]
async fn a_page_follows_its_game_or_stays() {
    let Some(_) = installed("a_page_follows_its_game") else {
        return;
    };
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let (program, _) = made(&o, 100).await;
    let s = o.rig.store().clone();
    let (new, taken, refused) = (said("new"), said("taken"), said("refused"));
    let two = talk(RUNS[0], &[&new, &taken]);
    let three = talk(RUNS[0], &[&new, &taken, &refused]);
    let end = |trace: &str| trace.trim_end().rfind('\n').unwrap() + 1;
    let (two, three) = (&two[..end(&two)], &three[..end(&three)]);
    laid(&o, 1, RUNS[0], three, "").await;
    sqlx::query("ALTER TABLE trace.run DISABLE TRIGGER USER")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let far = "UPDATE trace.run SET file_bytes = $1, end_reason = NULL, end_hash = NULL";
    let pool = &s.pool;
    let bytes = two.len() as i64;
    sqlx::query(far).bind(bytes).execute(pool).await.unwrap();
    sent(&o, &program, RUNS[0], 3, "answered", "1 day").await;

    let (_, page) = opened(&o, RUNS[0], "", false).await;
    holds(
        &page,
        &[
            "Under way",
            "Message 2",
            "The page follows the game.",
            "It worked. The agent has answered",
        ],
    );
    let follows = format!("?drawn={bytes}");
    assert!(page.contains(&follows), "{page}");
    let (_, held) = opened(&o, RUNS[0], "?message=1", false).await;
    holds(
        &held,
        &["The page stays on this message", "Follow the game"],
    );
    let holding = format!("?message=1&list=true&drawn={bytes}");
    assert!(held.replace("&#38;", "&").contains(&holding), "{held}");

    let (status, nothing) = opened(&o, RUNS[0], &follows, true).await;
    assert_eq!((status, nothing.as_str()), (StatusCode::NO_CONTENT, ""));
    let bytes = three.len() as i64;
    sqlx::query(far).bind(bytes).execute(pool).await.unwrap();
    let (status, grown) = opened(&o, RUNS[0], &follows, true).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        grown.contains("Message 3") && !grown.contains("<html"),
        "{grown}"
    );
    let (_, list) = opened(&o, RUNS[0], &holding, true).await;
    assert!(
        list.contains("move 3 0") && !list.contains("Message 1"),
        "{list}"
    );
    assert!(list.contains("id=\"message-1\"") && !list.contains("<svg"));

    // Where the map that a held page shows proves to be another game's, the page
    // is drawn whole once, says so, and asks for its list alone from then on.
    let app = o.rig.app.clone();
    let shows = holding.replace("&list", "&map=true&list");
    for (rocks, whole) in [("plum_rocks", false), ("fig_rocks", true)] {
        with_map(&mut o, rocks);
        let (_, held) = opened(&o, RUNS[0], &shows, true).await;
        assert_eq!(held.contains("<div id=\"game\""), whole, "{rocks}: {held}");
        let asks = held.replace("&#38;", "&");
        assert_eq!(asks.contains("map=true&list=true"), !whole, "{asks}");
        if whole {
            holds(&held, &["This game has another map", "Message 1"]);
        }
    }
    o.rig.app = app;

    // The game's end comes to the page that is held too, and is asked for
    // until the agent's answer to it is whole.
    let four = talk(RUNS[0], &[&new, &taken, &refused, &said("reached")]);
    let four = &four[..end(&four)];
    let file = o.rig.trace_store().join(o.karl.as_str());
    let feed = std::fs::read_dir(file).unwrap().next().unwrap().unwrap();
    std::fs::write(feed.path().join("run-1.ndjson"), four).unwrap();
    for (trace, asks) in [(&four[..end(four)], true), (four, false)] {
        let far = sqlx::query(far).bind(trace.len() as i64);
        far.execute(pool).await.unwrap();
        let (_, newest) = opened(&o, RUNS[0], &follows, true).await;
        holds(
            &newest,
            &["Message 4", "The task is done. The game is over."],
        );
        assert_eq!(newest.contains("every 3s"), asks, "{newest}");
        let (_, held) = opened(&o, RUNS[0], &holding, true).await;
        assert!(held.contains("<div id=\"game\""), "{held}");
        holds(&held, &["Message 1", "Done"]);
        lacks(&held, &["while the game goes on"]);
        assert!(!held.contains("every 3s"), "{held}");
    }

    // A person who is signed out is told so, and the page stays drawn.
    sqlx::query("UPDATE session SET closed_at = now()")
        .execute(pool)
        .await
        .unwrap();
    let (status, said) = opened(&o, RUNS[0], &follows, true).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(said.contains("You are signed out"), "{said}");
}
