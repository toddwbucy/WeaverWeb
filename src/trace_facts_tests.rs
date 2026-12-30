//! **What a line says** (Spec 7.13), each member by itself.

use serde_json::{Value, json};

use crate::trace_facts::{Replay, ReplayKind, RunFacts};

fn digest() -> String {
    "a".repeat(64)
}

/// A `load` that says everything it may.
fn load() -> Value {
    json!({"kind": "load", "payload": {
        "lineage": {"save_point": digest(), "run": "r0", "sequence": "40", "turn": 3},
        "reset": {"prior_run": "r0", "reason": "forced-unload"},
        "changes": {"run": "r0", "count": 12, "sequence": "345"},
    }})
}

fn read(event: &Value) -> (RunFacts, Option<crate::trace_facts::Point>) {
    let mut facts = RunFacts::default();
    let point = facts.line(3, event);
    (facts, point)
}

/// **A member not of its shape is left out by itself**: the others stand.
///
/// Perturbation: in `number`, leave out the bound, and a count past `BIGINT`
/// is kept. Perturbation: in `digest`, take upper case.
#[test]
fn each_malformed_member_of_a_load_is_left_out_by_itself() {
    let (whole, point) = read(&load());
    assert!(whole.from_save_point.is_some() && point.is_some());
    assert!(whole.reset.is_some() && whole.changes.is_some());
    for (at, bad) in [
        ("/payload/lineage/save_point", json!("A".repeat(64))),
        ("/payload/lineage/save_point", json!("a".repeat(63))),
        ("/payload/reset/prior_run", json!("r\u{0}")),
        ("/payload/reset/reason", json!("it broke")),
        ("/payload/changes/run", json!("r".repeat(129))),
        ("/payload/changes/count", json!(u64::MAX)),
        ("/payload/changes/count", json!(-1)),
        ("/payload/changes/sequence", json!("+4")),
    ] {
        let mut event = load();
        *event.pointer_mut(at).unwrap() = bad.clone();
        let (facts, point) = read(&event);
        let lineage = at.contains("lineage");
        assert_eq!(facts.load_line, Some(3), "{at} {bad}");
        assert_eq!(facts.from_save_point.is_none(), lineage, "{at} {bad}");
        assert_eq!(point.is_none(), lineage, "{at} {bad}");
        assert_eq!(facts.reset.is_none(), at.contains("reset"), "{at} {bad}");
        assert_eq!(
            facts.changes.is_none(),
            at.contains("changes"),
            "{at} {bad}"
        );
    }
    for at in ["run", "sequence", "turn"] {
        let mut event = load();
        event["payload"]["lineage"][at] = json!({});
        let point = read(&event).1.expect("the digest still names it");
        let held = [
            point.run.is_some(),
            point.sequence.is_some(),
            point.turn.is_some(),
        ];
        assert_eq!(held, ["run", "sequence", "turn"].map(|m| m != at), "{at}");
    }
}

/// **Only the first `load` and the first `unload` count**, and a
/// `save_point` without its name or time is none: neither the list nor the
/// run's row takes it.
///
/// Perturbation: in `RunFacts::line`, leave out `if self.load_line.is_none()`,
/// and the second `load` is taken. Perturbation: set `last_save_point` before
/// the name is read, and the row names line 6.
#[test]
fn the_first_load_counts_and_a_making_is_listed_whole() {
    let mut facts = read(&load()).0;
    let mut second = load();
    second["payload"]["reset"]["prior_run"] = json!("r9");
    assert_eq!(facts.line(4, &second), None);
    assert_eq!(facts.load_line, Some(3));
    assert_eq!(facts.reset.as_ref().unwrap().run, "r0");
    let save = json!({"kind": "save_point", "wall_ms": 5,
        "payload": {"save_point": digest(), "name": "1.save-point"}});
    assert!(facts.line(5, &save).is_some());
    let mut unnamed = save.clone();
    unnamed["payload"]["name"] = json!("../x y");
    assert_eq!(facts.line(6, &unnamed), None);
    assert_eq!(facts.last_save_point, Some((digest(), 5)));
    let mut untimed = save;
    untimed["wall_ms"] = json!("5");
    assert_eq!(facts.line(7, &untimed), None);
    assert_eq!(facts.last_save_point, Some((digest(), 5)));
    assert_eq!(facts.line(8, &json!({"kind": "unload"})), None);
    assert_eq!(facts.unload, None);
    facts.line(9, &json!({"kind": "unload", "wall_ms": 9}));
    facts.line(10, &json!({"kind": "unload", "wall_ms": 10}));
    assert_eq!(facts.unload.map(|u| u.0), Some(9));
}

/// **A replay is known by its run's name on any line, and by its own lines
/// where the name does not say so.** A source not named whole is none.
///
/// Perturbation: in `RunFacts::line`, leave out the look at the name, and a
/// replay cut before its `replay.identity` is a conversation. Perturbation:
/// take no `replay.opened`, and one with an older name is; take no
/// `built_from`, and what a run was played on from is not said.
#[test]
fn a_replay_is_told_from_a_conversation() {
    let after = |events: &[Value]| {
        let mut facts = RunFacts::default();
        for (n, event) in (3..).zip(events) {
            assert_eq!(facts.line(n, event), None);
        }
        facts.replay
    };
    let load = |run: &str| json!({"kind": "load", "run": run, "payload": {}});
    let identity = |of: Value| json!({"kind": "replay.identity", "run": "r9", "payload": of});
    let is = |kind, source: Option<(&str, u64)>| {
        let source = source.map(|(run, turn)| (run.to_owned(), turn));
        Some(Replay { kind, source })
    };
    for run in ["r1", "r1-replay-2", "-replayed", "play-on"] {
        assert_eq!(after(&[load(run)]), None, "{run}");
    }
    assert_eq!(after(&[load("r1-replay")]), is(ReplayKind::Replay, None));
    assert_eq!(after(&[load("r1-play-on")]), is(ReplayKind::PlayOn, None));
    let whole = identity(json!({"replayed_run": "r1", "through": 12, "fed_sha256": digest()}));
    assert_eq!(
        after(&[load("r2-play-on"), whole.clone()]),
        is(ReplayKind::PlayOn, Some(("r1", 12)))
    );
    assert_eq!(after(&[whole]), is(ReplayKind::Replay, Some(("r1", 12))));
    let half = identity(json!({"replayed_run": "r1"}));
    assert_eq!(after(&[load("r2"), half]), is(ReplayKind::Replay, None));
    let cut = |run: &str, of: Value| json!({"kind": "load", "run": run, "payload": {"lineage": {"built_from": of}}});
    let of = json!({"parent": "s", "run": "r1", "through": 4});
    for run in ["r2-play-on", "r2"] {
        let played = after(&[cut(run, of.clone())]);
        assert_eq!(played, is(ReplayKind::PlayOn, Some(("r1", 4))), "{run}");
    }
    assert_eq!(after(&[cut("r2", Value::Null)]), None);
    let opened = json!({"kind": "replay.opened", "run": "r2", "payload": {}});
    assert_eq!(after(&[load("r2"), opened]), is(ReplayKind::Replay, None));
}
