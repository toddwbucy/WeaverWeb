//! conforms: web-a-fork-stands-beside-the-turn-it-left
//!
//! **A fork on the Analysis tab** (Spec 6.7), against the analysis program
//! itself: the garden talk of `analysis_tab_tests`, and talks that were played
//! on from its turns, laid in the rig's trace store as the catch lays them. No
//! test reaches an agent.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::admin_tests::send_as;
use crate::analysis_press_tests::{answered, form_of, kept};
use crate::analysis_tab_tests::{
    FIRST, SECOND, asked, chained, events, holds, lacks, laid, page, talked, turn, words,
};
use crate::verbs_tests::Operated;

pub(crate) const FORK: &str = "2026-12-31T02:14:00.000Z-a1-0000000000000009-play-on";
const LATER: &str = "2026-12-31T05:30:00.000Z-a1-000000000000000a-play-on";

/// A fork of the garden talk's second run, cut after the turn `through`: the
/// turns that it was fed, and each of `own`, which is a turn of the source, the
/// name that it has here and the words that were typed.
async fn forked(o: &Operated, n: u64, run: &str, through: u64, own: &[(&str, &str, &str)]) {
    let all = events(SECOND).into_iter().map(str::to_owned).collect();
    forked_from(o, (n, run), (SECOND, all), through, own).await;
}

/// The same, of the talk `source` with its events.
pub(crate) async fn forked_from(
    o: &Operated,
    (n, run): (u64, &str),
    (source, all): (&str, Vec<String>),
    through: u64,
    own: &[(&str, &str, &str)],
) {
    let mut lines = Vec::new();
    let mut take = |event: &str, named: Option<(&str, &str)>| {
        let mut event: Value = serde_json::from_str(event).unwrap();
        event["run"] = json!(run);
        event["sequence"] = json!(lines.len().to_string());
        if event["kind"] == "load" {
            event["payload"]["lineage"]["built_from"] =
                json!({"parent": event["session"], "run": source, "through": through});
        }
        if let Some((turn, typed)) = named {
            event["turn"] = json!(turn);
            if event["kind"] == "turn.started" {
                event["payload"]["request"] = json!(typed);
            }
        }
        lines.push(event.to_string());
    };
    let of = |turn: Option<&str>| {
        let turn = turn.map(str::to_owned);
        let named = move |event: &&String| {
            let event: Value = serde_json::from_str(event).unwrap();
            event["turn"].as_str().map(str::to_owned) == turn && event["kind"] != "unload"
        };
        all.iter().filter(named)
    };
    of(None).for_each(|event| take(event, None));
    for n in 1..=through {
        of(Some(&format!("t-{n}"))).for_each(|event| take(event, None));
    }
    for (from, name, typed) in own {
        of(Some(from)).for_each(|event| take(event, Some((name, typed))));
    }
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    laid(o, n, run, &chained(run, &lines, true), "").await;
    sqlx::query(
        "UPDATE trace.run SET replay = 'play_on', replayed_run = $2, replayed_through = $3 \
         WHERE run_id = $1",
    )
    .bind(run)
    .bind(source)
    .bind(through as i64)
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
}

/// The rows of the list's open conversation: whether each is a fork's, is the
/// open one, and its words.
pub(crate) fn picks(page: &str) -> Vec<(bool, bool, String)> {
    let rows = page.split(r#"<a class="turn-pick"#).skip(1);
    let of = |row: &str| {
        let row = row.split("</a>").next().unwrap();
        let class = row.split('"').next().unwrap();
        let words = words(&format!("<a {row}"));
        (class.contains("fork-pick"), class.contains("here"), words)
    };
    rows.map(of).collect()
}

/// **A fork stands under the turn whose message it took anew**, in the list
/// and in no list of conversations, and its first own turn is drawn beside
/// that turn, with the words that were changed. Its next turn stands alone.
///
/// Perturbations: hang it under the last turn that it was fed; draw the turns
/// that it was fed; leave the old turn out; or tell no word as changed.
#[tokio::test]
async fn a_fork_stands_beside_the_turn_that_it_left() {
    let Some(o) = talked("a_fork_stands_beside").await else {
        return;
    };
    let own = [
        ("t-4", "t-4", "Write me a planting plan for spring alone."),
        ("t-3", "t-5", "And is it cold outside?"),
    ];
    forked(&o, 3, FORK, 3, &own).await;
    // Another turn of the conversation is open: one row, under its turn.
    let list = page(&o, &turn(SECOND, "t-1")).await;
    holds(&list, &["28 Dec, 16:40 4 turns"]);
    lacks(&list, &["31 Dec", "And is it cold outside?", "As it was"]);
    let rows = picks(&list);
    let forks: Vec<bool> = rows.iter().map(|row| row.0).collect();
    assert_eq!(forks, [false, false, false, false, true], "{rows:?}");
    assert!(rows[4].2.contains("for spring alone. Fork, "), "{rows:?}");
    assert!(rows[0].1 && !rows[4].1, "{rows:?}");

    let open = page(&o, &turn(FORK, "t-4")).await;
    holds(
        &open,
        &[
            "As it was, 16:42",
            "Write me a planting plan for the whole year.",
            "The fork, ",
            "January: order seeds.",
        ],
    );
    assert!(open.contains(r#"class="pair""#), "{open}");
    assert!(
        open.contains("Write me a planting plan for <ins>spring alone</ins>."),
        "{open}"
    );
    assert_eq!(open.matches("<ins>").count(), 1);
    let rows = picks(&open);
    let forks: Vec<(bool, bool)> = rows.iter().map(|row| (row.0, row.1)).collect();
    let none = (false, false);
    assert_eq!(
        forks,
        [none, none, none, none, (true, true), (true, false)],
        "{rows:?}"
    );
    // A fork is not forked again, nor replayed.
    lacks(&open, &["Try it", "Replay it"]);
    holds(&open, &["It is not yet possible to fork a fork."]);

    // Without a turn its address opens the first of its own.
    let first = page(&o, &turn(FORK, "t-4").replace("&turn=t-4", "")).await;
    assert_eq!(words(&first), words(&open));

    let next = page(&o, &turn(FORK, "t-5")).await;
    holds(&next, &["And is it cold outside?", "The fork, "]);
    lacks(&next, &["As it was"]);
    assert!(!next.contains(r#"class="pair""#) && !next.contains("<ins>"));
    assert!(picks(&next)[5].1);

    // What it was fed is its conversation's, and no turn of the fork's.
    let fed = page(&o, &turn(FORK, "t-2")).await;
    holds(&fed, &["This conversation holds no such turn."]);
    // The turn that it left stands alone at its own address.
    let left = page(&o, &turn(SECOND, "t-4")).await;
    lacks(&left, &["As it was"]);
}

/// **A cut cannot end at a turn that asked the model nothing**, so a fork of
/// the turn after such a one leaves from before both and stands under the turn
/// whose message was changed. Two forks of one turn are two rows, the older
/// one first.
///
/// Perturbation: take the next turn whatever it did.
#[tokio::test]
async fn a_fork_hangs_past_a_turn_that_asked_nothing() {
    let Some(o) = talked("a_fork_hangs_past").await else {
        return;
    };
    let one = [("t-3", "t-2", "Is it cold enough outside?")];
    forked(&o, 3, FORK, 1, &one).await;
    let two = [("t-3", "t-2", "Is it dry outside?")];
    forked(&o, 4, LATER, 1, &two).await;
    let rows = picks(&page(&o, &turn(SECOND, "t-1")).await);
    let forks: Vec<bool> = rows.iter().map(|row| row.0).collect();
    assert_eq!(forks, [false, false, false, true, true, false], "{rows:?}");
    assert!(rows[3].2.contains("cold enough"), "{rows:?}");
    assert!(rows[4].2.contains("Is it dry"), "{rows:?}");
    let open = page(&o, &turn(LATER, "t-2")).await;
    holds(
        &open,
        &[
            "As it was, 16:41",
            "Is it warm enough outside to water them now?",
            "Is it dry outside?",
        ],
    );
    assert!(open.contains("Is it <ins>dry</ins> outside?"), "{open}");
}

async fn press(o: &Operated, run: &str, turn: &str) -> (StatusCode, String) {
    let uri = format!("/workbench/analysis/{}/mark", o.karl);
    let body = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", run)
        .append_pair("turn", turn)
        .append_pair("press", "correct")
        .finish();
    let (status, _, page) = send_as(&o.rig.app, "POST", &uri, Some(body), &o.bea_session).await;
    (status, page)
}

/// **A fork's own turns take marks**, which stand in the list, and a turn that
/// it was fed takes none under the fork's name.
///
/// Perturbations: find the conversations alone at a press; take a mark on a
/// turn that it was fed; or count the conversation's marks by the file alone.
#[tokio::test]
async fn a_forks_turns_take_marks() {
    let Some(o) = talked("a_forks_turns_take_marks").await else {
        return;
    };
    let own = [("t-4", "t-4", "Write me a planting plan for spring alone.")];
    forked(&o, 3, FORK, 3, &own).await;
    let (status, said) = press(&o, FORK, "t-3").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{said}");
    let (status, said) = press(&o, FORK, "t-4").await;
    assert!(
        status.is_success() || status.is_redirection(),
        "{status}: {said}"
    );
    let open = page(&o, &turn(FORK, "t-4")).await;
    assert!(open.contains(r#"aria-pressed="true""#), "{open}");
    let rows = picks(&open);
    assert!(rows[4].0 && rows[4].2.ends_with(" Right"), "{rows:?}");
    assert!(!rows[3].2.ends_with("Right"), "{rows:?}");

    // One of the conversation that its trace holds no more is counted neither on
    // the page nor in the answer to a press on the fork.
    let marks = o.rig.marks_dir().join(format!("{}.ndjson", o.karl));
    let mut old = kept(&o).remove(0);
    let digest = old["turn_sha256"].as_str().expect("the turn's digest");
    old["turn_sha256"] = "0".repeat(digest.len()).into();
    (old["run"], old["turn"]) = (SECOND.into(), "t-1".into());
    let held = std::fs::read_to_string(&marks).unwrap();
    std::fs::write(&marks, format!("{held}{old}\n")).unwrap();
    let said = |page: &str| {
        let of = page.split_once(r#"id="look-open-marked""#).unwrap().1;
        let of = of.split_once('>').unwrap().1;
        of.split('<').next().unwrap().to_owned()
    };
    let whole = said(&page(&o, &turn(FORK, "t-4")).await);
    let again = form_of(FORK, "t-4", &[("press", "should_have_looked")]);
    let (status, _, column) = answered(&o, &o.bea_session, again).await;
    assert_eq!(status, StatusCode::OK, "{column}");
    assert_eq!(said(&column), whole);
}

/// **A fork whose trace was dropped is not there**, in the list or at its
/// address, and neither is one of a conversation that was.
///
/// Perturbation: open one whose trace was dropped.
#[tokio::test]
async fn a_fork_that_is_not_there_is_not_opened() {
    let Some(o) = talked("a_fork_that_is_not_there").await else {
        return;
    };
    let own = [("t-4", "t-4", "Write me a planting plan for spring alone.")];
    forked(&o, 3, FORK, 3, &own).await;
    forked(&o, 4, LATER, 3, &own).await;
    let drop = async |run: &str| {
        sqlx::query(
            "UPDATE trace.run SET dropped_by = $2, dropped_at = now(), \
             dropped_record = 'au-0000000000000001' WHERE run_id = $1",
        )
        .bind(run)
        .bind(&o.bea)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
    };
    drop(FORK).await;
    let list = page(&o, &turn(SECOND, "t-4")).await;
    assert_eq!(picks(&list).iter().filter(|row| row.0).count(), 1);
    let (status, gone) = asked(&o, &turn(FORK, "t-4"), &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    lacks(&gone, &["spring alone"]);
    let (status, other) = asked(&o, &turn(LATER, "t-4"), &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    drop(SECOND).await;
    let (status, gone) = asked(&o, &turn(LATER, "t-4"), &o.bea_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    lacks(&gone, &["spring alone"]);
    holds(
        &page(&o, &turn(FIRST, "t-1")).await,
        &["20 Dec, 09:15 2 turns"],
    );
}
