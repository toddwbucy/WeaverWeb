//! conforms: web-a-pack-is-sealed-only-where-its-mark-stands
//!
//! **The save points an agent keeps, asked over its admin connection** (Spec
//! 7.13; `weaver-admin-operator-contract` section 8.22, version 14): how many
//! of the newest it keeps, and the marks that keep one beside them, a
//! person's own or a pack's. A person sets the number and their own mark, and
//! the server marks for a pack.
//!
//! An agent whose admin-con did not state `keep`, or whose ceiling lacks the
//! line, has no such ask, which is no fault: [`Listener::takes_keeps`] says so
//! before anything is asked.

use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::Value;

use crate::link::admin_service::{KeepAsk, OWNER_PERSON, SavePointMark};
use crate::link::frames::VerbOutcome;
use crate::link::listener::{Act, Asker, Listener, VerbError};
use crate::link::prompt_box::{SavePoints, SavePointsBack};
use crate::packing::{Keeper, Kept};
use crate::store::AgentId;

/// The line that all of this is asked by.
pub const LINE: &str = "keep-save-points";

/// How long the server waits for the answer to an ask of its own. An answer
/// that comes later is still written at the door.
const WAIT: Duration = Duration::from_secs(60);

/// **What a person asks**: a number of the contract's range, or their own mark
/// on a save point, put or taken off. Never a pack's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonKeeps(KeepAsk);

impl PersonKeeps {
    pub fn number(keep: u64) -> Option<Self> {
        Self::admitted(KeepAsk::Keep(keep))
    }

    /// Of the save point by its digest.
    pub fn mark(save_point: &str, on: bool) -> Option<Self> {
        let mark = SavePointMark {
            save_point: save_point.to_owned(),
            owner: OWNER_PERSON.to_owned(),
        };
        Self::admitted(if on {
            KeepAsk::Mark(mark)
        } else {
            KeepAsk::Unmark(mark)
        })
    }

    fn admitted(ask: KeepAsk) -> Option<Self> {
        ask.admitted().then_some(Self(ask))
    }

    pub(super) fn ask(&self) -> &KeepAsk {
        &self.0
    }
}

/// **What the agent keeps**, as an answer of its admin says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keeps {
    pub keep: u64,
    pub marks: Vec<SavePointMark>,
}

impl Keeps {
    /// The state in a `save_points_kept`, none where it is of another shape.
    fn of(answer: &Value) -> Option<Self> {
        if answer.get("kind")?.as_str()? != "save_points_kept" {
            return None;
        }
        let keep = answer.get("keep")?.as_u64()?;
        let marks: Vec<SavePointMark> = answer
            .get("marks")?
            .as_array()?
            .iter()
            .map(|mark| serde_json::from_value(mark.clone()).ok())
            .collect::<Option<_>>()?;
        let shaped = KeepAsk::Keep(keep).admitted()
            && marks.iter().all(|m| KeepAsk::Mark(m.clone()).admitted());
        shaped.then_some(Self { keep, marks })
    }
}

/// **Why an answer at exit 0 is not one to `asked`**, checked at the door: it
/// names the state after the ask, or that the save point to be marked is not
/// there.
pub(super) fn answers(asked: &KeepAsk, answer: &Value) -> Result<(), &'static str> {
    if let KeepAsk::Mark(mark) = asked
        && answer.get("kind").and_then(Value::as_str) == Some("save_point_not_here")
    {
        return match answer.get("save_point").and_then(Value::as_str) == Some(&mark.save_point) {
            true => Ok(()),
            false => Err("its save_point_not_here names another save point"),
        };
    }
    let keeps = Keeps::of(answer).ok_or("its save_points_kept names no number and marks")?;
    let after = match asked {
        KeepAsk::Keep(keep) => keeps.keep == *keep,
        KeepAsk::Mark(mark) => keeps.marks.contains(mark),
        KeepAsk::Unmark(mark) => !keeps.marks.contains(mark),
    };
    after
        .then_some(())
        .ok_or("its save_points_kept is not the state after the ask")
}

/// **A refusal that raises no alert** (Spec 2.14): what is asked is said where
/// it was asked from, on the page or on the pack's row, and nothing was lost.
/// Of the server's own asks that is every fault too.
pub(super) fn quiet(server: bool, answer: Option<&Value>) -> bool {
    let word = |key: &str| answer.and_then(|a| a.get(key)).and_then(Value::as_str);
    match word("kind") {
        Some("keep_refused") => word("cause") == Some("count"),
        Some("invocation_in_flight") => true,
        Some(_) => false,
        // A fault: the ask is made again at the job's next turn.
        None => server,
    }
}

/// What an answer says of the state, for the row that the page reads.
pub enum Said {
    Kept(Keeps),
    Listed(SavePoints),
}

impl Said {
    pub(super) fn of(outcome: &VerbOutcome) -> Option<Self> {
        let answer = outcome
            .answer
            .as_ref()
            .filter(|_| outcome.exit_code == Some(0))?;
        match outcome.verb.as_str() {
            LINE => Keeps::of(answer).map(Said::Kept),
            "list-save-points" => SavePoints::of(answer).ok().map(Said::Listed),
            _ => None,
        }
    }
}

/// **What became of an ask that admin answered.**
#[derive(Debug, Clone)]
pub enum KeptBack {
    /// The state after it.
    Kept(Keeps),
    /// The save point to be marked is not on the agent any more.
    NotHere,
    /// 100 marks stand.
    Full,
    Refused(VerbOutcome),
}

impl KeptBack {
    fn of(outcome: VerbOutcome) -> Result<Self, VerbError> {
        let answer = outcome.answer.as_ref();
        let word = |key: &str| answer.and_then(|a| a.get(key)).and_then(Value::as_str);
        Ok(match (outcome.exit_code, word("kind"), word("cause")) {
            (Some(0), Some("save_point_not_here"), _) => KeptBack::NotHere,
            (Some(0), ..) => match answer.and_then(Keeps::of) {
                Some(keeps) => KeptBack::Kept(keeps),
                None => return Err(VerbError::Server("its answer names no state".into())),
            },
            (_, Some("keep_refused"), Some("count")) => KeptBack::Full,
            _ => KeptBack::Refused(outcome),
        })
    }
}

impl Listener {
    /// **A person's ask of what the agent keeps**, admitted and asked as any
    /// verb of theirs is, with `keep-save-points`. Beside its first record
    /// stands what was asked.
    pub async fn keep_for_person(
        &self,
        asker: &Asker,
        agent: &AgentId,
        keeps: PersonKeeps,
    ) -> Result<KeptBack, VerbError> {
        let admission = self.admit_ask(&asker.person_id).ok_or(VerbError::Shed)?;
        let asked = self
            .ask_as_person(admission, asker, agent, Act::KeepSavePoints(keeps))
            .await?;
        KeptBack::of(asked.answer().await?)
    }

    /// **The server's mark on a save point that is no pack's yet**, under a
    /// number of its own in the form of a pack's: a talk is played on from it.
    pub(crate) async fn mark_for_server(
        &self,
        agent: &AgentId,
        save_point: &str,
        number: &str,
    ) -> Result<KeptBack, VerbError> {
        let ask = KeepAsk::Mark(of_pack(save_point, number));
        self.keep_for_pack(agent, ask).await
    }

    /// The server's own mark for a pack, or its lifting.
    async fn keep_for_pack(&self, agent: &AgentId, ask: KeepAsk) -> Result<KeptBack, VerbError> {
        KeptBack::of(self.keep_as_server(agent, ask, WAIT).await?)
    }

    /// **The server's own listing of the save points**, for the choice of a
    /// pack; none where the agent does not give one now.
    pub async fn list_for_packs(&self, agent: &AgentId) -> Option<SavePoints> {
        match self.save_points_as_server(agent, WAIT).await {
            Ok(SavePointsBack::Listed(listed)) => Some(listed),
            _ => None,
        }
    }
}

const NOT_HERE: &str = "the agent no longer has the save point that it was to end at";
const FULL: &str = "the agent holds 100 marks already, and every pack needs one. Delete a pack, or take a mark of your own off a save point";

/// A refusal's word, where it is one: small letters, digits and `_`.
fn word_of(kind: Option<&str>) -> &str {
    let is_word = |k: &&str| {
        let of_word = |b: u8| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_');
        (1..=64).contains(&k.len()) && k.bytes().all(of_word)
    };
    kind.filter(is_word).unwrap_or("no word")
}

/// A pack's mark on the save point it ends at.
fn of_pack(digest: &str, pack_id: &str) -> SavePointMark {
    SavePointMark {
        save_point: digest.to_owned(),
        owner: pack_id.to_owned(),
    }
}

/// **The agent's admin keeps a pack's save point.** Whatever leaves it unknown
/// whether the mark stands is no answer: the same is asked again later, which
/// is no fault.
impl Keeper for Listener {
    fn keep<'a>(
        &'a self,
        agent: &'a AgentId,
        digest: &'a str,
        pack_id: &'a str,
    ) -> BoxFuture<'a, Kept> {
        Box::pin(async move {
            let ask = KeepAsk::Mark(of_pack(digest, pack_id));
            match self.keep_for_pack(agent, ask).await {
                Ok(KeptBack::Kept(_)) => Kept::Stands,
                Ok(KeptBack::NotHere) => Kept::Refused(NOT_HERE.to_owned()),
                Ok(KeptBack::Full) => Kept::Refused(FULL.to_owned()),
                Ok(KeptBack::Refused(outcome)) => {
                    let answer = outcome.answer.as_ref();
                    let kind = answer.and_then(|a| a.get("kind")).and_then(Value::as_str);
                    match kind {
                        Some("invocation_in_flight") => Kept::Away,
                        kind => Kept::Refused(format!(
                            "the agent refused to keep the save point that it was to end at ({})",
                            word_of(kind)
                        )),
                    }
                }
                Err(e) => {
                    tracing::info!("{agent}: pack {pack_id} waits for its mark: {e}");
                    Kept::Away
                }
            }
        })
    }

    fn able(&self, agent: &AgentId) -> bool {
        self.takes_keeps(agent) == Some(true)
    }

    fn list<'a>(&'a self, agent: &'a AgentId) -> BoxFuture<'a, bool> {
        Box::pin(async { self.list_for_packs(agent).await.is_some() })
    }

    fn let_go<'a>(
        &'a self,
        agent: &'a AgentId,
        digest: &'a str,
        pack_id: &'a str,
    ) -> BoxFuture<'a, bool> {
        Box::pin(async move {
            let ask = KeepAsk::Unmark(of_pack(digest, pack_id));
            matches!(self.keep_for_pack(agent, ask).await, Ok(KeptBack::Kept(_)))
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// **An answer is held against what was asked.**
    ///
    /// Perturbations: take any `save_points_kept`, and the state before the
    /// ask passes; take `save_point_not_here` for a number, or of another save
    /// point.
    #[test]
    fn an_answer_is_the_state_after_the_ask() {
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        let mark = |of: &str| PersonKeeps::mark(of, true).unwrap().0;
        let off = |of: &str| PersonKeeps::mark(of, false).unwrap().0;
        let number = |n| PersonKeeps::number(n).unwrap().0;
        let kept = |keep: u64, marks: &[(&str, &str)]| {
            let marks: Vec<_> = marks
                .iter()
                .map(|(s, o)| json!({"save_point": s, "owner": o}))
                .collect();
            json!({"kind": "save_points_kept", "keep": keep, "marks": marks})
        };
        let gone = |of: &str| json!({"kind": "save_point_not_here", "save_point": of});
        for (asked, answer, fits) in [
            (number(3), kept(3, &[]), true),
            (number(3), kept(10, &[]), false),
            (number(3), gone(&a), false),
            (mark(&a), kept(10, &[(&a, "person")]), true),
            (mark(&a), kept(10, &[(&a, "tp-0123456789abcdef")]), false),
            (mark(&a), kept(10, &[(&b, "person")]), false),
            (mark(&a), gone(&a), true),
            (mark(&a), gone(&b), false),
            (off(&a), kept(10, &[(&a, "tp-0123456789abcdef")]), true),
            (off(&a), kept(10, &[(&a, "person")]), false),
            (off(&a), gone(&a), false),
            (number(3), kept(3, &[(&a, "somebody")]), false),
            (number(3), json!({"kind": "save_points_kept"}), false),
        ] {
            assert_eq!(answers(&asked, &answer).is_ok(), fits, "{asked:?} {answer}");
        }
        assert!(PersonKeeps::number(0).is_none() && PersonKeeps::number(1001).is_none());
        assert!(PersonKeeps::mark("A", true).is_none());
    }
}
