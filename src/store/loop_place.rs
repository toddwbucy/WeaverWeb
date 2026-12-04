//! **Where an object stands on the Loop page's board** (Spec 6.3,
//! migration `0050`; act J3, child 2). A person holding `operator` moves an
//! object or a drawn card to a place of their own, and the server's layout
//! takes that place over its fixed one. One row per move, never changed or
//! removed; the board reads each name's latest ([`Store::places`]).
//!
//! **A place is keyed by the name**, so an object's versions, and the drawn
//! card an object of its name follows, stand where the name was placed.
//! Its coordinates are the centre of the item's symbol in the board's
//! units, each from 0 to [`PLACE_MOST`].
//!
//! **A move takes a save's order and grant** (Spec 6.3, 2.13): the
//! person's session and their `operator` grant re-checked inside its
//! transaction, under the identity exclusion held shared, and the name
//! re-checked as an object's or a drawn card's of the agent, its `ok`
//! outcome committed with it. A move has no version to be stale against:
//! the latest move stands.

use sqlx::Row;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::{AgentId, Store};

/// The most a coordinate of a place is, in the board's units.
pub const PLACE_MOST: i32 = 8000;

/// **A move's audited action**: the name and the coordinates.
pub fn action(name: &str, x: i32, y: i32) -> String {
    format!("board place {name} at {x},{y}")
}

/// **A name's latest place**: the centre of its symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub name: String,
    pub x: i32,
    pub y: i32,
}

/// **The outcome of a move.**
#[derive(Debug, PartialEq, Eq)]
pub enum Placed {
    Done,
    /// The session or the `operator` grant ended before the write.
    AuthorityGone,
    /// No object or drawn card of the agent bears the name.
    NotOnBoard,
}

impl Store {
    /// **A move's first record**, written before the move (Spec 2.13): the
    /// person by their session, the target the row's `bp-` identity minted
    /// for it, the action [`action`]'s.
    pub async fn place_first(
        &self,
        person: &str,
        place_id: &str,
        name: &str,
        x: i32,
        y: i32,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(principal, Target::Place(place_id), &action(name, x, y))
            .await
    }

    /// **Whether an object or a drawn card of the agent bears the name.**
    pub async fn on_board(&self, agent: &AgentId, name: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2) \
             OR EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2)",
        )
        .bind(agent.as_str())
        .bind(name)
        .fetch_one(&self.pool)
        .await?)
    }

    /// **Each name's latest place** on the agent's board, by name: its last
    /// row appended, by the table's own order, never by the clock.
    pub async fn places(&self, agent: &AgentId) -> anyhow::Result<Vec<Place>> {
        let rows = sqlx::query(
            "SELECT DISTINCT ON (name) name, x, y FROM loop_place WHERE agent_id = $1 \
             ORDER BY name, seq DESC",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Place {
                name: r.get("name"),
                x: r.get("x"),
                y: r.get("y"),
            })
            .collect())
    }

    /// **A person's move of a name to a place**: in one transaction under
    /// the identity exclusion held shared, the session and the `operator`
    /// grant re-checked, the name re-checked as an object's or a drawn
    /// card's of the agent, then the row inserted, its `ok` outcome
    /// committed with it.
    #[allow(clippy::too_many_arguments)]
    pub async fn place(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        place_id: &str,
        name: &str,
        x: i32,
        y: i32,
        first: &str,
    ) -> anyhow::Result<Placed> {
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
            return Ok(Placed::AuthorityGone);
        }
        let on_board: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2) \
             OR EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2)",
        )
        .bind(agent.as_str())
        .bind(name)
        .fetch_one(&mut *tx)
        .await?;
        if !on_board {
            tx.rollback().await?;
            return Ok(Placed::NotOnBoard);
        }
        sqlx::query(
            "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(place_id)
        .bind(agent.as_str())
        .bind(name)
        .bind(x)
        .bind(y)
        .bind(person)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "board place", self, first).await?;
        Ok(Placed::Done)
    }
}
