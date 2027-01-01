//! **A held turn read from the trace, and its clears** (Spec 6.3, 7.10; the
//! operator contract's section 8.17 and `weaver-trace-Spec` section 3 at
//! WeaverAgent main `de3574af`): `link::hold` alone, no store and no
//! listener. Every perturbation below names its guard, and was measured
//! with the guard removed.

use super::hold::{
    HeldBy, Hold, Holds, RETRY_PAST_MS, Risky, Seen, Start, Still, Stretch, TEXT_BOUND, marked,
    read,
};
use crate::link::admin_service::HeldAnswer;
use crate::store::AgentId;
use crate::traceview::TraceEvent;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

const RUN: &str = "0123456789abcdef";
const TURN: &str = "t-7";

fn agent() -> AgentId {
    "ag-0123456789abcdef".parse().unwrap()
}

fn at(ms: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_millis(ms).unwrap()
}

/// A record of `kind` in `run`, of `turn`, with `payload`.
fn record(kind: &str, run: &str, turn: Option<&str>, payload: Value) -> TraceEvent {
    let mut raw = json!({"kind": kind, "run": run, "sequence": 9, "payload": payload});
    if let Some(turn) = turn {
        raw["turn"] = json!(turn);
    }
    TraceEvent {
        seq: 9,
        mark: None,
        run: Some(run.to_owned()),
        turn: turn.map(str::to_owned),
        kind: Some(kind.to_owned()),
        raw,
        replayed: false,
    }
}

/// A tripwire's `held` record as #814 spells it, every member present.
fn held_payload() -> Value {
    json!({
        "state": "held",
        "by": "tripwire",
        "risky": [
            {"word": "wipe", "risky_verb": "remove"},
            {"word": "get rid of", "risky_verb": "discard"}
        ],
        "english": "Please wipe the logs and get rid of the backups.",
        "ste": "Clean the logs. Keep the backups.",
        "hold_ms": 300000,
        "deadline_ns": 5,
        "deadline_wall_ms": 1_800_000_000_000_u64
    })
}

fn held_record() -> TraceEvent {
    record("turn.path", RUN, Some(TURN), held_payload())
}

fn hold_of(seen: Seen) -> Hold {
    match seen {
        Seen::Held(hold) => hold,
        other => panic!("expected a hold, got {other:?}"),
    }
}

/// **A `held` record is read whole**: the envelope's run and turn as it
/// carries them, what held it, the English, the STE, each risky row in
/// order, and the deadline a caller shows. `deadline_ns`, the harness's own clock, is
/// never read.
///
/// Perturbation (measured 2026-12-16): read the risky verb from `word`, and the rows differ.
#[test]
fn a_held_record_is_read_whole() {
    let hold = hold_of(read(&held_record(), at(1)));
    assert_eq!((hold.run.as_str(), hold.turn.as_str()), (RUN, TURN));
    assert_eq!(hold.by, HeldBy::Tripwire);
    assert_eq!(
        hold.english.as_deref(),
        Some("Please wipe the logs and get rid of the backups.")
    );
    assert_eq!(
        hold.ste.as_deref(),
        Some("Clean the logs. Keep the backups.")
    );
    assert_eq!(
        hold.risky,
        [
            Risky {
                word: "wipe".into(),
                verb: "remove".into()
            },
            Risky {
                word: "get rid of".into(),
                verb: "discard".into()
            }
        ]
    );
    assert_eq!(hold.deadline_wall_ms, 1_800_000_000_000);
    assert_eq!(hold.read_at, at(1));
    assert_eq!((hold.asking, hold.said), (None, None));
}

/// **`by`, `english`, `ste` and `risky` are optional** (the Planner's word
/// of 2026-12-16; WeaverAgent #814): a tripwire's record without its STE is
/// a hold with the English alone; a loop's `hold` record, no text and no
/// risky row, is a hold by the hold step; a record naming no `by`, as #810
/// wrote, is a tripwire's, and one naming a `by` this server does not know
/// is a hold all the same. A malformed risky row is left out rather than
/// failing the hold.
///
/// Perturbations (each measured 2026-12-16): require `ste`, and the record
/// is read as malformed, no hold; require the English, and a loop's `hold`
/// record is read as malformed.
#[test]
fn a_held_record_without_its_texts_or_risky_is_a_hold() {
    let mut payload = held_payload();
    payload.as_object_mut().unwrap().remove("ste");
    payload.as_object_mut().unwrap().remove("risky");
    let hold = hold_of(read(&record("turn.path", RUN, Some(TURN), payload), at(1)));
    assert_eq!(hold.ste, None);
    assert!(hold.risky.is_empty());
    assert!(hold.english.is_some());

    let stepped = json!({
        "state": "held",
        "by": "hold",
        "risky": [],
        "hold_ms": 300000,
        "deadline_ns": 5,
        "deadline_wall_ms": 1_800_000_000_000_u64
    });
    let hold = hold_of(read(
        &record("turn.path", RUN, Some(TURN), stepped.clone()),
        at(1),
    ));
    assert_eq!(hold.by, HeldBy::Hold);
    assert_eq!((hold.english, hold.ste), (None, None));
    assert!(hold.risky.is_empty());

    let mut payload = held_payload();
    payload.as_object_mut().unwrap().remove("by");
    let hold = hold_of(read(&record("turn.path", RUN, Some(TURN), payload), at(1)));
    assert_eq!(hold.by, HeldBy::Tripwire);
    let mut unknown = stepped;
    unknown["by"] = json!("a_later_step");
    let hold = hold_of(read(&record("turn.path", RUN, Some(TURN), unknown), at(1)));
    assert_eq!(hold.by, HeldBy::Unknown);

    let mut payload = held_payload();
    payload["risky"] = json!([{"word": "wipe"}, 7, {"word": "", "risky_verb": "x"}, {"word": "erase", "risky_verb": "remove"}]);
    let hold = hold_of(read(&record("turn.path", RUN, Some(TURN), payload), at(1)));
    assert_eq!(
        hold.risky,
        [Risky {
            word: "erase".into(),
            verb: "remove".into()
        }]
    );
}

/// **A `held` record missing what the panel cannot do without is no
/// hold**: its deadline, its run or turn, or a run or turn
/// outside 1 to 256 bytes or holding a control character, as an answer
/// could not name it.
///
/// Perturbation (measured 2026-12-16): drop the run's shape check, and a run of 257
/// bytes is a hold.
#[test]
fn a_held_record_without_its_deadline_or_identity_sets_no_hold() {
    let mut payload = held_payload();
    payload.as_object_mut().unwrap().remove("deadline_wall_ms");
    let seen = read(&record("turn.path", RUN, Some(TURN), payload), at(1));
    assert!(
        matches!(&seen, Seen::Malformed { why, run: Some(r) } if why.contains("deadline_wall_ms") && r == RUN),
        "{seen:?}"
    );
    let seen = read(&record("turn.path", RUN, None, held_payload()), at(1));
    assert!(matches!(seen, Seen::Malformed { .. }), "{seen:?}");
    let long = "r".repeat(257);
    let seen = read(
        &record("turn.path", &long, Some(TURN), held_payload()),
        at(1),
    );
    assert!(matches!(seen, Seen::Malformed { .. }), "{seen:?}");
    let seen = read(
        &record("turn.path", RUN, Some("t\u{7}"), held_payload()),
        at(1),
    );
    assert!(matches!(seen, Seen::Malformed { .. }), "{seen:?}");
}

/// **The English and the STE are cut at the trace's value bound**, at a
/// character boundary.
///
/// Perturbation (measured 2026-12-16): drop the cut, and the English is kept whole.
#[test]
fn the_held_texts_are_cut_at_the_bound() {
    let mut payload = held_payload();
    let long = format!("{}\u{e9}", "a".repeat(TEXT_BOUND - 1));
    payload["english"] = json!(long);
    payload["ste"] = json!(long);
    let hold = hold_of(read(&record("turn.path", RUN, Some(TURN), payload), at(1)));
    assert_eq!(hold.english.unwrap().len(), TEXT_BOUND - 1);
    assert_eq!(hold.ste.unwrap().len(), TEXT_BOUND - 1);
}

/// **A hold's end is read by its run and turn**: `released`, and
/// `refused` naming its cause, each of the five.
///
/// Perturbation (measured 2026-12-16): read `refused` as any other record, and its
/// end is not seen.
#[test]
fn a_released_or_refused_record_is_the_holds_end() {
    let seen = read(
        &record(
            "turn.path",
            RUN,
            Some(TURN),
            json!({"state": "released", "line": "release-turn", "uid": 0}),
        ),
        at(1),
    );
    assert_eq!(
        seen,
        Seen::Ended {
            run: RUN.into(),
            turn: TURN.into(),
            how: "released".into()
        }
    );
    for cause in ["person", "hold_ms", "unload", "stop", "fault"] {
        let seen = read(
            &record(
                "turn.path",
                RUN,
                Some(TURN),
                json!({"state": "refused", "cause": cause}),
            ),
            at(1),
        );
        assert_eq!(
            seen,
            Seen::Ended {
                run: RUN.into(),
                turn: TURN.into(),
                how: format!("refused: {cause}")
            }
        );
    }
}

/// **The hold clears on its end alone, or on a record of a later run**: a
/// `held` sets it; another turn's end, a record of its own run, a
/// turnless `answer_dropped` and a mark leave it; its own `released` or
/// `refused` clears it; and any record of another run clears it, a
/// malformed `held` among them.
///
/// Perturbation (measured 2026-12-16): clear on any end, whatever its turn, and the
/// hold goes on another turn's end.
#[test]
fn the_hold_clears_on_its_end_or_a_record_of_a_later_run() {
    let holds = Holds::default();
    let ag = agent();
    assert!(holds.observe(&ag, read(&held_record(), at(1))));
    let other_turn = record(
        "turn.path",
        RUN,
        Some("t-8"),
        json!({"state": "released", "line": "release-turn", "uid": 0}),
    );
    assert!(!holds.observe(&ag, read(&other_turn, at(2))));
    assert!(!holds.observe(&ag, read(&record("fault", RUN, None, json!({})), at(2))));
    let dropped = record(
        "turn.path",
        RUN,
        None,
        json!({"state": "answer_dropped", "of_turn": TURN, "of_sequence": 3}),
    );
    assert!(!holds.observe(&ag, read(&dropped, at(2))));
    let mark = TraceEvent {
        seq: 10,
        mark: Some("a gap".into()),
        run: None,
        turn: None,
        kind: None,
        raw: json!(null),
        replayed: false,
    };
    assert!(!holds.observe(&ag, read(&mark, at(2))));
    assert!(holds.of(&ag).is_some(), "the hold stands");

    let refused = record(
        "turn.path",
        RUN,
        Some(TURN),
        json!({"state": "refused", "cause": "hold_ms"}),
    );
    assert!(holds.observe(&ag, read(&refused, at(3))));
    assert_eq!(holds.of(&ag), None);

    holds.observe(&ag, read(&held_record(), at(4)));
    assert!(holds.observe(
        &ag,
        read(&record("load", "fedcba9876543210", None, json!({})), at(5))
    ));
    assert_eq!(holds.of(&ag), None, "a later run's first record clears it");

    holds.observe(&ag, read(&held_record(), at(6)));
    let mut later = held_payload();
    later.as_object_mut().unwrap().remove("deadline_wall_ms");
    let malformed = record("turn.path", "fedcba9876543210", Some(TURN), later);
    assert!(holds.observe(&ag, read(&malformed, at(7))));
    assert_eq!(
        holds.of(&ag),
        None,
        "a later run's malformed held clears it"
    );
}

/// **A `not_held` naming the hold clears it, and a `show` asked after the
/// hold was read that answers unloaded clears it**; a `not_held` naming
/// another turn, and a `show` asked before a live hold was read, leave it.
/// **A hold read from an opening's replay goes with any unloaded `show`**
/// whenever it was asked (the Planner's review of #459, M1).
///
/// Perturbations (each measured 2026-12-16): clear on an unloaded show
/// whenever it was asked, and a show asked before the live hold clears it;
/// clear a replayed hold only by the ask's time, and the replayed hold
/// stands.
#[test]
fn a_not_held_or_a_later_unloaded_show_clears_the_hold() {
    let holds = Holds::default();
    let ag = agent();
    holds.observe(&ag, read(&held_record(), at(100)));
    assert!(!holds.not_held(&ag, RUN, "t-8"));
    assert!(holds.not_held(&ag, RUN, TURN));
    assert_eq!(holds.of(&ag), None);

    holds.observe(&ag, read(&held_record(), at(100)));
    assert!(!holds.unloaded(&ag, at(99)), "a show asked before the hold");
    assert!(holds.of(&ag).is_some());
    assert!(holds.unloaded(&ag, at(100)));
    assert_eq!(holds.of(&ag), None);

    let mut replayed = held_record();
    replayed.replayed = true;
    holds.observe(&ag, read(&replayed, at(100)));
    assert!(holds.of(&ag).unwrap().replayed);
    assert!(holds.unloaded(&ag, at(99)), "a replayed hold");
    assert_eq!(holds.of(&ag), None);
}

/// **One asking again per hold**: the first marks it under a ticket, a
/// second of the same answer is told the answer asked, another turn's is
/// told the hold is gone, a refusal takes a release's place (the Planner's
/// review of #459, m1) and a release never takes a refusal's, the
/// superseded asking is told so, and only the standing asking's end keeps
/// the last answer's words on the hold. The hold read again from an
/// opening's replay keeps the asking that stands.
///
/// Perturbations (each measured 2026-12-16): let any press mark the hold,
/// and two releases ask again at once; let no answer take another's place,
/// and the refusal is told a release is asked.
#[test]
fn a_hold_is_asked_again_by_one_press_at_a_time() {
    let holds = Holds::default();
    let ag = agent();
    holds.observe(&ag, read(&held_record(), at(1)));
    assert_eq!(
        holds.start_asking(&ag, RUN, "t-8", HeldAnswer::Release),
        Start::Cleared
    );
    let Start::Started(release) = holds.start_asking(&ag, RUN, TURN, HeldAnswer::Release) else {
        panic!("the first asking");
    };
    assert_eq!(
        holds.start_asking(&ag, RUN, TURN, HeldAnswer::Release),
        Start::AlreadyAsking(HeldAnswer::Release)
    );
    assert_eq!(holds.still_asking(&ag, RUN, TURN, release), Still::Mine);
    // An opening reads the record again while the release is asked.
    holds.said(&ag, RUN, TURN, "busy".into());
    holds.observe(&ag, read(&held_record(), at(2)));
    assert_eq!(holds.still_asking(&ag, RUN, TURN, release), Still::Mine);
    assert_eq!(holds.of(&ag).unwrap().said.as_deref(), Some("busy"));
    let Start::Started(refuse) = holds.start_asking(&ag, RUN, TURN, HeldAnswer::Refuse) else {
        panic!("a refusal takes a release's place");
    };
    assert_eq!(
        holds.still_asking(&ag, RUN, TURN, release),
        Still::Superseded(HeldAnswer::Refuse)
    );
    assert_eq!(
        holds.start_asking(&ag, RUN, TURN, HeldAnswer::Release),
        Start::AlreadyAsking(HeldAnswer::Refuse)
    );
    assert_eq!(holds.asking(&ag, RUN, TURN), Some(HeldAnswer::Refuse));
    holds.stop_asking(&ag, RUN, TURN, release, Some("busy".into()));
    assert_eq!(holds.asking(&ag, RUN, TURN), Some(HeldAnswer::Refuse));
    holds.stop_asking(&ag, RUN, TURN, refuse, Some("turn_refused".into()));
    let hold = holds.of(&ag).unwrap();
    assert_eq!(hold.asking, None);
    assert_eq!(hold.said.as_deref(), Some("turn_refused"));
    holds.observe(
        &ag,
        read(&record("load", "fedcba9876543210", None, json!({})), at(2)),
    );
    assert_eq!(holds.still_asking(&ag, RUN, TURN, refuse), Still::Cleared);
}

/// **A refusal that was sent stands before every release pressed before
/// it** (Spec 7.10): the answers are judged by the order of their presses,
/// under one lock with their sending; a release pressed after the refusal is
/// sent, though an earlier refusal is sent again after it; and the same hold
/// read again from a replay keeps the order.
///
/// Perturbation (measured 2026-12-30): let the hold read again begin its
/// numbers anew, and the release goes out behind the refusal.
#[test]
fn a_release_is_judged_at_its_frame_against_the_refusals_sent() {
    let holds = Holds::default();
    let ag = agent();
    assert_eq!(holds.press(&ag, RUN, TURN), 0, "no hold in view");
    holds.observe(&ag, read(&held_record(), at(1)));
    let sent = |answer, press| {
        let mut left = false;
        let said = holds.sending(&ag, (RUN, TURN), answer, press, || left = true);
        assert_eq!(said, left, "it says whether the frame left");
        said
    };
    let [early, refusal, late] = [(); 3].map(|()| holds.press(&ag, RUN, TURN));
    assert_eq!((early, refusal, late), (1, 2, 3));
    assert!(sent(HeldAnswer::Release, early));
    assert!(!holds.overtaken(&ag, RUN, TURN, early));
    let Start::Started(asking) = holds.start_asking(&ag, RUN, TURN, HeldAnswer::Release) else {
        panic!("the release is asked again");
    };
    assert!(sent(HeldAnswer::Refuse, refusal));
    assert_eq!(
        holds.still_asking(&ag, RUN, TURN, asking),
        Still::Superseded(HeldAnswer::Refuse)
    );
    assert!(holds.overtaken(&ag, RUN, TURN, early));
    assert!(!sent(HeldAnswer::Release, early));
    assert!(sent(HeldAnswer::Release, late), "a new word");
    assert!(sent(HeldAnswer::Refuse, refusal), "asked again");
    assert!(sent(HeldAnswer::Release, late), "and still a new word");
    holds.observe(&ag, read(&held_record(), at(2)));
    assert!(!sent(HeldAnswer::Release, early), "the hold read again");
    assert_eq!(holds.press(&ag, RUN, TURN), 4);
}

/// **The deadline as the panel says it, and how long the server asks
/// again**: the wall time to the second in UTC, lapsed past it, and asked
/// again until 30 s past it by the agent's clock and, where the record
/// names `hold_ms`, until the read and `hold_ms` and 30 s by the server's
/// (the Planner's review of #459, m3), so an agent's clock set ahead holds
/// nothing open.
///
/// Perturbations (each measured 2026-12-16): ask again to the deadline
/// alone, and the margin is lost; drop the server's cap, and the hold of
/// an agent whose clock runs a day ahead is asked again past it.
#[test]
fn the_deadline_is_said_and_asked_again_past_by_thirty_seconds() {
    let read_at = 1_800_000_000_000 - 300_000;
    let hold = hold_of(read(&held_record(), at(read_at)));
    assert_eq!(hold.until_said(), "held until 08:00:00 UTC");
    assert!(!hold.lapsed(at(1_800_000_000_000)));
    assert!(hold.lapsed(at(1_800_000_000_001)));
    assert_eq!(RETRY_PAST_MS, 30_000);
    assert_eq!(hold.asks_until_ms(), 1_800_000_030_000);
    assert_eq!(hold.hold_ms, Some(300_000));
    assert!(hold.asks_at(at(1_800_000_029_999)));
    assert!(!hold.asks_at(at(1_800_000_030_000)));

    let mut ahead = held_payload();
    ahead["deadline_wall_ms"] = json!(1_800_000_000_000_u64 + 86_400_000);
    let hold = hold_of(read(
        &record("turn.path", RUN, Some(TURN), ahead),
        at(read_at),
    ));
    assert!(hold.asks_at(at(1_800_000_029_999)));
    assert!(
        !hold.asks_at(at(1_800_000_030_000)),
        "the server's cap, the agent's clock a day ahead"
    );

    let mut unnamed = held_payload();
    unnamed.as_object_mut().unwrap().remove("hold_ms");
    let hold = hold_of(read(
        &record("turn.path", RUN, Some(TURN), unnamed),
        at(read_at),
    ));
    assert!(hold.asks_at(at(1_800_000_029_999)));
    assert!(!hold.asks_at(at(1_800_000_030_000)));
}

/// **Each risky word is marked in the English**: whole words alone,
/// letters' case folded, a phrase as one stretch, and the stretches joined
/// are the English as it was.
///
/// Perturbation (measured 2026-12-16): drop the whole-word check, and the marks
/// differ.
#[test]
fn each_risky_word_is_marked_in_the_english_as_a_whole_word() {
    let risky = [
        Risky {
            word: "wipe".into(),
            verb: "remove".into(),
        },
        Risky {
            word: "get rid of".into(),
            verb: "discard".into(),
        },
    ];
    let english = "Wipe the wiper, then get rid of \u{e9}t\u{e9} and WIPE.";
    let stretches = marked(english, &risky);
    assert_eq!(
        stretches
            .iter()
            .map(|s| s.text.as_str())
            .collect::<String>(),
        english
    );
    let marks: Vec<&str> = stretches
        .iter()
        .filter(|s| s.marked)
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(marks, ["Wipe", "get rid of", "WIPE"]);
    assert_eq!(
        marked("nothing risky", &risky),
        [Stretch {
            text: "nothing risky".into(),
            marked: false
        }]
    );
    assert!(marked("", &risky).is_empty());
}
