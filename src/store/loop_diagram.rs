//! **The loop's drawing, read only** (Spec 6.3, migrations `0059`, `0060`
//! and `0063`). The operator once drew the loop as steps and wires on the
//! Loop page's board. A step is a drawn card or an object (`loop_sketch`,
//! `loop_object`); a **wire** is a record of its own, so a decision may have
//! two ways out, each labelled, of five kinds by its ends: a flow, a call to
//! the decoder's port, a write to state, a read from state and the tee's wire
//! to state. Every wire has a number (`loop_wire_number`). A **removal** is a
//! recorded act, never a deletion, and so is the restore that an undo wrote.
//! The board is gone and nothing writes these tables any more; what was drawn
//! is still read.
//!
//! **The latest act per target rules**, the last appended by `seq`.

use sqlx::Row;

use crate::store::{AgentId, Store};

/// **Where a pass starts**: a wire's from-end alone. It fits no step's
/// name, so no step is ever named so.
pub const TURN_IN: &str = "turn-in";
/// **Where a pass ends**: a wire's to-end alone.
pub const TURN_ENDS: &str = "turn-ends";

/// The most a way out's label is, in bytes.
pub const LABEL_MOST: usize = 32;

/// **The decoder's port on the SPU**: a call's to-end alone, from a step
/// alone (the board as the harness, child 3), the `decode` ask.
pub const DECODER: &str = "spu.decoder";
/// **The tee**: from-end alone, of its one wire, to state.
pub const TEE: &str = "tee";
/// **State**: a write's and the tee's to-end, a read's from-end.
pub const STATE: &str = "state";

/// **Whether an end is a fixed piece's**, the gate's two, the decoder's
/// port, the tee or state, and so never a step's, whatever a step is named.
pub fn is_fixed(end: &str) -> bool {
    matches!(end, TURN_IN | TURN_ENDS | DECODER | TEE | STATE)
}

/// **The five kinds of wire** (Spec 6.3, the board as the harness), each
/// following from its two ends and stored in no column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireKind {
    /// A step to a step, from turn in or to turn ends.
    Flow,
    /// A step to the decoder's port: the `decode` ask.
    Call,
    /// A step to state: the `write` ask.
    Write,
    /// State to a step: the `read` and `recall` asks.
    Read,
    /// The tee to state: what the tee keeps.
    Keeps,
}

impl WireKind {
    pub fn word(self) -> &'static str {
        match self {
            WireKind::Flow => "a flow",
            WireKind::Call => "a call",
            WireKind::Write => "a write",
            WireKind::Read => "a read",
            WireKind::Keeps => "what the tee keeps",
        }
    }
}

/// A call not from a step.
pub const CALL_FROM_A_STEP: &str =
    "A call goes from a step to the decoder's port, and from nothing else.";
/// A tee's wire to anything but state.
pub const TEE_TO_STATE: &str = "The tee's one wire goes to state, and to nothing else.";
/// A write not from a step.
pub const WRITE_FROM_A_STEP: &str =
    "A write goes from a step to state; the tee's wire to state is the only other.";
/// A read not to a step.
pub const READ_TO_A_STEP: &str = "A read goes from state to a step, and to nothing else.";

/// **A wire that passes every step by**, turn in straight to turn ends,
/// refused (CodeRabbit on #370): a pass that calls no step is no loop's,
/// so no kind is read of one.
pub const WIRE_PAST_EVERY_STEP: &str =
    "A wire from turn in straight to turn ends passes every step by; join a step to either.";

/// **A wire's kind, from its two ends**, each as its stored row names it: a
/// call from a step alone, the tee's wire to state alone, a write
/// from a step, a read to a step, a flow between steps and the gate's two
/// ends; any other wire between two fixed pieces refused with its sentence.
pub fn kind_of(from: &str, to: &str) -> Result<WireKind, String> {
    let step = |end: &str| !is_fixed(end);
    if from == to {
        return Err(WIRE_TO_ITSELF.to_owned());
    }
    if from == TURN_IN && to == TURN_ENDS {
        return Err(WIRE_PAST_EVERY_STEP.to_owned());
    }
    if to == DECODER {
        return if step(from) {
            Ok(WireKind::Call)
        } else {
            Err(CALL_FROM_A_STEP.to_owned())
        };
    }
    if from == TEE {
        return if to == STATE {
            Ok(WireKind::Keeps)
        } else {
            Err(TEE_TO_STATE.to_owned())
        };
    }
    if to == STATE {
        return if step(from) {
            Ok(WireKind::Write)
        } else {
            Err(WRITE_FROM_A_STEP.to_owned())
        };
    }
    if from == STATE {
        return if step(to) {
            Ok(WireKind::Read)
        } else {
            Err(READ_TO_A_STEP.to_owned())
        };
    }
    Ok(WireKind::Flow)
}

/// A wire's refusal where its two ends are one.
pub const WIRE_TO_ITSELF: &str = "A wire joins two different ends.";

/// **A way out's label, checked**: a letter or digit first, then letters,
/// digits, spaces, `_` and `-`, at most [`LABEL_MOST`] bytes, the schema's
/// rule.
pub fn check_label(label: &str) -> Result<(), String> {
    let mut bytes = label.bytes();
    let first_ok = bytes.next().is_some_and(|b| b.is_ascii_alphanumeric());
    if !first_ok
        || label.len() > LABEL_MOST
        || !bytes.all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'_' | b'-'))
    {
        return Err(format!(
            "A way out's label starts with a letter or a digit, holds letters, digits, spaces, _ and - alone, and is at most {LABEL_MOST} characters."
        ));
    }
    Ok(())
}

/// A wire standing on the drawing, as a page reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wire {
    pub wire_id: String,
    /// **Its number**, the agent's highest plus one when it was drawn,
    /// never changed and never reused (`loop_wire_number`).
    pub number: i32,
    /// **The number a changed end replaced**, where one made it.
    pub replaced: Option<i32>,
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    /// The name of the person who drew it.
    pub saved_by: String,
}

/// **Whether a step stands**: an object or a drawn card of the agent bears
/// the name, and its latest removal act is not a removal.
const STEP_STANDS: &str = "SELECT (EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2) \
     OR EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2)) \
     AND coalesce((SELECT act FROM loop_removal WHERE agent_id = $1 AND kind = 'step' \
                   AND target = $2 ORDER BY seq DESC LIMIT 1), 'restored') <> 'removed'";

/// **The agent's wires standing**, in the order they were drawn, each with
/// its number; `$1` the agent.
const WIRES_STANDING: &str = "SELECT w.wire_id, n.number, n.replaced, w.from_end, w.to_end, w.label, \
            p.name AS saved_by \
     FROM loop_wire w JOIN person p ON p.person_id = w.saved_by \
     JOIN loop_wire_number n ON n.wire_id = w.wire_id \
     WHERE w.agent_id = $1 AND coalesce((SELECT r.act FROM loop_removal r \
       WHERE r.agent_id = w.agent_id AND r.kind = 'wire' AND r.target = w.wire_id \
       ORDER BY r.seq DESC LIMIT 1), 'restored') <> 'removed' \
     ORDER BY w.seq";

fn wire_of(r: &sqlx::postgres::PgRow) -> Wire {
    Wire {
        wire_id: r.get("wire_id"),
        number: r.get("number"),
        replaced: r.get("replaced"),
        from: r.get("from_end"),
        to: r.get("to_end"),
        label: r.get("label"),
        saved_by: r.get("saved_by"),
    }
}

/// **The agent's wires standing whose ends stand**, read on `conn`: each
/// wire standing, and each of its ends a fixed piece's or a step that
/// stands, as the board draws it.
async fn wires_standing_on(
    conn: &mut sqlx::PgConnection,
    agent: &AgentId,
) -> anyhow::Result<Vec<Wire>> {
    let rows = sqlx::query(WIRES_STANDING)
        .bind(agent.as_str())
        .fetch_all(&mut *conn)
        .await?;
    let mut out = Vec::new();
    'wires: for w in rows.iter().map(wire_of) {
        for end in [&w.from, &w.to] {
            if is_fixed(end) {
                continue;
            }
            let stands: bool = sqlx::query_scalar(STEP_STANDS)
                .bind(agent.as_str())
                .bind(end)
                .fetch_one(&mut *conn)
                .await?;
            if !stands {
                continue 'wires;
            }
        }
        out.push(w);
    }
    Ok(out)
}

/// **A step's ends by its wires** (CodeRabbit on #384, round 3; Spec 6.3):
/// its start, the from end of the lowest-numbered flow wire into it, and
/// its end, the to end of the lowest-numbered flow wire out of it, each
/// written as the wire writes it, `turn-in` and `turn-ends` for the gate's
/// two ends; none where no such wire stands. A call, a write or a read is
/// one of its asks, never its line.
pub fn wired_ends(name: &str, wires: &[Wire]) -> (Option<String>, Option<String>) {
    let mut flows: Vec<&Wire> = wires
        .iter()
        .filter(|w| kind_of(&w.from, &w.to) == Ok(WireKind::Flow))
        .collect();
    flows.sort_by_key(|w| w.number);
    let from = flows.iter().find(|w| w.to == name).map(|w| w.from.clone());
    let to = flows.iter().find(|w| w.from == name).map(|w| w.to.clone());
    (from, to)
}

/// **A card with each end it leaves empty taken from its step's wires**
/// ([`wired_ends`]); an end it writes is kept. The card itself is never
/// changed: the ends are read where a draft is offered and saved.
pub fn with_wired_ends(
    card: &crate::store::loop_object::Card,
    name: &str,
    wires: &[Wire],
) -> crate::store::loop_object::Card {
    let (from, to) = wired_ends(name, wires);
    let mut out = card.clone();
    if out.from.is_empty() {
        out.from = from.unwrap_or_default();
    }
    if out.to.is_empty() {
        out.to = to.unwrap_or_default();
    }
    out
}

impl Store {
    /// **Whether a step of the agent stands** under the name.
    pub async fn step_stands(&self, agent: &AgentId, name: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(STEP_STANDS)
            .bind(agent.as_str())
            .bind(name)
            .fetch_one(&self.pool)
            .await?)
    }

    /// **The agent's wires standing**, in the order they were drawn, each
    /// with its number.
    pub async fn wires(&self, agent: &AgentId) -> anyhow::Result<Vec<Wire>> {
        let rows = sqlx::query(WIRES_STANDING)
            .bind(agent.as_str())
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.iter().map(wire_of).collect())
    }

    /// **The agent's wires standing whose ends stand** ([`wires_standing_on`]).
    pub async fn wires_whose_ends_stand(&self, agent: &AgentId) -> anyhow::Result<Vec<Wire>> {
        let mut conn = self.pool.acquire().await?;
        wires_standing_on(&mut conn, agent).await
    }

    /// **The steps removed**: each name whose latest removal act is a
    /// removal, by name.
    pub async fn removed_steps(&self, agent: &AgentId) -> anyhow::Result<Vec<String>> {
        Ok(sqlx::query_scalar(
            "SELECT target FROM ( \
               SELECT DISTINCT ON (target) target, act FROM loop_removal \
               WHERE agent_id = $1 AND kind = 'step' ORDER BY target, seq DESC) latest \
             WHERE act = 'removed' ORDER BY target",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?)
    }
}
