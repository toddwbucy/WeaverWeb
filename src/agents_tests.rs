//! The register of agents through the server (`src/surfaces/agents.rs`;
//! Spec 2.12, 2.13 and 8): registering and rotating end to end, each
//! client config taken once and valid for its plane against a real
//! listener, the hand-over's refusals, a rotation closing the old
//! credential's connection, the four-step order, the authority re-check,
//! and no private key anywhere it should not be. Each test runs on a
//! database of its own, with an authority minted at test time in a
//! temporary directory. No name is a real one.

use std::sync::Arc;
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode, header};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

use crate::admin_tests::{admin, form, hold, send_as, signed_in};
use crate::host;
use crate::link::authority::{Authority, client_tls};
use crate::link::frames::{FromClient, Plane, Refusal as LinkRefusal, ToClient, capability};
use crate::link::listener::Listener;
use crate::link::test_feed::{Feeding, is_of_the_feed, stating};
use crate::passkeys_tests::{ORIGIN, app, authenticator, passkeys};
use crate::sign_in_tests::rows;
use crate::store::Store;
use crate::store::read::tests::{Fresh, fresh_store};
use crate::surfaces::admin::READ_HOLD;
use crate::surfaces::agents::{HANDOVER_LIFETIME, HANDOVERS_HELD, Handover, Seams, routes};
use crate::surfaces::gate;
use crate::test_log::Captured;
use crate::traceview::TraceEvent;

/// A store of its own, an authority minted for the test, a listener over
/// both, and the app with the agents surface mounted as the server mounts
/// it.
pub(crate) struct Rig {
    fresh: Fresh,
    dir: tempfile::TempDir,
    authority: Arc<Authority>,
    pub(crate) listener: Listener,
    handover: Handover,
    /// The Analysis tab's seams, the page's own.
    pub(crate) analysis: crate::surfaces::analysis::Seams,
    pub(crate) app: axum::Router,
    /// The writes under way on the pages of this rig, which a stop waits
    /// for; the persons' and the sign-in's pages count theirs apart.
    pub(crate) steps: gate::Steps,
}

/// The reading surface's re-check interval in these tests: short, so a
/// test sees a live view close within a second.
pub(crate) const TEST_RECHECK: Duration = Duration::from_millis(200);

impl Drop for Rig {
    fn drop(&mut self) {
        self.listener.stop_now();
    }
}

pub(crate) fn server_config(
    dir: &std::path::Path,
    link: std::net::SocketAddr,
) -> crate::config::ServerConfig {
    crate::config::ServerConfig {
        listen: "127.0.0.1:0".into(),
        link_listen: "127.0.0.1:0".into(),
        database: String::new(),
        authority_dir: dir.join("authority"),
        silence_bound_secs: 60,
        link_address: Some(link.to_string()),
        gate_listen: None,
        gate_address: None,
        server_name: "weaver-web".into(),
        enrollment_token_hours: 24,
        model_pulls_at_once: 3,
        origin: None,
        tls_certificate: None,
        tls_key: None,
        rp_id: None,
        session_idle_secs: 3600,
        session_absolute_secs: 43200,
        operations_log: None,
        model_cache: dir.join("models"),
        marks_dir: dir.join("marks"),
        herobench_map: None,
        trace_store: dir.join("trace"),
        trace_catch_agent_bytes: crate::link::catch::AGENT_BYTES,
        trace_catch_total_bytes: crate::link::catch::TOTAL_BYTES,
        no_sign_in_as: None,
        claude_code: false,
        install_state: false,
        claude_socket: None,
        wire_test_socket: None,
        hooks_socket: None,
        hooks_drafts: None,
        hooks_people: Vec::new(),
        sign_in: vec![crate::config::SignInMethod::Passkey],
    }
}

pub(crate) async fn rig() -> Option<Rig> {
    rig_with(Handover::default()).await
}

/// A rig whose listener holds the silence bound given.
pub(crate) async fn rig_silenced(silence: Duration) -> Option<Rig> {
    rig_of(Handover::default(), silence).await
}

async fn rig_with(handover: Handover) -> Option<Rig> {
    rig_of(handover, Duration::from_secs(60)).await
}

async fn rig_of(handover: Handover, silence: Duration) -> Option<Rig> {
    rig_on(handover, silence, false).await
}

/// A rig whose listener has two doors (Spec 8), its config naming the data
/// door's bound address as `gate_listen`.
pub(crate) async fn rig_doors() -> Option<Rig> {
    rig_on(Handover::default(), Duration::from_secs(60), true).await
}

/// The Analysis tab's seams over the folders that `cfg` names.
pub(crate) fn analysis_seams(
    policy: gate::Policy,
    cfg: &crate::config::ServerConfig,
) -> crate::surfaces::analysis::Seams {
    let program = std::env::var_os("WEAVER_ANALYSIS").unwrap_or_default();
    crate::surfaces::analysis::Seams::new(
        policy,
        crate::analysis::Program::at(program.into()),
        cfg.trace_store.clone(),
        crate::marks::Marks::at(cfg.marks_dir.clone()),
    )
}

async fn rig_on(handover: Handover, silence: Duration, two_doors: bool) -> Option<Rig> {
    let fresh = fresh_store().await?;
    let dir = crate::test_dir::tempdir().unwrap();
    let authority =
        Arc::new(Authority::init(&dir.path().join("authority"), "weaver-web", &[]).unwrap());
    let listener = Listener::start_doors(
        fresh.store.clone(),
        &authority,
        "127.0.0.1:0",
        two_doors.then_some("127.0.0.1:0"),
        silence,
        Some(dir.path().join("operations.log")),
        crate::hugging_face::cache::Cache::under(dir.path()),
    )
    .await
    .unwrap();
    let mut cfg = server_config(dir.path(), listener.address());
    std::fs::create_dir(&cfg.trace_store).unwrap();
    let catching = crate::link::catch::Config {
        dir: cfg.trace_store.clone(),
        agent_bytes: crate::link::catch::AGENT_BYTES,
        total_bytes: crate::link::catch::TOTAL_BYTES,
    };
    listener.catch_into(catching).await.unwrap();
    cfg.gate_listen = listener.data_address().map(|data| data.to_string());
    let cfg = Arc::new(cfg);
    let policy = gate::Policy {
        origin: Some(ORIGIN.to_owned()),
        idle: Duration::from_secs(3600),
        absolute: Duration::from_secs(12 * 3600),
        write_bound: Duration::from_secs(60),
        standing: None,
        steps: Default::default(),
    };
    // **The Analysis tab**, on the rig's trace store and the program that
    // the suite is told of.
    let marking = analysis_seams(policy.clone(), &cfg);
    let agents = gate::guard(
        crate::surfaces::script_policy(routes(Seams {
            policy: policy.clone(),
            cfg: cfg.clone(),
            authority: authority.clone(),
            handover: handover.clone(),
        }))
        .with_state(fresh.store.clone()),
        policy.clone(),
    );
    let reading = gate::guard(
        crate::surfaces::script_policy(crate::surfaces::reading::routes(
            crate::surfaces::reading::Seams {
                policy: policy.clone(),
                windows: listener.windows().clone(),
                recheck: TEST_RECHECK,
                asker: listener.clone(),
                authority: authority.clone(),
                cfg: cfg.clone(),
            },
            marking.clone(),
        ))
        .with_state(fresh.store.clone()),
        policy.clone(),
    );
    // **The Hugging Face account's page**, for the bar's tests: its client
    // names a port nothing answers on, so no test of this rig reaches
    // Hugging Face.
    let puller = crate::hugging_face::pull::Puller::start(
        fresh.store.clone(),
        crate::hugging_face::Client::with_base("http://127.0.0.1:9/").unwrap(),
        crate::hugging_face::cache::Cache::under(dir.path()),
        dir.path().join("authority"),
        crate::hugging_face::pull::Settings::default(),
    );
    let hugging_face = gate::guard(
        crate::surfaces::script_policy(crate::surfaces::hugging_face::routes(
            crate::surfaces::hugging_face::Seams {
                policy: policy.clone(),
                client: crate::hugging_face::Client::with_base("http://127.0.0.1:9/").unwrap(),
                authority_dir: dir.path().join("authority"),
                puller: puller.clone(),
            },
        ))
        .with_state(fresh.store.clone()),
        policy.clone(),
    );
    // **The setup pages**, the Pair step among them, for the bar's tests.
    let setup = gate::guard(
        crate::surfaces::script_policy(crate::surfaces::setup::routes(
            crate::surfaces::setup::Seams {
                policy: policy.clone(),
                cfg: cfg.clone(),
                client: crate::hugging_face::Client::with_base("http://127.0.0.1:9/").unwrap(),
                puller,
                authority_dir: dir.path().join("authority"),
                headers: crate::hugging_face::headers::Headers::new(),
                boxes: std::sync::Arc::new(crate::box_report::Kept),
                enrollment: None,
                transfers: crate::confirm_transfer_tests::Stand::new(&fresh.store, None),
                checks: crate::confirm_check_tests::CheckStand::new(),
                checking: crate::link::checks::Checking::new(),
                builds: crate::surfaces::setup::Builds::new(),
                // The Workbench's State, on this rig's listener (Spec 6.6).
                reading: Some(crate::surfaces::reading::Seams {
                    policy: policy.clone(),
                    windows: listener.windows().clone(),
                    recheck: TEST_RECHECK,
                    asker: listener.clone(),
                    authority: authority.clone(),
                    cfg: cfg.clone(),
                }),
            },
        ))
        .with_state(fresh.store.clone()),
        policy.clone(),
    );
    let analysis = gate::guard(
        crate::surfaces::script_policy(crate::surfaces::analysis::routes(
            marking.clone(),
            listener.clone(),
        ))
        .with_state(fresh.store.clone()),
        policy.clone(),
    );
    let app = app(&fresh.store, Some(passkeys()))
        .merge(agents)
        .merge(analysis)
        .merge(reading)
        .merge(hugging_face)
        .merge(setup);
    Some(Rig {
        fresh,
        dir,
        authority,
        listener,
        handover,
        analysis: marking,
        app,
        steps: policy.steps,
    })
}

impl Rig {
    /// **Another listener on the same store, authority and operations
    /// log**, started after the running one stops: the next server process.
    /// The surfaces keep the stopped one.
    pub(crate) async fn next_listener(&self) -> Listener {
        self.listener.stop().await;
        Listener::start_with(
            self.fresh.store.clone(),
            &self.authority,
            "127.0.0.1:0",
            Duration::from_secs(60),
            Some(self.dir.path().join("operations.log")),
            crate::hugging_face::cache::Cache::under(self.dir.path()),
        )
        .await
        .unwrap()
    }

    pub(crate) fn store(&self) -> &Store {
        &self.fresh.store
    }

    /// **The reading surface and Claude Code's asks with the switch on**,
    /// on this rig's store and listener, Claude Code's client dialing the
    /// sockets given. Sessions opened through [`Rig::app`] serve here too.
    pub(crate) fn with_claude_code(&self, client: crate::claude::client::Client) -> axum::Router {
        let mut cfg = server_config(self.dir.path(), self.listener.address());
        cfg.claude_code = true;
        cfg.claude_socket = Some(client.claude_socket().to_owned());
        cfg.wire_test_socket = Some(client.wire_test_socket().to_owned());
        let policy = gate::Policy {
            origin: Some(ORIGIN.to_owned()),
            idle: Duration::from_secs(3600),
            absolute: Duration::from_secs(12 * 3600),
            write_bound: Duration::from_secs(60),
            standing: None,
            steps: Default::default(),
        };
        let reading = {
            let marking = analysis_seams(policy.clone(), &cfg);
            crate::surfaces::reading::routes(
                crate::surfaces::reading::Seams {
                    policy: policy.clone(),
                    windows: self.listener.windows().clone(),
                    recheck: TEST_RECHECK,
                    asker: self.listener.clone(),
                    authority: self.authority.clone(),
                    cfg: Arc::new(cfg),
                },
                marking,
            )
        };
        let seams = crate::surfaces::claude_code::Seams {
            policy: policy.clone(),
            client,
        };
        let claude_code = crate::surfaces::claude_code::routes(seams);
        gate::guard(
            crate::surfaces::script_policy(reading.merge(claude_code))
                .with_state(self.fresh.store.clone()),
            policy,
        )
    }

    /// **The reading surfaces' seams on this rig's listener**, as the
    /// server hands them to the hooks' door (Spec 2.17).
    pub(crate) fn reading_seams(&self) -> crate::surfaces::reading::Seams {
        crate::surfaces::reading::Seams {
            policy: gate::Policy {
                origin: Some(ORIGIN.to_owned()),
                idle: Duration::from_secs(3600),
                absolute: Duration::from_secs(12 * 3600),
                write_bound: Duration::from_secs(60),
                standing: None,
                steps: Default::default(),
            },
            windows: self.listener.windows().clone(),
            recheck: TEST_RECHECK,
            asker: self.listener.clone(),
            authority: self.authority.clone(),
            cfg: Arc::new(server_config(self.dir.path(), self.listener.address())),
        }
    }

    /// **The reading surface with Install state switched on** (Spec 7.9),
    /// on this rig's store and listener. Sessions opened through
    /// [`Rig::app`] serve here too.
    pub(crate) fn with_install_state(&self) -> axum::Router {
        let mut cfg = server_config(self.dir.path(), self.listener.address());
        cfg.install_state = true;
        let policy = gate::Policy {
            origin: Some(ORIGIN.to_owned()),
            idle: Duration::from_secs(3600),
            absolute: Duration::from_secs(12 * 3600),
            write_bound: Duration::from_secs(60),
            standing: None,
            steps: Default::default(),
        };
        let reading = {
            let marking = analysis_seams(policy.clone(), &cfg);
            crate::surfaces::reading::routes(
                crate::surfaces::reading::Seams {
                    policy: policy.clone(),
                    windows: self.listener.windows().clone(),
                    recheck: TEST_RECHECK,
                    asker: self.listener.clone(),
                    authority: self.authority.clone(),
                    cfg: Arc::new(cfg),
                },
                marking,
            )
        };
        gate::guard(
            crate::surfaces::script_policy(reading).with_state(self.fresh.store.clone()),
            policy,
        )
    }

    /// **The trace store the rig's config names**, a folder of its own
    /// temporary directory and never the default.
    pub(crate) fn trace_store(&self) -> std::path::PathBuf {
        server_config(self.dir.path(), self.listener.address()).trace_store
    }

    pub(crate) fn marks_dir(&self) -> std::path::PathBuf {
        server_config(self.dir.path(), self.listener.address()).marks_dir
    }

    /// **The authority's folder the rig's config names**, a folder of its
    /// own temporary directory and never the default.
    pub(crate) fn authority_dir(&self) -> std::path::PathBuf {
        server_config(self.dir.path(), self.listener.address()).authority_dir
    }

    /// The operations log's lines, as the listener wrote them.
    pub(crate) fn operations_log_path(&self) -> std::path::PathBuf {
        self.dir.path().join("operations.log")
    }

    pub(crate) fn operations_log(&self) -> Vec<serde_json::Value> {
        std::fs::read_to_string(self.dir.path().join("operations.log"))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).expect("a JSON line"))
            .collect()
    }

    async fn post(
        &self,
        uri: &str,
        body: String,
        session: &str,
    ) -> (StatusCode, HeaderMap, String) {
        send_as(&self.app, "POST", uri, Some(body), session).await
    }

    /// The handles a hand-over page offers, the gate's first.
    fn handles(page: &str) -> Vec<String> {
        page.match_indices("name=\"handle\" value=\"")
            .map(|(at, m)| page[at + m.len()..at + m.len() + 64].to_owned())
            .collect()
    }

    /// Register through the page, answering the row's identity and the two
    /// handles.
    pub(crate) async fn register(
        &self,
        session: &str,
        r#box: &str,
        name: &str,
    ) -> (String, Vec<String>) {
        let (status, headers, page) = self
            .post(
                "/admin/agents/register",
                form(&[("box", r#box), ("name", name)]),
                session,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{page}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        crate::surfaces::assert_framed(&page);
        assert!(
            !page.contains("PRIVATE KEY")
                && !headers
                    .values()
                    .any(|v| v.to_str().unwrap_or("").contains("PRIVATE KEY")),
            "the hand-over page carries handles, never a config"
        );
        assert!(
            page.contains("take the <code>#</code> away from both lines"),
            "the page says that a comment line is not read"
        );
        let id: String = sqlx::query_scalar(
            "SELECT agent_id FROM agent WHERE box = $1 AND name = $2 AND gate_state = 'live'",
        )
        .bind(r#box)
        .bind(name)
        .fetch_one(&self.store().pool)
        .await
        .unwrap();
        (id, Self::handles(&page))
    }

    /// **A plane's config and key taken** (`plane` 0 the gate's, 1 the
    /// admin's, as the page orders them), answered as one text holding the
    /// key inline, which this test's `Connector` dials on; a connector's
    /// own load refuses such a config.
    pub(crate) async fn take_config(
        &self,
        handles: &[String],
        plane: usize,
        session: &str,
    ) -> String {
        let (status, _, config) = self.take(&handles[2 * plane], session).await;
        assert_eq!(status, StatusCode::OK, "{config}");
        let (status, _, key) = self.take(&handles[2 * plane + 1], session).await;
        assert_eq!(status, StatusCode::OK, "{key}");
        let mut table: toml::Table = config.parse().expect("a client config is TOML");
        assert!(!table.contains_key("key"), "a config carries no key inline");
        table.insert("key".into(), key.into());
        toml::to_string(&table).unwrap()
    }

    /// A config or key taken: its status, headers and body.
    pub(crate) async fn take(
        &self,
        handle: &str,
        session: &str,
    ) -> (StatusCode, HeaderMap, String) {
        self.post("/admin/agents/config", form(&[("handle", handle)]), session)
            .await
    }
}

/// **A connector kept alive** ([`Connector::heartbeating`]).
pub(crate) struct Heartbeating {
    pub(crate) out: tokio::sync::mpsc::UnboundedSender<FromClient>,
    pub(crate) inbox: tokio::sync::mpsc::UnboundedReceiver<ToClient>,
    tasks: [tokio::task::JoinHandle<()>; 2],
    feeding: Option<Feeding>,
}

impl Heartbeating {
    pub(crate) fn send(&self, frame: FromClient) {
        let _ = self.out.send(frame);
    }

    /// The next frame read, within five seconds.
    pub(crate) async fn recv(&mut self) -> Option<ToClient> {
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(5), self.inbox.recv())
                .await
                .ok()
                .flatten()?;
            if self.feeding.is_none() || !is_of_the_feed(&frame) {
                return Some(frame);
            }
        }
    }
}

impl Drop for Heartbeating {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// A connector built from a client config: its PEMs pinned and presented,
/// dialing the listener and saying hello on its plane.
pub(crate) struct Connector {
    reader: BufReader<tokio::io::ReadHalf<tokio_rustls::client::TlsStream<TcpStream>>>,
    writer: tokio::io::WriteHalf<tokio_rustls::client::TlsStream<TcpStream>>,
    /// Its feed, where its hello states one: the feed's own frames are then
    /// passed over by every read.
    feeding: Option<Feeding>,
}

impl Connector {
    async fn dial(config: &str) -> Self {
        Self::dial_with(config, &["show"]).await
    }

    /// Dial on a client config, an admin plane declaring `ceiling`, as an
    /// admin-con of this build.
    pub(crate) async fn dial_with(config: &str, ceiling: &[&str]) -> Self {
        Self::dial_stating(config, ceiling, false).await
    }

    /// **Dial again until the listener admits**, past the teardown of a
    /// connection just dropped: the old one is live at the server until its
    /// reader sees the close, and a dial meeting it is refused
    /// `already_connected` (Spec 8), so a fixed wait before the dial races
    /// that teardown. Each such refusal is dialed again, for at most five
    /// seconds; the hello's answer is taken here.
    pub(crate) async fn redial(config: &str, ceiling: &[&str], older: bool) -> Self {
        let close_show = (!older).then(|| capability::CLOSE_SHOW.to_owned());
        let stated = Some(close_show.into_iter().collect());
        Self::redial_saying(config, ceiling, stated, None).await
    }

    /// `redial`, with the hello's capabilities and `no_transfer` as given.
    pub(crate) async fn redial_saying(
        config: &str,
        ceiling: &[&str],
        capabilities: Option<Vec<String>>,
        no_transfer: Option<String>,
    ) -> Self {
        let until = tokio::time::Instant::now() + Duration::from_secs(5);
        loop {
            let mut connector =
                Self::dial_saying(config, ceiling, capabilities.clone(), no_transfer.clone()).await;
            match connector.recv().await {
                Some(ToClient::HelloAnswer { .. }) => return connector,
                Some(ToClient::Refusal {
                    reason: LinkRefusal::AlreadyConnected,
                }) if tokio::time::Instant::now() < until => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                other => panic!("expected the hello's answer, got {other:?}"),
            }
        }
    }

    async fn dial_stating(config: &str, ceiling: &[&str], older: bool) -> Self {
        let capabilities = (!older).then(|| vec![capability::CLOSE_SHOW.to_owned()]);
        Self::dial_saying(config, ceiling, capabilities, None).await
    }

    /// **Dial for a test of the feed itself** (Spec 7.11, 8): every frame the
    /// server sends is read, the feed's own among them.
    pub(crate) async fn dial_feeding(config: &str, ceiling: &[&str]) -> Self {
        let mut connector = Self::dial_with(config, ceiling).await;
        connector.feeding = None;
        connector
    }

    /// **Dial with the hello's capabilities and `no_transfer` as given**, an
    /// admin-con of any build (Spec 8, 8.3).
    pub(crate) async fn dial_saying(
        config: &str,
        ceiling: &[&str],
        capabilities: Option<Vec<String>>,
        no_transfer: Option<String>,
    ) -> Self {
        Self::dial_hello(config, ceiling, capabilities, no_transfer, None).await
    }

    /// **Dial as a gate-con that states the uid it runs as** (Spec 6.6, 8).
    pub(crate) async fn dial_gate_as(config: &str, uid: u32) -> Self {
        Self::dial_hello(config, &[], None, None, Some(uid)).await
    }

    async fn dial_hello(
        config: &str,
        ceiling: &[&str],
        capabilities: Option<Vec<String>>,
        no_transfer: Option<String>,
        uid: Option<u32>,
    ) -> Self {
        let table: toml::Table = config.parse().expect("a client config is TOML");
        let field = |key: &str| table[key].as_str().unwrap().to_owned();
        let tls = client_tls(
            &field("server_certificate"),
            &field("certificate"),
            &field("key"),
        )
        .unwrap();
        let tcp = TcpStream::connect(field("server")).await.unwrap();
        let name = rustls::pki_types::ServerName::try_from(field("server_name")).unwrap();
        let stream = tokio_rustls::TlsConnector::from(tls)
            .connect(name, tcp)
            .await
            .expect("the handshake completes against the server the config pins");
        let (read, writer) = tokio::io::split(stream);
        let plane = match field("plane").as_str() {
            "gate" => Plane::Gate,
            _ => Plane::Admin,
        };
        // **An admin-con that states anything states the feed**; one that
        // states nothing is older than the server takes (Spec 8).
        let capabilities = capabilities.filter(|_| plane == Plane::Admin).map(|c| {
            let stated: Vec<&str> = c.iter().map(String::as_str).collect();
            stating(&stated)
        });
        let mut connector = Self {
            reader: BufReader::new(read),
            writer,
            feeding: capabilities.as_ref().map(|_| Feeding::of(&field("agent"))),
        };
        connector
            .send(FromClient::Hello {
                agent: field("agent"),
                plane,
                ceiling: (plane == Plane::Admin)
                    .then(|| ceiling.iter().map(|v| (*v).to_owned()).collect()),
                door: (plane == Plane::Admin).then_some(false),
                no_transfer: no_transfer.filter(|_| plane == Plane::Admin),
                uid,
                capabilities,
            })
            .await;
        connector
    }

    /// **The connector kept alive in tasks of its own**: a heartbeat each
    /// second beside the frames sent, and every frame read handed on, so a
    /// test may take longer than the silence bound. Dropping the answer
    /// drops the connection.
    pub(crate) fn heartbeating(self) -> Heartbeating {
        let Self {
            mut reader,
            mut writer,
            feeding,
        } = self;
        let (out, mut frames) = tokio::sync::mpsc::unbounded_channel::<FromClient>();
        let (read_tx, inbox) = tokio::sync::mpsc::unbounded_channel::<ToClient>();
        let writing = tokio::spawn(async move {
            let mut beat = tokio::time::interval(Duration::from_secs(1));
            loop {
                let frame = tokio::select! {
                    frame = frames.recv() => match frame {
                        Some(frame) => frame,
                        None => break,
                    },
                    _ = beat.tick() => FromClient::Heartbeat,
                };
                let mut line = serde_json::to_string(&frame).unwrap();
                line.push('\n');
                if writer.write_all(line.as_bytes()).await.is_err() || writer.flush().await.is_err()
                {
                    break;
                }
            }
            let _ = writer.shutdown().await;
        });
        let reading = tokio::spawn(async move {
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {
                        if let Ok(frame) = serde_json::from_str(line.trim_end())
                            && read_tx.send(frame).is_err()
                        {
                            break;
                        }
                    }
                }
            }
        });
        Heartbeating {
            out,
            inbox,
            tasks: [writing, reading],
            feeding,
        }
    }

    pub(crate) async fn send(&mut self, frame: FromClient) {
        let mut line = serde_json::to_string(&frame).unwrap();
        line.push('\n');
        let _ = self.writer.write_all(line.as_bytes()).await;
        let _ = self.writer.flush().await;
    }

    /// **An event of the agent's trace, sent as its feed sends it and
    /// stored** (Spec 7.11). A frame of another matter read meanwhile stays
    /// for the next read.
    pub(crate) async fn trace(&mut self, event: &TraceEvent) {
        self.trace_unread(event).await;
        self.stored().await;
    }

    /// Until the last event sent is stored.
    pub(crate) async fn stored(&mut self) {
        loop {
            let frame = tokio::time::timeout(Duration::from_secs(5), self.read_frame());
            let frame = frame.await.ok().flatten().expect("the line is stored");
            let feeding = self.feeding.as_mut().expect("the connector feeds");
            if feeding.stored(&frame) {
                return;
            }
            if !is_of_the_feed(&frame) {
                feeding.kept.push_back(frame);
            }
        }
    }

    /// As [`trace`](Self::trace), nothing read after it.
    pub(crate) async fn trace_unread(&mut self, event: &TraceEvent) {
        let feeding = self.feeding.as_mut().expect("the connector feeds");
        for frame in feeding.frames(event) {
            self.send(frame).await;
        }
    }

    /// **The next frame, on no clock of the test's**, or `None` where the
    /// server closed the connection: for a caller that waits on a signal of
    /// its own beside it.
    pub(crate) async fn read(&mut self) -> Option<ToClient> {
        loop {
            if let Some(kept) = self.feeding.as_mut().and_then(|f| f.kept.pop_front()) {
                return Some(kept);
            }
            match self.read_frame().await {
                Some(frame) if self.feeding.is_some() && is_of_the_feed(&frame) => {}
                other => return other,
            }
        }
    }

    async fn read_frame(&mut self) -> Option<ToClient> {
        let mut line = String::new();
        match self.reader.read_line(&mut line).await {
            Ok(0) | Err(_) => None,
            Ok(_) => serde_json::from_str(line.trim_end()).ok(),
        }
    }

    /// Close this end, as an admin-con that stops.
    pub(crate) async fn shut(&mut self) {
        let _ = self.writer.shutdown().await;
    }

    pub(crate) async fn recv(&mut self) -> Option<ToClient> {
        let read = tokio::time::timeout(Duration::from_secs(5), self.read());
        read.await.ok().flatten()
    }

    /// **Every frame the server sends within `within`, and whether it closed
    /// the connection**, where [`recv`](Self::recv) reads a close and a
    /// quiet wait alike: a test that claims the connection stands reads it
    /// here.
    pub(crate) async fn frames_within(&mut self, within: Duration) -> (Vec<ToClient>, bool) {
        let until = tokio::time::Instant::now() + within;
        let mut frames = Vec::new();
        loop {
            let mut line = String::new();
            match tokio::time::timeout_at(until, self.reader.read_line(&mut line)).await {
                Err(_) => return (frames, false),
                Ok(Ok(0)) | Ok(Err(_)) => return (frames, true),
                Ok(Ok(_)) => {
                    if let Ok(frame) = serde_json::from_str(line.trim_end())
                        && (self.feeding.is_none() || !is_of_the_feed(&frame))
                    {
                        frames.push(frame);
                    }
                }
            }
        }
    }

    /// Whether the server closed the connection within the bound.
    async fn closed(&mut self) -> bool {
        let mut line = String::new();
        loop {
            match tokio::time::timeout(Duration::from_secs(5), self.reader.read_line(&mut line))
                .await
            {
                Ok(Ok(0)) | Ok(Err(_)) => return true,
                Ok(Ok(_)) => line.clear(),
                Err(_) => return false,
            }
        }
    }
}

/// The body of a PEM, the lines between its armour, which is the part a
/// leak would carry.
fn pem_body(pem: &str) -> String {
    pem.lines().filter(|l| !l.starts_with("-----")).collect()
}

/// **Registering lands a row of fingerprints and hands over two configs,
/// each taken once and valid for its plane**: the gate config's connector
/// is answered and its plane reads connected; the admin config's is
/// answered and asked `show`; each config is refused at a second take; the
/// audit holds the pair naming the agent; and no private key is in the
/// store, the audit, a log line, or any answer but the config's own.
#[tokio::test]
async fn registering_hands_over_two_configs_each_taken_once_and_valid() {
    let captured = Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    assert_eq!(handles.len(), 4, "two configs and two keys");
    assert_eq!(rig.handover.held(), 4);

    // **Each connector's key is a file of its own** (the brief of
    // 2026-11-27, child 6): a config carries none, and its key is handed
    // over beside it.
    let mut taken = Vec::new();
    for (handle, filename) in handles.iter().zip([
        "box-a-karl-gate.toml",
        "box-a-karl-gate.key",
        "box-a-karl-admin.toml",
        "box-a-karl-admin.key",
    ]) {
        let (status, headers, body) = rig.take(handle, &session).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            headers[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"{filename}\"").as_str()
        );
        if filename.ends_with(".toml") {
            assert!(
                !body.contains("PRIVATE KEY"),
                "a config carries no key: {body}"
            );
            assert!(
                body.contains("# key_file = "),
                "key_file is the install's box fact: {body}"
            );
            assert!(
                body.contains("# Take the # away from each line you fill in:\n"),
                "a filled-in comment is still a comment: {body}"
            );
        } else {
            assert!(
                crate::link::key_config::one_key(&body),
                "a key file is one key"
            );
        }
        taken.push(body);
    }
    let (status, _, _) = rig.take(&handles[0], &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "taken once");
    assert_eq!(rig.handover.held(), 0, "all four taken, none held");
    let inline = |config: &str, key: &str| {
        let mut table: toml::Table = config.parse().unwrap();
        table.insert("key".into(), key.into());
        toml::to_string(&table).unwrap()
    };
    let gate_config = inline(&taken[0], &taken[1]);
    let admin_config = inline(&taken[2], &taken[3]);

    let mut gate = Connector::dial(&gate_config).await;
    assert!(
        matches!(gate.recv().await, Some(ToClient::HelloAnswer { .. })),
        "the gate config is admitted"
    );
    let mut admin_plane = Connector::dial(&admin_config).await;
    assert!(matches!(
        admin_plane.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    assert!(
        matches!(admin_plane.recv().await, Some(ToClient::Verb { verb, .. }) if verb == "show"),
        "the admin config is admitted and asked show"
    );

    let first: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
         AND method = 'session' AND target_kind = 'agent' AND target_id = $2 \
         AND action = 'register' AND answers IS NULL AND refusal IS NULL",
    )
    .bind(&ada)
    .bind(&id)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    let ok: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE target_id = $1 AND action = 'register' AND outcome = 'ok'",
    )
    .bind(&id)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!((first, ok), (1, 1));

    // The log as the server wrote it, taken before this test's own checks,
    // whose statements name what they search for.
    let logged = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(
        !logged.contains("PRIVATE KEY"),
        "no private key in a log line"
    );
    for config in [&gate_config, &admin_config] {
        let table: toml::Table = config.parse().unwrap();
        let key = pem_body(table["key"].as_str().unwrap());
        assert!(key.len() > 40);
        for (what, table) in [("the store's agent", "agent"), ("the audit", "audit")] {
            let holding: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
                "SELECT count(*) FROM {table} t WHERE strpos(row_to_json(t)::text, $1) > 0 \
                 OR strpos(row_to_json(t)::text, 'PRIVATE KEY') > 0"
            )))
            .bind(&key)
            .fetch_one(&s.pool)
            .await
            .unwrap();
            assert_eq!(holding, 0, "no private key in {what}");
        }
        assert!(!logged.contains(&key), "no private key in a log line");
    }
}

/// **The hand-over's refusals**: another session of the same admin cannot
/// take a config, which stays held for the session that minted it; and a
/// config past its five minutes is gone, on a paused clock.
#[tokio::test]
async fn the_hand_over_refuses_another_session() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let mut key = authenticator();
    let (_, session) = admin(&rig.app, s, &mut key, "ada").await;
    let (_, headers, _) = crate::sign_in_tests::sign_in(&rig.app, &mut key, "ada").await;
    let other = crate::sign_in_tests::bearer(&headers);
    let (_, handles) = rig.register(&session, "box-a", "karl").await;

    let (status, _, _) = rig.take(&handles[0], &other).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "another session takes nothing"
    );
    let (status, _, _) = rig.take(&handles[0], &session).await;
    assert_eq!(status, StatusCode::OK, "and the minting session still can");
    let (status, _, _) = rig.take(&"0".repeat(64), &session).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "an unknown handle takes nothing"
    );
}

#[tokio::test(start_paused = true)]
async fn a_config_past_its_five_minutes_is_gone() {
    let handover = Handover::default();
    let mut reserved = handover.reserve(2).unwrap();
    let kept = reserved.hold(1, "a.toml".into(), "kept".into());
    let late = reserved.hold(1, "b.toml".into(), "late".into());
    drop(reserved);
    assert_eq!(
        handover.take(&kept, 1).map(|(_, c)| c).as_deref(),
        Some("kept")
    );
    tokio::time::advance(HANDOVER_LIFETIME + Duration::from_secs(1)).await;
    assert_eq!(handover.take(&late, 1), None, "past its lifetime");
    assert_eq!(handover.held(), 0);
}

/// **The hand-over's room is checked before any record**: with the table
/// all but full, a registration is refused as the server's limit, and
/// nothing is recorded or registered.
#[tokio::test]
async fn a_full_hand_over_refuses_before_any_record() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let mut filler = rig.handover.reserve(HANDOVERS_HELD - 1).unwrap();
    for n in 0..HANDOVERS_HELD - 1 {
        filler.hold(0, format!("{n}.toml"), String::new());
    }
    let before = rows(s, "SELECT count(*) FROM audit").await;
    let (status, _, answer) = rig
        .post(
            "/admin/agents/register",
            form(&[("box", "box-a"), ("name", "karl")]),
            &session,
        )
        .await;
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        before,
        "no record"
    );
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{answer}");
    assert_eq!(rows(s, "SELECT count(*) FROM agent").await, 0);
}

/// **Rotating closes the old credentials' connections and hands over a
/// pair that admits**: the old gate config's connection closes in the act
/// and a new dial with it is refused as not live; the new gate config is
/// admitted; the audit pair names the agent.
#[tokio::test]
async fn rotating_closes_the_old_and_admits_the_new() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    let old_config = rig.take_config(&handles, 0, &session).await;
    let mut old = Connector::dial(&old_config).await;
    assert!(matches!(
        old.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));

    let (status, headers, page) = rig
        .post("/admin/agents/rotate", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(
        page.contains("place the new files on the agent's appliance by hand"),
        "{page}"
    );
    assert!(
        old.closed().await,
        "the old credential's connection closed in the act"
    );
    let mut again = Connector::dial(&old_config).await;
    assert!(
        matches!(
            again.recv().await,
            Some(ToClient::Refusal {
                reason: LinkRefusal::NotLive
            })
        ),
        "the old credential is not live"
    );

    let handles = Rig::handles(&page);
    let new_config = rig.take_config(&handles, 0, &session).await;
    let mut new = Connector::dial(&new_config).await;
    assert!(
        matches!(new.recv().await, Some(ToClient::HelloAnswer { .. })),
        "the new credential admits"
    );
    assert_eq!(
        rows(
            s,
            &format!(
                "SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = 'rotate' AND outcome = 'ok'"
            )
        )
        .await,
        1
    );
}

/// **A rotation whose COMMIT answers past its bound hands its pair over**
/// (Spec 2.13): karl's rotation is held just after its COMMIT answered until
/// a moment past the bound, the hand-over's reads of the chrome and the
/// admin's grants after it. The step runs on, so the page hands both
/// configs over under `no-store`, both handles redeem for the minting
/// session, one config for each plane, the new gate config admits, the old
/// one is not live, and the act's outcome is `ok`.
///
/// Perturbation: bound step four with `deadline::before`, and the request
/// is answered 503 "not made" for a rotation that landed, its two configs
/// dropped with it.
#[tokio::test]
async fn a_rotation_whose_commit_answers_past_its_bound_hands_its_pair_over() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    let old_config = rig.take_config(&handles, 0, &session).await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let held = hold::arm(Point::AdminWriteAnswered);
    let asked = tokio::time::Instant::now();
    let (status, headers, page) = rig
        .post("/admin/agents/rotate", form(&[("agent", &id)]), &session)
        .await;
    let took = asked.elapsed();
    assert_eq!(status, StatusCode::OK, "the pair is handed over: {page}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert!(took >= BOUND, "answered past the bound: {took:?}");
    assert!(
        held.reached() && held.let_go(),
        "held after its commit until past the deadline"
    );
    drop(held);
    let handles = Rig::handles(&page);
    assert_eq!(
        handles.len(),
        4,
        "both configs and both keys are held: {page}"
    );
    let mut configs = Vec::new();
    for plane in 0..2 {
        let config = rig.take_config(&handles, plane, &session).await;
        let table: toml::Table = config.parse().expect("a client config is TOML");
        configs.push((table["plane"].as_str().unwrap().to_owned(), config));
    }
    configs.sort();
    let planes: Vec<&str> = configs.iter().map(|(plane, _)| plane.as_str()).collect();
    assert_eq!(planes, ["admin", "gate"], "one config for each plane");
    let new_config = &configs[1].1;
    let mut new = Connector::dial(new_config).await;
    assert!(
        matches!(new.recv().await, Some(ToClient::HelloAnswer { .. })),
        "the new credential admits"
    );
    let mut old = Connector::dial(&old_config).await;
    assert!(
        matches!(
            old.recv().await,
            Some(ToClient::Refusal {
                reason: LinkRefusal::NotLive
            })
        ),
        "the old credential is not live"
    );
    assert_eq!(
        rows(
            s,
            &format!(
                "SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = 'rotate' AND outcome = 'ok'"
            )
        )
        .await,
        1
    );
}

/// **A rotation stalled before its COMMIT is not made, and says so**:
/// karl's rotation is held just before its COMMIT until the very deadline,
/// the converse of the pair handed over past its bound. The request is
/// answered 503 "not made" with no config handed over, the COMMIT was never
/// sent, the row keeps its gate credential, which still admits, and the
/// first record stands with no outcome.
///
/// Perturbation: await step four with no bound, and the held COMMIT goes
/// out, the row rotated while the admin is told nothing was made.
#[tokio::test]
async fn a_rotation_stalled_before_its_commit_is_not_made() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    let old_config = rig.take_config(&handles, 0, &session).await;
    let gate_fingerprint = || async {
        sqlx::query_scalar::<_, String>("SELECT gate_fingerprint FROM agent WHERE agent_id = $1")
            .bind(&id)
            .fetch_one(&s.pool)
            .await
            .unwrap()
    };
    let before = gate_fingerprint().await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let count = |what: &'static str| {
        let id = id.clone();
        async move {
            rows(
                s,
                &format!(
                    "SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = 'rotate' AND {what}"
                ),
            )
            .await
        }
    };
    // A rotation whose bound passed before it came to its hold says
    // nothing about the COMMIT, and is posted again.
    let until = tokio::time::Instant::now() + crate::test_hold::CEILING;
    let (held, firsts, status, page) = loop {
        let firsts = count("answers IS NULL AND refusal IS NULL").await;
        let held = hold::arm(Point::AdminWrite);
        let (status, _, page) = rig
            .post("/admin/agents/rotate", form(&[("agent", &id)]), &session)
            .await;
        if status != StatusCode::SERVICE_UNAVAILABLE || held.reached() {
            break (held, firsts, status, page);
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no rotation came to its hold"
        );
    };
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{page}");
    assert!(page.contains("the write was not made"), "{page}");
    assert!(Rig::handles(&page).is_empty(), "no config handed over");
    assert!(!held.let_go(), "the COMMIT was never sent");
    let after = held.settled(gate_fingerprint, |f| f != &before).await;
    assert_eq!(after, before, "the row keeps its gate credential");
    drop(held);
    let mut old = Connector::dial(&old_config).await;
    assert!(
        matches!(old.recv().await, Some(ToClient::HelloAnswer { .. })),
        "the old credential still admits"
    );
    assert_eq!(
        count("answers IS NULL AND refusal IS NULL").await,
        firsts + 1
    );
    assert_eq!(count("outcome IS NOT NULL").await, 0);
}

/// **The four-step order**: a malformed box, name or `ag-` answers 400
/// with no record from anyone; a session holding no admin grant is refused
/// with one record before any lookup, alike for a known agent and an
/// unknown one; for an admin, an unknown agent is not found and a retired
/// one is refused, each with no record.
#[tokio::test]
async fn each_write_takes_the_four_steps() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, other) = signed_in(&rig.app, s, &mut authenticator(), "dot").await;
    let (known, _) = rig.register(&session, "box-a", "karl").await;
    let (retired, _) = rig.register(&session, "box-b", "jane").await;
    for plane in [Plane::Gate, Plane::Admin] {
        let row = s.agent(&retired.parse().unwrap()).await.unwrap().unwrap();
        s.revoke_credential(&row, plane, None).await.unwrap();
    }

    let before = rows(s, "SELECT count(*) FROM audit").await;
    for (uri, body) in [
        (
            "/admin/agents/register",
            form(&[("box", "a/b"), ("name", "karl")]),
        ),
        (
            "/admin/agents/register",
            form(&[("box", ".."), ("name", "karl")]),
        ),
        (
            "/admin/agents/register",
            form(&[("box", "box-c"), ("name", "")]),
        ),
        (
            "/admin/agents/register",
            form(&[("box", "box-c"), ("name", "kar l")]),
        ),
        ("/admin/agents/rotate", form(&[("agent", "ag-0123")])),
        ("/admin/agents/rotate", form(&[("agent", "box-a/karl")])),
    ] {
        for (who, asking) in [("an admin", &session), ("a non-admin", &other)] {
            let (status, _, answer) = rig.post(uri, body.clone(), asking).await;
            assert_eq!(
                rows(s, "SELECT count(*) FROM audit").await,
                before,
                "{uri} {body} from {who}: no record"
            );
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{uri} {body} from {who}: {answer}"
            );
        }
    }

    let unknown = "ag-0123456789abcdef";
    for (agent, expected) in [
        (unknown, StatusCode::NOT_FOUND),
        (retired.as_str(), StatusCode::CONFLICT),
    ] {
        let before = rows(s, "SELECT count(*) FROM audit").await;
        let (status, _, answer) = rig
            .post("/admin/agents/rotate", form(&[("agent", agent)]), &session)
            .await;
        assert_eq!(
            rows(s, "SELECT count(*) FROM audit").await,
            before,
            "{agent}: no record"
        );
        assert_eq!(status, expected, "{agent}: {answer}");
    }

    let before = rows(s, "SELECT count(*) FROM audit").await;
    let (status, _, refused_unknown) = rig
        .post("/admin/agents/rotate", form(&[("agent", unknown)]), &other)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        before + 1,
        "one record"
    );
    let (status, _, refused_known) = rig
        .post("/admin/agents/rotate", form(&[("agent", &known)]), &other)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused_unknown, refused_known, "no oracle");
    let (status, _, _) = rig
        .post(
            "/admin/agents/register",
            form(&[("box", "box-c"), ("name", "kim")]),
            &other,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        rows(s, "SELECT count(*) FROM agent WHERE box = 'box-c'").await,
        0
    );
    let (status, _, _) = send_as(&rig.app, "GET", "/admin/agents", None, &other).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the page is an admin's");
}

/// **The authority is re-checked inside the register's transaction**: an
/// admin whose grant the host revokes between the surface's read and the
/// write is refused as its authority gone, audited as failed, and no row
/// is registered and no config held.
#[tokio::test]
async fn a_register_whose_admin_grant_was_revoked_is_refused() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    admin(&rig.app, s, &mut authenticator(), "cara").await;

    let (read, release) = hold(&READ_HOLD, &ada);
    let write = tokio::spawn({
        let (app, session) = (rig.app.clone(), session.clone());
        async move {
            send_as(
                &app,
                "POST",
                "/admin/agents/register",
                Some(form(&[("box", "box-a"), ("name", "karl")])),
                &session,
            )
            .await
        }
    });
    read.notified().await;
    let removed = host::grant_remove(s, &ada, "admin", None, None).await;
    assert!(removed.ok, "{}", removed.value);
    release.notify_one();
    let (status, _, answer) = write.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert!(answer.contains("no longer stands"), "{answer}");
    assert_eq!(
        rows(s, "SELECT count(*) FROM agent").await,
        0,
        "nothing registered"
    );
    assert_eq!(rig.handover.held(), 0, "nothing handed over");
    assert_eq!(
        rows(
            s,
            "SELECT count(*) FROM audit WHERE action = 'register' AND outcome = 'failed'"
        )
        .await,
        1
    );
}

/// **An authority rotated on disk since the server loaded it refuses a
/// register**, which would mint under the retired one: the server is
/// restarted after an authority rotation.
#[tokio::test]
async fn a_register_under_a_rotated_authority_is_refused() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    std::fs::remove_dir_all(rig.dir.path().join("authority")).unwrap();
    Authority::init(&rig.dir.path().join("authority"), "weaver-web", &[]).unwrap();
    let (status, _, answer) = rig
        .post(
            "/admin/agents/register",
            form(&[("box", "box-a"), ("name", "karl")]),
            &session,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert!(answer.contains("restart"), "{answer}");
    assert_eq!(rows(s, "SELECT count(*) FROM agent").await, 0);
    let _ = &rig.authority;
}

/// **A register holds the identity exclusion shared from its re-check to
/// its commit**: held inside its transaction after the admin's re-check, a
/// revocation of that admin's grant by the host waits until the register
/// commits, and is not committed beneath it.
#[tokio::test]
async fn a_revocation_waits_for_the_register_it_would_have_refused() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    admin(&rig.app, s, &mut authenticator(), "cara").await;

    let (inside, release) = hold(&crate::store::admin::INSIDE_HOLD, &ada);
    let write = tokio::spawn({
        let (app, session) = (rig.app.clone(), session.clone());
        async move {
            send_as(
                &app,
                "POST",
                "/admin/agents/register",
                Some(form(&[("box", "box-a"), ("name", "karl")])),
                &session,
            )
            .await
        }
    });
    inside.notified().await;
    let revocation = tokio::spawn({
        let s = s.clone();
        let ada = ada.clone();
        async move { host::grant_remove(&s, &ada, "admin", None, None).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        s.is_admin(&ada).await.unwrap(),
        "the revocation waits for the register's commit"
    );
    release.notify_one();
    let (status, _, answer) = write.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{answer}");
    let removed = revocation.await.unwrap();
    assert!(removed.ok, "{}", removed.value);
    assert!(!s.is_admin(&ada).await.unwrap());
    assert_eq!(rows(s, "SELECT count(*) FROM agent").await, 1);
}

/// **The hand-over's bound counts the writes in flight**: with room for
/// eight files, five admins register at once, each held after reserving
/// at step three; two reserve their four slots (two configs, two keys) and
/// land, the other three are
/// refused before any record, and the configs held and reserved never pass
/// the bound.
#[tokio::test]
async fn concurrent_registers_never_pass_the_hand_overs_bound() {
    let Some(rig) = rig_with(Handover::with_cap(8)).await else {
        return;
    };
    let s = rig.store();
    let mut admins = Vec::new();
    for name in ["ada", "bea", "cara", "dot", "eve"] {
        admins.push(admin(&rig.app, s, &mut authenticator(), name).await);
    }
    let before = rows(s, "SELECT count(*) FROM audit").await;
    let mut releases = Vec::new();
    let mut writes = Vec::new();
    for (n, (person, session)) in admins.iter().enumerate() {
        let (_, release) = hold(&READ_HOLD, person);
        releases.push(release);
        writes.push(tokio::spawn({
            let (app, session) = (rig.app.clone(), session.clone());
            let r#box = format!("box-{n}");
            async move {
                send_as(
                    &app,
                    "POST",
                    "/admin/agents/register",
                    Some(form(&[("box", &r#box), ("name", "karl")])),
                    &session,
                )
                .await
            }
        }));
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(rig.handover.occupied() <= 8, "reserved within the bound");
    for release in &releases {
        release.notify_one();
    }
    let mut answered = Vec::new();
    for write in writes {
        answered.push(write.await.unwrap().0);
    }
    let landed = answered.iter().filter(|s| **s == StatusCode::OK).count();
    let refused = answered
        .iter()
        .filter(|s| **s == StatusCode::SERVICE_UNAVAILABLE)
        .count();
    assert_eq!((landed, refused), (2, 3), "{answered:?}");
    assert_eq!(rig.handover.held(), 8);
    assert_eq!(rig.handover.occupied(), 8, "no slot left reserved");
    assert_eq!(rows(s, "SELECT count(*) FROM agent").await, 2);
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit").await,
        before + 4,
        "two audit pairs, and none for the refused"
    );
    // Holds left unused by the refused writes are cleared for later tests.
    READ_HOLD
        .lock()
        .unwrap()
        .retain(|(key, ..)| !admins.iter().any(|(person, _)| person == key));
}

/// **A rotation re-checks, inside its transaction, the row step three
/// resolved**: the host revokes both of a live row's credentials while a
/// rotation is held after step three, and the rotation is refused as
/// retired, audited as failed, the row left retired and nothing minted or
/// handed over.
#[tokio::test]
async fn a_row_retired_mid_rotation_stays_retired() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    for handle in &handles {
        rig.take(handle, &session).await;
    }
    let before: (String, String) =
        sqlx::query_as("SELECT gate_fingerprint, admin_fingerprint FROM agent WHERE agent_id = $1")
            .bind(&id)
            .fetch_one(&s.pool)
            .await
            .unwrap();

    let (read, release) = hold(&READ_HOLD, &ada);
    let rotation = tokio::spawn({
        let (app, session, body) = (rig.app.clone(), session.clone(), form(&[("agent", &id)]));
        async move { send_as(&app, "POST", "/admin/agents/rotate", Some(body), &session).await }
    });
    read.notified().await;
    for plane in [Plane::Gate, Plane::Admin] {
        let revoked = crate::link::verbs::revoke(s, &id, plane, None).await;
        assert!(revoked.ok, "{}", revoked.value);
    }
    release.notify_one();
    let (status, _, answer) = rotation.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{answer}");
    assert!(answer.contains("no live credential"), "{answer}");
    let after: (String, String, String, String) = sqlx::query_as(
        "SELECT gate_state, admin_state, gate_fingerprint, admin_fingerprint FROM agent \
         WHERE agent_id = $1",
    )
    .bind(&id)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        after,
        ("revoked".into(), "revoked".into(), before.0, before.1),
        "the row stays retired, its fingerprints untouched"
    );
    assert_eq!(
        rig.handover.occupied(),
        0,
        "nothing handed over or reserved"
    );
    assert_eq!(
        rows(
            s,
            &format!(
                "SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = 'rotate' AND outcome = 'failed'"
            )
        )
        .await,
        1
    );
}

/// An agent registered through the page with both configs taken and both
/// connectors admitted: the row's identity and the two connectors.
async fn connected(
    rig: &Rig,
    session: &str,
    r#box: &str,
) -> (String, Connector, Connector, String) {
    let (id, handles) = rig.register(session, r#box, "karl").await;
    let gate_config = rig.take_config(&handles, 0, session).await;
    let admin_config = rig.take_config(&handles, 1, session).await;
    let mut gate = Connector::dial(&gate_config).await;
    assert!(matches!(
        gate.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    let mut admin = Connector::dial(&admin_config).await;
    assert!(matches!(
        admin.recv().await,
        Some(ToClient::HelloAnswer { .. })
    ));
    assert!(matches!(admin.recv().await, Some(ToClient::Verb { .. })));
    (id, gate, admin, gate_config)
}

async fn states(s: &Store, id: &str) -> (String, String) {
    sqlx::query_as("SELECT gate_state, admin_state FROM agent WHERE agent_id = $1")
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **Revoking one plane closes its connection in the act and leaves the
/// other**: the gate's credential revoked and its connection closed, the
/// admin plane's live and connected, the audit pair naming the agent, and
/// the revoked config refused at its next dial.
#[tokio::test]
async fn revoking_a_plane_closes_its_connection_and_leaves_the_other() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, mut gate, mut admin_plane, gate_config) = connected(&rig, &session, "box-a").await;

    let (status, headers, answer) = rig
        .post(
            "/admin/agents/revoke",
            form(&[("agent", &id), ("plane", "gate")]),
            &session,
        )
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(headers[header::LOCATION], "/admin/agents");
    assert!(
        gate.closed().await,
        "the gate's connection closed in the act"
    );
    assert!(!admin_plane.closed().await, "the admin plane's stays open");
    assert_eq!(states(s, &id).await, ("revoked".into(), "live".into()));
    let mut again = Connector::dial(&gate_config).await;
    assert!(matches!(
        again.recv().await,
        Some(ToClient::Refusal {
            reason: LinkRefusal::NotLive
        })
    ));
    let pair: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE answers IS NULL AND refusal IS NULL), \
         count(*) FILTER (WHERE outcome = 'ok') FROM audit \
         WHERE person_id = $1 AND method = 'session' AND target_kind = 'agent' \
         AND target_id = $2 AND action = 'revoke'",
    )
    .bind(&ada)
    .bind(&id)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(pair, (1, 1));
}

/// **Retiring revokes every live plane in one write**: both connections
/// close in the act, the page reads the row retired with no write but to
/// register again, and a rotation of it is refused.
#[tokio::test]
async fn retiring_closes_both_planes_and_the_row_is_never_live_again() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, mut gate, mut admin_plane, _) = connected(&rig, &session, "box-a").await;

    let (status, _, answer) = rig
        .post("/admin/agents/retire", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(
        gate.closed().await && admin_plane.closed().await,
        "both closed in the act"
    );
    assert_eq!(states(s, &id).await, ("revoked".into(), "revoked".into()));
    let (_, _, page) = send_as(&rig.app, "GET", "/admin/agents", None, &session).await;
    crate::surfaces::assert_framed(&page);
    assert!(page.contains("retired; register it again"), "{page}");
    let who_lays = "Pairing an appliance lays its files for you; the files of a rotation you \
                    place on the appliance by hand.";
    assert!(page.contains(who_lays), "{page}");
    assert!(
        !page.contains(&format!("name=\"agent\" value=\"{id}\"")),
        "no write on it"
    );
    let (status, _, _) = rig
        .post("/admin/agents/rotate", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(
        status,
        StatusCode::CONFLICT,
        "a retired row is never rotated live"
    );
    assert_eq!(
        rows(
            s,
            &format!("SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = 'retire' AND outcome = 'ok'")
        )
        .await,
        1
    );
}

/// **The four steps of a revocation and a retirement**: malformed asks
/// refused before any record from anyone; a non-admin refused with one
/// record, alike for a known agent and an unknown one; for an admin, an
/// unknown agent not found, a plane already revoked and a retired row
/// refused, none recorded.
#[tokio::test]
async fn revoking_and_retiring_take_the_four_steps() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, other) = signed_in(&rig.app, s, &mut authenticator(), "dot").await;
    let (known, _) = rig.register(&session, "box-a", "karl").await;
    let (half, _) = rig.register(&session, "box-b", "jane").await;
    let (retired, _) = rig.register(&session, "box-c", "kim").await;
    for (agent, planes) in [
        (&half, &[Plane::Gate][..]),
        (&retired, &[Plane::Gate, Plane::Admin][..]),
    ] {
        for plane in planes {
            let revoked = crate::link::verbs::revoke(s, agent, *plane, None).await;
            assert!(revoked.ok, "{}", revoked.value);
        }
    }

    let before = rows(s, "SELECT count(*) FROM audit").await;
    for (uri, body) in [
        (
            "/admin/agents/revoke",
            form(&[("agent", "ag-0123"), ("plane", "gate")]),
        ),
        (
            "/admin/agents/revoke",
            form(&[("agent", &known), ("plane", "both")]),
        ),
        ("/admin/agents/retire", form(&[("agent", "box-a/karl")])),
    ] {
        for (who, asking) in [("an admin", &session), ("a non-admin", &other)] {
            let (status, _, answer) = rig.post(uri, body.clone(), asking).await;
            assert_eq!(
                rows(s, "SELECT count(*) FROM audit").await,
                before,
                "{uri} {body} from {who}: no record"
            );
            assert_eq!(
                status,
                StatusCode::BAD_REQUEST,
                "{uri} {body} from {who}: {answer}"
            );
        }
    }

    let unknown = "ag-0123456789abcdef";
    for (uri, body, expected) in [
        (
            "/admin/agents/revoke",
            form(&[("agent", unknown), ("plane", "gate")]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/agents/retire",
            form(&[("agent", unknown)]),
            StatusCode::NOT_FOUND,
        ),
        (
            "/admin/agents/revoke",
            form(&[("agent", &half), ("plane", "gate")]),
            StatusCode::CONFLICT,
        ),
        (
            "/admin/agents/retire",
            form(&[("agent", &retired)]),
            StatusCode::CONFLICT,
        ),
    ] {
        let before = rows(s, "SELECT count(*) FROM audit").await;
        let (status, _, answer) = rig.post(uri, body.clone(), &session).await;
        assert_eq!(
            rows(s, "SELECT count(*) FROM audit").await,
            before,
            "{uri} {body}: no record"
        );
        assert_eq!(status, expected, "{uri} {body}: {answer}");
    }

    for (uri, unknown_body, known_body) in [
        (
            "/admin/agents/revoke",
            form(&[("agent", unknown), ("plane", "gate")]),
            form(&[("agent", &known), ("plane", "gate")]),
        ),
        (
            "/admin/agents/retire",
            form(&[("agent", unknown)]),
            form(&[("agent", &known)]),
        ),
    ] {
        let before = rows(s, "SELECT count(*) FROM audit").await;
        let (status, _, refused_unknown) = rig.post(uri, unknown_body, &other).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(
            rows(s, "SELECT count(*) FROM audit").await,
            before + 1,
            "one record"
        );
        let (status, _, refused_known) = rig.post(uri, known_body, &other).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(refused_unknown, refused_known, "{uri}: no oracle");
    }
    assert_eq!(states(s, &known).await, ("live".into(), "live".into()));
}

/// **The row is re-read inside the write's transaction**: the host revokes
/// the plane, or retires the agent, while the web's revocation or
/// retirement is held after step three; the web's write is refused,
/// audited as failed, and the row is as the host left it.
#[tokio::test]
async fn a_plane_revoked_mid_write_refuses_the_write() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;

    for (uri, body, host_planes, action) in [
        (
            "/admin/agents/revoke",
            form(&[("agent", &id), ("plane", "gate")]),
            &[Plane::Gate][..],
            "revoke",
        ),
        (
            "/admin/agents/retire",
            form(&[("agent", &id)]),
            &[Plane::Admin][..],
            "retire",
        ),
    ] {
        let (read, release) = hold(&READ_HOLD, &ada);
        let write = tokio::spawn({
            let (app, session, body) = (rig.app.clone(), session.clone(), body.clone());
            async move { send_as(&app, "POST", uri, Some(body), &session).await }
        });
        read.notified().await;
        for plane in host_planes {
            let revoked = crate::link::verbs::revoke(s, &id, *plane, None).await;
            assert!(revoked.ok, "{}", revoked.value);
        }
        release.notify_one();
        let (status, _, answer) = write.await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{uri}: {answer}");
        assert_eq!(
            rows(
                s,
                &format!("SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = '{action}' AND outcome = 'failed'")
            )
            .await,
            1,
            "{uri}"
        );
    }
    assert_eq!(states(s, &id).await, ("revoked".into(), "revoked".into()));
}

/// **A revocation holds the identity exclusion shared from its re-check to
/// its commit**: held inside its transaction after the admin's re-check, a
/// removal of that admin's grant by the host waits until it commits.
#[tokio::test]
async fn a_grant_removal_waits_for_the_revocation_it_would_have_refused() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    admin(&rig.app, s, &mut authenticator(), "cara").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;

    let (inside, release) = hold(&crate::store::admin::INSIDE_HOLD, &ada);
    let write = tokio::spawn({
        let (app, session, body) = (
            rig.app.clone(),
            session.clone(),
            form(&[("agent", &id), ("plane", "gate")]),
        );
        async move { send_as(&app, "POST", "/admin/agents/revoke", Some(body), &session).await }
    });
    inside.notified().await;
    let removal = tokio::spawn({
        let (s, ada) = (s.clone(), ada.clone());
        async move { host::grant_remove(&s, &ada, "admin", None, None).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        s.is_admin(&ada).await.unwrap(),
        "the removal waits for the revocation's commit"
    );
    release.notify_one();
    let (status, _, answer) = write.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(removal.await.unwrap().ok);
    assert_eq!(states(s, &id).await, ("revoked".into(), "live".into()));
}

/// **A grant on a retired agent stands, and the grants page marks it**:
/// the row is never live again and a new registration is a new row, so the
/// grant names nothing an agent will answer, and an admin revokes it there.
#[tokio::test]
async fn the_grants_page_marks_a_grant_on_a_retired_agent() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (bea, _) = crate::passkeys_tests::person_with_token(s, "bea").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;
    let (other, _) = rig.register(&session, "box-b", "jane").await;
    for agent in [&id, &other] {
        let granted = host::grant_add(s, &bea, "observer", Some(agent), None).await;
        assert!(granted.ok, "{}", granted.value);
    }
    let marked = |page: &str, agent: &str| {
        let at = page.find(&format!("<td>{agent}")).unwrap();
        let end = at + page[at..].find("</td>").unwrap();
        page[at..end].contains("agent retired")
    };
    let (_, _, page) = send_as(&rig.app, "GET", "/admin/grants", None, &session).await;
    assert!(
        !marked(&page, "box-a/karl") && !marked(&page, "box-b/jane"),
        "{page}"
    );

    let (status, _, _) = rig
        .post("/admin/agents/retire", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let (_, _, page) = send_as(&rig.app, "GET", "/admin/grants", None, &session).await;
    assert!(
        marked(&page, "box-a/karl"),
        "the retired agent's grant is marked: {page}"
    );
    assert!(!marked(&page, "box-b/jane"), "a live agent's is not");
    assert!(
        s.live_grant(&bea, "observer", Some(&id))
            .await
            .unwrap()
            .is_some(),
        "the grant stands"
    );
}

/// **A revocation or a retirement whose commit's answer is lost reads back
/// its outcome** (Spec 2.13): the planes revoked and notified, the answer
/// lost after PostgreSQL applied the commit, and the write answers its
/// success with its outcome `ok`, where a retry would meet step three's
/// refusal and the record could never be put right.
#[tokio::test]
async fn a_revocation_whose_commits_answer_is_lost_reads_back_its_outcome() {
    use crate::store::commit::{lose_the_commits_answer, the_answer_was_lost};
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, mut gate, mut admin_plane, _) = connected(&rig, &session, "box-a").await;

    lose_the_commits_answer("agent revoke");
    let (status, _, answer) = rig
        .post(
            "/admin/agents/revoke",
            form(&[("agent", &id), ("plane", "gate")]),
            &session,
        )
        .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(gate.closed().await, "notified with the commit");

    lose_the_commits_answer("agent revoke");
    let (status, _, answer) = rig
        .post("/admin/agents/retire", form(&[("agent", &id)]), &session)
        .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert!(admin_plane.closed().await);
    assert_eq!(states(s, &id).await, ("revoked".into(), "revoked".into()));
    for action in ["revoke", "retire"] {
        assert_eq!(
            rows(
                s,
                &format!("SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = '{action}' AND outcome = 'ok'")
            )
            .await,
            1,
            "{action}"
        );
    }
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0
    );
}

/// **A registration or a rotation through the server whose commit's answer
/// is lost reads back its outcome**: the configs are handed over
/// and the outcome recorded `ok`.
#[tokio::test]
async fn a_register_whose_commits_answer_is_lost_reads_back_its_outcome() {
    use crate::store::commit::{lose_the_commits_answer, the_answer_was_lost};
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;

    lose_the_commits_answer("register");
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    assert!(the_answer_was_lost());
    assert_eq!(handles.len(), 4, "the configs and keys handed over");

    lose_the_commits_answer("rotate");
    let (status, _, page) = rig
        .post("/admin/agents/rotate", form(&[("agent", &id)]), &session)
        .await;
    assert!(the_answer_was_lost());
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(Rig::handles(&page).len(), 4);
    for action in ["register", "rotate"] {
        assert_eq!(
            rows(
                s,
                &format!("SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = '{action}' AND outcome = 'ok'")
            )
            .await,
            1,
            "{action}"
        );
    }
}

/// **A registration, a rotation or a retirement whose outcome is not known
/// says so, and what to do** (Spec 2.12, 2.13; issue #527): the commit
/// landed, its answer was lost and the read-back failed. No config is handed
/// over and no outcome is recorded, and the way that the words name gives a
/// good pair.
///
/// Perturbations: answer the server's failure for an unknown outcome, and
/// the page sends the admin nowhere; say the words of every error, and a
/// registration that the store refused is said as one that may stand.
#[tokio::test]
async fn an_outcome_that_is_not_known_is_said_with_what_to_do() {
    use crate::fault::UNKNOWN;
    use crate::store::commit::{FAIL_THE_READ_BACK, lose_the_commits_answer};
    use crate::surfaces::agents::{REGISTER_UNKNOWN, ROTATE_UNKNOWN};
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let lose = |kind: &'static str| {
        lose_the_commits_answer(kind);
        FAIL_THE_READ_BACK.with(|f| f.set(Some(kind)));
    };
    let ask = form(&[("box", "box-a"), ("name", "karl")]);

    lose("register");
    let (status, _, said) = rig
        .post("/admin/agents/register", ask.clone(), &session)
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
    assert_eq!(said, REGISTER_UNKNOWN);
    let id: String = sqlx::query_scalar("SELECT agent_id FROM agent WHERE name = 'karl'")
        .fetch_one(&s.pool)
        .await
        .expect("the registration landed");

    lose("rotate");
    let rotate = form(&[("agent", &id)]);
    let (status, _, said) = rig
        .post("/admin/agents/rotate", rotate.clone(), &session)
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
    assert_eq!(said, ROTATE_UNKNOWN);
    let (status, _, page) = rig
        .post("/admin/agents/rotate", rotate.clone(), &session)
        .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(Rig::handles(&page).len(), 4, "the way the words name");

    // A retirement commits as a revocation of every live plane.
    lose("agent revoke");
    let (status, _, said) = rig.post("/admin/agents/retire", rotate, &session).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{said}");
    assert_eq!(said, UNKNOWN);
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0,
        "no outcome is written for one that is not known"
    );

    // **A write that the store refused is none of these.**
    sqlx::raw_sql(
        "CREATE FUNCTION refuse_commit() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'refused'; END $$; \
         CREATE CONSTRAINT TRIGGER refuse_commit AFTER INSERT ON audit \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW \
         WHEN (NEW.action = 'register' AND NEW.outcome = 'ok') \
         EXECUTE FUNCTION refuse_commit()",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let (status, _, said) = rig.post("/admin/agents/register", ask, &session).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{said}");
    assert_eq!(said, "the request could not be served");
}

/// A hold between a lost commit answer of `kind` and its read-back.
fn hold_the_read_back(kind: &'static str) -> (Arc<tokio::sync::Notify>, Arc<tokio::sync::Notify>) {
    let (read, release) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    crate::store::commit::READ_BACK_HOLD.lock().unwrap().push((
        kind,
        std::thread::current().id(),
        read.clone(),
        release.clone(),
    ));
    (read, release)
}

/// **A lost answer is read back by the act's own outcome, which no later
/// act can overwrite**: a revocation's commit answer is lost, and before
/// its read-back a rotation of the same agent commits, making the plane
/// live again under a new fingerprint; the revocation still answers its
/// success and its outcome reads `ok`, where reading back the plane's state
/// would have called it failed.
#[tokio::test]
async fn a_revocation_whose_answer_is_lost_lands_though_a_rotation_follows() {
    use crate::store::commit::{lose_the_commits_answer, the_answer_was_lost};
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, handles) = rig.register(&session, "box-a", "karl").await;
    for handle in &handles {
        rig.take(handle, &session).await;
    }

    lose_the_commits_answer("agent revoke");
    let (read, release) = hold_the_read_back("agent revoke");
    let revocation = tokio::spawn({
        let (app, session, body) = (
            rig.app.clone(),
            session.clone(),
            form(&[("agent", &id), ("plane", "gate")]),
        );
        async move { send_as(&app, "POST", "/admin/agents/revoke", Some(body), &session).await }
    });
    read.notified().await;
    assert!(the_answer_was_lost());
    let (status, _, page) = rig
        .post("/admin/agents/rotate", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(status, StatusCode::OK, "the rotation commits first: {page}");
    assert_eq!(states(s, &id).await, ("live".into(), "live".into()));
    release.notify_one();
    let (status, _, answer) = revocation.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(
        rows(
            s,
            &format!("SELECT count(*) FROM audit WHERE target_id = '{id}' AND action = 'revoke' AND outcome = 'ok'")
        )
        .await,
        1
    );
    assert_eq!(
        rows(s, "SELECT count(*) FROM audit WHERE outcome = 'failed'").await,
        0
    );
}

/// **A retired row is never live again, the host's `rotate` included**:
/// an agent retired through the web is refused by the host's rotation of
/// its identity, which names the refusal and tells the operator to register
/// again; the row stays retired, its grant stands and is still marked, and
/// no client config is left behind.
#[tokio::test]
async fn the_hosts_rotate_refuses_a_retired_row() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (bea, _) = crate::passkeys_tests::person_with_token(s, "bea").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;
    let granted = host::grant_add(s, &bea, "observer", Some(&id), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, _) = rig
        .post("/admin/agents/retire", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);

    let cfg = server_config(rig.dir.path(), rig.listener.address());
    let out = crate::test_dir::tempdir().unwrap();
    let rotated =
        crate::link::verbs::rotate(s, &cfg, &rig.authority, &id, out.path(), Some("lab")).await;
    assert!(!rotated.ok, "{}", rotated.value);
    let error = rotated.value["error"].as_str().unwrap_or_default();
    assert!(error.contains("register the agent again"), "{error}");
    assert_eq!(states(s, &id).await, ("revoked".into(), "revoked".into()));
    assert!(
        s.live_grant(&bea, "observer", Some(&id))
            .await
            .unwrap()
            .is_some(),
        "the grant stands"
    );
    let (_, _, page) = send_as(&rig.app, "GET", "/admin/grants", None, &session).await;
    assert!(page.contains("agent retired"), "and is still marked");
    let configs = walk(out.path());
    assert!(
        !configs.iter().any(|p| p.ends_with(".toml")),
        "no client config left behind: {configs:?}"
    );
}

/// Every file under `dir`, by path.
fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut found = Vec::new();
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(walk(&path));
            } else {
                found.push(path.display().to_string());
            }
        }
    }
    found
}

/// **A retirement is one authored edit**: retiring a row with both planes
/// live advances its version by exactly one, and so does revoking one
/// plane.
#[tokio::test]
async fn a_retirement_advances_the_version_once() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (both, _) = rig.register(&session, "box-a", "karl").await;
    let before = agent_version(s, &both).await;
    let (status, _, _) = rig
        .post("/admin/agents/retire", form(&[("agent", &both)]), &session)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(states(s, &both).await, ("revoked".into(), "revoked".into()));
    assert_eq!(
        agent_version(s, &both).await,
        before + 1,
        "one edit, one version"
    );

    let (one, _) = rig.register(&session, "box-b", "jane").await;
    let before = agent_version(s, &one).await;
    let (status, _, _) = rig
        .post(
            "/admin/agents/revoke",
            form(&[("agent", &one), ("plane", "admin")]),
            &session,
        )
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert_eq!(agent_version(s, &one).await, before + 1);
}

async fn agent_version(s: &Store, id: &str) -> i64 {
    sqlx::query_scalar("SELECT version FROM agent WHERE agent_id = $1")
        .bind(id)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **Each write to the register runs from its first record to its outcome
/// in a task the request cannot cancel** (Spec 2.13, #150): each of the
/// four writes' requests is dropped while its first record is held, and
/// the write still lands, its first record answered by its `ok` outcome
/// and the register's page reading the state it left; a register's and a
/// rotation's two client configs are held for the session that minted
/// them, as the hand-over holds any.
///
/// Perturbation: run step four in the request's own future
/// (`admin::step_four` awaiting it in place), and the first write's
/// outcome never comes.
#[tokio::test]
async fn each_write_to_the_register_dropped_at_its_first_record_still_lands() {
    use crate::admin_tests::{dropped_at_the_hold, outcome_of};
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let handover = &rig.handover;
    let minted_by: i64 =
        sqlx::query_scalar("SELECT session_id FROM session WHERE bearer_digest = $1")
            .bind(gate::digest(&session))
            .fetch_one(&s.pool)
            .await
            .unwrap();
    let held = |n: usize| async move {
        let until = tokio::time::Instant::now() + Duration::from_secs(10);
        while handover.held_for(minted_by) != n {
            assert!(
                tokio::time::Instant::now() < until,
                "{n} files are not held for the minting session: {} are, of {}",
                handover.held_for(minted_by),
                handover.held()
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(handover.held(), n, "and none for another session");
    };
    let row = |id: String| {
        let (app, session) = (rig.app.clone(), session.clone());
        async move {
            let (status, _, page) = send_as(&app, "GET", "/admin/agents", None, &session).await;
            assert_eq!(status, StatusCode::OK, "the register's page is served");
            let at = page
                .find(&format!("<td>{id}</td>"))
                .unwrap_or_else(|| panic!("the register's page lists {id}"));
            let start = page[..at].rfind("<tr>").unwrap();
            let end = at + page[at..].find("</tr>").unwrap();
            page[start..end].to_owned()
        }
    };

    dropped_at_the_hold(
        &rig.app,
        &ada,
        &session,
        "/admin/agents/register",
        form(&[("box", "box-a"), ("name", "karl")]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "register").await, "ok");
    held(4).await;
    let id: String = sqlx::query_scalar(
        "SELECT agent_id FROM agent WHERE box = 'box-a' AND name = 'karl' AND gate_state = 'live'",
    )
    .fetch_one(&s.pool)
    .await
    .expect("the register landed");
    let page = row(id.clone()).await;
    assert!(page.contains("<td>box-a/karl</td>"), "{page}");
    assert!(
        page.contains("<td>live</td>\n      <td>live</td>"),
        "{page}"
    );

    dropped_at_the_hold(
        &rig.app,
        &ada,
        &session,
        "/admin/agents/rotate",
        form(&[("agent", &id)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "rotate").await, "ok");
    held(8).await;
    let page = row(id.clone()).await;
    assert!(
        page.contains("<td>live</td>\n      <td>live</td>"),
        "{page}"
    );
    assert!(page.contains("/admin/agents/rotate"), "{page}");

    dropped_at_the_hold(
        &rig.app,
        &ada,
        &session,
        "/admin/agents/revoke",
        form(&[("agent", &id), ("plane", "gate")]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "revoke").await, "ok");
    assert_eq!(states(s, &id).await.0, "revoked", "the revocation landed");
    let page = row(id.clone()).await;
    assert!(
        page.contains("<td>revoked</td>\n      <td>live</td>"),
        "{page}"
    );
    assert!(!page.contains("Revoke gate"), "{page}");
    assert!(page.contains("Revoke admin"), "{page}");

    dropped_at_the_hold(
        &rig.app,
        &ada,
        &session,
        "/admin/agents/retire",
        form(&[("agent", &id)]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada, "retire").await, "ok");
    assert_eq!(
        states(s, &id).await,
        ("revoked".to_owned(), "revoked".to_owned()),
        "the retirement landed"
    );
    let page = row(id.clone()).await;
    assert!(
        page.contains("<td>revoked</td>\n      <td>revoked</td>"),
        "{page}"
    );
    assert!(page.contains("retired; register it again"), "{page}");
}

/// **The admin's revoke of a gate not enrolled and rotation of its row are
/// refused `not_enrolled`, and a retire leaves it not enrolled** (Spec
/// 2.12, section 9): on a row whose gate is `none`, as a pairing writes it,
/// the register page offers no rotation and no gate revoke, a posted gate
/// revoke and a posted rotation are each refused 409 naming `not_enrolled`
/// with the row's version kept, and the retire revokes the admin plane
/// alone.
///
/// Perturbation: drop step three's state check and the store's, and the
/// revoke fails at the schema rather than as `not_enrolled`; drop the
/// rotation's, and a gate certificate is minted for a plane the pairing
/// never enrolled.
#[tokio::test]
async fn the_admins_revoke_and_rotation_of_a_gate_not_enrolled_are_refused_not_enrolled() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;
    sqlx::query(
        "UPDATE agent SET gate_fingerprint = NULL, gate_authority = NULL, gate_state = 'none' \
         WHERE agent_id = $1",
    )
    .bind(&id)
    .execute(&s.pool)
    .await
    .unwrap();
    let version = || async {
        sqlx::query_scalar::<_, i64>("SELECT version FROM agent WHERE agent_id = $1")
            .bind(&id)
            .fetch_one(&s.pool)
            .await
            .unwrap()
    };
    let before = version().await;
    let (_, _, page) = send_as(&rig.app, "GET", "/admin/agents", None, &session).await;
    assert!(
        page.contains(r#"<span class="status fail">admin alone, admin-con down</span>"#),
        "{page}"
    );
    assert!(page.contains("<td>not enrolled</td>"), "{page}");
    assert!(!page.contains("Revoke gate"), "{page}");
    assert!(!page.contains("/admin/agents/rotate"), "{page}");
    for (uri, body) in [
        (
            "/admin/agents/revoke",
            form(&[("agent", &id), ("plane", "gate")]),
        ),
        ("/admin/agents/rotate", form(&[("agent", &id)])),
    ] {
        let (status, _, answer) = rig.post(uri, body, &session).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}: {answer}");
        assert!(answer.contains("not_enrolled"), "{uri}: {answer}");
    }
    assert_eq!(version().await, before, "nothing was written");
    let (status, _, answer) = rig
        .post("/admin/agents/retire", form(&[("agent", &id)]), &session)
        .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(states(s, &id).await, ("none".into(), "revoked".into()));
}

/// **A paired agent is not rotated** (Spec 2.13): the Register page says why in
/// the place of the button, and a rotation that is posted is refused before any
/// record, with the row as it was. One registered by hand is rotated.
///
/// Perturbations: offer the button to every agent; drop step three's check and
/// the store's, and the rotation lands.
#[tokio::test]
async fn a_paired_agent_is_offered_no_rotation_and_refused_one() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (by_hand, _) = rig.register(&session, "box-a", "karl").await;
    let (paired, _) = rig.register(&session, "box-b", "kevin").await;
    sqlx::query(
        "INSERT INTO agent_setup (setup_id, name, begun_by, agent_id, paired_as, paired_at) \
         VALUES ('st-0000000000000001', 'kevin', $1, $2, 'pair', now())",
    )
    .bind(&ada)
    .bind(&paired)
    .execute(&s.pool)
    .await
    .unwrap();
    let stands = || async {
        let row: (i64, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT version, gate_fingerprint, admin_fingerprint FROM agent WHERE agent_id = $1",
        )
        .bind(&paired)
        .fetch_one(&s.pool)
        .await
        .unwrap();
        let records: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM audit WHERE target_id = $1 AND action = 'rotate'",
        )
        .bind(&paired)
        .fetch_one(&s.pool)
        .await
        .unwrap();
        (row, records)
    };
    let before = stands().await;
    let (_, _, page) = send_as(&rig.app, "GET", "/admin/agents", None, &session).await;
    let rows: Vec<&str> = page.split("<tr>").collect();
    let row_of = |id: &str| *rows.iter().find(|row| row.contains(id)).unwrap();
    assert!(row_of(&by_hand).contains("/admin/agents/rotate"), "{page}");
    let row = row_of(&paired);
    assert!(!row.contains("/admin/agents/rotate"), "{row}");
    assert!(row.contains("A paired agent is not rotated"), "{row}");
    // A machine that is paired does not pair a second time.
    let again = "make its machine again from the appliance file";
    assert!(row.contains(again), "{row}");
    assert!(row.contains("/admin/agents/retire"), "{row}");

    let rotate = |id: &str| form(&[("agent", id)]);
    let (status, _, said) = rig
        .post("/admin/agents/rotate", rotate(&paired), &session)
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(said.contains("a paired agent is not rotated"), "{said}");
    assert!(said.contains(again), "{said}");
    assert_eq!(stands().await, before);
    let (status, _, said) = rig
        .post("/admin/agents/rotate", rotate(&by_hand), &session)
        .await;
    assert_eq!(status, StatusCode::OK, "{said}");
}

/// **The register page and the agent page say how many doors** (Spec 8), and
/// gate-con's config carries the data door's address: with one door, both
/// pages say "one door for both planes" and both configs name the one
/// address; with two, both say "a door for each plane", gate-con's config
/// names the data door and admin-con's the management door.
///
/// Perturbation: drop the line from the register page, and it fails; write
/// the management door's address into gate-con's config, and the two-door
/// case fails (each measured 2026-11-25).
#[tokio::test]
async fn the_register_page_and_the_agent_page_say_how_many_doors() {
    for two in [false, true] {
        let rig = if two { rig_doors().await } else { rig().await };
        let Some(rig) = rig else { return };
        let s = rig.store();
        let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
        let (karl, handles) = rig.register(&session, "box-a", "karl").await;
        let granted = host::grant_add(s, &ada, "observer", Some(&karl), None).await;
        assert!(granted.ok, "{}", granted.value);
        let (said, unsaid) = if two {
            ("a door for each plane", "one door for both planes")
        } else {
            ("one door for both planes", "a door for each plane")
        };
        let (_, _, register) = send_as(&rig.app, "GET", "/admin/agents", None, &session).await;
        let (_, _, page) =
            send_as(&rig.app, "GET", &format!("/agents/{karl}"), None, &session).await;
        for (shown, what) in [(&register, "the register page"), (&page, "the agent page")] {
            assert!(
                shown.to_lowercase().contains(said) && !shown.to_lowercase().contains(unsaid),
                "{what} with two doors {two}: {shown}"
            );
        }
        let server_of = |config: &str| -> String {
            config.parse::<toml::Table>().unwrap()["server"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let gate = rig.take_config(&handles, 0, &session).await;
        let admin_config = rig.take_config(&handles, 1, &session).await;
        let management = rig.listener.address().to_string();
        let data = rig.listener.data_address().map(|d| d.to_string());
        assert_eq!(server_of(&admin_config), management);
        assert_eq!(server_of(&gate), data.unwrap_or(management));
    }
}

/// **The register's pages name their stage once, above the title** (the
/// operator's design of 2026-11-29, grammar item 1): the register and the
/// hand-over a registration answers each carry one `2 Provision` mark, in
/// the page's head before its title, and none on a pane.
///
/// Perturbation: put the mark back on the register's pane header, and the
/// register carries two.
#[tokio::test]
async fn the_register_names_provision_once_above_its_title() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let head = r#"<p class="page-stage"><span class="stage"><b>2</b> Provision</span></p>"#;
    let (_, _, register) = send_as(&rig.app, "GET", "/admin/agents", None, &session).await;
    let (status, _, handover) = rig
        .post(
            "/admin/agents/register",
            form(&[("box", "box-a"), ("name", "karl")]),
            &session,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{handover}");
    for page in [&register, &handover] {
        assert_eq!(page.matches(r#"<span class="stage">"#).count(), 1, "{page}");
        let mark = page.find(head).unwrap_or_else(|| panic!("{page}"));
        assert!(mark < page.find("<h1>").unwrap(), "{page}");
    }
}

/// **A register and a rotation dropped and stalled**, each let go inside its bound after
/// its retry, leave the retry's credentials live (#161).
///
/// Perturbations: in `register_agent_in`, drop the look for a row written since the
/// session's read, and the retry's row is retired; in the rotation, drop it, and the
/// retry's fingerprints are replaced.
#[tokio::test]
async fn a_stalled_register_or_rotation_never_undoes_a_later_one() {
    use crate::admin_tests::{answered, dropped_and_held};
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let live = || async {
        sqlx::query_as::<_, (String, String, String)>(
            "SELECT agent_id, gate_fingerprint, admin_fingerprint FROM agent \
             WHERE box = 'box-a' AND name = 'karl' AND gate_state = 'live'",
        )
        .fetch_all(&s.pool)
        .await
        .unwrap()
    };
    let uri = "/admin/agents/register";
    let ask = form(&[("box", "box-a"), ("name", "karl")]);
    let release = dropped_and_held(&rig.app, &ada, &session, uri, ask).await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;
    let registered = live().await;
    release.notify_one();
    answered(s, &ada, "register", 2).await;
    assert_eq!(live().await, registered);

    let (uri, ask) = ("/admin/agents/rotate", form(&[("agent", &id)]));
    let release = dropped_and_held(&rig.app, &ada, &session, uri, ask.clone()).await;
    let (status, _, page) = rig.post(uri, ask, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let rotated = live().await;
    assert_ne!(rotated, registered);
    release.notify_one();
    answered(s, &ada, "rotate", 2).await;
    assert_eq!(live().await, rotated);
}

/// The row's lock, which a revocation, a register and a rotation of it wait for.
fn row_held(agent: &str) -> String {
    format!("SELECT 1 FROM agent WHERE agent_id = '{agent}' FOR UPDATE")
}

/// The ask that revokes one plane of `agent`.
fn revocation(agent: &str, plane: &str) -> (&'static str, String) {
    let ask = form(&[("agent", agent), ("plane", plane)]);
    ("/admin/agents/revoke", ask)
}

/// **A rotation asked while a revocation is still being written never brings the
/// credential back** (#161), though the revocation's transaction began first.
///
/// Perturbation: write a revocation's time as its transaction's start, and the gate's
/// plane is live again.
#[tokio::test]
async fn a_rotation_asked_before_a_revocation_landed_is_refused() {
    use crate::admin_tests::one_behind_the_other;
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;
    let rotation = ("/admin/agents/rotate", form(&[("agent", &id)]));
    let writes = [revocation(&id, "gate"), rotation];
    let ended = one_behind_the_other((s, &rig.app, &session), row_held(&id), writes).await;
    assert_eq!(ended, [StatusCode::SEE_OTHER, StatusCode::CONFLICT]);
    let states = "SELECT gate_state, admin_state FROM agent WHERE agent_id = $1";
    let states: (String, String) = sqlx::query_as(states)
        .bind(&id)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(states, ("revoked".into(), "live".into()));
}

/// **A register asked while the live row's revocation is still being written makes no
/// new one** (#161): it waits for that row, and looks again once the wait is over. One
/// with nothing written since it was asked lands.
///
/// Perturbation: in `register_agent_in`, look for a later write before the live row is
/// held, and a new row goes live past the revocation.
#[tokio::test]
async fn a_register_asked_before_a_revocation_landed_is_refused() {
    use crate::admin_tests::one_behind_the_other;
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, session) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (id, _) = rig.register(&session, "box-a", "karl").await;
    let (status, _, page) = {
        let (uri, ask) = revocation(&id, "gate");
        rig.post(uri, ask, &session).await
    };
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    let register = form(&[("box", "box-a"), ("name", "karl")]);
    let writes = [
        revocation(&id, "admin"),
        ("/admin/agents/register", register),
    ];
    let ended = one_behind_the_other((s, &rig.app, &session), row_held(&id), writes).await;
    assert_eq!(ended, [StatusCode::SEE_OTHER, StatusCode::CONFLICT]);
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM agent WHERE box = 'box-a'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1, "a new row went live past the revocation");
    rig.register(&session, "box-a", "karl").await;
}

/// The next frame admin-con receives, past any acknowledgement.
pub(crate) async fn next_frame(c: &mut Connector) -> ToClient {
    loop {
        match c.recv().await {
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// No frame but acknowledgements reaches admin-con within its bound.
pub(crate) async fn nothing_asked(c: &mut Connector) {
    let frame = c.recv().await;
    assert!(frame.is_none(), "{frame:?}");
}
