//! **A trace's lines as admin-con's feed carries them** (Spec 7.11), for the
//! fake connectors of this crate's tests: one instance a connection, its
//! `feed` line and its `run` line first, each line naming the digest of the
//! line before it.

use std::collections::VecDeque;

use crate::link::admin_service::sha256_hex;
use crate::link::catch::ZEROS;
use crate::link::feed_door;
use crate::link::frames::{FromClient, ToClient, capability};
use crate::traceview::TraceEvent;

/// **What a hello states beside its own capabilities**: the trace rides the
/// feed.
pub(crate) fn stating(capabilities: &[&str]) -> Vec<String> {
    let mut stated: Vec<String> = capabilities.iter().map(|c| (*c).to_owned()).collect();
    if !capabilities.contains(&capability::FEED) {
        stated.push(capability::FEED.to_owned());
    }
    stated
}

/// One connection's feed.
pub(crate) struct Feeding {
    agent: String,
    instance: String,
    n: u64,
    prev: String,
    /// Frames read while a line's store was waited for, which the test has
    /// not read.
    pub(crate) kept: VecDeque<ToClient>,
}

impl Feeding {
    pub(crate) fn of(agent: &str) -> Self {
        Self {
            agent: agent.to_owned(),
            instance: uuid::Uuid::new_v4().simple().to_string()[..16].to_owned(),
            n: 0,
            prev: ZEROS.to_owned(),
            kept: VecDeque::new(),
        }
    }

    /// **The frames that carry `event`**, the instance and its two first lines
    /// ahead of the connection's first. The event is its `raw`, as the worker
    /// writes it.
    pub(crate) fn frames(&mut self, event: &TraceEvent) -> Vec<FromClient> {
        let mut frames = Vec::new();
        if self.n == 0 {
            frames.push(FromClient::FeedInstance {
                instance: self.instance.clone(),
            });
            let feed = serde_json::json!({ "agent": self.agent, "instance": self.instance });
            frames.extend(self.line("feed", &feed));
            let run = serde_json::json!({
                "started": "2026-12-20T00:00:00Z", "on_full": "mark_gap", "buffer": 33_554_432,
            });
            frames.extend(self.line("run", &run));
        }
        frames.extend(self.line("event", &event.raw));
        frames
    }

    fn line(&mut self, kind: &str, body: &serde_json::Value) -> Vec<FromClient> {
        self.n += 1;
        let bytes = format!(
            "{{\"n\":{},\"prev\":\"{}\",\"{kind}\":{body}}}",
            self.n, self.prev
        )
        .into_bytes();
        self.prev = sha256_hex(&bytes);
        feed_door::parts(&self.instance, self.n, 1, &bytes)
    }

    /// Whether the frame says that the last line made is stored.
    pub(crate) fn stored(&self, frame: &ToClient) -> bool {
        matches!(frame, ToClient::FeedStored { instance, n }
            if *instance == self.instance && *n >= self.n)
    }
}

/// **The frames that the feed itself brings**, which a test of something else
/// does not read: the next line wanted, `trace_full`'s ask at an opening, and
/// a line stored.
pub(crate) fn is_of_the_feed(frame: &ToClient) -> bool {
    matches!(
        frame,
        ToClient::FeedNext { .. } | ToClient::TraceFull { .. } | ToClient::FeedStored { .. }
    )
}
