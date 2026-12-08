//! **A drawn card, before any Python exists** (Spec 6.3, migration `0049`;
//! act J3, child 1). Drawing an object on the Loop page's board declares
//! its card first: its flow symbol, its ends and its legs, the ends and
//! legs a step may leave empty ([`Card::check_step`]). An object
//! version needs its Python and its test, so a card drawn before them is a
//! row of its own, one row per version of a name, never changed or
//! removed. The card is [`Card`], the object's own grammar, so the card a
//! drawing declares is the card the object takes.
//!
//! **A drawn card stands until an object of its name is saved**: the
//! board's read ([`Store::sketch_heads`]) leaves out every name an object
//! version of the agent bears, and a save of a card under such a name is
//! refused ([`Store::save_sketch`]), since the object's card changes with
//! the object's next version.
//!
//! **A save takes an object save's order and grant** (Spec 6.3, 2.13): the
//! person's session and their `operator` grant re-checked inside its
//! transaction, under the identity exclusion held shared, landing only
//! where the version the person read of that name is still its head, its
//! `ok` outcome committed with it. **No text enters an audit record**: the
//! record names the version's `dr-` identity, and its action the card's
//! name, its digest and its byte count ([`action`]).

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::loop_object::{Card, Refused, check_step_name};
use crate::store::loop_text::{Saved, digest};
use crate::store::{AgentId, Store};

/// **Whether `id` is a drawn card's identity**: `dr-` and 16 lowercase hex
/// digits, the schema's shape.
pub fn is_sketch_id(id: &str) -> bool {
    id.len() == 19
        && id.starts_with("dr-")
        && id[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **A save's audited action**: the name, the card's digest and its byte
/// count, never the card's text.
pub fn action(name: &str, card_sha256: &str, bytes: usize) -> String {
    format!("drawn card {name} sha256 {card_sha256}, {bytes} bytes")
}

/// **A drawn card's save, checked**: the name by a step's rule and the
/// card by a step's grammar ([`Card::check_step`]: its ends and legs may be
/// left for later), giving the card's one spelling.
pub fn checked(name: &str, card: &Card) -> Result<String, Refused> {
    check_step_name(name)?;
    card.step_text()
}

/// A stored version of a drawn card, as a page reads it.
#[derive(Debug, Clone)]
pub struct Sketch {
    pub sketch_id: String,
    pub name: String,
    pub version: i32,
    pub card: Card,
    pub card_sha256: String,
    /// The name of the person who saved it.
    pub saved_by: String,
    pub saved_at: DateTime<Utc>,
}

/// **The outcome of a drawn card's save**: a loop's or an object's, or the
/// name taken by an object since the person read the board.
#[derive(Debug)]
pub enum SketchSaved {
    Saved(Saved),
    /// An object of the name was saved: its card changes with the object.
    NameIsAnObject,
}

impl Store {
    /// **A save's first record**, written before the save (Spec 2.13): the
    /// person by their session, the target the version's `dr-` identity
    /// minted for it, the action [`action`]'s. The card is checked first; a
    /// refusal is an error, since the surface checks before it writes.
    pub async fn sketch_save_first(
        &self,
        person: &str,
        sketch_id: &str,
        name: &str,
        card: &Card,
    ) -> anyhow::Result<String> {
        let text = checked(name, card).map_err(|e| anyhow::anyhow!("{e}"))?;
        let said = action(name, &digest(&text), text.len());
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(principal, Target::Sketch(sketch_id), &said)
            .await
    }

    /// **The agent's drawn cards at their heads**, each name's latest
    /// version, by name, leaving out every name an object version of the
    /// agent bears and every step removed (migration `0060`), whose latest
    /// removal act is a removal.
    pub async fn sketch_heads(&self, agent: &AgentId) -> anyhow::Result<Vec<Sketch>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (s.name) s.sketch_id, s.name, s.version, s.card, s.card_sha256, \
             p.name AS saved_by, s.saved_at \
             FROM loop_sketch s JOIN person p ON p.person_id = s.saved_by \
             WHERE s.agent_id = $1 AND NOT EXISTS ( \
               SELECT 1 FROM loop_object o WHERE o.agent_id = s.agent_id AND o.name = s.name) \
             AND coalesce((SELECT r.act FROM loop_removal r WHERE r.agent_id = s.agent_id \
               AND r.kind = 'step' AND r.target = s.name ORDER BY r.seq DESC LIMIT 1), \
               'restored') <> 'removed' \
             ORDER BY s.name, s.version DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let card: String = r.get("card");
                Ok(Sketch {
                    sketch_id: r.get("sketch_id"),
                    name: r.get("name"),
                    version: r.get("version"),
                    card: Card::parse(&card)
                        .map_err(|e| anyhow::anyhow!("a stored drawn card: {e}"))?,
                    card_sha256: r.get("card_sha256"),
                    saved_by: r.get("saved_by"),
                    saved_at: r.get("saved_at"),
                })
            })
            .collect()
    }

    /// **Every step the agent has drawn and not removed**, each name's
    /// latest drawn card, an object of the name saved or not (the board as
    /// the business process, child 5): what the board holds an object's
    /// code against.
    pub async fn drawn_steps(&self, agent: &AgentId) -> anyhow::Result<Vec<Sketch>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (s.name) s.sketch_id, s.name, s.version, s.card, s.card_sha256, \
             p.name AS saved_by, s.saved_at \
             FROM loop_sketch s JOIN person p ON p.person_id = s.saved_by \
             WHERE s.agent_id = $1 \
             AND coalesce((SELECT r.act FROM loop_removal r WHERE r.agent_id = s.agent_id \
               AND r.kind = 'step' AND r.target = s.name ORDER BY r.seq DESC LIMIT 1), \
               'restored') <> 'removed' \
             ORDER BY s.name, s.version DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        rows.iter()
            .map(|r| {
                let card: String = r.get("card");
                Ok(Sketch {
                    sketch_id: r.get("sketch_id"),
                    name: r.get("name"),
                    version: r.get("version"),
                    card: Card::parse(&card)
                        .map_err(|e| anyhow::anyhow!("a stored drawn card: {e}"))?,
                    card_sha256: r.get("card_sha256"),
                    saved_by: r.get("saved_by"),
                    saved_at: r.get("saved_at"),
                })
            })
            .collect()
    }

    /// **Whether an object version of the agent bears the name.**
    pub async fn object_named(&self, agent: &AgentId, name: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2)",
        )
        .bind(agent.as_str())
        .bind(name)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **A person's save of a drawn card** at the version of its name they
    /// read (0 for a new name): in one transaction under the identity
    /// exclusion held shared, the session and the `operator` grant
    /// re-checked, then refused where an object of the name exists, then
    /// the version inserted at that name's head plus one only where its
    /// head is still the one read. The card is checked first
    /// ([`checked`]); a refusal there is an error, since the surface checks
    /// before it writes the first record.
    #[allow(clippy::too_many_arguments)]
    pub async fn save_sketch(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        read: i32,
        sketch_id: &str,
        name: &str,
        card: &Card,
        first: &str,
    ) -> anyhow::Result<SketchSaved> {
        let text = checked(name, card).map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut tx = crate::store::access::shared_hold(self).await?;
        let operator: bool = if session_stands(&mut tx, session_id, person).await? {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
                 AND role = 'operator' AND revoked_at IS NULL)",
            )
            .bind(person)
            .bind(agent.as_str())
            .fetch_one(&mut *tx)
            .await?
        } else {
            false
        };
        if !operator {
            tx.rollback().await?;
            return Ok(SketchSaved::Saved(Saved::AuthorityGone));
        }
        let object: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2)",
        )
        .bind(agent.as_str())
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        if object {
            tx.rollback().await?;
            return Ok(SketchSaved::NameIsAnObject);
        }
        // **A version read at the integer's top is stale**, as a loop's is.
        let Some(next) = read.checked_add(1) else {
            tx.rollback().await?;
            return Ok(SketchSaved::Saved(Saved::Stale));
        };
        let version: Option<i32> = sqlx::query_scalar(
            "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
             SELECT $1, $2, $3, $8, $5, $6, $7 \
             WHERE coalesce((SELECT max(version) FROM loop_sketch \
                             WHERE agent_id = $2 AND name = $3), 0) = $4 \
             ON CONFLICT (agent_id, name, version) DO NOTHING RETURNING version",
        )
        .bind(sketch_id)
        .bind(agent.as_str())
        .bind(name)
        .bind(read)
        .bind(&text)
        .bind(digest(&text))
        .bind(person)
        .bind(next)
        .fetch_optional(&mut *tx)
        .await?;
        let Some(version) = version else {
            tx.rollback().await?;
            return Ok(SketchSaved::Saved(Saved::Stale));
        };
        commit_with_outcome(tx, "drawn card save", self, first).await?;
        Ok(SketchSaved::Saved(Saved::Done { version }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A drawn card's identity is `dr-` and 16 lowercase hex digits**,
    /// never an SSH key's `sk-`, which the store already mints.
    #[test]
    fn a_drawn_cards_identity_has_its_own_shape() {
        assert!(is_sketch_id("dr-0123456789abcdef"));
        for not in [
            "sk-0123456789abcdef",
            "ob-0123456789abcdef",
            "dr-0123456789ABCDEF",
            "dr-0123456789abcde",
            "dr-0123456789abcdef0",
        ] {
            assert!(!is_sketch_id(not), "{not}");
        }
    }

    /// **A save's action holds no text of the card**: its name, digest and
    /// byte count alone.
    #[test]
    fn a_saves_action_names_the_card_and_holds_none_of_it() {
        let said = action("put_turn", &"a".repeat(64), 120);
        assert_eq!(
            said,
            format!("drawn card put_turn sha256 {}, 120 bytes", "a".repeat(64))
        );
    }
}
