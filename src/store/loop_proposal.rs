//! conforms: web-a-proposal-is-claude-codes-until-a-person-accepts-it
//! conforms: web-a-proposal-file-not-of-its-shape-is-kept-as-nothing
//! conforms: web-an-accepted-proposal-is-the-persons-own-act-naming-it
//!
//! **A diagram Claude Code proposes** (Spec 2.16 and 6.3, migration `0061`;
//! the board as the agent's business process, child 7). Claude Code's way to
//! the drawing is a proposal, never a write: a run may write the one file
//! [`PROPOSAL_FILE`] in the agent's folder, steps (a name, a symbol and a
//! place or none) and wires (from turn in or a step, to a step or turn
//! ends, with a way out's label or none). The server reads it at the turn's
//! end and keeps it, in its one spelling, with the turn's end; a file not
//! of the shape is kept as nothing ([`parse`] refuses it whole).
//!
//! **A proposal stands** while it is the agent's latest and no act has
//! discarded it or accepted the whole of it. A person holding `operator`
//! accepts the whole, accepts one piece, or discards the whole; what an
//! accept writes is the person's own drawing, a drawn card at version 1
//! with no ends and no legs (the step's card, `Card::check_step`), its place
//! where the proposal gives one, and each wire, every row naming the
//! proposal in its `proposal_id`.

use serde::{Deserialize, Serialize};
use sqlx::Row;

use crate::store::commit::commit_with_outcome;
use crate::store::identity::session_stands;
use crate::store::loop_diagram::{
    TEE, WireKind, check_ends, check_label, is_fixed, kind_of, number_wire,
};
use crate::store::loop_object::{Card, Refused, Symbol, check_name, check_step_name};
use crate::store::loop_place::PLACE_MOST;
use crate::store::loop_text::digest;
use crate::store::{AgentId, Store};

/// **The one file a proposal is**, at the agent's folder's root.
pub const PROPOSAL_FILE: &str = "proposed-diagram.json";
/// The most a proposal's file is, in bytes.
pub const PROPOSAL_MOST: usize = 16 << 10;
/// The most steps a proposal holds.
pub const STEPS_MOST: usize = 32;
/// The most wires a proposal holds.
pub const WIRES_MOST: usize = 64;
/// **A proposal's wire at the tee, refused** (Spec 2.16): the tee's one
/// wire, to state, is the operator's to draw, never Claude Code's.
pub const PROPOSAL_NO_TEE: &str =
    "A proposal draws no wire from or to the tee; the tee's one wire is the operator's to draw.";

/// **The most of a proposal's words a row keeps**, in bytes (migration
/// `0067`), cut at a character's edge.
pub const SAID_MOST: usize = 1024;

/// **A label on a wire that is not a way out, dropped** (the Planner's
/// answer of 2026-12-10, D5): only a flow carries a label, so a fresh
/// proposal's label on a call, a write or a read is left out and the
/// proposal kept, and an accept of a kept one writes the wire without it.
pub fn label_dropped(n: usize, kind: WireKind) -> String {
    format!(
        "Wire {n} is {} and carried a label; only a flow, a way out, carries one, so its label was left out.",
        kind.word()
    )
}

/// **A proposal file the follow could not read back**, said for its turn.
pub const NOT_READ_BACK: &str = "Weaver Web could not read the proposal file back from the agent's folder, so none of it is kept.";
/// **Whether a refusal is the read's, not the file's** (CodeRabbit on
/// #411): Weaver Web could not read the file back, the service not
/// answering or answering otherwise than a file, so the places that say a
/// refusal say the file was not read back and ask no fix of it.
pub fn not_read_back(said: &str) -> bool {
    said == NOT_READ_BACK
}

/// **A proposal file changed after its run listed it**, said for its turn.
pub const CHANGED_AFTER: &str =
    "The proposal file changed after the turn's run listed it, so none of it is kept.";

/// **What became of a turn's proposal file** (Spec 2.16 and 6.3,
/// migration `0067`), written with the turn's end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The run wrote no proposal file, or the turn was lost.
    None,
    /// Kept, with what was left out of it in words.
    Kept {
        proposed: Proposed,
        said: Vec<String>,
    },
    /// None of it kept, and why.
    Refused(String),
}

/// **A fresh file, parsed**: the proposal and what was left out of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fresh {
    pub proposed: Proposed,
    /// Each label left out, in words ([`label_dropped`]).
    pub dropped: Vec<String>,
}

/// `text` cut to at most `most` bytes at a character's edge.
pub fn cut_to(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let mut end = most.saturating_sub(3);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &text[..end])
}

/// One step of a proposal, as its file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposedStep {
    pub name: String,
    /// `process`, `decision` or `in_out`.
    pub symbol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<i32>,
}

impl ProposedStep {
    /// Its symbol, checked by [`parse`].
    pub fn symbol(&self) -> Symbol {
        Symbol::of(&self.symbol).unwrap_or(Symbol::Process)
    }

    /// Its place, where the proposal gives one.
    pub fn place(&self) -> Option<(i32, i32)> {
        self.x.zip(self.y)
    }
}

/// One wire of a proposal, as its file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposedWire {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// **A proposal**: its steps and its wires, each list at most its bound.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposed {
    pub steps: Vec<ProposedStep>,
    #[serde(default)]
    pub wires: Vec<ProposedWire>,
}

/// **A proposal's file, parsed and checked whole**: JSON of the shape, at
/// most [`PROPOSAL_MOST`] bytes, one step at least and at most
/// [`STEPS_MOST`], at most [`WIRES_MOST`] wires; each step's name by an
/// object's rule and said once, its symbol one of the three, its place both
/// coordinates or neither, each from 0 to [`PLACE_MOST`]; each wire's ends
/// a wire's, different, and a step's end one of the proposal's steps; a
/// label a way out's on a flow, and on any other wire left out with a word
/// ([`label_dropped`]); no step named for a fixed piece and no wire at the
/// tee. Anything else is refused whole. This is the rule for a new file.
pub fn parse(bytes: &[u8]) -> Result<Fresh, Refused> {
    let mut proposed = parse_as(bytes, true)?;
    let mut dropped = Vec::new();
    for (n, w) in proposed.wires.iter_mut().enumerate() {
        match kind_of(&w.from, &w.to) {
            Ok(WireKind::Flow) | Err(_) => {}
            Ok(kind) => {
                if w.label.take().is_some() {
                    dropped.push(label_dropped(n + 1, kind));
                }
            }
        }
    }
    Ok(Fresh { proposed, dropped })
}

/// **A kept proposal, read** (CodeRabbit on #384): the rule a file was
/// kept under before a step named for a fixed piece and a wire at the tee
/// were refused, so a proposal kept then still stands, is drawn and can be
/// discarded. Accepting it refuses those pieces with their sentences
/// ([`Store::act_on_proposal`]), never writing them.
pub fn parse_kept(bytes: &[u8]) -> Result<Proposed, Refused> {
    parse_as(bytes, false)
}

/// The proposal's rule, `fresh` for a new file.
fn parse_as(bytes: &[u8], fresh: bool) -> Result<Proposed, Refused> {
    let no = |said: String| Err(Refused(said));
    if bytes.len() > PROPOSAL_MOST {
        return no(format!(
            "The proposal is longer than {PROPOSAL_MOST} bytes."
        ));
    }
    let proposed: Proposed = match serde_json::from_slice(bytes) {
        Ok(p) => p,
        Err(_) => return no("The proposal is not JSON of a proposal's shape: steps (name, symbol, x and y or neither) and wires (from, to, label or none).".to_owned()),
    };
    if proposed.steps.is_empty() || proposed.steps.len() > STEPS_MOST {
        return no(format!(
            "A proposal holds one step at least and {STEPS_MOST} at most."
        ));
    }
    if proposed.wires.len() > WIRES_MOST {
        return no(format!("A proposal holds {WIRES_MOST} wires at most."));
    }
    let mut names: Vec<&str> = Vec::new();
    for s in &proposed.steps {
        if fresh {
            check_step_name(&s.name)?;
        } else {
            check_name(&s.name)?;
        }
        if names.contains(&s.name.as_str()) {
            return no(format!("The proposal names the step {} twice.", s.name));
        }
        names.push(&s.name);
        if Symbol::of(&s.symbol).is_none() {
            return no(format!(
                "The step {}'s symbol is not process, decision or in_out.",
                s.name
            ));
        }
        match (s.x, s.y) {
            (None, None) => {}
            (Some(x), Some(y))
                if (0..=PLACE_MOST).contains(&x) && (0..=PLACE_MOST).contains(&y) => {}
            _ => {
                return no(format!(
                    "The step {}'s place is x and y both, each from 0 to {PLACE_MOST}, or neither.",
                    s.name
                ));
            }
        }
    }
    for (n, w) in proposed.wires.iter().enumerate() {
        let n = n + 1;
        if w.from == w.to {
            return no(format!("Wire {n} joins an end to itself."));
        }
        // **A kept file's ends by either rule** (CodeRabbit on #384): a
        // proposal kept before the wire kinds holds what that rule took, a
        // step's name or a pass's end, and still stands; accepting it leaves
        // each wire today's rule refuses, with its sentence.
        match check_ends(&w.from, &w.to) {
            Ok(_) => {}
            Err(_) if !fresh && kept_ends(&w.from, &w.to) => {}
            Err(e) => return no(format!("Wire {n}: {e}")),
        }
        // **No proposal wire at the tee** (Spec 2.16; CodeRabbit on #384):
        // the tee's one wire is the operator's to draw.
        if fresh && (w.from == TEE || w.to == TEE) {
            return no(format!("Wire {n}: {PROPOSAL_NO_TEE}"));
        }
        for end in [&w.from, &w.to] {
            if !is_fixed(end) && !names.contains(&end.as_str()) {
                return no(format!(
                    "Wire {n} names {end}, which is no step of the proposal."
                ));
            }
        }
        // **A way out's label keeps its rule** (D5): a fresh file's label
        // on any other kind is left out by [`parse`], never checked; a kept
        // file's was checked on every wire, as it was kept.
        if let Some(label) = &w.label {
            let flow = matches!(kind_of(&w.from, &w.to), Ok(WireKind::Flow));
            if flow || !fresh {
                check_label(label).map_err(|e| Refused(format!("Wire {n}: {e}")))?;
            }
        }
    }
    Ok(proposed)
}

/// **A wire's ends by the rule before the wire kinds** (the merge base
/// of #384): turn in only as a from, turn ends only as a to, every other
/// end a step's name, the two different and never turn in straight to turn
/// ends. Whether each name is one of the proposal's steps or a fixed piece
/// is checked beside it, as for a new file.
fn kept_ends(from: &str, to: &str) -> bool {
    use crate::store::loop_diagram::{TURN_ENDS, TURN_IN};
    let from_ok = from == TURN_IN || (from != TURN_ENDS && check_name(from).is_ok());
    let to_ok = to == TURN_ENDS || (to != TURN_IN && check_name(to).is_ok());
    from_ok && to_ok && from != to && !(from == TURN_IN && to == TURN_ENDS)
}

impl Proposed {
    /// **Its one spelling**, the text kept.
    pub fn body(&self) -> String {
        serde_json::to_string(self).expect("a proposal serializes")
    }
}

/// **A piece of a proposal** an act takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    All,
    Step(String),
    /// A wire by its place in the proposal, from 1.
    Wire(usize),
}

impl Piece {
    /// Its word, as the act's row and its form write it.
    pub fn word(&self) -> String {
        match self {
            Piece::All => "all".to_owned(),
            Piece::Step(name) => format!("step:{name}"),
            Piece::Wire(n) => format!("wire:{n}"),
        }
    }

    /// The piece a word names, checked: `all`, `step:` and a name by an
    /// object's rule, or `wire:` and a place from 1 to [`WIRES_MOST`].
    pub fn of(word: &str) -> Option<Piece> {
        if word == "all" {
            return Some(Piece::All);
        }
        if let Some(name) = word.strip_prefix("step:") {
            return check_name(name).ok().map(|()| Piece::Step(name.to_owned()));
        }
        let n: usize = word.strip_prefix("wire:")?.parse().ok()?;
        (1..=WIRES_MOST).contains(&n).then_some(Piece::Wire(n))
    }
}

/// **A proposal standing on the agent's board**: its row, the turn it came
/// from by its place in the conversation, what it proposes, and the pieces
/// accepted since.
#[derive(Debug, Clone)]
pub struct Standing {
    pub proposal_id: String,
    /// The turn's `sequence` in its conversation: "turn N".
    pub turn: i32,
    pub proposed: Proposed,
    pub accepted_steps: Vec<String>,
    pub accepted_wires: Vec<usize>,
    /// **What was left out of it when it was kept**, in words (migration
    /// `0067`), none for a proposal kept with nothing left out or before.
    pub said: Option<String>,
}

/// **A turn's proposal refused** (migration `0067`): the turn's place in
/// the conversation and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedProposal {
    pub turn: i32,
    pub said: String,
}

/// **The outcome of an act on a proposal.**
#[derive(Debug, PartialEq, Eq)]
pub enum ProposalActed {
    /// Written: the rows the accept wrote, and the pieces it left, each in
    /// words.
    Done {
        written: usize,
        left: Vec<String>,
    },
    AuthorityGone,
    /// The proposal no longer stands, or the piece was accepted since.
    Stale,
    /// Nothing of the piece could be written, and why.
    Nothing(String),
}

/// What an act on a proposal is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Accept,
    Discard,
}

impl Act {
    pub fn word(self) -> &'static str {
        match self {
            Act::Accept => "accepted",
            Act::Discard => "discarded",
        }
    }
}

/// **The audit action of an act on a proposal**: the act, the piece and
/// the proposal by its identity.
pub fn proposal_action(act: Act, piece: &Piece, proposal_id: &str) -> String {
    format!(
        "board proposal {} {} of {proposal_id}",
        act.word(),
        piece.word()
    )
}

/// **A kept wire's words where it names a step no accept writes**
/// (CodeRabbit on #384, round 4): the step's own sentence after it.
pub fn refused_step_wire(n: usize, from: &str, to: &str, step: &str) -> String {
    left_step_wire(
        n,
        from,
        to,
        step,
        &crate::store::loop_object::fixed_piece_name(step),
    )
}

/// **A wire's words where it names a step of the proposal that a step of
/// the board's own bears** (CodeRabbit on #384, round 5): the board's step
/// was drawn otherwise than by this proposal, so the proposal's step is
/// left and its wire with it, never joined to the board's.
pub fn drawn_step_wire(n: usize, from: &str, to: &str, step: &str) -> String {
    left_step_wire(n, from, to, step, &drawn_before(step))
}

fn left_step_wire(n: usize, from: &str, to: &str, step: &str, why: &str) -> String {
    format!(
        "Wire {n}, from {from} to {to}: it names the proposal's step {step}, which is left. {why}"
    )
}

/// The step's words where a name was drawn before.
pub fn drawn_before(name: &str) -> String {
    format!(
        "A step named {name} was drawn on this board before; its own card stands or can be restored."
    )
}

impl Store {
    /// **The agent's standing proposal**, if any: its latest, unless an act
    /// discarded it or accepted the whole of it.
    pub async fn standing_proposal(&self, agent: &AgentId) -> anyhow::Result<Option<Standing>> {
        let Some(row) = sqlx::query(
            "SELECT p.proposal_id, p.body, t.sequence, w.said FROM loop_proposal p \
             JOIN claude_turn t ON t.turn_id = p.turn_id \
             LEFT JOIN loop_proposal_said w ON w.turn_id = p.turn_id AND w.outcome = 'kept' \
             WHERE p.agent_id = $1 ORDER BY p.seq DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?
        else {
            return Ok(None);
        };
        let proposal_id: String = row.get("proposal_id");
        let body: String = row.get("body");
        let acts: Vec<(String, String)> = sqlx::query_as(
            "SELECT piece, act FROM loop_proposal_act WHERE proposal_id = $1 ORDER BY seq",
        )
        .bind(&proposal_id)
        .fetch_all(&self.pool)
        .await?;
        if acts
            .iter()
            .any(|(piece, act)| act == "discarded" || piece == "all")
        {
            return Ok(None);
        }
        let proposed = parse_kept(body.as_bytes())
            .map_err(|e| anyhow::anyhow!("a kept proposal does not parse: {e}"))?;
        let mut accepted_steps = Vec::new();
        let mut accepted_wires = Vec::new();
        for (piece, _) in &acts {
            match Piece::of(piece) {
                Some(Piece::Step(name)) => accepted_steps.push(name),
                Some(Piece::Wire(n)) => accepted_wires.push(n),
                _ => {}
            }
        }
        Ok(Some(Standing {
            proposal_id,
            turn: row.get("sequence"),
            proposed,
            accepted_steps,
            accepted_wires,
            said: row.get("said"),
        }))
    }

    /// **The agent's latest proposal refused** (Spec 2.16 and 6.3,
    /// migration `0067`): where the latest turn whose run wrote the proposal
    /// file, by its place in the agent's one conversation, had it refused,
    /// that turn and why; none where a later or the same turn's file was
    /// kept, or none was refused.
    pub async fn latest_proposal_refused(
        &self,
        agent: &AgentId,
    ) -> anyhow::Result<Option<RefusedProposal>> {
        let row = sqlx::query(
            "SELECT t.sequence, w.said FROM loop_proposal_said w \
             JOIN claude_turn t ON t.turn_id = w.turn_id \
             WHERE w.agent_id = $1 AND w.outcome = 'refused' \
             AND NOT EXISTS (SELECT 1 FROM loop_proposal p JOIN claude_turn k ON k.turn_id = p.turn_id \
                             WHERE p.agent_id = $1 AND k.sequence > t.sequence) \
             ORDER BY t.sequence DESC LIMIT 1",
        )
        .bind(agent.as_str())
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| RefusedProposal {
            turn: row.get("sequence"),
            said: row.get("said"),
        }))
    }

    /// **An act on a proposal's first record**, written before the act
    /// (Spec 2.13): the person by their session, the target the act's row.
    pub async fn proposal_first(
        &self,
        person: &str,
        act_id: &str,
        act: Act,
        piece: &Piece,
        proposal_id: &str,
    ) -> anyhow::Result<String> {
        use crate::store::audit::{PersonMethod, Principal, Target};
        self.audit_first(
            Principal::Person {
                person_id: person,
                method: PersonMethod::Session,
            },
            Target::Proposal(act_id),
            &proposal_action(act, piece, proposal_id),
        )
        .await
    }

    /// **A person's act on a proposal**: in one transaction under the
    /// identity exclusion held shared, the session and the `operator` grant
    /// re-checked, the proposal's row locked and checked as the agent's
    /// standing one with the piece not yet accepted, then the act's rows
    /// written and its `ok` outcome committed with them. An accept writes
    /// each step no drawn card or object of the agent has ever borne the
    /// name of, its place where given, then each wire whose ends stand and
    /// whose ends no standing wire already joins; the whole leaves what it
    /// cannot write and says so, one piece refuses.
    #[allow(clippy::too_many_arguments)]
    pub async fn act_on_proposal(
        &self,
        session_id: i64,
        person: &str,
        agent: &AgentId,
        act_id: &str,
        proposal_id: &str,
        piece: &Piece,
        act: Act,
        first: &str,
    ) -> anyhow::Result<ProposalActed> {
        let mut tx = crate::store::access::shared_hold(self).await?;
        let operator: bool = session_stands(&mut tx, session_id, person).await?
            && sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM role_grant WHERE person_id = $1 AND agent_id = $2 \
                 AND role = 'operator' AND revoked_at IS NULL)",
            )
            .bind(person)
            .bind(agent.as_str())
            .fetch_one(&mut *tx)
            .await?;
        if !operator {
            tx.rollback().await?;
            return Ok(ProposalActed::AuthorityGone);
        }
        // **The proposal's row locked**, so two acts on it take turns.
        let body: Option<String> = sqlx::query_scalar(
            "SELECT body FROM loop_proposal WHERE proposal_id = $1 AND agent_id = $2 \
             AND seq = (SELECT max(seq) FROM loop_proposal WHERE agent_id = $2) FOR UPDATE",
        )
        .bind(proposal_id)
        .bind(agent.as_str())
        .fetch_optional(&mut *tx)
        .await?;
        let Some(body) = body else {
            tx.rollback().await?;
            return Ok(ProposalActed::Stale);
        };
        let acts: Vec<(String, String)> = sqlx::query_as(
            "SELECT piece, act FROM loop_proposal_act WHERE proposal_id = $1 ORDER BY seq",
        )
        .bind(proposal_id)
        .fetch_all(&mut *tx)
        .await?;
        let taken: Vec<&str> = acts.iter().map(|(p, _)| p.as_str()).collect();
        if acts.iter().any(|(p, a)| a == "discarded" || p == "all")
            || taken.contains(&piece.word().as_str())
        {
            tx.rollback().await?;
            return Ok(ProposalActed::Stale);
        }
        let proposed = parse_kept(body.as_bytes())
            .map_err(|e| anyhow::anyhow!("a kept proposal does not parse: {e}"))?;
        let mut written = 0usize;
        let mut left = Vec::new();
        // **A kept label today's rule leaves out** (D5, rule B): written
        // without it and said, after the piece's all-or-nothing, since the
        // wire itself is written.
        let mut dropped = Vec::new();
        if act == Act::Accept {
            let (steps, wires): (Vec<&ProposedStep>, Vec<(usize, &ProposedWire)>) = match piece {
                Piece::All => (
                    proposed
                        .steps
                        .iter()
                        .filter(|s| !taken.contains(&Piece::Step(s.name.clone()).word().as_str()))
                        .collect(),
                    proposed
                        .wires
                        .iter()
                        .enumerate()
                        .map(|(i, w)| (i + 1, w))
                        .filter(|(n, _)| !taken.contains(&Piece::Wire(*n).word().as_str()))
                        .collect(),
                ),
                Piece::Step(name) => match proposed.steps.iter().find(|s| &s.name == name) {
                    Some(s) => (vec![s], Vec::new()),
                    None => {
                        tx.rollback().await?;
                        return Ok(ProposalActed::Nothing(format!(
                            "The proposal holds no step named {name}."
                        )));
                    }
                },
                Piece::Wire(n) => match proposed.wires.get(n - 1) {
                    Some(w) => (Vec::new(), vec![(*n, w)]),
                    None => {
                        tx.rollback().await?;
                        return Ok(ProposalActed::Nothing(format!(
                            "The proposal holds no wire {n}."
                        )));
                    }
                },
            };
            for s in steps {
                // **A kept step named for a fixed piece is never written**
                // (CodeRabbit on #384): it is left with its sentence, so one
                // piece refuses and the whole writes the rest.
                if let Err(Refused(said)) = check_step_name(&s.name) {
                    left.push(said);
                    continue;
                }
                let drawn: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2) \
                     OR EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2)",
                )
                .bind(agent.as_str())
                .bind(&s.name)
                .fetch_one(&mut *tx)
                .await?;
                if drawn {
                    left.push(drawn_before(&s.name));
                    continue;
                }
                let card = Card {
                    symbol: s.symbol(),
                    from: String::new(),
                    to: String::new(),
                    legs: Vec::new(),
                };
                let text = card.step_text().map_err(|e| anyhow::anyhow!("{e}"))?;
                sqlx::query(
                    "INSERT INTO loop_sketch \
                     (sketch_id, agent_id, name, version, card, card_sha256, saved_by, proposal_id) \
                     VALUES (weaver_key('dr'), $1, $2, 1, $3, $4, $5, $6)",
                )
                .bind(agent.as_str())
                .bind(&s.name)
                .bind(&text)
                .bind(digest(&text))
                .bind(person)
                .bind(proposal_id)
                .execute(&mut *tx)
                .await?;
                written += 1;
                if let Some((x, y)) = s.place() {
                    sqlx::query(
                        "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by, proposal_id) \
                         VALUES (weaver_key('bp'), $1, $2, $3, $4, $5, $6)",
                    )
                    .bind(agent.as_str())
                    .bind(&s.name)
                    .bind(x)
                    .bind(y)
                    .bind(person)
                    .bind(proposal_id)
                    .execute(&mut *tx)
                    .await?;
                    written += 1;
                }
            }
            // **The proposal's steps no accept writes** (CodeRabbit on #384,
            // round 4): a kept step named for a fixed piece. A kept wire
            // naming one named that step, by the rule it was kept under,
            // never the fixed piece or a step of the board of the name.
            let refused_steps: Vec<&str> = proposed
                .steps
                .iter()
                .map(|s| s.name.as_str())
                .filter(|name| check_step_name(name).is_err())
                .collect();
            'wires: for (n, w) in wires {
                if let Some(end) = [&w.from, &w.to]
                    .into_iter()
                    .find(|end| refused_steps.contains(&end.as_str()))
                {
                    left.push(refused_step_wire(n, &w.from, &w.to, end));
                    continue;
                }
                // **A wire joins only the steps this proposal placed**
                // (CodeRabbit on #384, round 5): every end of a proposal's
                // wire that is no fixed piece's is one of its steps, so a
                // step of the board bearing that name and drawn otherwise
                // (the proposal's own step left as drawn before) is never
                // the wire's end. A step this proposal placed, in an
                // earlier act or in this one, is.
                for end in [&w.from, &w.to] {
                    if is_fixed(end) {
                        continue;
                    }
                    let other: bool = sqlx::query_scalar(DRAWN_OTHERWISE)
                        .bind(agent.as_str())
                        .bind(end)
                        .bind(proposal_id)
                        .fetch_one(&mut *tx)
                        .await?;
                    if other {
                        left.push(drawn_step_wire(n, &w.from, &w.to, end));
                        continue 'wires;
                    }
                }
                // **A kept wire at the tee is never written** (CodeRabbit on
                // #384): the tee's one wire is the operator's to draw.
                if w.from == TEE || w.to == TEE {
                    left.push(format!("Wire {n}: {PROPOSAL_NO_TEE}"));
                    continue;
                }
                // **A kept wire today's rule refuses is never written**
                // (CodeRabbit on #384): it is left with its sentence.
                if let Err(e) = check_ends(&w.from, &w.to) {
                    left.push(format!("Wire {n}: {e}"));
                    continue;
                }
                let mut stands = true;
                for end in [&w.from, &w.to] {
                    if is_fixed(end) {
                        continue;
                    }
                    let up: bool = sqlx::query_scalar(STEP_STANDS)
                        .bind(agent.as_str())
                        .bind(end)
                        .fetch_one(&mut *tx)
                        .await?;
                    stands &= up;
                }
                if !stands {
                    left.push(format!(
                        "Wire {n}, from {} to {}: an end does not stand on the drawing.",
                        w.from, w.to
                    ));
                    continue;
                }
                let joined: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM loop_wire x WHERE x.agent_id = $1 \
                     AND x.from_end = $2 AND x.to_end = $3 \
                     AND coalesce((SELECT r.act FROM loop_removal r WHERE r.agent_id = x.agent_id \
                       AND r.kind = 'wire' AND r.target = x.wire_id ORDER BY r.seq DESC LIMIT 1), \
                       'restored') <> 'removed')",
                )
                .bind(agent.as_str())
                .bind(&w.from)
                .bind(&w.to)
                .fetch_one(&mut *tx)
                .await?;
                if joined {
                    left.push(format!(
                        "Wire {n}, from {} to {}: a wire already joins those ends.",
                        w.from, w.to
                    ));
                    continue;
                }
                let label = match kind_of(&w.from, &w.to) {
                    Ok(WireKind::Flow) => w.label.as_deref(),
                    Ok(kind) => {
                        if w.label.is_some() {
                            dropped.push(label_dropped(n, kind));
                        }
                        None
                    }
                    Err(_) => None,
                };
                let wire_id: String = sqlx::query_scalar(
                    "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, label, saved_by, proposal_id) \
                     VALUES (weaver_key('bw'), $1, $2, $3, $4, $5, $6) RETURNING wire_id",
                )
                .bind(agent.as_str())
                .bind(&w.from)
                .bind(&w.to)
                .bind(label)
                .bind(person)
                .bind(proposal_id)
                .fetch_one(&mut *tx)
                .await?;
                // **Its number taken now**, as any wire added: the proposal
                // names none.
                number_wire(&mut tx, agent, &wire_id, None).await?;
                written += 1;
            }
            if written == 0 {
                tx.rollback().await?;
                return Ok(ProposalActed::Nothing(left.join(" ")));
            }
            // **One piece is all or nothing**: a step or wire it could not
            // write refuses it.
            if *piece != Piece::All && !left.is_empty() {
                tx.rollback().await?;
                return Ok(ProposalActed::Nothing(left.join(" ")));
            }
            left.extend(dropped);
        }
        sqlx::query(
            "INSERT INTO loop_proposal_act (act_id, proposal_id, agent_id, piece, act, acted_by) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(act_id)
        .bind(proposal_id)
        .bind(agent.as_str())
        .bind(piece.word())
        .bind(act.word())
        .bind(person)
        .execute(&mut *tx)
        .await?;
        commit_with_outcome(tx, "board proposal", self, first).await?;
        Ok(ProposalActed::Done { written, left })
    }
}

/// **Whether a step stands**: as the drawing's own rule (`loop_diagram`).
/// **Whether a step of the name was drawn otherwise than by the
/// proposal**: a drawn card or an object bears it, and its first version
/// is no drawn card this proposal wrote. `$1` the agent, `$2` the name,
/// `$3` the proposal.
const DRAWN_OTHERWISE: &str = "SELECT (EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2) \
     OR EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2)) \
     AND NOT EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2 \
                     AND version = 1 AND proposal_id = $3)";

const STEP_STANDS: &str = "SELECT (EXISTS (SELECT 1 FROM loop_object WHERE agent_id = $1 AND name = $2) \
     OR EXISTS (SELECT 1 FROM loop_sketch WHERE agent_id = $1 AND name = $2)) \
     AND coalesce((SELECT act FROM loop_removal WHERE agent_id = $1 AND kind = 'step' \
                   AND target = $2 ORDER BY seq DESC LIMIT 1), 'restored') <> 'removed'";

/// **What became of a turn's proposal file, kept with its end**, in the
/// end's transaction: a kept proposal's row, its body the proposal's one
/// spelling, and, where it was refused or kept with something left out,
/// the turn's words (migration `0067`), cut to [`SAID_MOST`].
pub(crate) async fn keep_in(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    agent: &str,
    turn_id: &str,
    outcome: &Outcome,
) -> anyhow::Result<()> {
    let (proposed, said, word) = match outcome {
        Outcome::None => return Ok(()),
        Outcome::Kept { proposed, said } => (Some(proposed), said.join(" "), "kept"),
        Outcome::Refused(said) => (None, said.clone(), "refused"),
    };
    if !said.is_empty() {
        sqlx::query(
            "INSERT INTO loop_proposal_said (turn_id, agent_id, outcome, said) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (turn_id) DO NOTHING",
        )
        .bind(turn_id)
        .bind(agent)
        .bind(word)
        .bind(cut_to(&said, SAID_MOST))
        .execute(&mut **tx)
        .await?;
    }
    let Some(proposed) = proposed else {
        return Ok(());
    };
    let body = proposed.body();
    sqlx::query(
        "INSERT INTO loop_proposal (proposal_id, agent_id, turn_id, body, body_sha256) \
         VALUES (weaver_key('pd'), $1, $2, $3, $4) ON CONFLICT (turn_id) DO NOTHING",
    )
    .bind(agent)
    .bind(turn_id)
    .bind(&body)
    .bind(digest(&body))
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"steps":[{"name":"check_room","symbol":"decision","x":300,"y":120},{"name":"greet","symbol":"process"}],"wires":[{"from":"turn-in","to":"check_room"},{"from":"check_room","to":"greet","label":"yes"},{"from":"greet","to":"turn-ends"}]}"#;

    /// **A proposal's file of the shape parses, and anything else is
    /// refused whole**: an unknown member, a name twice or not an object's,
    /// a symbol not of the three, one coordinate alone or out of range, a
    /// wire to turn in or from turn ends, from turn in straight to turn
    /// ends, to itself or to a step the
    /// proposal does not hold, a label not a way out's, no step, or too many
    /// bytes.
    ///
    /// Perturbation: take any JSON as a proposal, and the malformed files
    /// parse.
    /// **A label is a way out's, on a flow alone** (the Planner's answer
    /// of 2026-12-10, D5): a fresh file's label on a call, a write or a
    /// read is left out with a word naming the wire and its kind, and the
    /// proposal kept; a flow's label keeps its rule, so `decode, T=0` on a
    /// flow refuses the file whole; a kept file is read as saved, its call's
    /// label standing.
    ///
    /// Perturbations (measured 2026-12-10): check every label by a way
    /// out's rule, and the file with a call labelled `decode, T=0` is
    /// refused; drop a flow's label too, and `yes` is gone.
    #[test]
    fn a_label_off_a_flow_is_left_out_and_the_file_kept() {
        let file = r#"{"steps":[{"name":"a","symbol":"decision"},{"name":"b","symbol":"process"}],"wires":[{"from":"turn-in","to":"a"},{"from":"a","to":"spu.decoder","label":"decode, T=0"},{"from":"a","to":"state","label":"keep"},{"from":"state","to":"b","label":"x"},{"from":"a","to":"b","label":"yes"},{"from":"b","to":"turn-ends"}]}"#;
        let fresh = parse(file.as_bytes()).expect("kept");
        let labels: Vec<Option<&str>> = fresh
            .proposed
            .wires
            .iter()
            .map(|w| w.label.as_deref())
            .collect();
        assert_eq!(labels, [None, None, None, None, Some("yes"), None]);
        assert_eq!(
            fresh.dropped,
            [
                label_dropped(2, WireKind::Call),
                label_dropped(3, WireKind::Write),
                label_dropped(4, WireKind::Read),
            ]
        );
        let flow = r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"turn-in","to":"a","label":"decode, T=0"}]}"#;
        assert!(
            parse(flow.as_bytes()).is_err(),
            "a flow's label keeps its rule"
        );
        let kept = r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"spu.decoder","label":"decode"}]}"#;
        assert_eq!(
            parse_kept(kept.as_bytes()).unwrap().wires[0]
                .label
                .as_deref(),
            Some("decode"),
            "read as saved"
        );
    }

    #[test]
    fn a_proposal_not_of_its_shape_is_refused_whole() {
        let p = parse(GOOD.as_bytes()).expect("of the shape").proposed;
        assert_eq!(p.steps.len(), 2);
        assert_eq!(p.steps[0].place(), Some((300, 120)));
        assert_eq!(p.wires[1].label.as_deref(), Some("yes"));
        assert_eq!(
            parse(p.body().as_bytes()).unwrap().proposed,
            p,
            "its one spelling reads back"
        );
        for bad in [
            "not json",
            "[]",
            r#"{"steps":[]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"extra":1}"#,
            r#"{"steps":[{"name":"a","symbol":"process","colour":"red"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"},{"name":"a","symbol":"process"}]}"#,
            r#"{"steps":[{"name":"Bad","symbol":"process"}]}"#,
            r#"{"steps":[{"name":"test_a","symbol":"process"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"box"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process","x":3}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process","x":3,"y":9000}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"turn-in"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"turn-ends","to":"a"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"a"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"b"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"turn-in","to":"a","label":"!no"}]}"#,
            // Turn in straight to turn ends (CodeRabbit on #370).
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"turn-in","to":"turn-ends"}]}"#,
            // **A kind its ends do not admit** (the board as the harness,
            // child 3): the SPU itself, a call from turn in, the tee to a step.
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"spu"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"turn-in","to":"spu.decoder"}]}"#,
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"tee","to":"a"}]}"#,
        ] {
            assert!(parse(bad.as_bytes()).is_err(), "{bad}");
        }
        // **A fixed piece's end is no step of the proposal's to hold**: a
        // call to the decoder's port, a write and a read parse.
        let fixed = r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"spu.decoder"},{"from":"a","to":"state"},{"from":"state","to":"a"}]}"#;
        assert_eq!(
            parse(fixed.as_bytes())
                .expect("fixed ends")
                .proposed
                .wires
                .len(),
            3
        );
        let long = format!(
            r#"{{"steps":[{{"name":"a","symbol":"process"}}],"wires":[],"pad":"{}"}}"#,
            "x".repeat(PROPOSAL_MOST)
        );
        assert!(parse(long.as_bytes()).is_err());
    }

    /// **A proposal draws no wire at the tee and names no step for a fixed
    /// piece** (Spec 2.16; CodeRabbit on #384): the tee's one wire to
    /// state is refused with its sentence, the tee being the operator's to
    /// wire, and a step named `state`, `tee`, `spu` or `harness` is refused
    /// as a save of one is; a call, a write and a read still parse.
    ///
    /// Perturbations: drop the tee's refusal, and the tee's wire to state
    /// parses; check a proposal's step by an object's rule alone, and the
    /// step named `state` parses.
    #[test]
    fn a_proposal_draws_no_tee_wire_and_names_no_step_for_a_fixed_piece() {
        let tee =
            r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"tee","to":"state"}]}"#;
        assert_eq!(
            parse(tee.as_bytes()).unwrap_err().0,
            format!("Wire 1: {PROPOSAL_NO_TEE}")
        );
        for word in crate::store::loop_object::FIXED_PIECE_WORDS {
            let named = format!(r#"{{"steps":[{{"name":"{word}","symbol":"process"}}]}}"#);
            assert_eq!(
                parse(named.as_bytes()).unwrap_err().0,
                crate::store::loop_object::fixed_piece_name(word),
                "{word}"
            );
        }
        let fixed = r#"{"steps":[{"name":"a","symbol":"process"}],"wires":[{"from":"a","to":"spu.decoder"},{"from":"a","to":"state"},{"from":"state","to":"a"}]}"#;
        assert!(parse(fixed.as_bytes()).is_ok());
    }

    /// **A piece's word reads back**, and a word not of a piece is none.
    #[test]
    fn a_pieces_word_reads_back() {
        for p in [Piece::All, Piece::Step("greet".into()), Piece::Wire(3)] {
            assert_eq!(Piece::of(&p.word()), Some(p));
        }
        for bad in [
            "", "step:", "step:Bad", "wire:0", "wire:65", "wire:x", "both",
        ] {
            assert_eq!(Piece::of(bad), None, "{bad}");
        }
    }
}
