//! The data cycle's reading of the trace (Spec 6.5, act b): the reader's
//! turn, and each kind's card and mark. No store and no listener: the
//! window is a `TraceViews` fed here.

use serde_json::json;

use super::*;

/// An event of `kind` in `turn`, its payload `payload`, at `wall_ms`.
fn ev(seq: u64, turn: Option<&str>, kind: &str, wall_ms: i64, payload: Value) -> TraceEvent {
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

fn gap(seq: u64, reason: &str) -> TraceEvent {
    TraceEvent {
        seq,
        mark: Some(reason.into()),
        run: None,
        turn: None,
        kind: None,
        raw: Value::Null,
        replayed: false,
    }
}

fn reads() -> Reads {
    let mut r = Reads::new();
    r.insert("recent".into(), vec!["notes".into(), "people".into()]);
    r
}

/// **A query's `loop.ask` is marked read**, naming the query, the tables
/// its proof reads, the rows counted and `more` said where true.
///
/// Perturbation (measured 2026-12-17): mark an ask read where it is
/// `decode` rather than `query`, and the query's card is marked by what state keeps.
#[test]
fn a_query_ask_is_marked_read_naming_its_tables_and_rows() {
    let e = ev(
        3,
        Some("t1"),
        "loop.ask",
        1_000,
        json!({ "ask": "query", "tag": 1, "arguments": { "name": "recent", "params": {} },
                "value": { "columns": ["a"], "rows": [[1], [2], [3]], "more": true } }),
    );
    let c = card(&e, Some(400), &reads(), None);
    assert_eq!(c.at_ms, Some(600));
    assert_eq!(
        c.mark,
        Mark::Read {
            query: Some("recent".into()),
            tables: Some(vec!["notes".into(), "people".into()]),
            rows: Some(3),
            more: true,
            digest: false,
        }
    );
    assert_eq!(
        c.mark.said(),
        "the loop read notes, people through recent, 3 rows back, and more stand"
    );
    // A query the laid schema does not name is still read, its tables said
    // unknown; a value held as a digest is said so.
    let e = ev(
        4,
        Some("t1"),
        "loop.ask",
        1_000,
        json!({ "ask": "query", "tag": 2, "arguments": { "name": "other" }, "value_sha256": "ab" }),
    );
    let c = card(&e, None, &reads(), None);
    assert_eq!(c.mark.word(), "read");
    assert!(
        c.mark
            .said()
            .contains("tables the laid schema does not name")
    );
    assert!(c.mark.said().contains("as a digest"));
    assert!(c.line.contains("value as a digest"), "{}", c.line);
}

/// **A loop's write is drawn landing as an entry** (the operator's pick of
/// 2026-12-17): a `state.write` is marked written by the loop, naming its
/// key, and its entry is drawn with its value; a later write of a key stands
/// over the earlier and says so; a discontinuity and any other kind enter
/// nothing.
///
/// Perturbation (measured 2026-12-17): keep the earlier write of a key
/// standing, and the entry holds the first value.
#[test]
fn a_loop_write_is_drawn_landing_as_an_entry() {
    let events = vec![
        ev(1, Some("t"), "turn.started", 0, json!({ "request": "q" })),
        ev(
            2,
            Some("t"),
            "state.write",
            5,
            json!({ "key": "plan", "value": { "step": 1 } }),
        ),
        ev(
            3,
            Some("t"),
            "state.write",
            6,
            json!({ "key": "note", "value": "seen" }),
        ),
        gap(4, "the relay restarted"),
        ev(
            5,
            Some("t"),
            "state.write",
            9,
            json!({ "key": "plan", "value": { "step": 2 } }),
        ),
        ev(
            6,
            Some("t"),
            "loop.ask",
            9,
            json!({ "ask": "write", "tag": 3 }),
        ),
    ];
    let c = card(&events[1], Some(0), &reads(), None);
    assert_eq!(
        c.mark,
        Mark::Written {
            key: Some("plan".into())
        }
    );
    assert_eq!(c.mark.word(), "written");
    assert_eq!(
        c.mark.said(),
        "the loop wrote the entry plan through the tee"
    );
    assert_eq!(c.line, "the loop wrote the entry plan");
    assert!(
        c.members.contains(&("value", Some(r#"{"step":1}"#.into()))),
        "{:?}",
        c.members
    );
    assert_eq!(
        entries(&events),
        vec![
            Entry {
                key: "plan".into(),
                value: Some(r#"{"step":2}"#.into()),
                seq: 5,
                over: vec![2],
            },
            Entry {
                key: "note".into(),
                value: Some("seen".into()),
                seq: 3,
                over: Vec::new(),
            },
        ]
    );
    let mut held = Vec::new();
    assert!(!enter(&mut held, &events[3]));
    assert!(!enter(&mut held, &events[5]));
    assert!(enter(&mut held, &events[2]));
    assert_eq!(held.len(), 1);
}

/// **An event no mark is for says what the state keeps of it**, by the
/// election its run was loaded with, as WeaverAgent's tee selects.
///
/// Perturbations (each measured 2026-12-30): answer `Kept::Nothing` for a
/// kind that is not elected by name, and the Chat election's `model.output`
/// is said to stay in the trace only; leave out the member's presence, and a
/// message with no `content` is said to be kept; read no `ruled`, and the
/// kind a rule reads is said to have no rule.
#[test]
fn an_unmarked_event_says_what_the_state_keeps() {
    let said = |election: Option<&Election>, e: &TraceEvent| {
        let c = card(e, None, &reads(), election);
        let Mark::Other { kept, .. } = &c.mark else {
            panic!("{:?} is marked {:?}", e.kind, c.mark);
        };
        (kept.label(), c.mark.said())
    };
    let load = |payload: Value| Election::of(&ev(0, None, "load", 0, payload));
    let words = ev(
        1,
        Some("t"),
        "message.user",
        0,
        json!({ "role": "user", "content": [] }),
    );
    let empty = ev(2, Some("t"), "message.user", 0, json!({ "role": "user" }));
    let output = ev(3, Some("t"), "model.output", 0, json!({ "emission": "x" }));
    let started = ev(
        4,
        Some("t"),
        "turn.started",
        0,
        json!({ "request": "x", "source": {}, "loop": "chat" }),
    );
    let matched = ev(5, Some("t"), "match", 0, json!({ "state": "acted" }));
    let system = ev(6, None, "message.system", 0, json!({ "content": [] }));
    let act = ev(7, None, "admin.act", 0, json!({ "act": "x" }));

    // What the Chat template elects.
    let keys = json!([{ "kind": "message.user", "paths": ["content"] },
                      { "kind": "match", "paths": ["state"] }]);
    let chat = load(
        json!({ "state_member": true, "tee": { "all_kinds": true, "keys": keys, "carried": [] } }),
    );
    let chat = Some(chat.expect("the election reads"));
    let no_rule = "no rule makes a row of it; ";
    let noted = format!("{no_rule}state keeps that it happened, and none of its words");
    let trace = format!("{no_rule}it stays in the trace only");
    for (e, label, sentence) in [
        (
            &words,
            "kept in state",
            format!("{no_rule}state keeps its content"),
        ),
        (&empty, "noted in state", noted.clone()),
        (&output, "noted in state", noted.clone()),
        (
            &started,
            "kept in state",
            format!("{no_rule}state keeps its source and loop"),
        ),
        (&matched, "noted in state", noted.clone()),
        (
            &system,
            "kept in state",
            format!("{no_rule}state keeps all of it"),
        ),
        (&act, "trace only", trace.clone()),
    ] {
        assert_eq!(said(chat.as_ref(), e), (label, sentence), "{:?}", e.kind);
    }

    // Named kinds alone, one of them read by a rule.
    let few = load(json!({ "tee": { "all_kinds": false, "keys": [],
        "carried": [{ "kind": "model.output", "paths": ["emission"] }] } }));
    let few = Some(few.expect("the election reads"));
    assert_eq!(said(few.as_ref(), &words), ("trace only", trace.clone()));
    assert_eq!(said(few.as_ref(), &matched), ("trace only", trace.clone()));
    assert_eq!(said(few.as_ref(), &started).0, "kept in state");
    let (label, sentence) = said(few.as_ref(), &output);
    assert_eq!(label, "noted in state");
    assert!(
        sentence.starts_with("a rule reads events of this kind"),
        "{sentence}"
    );

    // An agent with no state, and a load that names no election.
    let none = load(json!({ "state_member": false, "tee": { "all_kinds": true, "keys": [] } }));
    assert_eq!(said(none.as_ref(), &words), ("trace only", trace));
    for payload in [
        json!({}),
        json!({ "tee": null }),
        json!({ "tee": { "keys": [] } }),
        json!({ "tee": { "all_kinds": true, "keys": [{ "kind": "load" }] } }),
    ] {
        assert_eq!(load(payload.clone()), None, "{payload}");
    }
    let (label, sentence) = said(None, &words);
    assert_eq!(label, "not known");
    assert!(
        !sentence.contains("trace only") && !sentence.contains("no rule"),
        "{sentence}"
    );

    // A kind the page does not know, and an ask that is no query.
    let unknown = ev(8, Some("t"), "something.new", 0, json!({}));
    assert_eq!(card(&unknown, None, &reads(), None).line, "something.new");
    said(
        None,
        &ev(
            9,
            Some("t"),
            "loop.ask",
            0,
            json!({ "ask": "decode", "tag": 1 }),
        ),
    );
}

/// The list of the files a call changed never reaches state: the agent's tee
/// sends none of it, so a load that elects every kind does not have it noted.
///
/// Perturbation: take `tool.files` out of `NEVER`, and the card says "noted in
/// state".
#[test]
fn the_list_of_changed_files_stays_in_the_trace() {
    let load = ev(
        0,
        None,
        "load",
        0,
        json!({ "state_member": true, "tee": { "all_kinds": true, "keys": [], "carried": [] } }),
    );
    let chat = Election::of(&load).expect("the election reads");
    let files = ev(1, Some("t"), "tool.files", 0, json!({}));
    let c = card(&files, None, &reads(), Some(&chat));
    let Mark::Other { kept, .. } = &c.mark else {
        panic!("tool.files is marked {:?}", c.mark);
    };
    assert_eq!(kept.label(), "trace only");
    assert_eq!(
        c.mark.said(),
        "no rule makes a row of it; it stays in the trace only"
    );
}

/// **A member the record lacks is none**, drawn `absent`, never a blank.
#[test]
fn a_member_the_record_lacks_is_absent() {
    let e = ev(
        1,
        Some("t"),
        "turn.started",
        5,
        json!({ "request": "hello" }),
    );
    let c = card(&e, Some(5), &reads(), None);
    assert_eq!(c.at_ms, Some(0));
    assert_eq!(c.members[0], ("request", Some("hello".into())));
    assert_eq!(c.members[1], ("dialer", None));
    assert_eq!(c.line, "hello, from dialer absent by route absent");
    let closed = ev(
        9,
        Some("t"),
        "turn.closed",
        9,
        json!({ "close": "stopped", "reason": "budget" }),
    );
    assert_eq!(
        card(&closed, None, &reads(), None).line,
        "the turn stopped: budget"
    );
    let clean = ev(9, Some("t"), "turn.closed", 9, json!({ "close": "clean" }));
    assert_eq!(
        card(&clean, None, &reads(), None).line,
        "the turn closed clean"
    );
}

/// **A long line is cut and says so.**
#[test]
fn a_long_line_is_cut_and_says_so() {
    let long = "x".repeat(LINE_MOST + 10);
    let cut = one_line(&format!("{long}\nmore"));
    assert!(cut.ends_with(" [cut]"));
    assert_eq!(cut.chars().count(), LINE_MOST + " [cut]".len());
}

/// **The reader gives a turn through one seam**: the latest turn by its
/// `turn.started`, every mark the window holds from the turn's first event
/// to its cursor kept in place, an earlier turn by name, and a turn whose
/// start has left the window said so.
///
/// Perturbation (measured 2026-12-18): keep only the marks up to the turn's
/// last event, and the newest break is not drawn.
#[test]
fn a_turn_is_read_through_the_one_reader() {
    let windows = TraceViews::new();
    let reader = Reader::new(windows.clone());
    let a = "ag-0123456789abcdef";
    assert!(reader.turn(a, None).id.is_none());
    windows.ingest(a, ev(1, None, "load", 0, json!({})));
    windows.ingest(
        a,
        ev(
            2,
            Some("t1"),
            "turn.started",
            10,
            json!({ "request": "one" }),
        ),
    );
    windows.ingest(
        a,
        ev(
            3,
            Some("t1"),
            "turn.closed",
            20,
            json!({ "close": "clean" }),
        ),
    );
    windows.ingest(
        a,
        ev(
            4,
            Some("t2"),
            "turn.started",
            30,
            json!({ "request": "two" }),
        ),
    );
    windows.ingest(a, gap(5, "the link to admin-con was lost"));
    windows.ingest(
        a,
        ev(
            6,
            Some("t2"),
            "model.output",
            40,
            json!({ "emission": "hi", "finish": "stop" }),
        ),
    );

    let latest = reader.turn(a, None);
    assert_eq!(latest.id.as_deref(), Some("t2"));
    assert!(latest.started);
    assert_eq!(latest.cursor, 6);
    let seqs: Vec<u64> = latest.events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![4, 5, 6]);
    assert_eq!(start_ms(&latest), Some(30));

    // **Every mark to the cursor is kept**, one after the turn's latest
    // event among them, so the newest break is drawn.
    let first = reader.turn(a, Some("t1"));
    assert_eq!(first.events.iter().filter(|e| e.mark.is_none()).count(), 2);
    assert_eq!(first.events.last().map(|e| e.seq), Some(5));
    windows.ingest(a, gap(7, "the relay restarted"));
    let newest = reader.turn(a, None);
    assert_eq!(newest.events.last().map(|e| e.seq), Some(7));
    assert_eq!(newest.cursor, 7);

    // A turn whose start is not held is drawn from what remains.
    windows.ingest(a, ev(8, Some("t3"), "model.output", 50, json!({})));
    let left = reader.turn(a, Some("t3"));
    assert!(!left.started);
    assert_eq!(left.events.len(), 1);
    assert_eq!(reader.load_of(a, "r1").map(|e| e.seq), Some(1));
}

/// **A row the loop asked for is marked written, and its ask says what came
/// of it** (Spec 6.5): never an unmarked event, and never as done before its ask.
///
/// Perturbations (each measured 2026-12-29): mark the three as any other event; say
/// every `change_state` as landed; each fails here.
#[test]
fn a_row_the_loop_asked_for_is_marked_and_its_ask_says_what_came_of_it() {
    let row = json!({ "table": "notes", "append": "keep", "write": "edit",
        "values": { "id": 7 }, "before": { "id": 7, "note": "a" }, "origin": "loop" });
    for (kind, line, before) in [
        ("state.append", "keep is to add a row to notes", false),
        ("state.change", "edit is to change a row of notes", true),
        ("state.remove", "edit is to remove a row from notes", true),
    ] {
        let c = card(
            &ev(1, Some("t"), kind, 0, row.clone()),
            None,
            &reads(),
            None,
        );
        assert_eq!((c.line.as_str(), c.mark.word()), (line, "written"));
        assert!(c.mark.said().ends_with("says what came of it"), "{kind}");
        let old = c.members.iter().find(|(name, _)| *name == "before");
        assert_eq!(old.is_some(), before, "{kind}");
    }
    for (value, said) in [
        (json!({ "landed": true }), "it was done"),
        (
            json!({ "refused": "no-row" }),
            "refused, and nothing changed",
        ),
        (Value::Null, "the trace does not say whether it was done"),
    ] {
        let ask = json!({ "ask": "change_state", "value": value });
        let c = card(&ev(2, Some("t"), "loop.ask", 0, ask), None, &reads(), None);
        assert_eq!(c.line, format!("the loop asked change_state: {said}"));
    }
}

/// An event of the turn `t1` of `run`, or of no run.
fn of_run(seq: u64, run: Option<&str>) -> TraceEvent {
    let mut e = ev(seq, Some("t1"), "model.output", 0, json!({}));
    e.run = run.map(str::to_owned);
    e
}

/// **An event naming no run is a turn's only where one run is in
/// question**, and a run asked for and not held takes none.
///
/// Perturbations (2026-12-29): give a runless event to every turn of its
/// name, and two runs each draw it; take it for a run the window does not
/// hold, and that run's turn is not empty; keep a run asked for with no
/// turn, and the latest turn reads as that run's.
#[test]
fn a_runless_event_is_drawn_only_where_one_run_is_in_question() {
    let windows = TraceViews::new();
    let reader = Reader::new(windows.clone());
    let seqs = |run: Option<&str>| -> Vec<u64> {
        reader
            .turn_of("a", run, Some("t1"))
            .events
            .iter()
            .map(|e| e.seq)
            .collect()
    };
    windows.ingest("a", of_run(1, None));
    assert_eq!(seqs(None), [1], "no run stated at all, as before");
    assert!(
        seqs(Some("gone")).is_empty(),
        "a run asked for that no event states"
    );
    windows.ingest("a", of_run(2, Some("r1")));
    assert_eq!(seqs(None), [1, 2]);
    assert_eq!(seqs(Some("r1")), [1, 2]);
    assert!(seqs(Some("gone")).is_empty());
    windows.ingest("a", of_run(3, Some("r2")));
    assert_eq!(seqs(None), [3], "the latest run's alone");
    assert_eq!(seqs(Some("r1")), [2]);
    assert_eq!(
        reader.turn_of("a", None, Some("t1")).run.as_deref(),
        Some("r2")
    );
    // A run with no turn named is not asked for.
    assert_eq!(
        reader.turn_of("a", Some("r1"), None).run.as_deref(),
        Some("r2")
    );
}
