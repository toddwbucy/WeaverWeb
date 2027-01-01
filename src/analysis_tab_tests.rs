//! conforms: web-the-analysis-tab-shows-what-the-program-says
//!
//! **The Analysis tab** (Spec 6.7), against the analysis program itself and
//! a talk that nobody had (`tests/fixtures/a-garden-talk.ndjson`), its two
//! runs laid in the rig's trace store as the catch lays them. No test
//! reaches an agent.

use axum::http::StatusCode;
use chrono::{Datelike, Utc};

use crate::admin_tests::{send_as, signed_in};
use crate::analysis_tests::installed;
use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::verbs_tests::{Operated, operated};

const TALK: &str = include_str!("../tests/fixtures/a-garden-talk.ndjson");
pub(crate) const FIRST: &str = "2026-12-20T09:15:00.000Z-a1-0000000000000001";
pub(crate) const SECOND: &str = "2026-12-28T16:40:00.000Z-a1-0000000000000002";

/// The feed lines of a run whose events are `events`, each chained to the
/// line before it, ended by an `end` line where `ended`.
pub(crate) fn chained(run: &str, events: &[&str], ended: bool) -> String {
    let started = &run[..24];
    let head = format!(r#""run":{{"started":"{started}","on_full":"mark_gap","buffer":33554432}}"#);
    let of_events = events.iter().map(|event| format!(r#""event":{event}"#));
    let end = ended.then(|| r#""end":{"reason":"closed"}"#.to_owned());
    let mut prev = "0".repeat(64);
    let mut text = String::new();
    for (n, body) in [head].into_iter().chain(of_events).chain(end).enumerate() {
        let line = format!(r#"{{"n":{},"prev":"{prev}",{body}}}"#, n + 2);
        prev = sha256_hex(line.as_bytes());
        text.push_str(&line);
        text.push('\n');
    }
    text
}

/// The events of one run of the talk.
pub(crate) fn events(run: &str) -> Vec<&'static str> {
    let named = format!(r#""run":"{run}""#);
    let of_run = |line: &&str| line[..120].contains(&named);
    TALK.lines().filter(of_run).collect()
}

/// A run laid as the catch lays one: its row, and its file with `after`
/// behind the bytes that the row commits. Its end was caught, and its feed goes on.
pub(crate) async fn laid(o: &Operated, run_n: u64, run: &str, trace: &str, after: &str) {
    let feed = "tf-00000000000000f1";
    sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place) \
         VALUES ($1, $2, '00000000000000f1', 1) ON CONFLICT DO NOTHING",
    )
    .bind(feed)
    .bind(&o.karl)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, run_id, started, first_prev, last_n, \
         end_reason, end_hash, closed, file_bytes) \
         VALUES ($1, $2, $3, $4, repeat('0', 64), $2, 'closed', repeat('1', 64), false, $5)",
    )
    .bind(feed)
    .bind(run_n as i64)
    .bind(run)
    .bind(&run[..24])
    .bind(trace.len() as i64)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    let folder = o.rig.trace_store().join(&o.karl).join(feed);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join(format!("run-{run_n}.ndjson")),
        format!("{trace}{after}"),
    )
    .unwrap();
}

/// The rig with both runs of the talk, or none where the suite has no
/// database or no program.
pub(crate) async fn talked(test: &str) -> Option<Operated> {
    installed(test)?;
    let o = operated(&["show"]).await?;
    talk_laid(&o).await;
    Some(o)
}

/// Both runs of the talk, laid in the rig's trace store.
pub(crate) async fn talk_laid(o: &Operated) {
    for (run_n, run) in [(1, FIRST), (2, SECOND)] {
        laid(o, run_n, run, &chained(run, &events(run), true), "").await;
    }
}

pub(crate) async fn asked(o: &Operated, query: &str, session: &str) -> (StatusCode, String) {
    let uri = format!("/workbench/analysis/{}{query}", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, session).await;
    (status, page)
}

pub(crate) async fn page(o: &Operated, query: &str) -> String {
    let (status, page) = asked(o, query, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{query}: {page}");
    page
}

pub(crate) fn turn(run: &str, turn: &str) -> String {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", run)
        .append_pair("turn", turn)
        .finish();
    format!("?{query}")
}

/// The words of `page` between its tags, one space between two of them.
pub(crate) fn words(page: &str) -> String {
    let mut out = String::new();
    for piece in page.split('<').skip(1) {
        out.push_str(piece.split_once('>').map_or("", |(_, text)| text));
        out.push(' ');
    }
    let out = decoded(&out);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a page says of a time in the fixtures' year: a list names the year of
/// a conversation that did not begin in this one.
fn listed(said: &str) -> String {
    match Utc::now().year() {
        2026 => said.to_owned(),
        _ => said.replace(" Dec, ", " Dec 2026, "),
    }
}

pub(crate) fn holds(page: &str, all: &[&str]) {
    let said = words(page);
    for one in all.iter().map(|one| listed(one)) {
        assert!(said.contains(&one), "{one:?} is not in: {said}");
    }
}

pub(crate) fn lacks(page: &str, none: &[&str]) {
    let said = words(page);
    for one in none.iter().map(|one| listed(one)) {
        assert!(!said.contains(&one), "{one:?} is in: {said}");
    }
}

/// Where the main button leads.
fn next(page: &str) -> Option<String> {
    let foot = &page[page.find(r#"id="bench-go""#).unwrap()..];
    let link = foot.split("href=\"").nth(1)?;
    Some(decoded(link.split('"').next()?))
}

/// **The tab opens on the newest conversation's first turn, and the main
/// button goes through the turns** to the end of the list. Each conversation
/// says how many turns it holds, the newest first.
///
/// Perturbations (measured 2026-12-30): list the oldest first; leave the main button on the open
/// turn; ask the open run alone, and the other says no count.
#[tokio::test]
async fn the_tab_opens_on_the_newest_conversation_and_goes_from_turn_to_turn() {
    let Some(o) = talked("the_tab_opens").await else {
        return;
    };
    let first = page(&o, "").await;
    holds(
        &first,
        &[
            "28 Dec, 16:40 4 turns",
            "20 Dec, 09:15 2 turns",
            "/remember when do I water the tomatoes",
            "Is it warm enough outside to water them now?",
        ],
    );
    let said = words(&first);
    let at = |time: &str| said.find(&listed(time)).unwrap();
    assert!(at("28 Dec, 16:40") < at("20 Dec, 09:15"));
    // The turns of a conversation that is not open are not listed.
    lacks(
        &first,
        &["Every Tuesday and Friday, before breakfast. Stopped"],
    );
    let mut at = first;
    let mut went = Vec::new();
    while let Some(to) = next(&at) {
        went.push(to.clone());
        assert!(went.len() < 9, "{went:?}");
        let (status, _, drawn) = send_as(&o.rig.app, "GET", &to, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{to}: {drawn}");
        at = drawn;
    }
    let of = |run: &str, turn: Option<&str>| {
        let run = run.replace(':', "%3A");
        let turn = turn.map_or(String::new(), |turn| format!("&turn={turn}"));
        format!("/workbench/analysis/{}?run={run}{turn}", o.karl)
    };
    assert_eq!(
        went,
        [
            of(SECOND, Some("t-2")),
            of(SECOND, Some("t-3")),
            of(SECOND, Some("t-4")),
            of(FIRST, None),
            of(FIRST, Some("t-2")),
        ]
    );
    holds(&at, &["This is the last turn of the list."]);
}

/// **A turn is drawn as the program tells it**: what it ran on, what the
/// person typed, each search with what it was asked and whether each row
/// stood before the model, the answer, and what the turn added. The standing
/// instructions come from the earlier run that holds their words.
///
/// Perturbations (measured 2026-12-30): leave the second ask out, and the
/// instructions' words are missing; say the next row's word beside a row.
#[tokio::test]
async fn a_turn_is_drawn_as_the_program_tells_it() {
    let Some(o) = talked("a_turn_is_drawn").await else {
        return;
    };
    let t1 = page(&o, &turn(SECOND, "t-1")).await;
    holds(
        &t1,
        &[
            "28 December 2026, 16:40 UTC",
            "temperature 0.7, loop remember",
            "A person typed /remember when do I water the tomatoes",
            "It looked in its tables with search_said and found 1 row. It stood before the model.",
            "caller operator most 6 until ~ words [\"tomatoes\", \"water\"]",
            "before breakfast. shown whole",
            "On Tuesday and Friday, before breakfast. You told me so on 20 December.",
            "3 seconds The record",
            "The record does not say how unsure the model was here.",
            "What this turn added for the model",
            "The standing instructions and the earlier turns of this conversation may stand before it.",
            "Its standing instructions You are a careful garden helper.",
        ],
    );
    // The run and the count of hits stand in the row and are not its words.
    lacks(&t1, &["does not hold all of their words", "Show where"]);

    let t2 = page(&o, &turn(SECOND, "t-2")).await;
    holds(
        &t2,
        &[
            "It looked in its tables with search_said and found nothing.",
            "The loop answered in words of its own, and the trace keeps only their digest.",
            "The model was not asked anything here.",
        ],
    );
    let t3 = page(&o, &turn(SECOND, "t-3")).await;
    holds(
        &t3,
        &[
            "The model's working memory was cut back from 6400 tokens to 31.",
            "It used the tool read_thermometer.",
            "The tool answered. Its answer 11 degrees",
            "Yes. It is 11 degrees, so there is no frost.",
        ],
    );
    let t4 = page(&o, &turn(SECOND, "t-4")).await;
    holds(
        &t4,
        &[
            "Write me a planting plan for the whole year. Stopped",
            "The model wrote this. What it wrote January: order seeds.",
            "Stopped by a person.",
        ],
    );
}

/// **The parts that the model was unsure in are marked in the answer
/// itself**, as the program cut them, and every text of the trace is plain
/// text: its markup is letters, and a mark that turns the reading direction
/// is taken out.
///
/// Perturbations (measured 2026-12-30): write the question unescaped; leave
/// `plain` out; mark the part before the unsure one; mark the answer that the
/// parts are not; offer a place for a piece that wrote nothing.
#[tokio::test]
async fn the_unsure_parts_are_marked_and_every_text_is_plain() {
    let Some(o) = talked("the_unsure_parts").await else {
        return;
    };
    let t1 = page(&o, &turn(FIRST, "t-1")).await;
    assert!(
        t1.contains(r#"You have not<mark> told</mark><mark> me</mark> yet. When"#),
        "{t1}"
    );
    holds(
        &t1,
        &[
            "garden-350m, temperature 0, loop remember",
            "At 3 of the 14 pieces it wrote, the model was as unsure as between two equal choices",
            "One of these pieces wrote no words.",
            "Unsure does not mean wrong, and sure does not mean right.",
            "Show where",
            "Unsure in the answer at: told me",
            "<b>When</b> did I say I would water the tomatoes?",
            "14 tokens written",
        ],
    );
    assert!(!t1.contains("<b>When"), "{t1}");
    assert!(!t1.contains('\u{202e}') && !t1.contains("202e"), "{t1}");
    // Its folder is the appliance's own.
    lacks(&t1, &["/opt/models", ".gguf"]);

    // An output that is not letter for letter the answer is marked on its
    // own, beside the answer and never in it.
    let t2 = page(&o, &turn(FIRST, "t-2")).await;
    holds(
        &t2,
        &[
            "Unsure in this text of the model's:",
            "Friday, before breakfast.",
        ],
    );
    let answer = t2.split(r#"<p class="talk-said">"#).nth(1).unwrap();
    assert!(
        !answer.split("</p>").next().unwrap().contains("<mark>"),
        "{t2}"
    );
}

/// **What the page cannot draw it says**, and it draws the rest: a turn or a
/// conversation that is not there, one with no turn, a file shorter than its
/// row, and an agent without a trace. A line that the catch is still writing
/// is not read.
///
/// Perturbations (measured 2026-12-30): take the cut record's answer; leave
/// the open run unasked where the page's ask fails, and its turns are gone.
#[tokio::test]
async fn what_cannot_be_drawn_is_said_and_the_rest_is_drawn() {
    let Some(o) = talked("what_cannot_be_drawn").await else {
        return;
    };
    let gone = page(&o, &turn(SECOND, "t-9")).await;
    holds(
        &gone,
        &[
            "This conversation holds no such turn.",
            "28 Dec, 16:40 4 turns",
        ],
    );
    let (status, unknown) = asked(&o, "?run=r-gone", &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    holds(
        &unknown,
        &["holds no such conversation", "20 Dec, 09:15 2 turns"],
    );

    // A third that nobody talked in, still being written.
    let third = "2026-12-29T08:00:00.000Z-a1-0000000000000003";
    let events = events(FIRST);
    let opened: Vec<String> = [events[0], events[1]]
        .iter()
        .map(|event| event.replace(FIRST, third))
        .collect();
    let opened: Vec<&str> = opened.iter().map(String::as_str).collect();
    let trace = chained(third, &opened, false);
    laid(&o, 3, third, &trace, r#"{"n":5,"prev":"00"#).await;
    let newest = page(&o, "").await;
    holds(
        &newest,
        &[
            "29 Dec, 08:00 0 turns",
            "The trace holds no turn of this conversation.",
        ],
    );
    assert!(next(&newest).unwrap().contains("28T16"), "{newest}");

    // Its file ends before its row does: it alone is not drawn.
    sqlx::query("UPDATE trace.run SET file_bytes = file_bytes + 4096 WHERE run_n = 3")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let (_, short) = asked(&o, "", &o.bea_session).await;
    holds(&short, &["A trace that this needs could not be read."]);
    let beside = page(&o, &turn(SECOND, "t-1")).await;
    holds(
        &beside,
        &["28 Dec, 16:40 4 turns", "You told me so on 20 December."],
    );

    // The run that holds the standing instructions cannot be read: the turn
    // is drawn, and what is said is that failure and not that they are lost.
    sqlx::query("UPDATE trace.run SET file_bytes = file_bytes + 4096 WHERE run_n = 1")
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let without = page(&o, &turn(SECOND, "t-1")).await;
    holds(
        &without,
        &[
            "You told me so on 20 December.",
            "A trace that this needs could not be read.",
        ],
    );
    lacks(&without, &["does not hold all of their words"]);

    // A dropped trace is a conversation no more.
    sqlx::query("UPDATE trace.run SET dropped_by = $1, dropped_at = now(), dropped_record = $2")
        .bind(&o.bea)
        .bind(format!("au-{:016x}", 1))
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    let none = page(&o, "").await;
    holds(&none, &["No conversation of this agent is kept yet."]);
}

/// **A message meant for another run is said in words**, not by the agent's
/// own name for the refusal.
///
/// Perturbation: take the `other_run` arm out of `no_turn`, and the page says
/// `other_run`.
#[tokio::test]
async fn a_message_meant_for_another_run_is_said_so() {
    let Some(o) = talked("a_message_for_another_run").await else {
        return;
    };
    let run = "2026-12-29T08:00:00.000Z-a1-0000000000000003";
    let event = |n: usize, kind: &str, payload: &str| {
        format!(
            r#"{{"session":"garden","run":"{run}","turn":null,"sequence":"{n}","kind":"{kind}","subsystem":"harness","wall_ms":1798617600000,"monotonic_ns":"{n}","causal_parent":null,"payload":{payload}}}"#
        )
    };
    let of_run = [
        event(0, "load", r#"{"declaration":"d"}"#),
        event(1, "refusal", r#"{"seam":"world","case":"other_run"}"#),
    ];
    let trace = chained(run, &of_run.each_ref().map(String::as_str), true);
    laid(&o, 3, run, &trace, "").await;
    holds(
        &page(&o, "").await,
        &[
            "No turn began in this conversation. 1 message came and was turned away: it was written for another run of the agent.",
        ],
    );
}

/// **A conversation whose messages were turned away says that and not merely
/// that it has no turn**, and what a turn did after its answer is drawn below it.
#[tokio::test]
async fn what_was_turned_away_and_what_came_after_the_answer_are_said() {
    let Some(o) = talked("what_was_turned_away").await else {
        return;
    };
    let event = |run: &str, n: usize, turn: Option<&str>, kind: &str, payload: &str| {
        let turn = turn.map_or("null".to_owned(), |turn| format!("\"{turn}\""));
        format!(
            r#"{{"session":"garden","run":"{run}","turn":{turn},"sequence":"{n}","kind":"{kind}","subsystem":"harness","wall_ms":1798617600000,"monotonic_ns":"{n}","causal_parent":null,"payload":{payload}}}"#
        )
    };
    let refused = |case: &str| format!(r#"{{"seam":"world","case":"{case}"}}"#);
    let away = "2026-12-29T08:00:00.000Z-a1-0000000000000003";
    let of_away = [
        event(away, 0, None, "load", r#"{"declaration":"d"}"#),
        event(away, 1, None, "refusal", &refused("no_model")),
        event(away, 2, None, "refusal", &refused("no_model")),
        event(away, 3, None, "refusal", &refused("a_later_word")),
        event(away, 4, None, "refusal", &refused("report_unknown")),
    ];
    let trace = chained(away, &of_away.each_ref().map(String::as_str), true);
    laid(&o, 3, away, &trace, "").await;
    let page_of = page(&o, "").await;
    holds(
        &page_of,
        &[
            "29 Dec, 08:00 0 turns",
            "No turn began in this conversation. 3 messages came and were turned away: the agent had no model, a_later_word.",
        ],
    );
    lacks(&page_of, &["holds no turn"]);
    // Past a number of them the agent keeps one line for all the rest.
    let only = "2026-12-29T08:15:00.000Z-a1-0000000000000006";
    let of_only = [
        event(only, 0, None, "load", r#"{"declaration":"d"}"#),
        event(only, 1, None, "refusal", &refused("report_unknown")),
        event(only, 2, None, "refusal", &refused("more")),
    ];
    let trace = chained(only, &of_only.each_ref().map(String::as_str), true);
    laid(&o, 4, only, &trace, "").await;
    holds(
        &page(&o, "").await,
        &["No turn began in this conversation. The agent turned away more than its trace keeps."],
    );
    let more = "2026-12-29T08:30:00.000Z-a1-0000000000000004";
    let of_more = [
        event(more, 0, None, "load", r#"{"declaration":"d"}"#),
        event(more, 1, None, "refusal", &refused("no_loop")),
        event(more, 2, None, "refusal", &refused("more")),
    ];
    let trace = chained(more, &of_more.each_ref().map(String::as_str), true);
    laid(&o, 5, more, &trace, "").await;
    holds(
        &page(&o, "").await,
        &["At least 1 message came and was turned away: the agent had no loop to answer it."],
    );

    let late = "2026-12-29T09:00:00.000Z-a1-0000000000000005";
    let t = Some("t-1");
    let of_late = [
        event(late, 0, None, "load", r#"{"declaration":"d"}"#),
        event(late, 1, t, "turn.started", r#"{"request":"q","loop":"l"}"#),
        event(
            late,
            2,
            t,
            "model.output",
            r#"{"emission":"Hello.","finish":"complete"}"#,
        ),
        event(
            late,
            3,
            t,
            "loop.ask",
            r#"{"ask":"decode","tag":"1","arguments":{},"value":{"decode":1,"text":"Hello."}}"#,
        ),
        event(
            late,
            4,
            t,
            "state.append",
            r#"{"table":"notes","append":1,"values":{"words":"kept"},"origin":"loop"}"#,
        ),
        event(
            late,
            5,
            t,
            "turn.closed",
            r#"{"close":"clean","reply":{"decode":1}}"#,
        ),
    ];
    let trace = chained(late, &of_late.each_ref().map(String::as_str), true);
    laid(&o, 6, late, &trace, "").await;
    let drawn = words(&page(&o, "").await);
    let at = |text: &str| {
        drawn
            .find(text)
            .unwrap_or_else(|| panic!("{text}: {drawn}"))
    };
    assert!(at("Hello.") < at("After the answer:"), "{drawn}");
    assert!(at("After the answer:") < at("notes"), "{drawn}");
}

/// **What may hold a path of the operator's machine is shown to an operator of the
/// agent alone** (Spec 6.7). Who may only read it is told that there is more.
///
/// Perturbation: in `analysis::draw`, take every reader for an operator.
#[tokio::test]
async fn what_may_hold_a_path_is_shown_to_an_operator_alone() {
    let Some(o) = talked("what_may_hold_a_path").await else {
        return;
    };
    let run = "2026-12-29T09:00:00.000Z-a1-0000000000000003";
    let event = |n: usize, kind: &str, payload: &str| {
        let turn = if n == 0 { "null" } else { r#""t-1""# };
        format!(
            r#"{{"session":"garden","run":"{run}","turn":{turn},"sequence":"{n}","kind":"{kind}","subsystem":"harness","wall_ms":1798617600000,"monotonic_ns":"{n}","causal_parent":null,"payload":{payload}}}"#
        )
    };
    let refused = r#"{"seam":"decode","asked":{"ask":"open"},"refusal":{"kind":"overflow","resident":9,"requested":8,"capacity":7}}"#;
    let of_run = [
        event(0, "load", r#"{"declaration":"d"}"#),
        event(1, "turn.started", r#"{"request":"q","loop":"l"}"#),
        event(2, "refusal", refused),
        event(3, "turn.closed", r#"{"close":"clean"}"#),
    ];
    let trace = chained(run, &of_run.each_ref().map(String::as_str), true);
    laid(&o, 3, run, &trace, "").await;
    let more = "More is recorded of it, and a person who operates this agent can read it here.";
    let said = "The agent refused something here: decode, overflow.";
    let operated = page(&o, "").await;
    holds(&operated, &[said, "capacity 7"]);
    lacks(&operated, &[more]);

    let store = o.rig.store().clone();
    let (cal, cals) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, read) = asked(&o, "", &cals).await;
    assert_eq!(status, StatusCode::OK);
    holds(&read, &[said, more]);
    lacks(&read, &["capacity"]);
}

/// **The list is 20 to a page**: one that is older opens on a page that
/// begins with it, and the main button goes on to that page.
#[tokio::test]
async fn an_older_conversation_opens_a_page_that_begins_with_it() {
    let Some(o) = talked("an_older_conversation").await else {
        return;
    };
    let run = |n: u64| format!("2026-12-29T08:{n:02}:00.000Z-a1-{n:016x}");
    let first = events(FIRST);
    for n in 3..=21 {
        let run = run(n);
        let opened = [first[0], first[1]].map(|event| event.replace(FIRST, &run));
        let trace = chained(&run, &opened.each_ref().map(String::as_str), true);
        laid(&o, n, &run, &trace, "").await;
    }
    let newest = page(&o, "").await;
    holds(&newest, &["29 Dec, 08:21", "28 Dec, 16:40 4 turns"]);
    lacks(&newest, &["20 Dec, 09:15"]);
    // Past the last turn of the last one that is listed.
    let last = page(&o, &turn(SECOND, "t-4")).await;
    let to = next(&last).unwrap();
    assert!(to.contains("2026-12-20T09"), "{to}");
    let (status, _, older) = send_as(&o.rig.app, "GET", &to, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    holds(&older, &["20 Dec, 09:15 2 turns", "<b>When</b> did I say"]);
    lacks(&older, &["28 Dec, 16:40"]);
}

/// **A replay is no conversation** (Spec 6.7): the list does not hold it, and
/// its address is one that is not there.
///
/// Perturbation: in `runs_newest`, leave out `r.replay IS NULL`, and the tab
/// opens on it.
///
/// conforms: web-a-replay-is-no-conversation
#[tokio::test]
async fn a_replay_is_not_listed() {
    let Some(o) = talked("a_replay_is_not_listed").await else {
        return;
    };
    let before = page(&o, "").await;
    let run = "2026-12-29T10:00:00.000Z-a1-0000000000000003-replay";
    let again = events(SECOND).into_iter().map(|e| e.replace(SECOND, run));
    let again: Vec<String> = again.collect();
    let again: Vec<&str> = again.iter().map(String::as_str).collect();
    laid(&o, 3, run, &chained(run, &again, true), "").await;
    sqlx::query("UPDATE trace.run SET replay = 'replay' WHERE run_id = $1")
        .bind(run)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(words(&page(&o, "").await), words(&before));
    let (status, _) = asked(&o, &turn(run, "t-1"), &o.bea_session).await;
    let (unknown, _) = asked(&o, &turn("nobody", "t-1"), &o.bea_session).await;
    assert_eq!(status, unknown);
    assert_ne!(status, StatusCode::OK);
}

/// **Whoever holds no grant on the agent is answered as for one that is not
/// there**, and an observer reads the tab as an operator does. Talk leads to
/// it, and so does the agent's page.
///
/// Perturbation (measured 2026-12-30): read the session alone, and a person with no grant reads
/// the talk.
#[tokio::test]
async fn the_tab_is_for_whoever_holds_a_grant_on_the_agent() {
    let Some(o) = talked("the_tab_is_for").await else {
        return;
    };
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let refused = asked(&o, "", &cal_session).await;
    assert_eq!(refused.0, StatusCode::NOT_FOUND, "{}", refused.1);
    let uri = "/workbench/analysis/ag-00000000000000ff";
    let unknown = send_as(&o.rig.app, "GET", uri, None, &cal_session).await;
    assert_eq!((unknown.0, unknown.2), refused);
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, read) = asked(&o, "", &cal_session).await;
    assert_eq!(status, StatusCode::OK);
    holds(&read, &["You told me so on 20 December."]);
    for from in ["/workbench/talk/", "/agents/"] {
        let uri = format!("{from}{}", o.karl);
        let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK, "{from}");
        let to = format!(r#"href="/workbench/analysis/{}""#, o.karl);
        assert!(page.contains(&to), "{from}: {page}");
    }
}

/// **Analysis in the menu lists the agents that a person may read**, each
/// with its latest conversation and the way to its tab, and tells nobody of
/// an agent that they may not read.
#[tokio::test]
async fn analysis_in_the_menu_lists_the_agents_a_person_may_read() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store();
    let asked = async |session: &str| {
        let (status, _, page) = send_as(&o.rig.app, "GET", "/analysis", None, session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        page
    };
    let href = format!("/workbench/analysis/{}", o.karl);
    let before = asked(&o.bea_session).await;
    assert!(before.contains(&href), "{before}");
    holds(&before, &["none yet"]);
    talk_laid(&o).await;
    holds(&asked(&o.bea_session).await, &["28 Dec, 16:40"]);
    let (_, eve) = signed_in(&o.rig.app, s, &mut authenticator(), "eve").await;
    let none = asked(&eve).await;
    holds(&none, &["You hold no grant on an agent that is in use."]);
    assert!(!none.contains(&o.karl) && !none.contains("karl"), "{none}");
    let (status, ..) = send_as(&o.rig.app, "GET", "/analysis", None, "no-session").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
