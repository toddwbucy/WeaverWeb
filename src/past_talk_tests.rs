//! **The past talk's read** (Spec 6.6): run files in a temporary trace
//! store, their rows written into a store of the test's own. No test
//! reaches a service or an agent.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};

use crate::past_talk::{
    Answer, Bounds, MOST, Past, TURNS, TurnKey, of_run, read, read_within, turn_of,
};
use crate::store::AgentId;
use crate::store::read::tests::{Fresh, fresh_store};

struct Rig {
    fresh: Fresh,
    agent: AgentId,
    dir: tempfile::TempDir,
}

async fn rig() -> Option<Rig> {
    let fresh = fresh_store().await?;
    let (agent, _) = fresh
        .store
        .register_agent(
            "box-a",
            "karl",
            Some("lab"),
            &"a".repeat(64),
            &"b".repeat(64),
            &"c".repeat(64),
        )
        .await
        .unwrap();
    Some(Rig {
        fresh,
        agent,
        dir: crate::test_dir::tempdir().unwrap(),
    })
}

impl Rig {
    /// A feed's row, its identity made from `tag`.
    async fn feed(&self, tag: &str, place: i32) -> String {
        let id = format!("tf-{tag:0>16}");
        sqlx::query(
            "INSERT INTO trace.feed (feed_id, agent_id, instance, place, joined) \
             VALUES ($1, $2, $3, $4, CASE WHEN $4 > 1 THEN 'joined' END)",
        )
        .bind(&id)
        .bind(self.agent.as_str())
        .bind(format!("{tag:0>16}"))
        .bind(place)
        .execute(&self.fresh.store.pool)
        .await
        .unwrap();
        id
    }

    fn path(&self, feed: &str, run_n: u64) -> PathBuf {
        self.dir
            .path()
            .join(self.agent.as_str())
            .join(feed)
            .join(format!("run-{run_n}.ndjson"))
    }

    /// A run's row and its file, the row committing `committed` bytes.
    async fn run_holding(
        &self,
        feed: &str,
        run_n: u64,
        started: &str,
        bytes: &[u8],
        committed: u64,
    ) {
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, started, first_prev, last_n, closed, \
             file_bytes) VALUES ($1, $2, NULLIF($3, ''), repeat('0', 64), $2, true, $4)",
        )
        .bind(feed)
        .bind(run_n as i64)
        .bind(started)
        .bind(committed as i64)
        .execute(&self.fresh.store.pool)
        .await
        .unwrap();
        let path = self.path(feed, run_n);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// A run whose file is committed whole.
    async fn run(&self, feed: &str, run_n: u64, started: &str, bytes: &[u8]) {
        self.run_holding(feed, run_n, started, bytes, bytes.len() as u64)
            .await;
    }

    async fn read(&self) -> Past {
        read(&self.fresh.store, self.dir.path(), &self.agent)
            .await
            .unwrap()
    }

    async fn within(&self, turns: usize, most: u64, chunk: u64, page: i64) -> Past {
        let bounds = Bounds {
            turns,
            most,
            chunk,
            page,
        };
        read_within(&self.fresh.store, self.dir.path(), &self.agent, bounds)
            .await
            .unwrap()
    }
}

fn event(turn: &str, kind: &str, wall_ms: i64, payload: Value) -> String {
    let event = json!({
        "session": "s", "run": "r", "turn": turn, "sequence": "1", "kind": kind,
        "wall_ms": wall_ms, "payload": payload,
    });
    format!(
        "{{\"n\":1,\"prev\":\"{}\",\"event\":{event}}}\n",
        "0".repeat(64)
    )
}

/// A turn of the run [`event`] writes.
fn key(turn: &str) -> TurnKey {
    TurnKey {
        run: "r".to_owned(),
        turn: turn.to_owned(),
    }
}

fn parts(text: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": text }] })
}

fn started(turn: &str, wall_ms: i64) -> String {
    event(turn, "turn.started", wall_ms, json!({}))
}

fn user(turn: &str, text: &str) -> String {
    event(turn, "message.user", 0, parts(text))
}

fn assistant(turn: &str, text: &str) -> String {
    event(turn, "message.assistant", 0, parts(text))
}

/// The ask of the turn's nth decode, which stands after its own lines.
fn decoded(turn: &str, n: u64) -> String {
    let value = json!({"decode": n, "text": "", "finish": "completed"});
    let ask = json!({"ask": "decode", "tag": n, "value": value});
    event(turn, "loop.ask", 0, ask)
}

fn closed(turn: &str, close: &str, reason: Option<&str>) -> String {
    let payload = json!({ "close": close, "reason": reason });
    event(turn, "turn.closed", 0, payload)
}

/// A whole turn: its start, what was asked, what was said, its close.
fn turn(id: &str, asked: &str, said: &str) -> String {
    [
        started(id, 1_000),
        user(id, asked),
        assistant(id, said),
        closed(id, "clean", None),
    ]
    .concat()
}

/// Turns `t-from` to `t-to`, asking `q<n>` and answered `a<n>`.
fn turns(from: usize, to: usize) -> String {
    (from..=to)
        .map(|n| turn(&format!("t-{n}"), &format!("q{n}"), &format!("a{n}")))
        .collect()
}

/// A run's first line, which is no event.
fn run_line() -> String {
    format!(
        "{{\"n\":1,\"prev\":\"{}\",\"run\":{{\"started\":\"2026-12-20T00:00:00Z\"}}}}\n",
        "0".repeat(64)
    )
}

/// Each turn as one line: its identity, what was asked and what answered.
fn drawn(past: &Past) -> Vec<Vec<String>> {
    past.runs
        .iter()
        .map(|run| {
            run.turns
                .iter()
                .map(|t| {
                    let answer = match &t.answer {
                        Answer::Said(s) => format!("said {s}"),
                        Answer::Closed(s) => format!("closed {s}"),
                        Answer::Cut { said, closed } => format!("cut {said}, {closed}"),
                        Answer::Part(s) => format!("part {s}"),
                        Answer::Open => "open".to_owned(),
                    };
                    let asked = t.asked.as_deref().unwrap_or("-");
                    format!("{} | {asked} | {answer}", t.key.turn)
                })
                .collect()
        })
        .collect()
}

fn ids(past: &Past) -> Vec<String> {
    past.runs
        .iter()
        .flat_map(|r| r.turns.iter().map(|t| t.key.turn.clone()))
        .collect()
}

fn named(from: usize, to: usize) -> Vec<String> {
    (from..=to).map(|n| format!("t-{n}")).collect()
}

fn time(said: &str) -> Option<DateTime<Utc>> {
    Some(DateTime::parse_from_rfc3339(said).unwrap().to_utc())
}

/// The runs of two feeds come oldest first, by their feed's place and not its
/// identity, each with when it began and each turn with its own time. A turn
/// identity that repeats between runs is two turns. A run with no turn is
/// left out, and a catalog answering one run at a time reaches them all.
///
/// Perturbation: remove `past.runs.reverse()` from `read_within`.
#[tokio::test]
async fn runs_come_oldest_first_with_when_each_began() {
    let Some(rig) = rig().await else { return };
    let first = rig.feed("ff", 1).await;
    let second = rig.feed("aa", 2).await;
    let one = [run_line(), started("t-1", 5_000), user("t-1", "one")].concat();
    rig.run(&first, 2, "2026-12-20T00:00:00Z", one.as_bytes())
        .await;
    rig.run(&first, 9, "2026-12-20T01:00:00Z", run_line().as_bytes())
        .await;
    let two = [
        run_line(),
        turn("t-1", "two", "b"),
        turn("t-2", "three", "c"),
    ]
    .concat();
    rig.run(&second, 2, "not a time", two.as_bytes()).await;
    let past = rig.within(TURNS, MOST, 64 * 1024, 1).await;
    assert_eq!(
        drawn(&past),
        vec![
            vec!["t-1 | one | open"],
            vec!["t-1 | two | said b", "t-2 | three | said c"],
        ]
    );
    assert_eq!(past.runs[0].began, time("2026-12-20T00:00:00Z"));
    assert_eq!(past.runs[1].began, None);
    assert_eq!(
        past.runs[0].turns[0].at,
        DateTime::from_timestamp_millis(5_000)
    );
    assert!(!past.earlier && !past.unread);
}

/// Of more turns than wanted, exactly the latest 20 are drawn and the read
/// says earlier ones stand, though the whole file was in one chunk.
///
/// Perturbation: in `Backwards::event`, never take the turns in hand for
/// enough.
#[tokio::test]
async fn exactly_the_latest_twenty_of_more_are_drawn() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let file = [run_line(), turns(1, 25)].concat();
    rig.run(&feed, 2, "", file.as_bytes()).await;
    let past = rig.read().await;
    assert_eq!(ids(&past), named(6, 25));
    assert!(past.earlier);
}

/// Twenty turns that are all there is say nothing earlier stands; with one
/// more run before them, they do, and that run is not drawn.
///
/// Perturbations: in `read_within`, remove `past.earlier = true` where no turn
/// is wanted any more; in `Backwards::file`, call the read cut wherever bytes
/// stand before the turns in hand, and a run's first line is an earlier turn.
#[tokio::test]
async fn earlier_is_said_only_where_something_was_left() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let file = [run_line(), turns(1, 20)].concat();
    rig.run(&feed, 50, "", file.as_bytes()).await;
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 20));
    assert!(!past.earlier);
    // Read in many steps, the run's first lines are no earlier turn.
    let past = rig.within(TURNS, MOST, 128, 32).await;
    assert_eq!(ids(&past), named(1, 20));
    assert!(!past.earlier);
    let older = [run_line(), turns(1, 1)].concat();
    rig.run(&feed, 2, "", older.as_bytes()).await;
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 20));
    assert!(past.earlier);
}

/// The bound is over all the files together. A turn whose start lies before
/// it is left out, and the read says earlier turns stand.
///
/// Perturbation: in `read_within`, remove `left -= found.bytes`.
#[tokio::test]
async fn the_byte_bound_is_over_all_files_and_leaves_out_a_cut_turn() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let older = [run_line(), turns(1, 3)].concat();
    let newer = [run_line(), turns(4, 4)].concat();
    rig.run(&feed, 2, "", older.as_bytes()).await;
    rig.run(&feed, 20, "", newer.as_bytes()).await;
    // The newer file, the whole of turn 3, and turn 2 but for its start.
    let most = newer.len() + turns(3, 3).len() + turns(2, 2).len() - started("t-2", 1_000).len();
    let past = rig.within(TURNS, most as u64, 128, 32).await;
    assert_eq!(ids(&past), named(3, 4));
    assert!(past.earlier && !past.unread);
}

/// A line longer than what is left of the bound ends the read, and nothing
/// before it is reached.
///
/// Perturbation: in `Backwards::file`, let `take` be `chunk.min(at)`, the
/// bound left unread.
#[tokio::test]
async fn a_line_longer_than_the_bound_ends_the_read() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let long = "x".repeat(4_000);
    let file = [
        run_line(),
        turns(1, 1),
        started("t-2", 1_000),
        assistant("t-2", &long),
    ]
    .concat();
    rig.run(&feed, 2, "", file.as_bytes()).await;
    let past = rig.within(TURNS, 2_000, 256, 32).await;
    assert!(past.runs.is_empty());
    assert!(past.earlier);
}

/// A dropped run has no file and is no failure: the runs before it are read.
///
/// Perturbation: in `runs_newest`, remove `AND r.dropped_at IS NULL`.
#[tokio::test]
async fn a_dropped_run_is_skipped() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let older = [run_line(), turns(1, 1)].concat();
    rig.run(&feed, 2, "", older.as_bytes()).await;
    rig.run(&feed, 9, "", turns(2, 2).as_bytes()).await;
    let person: String = sqlx::query_scalar(
        "INSERT INTO person (name, name_key) VALUES ('dee', 'dee') RETURNING person_id",
    )
    .fetch_one(&rig.fresh.store.pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE trace.run SET dropped_by = $1, dropped_at = now(), \
         dropped_record = 'au-00000000000000d1' WHERE run_n = 9",
    )
    .bind(person)
    .execute(&rig.fresh.store.pool)
    .await
    .unwrap();
    std::fs::remove_file(rig.path(&feed, 9)).unwrap();
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 1));
    assert!(!past.unread && !past.earlier);
}

/// A file its row says it holds and that is not there is said, and the runs
/// before it are still read.
///
/// Perturbation: in `read_run`, remove `backwards.out.unread = true`.
#[tokio::test]
async fn a_missing_file_is_said_and_older_runs_are_read() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    rig.run(&feed, 2, "", turns(1, 1).as_bytes()).await;
    rig.run(&feed, 9, "", turns(2, 2).as_bytes()).await;
    std::fs::remove_file(rig.path(&feed, 9)).unwrap();
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 1));
    assert!(past.unread);
}

/// **A run that is read beside the others says what it lacks**, as they do.
///
/// Perturbations: in `of_run`, keep the turns alone; or say what it left out
/// above every run.
#[tokio::test]
async fn a_run_read_by_itself_says_what_it_lacks() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    rig.run(&feed, 2, "", turns(1, TURNS + 3).as_bytes()).await;
    let store = &rig.fresh.store;
    let agent = &rig.agent;
    let (_, run) = store.runs_newest(agent, None, 1).await.unwrap().remove(0);
    let alone = async |earlier| {
        let mut past = Past {
            runs: Vec::new(),
            earlier,
            unread: false,
        };
        let read = of_run(&mut past, rig.dir.path(), agent, &run).await;
        read.unwrap();
        past
    };
    // What it left out stands between the others and it, so it says it itself.
    for earlier in [false, true] {
        let past = alone(earlier).await;
        assert_eq!(ids(&past), named(4, TURNS + 3));
        assert_eq!((past.earlier, past.unread), (earlier, false));
        assert!(past.runs[0].cut);
    }
    std::fs::remove_file(rig.path(&feed, 2)).unwrap();
    let past = alone(false).await;
    assert_eq!((past.runs.len(), past.unread), (0, true));
}

/// A file shorter than its row says is said; what it still holds is drawn.
///
/// Perturbation: in `Backwards::file`, remove the line that sets `unread`
/// where `length < committed`.
#[tokio::test]
async fn a_short_file_is_said() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let file = turns(1, 1);
    rig.run_holding(&feed, 2, "", file.as_bytes(), file.len() as u64 + 10)
        .await;
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 1));
    assert!(past.unread);
}

/// Bytes past what the row commits are not read, whole lines though they be.
///
/// Perturbation: in `Backwards::file`, start at `length` and not at
/// `committed.min(length)`.
#[tokio::test]
async fn bytes_past_the_committed_length_are_not_read() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let committed = turns(1, 1);
    let file = [committed.clone(), turns(2, 2)].concat();
    rig.run_holding(&feed, 2, "", file.as_bytes(), committed.len() as u64)
        .await;
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 1));
    assert!(!past.unread);
}

/// What a turn asked is its first user message and what answered is its last
/// assistant message with text, a tool's parts left out of both. With no
/// such message the turn says how it closed, or stands open.
///
/// Perturbation: in `text_of`, take every part's `text`, whatever its `type`.
#[tokio::test]
async fn a_turn_draws_its_text_or_how_it_closed() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let tool = json!({ "type": "tool_call", "text": "call" });
    let mixed = json!({ "content": [
        { "type": "text", "text": "first" }, tool, { "type": "text", "text": "second" },
    ] });
    let file = [
        started("t-1", 1),
        user("t-1", "asked"),
        user("t-1", "asked again"),
        assistant("t-1", "draft"),
        event("t-1", "message.assistant", 0, mixed),
        event("t-1", "message.assistant", 0, json!({ "content": [tool] })),
        closed("t-1", "clean", None),
        started("t-2", 2),
        event("t-2", "message.user", 0, json!({ "content": "a string" })),
        closed("t-2", "stopped", Some("cap")),
        started("t-3", 3),
        closed("t-3", "clean", None),
        started("t-4", 4),
        event("t-4", "message.user", 0, json!({})),
        closed("t-4", "odd", None),
        started("t-5", 5),
        user("t-5", "still going"),
    ]
    .concat();
    rig.run(&feed, 2, "", file.as_bytes()).await;
    let past = rig.read().await;
    assert_eq!(
        drawn(&past),
        vec![vec![
            "t-1 | asked | said first\nsecond",
            "t-2 | a string | closed the turn stopped: cap",
            "t-3 | - | closed the turn closed clean",
            "t-4 | - | closed the turn closed: odd",
            "t-5 | still going | open",
        ]]
    );
}

/// Lines that do not parse, or are no event of a turn, are passed over. A
/// turn whose start the file does not hold is left out and said as earlier.
///
/// Perturbation: in `Backwards::line`, parse with `unwrap` and not the
/// `let ... else`.
#[tokio::test]
async fn odd_lines_are_passed_over() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let mut file = [run_line(), started("t-1", 1)].concat().into_bytes();
    file.extend_from_slice(b"not json\n\xff\xfe\n\n[1]\n{\"event\":7}\n{\"gap\":{}}\n");
    file.extend_from_slice(b"{\"event\":{\"turn\":4,\"kind\":\"message.user\"}}\n");
    file.extend_from_slice(event("t-1", "model.request", 0, json!(null)).as_bytes());
    file.extend_from_slice(user("t-1", "asked").as_bytes());
    file.extend_from_slice(b"{\"n\":9,\"ev");
    rig.run(&feed, 2, "", &file).await;
    let past = rig.read().await;
    assert_eq!(drawn(&past), vec![vec!["t-1 | asked | open"]]);
    assert!(!past.earlier && !past.unread);
    // The same feed, a newer run that holds an answer and no start.
    rig.run(&feed, 20, "", assistant("t-8", "orphan").as_bytes())
        .await;
    let past = rig.read().await;
    assert_eq!(ids(&past), named(1, 1));
    assert!(past.earlier);
}

/// A line is put together whole before it is parsed, so a character of
/// several bytes that a chunk's edge splits comes back as it was written.
///
/// Perturbation: in `Backwards::file`, pass each chunk through
/// `String::from_utf8_lossy` before it is split.
#[tokio::test]
async fn a_character_split_over_a_chunk_edge_is_whole() {
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let text = "\u{4e16}\u{754c} \u{e9} \u{1f980}".repeat(8);
    let file = [run_line(), turn("t-1", &text, &text)].concat();
    rig.run(&feed, 2, "", file.as_bytes()).await;
    for chunk in 1..=9 {
        let past = rig.within(TURNS, MOST, chunk, 32).await;
        assert_eq!(
            drawn(&past),
            vec![vec![format!("t-1 | {text} | said {text}")]],
            "chunks of {chunk} bytes"
        );
        assert!(!past.earlier);
    }
}

/// An agent with no trace kept reads as an empty past.
///
/// Perturbation: in `read_within`, start `earlier` as true.
#[tokio::test]
async fn an_agent_with_no_rows_has_an_empty_past() {
    let Some(rig) = rig().await else { return };
    let past = rig.read().await;
    assert!(past.runs.is_empty());
    assert!(!past.earlier && !past.unread);
}

/// Two runs of `agent`'s, one turn each, under `dir`, for a page's test.
#[cfg(feature = "passkeys")]
pub(crate) async fn two_runs(store: &crate::store::Store, dir: &std::path::Path, agent: &str) {
    let feed = "tf-00000000000000f1";
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place) \
         VALUES ($1, $2, '00000000000000f1', 1)",
    )
    .bind(feed)
    .bind(agent)
    .execute(&store.pool)
    .await
    .unwrap();
    for (run_n, word) in [(1_i64, "first"), (9, "last")] {
        let bytes = [
            started("t", 1_798_480_800_000),
            user("t", &format!("what was asked {word}")),
            assistant("t", &format!("what was answered {word}")),
            closed("t", "clean", None),
        ]
        .concat()
        .replace(r#""run":"r""#, &format!(r#""run":"r-{word}""#));
        assert!(bytes.contains(word) && bytes.contains(&format!("r-{word}")));
        sqlx::query(
            "INSERT INTO trace.run (feed_id, run_n, started, first_prev, last_n, closed, \
             file_bytes) VALUES ($1, $2, '2026-12-28T17:00:00Z', repeat('0', 64), $2, true, $3)",
        )
        .bind(feed)
        .bind(run_n)
        .bind(bytes.len() as i64)
        .execute(&store.pool)
        .await
        .unwrap();
        let at = dir.join(agent).join(feed);
        std::fs::create_dir_all(&at).unwrap();
        std::fs::write(at.join(format!("run-{run_n}.ndjson")), bytes).unwrap();
    }
}

/// **A turn that did not close clean keeps what had arrived and says how it
/// closed** (Spec 6.6), from a run's file and from the live window's events
/// alike; a turn whose start has left the window is still read.
///
/// Perturbation (measured 2026-12-28): answer `Said` whatever the close, and
/// the stopped turn reads as a whole answer.
#[test]
fn a_stopped_turn_keeps_what_had_arrived() {
    let lines = [
        started("t", 5),
        user("t", "asked"),
        assistant("t", "half"),
        closed("t", "stopped", Some("directive")),
        started("u", 6),
    ];
    let events: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
        .collect();
    let read = |events: &[Value], turn: &str| turn_of(events.iter().map(Some), &key(turn));
    for (from, at) in [(0, true), (2, false)] {
        let turn = read(&events[from..], "t").unwrap();
        assert_eq!(turn.at.is_some(), at);
        match turn.answer {
            Answer::Cut { said, closed } => {
                assert_eq!(
                    (said.as_str(), closed.as_str()),
                    ("half", "stopped by a person")
                );
            }
            _ => panic!("the stopped turn reads as another answer"),
        }
    }
    assert!(matches!(read(&events, "u").unwrap().answer, Answer::Open));
    assert!(read(&events, "v").is_none());
    // The same name in another run is another turn, and what came of a turn
    // no close ends is a part.
    let other = TurnKey {
        run: "s".to_owned(),
        turn: "t".to_owned(),
    };
    assert!(turn_of(events.iter().map(Some), &other).is_none());
    let part = read(&events[..3], "t").unwrap().answer;
    assert!(matches!(part, Answer::Part(said) if said == "half"));
}

/// **The person's own line, and the reply the close names** (Spec 6.6): a
/// loop that puts what a search found before the person's words leaves only
/// the words drawn; an earlier decode named is the one drawn; the loop's own
/// words are drawn where they are the digest's, and are said to be missing or
/// not to match where they are not; no reply is said so, and none of these is
/// ever another decode's text.
///
/// Perturbations (each measured 2026-12-28): draw the user message whatever
/// the start holds, and what the search found is drawn as the person's; draw
/// the last decode whatever the close names, and five answers are wrong;
/// draw a loop's own words unchecked, and the ones moved are drawn.
#[test]
fn a_turn_is_drawn_by_its_request_and_the_reply_its_close_names() {
    let found = json!({ "content": [
        { "type": "text", "text": "[From the record]

2026-12-20
user: my dog eats at six" },
        { "type": "text", "text": "/remember my dog" },
    ] });
    let closed_with = |close: Value| {
        let lines = [
            event(
                "t",
                "turn.started",
                5,
                json!({ "request": "/remember my dog" }),
            ),
            event("t", "message.user", 0, found.clone()),
            assistant("t", "At six."),
            decoded("t", 1),
            assistant("t", "a note to itself"),
            decoded("t", 2),
            event("t", "turn.closed", 0, close),
        ];
        let events: Vec<Value> = lines
            .iter()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
            .collect();
        let turn = turn_of(events.iter().map(Some), &key("t")).unwrap();
        assert_eq!(turn.asked.as_deref(), Some("/remember my dog"));
        // Its start gone from the window, no line is taken for the person's.
        assert!(
            turn_of(events[1..].iter().map(Some), &key("t"))
                .unwrap()
                .asked
                .is_none()
        );
        match turn.answer {
            Answer::Said(said) | Answer::Closed(said) => said,
            _ => panic!("a clean turn reads as another answer"),
        }
    };
    let drawn = |reply: Value| closed_with(json!({ "close": "clean", "reply": reply }));
    assert_eq!(drawn(json!({ "decode": 1 })), "At six.");
    assert_eq!(drawn(json!({ "decode": 2 })), "a note to itself");
    assert!(drawn(json!({ "text_sha256": "ab" })).contains("keeps only their digest"));
    let own = "Found: at six.";
    let digest = crate::link::admin_service::sha256_hex(own.as_bytes());
    let kept = |text: &str| {
        closed_with(
            json!({ "close": "clean", "reply": { "text_sha256": digest.as_str() },
                            "reply_text": text }),
        )
    };
    assert_eq!(kept(own), own);
    let moved = kept("Found: at seven.");
    assert!(moved.contains("do not match their digest"), "{moved}");
    assert!(!moved.contains("seven"), "{moved}");
    assert!(drawn(Value::Null).contains("no answer"));
}

/// **The answer is what the last generation of the decode the close names
/// wrote** (Spec 6.6). A decode that uses a tool writes a text for each
/// round, and one that failed may write none, so the texts are not counted:
/// the asks are. Where an ask's value is a digest alone its place among the
/// asks tells it, in a turn read whole with no gap in it. Where the record
/// does not tell, that is said and no text is shown; an answer with no text
/// is said so too.
///
/// Perturbations (each measured 2026-12-29): count the texts, and the words
/// before the tool are drawn; take a decode's first text, and they are too;
/// count the asks in a turn whose first are gone, and another decode's text
/// is drawn; pass a gap over, and the same; draw the last text where no ask
/// stands, and a text is drawn for it; say a wordless answer as a turn that
/// closed, and it is not the sentence.
#[test]
fn an_answer_is_what_its_own_decode_wrote_last() {
    const SIX: &str = "It is six.";
    const UNTOLD: &str =
        "The trace does not tell which of the model's texts was the answer, so none is shown.";
    const WORDLESS: &str = "The model's answer held no text.";
    let ask = |payload: Value| event("t", "loop.ask", 0, payload);
    let digested =
        || ask(json!({"ask": "decode", "tag": 1, "value_sha256": "ab", "value_bytes": 9}));
    let capped = || ask(json!({"ask": "decode", "tag": 9, "value": {"capped": 1}}));
    let failed =
        || ask(json!({"ask": "decode", "tag": 1, "value": {"decode": 1, "halted": "refused"}}));
    let flush = || ask(json!({"ask": "flush", "tag": 7, "value": true}));
    let gap = || "{\"n\":0,\"gap\":{\"lines\":5,\"bytes\":500}}\n".to_owned();
    let words = |said: &str| assistant("t", said);
    // One decode of two generations, a tool between them.
    let six = |ask: String| {
        let tool = event("t", "gate.request", 0, json!({"name": "clock"}));
        vec![words("I look at the clock."), tool, words(SIX), ask]
    };
    let one = |n: u64| six(decoded("t", n));
    // What stands in the turn, the decode its close names, what is drawn,
    // and what is where the turn's first `gone` lines have left the window.
    for (why, lines, n, whole, gone, cut) in [
        ("a tool", one(1), 1, SIX, 1, SIX),
        (
            "a tool, and a decode after it",
            [one(1), vec![words("a note"), decoded("t", 2)]].concat(),
            1,
            SIX,
            1,
            SIX,
        ),
        (
            "a first decode that failed",
            [vec![failed(), flush()], one(2)].concat(),
            2,
            SIX,
            3,
            SIX,
        ),
        (
            "a first decode that failed after its tool",
            [vec![words("I try."), failed()], one(2)].concat(),
            2,
            SIX,
            3,
            SIX,
        ),
        (
            "digests alone",
            [
                vec![words("first"), digested()],
                six(digested()),
                vec![words("a note"), digested()],
            ]
            .concat(),
            2,
            SIX,
            3,
            UNTOLD,
        ),
        (
            "digests alone, one of them lost",
            [
                vec![words("first"), gap()],
                six(digested()),
                vec![words("a note"), digested()],
            ]
            .concat(),
            2,
            UNTOLD,
            3,
            UNTOLD,
        ),
        (
            "its last text lost",
            vec![words("I look at the clock."), gap(), decoded("t", 1)],
            1,
            UNTOLD,
            2,
            UNTOLD,
        ),
        (
            "lines lost before it",
            [vec![words("a note"), gap()], one(2)].concat(),
            2,
            SIX,
            3,
            SIX,
        ),
        (
            "a decode past the cap",
            [six(digested()), vec![capped()]].concat(),
            1,
            SIX,
            1,
            UNTOLD,
        ),
        (
            "a decode that wrote nothing",
            vec![failed()],
            1,
            UNTOLD,
            1,
            UNTOLD,
        ),
        ("no such ask", one(1), 2, UNTOLD, 1, UNTOLD),
        (
            "asks and no decode",
            vec![words(SIX), flush()],
            1,
            UNTOLD,
            1,
            UNTOLD,
        ),
        (
            "an answer with no text",
            vec![words("I look at the clock."), words(""), decoded("t", 1)],
            1,
            WORDLESS,
            1,
            WORDLESS,
        ),
        ("no ask at all", vec![words(SIX)], 1, UNTOLD, 1, UNTOLD),
    ] {
        let close = json!({"close": "clean", "reply": {"decode": n}});
        let close = event("t", "turn.closed", 9, close);
        let all = [vec![started("t", 5)], lines, vec![close]].concat();
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("run.ndjson");
        std::fs::write(&path, all.concat()).unwrap();
        let length = all.concat().len() as u64;
        let mut read = crate::past_talk::read_run(path, 1, length, 20, 1 << 20, 64).turns;
        assert_eq!(read.len(), 1, "{why}");
        let held: Vec<Value> = all[gone..]
            .iter()
            .filter_map(|l| {
                serde_json::from_str::<Value>(l)
                    .unwrap()
                    .get("event")
                    .cloned()
            })
            .collect();
        let window = turn_of(held.iter().map(Some), &key("t")).unwrap();
        for (turn, drawn) in [(read.remove(0), whole), (window, cut)] {
            match turn.answer {
                Answer::Said(said) => assert_eq!((said.as_str(), drawn), (drawn, SIX), "{why}"),
                Answer::Closed(said) => assert_eq!(said, drawn, "{why}"),
                _ => panic!("{why}: read as another answer"),
            }
        }
    }
}

/// **Every reason a turn stops for is said in plain words** (Spec 6.6), each
/// of `weaver-trace-Spec` section 3's, and one this server does not know as
/// the trace spells it.
///
/// Perturbation (measured 2026-12-28): say each by its spelling, and the
/// first is not the sentence.
#[test]
fn every_stop_reason_is_said_in_plain_words() {
    for (reason, words) in [
        ("directive", "stopped by a person"),
        ("loop", "the agent's loop refused this turn"),
        ("unload", "the agent was unloaded before this turn ended"),
        ("fault", "a fault in the agent ended this turn"),
        (
            "refused",
            "a part of the agent refused what this turn asked",
        ),
        ("held", "this turn was held, and nobody released it"),
        (
            "capped",
            "the agent's loop reached its limit of model calls in one turn",
        ),
        ("another", "the turn stopped: another"),
    ] {
        let events = [
            json!({"kind": "turn.started", "run": "r", "turn": "t", "payload": {"request": "asked"}}),
            json!({"kind": "turn.closed", "run": "r", "turn": "t", "payload": {"close": "stopped", "reason": reason}}),
        ];
        let turn = turn_of(events.iter().map(Some), &key("t")).expect("the turn");
        assert!(
            matches!(&turn.answer, Answer::Closed(said) if said == words),
            "{reason}"
        );
    }
}

/// **A loop that broke is told from one that refused** (Spec 6.6), by the
/// fault before the close, which names the turn.
///
/// Perturbation (measured 2026-12-28): pass the fault over, and the broken
/// loop reads as one that refused.
#[test]
fn a_loop_that_broke_is_told_from_one_that_refused() {
    let read = |case: &str| {
        let lines = [
            started("t", 5),
            event("t", "fault", 0, json!({"case": case, "account": {}})),
            closed("t", "stopped", Some("loop")),
        ];
        let events: Vec<Value> = lines
            .iter()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
            .collect();
        match turn_of(events.iter().map(Some), &key("t")).unwrap().answer {
            Answer::Closed(said) => said,
            _ => panic!("nothing was said in it"),
        }
    };
    assert_eq!(read("loop_broken"), "the agent's loop stopped");
    assert_eq!(read("queue_pressure"), "the agent's loop refused this turn");
}

/// **The turn an unload asks for is the system's** (Spec 6.6), known by what
/// it lacks, and its summary is drawn. It is no such turn while its run is
/// not unloaded, with a turn after it, with an ask or a fault of the loop's
/// in it, or with a reply: each of those is a person's.
///
/// Perturbations (each measured 2026-12-28): leave out any one of the five
/// conditions, and that person's turn reads as the system's.
#[tokio::test]
async fn the_turn_an_unload_asks_for_is_the_systems() {
    let clean = || {
        event(
            "w",
            "turn.closed",
            0,
            json!({"close": "clean", "reply": null}),
        )
    };
    let unload = || {
        let line = event("w", "unload", 0, json!({"forced": false}));
        let mut line: Value = serde_json::from_str(&line).unwrap();
        line["event"]["turn"] = Value::Null;
        format!("{line}\n")
    };
    let told = |between: String, close: String, after: String| {
        let text = format!(
            "{}{}{}{between}{close}{after}",
            turn("a", "asked", "said"),
            started("w", 7),
            assistant("w", "the work stands here"),
        );
        let dir = crate::test_dir::tempdir().unwrap();
        let path = dir.path().join("run.ndjson");
        std::fs::write(&path, &text).unwrap();
        let read = crate::past_talk::read_run(path, 1, text.len() as u64, 20, 1 << 20, 64);
        let turns = read.turns;
        assert!(!turns[0].system, "a person's own turn");
        turns.into_iter().find(|t| t.key.turn == "w").unwrap()
    };
    let none = String::new;
    let system = told(none(), clean(), unload());
    assert!(system.system);
    assert!(matches!(&system.answer, Answer::Said(said) if said == "the work stands here"));

    let asked = event("w", "loop.ask", 0, json!({"ask": "decode"}));
    let broke = event("w", "fault", 0, json!({"case": "loop_broken"}));
    let replied = event(
        "w",
        "turn.closed",
        0,
        json!({"close": "clean", "reply": {"decode": 1}}),
    );
    for (why, turn) in [
        ("not unloaded", told(none(), clean(), none())),
        (
            "a turn after it",
            told(none(), clean(), turn("x", "more", "yes") + &unload()),
        ),
        ("the loop asked", told(asked, clean(), unload())),
        ("the loop broke", told(broke, clean(), unload())),
        ("it replied", told(none(), replied, unload())),
    ] {
        assert!(!turn.system, "{why}");
    }
}

/// **A loop that passed its cap is said with the cap** (Spec 6.6), which the
/// ask that passed it holds, and what had arrived of the turn stays.
///
/// Perturbation (measured 2026-12-28): leave the ask's value unread, and no
/// number is said.
#[test]
fn a_loop_that_passed_its_cap_is_said_with_the_cap() {
    let ask = |value: Value| {
        let payload = json!({"ask": "decode", "tag": 1, "value": value});
        event("t", "loop.ask", 0, payload)
    };
    let lines = [
        started("t", 5),
        assistant("t", "half"),
        ask(json!({"text": "half"})),
        ask(json!({"capped": 8})),
        closed("t", "stopped", Some("capped")),
    ];
    let events: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
        .collect();
    let Answer::Cut { said, closed } = turn_of(events.iter().map(Some), &key("t")).unwrap().answer
    else {
        panic!("a turn cut at its cap reads as another answer");
    };
    assert_eq!(said, "half");
    assert_eq!(
        closed,
        "the agent's loop reached its limit of 8 model calls in one turn"
    );
}

/// **A reply is known for the loop's own words by its close** (Spec 6.6),
/// also where the record holds their digest alone, and only where no decode
/// of the turn gave a text: a loop that takes a stray mark out of the
/// model's answer ends with its own words, and they are the model's prose.
///
/// Perturbation (measured 2026-12-29): go by the close alone, and the
/// model's answer without its stray mark is known for the loop's.
#[test]
fn a_reply_in_the_loops_own_words_is_known() {
    let digest = crate::link::admin_service::sha256_hex(b"Blue.");
    let words = json!({"close": "clean", "reply": {"text_sha256": digest}, "reply_text": "Blue."});
    let bare = json!({"close": "clean", "reply": {"text_sha256": digest}});
    let decode = json!({"close": "clean", "reply": {"decode": 1}});
    let nothing = json!({"close": "clean", "reply": null});
    for (decodes, reply, own) in [
        (&[][..], &words, true),
        (&[][..], &bare, true),
        // A decode that asked a tool and said nothing.
        (&[""][..], &words, true),
        (&["It is blue.\n</think>\n\nBlue."][..], &words, false),
        (&["It is blue.\n</think>\n\nBlue.", ""][..], &words, false),
        (&["Blue."][..], &decode, false),
        (&[][..], &nothing, false),
    ] {
        let mut lines = vec![started("t", 5)];
        lines.extend(decodes.iter().map(|said| assistant("t", said)));
        lines.push(event("t", "turn.closed", 9, reply.clone()));
        let events: Vec<Value> = lines
            .iter()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
            .collect();
        let turn = turn_of(events.iter().map(Some), &key("t")).unwrap();
        assert_eq!(turn.own, own, "{decodes:?} {reply}");
        if reply == &words {
            assert!(matches!(turn.answer, Answer::Said(said) if said == "Blue."));
        }
    }
}

/// **The rows a turn's loop changed are read with what came of each** (Spec
/// 6.6): in their order, each by the ask that names its record, one that the
/// record names no ask of known for no more than asked, and a change refused
/// before a record of it stood is no row. A turn that changed none has none.
///
/// Perturbations (each measured 2026-12-29): leave the rows as they were
/// met, and the order fails; take the ask nearest a record for its own, and
/// the last reads as refused.
#[test]
fn the_rows_a_turn_changed_are_read_in_order_with_what_came_of_each() {
    let row = |seq: u64, kind: &str, note: &str| {
        let payload = json!({"table": "notes", "write": "w", "origin": "loop",
            "values": {"id": seq, "note": note}, "before": {"id": seq, "note": "old"}});
        event("t", kind, 0, payload).replace(r#""sequence":"1""#, &format!(r#""sequence":"{seq}""#))
    };
    let asked = |of: Option<u64>, value: Value| {
        let mut ask = json!({"ask": "change_state", "tag": 1, "value": value});
        if let Some(seq) = of {
            ask["written"] = json!({"run": "r", "sequence": seq});
        }
        event("t", "loop.ask", 0, ask)
    };
    let lines = [
        started("t", 5),
        row(2, "state.append", "one"),
        asked(Some(2), json!({"landed": true})),
        asked(None, json!({"refused": "no-row"})),
        row(5, "state.change", "two"),
        asked(Some(5), json!({"refused": "landing-refused"})),
        row(7, "state.remove", "three"),
        asked(Some(7), json!({"landed": true})),
        // Its ask never came, and the one after it is another change's.
        row(9, "state.change", "four"),
        asked(None, json!({"refused": "no-row"})),
        closed("t", "clean", None),
    ];
    let events: Vec<Value> = lines
        .iter()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
        .collect();
    let turn = turn_of(events.iter().map(Some), &key("t")).unwrap();
    let said: Vec<String> = turn.rows.iter().map(|row| row.sentence()).collect();
    assert_eq!(
        said,
        [
            "Added a row to notes.",
            "Asked to change a row of notes. It was refused, and nothing changed.",
            "Removed a row from notes.",
            "Asked to change a row of notes. The trace does not say whether it was done.",
        ]
    );
    let none = turn_of(events[..1].iter().map(Some), &key("t")).unwrap();
    assert!(none.rows.is_empty());
}

/// **One turn by its name, wherever it stands**, across the chunks of the
/// read, with how it ended and what cut it; none for a name that is not there
/// and for one whose start is not.
#[tokio::test]
async fn one_turn_is_read_by_its_name() {
    use crate::past_talk::{End, named};
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let output =
        |turn: &str, finish: &str| event(turn, "model.output", 0, json!({"finish": finish}));
    let long = "a".repeat(200 * 1024);
    let lines = [
        turns(1, 2),
        started("t-3", 1_000),
        user("t-3", "q3"),
        output("t-3", "completed"),
        output("t-3", "length"),
        assistant("t-3", &long),
        closed("t-3", "clean", None),
        started("t-4", 1_000),
        output("t-4", "stopped"),
        assistant("t-4", "a4"),
        closed("t-4", "stopped", Some("stopped")),
        turns(5, 60),
        // A turn whose start the record lost.
        closed("t-61", "clean", None),
        started("t-62", 1_000),
    ]
    .concat();
    rig.run(&feed, 1, "2026-12-20T00:00:00Z", lines.as_bytes())
        .await;
    let runs = rig
        .fresh
        .store
        .runs_newest(&rig.agent, None, 1)
        .await
        .unwrap();
    let read = async |turn: &str| {
        let since = chrono::DateTime::UNIX_EPOCH;
        named(rig.dir.path(), &rig.agent, &runs[0].1, turn, since)
            .await
            .unwrap()
    };
    let third = read("t-3").await.expect("it is there");
    assert_eq!(third.key.turn, "t-3");
    assert_eq!(
        (third.asked.as_deref(), third.cut()),
        (Some("q3"), Some("length"))
    );
    assert!(third.reply() == Some(long.as_str()), "its reply, whole");
    let fourth = read("t-4").await.expect("it is there");
    assert!(matches!(fourth.end, End::Broke(_)));
    assert_eq!(
        (fourth.reply(), fourth.cut()),
        (None, None),
        "no whole reply"
    );
    assert!(read("t-62").await.is_some_and(|turn| turn.end == End::Open));
    for none in ["t-61", "t-63", "t-6"] {
        let found = read(none).await.map(|turn| turn.key.turn);
        assert_eq!(found.as_deref(), Some("t-6").filter(|six| *six == none));
    }
}

/// **A turn is found by its name however far back it stands.** The 300 MiB
/// after it are a file's hole but for a line's end in each MiB.
///
/// Perturbation: bound the read at 256 MiB, and the turn is not found, which
/// its reader takes for a reply that the record does not hold. Take a file
/// that cannot be opened for one that is not there, and no error comes.
#[tokio::test]
async fn a_turn_far_back_is_found_by_its_name() {
    use std::os::unix::fs::FileExt;
    const MIB: u64 = 1024 * 1024;
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let lines = turns(1, 2);
    rig.run(&feed, 1, "2026-12-20T00:00:00Z", lines.as_bytes())
        .await;
    let store = &rig.fresh.store;
    let mut runs = store.runs_newest(&rig.agent, None, 1).await.unwrap();
    let mut run = runs.pop().unwrap().1;
    let path = crate::link::catch::run_file(rig.dir.path(), rig.agent.as_str(), &feed, 1);
    let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    for n in 1..=300 {
        file.write_all_at(b"\n", run.file_bytes + n * MIB - 1)
            .unwrap();
    }
    run.file_bytes += 300 * MIB;
    let since = chrono::DateTime::UNIX_EPOCH;
    let found = crate::past_talk::named(rig.dir.path(), &rig.agent, &run, "t-2", since).await;
    assert_eq!(
        found.unwrap().map(|turn| turn.key.turn).as_deref(),
        Some("t-2")
    );
    // One that cannot be read now is no turn that is not there.
    let closed = std::os::unix::fs::PermissionsExt::from_mode(0o000);
    std::fs::set_permissions(&path, closed).unwrap();
    let found = crate::past_talk::named(rig.dir.path(), &rig.agent, &run, "t-2", since).await;
    assert!(found.is_err());
    std::fs::remove_file(&path).unwrap();
    let found = crate::past_talk::named(rig.dir.path(), &rig.agent, &run, "t-2", since).await;
    assert_eq!(found.unwrap().map(|turn| turn.key.turn), None);
}

/// **Only the last turn of a run that was unloaded is the agent's own**, and
/// one that is asked by its name says the same of itself as in the talk.
#[tokio::test]
async fn a_turn_before_the_last_is_no_summary() {
    use crate::past_talk::{End, named};
    let Some(rig) = rig().await else { return };
    let feed = rig.feed("1", 1).await;
    let silent = |turn: &str| {
        let close = json!({"close": "clean", "reason": null, "reply": null});
        [
            started(turn, 2_000),
            event(turn, "message.assistant", 2_000, parts("kept back")),
            event(turn, "turn.closed", 2_000, close),
        ]
        .concat()
    };
    let unload = event("t-4", "unload", 2_000, json!({}));
    let lines = [turns(1, 2), silent("t-3"), silent("t-4"), unload].concat();
    rig.run(&feed, 1, "2026-12-20T00:00:00Z", lines.as_bytes())
        .await;
    let store = &rig.fresh.store;
    let runs = store.runs_newest(&rig.agent, None, 1).await.unwrap();
    let read = async |turn: &str, since: i64| {
        let since = chrono::DateTime::from_timestamp_millis(since).unwrap();
        named(rig.dir.path(), &rig.agent, &runs[0].1, turn, since)
            .await
            .unwrap()
    };
    let third = read("t-3", 0).await.expect("it is there");
    assert!(third.end == End::Nothing && !third.system);
    assert_eq!(third.reply(), None, "what was kept back is not given");
    assert!(read("t-4", 0).await.expect("it is there").system);
    // Nothing is read that landed before the time asked for.
    assert!(read("t-3", 1_500).await.is_some());
    assert!(read("t-2", 1_500).await.is_none());
}

/// **A call the model attempted and the parse could not recover is shown in the
/// turn**, not left out as though the answer held nothing (#40).
/// Perturbation: read the message's `shown` words by `text_of`, and the turn says the
/// answer held no text.
#[test]
fn an_unrecovered_call_is_shown_in_the_turn() {
    const FRAGMENT: &str = "<tool_call>{\"name\": \"clock\"";
    let block = json!({ "type": "unrecovered_call", "fragment": FRAGMENT });
    let lines = [
        started("t", 5),
        event("t", "message.assistant", 0, json!({ "content": [block] })),
        decoded("t", 1),
        event(
            "t",
            "turn.closed",
            9,
            json!({"close": "clean", "reply": {"decode": 1}}),
        ),
    ]
    .concat();
    let dir = crate::test_dir::tempdir().unwrap();
    let path = dir.path().join("run.ndjson");
    std::fs::write(&path, &lines).unwrap();
    let mut read = crate::past_talk::read_run(path, 1, lines.len() as u64, 20, 1 << 20, 64).turns;
    assert_eq!(read.len(), 1);
    let shown = match read.remove(0).answer {
        Answer::Said(said) | Answer::Closed(said) | Answer::Part(said) => said,
        Answer::Cut { said, closed } => format!("{said} {closed}"),
        Answer::Open => String::new(),
    };
    assert!(
        shown.contains(FRAGMENT),
        "the attempted call is not shown; the turn reads: {shown:?}"
    );
}

/// **Words before a call that was not read stay** in a turn that broke off after
/// it (#40): the page shows both, the words first.
///
/// Perturbation: in `Words::last`, show the last message that holds anything
/// alone, and the words are gone.
#[test]
fn words_before_an_unrecovered_call_stay_in_a_turn_that_broke() {
    let said = |block: Value| event("t", "message.assistant", 0, json!({ "content": [block] }));
    let lines = [
        started("t", 5),
        said(json!({ "type": "text", "text": "First I look." })),
        decoded("t", 1),
        said(json!({ "type": "unrecovered_call", "fragment": "<tool_call>" })),
        decoded("t", 2),
        event("t", "turn.closed", 9, json!({ "close": "stopped" })),
    ]
    .concat();
    let dir = crate::test_dir::tempdir().unwrap();
    let path = dir.path().join("run.ndjson");
    std::fs::write(&path, &lines).unwrap();
    let mut read = crate::past_talk::read_run(path, 1, lines.len() as u64, 20, 1 << 20, 64).turns;
    let Answer::Cut { said, .. } = read.remove(0).answer else {
        panic!("the turn is not cut");
    };
    let (words, call) = (said.find("First I look."), said.find("<tool_call>"));
    assert!(words.is_some() && words < call, "{said}");
}
