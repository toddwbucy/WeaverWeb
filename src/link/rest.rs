//! **Whether an agent is known to be at rest** (Spec 2.14; the Planner's
//! answer of 2026-12-30): contact lost with one that is raises no alert,
//! and contact lost with any other does. The row alone cannot say it. It
//! keeps the last state read, which a `load` answered since, a run started
//! from the agent's machine or a write that failed has overtaken, so the
//! row's `unloaded` counts only while this holds the reading for the
//! present one.
//!
//! **In memory alone, and not known is the start**: a server that ended
//! holds nothing, and each admission's `show` reads the agent again.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::store::AgentId;

/// **The refusals of a `load` that say another party holds the agent or
/// runs it**, so the state is not what was read.
const HELD_BY_ANOTHER: [&str; 2] = ["agent_running", "invocation_in_flight"];

/// What is known of one agent.
#[derive(Debug, Default, Clone, Copy)]
struct Known {
    /// Whether a `show`'s state landed on the row since the last thing that
    /// overtook it.
    read: bool,
    /// How often it was overtaken, so that a write that was under way
    /// meanwhile gives back no older reading.
    times: u64,
    /// The incarnation of admin-con's connection that was admitted last.
    of: i64,
    /// The latest `load` sent that no `show` sent after it has answered yet.
    load: Option<Sent>,
    /// When admin-con's connection ended; none while one stands.
    left: Option<Instant>,
}

/// A `load` in admin-con's hands.
#[derive(Debug, Clone, Copy)]
struct Sent {
    /// Its ask's number.
    id: u64,
    /// The number drawn once it stood in the channel: an ask with a higher
    /// one was sent after it.
    before: u64,
    /// Whether an earlier one was open beside it, whose run a refusal of
    /// this one says nothing about.
    beside: bool,
}

/// A reading that stood when it was overtaken, by the count of that time.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) struct Stood(u64);

impl Known {
    fn overtake(&mut self) {
        self.read = false;
        self.times += 1;
    }
}

/// Every agent's [`Known`].
#[derive(Default)]
pub(super) struct Rest(Mutex<HashMap<AgentId, Known>>);

impl Rest {
    fn at<T>(&self, agent: &AgentId, f: impl FnOnce(&mut Known) -> T) -> T {
        f(self.0.lock().unwrap().entry(agent.clone()).or_default())
    }

    /// admin-con was admitted by the connection `of`: nothing is known until
    /// a `show` of that connection lands.
    pub(super) fn admitted(&self, agent: &AgentId, of: i64) {
        self.at(agent, |k| {
            k.overtake();
            (k.left, k.of) = (None, of);
        });
    }

    /// admin-con's connection ended.
    pub(super) fn left(&self, agent: &AgentId) {
        self.at(agent, |k| k.left = Some(Instant::now()));
    }

    /// **The reading is overtaken**: the trace's door opened, which a run's
    /// start does, or a write to the row began. Answers what
    /// [`stands`](Self::stands) takes to give it back, none where none stood.
    pub(super) fn overtaken(&self, agent: &AgentId) -> Option<Stood> {
        self.at(agent, |k| {
            let stood = k.read;
            k.overtake();
            stood.then_some(Stood(k.times))
        })
    }

    /// **The write to the row landed, so what stood before it stands**,
    /// unless something overtook it again meanwhile, as the admission of
    /// another connection does.
    pub(super) fn stands(&self, agent: &AgentId, stood: Option<Stood>) {
        self.at(agent, |k| k.read |= stood == Some(Stood(k.times)));
    }

    /// **The `load` numbered `id` is put into its channel by `send`**, and
    /// `drawn` gives the number behind it. The three are one step here, so
    /// its refusal finds it. Its own number says nothing of the order: it is
    /// drawn long before the frame goes, and a `show` drawn in between may
    /// go first.
    pub(super) fn load_sent(
        &self,
        agent: &AgentId,
        id: u64,
        send: impl FnOnce(),
        drawn: impl FnOnce() -> u64,
    ) {
        self.at(agent, |k| {
            send();
            k.load = Some(Sent {
                id,
                before: drawn(),
                beside: k.load.is_some(),
            });
        });
    }

    /// Whether a `load` was sent that no `show` has answered for.
    pub(super) fn load_open(&self, agent: &AgentId) -> bool {
        self.at(agent, |k| k.load.is_some())
    }

    /// **That `load` was refused** by admin, with the refusal's `kind`: it
    /// started nothing, so what was read stands, unless the refusal says
    /// that another party holds the agent.
    pub(super) fn load_refused(&self, agent: &AgentId, id: u64, kind: &str) {
        self.at(agent, |k| {
            if HELD_BY_ANOTHER.contains(&kind) {
                k.overtake();
            }
            k.load = k.load.filter(|sent| sent.id != id || sent.beside);
        });
    }

    /// **A `show`'s state landed**, the ask numbered `id`: it is the state
    /// after every `load` sent before it, since admin-con runs one
    /// invocation at a time, in the order sent. One of a connection that
    /// another has taken the place of says nothing of the agent now.
    pub(super) fn shown(&self, agent: &AgentId, of: i64, id: u64) {
        self.at(agent, |k| {
            if k.of != of {
                return;
            }
            k.read = true;
            k.load = k.load.filter(|sent| sent.before > id);
        });
    }

    /// **Whether the row's reading is the present one.** Where admin-con
    /// ended before, it is for `within` after: a machine shut down takes both
    /// connections with it, each found silent in its own time, and past that
    /// nobody has read the agent since.
    pub(super) fn known(&self, agent: &AgentId, within: Duration) -> bool {
        self.at(agent, |k| {
            k.read && k.load.is_none() && k.left.is_none_or(|left| left.elapsed() <= within)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A reading is the present one until something overtakes it**, and
    /// what overtakes it is ended by a `show` sent after it alone.
    ///
    /// Perturbations (measured 2026-12-30): leave the reading standing over
    /// an admission, count no `load`, forget that one stood before another,
    /// take a refusal by a run that stands as no doubt, keep a refused
    /// `load`'s doubt, let a `show` sent before the `load` end it, or read
    /// past the bound after admin-con left; each fails here. So does, since
    /// 2026-12-31, to give a reading back whatever overtook it meanwhile, or
    /// to take the `show` of a connection whose place another took.
    #[test]
    fn a_reading_stands_until_something_overtakes_it() {
        const HOUR: Duration = Duration::from_secs(3600);
        let (rest, agent): (_, AgentId) = (Rest::default(), "ag-00000000000000aa".parse().unwrap());
        let known = || rest.known(&agent, HOUR);
        assert!(!known(), "a server that starts knows nothing");
        rest.admitted(&agent, 1);
        assert!(!known(), "nor before the admission's show");
        rest.shown(&agent, 1, 1);
        assert!(known());

        // A load sent: known again by a show sent after it. A show drawn
        // after the load and sent before it says nothing of it.
        let load = |id, before| rest.load_sent(&agent, id, || (), || before);
        load(2, 4);
        assert!(!known() && rest.load_open(&agent));
        for before in [1, 3] {
            rest.shown(&agent, 1, before);
            assert!(!known(), "a show sent before the load says nothing of it");
        }
        rest.shown(&agent, 1, 5);
        assert!(known() && !rest.load_open(&agent));

        // A load refused started nothing.
        load(6, 7);
        rest.load_refused(&agent, 6, "not_ready");
        assert!(known());
        // Refused since the agent runs, or another party holds it.
        for (id, kind) in [(8, "agent_running"), (11, "invocation_in_flight")] {
            load(id, id + 1);
            rest.load_refused(&agent, id, kind);
            assert!(!known(), "{kind}");
            rest.shown(&agent, 1, id + 2);
            assert!(known(), "{kind}");
        }
        // A second load refused says nothing of the first one's run.
        load(14, 15);
        load(16, 17);
        rest.load_refused(&agent, 16, "refused");
        assert!(!known());
        rest.shown(&agent, 1, 18);

        // The door opened, or a write that failed.
        let stood = rest.overtaken(&agent);
        assert!(stood.is_some() && !known());
        rest.stands(&agent, stood);
        assert!(known(), "the write landed");
        let stood = rest.overtaken(&agent);
        assert_eq!(rest.overtaken(&agent), None, "it stood once");
        rest.stands(&agent, stood);
        assert!(!known(), "it was overtaken again before the write landed");
        rest.shown(&agent, 1, 19);
        assert!(known());

        // admin-con ended: for a while, and past it no more.
        rest.left(&agent);
        assert!(known());
        std::thread::sleep(Duration::from_millis(2));
        assert!(!rest.known(&agent, Duration::from_millis(1)));
        // Another connection takes the place while the old one's write and its
        // `show` are under way: neither says how the agent stands now.
        let stood = rest.overtaken(&agent);
        rest.admitted(&agent, 2);
        rest.stands(&agent, stood);
        rest.shown(&agent, 1, 20);
        assert!(!known(), "a new admission reads the agent again");
        rest.shown(&agent, 2, 21);
        assert!(known());
    }
}
