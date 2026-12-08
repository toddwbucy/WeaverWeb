//! conforms: web-a-cards-asks-and-its-wires-agree
//!
//! **The loop's drawing as records** (Spec 6.3, migrations `0059` and
//! `0060`; the board as the agent's business process, child 3). The
//! operator draws the loop as steps and wires. A step is a drawn card or
//! an object (`loop_sketch`, `loop_object`); a **wire** is a record of its
//! own, so a decision may have two ways out, each labelled, of five kinds
//! by its ends (the board as the harness, child 3, migration `0063`): a
//! flow, a call to the decoder's port, a write to state, a read from state
//! and the tee's wire to state. **Every wire has a number**, the agent's
//! highest plus one under the agent's drawing lock, never changed and
//! never reused (`loop_wire_number`). A **removal**
//! is a recorded act, never a deletion: the thing leaves the board and
//! stays in the history, and a removed step with code keeps its code. An
//! **undo** appends the opposite of the person's own last act on the agent.
//! The diagram's versions are this sequence of acts ([`Store::history`]).
//!
//! **Every write takes a save's order and grant** (Spec 6.3, 2.13): the
//! person's session and their `operator` grant re-checked inside its
//! transaction, under the identity exclusion held shared, its target
//! re-checked there, its `ok` outcome committed with it.
//!
//! **The latest act per target rules**, the last appended by `seq`. A
//! person's last act across the four tables a drawing writes (a drawn
//! card's version, a place, a wire, a removal or restore) is taken by its
//! time, the one order the four share; a row an undo wrote, and an act an
//! undo reversed, are never the act a later undo takes, so undoing again
//! walks further back.

use chrono::{DateTime, Utc};
use sqlx::Row;

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::loop_object::check_name;
use crate::store::loop_text::digest;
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

/// **An end as the page says it**: the two ends of a pass in words, the
/// fixed pieces by name, a step by its name.
pub fn end_said(end: &str) -> &str {
    match end {
        TURN_IN => "turn in",
        TURN_ENDS => "turn ends",
        DECODER => "the decoder",
        TEE => "the tee",
        STATE => "state",
        name => name,
    }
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

/// An end naming the SPU itself.
pub const NOT_THE_SPU: &str =
    "A wire ends on the decoder's port, spu.decoder, never on the SPU itself.";
/// An end naming the harness.
pub const NOT_THE_HARNESS: &str = "The board stands for the harness: no wire ends on it, and its asks are a step's asks with no wire.";
/// An end naming a dashed port.
pub const NOT_CALLABLE_YET: &str =
    "An adapter's port and STE100's are dashed, not callable yet: no wire ends on them.";
/// An end on the SPU that names no port of it.
pub const NO_SUCH_PORT: &str = "The SPU's one port a wire ends on is the decoder's, spu.decoder.";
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

/// **An end no wire takes, whichever side**: the SPU itself, the harness,
/// a dashed port or another of the SPU's words.
fn never_an_end(end: &str) -> Option<&'static str> {
    match end {
        "spu" => Some(NOT_THE_SPU),
        "harness" => Some(NOT_THE_HARNESS),
        "spu.adapter" | "spu.ste100" => Some(NOT_CALLABLE_YET),
        other if other.starts_with("spu.") && other != DECODER => Some(NO_SUCH_PORT),
        _ => None,
    }
}

/// **A wire's from-end, checked**: `turn-in`, `tee`, `state` or a step's
/// name by an object's rule.
pub fn check_from(end: &str) -> Result<(), String> {
    if let Some(never) = never_an_end(end) {
        return Err(never.into());
    }
    match end {
        TURN_IN | TEE | STATE => Ok(()),
        TURN_ENDS => Err("A wire leaves from a step or from turn in, never from turn ends.".into()),
        DECODER => Err(
            "A wire ends on the decoder's port and never leaves from it: its answer is the call's."
                .into(),
        ),
        name => check_name(name).map_err(|e| e.0),
    }
}

/// **A wire's to-end, checked**: `turn-ends`, `spu.decoder`, `state` or a
/// step's name.
pub fn check_to(end: &str) -> Result<(), String> {
    if let Some(never) = never_an_end(end) {
        return Err(never.into());
    }
    match end {
        TURN_ENDS | DECODER | STATE => Ok(()),
        TURN_IN => Err("A wire goes to a step or to turn ends, never to turn in.".into()),
        TEE => Err("The tee takes no wire: its one wire leaves it, to state.".into()),
        name => check_name(name).map_err(|e| e.0),
    }
}

/// **A wire that passes every step by**, turn in straight to turn ends,
/// refused (CodeRabbit on #370): a pass that calls no step is no loop's,
/// so the drawing never holds one, by the form or by a proposal.
pub const WIRE_PAST_EVERY_STEP: &str =
    "A wire from turn in straight to turn ends passes every step by; join a step to either.";

/// **A wire's kind, from its two ends**, each already checked on its own
/// side: a call from a step alone, the tee's wire to state alone, a write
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

/// **A wire's two ends, checked together**: each by its own rule, the two
/// different, of a kind the ends admit, and never turn in straight to turn
/// ends.
pub fn check_ends(from: &str, to: &str) -> Result<WireKind, String> {
    check_from(from)?;
    check_to(to)?;
    kind_of(from, to)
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

/// **A wire's audited action**: its ends, its label and the wire a changed
/// end replaces. Its number is taken inside the write, after this record,
/// so the record names the wire's row, which the number is kept against.
pub fn wire_action(from: &str, to: &str, label: Option<&str>, replaces: Option<&str>) -> String {
    let mut action = format!("board wire {from} to {to}");
    if let Some(label) = label {
        action.push_str(&format!(" ({label})"));
    }
    if let Some(old) = replaces {
        action.push_str(&format!(", replacing {old}"));
    }
    action
}

/// **What a removal names**: a step by its name, a wire by its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Step,
    Wire,
}

impl Kind {
    pub fn word(self) -> &'static str {
        match self {
            Kind::Step => "step",
            Kind::Wire => "wire",
        }
    }

    pub fn of(word: &str) -> Option<Kind> {
        match word {
            "step" => Some(Kind::Step),
            "wire" => Some(Kind::Wire),
            _ => None,
        }
    }
}

/// **A removal's audited action**: the act, the kind and its target.
pub fn removal_action(act: &str, kind: Kind, target: &str) -> String {
    format!("board {act} {} {target}", kind.word())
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

impl Wire {
    /// **The wire in words**, as Contract lists it: "wire 3, from
    /// check_room to the decoder".
    pub fn said(&self) -> String {
        wire_said(self.number, &self.from, &self.to)
    }
}

/// **A numbered wire in words**: "wire N, from" its from end "to" its to
/// end.
pub fn wire_said(number: i32, from: &str, to: &str) -> String {
    format!("wire {number}, from {} to {}", end_said(from), end_said(to))
}

/// **A card's asks against its step's wires** (Spec 6.3, a card's asks and
/// its wires agree; the board as the harness, child 6): a card asking
/// `decode` whose step has no call wire to the decoder's port, or a call
/// wire from the step whose card asks no `decode`, is a difference named,
/// and so for `write` with a write wire to state and for `read` or `recall`
/// with a read wire from state. `asks` are the card's legs' asks, a drawn
/// card's as an object's. Each difference is one sentence: the asks with
/// no wire first, in the order `decode`, `write`, `read`, `recall`, then
/// the wires with no ask by number.
pub fn asks_against_wires(name: &str, asks: &[&str], wires: &[Wire]) -> Vec<String> {
    // **A step named for a fixed piece**, saved before the rule that
    // refuses one (CodeRabbit on #384, rounds 1 and 5), stays in the record
    // and is named here first: its wires, or the cards whose ends name it,
    // read the fixed piece and not the step.
    let mut said = Vec::new();
    if crate::store::loop_object::FIXED_PIECE_WORDS.contains(&name) {
        said.push(crate::store::loop_object::fixed_piece_name(name));
    }
    let wires_of = |kind: WireKind| -> Vec<&Wire> {
        wires
            .iter()
            .filter(|w| {
                kind_of(&w.from, &w.to) == Ok(kind)
                    && if kind == WireKind::Read {
                        w.to == name
                    } else {
                        w.from == name
                    }
            })
            .collect()
    };
    const KINDS: [(WireKind, &[&str], &str, &str); 3] = [
        (
            WireKind::Call,
            &["decode"],
            "no call wire runs from it to the decoder's port",
            "its card asks no decode",
        ),
        (
            WireKind::Write,
            &["write"],
            "no write wire runs from it to state",
            "its card asks no write",
        ),
        (
            WireKind::Read,
            &["read", "recall"],
            "no read wire runs from state to it",
            "its card asks no read or recall",
        ),
    ];
    for (kind, of, no_wire, _) in KINDS {
        if wires_of(kind).is_empty() {
            for ask in of.iter().filter(|a| asks.contains(a)) {
                said.push(format!("{name} asks {ask}, but {no_wire}."));
            }
        }
    }
    let mut stray: Vec<(i32, String)> = Vec::new();
    for (kind, of, _, no_ask) in KINDS {
        if !asks.iter().any(|a| of.contains(a)) {
            for w in wires_of(kind) {
                stray.push((
                    w.number,
                    format!("{} is {}, but {no_ask}.", w.said(), kind.word()),
                ));
            }
        }
    }
    stray.sort_by_key(|(n, _)| *n);
    said.extend(stray.into_iter().map(|(_, s)| s));
    said
}

/// **The class of the drawing locks**, one per agent in the two-key form
/// (this class, the agent's `hashtext`), a keyspace PostgreSQL keeps apart
/// from the one-key form the identity exclusion and the listener's locks
/// take and from the outcome locks' class (`store::commit`).
pub const DRAWING_LOCK_CLASS: i32 = i32::from_be_bytes(*b"wdrw");

/// **A wire's number, taken in its own transaction**: the agent's drawing
/// lock first, held to the transaction's end, so two wires added at once
/// never take one number; then the agent's highest plus one, kept beside
/// the wire with the number it replaced, if any. Returns the number.
pub(crate) async fn number_wire(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent: &AgentId,
    wire_id: &str,
    replaced: Option<i32>,
) -> anyhow::Result<i32> {
    lock_drawing(tx, agent).await?;
    Ok(sqlx::query_scalar(
        "INSERT INTO loop_wire_number (wire_id, agent_id, number, replaced) \
         SELECT $1, $2, coalesce(max(number), 0) + 1, $3 FROM loop_wire_number \
         WHERE agent_id = $2 RETURNING number",
    )
    .bind(wire_id)
    .bind(agent.as_str())
    .bind(replaced)
    .fetch_one(&mut **tx)
    .await?)
}

/// **The agent's drawing lock**, held to the transaction's end.
pub(crate) async fn lock_drawing(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent: &AgentId,
) -> anyhow::Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock($1, hashtext($2))")
        .bind(DRAWING_LOCK_CLASS)
        .bind(agent.as_str())
        .execute(&mut **tx)
        .await?;
    Ok(())
}

/// **One act of the drawing's history**: what was done, by whom, when.
#[derive(Debug, Clone)]
pub struct Act {
    pub what: String,
    pub by: String,
    pub at: DateTime<Utc>,
}

/// **A person's last act on an agent's drawing that an undo may take**:
/// its table's word, its row and what it was, in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastAct {
    pub kind: String,
    pub id: String,
    pub said: String,
}

/// **The outcome of a wire's addition or a removal.**
#[derive(Debug, PartialEq, Eq)]
pub enum Acted {
    Done,
    /// The session or the `operator` grant ended before the write.
    AuthorityGone,
    /// An end, or the removal's target, is not standing on the drawing.
    NotStanding,
    /// The drawing refuses the wire as it stands, said in one sentence.
    Refused(&'static str),
}

/// **A second tee wire, refused** (Spec 6.3; CodeRabbit on #384): the tee
/// keeps one wire to state, so a second is refused while one stands; a
/// changed end, or a wire drawn after the first is removed, takes its place.
pub const ONE_TEE_WIRE: &str =
    "The tee already has its wire to state; remove it or change its end to draw another.";

/// **The outcome of an undo.**
#[derive(Debug, PartialEq, Eq)]
pub enum Undone {
    /// The opposite written, or nothing where it already stood.
    Done,
    AuthorityGone,
    /// The person's last act is no longer the one the undo was asked for.
    Stale,
    /// A move with no place before it: the fixed row is no place to write.
    NothingEarlier,
    /// A drawn card's earlier version, where an object of the name was
    /// saved since: its card changes with the object.
    NameIsAnObject,
}

/// **The person's operator grant, re-checked in a write's transaction.**
async fn operator_stands(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    session_id: i64,
    person: &str,
    agent: &AgentId,
) -> anyhow::Result<bool> {
    if !session_stands(tx, session_id, person).await? {
        return Ok(false);
    }
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
         AND role = 'operator' AND revoked_at IS NULL)",
    )
    .bind(person)
    .bind(agent.as_str())
    .fetch_one(&mut **tx)
    .await?)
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

/// **Whether a wire stands**: a wire of the agent, its latest removal act
/// not a removal.
const WIRE_STANDS: &str = "SELECT EXISTS (SELECT 1 FROM loop_wire WHERE agent_id = $1 AND wire_id = $2) \
     AND coalesce((SELECT act FROM loop_removal WHERE agent_id = $1 AND kind = 'wire' \
                   AND target = $2 ORDER BY seq DESC LIMIT 1), 'restored') <> 'removed'";

/// **A person's last act** an undo may take, across the four tables, as
/// [`Store::last_act`] reads it; `$1` the agent, `$2` the person.
const LAST_ACT: &str = "SELECT kind, id, said FROM ( \
       SELECT 'sketch' AS kind, s.sketch_id AS id, \
              'drew step ' || s.name || ', version ' || s.version AS said, \
              s.saved_at AS at, 1 AS tie \
         FROM loop_sketch s WHERE s.agent_id = $1 AND s.saved_by = $2 \
       UNION ALL \
       SELECT 'place', p.place_id, \
              'moved ' || CASE WHEN p.kind = 'fixture' THEN 'the fixture ' ELSE '' END \
              || p.name || ' to ' || p.x || ',' || p.y, \
              p.placed_at, 2 \
         FROM loop_place p WHERE p.agent_id = $1 AND p.placed_by = $2 \
       UNION ALL \
       SELECT 'wire', w.wire_id, 'wired ' || w.from_end || ' to ' || w.to_end, w.saved_at, 3 \
         FROM loop_wire w WHERE w.agent_id = $1 AND w.saved_by = $2 \
       UNION ALL \
       SELECT 'removal', r.removal_id, r.act || ' ' || r.kind || ' ' || r.target, r.acted_at, 4 \
         FROM loop_removal r WHERE r.agent_id = $1 AND r.acted_by = $2 \
     ) a \
     WHERE NOT EXISTS (SELECT 1 FROM loop_undo u WHERE u.agent_id = $1 \
                       AND (u.undone_id = a.id OR u.wrote_id = a.id)) \
     ORDER BY at DESC, tie DESC LIMIT 1";

impl Store {
    /// **A wire's first record**, written before the addition (Spec 2.13):
    /// the person by their session, the target the row's `bw-` identity.
    pub async fn wire_first(
        &self,
        person: &str,
        wire_id: &str,
        from: &str,
        to: &str,
        label: Option<&str>,
        replaces: Option<&str>,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(
            principal,
            Target::Wire(wire_id),
            &wire_action(from, to, label, replaces),
        )
        .await
    }

    /// **Whether a step of the agent stands** under the name.
    pub async fn step_stands(&self, agent: &AgentId, name: &str) -> anyhow::Result<bool> {
        Ok(sqlx::query_scalar(STEP_STANDS)
            .bind(agent.as_str())
            .bind(name)
            .fetch_one(&self.pool)
            .await?)
    }

    /// **Whether both of a wire's ends stand**: a fixed piece's end, or a
    /// step that stands.
    pub async fn ends_stand(&self, agent: &AgentId, from: &str, to: &str) -> anyhow::Result<bool> {
        for end in [from, to] {
            if !is_fixed(end) && !self.step_stands(agent, end).await? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// **A person's addition of a wire**: in one transaction under the
    /// identity exclusion held shared, the session and the `operator` grant
    /// re-checked, the agent's drawing lock taken, each end that is a step
    /// re-checked as standing (a fixed piece's end always stands), then the
    /// row inserted with its number, the agent's highest plus one, its `ok`
    /// outcome committed with it. **A changed end** names the wire it
    /// `replaces`, which must stand: its removal is appended first, and the
    /// new wire's number names the one it replaced.
    #[allow(clippy::too_many_arguments)]
    pub async fn add_wire(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        wire_id: &str,
        from: &str,
        to: &str,
        label: Option<&str>,
        replaces: Option<&str>,
        first: &str,
    ) -> anyhow::Result<Acted> {
        let mut tx = crate::store::access::shared_hold(self).await?;
        if !operator_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Acted::AuthorityGone);
        }
        lock_drawing(&mut tx, agent).await?;
        for end in [from, to] {
            if is_fixed(end) {
                continue;
            }
            let stands: bool = sqlx::query_scalar(STEP_STANDS)
                .bind(agent.as_str())
                .bind(end)
                .fetch_one(&mut *tx)
                .await?;
            if !stands {
                tx.rollback().await?;
                return Ok(Acted::NotStanding);
            }
        }
        // **One tee wire standing**, read under the drawing lock, the wire
        // this one replaces not counted.
        if from == TEE {
            let another: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM loop_wire w WHERE w.agent_id = $1 \
                   AND w.from_end = 'tee' AND w.wire_id IS DISTINCT FROM $2 \
                   AND coalesce((SELECT r.act FROM loop_removal r WHERE r.agent_id = w.agent_id \
                     AND r.kind = 'wire' AND r.target = w.wire_id ORDER BY r.seq DESC LIMIT 1), \
                     'restored') <> 'removed')",
            )
            .bind(agent.as_str())
            .bind(replaces)
            .fetch_one(&mut *tx)
            .await?;
            if another {
                tx.rollback().await?;
                return Ok(Acted::Refused(ONE_TEE_WIRE));
            }
        }
        let replaced = match replaces {
            None => None,
            Some(old) => {
                let stands: bool = sqlx::query_scalar(WIRE_STANDS)
                    .bind(agent.as_str())
                    .bind(old)
                    .fetch_one(&mut *tx)
                    .await?;
                if !stands {
                    tx.rollback().await?;
                    return Ok(Acted::NotStanding);
                }
                sqlx::query(
                    "INSERT INTO loop_removal (removal_id, agent_id, kind, target, act, acted_by) \
                     VALUES (weaver_key('br'), $1, 'wire', $2, 'removed', $3)",
                )
                .bind(agent.as_str())
                .bind(old)
                .bind(person)
                .execute(&mut *tx)
                .await?;
                let number: i32 = sqlx::query_scalar(
                    "SELECT number FROM loop_wire_number WHERE agent_id = $1 AND wire_id = $2",
                )
                .bind(agent.as_str())
                .bind(old)
                .fetch_one(&mut *tx)
                .await?;
                Some(number)
            }
        };
        sqlx::query(
            "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, label, saved_by) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(wire_id)
        .bind(agent.as_str())
        .bind(from)
        .bind(to)
        .bind(label)
        .bind(person)
        .execute(&mut *tx)
        .await?;
        number_wire(&mut tx, agent, wire_id, replaced).await?;
        commit_with_outcome(tx, "board wire", self, first).await?;
        Ok(Acted::Done)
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

    /// **The agent's wires removed**, by number: each wire whose latest
    /// removal act is a removal, its number kept and undrawn.
    pub async fn removed_wires(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Vec<(i32, String, String)>> {
        Ok(sqlx::query_as(
            "SELECT n.number, w.from_end, w.to_end FROM loop_wire w \
             JOIN loop_wire_number n ON n.wire_id = w.wire_id \
             WHERE w.agent_id = $1 AND (SELECT r.act FROM loop_removal r \
               WHERE r.agent_id = w.agent_id AND r.kind = 'wire' AND r.target = w.wire_id \
               ORDER BY r.seq DESC LIMIT 1) = 'removed' \
             ORDER BY n.number",
        )
        .bind(agent.as_str())
        .fetch_all(&self.pool)
        .await?)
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

    /// **Whether the removal's target stands**: a step by its name, a wire
    /// by its row.
    pub async fn removable(
        &self,
        agent: &AgentId,
        kind: Kind,
        target: &str,
    ) -> anyhow::Result<bool> {
        let test = match kind {
            Kind::Step => STEP_STANDS,
            Kind::Wire => WIRE_STANDS,
        };
        Ok(sqlx::query_scalar(test)
            .bind(agent.as_str())
            .bind(target)
            .fetch_one(&self.pool)
            .await?)
    }

    /// **A removal's first record**, written before it (Spec 2.13): the
    /// person by their session, the target the row's `br-` identity.
    pub async fn removal_first(
        &self,
        person: &str,
        removal_id: &str,
        kind: Kind,
        target: &str,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(
            principal,
            Target::Removal(removal_id),
            &removal_action("removed", kind, target),
        )
        .await
    }

    /// **A person's removal of a step or a wire**: in one transaction under
    /// the identity exclusion held shared, the session and the `operator`
    /// grant re-checked, the target re-checked as standing, then the
    /// removal appended, its `ok` outcome committed with it. Nothing is
    /// deleted.
    #[allow(clippy::too_many_arguments)]
    pub async fn remove(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        removal_id: &str,
        kind: Kind,
        target: &str,
        first: &str,
    ) -> anyhow::Result<Acted> {
        let mut tx = crate::store::access::shared_hold(self).await?;
        if !operator_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Acted::AuthorityGone);
        }
        let test = match kind {
            Kind::Step => STEP_STANDS,
            Kind::Wire => WIRE_STANDS,
        };
        let stands: bool = sqlx::query_scalar(test)
            .bind(agent.as_str())
            .bind(target)
            .fetch_one(&mut *tx)
            .await?;
        if !stands {
            tx.rollback().await?;
            return Ok(Acted::NotStanding);
        }
        sqlx::query(
            "INSERT INTO loop_removal (removal_id, agent_id, kind, target, act, acted_by) \
             VALUES ($1, $2, $3, $4, 'removed', $5)",
        )
        .bind(removal_id)
        .bind(agent.as_str())
        .bind(kind.word())
        .bind(target)
        .bind(person)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "board removal", self, first).await?;
        Ok(Acted::Done)
    }

    /// **The drawing's latest acts**, newest first, at most `most`: drawn
    /// cards' versions, objects' versions, moves, wires, removals and
    /// restores, each with who and when; a row an undo wrote says so.
    pub async fn history(&self, agent: &AgentId, most: i64) -> anyhow::Result<Vec<Act>> {
        let rows = sqlx::query(
            "SELECT a.what || CASE WHEN EXISTS (SELECT 1 FROM loop_undo u \
                 WHERE u.agent_id = $1 AND u.wrote_id = a.id) THEN ', an undo' ELSE '' END AS what, \
                    p.name AS by, a.at FROM ( \
               SELECT s.sketch_id AS id, 'drew step ' || s.name || ', version ' || s.version AS what, \
                      s.saved_by AS person, s.saved_at AS at \
                 FROM loop_sketch s WHERE s.agent_id = $1 \
               UNION ALL \
               SELECT o.object_id, 'saved the code of ' || o.name || ', version ' || o.version, \
                      o.saved_by, o.saved_at FROM loop_object o WHERE o.agent_id = $1 \
               UNION ALL \
               SELECT l.place_id, 'moved ' || \
                      CASE WHEN l.kind = 'fixture' THEN 'the fixture ' ELSE '' END || \
                      l.name || ' to ' || l.x || ',' || l.y, \
                      l.placed_by, l.placed_at FROM loop_place l WHERE l.agent_id = $1 \
               UNION ALL \
               SELECT w.wire_id, 'wired wire ' || n.number || ', ' || \
                      CASE w.from_end WHEN 'turn-in' THEN 'turn in' WHEN 'tee' THEN 'the tee' ELSE w.from_end END || ' to ' || \
                      CASE w.to_end WHEN 'turn-ends' THEN 'turn ends' WHEN 'spu.decoder' THEN 'the decoder' ELSE w.to_end END || \
                      coalesce(' (' || w.label || ')', '') || \
                      coalesce(', replacing wire ' || n.replaced, ''), \
                      w.saved_by, w.saved_at FROM loop_wire w \
                      JOIN loop_wire_number n ON n.wire_id = w.wire_id WHERE w.agent_id = $1 \
               UNION ALL \
               SELECT r.removal_id, r.act || ' ' || r.kind || ' ' || \
                      CASE WHEN r.kind = 'wire' THEN coalesce((SELECT \
                        n.number || ', ' || \
                        CASE w.from_end WHEN 'turn-in' THEN 'turn in' WHEN 'tee' THEN 'the tee' ELSE w.from_end END || ' to ' || \
                        CASE w.to_end WHEN 'turn-ends' THEN 'turn ends' WHEN 'spu.decoder' THEN 'the decoder' ELSE w.to_end END \
                        FROM loop_wire w JOIN loop_wire_number n ON n.wire_id = w.wire_id \
                        WHERE w.wire_id = r.target), r.target) ELSE r.target END, \
                      r.acted_by, r.acted_at FROM loop_removal r WHERE r.agent_id = $1 \
             ) a JOIN person p ON p.person_id = a.person \
             ORDER BY a.at DESC LIMIT $2",
        )
        .bind(agent.as_str())
        .bind(most)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .iter()
            .map(|r| Act {
                what: r.get("what"),
                by: r.get("by"),
                at: r.get("at"),
            })
            .collect())
    }

    /// **The person's last act on the agent's drawing that an undo may
    /// take**, or none.
    pub async fn last_act(&self, agent: &AgentId, person: &str) -> anyhow::Result<Option<LastAct>> {
        let row = sqlx::query(LAST_ACT)
            .bind(agent.as_str())
            .bind(person)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|r| LastAct {
            kind: r.get("kind"),
            id: r.get("id"),
            said: r.get("said"),
        }))
    }

    /// **An undo's first record**, written before it (Spec 2.13): the
    /// person by their session, the target the undo's `bu-` identity, the
    /// action naming the act it reverses.
    pub async fn undo_first(
        &self,
        person: &str,
        undo_id: &str,
        act: &LastAct,
    ) -> anyhow::Result<String> {
        let principal = Principal::Person {
            person_id: person,
            method: PersonMethod::Session,
        };
        self.audit_first(
            principal,
            Target::Undo(undo_id),
            &format!("board undo of {} {}: {}", act.kind, act.id, act.said),
        )
        .await
    }

    /// **A person's undo of their own last act**: in one transaction under
    /// the identity exclusion held shared, the session and the `operator`
    /// grant re-checked, the last act re-read and refused as stale where it
    /// is no longer `asked`, then its opposite written (a removal, a
    /// restore, a place or a drawn card's version), or nothing where the
    /// opposite already stands, and the undo's row naming both, its `ok`
    /// outcome committed with it.
    pub async fn undo(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        undo_id: &str,
        asked: &LastAct,
        first: &str,
    ) -> anyhow::Result<Undone> {
        let mut tx = crate::store::access::shared_hold(self).await?;
        if !operator_stands(&mut tx, session_id, person, agent).await? {
            tx.rollback().await?;
            return Ok(Undone::AuthorityGone);
        }
        let last = sqlx::query(LAST_ACT)
            .bind(agent.as_str())
            .bind(person)
            .fetch_optional(&mut *tx)
            .await?
            .map(|r| (r.get::<String, _>("kind"), r.get::<String, _>("id")));
        if last.as_ref() != Some(&(asked.kind.clone(), asked.id.clone())) {
            tx.rollback().await?;
            return Ok(Undone::Stale);
        }
        // **The latest act on a target**, step or wire, within the
        // transaction.
        async fn latest(
            tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            agent: &AgentId,
            kind: &str,
            target: &str,
        ) -> anyhow::Result<Option<String>> {
            Ok(sqlx::query_scalar(
                "SELECT act FROM loop_removal WHERE agent_id = $1 AND kind = $2 AND target = $3 \
                 ORDER BY seq DESC LIMIT 1",
            )
            .bind(agent.as_str())
            .bind(kind)
            .bind(target)
            .fetch_optional(&mut **tx)
            .await?)
        }
        // **A removal or restore written by the undo**, or none where its
        // act already stands.
        async fn act_on(
            tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
            agent: &AgentId,
            person: &str,
            kind: &str,
            target: &str,
            act: &str,
        ) -> anyhow::Result<Option<(&'static str, String)>> {
            let now = latest(tx, agent, kind, target)
                .await?
                .unwrap_or_else(|| "restored".to_owned());
            if now == act {
                return Ok(None);
            }
            let id: String = sqlx::query_scalar(
                "INSERT INTO loop_removal (removal_id, agent_id, kind, target, act, acted_by) \
                 VALUES (weaver_key('br'), $1, $2, $3, $4, $5) RETURNING removal_id",
            )
            .bind(agent.as_str())
            .bind(kind)
            .bind(target)
            .bind(act)
            .bind(person)
            .fetch_one(&mut **tx)
            .await?;
            Ok(Some(("removal", id)))
        }
        let wrote: Option<(&'static str, String)> = match asked.kind.as_str() {
            "wire" => act_on(&mut tx, agent, person, "wire", &asked.id, "removed").await?,
            "removal" => {
                let row =
                    sqlx::query("SELECT kind, target, act FROM loop_removal WHERE removal_id = $1")
                        .bind(&asked.id)
                        .fetch_one(&mut *tx)
                        .await?;
                let (kind, target, act): (String, String, String) =
                    (row.get("kind"), row.get("target"), row.get("act"));
                let opposite = if act == "removed" {
                    "restored"
                } else {
                    "removed"
                };
                act_on(&mut tx, agent, person, &kind, &target, opposite).await?
            }
            "place" => {
                let earlier = sqlx::query(
                    "SELECT e.name, e.x, e.y, e.kind FROM loop_place e JOIN loop_place p \
                     ON p.place_id = $1 AND e.agent_id = p.agent_id AND e.name = p.name \
                     AND e.kind = p.kind AND e.seq < p.seq ORDER BY e.seq DESC LIMIT 1",
                )
                .bind(&asked.id)
                .fetch_optional(&mut *tx)
                .await?;
                let Some(earlier) = earlier else {
                    tx.rollback().await?;
                    return Ok(Undone::NothingEarlier);
                };
                let id: String = sqlx::query_scalar(
                    "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by, kind) \
                     VALUES (weaver_key('bp'), $1, $2, $3, $4, $5, $6) RETURNING place_id",
                )
                .bind(agent.as_str())
                .bind(earlier.get::<String, _>("name"))
                .bind(earlier.get::<i32, _>("x"))
                .bind(earlier.get::<i32, _>("y"))
                .bind(person)
                .bind(earlier.get::<String, _>("kind"))
                .fetch_one(&mut *tx)
                .await?;
                Some(("place", id))
            }
            "sketch" => {
                let row = sqlx::query("SELECT name, version FROM loop_sketch WHERE sketch_id = $1")
                    .bind(&asked.id)
                    .fetch_one(&mut *tx)
                    .await?;
                let (name, version): (String, i32) = (row.get("name"), row.get("version"));
                if version == 1 {
                    act_on(&mut tx, agent, person, "step", &name, "removed").await?
                } else {
                    let object: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2)",
                    )
                    .bind(agent.as_str())
                    .bind(&name)
                    .fetch_one(&mut *tx)
                    .await?;
                    if object {
                        tx.rollback().await?;
                        return Ok(Undone::NameIsAnObject);
                    }
                    let card: String = sqlx::query_scalar(
                        "SELECT card FROM loop_sketch WHERE agent_id = $1 AND name = $2 \
                         AND version = $3",
                    )
                    .bind(agent.as_str())
                    .bind(&name)
                    .bind(version - 1)
                    .fetch_one(&mut *tx)
                    .await?;
                    let id: String = sqlx::query_scalar(
                        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, \
                         card_sha256, saved_by) \
                         SELECT weaver_key('dr'), $1, $2, max(version) + 1, $3, $4, $5 \
                         FROM loop_sketch WHERE agent_id = $1 AND name = $2 \
                         RETURNING sketch_id",
                    )
                    .bind(agent.as_str())
                    .bind(&name)
                    .bind(&card)
                    .bind(digest(&card))
                    .bind(person)
                    .fetch_one(&mut *tx)
                    .await?;
                    Some(("sketch", id))
                }
            }
            other => anyhow::bail!("an act of an unknown table: {other}"),
        };
        let (wrote_kind, wrote_id) = match &wrote {
            Some((kind, id)) => (Some(*kind), Some(id.as_str())),
            None => (None, None),
        };
        sqlx::query(
            "INSERT INTO loop_undo (undo_id, agent_id, undone_kind, undone_id, wrote_kind, \
             wrote_id, undone_by) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(undo_id)
        .bind(agent.as_str())
        .bind(&asked.kind)
        .bind(&asked.id)
        .bind(wrote_kind)
        .bind(wrote_id)
        .bind(person)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "board undo", self, first).await?;
        Ok(Undone::Done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A standing wire numbered `number`, `from` to `to`.
    fn standing(number: i32, from: &str, to: &str) -> Wire {
        Wire {
            wire_id: format!("bw-{number:016x}"),
            number,
            replaced: None,
            from: from.to_owned(),
            to: to.to_owned(),
            label: None,
            saved_by: "pe-0000000000000001".to_owned(),
        }
    }

    /// **A card's asks and its step's wires agree** (Spec 6.3, the board as
    /// the harness): an ask of `decode`, `write`, `read` or `recall` with no
    /// wire of its kind at its step is a difference, and so is a call, write
    /// or read wire of the step whose card asks none of its kind; a flow is
    /// never one, nor another step's wire. Where they agree, nothing is said.
    ///
    /// Perturbations: take a flow for a call, and the card asking `decode`
    /// with a flow out of it is said to have its call; hold a read wire at
    /// its from end, and the step it reads into is said to have none.
    #[test]
    fn a_cards_asks_and_its_wires_agree() {
        let wires = [
            standing(1, TURN_IN, "check_room"),
            standing(2, "check_room", DECODER),
            standing(3, STATE, "check_room"),
            standing(4, "keep_state", STATE),
            standing(5, "check_room", "keep_state"),
            standing(6, STATE, "keep_state"),
        ];
        assert!(asks_against_wires("check_room", &["decode", "read", "end"], &wires).is_empty());
        assert_eq!(
            asks_against_wires("check_room", &["recall", "write", "end"], &wires),
            [
                "check_room asks write, but no write wire runs from it to state.",
                "wire 2, from check_room to the decoder is a call, but its card asks no decode.",
            ]
        );
        assert_eq!(
            asks_against_wires("keep_state", &["decode"], &wires),
            [
                "keep_state asks decode, but no call wire runs from it to the decoder's port.",
                "wire 4, from keep_state to state is a write, but its card asks no write.",
                "wire 6, from state to keep_state is a read, but its card asks no read or recall.",
            ]
        );
        assert_eq!(
            asks_against_wires("put_turn", &["read"], &wires),
            ["put_turn asks read, but no read wire runs from state to it."]
        );
        assert!(asks_against_wires("put_turn", &[], &wires).is_empty());
    }

    /// **A wire's ends and label are checked by the schema's rules**: a
    /// pass starts at turn in and ends at turn ends, never the reverse; a
    /// step by an object's rule; a label's characters and length bounded.
    #[test]
    fn a_wires_ends_and_label_are_checked() {
        assert!(check_from(TURN_IN).is_ok());
        assert!(check_from("put_turn").is_ok());
        assert!(check_from(TURN_ENDS).is_err());
        assert!(check_from("Put").is_err());
        assert!(check_to(TURN_ENDS).is_ok());
        assert!(check_to("put_turn").is_ok());
        assert!(check_to(TURN_IN).is_err());
        assert!(check_label("yes").is_ok());
        assert!(check_label("no room-left 2").is_ok());
        for bad in ["", " yes", "yes!", &"y".repeat(33)] {
            assert!(check_label(bad).is_err(), "{bad}");
        }
        assert_eq!(end_said(TURN_IN), "turn in");
        assert_eq!(end_said(TURN_ENDS), "turn ends");
        assert_eq!(end_said("put_turn"), "put_turn");
        assert_eq!(
            wire_action("put_turn", TURN_ENDS, Some("yes"), None),
            "board wire put_turn to turn-ends (yes)"
        );
        assert_eq!(
            wire_action("put_turn", DECODER, None, Some("bw-0000000000000001")),
            "board wire put_turn to spu.decoder, replacing bw-0000000000000001"
        );
        assert_eq!(
            removal_action("removed", Kind::Wire, "bw-0000000000000001"),
            "board removed wire bw-0000000000000001"
        );
    }
}
