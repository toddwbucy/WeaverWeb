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
    /// The latest `load` asked, by its ask's number, that no `show` asked
    /// after it has answered yet, with whether an earlier one was open
    /// beside it, whose run a refusal of this one says nothing about.
    load: Option<(u64, bool)>,
    /// When admin-con's connection ended; none while one stands.
    left: Option<Instant>,
}

/// Every agent's [`Known`].
#[derive(Default)]
pub(super) struct Rest(Mutex<HashMap<AgentId, Known>>);

impl Rest {
    fn at<T>(&self, agent: &AgentId, f: impl FnOnce(&mut Known) -> T) -> T {
        f(self.0.lock().unwrap().entry(agent.clone()).or_default())
    }

    /// admin-con was admitted: nothing is known until its `show` lands.
    pub(super) fn admitted(&self, agent: &AgentId) {
        self.at(agent, |k| (k.read, k.left) = (false, None));
    }

    /// admin-con's connection ended.
    pub(super) fn left(&self, agent: &AgentId) {
        self.at(agent, |k| k.left = Some(Instant::now()));
    }

    /// **The reading is overtaken**: the trace's door opened, which a run's
    /// start does, or a write to the row began. Answers whether it stood.
    pub(super) fn overtaken(&self, agent: &AgentId) -> bool {
        self.at(agent, |k| std::mem::take(&mut k.read))
    }

    /// The write to the row landed, so what stood before it stands.
    pub(super) fn stands(&self, agent: &AgentId, read: bool) {
        self.at(agent, |k| k.read |= read);
    }

    /// A `load` is asked, under the ask's number.
    pub(super) fn load_asked(&self, agent: &AgentId, id: u64) {
        self.at(agent, |k| k.load = Some((id, k.load.is_some())));
    }

    /// **That `load` was refused** by admin, with the refusal's `kind`: it
    /// started nothing, so what was read stands, unless the refusal says
    /// that another party holds the agent.
    pub(super) fn load_refused(&self, agent: &AgentId, id: u64, kind: &str) {
        self.at(agent, |k| {
            if HELD_BY_ANOTHER.contains(&kind) {
                k.read = false;
            }
            if k.load == Some((id, false)) {
                k.load = None;
            }
        });
    }

    /// **A `show`'s state landed**, the ask numbered `id`: it is the state
    /// after every `load` asked before it, since admin-con runs one
    /// invocation at a time, in the order asked.
    pub(super) fn shown(&self, agent: &AgentId, id: u64) {
        self.at(agent, |k| {
            k.read = true;
            k.load = k.load.filter(|(load, _)| *load > id);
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
    /// what overtakes it is ended by a `show` asked after it alone.
    ///
    /// Perturbations (measured 2026-12-30): leave the reading standing over
    /// an admission, count no `load`, forget that one stood before another,
    /// take a refusal by a run that stands as no doubt, keep a refused
    /// `load`'s doubt, let a `show` asked before the `load` end it, or read
    /// past the bound after admin-con left; each fails here.
    #[test]
    fn a_reading_stands_until_something_overtakes_it() {
        const HOUR: Duration = Duration::from_secs(3600);
        let (rest, agent): (_, AgentId) = (Rest::default(), "ag-00000000000000aa".parse().unwrap());
        let known = || rest.known(&agent, HOUR);
        assert!(!known(), "a server that starts knows nothing");
        rest.admitted(&agent);
        assert!(!known(), "nor before the admission's show");
        rest.shown(&agent, 1);
        assert!(known());

        // A load asked: known again by a show asked after it.
        rest.load_asked(&agent, 2);
        assert!(!known());
        rest.shown(&agent, 1);
        assert!(!known(), "a show asked before the load says nothing of it");
        rest.shown(&agent, 3);
        assert!(known());

        // A load refused started nothing.
        rest.load_asked(&agent, 4);
        rest.load_refused(&agent, 4, "not_ready");
        assert!(known());
        // Refused since the agent runs, or another party holds it.
        for (id, kind) in [(5, "agent_running"), (7, "invocation_in_flight")] {
            rest.load_asked(&agent, id);
            rest.load_refused(&agent, id, kind);
            assert!(!known(), "{kind}");
            rest.shown(&agent, id + 1);
            assert!(known(), "{kind}");
        }
        // A second load refused says nothing of the first one's run.
        rest.load_asked(&agent, 9);
        rest.load_asked(&agent, 10);
        rest.load_refused(&agent, 10, "refused");
        assert!(!known());
        rest.shown(&agent, 11);

        // The door opened, or a write that failed.
        assert!(rest.overtaken(&agent));
        assert!(!known());
        assert!(!rest.overtaken(&agent), "it stood once");
        rest.stands(&agent, true);
        assert!(known(), "the write landed");

        // admin-con ended: for a while, and past it no more.
        rest.left(&agent);
        assert!(known());
        std::thread::sleep(Duration::from_millis(2));
        assert!(!rest.known(&agent, Duration::from_millis(1)));
        rest.admitted(&agent);
        assert!(!known(), "a new admission reads the agent again");
    }
}
