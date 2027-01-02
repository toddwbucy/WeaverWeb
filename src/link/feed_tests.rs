//! **The trace's feed at version 11** (Spec 7.11, 8): the client against the
//! recorded exchanges, admin-con against a fake server and the fake service
//! replaying them, and the listener's half against a fake connector. No test
//! reaches a service or an agent.

use super::admin_con::{self, AdminConConfig};
use super::fake_feed::{self, Served};
use super::fake_server::FakeServer;
use super::fake_service::FakeService;
use super::feed_parts::Parts;
use super::frames::{
    FEED_PART_BYTES, FromClient, Line, LineReader, Plane, Principal, Refusal, ToClient, capability,
};
use super::service_invoker::ServiceInvoker;
use super::tests::{Lab, SOON};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use weaver_connectors::link::admin_con_rig::{GRACE, Running};
use weaver_connectors::link::feed_rig::*;

/// admin-con against the fake server, its service the fake.
struct Rig {
    _server: FakeServer,
    fake: FakeService,
    con: Running,
    reader: LineReader<tokio::io::ReadHalf<super::fake_server::ServerStream>>,
    write: tokio::io::WriteHalf<super::fake_server::ServerStream>,
    hello: FromClient,
    /// How many of the rig's own `show`s are asked and not landed.
    owed: usize,
    /// Frames read while one was waited for, for [`Rig::next`].
    kept: std::collections::VecDeque<FromClient>,
}

/// The id of the rig's own `show`s, which no test names.
const OPENING: u64 = 1_000_000;

impl Rig {
    async fn start(feeds: Vec<Served>, idle: Duration, drain: Duration) -> Self {
        let server = FakeServer::start().await;
        let fake = fake_feeding(&["show", "validate"]);
        fake.with(|s| {
            s.feeds = feeds.into();
            s.feed_idle = idle;
        });
        let link = server.link(Plane::Admin);
        let invoker = Arc::new(ServiceInvoker::new(
            &fake.socket,
            &link.agent,
            admin_con::VERB_BOUND,
        ));
        let cfg = AdminConConfig {
            link,
            admin_socket: Some(fake.socket.clone()),
            models_dir: None,
            transfer_pace: Default::default(),
            verb_bound: admin_con::VERB_BOUND,
            check_bound: admin_con::CHECK_BOUND,
            stop_grace: GRACE,
            grants_bound: Duration::from_secs(super::client::HELLO_SECS),
            drain_bound: drain,
            replay_waits: Default::default(),
        };
        let con = Running::start(cfg, invoker);
        let (hello, reader, write) = server.admit_hello(15).await;
        let mut rig = Self {
            _server: server,
            fake,
            con,
            reader,
            write,
            hello,
            owed: 0,
            kept: Default::default(),
        };
        rig.ask_opening_show().await;
        rig
    }

    /// An ordinary ask goes only once the rig's own `show`s have landed:
    /// admin-con holds it until then, and a test that waits on the service
    /// reads no frame meanwhile.
    async fn send(&mut self, frame: ToClient) {
        if matches!(frame, ToClient::Verb { .. }) {
            while self.owed > 0 {
                if let Some(frame) = self.read().await {
                    self.kept.push_back(frame);
                }
            }
        }
        self.write(frame).await;
    }

    async fn write(&mut self, frame: ToClient) {
        let mut line = serde_json::to_vec(&frame).unwrap();
        line.push(b'\n');
        self.write.write_all(&line).await.unwrap();
        self.write.flush().await.unwrap();
    }

    /// The next frame of the trace or of a verb's answer, heartbeats and
    /// entries passed over.
    async fn next(&mut self) -> FromClient {
        loop {
            if let Some(frame) = self.kept.pop_front() {
                return frame;
            }
            if let Some(frame) = self.read().await {
                return frame;
            }
        }
    }

    /// One frame read, none where it is not the test's: a heartbeat, an entry,
    /// or the answer of the rig's own `show`, which is landed.
    async fn read(&mut self) -> Option<FromClient> {
        let line = match tokio::time::timeout(SOON * 2, self.reader.next())
            .await
            .expect("a frame")
        {
            Line::Frame(line) => line,
            other => panic!("the connection ended: {other:?}"),
        };
        match serde_json::from_str::<FromClient>(&line).unwrap() {
            FromClient::Heartbeat | FromClient::Entry { .. } => None,
            FromClient::Verb { id: OPENING, .. } => {
                self.write(ToClient::Landed { id: OPENING }).await;
                self.owed -= 1;
                None
            }
            frame @ FromClient::Door { open: true, .. } => {
                self.ask_opening_show().await;
                Some(frame)
            }
            frame => Some(frame),
        }
    }

    /// **The `show` the server asks at the admission and at each opening of the
    /// door** (toddwbucy/WeaverAgent#1168): admin-con opens the feed, and runs
    /// an ordinary ask, only once it has landed.
    async fn ask_opening_show(&mut self) {
        self.owed += 1;
        self.write(ToClient::Verb {
            id: OPENING,
            verb: "show".into(),
            principal: Principal::Server,
        })
        .await;
    }

    /// The trace's lines relayed, joined from their parts, until `count`.
    async fn lines(&mut self, count: usize) -> Vec<super::feed_parts::Line> {
        let mut parts = Parts::default();
        let mut lines = Vec::new();
        while lines.len() < count {
            match self.next().await {
                FromClient::Feed {
                    instance,
                    n,
                    part,
                    parts: of,
                    conn,
                    bytes,
                } => {
                    if let Some(line) = parts.take(instance, n, part, of, conn, &bytes).unwrap() {
                        lines.push(line);
                    }
                }
                FromClient::FeedIdle { .. }
                | FromClient::FeedInstance { .. }
                | FromClient::Door { .. } => {}
                other => panic!("expected a feed part, got {other:?}"),
            }
        }
        lines
    }

    /// What admin-con sent the service on its trace connections.
    fn heard(&self) -> Vec<String> {
        self.fake.with(|s| {
            s.feed_heard
                .iter()
                .map(|(_, line)| String::from_utf8_lossy(line).trim_end().to_owned())
                .collect()
        })
    }
}

/// **The I01 row's trace connection, its four lines.** The row was recorded at
/// version 11, so it is opened as the service of today opens one.
pub(super) fn i01() -> (Served, Vec<Vec<u8>>) {
    let recorded = fake_feed::load("I01-event_bytes_verbatim.ndjson").served("c2");
    let served = Served {
        closes: recorded.closes,
        ..served(recorded.lines)
    };
    let lines = served
        .lines
        .iter()
        .map(|l| l.strip_suffix(b"\n").unwrap().to_vec())
        .collect();
    (served, lines)
}

/// **At version 11 admin-con states `feed`, says hello with the door
/// closed, and opens the trace only at the server's word**: then the
/// door's opening with no boundary, the instance, and each recorded line
/// whole, its bytes as the service sent them. `taken` goes out only for
/// what the server stored, of the instance carried, and `from` again only
/// at the server's `feed_from`.
///
/// Perturbation: in `FeedDoor::stored`, keep a `feed_stored` of any
/// instance. The acknowledgment of the other instance is then sent as
/// `taken` 4, and the test fails at the heard lines.
///
/// conforms: web-admin-con-sends-taken-only-for-what-the-server-stored
#[tokio::test]
async fn at_version_11_admin_con_relays_the_feed_whole_and_reports_taken_only_once_stored() {
    let (served, want) = i01();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_secs(60),
        admin_con::DRAIN_BOUND,
    )
    .await;
    let FromClient::Hello {
        door, capabilities, ..
    } = &rig.hello
    else {
        panic!("not a hello");
    };
    assert_eq!(*door, Some(false));
    assert!(
        capabilities
            .as_ref()
            .unwrap()
            .iter()
            .any(|c| c == capability::FEED)
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        rig.heard().is_empty(),
        "no trace connection before the server's word"
    );
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    match rig.next().await {
        FromClient::Door { open: true, .. } => {}
        other => panic!("expected the door's opening, got {other:?}"),
    }
    match rig.next().await {
        FromClient::FeedInstance { instance } => assert_eq!(instance, I01),
        other => panic!("expected the instance, got {other:?}"),
    }
    let lines = rig.lines(want.len()).await;
    for (line, want) in lines.iter().zip(&want) {
        assert_eq!(&line.bytes, want, "line {}", line.n);
        assert_eq!((line.instance.as_str(), line.conn), (I01, 1));
    }
    rig.send(ToClient::FeedStored {
        instance: "0123456789abcdef".into(),
        n: 4,
    })
    .await;
    rig.send(ToClient::FeedStored {
        instance: I01.into(),
        n: 2,
    })
    .await;
    rig.send(ToClient::FeedFrom {
        instance: I01.into(),
        n: 3,
    })
    .await;
    let until = tokio::time::Instant::now() + SOON;
    while rig.heard().len() < 3 && tokio::time::Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        rig.heard(),
        [
            r#"{"from":{"n":1}}"#,
            r#"{"taken":{"n":2}}"#,
            r#"{"from":{"n":3}}"#
        ]
    );
    rig.con.stop().await;
}

/// **A stored line the connection has not carried waits**: the contract
/// refuses a `taken` above the highest line sent on the connection, so the
/// server's acknowledgment is held, never sent early.
///
/// Two guards hold it, `FeedDoor::taken_due` and `Feed::taken`, each
/// alone enough. Perturbation: in both, drop the carried check. `taken` 3
/// then goes on a connection that carried nothing, and the test fails at
/// the heard lines.
///
/// conforms: web-admin-con-holds-taken-until-the-connection-carries-it
#[tokio::test]
async fn a_stored_line_the_connection_has_not_carried_waits() {
    let mut rig = Rig::start(
        vec![served(Vec::new())],
        Duration::from_millis(200),
        admin_con::DRAIN_BOUND,
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: Some(I01.into()),
        next: 4,
    })
    .await;
    assert!(matches!(
        rig.next().await,
        FromClient::Door { open: true, .. }
    ));
    assert!(matches!(rig.next().await, FromClient::FeedInstance { .. }));
    rig.send(ToClient::FeedStored {
        instance: I01.into(),
        n: 3,
    })
    .await;
    // Idles come and go; no line is carried.
    for _ in 0..2 {
        assert!(matches!(rig.next().await, FromClient::FeedIdle { .. }));
    }
    assert_eq!(
        rig.heard(),
        [r#"{"from":{"n":4}}"#],
        "the named instance's number"
    );
    rig.con.stop().await;
}

/// **Before a verb the drain waits for the `idle` naming the line after the
/// last relayed**, so the verb's answer follows every line the service held
/// when it was asked; **and past the drain's bound the verb is invoked
/// anyway**, its answer before the `idle` that comes later.
///
/// Perturbation: in `drain_feed`, return at once. The verb's answer then
/// comes before the `idle`, and the first half fails.
///
/// conforms: web-admin-con-drains-the-feed-to-its-idle-before-a-verb
#[tokio::test]
async fn the_drain_waits_for_the_idle_and_past_its_bound_invokes_anyway() {
    for (idle, drain, waits) in [
        (Duration::from_millis(1500), admin_con::DRAIN_BOUND, true),
        (Duration::from_secs(60), Duration::from_millis(800), false),
    ] {
        let (served, want) = i01();
        let mut rig = Rig::start(vec![served], idle, drain).await;
        rig.send(ToClient::FeedNext {
            instance: None,
            next: 1,
        })
        .await;
        rig.lines(want.len()).await;
        let asked = tokio::time::Instant::now();
        rig.send(ToClient::Verb {
            id: 2,
            verb: "validate".into(),
            principal: Principal::Server,
        })
        .await;
        let mut idled = false;
        loop {
            match rig.next().await {
                FromClient::FeedIdle { next, .. } => {
                    assert_eq!(next, 5);
                    idled = true;
                }
                FromClient::Verb { id: 2, .. } => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(idled, waits, "the idle before the answer");
        if !waits {
            assert!(asked.elapsed() >= drain, "invoked at the bound");
        }
        rig.con.stop().await;
    }
}

/// **A line past one part crosses in parts**, each within the link's
/// frame, and joins byte for byte at the server.
#[tokio::test]
async fn a_long_line_crosses_the_link_in_parts() {
    let line = big_line(1, 3 * FEED_PART_BYTES + 17);
    let mut rig = Rig::start(
        vec![served(vec![line.clone()])],
        Duration::from_secs(60),
        admin_con::DRAIN_BOUND,
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    let mut count = 0;
    let mut parts = Parts::default();
    let joined = loop {
        if let FromClient::Feed {
            instance,
            n,
            part,
            parts: of,
            conn,
            bytes,
        } = rig.next().await
        {
            assert_eq!(of, 4);
            count += 1;
            if let Some(line) = parts.take(instance, n, part, of, conn, &bytes).unwrap() {
                break line;
            }
        }
    };
    assert_eq!(count, 4);
    assert_eq!(joined.bytes, line.strip_suffix(b"\n").unwrap());
    rig.con.stop().await;
}

/// **The server names the feed's next line to an admin-con that states
/// `feed`, at the plane's opening and at each `feed_ask`**, takes its
/// door's opening with no boundary and no replay, and joins its parts;
/// **an admin-con that states no `feed` is refused any feed frame**, and
/// one whose part breaks the line's shape is refused.
///
/// Perturbation: in the listener, take the feed's frames whatever the hello
/// stated (drop the `if feeds` guards). The connection that stated no
/// `feed` is then not refused, and the last part fails.
///
/// conforms: web-link-takes-the-feed-only-where-the-hello-states-it
#[tokio::test]
async fn the_server_names_the_next_line_and_takes_the_feed_only_where_stated() {
    let Some(lab) = Lab::open().await else { return };
    let store = crate::test_dir::tempdir().unwrap();
    lab.listener
        .catch_into(super::catch::Config {
            dir: store.path().to_owned(),
            agent_bytes: super::catch::AGENT_BYTES,
            total_bytes: super::catch::TOTAL_BYTES,
        })
        .await
        .unwrap();
    let karl = lab.register("karl").await;
    let hello = |capabilities: Vec<String>| FromClient::Hello {
        agent: "karl".into(),
        plane: Plane::Admin,
        ceiling: Some(Vec::new()),
        door: Some(false),
        no_transfer: None,
        uid: None,
        capabilities: Some(capabilities),
    };
    let mut fake = lab.connect(&karl.admin).await;
    fake.send(hello(vec![capability::FEED.into()])).await;
    assert!(matches!(
        fake.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    match fake.recv().await {
        Some(ToClient::FeedNext { instance, next }) => assert_eq!((instance, next), (None, 1)),
        other => panic!("expected the feed's next line, got {other:?}"),
    }
    fake.send(FromClient::FeedAsk).await;
    assert!(matches!(
        fake.recv().await,
        Some(ToClient::FeedNext { next: 1, .. })
    ));
    fake.send(FromClient::Door {
        open: true,
        wall_ms: 1,
    })
    .await;
    lab.wait_for(&karl.id, "the door open", |a| a.trace_door == Some(true))
        .await;
    fake.send(FromClient::FeedInstance {
        instance: I01.into(),
    })
    .await;
    for frame in super::feed_door::parts(I01, 1, 1, &vec![b'a'; FEED_PART_BYTES + 1]) {
        fake.send(frame).await;
    }
    fake.send(FromClient::FeedIdle {
        instance: I01.into(),
        conn: 1,
        next: 2,
    })
    .await;
    // **The line joined is the catch's** (Spec 7.11): stored, and said so,
    // the `trace_full` the opening is asked taken wherever it comes, since
    // it is asked in a task of its own.
    let mut asked = false;
    let stored = loop {
        match fake.recv().await {
            Some(ToClient::TraceFull { .. }) => asked = true,
            other => break other,
        }
    };
    assert!(matches!(stored, Some(ToClient::FeedStored { n: 1, .. })));
    if !asked {
        assert!(
            matches!(fake.recv().await, Some(ToClient::TraceFull { .. })),
            "the opening is asked trace_full"
        );
    }
    // A part of another line inside one breaks the shape.
    let mut broken = super::feed_door::parts(I01, 2, 1, &vec![b'a'; FEED_PART_BYTES + 1]);
    broken.insert(1, super::feed_door::parts(I01, 3, 1, b"x").remove(0));
    for frame in broken {
        fake.send(frame).await;
    }
    fake.expect_refusal(Refusal::Malformed).await;
    lab.wait_for(&karl.id, "gone", |a| !a.admin.connected).await;
    let mut plain = lab.connect(&karl.admin).await;
    plain.send(hello(Vec::new())).await;
    assert!(matches!(
        plain.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    // It is named no line: the next frame is the refusal below.
    let early = tokio::time::timeout(Duration::from_millis(200), plain.recv()).await;
    assert!(early.is_err(), "nothing is sent: {early:?}");
    plain
        .send(FromClient::FeedInstance {
            instance: I01.into(),
        })
        .await;
    plain.expect_refusal(Refusal::Malformed).await;
}

/// The service's line `n` after `prev`, an event of the I01 row's shape.
fn later_line(n: u64, prev: &[u8]) -> Vec<u8> {
    let prev = super::admin_service::sha256_hex(prev.strip_suffix(b"\n").unwrap_or(prev));
    format!("{{\"n\":{n},\"prev\":\"{prev}\",\"event\":{{\"kind\":\"note\",\"sequence\":{n}}}}}\n")
        .into_bytes()
}

/// Poll the fake until `cond` holds.
async fn until(fake: &FakeService, what: &str, cond: impl Fn(&super::fake_service::State) -> bool) {
    let by = tokio::time::Instant::now() + SOON;
    while !fake.with(|s| cond(s)) {
        assert!(
            tokio::time::Instant::now() < by,
            "the fake never read {what}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// A `validate` held until `release` is notified.
fn held_validate(release: &Arc<tokio::sync::Notify>) -> super::fake_service::Script {
    let mut script =
        super::fake_service::Script::of(Some("validate"), super::fake_service::Act::State);
    script.release = Some(release.clone());
    script
}

/// **An `idle` read before the drain's start does not end it**: lines the
/// service wrote after it, while a verb ran and the feed was not read, are
/// read and relayed before the next verb is invoked.
///
/// Perturbation: in `drain_feed`, drop the read without waiting. The last
/// `idle` then ends the drain at once, and the `show`'s answer comes before
/// lines 5 and 6.
///
/// conforms: web-admin-con-drains-the-feed-to-its-idle-before-a-verb
#[tokio::test]
async fn an_idle_read_before_the_drain_does_not_end_it() {
    let (served, want) = i01();
    let last = served.lines.last().unwrap().clone();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_millis(300),
        Duration::from_millis(1500),
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    loop {
        if let FromClient::FeedIdle { next, .. } = rig.next().await {
            assert_eq!(next, 5);
            break;
        }
    }
    let release = Arc::new(tokio::sync::Notify::new());
    rig.fake.script(held_validate(&release));
    rig.send(ToClient::Verb {
        id: 2,
        verb: "validate".into(),
        principal: Principal::Server,
    })
    .await;
    until(&rig.fake, "the validate's start", |s| {
        s.runs.contains(&"start validate".to_owned())
    })
    .await;
    let five = later_line(5, &last);
    let six = later_line(6, &five);
    rig.fake.with(|s| s.feed_later.extend([five, six]));
    until(&rig.fake, "lines 5 and 6 written", |s| {
        s.feed_later_written == 2
    })
    .await;
    rig.send(ToClient::Verb {
        id: 3,
        verb: "show".into(),
        principal: Principal::Server,
    })
    .await;
    // The `show` queued behind the `validate` before it ends, so it is
    // served at the loop's top, before the feed is read again.
    tokio::time::sleep(Duration::from_millis(200)).await;
    release.notify_one();
    let mut relayed = Vec::new();
    loop {
        match rig.next().await {
            FromClient::Feed { n, part: 0, .. } => relayed.push(n),
            FromClient::Verb { id: 3, .. } => break,
            _ => {}
        }
    }
    assert_eq!(
        relayed,
        [5, 6],
        "the lines written since the idle, before the answer"
    );
    rig.con.stop().await;
}

/// **A `from` sent again makes the last `idle` stale**: a drain after it
/// waits for an `idle` naming the line after what the service sends again,
/// here to its bound, never ended by the `idle` read before.
///
/// Perturbation: in `FeedDoor::settle`, leave `caught` as it was after the
/// `from`. The drain then returns at once and the answer comes before any
/// `idle`.
#[tokio::test]
async fn a_from_sent_again_makes_the_last_idle_stale() {
    let (served, want) = i01();
    let again: Vec<Vec<u8>> = served.lines[2..].to_vec();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_millis(400),
        Duration::from_millis(1500),
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    loop {
        if let FromClient::FeedIdle { .. } = rig.next().await {
            break;
        }
    }
    rig.send(ToClient::FeedFrom {
        instance: I01.into(),
        n: 3,
    })
    .await;
    until(&rig.fake, "the from again", |s| {
        s.feed_heard
            .iter()
            .any(|(_, l)| l.starts_with(br#"{"from":{"n":3}}"#))
    })
    .await;
    // The service's answer: from line 3, those it holds.
    rig.fake.with(|s| s.feed_later.extend(again));
    rig.send(ToClient::Verb {
        id: 2,
        verb: "validate".into(),
        principal: Principal::Server,
    })
    .await;
    let mut idled = false;
    loop {
        match rig.next().await {
            FromClient::FeedIdle { .. } => idled = true,
            FromClient::Verb { id: 2, .. } => break,
            _ => {}
        }
    }
    assert!(idled, "the drain waited past the stale idle");
    rig.con.stop().await;
}

/// **What the server stored goes as `taken` while a verb runs** (Spec
/// 7.11): the service's buffer is freed for an `unload`'s leave, and the
/// `taken` relays nothing, so the answer's order holds.
///
/// Perturbation: in admin-con's loop, drop the `taken` while a verb is in
/// flight. The `taken` then waits for the answer, and the wait for it
/// fails.
///
/// conforms: web-admin-con-sends-taken-only-for-what-the-server-stored
#[tokio::test]
async fn a_taken_goes_out_while_a_verb_runs() {
    let (served, want) = i01();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_millis(300),
        admin_con::DRAIN_BOUND,
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    let release = Arc::new(tokio::sync::Notify::new());
    rig.fake.script(held_validate(&release));
    rig.send(ToClient::Verb {
        id: 2,
        verb: "validate".into(),
        principal: Principal::Server,
    })
    .await;
    until(&rig.fake, "the validate's start", |s| {
        s.runs.contains(&"start validate".to_owned())
    })
    .await;
    rig.send(ToClient::FeedStored {
        instance: I01.into(),
        n: 4,
    })
    .await;
    until(&rig.fake, "taken 4 while the verb runs", |s| {
        s.feed_heard
            .iter()
            .any(|(_, l)| l.starts_with(br#"{"taken":{"n":4}}"#))
    })
    .await;
    release.notify_one();
    loop {
        if let FromClient::Verb { id: 2, .. } = rig.next().await {
            break;
        }
    }
    rig.con.stop().await;
}

/// **A `feed_stored` between trace connections is kept for the last
/// instance, and the next opening carries that line again** (Spec 7.11):
/// its `from` is at most the stored line, so the `taken` the service
/// refuses above the highest line sent can go once it is read again.
///
/// Perturbation: in `FeedDoor::open`, take `from` from the server's number
/// alone. The opening then asks from 5, line 4 is never carried again, and
/// the heard lines fail.
#[tokio::test]
async fn a_line_stored_between_connections_is_carried_again_and_taken() {
    let (served, want) = i01();
    // The second connection: line 4, held since it was never taken.
    let again = Served {
        open: served.open.clone(),
        lines: vec![served.lines[3].clone()],
        closes: false,
    };
    let mut rig = Rig::start(
        vec![served, again],
        Duration::from_millis(300),
        admin_con::DRAIN_BOUND,
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    // The service closes the trace connection; the server's word comes
    // while none stands.
    rig.fake.with(|s| s.close_feeds = true);
    loop {
        if let FromClient::Door { open: false, .. } = rig.next().await {
            break;
        }
    }
    rig.fake.with(|s| s.close_feeds = false);
    rig.send(ToClient::FeedStored {
        instance: I01.into(),
        n: 4,
    })
    .await;
    loop {
        if let FromClient::FeedAsk = rig.next().await {
            break;
        }
    }
    rig.send(ToClient::FeedNext {
        instance: Some(I01.into()),
        next: 5,
    })
    .await;
    until(&rig.fake, "taken 4 on the second connection", |s| {
        s.feed_heard
            .iter()
            .any(|(c, l)| *c == 2 && l.starts_with(br#"{"taken":{"n":4}}"#))
    })
    .await;
    let second: Vec<String> = rig.fake.with(|s| {
        s.feed_heard
            .iter()
            .filter(|(c, _)| *c == 2)
            .map(|(_, l)| String::from_utf8_lossy(l).trim_end().to_owned())
            .collect()
    });
    assert_eq!(second, [r#"{"from":{"n":4}}"#, r#"{"taken":{"n":4}}"#]);
    rig.con.stop().await;
}

/// **A hello stating `feed` says its door closed**
/// (Spec 7.11, 8): one stating it with the door open is
/// refused as malformed.
///
/// Perturbation: in the listener, drop the check. The hello is then
/// answered, and the refusal's wait fails.
///
/// conforms: web-link-takes-the-feed-only-where-the-hello-states-it
#[tokio::test]
async fn a_hello_stating_feed_with_its_door_open_is_refused() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = lab.connect(&karl.admin).await;
    fake.send(FromClient::Hello {
        agent: "karl".into(),
        plane: Plane::Admin,
        ceiling: Some(Vec::new()),
        door: Some(true),
        no_transfer: None,
        uid: None,
        capabilities: Some(vec![capability::FEED.into()]),
    })
    .await;
    fake.expect_refusal(Refusal::Malformed).await;
}

/// **A line taken is not carried again**: an opening of the same instance
/// asks from the server's number once the stored line went as `taken`, so
/// the service is never asked for lines it freed.
///
/// Perturbation: in `FeedDoor::open`, drop the check of the highest
/// `taken` sent. The second connection then asks from 4, a line freed.
#[tokio::test]
async fn a_line_taken_is_not_carried_again() {
    let (served, want) = i01();
    let again = Served {
        open: served.open.clone(),
        lines: Vec::new(),
        closes: false,
    };
    let mut rig = Rig::start(
        vec![served, again],
        Duration::from_millis(300),
        admin_con::DRAIN_BOUND,
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    rig.send(ToClient::FeedStored {
        instance: I01.into(),
        n: 4,
    })
    .await;
    until(&rig.fake, "taken 4 on the first connection", |s| {
        s.feed_heard
            .iter()
            .any(|(c, l)| *c == 1 && l.starts_with(br#"{"taken":{"n":4}}"#))
    })
    .await;
    rig.fake.with(|s| s.close_feeds = true);
    loop {
        if let FromClient::Door { open: false, .. } = rig.next().await {
            break;
        }
    }
    rig.fake.with(|s| s.close_feeds = false);
    loop {
        if let FromClient::FeedAsk = rig.next().await {
            break;
        }
    }
    rig.send(ToClient::FeedNext {
        instance: Some(I01.into()),
        next: 5,
    })
    .await;
    until(&rig.fake, "the second connection's from", |s| {
        s.feed_heard.iter().any(|(c, _)| *c == 2)
    })
    .await;
    let second: Vec<String> = rig.fake.with(|s| {
        s.feed_heard
            .iter()
            .filter(|(c, _)| *c == 2)
            .map(|(_, l)| String::from_utf8_lossy(l).trim_end().to_owned())
            .collect()
    });
    assert_eq!(second, [r#"{"from":{"n":5}}"#]);
    rig.con.stop().await;
}

/// **A number 0 from the server is dropped** (the contract refuses a
/// `from` of 0): a `feed_stored` naming line 0 between connections leaves
/// the next opening's `from` the server's number.
///
/// Perturbation: in `take_feed_word`, drop the check of 0. The second
/// connection then asks from 0.
#[tokio::test]
async fn a_feed_stored_naming_line_0_is_dropped() {
    let (served, want) = i01();
    let again = Served {
        open: served.open.clone(),
        lines: Vec::new(),
        closes: false,
    };
    let mut rig = Rig::start(
        vec![served, again],
        Duration::from_millis(300),
        admin_con::DRAIN_BOUND,
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    rig.fake.with(|s| s.close_feeds = true);
    loop {
        if let FromClient::Door { open: false, .. } = rig.next().await {
            break;
        }
    }
    rig.fake.with(|s| s.close_feeds = false);
    rig.send(ToClient::FeedStored {
        instance: I01.into(),
        n: 0,
    })
    .await;
    loop {
        if let FromClient::FeedAsk = rig.next().await {
            break;
        }
    }
    rig.send(ToClient::FeedNext {
        instance: Some(I01.into()),
        next: 5,
    })
    .await;
    until(&rig.fake, "the second connection's from", |s| {
        s.feed_heard.iter().any(|(c, _)| *c == 2)
    })
    .await;
    let first = rig.fake.with(|s| {
        s.feed_heard
            .iter()
            .find(|(c, _)| *c == 2)
            .map(|(_, l)| String::from_utf8_lossy(l).trim_end().to_owned())
    });
    assert_eq!(first.as_deref(), Some(r#"{"from":{"n":5}}"#));
    rig.con.stop().await;
}

/// **An `idle` written before a `from` sent again is not relayed**
/// (Spec 7.11): the service goes on from the number named at once (the
/// contract's section 8.5.3), so its answer starts with a line at or
/// below the highest read when the `from` went. While a verb runs the feed
/// is not read, and the `idle` lines the service wrote then are read after
/// the `from`: relayed, the server would take one for an answer and let a
/// skip stand where the service still holds the line.
///
/// Perturbation: in `FeedDoor::read`, relay an `idle` read while a `from`
/// waits for its answer. The `idle` lines written while the verb ran then
/// come before line 3.
///
/// conforms: web-admin-con-drains-the-feed-to-its-idle-before-a-verb
#[tokio::test]
async fn an_idle_written_before_a_from_sent_again_is_not_relayed() {
    let (served, want) = i01();
    let again: Vec<Vec<u8>> = served.lines[2..].to_vec();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_millis(200),
        Duration::from_millis(1500),
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    let release = Arc::new(tokio::sync::Notify::new());
    rig.fake.script(held_validate(&release));
    rig.send(ToClient::Verb {
        id: 2,
        verb: "validate".into(),
        principal: Principal::Server,
    })
    .await;
    until(&rig.fake, "the validate's start", |s| {
        s.runs.contains(&"start validate".to_owned())
    })
    .await;
    rig.send(ToClient::FeedFrom {
        instance: I01.into(),
        n: 3,
    })
    .await;
    // Idle lines written while the verb runs and the feed is not read.
    tokio::time::sleep(Duration::from_millis(1000)).await;
    release.notify_one();
    loop {
        if let FromClient::Verb { id: 2, .. } = rig.next().await {
            break;
        }
    }
    until(&rig.fake, "the from again", |s| {
        s.feed_heard
            .iter()
            .any(|(_, l)| l.starts_with(br#"{"from":{"n":3}}"#))
    })
    .await;
    rig.fake.with(|s| s.feed_later.extend(again));
    let mut parts = Parts::default();
    loop {
        match rig.next().await {
            FromClient::FeedIdle { next, .. } => {
                panic!("an idle naming line {next} came before the from's answer")
            }
            FromClient::Feed {
                instance,
                n,
                part,
                parts: of,
                conn,
                bytes,
            } => {
                if let Some(line) = parts.take(instance, n, part, of, conn, &bytes).unwrap() {
                    assert_eq!(line.n, 3, "the from's answer starts at line 3");
                    break;
                }
            }
            _ => {}
        }
    }
    // The answer read, the next idle is relayed again.
    loop {
        if let FromClient::FeedIdle { next, .. } = rig.next().await {
            assert_eq!(next, 5);
            break;
        }
    }
    rig.con.stop().await;
}

/// **An `idle` naming line 0 is not relayed** (Spec 7.11): lines are
/// numbered from 1, so it is the service's defect, and the server's
/// catalog could not hold it.
///
/// Perturbation: in `FeedDoor::read`, relay an `idle` naming 0. It then
/// comes after the first `idle` naming line 5.
///
/// conforms: web-admin-con-drains-the-feed-to-its-idle-before-a-verb
#[tokio::test]
async fn an_idle_naming_line_0_is_not_relayed() {
    let (served, want) = i01();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_millis(200),
        Duration::from_millis(1500),
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    loop {
        if let FromClient::FeedIdle { .. } = rig.next().await {
            break;
        }
    }
    rig.fake.with(|s| {
        s.feed_later
            .push_back(b"{\"idle\":{\"next\":0}}\n".to_vec())
    });
    until(&rig.fake, "the idle naming 0 written", |s| {
        s.feed_later_written == 1
    })
    .await;
    for _ in 0..2 {
        loop {
            if let FromClient::FeedIdle { next, .. } = rig.next().await {
                assert_eq!(next, 5, "an idle naming line {next} relayed");
                break;
            }
        }
    }
    rig.con.stop().await;
}

/// **A `from` the server's word owes goes before the drain reads** (Spec
/// 7.11): a second verb queued behind a first drains as soon as the first
/// answers, before the loop's own turn to send the `from`, and the `idle`
/// lines the service wrote while the first ran would be relayed though it
/// wrote them before reading the `from`.
///
/// Perturbation: in `drain_feed`, drop the `from` sent before the drain
/// reads. The `idle` lines written while the first verb ran then come
/// before line 3.
///
/// conforms: web-admin-con-drains-the-feed-to-its-idle-before-a-verb
#[tokio::test]
async fn a_from_owed_goes_before_a_queued_verb_drains() {
    let (served, want) = i01();
    let again: Vec<Vec<u8>> = served.lines[2..].to_vec();
    let mut rig = Rig::start(
        vec![served],
        Duration::from_millis(200),
        Duration::from_millis(1500),
    )
    .await;
    rig.send(ToClient::FeedNext {
        instance: None,
        next: 1,
    })
    .await;
    rig.lines(want.len()).await;
    let release = Arc::new(tokio::sync::Notify::new());
    rig.fake.script(held_validate(&release));
    rig.send(ToClient::Verb {
        id: 2,
        verb: "validate".into(),
        principal: Principal::Server,
    })
    .await;
    until(&rig.fake, "the validate's start", |s| {
        s.runs.contains(&"start validate".to_owned())
    })
    .await;
    rig.send(ToClient::FeedFrom {
        instance: I01.into(),
        n: 3,
    })
    .await;
    rig.send(ToClient::Verb {
        id: 3,
        verb: "show".into(),
        principal: Principal::Server,
    })
    .await;
    // Idle lines written while the first verb runs and the feed is not read.
    tokio::time::sleep(Duration::from_millis(1000)).await;
    release.notify_one();
    // What came before the first verb's answer was read before it began.
    loop {
        if let FromClient::Verb { id: 2, .. } = rig.next().await {
            break;
        }
    }
    until(&rig.fake, "the from again", |s| {
        s.feed_heard
            .iter()
            .any(|(_, l)| l.starts_with(br#"{"from":{"n":3}}"#))
    })
    .await;
    rig.fake.with(|s| s.feed_later.extend(again));
    let mut parts = Parts::default();
    loop {
        match rig.next().await {
            FromClient::FeedIdle { next, .. } => {
                panic!("an idle naming line {next} came before the from's answer")
            }
            FromClient::Feed {
                instance,
                n,
                part,
                parts: of,
                conn,
                bytes,
            } => {
                if let Some(line) = parts.take(instance, n, part, of, conn, &bytes).unwrap() {
                    assert_eq!(line.n, 3, "the from's answer starts at line 3");
                    break;
                }
            }
            _ => {}
        }
    }
    loop {
        if let FromClient::Verb { id: 3, .. } = rig.next().await {
            break;
        }
    }
    rig.con.stop().await;
}
