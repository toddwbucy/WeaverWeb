//! The connectors' entries (Spec 2.14; act 12, PR 2; `src/link/entries.rs`,
//! `src/link/admin_log.rs`, the listener's entry door): what the server
//! takes from a connector's entries and what it raises, against the real
//! listener and fake connectors dialing it with minted configs; and the
//! connector's own half, its backlog and its reading of `admin.log`, on
//! files the tests make. No name, path or uid is a real one.

use std::time::Duration;

use serde_json::json;

use crate::agents_tests::{Connector, Rig};
use crate::alerts_tests::{STOOD, alerts, wait_alerts, wait_log};
use crate::link::admin_log;
use crate::link::admin_service::LogEvent;
use crate::link::entries::{BACKLOG_ENTRIES, Entries};
use crate::link::frames::{ENTRY_BOUND, FromClient, Position, Refusal, ToClient};
use crate::store::AgentId;
use crate::store::alerts::Alert;
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, dial_gate, operated, readmitted_admin, says_loaded};

/// A run as a connector draws one.
const RUN: &str = "0123456789abcdef";
/// The fake box's caller uid for admin-con, and another party's.
const MINE: u64 = 4242;
const THEIRS: u64 = 4343;

/// An `admin.log` line of an invocation, as admin writes it.
fn line(verb: &str, uid: u64, outcome: serde_json::Value) -> serde_json::Value {
    json!({
        "wall_ms": 1,
        "command": format!("weaver-admin {verb} karl"),
        "uid": uid,
        "verb": verb,
        "agent": "karl",
        "outcome": outcome.to_string(),
    })
}

/// An entry of `admin.log` as admin-con sends it.
fn box_entry(line: serde_json::Value, own: bool) -> serde_json::Value {
    json!({ "line": line, "own": own, "read_at": 1 })
}

async fn send_entry(c: &mut Connector, seq: u64, source: &str, entry: serde_json::Value) {
    c.send(FromClient::Entry {
        run: RUN.into(),
        seq,
        source: source.into(),
        entry,
    })
    .await;
}

/// The server's acknowledgement of an entry, other frames passed over.
async fn entry_ack(c: &mut Connector) -> (String, u64) {
    loop {
        match c.recv().await {
            Some(ToClient::EntryAck { run, seq }) => return (run, seq),
            Some(_) => {}
            None => panic!("the connection ended before an entry's acknowledgement"),
        }
    }
}

/// Wait for a refusal, other frames passed over.
async fn refused(c: &mut Connector) -> Option<Refusal> {
    loop {
        match c.recv().await {
            Some(ToClient::Refusal { reason }) => return Some(reason),
            Some(_) => {}
            None => return None,
        }
    }
}

/// The operations log's entry lines.
fn entry_lines(rig: &Rig) -> Vec<serde_json::Value> {
    rig.operations_log()
        .into_iter()
        .filter(|l| l.get("entry").is_some())
        .collect()
}

/// Wait for the operations log to hold `n` entry lines.
async fn wait_entries(rig: &Rig, n: usize) -> Vec<serde_json::Value> {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let lines = entry_lines(rig);
        if lines.len() >= n {
            return lines;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the log never held {n} entries: {lines:#?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **The alerts of what is logged can be read**: an entry's line is written
/// before the claim's transaction commits, and that commit takes its row out
/// of the inbox.
async fn drained(rig: &Rig, run: &str) {
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM entry_inbox WHERE run_id = $1")
            .bind(run)
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
        if rows == 0 {
            return;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "a row never left the inbox"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn open_of(found: &[Alert], kind: &str) -> Option<Alert> {
    found
        .iter()
        .find(|a| a.kind == kind && a.acknowledged_at.is_none())
        .cloned()
}

/// **An own line is the log's alone; a line of another party is an alert**:
/// a refused `load` admin-con asked itself lands in the operations log and
/// raises nothing, its alert having been raised at the door; the same
/// refusal by another party on the box raises a `failed` alert from the
/// box, saying admin's refusal and never the line's uid or command line,
/// which the operations log keeps.
///
/// Perturbation: drop the own check at the server, and the act asked
/// through WeaverWeb raises its alert again from its line; put the whole
/// line back in the alert's detail, and the uid and command are shown.
#[tokio::test]
async fn an_own_line_is_logged_and_another_partys_raises_an_alert() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let refusal = json!({"kind": "config_invalid", "field": null});
    send_entry(
        &mut o.admin_con,
        1,
        admin_log::SOURCE,
        box_entry(line("load", MINE, refusal.clone()), true),
    )
    .await;
    assert_eq!(entry_ack(&mut o.admin_con).await, (RUN.to_owned(), 1));
    let logged = wait_entries(&o.rig, 1).await;
    assert_eq!(logged[0]["source"], "admin_log");
    assert_eq!(logged[0]["own"], true);
    assert_eq!(logged[0]["entry"]["line"]["verb"], "load");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        alerts(&o.rig, &o.karl).await.is_empty(),
        "an own line raises nothing"
    );

    send_entry(
        &mut o.admin_con,
        2,
        admin_log::SOURCE,
        box_entry(line("load", THEIRS, refusal), false),
    )
    .await;
    entry_ack(&mut o.admin_con).await;
    let found = wait_alerts(&o.rig, &o.karl, "the box's refusal", |a| !a.is_empty()).await;
    let alert = open_of(&found, "failed").expect("a failed alert");
    assert_eq!(
        (alert.subject.as_str(), alert.source.as_str()),
        ("load", "admin")
    );
    assert!(
        alert.summary.contains("not through WeaverWeb"),
        "{}",
        alert.summary
    );
    let logged = wait_entries(&o.rig, 2).await;
    assert_eq!(logged[1]["own"], false);
    assert_eq!(logged[1]["alert"], alert.alert_id.as_str());
    // **The alert says what happened, and the box's facts stay in the
    // log**: admin's refusal and the verb, never the caller's uid or the
    // command line, which the operations log's line keeps whole.
    let shown = format!("{} {}", alert.summary, alert.detail);
    assert!(shown.contains("config_invalid"), "{shown}");
    assert!(
        !shown.contains(&THEIRS.to_string()),
        "the uid is shown: {shown}"
    );
    assert!(
        !shown.contains("weaver-admin load"),
        "the command is shown: {shown}"
    );
    let line = logged[1]["entry"]["line"].to_string();
    assert!(
        line.contains(&THEIRS.to_string()) && line.contains("weaver-admin load"),
        "{line}"
    );
}

/// **An S9 entered on the box raises the save-point prompt**, closing PR 1's
/// residue: another party's `unload` refusing `save_point_not_taken` on a
/// leg at rest raises the prompt with its two options; `published` and
/// `boundary_unverified` raise `data_at_risk`; a relay's refusal of another
/// party raises an alert; an answer raises nothing.
#[tokio::test]
async fn the_boxs_refusals_are_classified_by_the_doors_rules() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let lines = [
        line(
            "unload",
            THEIRS,
            json!({"kind": "save_point_not_taken", "missed": "finished"}),
        ),
        line(
            "save-point",
            THEIRS,
            json!({"kind": "save_point_not_taken", "missed": "published"}),
        ),
        line("load", THEIRS, json!({"kind": "boundary_unverified"})),
        json!({"wall_ms": 1, "actor": "relay", "agent": "karl", "event": "refused",
            "peer_uid": THEIRS, "detail": "not the reader"}),
        line("show", THEIRS, json!({"kind": "state", "state": "idle"})),
    ];
    for (n, l) in lines.into_iter().enumerate() {
        send_entry(
            &mut o.admin_con,
            n as u64 + 1,
            admin_log::SOURCE,
            box_entry(l, false),
        )
        .await;
    }
    wait_entries(&o.rig, 5).await;
    let found = wait_alerts(&o.rig, &o.karl, "four alerts", |a| a.len() == 4).await;
    let prompt = open_of(&found, "save_point_missed").expect("the prompt");
    assert_eq!(prompt.options, ["save_point_then_unload", "force_unload"]);
    assert_eq!(prompt.source, "admin");
    let at_risk: Vec<_> = found
        .iter()
        .filter(|a| a.kind == "data_at_risk")
        .map(|a| a.subject.as_str())
        .collect();
    assert_eq!(at_risk.len(), 2, "{found:#?}");
    assert!(at_risk.contains(&"save-point") && at_risk.contains(&"load"));
    let door = open_of(&found, "failed").expect("the relay's refusal");
    assert_eq!(door.subject, "trace door");
    assert!(
        door.summary.contains("a peer other than admin-con"),
        "{}",
        door.summary
    );
    let shown = format!("{} {}", door.summary, door.detail);
    assert!(
        !shown.contains(&THEIRS.to_string()),
        "the peer's uid is shown: {shown}"
    );
}

/// **A prompt of the box's own line names the run that stood as the line was
/// written** (Spec 2.14): the loaded one, where its name says that it began no
/// later. A line of before it is about another run, so its prompt names none.
///
/// Perturbation: name the loaded run whatever the line's time is.
#[tokio::test]
async fn a_prompt_of_the_boxs_line_names_the_run_that_stood_then() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    says_loaded(&mut o, Some(STOOD)).await;
    let began = chrono::DateTime::parse_from_rfc3339(&STOOD[..24]).unwrap();
    let began = began.timestamp_millis();
    for (n, (at, run)) in [(began - 1, None), (began, Some(STOOD))]
        .into_iter()
        .enumerate()
    {
        let refusal = json!({"kind": "save_point_not_taken", "missed": "finished"});
        let mut line = line("unload", THEIRS, refusal);
        line["wall_ms"] = json!(at);
        let entry = box_entry(line, false);
        send_entry(&mut o.admin_con, n as u64 + 1, admin_log::SOURCE, entry).await;
        let count = n as i32 + 1;
        let found = wait_alerts(&o.rig, &o.karl, "the prompt", |a| {
            open_of(a, "save_point_missed").is_some_and(|a| a.occurrences == count)
        })
        .await;
        let prompt = open_of(&found, "save_point_missed").unwrap();
        assert_eq!(prompt.run.as_deref(), run, "{at}");
    }
}

/// **A connector's own failure is a `failed` alert from its source**, its
/// subject the failure's kind.
#[tokio::test]
async fn a_connectors_failure_raises_a_failed_alert_from_its_source() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    send_entry(
        &mut o.admin_con,
        1,
        "admin-con",
        json!({"kind": "trace_relay_refused", "message": "the relay said no"}),
    )
    .await;
    let found = wait_alerts(&o.rig, &o.karl, "the failure", |a| !a.is_empty()).await;
    let alert = open_of(&found, "failed").unwrap();
    assert_eq!(
        (alert.subject.as_str(), alert.source.as_str()),
        ("trace_relay_refused", "admin-con")
    );
    assert!(alert.summary.contains("the relay said no"));
}

/// **A log that the service will not open raises no alert until the agent
/// has declared a grant** (Spec 2.14): its line says why. Any other failure
/// raises as ever, and so does this one from the first grant on, though the
/// ceiling is empty again later. The connector says it once for each change
/// of its word, so the later entries here stand for one that was restarted.
///
/// Perturbations (measured 2026-12-30): give the entry no reason to be
/// quiet, and the first raises an alert; read the ceiling that stands and
/// not the first grant, and the last raises none.
#[tokio::test]
async fn an_unread_log_raises_no_alert_before_the_first_grant() {
    let Some(o) = operated(&[]).await else {
        return;
    };
    let unread = json!({"kind": "service_log_unread", "message": "no root yet"});
    let refused = json!({"kind": "trace_relay_refused", "message": "the relay said no"});
    let mut con = o.admin_con;
    send_entry(&mut con, 1, "admin-con", unread.clone()).await;
    send_entry(&mut con, 2, "admin-con", refused).await;
    let lines = wait_entries(&o.rig, 2).await;
    let quiet = &lines[0]["quiet"];
    assert!(
        quiet
            .as_str()
            .is_some_and(|q| q.contains("never declared a grant")),
        "{quiet}"
    );
    assert_eq!(lines[0]["entry"]["message"], "no root yet");
    assert!(lines[1].get("quiet").is_none(), "{:#}", lines[1]);
    let subjects = async || {
        drained(&o.rig, RUN).await;
        let id: AgentId = o.karl.parse().unwrap();
        let found = o.rig.store().alerts_on(&id, 50).await.unwrap();
        let of = |a: &Alert| (a.subject.clone(), a.occurrences);
        let mut of: Vec<_> = found
            .iter()
            .filter(|a| a.source == "admin-con")
            .map(of)
            .collect();
        of.sort();
        of
    };
    assert_eq!(subjects().await, [("trace_relay_refused".to_owned(), 1)]);
    for (seq, ceiling) in [(3, &["show"][..]), (4, &[])] {
        drop(con);
        con = readmitted_admin(&o.admin_config, ceiling).await;
        send_entry(&mut con, seq, "admin-con", unread.clone()).await;
        let lines = wait_entries(&o.rig, seq as usize).await;
        assert!(lines.last().unwrap().get("quiet").is_none(), "{lines:#?}");
    }
    let unread = subjects().await.remove(0);
    assert_eq!(unread, ("service_log_unread".to_owned(), 2));
}

/// **The outage that the server's own close made raises no alert** (Spec
/// 2.14, 7.2), and any other raises one, though the agent has never
/// declared a grant: a link cut by the connector's end, and one that stays
/// down past the redial's bound after the server's close.
///
/// Perturbations (measured 2026-12-30): forget the server's close, and the
/// first raises an alert; take every outage of an agent with no grant as
/// quiet, or leave out the bound, and an outage raises none.
#[tokio::test]
async fn the_servers_own_close_is_no_outage() {
    let Some(o) = operated(&[]).await else {
        return;
    };
    let id: AgentId = o.karl.parse().unwrap();
    let outage = json!({"kind": "link_outage", "message": "down for 1 s"});
    let mut con = o.admin_con;
    for (seq, own, late) in [(1, true, false), (2, false, false), (3, true, true)] {
        if own {
            let row = o.rig.store().agent(&id).await.unwrap().unwrap();
            let incarnation = row.admin.incarnation.expect("admitted");
            assert_eq!(o.rig.listener.read_grants_again(&id, incarnation), Ok(()));
            while con.recv().await.is_some() {}
        }
        drop(con);
        if late {
            o.rig
                .listener
                .age_own_close(&id, Duration::from_secs(91))
                .await;
        }
        con = readmitted_admin(&o.admin_config, &[]).await;
        send_entry(&mut con, seq, "admin-con", outage.clone()).await;
        let lines = wait_entries(&o.rig, seq as usize).await;
        let line = lines.last().unwrap();
        let quiet = own && !late;
        assert_eq!(line.get("quiet").is_some(), quiet, "{line:#}");
        assert_eq!(line["alert"].is_null(), quiet, "{line:#}");
    }
}

/// **An entry is taken once, though it is sent again**: sent, the link cut
/// before its acknowledgement is read, and sent again on a new connection,
/// it is one line of the log; each sending is acknowledged.
///
/// Perturbation: drop the dedupe, and the resent entry is logged twice.
#[tokio::test]
async fn a_resent_entry_is_logged_once() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let entry = json!({"kind": "link_outage", "message": "down for 3 s"});
    send_entry(&mut o.admin_con, 1, "admin-con", entry.clone()).await;
    wait_entries(&o.rig, 1).await;
    let Operated {
        rig,
        admin_config,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    let mut again = readmitted_admin(&admin_config, &["show"]).await;
    send_entry(&mut again, 1, "admin-con", entry).await;
    assert_eq!(entry_ack(&mut again).await, (RUN.to_owned(), 1));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(entry_lines(&rig).len(), 1, "{:#?}", entry_lines(&rig));
}

/// **An entry the store did not take closes the connection, so nothing
/// after it moves the run's mark past it**: entry 1's take fails, the
/// connection is refused `store_unavailable` before entry 2 is taken, and
/// both, resent in order on a new connection, are each one line of the log.
///
/// Perturbation: log the failed take and read on, and entry 2 is taken past
/// entry 1, whose resend is then taken for a duplicate and never logged.
#[tokio::test]
async fn an_entry_not_taken_closes_so_its_resend_is_taken() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    o.rig.listener.fail_next_entry();
    let first = json!({"kind": "probe", "message": "one"});
    let second = json!({"kind": "probe", "message": "two"});
    send_entry(&mut o.admin_con, 1, "admin-con", first.clone()).await;
    send_entry(&mut o.admin_con, 2, "admin-con", second.clone()).await;
    assert_eq!(
        refused(&mut o.admin_con).await,
        Some(Refusal::StoreUnavailable)
    );
    let Operated {
        rig,
        admin_config,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    let mut again = readmitted_admin(&admin_config, &["show"]).await;
    send_entry(&mut again, 1, "admin-con", first).await;
    send_entry(&mut again, 2, "admin-con", second).await;
    entry_ack(&mut again).await;
    entry_ack(&mut again).await;
    let logged = wait_entries(&rig, 2).await;
    let messages: Vec<_> = logged
        .iter()
        .map(|l| l["entry"]["message"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(messages, ["one", "two"]);
}

/// **The door checks an entry once**: an unknown source, an entry past the
/// bound, and gate-con claiming the admin plane's `admin_log` are each
/// refused as malformed, the connection closed, nothing logged.
///
/// Perturbation: drop the door's source allow-list, and gate-con's entry
/// claiming `admin_log` is taken and classified.
#[tokio::test]
async fn an_entry_outside_its_shape_is_refused_at_the_door() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let mut gate = dial_gate(&o).await;
    send_entry(
        &mut gate,
        1,
        admin_log::SOURCE,
        box_entry(
            line(
                "unload",
                THEIRS,
                json!({"kind": "save_point_not_taken", "missed": "finished"}),
            ),
            false,
        ),
    )
    .await;
    assert_eq!(refused(&mut gate).await, Some(Refusal::Malformed));
    let Operated {
        rig,
        karl,
        admin_config,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    for (source, entry) in [
        ("the box", json!({"kind": "x", "message": "y"})),
        (
            "admin-con",
            json!({"kind": "x", "message": "p".repeat(ENTRY_BOUND)}),
        ),
    ] {
        let mut c = readmitted_admin(&admin_config, &["show"]).await;
        send_entry(&mut c, 1, source, entry).await;
        assert_eq!(refused(&mut c).await, Some(Refusal::Malformed), "{source}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(entry_lines(&rig).is_empty(), "{:#?}", entry_lines(&rig));
    assert!(
        alerts(&rig, &karl)
            .await
            .iter()
            .all(|a| a.kind == "lost_contact"),
        "nothing but the closes' lost contact"
    );
}

/// The trace's `load` event, carrying a reset where one is given.
fn load_event(seq: u64, reset: Option<serde_json::Value>) -> FromClient {
    let mut payload = json!({"declaration": "d", "stack": {}});
    if let Some(reset) = reset {
        payload["reset"] = reset;
    }
    FromClient::Event {
        position: Position {
            generation: "g-1".into(),
            offset: seq * 100,
            digest: format!("d{seq}"),
        },
        replayed: false,
        event: TraceEvent {
            seq,
            mark: None,
            run: Some("run-2".into()),
            turn: None,
            kind: Some("load".into()),
            raw: json!({"kind": "load", "run": "run-2", "wall_ms": 1, "payload": payload}),
            replayed: false,
        },
    }
}

/// The trace's `fault` of `run` at `wall_ms`: the model's process ended,
/// with `word` its last line.
pub(crate) fn fault_event(seq: u64, run: &str, wall_ms: u64, word: &str) -> FromClient {
    let account = json!({"organ": "spu", "death": "channel closed", "last_word": word});
    let case = "organ_death_observed";
    FromClient::Event {
        position: Position {
            generation: "g-1".into(),
            offset: seq * 100,
            digest: format!("d{seq}"),
        },
        replayed: false,
        event: crate::last_words::tests::fault(seq, run, wall_ms, case, account),
    }
}

/// **A load that reset the agent is a loss that already happened**: the
/// trace's `load` event carrying `reset` raises `data_lost`, with no
/// options, naming the reason, once however often the event is read; a
/// load with no reset raises nothing.
///
/// **What the load put back is said where it names it** (`changes`), and
/// where it names nothing, nothing is said to have come back.
///
/// Perturbations: drop the reset check, and a reset load raises nothing;
/// raise it for a replay's load too, and a loss that never was is said;
/// leave `changes` unread, and the second loss says nothing came back
/// (measured 2026-12-30); leave `lineage` unread, and an agent with no save
/// point is said to have gone back to one.
#[tokio::test]
async fn a_reset_load_raises_data_lost_once() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    o.admin_con.send(load_event(1, None)).await;
    // A replay's load, and that of a run that is played on, lose nothing.
    for (seq, run) in [(1, "run-0-replay"), (1, "run-0-play-on")] {
        let waits = json!({"prior_run": "run-0", "reason": "no-clean-unload"});
        let mut load = load_event(seq, Some(waits));
        if let FromClient::Event { event, .. } = &mut load {
            event.run = Some(run.into());
        }
        o.admin_con.send(load).await;
    }
    let reset = json!({"prior_run": "run-1", "reason": "forced-unload"});
    o.admin_con.send(load_event(2, Some(reset.clone()))).await;
    let found = wait_alerts(&o.rig, &o.karl, "the loss", |a| !a.is_empty()).await;
    let lost = open_of(&found, "data_lost").expect("data_lost");
    assert_eq!(lost.subject, "reset of run-1");
    assert_eq!(lost.source, "trace");
    assert!(lost.options.is_empty());
    assert_eq!(
        lost.summary,
        "the load reset the agent to an empty state, since no save point of it stands (forced-unload): the prior run was ended by a forced unload, without its leave save point. The load names nothing it put back, so what came after it may be lost"
    );
    let id: AgentId = o.karl.parse().unwrap();
    let s = o.rig.store();
    let alert = s.alerts_on(&id, 10).await.unwrap()[0].clone();
    // Acknowledged, then read again from a replay: nothing is raised again.
    sqlx::query(
        "UPDATE alert SET acknowledged_at = now(), acknowledged_by = $2 WHERE alert_id = $1",
    )
    .bind(&alert.alert_id)
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .unwrap();
    o.admin_con.send(load_event(3, Some(reset))).await;
    wait_log(&o.rig, 1).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        alerts(&o.rig, &o.karl).await[0].acknowledged_at.is_some(),
        "the loss stands acknowledged"
    );
    let all = alerts(&o.rig, &o.karl).await;
    assert_eq!(
        all.iter().filter(|a| a.kind == "data_lost").count(),
        1,
        "{all:#?}"
    );

    // A load that says what it landed over the save point.
    let mut landed = load_event(
        4,
        Some(json!({"prior_run": "run-9", "reason": "no-clean-unload"})),
    );
    if let FromClient::Event { event, .. } = &mut landed {
        event.raw["payload"]["changes"] = json!({"run": "run-9", "count": 47, "sequence": 48});
        event.raw["payload"]["lineage"] = json!({"save_point": "ab", "run": "run-8"});
    }
    o.admin_con.send(landed).await;
    let found = wait_alerts(&o.rig, &o.karl, "the second loss", |a| {
        a.iter().any(|a| a.subject == "reset of run-9")
    })
    .await;
    let lost = found
        .iter()
        .find(|a| a.subject == "reset of run-9")
        .unwrap();
    assert_eq!(
        lost.summary,
        "the load reset the agent to its latest save point (no-clean-unload): the prior run did not end in a clean unload. The load then put back 47 changes written after it, the last from run run-9. Anything later than that one is lost"
    );
    assert!(lost.detail.contains("\"count\":47"), "{}", lost.detail);
}

/// **The backlog is bounded, its drops counted and reported**: past
/// `BACKLOG_ENTRIES` the oldest go first; an acknowledgement reports the
/// count as one entry.
///
/// Perturbation: drop the backlog's bound, and an outage grows it without
/// limit.
#[test]
fn a_backlog_past_its_bound_drops_the_oldest_and_reports_the_count() {
    let entries = Entries::new("admin-con");
    for n in 0..BACKLOG_ENTRIES + 10 {
        entries.failure("probe", format!("{n}"));
    }
    assert_eq!(entries.held(), (BACKLOG_ENTRIES, 10));
    let pending = entries.pending();
    assert_eq!(pending[0].1["message"], "10", "the oldest went first");
    entries.ack(&entries.run(), 20);
    let pending = entries.pending();
    let report = pending.last().unwrap();
    assert_eq!(report.1["kind"], "entries_dropped");
    assert_eq!(report.1["count"], 10);
    assert_eq!(entries.held().1, 0);
}

/// **An entry is acknowledged only once durable, and applied from that
/// copy**: on a new connection, 1,000 entries are sent and acknowledged
/// while the drainer is held; once it resumes, each is one line of the log.
/// A line that fails is written on the drainer's next look.
///
/// Perturbation: acknowledge without writing the entry's row, and the
/// entries acknowledged are never logged.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn entries_acknowledged_are_applied_from_their_durable_copy() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let alerts = o.rig.listener.alerts().clone();
    let Operated {
        rig,
        admin_config,
        admin_con,
        ..
    } = o;
    drop(admin_con);
    let mut again = readmitted_admin(&admin_config, &["show"]).await;
    let held = alerts.stall_worker().await;
    let count = 1000u64;
    for seq in 1..=count {
        send_entry(
            &mut again,
            seq,
            "admin-con",
            json!({"kind": "probe", "message": format!("{seq}")}),
        )
        .await;
    }
    loop {
        let (_, seq) = entry_ack(&mut again).await;
        if seq == count {
            break;
        }
    }
    assert!(entry_lines(&rig).is_empty(), "nothing applied while held");
    drop(held);
    let until = tokio::time::Instant::now() + Duration::from_secs(60);
    while entry_lines(&rig).len() < count as usize {
        assert!(
            tokio::time::Instant::now() < until,
            "only {} of {count} lines",
            entry_lines(&rig).len()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(entry_lines(&rig).len(), count as usize);

    alerts.fail_next_line();
    send_entry(
        &mut again,
        count + 1,
        "admin-con",
        json!({"kind": "probe", "message": "retried"}),
    )
    .await;
    let lines = wait_entries(&rig, count as usize + 1).await;
    assert_eq!(lines.last().unwrap()["entry"]["message"], "retried");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(entry_lines(&rig).len(), count as usize + 1, "once");
}

/// **A row that keeps failing holds no other**: entries of one run whose
/// rows never apply are backed off and kept, and another run's entry behind
/// them is applied.
///
/// Perturbation: stop the drain at a failed row and try it first again with
/// no backoff, and the entry behind it is never applied.
#[tokio::test]
async fn a_row_that_keeps_failing_holds_no_other() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let other = "fedcba9876543210";
    o.rig.listener.alerts().poison_run(RUN);
    for seq in 1..=70 {
        send_entry(
            &mut o.admin_con,
            seq,
            "admin-con",
            json!({"kind": "probe", "message": format!("poisoned {seq}")}),
        )
        .await;
    }
    o.admin_con
        .send(FromClient::Entry {
            run: other.into(),
            seq: 1,
            source: "admin-con".into(),
            entry: json!({"kind": "probe", "message": "behind"}),
        })
        .await;
    let lines = wait_entries(&o.rig, 1).await;
    assert_eq!(lines[0]["entry"]["message"], "behind");
    let stuck: i64 =
        sqlx::query_scalar("SELECT count(*) FROM entry_inbox WHERE run_id = $1 AND attempts >= 1")
            .bind(RUN)
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap();
    assert!(stuck >= 1, "the failing rows are kept and backed off");
}

/// **An entry the door's parser took is kept whatever it holds**: a string
/// carrying a NUL, which `jsonb` refuses, is taken, acknowledged and logged,
/// and the link stands; its alert's text carries U+FFFD for the NUL, which
/// PostgreSQL's text holds none of.
///
/// Perturbation: keep the entry as `jsonb`, and its take fails, the
/// connection closing, and the connector's resend would close it again.
#[tokio::test]
async fn an_entry_holding_a_nul_is_taken_and_logged() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    send_entry(
        &mut o.admin_con,
        1,
        "admin-con",
        json!({"kind": "probe", "message": "a\u{0}b"}),
    )
    .await;
    assert_eq!(entry_ack(&mut o.admin_con).await, (RUN.to_owned(), 1));
    let lines = wait_entries(&o.rig, 1).await;
    assert_eq!(lines[0]["entry"]["message"], "a\u{0}b");
    let found = wait_alerts(&o.rig, &o.karl, "its alert", |a| !a.is_empty()).await;
    assert!(
        found[0].summary.contains("a\u{fffd}b"),
        "{}",
        found[0].summary
    );
}

/// **Every shape a connector sends is one the door takes for its source**,
/// its fallbacks included: a line of `admin.log` and its discontinuity, its
/// oversized marker, an `admin_log` entry past the bound (an 8 KiB line of
/// invalid UTF-8 grows past it through the lossy reading), a connector's
/// failure, its oversized failure, and its report of drops; and the reported
/// case is acknowledged through the real door.
///
/// Perturbation: replace an oversized `admin_log` entry with the failure
/// shape again, and the door refuses it, at every resend.
#[tokio::test]
async fn every_shape_a_connector_sends_passes_the_door() {
    use crate::link::frames::Plane;
    use crate::link::listener::entry_passes;
    let entries = Entries::new("admin-con");
    let invalid = vec![0xffu8; 8 * 1024];
    entries.push(
        admin_log::SOURCE,
        admin_log::entry_of(&LogEvent::Text {
            text: String::from_utf8_lossy(&invalid).into_owned(),
            through_service: false,
        }),
    );
    entries.push(
        admin_log::SOURCE,
        admin_log::entry_of(&LogEvent::Line {
            line: json!({"verb": "show", "uid": 1}),
            through_service: false,
        }),
    );
    entries.push(admin_log::SOURCE, admin_log::discontinuity("truncated"));
    entries.push(
        admin_log::SOURCE,
        json!({"oversized": "a line past the bound", "own": false, "read_at": 1}),
    );
    entries.failure("probe", "p".repeat(ENTRY_BOUND));
    entries.failure("link_outage", "down for 3 s");
    // Every shape so far, before the fillers below push them out.
    let mut pending = entries.pending();
    assert_eq!(pending.len(), 6, "{pending:#?}");
    for _ in 0..BACKLOG_ENTRIES + 3 {
        entries.failure("probe", "filler");
    }
    entries.ack(&entries.run(), (BACKLOG_ENTRIES + 3) as u64);
    let report = entries.pending();
    assert!(
        report.iter().any(|(_, e)| e["kind"] == "entries_dropped"),
        "{report:#?}"
    );
    pending.extend(report);
    let gate = Entries::new("gate-con");
    gate.failure("link_outage", "down for 3 s");
    gate.failure("probe", "p".repeat(ENTRY_BOUND));
    for (plane, sent) in [(Plane::Admin, pending), (Plane::Gate, gate.pending())] {
        for (source, entry) in sent {
            assert!(
                entry_passes(plane, &source, entry.clone()),
                "the {plane} door refuses {source}: {entry}"
            );
        }
    }

    // The reported case, through the real door: the invalid line is sent
    // as `admin_log`'s own oversized marker, and acknowledged.
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let fresh = Entries::new("admin-con");
    fresh.push(
        admin_log::SOURCE,
        admin_log::entry_of(&LogEvent::Text {
            text: String::from_utf8_lossy(&invalid).into_owned(),
            through_service: false,
        }),
    );
    let (source, entry) = fresh.pending().remove(0);
    assert!(entry.get("oversized").is_some(), "{entry}");
    send_entry(&mut o.admin_con, 1, &source, entry).await;
    assert_eq!(entry_ack(&mut o.admin_con).await, (RUN.to_owned(), 1));
}

/// **An alert and its record on the row are one transaction**: the row's
/// record failing after the raise rolls the raise back with it, and the
/// retry leaves one alert of one occurrence.
///
/// Perturbation: raise the alert in a transaction of its own, and the
/// retry raises it again, two occurrences.
#[tokio::test]
async fn an_alert_and_its_record_on_the_row_are_one() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    o.rig.listener.alerts().fail_next_record();
    send_entry(
        &mut o.admin_con,
        1,
        "admin-con",
        json!({"kind": "probe", "message": "once"}),
    )
    .await;
    wait_entries(&o.rig, 1).await;
    drained(&o.rig, RUN).await;
    let found = alerts(&o.rig, &o.karl).await;
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].occurrences, 1, "{found:#?}");
}

/// **The drain is fair**: a row that failed is never chosen ahead of a row
/// not tried since. Seventy rows whose every failure is slow, a batch of
/// them outlasting the first backoffs, sit ahead of another run's entry,
/// which is applied before thirty of them have failed again. **The tries
/// are counted and no clock judges them**, so a slow machine reads as slow
/// and never as unfair.
///
/// Perturbation (measured 2026-12-30): choose due rows by their identity
/// alone, and the slow failures are chosen again ahead of it, batch after
/// batch, past the count.
#[tokio::test]
async fn the_drain_is_fair_to_a_row_behind_slow_failures() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    o.rig
        .listener
        .alerts()
        .poison_run_slowly(RUN, Duration::from_millis(80));
    // Every row stands in the inbox before the drainer takes the first.
    let held = o.rig.listener.alerts().stall_worker().await;
    for seq in 1..=70 {
        send_entry(
            &mut o.admin_con,
            seq,
            "admin-con",
            json!({"kind": "probe", "message": format!("slow {seq}")}),
        )
        .await;
    }
    o.admin_con
        .send(FromClient::Entry {
            run: "fedcba9876543210".into(),
            seq: 1,
            source: "admin-con".into(),
            entry: json!({"kind": "probe", "message": "fresh"}),
        })
        .await;
    // The bound ends a drainer that does nothing; fairness is the count's.
    let until = tokio::time::Instant::now() + Duration::from_secs(60);
    let inbox = async || -> (i64, i64) {
        assert!(
            tokio::time::Instant::now() < until,
            "the inbox stood still or never filled"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
        sqlx::query_as("SELECT count(*), coalesce(sum(attempts), 0)::bigint FROM entry_inbox")
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap()
    };
    while inbox().await.0 < 71 {}
    drop(held);
    while entry_lines(&o.rig).is_empty() {
        let tries = inbox().await.1;
        assert!(
            tries < 100,
            "the fresh entry starved behind the slow failures, {tries} tries"
        );
    }
    assert_eq!(entry_lines(&o.rig)[0]["entry"]["message"], "fresh");
}

/// **The drainer lives and dies with its listener, and the next one drains
/// what stands, once**: entries taken while a listener's drainer is held
/// stay in the inbox when it stops, its drainer applying nothing after the
/// stop though released; the next listener on the store applies each, one
/// line each.
///
/// Perturbation: leave the drainer out of the listener's tasks, and the
/// stopped listener's drainer applies the rows once released.
#[tokio::test]
async fn the_drainer_stops_with_its_listener_and_the_next_drains_once() {
    let Some(mut o) = operated(&["show"]).await else {
        return;
    };
    let held = o.rig.listener.alerts().stall_worker().await;
    for seq in 1..=5 {
        send_entry(
            &mut o.admin_con,
            seq,
            "admin-con",
            json!({"kind": "probe", "message": format!("{seq}")}),
        )
        .await;
    }
    loop {
        if entry_ack(&mut o.admin_con).await.1 == 5 {
            break;
        }
    }
    let next = o.rig.next_listener().await;
    // The next listener's own drainer held too, so what is watched is the
    // stopped one's.
    let next_held = next.alerts().stall_worker().await;
    drop(held);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let standing: i64 = sqlx::query_scalar("SELECT count(*) FROM entry_inbox")
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(standing, 5, "the stopped listener's drainer applied rows");
    drop(next_held);
    wait_entries(&o.rig, 5).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(entry_lines(&o.rig).len(), 5, "{:#?}", entry_lines(&o.rig));
    next.stop().await;
}

/// **No two drainers ever apply one row**: two drainers on one store, the
/// listener's own held, apply two hundred rows between them, each row's
/// line once.
///
/// Perturbation: drop the claim, and both apply the same rows, lines
/// written twice.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_drainers_apply_disjoint_rows() {
    use crate::alerting::Alerts;
    use crate::store::alerts::TakenEntry;
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let _held = o.rig.listener.alerts().stall_worker().await;
    let store = o.rig.store().clone();
    let id: AgentId = o.karl.parse().unwrap();
    for seq in 1..=200u64 {
        let entry = json!({"kind": "probe", "message": format!("{seq}")});
        assert!(
            store
                .take_entry(&TakenEntry {
                    run: RUN,
                    seq,
                    agent: &id,
                    plane: "admin",
                    source: "admin-con",
                    entry: &entry,
                    quiet: None,
                })
                .await
                .unwrap()
        );
    }
    let log = o.rig.operations_log_path();
    let (_one, one) = Alerts::start(store.clone(), Some(log.clone()));
    let (_two, two) = Alerts::start(store.clone(), Some(log));
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let standing: i64 = sqlx::query_scalar("SELECT count(*) FROM entry_inbox")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        if standing == 0 {
            break;
        }
        assert!(tokio::time::Instant::now() < until, "{standing} rows stand");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut seen: Vec<String> = entry_lines(&o.rig)
        .iter()
        .map(|l| l["entry"]["message"].as_str().unwrap().to_owned())
        .collect();
    let lines = seen.len();
    seen.sort();
    seen.dedup();
    assert_eq!((lines, seen.len()), (200, 200), "each row's line once");
    one.abort();
    two.abort();
}

/// **The stop runs in the order the work flows**: stopped with a person's
/// verb in flight, the listener's teardown raises its unknown, and the
/// alert and its operations-log line are written before the stop returns.
///
/// Perturbation: end the alerts' worker before the connections, and the
/// teardown's alert and line are lost.
#[tokio::test]
async fn a_stop_writes_its_teardowns_alerts_before_it_returns() {
    let Some(mut o) = operated(&["show", "load"]).await else {
        return;
    };
    let asked = crate::verbs_tests::ask(&o.rig, &o.bea_session, &o.karl, "load");
    let (_, verb, _) = crate::verbs_tests::take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "load");
    o.rig.listener.stop().await;
    let found = alerts(&o.rig, &o.karl).await;
    assert!(
        found
            .iter()
            .any(|a| a.kind == "unknown" && a.subject == "load"),
        "{found:#?}"
    );
    let lines = o.rig.operations_log();
    assert!(
        lines
            .iter()
            .any(|l| l["act"] == "load" && l["outcome"] == "unknown"),
        "{lines:#?}"
    );
    let _ = asked.await;
}
