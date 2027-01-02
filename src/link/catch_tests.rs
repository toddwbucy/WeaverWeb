//! **The catch** (Spec 7.11): the listener's half against a fake admin-con
//! stating `feed`, the catch over a trace store in a temporary directory.
//! No test reaches a service or an agent.

use super::catch::{Catch, Config, ZEROS};
use super::frames::{FromClient, Plane, ToClient, capability};
use super::tests::{Fake, Lab, Registered, SOON};
use crate::link::admin_service::sha256_hex;
use crate::store::catch::{BreakRow, FeedRow, join_said};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const I01: &str = "d07e4e5821f06451";
const I02: &str = "5a17c0de0ddba11e";
const I03: &str = "c0ffee00c0ffee00";
const I04: &str = "0123456789abcdef";

const RUN: &str =
    r#""run":{"started":"2026-12-20T00:00:00Z","on_full":"mark_gap","buffer":33554432}"#;
const HOLD_RUN: &str =
    r#""run":{"started":"2026-12-20T00:01:00Z","on_full":"hold","buffer":33554432}"#;
const END: &str = r#""end":{"reason":"closed"}"#;

fn feed(instance: &str) -> String {
    format!(r#""feed":{{"agent":"karl","instance":"{instance}"}}"#)
}

fn event(seq: u64) -> String {
    format!(r#""event":{{"kind":"note","run":"r1","sequence":{seq},"wall_ms":1}}"#)
}

fn line(n: u64, prev: &str, body: &str) -> Vec<u8> {
    format!("{{\"n\":{n},\"prev\":\"{prev}\",{body}}}").into_bytes()
}

/// A chain of lines numbered from `from`, the first after `prev`.
fn chain(from: u64, prev: &str, bodies: &[String]) -> Vec<Vec<u8>> {
    let mut prev = prev.to_owned();
    let mut out = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        let bytes = line(from + i as u64, &prev, body);
        prev = sha256_hex(&bytes);
        out.push(bytes);
    }
    out
}

fn with_newlines(lines: &[Vec<u8>]) -> Vec<u8> {
    lines
        .iter()
        .flat_map(|l| l.iter().copied().chain([b'\n']))
        .collect()
}

struct Rig {
    lab: Lab,
    karl: Registered,
    fake: Fake,
    dir: tempfile::TempDir,
}

fn hello(agent: &str) -> FromClient {
    FromClient::Hello {
        agent: agent.into(),
        plane: Plane::Admin,
        tail: None,
        ceiling: Some(Vec::new()),
        door: Some(false),
        no_transfer: None,
        uid: None,
        capabilities: Some(vec![capability::FEED.into()]),
    }
}

/// A feed connection: hello, its answer, and the feed's next line.
async fn feed_connection(lab: &Lab, karl: &Registered) -> (Fake, ToClient) {
    let mut fake = lab.connect(&karl.admin).await;
    fake.send(hello(&karl.name)).await;
    assert!(matches!(
        fake.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    let next = fake.recv().await.expect("the feed's next line");
    (fake, next)
}

async fn rig_with(agent_bytes: u64) -> Option<Rig> {
    rig_bounded(agent_bytes, 1 << 30).await
}

async fn rig_bounded(agent_bytes: u64, total_bytes: u64) -> Option<Rig> {
    Some(rig_over(Lab::open().await?, agent_bytes, total_bytes).await)
}

async fn rig_over(lab: Lab, agent_bytes: u64, total_bytes: u64) -> Rig {
    let dir = crate::test_dir::tempdir().unwrap();
    lab.listener
        .catch_into_with(
            Config {
                dir: dir.path().to_owned(),
                agent_bytes,
                total_bytes,
            },
            Duration::from_millis(200),
            Duration::from_millis(300),
        )
        .await
        .unwrap();
    let karl = lab.register("karl").await;
    let (fake, next) = feed_connection(&lab, &karl).await;
    match next {
        ToClient::FeedNext { instance, next } => assert_eq!((instance, next), (None, 1)),
        other => panic!("expected the feed's next line, got {other:?}"),
    }
    Rig {
        lab,
        karl,
        fake,
        dir,
    }
}

async fn rig() -> Option<Rig> {
    rig_with(super::catch::AGENT_BYTES).await
}

impl Rig {
    async fn instance(&mut self, instance: &str) {
        self.fake
            .send(FromClient::FeedInstance {
                instance: instance.into(),
            })
            .await;
    }

    async fn send(&mut self, instance: &str, n: u64, bytes: &[u8]) {
        for frame in super::feed_door::parts(instance, n, 1, bytes) {
            self.fake.send(frame).await;
        }
    }

    /// The connection's next frame but the server's `trace_full` asks,
    /// which each opening is asked in a task of its own (Spec 7.11) and so
    /// may come between any two frames of the catch's.
    async fn recv(&mut self) -> Option<ToClient> {
        loop {
            match self.fake.recv().await {
                Some(ToClient::TraceFull { .. }) => {}
                other => return other,
            }
        }
    }

    /// Frames until one says line `n` of `instance` is stored, every other
    /// frame answered.
    async fn stored(&mut self, instance: &str, n: u64) -> Vec<ToClient> {
        let mut seen = Vec::new();
        loop {
            match self.recv().await {
                Some(ToClient::FeedStored { instance: i, n: m }) if i == instance && m >= n => {
                    return seen;
                }
                Some(other) => seen.push(other),
                None => panic!("line {n} of {instance} was never stored; saw {seen:?}"),
            }
        }
    }

    async fn feed(&self) -> FeedRow {
        self.lab
            .store
            .latest_feed(&self.karl.id)
            .await
            .unwrap()
            .expect("a feed row")
    }

    /// A file of one of karl's feeds, in karl's folder of the store.
    fn file(&self, feed_id: &str, name: &str) -> PathBuf {
        self.dir
            .path()
            .join(self.karl.id.as_str())
            .join(feed_id)
            .join(name)
    }

    async fn breaks(&self, feed_id: &str) -> Vec<BreakRow> {
        self.lab.store.breaks_of_feed(feed_id).await.unwrap()
    }

    fn marks(&self) -> Vec<String> {
        self.lab
            .listener
            .windows()
            .snapshot(self.karl.id.as_str())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| e.mark)
            .collect()
    }

    /// Poll until the feed's row holds.
    async fn wait_feed(&self, what: &str, cond: impl Fn(&FeedRow) -> bool) -> FeedRow {
        let until = tokio::time::Instant::now() + SOON;
        loop {
            if let Some(row) = self.lab.store.latest_feed(&self.karl.id).await.unwrap()
                && cond(&row)
            {
                return row;
            }
            assert!(
                tokio::time::Instant::now() < until,
                "the feed never read {what}"
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

async fn alert(lab: &Lab, agent: &crate::store::AgentId, subject: &str) -> Option<String> {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let summary: Option<String> = sqlx::query_scalar(
            "SELECT summary FROM alert WHERE agent_id = $1 AND subject = $2 AND kind = 'data_at_risk'",
        )
        .bind(agent.as_str())
        .bind(subject)
        .fetch_optional(&lab.store.pool)
        .await
        .unwrap();
        if summary.is_some() || tokio::time::Instant::now() >= until {
            return summary;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// **A line is acknowledged only once it is written, synced and named by
/// the catalog** (Spec 7.11): each `feed_stored` comes once the feed's row
/// names its line and the files hold it, as received with a newline, one
/// file per run and one for the feed's own lines; the run's row keeps its
/// `run` line's buffer and setting, its first `prev`, and its `end`'s reason
/// and hash; an event enters the window live; and a new connection is told
/// the instance last caught and the highest line stored.
///
/// Perturbation: in `link::catch::write`, skip the catalog's commit
/// (`commit_catch`). The `feed_stored` then comes with the row naming no
/// line, and the first assertion on the row fails.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
#[tokio::test]
async fn a_line_is_acknowledged_only_once_written_synced_and_named() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(7), END.into()]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        let n = i as u64 + 1;
        rig.send(I01, n, bytes).await;
        rig.stored(I01, n).await;
        let row = rig.feed().await;
        assert!(
            row.last_n >= n,
            "stored before the catalog named line {n}: {row:?}"
        );
    }
    let row = rig.feed().await;
    assert_eq!(
        (
            row.instance.as_str(),
            row.place,
            row.last_n,
            row.last_hash.as_deref(),
            row.last_body.as_deref(),
            row.feed_bytes,
            row.joined.as_deref(),
        ),
        (
            I01,
            1,
            4,
            Some(sha256_hex(&lines[3]).as_str()),
            Some("end"),
            lines[0].len() as u64 + 1,
            None,
        )
    );
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "feed.ndjson")).unwrap(),
        with_newlines(&lines[..1])
    );
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap(),
        with_newlines(&lines[1..])
    );
    let runs = rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap();
    assert_eq!(runs.len(), 1);
    let run = &runs[0];
    assert_eq!(
        (
            run.run_n,
            run.buffer,
            run.on_full.as_deref(),
            run.first_prev.as_str(),
            run.last_n,
            run.end_reason.as_deref(),
            run.end_hash.as_deref(),
            run.closed,
            run.file_bytes,
        ),
        (
            2,
            Some(33554432),
            Some("mark_gap"),
            sha256_hex(&lines[0]).as_str(),
            4,
            Some("closed"),
            Some(sha256_hex(&lines[3]).as_str()),
            false,
            with_newlines(&lines[1..]).len() as u64,
        )
    );
    let window = rig
        .lab
        .listener
        .windows()
        .snapshot(rig.karl.id.as_str())
        .unwrap();
    let ev = window
        .iter()
        .find(|e| e.kind.as_deref() == Some("note"))
        .expect("the event in the window");
    assert_eq!(
        (ev.seq, ev.replayed, ev.run.as_deref()),
        (7, false, Some("r1"))
    );
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    drop(rig.fake);
    rig.lab
        .wait_for(&rig.karl.id, "gone", |a| !a.admin.connected)
        .await;
    // The highest line stored, carried again so its `taken` can go.
    let (_again, next) = feed_connection(&rig.lab, &rig.karl).await;
    match next {
        ToClient::FeedNext { instance, next } => {
            assert_eq!((instance.as_deref(), next), (Some(I01), 4))
        }
        other => panic!("expected the feed's next line, got {other:?}"),
    }
}

/// **Every break is kept and said** (Spec 7.11): a `prev` that is not the
/// last line's hash, a `gap` under each setting, a `malformed`, the same
/// number with different bytes (its length and sha256 kept, the first held
/// standing), the same bytes again (no break), and a `gone` past the
/// lines held, each a catalog row and a mark in the window with its
/// sentence; a line past a `gone` has no `prev` to check.
///
/// Perturbation: in `Catch::line`, skip the chain's check (`&& false` on
/// `prev != last`). The chain's break is then missing, and the breaks'
/// comparison fails.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn every_break_is_kept_and_said() {
    let Some(mut rig) = rig().await else { return };
    let digest = "ab".repeat(32);
    let mut lines = chain(1, ZEROS, &[feed(I01), RUN.into()]);
    // Line 3 does not follow line 2.
    lines.push(line(3, ZEROS, &event(1)));
    let more = chain(
        4,
        &sha256_hex(&lines[2]),
        &[
            r#""gap":{"lines":5,"bytes":500}"#.into(),
            format!(r#""malformed":{{"bytes":70000,"sha256":"{digest}"}}"#),
            END.into(),
            HOLD_RUN.into(),
            r#""gap":{"lines":2,"bytes":20}"#.into(),
        ],
    );
    lines.extend(more);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 8).await;
    // Line 3 again with other bytes, line 4 again with its own.
    let other = line(3, ZEROS, &event(2));
    rig.send(I01, 3, &other).await;
    rig.send(I01, 4, &lines[3]).await;
    rig.fake
        .send(FromClient::FeedGone {
            instance: I01.into(),
            conn: 1,
            oldest: 12,
        })
        .await;
    let past = line(12, ZEROS, &event(3));
    rig.send(I01, 12, &past).await;
    rig.stored(I01, 12).await;
    let row = rig.feed().await;
    let breaks = rig.breaks(&row.feed_id).await;
    let said =
        |kind: &'static str, n: u64, said: &str, bytes: Option<u64>, sha: Option<&str>| BreakRow {
            n,
            kind,
            said: said.to_owned(),
            bytes,
            sha256: sha.map(str::to_owned),
        };
    let want = vec![
        said(
            "chain",
            3,
            "line 3 does not follow line 2: the chain breaks here",
            None,
            None,
        ),
        said(
            "gap",
            4,
            "the agent dropped 5 lines (500 bytes) while its buffer was full",
            Some(500),
            None,
        ),
        said(
            "malformed",
            5,
            &format!(
                "line 5 was not carried: the agent's line was 70000 bytes and not one JSON object, or past the bound; its digest is {digest}"
            ),
            Some(70000),
            Some(&digest),
        ),
        said(
            "gap",
            8,
            "the agent's service closed the run's intake, a flow line not taken within 10 seconds: 2 lines (20 bytes) read and not kept, and what the worker wrote after is lost",
            Some(20),
            None,
        ),
        said(
            "twice",
            3,
            "line 3 came twice with different bytes",
            Some(other.len() as u64),
            Some(&sha256_hex(&other)),
        ),
        said(
            "gone",
            9,
            "lines 9 to 11 were reported taken and are not held",
            None,
            None,
        ),
    ];
    assert_eq!(breaks, want);
    let marks = rig.marks();
    for b in &want {
        assert!(marks.contains(&b.said), "no mark {:?} in {marks:?}", b.said);
    }
    // The line held first stands.
    let run2 = std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap();
    assert_eq!(run2, with_newlines(&lines[1..6]));
    assert_eq!(row.last_n, 12);
}

/// **A number skipped is asked again once, at the first number missing,
/// and the lines past it are not kept until it comes** (Spec 7.11): where
/// the service sends it, the lines arrive in order and no break stands.
///
/// Perturbation: in `Catch::line`, leave the skip's `feed_from` unsent.
/// No ask comes, and the wait for it fails.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_number_skipped_is_asked_again_once_at_the_first_missing() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[feed(I01), RUN.into(), event(1), event(2), event(3)],
    );
    rig.instance(I01).await;
    rig.send(I01, 1, &lines[0]).await;
    rig.send(I01, 2, &lines[1]).await;
    rig.stored(I01, 2).await;
    rig.send(I01, 4, &lines[3]).await;
    match rig.recv().await {
        Some(ToClient::FeedFrom { instance, n }) => assert_eq!((instance.as_str(), n), (I01, 3)),
        other => panic!("expected the ask again from line 3, got {other:?}"),
    }
    // Line 5 past the hole: dropped unread, never asked again.
    rig.send(I01, 5, &lines[4]).await;
    for (i, bytes) in lines.iter().enumerate().skip(2) {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    let seen = rig.stored(I01, 5).await;
    assert!(
        !seen.iter().any(|f| matches!(f, ToClient::FeedFrom { .. })),
        "asked again more than once: {seen:?}"
    );
    let row = rig.feed().await;
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap(),
        with_newlines(&lines[1..])
    );
}

/// **A skip that stands is said, and the catch goes on** (Spec 7.11):
/// where the line asked again does not come and an `idle` read past the
/// ask's settling names a number past it, the line is a break, "line 3 was
/// skipped", and the server asks again from the first line it saw past
/// it, which is then kept with no `prev` to check.
///
/// Perturbation: in `Catch::idle`, never let a skip stand (`&& false` on
/// `next > h.at`). No ask from line 4 comes, and its wait fails.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_skip_that_stands_is_said_and_the_catch_goes_on() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    rig.instance(I01).await;
    rig.send(I01, 1, &lines[0]).await;
    rig.send(I01, 2, &lines[1]).await;
    rig.stored(I01, 2).await;
    rig.send(I01, 4, &lines[3]).await;
    assert!(matches!(
        rig.recv().await,
        Some(ToClient::FeedFrom { n: 3, .. })
    ));
    // The rig's ask settles in 300 ms.
    tokio::time::sleep(Duration::from_millis(400)).await;
    rig.fake
        .send(FromClient::FeedIdle {
            instance: I01.into(),
            conn: 1,
            next: 5,
        })
        .await;
    match rig.recv().await {
        Some(ToClient::FeedFrom { instance, n }) => assert_eq!((instance.as_str(), n), (I01, 4)),
        other => panic!("expected the ask again from line 4, got {other:?}"),
    }
    rig.send(I01, 4, &lines[3]).await;
    rig.stored(I01, 4).await;
    let row = rig.feed().await;
    let breaks = rig.breaks(&row.feed_id).await;
    let said = "line 3 was skipped: the agent's service did not send it when asked again";
    assert_eq!(
        breaks
            .iter()
            .map(|b| (b.n, b.kind, b.said.as_str()))
            .collect::<Vec<_>>(),
        [(3, "skipped", said)]
    );
    assert!(rig.marks().contains(&said.to_owned()));
}

/// **A failing trace store acknowledges nothing and is tried again; a full
/// catch drops a line unread and asks again from it when room returns**
/// (Spec 7.11): while the store refuses, no line is stored, the alert says
/// the store refuses writes, the lines past the agent's bound are dropped
/// with no break and the alert says the catch is full; once the store takes
/// writes the lines held are stored and acknowledged, the server sends
/// `feed_from` at the first line it dropped, and every line is kept once.
///
/// Perturbation: in `Catch::line`, drop the bound (`&& false` on the
/// bound's test). No line is dropped, the full catch's alert is never
/// raised, and its wait fails.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_failing_store_holds_and_a_full_catch_asks_again_when_room_returns() {
    let Some(mut rig) = rig_with(600).await else {
        return;
    };
    let mut bodies = vec![feed(I01), RUN.into()];
    bodies.extend((1..=6).map(event));
    let lines = chain(1, ZEROS, &bodies);
    // The first line the bound refuses: an empty catch admits one.
    let mut held = 0;
    let mut first_dropped = None;
    for (i, l) in lines.iter().enumerate() {
        if held > 0 && held + l.len() > 600 {
            first_dropped = Some(i as u64 + 1);
            break;
        }
        held += l.len();
    }
    let first_dropped = first_dropped.expect("the lines pass the bound");
    std::fs::set_permissions(rig.dir.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    let refuses = alert(&rig.lab, &rig.karl.id, "trace store refuses writes").await;
    let full = alert(&rig.lab, &rig.karl.id, "trace catch full").await;
    std::fs::set_permissions(rig.dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(
        refuses.is_some_and(|s| s.contains("the trace store refuses writes")),
        "no alert of the store"
    );
    assert!(
        full.is_some_and(|s| s.contains("the trace's catch for this agent is full")),
        "no alert of the full catch"
    );
    assert_eq!(
        rig.feed().await.last_n,
        0,
        "nothing stored while the store refused"
    );
    let seen = rig.stored(I01, first_dropped - 1).await;
    let ask = match seen
        .into_iter()
        .find(|f| matches!(f, ToClient::FeedFrom { .. }))
    {
        Some(ask) => ask,
        None => rig.recv().await.expect("the ask again"),
    };
    match ask {
        ToClient::FeedFrom { instance, n } => {
            assert_eq!((instance.as_str(), n), (I01, first_dropped))
        }
        other => panic!("expected the ask again, got {other:?}"),
    }
    for (i, bytes) in lines.iter().enumerate().skip(first_dropped as usize - 1) {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, lines.len() as u64).await;
    let row = rig.feed().await;
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap(),
        with_newlines(&lines[1..])
    );
    assert_eq!(rig.lab.listener.catch().unwrap().total_held(), 0);
}

/// **A catch is full for as long as its hole stands** (Spec 7.11): the
/// connection of a full catch ends, and the next one names the line where the
/// hole was, so the catch is full no more. The next overflow raises its alert
/// again.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_full_catch_is_full_no_more_after_a_new_connection() {
    let Some(mut rig) = rig_with(600).await else {
        return;
    };
    let mut bodies = vec![feed(I01), RUN.into()];
    bodies.extend((1..=6).map(event));
    let lines = chain(1, ZEROS, &bodies);
    let catch = rig.lab.listener.catch().unwrap();
    let full = |catch: &super::catch::Catch| catch.standing(&rig.karl.id).full;
    let raised = async |times: i32| {
        let until = tokio::time::Instant::now() + SOON;
        loop {
            let seen: Option<i32> = sqlx::query_scalar(
                "SELECT occurrences FROM alert WHERE agent_id = $1 AND subject = 'trace catch full'",
            )
            .bind(rig.karl.id.as_str())
            .fetch_optional(&rig.lab.store.pool)
            .await
            .unwrap();
            if seen == Some(times) {
                return;
            }
            assert!(tokio::time::Instant::now() < until, "{seen:?}, not {times}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    // Nothing leaves the catch while the store refuses.
    std::fs::set_permissions(rig.dir.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    for times in 1..=2 {
        let mine = FromClient::FeedInstance {
            instance: I01.into(),
        };
        rig.fake.send(mine).await;
        for (i, bytes) in lines.iter().enumerate() {
            for frame in super::feed_door::parts(I01, i as u64 + 1, 1, bytes) {
                rig.fake.send(frame).await;
            }
        }
        raised(times).await;
        assert!(full(&catch), "full at overflow {times}");
        drop(rig.fake);
        rig.lab
            .wait_for(&rig.karl.id, "gone", |a| !a.admin.connected)
            .await;
        rig.fake = feed_connection(&rig.lab, &rig.karl).await.0;
        let again = FromClient::FeedInstance {
            instance: I01.into(),
        };
        rig.fake.send(again).await;
        let until = tokio::time::Instant::now() + SOON;
        while full(&catch) {
            assert!(tokio::time::Instant::now() < until, "full after {times}");
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
    std::fs::set_permissions(rig.dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// The feed's own folder in its agent's under the store, made before any line is
/// written, shut so its writes fail until it is opened.
async fn shut_feed(
    lab: &Lab,
    dir: &Path,
    agent: &crate::store::AgentId,
    instance: &str,
) -> PathBuf {
    let until = tokio::time::Instant::now() + SOON;
    let row = loop {
        if let Some(row) = lab.store.latest_feed(agent).await.unwrap()
            && row.instance == instance
        {
            break row;
        }
        assert!(tokio::time::Instant::now() < until, "no feed row");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    let folder = dir.join(&row.agent_id).join(&row.feed_id);
    std::fs::create_dir_all(dir.join(&row.agent_id)).unwrap();
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500)).unwrap();
    folder
}

/// **A catch full by the total asks again once its agent holds nothing**,
/// whatever another agent still holds (Spec 7.11): another agent's one
/// line holds past the whole total, since an empty catch admits one line;
/// this agent's second line is dropped unread while its first waits, the
/// alert says the catch is full across agents, and once its first is
/// stored the server asks again from the line it dropped, so every line is
/// stored though the total stays past its bound.
///
/// Perturbation: in `Catch::stored`, ask again only where both bounds have
/// room (drop `state.held.is_empty() ||`). No ask comes while the other
/// agent holds the total, and the wait for line 3 fails.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_catch_full_by_the_total_asks_again_once_its_agent_holds_nothing() {
    let Some(mut rig) = rig_bounded(1 << 20, 700).await else {
        return;
    };
    // Lena's one line, past the total, held while her store refuses.
    let lena = rig.lab.register("lena").await;
    let (mut other, _) = feed_connection(&rig.lab, &lena).await;
    other
        .send(FromClient::FeedInstance {
            instance: I02.into(),
        })
        .await;
    let lenas = shut_feed(&rig.lab, rig.dir.path(), &lena.id, I02).await;
    let pad = "x".repeat(800);
    let big = line(
        1,
        ZEROS,
        &format!(r#""feed":{{"agent":"lena","instance":"{I02}","pad":"{pad}"}}"#),
    );
    for frame in super::feed_door::parts(I02, 1, 1, &big) {
        other.send(frame).await;
    }
    let catch = rig.lab.listener.catch().unwrap();
    let until = tokio::time::Instant::now() + SOON;
    while catch.total_held() < big.len() as u64 {
        assert!(
            tokio::time::Instant::now() < until,
            "lena's line never held"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Karl's lines: its first held while its own folder is shut, its second
    // dropped.
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1)]);
    rig.instance(I01).await;
    let karls = shut_feed(&rig.lab, rig.dir.path(), &rig.karl.id, I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    let full = alert(&rig.lab, &rig.karl.id, "trace catch full").await;
    assert!(
        full.is_some_and(|s| s.contains("full across agents")),
        "no alert of the total"
    );
    std::fs::set_permissions(&karls, std::fs::Permissions::from_mode(0o700)).unwrap();
    let until = tokio::time::Instant::now() + SOON;
    loop {
        match rig.recv().await {
            Some(ToClient::FeedFrom { instance, n }) => {
                assert_eq!(instance, I01);
                for (i, bytes) in lines.iter().enumerate().skip(n as usize - 1) {
                    rig.send(I01, i as u64 + 1, bytes).await;
                }
            }
            Some(ToClient::FeedStored { n: 3, .. }) => break,
            Some(_) => {}
            None => panic!("line 3 was never stored"),
        }
        assert!(
            tokio::time::Instant::now() < until,
            "line 3 was never stored"
        );
    }
    assert!(
        catch.total_held() >= 700,
        "lena's line still holds the total"
    );
    let row = rig.feed().await;
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap(),
        with_newlines(&lines[1..])
    );
    std::fs::set_permissions(&lenas, std::fs::Permissions::from_mode(0o700)).unwrap();
}

/// **A new instance closes the feed before it and is joined to it in the
/// next place** (Spec 7.11): its open run closed, the `end` not caught
/// said; the join says what Weaver Web saw, "an unknown number of lines"
/// where nothing names them, "No loss seen" after an `end` and an `idle`
/// naming the line after it, and the lines an `idle` named past the last
/// caught; an instance with no line caught stands as a feed row.
///
/// Perturbation: in `Store::open_feed`, leave the earlier feed's runs open
/// (skip the `UPDATE trace.run`). The run then reads not closed, and its
/// assertion fails.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn a_new_instance_closes_the_feed_and_is_joined_to_it() {
    let Some(mut rig) = rig().await else { return };
    let first = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1)]);
    rig.instance(I01).await;
    for (i, bytes) in first.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    let one = rig.feed().await;
    rig.instance(I02).await;
    let two = rig
        .wait_feed("the second instance", |r| r.instance == I02)
        .await;
    assert_eq!(
        (two.place, two.joined.as_deref(), two.last_n),
        (2, Some("an unknown number of lines"), 0)
    );
    let before: (Option<String>, Option<i64>, Option<String>) = sqlx::query_as(
        "SELECT before_feed, before_last_n, before_last_hash FROM trace.feed WHERE feed_id = $1",
    )
    .bind(&two.feed_id)
    .fetch_one(&rig.lab.store.pool)
    .await
    .unwrap();
    assert_eq!(
        before,
        (
            Some(one.feed_id.clone()),
            Some(3),
            Some(sha256_hex(&first[2]))
        )
    );
    let closed = rig
        .lab
        .store
        .every_feed()
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.feed_id == one.feed_id)
        .unwrap();
    assert!(closed.closed);
    let runs = rig.lab.store.runs_of_feed(&one.feed_id).await.unwrap();
    assert!(runs[0].closed && runs[0].end_reason.is_none(), "{runs:?}");
    let marks = rig.marks();
    assert!(
        marks.iter().any(|m| m.contains(I02)
            && m.contains("an unknown number of lines")
            && m.contains("the run's `end` was not caught")
            && m.contains("not the agent's")),
        "{marks:?}"
    );
    // The second instance ends its run and idles on the line after.
    let second = chain(1, ZEROS, &[feed(I02), RUN.into(), END.into()]);
    for (i, bytes) in second.iter().enumerate() {
        rig.send(I02, i as u64 + 1, bytes).await;
    }
    rig.stored(I02, 3).await;
    rig.fake
        .send(FromClient::FeedIdle {
            instance: I02.into(),
            conn: 1,
            next: 4,
        })
        .await;
    rig.wait_feed("the idle", |r| r.last_idle_next == Some(4))
        .await;
    rig.instance(I03).await;
    let three = rig
        .wait_feed("the third instance", |r| r.instance == I03)
        .await;
    assert_eq!(
        (three.place, three.joined.as_deref()),
        (3, Some("No loss seen"))
    );
    // The third idles past the last line caught.
    rig.send(I03, 1, &chain(1, ZEROS, &[feed(I03)])[0]).await;
    rig.stored(I03, 1).await;
    rig.fake
        .send(FromClient::FeedIdle {
            instance: I03.into(),
            conn: 1,
            next: 5,
        })
        .await;
    rig.wait_feed("the idle", |r| r.last_idle_next == Some(5))
        .await;
    rig.instance(I04).await;
    let four = rig
        .wait_feed("the fourth instance", |r| r.instance == I04)
        .await;
    assert_eq!(
        (four.place, four.joined.as_deref()),
        (
            4,
            Some(format!("lines 2 to 4 of instance {I03} were not caught").as_str())
        )
    );
}

/// **A join reads the `load` verbs answered** (Spec 7.11): one answered
/// after the last `idle` takes "No loss seen" away, and one after the last
/// line caught is named with its time.
#[test]
fn a_join_names_the_load_answered_after_the_last_line() {
    let at = |s: &str| {
        chrono::DateTime::parse_from_rfc3339(s)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    let before = FeedRow {
        feed_id: "tf-0000000000000001".into(),
        agent_id: "ag-0000000000000001".into(),
        instance: I01.into(),
        place: 1,
        began_at: at("2026-12-20T00:00:00Z"),
        last_n: 9,
        last_hash: Some("00".repeat(32)),
        last_body: Some("end".into()),
        last_at: Some(at("2026-12-20T00:01:00Z")),
        feed_bytes: 0,
        last_idle_next: Some(10),
        last_idle_at: Some(at("2026-12-20T00:02:00Z")),
        joined: None,
        closed: false,
        own_dropped: None,
    };
    assert_eq!(join_said(&before, None, None), "No loss seen");
    let load = at("2026-12-20T00:03:00Z");
    assert_eq!(
        join_said(&before, Some(load), Some(load)),
        "at least the run a load answered at 2026-12-20 00:03:00 UTC opened"
    );
    let past = FeedRow {
        last_idle_next: Some(12),
        ..before.clone()
    };
    assert_eq!(
        join_said(&past, None, Some(load)),
        format!(
            "lines 10 to 11 of instance {I01} were not caught; at least the run a load answered at 2026-12-20 00:03:00 UTC opened"
        )
    );
    let open = FeedRow {
        last_body: Some("event".into()),
        ..before
    };
    assert_eq!(join_said(&open, None, None), "an unknown number of lines");
}

/// Append `bytes` to the file at `path`.
fn append(path: &Path, bytes: &[u8]) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap()
        .write_all(bytes)
        .unwrap();
}

/// **At the server's start, the lines synced past the catalog are kept
/// where they continue it** (Spec 7.11): an `end` past the run's row, a
/// `run` and an event in a run's file no row names, are named; that file,
/// which also holds a line past a skip, is set aside whole, its partial last
/// line with it; the next line asked is the one after the highest named.
///
/// Perturbation: in `Catch::open_inner`, skip taking the lines read again
/// (the `catch.line` call). The feed's row then stays at line 3, and the
/// wait for line 6 fails.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
#[tokio::test]
async fn at_start_the_lines_synced_past_the_catalog_are_named_and_the_rest_cut() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            END.into(),
            RUN.into(),
            event(2),
            event(3),
            event(4),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().take(3).enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    let row = rig.feed().await;
    // A crash after the sync and before the catalog: line 4 in the run's
    // file, lines 5 and 6 in a run's file no row names, then line 8 past a
    // skip, and line 7 as a partial last line.
    append(
        &rig.file(&row.feed_id, "run-2.ndjson"),
        &with_newlines(&lines[3..4]),
    );
    let five = rig.file(&row.feed_id, "run-5.ndjson");
    append(&five, &with_newlines(&lines[4..6]));
    append(&five, &with_newlines(&lines[7..8]));
    // Line 7 whole and continuing the chain, with no newline after it.
    append(&five, &lines[6]);
    let (alerts, _tasks) = crate::alerting::Alerts::start(rig.lab.store.clone(), None);
    let windows = crate::traceview::TraceViews::new();
    let catch = Catch::open_with(
        rig.lab.store.clone(),
        Config {
            dir: rig.dir.path().to_owned(),
            agent_bytes: super::catch::AGENT_BYTES,
            total_bytes: 1 << 30,
        },
        alerts,
        windows.clone(),
        Duration::from_millis(200),
        Duration::from_millis(300),
    )
    .await
    .unwrap();
    rig.wait_feed("line 6 named", |r| r.last_n == 6).await;
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap(),
        with_newlines(&lines[1..4])
    );
    assert_eq!(std::fs::read(&five).unwrap(), with_newlines(&lines[4..6]));
    let mut held = with_newlines(&lines[4..6]);
    held.extend(with_newlines(&lines[7..8]));
    held.extend_from_slice(&lines[6]);
    assert_eq!(
        aside(&rig, &row.feed_id),
        [("run-5.ndjson".to_owned(), held)]
    );
    let runs = rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap();
    assert_eq!(
        runs.iter()
            .map(|r| (r.run_n, r.last_n, r.end_reason.as_deref()))
            .collect::<Vec<_>>(),
        vec![(2, 4, Some("closed")), (5, 6, None)]
    );
    // The writer names the line in the row first and in memory after it, so
    // the row alone does not say that `next` knows it.
    let until = tokio::time::Instant::now() + SOON;
    loop {
        match catch.next(&rig.karl.id).await.unwrap() {
            ToClient::FeedNext { instance, next } => {
                assert_eq!(instance.as_deref(), Some(I01));
                if next == 6 {
                    break;
                }
                assert!(
                    tokio::time::Instant::now() < until,
                    "the next line stayed {next}"
                );
            }
            other => panic!("expected the feed's next line, got {other:?}"),
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let window = windows.snapshot(rig.karl.id.as_str()).unwrap();
    assert!(
        window.iter().any(|e| e.replayed && e.seq == 2),
        "{window:?}"
    );
}

/// **A listener whose catch is not open sends no `feed_next`, and says the
/// trace is not caught** (Spec 7.11): the log and the agent's alerts. The
/// server always keeps a trace store, its default where the config names
/// none, and opens its catch before its doors accept, so this is a listener
/// a test starts with no catch.
#[tokio::test]
async fn a_listener_whose_catch_is_not_open_sends_no_next_line_and_says_so() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = lab.connect(&karl.admin).await;
    fake.send(hello("karl")).await;
    assert!(matches!(
        fake.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    fake.send(FromClient::FeedAsk).await;
    assert!(fake.recv().await.is_none(), "no next line");
    let said = alert(&lab, &karl.id, "catch not open").await;
    assert!(
        said.is_some_and(|s| s.contains("the agent's trace is not caught")),
        "no alert"
    );
}

/// **The catch is open before a door accepts** (Spec 7.11): an admin-con
/// that dials while the start is still opening the catch waits at its door,
/// and once the doors accept it is served its hello's answer and the feed's
/// next line, and no alert says the catch is not open.
///
/// **The catch is held on the test's own signal**, inside what the start
/// runs before its first accept, and stays held until the test has seen
/// the hello go unanswered for the suite's bound on a frame that comes
/// (`SOON`). So the two orders part while the catch is held, whatever the
/// machine's load: doors that accept first answer the hello under the
/// hold, by the bound every test of a frame's arrival stands on, and doors
/// that accept after it cannot answer before the release, however long the
/// hold lasts.
///
/// Perturbation: in `Listener::start_opening`, run `before_accept` last,
/// once the accepts and the lock's monitor are spawned, the order the
/// server's start had. The connection is then admitted while the catch is
/// held, and the test fails "the hello was answered while the catch was
/// held, before a door should accept" (measured 2026-12-24). Run only after
/// the accepts and before the monitor, the test passes, since a hello's
/// admission waits for the monitor's proof of the store's lock.
///
/// conforms: web-the-catch-is-open-before-a-door-accepts
#[tokio::test]
async fn an_admin_con_that_dials_while_the_catch_opens_is_served_its_next_line() {
    let Some(mut lab) = Lab::open().await else {
        return;
    };
    let karl = lab.register("karl").await;
    lab.listener.stop().await;
    let dir = crate::test_dir::tempdir().unwrap();
    let cfg = Config {
        dir: dir.path().to_owned(),
        agent_bytes: super::catch::AGENT_BYTES,
        total_bytes: super::catch::TOTAL_BYTES,
    };
    let (bound, at) = tokio::sync::oneshot::channel();
    let (open, opened) = tokio::sync::oneshot::channel::<()>();
    let starting = super::listener::Listener::start_opening(
        lab.store.clone(),
        &lab.authority,
        "127.0.0.1:0",
        None,
        super::tests::SILENCE,
        None,
        lab.models(),
        |listener| async move {
            bound.send(listener.address()).unwrap();
            opened.await.unwrap();
            listener.catch_into(cfg).await
        },
    );
    let dialing = async {
        let address = at.await.unwrap();
        let greeting = async {
            let mut fake = Fake::try_connect(address, lab.authority.certificate_pem(), &karl.admin)
                .await
                .expect("the handshake completes once the doors accept");
            fake.send(hello("karl")).await;
            let answer = fake.recv().await;
            (answer, fake)
        };
        tokio::pin!(greeting);
        // **Held until the hello has gone unanswered for `SOON`**, the
        // bound by which a frame that comes has come: doors that had
        // accepted the dial answer its hello within it, and the release
        // comes only after, on this signal and no clock of the start's.
        let held = tokio::time::timeout(SOON, &mut greeting).await;
        let answered_while_held = held.is_ok();
        open.send(()).unwrap();
        let (answer, mut fake) = match held {
            Ok(greeted) => greeted,
            Err(_) => greeting.await,
        };
        let next = fake.recv().await;
        (answered_while_held, answer, next, fake)
    };
    let (listener, (answered_while_held, answer, next, _fake)) = tokio::join!(starting, dialing);
    lab.listener = listener.expect("the listener starts with its catch open");
    assert!(
        !answered_while_held,
        "the hello was answered while the catch was held, before a door should accept: {answer:?}"
    );
    assert!(
        matches!(answer, Some(ToClient::HelloAnswer { .. })),
        "the hello's answer, once the catch is open: {answer:?}"
    );
    assert!(
        matches!(
            next,
            Some(ToClient::FeedNext {
                instance: None,
                next: 1
            })
        ),
        "the feed's next line, served as the doors accept: {next:?}"
    );
    // An alert raised at the hello would have landed by now.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let alerts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM alert WHERE agent_id = $1 AND subject = 'catch not open'",
    )
    .bind(karl.id.as_str())
    .fetch_one(&lab.store.pool)
    .await
    .unwrap();
    assert_eq!(alerts, 0, "no alert says the catch is not open");
}

/// **Catalog rows and break rows are never removed** (Spec 7.11, migration
/// `0080`): a delete or a truncate of any is refused, and a break is never
/// changed.
#[tokio::test]
async fn the_catalog_keeps_its_rows() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into()]);
    rig.instance(I01).await;
    rig.send(I01, 1, &lines[0]).await;
    rig.send(I01, 2, &line(2, ZEROS, RUN)).await;
    rig.stored(I01, 2).await;
    for statement in [
        "DELETE FROM trace.break",
        "UPDATE trace.break SET said = 'x'",
        "TRUNCATE trace.break",
        "DELETE FROM trace.run",
        "TRUNCATE trace.run CASCADE",
        "DELETE FROM trace.feed",
        "TRUNCATE trace.feed CASCADE",
    ] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&rig.lab.store.pool)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("the trace catalog keeps its rows"),
            "{statement}: {refused}"
        );
    }
}

/// **A commit written again keeps its breaks once** (Spec 7.11): a
/// commit whose answer was lost after the database committed it is cut
/// back and written again, and its rows are the same rows, not twice.
///
/// Perturbation: in migration `0080`, drop the unique key on a break. The
/// second commit then adds its break again, and the breaks are two.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn a_commit_written_again_keeps_its_breaks_once() {
    let Some(rig) = rig().await else { return };
    let store = &rig.lab.store;
    let id = store.mint_key("tf").await.unwrap();
    let (row, _, _) = store.open_feed(&id, &rig.karl.id, I01).await.unwrap();
    let commit = crate::store::catch::Commit {
        points: Vec::new(),
        last: Some((1, "a".repeat(64), "feed".to_owned(), chrono::Utc::now())),
        feed_bytes: Some(10),
        runs: Vec::new(),
        breaks: vec![
            BreakRow {
                n: 1,
                kind: "chain",
                said: "line 1 does not follow line 0".to_owned(),
                bytes: None,
                sha256: None,
            },
            BreakRow {
                n: 1,
                kind: "twice",
                said: "line 1 came twice with different bytes".to_owned(),
                bytes: Some(3),
                sha256: Some("b".repeat(64)),
            },
        ],
        idle: None,
    };
    store.commit_catch(&row.feed_id, &commit).await.unwrap();
    store.commit_catch(&row.feed_id, &commit).await.unwrap();
    let breaks = store.breaks_of_feed(&row.feed_id).await.unwrap();
    assert_eq!(
        breaks.iter().map(|b| (b.n, b.kind)).collect::<Vec<_>>(),
        [(1, "chain"), (1, "twice")]
    );
    // Another digest at the same line is another break.
    let other = crate::store::catch::Commit {
        breaks: vec![BreakRow {
            sha256: Some("c".repeat(64)),
            ..commit.breaks[1].clone()
        }],
        ..commit.clone()
    };
    store.commit_catch(&row.feed_id, &other).await.unwrap();
    assert_eq!(store.breaks_of_feed(&row.feed_id).await.unwrap().len(), 3);
}

/// **The trace store is checked at the server's start** (Spec 7.11): named
/// or its default, a relative path, a file and a directory the server
/// cannot create a file in are refused; a directory it can is taken.
#[test]
fn the_trace_store_is_checked_at_start() {
    let dir = crate::test_dir::tempdir().unwrap();
    let why = Config::configured(Path::new("relative"), 1, 1)
        .unwrap_err()
        .to_string();
    assert!(why.contains("not an absolute path"), "{why}");
    let file = dir.path().join("a-file");
    std::fs::write(&file, b"").unwrap();
    let why = Config::configured(&file, 1, 1).unwrap_err().to_string();
    assert!(why.contains("not a directory"), "{why}");
    let shut = dir.path().join("shut");
    std::fs::create_dir(&shut).unwrap();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o500)).unwrap();
    let why = Config::configured(&shut, 1, 1).unwrap_err().to_string();
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(why.contains("cannot create a file"), "{why}");
    let cfg = Config::configured(dir.path(), 5, 9).unwrap();
    assert_eq!(
        (cfg.dir.as_path(), cfg.agent_bytes, cfg.total_bytes),
        (dir.path(), 5, 9)
    );
    assert_eq!(
        std::fs::read_dir(dir.path()).unwrap().count(),
        2,
        "the probe removed"
    );
}

/// **End to end, admin-con reports `taken` for what the catch stored**
/// (Spec 7.11, 8): admin-con at version 11 against the fake service serving
/// the I01 row's recorded lines, the real listener and its catch. The lines
/// are written as the service sent them, the chain holds with no break, and
/// the service hears `taken` for the highest line once the catalog names it.
#[tokio::test]
async fn admin_con_reports_taken_for_what_the_catch_stored() {
    use super::admin_con_tests::installed;
    use weaver_connectors::link::admin_con_rig::{Running, config};
    let Some(lab) = Lab::open().await else { return };
    let store = crate::test_dir::tempdir().unwrap();
    lab.listener
        .catch_into(Config {
            dir: store.path().to_owned(),
            agent_bytes: super::catch::AGENT_BYTES,
            total_bytes: super::catch::TOTAL_BYTES,
        })
        .await
        .unwrap();
    let fake = super::fake_service::FakeService::start(&["show"], "idle");
    // The drain before the opening's `show` waits for an `idle`: one each
    // 200 ms, not the fake's 5 s.
    fake.with(|s| {
        s.speaks = 11;
        s.feed_idle = Duration::from_millis(200);
    });
    let served = super::fake_feed::load("I01-event_bytes_verbatim.ndjson").served("c2");
    let want: Vec<Vec<u8>> = served.lines.clone();
    fake.with(|s| s.feeds.push_back(served));
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &fake.socket, out.path(), None).await;
    let invoker = std::sync::Arc::new(super::service_invoker::ServiceInvoker::new(
        &fake.socket,
        "karl",
        super::admin_con::VERB_BOUND,
    ));
    let con = Running::start(config(&path), invoker);
    let taken = format!("{{\"taken\":{{\"n\":{}}}}}", want.len());
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let heard: Vec<String> = fake.with(|s| {
            s.feed_heard
                .iter()
                .map(|(_, l)| String::from_utf8_lossy(l).trim_end().to_owned())
                .collect()
        });
        if heard.contains(&taken) {
            break;
        }
        if tokio::time::Instant::now() >= until {
            let row = lab.store.latest_feed(&id).await.unwrap();
            panic!("the service never heard {taken}: {heard:?}; the feed {row:?}");
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let row = lab.store.latest_feed(&id).await.unwrap().unwrap();
    assert_eq!(
        (row.instance.as_str(), row.last_n),
        (I01, want.len() as u64)
    );
    assert!(
        lab.store
            .breaks_of_feed(&row.feed_id)
            .await
            .unwrap()
            .is_empty()
    );
    // Every line held once, as the service sent it with its newline.
    let mut held: Vec<Vec<u8>> = Vec::new();
    for entry in std::fs::read_dir(store.path().join(&row.agent_id).join(&row.feed_id)).unwrap() {
        let bytes = std::fs::read(entry.unwrap().path()).unwrap();
        assert!(bytes.ends_with(b"\n"));
        held.extend(bytes.split_inclusive(|b| *b == b'\n').map(<[u8]>::to_vec));
    }
    held.sort();
    let mut sent = want.clone();
    sent.sort();
    assert_eq!(held, sent);
    con.stop().await;
}

/// **After an admin-con restart, lines stored and not taken are taken**
/// (Spec 7.11): the catch stores the lines while no admin-con stands, so no
/// `taken` went; the new admin-con keeps nothing of the old one's, and
/// `feed_next` names the highest line stored, so the new connection
/// carries it again, the same bytes and no break, and the service hears
/// `taken` for it. The second connection serves no line past it, as a held
/// agent writes nothing new.
///
/// Perturbation: in `Catch::next`, name the line after the highest stored.
/// The second connection then asks from 5, past line 4, which a service
/// would then never send again, and the check of its `from` fails (the
/// fake serves its lines whatever `from` asks, so the `from` is what this
/// test checks).
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
#[tokio::test]
async fn after_an_admin_con_restart_the_lines_stored_and_not_taken_are_taken() {
    use super::admin_con_tests::installed;
    use std::os::unix::fs::PermissionsExt;
    use weaver_connectors::link::admin_con_rig::{Running, config};
    let Some(lab) = Lab::open().await else { return };
    let store = crate::test_dir::tempdir().unwrap();
    lab.listener
        .catch_into_with(
            Config {
                dir: store.path().to_owned(),
                agent_bytes: super::catch::AGENT_BYTES,
                total_bytes: super::catch::TOTAL_BYTES,
            },
            Duration::from_millis(200),
            Duration::from_millis(300),
        )
        .await
        .unwrap();
    let fake = super::fake_service::FakeService::start(&["show"], "idle");
    fake.with(|s| {
        s.speaks = 11;
        s.feed_idle = Duration::from_millis(200);
    });
    let served = super::fake_feed::load("I01-event_bytes_verbatim.ndjson").served("c2");
    let want: Vec<Vec<u8>> = served.lines.clone();
    let last = want.len() as u64;
    let again = super::fake_feed::Served {
        open: served.open.clone(),
        lines: vec![want.last().unwrap().clone()],
        closes: false,
    };
    fake.with(|s| s.feeds.extend([served, again]));
    // The store refuses writes, so the lines wait in memory and nothing is
    // acknowledged while the first admin-con stands.
    std::fs::set_permissions(store.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    let out = crate::test_dir::tempdir().unwrap();
    let (id, path) = installed(&lab, &fake.socket, out.path(), None).await;
    let invoker = || {
        std::sync::Arc::new(super::service_invoker::ServiceInvoker::new(
            &fake.socket,
            "karl",
            super::admin_con::VERB_BOUND,
        ))
    };
    let first = Running::start(config(&path), invoker());
    assert!(
        alert(&lab, &id, "trace store refuses writes")
            .await
            .is_some(),
        "no alert of the refusing store"
    );
    first.stop().await;
    lab.wait_for(&id, "admin-con gone", |a| !a.admin.connected)
        .await;
    // The store mends with no admin-con standing: the lines are stored, and
    // no `taken` can go.
    std::fs::set_permissions(store.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let until = tokio::time::Instant::now() + SOON;
    while lab
        .store
        .latest_feed(&id)
        .await
        .unwrap()
        .is_none_or(|row| row.last_n < last)
    {
        assert!(
            tokio::time::Instant::now() < until,
            "the lines were never stored"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let taken = format!("{{\"taken\":{{\"n\":{last}}}}}");
    let heard = |conn: u64| -> Vec<String> {
        fake.with(|s| {
            s.feed_heard
                .iter()
                .filter(|(c, _)| *c == conn)
                .map(|(_, l)| String::from_utf8_lossy(l).trim_end().to_owned())
                .collect()
        })
    };
    assert!(!heard(1).contains(&taken), "{:?}", heard(1));
    let second = Running::start(config(&path), invoker());
    let until = tokio::time::Instant::now() + SOON;
    while !heard(2).contains(&taken) {
        assert!(
            tokio::time::Instant::now() < until,
            "the service never heard {taken} on the second connection: {:?}",
            heard(2)
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(heard(2)[0], format!("{{\"from\":{{\"n\":{last}}}}}"));
    let row = lab.store.latest_feed(&id).await.unwrap().unwrap();
    assert!(
        lab.store
            .breaks_of_feed(&row.feed_id)
            .await
            .unwrap()
            .is_empty()
    );
    second.stop().await;
}

/// Frames from a channel until one matches, within `SOON`.
async fn recv_until(
    rx: &mut tokio::sync::mpsc::Receiver<ToClient>,
    what: &str,
    want: impl Fn(&ToClient) -> bool,
) -> ToClient {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        match tokio::time::timeout_at(until, rx.recv()).await {
            Ok(Some(frame)) if want(&frame) => return frame,
            Ok(Some(_)) => {}
            Ok(None) => panic!("the channel closed before {what}"),
            Err(_) => panic!("never {what}"),
        }
    }
}

/// **A line carried again at the highest stored is compared by its
/// digest, never by reading its file** (Spec 7.11): `feed_next` names that
/// line, so every reconnection sends it, and a run's file can be
/// gigabytes. A line below it is read from its file a line at a time.
///
/// The run's file is extended to 1 GiB, and its copy of line 4 is changed:
/// line 4 sent again, the same bytes, is no break, since its digest is the
/// one stored; line 3, read from the file, is no break the same bytes and
/// a break with others.
///
/// Perturbation: in `Catch::line`, compare the line at the highest stored
/// by its file. The changed copy then makes line 4 a break.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn a_line_at_the_highest_stored_is_compared_by_its_digest() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 4).await;
    let row = rig.feed().await;
    let run = rig.file(&row.feed_id, "run-2.ndjson");
    // Line 4's copy changed in place, then a gigabyte, sparse, past it.
    let mut held = std::fs::read(&run).unwrap();
    let at = held.len() - lines[3].len() - 1;
    held[at + 20] ^= 0x01;
    std::fs::write(&run, &held).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&run)
        .unwrap()
        .set_len(1 << 30)
        .unwrap();
    rig.send(I01, 4, &lines[3]).await;
    rig.send(I01, 3, &lines[2]).await;
    let mut other = lines[2].clone();
    let last = other.len() - 2;
    other[last] = b'9';
    rig.send(I01, 3, &other).await;
    let until = tokio::time::Instant::now() + SOON;
    while rig.breaks(&row.feed_id).await.is_empty() {
        assert!(tokio::time::Instant::now() < until, "no break kept");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        rig.breaks(&row.feed_id)
            .await
            .iter()
            .map(|b| (b.n, b.kind))
            .collect::<Vec<_>>(),
        [(3, "twice")]
    );
}

/// **An opening whose answer was lost is answered again** (Spec 7.11):
/// the writer tries again and finds its own feed the latest, and the store
/// answers that feed, with the runs its opening closed, never a refusal
/// that would hold the catch for good.
///
/// Perturbation: in `Store::open_feed`, drop the answer of an opening
/// already committed. The second opening then inserts the feed again and
/// is refused.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
#[tokio::test]
async fn an_opening_whose_answer_was_lost_is_answered_again() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into()]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 2).await;
    let store = &rig.lab.store;
    let id = store.mint_key("tf").await.unwrap();
    let first = store.open_feed(&id, &rig.karl.id, I02).await.unwrap();
    let again = store.open_feed(&id, &rig.karl.id, I02).await.unwrap();
    assert_eq!(first, again);
    assert_eq!(first.1, [(2, true)]);
    assert!(
        store.open_feed(&id, &rig.karl.id, I03).await.is_err(),
        "the same feed of another instance"
    );
}

/// **A file is cut back to what was committed before anything is
/// appended to it** (Spec 7.11): where the cut after a failed commit fails
/// too, the next write finds the file's length and cuts it first, so no
/// line stands beside its own earlier copy.
///
/// The commit is refused by a trigger on this feed's row and the run's
/// file is made read only, so the cut back fails; both are then undone.
///
/// Perturbation: in `link::catch::write`, drop the check of the file's
/// length before it is written. Line 4 is then in the run's file twice.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
#[tokio::test]
async fn a_cut_back_that_failed_is_cut_again_before_a_write() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().take(3).enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    let row = rig.feed().await;
    let run = rig.file(&row.feed_id, "run-2.ndjson");
    let refuse = format!("refuse_{}", &row.feed_id[3..]);
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE FUNCTION {refuse}() RETURNS trigger AS $$ BEGIN \
         IF NEW.feed_id = '{id}' THEN RAISE EXCEPTION 'refused for the test'; END IF; \
         RETURN NEW; END $$ LANGUAGE plpgsql; \
         CREATE TRIGGER {refuse} BEFORE UPDATE ON trace.feed \
         FOR EACH ROW EXECUTE FUNCTION {refuse}();",
        id = row.feed_id
    )))
    .execute(&rig.lab.store.pool)
    .await
    .unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o400)).unwrap();
    rig.send(I01, 4, &lines[3]).await;
    assert!(
        alert(&rig.lab, &rig.karl.id, "trace store refuses writes")
            .await
            .is_some(),
        "no alert of the refused commit"
    );
    // The run's file holds line 4, which no commit names, and cannot be
    // cut while it is read only.
    let until = tokio::time::Instant::now() + SOON;
    while std::fs::metadata(&run).unwrap().len() < with_newlines(&lines[1..4]).len() as u64 {
        assert!(tokio::time::Instant::now() < until, "line 4 never written");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    // The trigger first: while the file stays read only no try writes, so
    // the first try after both commits.
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP TRIGGER {refuse} ON trace.feed; DROP FUNCTION {refuse}();"
    )))
    .execute(&rig.lab.store.pool)
    .await
    .unwrap();
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o600)).unwrap();
    rig.stored(I01, 4).await;
    assert_eq!(std::fs::read(&run).unwrap(), with_newlines(&lines[1..4]));
}

/// **At the server's start, what the catalog names and the store no
/// longer holds is a break and an alert** (Spec 7.11): a run's file
/// shorter than its row where another file still holds the catalog's last
/// line, so nothing sets the feed back, and a feed's folder gone, each
/// kept as a `lost` break, marked and raised, never skipped. **A loss is
/// said once**: a second start finds both again and marks nothing.
///
/// Perturbation: in `Catch::open_inner`, skip the check of a file's length
/// against its row. The short run's file then has no break. Mark and raise
/// a loss already kept: the second start's window then holds its mark.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_file_short_of_its_row_and_a_folder_gone_are_lost_and_said() {
    let Some(mut rig) = rig().await else { return };
    // Line 5, after the run's end, is in the feed's own file.
    let lines = chain(
        1,
        ZEROS,
        &[feed(I01), RUN.into(), event(1), END.into(), event(2)],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 5).await;
    let karl = rig.feed().await;
    let lena = rig.lab.register("lena").await;
    let (mut other, _) = feed_connection(&rig.lab, &lena).await;
    other
        .send(FromClient::FeedInstance {
            instance: I02.into(),
        })
        .await;
    let first = line(1, ZEROS, &feed(I02));
    for frame in super::feed_door::parts(I02, 1, 1, &first) {
        other.send(frame).await;
    }
    loop {
        match other.recv().await {
            Some(ToClient::FeedStored { n: 1, .. }) => break,
            Some(_) => {}
            None => panic!("lena's line 1 was never stored"),
        }
    }
    let lena_row = rig.lab.store.latest_feed(&lena.id).await.unwrap().unwrap();
    // Line 3 cut from karl's run, and lena's folder gone.
    let run = rig.file(&karl.feed_id, "run-2.ndjson");
    let short = with_newlines(&lines[1..2]).len() as u64;
    std::fs::OpenOptions::new()
        .write(true)
        .open(&run)
        .unwrap()
        .set_len(short)
        .unwrap();
    std::fs::remove_dir_all(
        rig.dir
            .path()
            .join(&lena_row.agent_id)
            .join(&lena_row.feed_id),
    )
    .unwrap();
    let start = |windows: crate::traceview::TraceViews| {
        let store = rig.lab.store.clone();
        let dir = rig.dir.path().to_owned();
        async move {
            let (alerts, tasks) = crate::alerting::Alerts::start(store.clone(), None);
            let catch = Catch::open_with(
                store,
                Config {
                    dir,
                    agent_bytes: super::catch::AGENT_BYTES,
                    total_bytes: 1 << 30,
                },
                alerts,
                windows,
                Duration::from_millis(200),
                Duration::from_millis(300),
            )
            .await
            .unwrap();
            (catch, tasks)
        }
    };
    let _first = start(crate::traceview::TraceViews::new()).await;
    let full = with_newlines(&lines[1..4]).len() as u64;
    assert_eq!(
        rig.breaks(&karl.feed_id)
            .await
            .iter()
            .map(|b| (b.n, b.kind, b.said.clone()))
            .collect::<Vec<_>>(),
        [(
            2,
            "lost",
            format!(
                "the trace store's run-2.ndjson of feed {} holds {short} bytes where {full} were stored: what it held past them is lost",
                karl.feed_id
            )
        )]
    );
    assert_eq!(
        rig.breaks(&lena_row.feed_id)
            .await
            .iter()
            .map(|b| (b.n, b.kind, b.said.clone()))
            .collect::<Vec<_>>(),
        [(
            1,
            "lost",
            format!(
                "the trace store holds no folder for feed {}: every line it stored, through line 1, is lost",
                lena_row.feed_id
            )
        )]
    );
    for agent in [&rig.karl.id, &lena.id] {
        assert!(
            alert(&rig.lab, agent, "trace store lost lines")
                .await
                .is_some(),
            "no alert of the loss for {agent}"
        );
    }
    assert_eq!(rig.feed().await.last_n, 5, "karl's feed is not set back");
    let windows = crate::traceview::TraceViews::new();
    let _second = start(windows.clone()).await;
    for agent in [&rig.karl.id, &lena.id] {
        let marks: Vec<String> = windows
            .snapshot(agent.as_str())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| e.mark)
            .collect();
        assert!(marks.is_empty(), "the loss was said again: {marks:?}");
    }
    assert_eq!(rig.breaks(&karl.feed_id).await.len(), 1);
}

/// **A line's values the catalog cannot hold never block the catch**
/// (Spec 7.11): a body's name past 64 characters, a malformed line's
/// digest text of any length, a count past `BIGINT`, and an `idle` naming a
/// number past it or naming 0 are bounded or dropped before the database,
/// so every commit goes through.
///
/// Perturbation: in `Catch::line`, keep a body's name whatever its length.
/// The last line's commit is then refused at every try, and line 5 is
/// never stored. In the malformed line's sentence, name the service's
/// digest text whatever it is: the sentence passes the catalog's bound,
/// and line 3 is never stored. In `Catch::idle`, take an `idle` past the
/// catalog's numbers, or one naming 0: line 6 is never stored.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
#[tokio::test]
async fn a_value_the_catalog_cannot_hold_never_blocks_the_catch() {
    let Some(mut rig) = rig().await else { return };
    let big = u64::MAX;
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            format!(
                r#""run":{{"started":"2026-12-20T00:00:00Z","on_full":"mark_gap","buffer":{big}}}"#
            ),
            format!(
                r#""malformed":{{"bytes":{big},"sha256":"{}"}}"#,
                "z".repeat(2000)
            ),
            format!(r#""gap":{{"lines":1,"bytes":{big}}}"#),
            format!(r#""{}":{{}}"#, "b".repeat(100)),
            event(1),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().take(3).enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    for (i, bytes) in lines.iter().enumerate().skip(3).take(2) {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 5).await;
    let row = rig.feed().await;
    assert_eq!(row.last_body.as_deref(), Some("unnamed"));
    for next in [big, 0] {
        rig.fake
            .send(FromClient::FeedIdle {
                instance: I01.into(),
                conn: 1,
                next,
            })
            .await;
    }
    rig.send(I01, 6, &lines[5]).await;
    rig.stored(I01, 6).await;
    let breaks = rig.breaks(&row.feed_id).await;
    assert_eq!(
        breaks
            .iter()
            .map(|b| (b.n, b.kind, b.bytes, b.sha256.is_some()))
            .collect::<Vec<_>>(),
        [(3, "malformed", None, false), (4, "gap", None, false)]
    );
    assert!(
        breaks[0].said.ends_with("its digest is not named"),
        "{}",
        breaks[0].said
    );
    let runs = rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap();
    assert_eq!(runs[0].buffer, None);
}

/// **A frame not sent is sent again** (Spec 7.11): where the connection's
/// channel stays full past the send bound, the ask again of a full catch
/// whose room has returned is left unasked and asked at the writer's next
/// pass, and the `feed_stored` is sent again, so neither is lost.
///
/// Perturbation: in `Catch::owe`, leave the ask's hole marked asked. The
/// ask again then never comes.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_frame_not_sent_is_sent_again() {
    let Some(mut rig) = rig_with(600).await else {
        return;
    };
    let mut bodies = vec![feed(I01), RUN.into()];
    bodies.extend((1..=6).map(event));
    let lines = chain(1, ZEROS, &bodies);
    let mut held = 0;
    let mut first_dropped = None;
    for (i, l) in lines.iter().enumerate() {
        if held > 0 && held + l.len() > 600 {
            first_dropped = Some(i as u64 + 1);
            break;
        }
        held += l.len();
    }
    let first_dropped = first_dropped.expect("the lines pass the bound");
    std::fs::set_permissions(rig.dir.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
    rig.instance(I01).await;
    rig.wait_feed("the feed's row", |_| true).await;
    // The catch's frames go to a channel of one, kept full.
    let (tx, mut rx) = tokio::sync::mpsc::channel(1);
    tx.try_send(ToClient::Accepted).unwrap();
    let catch = rig.lab.listener.catch().unwrap();
    catch.instance(&rig.karl.id, I01, tx.clone()).await.unwrap();
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    assert!(
        alert(&rig.lab, &rig.karl.id, "trace catch full")
            .await
            .is_some(),
        "no alert of the full catch"
    );
    std::fs::set_permissions(rig.dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    rig.wait_feed("the lines stored", |r| r.last_n == first_dropped - 1)
        .await;
    // Both frames waited past the bound (the rig's, 200 ms) with the
    // channel full.
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(matches!(rx.recv().await, Some(ToClient::Accepted)));
    let ask = recv_until(&mut rx, "the ask again", |f| {
        matches!(f, ToClient::FeedFrom { .. })
    })
    .await;
    assert!(
        matches!(ask, ToClient::FeedFrom { n, .. } if n == first_dropped),
        "{ask:?}"
    );
    drop(tx);
}

/// **A feed committed and then cut back is set back, not lost** (Spec
/// 7.11): a commit whose answer was lost leaves the files cut back and the
/// catalog ahead of them, and a crash before the retry meets them at the
/// start. None of the lines past what the files hold was acknowledged, so
/// the catalog is set back to them, no break is kept, `feed_next` names the
/// line they hold, and the service's lines carried again are kept once.
///
/// Lines 4 to 6 (run 2's `end`, run 5 and its event) are cut from their
/// files, as after the lost answer; run 5's row stands, read as not yet
/// caught.
///
/// Perturbation: in `Catch::open_inner`, never set a feed back. The start
/// then keeps two `lost` breaks.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_feed_committed_and_cut_back_is_set_back_and_carried_again() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            END.into(),
            RUN.into(),
            event(2),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 6).await;
    let row = rig.feed().await;
    let two = rig.file(&row.feed_id, "run-2.ndjson");
    let five = rig.file(&row.feed_id, "run-5.ndjson");
    for (path, len) in [(&two, with_newlines(&lines[1..3]).len() as u64), (&five, 0)] {
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .unwrap()
            .set_len(len)
            .unwrap();
    }
    let (alerts, _tasks) = crate::alerting::Alerts::start(rig.lab.store.clone(), None);
    let catch = Catch::open_with(
        rig.lab.store.clone(),
        Config {
            dir: rig.dir.path().to_owned(),
            agent_bytes: super::catch::AGENT_BYTES,
            total_bytes: 1 << 30,
        },
        alerts,
        crate::traceview::TraceViews::new(),
        Duration::from_millis(200),
        Duration::from_millis(300),
    )
    .await
    .unwrap();
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    let set = rig.feed().await;
    assert_eq!(
        (set.last_n, set.last_hash.as_deref(), set.feed_bytes),
        (
            3,
            Some(sha256_hex(&lines[2]).as_str()),
            with_newlines(&lines[..1]).len() as u64
        )
    );
    let runs = |rows: Vec<crate::store::catch::RunRow>| {
        rows.iter()
            .map(|r| (r.run_n, r.last_n, r.end_reason.clone(), r.file_bytes))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        runs(rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap()),
        [
            (2, 3, None, with_newlines(&lines[1..3]).len() as u64),
            (5, 5, None, 0)
        ]
    );
    match catch.next(&rig.karl.id).await.unwrap() {
        ToClient::FeedNext { instance, next } => {
            assert_eq!((instance.as_deref(), next), (Some(I01), 3))
        }
        other => panic!("expected the feed's next line, got {other:?}"),
    }
    // The service carries line 3 again and the lines past it.
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx).await.unwrap();
    for (i, bytes) in lines.iter().enumerate().skip(2) {
        catch
            .line(&rig.karl.id, I01, i as u64 + 1, bytes.clone())
            .await
            .unwrap();
    }
    rig.wait_feed("line 6 stored again", |r| r.last_n == 6)
        .await;
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..4]));
    assert_eq!(std::fs::read(&five).unwrap(), with_newlines(&lines[4..6]));
    let ended = with_newlines(&lines[1..4]).len() as u64;
    let open = with_newlines(&lines[4..6]).len() as u64;
    assert_eq!(
        runs(rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap()),
        [(2, 4, Some("closed".to_owned()), ended), (5, 6, None, open)]
    );
}

/// **A run that the next `run` line closed is open again where the feed is
/// set back into it** (Spec 7.11), so its lines that come again go to its own
/// file and row, never to the feed's.
///
/// Run 2 has no `end`, and run 5's `run` line closed it. Lines 4 to 6 are cut
/// from their files, as after a commit whose answer was lost.
///
/// Perturbation: in `Catch::open_inner`, leave `closed` on the row of a run
/// set back. Line 4 then goes to the feed's own file.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_run_closed_by_the_next_and_set_back_into_is_open_again() {
    let bodies = [
        feed(I01),
        RUN.into(),
        event(1),
        event(2),
        RUN.into(),
        event(3),
    ];
    let lines = chain(1, ZEROS, &bodies);
    let Some(rig) = caught(&lines).await else {
        return;
    };
    let feed_id = rig.feed().await.feed_id;
    let two = rig.file(&feed_id, "run-2.ndjson");
    let five = rig.file(&feed_id, "run-5.ndjson");
    cut(&two, with_newlines(&lines[1..3]).len() as u64);
    cut(&five, 0);
    let runs = || async {
        let rows = rig.lab.store.runs_of_feed(&feed_id).await.unwrap();
        let row = |r: &crate::store::catch::RunRow| (r.run_n, r.last_n, r.closed);
        rows.iter().map(row).collect::<Vec<_>>()
    };
    assert_eq!(runs().await, [(2, 4, true), (5, 6, false)]);
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert_eq!(runs().await, [(2, 3, false), (5, 5, false)]);
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx).await.unwrap();
    for (i, bytes) in lines.iter().enumerate().skip(2) {
        catch
            .line(&rig.karl.id, I01, i as u64 + 1, bytes.clone())
            .await
            .unwrap();
    }
    rig.wait_feed("line 6 stored again", |r| r.last_n == 6)
        .await;
    assert!(rig.breaks(&feed_id).await.is_empty());
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..4]));
    assert_eq!(std::fs::read(&five).unwrap(), with_newlines(&lines[4..6]));
    assert_eq!(runs().await, [(2, 4, true), (5, 6, false)]);
}

/// A catch opened on the rig's store and folder, as at a server's start.
async fn start_on(
    rig: &Rig,
    windows: crate::traceview::TraceViews,
) -> anyhow::Result<(Catch, crate::alerting::AlertTasks)> {
    let (alerts, tasks) = crate::alerting::Alerts::start(rig.lab.store.clone(), None);
    let catch = Catch::open_with(
        rig.lab.store.clone(),
        Config {
            dir: rig.dir.path().to_owned(),
            agent_bytes: super::catch::AGENT_BYTES,
            total_bytes: 1 << 30,
        },
        alerts,
        windows,
        Duration::from_millis(200),
        Duration::from_millis(300),
    )
    .await?;
    Ok((catch, tasks))
}

fn cut(path: &Path, len: u64) {
    std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(len)
        .unwrap();
}

/// **A feed is set back only where every line missing is past the line
/// its files hold** (Spec 7.11): run 2 held lines 2 to 5 and keeps 2 and
/// 3, run 6 held 6 to 8 and keeps 6 and 7. The highest held is 7, but
/// lines 4 and 5 sit below it: acknowledged and freed, no `from` asks for
/// them, so both short files are lost and said, and the feed is not set
/// back.
///
/// Perturbation: in `recover_feed`, set a feed back whatever is missing.
/// The start then keeps no break, and the feed reads line 7.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_line_missing_below_the_highest_held_is_lost_and_nothing_set_back() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            event(2),
            END.into(),
            RUN.into(),
            event(3),
            event(4),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 8).await;
    let row = rig.feed().await;
    cut(
        &rig.file(&row.feed_id, "run-2.ndjson"),
        with_newlines(&lines[1..3]).len() as u64,
    );
    cut(
        &rig.file(&row.feed_id, "run-6.ndjson"),
        with_newlines(&lines[5..7]).len() as u64,
    );
    let _catch = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert_eq!(
        rig.breaks(&row.feed_id)
            .await
            .iter()
            .map(|b| (b.n, b.kind))
            .collect::<Vec<_>>(),
        [(2, "lost"), (6, "lost")]
    );
    assert_eq!(rig.feed().await.last_n, 8, "the feed is not set back");
}

/// **A file that does not end with a line of the feed is that agent's
/// loss, and the start goes on for every other agent** (Spec 7.11):
/// karl's run file, short of its row, holds bytes the catch never wrote;
/// lena's feed file holds a line synced past her catalog. The start keeps
/// karl's `lost` break and alert and names lena's line.
///
/// Perturbation: in `Catch::open_inner`, let a fault in a feed's files
/// stop the start. The catch then does not open.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_damaged_file_is_its_agents_loss_and_the_start_goes_on() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 4).await;
    let karl = rig.feed().await;
    let lena = rig.lab.register("lena").await;
    let (mut other, _) = feed_connection(&rig.lab, &lena).await;
    other
        .send(FromClient::FeedInstance {
            instance: I02.into(),
        })
        .await;
    let theirs = chain(1, ZEROS, &[feed(I02), event(1)]);
    for frame in super::feed_door::parts(I02, 1, 1, &theirs[0]) {
        other.send(frame).await;
    }
    loop {
        match other.recv().await {
            Some(ToClient::FeedStored { n: 1, .. }) => break,
            Some(_) => {}
            None => panic!("lena's line 1 was never stored"),
        }
    }
    let lena_row = rig.lab.store.latest_feed(&lena.id).await.unwrap().unwrap();
    std::fs::write(
        rig.file(&karl.feed_id, "run-2.ndjson"),
        b"bytes the catch never wrote\n",
    )
    .unwrap();
    append(
        &rig.dir
            .path()
            .join(&lena_row.agent_id)
            .join(&lena_row.feed_id)
            .join("feed.ndjson"),
        &with_newlines(&theirs[1..2]),
    );
    let _catch = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert_eq!(
        rig.breaks(&karl.feed_id)
            .await
            .iter()
            .map(|b| (b.n, b.kind, b.said.clone()))
            .collect::<Vec<_>>(),
        [(
            2,
            "lost",
            format!(
                "the trace store's run-2.ndjson of feed {} does not end with a line the catch wrote: it was not read at the server's start. Nothing of it was deleted, and no page shows what it holds past its last line stored",
                karl.feed_id
            )
        )]
    );
    assert!(
        alert(&rig.lab, &rig.karl.id, "trace store not read at the start")
            .await
            .is_some_and(|said| !said.contains("no longer holds them")),
        "no alert of karl's fault, or one that speaks of a loss"
    );
    let until = tokio::time::Instant::now() + SOON;
    while rig
        .lab
        .store
        .latest_feed(&lena.id)
        .await
        .unwrap()
        .unwrap()
        .last_n
        < 2
    {
        assert!(
            tokio::time::Instant::now() < until,
            "lena's line synced past the catalog was never named"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **A run past the line a feed was set back to, closed by the next
/// instance, says its lines were not caught** (Spec 7.11), never that its
/// `end` was not: its `run` line was not caught either.
///
/// Perturbation: in `Store::open_feed`, read every run it closes as
/// caught. The join then says run 5's `end` was not caught.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn a_run_past_a_feed_set_back_closed_by_a_new_instance_says_its_lines_not_caught() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            END.into(),
            RUN.into(),
            event(2),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 6).await;
    let row = rig.feed().await;
    cut(
        &rig.file(&row.feed_id, "run-2.ndjson"),
        with_newlines(&lines[1..3]).len() as u64,
    );
    cut(&rig.file(&row.feed_id, "run-5.ndjson"), 0);
    let windows = crate::traceview::TraceViews::new();
    let (catch, _tasks) = start_on(&rig, windows.clone()).await.unwrap();
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I02, tx).await.unwrap();
    let until = tokio::time::Instant::now() + SOON;
    let said = loop {
        let joined = windows
            .snapshot(rig.karl.id.as_str())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| e.mark)
            .find(|m| m.starts_with("a new instance"));
        if let Some(said) = joined {
            break said;
        }
        assert!(tokio::time::Instant::now() < until, "no join said");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(
        said.contains(
            "the earlier feed's run whose run line is line 2: the run's `end` was not caught"
        ),
        "{said}"
    );
    assert!(
        said.contains(
            "the earlier feed's run whose run line is line 5: the run's lines were not caught"
        ),
        "{said}"
    );
}

/// **The writer takes what the catalog names as committed, never a file's
/// own length** (Spec 7.11): karl's feed faults at the start (its own file
/// no longer ends with a line the catch wrote), so its run's file is not
/// cut back, and it holds line 4, synced and never acknowledged. When the
/// service carries line 4 again, the first append sets the file's bytes past
/// its row aside with an alert, then cuts it back to its row, and each line
/// stands in it once. **While they cannot be set aside nothing is cut or
/// written**: the folder `aside` takes no file at first.
///
/// Perturbation: in `link::catch::write`, take a file's own length as
/// committed at its first open. Line 4 is then in the run's file twice. Set
/// nothing aside there: no file stands in `aside`. Pass over a set-aside that
/// fails: line 4 is stored with nothing kept.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn a_feed_that_faulted_at_start_is_cut_back_to_its_rows_before_a_write() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().take(3).enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    let row = rig.feed().await;
    let run = rig.file(&row.feed_id, "run-2.ndjson");
    append(&run, &with_newlines(&lines[3..4]));
    std::fs::write(rig.file(&row.feed_id, "feed.ndjson"), b"x\n").unwrap();
    let aside = rig.file(&row.feed_id, "aside");
    std::fs::create_dir(&aside).unwrap();
    let held = ReadOnly::of(&aside);
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert_eq!(
        rig.breaks(&row.feed_id)
            .await
            .iter()
            .map(|b| (b.n, b.kind))
            .collect::<Vec<_>>(),
        [(1, "lost")],
        "the feed's own file faulted"
    );
    assert_eq!(
        std::fs::read(&run).unwrap(),
        with_newlines(&lines[1..4]),
        "the run's file is not cut at the start"
    );
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx).await.unwrap();
    for (i, bytes) in lines.iter().enumerate().skip(2) {
        catch
            .line(&rig.karl.id, I01, i as u64 + 1, bytes.clone())
            .await
            .unwrap();
    }
    assert!(
        alert(&rig.lab, &rig.karl.id, "trace store refuses writes")
            .await
            .is_some(),
        "the write went on"
    );
    assert_eq!(rig.feed().await.last_n, 3);
    drop(held);
    rig.wait_feed("line 4 stored", |r| r.last_n == 4).await;
    assert_eq!(std::fs::read(&run).unwrap(), with_newlines(&lines[1..4]));
    let kept: Vec<_> = std::fs::read_dir(&aside)
        .unwrap()
        .map(|f| std::fs::read(f.unwrap().path()).unwrap())
        .collect();
    assert_eq!(kept, [with_newlines(&lines[3..4])]);
    let subject = format!("trace store set lines aside: {}", row.feed_id);
    assert!(alert(&rig.lab, &rig.karl.id, &subject).await.is_some());
}

/// **A line that waits for a feed another has followed meets its own feed's
/// lengths** (Spec 7.11): the feed faulted at the start, its line 4 cannot be
/// written while `aside` takes no file, and a new instance opens the next feed
/// before it can. The run's file then keeps every line stored in it.
///
/// Perturbation: in `link::catch::write`, take 0 as the catalog's length. The
/// run's file is cut to nothing and holds line 4 alone.
///
/// conforms: web-the-catch-acknowledges-only-what-is-written-and-synced
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn a_line_that_waits_past_its_feed_is_written_after_the_lines_stored() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    let row = store_lines(&mut rig, &lines[..3]).await;
    let run = rig.file(&row.feed_id, "run-2.ndjson");
    append(&run, &with_newlines(&lines[3..4]));
    std::fs::write(rig.file(&row.feed_id, "feed.ndjson"), b"x\n").unwrap();
    let folder = rig.file(&row.feed_id, "aside");
    std::fs::create_dir(&folder).unwrap();
    let held = ReadOnly::of(&folder);
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx.clone()).await.unwrap();
    catch
        .line(&rig.karl.id, I01, 4, lines[3].clone())
        .await
        .unwrap();
    assert!(
        alert(&rig.lab, &rig.karl.id, "trace store refuses writes")
            .await
            .is_some(),
        "the write went on"
    );
    catch.instance(&rig.karl.id, I02, tx).await.unwrap();
    drop(held);
    rig.wait_feed("the next feed opened", |r| r.feed_id != row.feed_id)
        .await;
    assert_eq!(std::fs::read(&run).unwrap(), with_newlines(&lines[1..4]));
    assert_eq!(
        aside(&rig, &row.feed_id),
        [("run-2.ndjson".to_owned(), with_newlines(&lines[3..4]))]
    );
}

/// **A file that cannot be read at the start is said so**, never as
/// holding no bytes (Spec 7.11): the folder of karl's earlier feed is shut,
/// so its files' lengths cannot be read.
///
/// Perturbation: in `recover_feed`, read a file that cannot be read as
/// holding 0 bytes. Its break then says it holds 0 bytes.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_file_that_cannot_be_read_is_said_so() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1)]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    let earlier = rig.feed().await;
    rig.instance(I02).await;
    rig.send(I02, 1, &line(1, ZEROS, &feed(I02))).await;
    rig.stored(I02, 1).await;
    let shut = rig
        .dir
        .path()
        .join(&earlier.agent_id)
        .join(&earlier.feed_id);
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
    let started = start_on(&rig, crate::traceview::TraceViews::new()).await;
    std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o700)).unwrap();
    let _catch = started.unwrap();
    let said: Vec<String> = rig
        .breaks(&earlier.feed_id)
        .await
        .into_iter()
        .map(|b| b.said)
        .collect();
    assert!(
        said.iter().all(|s| !s.contains("holds 0 bytes")),
        "{said:?}"
    );
    assert!(
        said.contains(&format!(
            "the trace store's run-2.ndjson of feed {} could not be read at the server's start: what it held is lost",
            earlier.feed_id
        )),
        "{said:?}"
    );
}

/// **A gap is said by the setting its drop happened under** (Spec 7.11;
/// contract section 8.5.4): a count still pending when `on_full` turns to
/// `hold` is written as its gap after the `on_full` line, and is said
/// `mark_gap`'s sentence, since its lines were dropped under it; a gap
/// with only `hold` since the last worker line is said `hold`'s; and a
/// `mark_gap` that stood between two `on_full` lines alone is `mark_gap`.
///
/// Perturbation: say a gap by the setting in force when it comes (drop
/// `mark_stood` from the gap's sentence). Line 5 is then said as `hold`'s,
/// and the comparison fails.
#[tokio::test]
async fn a_gap_is_said_by_the_setting_its_drop_happened_under() {
    let Some(mut rig) = rig().await else { return };
    let gap = |lines: u64, bytes: u64| format!(r#""gap":{{"lines":{lines},"bytes":{bytes}}}"#);
    let hold: String = r#""on_full":"hold""#.into();
    let mark: String = r#""on_full":"mark_gap""#.into();
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            hold.clone(),
            gap(3, 30),
            event(2),
            gap(1, 10),
            mark,
            hold,
            gap(2, 20),
            event(3),
            gap(4, 40),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 12).await;
    let row = rig.feed().await;
    let said: Vec<(u64, String)> = rig
        .breaks(&row.feed_id)
        .await
        .into_iter()
        .map(|b| (b.n, b.said))
        .collect();
    let dropped = |n: u64, lines: u64, bytes: u64| {
        (
            n,
            format!("the agent dropped {lines} lines ({bytes} bytes) while its buffer was full"),
        )
    };
    let closed = |n: u64, lines: u64, bytes: u64| {
        (
            n,
            format!(
                "the agent's service closed the run's intake, a flow line not taken within 10 seconds: {lines} lines ({bytes} bytes) read and not kept, and what the worker wrote after is lost"
            ),
        )
    };
    assert_eq!(
        said,
        vec![
            dropped(5, 3, 30),
            closed(7, 1, 10),
            dropped(10, 2, 20),
            closed(12, 4, 40),
        ]
    );
}

/// **After a server's start, and past lines reported taken, a gap's cause is not
/// known until the feed says the setting** (Spec 7.11): `on_full` turned to `mark_gap` and back to `hold` before
/// the restart, so the gap that was pending is said as neither. So is one after an
/// event under a setting not yet named. A `mark_gap` that comes after the start is
/// said, and so is `hold` once a worker line stands after the line that names it.
///
/// Perturbations: take the open run's setting as the one in force at the start, and
/// line 6 is said as `hold`'s; hold the span as known from the first event on, and
/// line 8 is said with no word of its cause; keep the setting over a `gone`, and
/// line 21 is said as `hold`'s.
#[tokio::test]
async fn a_gap_after_a_start_says_that_its_cause_is_not_known() {
    let Some(mut rig) = rig().await else { return };
    let gap = |lines: u64| format!(r#""gap":{{"lines":{lines},"bytes":10}}"#);
    let hold: String = r#""on_full":"hold""#.into();
    let mark: String = r#""on_full":"mark_gap""#.into();
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            mark.clone(),
            hold.clone(),
            gap(1),
            event(2),
            gap(2),
            mark,
            hold,
            gap(3),
            event(3),
            gap(4),
        ],
    );
    let row = store_lines(&mut rig, &lines[..5]).await;
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx).await.unwrap();
    for (i, bytes) in lines.iter().enumerate().skip(5) {
        let n = i as u64 + 1;
        catch
            .line(&rig.karl.id, I01, n, bytes.clone())
            .await
            .unwrap();
    }
    catch.gone(&rig.karl.id, I01, 21).await.unwrap();
    let past = chain(21, ZEROS, &[gap(5)]).remove(0);
    catch.line(&rig.karl.id, I01, 21, past).await.unwrap();
    rig.wait_feed("line 21", |row| row.last_n == 21).await;
    let said: Vec<(u64, String)> = rig
        .breaks(&row.feed_id)
        .await
        .into_iter()
        .filter(|b| b.kind == "gap")
        .map(|b| (b.n, b.said))
        .collect();
    let has = [
        (6, "the cause is not known"),
        (8, "the cause is not known"),
        (11, "while its buffer was full"),
        (13, "closed the run's intake"),
        (21, "the cause is not known"),
    ];
    assert_eq!(said.len(), has.len(), "{said:?}");
    for ((n, said), (at, words)) in said.iter().zip(has) {
        assert!(*n == at && said.contains(words), "line {n}: {said}");
    }
}

/// **A run's drop as the catalog keeps it**, written as the drop's own
/// transaction writes it, its file left for the test to keep or remove: the
/// drop's act, its order and its files, is `trace_settings_tests`'.
async fn mark_dropped(rig: &Rig, feed_id: &str, run_n: u64) {
    let pool = &rig.lab.store.pool;
    let person: String = sqlx::query_scalar(
        "INSERT INTO person (name, name_key) VALUES ('dee', 'dee') \
         ON CONFLICT (name_key) DO UPDATE SET name = EXCLUDED.name RETURNING person_id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let marked = sqlx::query(
        "UPDATE trace.run SET dropped_by = $3, dropped_at = now(), \
         dropped_record = 'au-00000000000000d1' WHERE feed_id = $1 AND run_n = $2",
    )
    .bind(feed_id)
    .bind(run_n as i64)
    .bind(person)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(marked.rows_affected(), 1);
}

/// **A dropped run's file is gone by its row** (Spec 7.11): run 2's drop
/// left its file and run 5's removed it. At the server's start neither is a
/// loss, the file the drop left is removed unread, and line 10, synced into
/// run 8's file past the catalog, is taken. A line of a dropped run that
/// comes again is said as dropped, never compared or read; and a drop is
/// never undone.
///
/// Perturbation: in `recover_feed`, read a dropped run's file as one no row
/// names. Its lines, below the catalog's last, then come first among the
/// lines read again, and the wait for line 10 fails. And keep a dropped
/// run among the files the catalog names: run 5's file gone is then a loss,
/// and the start keeps a break. And in `Catch::line`, read a dropped run's
/// line as any other: it is then said as one the catch never held. And
/// drop the trigger `trace_run_drop_stands` from migration `0082`: the
/// drop is then undone, and the test fails on its update. The trigger's
/// other refusals, each change of the lines a dropped run names and a row
/// written dropped, are asserted after it.
///
/// conforms: web-a-dropped-runs-file-is-gone-by-its-row
#[tokio::test]
async fn at_start_a_dropped_runs_file_is_gone_by_its_row() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            END.into(),
            RUN.into(),
            event(2),
            END.into(),
            RUN.into(),
            event(3),
            event(4),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().take(9).enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 9).await;
    let row = rig.feed().await;
    mark_dropped(&rig, &row.feed_id, 2).await;
    mark_dropped(&rig, &row.feed_id, 5).await;
    let two = rig.file(&row.feed_id, "run-2.ndjson");
    let five = rig.file(&row.feed_id, "run-5.ndjson");
    let eight = rig.file(&row.feed_id, "run-8.ndjson");
    assert!(two.exists());
    std::fs::remove_file(&five).unwrap();
    append(&eight, &with_newlines(&lines[9..10]));
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    rig.wait_feed("line 10 taken again", |r| r.last_n == 10)
        .await;
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert!(!two.exists(), "the file the drop left is removed");
    assert!(aside(&rig, &row.feed_id).is_empty());
    assert_eq!(std::fs::read(&eight).unwrap(), with_newlines(&lines[7..10]));
    let runs = rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap();
    assert_eq!(
        runs.iter()
            .map(|r| (r.run_n, r.last_n, r.dropped.is_some()))
            .collect::<Vec<_>>(),
        vec![(2, 4, true), (5, 7, true), (8, 10, false)]
    );

    // **A dropped run's line that comes again** is said as dropped.
    let captured = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .finish(),
    );
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx).await.unwrap();
    let other = line(3, &sha256_hex(&lines[1]), &event(9));
    catch.line(&rig.karl.id, I01, 3, other).await.unwrap();
    let logged = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(
        logged.contains("line 3 of instance") && logged.contains("its trace was dropped"),
        "{logged}"
    );
    assert!(rig.breaks(&row.feed_id).await.is_empty());

    // **A drop is never undone.**
    let undone = sqlx::query(
        "UPDATE trace.run SET dropped_at = NULL, dropped_by = NULL, dropped_record = NULL \
         WHERE feed_id = $1 AND run_n = 2",
    )
    .bind(&row.feed_id)
    .execute(&rig.lab.store.pool)
    .await;
    assert!(undone.is_err(), "{undone:?}");
    // Nor are the lines it names changed, nor a row written dropped.
    for change in [
        "end_hash = repeat('0', 64)",
        "last_n = 3",
        "first_prev = repeat('0', 64)",
    ] {
        let changed = sqlx::query(sqlx::AssertSqlSafe(format!(
            "UPDATE trace.run SET {change} WHERE feed_id = $1 AND run_n = 2"
        )))
        .bind(&row.feed_id)
        .execute(&rig.lab.store.pool)
        .await;
        assert!(changed.is_err(), "{change}: {changed:?}");
    }
    let written = sqlx::query(
        "INSERT INTO trace.run (feed_id, run_n, first_prev, last_n, end_reason, end_hash, \
         dropped_by, dropped_at, dropped_record) SELECT feed_id, 20, repeat('0', 64), 20, \
         'closed', repeat('0', 64), dropped_by, now(), 'au-00000000000000d2' \
         FROM trace.run WHERE feed_id = $1 AND run_n = 2",
    )
    .bind(&row.feed_id)
    .execute(&rig.lab.store.pool)
    .await;
    assert!(written.is_err(), "{written:?}");
}

/// **A feed set back at the start takes the last line a drop took as
/// held** (Spec 7.11): run 2's drop removed its file, lines 2 to 4, and a
/// lost answer left run 5's file cut back to nothing past a commit. No file
/// holds line 4, but the drop took it, stored and taken, so the feed is set
/// back to line 4 by the hash its row keeps, never below it, and the
/// dropped row stands.
///
/// Perturbation: in `recover_feed`, take no line a drop took as held. The
/// feed is then set back to line 1, below lines stored and taken that no
/// `from` asks for, and the test fails on line 4.
///
/// conforms: web-a-dropped-runs-file-is-gone-by-its-row
#[tokio::test]
async fn at_start_a_feed_set_back_takes_the_last_line_a_drop_took_as_held() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            END.into(),
            RUN.into(),
            event(2),
            event(3),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 7).await;
    let row = rig.feed().await;
    mark_dropped(&rig, &row.feed_id, 2).await;
    std::fs::remove_file(rig.file(&row.feed_id, "run-2.ndjson")).unwrap();
    cut(&rig.file(&row.feed_id, "run-5.ndjson"), 0);
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    let set = rig.feed().await;
    assert_eq!(
        (set.last_n, set.last_hash.as_deref()),
        (4, Some(sha256_hex(&lines[3]).as_str()))
    );
    let runs = rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap();
    assert_eq!(
        runs.iter()
            .map(|r| (
                r.run_n,
                r.last_n,
                r.end_reason.as_deref(),
                r.dropped.is_some()
            ))
            .collect::<Vec<_>>(),
        vec![(2, 4, Some("closed"), true), (5, 5, None, false)]
    );
    match catch.next(&rig.karl.id).await.unwrap() {
        ToClient::FeedNext { instance, next } => {
            assert_eq!((instance.as_deref(), next), (Some(I01), 4))
        }
        other => panic!("expected the feed's next line, got {other:?}"),
    }
}

/// **A packed run needs no loose file at the server's start** (Spec 7.13):
/// run 2's is gone and run 5's still stands, and neither is a loss. Run 5's
/// stays as it is, since the packing removes it. A line of a packed run that
/// comes again is compared with the pack's.
///
/// Perturbation: in `recover_feed`, count a packed run among the loose ones,
/// and run 2's file gone is a loss; or leave a packed run's file among those
/// no row names, and run 5's is removed. In `Catch::line`, take a packed run
/// for a loose one, and line 3 is said as one the catch never held.
///
/// conforms: web-a-packed-run-is-read-from-its-pack
#[tokio::test]
async fn at_start_a_packed_run_needs_no_file_of_its_own() {
    let Some(mut rig) = rig().await else { return };
    let bodies = [
        feed(I01),
        RUN.into(),
        event(1),
        END.into(),
        RUN.into(),
        event(2),
        END.into(),
        RUN.into(),
        event(3),
    ];
    let lines = chain(1, ZEROS, &bodies);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 9).await;
    let row = rig.feed().await;
    let runs = [(row.feed_id.clone(), 2), (row.feed_id.clone(), 5)];
    let store = &rig.lab.store;
    crate::packing_tests::pack_runs(store, rig.dir.path(), &rig.karl.id, &runs).await;
    std::fs::remove_file(rig.file(&row.feed_id, "run-2.ndjson")).unwrap();
    let five = rig.file(&row.feed_id, "run-5.ndjson");
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert_eq!(std::fs::read(&five).unwrap(), with_newlines(&lines[4..7]));
    match catch.next(&rig.karl.id).await.unwrap() {
        ToClient::FeedNext { instance, next } => {
            assert_eq!((instance.as_deref(), next), (Some(I01), 9))
        }
        other => panic!("expected the feed's next line, got {other:?}"),
    }

    let captured = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_max_level(tracing::Level::WARN)
            .with_ansi(false)
            .finish(),
    );
    let (tx, _rx) = tokio::sync::mpsc::channel(64);
    catch.instance(&rig.karl.id, I01, tx).await.unwrap();
    let same = lines[2].clone();
    catch.line(&rig.karl.id, I01, 3, same).await.unwrap();
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    let logged = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(!logged.contains("line 3"), "{logged}");
    let other = line(3, &sha256_hex(&lines[1]), &event(9));
    catch.line(&rig.karl.id, I01, 3, other).await.unwrap();
    let logged = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(logged.contains("line 3"), "{logged}");

    // A loose file of another length than the packed copy is kept and said.
    append(&five, b"more");
    let _started = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    let said = alert(&rig.lab, &rig.karl.id, "trace store odd file").await;
    let said = said.expect("an alert");
    assert!(
        said.contains("run-5.ndjson") && said.contains("is in a pack"),
        "{said}"
    );
    assert!(five.exists());
}

/// **A feed set back at the start takes a packed run's last line as held**
/// (Spec 7.13): run 2 is packed and its file gone, and a lost answer left run
/// 5's cut to nothing. No loose file holds line 4, and the pack does.
///
/// Perturbation: in `recover_feed`, take no packed run's last line as held,
/// and the feed is set back to line 1.
///
/// conforms: web-a-packed-run-is-read-from-its-pack
#[tokio::test]
async fn at_start_a_feed_set_back_takes_a_packed_runs_last_line_as_held() {
    let Some(mut rig) = rig().await else { return };
    let bodies = [
        feed(I01),
        RUN.into(),
        event(1),
        END.into(),
        RUN.into(),
        event(2),
    ];
    let lines = chain(1, ZEROS, &bodies);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 6).await;
    let row = rig.feed().await;
    let runs = [(row.feed_id.clone(), 2)];
    let store = &rig.lab.store;
    crate::packing_tests::pack_runs(store, rig.dir.path(), &rig.karl.id, &runs).await;
    std::fs::remove_file(rig.file(&row.feed_id, "run-2.ndjson")).unwrap();
    cut(&rig.file(&row.feed_id, "run-5.ndjson"), 0);
    let _started = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    let set = rig.feed().await;
    let held = sha256_hex(&lines[3]);
    assert_eq!((set.last_n, set.last_hash), (4, Some(held)));
}

/// A feed's row, by its identity.
async fn feed_of_id(rig: &Rig, feed_id: &str) -> FeedRow {
    rig.lab
        .store
        .every_feed()
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.feed_id == feed_id)
        .unwrap()
}

/// Poll until `cond` holds.
async fn eventually(what: &str, cond: impl Fn() -> bool) {
    let until = tokio::time::Instant::now() + SOON;
    while !cond() {
        assert!(tokio::time::Instant::now() < until, "never: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **A feed's close takes its own file where every run of it is dropped
/// already, and keeps it where a run is kept** (Spec 7.11): feed 1's one
/// run is dropped, so the new instance's opening takes feed 1's own file,
/// the feed naming its last line; feed 2's run, closed by the next opening
/// with no `end`, is kept, and so is feed 2's own file. A closed feed's own
/// file a removal left is cut to its row's 0 at the next start, never a
/// loss; and a feed's own drop is never changed, nor written on a new row.
///
/// Perturbation: in `Store::open_feed`, take no own file at a close. Feed
/// 1's own file then stands, and the wait for its removal fails. And in
/// `Store::take_own_file`, leave out the check that every run is dropped:
/// feed 2's own file is then taken with its run kept. And in
/// `recover_feed`, set aside a closed feed's own file a drop left: the folder
/// `aside` then holds it. And in `only_in_the_copy`, look for a dropped line
/// as for any other: `aside` then holds the copy of the lines taken again.
///
/// conforms: web-a-dropped-runs-file-is-gone-by-its-row
#[tokio::test]
async fn a_feeds_close_takes_its_own_file_once_every_run_is_dropped() {
    let Some(mut rig) = rig().await else { return };
    let one = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    rig.instance(I01).await;
    for (i, bytes) in one.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 4).await;
    let first = rig.feed().await;
    mark_dropped(&rig, &first.feed_id, 2).await;
    std::fs::remove_file(rig.file(&first.feed_id, "run-2.ndjson")).unwrap();
    let own = rig.file(&first.feed_id, "feed.ndjson");
    assert!(own.exists());

    let two = chain(1, ZEROS, &[feed(I02), RUN.into(), event(2)]);
    rig.instance(I02).await;
    for (i, bytes) in two.iter().enumerate() {
        rig.send(I02, i as u64 + 1, bytes).await;
    }
    rig.stored(I02, 3).await;
    eventually("feed 1's own file removed", || !own.exists()).await;
    let closed = feed_of_id(&rig, &first.feed_id).await;
    assert_eq!(
        (closed.own_dropped, closed.feed_bytes),
        (Some((4, sha256_hex(&one[3]), "end".to_owned())), 0)
    );

    // A feed's own drop is never changed, and no feed is written with one.
    let changed =
        sqlx::query("UPDATE trace.feed SET own_dropped_hash = repeat('0', 64) WHERE feed_id = $1")
            .bind(&first.feed_id)
            .execute(&rig.lab.store.pool)
            .await;
    assert!(changed.is_err(), "{changed:?}");
    let written = sqlx::query(
        "INSERT INTO trace.feed (feed_id, agent_id, instance, place, last_n, last_hash, joined, \
         closed_at, own_dropped_n, own_dropped_hash, own_dropped_body) VALUES \
         ('tf-00000000000000ee', $1, '00000000000000ee', 99, 1, repeat('0', 64), 'x', now(), \
         1, repeat('0', 64), 'end')",
    )
    .bind(rig.karl.id.as_str())
    .execute(&rig.lab.store.pool)
    .await;
    assert!(written.is_err(), "{written:?}");

    // Feed 2 closes with its run kept: its own file stays.
    let second = rig.feed().await;
    let kept = rig.file(&second.feed_id, "feed.ndjson");
    let three = chain(1, ZEROS, &[feed(I03)]);
    rig.instance(I03).await;
    rig.send(I03, 1, &three[0]).await;
    rig.stored(I03, 1).await;
    let after = feed_of_id(&rig, &second.feed_id).await;
    assert!(after.closed);
    assert_eq!(after.own_dropped, None);
    assert!(kept.exists());

    // A closed feed's own file a removal left: cut at the next start. A copy
    // of its lines and the dropped run's goes with it, unread by anyone.
    append(&own, &with_newlines(&one[..1]));
    let copy = rig.file(&first.feed_id, "again.ndjson");
    std::fs::write(&copy, with_newlines(&one)).unwrap();
    let _started = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert_eq!(std::fs::metadata(&own).unwrap().len(), 0);
    assert!(aside(&rig, &first.feed_id).is_empty());
    assert!(!copy.exists());
    assert!(rig.breaks(&first.feed_id).await.is_empty());
}

/// A folder made read-only for a test, made writable again when dropped.
struct ReadOnly(PathBuf);

impl ReadOnly {
    fn of(path: &Path) -> Self {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o555)).unwrap();
        Self(path.to_owned())
    }
}

impl Drop for ReadOnly {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
    }
}

/// **A dropped run's file a drop left that cannot be removed at the start
/// is no loss** (Spec 7.11): it is logged and left, unread, and the start
/// goes on for the feed, which keeps no break.
///
/// Perturbation: in `recover_feed`, answer a failed removal of a dropped
/// run's file as the feed's fault. The start then says the feed's files a
/// fault, a break, and the test fails on the breaks.
///
/// conforms: web-a-dropped-runs-file-is-gone-by-its-row
#[tokio::test]
async fn at_start_a_dropped_runs_file_that_cannot_be_removed_is_no_loss() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            event(1),
            END.into(),
            RUN.into(),
            event(2),
        ],
    );
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 6).await;
    let row = rig.feed().await;
    mark_dropped(&rig, &row.feed_id, 2).await;
    let two = rig.file(&row.feed_id, "run-2.ndjson");
    let _held = ReadOnly::of(&rig.dir.path().join(&row.agent_id).join(&row.feed_id));
    let (catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert!(two.exists(), "left, since its folder refuses the removal");
    match catch.next(&rig.karl.id).await.unwrap() {
        ToClient::FeedNext { instance, next } => {
            assert_eq!((instance.as_deref(), next), (Some(I01), 6))
        }
        other => panic!("expected the feed's next line, got {other:?}"),
    }
}

/// **The writer closes the record of a drop it refuses, and of one it did
/// not take before it stopped** (Spec 7.11): a drop whose session no
/// longer stands is refused in the writer's transaction and written
/// failed; a drop queued as the server stops is written failed and its
/// answer dropped, and one asked after it is refused before it is queued.
///
/// Perturbation: in `take_drop`, write no outcome for a refusal: the first
/// drop's record then stays open. And in `close_queued_drops`, write none:
/// the second's then stays open.
///
/// conforms: web-a-drop-is-an-operators-through-the-catchs-writer
#[tokio::test]
async fn the_writer_closes_a_drops_record_it_refuses_or_does_not_take() {
    use crate::store::audit::{PersonMethod, Principal, Target};
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 4).await;
    let row = rig.feed().await;
    let store = &rig.lab.store;
    let person: String = sqlx::query_scalar(
        "INSERT INTO person (name, name_key) VALUES ('dee', 'dee') \
         ON CONFLICT (name_key) DO UPDATE SET name = EXCLUDED.name RETURNING person_id",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    let first_of = || async {
        store
            .audit_first(
                Principal::Person {
                    person_id: &person,
                    method: PersonMethod::Session,
                },
                Target::Agent(rig.karl.id.as_str()),
                "trace_drop",
            )
            .await
            .unwrap()
    };
    let outcome = |first: String| async move {
        sqlx::query_scalar::<_, String>("SELECT outcome FROM audit WHERE answers = $1")
            .bind(first)
            .fetch_optional(&store.pool)
            .await
            .unwrap()
    };

    let asked = |first: &str| crate::store::catch::Dropping {
        feed_id: row.feed_id.clone(),
        run_n: 2,
        session_id: 0,
        person: person.clone(),
        first: first.to_owned(),
        told: None,
    };
    // No session stands under session 0: refused in the transaction.
    let catch = rig.lab.listener.catch().unwrap();
    let first = first_of().await;
    let answered = catch
        .drop_run(&rig.karl.id, asked(&first))
        .await
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        answered.dropped,
        crate::store::catch::Dropped::AuthorityGone
    );
    assert_eq!(outcome(first).await.as_deref(), Some("failed"));
    assert!(rig.file(&row.feed_id, "run-2.ndjson").exists());

    // Queued as the server stops: closed failed, its answer dropped; and
    // refused once the writer has stopped.
    let windows = crate::traceview::TraceViews::new();
    let (stopping, _tasks) = start_on(&rig, windows.clone()).await.unwrap();
    let first = first_of().await;
    let queued = stopping
        .drop_run(&rig.karl.id, asked(&first))
        .await
        .unwrap();
    windows.stop();
    assert!(queued.await.is_err(), "the answer is dropped");
    assert_eq!(outcome(first).await.as_deref(), Some("failed"));
    let refused = stopping
        .drop_run(&rig.karl.id, asked(&first_of().await))
        .await;
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| e.is::<super::catch::Stopping>()),
        "{refused:?}"
    );
}

/// **A store laid out by feed is moved into the agents' folders at the
/// start** (Spec 7.11): karl's feed stands at `<store>/<feed>` as a store
/// written before the agents' folders, and lena's already in hers, as a
/// start cut between two renames leaves it. The start moves karl's, leaves
/// lena's, and reads both whole, with no loss said.
///
/// Perturbation: in `Catch::open_inner`, drop the call to
/// `move_into_agents`. Karl's folder then stays at the feed's place, and
/// the test fails on "karl's feed still stands at its old place".
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_store_laid_out_by_feed_is_moved_into_the_agents_folders() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 4).await;
    let karl = rig.feed().await;
    let lena = rig.lab.register("lena").await;
    let (mut other, _) = feed_connection(&rig.lab, &lena).await;
    other
        .send(FromClient::FeedInstance {
            instance: I02.into(),
        })
        .await;
    let first = line(1, ZEROS, &feed(I02));
    for frame in super::feed_door::parts(I02, 1, 1, &first) {
        other.send(frame).await;
    }
    loop {
        match other.recv().await {
            Some(ToClient::FeedStored { n: 1, .. }) => break,
            Some(_) => {}
            None => panic!("lena's line 1 was never stored"),
        }
    }
    let lena_row = rig.lab.store.latest_feed(&lena.id).await.unwrap().unwrap();
    let store = rig.dir.path();
    let karls = store.join(&karl.agent_id).join(&karl.feed_id);
    let lenas = store.join(&lena_row.agent_id).join(&lena_row.feed_id);
    let before = store.join(&karl.feed_id);
    std::fs::rename(&karls, &before).unwrap();
    std::fs::remove_dir(store.join(&karl.agent_id)).unwrap();
    let run = std::fs::read(before.join("run-2.ndjson")).unwrap();
    let lenas_own = std::fs::read(lenas.join("feed.ndjson")).unwrap();

    let (_catch, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert!(
        !before.exists(),
        "karl's feed still stands at its old place"
    );
    assert_eq!(std::fs::read(karls.join("run-2.ndjson")).unwrap(), run);
    assert_eq!(std::fs::read(lenas.join("feed.ndjson")).unwrap(), lenas_own);
    for row in [&karl, &lena_row] {
        let kinds: Vec<&str> = rig
            .breaks(&row.feed_id)
            .await
            .iter()
            .map(|b| b.kind)
            .collect();
        assert!(!kinds.contains(&"lost"), "{}: {kinds:?}", row.feed_id);
    }
    // A second start finds nothing to move and moves nothing.
    let (_again, _tasks) = start_on(&rig, crate::traceview::TraceViews::new())
        .await
        .unwrap();
    assert_eq!(std::fs::read(karls.join("run-2.ndjson")).unwrap(), run);
}

/// **A feed whose folder stands at both places refuses the start, both
/// named** (Spec 7.11): neither is overwritten, merged or removed.
///
/// Perturbation: in `move_into_agents`, drop the check of the new place.
/// The rename onto the folder standing there then refuses in its own
/// words, which name neither place as the feed's two, and the test fails
/// on the sentence.
///
/// conforms: web-the-catch-keeps-each-line-once-and-says-each-break
#[tokio::test]
async fn at_start_a_feed_at_both_places_refuses_the_start_naming_both() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1)]);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 3).await;
    let karl = rig.feed().await;
    let store = rig.dir.path();
    let now = store.join(&karl.agent_id).join(&karl.feed_id);
    let before = store.join(&karl.feed_id);
    std::fs::create_dir(&before).unwrap();
    std::fs::write(before.join("run-2.ndjson"), b"another copy\n").unwrap();
    let run = std::fs::read(now.join("run-2.ndjson")).unwrap();

    let why = match start_on(&rig, crate::traceview::TraceViews::new()).await {
        Ok(_) => panic!("the start went on with the feed at both places"),
        Err(e) => format!("{e:#}"),
    };
    assert_eq!(
        why,
        format!(
            "the trace store holds feed {} at both {} and {}: move one aside, then start again",
            karl.feed_id,
            before.display(),
            now.display()
        )
    );
    assert_eq!(std::fs::read(now.join("run-2.ndjson")).unwrap(), run);
    assert_eq!(
        std::fs::read(before.join("run-2.ndjson")).unwrap(),
        b"another copy\n"
    );
}

/// **The catch keeps the feed of the service's own transcript** (Spec
/// 7.11): its four numbered lines are acknowledged and kept byte for byte,
/// the feed's own line in its file and the run's three in the run's, the
/// run's row reading its `run` line's setting and size and its `end`'s
/// reason, and nothing said broken.
///
/// Perturbation (measured 2026-12-27): judge each line's `prev` against the
/// line's own digest in place of the last one's, and the chain reads broken.
#[tokio::test]
async fn the_transcripts_feed_is_caught_whole() {
    let Some(mut rig) = rig().await else { return };
    let instance = weaver_connectors::link::service_transcript::INSTANCE;
    let lines = weaver_connectors::link::service_transcript::numbered();
    rig.instance(instance).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(instance, i as u64 + 1, bytes).await;
    }
    rig.stored(instance, 4).await;
    let row = rig.feed().await;
    assert_eq!((row.last_n, row.last_body.as_deref()), (4, Some("end")));
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "feed.ndjson")).unwrap(),
        with_newlines(&lines[..1])
    );
    assert_eq!(
        std::fs::read(rig.file(&row.feed_id, "run-2.ndjson")).unwrap(),
        with_newlines(&lines[1..])
    );
    let runs = rig.lab.store.runs_of_feed(&row.feed_id).await.unwrap();
    let read: Vec<_> = runs
        .iter()
        .map(|r| {
            (
                r.run_n,
                r.on_full.as_deref(),
                r.buffer,
                r.end_reason.as_deref(),
            )
        })
        .collect();
    assert_eq!(read, [(2, Some("hold"), Some(65536), Some("closed"))]);
    let breaks = rig.breaks(&row.feed_id).await;
    assert!(breaks.is_empty(), "{breaks:?}");
}

/// admin-con dials again: **the one before is gone first**, since a second
/// live connection of one credential is refused (Spec 8).
async fn dialled_again(r: &mut Rig) {
    r.fake = r.lab.connect(&r.karl.admin).await;
    r.lab
        .wait_for(&r.karl.id, "gone", |a| !a.admin.connected)
        .await;
}

/// The next `show` the server asks, its ask's id.
async fn shown_asked(r: &mut Rig) -> u64 {
    loop {
        match r.recv().await {
            Some(ToClient::Verb { id, verb, .. }) if verb == "show" => return id,
            Some(_) => {}
            None => panic!("no show was asked"),
        }
    }
}

/// Every frame until the connection answers a `feed_ask`: it reads one
/// frame at a time, so whatever the lines before it asked was asked.
async fn taken_all(r: &mut Rig) -> Vec<ToClient> {
    let mut seen = Vec::new();
    r.fake.send(FromClient::FeedAsk).await;
    loop {
        match r.recv().await {
            Some(ToClient::FeedNext { .. }) => return seen,
            Some(frame) => seen.push(frame),
            None => panic!("the connection closed"),
        }
    }
}

async fn said_state(r: &mut Rig, id: u64, state: &str) {
    let outcome = Some(super::tests::show_answer("karl", state, None));
    let error = None;
    r.fake.send(FromClient::Verb { id, outcome, error }).await;
}

/// **A run that ends with no `unload` landed is read by `show`** (Spec
/// 7.11): the feed's door outlives the run, so the run's `end` line asks,
/// once, as a door's close asks below version 11, and the row reads what
/// admin says. After an `unload` event the row is true already and nothing
/// is asked, nor of an admin-con that states no `close_show`.
///
/// Perturbations (each measured 2026-12-28): ask nothing at an `end`, and
/// the row reads `active` of an agent that is gone; ask at every `end`, and
/// a clean unload is asked after; ask whatever the hello stated, and the
/// older admin-con is asked. Measured 2026-12-30: ask nothing at a clean
/// `end` under an open `load`, and the agent is never known to be at rest.
#[tokio::test]
async fn a_run_that_ends_with_no_unload_is_read_by_show() {
    let Some(mut r) = rig().await else { return };
    let row = |state: &'static str| {
        move |a: &super::register::Agent| a.load_state.as_deref() == Some(state)
    };
    let told = |seq: u64, run: &str, kind: &str| {
        let (turn, now) = (r#""turn":"t-1","#, 1_798_480_800_000_u64 + seq);
        format!(
            r#""event":{{"kind":"{kind}","run":"{run}",{turn}"sequence":{seq},"wall_ms":{now},"payload":{{}}}}"#
        )
    };
    let shows = |seen: &[ToClient]| {
        let asked = |f: &&ToClient| matches!(f, ToClient::Verb { verb, .. } if verb == "show");
        seen.iter().filter(asked).count()
    };
    let said = |capabilities: &[&str]| {
        let FromClient::Hello { agent, plane, .. } = hello("karl") else {
            unreachable!()
        };
        FromClient::Hello {
            agent,
            plane,
            tail: None,
            ceiling: Some(vec!["show".into()]),
            door: Some(false),
            no_transfer: None,
            uid: None,
            capabilities: Some(capabilities.iter().map(|c| c.to_string()).collect()),
        }
    };
    // An older admin-con, granted `show` and stating no `close_show`, is
    // asked its admission's `show` alone.
    dialled_again(&mut r).await;
    r.fake.send(said(&[capability::FEED])).await;
    let id = shown_asked(&mut r).await;
    said_state(&mut r, id, "idle").await;
    let mut bodies = vec![feed(I01), RUN.to_owned(), told(1, "r1", "turn.started")];
    bodies.push(END.to_owned());
    let lines = chain(1, ZEROS, &bodies);
    r.instance(I01).await;
    for (n, bytes) in (1..).zip(&lines) {
        r.send(I01, n, bytes).await;
    }
    let mut seen = r.stored(I01, 4).await;
    seen.extend(taken_all(&mut r).await);
    assert_eq!(shows(&seen), 0, "{seen:?}");
    r.lab.wait_for(&r.karl.id, "active", row("active")).await;

    // One that states it: a new connection, the feed where it was.
    dialled_again(&mut r).await;
    r.fake
        .send(said(&[capability::FEED, capability::CLOSE_SHOW]))
        .await;
    let id = shown_asked(&mut r).await;
    said_state(&mut r, id, "active").await;
    r.instance(I01).await;
    let last = sha256_hex(&lines[3]);
    // The run dies in a turn: its `end` comes with no `unload`.
    let died = [
        HOLD_RUN.to_owned(),
        told(1, "r2", "turn.started"),
        END.to_owned(),
    ];
    let died = chain(5, &last, &died);
    for (n, bytes) in (5..).zip(&died) {
        r.send(I01, n, bytes).await;
    }
    let id = shown_asked(&mut r).await;
    said_state(&mut r, id, "unloaded").await;
    r.lab
        .wait_for(&r.karl.id, "unloaded", row("unloaded"))
        .await;

    // A clean unload lands its event, and its `end` asks nothing.
    let clean = [
        RUN.to_owned(),
        told(1, "r3", "load"),
        told(2, "r3", "unload"),
        END.to_owned(),
    ];
    let clean = chain(8, &sha256_hex(&died[2]), &clean);
    for (n, bytes) in (8..).zip(&clean) {
        r.send(I01, n, bytes).await;
    }
    seen = r.stored(I01, 11).await;
    seen.extend(taken_all(&mut r).await);
    assert_eq!(shows(&seen), 0, "{seen:?}");
    let agent = r.lab.agent(&r.karl.id).await;
    assert_eq!(agent.state_source.as_deref(), Some("event"), "{agent:?}");

    // Under a `load` that no `show` answered for, the row's `unloaded` may be
    // of the run before it, so a clean `end` asks too, and the agent is
    // known to be at rest from its answer on.
    const HOUR: Duration = Duration::from_secs(3600);
    r.lab.listener.went(&r.karl.id, "load");
    let again = [
        RUN.to_owned(),
        told(1, "r4", "load"),
        told(2, "r4", "unload"),
        END.to_owned(),
    ];
    let again = chain(12, &sha256_hex(&clean[3]), &again);
    for (n, bytes) in (12..).zip(&again) {
        r.send(I01, n, bytes).await;
    }
    let id = shown_asked(&mut r).await;
    assert!(!r.lab.listener.at_rest(&r.karl.id, HOUR));
    said_state(&mut r, id, "unloaded").await;
    taken_all(&mut r).await;
    assert!(r.lab.listener.at_rest(&r.karl.id, HOUR));
}

/// **A caught event whose row could not be written is made good by a `show`**
/// (Spec 7.11, #695): the catch holds the line, so no replay brings the event
/// again, and the row would say what stood before it until the next opening.
#[tokio::test]
async fn an_event_whose_row_was_not_written_is_read_by_show() {
    let Some(mut r) = rig().await else { return };
    let row = |state: &'static str| {
        move |a: &super::register::Agent| a.load_state.as_deref() == Some(state)
    };
    dialled_again(&mut r).await;
    let FromClient::Hello { agent, plane, .. } = hello("karl") else {
        unreachable!()
    };
    let capabilities = [capability::FEED, capability::CLOSE_SHOW];
    r.fake
        .send(FromClient::Hello {
            agent,
            plane,
            tail: None,
            ceiling: Some(vec!["show".into()]),
            door: Some(false),
            no_transfer: None,
            uid: None,
            capabilities: Some(capabilities.iter().map(|c| c.to_string()).collect()),
        })
        .await;
    let id = shown_asked(&mut r).await;
    said_state(&mut r, id, "unloaded").await;
    r.lab
        .wait_for(&r.karl.id, "unloaded", row("unloaded"))
        .await;
    let turn = r#""event":{"kind":"turn.started","run":"r1","turn":"t-1","sequence":1,"wall_ms":1798480800001,"payload":{}}"#;
    let next = turn
        .replace("t-1", "t-2")
        .replace(r#""sequence":1"#, r#""sequence":2"#);
    let lines = [feed(I01), RUN.to_owned(), turn.to_owned(), next];
    let lines = chain(1, ZEROS, &lines);
    r.instance(I01).await;
    for (n, bytes) in (1..3).zip(&lines) {
        r.send(I01, n, bytes).await;
    }
    r.stored(I01, 2).await;
    // Two rows that were not written, and one ask for both.
    r.lab.listener.set_close_reask(Duration::from_secs(2));
    for n in [3, 4] {
        r.lab.listener.fail_next_land();
        r.send(I01, n, &lines[n as usize - 1]).await;
        let seen = taken_all(&mut r).await;
        let asked = |f: &ToClient| matches!(f, ToClient::Verb { .. });
        assert!(!seen.iter().any(asked), "{n}: {seen:?}");
    }
    let id = shown_asked(&mut r).await;
    let seen = taken_all(&mut r).await;
    let asked = |f: &ToClient| matches!(f, ToClient::Verb { .. });
    assert!(!seen.iter().any(asked), "{seen:?}");
    said_state(&mut r, id, "active").await;
    r.lab.wait_for(&r.karl.id, "active", row("active")).await;
}

/// **A connection revoked while a run's end is read is closed there** (Spec
/// 7.11, 2.12): the row's read is bounded by the close, whose one signal it
/// takes, so the close ends the connection and asks nothing more of it.
///
/// Perturbation (measured 2026-12-29): take the close for a row that is not
/// read, and the connection goes on with its `show`.
#[tokio::test]
async fn a_revocation_while_a_runs_end_is_read_closes_the_connection() {
    let Some(mut r) = rig().await else { return };
    dialled_again(&mut r).await;
    let mut said = hello("karl");
    if let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = &mut said
    {
        *ceiling = Some(vec!["show".into()]);
        *capabilities = Some(vec![capability::FEED.into(), capability::CLOSE_SHOW.into()]);
    }
    r.fake.send(said).await;
    let id = shown_asked(&mut r).await;
    said_state(&mut r, id, "active").await;
    r.instance(I01).await;
    let (reached, _release) = r
        .lab
        .listener
        .pause_ask_at(super::listener::AskPoint::AtRunsEnd);
    let bodies = [feed(I01), RUN.to_owned(), END.to_owned()];
    for (n, bytes) in (1..).zip(&chain(1, ZEROS, &bodies)) {
        r.send(I01, n, bytes).await;
    }
    tokio::time::timeout(SOON, reached.notified())
        .await
        .expect("the run's end is read");
    let row = r.lab.agent(&r.karl.id).await;
    r.lab
        .store
        .revoke_credential(&row, Plane::Admin, Some("lab"))
        .await
        .unwrap();
    r.lab
        .wait_for(&r.karl.id, "disconnected", |a| !a.admin.connected)
        .await;
    while let Some(frame) = r.recv().await {
        let show = matches!(&frame, ToClient::Verb { verb, .. } if verb == "show");
        assert!(!show, "a revoked connection is asked: {frame:?}");
    }
}

/// **A caught event's landing is bounded, and a close ends it** (Spec 7.11,
/// 2.12): a write of the row that the store never answers is given up at the
/// silence bound and made good by a `show`, the line stored whatever became of
/// it; and a connection closed while one stands ends at once, never at the
/// bound.
///
/// Perturbations: leave the landing without its bound, and no `show` comes;
/// leave it deaf to the close, and the connection stands to the bound.
#[tokio::test]
async fn a_caught_landing_that_stalls_is_given_up_and_a_close_ends_it() {
    let silence = Duration::from_secs(4);
    let Some(lab) = Lab::open_with(silence).await else {
        return;
    };
    let mut r = rig_over(lab, super::catch::AGENT_BYTES, 1 << 30).await;
    r.lab.listener.set_close_reask(Duration::from_millis(100));
    dialled_again(&mut r).await;
    let mut said = hello("karl");
    if let FromClient::Hello {
        ceiling,
        capabilities,
        ..
    } = &mut said
    {
        *ceiling = Some(vec!["show".into()]);
        *capabilities = Some(vec![capability::FEED.into(), capability::CLOSE_SHOW.into()]);
    }
    r.fake.send(said).await;
    let id = shown_asked(&mut r).await;
    said_state(&mut r, id, "idle").await;
    let turn = |seq: u64| {
        format!(
            r#""event":{{"kind":"turn.started","run":"r1","turn":"t-{seq}","sequence":{seq},"wall_ms":{},"payload":{{}}}}"#,
            1_798_480_800_000_u64 + seq
        )
    };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.to_owned(), turn(1), turn(2)]);
    r.instance(I01).await;
    for (n, bytes) in (1..3).zip(&lines) {
        r.send(I01, n, bytes).await;
    }
    r.stored(I01, 2).await;

    let stalled = tokio::time::Instant::now();
    r.lab.listener.stall_next_land();
    r.send(I01, 3, &lines[2]).await;
    let id = tokio::time::timeout(silence * 2, shown_asked(&mut r))
        .await
        .expect("the row that was not written is read by a show");
    assert!(stalled.elapsed() >= silence - Duration::from_secs(1));
    said_state(&mut r, id, "active").await;
    r.lab
        .wait_for(&r.karl.id, "active", |a| {
            a.load_state.as_deref() == Some("active")
        })
        .await;
    assert_eq!(r.feed().await.last_n, 3);

    r.lab.listener.stall_next_land();
    r.send(I01, 4, &lines[3]).await;
    r.wait_feed("its fourth line", |f| f.last_n == 4).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let row = r.lab.agent(&r.karl.id).await;
    let asked = tokio::time::Instant::now();
    r.lab
        .store
        .revoke_credential(&row, Plane::Admin, Some("lab"))
        .await
        .unwrap();
    while r.recv().await.is_some() {}
    assert!(
        asked.elapsed() < silence / 2,
        "closed at once, not at the bound: {:?}",
        asked.elapsed()
    );
}

/// **A run keeps the first line that says its agent's state stopped** (Spec
/// 7.11), a `fault` of the case `state_lost`, and the next run holds none.
///
/// Perturbation (measured 2026-12-28): take the fault for any other, and no
/// run holds it.
#[tokio::test]
async fn a_state_that_stopped_is_kept_on_its_run() {
    let Some(mut rig) = rig().await else { return };
    let fault = |case: &str, sequence: u64| {
        format!(
            r#""event":{{"kind":"fault","run":"r1","turn":null,"sequence":"{sequence}","wall_ms":1,"payload":{{"case":"{case}","account":{{"organ":"state","lost":"tee","first_missing":"2"}}}}}}"#
        )
    };
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            fault("loop_not_started", 1),
            fault("state_lost", 2),
            fault("state_lost", 3),
            END.into(),
            RUN.into(),
            event(1),
        ],
    );
    rig.instance(I01).await;
    let id = rig.karl.id.clone();
    let store = rig.lab.store.clone();
    for (i, bytes) in lines.iter().enumerate() {
        let n = i as u64 + 1;
        rig.send(I01, n, bytes).await;
        rig.stored(I01, n).await;
        let lost = store.state_lost(&id).await.unwrap();
        assert_eq!(lost.is_some(), (4..7).contains(&n), "after line {n}");
    }
    let row = rig.feed().await;
    let runs = store.runs_of_feed(&row.feed_id).await.unwrap();
    let kept: Vec<_> = runs.iter().map(|r| (r.run_n, r.state_lost)).collect();
    assert_eq!(kept, [(2, Some(4)), (7, None)]);

    // Set back to what its file holds, the run keeps a line within it and
    // forgets one past it, which comes again.
    for (last_n, kept) in [(4, Some(4)), (3, None)] {
        let mut run = runs[0].clone();
        (run.last_n, run.end_reason, run.end_hash) = (last_n, None, None);
        let last = Some((last_n, ZEROS.to_owned(), "event".to_owned()));
        store
            .rewind_feed(&row.feed_id, last, 1, &[run])
            .await
            .unwrap();
        let held = store.runs_of_feed(&row.feed_id).await.unwrap();
        assert_eq!(held[0].state_lost, kept, "set back to line {last_n}");
    }
}

/// A save point's digest, made of one hex digit.
fn d(c: char) -> String {
    c.to_string().repeat(64)
}

/// The time line `n` carries, in milliseconds.
fn at_ms(n: u64) -> u64 {
    1_800_000_000_000 + n
}

/// An event body of line `n` with its payload.
fn told(n: u64, kind: &str, payload: serde_json::Value) -> String {
    let event = json!({"kind": kind, "run": "r1", "sequence": n.to_string(),
        "wall_ms": at_ms(n), "payload": payload});
    format!(r#""event":{event}"#)
}

fn loaded_from(n: u64, digest: &str) -> String {
    told(
        n,
        "load",
        json!({"lineage": {"save_point": digest, "run": "r0", "sequence": "40", "turn": 3}}),
    )
}

fn saved(n: u64, digest: &str) -> String {
    told(
        n,
        "save_point",
        json!({"save_point": digest, "run": "r1", "sequence": n.to_string(), "turn": 1,
            "name": format!("{n}.save-point"), "cause": {"uid": 1}}),
    )
}

/// One run that says everything: lines 3 to 5 are its `load`, its
/// `save_point` and its `unload`.
fn says_all() -> Vec<Vec<u8>> {
    let load = told(
        3,
        "load",
        json!({"lineage": {"save_point": d('a'), "run": "r0", "sequence": "40", "turn": 3},
            "reset": {"prior_run": "r0", "reason": "no-clean-unload"},
            "changes": {"run": "r0", "count": 12, "sequence": 345}}),
    );
    chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            load,
            saved(4, &d('b')),
            told(5, "unload", json!({})),
            END.into(),
        ],
    )
}

/// Each of the agent's runs' rows, by its `run` line: what its lines said,
/// and whether it is read. The database is shared and keeps other tests'
/// rows, so every read here is of this rig's agent alone.
async fn said(rig: &Rig) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT jsonb_build_array(run_n, load_line, left(from_save_point, 1), reset_run, \
         reset_reason, changes_run, changes_count, changes_sequence, left(last_save_point, 1), \
         last_save_point_line, unload_line, (extract(epoch FROM unload_at) * 1000)::bigint, \
         facts_read) FROM trace.run JOIN trace.feed USING (feed_id) WHERE agent_id = $1 \
         ORDER BY run_n",
    )
    .bind(rig.karl.id.as_str())
    .fetch_all(&rig.lab.store.pool)
    .await
    .unwrap()
}

/// The list, by digest: the digit, its making, its position, its hearing.
async fn listed(rig: &Rig) -> Vec<Value> {
    sqlx::query_scalar(
        "SELECT jsonb_build_array(left(digest, 1), made_run, made_line, made_name, \
         (extract(epoch FROM made_at) * 1000)::bigint, covers_run, covers_sequence, covers_turn, \
         heard_run, heard_line) FROM trace.save_point WHERE agent_id = $1 ORDER BY digest",
    )
    .bind(rig.karl.id.as_str())
    .fetch_all(&rig.lab.store.pool)
    .await
    .unwrap()
}

/// A rig whose catch stored `lines`.
async fn caught(lines: &[Vec<u8>]) -> Option<Rig> {
    let mut rig = rig().await?;
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, lines.len() as u64).await;
    Some(rig)
}

/// **A run's row and the list are filled in the lines' own commit** (Spec
/// 7.13): as each line is acknowledged, what it says is stored.
///
/// Perturbation: in `commit_catch`, leave out the loop over `commit.points`.
/// The list is then empty.
#[tokio::test]
async fn a_lines_facts_are_stored_with_the_line() {
    let Some(mut rig) = rig().await else { return };
    let lines = says_all();
    rig.instance(I01).await;
    let load = json!([2, 3, "a", "r0", "no-clean-unload", "r0", 12, 345]);
    let heard = json!(["a", null, null, null, null, "r0", 40, 3, 2, 3]);
    let made = json!(["b", 2, 4, "4.save-point", at_ms(4), "r1", 4, 1, null, null]);
    for (i, bytes) in lines.iter().enumerate() {
        let n = i as u64 + 1;
        rig.send(I01, n, bytes).await;
        rig.stored(I01, n).await;
        let row = said(&rig).await.pop();
        let row = row.as_ref().map(|r| r.as_array().unwrap().clone());
        let list = listed(&rig).await;
        match n {
            1 => assert_eq!(row, None),
            _ => {
                let row = row.unwrap();
                if n >= 3 {
                    assert_eq!(row[..8], load.as_array().unwrap()[..], "line {n}");
                }
                let (last, line) = if n >= 4 {
                    (json!("b"), json!(4))
                } else {
                    (Value::Null, Value::Null)
                };
                assert_eq!((&row[8], &row[9]), (&last, &line), "line {n}");
                let (unload, at) = if n >= 5 {
                    (json!(5), json!(at_ms(5)))
                } else {
                    (Value::Null, Value::Null)
                };
                assert_eq!((&row[10], &row[11]), (&unload, &at), "line {n}");
                assert_eq!(row[12], json!(true), "a new run is read");
            }
        }
        match n {
            1 | 2 => assert!(list.is_empty(), "line {n}: {list:?}"),
            3 => assert_eq!(list, std::slice::from_ref(&heard)),
            _ => assert_eq!(list, [heard.clone(), made.clone()], "line {n}"),
        }
    }
}

/// **A member not of its shape is left out, and no line blocks the catch**
/// (Spec 7.13): each line here is stored.
///
/// Perturbation: in `trace_facts::digest`, take any string. The row then
/// breaks its check, and the lines are never stored.
#[tokio::test]
async fn a_member_of_no_shape_is_left_out_and_the_line_is_stored() {
    let load = told(
        3,
        "load",
        json!({"lineage": {"save_point": "XYZ"}, "reset": {"prior_run": "r0"},
            "changes": {"run": "r0", "count": "99999999999999999999", "sequence": 1}}),
    );
    let unnamed = told(
        4,
        "save_point",
        json!({"save_point": d('b'), "name": "a/b"}),
    );
    let late = format!(
        r#""event":{{"kind":"unload","run":"r1","wall_ms":{}}}"#,
        u64::MAX
    );
    let lines = chain(
        1,
        ZEROS,
        &[feed(I01), RUN.into(), load, unnamed, late, END.into()],
    );
    let Some(rig) = caught(&lines).await else {
        return;
    };
    assert_eq!(
        said(&rig).await,
        [json!([
            2, 3, null, null, null, null, null, null, null, null, null, null, true
        ])]
    );
    assert!(listed(&rig).await.is_empty());
}

/// **The same commit written twice changes nothing** (Spec 7.11): a commit
/// whose answer was lost is written again.
///
/// Perturbation: in `keep_point`, leave out `ON CONFLICT .. DO NOTHING`. The
/// second commit then fails.
#[tokio::test]
async fn a_commit_of_facts_written_again_changes_nothing() {
    let lines = says_all();
    let Some(rig) = caught(&lines).await else {
        return;
    };
    let feed_id = rig.feed().await.feed_id;
    let runs = rig.lab.store.runs_of_feed(&feed_id).await.unwrap();
    let mut facts = crate::trace_facts::RunFacts::default();
    let points: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, bytes)| {
            let line: Value = serde_json::from_slice(bytes).unwrap();
            let point = facts.line(i as u64 + 1, line.get("event")?)?;
            Some((2, point))
        })
        .collect();
    assert_eq!(points.len(), 2);
    assert_eq!(facts, runs[0].facts, "the row reads back as it was said");
    let before = (said(&rig).await, listed(&rig).await);
    let commit = crate::store::catch::Commit {
        runs,
        points,
        ..Default::default()
    };
    for _ in 0..2 {
        rig.lab.store.commit_catch(&feed_id, &commit).await.unwrap();
        assert_eq!((said(&rig).await, listed(&rig).await), before);
    }
}

/// Set the feed back so that each run of `ends` ends at the line beside it.
async fn set_back(rig: &Rig, feed_id: &str, last_n: u64, ends: &[(u64, u64)]) {
    let runs = rig.lab.store.runs_of_feed(feed_id).await.unwrap();
    let rows: Vec<_> = ends
        .iter()
        .map(|(run_n, end)| {
            let mut run = runs.iter().find(|r| r.run_n == *run_n).unwrap().clone();
            (run.last_n, run.end_reason, run.end_hash) = (*end, None, None);
            run
        })
        .collect();
    let last = Some((last_n, ZEROS.to_owned(), "event".to_owned()));
    rig.lab
        .store
        .rewind_feed(feed_id, last, 1, &rows)
        .await
        .unwrap();
}

/// **A set-back takes back what the lines past the new end said, and only
/// that** (Spec 7.13), and a run whose last save point went is unread again.
///
/// Perturbation: in `rewind_feed`, leave `facts_read` as it is, or leave out
/// `unsay_points`; each fails at line 3.
#[tokio::test]
async fn a_set_back_takes_back_what_the_lines_past_the_end_said() {
    let Some(rig) = caught(&says_all()).await else {
        return;
    };
    let feed_id = rig.feed().await.feed_id;
    let all = said(&rig).await.remove(0);
    // Each step empties more of the row, by its members' places.
    for (end, emptied, is_read, kept) in [
        (5, 0..0, true, 2),
        (4, 10..12, true, 2),
        (3, 8..12, false, 1),
        (2, 1..12, false, 0),
    ] {
        let mut row = all.clone();
        for place in emptied {
            row[place] = Value::Null;
        }
        row[12] = json!(is_read);
        set_back(&rig, &feed_id, end, &[(2, end)]).await;
        assert_eq!(said(&rig).await, [row], "set back to line {end}");
        assert_eq!(listed(&rig).await.len(), kept, "set back to line {end}");
    }
}

/// Three runs: at lines 2, 6 and 12. Save point `b` is heard of at 7 and made
/// at 4 and again at 8; `c` is heard of at 3 and made at 9; `d` is made at 10
/// and heard of at 13.
fn twice_and_heard() -> Vec<Vec<u8>> {
    chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            loaded_from(3, &d('c')),
            saved(4, &d('b')),
            END.into(),
            RUN.into(),
            loaded_from(7, &d('b')),
            saved(8, &d('b')),
            saved(9, &d('c')),
            saved(10, &d('d')),
            END.into(),
            RUN.into(),
            loaded_from(13, &d('d')),
        ],
    )
}

fn made_at(digest: &str, run: u64, line: u64, seq: u64, turn: u64, heard: Value) -> Value {
    let covers = if seq == 40 { "r0" } else { "r1" };
    json!([
        digest,
        run,
        line,
        format!("{line}.save-point"),
        at_ms(line),
        covers,
        seq,
        turn,
        heard.get(0),
        heard.get(1)
    ])
}

/// **A save point is one row** (Spec 7.13): the first making stands, whether
/// it was heard of before or after, and each run's row names the last it
/// made. A set-back takes from a row only the part past the end, and no other
/// delete and no truncate is let through.
///
/// Perturbation: in `keep_point`, leave out `AND (s.made_line IS NULL OR ..)`
/// with its comparison, and `b`'s making moves to line 8. Perturbation: drop
/// the trigger `save_point_refuses_delete` from migration `0089`, and the
/// delete goes through.
#[tokio::test]
async fn a_save_point_made_twice_or_heard_of_is_one_row() {
    let Some(rig) = caught(&twice_and_heard()).await else {
        return;
    };
    let b = made_at("b", 2, 4, 4, 1, json!([6, 7]));
    let c = made_at("c", 6, 9, 9, 1, json!([2, 3]));
    let d_row = made_at("d", 6, 10, 10, 1, json!([12, 13]));
    assert_eq!(listed(&rig).await, [b.clone(), c.clone(), d_row]);
    let lasts: Vec<Value> = said(&rig)
        .await
        .iter()
        .map(|r| json!([r[0], r[8], r[9]]))
        .collect();
    assert_eq!(
        lasts,
        [
            json!([2, "b", 4]),
            json!([6, "d", 10]),
            json!([12, null, null])
        ]
    );
    let delete = format!(
        "DELETE FROM trace.save_point WHERE agent_id = '{}'",
        rig.karl.id
    );
    for statement in [delete.as_str(), "TRUNCATE trace.save_point"] {
        let refused = sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&rig.lab.store.pool)
            .await
            .unwrap_err()
            .to_string();
        assert!(
            refused.contains("the trace catalog keeps its rows"),
            "{statement}: {refused}"
        );
    }
    let feed_id = rig.feed().await.feed_id;
    set_back(&rig, &feed_id, 12, &[(12, 12)]).await;
    let unheard = made_at("d", 6, 10, 10, 1, json!([]));
    assert_eq!(listed(&rig).await, [b.clone(), c, unheard]);
    set_back(&rig, &feed_id, 8, &[(6, 8), (12, 12)]).await;
    let unmade = json!(["c", null, null, null, null, "r1", 9, 1, 2, 3]);
    assert_eq!(listed(&rig).await, [b, unmade]);
}

/// Make the agent's every run unread and empty, as a run caught before
/// migration `0089` stands, and its list empty.
async fn forget(rig: &Rig) {
    let agent = rig.karl.id.as_str();
    let list = format!("DELETE FROM trace.save_point WHERE agent_id = '{agent}'");
    let runs = format!(
        "UPDATE trace.run SET facts_read = false, load_line = NULL, from_save_point = NULL, \
         reset_run = NULL, reset_reason = NULL, changes_run = NULL, changes_count = NULL, \
         changes_sequence = NULL, last_save_point = NULL, last_save_point_line = NULL, \
         unload_line = NULL, unload_at = NULL, replay = NULL, replayed_run = NULL, \
         replayed_through = NULL \
         WHERE feed_id IN (SELECT feed_id FROM trace.feed WHERE agent_id = '{agent}')"
    );
    let mut tx = rig.lab.store.pool.begin().await.unwrap();
    for statement in [
        "ALTER TABLE trace.save_point DISABLE TRIGGER save_point_refuses_delete",
        list.as_str(),
        "ALTER TABLE trace.save_point ENABLE TRIGGER save_point_refuses_delete",
        runs.as_str(),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
}

/// The agent's runs the reader has yet to read, oldest first.
async fn unread(rig: &Rig) -> Vec<crate::store::catch::UnreadRun> {
    let mut runs = rig.lab.store.unread_runs().await.unwrap();
    runs.retain(|r| r.agent_id == rig.karl.id.as_str());
    runs
}

const QUICK: crate::trace_reader::Pace = crate::trace_reader::Pace {
    step: 64,
    pause: Duration::from_millis(1),
    every: Duration::from_secs(3600),
    paused: None,
};

async fn read_pass(rig: &Rig) {
    let (_stop, mut stopping) = tokio::sync::watch::channel(false);
    crate::trace_reader::pass(&rig.lab.store, rig.dir.path(), QUICK, &mut stopping).await;
}

/// Each run's `run` line and whether it is read.
async fn read_marks(rig: &Rig) -> Vec<(u64, bool)> {
    said(rig)
        .await
        .iter()
        .map(|r| (r[0].as_u64().unwrap(), r[12].as_bool().unwrap()))
        .collect()
}

/// **An old run is read once, to the same row and list the catch writes**
/// (Spec 7.13), and a run still open is left alone.
///
/// Perturbation: in `unread_runs`, leave out the test that the run is
/// finished, and run 12 is read. Perturbation: give the reader's `Scan::take`
/// a `RunFacts` of its own for each line, and the rows differ. Perturbation:
/// in `unread_runs`, leave out `NOT r.facts_read`, and the runs read are
/// listed again.
#[tokio::test]
async fn an_old_run_is_read_to_what_the_catch_writes() {
    let Some(rig) = caught(&twice_and_heard()).await else {
        return;
    };
    let (mut rows, list) = (said(&rig).await, listed(&rig).await);
    forget(&rig).await;
    read_pass(&rig).await;
    // Run 12 has no end and no run after it: its row waits, and its `load`
    // is not yet heard.
    rows[2] = json!([
        12, null, null, null, null, null, null, null, null, null, null, null, false
    ]);
    assert_eq!(said(&rig).await, rows);
    let mut heard_later = list;
    heard_later[2] = made_at("d", 6, 10, 10, 1, json!([]));
    assert_eq!(listed(&rig).await, heard_later);
    // A row once read is not listed again.
    assert!(unread(&rig).await.is_empty());
}

/// **The first making stands whatever order the runs are read in** (Spec
/// 7.13): the catch may have listed a newer run before an old one is read.
///
/// Perturbation: in `keep_point`, run the insert alone, and `b`'s making
/// stays at the run read first.
#[tokio::test]
async fn an_older_making_read_later_takes_the_row() {
    let Some(rig) = caught(&twice_and_heard()).await else {
        return;
    };
    let b = listed(&rig).await.remove(0);
    forget(&rig).await;
    let mut runs = unread(&rig).await;
    runs.reverse();
    let lines = twice_and_heard();
    for run in runs {
        let mut facts = crate::trace_facts::RunFacts::default();
        let points: Vec<_> = (run.run_n..=run.last_n)
            .filter_map(|n| {
                let line: Value = serde_json::from_slice(&lines[n as usize - 1]).unwrap();
                facts.line(n, line.get("event")?)
            })
            .collect();
        assert!(
            rig.lab
                .store
                .keep_read(&run, &facts, &points, true)
                .await
                .unwrap()
        );
    }
    assert_eq!(listed(&rig).await[0], b);
}

/// **A dropped run is left alone, and a run whose file is missing or short
/// stays unread while the next one is read** (Spec 7.13).
///
/// Perturbation: in `Scan::step`, take the file's end for the row's length,
/// and the short run is marked read. Perturbation: in `pass`, return at a
/// file that does not open, and run 12 stays unread.
#[tokio::test]
async fn a_run_that_cannot_be_read_stays_unread_and_the_next_is_read() {
    let mut lines = twice_and_heard();
    lines.extend(chain(14, &sha256_hex(&lines[12]), &[END.into()]));
    let Some(rig) = caught(&lines).await else {
        return;
    };
    let feed_id = rig.feed().await.feed_id;
    forget(&rig).await;
    mark_dropped(&rig, &feed_id, 6).await;
    let two = rig.file(&feed_id, "run-2.ndjson");
    let whole = std::fs::read(&two).unwrap();
    std::fs::remove_file(&two).unwrap();
    read_pass(&rig).await;
    assert_eq!(read_marks(&rig).await, [(2, false), (6, false), (12, true)]);
    std::fs::write(&two, &whole[..whole.len() - 1 - END.len()]).unwrap();
    read_pass(&rig).await;
    assert_eq!(read_marks(&rig).await[0], (2, false));
    std::fs::write(&two, &whole).unwrap();
    read_pass(&rig).await;
    assert_eq!(read_marks(&rig).await, [(2, true), (6, false), (12, true)]);
}

/// **A later run whose lines the feed no longer holds finishes nothing**
/// (Spec 7.13): after a set-back the earlier run's lines come again.
///
/// Perturbation: in `unread_runs`, leave out `l.run_n <= f.last_n`.
#[tokio::test]
async fn a_row_past_the_feeds_end_finishes_no_run() {
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), RUN.into()]);
    let Some(rig) = caught(&lines).await else {
        return;
    };
    let feed_id = rig.feed().await.feed_id;
    forget(&rig).await;
    // The catch closed run 2 at the next `run` line: without that mark, the
    // later run alone finishes it.
    sqlx::query("UPDATE trace.run SET closed = false WHERE feed_id = $1")
        .bind(&feed_id)
        .execute(&rig.lab.store.pool)
        .await
        .unwrap();
    let runs = unread(&rig).await;
    assert_eq!(runs.iter().map(|r| r.run_n).collect::<Vec<_>>(), [2]);
    set_back(&rig, &feed_id, 3, &[(4, 4)]).await;
    assert!(unread(&rig).await.is_empty());
}

/// **A commit made again after the reader filled the row leaves the run to be
/// read again** (Spec 7.13): the first landed though its answer was lost, and
/// the second knows nothing of what the run's earlier lines said, be it its
/// load, a save point or its unload.
///
/// Perturbations (measured 2026-12-30): in `commit_catch`, leave `facts_read`
/// as it is, or leave out any one of its three conditions; the run's facts
/// are gone and it is never read again.
#[tokio::test]
async fn a_commit_made_again_over_a_read_row_leaves_it_to_be_read() {
    for line in [
        told(3, "load", json!({})),
        saved(3, &d('b')),
        told(3, "unload", json!({})),
    ] {
        let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), line, END.into()]);
        let Some(rig) = caught(&lines).await else {
            return;
        };
        let feed_id = rig.feed().await.feed_id;
        let all = (said(&rig).await, listed(&rig).await);
        forget(&rig).await;
        let commit = crate::store::catch::Commit {
            runs: rig.lab.store.runs_of_feed(&feed_id).await.unwrap(),
            ..Default::default()
        };
        let store = &rig.lab.store;
        store.commit_catch(&feed_id, &commit).await.unwrap();
        read_pass(&rig).await;
        assert_eq!((said(&rig).await, listed(&rig).await), all);
        store.commit_catch(&feed_id, &commit).await.unwrap();
        read_pass(&rig).await;
        assert_eq!((said(&rig).await, listed(&rig).await), all);
    }
}

/// **A row that changed under the reader is not written** (Spec 7.13).
///
/// Perturbation: in `keep_read`, leave out `AND last_n = $3`, or
/// `AND file_bytes = $4`, and its change is written over.
#[tokio::test]
async fn a_row_changed_under_the_reader_is_not_written() {
    let Some(rig) = caught(&says_all()).await else {
        return;
    };
    forget(&rig).await;
    let run = unread(&rig).await.remove(0);
    let before = (said(&rig).await, listed(&rig).await);
    let facts = crate::trace_facts::RunFacts {
        load_line: Some(3),
        ..Default::default()
    };
    let mut moved = run.clone();
    moved.last_n -= 1;
    let mut grown = run.clone();
    grown.file_bytes -= 1;
    for stale in [moved, grown] {
        assert!(
            !rig.lab
                .store
                .keep_read(&stale, &facts, &[], true)
                .await
                .unwrap()
        );
        assert_eq!((said(&rig).await, listed(&rig).await), before);
    }
    assert!(
        rig.lab
            .store
            .keep_read(&run, &facts, &[], true)
            .await
            .unwrap()
    );
    assert!(
        !rig.lab
            .store
            .keep_read(&run, &facts, &[], true)
            .await
            .unwrap()
    );
    // Dropped after it was listed.
    forget(&rig).await;
    mark_dropped(&rig, &run.feed_id, run.run_n).await;
    assert!(
        !rig.lab
            .store
            .keep_read(&run, &facts, &[], true)
            .await
            .unwrap()
    );
}

/// **A stop in the middle of a run leaves it unread** (Spec 7.13), and does
/// not wait for the pause.
///
/// Perturbation: in `trace_reader::read`, pause without watching for the
/// stop, and the pass does not end in time.
#[tokio::test]
async fn a_stop_in_the_middle_leaves_the_run_unread() {
    let Some(rig) = caught(&says_all()).await else {
        return;
    };
    forget(&rig).await;
    static PAUSED: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(0);
    let (stop, mut stopping) = tokio::sync::watch::channel(false);
    let (store, dir) = (rig.lab.store.clone(), rig.dir.path().to_owned());
    let pace = crate::trace_reader::Pace {
        step: 1,
        pause: Duration::from_secs(600),
        paused: Some(&PAUSED),
        ..QUICK
    };
    let pass = tokio::spawn(async move {
        crate::trace_reader::pass(&store, &dir, pace, &mut stopping).await;
    });
    let paused = tokio::time::timeout(SOON, PAUSED.acquire()).await;
    let _paused = paused.expect("the pass reaches its first pause").unwrap();
    stop.send_replace(true);
    tokio::time::timeout(SOON, pass)
        .await
        .expect("the stop ends the pass")
        .unwrap();
    assert_eq!(read_marks(&rig).await, [(2, false)]);
    assert!(listed(&rig).await.is_empty());
}

/// **The reader rests between two runs, and its task ends at the stop** (Spec
/// 7.13), though the stop came in a pass's rest and not in the wait between
/// passes.
///
/// Perturbation: in `trace_reader::pass`, leave out the rest after a run, and
/// run 6 is read at once. Perturbation: in `stopped_within`, wait for
/// `changed()`, and the task sleeps on after the stop.
#[tokio::test]
async fn the_reader_rests_between_runs_and_its_task_ends_at_the_stop() {
    let Some(rig) = caught(&twice_and_heard()).await else {
        return;
    };
    forget(&rig).await;
    // The store is shared with the tests before this one: their runs are no
    // part of this pass.
    sqlx::query("UPDATE trace.run SET facts_read = true WHERE feed_id <> $1")
        .bind(&rig.feed().await.feed_id)
        .execute(&rig.lab.store.pool)
        .await
        .unwrap();
    let (stop, stopping) = tokio::sync::watch::channel(false);
    let pace = crate::trace_reader::Pace {
        step: u64::MAX,
        pause: Duration::from_secs(600),
        ..QUICK
    };
    let (store, dir) = (rig.lab.store.clone(), rig.dir.path().to_owned());
    let task = tokio::spawn(crate::trace_reader::run(store, dir, pace, stopping));
    let one = [(2, true), (6, false), (12, false)];
    wait_marks(&rig, &one).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(read_marks(&rig).await, one);
    stop.send_replace(true);
    tokio::time::timeout(SOON, task)
        .await
        .expect("the stop ends the task")
        .unwrap();
    assert_eq!(read_marks(&rig).await, one);
}

/// Wait until the runs' marks are `wanted`.
async fn wait_marks(rig: &Rig, wanted: &[(u64, bool)]) {
    let until = tokio::time::Instant::now() + SOON;
    while read_marks(rig).await != wanted {
        assert!(tokio::time::Instant::now() < until, "never {wanted:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **The server's own start reads the old runs** (Spec 7.13), with nothing
/// else asking for it.
///
/// Perturbation: in `Catch::open`, leave out the spawn of the reader.
#[tokio::test]
async fn the_servers_start_reads_the_old_runs() {
    let Some(rig) = caught(&twice_and_heard()).await else {
        return;
    };
    forget(&rig).await;
    let cfg = Config {
        dir: rig.dir.path().to_owned(),
        agent_bytes: super::catch::AGENT_BYTES,
        total_bytes: 1 << 30,
    };
    rig.lab.listener.catch_into(cfg).await.unwrap();
    wait_marks(&rig, &[(2, true), (6, true), (12, false)]).await;
}

/// **A replay is stored as every run is, and shown as no conversation** (Spec
/// 7.13): its row says what it is, and the readers of conversations pass it
/// over, the state that stopped before it still said. The live window takes
/// its `load` and none of its words, and takes those of a run that is played
/// on, which are new. The reader of old files says the same.
///
/// Perturbation: in `runs_newest`, leave out `r.replay IS NULL`, and the
/// replay is the newest conversation; in `run_called`, and it is found by its
/// name; in `state_lost`, and the loss is said no more. Perturbation: in
/// `show_live`, take every event, and the replay's text is in the window; in
/// `is_shown_live`, take none of either kind, and what is played on is not.
///
/// conforms: web-a-replay-is-no-conversation
#[tokio::test]
async fn a_replay_is_stored_and_is_no_conversation() {
    let of = |run: &str, kind: &str, n: u64, payload: Value| {
        let event = json!({"kind": kind, "run": run, "sequence": n.to_string(), "turn": "t-1",
            "wall_ms": at_ms(n), "payload": payload});
        format!(r#""event":{event}"#)
    };
    let (replay, played_on) = ("r2-replay", "r3-play-on");
    let source = json!({"replayed_session": "s", "replayed_run": "r1", "through": 7});
    let lines = chain(
        1,
        ZEROS,
        &[
            feed(I01),
            RUN.into(),
            of("r1", "load", 3, json!({})),
            of(
                "r1",
                "fault",
                4,
                json!({"case": "state_lost", "account": {}}),
            ),
            END.into(),
            RUN.into(),
            of(replay, "load", 7, json!({})),
            of(replay, "replay.identity", 8, source),
            of(
                replay,
                "model.output",
                9,
                json!({"emission": "said before"}),
            ),
            END.into(),
            RUN.into(),
            of(
                played_on,
                "model.output",
                12,
                json!({"emission": "said now"}),
            ),
            END.into(),
        ],
    );
    let Some(rig) = caught(&lines).await else {
        return;
    };
    let (id, store) = (rig.karl.id.clone(), rig.lab.store.clone());
    let feed_id = rig.feed().await.feed_id;
    let facts = async || {
        let runs = store.runs_of_feed(&feed_id).await.unwrap();
        let said = runs.into_iter().map(|r| (r.run_n, r.facts.replay));
        said.collect::<Vec<_>>()
    };
    let told = crate::trace_facts::Replay {
        kind: crate::trace_facts::ReplayKind::Replay,
        source: Some(("r1".to_owned(), 7)),
    };
    let on = crate::trace_facts::Replay {
        kind: crate::trace_facts::ReplayKind::PlayOn,
        source: None,
    };
    assert_eq!(facts().await, [(2, None), (6, Some(told)), (11, Some(on))]);
    let newest = store.runs_newest(&id, None, 20).await.unwrap();
    let newest: Vec<_> = newest.iter().map(|(_, r)| r.run_n).collect();
    assert_eq!(newest, [2]);
    assert!(store.run_called(&id, "r1").await.unwrap().is_some());
    for run in [replay, played_on] {
        assert!(store.run_called(&id, run).await.unwrap().is_none(), "{run}");
    }
    assert_eq!(
        store.state_lost(&id).await.unwrap(),
        Some(Some("r1".to_owned()))
    );
    let window = rig.lab.listener.windows().snapshot(id.as_str()).unwrap();
    let mut runs: Vec<_> = window.iter().filter_map(|e| e.run.as_deref()).collect();
    runs.dedup();
    assert_eq!(runs, ["r1", replay, played_on]);
    let of_replay = window.iter().filter(|e| e.run.as_deref() == Some(replay));
    let kinds: Vec<_> = of_replay.map(|e| e.kind.as_deref()).collect();
    assert_eq!(kinds, [Some("load")]);

    let before = facts().await;
    forget(&rig).await;
    assert_ne!(facts().await, before);
    read_pass(&rig).await;
    assert_eq!(facts().await, before);
}

/// **The lines that the start takes again leave a replay out of the live
/// window too** (Spec 7.13): they were synced and not yet in the catalog.
///
/// Perturbation: in `Catch::open_inner`, give the window every event, and the
/// replay's is in it.
///
/// conforms: web-a-replay-is-no-conversation
#[tokio::test]
async fn at_start_a_replays_lines_are_taken_again_and_not_shown_live() {
    let Some(mut rig) = rig().await else { return };
    let replayed = event(1).replace("\"r1\"", "\"r1-replay\"");
    let bodies = [
        feed(I01),
        RUN.into(),
        event(1),
        END.into(),
        RUN.into(),
        replayed,
    ];
    let lines = chain(1, ZEROS, &bodies);
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().take(2).enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, 2).await;
    let row = rig.feed().await;
    for (name, of) in [
        ("run-2.ndjson", &lines[2..4]),
        ("run-5.ndjson", &lines[4..6]),
    ] {
        append(&rig.file(&row.feed_id, name), &with_newlines(of));
    }
    let windows = crate::traceview::TraceViews::new();
    let (_catch, _tasks) = start_on(&rig, windows.clone()).await.unwrap();
    rig.wait_feed("line 6 named", |r| r.last_n == 6).await;
    let window = windows.snapshot(rig.karl.id.as_str()).unwrap();
    let runs: Vec<_> = window.iter().map(|e| e.run.as_deref()).collect();
    assert_eq!(runs, [Some("r1")]);
}

/// What stands set aside of a feed: each file's name before its seconds, and
/// its bytes, in the names' order.
fn aside(rig: &Rig, feed_id: &str) -> Vec<(String, Vec<u8>)> {
    let Ok(entries) = std::fs::read_dir(rig.file(feed_id, "aside")) else {
        return Vec::new();
    };
    let mut held: Vec<(String, Vec<u8>)> = entries
        .map(|e| {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            let (file, seconds) = name.rsplit_once('.').unwrap();
            assert!(seconds.parse::<u64>().is_ok(), "{name}");
            (file.to_owned(), std::fs::read(e.path()).unwrap())
        })
        .collect();
    held.sort();
    held
}

/// Karl's alerts of lines set aside: subject, summary and times raised.
async fn aside_alerts(rig: &Rig) -> Vec<(String, String, i32)> {
    sqlx::query_as(
        "SELECT subject, summary, occurrences FROM alert WHERE agent_id = $1 \
         AND kind = 'data_at_risk' AND subject LIKE 'trace store set lines aside%' \
         ORDER BY subject",
    )
    .bind(rig.karl.id.as_str())
    .fetch_all(&rig.lab.store.pool)
    .await
    .unwrap()
}

/// A server's start on the rig's store and folder, its alerts all written
/// when this answers, so that none read after it is still to come.
async fn started(rig: &Rig, agent_bytes: u64) -> Catch {
    let (alerts, tasks) = crate::alerting::Alerts::start(rig.lab.store.clone(), None);
    let catch = Catch::open_with(
        rig.lab.store.clone(),
        Config {
            dir: rig.dir.path().to_owned(),
            agent_bytes,
            total_bytes: 1 << 30,
        },
        alerts.clone(),
        crate::traceview::TraceViews::new(),
        Duration::from_millis(200),
        Duration::from_millis(300),
    )
    .await
    .unwrap();
    tasks.stop(&alerts).await;
    catch
}

/// Send `lines` of I01 as lines 1 on, and wait for the last to be stored.
async fn store_lines(rig: &mut Rig, lines: &[Vec<u8>]) -> FeedRow {
    rig.instance(I01).await;
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I01, i as u64 + 1, bytes).await;
    }
    rig.stored(I01, lines.len() as u64).await;
    rig.feed().await
}

/// **What an earlier feed's files hold that the catalog does not name is set
/// aside, once** (Spec 7.11): the bytes past a run's row are copied and then
/// cut, a file no row names is moved, with one alert naming the feed, the
/// files and the count, and no break; a second start finds nothing more.
///
/// Perturbation: in `recover_feed`, set nothing aside of an earlier feed. The
/// lines are then destroyed and `aside` is empty. Raise no alert: the alerts
/// are empty. Read the folder `aside` as any entry: the second start says the
/// feed's files a fault, and a break stands.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_an_earlier_feeds_lines_past_its_catalog_are_set_aside_once() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    let earlier = store_lines(&mut rig, &lines).await;
    rig.instance(I02).await;
    rig.send(I02, 1, &line(1, ZEROS, &feed(I02))).await;
    rig.stored(I02, 1).await;
    let two = rig.file(&earlier.feed_id, "run-2.ndjson");
    let unnamed = rig.file(&earlier.feed_id, "run-99.ndjson");
    let mut past = with_newlines(&lines[1..2]);
    past.extend_from_slice(b"half");
    append(&two, &past);
    std::fs::write(&unnamed, b"a line no row names\nand half").unwrap();
    let _first = started(&rig, super::catch::AGENT_BYTES).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..4]));
    assert!(!unnamed.exists());
    let held = [
        ("run-2.ndjson".to_owned(), past.clone()),
        (
            "run-99.ndjson".to_owned(),
            b"a line no row names\nand half".to_vec(),
        ),
    ];
    assert_eq!(aside(&rig, &earlier.feed_id), held);
    let alerts = aside_alerts(&rig).await;
    let id = &earlier.feed_id;
    assert_eq!(
        alerts
            .iter()
            .map(|a| (a.0.clone(), a.2))
            .collect::<Vec<_>>(),
        [(format!("trace store set lines aside: {id}"), 1)]
    );
    let said = &alerts[0].1;
    let bytes: usize = held.iter().map(|(_, b)| b.len()).sum();
    for part in [
        format!("set {bytes} bytes of feed {id} aside"),
        ": run-2.ndjson.".to_owned(),
        ", run-99.ndjson.".to_owned(),
        "Nothing was deleted, and no page shows these lines.".to_owned(),
        "A database restored from an older copy is the usual cause".to_owned(),
    ] {
        assert!(said.contains(&part), "{said}");
    }
    assert!(
        !said.contains(rig.dir.path().to_str().unwrap()),
        "no full path: {said}"
    );
    assert!(rig.breaks(id).await.is_empty());

    let _second = started(&rig, super::catch::AGENT_BYTES).await;
    assert_eq!(aside(&rig, id), held);
    assert_eq!(aside_alerts(&rig).await, alerts);
    assert!(rig.breaks(id).await.is_empty());
}

/// **A line of the latest feed that does not continue the chain is set aside
/// with what stands beside it, and the ones that do are taken again** (Spec
/// 7.11): of two lines numbered 4 the one whose `prev` is line 3's hash is
/// taken.
///
/// Perturbation: in `recover_feed`, set nothing aside of the latest feed, and
/// `aside` is empty. In `continuing`, take the first line of a number whatever
/// its `prev`, and line 4 is never named.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_a_line_that_does_not_continue_is_set_aside() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    let row = store_lines(&mut rig, &lines[..3]).await;
    let two = rig.file(&row.feed_id, "run-2.ndjson");
    let past = with_newlines(&[line(4, ZEROS, &event(9)), lines[3].clone()]);
    append(&two, &past);
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 4 named", |r| r.last_n == 4).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..4]));
    assert_eq!(
        aside(&rig, &row.feed_id),
        [("run-2.ndjson".to_owned(), past)]
    );
    let alerts = aside_alerts(&rig).await;
    assert_eq!(alerts.len(), 1);
    assert!(
        alerts[0]
            .1
            .contains("no page shows the lines there that the catch does not take again"),
        "{}",
        alerts[0].1
    );
}

/// **Where every line past the catalog continues it, and where half a line
/// alone stands, nothing is set aside and no alert is raised** (Spec 7.11):
/// the lines are taken again; half a line is cut; a file no row names that
/// holds no whole line, or nothing, is removed.
///
/// Perturbation: in `all_taken`, answer false. The latest feed's files are
/// then set aside. In `holds_a_line`, answer true: the earlier feed's half
/// lines are then set aside.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_lines_that_continue_and_half_a_line_set_nothing_aside() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    let earlier = store_lines(&mut rig, &lines).await;
    rig.instance(I02).await;
    let now = chain(1, ZEROS, &[feed(I02), RUN.into(), event(1), event(2)]);
    for (i, bytes) in now.iter().take(3).enumerate() {
        rig.send(I02, i as u64 + 1, bytes).await;
    }
    rig.stored(I02, 3).await;
    let latest = rig.feed().await;
    let old = rig.file(&earlier.feed_id, "run-2.ndjson");
    append(&old, b"half");
    let half = rig.file(&earlier.feed_id, "run-99.ndjson");
    std::fs::write(&half, b"half").unwrap();
    let empty = rig.file(&earlier.feed_id, "run-98.ndjson");
    std::fs::write(&empty, b"").unwrap();
    let two = rig.file(&latest.feed_id, "run-2.ndjson");
    append(&two, &with_newlines(&now[3..4]));
    append(&two, b"half");
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 4 named", |r| r.last_n == 4).await;
    assert_eq!(std::fs::read(&old).unwrap(), with_newlines(&lines[1..4]));
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&now[1..4]));
    assert!(!half.exists() && !empty.exists());
    assert!(!rig.file(&earlier.feed_id, "aside").exists());
    assert!(!rig.file(&latest.feed_id, "aside").exists());
    assert!(aside_alerts(&rig).await.is_empty());
}

/// **A set-aside that fails cuts and removes nothing**, and is that feed's
/// fault (Spec 7.11): the folder `aside` takes no file.
///
/// Perturbation: in `recover_feed`, pass over a `set_aside` that fails. The
/// run's file is then cut and the file no row names removed.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_a_set_aside_that_fails_cuts_nothing() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    let earlier = store_lines(&mut rig, &lines).await;
    rig.instance(I02).await;
    rig.send(I02, 1, &line(1, ZEROS, &feed(I02))).await;
    rig.stored(I02, 1).await;
    let two = rig.file(&earlier.feed_id, "run-2.ndjson");
    append(&two, &with_newlines(&lines[1..2]));
    let longer = std::fs::read(&two).unwrap();
    let unnamed = rig.file(&earlier.feed_id, "run-99.ndjson");
    std::fs::write(&unnamed, b"a line no row names\n").unwrap();
    let folder = rig.file(&earlier.feed_id, "aside");
    std::fs::create_dir(&folder).unwrap();
    let _held = ReadOnly::of(&folder);
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    assert_eq!(std::fs::read(&two).unwrap(), longer);
    assert!(unnamed.exists());
    let breaks = rig.breaks(&earlier.feed_id).await;
    assert_eq!(
        breaks.iter().map(|b| (b.n, b.kind)).collect::<Vec<_>>(),
        [(1, "lost")]
    );
    assert!(aside_alerts(&rig).await.is_empty());
}

/// **A file that cannot be cut takes no line of another file with it** (Spec
/// 7.11): the latest feed's own file holds half a line and cannot be written,
/// and its run's file holds line 4, which is taken again.
///
/// Perturbation: in `recover_feed`, answer a cut that fails as the feed's
/// fault. Line 4 is then never named.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_a_file_that_cannot_be_cut_keeps_no_line_from_being_taken_again() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    let row = store_lines(&mut rig, &lines[..3]).await;
    let own = rig.file(&row.feed_id, "feed.ndjson");
    append(&own, b"half");
    std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o444)).unwrap();
    append(
        &rig.file(&row.feed_id, "run-2.ndjson"),
        &with_newlines(&lines[3..4]),
    );
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 4 named", |r| r.last_n == 4).await;
    assert!(rig.breaks(&row.feed_id).await.is_empty());
    assert!(aside(&rig, &row.feed_id).is_empty());
}

/// **A cut that fails at every start makes one copy** (Spec 7.11), and is said
/// at each: an earlier run's file holds a line past its row and cannot be
/// written.
///
/// Perturbation: in `set_aside`, look for no copy that stands. The second
/// start then makes another.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_a_cut_that_fails_again_makes_no_second_copy() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), END.into()]);
    let earlier = store_lines(&mut rig, &lines).await;
    rig.instance(I02).await;
    rig.send(I02, 1, &line(1, ZEROS, &feed(I02))).await;
    rig.stored(I02, 1).await;
    let two = rig.file(&earlier.feed_id, "run-2.ndjson");
    append(&two, &with_newlines(&lines[1..2]));
    std::fs::set_permissions(&two, std::fs::Permissions::from_mode(0o444)).unwrap();
    for occurrences in [1, 2] {
        let _catch = started(&rig, super::catch::AGENT_BYTES).await;
        assert_eq!(
            aside(&rig, &earlier.feed_id),
            [("run-2.ndjson".to_owned(), with_newlines(&lines[1..2]))]
        );
        let alerts = aside_alerts(&rig).await;
        assert_eq!(
            alerts.iter().map(|a| a.2).collect::<Vec<_>>(),
            [occurrences]
        );
    }
}

/// **A folder of a feed that the catalog does not name is said and left**
/// (Spec 7.11): karl's holds a line, and one that holds nothing is passed
/// over.
///
/// Perturbation: in `unnamed_folders`, find none. No alert comes. Pass over no
/// empty folder: the alert names both.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_a_feeds_folder_that_no_row_names_is_said_and_left() {
    let Some(mut rig) = rig().await else { return };
    let row = store_lines(&mut rig, &[line(1, ZEROS, &feed(I01))]).await;
    let (unknown, empty) = ("tf-00000000000000aa", "tf-00000000000000bb");
    let folder = rig.dir.path().join(&row.agent_id);
    for feed_id in [unknown, empty] {
        std::fs::create_dir(folder.join(feed_id)).unwrap();
    }
    let kept = folder.join(unknown).join("run-2.ndjson");
    std::fs::write(&kept, b"a line no row names\n").unwrap();
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    let said = alert(&rig.lab, &rig.karl.id, "trace store folders not named")
        .await
        .expect("no alert of the folder");
    assert!(said.contains(unknown), "{said}");
    assert!(!said.contains(empty), "{said}");
    assert!(!said.contains(&row.feed_id), "{said}");
    assert_eq!(std::fs::read(&kept).unwrap(), b"a line no row names\n");
}

/// **What cannot be read about such a folder ends no start** (Spec 7.11): the
/// register does not answer, and line 4, which its file no longer holds, is
/// taken again.
///
/// Perturbation: in `open_inner`, answer the start with the error of the
/// register's read. The start fails, and line 4 stands nowhere.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_a_register_that_does_not_answer_loses_no_line_taken_again() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1), event(2)]);
    let row = store_lines(&mut rig, &lines[..3]).await;
    append(
        &rig.file(&row.feed_id, "run-2.ndjson"),
        &with_newlines(&lines[3..4]),
    );
    let unknown = rig
        .dir
        .path()
        .join(&row.agent_id)
        .join("tf-00000000000000aa");
    std::fs::create_dir(&unknown).unwrap();
    std::fs::write(unknown.join("run-2.ndjson"), b"a line\n").unwrap();
    let pool = &rig.lab.store.pool;
    sqlx::query("ALTER TABLE agent RENAME TO agent_away")
        .execute(pool)
        .await
        .unwrap();
    let start = start_on(&rig, crate::traceview::TraceViews::new()).await;
    sqlx::query("ALTER TABLE agent_away RENAME TO agent")
        .execute(pool)
        .await
        .unwrap();
    assert!(start.is_ok(), "the start failed");
    rig.wait_feed("line 4 named", |r| r.last_n == 4).await;
}

/// **The lines taken again at the start are not held to the catch's bounds**
/// (Spec 7.11): their files no longer hold them, so none is left out.
///
/// Perturbation: in `Catch::open_inner`, take them with `Catch::line`. Past
/// the bound of one byte, line 3 alone is then named.
///
/// conforms: web-a-start-sets-aside-what-the-catalog-does-not-name
#[tokio::test]
async fn at_start_the_lines_taken_again_are_not_held_to_the_bound() {
    let Some(mut rig) = rig().await else { return };
    let bodies = [feed(I01), RUN.into(), event(1), event(2), event(3)];
    let lines = chain(1, ZEROS, &bodies);
    let row = store_lines(&mut rig, &lines[..2]).await;
    let two = rig.file(&row.feed_id, "run-2.ndjson");
    append(&two, &with_newlines(&lines[2..5]));
    let _catch = started(&rig, 1).await;
    rig.wait_feed("line 5 named", |r| r.last_n == 5).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..5]));
}

/// The rig's agent with lines 1 to 3 of `lines` stored, and lines 4 and 5
/// written to the run's file and named by no row, as a restored database
/// leaves them: the feed's row and the run's file.
async fn two_past_the_catalog(rig: &mut Rig) -> (Vec<Vec<u8>>, FeedRow, PathBuf) {
    let bodies = [feed(I01), RUN.into(), event(1), event(2), event(3)];
    let lines = chain(1, ZEROS, &bodies);
    let row = store_lines(rig, &lines[..3]).await;
    let two = rig.file(&row.feed_id, "run-2.ndjson");
    append(&two, &with_newlines(&lines[3..5]));
    (lines, row, two)
}

/// Poll until the copy of the lines taken again is gone.
async fn copy_gone(rig: &Rig, feed_id: &str) {
    let copy = rig.file(feed_id, "again.ndjson");
    let until = tokio::time::Instant::now() + SOON;
    while copy.exists() {
        assert!(tokio::time::Instant::now() < until, "the copy stands");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **The lines taken again stand on the drive until the catalog names them**
/// (Spec 7.11; issue #643): the database refuses, so the writer cuts the
/// run's file back at each try; the server stops in order; and the next start,
/// the database back, names both lines, once, and removes the copy.
///
/// Perturbations: in `recover_feed`, keep no copy; in `write`, remove it
/// before the commit. The two lines then stand nowhere after the stop.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn the_lines_taken_again_outlast_a_refusing_database_and_a_stop() {
    let Some(mut rig) = rig().await else { return };
    let (lines, row, two) = two_past_the_catalog(&mut rig).await;
    let copy = rig.file(&row.feed_id, "again.ndjson");
    let refused = refuse_commits(&rig, &row.feed_id, 0.0).await;
    let windows = crate::traceview::TraceViews::new();
    let (catch, tasks) = start_on(&rig, windows.clone()).await.unwrap();
    assert!(
        alert(&rig.lab, &rig.karl.id, "trace store refuses writes")
            .await
            .is_some(),
        "the writer never tried"
    );
    windows.stop();
    let until = tokio::time::Instant::now() + SOON;
    while !catch.writer_ended(&rig.karl.id) {
        assert!(tokio::time::Instant::now() < until, "the writer goes on");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop((catch, tasks));
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..3]));
    assert_eq!(std::fs::read(&copy).unwrap(), with_newlines(&lines[3..5]));
    take_commits(&rig, &refused).await;
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 5 named", |r| r.last_n == 5).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..5]));
    copy_gone(&rig, &row.feed_id).await;
    assert!(aside_alerts(&rig).await.is_empty());
    assert!(rig.breaks(&row.feed_id).await.is_empty());
}

/// One start for each of `points`, killed there.
async fn killed_at(rig: &Rig, points: &[&'static str]) {
    use super::catch::DIE_AT;
    for point in points {
        DIE_AT.with(|d| d.set(Some(point)));
        let killed = async {
            while DIE_AT.with(|d| d.get()).is_some() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            _ = start_on(rig, crate::traceview::TraceViews::new()) => panic!("{point}: went on"),
            killed = tokio::time::timeout(SOON, killed) => killed.unwrap(),
        }
    }
}

/// **A start that is killed between its writes, and the next one too, loses
/// no line** (Spec 7.11; issue #643): the copy that a start writes over an
/// older one holds every line of it that the catalog lacks, and a whole copy
/// stands at every moment. Line 6 comes to the run's file once lines 4 and 5
/// stand in the copy alone, so a new copy is made.
///
/// Perturbations: in `recover_feed`, take no line from the copy that stands;
/// in `keep_again`, write over the copy that stands in place of a second
/// name. The lines are then lost.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn starts_killed_between_their_writes_lose_no_line_taken_again() {
    let Some(mut rig) = rig().await else { return };
    let (mut lines, row, two) = two_past_the_catalog(&mut rig).await;
    killed_at(&rig, &["part", "copy", "cut"]).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..3]));
    lines.push(line(6, &sha256_hex(&lines[4]), &event(4)));
    append(&two, &with_newlines(&lines[5..6]));
    killed_at(&rig, &["part", "part", "copy", "cut", "cut"]).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..3]));
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 6 named", |r| r.last_n == 6).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..6]));
    copy_gone(&rig, &row.feed_id).await;
    assert!(!rig.file(&row.feed_id, "again.ndjson.part").exists());
    assert!(aside_alerts(&rig).await.is_empty());
}

/// **A number that the catalog has passed names no line** (Spec 7.11): lines 4
/// and 5 stand in the copy alone, the start cannot make the feed's next copy,
/// and the service, which holds neither, says them gone and brings line 6. The
/// next start sets the copy aside with its alert.
///
/// Perturbation: in `only_in_the_copy`, pass over each line of a number below
/// the run's last. The copy is then removed, and the lines stand nowhere.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn a_copy_whose_lines_were_said_gone_is_set_aside() {
    let Some(mut rig) = rig().await else { return };
    let (lines, row, _) = two_past_the_catalog(&mut rig).await;
    killed_at(&rig, &["cut"]).await;
    let catch = rig.lab.listener.catch().unwrap();
    catch.gone(&rig.karl.id, I01, 6).await.unwrap();
    let six = line(6, &sha256_hex(&lines[4]), &event(4));
    catch.line(&rig.karl.id, I01, 6, six).await.unwrap();
    rig.wait_feed("line 6 named", |r| r.last_n == 6).await;
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    let held = [("again.ndjson".to_owned(), with_newlines(&lines[3..5]))];
    assert_eq!(aside(&rig, &row.feed_id), held);
    assert_eq!(aside_alerts(&rig).await.len(), 1);
    assert!(!rig.file(&row.feed_id, "again.ndjson").exists());
}

/// **A line of a copy that the catalog names by now is passed over** (Spec
/// 7.11), as after a stop between the commit and the copy's removal: the
/// line after it is taken again, and a copy with nothing else is removed, in
/// an earlier feed too, with no alert. A copy that holds another line is set
/// aside first, and the line that continues is taken from it all the same.
///
/// Perturbation: in `only_in_the_copy`, read no file. Both copies are then
/// set aside with an alert. Answer false: the odd line is destroyed.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn a_copy_left_behind_gives_only_what_the_catalog_lacks() {
    let Some(mut rig) = rig().await else { return };
    let bodies = [feed(I01), RUN.into(), event(1), END.into()];
    let old = store_lines(&mut rig, &chain(1, ZEROS, &bodies)).await;
    let left = rig.file(&old.feed_id, "again.ndjson");
    std::fs::write(&left, with_newlines(&chain(1, ZEROS, &bodies)[2..])).unwrap();
    rig.instance(I02).await;
    let bodies = [feed(I02), RUN.into(), event(1), event(2), event(3)];
    let now = chain(1, ZEROS, &bodies);
    for (i, bytes) in now.iter().take(3).enumerate() {
        rig.send(I02, i as u64 + 1, bytes).await;
    }
    rig.stored(I02, 3).await;
    let latest = rig.feed().await.feed_id;
    let copy = rig.file(&latest, "again.ndjson");
    std::fs::write(&copy, with_newlines(&now[1..4])).unwrap();
    let _first = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 4 named", |r| r.last_n == 4).await;
    copy_gone(&rig, &latest).await;
    assert!(!left.exists(), "the earlier feed's copy stands");
    assert!(aside_alerts(&rig).await.is_empty());
    let odd = with_newlines(&[now[4].clone(), line(9, ZEROS, &event(9))]);
    std::fs::write(&copy, &odd).unwrap();
    let _second = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 5 named", |r| r.last_n == 5).await;
    copy_gone(&rig, &latest).await;
    assert_eq!(aside(&rig, &latest), [("again.ndjson".to_owned(), odd)]);
    assert_eq!(aside_alerts(&rig).await.len(), 1);
    assert_eq!(
        std::fs::read(rig.file(&latest, "run-2.ndjson")).unwrap(),
        with_newlines(&now[1..5])
    );
}

/// **A copy that cannot be read is set aside with its alert** (Spec 7.11),
/// and stops neither its own feed nor another: here one with no right to
/// read in the latest feed, whose file holds line 4, and one that is a folder
/// in the earlier. What stands aside and cannot be read stops no later one.
///
/// Perturbation: in `recover_feed`, answer a copy that cannot be read as the
/// feed's fault. It then stands, and no alert says it set aside.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn a_copy_that_cannot_be_read_is_set_aside_and_stops_no_feed() {
    let Some(mut rig) = rig().await else { return };
    let bodies = [feed(I01), RUN.into(), event(1), END.into()];
    let old = store_lines(&mut rig, &chain(1, ZEROS, &bodies)).await;
    rig.instance(I02).await;
    let now = chain(1, ZEROS, &[feed(I02), RUN.into(), event(1), event(2)]);
    for (i, bytes) in now.iter().take(3).enumerate() {
        rig.send(I02, i as u64 + 1, bytes).await;
    }
    rig.stored(I02, 3).await;
    let latest = rig.feed().await.feed_id;
    std::fs::create_dir(rig.file(&old.feed_id, "again.ndjson")).unwrap();
    let copy = rig.file(&latest, "again.ndjson");
    std::fs::write(&copy, b"no line at all\n").unwrap();
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o000)).unwrap();
    append(
        &rig.file(&latest, "run-2.ndjson"),
        &with_newlines(&now[3..4]),
    );
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 4 named", |r| r.last_n == 4).await;
    copy_gone(&rig, &latest).await;
    let stands_aside = || {
        let held = std::fs::read_dir(rig.file(&latest, "aside")).unwrap();
        held.count()
    };
    assert_eq!(stands_aside(), 1);
    assert!(!rig.file(&old.feed_id, "again.ndjson").exists());
    let moved = std::fs::read_dir(rig.file(&old.feed_id, "aside")).unwrap();
    assert_eq!(moved.count(), 1);
    assert_eq!(aside_alerts(&rig).await.len(), 2);
    std::fs::write(&copy, b"no line at all\n").unwrap();
    let _second = started(&rig, super::catch::AGENT_BYTES).await;
    assert_eq!(stands_aside(), 2);
    assert!(!copy.exists());
    assert!(rig.breaks(&old.feed_id).await.is_empty());
    assert!(rig.breaks(&latest).await.is_empty());
}

/// **Where the copy cannot be written nothing is cut** (Spec 7.11), and that
/// is the feed's fault: the copy's second name is taken by a folder. **Where
/// the copy that stands holds the lines no new one is needed**, and they are
/// taken again all the same.
///
/// Perturbations: in `recover_feed`, pass over a `keep_again` that fails. The
/// run's file is then cut. Make a new copy each time: line 5 is never named.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn where_the_copy_cannot_be_written_nothing_is_cut() {
    let Some(mut rig) = rig().await else { return };
    let (lines, row, two) = two_past_the_catalog(&mut rig).await;
    std::fs::create_dir(rig.file(&row.feed_id, "again.ndjson.part")).unwrap();
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..5]));
    let breaks = rig.breaks(&row.feed_id).await;
    assert_eq!(breaks.len(), 1);
    let said = &breaks[0].said;
    assert!(
        said.contains("(is a directory). Nothing of them was deleted"),
        "{said}"
    );
    cut(&two, with_newlines(&lines[1..3]).len() as u64);
    let copy = rig.file(&row.feed_id, "again.ndjson");
    std::fs::write(&copy, with_newlines(&lines[3..5])).unwrap();
    let _second = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 5 named", |r| r.last_n == 5).await;
    assert_eq!(std::fs::read(&two).unwrap(), with_newlines(&lines[1..5]));
}

/// **A run's file that no row names stands until the copy of its lines does**
/// (Spec 7.11): it holds lines 5 and 6, which continue the catalog, and line 8,
/// which does not, so it is set aside too. The copy cannot be written at two
/// starts, and the third names both lines. What stands aside is one file.
///
/// Perturbation: in `recover_feed`, move such a file aside in place of a copy of
/// it: lines 5 and 6 then stand where no later start reads them. Left where it
/// is after the copy stands, it is seen by nothing here, since the writer's
/// first write cuts what is past the catalog.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn a_file_set_aside_stands_until_its_lines_are_copied() {
    let Some(mut rig) = rig().await else { return };
    let mut bodies = vec![feed(I01), RUN.into(), event(1), END.into(), RUN.into()];
    bodies.extend([event(2), event(3), event(4)]);
    let lines = chain(1, ZEROS, &bodies);
    let row = store_lines(&mut rig, &lines[..4]).await;
    let five = rig.file(&row.feed_id, "run-5.ndjson");
    let mut whole = with_newlines(&lines[4..6]);
    whole.extend(with_newlines(&lines[7..8]));
    append(&five, &whole);
    let part = rig.file(&row.feed_id, "again.ndjson.part");
    std::fs::create_dir(&part).unwrap();
    let held = [("run-5.ndjson".to_owned(), whole.clone())];
    for start in 1..=2 {
        let _catch = started(&rig, super::catch::AGENT_BYTES).await;
        assert_eq!(std::fs::read(&five).unwrap(), whole, "start {start}");
        assert_eq!(aside(&rig, &row.feed_id), held, "start {start}");
        assert_eq!(rig.feed().await.last_n, 4);
    }
    std::fs::remove_dir(&part).unwrap();
    let _catch = started(&rig, super::catch::AGENT_BYTES).await;
    rig.wait_feed("line 6 named", |r| r.last_n == 6).await;
    assert_eq!(std::fs::read(&five).unwrap(), with_newlines(&lines[4..6]));
    assert_eq!(aside(&rig, &row.feed_id), held);
    copy_gone(&rig, &row.feed_id).await;
}

/// **A copy that could not be removed is removed after a later commit** (Spec
/// 7.11), and after one that holds no line too, as a quiet agent's: the feed's
/// folder takes no change while lines 4 and 5 are named.
///
/// Perturbations: in `again_named`, forget the copy whether or not it was
/// removed. It then stands after line 6. Look at a commit with a line alone:
/// it then stands after the `idle`.
///
/// conforms: web-the-lines-taken-again-stand-on-the-drive-until-named
#[tokio::test]
async fn a_copy_that_could_not_be_removed_goes_at_a_later_commit() {
    for quiet in [false, true] {
        goes_at_a_later_commit(quiet).await;
    }
}

async fn goes_at_a_later_commit(quiet: bool) {
    let Some(mut rig) = rig().await else { return };
    let (lines, row, _) = two_past_the_catalog(&mut rig).await;
    let refused = refuse_commits(&rig, &row.feed_id, 0.0).await;
    let catch = started(&rig, super::catch::AGENT_BYTES).await;
    let folder = rig.file(&row.feed_id, "again.ndjson");
    let folder = folder.parent().unwrap().to_owned();
    let held = ReadOnly::of(&folder);
    take_commits(&rig, &refused).await;
    rig.wait_feed("line 5 named", |r| r.last_n == 5).await;
    // The removal comes after the commit that names line 5.
    let until = tokio::time::Instant::now() + SOON;
    while catch.total_held() != 0 {
        assert!(tokio::time::Instant::now() < until, "lines still held");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(folder.join("again.ndjson").exists());
    drop(held);
    if quiet {
        catch.idle(&rig.karl.id, I01, 6).await.unwrap();
    } else {
        let six = line(6, &sha256_hex(&lines[4]), &event(4));
        let out = catch.line(&rig.karl.id, I01, 6, six).await;
        assert!(out.is_ok());
        rig.wait_feed("line 6 named", |r| r.last_n == 6).await;
    }
    copy_gone(&rig, &row.feed_id).await;
}

/// The refusal that ends a connection whose feed could not be read, and the
/// close that follows it. **The opening's `trace_full` may come between the
/// two**: it is asked in a task of its own, and an admin-con that was refused
/// reads no more.
async fn refused_and_closed(fake: &mut Fake) {
    loop {
        match fake.recv().await {
            Some(ToClient::Refusal { reason }) => {
                assert_eq!(reason, super::frames::Refusal::StoreUnavailable);
                break;
            }
            Some(_) => {}
            None => panic!("no refusal before the close, or no close"),
        }
    }
    while let Some(frame) = fake.recv().await {
        assert!(
            matches!(frame, ToClient::TraceFull { .. }),
            "after the refusal: {frame:?}"
        );
    }
    assert!(fake.closed().await);
}

/// **A catalog that cannot be read at a connection's opening, or at the
/// instance it reports, ends the connection** (Spec 7.11), and the next one
/// carries the feed.
///
/// Perturbation: in the listener, keep the connection where `feed_next` fails:
/// the first refusal never comes. Keep it where the catch refuses a report:
/// the second never comes.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn a_catalog_that_cannot_be_read_ends_the_connection() {
    let Some(mut rig) = rig().await else { return };
    let catch = rig.lab.listener.catch().unwrap();

    // At the opening, of an agent whose feed the catch has not read.
    let lena = rig.lab.register("lena").await;
    catch.fail_next_read();
    let mut fake = rig.lab.connect(&lena.admin).await;
    fake.send(hello(&lena.name)).await;
    refused_and_closed(&mut fake).await;
    rig.lab
        .wait_for(&lena.id, "gone", |a| !a.admin.connected)
        .await;
    let (_fake, next) = feed_connection(&rig.lab, &lena).await;
    assert!(
        matches!(
            next,
            ToClient::FeedNext {
                instance: None,
                next: 1
            }
        ),
        "{next:?}"
    );

    // At a new instance's report.
    catch.fail_next_read();
    rig.instance(I01).await;
    refused_and_closed(&mut rig.fake).await;
    rig.lab
        .wait_for(&rig.karl.id, "gone", |a| !a.admin.connected)
        .await;
    rig.fake = feed_connection(&rig.lab, &rig.karl).await.0;
    rig.instance(I01).await;
    rig.send(I01, 1, &line(1, ZEROS, &feed(I01))).await;
    rig.stored(I01, 1).await;
}

/// The store refuses every commit of the feed: an update of its catalog row,
/// or a `twice` break of it, raises, after `held` seconds. No other break is
/// refused, so a test that fails leaves no later start unable to keep its
/// losses.
async fn refuse_commits(rig: &Rig, feed_id: &str, held: f32) -> String {
    let name = format!("refuse_{}", &feed_id[3..]);
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "CREATE FUNCTION {name}() RETURNS trigger AS $$ BEGIN \
         IF NEW.feed_id = '{feed_id}' THEN PERFORM pg_sleep({held}); \
         RAISE EXCEPTION 'refused for the test'; END IF; \
         RETURN NEW; END $$ LANGUAGE plpgsql; \
         CREATE TRIGGER {name} BEFORE UPDATE ON trace.feed \
         FOR EACH ROW EXECUTE FUNCTION {name}(); \
         CREATE TRIGGER {name} BEFORE INSERT ON trace.break \
         FOR EACH ROW WHEN (NEW.kind = 'twice') EXECUTE FUNCTION {name}();"
    )))
    .execute(&rig.lab.store.pool)
    .await
    .unwrap();
    name
}

async fn take_commits(rig: &Rig, name: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DROP TRIGGER {name} ON trace.feed; DROP TRIGGER {name} ON trace.break; \
         DROP FUNCTION {name}();"
    )))
    .execute(&rig.lab.store.pool)
    .await
    .unwrap();
}

/// **One `idle` of a feed waits while the store refuses** (Spec 7.11), the
/// newest, one that came while a batch was written among them.
///
/// Perturbation: in `Catch::idle`, keep the older `idle`s. The queue then
/// holds more than one.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn one_idle_of_a_feed_waits_while_the_store_refuses() {
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1)]);
    let row = store_lines(&mut rig, &lines).await;
    let catch = rig.lab.listener.catch().unwrap();
    let refused = refuse_commits(&rig, &row.feed_id, 0.3).await;
    for _ in 0..50 {
        catch.idle(&rig.karl.id, I01, 4).await.unwrap();
    }
    assert_eq!(catch.queued(&rig.karl.id).0, 1);
    // Across tries of the writer, each taking the queue and putting it back,
    // with one more `idle` while it holds the batch.
    let until = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < until {
        if catch.queued(&rig.karl.id).0 == 0 {
            catch.idle(&rig.karl.id, I01, 5).await.unwrap();
        }
        assert!(catch.queued(&rig.karl.id).0 <= 1);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    take_commits(&rig, &refused).await;
    rig.wait_feed("the newest idle kept", |r| r.last_idle_next == Some(5))
        .await;
}

/// **At most 1024 breaks of an agent wait while the store refuses** (Spec
/// 7.11): the ones past them are counted, one break says how many and from
/// which line to which, and once there is room a break is kept by itself
/// again.
///
/// Perturbation: in `Catch::keep_break`, queue every break: the queue passes
/// 1024 and no count stands. In `writer`, leave `breaks` as it is at a commit:
/// the last break is then counted, and no row says it by itself.
///
/// conforms: web-the-catch-is-bounded-and-asks-again-alone
#[tokio::test]
async fn breaks_past_the_bound_are_counted_and_said_as_one() {
    use super::catch::BREAKS_QUEUED;
    let Some(mut rig) = rig().await else { return };
    let lines = chain(1, ZEROS, &[feed(I01), RUN.into(), event(1)]);
    let row = store_lines(&mut rig, &lines).await;
    let catch = rig.lab.listener.catch().unwrap();
    let refused = refuse_commits(&rig, &row.feed_id, 0.0).await;
    let mut prev = sha256_hex(&lines[2]);
    for n in 4..=6 {
        let bytes = line(n, &prev, &event(n));
        prev = sha256_hex(&bytes);
        catch.line(&rig.karl.id, I01, n, bytes).await.unwrap();
    }
    // Lines 4 to 6 wait, so a line of their numbers is compared with them.
    let again = |i: usize| {
        let n = match i {
            _ if i < BREAKS_QUEUED => 4,
            _ if i < BREAKS_QUEUED + 3 => 5,
            _ => 6,
        };
        (n, line(n, ZEROS, &event(1000 + i as u64)))
    };
    for i in 0..BREAKS_QUEUED + 6 {
        let (n, bytes) = again(i);
        catch.line(&rig.karl.id, I01, n, bytes).await.unwrap();
    }
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let (_, breaks, counts) = catch.queued(&rig.karl.id);
        assert!(breaks <= BREAKS_QUEUED, "{breaks} breaks wait");
        // One that a refused write held, and one for what came since.
        assert!(counts <= 2, "{counts} counts wait");
        if breaks == BREAKS_QUEUED && counts > 0 {
            break;
        }
        assert!(tokio::time::Instant::now() < until, "{breaks} {counts}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    take_commits(&rig, &refused).await;
    rig.wait_feed("line 6 stored", |r| r.last_n == 6).await;
    let kept = rig.breaks(&row.feed_id).await;
    let said: Vec<_> = kept
        .iter()
        .filter(|b| b.said.starts_with("breaks not kept"))
        .collect();
    assert_eq!(kept.len(), BREAKS_QUEUED + said.len());
    assert!((1..=2).contains(&said.len()), "{said:?}");
    let mut counted = 0;
    let mut lines = Vec::new();
    for b in &said {
        let words = b.said.strip_prefix("breaks not kept each by itself: ");
        let (count, rest) = words.unwrap().split_once(", from line ").unwrap();
        let (lowest, rest) = rest.split_once(" to line ").unwrap();
        let (highest, why) = rest.split_once(": ").unwrap();
        assert_eq!(
            why,
            "1024 breaks of this agent already waited for the trace store"
        );
        assert_eq!((b.n.to_string().as_str(), b.kind), (lowest, "twice"));
        counted += count.parse::<u64>().unwrap();
        lines.extend([lowest, highest]);
    }
    assert_eq!(counted, 6, "each is counted once: {said:?}");
    let (lowest, highest) = (lines.iter().min(), lines.iter().max());
    assert_eq!((lowest, highest), (Some(&"5"), Some(&"6")));
    // The choice of the next pack reads that row's words.
    let runs = rig.lab.store.runs_to_pack(&rig.karl.id).await.unwrap();
    assert_eq!(runs.iter().map(|r| r.follows).collect::<Vec<_>>(), [None]);
    catch
        .line(&rig.karl.id, I01, 6, line(6, ZEROS, &event(7)))
        .await
        .unwrap();
    let until = tokio::time::Instant::now() + SOON;
    while rig.breaks(&row.feed_id).await.len() < kept.len() + 1 {
        assert!(tokio::time::Instant::now() < until, "the break never kept");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let last = rig.breaks(&row.feed_id).await;
    assert_eq!(
        last.iter()
            .filter(|b| b.said == "line 6 came twice with different bytes")
            .count(),
        1
    );
}

/// **An instance that comes back stops no later one** (#702): the agent's
/// machine was set back, so its service names the first instance again. The
/// second's feed stands as it is, the alert and the page say that nothing is
/// caught, and the third instance's lines are stored.
///
/// Perturbations: ask the store for no earlier feed of the instance, and the
/// third instance's lines are never stored; leave `came_back` standing at a
/// new instance, and the page still says that nothing is caught.
#[tokio::test]
async fn an_instance_that_comes_back_stops_no_later_one() {
    let Some(mut rig) = rig().await else {
        return;
    };
    for instance in [I01, I02] {
        rig.instance(instance).await;
        let lines = chain(1, ZEROS, &[feed(instance), RUN.into(), event(1)]);
        for (i, bytes) in lines.iter().enumerate() {
            rig.send(instance, i as u64 + 1, bytes).await;
        }
        rig.stored(instance, 3).await;
    }
    let stood = rig.feed().await;
    rig.instance(I01).await;
    let said = alert(
        &rig.lab,
        &rig.karl.id,
        "trace of an earlier state not caught",
    )
    .await;
    assert!(said.is_some_and(|s| s.contains(I01)), "no alert of it");
    let catch = rig.lab.listener.catch().unwrap();
    assert!(catch.standing(&rig.karl.id).came_back);
    assert_eq!(rig.feed().await, stood);

    rig.instance(I03).await;
    let lines = chain(1, ZEROS, &[feed(I03), RUN.into(), event(1)]);
    for (i, bytes) in lines.iter().enumerate() {
        rig.send(I03, i as u64 + 1, bytes).await;
    }
    rig.stored(I03, 3).await;
    assert!(!catch.standing(&rig.karl.id).came_back);
}
