//! The agent page as the data cycle (`src/surfaces/cycle.rs`, `src/cycle.rs`;
//! Spec 6.5, act b): the page answers as the agent page does to a person
//! without a grant; it draws four lanes and a band that only reads, the
//! laid schema's queries, appends and tables, and a turn of the window with
//! each event's mark; and its stream sends each card that lands after, and
//! the next turn where the page follows the latest. Each test runs on a
//! store of its own with a real listener. No name is a real one.

use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use tokio_stream::StreamExt;
use tower::ServiceExt;

use crate::admin_tests::{admin, send_as, signed_in};
use crate::agents_tests::{Rig, rig};
use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::link::state_install::InstallEntry;
use crate::loop_tests::decoded;
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::store::AgentId;
use crate::store::audit::Target;
use crate::store::loop_object_tests::session_of;
use crate::store::schema::{self, SchemaWrote, VersionSource};
use crate::surfaces::cycle::{
    BAND_UNLIT, ELECTION_DEFAULT, ELECTION_UNLAID, ENTRIES_SAID, FILTER_SAID, LOOP_NOT_FOUND,
    NO_ENTRY, NOT_IN_THIS_VERSION, STATE_SAID,
};
use crate::traceview::TraceEvent;

const UNKNOWN: &str = "ag-0123456789abcdef";

/// A rig with an admin's two agents, karl and jane, and bea signed in
/// holding the observer role on karl alone.
async fn granted() -> Option<(Rig, String, String, String, String)> {
    let rig = rig().await?;
    let s = rig.store();
    let (_, admin_session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (karl, _) = rig.register(&admin_session, "box-a", "karl").await;
    let (jane, _) = rig.register(&admin_session, "box-b", "jane").await;
    let (bea, session) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let granted = host::grant_add(s, &bea, "observer", Some(&karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    Some((rig, karl, jane, bea, session))
}

/// An event of the agent's trace as the window holds it.
fn ev(
    seq: u64,
    turn: Option<&str>,
    kind: &str,
    wall_ms: i64,
    payload: serde_json::Value,
) -> TraceEvent {
    let mut raw = json!({ "run": "r1", "sequence": seq, "kind": kind, "wall_ms": wall_ms, "payload": payload });
    if let Some(t) = turn {
        raw["turn"] = json!(t);
    }
    TraceEvent {
        seq,
        mark: None,
        run: Some("r1".into()),
        turn: turn.map(str::to_owned),
        kind: Some(kind.into()),
        raw,
        replayed: false,
    }
}

/// The page at `uri` as `session` reads it: its status and its text.
async fn read(rig: &Rig, uri: &str, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(&rig.app, "GET", uri, None, session).await;
    (status, decoded(&page))
}

/// **The cycle draws four lanes and a band that only reads**: Loop, Trace,
/// Filter and State in that order, the band along their foot, the Filter
/// lane's sentence and the State lane's, no form on the lanes or the
/// opened column, and none in the chat but its turn; an agent without a
/// grant, an unknown one, and its stream, answer alike.
///
/// Perturbations (each measured 2026-12-17): draw the State lane before the
/// Filter lane, and the order fails; put a form posting to the agent's loop
/// before the band, and the lanes' check fails.
#[tokio::test]
async fn the_cycle_draws_four_lanes_and_a_band_that_only_reads() {
    let Some((rig, karl, jane, _, session)) = granted().await else {
        return;
    };
    let (status, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    let at = |needle: &str| {
        page.find(needle)
            .unwrap_or_else(|| panic!("{needle}: {page}"))
    };
    let lanes = [
        at(r#"id="lane-loop""#),
        at(r#"id="lane-trace""#),
        at(r#"id="lane-filter""#),
        at(r#"id="lane-state""#),
        at(r#"id="cycle-band""#),
    ];
    assert!(lanes.windows(2).all(|w| w[0] < w[1]), "{lanes:?}");
    for said in [FILTER_SAID, STATE_SAID, BAND_UNLIT] {
        assert!(page.contains(said), "{said}");
    }
    for said in NOT_IN_THIS_VERSION {
        assert!(page.contains(said), "{said}");
    }
    assert!(
        page.contains(&format!(
            r#"<a href="/agents/{karl}/cycle" class="here" aria-current="page">The data cycle</a>"#
        )),
        "the rail marks the cycle"
    );
    let lanes_from = at(r#"<div class="cycle-grid">"#);
    let chat_from = at(r#"<aside class="ring-chat" id="chat""#);
    assert!(
        !page[lanes_from..chat_from].contains("<form"),
        "the lanes and the opened column write nothing"
    );
    let turn_post = format!("/agents/{karl}/turn");
    let chat_to = chat_from + page[chat_from..].find("</aside>").unwrap();
    for form in page[chat_from..chat_to]
        .match_indices("<form")
        .map(|(i, _)| &page[chat_from + i..])
    {
        let action = form
            .split("action=\"")
            .nth(1)
            .and_then(|a| a.split('"').next())
            .unwrap_or("");
        assert!(
            action == turn_post,
            "a form in the cycle's chat posts to {action}"
        );
    }

    for agent in [jane.as_str(), UNKNOWN] {
        for uri in [
            format!("/agents/{agent}/cycle"),
            format!("/agents/{agent}/cycle/stream"),
        ] {
            let (status, answer) = read(&rig, &uri, &session).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {answer}");
        }
    }
    let (status, _) = read(&rig, "/agents/not-an-agent/cycle", &session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// **The lanes read the laid schema and the latest install**: the query
/// with the table its proof reads, the append with no behaviour row naming
/// it, the table with its rows sent; an opened query its SQL, an opened
/// table its columns.
#[tokio::test]
async fn the_lanes_read_the_laid_schema_and_the_rows_sent() {
    let Some((rig, karl, _, bea, session)) = granted().await else {
        return;
    };
    let s = rig.store();
    let id: AgentId = karl.parse().unwrap();
    let (status, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("No schema is laid on this agent"), "{page}");
    // **The election opened says why it shows none**, before a lay and after
    // one of a file that names none.
    let election = format!("/agents/{karl}/cycle?open=election");
    let (_, page) = read(&rig, &election, &session).await;
    assert!(page.contains(ELECTION_UNLAID), "{page}");

    let text = "[[table]]\nname = \"note\"\nkey = \"id\"\n\
        [[table.column]]\nname = \"id\"\ntype = \"integer\"\nrequired = true\n\
        [[table.column]]\nname = \"origin\"\ntype = \"text\"\nrequired = true\n\
        [[table.column]]\nname = \"body\"\ntype = \"text\"\nrequired = true\n\
        [[query]]\nname = \"recent\"\nsql = \"SELECT origin, body FROM note WHERE id = :id\"\n\
        parameters = [{ name = \"id\", type = \"integer\" }]\n\
        [[append]]\nname = \"keep\"\ntable = \"note\"\n\
        binding = [{ column = \"origin\", input = \"origin\" }, { column = \"body\", input = \"received\" }]\n";
    // Saving a schema version takes the operator's `seed` line.
    let operator = host::grant_add(s, &bea, "operator", Some(&karl), None).await;
    assert!(operator.ok, "{}", operator.value);
    let schema_id = s.mint_key("sc").await.unwrap();
    let version_id = s.mint_key("sv").await.unwrap();
    let first = s
        .state_first(&bea, Target::Schema(&schema_id), schema::NEW)
        .await
        .unwrap();
    let wrote = s
        .new_schema(
            session_of(s, &bea).await,
            &bea,
            &id,
            &schema_id,
            "noted",
            &version_id,
            text,
            VersionSource::File,
            None,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(wrote, SchemaWrote::Done(1));
    let lay = s.mint_key("au").await.unwrap();
    s.schema_lay_record(
        &lay,
        &id,
        &bea,
        &version_id,
        1,
        &sha256_hex(text.as_bytes()),
        text.len(),
    )
    .await
    .unwrap();
    s.schema_lay_answered(&lay, false).await.unwrap();

    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert!(page.contains(">recent</a>: reads note"), "{page}");
    assert!(
        page.contains(">keep</a>, into note; no behaviour row sent names it"),
        "{page}"
    );
    assert!(
        page.contains("No install of state has been answered"),
        "{page}"
    );

    // A behaviour row naming the append, written straight into the store
    // as an install sends it.
    let row_id = s.mint_key("sr").await.unwrap();
    let row_first = s.mint_key("au").await.unwrap();
    let behaviour = r#"{"verb":"says","noun_kind":"note","action_kind":"append","action":"keep"}"#;
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         VALUES ($1, 1, $2, 'gate_input', 'g1', $3, encode(sha256(convert_to($3, 'UTF8')), 'hex'), \
         octet_length($3), false, $4, 'typed', $5, $6)",
    )
    .bind(&row_id)
    .bind(&karl)
    .bind(behaviour)
    .bind(&version_id)
    .bind(&bea)
    .bind(&row_first)
    .execute(&s.pool)
    .await
    .unwrap();
    let install = s.mint_key("au").await.unwrap();
    let digest = sha256_hex(b"rows");
    s.state_install_record(
        &install,
        &id,
        &bea,
        &version_id,
        (1, &digest, 10),
        &[
            InstallEntry {
                key: "note".into(),
                entry: None,
                table_rows: Some(3),
                rows: Vec::new(),
                sha256: digest.clone(),
                bytes: 10,
            },
            InstallEntry {
                key: "gate_input".into(),
                entry: None,
                table_rows: Some(1),
                rows: vec![(row_id.clone(), 1)],
                sha256: digest.clone(),
                bytes: 10,
            },
        ],
    )
    .await
    .unwrap();
    sqlx::query("INSERT INTO state_install_answer (first_record, save_point) VALUES ($1, $2)")
        .bind(&install)
        .bind("sp-1")
        .execute(&s.pool)
        .await
        .unwrap();
    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert!(
        page.contains(">note</a>: 3 rows, laid at install"),
        "{page}"
    );

    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?open=query:recent"),
        &session,
    )
    .await;
    assert!(
        page.contains("SELECT origin, body FROM note WHERE id = :id"),
        "{page}"
    );
    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?open=table:note"),
        &session,
    )
    .await;
    assert!(page.contains("<dt>body</dt><dd>text</dd>"), "{page}");
    let (_, page) = read(&rig, &election, &session).await;
    assert!(
        page.contains(ELECTION_DEFAULT) && !page.contains(ELECTION_UNLAID),
        "{page}"
    );

    // **An opened rule lists the behaviour rows that name it** (Spec 6.5).
    assert!(
        page.contains(">keep</a>, into note; named by gate_input: says note"),
        "{page}"
    );
    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?open=rule:keep"),
        &session,
    )
    .await;
    assert!(
        page.contains("named by the behaviour row gate_input: says note, sent at install"),
        "{page}"
    );
}

/// **A query's ask is marked read, a write written by the loop, every other
/// event trace only**, on the page: the turn drawn from the window, each card
/// with its mark, the write's entry in the State lane's entries card, and
/// the band lit when the opened event is the read.
///
/// Perturbation (measured 2026-12-19): link the State lane's tables without
/// the turn shown, and the tables' link drops the turn.
#[tokio::test]
async fn a_turn_is_drawn_with_its_marks_and_the_band_lights_on_a_read() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let windows = rig.listener.windows();
    // The run's load names one loop; the turn names another.
    windows.ingest(
        &karl,
        ev(0, None, "load", 900, json!({
            "composer": { "file": "composer.lua", "sha256": "cc" },
            "loops": [{ "name": "triage", "file": "triage.lua", "sha256": "ab", "max_decodes": 4 }],
        })),
    );
    windows.ingest(
        &karl,
        ev(
            1,
            Some("t1"),
            "turn.started",
            1_000,
            json!({ "request": "hello", "loop": "default" }),
        ),
    );
    windows.ingest(
        &karl,
        ev(2, Some("t1"), "loop.ask", 1_250, json!({ "ask": "query", "tag": 1,
            "arguments": { "name": "recent" }, "value": { "columns": [], "rows": [[1], [2]], "more": false } })),
    );
    windows.ingest(
        &karl,
        ev(
            3,
            Some("t1"),
            "state.write",
            1_300,
            json!({ "key": "k", "value": { "n": 7 } }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            4,
            Some("t1"),
            "model.output",
            1_400,
            json!({ "emission": "x" }),
        ),
    );
    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert!(
        page.contains(r#"id="ev-1""#) && page.contains(r#"id="ev-3""#),
        "{page}"
    );
    assert!(page.contains("+250 ms"), "{page}");
    assert!(
        page.contains("read by the loop</span> the loop read tables the laid schema does not name through recent, 2 rows back"),
        "{page}"
    );
    assert!(
        page.contains("written by the loop</span> the loop wrote the entry k through the tee"),
        "{page}"
    );
    assert!(
        page.contains("trace only</span> no rule catches it"),
        "{page}"
    );
    assert!(page.contains(BAND_UNLIT), "{page}");
    // The entries card, in the State lane.
    let state = &page[page.find(r#"id="lane-state""#).expect("the State lane")
        ..page.find(r#"id="cycle-band""#).expect("the band")];
    assert!(state.contains(r#"id="cycle-entries""#), "{state}");
    assert!(state.contains(ENTRIES_SAID), "{state}");
    assert!(
        state.contains(&format!(
            r#"<a href="/agents/{karl}/cycle?turn=t1&open=event%3A3">k</a> <span class="pill mark-written">written by the loop</span> {{"n":7}} (event 3)"#
        )),
        "{state}"
    );
    assert!(!state.contains(NO_ENTRY), "{state}");
    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?turn=t1&open=entries"),
        &session,
    )
    .await;
    assert!(page.contains(r#"k = {"n":7} (event 3)"#), "{page}");

    // **Every link names the turn shown**, the election's and the cards'.
    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert!(
        page.contains(&format!(
            r#"href="/agents/{karl}/cycle?turn=t1&open=event:2""#
        )),
        "{page}"
    );
    // The loops' and the channels' columns' links too (CodeRabbit on #475).
    for open in ["loops", "channels", "tables", "clear"] {
        assert!(
            page.contains(&format!(
                r#"href="/agents/{karl}/cycle?turn=t1&open={open}""#
            )),
            "{open}: {page}"
        );
    }

    // **A loop the load does not hold is said so**, never drawn with the
    // composer's digest, and the opened loop lists the load's loops.
    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?turn=t1&open=loop"),
        &session,
    )
    .await;
    assert!(page.contains(LOOP_NOT_FOUND), "{page}");
    assert!(!page.contains(r#"<span class="mono">cc</span>"#), "{page}");
    assert!(
        page.contains("triage: triage.lua, sha256 ab, max_decodes 4"),
        "{page}"
    );

    // **The newest break is drawn**, after the turn's latest event, and a
    // discontinuity opened is its reason with no mark.
    windows.mark(&karl, "the relay restarted");
    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert!(page.contains("the relay restarted"), "{page}");
    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?turn=t1&open=event:5"),
        &session,
    )
    .await;
    assert!(page.contains("A discontinuity"), "{page}");
    assert!(
        page.contains("<dt>reason</dt><dd>the relay restarted</dd>"),
        "{page}"
    );
    assert!(!page.contains("<dt>mark</dt>"), "{page}");

    // **A turn the window holds nothing of is said so.**
    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle?turn=gone"), &session).await;
    assert!(page.contains(crate::cycle::NOT_IN_WINDOW), "{page}");

    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?turn=t1&open=event:2"),
        &session,
    )
    .await;
    assert!(page.contains(r#"class="cycle-band lit""#), "{page}");
    let (_, page) = read(
        &rig,
        &format!("/agents/{karl}/cycle?turn=t1&open=event:3"),
        &session,
    )
    .await;
    assert!(page.contains(BAND_UNLIT), "{page}");

    // A turn whose start has left the window is drawn from what remains.
    windows.ingest(
        &karl,
        ev(
            5,
            Some("t9"),
            "model.output",
            2_000,
            json!({ "emission": "x" }),
        ),
    );
    let (_, page) = read(&rig, &format!("/agents/{karl}/cycle?turn=t9"), &session).await;
    assert!(page.contains(crate::cycle::START_LEFT), "{page}");
    assert!(page.contains(NO_ENTRY), "{page}");
}

/// The cycle's stream for `query`, open.
async fn open(rig: &Rig, karl: &str, query: &str, session: &str) -> axum::body::BodyDataStream {
    let response = rig
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/agents/{karl}/cycle/stream?{query}"))
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, format!("__Host-weaver_session={session}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.into_body().into_data_stream()
}

/// Read the stream until `needle` arrives, within two seconds.
async fn until(stream: &mut axum::body::BodyDataStream, needle: &str) -> String {
    let mut read = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while let Ok(Some(Ok(chunk))) = tokio::time::timeout_at(deadline, stream.next()).await {
        read.push_str(&String::from_utf8_lossy(&chunk));
        if read.contains(needle) {
            break;
        }
    }
    read
}

/// **A turn is drawn live through the one reader**: the stream sends each
/// card of the turn that lands after the page's cursor, rendered, by its
/// id; a write's landing as the entries card again, whole, holding the
/// entries the page drew and the new one; a discontinuity as a card; nothing
/// of another turn; and, where the page follows the latest turn, the next
/// turn's start as a `turn` event.
///
/// Perturbations (each measured 2026-12-17): send every event whatever its
/// turn, and the other turn's card reaches the stream; send no `turn`
/// event, and the followed stream never names t2; send no entries card when
/// a write lands, and the stream never redraws the entries.
#[tokio::test]
async fn a_turn_is_drawn_live_through_one_trace_reader() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let windows = rig.listener.windows();
    windows.ingest(
        &karl,
        ev(
            1,
            Some("t1"),
            "turn.started",
            1_000,
            json!({ "request": "hello" }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            2,
            Some("t1"),
            "state.write",
            1_050,
            json!({ "key": "drawn", "value": 1 }),
        ),
    );
    let mut stream = open(&rig, &karl, "after=2&turn=t1&follow=1", &session).await;
    windows.ingest(
        &karl,
        ev(
            3,
            Some("t1"),
            "model.output",
            1_100,
            json!({ "emission": "hi", "finish": "stop" }),
        ),
    );
    let got = until(&mut stream, "ev-3").await;
    assert!(got.contains("event: card"), "{got}");
    assert!(got.contains("id: 3"), "{got}");
    assert!(got.contains("+100 ms"), "{got}");
    assert!(!got.contains("event: entries"), "{got}");
    windows.ingest(
        &karl,
        ev(
            4,
            Some("t1"),
            "state.write",
            1_150,
            json!({ "key": "landed", "value": "v" }),
        ),
    );
    let got = until(&mut stream, "event: entries").await;
    assert!(got.contains("ev-4"), "{got}");
    let got = format!("{got}{}", until(&mut stream, "</div>").await);
    let entries = &got[got.find("event: entries").expect("the entries event")..];
    assert!(entries.contains(r#"id="cycle-entries""#), "{entries}");
    assert!(
        entries.contains(">drawn</a>") && entries.contains(">landed</a>"),
        "{entries}"
    );
    windows.mark(&karl, "the link to admin-con was lost");
    let got = until(&mut stream, "admin-con was lost").await;
    assert!(got.contains("cycle-card gap"), "{got}");
    windows.ingest(
        &karl,
        ev(
            6,
            Some("t0"),
            "model.output",
            1_200,
            json!({ "emission": "elsewhere" }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            7,
            Some("t2"),
            "turn.started",
            1_300,
            json!({ "request": "next" }),
        ),
    );
    let got = until(&mut stream, "event: turn").await;
    assert!(got.contains("data: t2"), "{got}");
    assert!(!got.contains("elsewhere"), "{got}");
}

/// **The stream catches up, and reads the window again after a lag**: a
/// stream opened behind the window sends what the window holds past its
/// start first, the entries card after a write among it; and a view the
/// broadcast drops events for reads the turn again from the window, so the
/// entries card never shows an overwritten key as standing.
///
/// Perturbation (measured 2026-12-18): answer a lag with its mark alone, and
/// the entries card never shows the key's later value.
#[tokio::test]
async fn the_stream_catches_up_and_reads_the_window_again_after_a_lag() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let windows = rig.listener.windows();
    windows.ingest(
        &karl,
        ev(
            1,
            Some("t1"),
            "turn.started",
            1_000,
            json!({ "request": "hello" }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            2,
            Some("t1"),
            "state.write",
            1_010,
            json!({ "key": "k", "value": 1 }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            3,
            Some("t1"),
            "model.output",
            1_020,
            json!({ "emission": "early" }),
        ),
    );
    // Opened behind the window: what lies past `after` is sent first.
    let mut stream = open(&rig, &karl, "after=1&turn=t1", &session).await;
    let got = until(&mut stream, "event: entries").await;
    assert!(got.contains("ev-2") && got.contains("ev-3"), "{got}");
    assert!(got.contains("early"), "{got}");
    assert!(got.contains(">k</a>"), "{got}");

    // More than the broadcast holds lands at once: the view lags.
    windows.ingest(
        &karl,
        ev(
            4,
            Some("t1"),
            "state.write",
            1_030,
            json!({ "key": "k", "value": 2 }),
        ),
    );
    for seq in 5..1_200u64 {
        windows.ingest(
            &karl,
            ev(
                seq,
                Some("t1"),
                "model.output",
                1_040,
                json!({ "emission": "x" }),
            ),
        );
    }
    let mut read = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let needle = "over the write of event 2";
    while let Ok(Some(Ok(chunk))) = tokio::time::timeout_at(deadline, stream.next()).await {
        read.push_str(&String::from_utf8_lossy(&chunk));
        if read.contains(needle) {
            break;
        }
    }
    let entries = &read[read
        .rfind("event: entries")
        .expect("an entries event after the lag")..];
    assert!(entries.contains(needle), "{entries}");
    assert!(
        entries.contains("(event 4, over the write of event 2)"),
        "{entries}"
    );
    assert!(read.contains("ev-1199"), "the cards past the lag");
}

/// **A followed stream names a turn begun before it opened** (Spec 6.5): a
/// page drawn on t1 whose stream opens after t2 started receives t2 as a
/// `turn` event at once, its `turn.started` having landed before the
/// stream subscribed; a stream pinned to a turn without following names
/// nothing.
///
/// Perturbation (measured 2026-12-18): drop the stream's first check of the latest turn, and the
/// followed stream never names t2.
#[tokio::test]
async fn a_followed_stream_names_a_turn_begun_before_it_opened() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let windows = rig.listener.windows();
    windows.ingest(
        &karl,
        ev(
            1,
            Some("t1"),
            "turn.started",
            1_000,
            json!({ "request": "hello" }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            2,
            Some("t2"),
            "turn.started",
            1_100,
            json!({ "request": "next" }),
        ),
    );
    let mut followed = open(&rig, &karl, "after=1&turn=t1&follow=1", &session).await;
    let got = until(&mut followed, "event: turn").await;
    assert!(got.contains("data: t2"), "{got}");
    let mut pinned = open(&rig, &karl, "after=1&turn=t1", &session).await;
    let got = until(&mut pinned, "event: turn").await;
    assert!(!got.contains("event: turn"), "{got}");
}

/// **A resumed stream sends the entries card again** (Spec 6.5): a browser
/// resuming past a write's card, its `Last-Event-ID` naming it, receives
/// the entries card holding that write, which a stream opened at the same
/// cursor by the page does not send.
///
/// Perturbation (measured 2026-12-18): send the entries card on a resumed stream only where a
/// write lands after it, and the resumed stream never sends it.
#[tokio::test]
async fn a_resumed_stream_sends_the_entries_card_again() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let windows = rig.listener.windows();
    windows.ingest(
        &karl,
        ev(
            1,
            Some("t1"),
            "turn.started",
            1_000,
            json!({ "request": "hello" }),
        ),
    );
    windows.ingest(
        &karl,
        ev(
            2,
            Some("t1"),
            "state.write",
            1_050,
            json!({ "key": "drawn", "value": 1 }),
        ),
    );
    let response = rig
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/agents/{karl}/cycle/stream?after=1&turn=t1"))
                .header(header::ORIGIN, ORIGIN)
                .header(header::COOKIE, format!("__Host-weaver_session={session}"))
                .header("last-event-id", "2")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut resumed = response.into_body().into_data_stream();
    let got = until(&mut resumed, ">drawn</a>").await;
    assert!(got.contains("event: entries"), "{got}");
    assert!(!got.contains("ev-2"), "the card is not sent again: {got}");
    let mut opened = open(&rig, &karl, "after=2&turn=t1", &session).await;
    let got = until(&mut opened, "event: entries").await;
    assert!(!got.contains("event: entries"), "{got}");
}

/// **A view past the window's ring marks the loss with no count** (Spec
/// 6.5): a stream that falls behind by more than the window holds sends,
/// before the cards the window still holds, one mark saying events it no
/// longer holds are not shown, naming no count, since the broadcast's count
/// takes in what the window gave back.
///
/// Perturbation (measured 2026-12-18): mark the lag with the broadcast's count, and the mark
/// names a number.
#[tokio::test]
async fn a_view_past_the_windows_ring_marks_the_loss_with_no_count() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let windows = rig.listener.windows();
    windows.ingest(
        &karl,
        ev(
            1,
            Some("t1"),
            "turn.started",
            1_000,
            json!({ "request": "hello" }),
        ),
    );
    let mut stream = open(&rig, &karl, "after=1&turn=t1", &session).await;
    for seq in 2..=crate::traceview::RING_CAP as u64 + 100 {
        windows.ingest(
            &karl,
            ev(
                seq,
                Some("t1"),
                "model.output",
                1_040,
                json!({ "emission": "x" }),
            ),
        );
    }
    // The mark leads the lag's batch, before the cards the window holds.
    let mut read = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let ended = |read: &str| {
        read.find("event: mark")
            .is_some_and(|at| read[at..].contains("\n\n"))
    };
    while let Ok(Some(Ok(chunk))) = tokio::time::timeout_at(deadline, stream.next()).await {
        read.push_str(&String::from_utf8_lossy(&chunk));
        if ended(&read) {
            break;
        }
    }
    let mark = &read[read.find("event: mark").expect("the loss's mark")..];
    let mark = &mark[..mark.find("\n\n").unwrap_or(mark.len())];
    assert!(
        mark.contains("events it no longer holds are not shown"),
        "{mark}"
    );
    assert!(!mark.chars().any(|c| c.is_ascii_digit()), "{mark}");
}

/// **The rail lists the data cycle, the database and the board** (Spec
/// 6.5, act (e), R0): the ring's link is gone from the rail.
///
/// Perturbation (measured 2026-12-24): put the ring's link back in the
/// rail, and the rail's views are not the three.
#[tokio::test]
async fn the_rail_lists_the_data_cycle_the_database_and_the_board() {
    let Some((rig, karl, _, _, session)) = granted().await else {
        return;
    };
    let (status, page) = read(&rig, &format!("/agents/{karl}/cycle"), &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let views = page
        .split(r#"<span class="views" id="agent-views">"#)
        .nth(1)
        .and_then(|v| v.split("</span>").next())
        .expect("the rail's views");
    assert_eq!(
        views,
        format!(
            r#"<a href="/agents/{karl}/cycle" class="here" aria-current="page">The data cycle</a><a href="/agents/{karl}/loop?database=open">The database</a><a href="/agents/{karl}/loop?board=open">The board</a>"#
        ),
        "the rail's views are the data cycle, the database and the board"
    );
}

/// **The ring is gone, and its address answers the data cycle** (Spec 6.5,
/// act (e), R1): the loop's address, bare or carrying any member of the
/// ring's selection, answers 303 to the agent's data cycle, reading
/// nothing, the same for an agent the person holds no grant on and an
/// unknown one, which the data cycle then answers 404 alike; an identity of
/// another shape is 400. The database and the board keep their members.
/// The agent's own page links the data cycle and not the loop's address,
/// and the columns' kept layout and their module are served no more (the
/// held banner's link to the data cycle's chat is `held_tests`').
///
/// Perturbation (measured 2026-12-24): link the agent's own page to the
/// loop's address again, and its link to the data cycle is missing.
#[tokio::test]
async fn the_rings_address_answers_the_data_cycle_and_no_page_links_it() {
    let Some((rig, karl, jane, _, session)) = granted().await else {
        return;
    };
    let cycle = format!("/agents/{karl}/cycle");
    for query in [
        "",
        "?step=model",
        "?table=prompts",
        "?links=all",
        "?entries=open",
        "?entry=new",
        "?rows=routes&row=new",
        "?wide=entries",
        "?wide=rows&of=routes",
    ] {
        let uri = format!("/agents/{karl}/loop{query}");
        let (status, headers, body) = send_as(&rig.app, "GET", &uri, None, &session).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{uri}: {body}");
        assert_eq!(
            headers.get(header::LOCATION).and_then(|v| v.to_str().ok()),
            Some(cycle.as_str()),
            "{uri}"
        );
        assert!(!body.contains("ring"), "{uri}: {body}");
    }
    // Reading nothing: an agent without a grant and an unknown one are
    // sent on alike, and the data cycle answers both 404.
    for other in [jane.as_str(), UNKNOWN] {
        let (status, headers, _) = send_as(
            &rig.app,
            "GET",
            &format!("/agents/{other}/loop"),
            None,
            &session,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{other}");
        let to = headers[header::LOCATION].to_str().unwrap().to_owned();
        assert_eq!(to, format!("/agents/{other}/cycle"));
        let (status, _) = read(&rig, &to, &session).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{to}");
    }
    let (status, _) = read(&rig, "/agents/karl/loop", &session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // The database and the board stand at their members.
    for kept in ["?database=open", "?board=open"] {
        let (status, page) = read(&rig, &format!("/agents/{karl}/loop{kept}"), &session).await;
        assert_eq!(status, StatusCode::OK, "{kept}: {page}");
    }
    let (status, own) = read(&rig, &format!("/agents/{karl}"), &session).await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert!(
        own.contains(&format!(
            r#"<a href="/agents/{karl}/cycle">its agent page</a>"#
        )),
        "the agent's own page links the data cycle: {own}"
    );
    assert!(
        !own.contains(&format!(r#"href="/agents/{karl}/loop""#)),
        "and not the loop's address: {own}"
    );
    let (status, _) = read(&rig, "/agent-page/columns.css", &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the columns' stylesheet");
    let (status, _) = read(&rig, "/assets/surfaces/agent_columns.js", &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "the columns' module");
}
