//! conforms: web-a-replay-stands-under-its-conversation
//!
//! **The replays under their conversation** on the Analysis tab (Spec 6.7),
//! by the analysis program itself, over traces that each test makes.

use serde_json::{Value, json};

use crate::analysis_plan_tests::{THIRD, replayable};
use crate::analysis_tab_tests::{chained, holds, lacks, laid, page, talked, turn};
use crate::verbs_tests::Operated;

/// **A replay of the third conversation, laid as the catch lays one**: the
/// lines of what it was fed, with `again` at the second answer's fourth token,
/// and its own close where it has one.
async fn fed_again(o: &Operated, n: u64, close: Option<Value>, again: u64) -> String {
    let run = format!("2026-12-29T1{n}:00:00.000Z-a1-000000000000000{n}-replay");
    let source = replayable(THIRD);
    let events = source.lines().filter_map(|line| {
        let mut line: Value = serde_json::from_str(line).unwrap();
        Some(line["event"].take()).filter(|event| !event.is_null())
    });
    let mut events: Vec<Value> = events.collect();
    let of_replay = |kind: &str, payload: Value| {
        let mut line = events[0].clone();
        line["kind"] = kind.into();
        line["payload"] = payload;
        line
    };
    let opened = of_replay("replay.opened", json!({"reader_elected": false}));
    let closed = close.map(|outcome| of_replay("replay.closed", json!({"outcome": outcome})));
    events.retain(|line| {
        let kind = line["kind"].as_str().unwrap();
        !["load", "unload", "message.system"].contains(&kind)
    });
    let measured = |line: &&mut Value| line["kind"] == "model.measurement" && line["turn"] == "t-2";
    events.iter_mut().find(measured).unwrap()["payload"]["output_tokens"][3] = again.into();
    let all = [opened].into_iter().chain(events).chain(closed);
    let all: Vec<String> = all
        .enumerate()
        .map(|(n, mut line)| {
            line["sequence"] = n.to_string().into();
            line["run"] = run.as_str().into();
            line["session"] = "replay-x".into();
            line.to_string()
        })
        .collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    laid(o, 3 + n, &run, &chained(&run, &all, true), "").await;
    sqlx::query(
        "UPDATE trace.run SET replay = 'replay', replayed_run = $2, replayed_through = 2 \
         WHERE run_id = $1",
    )
    .bind(&run)
    .bind(THIRD)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    run
}

async fn set(o: &Operated, run: &str, to: &str) {
    let set = format!("UPDATE trace.run SET {to} WHERE run_id = $1");
    let done = sqlx::query(sqlx::AssertSqlSafe(set)).bind(run);
    done.execute(&o.rig.store().pool).await.unwrap();
}

/// **Each replay stands under its own conversation, newest first**, with what
/// the program says that it came to, and under no other. One whose trace is
/// not whole is not judged, one that was dropped is gone, and past three the
/// page says where the older ones are.
///
/// Perturbations: list the replays under every conversation; judge one that
/// has not ended; keep a dropped one; say nothing of the older ones; or hand
/// the program the conversation first.
#[tokio::test]
async fn a_replay_stands_under_its_conversation() {
    let Some(o) = talked("a_replay_stands_under").await else {
        return;
    };
    laid(&o, 3, THIRD, &replayable(THIRD), "").await;
    let here = turn(THIRD, "t-1");
    lacks(&page(&o, &here).await, &["Played again"]);
    let certified = json!({"kind": "certified"});
    let parted = json!({"kind": "token_path", "position": 1, "recorded": 7, "recomputed": 9});
    let diverged = json!({"kind": "diverged", "divergence": parted});
    let first = fed_again(&o, 1, Some(certified.clone()), 7).await;
    fed_again(&o, 2, Some(diverged), 9).await;
    fed_again(&o, 3, None, 7).await;
    let page_of = page(&o, &here).await;
    let text = crate::analysis_tab_tests::words(&page_of);
    let at = |said: &str| {
        text.find(said)
            .unwrap_or_else(|| panic!("{said:?} is not in: {text}"))
    };
    let came = [
        "13:00, up to turn 2. It was stopped before its end.",
        "12:00, up to turn 2. The model chose otherwise in turn 2.",
        "11:00, up to turn 2. Every word came out again.",
    ];
    assert!(
        at(came[0]) < at(came[1]) && at(came[1]) < at(came[2]),
        "{text}"
    );
    lacks(&page_of, &["older replays"]);
    lacks(&page(&o, "").await, &["thyme"]);
    lacks(
        &page(&o, &turn(crate::analysis_tab_tests::FIRST, "t-1")).await,
        &["Played again"],
    );

    let last = fed_again(&o, 4, Some(certified), 7).await;
    set(&o, &last, "end_reason = NULL, end_hash = NULL").await;
    let four = page(&o, &here).await;
    holds(
        &four,
        &[
            "14:00, up to turn 2. It has not ended yet.",
            "Its older replays are on the trace store page.",
        ],
    );
    lacks(&four, &["11:00, up to"]);
    // By its own end, or by its feed's close without one.
    let ended = "end_reason = 'closed', end_hash = repeat('1', 64)";
    for to in ["closed = true", &format!("closed = false, {ended}")] {
        set(&o, &last, to).await;
        holds(
            &page(&o, &here).await,
            &["14:00, up to turn 2. Every word came out again."],
        );
    }
    set(
        &o,
        &last,
        &format!(
            "dropped_at = now(), dropped_by = '{}', dropped_record = 'au-0000000000000001'",
            o.bea
        ),
    )
    .await;
    let left = page(&o, &here).await;
    lacks(&left, &["14:00, up to", "older replays"]);
    holds(&left, &["11:00, up to"]);
    set(&o, &first, "replay = 'play_on'").await;
    lacks(&page(&o, &here).await, &["11:00, up to"]);
}
