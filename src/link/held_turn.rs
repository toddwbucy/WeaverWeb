//! conforms: web-a-persons-answer-to-a-held-turn-goes-through-the-held-ask
//!
//! **A held turn's answer, as the server sends it** (the operator
//! contract's section 8.17, version 9, as WeaverAgent's #809 merged it,
//! main `f459becb`).
//!
//! The agent's tripwire holds a turn and waits for a person's answer. A
//! person's `release` or `refuse` goes to admin-con in one `held_turn`
//! frame, by the line of its answer, `release-turn` or `refuse-turn`, each a
//! verb the person's grant must carry and the connection's ceiling must
//! grant. `run` and `turn` are the trace's `Held` record's, copied as its
//! envelope carries them, each 1 to 256 bytes with no control character:
//! the rule admin-con and the service check again.
//!
//! **The answer at exit 0 names what was asked**: `turn_released` for a
//! release and `turn_refused` for a refusal, each naming the run and the
//! turn sent (`listener::Expect::HeldAnswered`). A refusal (`not_held`,
//! `unanswered` and the others) is carried as it came.

use crate::link::admin_service::{self, HeldAnswer};

/// **A held turn's answer ready to send**: the answer, and the run and turn
/// the trace's `Held` record names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldTurnAnswer {
    pub(super) answer: HeldAnswer,
    pub(super) run: String,
    pub(super) turn: String,
}

impl HeldTurnAnswer {
    /// The answer `answer` to the held turn `turn` of `run`, or why not: a
    /// run or turn outside 1 to 256 bytes, or holding a control character.
    pub fn new(answer: HeldAnswer, run: &str, turn: &str) -> Result<Self, String> {
        for (what, value) in [("run", run), ("turn", turn)] {
            if !admin_service::is_held_id(value) {
                return Err(format!(
                    "the held turn's {what} is {} bytes, outside 1 to {} without a control character",
                    value.len(),
                    admin_service::HELD_ID_BOUND
                ));
            }
        }
        Ok(Self {
            answer,
            run: run.to_owned(),
            turn: turn.to_owned(),
        })
    }

    /// The answer's line, the verb the grant and the ceiling are read for.
    pub fn line(&self) -> &'static str {
        self.answer.line()
    }

    pub fn answer(&self) -> HeldAnswer {
        self.answer
    }

    pub fn run(&self) -> &str {
        &self.run
    }

    pub fn turn(&self) -> &str {
        &self.turn
    }
}
