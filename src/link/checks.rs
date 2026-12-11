//! **What Confirm's pane asks of the model's check** (Spec 6.2 and 7.6;
//! the operator's ruling of 2026-12-10, Q2): whether the agent's admin
//! connection takes the check, and the person's ask itself, through the
//! held ask a person's verb takes. The server's is its listener; the setup
//! pages' tests stand the real listener in, or a fake, as they do for the
//! transfer.

use chrono::{DateTime, Utc};
use futures::future::BoxFuture;

use crate::link::frames::VerbOutcome;
use crate::link::listener::{Act, Asker, Listener, VerbError};
use crate::store::AgentId;

/// **A check in the channel**: its first record, when the server took it,
/// and its answer to wait for, which bounds nothing of the ask.
pub struct CheckAsked {
    pub first: String,
    pub at: DateTime<Utc>,
    pub answer: BoxFuture<'static, Result<VerbOutcome, VerbError>>,
}

pub trait CheckAsk: Send + Sync {
    /// Whether the agent's admin connection stated `check`; `None` where no
    /// admitted admin connection stands.
    fn takes(&self, agent: &AgentId) -> Option<bool>;
    /// **Whether the agent's admin connection's ceiling carries
    /// `check-model`** (Spec 7.2): `None` where no admitted admin connection
    /// stands. A check outside it is refused, so the pane says so and offers
    /// to read the grants again.
    fn carries(&self, agent: &AgentId) -> Option<bool>;
    /// **The person's check, admitted and asked** as their own
    /// `check-model`: the grants, the ceiling and the capability checked
    /// under the shared hold, its first record committed before the frame.
    fn ask(&self, asker: Asker, agent: AgentId) -> BoxFuture<'_, Result<CheckAsked, VerbError>>;
}

impl CheckAsk for Listener {
    fn takes(&self, agent: &AgentId) -> Option<bool> {
        self.takes_checks(agent)
    }

    fn carries(&self, agent: &AgentId) -> Option<bool> {
        self.ceiling_carries(agent, &crate::store::identity::CHECK_LINES)
    }

    fn ask(&self, asker: Asker, agent: AgentId) -> BoxFuture<'_, Result<CheckAsked, VerbError>> {
        Box::pin(async move {
            let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
            let enqueued = self
                .ask_as_person(
                    admission,
                    &asker,
                    &agent,
                    Act::Verb(crate::store::identity::CHECK_LINES[0].to_owned()),
                )
                .await?;
            Ok(CheckAsked {
                first: enqueued.first.clone(),
                at: enqueued.at,
                answer: Box::pin(enqueued.answer()),
            })
        })
    }
}

/// **The checks running, by tuple** (Spec 6.2, step 2), held in the
/// server's memory alone: a post takes its tuple's place before it asks and
/// gives it up once the outcome's row is written, so the pane draws the
/// check running while it is and offers no second one beside it. A restart
/// drops the places; the check admin-con still runs then answers to no one,
/// and the pane offers Check the model again, whose second ask admin-con
/// refuses `busy` while the first runs.
#[derive(Default)]
pub struct Checking {
    running: std::sync::Mutex<std::collections::HashMap<String, DateTime<Utc>>>,
}

impl Checking {
    pub fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self::default())
    }

    /// When the tuple's running check was posted, where one runs.
    pub fn running(&self, tuple_id: &str) -> Option<DateTime<Utc>> {
        self.running.lock().unwrap().get(tuple_id).copied()
    }

    /// **The tuple's place taken**, or `None` where a check of it runs.
    pub fn start(self: &std::sync::Arc<Self>, tuple_id: &str) -> Option<CheckPlace> {
        let mut running = self.running.lock().unwrap();
        if running.contains_key(tuple_id) {
            return None;
        }
        running.insert(tuple_id.to_owned(), Utc::now());
        Some(CheckPlace {
            checking: self.clone(),
            tuple_id: tuple_id.to_owned(),
        })
    }
}

/// A running check's place, given up on its drop, whatever ends the task.
pub struct CheckPlace {
    checking: std::sync::Arc<Checking>,
    tuple_id: String,
}

impl Drop for CheckPlace {
    fn drop(&mut self) {
        self.checking.running.lock().unwrap().remove(&self.tuple_id);
    }
}
