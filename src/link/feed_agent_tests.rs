//! **An agent whose trace comes by its feed, for the tests** (Spec 7.11): the
//! real listener and its catch, the real admin-con, and one fake service behind
//! it that runs the verbs, sends the box's log and serves the feed. No agent is
//! reached.

use super::admin_con::{AdminConConfig, VERB_BOUND};
use super::admin_con_tests::installed;
use super::admin_service::{self, Purpose, sha256_hex, word};
use super::catch::{AGENT_BYTES, Config, TOTAL_BYTES, ZEROS};
use super::fake_feed::Served;
use super::fake_service::{Act, Script};
use super::run_end_tests::wait_shows;
use super::service_invoker::ServiceInvoker;
use super::tests::{Lab, SILENCE, SOON};
use crate::store::AgentId;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use weaver_connectors::link::admin_con_rig::{Running, Service, config};

/// How often the fake says that the feed is quiet: a verb's drain waits for it.
const IDLE: Duration = Duration::from_millis(200);

/// **What the agent writes**: its lines, each chained to the one before it.
#[derive(Clone)]
pub struct Feed {
    pub service: Arc<Service>,
    written: Arc<Mutex<Written>>,
}

struct Written {
    lines: u64,
    last: Vec<u8>,
}

impl Feed {
    fn new(grants: &[&str], state: &str) -> Self {
        let service = Service::new(grants, state);
        service.fake.with(|s| {
            s.speaks = admin_service::VERSION;
            s.feed_idle = IDLE;
        });
        let written = Written {
            lines: 0,
            last: Vec::new(),
        };
        let feed = Self {
            service,
            written: Arc::new(Mutex::new(written)),
        };
        let instance = feed.service.fake.with(|s| s.instance.clone());
        feed.line("feed", json!({"agent": "karl", "instance": instance}));
        feed
    }

    fn line(&self, member: &str, holds: Value) {
        let mut written = self.written.lock().unwrap();
        let prev = match written.last.strip_suffix(b"\n") {
            Some(line) => sha256_hex(line),
            None => ZEROS.to_owned(),
        };
        written.lines += 1;
        let n = written.lines;
        written.last =
            format!("{{\"n\":{n},\"prev\":\"{prev}\",\"{member}\":{holds}}}\n").into_bytes();
        let line = written.last.clone();
        self.service.fake.with(|s| s.feed_later.push_back(line));
    }

    /// A run begins.
    pub fn run(&self) {
        let started = json!({"started": "2026-12-20T00:00:00Z", "on_full": "mark_gap",
            "buffer": 33_554_432});
        self.line("run", started);
    }

    /// An event of `run`, `n` in its payload to tell it from the others.
    pub fn event_of(&self, run: &str, n: u64, kind: &str) {
        let event = json!({"kind": kind, "run": run, "turn": "t-1", "sequence": n.to_string(),
            "wall_ms": 1_790_000_000_000_u64 + n,
            "payload": {"n": n, "declaration": format!("sha-{n}")}});
        self.line("event", event);
    }

    pub fn event(&self, n: u64, kind: &str) {
        self.event_of("run-1", n, kind);
    }

    /// The run ends, with an `unload` before it or without.
    pub fn end(&self) {
        self.line("end", json!({"reason": "closed"}));
    }

    /// Wait until the service has sent every line.
    pub async fn sent(&self) {
        let lines = self.written.lock().unwrap().lines;
        let until = tokio::time::Instant::now() + SOON;
        while (self.service.fake.with(|s| s.feed_later_written) as u64) < lines {
            assert!(
                tokio::time::Instant::now() < until,
                "never sent {lines} lines"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    /// **The next verb**, after `delay`, with the agent in `state` from then on.
    /// `writes` is run as the verb runs.
    pub fn script(
        &self,
        delay: Duration,
        state: Option<&str>,
        writes: impl FnOnce(&Feed) + Send + 'static,
    ) {
        let mut script = Script::of(None, Act::State);
        script.delay = delay;
        script.then_state = state.map(str::to_owned);
        let feed = self.clone();
        script.after = Some(Box::new(move || writes(&feed)));
        self.service.fake.script(script);
    }

    /// **The service takes no trace connection**: the door closes, and stays so.
    pub fn shut(&self) {
        let fake = &self.service.fake;
        fake.refuse(Some(Purpose::Trace), word::RELAY_UNREACHABLE);
        fake.with(|s| s.close_feeds = true);
    }

    /// It takes them again, says the last line that it said before, and that
    /// it holds no more.
    pub fn open(&self) {
        let (last, next) = {
            let written = self.written.lock().unwrap();
            (written.last.clone(), written.lines + 1)
        };
        let idle = format!("{}\n", json!({"idle": {"next": next}})).into_bytes();
        self.service.fake.with(|s| {
            let open =
                json!({"open": {"version": admin_service::FEED_VERSION, "instance": s.instance}});
            s.feeds.push_back(Served {
                open: format!("{open}\n").into_bytes(),
                lines: vec![last, idle],
                closes: false,
            });
            s.close_feeds = false;
            s.refuse = None;
        });
    }
}

pub struct Agent {
    pub lab: Lab,
    pub id: AgentId,
    pub con: Running,
    pub feed: Feed,
    /// How many verbs the admission and the door's opening ran.
    first: usize,
    _out: tempfile::TempDir,
    _store: tempfile::TempDir,
}

impl Agent {
    /// **An agent that stands**: admin-con admitted, the feed's door open, and the
    /// shows of both landed where `show` is granted.
    pub async fn standing(grants: &[&str], state: &str) -> Option<Self> {
        Self::shaped(SILENCE, grants, state, |_| {}).await
    }

    pub async fn shaped(
        silence: Duration,
        grants: &[&str],
        state: &str,
        shape: impl FnOnce(&mut AdminConConfig),
    ) -> Option<Self> {
        let lab = Lab::open_with(silence).await?;
        let store = crate::test_dir::tempdir().unwrap();
        let config_of = Config {
            dir: store.path().to_owned(),
            agent_bytes: AGENT_BYTES,
            total_bytes: TOTAL_BYTES,
        };
        lab.listener.catch_into(config_of).await.unwrap();
        let feed = Feed::new(grants, state);
        feed.run();
        let out = crate::test_dir::tempdir().unwrap();
        let (id, path) = installed(&lab, &feed.service.fake.socket, out.path(), None).await;
        let mut cfg = config(&path);
        shape(&mut cfg);
        // The service's own client, and not the rig's wrapper of it, which
        // says of no service that it carries the feed.
        let client = ServiceInvoker::new(&feed.service.fake.socket, "karl", VERB_BOUND);
        let mut con = Running::start(cfg, Arc::new(client));
        con.wait("admitted", |s| s.admitted).await;
        lab.wait_for(&id, "the feed's door open", |a| a.trace_door == Some(true))
            .await;
        if grants.contains(&"show") {
            wait_shows(&lab, &id, 2).await;
        }
        let first = feed.service.ran().len();
        Some(Self {
            lab,
            id,
            con,
            feed,
            first,
            _out: out,
            _store: store,
        })
    }

    /// The verbs that ran since it stands.
    pub fn ran(&self) -> Vec<String> {
        self.feed.service.ran().split_off(self.first)
    }

    /// Wait until `n` verbs ran since it stands.
    pub async fn wait_ran(&self, n: usize) {
        let until = tokio::time::Instant::now() + SOON;
        while self.ran().len() < n {
            assert!(tokio::time::Instant::now() < until, "{:?}", self.ran());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The service takes no trace connection, and the row reads the door closed.
    pub async fn close_the_door(&self) {
        self.feed.shut();
        self.lab
            .wait_for(&self.id, "the door closed", |a| a.trace_door == Some(false))
            .await;
    }

    pub async fn open_the_door(&self) {
        self.feed.open();
        self.lab
            .wait_for(&self.id, "the door open", |a| a.trace_door == Some(true))
            .await;
    }
}
