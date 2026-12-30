//! conforms: web-a-replay-crosses-the-link-part-by-part
//!
//! **A replay's stream on its way over one connection** (`weaver-link-Spec`
//! section 5.3; Spec 7.16): the ask goes first, and each part only after
//! admin-con holds the one before it, so every other frame of the link waits
//! behind one part at most. What an ask names and what its answer must name
//! stand here too.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::time::Instant;

use crate::link::frames::{Principal, ToClient, WireBytes};
use crate::link::replay::{Elect, Source, Waits};
use crate::replay_stream::Stream;

/// **A replay as a person asks it**: the whole stream, and what the replay
/// writes beside its tokens. Nothing of the stream's text is in its `Debug`.
#[derive(Debug, Clone)]
pub struct ReplayAsk {
    pub(super) stream: Arc<Stream>,
}

impl ReplayAsk {
    /// **The ask of `stream`**, a replay alone or one that plays on: it asks
    /// for no inner values of the model, no surprisal and no candidates, since
    /// no page draws them.
    pub fn of(stream: Arc<Stream>) -> ReplayAsk {
        ReplayAsk { stream }
    }

    pub fn stream(&self) -> &Stream {
        &self.stream
    }

    /// The run it is made from, in the link's own shape.
    pub(super) fn source(&self) -> Source {
        let of = &self.stream.source;
        Source {
            session: of.session.clone(),
            run: of.run.clone(),
            through: of.through,
        }
    }

    pub(super) fn plays_on(&self) -> bool {
        self.stream.on.is_some()
    }

    pub(super) fn frame(self, id: u64, principal: Principal) -> ToClient {
        ToClient::Replay {
            id,
            principal,
            source: self.source(),
            session: self.stream.session.clone(),
            go_on: self.stream.go_on(),
            elect: Elect {
                readout: false,
                surprisal: false,
                field: None,
            },
            bytes: self.stream.bytes(),
            sha256: self.stream.sha256.clone(),
        }
    }
}

/// One stream on its way: the parts sent, and since when the last of them, or
/// the ask, waits to be held.
struct Crossing {
    stream: Arc<Stream>,
    sent: u64,
    since: Instant,
}

/// **What a `replay_held` moves.**
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Moved {
    /// The next part goes, by its number.
    Part(u64, WireBytes),
    /// The last part is held, and the stream is let go.
    Whole,
    /// It came later than a part is waited for, so nothing more goes under
    /// its ask, and admin-con's own bound drops what it holds.
    Late,
    /// No stream crosses under this ask: it was answered, or given up.
    None,
    /// It holds another count of parts than went.
    OutOfOrder { sent: u64 },
}

/// **The streams that cross one connection**, by their ask. They go with it,
/// since nothing of an exchange outlives its connection.
#[derive(Clone, Default)]
pub(super) struct Crossings(Arc<Mutex<HashMap<u64, Crossing>>>);

impl Crossings {
    pub(super) fn begin(&self, id: u64, ask: &ReplayAsk) {
        let crossing = Crossing {
            stream: ask.stream.clone(),
            sent: 0,
            since: Instant::now(),
        };
        self.0.lock().unwrap().insert(id, crossing);
    }

    /// The ask has its answer, or never left: nothing more goes under it.
    pub(super) fn end(&self, id: u64) {
        self.0.lock().unwrap().remove(&id);
    }

    /// **admin-con holds `n` parts of the ask `id`.**
    pub(super) fn held(&self, id: u64, n: u64) -> Moved {
        let (stream, next) = {
            let mut all = self.0.lock().unwrap();
            let Some(crossing) = all.get_mut(&id) else {
                return Moved::None;
            };
            if n != crossing.sent {
                let sent = crossing.sent;
                all.remove(&id);
                return Moved::OutOfOrder { sent };
            }
            if crossing.since.elapsed() > Waits::default().part {
                all.remove(&id);
                return Moved::Late;
            }
            if n == crossing.stream.parts().len() as u64 {
                all.remove(&id);
                return Moved::Whole;
            }
            crossing.sent += 1;
            crossing.since = Instant::now();
            (crossing.stream.clone(), crossing.sent)
        };
        // Read outside the lock, since a part is 1 MiB.
        let part = stream.parts().nth(next as usize - 1);
        Moved::Part(next, WireBytes::of(part.unwrap_or_default()))
    }

    #[cfg(all(test, feature = "passkeys"))]
    pub(super) fn is_empty(&self) -> bool {
        self.0.lock().unwrap().is_empty()
    }
}

/// **The answer names the replay asked** (the operator contract's section
/// 8.21): `replaying` under the session asked, its source as sent, at least
/// one turn, and a run whose name says that it is a replay or, where it
/// `plays_on`, that it does.
pub(super) fn names_it(
    answer: &serde_json::Value,
    source: &Source,
    session: &str,
    plays_on: bool,
) -> bool {
    let text = |key: &str| answer.get(key).and_then(|v| v.as_str());
    let of = answer.get("source").cloned();
    let of = of.and_then(|of| serde_json::from_value::<Source>(of).ok());
    text("kind") == Some("replaying")
        && text("session") == Some(session)
        && of.as_ref() == Some(source)
        && text("run")
            .is_some_and(|run| run.ends_with(if plays_on { "-play-on" } else { "-replay" }))
        && answer.get("turns").and_then(|t| t.as_u64()) >= Some(1)
}

#[cfg(all(test, feature = "passkeys"))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// **An answer names the kind that was asked for**, by its run's ending: a
    /// replay is not taken for a talk that plays on, and neither way round.
    ///
    /// Perturbation: take either ending.
    #[test]
    fn a_replay_is_not_taken_for_a_talk_that_plays_on() {
        let source = Source {
            session: "garden".to_owned(),
            run: "r".to_owned(),
            through: 1,
        };
        let taken = |run: &str, plays_on| {
            let answer = serde_json::json!({"kind": "replaying", "session": "garden",
                "source": {"session": "garden", "run": "r", "through": 1}, "run": run, "turns": 1});
            names_it(&answer, &source, "garden", plays_on)
        };
        assert!(taken("r-replay", false) && taken("r-play-on", true));
        assert!(!taken("r-replay", true) && !taken("r-play-on", false));
    }

    /// **A part that is held too late gets none after it**, and nothing is owed
    /// under its ask from then on. The clock stands still but where it is moved.
    ///
    /// Perturbation: leave the time unread.
    #[tokio::test(start_paused = true)]
    async fn a_part_held_too_late_gets_no_other() {
        let of = |bytes: usize| ReplayAsk::of(Arc::new(Stream::of_text("x".repeat(bytes))));
        let crossings = Crossings::default();
        crossings.begin(1, &of(crate::replay_stream::PART + 1));
        tokio::time::advance(Duration::from_secs(29)).await;
        assert!(matches!(crossings.held(1, 0), Moved::Part(1, _)));
        tokio::time::advance(Duration::from_secs(29)).await;
        assert!(matches!(crossings.held(1, 1), Moved::Part(2, _)));
        tokio::time::advance(Duration::from_secs(31)).await;
        assert_eq!(crossings.held(1, 2), Moved::Late);
        assert_eq!(crossings.held(1, 2), Moved::None);
        assert!(crossings.is_empty());
    }
}
