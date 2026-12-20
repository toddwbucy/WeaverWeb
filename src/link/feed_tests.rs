//! **The trace's feed at version 11** (Spec 7.11, 8): the client against the
//! recorded exchanges, admin-con against a fake server and the fake service
//! replaying them, and the listener's half against a fake connector. No test
//! reaches a service or an agent.

use super::admin_con::{self, AdminConConfig};
use super::admin_con_tests::{GRACE, Running};
use super::client_tests::FakeServer;
use super::fake_feed::{self, Served};
use super::fake_service::FakeService;
use super::feed::{self, Dial, Got};
use super::feed_parts::Parts;
use super::frames::{
    FEED_LINE_BOUND, FEED_PART_BYTES, FromClient, Line, LineReader, Plane, Principal, Refusal,
    ToClient, capability,
};
use super::service_invoker::ServiceInvoker;
use super::tests::{Lab, SOON};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

/// The service's instance in the I01 row.
const I01: &str = "d07e4e5821f06451";

fn fake_at_11(grants: &[&str]) -> FakeService {
    let fake = FakeService::start(grants, "idle");
    fake.with(|s| s.speaks = 11);
    fake
}

/// **Every recorded trace connection the service opened at version 11
/// reads through the client as it was sent**: each line's bytes exactly,
/// its newline left off, and each `idle`, `gone` and refusal as itself. The
/// rows' own sends after `from` are theirs; the fake answers as the service
/// did whatever the client sends.
#[tokio::test]
async fn every_recorded_feed_reads_through_the_client_as_it_was_sent() {
    let mut names: Vec<String> = std::fs::read_dir(fake_feed::folder())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".ndjson"))
        .collect();
    names.sort();
    let mut read = 0;
    for name in names {
        let recorded = fake_feed::load(&name);
        for conn in recorded.conns("trace") {
            let received = recorded.received(&conn);
            let Some(open) = received.first() else {
                continue;
            };
            if !open.starts_with(b"{\"open\":{\"version\":11,") {
                continue;
            }
            let agent = serde_json::from_slice::<serde_json::Value>(&recorded.sent(&conn)[0])
                .unwrap()["weaver_admin"]["agent"]
                .as_str()
                .unwrap()
                .to_owned();
            let fake = fake_at_11(&["show"]);
            fake.with(|s| s.feeds.push_back(recorded.served(&conn)));
            let Dial::Open(mut client) = feed::dial(&fake.socket, &agent).await else {
                panic!("{name} {conn}: the opening was not answered open");
            };
            client.from(1).await.unwrap();
            for line in &received[1..] {
                let got = tokio::time::timeout(SOON, client.next())
                    .await
                    .unwrap_or_else(|_| panic!("{name} {conn}: a recorded line never came"));
                let whole = line.strip_suffix(b"\n");
                match (whole, got) {
                    (Some(want), Got::Line { n, bytes, .. }) => {
                        assert_eq!(bytes, want, "{name} {conn}: line {n}");
                        read += 1;
                    }
                    (Some(want), Got::Idle { next }) => {
                        assert_eq!(want, format!("{{\"idle\":{{\"next\":{next}}}}}").as_bytes())
                    }
                    (Some(want), Got::Gone { oldest }) => {
                        assert_eq!(
                            want,
                            format!("{{\"gone\":{{\"oldest\":{oldest}}}}}").as_bytes()
                        )
                    }
                    (Some(want), Got::Refused { word, .. }) => {
                        assert!(want.starts_with(b"{\"refused\":"), "{name} {conn}");
                        assert!(
                            String::from_utf8_lossy(want).contains(&word),
                            "{name} {conn}: {word}"
                        );
                    }
                    (None, Got::Ended(_)) => {}
                    (want, got) => panic!(
                        "{name} {conn}: {:?} read as {got:?}",
                        want.map(String::from_utf8_lossy)
                    ),
                }
            }
        }
    }
    assert!(read > 2000, "the rows carried {read} lines");
}

/// **A line at the feed's bound is read whole**, and one past it ends the
/// connection, which a line the service sent could never do.
#[tokio::test]
async fn a_line_at_the_bound_is_read_whole_and_one_past_it_ends_the_connection() {
    let at = big_line(1, FEED_LINE_BOUND);
    let past = big_line(1, FEED_LINE_BOUND + 1);
    for (line, whole) in [(at, true), (past, false)] {
        let fake = fake_at_11(&["show"]);
        fake.with(|s| s.feeds.push_back(served(vec![line.clone()])));
        let Dial::Open(mut client) = feed::dial(&fake.socket, "karl").await else {
            panic!("not opened");
        };
        client.from(1).await.unwrap();
        match tokio::time::timeout(SOON * 4, client.next()).await.unwrap() {
            Got::Line { bytes, .. } if whole => assert_eq!(bytes.len(), FEED_LINE_BOUND),
            Got::Ended(why) if !whole => assert!(why.contains("bound"), "{why}"),
            other => panic!("{whole}: {other:?}"),
        }
    }
}

/// A feed line of exactly `len` bytes, its newline after.
fn big_line(n: u64, len: usize) -> Vec<u8> {
    let head = format!("{{\"n\":{n},\"prev\":\"{}\",\"event\":\"", "0".repeat(64));
    let body = len - head.len() - 2;
    let mut line = head.into_bytes();
    line.extend((0..body).map(|i| b"0123456789abcdef"[i % 16]));
    line.extend_from_slice(b"\"}\n");
    assert_eq!(line.len(), len + 1);
    line
}

fn served(lines: Vec<Vec<u8>>) -> Served {
    Served {
        open: format!("{{\"open\":{{\"version\":11,\"instance\":\"{I01}\"}}}}\n").into_bytes(),
        lines,
        closes: false,
    }
}

/// admin-con against the fake server, its service the fake at version 11.
struct Rig {
    _server: FakeServer,
    fake: FakeService,
    con: Running,
    reader: LineReader<tokio::io::ReadHalf<super::client_tests::ServerStream>>,
    write: tokio::io::WriteHalf<super::client_tests::ServerStream>,
    hello: FromClient,
}

impl Rig {
    async fn start(feeds: Vec<Served>, idle: Duration, drain: Duration) -> Self {
        let server = FakeServer::start().await;
        let fake = fake_at_11(&["show", "validate"]);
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
            backfill_bytes: admin_con::DEFAULT_BACKFILL_BYTES,
            verb_bound: admin_con::VERB_BOUND,
            check_bound: admin_con::CHECK_BOUND,
            stop_grace: GRACE,
            grants_bound: Duration::from_secs(super::client::HELLO_SECS),
            boundary_bound: admin_con::BOUNDARY_BOUND,
            drain_bound: drain,
        };
        let con = Running::start(cfg, invoker);
        let (hello, reader, write) = server.admit_hello(15).await;
        Self {
            _server: server,
            fake,
            con,
            reader,
            write,
            hello,
        }
    }

    async fn send(&mut self, frame: ToClient) {
        let mut line = serde_json::to_vec(&frame).unwrap();
        line.push(b'\n');
        self.write.write_all(&line).await.unwrap();
        self.write.flush().await.unwrap();
    }

    /// The next frame of the trace or of a verb's answer, heartbeats and
    /// entries passed over.
    async fn next(&mut self) -> FromClient {
        loop {
            match tokio::time::timeout(SOON * 2, self.reader.next())
                .await
                .expect("a frame")
            {
                Line::Frame(line) => match serde_json::from_str::<FromClient>(&line).unwrap() {
                    FromClient::Heartbeat | FromClient::Entry { .. } => {}
                    frame => return frame,
                },
                other => panic!("the connection ended: {other:?}"),
            }
        }
    }

    /// The admission's `show`, asked and landed, so ordinary asks run.
    async fn admit_show(&mut self) {
        self.send(ToClient::Verb {
            id: 1,
            verb: "show".into(),
            principal: Principal::Server,
        })
        .await;
        loop {
            if let FromClient::Verb { id: 1, .. } = self.next().await {
                break;
            }
        }
        self.send(ToClient::Landed { id: 1 }).await;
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

/// The I01 row's trace connection, its four lines.
fn i01() -> (Served, Vec<Vec<u8>>) {
    let recorded = fake_feed::load("I01-event_bytes_verbatim.ndjson");
    let served = recorded.served("c2");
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
        door,
        tail,
        capabilities,
        ..
    } = &rig.hello
    else {
        panic!("not a hello");
    };
    assert_eq!((*door, tail.is_none()), (Some(false), true));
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
        FromClient::Door {
            open: true,
            tail: None,
            ..
        } => {}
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
/// Perturbation: in `Feed::taken`, send whatever the highest line carried.
/// `taken` 3 then goes on a connection that carried nothing, and the test
/// fails at the heard lines.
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
        rig.admit_show().await;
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
    let karl = lab.register("karl").await;
    let hello = |capabilities: Vec<String>| FromClient::Hello {
        agent: "karl".into(),
        plane: Plane::Admin,
        tail: None,
        ceiling: Some(Vec::new()),
        door: Some(false),
        no_transfer: None,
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
        tail: None,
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
    assert!(fake.recv().await.is_none(), "taken, and nothing answered");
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
    plain
        .send(FromClient::FeedInstance {
            instance: I01.into(),
        })
        .await;
    plain.expect_refusal(Refusal::Malformed).await;
}
