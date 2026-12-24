//! conforms: web-a-wire-joins-the-ends-its-kind-admits
//! conforms: web-a-removal-is-a-recorded-act-never-a-deletion
//! conforms: web-an-undo-reverses-the-persons-own-last-act
//! conforms: web-an-accepted-proposal-is-the-persons-own-act-naming-it
//!
//! **The loop's drawing as records** (Spec 6.3; the board as the agent's
//! business process, child 3): three routes beside the loop's own, each
//! standing whatever Claude Code's switch, since drawing asks no service.
//! - `POST /agents/{agent}/loop/wires` adds a wire of one of the five kinds
//!   (the board as the harness, child 3): a flow from a step or turn in to
//!   a step or turn ends, a call to the decoder's port, a write to state, a
//!   read from state, or the tee's wire to state, with a way out's label or
//!   none, and numbered in its write; naming the wire it `replaces`, a
//!   changed end, it removes that wire in the same write;
//! - `POST /agents/{agent}/loop/remove` removes a step, by its name, or a
//!   wire, by its row, as a recorded act: nothing is deleted;
//! - `POST /agents/{agent}/loop/undo` reverses the person's own last act on
//!   the agent's drawing that no undo has reversed;
//! - `POST /agents/{agent}/loop/proposal` accepts the whole of the diagram
//!   Claude Code proposed, or one piece of it, or discards the whole
//!   (child 7): what an accept writes is the person's own drawing, each row
//!   naming the proposal (`store::loop_proposal`).
//!
//! Each takes a save's order:
//! 1. the agent's identity and the form parsed, with no record (400);
//! 2. the session;
//! 3. the grant on the agent: none answers as an unknown agent (404), one
//!    without `operator` is 403, each one refusal record, before the agent
//!    is resolved;
//! 4. the agent resolved (404);
//! 5. the target checked with no record: a wire's ends standing, the
//!    removal's target standing, the person holding an act to undo, the
//!    proposal standing with the piece in it and not yet accepted (422);
//! 6. the write, its first record naming it, its `ok` outcome committed
//!    with it (authority gone 403, the target gone 422, an undo stale or
//!    with nothing to write 409); then 204 to htmx and 303 to the board to
//!    any other client, but an accept of the whole that left a piece, which
//!    answers 200 with what it wrote and what it left.

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_diagram::{
    Acted, DECODER, Kind, STATE, TURN_ENDS, TURN_IN, Undone, check_ends, check_label, end_said,
};
use crate::store::loop_object::check_name;
use crate::store::loop_proposal::{Act, Piece, ProposalActed, Standing};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::cycle_loop::percent_decoded;
use crate::surfaces::gate::Session;
use crate::surfaces::reading::{Seams, not_found, session_of};

/// The path a wire is added at.
pub const WIRES_PATH: &str = "/agents/{agent}/loop/wires";
/// The path a step or a wire is removed at.
pub const REMOVE_PATH: &str = "/agents/{agent}/loop/remove";
/// The path a person's last act is undone at.
pub const UNDO_PATH: &str = "/agents/{agent}/loop/undo";
/// The path an act on Claude Code's proposal is taken at.
pub const PROPOSAL_PATH: &str = "/agents/{agent}/loop/proposal";

/// The proposal's form refused.
pub const NOT_THE_PROPOSAL_FORM: &str = "The form names the proposal, the piece (all, step:<name> or wire:<n>) and the act (accept or discard), each once; a discard takes the whole.";
/// An act on a proposal that no longer stands, or a piece not in it.
pub const PROPOSAL_NOT_STANDING: &str = "That proposal no longer stands on this board, or holds no such piece not yet accepted. Nothing was written.";
/// An act on a proposal that changed while it was asked.
pub const PROPOSAL_STALE: &str =
    "The proposal was acted on while this was asked. Read the board again.";

/// The wire's form refused: not its fields, each once.
pub const NOT_THE_WIRE_FORM: &str = "The form names the wire's from-end, its to-end and its label, each once, the label may be empty, and the wire a changed end replaces at most once, by its identity.";
/// A wire joining an end to itself.
pub use crate::store::loop_diagram::WIRE_TO_ITSELF;
/// A wire refused for an end that stands on no drawing.
pub const END_NOT_STANDING: &str = "Each end of a wire is a fixed piece's or a step standing on this agent's drawing, and a wire it replaces stands too. Nothing was drawn.";
/// The removal's form refused.
pub const NOT_THE_REMOVAL_FORM: &str =
    "The form names what is removed, step or wire, and which, each once.";
/// A removal refused for a target that does not stand.
pub const NOT_STANDING: &str =
    "No step or wire of that name stands on this agent's drawing. Nothing was removed.";
/// The undo's form refused: it takes no field.
pub const NOT_THE_UNDO_FORM: &str = "The undo takes no field.";
/// An undo refused for a person with no act to undo.
pub const NOTHING_TO_UNDO: &str =
    "You have no act on this agent's drawing left to undo. Nothing was changed.";
/// An undo refused where the person's last act changed since it was read.
pub const UNDO_STALE: &str =
    "Your last act on this drawing changed while the undo was asked. Read the board again.";
/// An undo of a move with no place before it.
pub const NOTHING_EARLIER: &str = "Nothing earlier stands for that move: the step had no place before it. Move it where you want it.";
/// An undo of a drawn card's version where an object of its name was saved.
pub const UNDO_NAME_IS_AN_OBJECT: &str =
    "An object of that name was saved since: its card changes with the object's next version.";

/// **A form's fields, each once and no other**, each value UTF-8.
fn fields<const N: usize>(
    body: &[u8],
    names: [&[u8]; N],
    refused: &str,
) -> Result<[Option<String>; N], String> {
    let mut values: [Option<String>; N] = std::array::from_fn(|_| None);
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let Some(slot) = names.iter().position(|f| *f == name) else {
            return Err(refused.to_owned());
        };
        if values[slot].is_some() {
            return Err(refused.to_owned());
        }
        let decoded = percent_decoded(value).ok_or_else(|| refused.to_owned())?;
        values[slot] = Some(String::from_utf8(decoded).map_err(|_| refused.to_owned())?);
    }
    Ok(values)
}

/// **A wire's form, parsed and checked with no record.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireForm {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
    /// **The wire a changed end replaces**, by its `bw-` identity, or none.
    pub replaces: Option<String>,
}

/// **Whether a value is a wire's `bw-` identity's shape.**
fn is_wire_id(value: &str) -> bool {
    value.len() == 19
        && value.starts_with("bw-")
        && value[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// **The wire's form, parsed with no record**: `from`, `to` and `label`,
/// each once, and `replaces` at most once; the two ends of a kind they
/// admit (`store::loop_diagram::check_ends`: a flow, a call, a write, a
/// read or the tee's wire to state), the label a way out's or empty, and
/// the wire a changed end replaces a `bw-` identity or empty.
pub fn parse_wire(body: &[u8]) -> Result<WireForm, String> {
    let [Some(from), Some(to), Some(label), replaces] = fields(
        body,
        [b"from", b"to", b"label", b"replaces"],
        NOT_THE_WIRE_FORM,
    )?
    else {
        return Err(NOT_THE_WIRE_FORM.to_owned());
    };
    check_ends(&from, &to)?;
    let label = if label.is_empty() {
        None
    } else {
        check_label(&label)?;
        Some(label)
    };
    let replaces = match replaces {
        None => None,
        Some(r) if r.is_empty() => None,
        Some(r) if is_wire_id(&r) => Some(r),
        Some(_) => return Err(NOT_THE_WIRE_FORM.to_owned()),
    };
    Ok(WireForm {
        from,
        to,
        label,
        replaces,
    })
}

/// **The removal's form, parsed with no record**: `kind`, `step` or
/// `wire`, and `target`, a step's name or a wire's `bw-` identity.
pub fn parse_removal(body: &[u8]) -> Result<(Kind, String), String> {
    let [Some(kind), Some(target)] = fields(body, [b"kind", b"target"], NOT_THE_REMOVAL_FORM)?
    else {
        return Err(NOT_THE_REMOVAL_FORM.to_owned());
    };
    let kind = Kind::of(&kind).ok_or_else(|| NOT_THE_REMOVAL_FORM.to_owned())?;
    match kind {
        Kind::Step => check_name(&target).map_err(|e| e.0)?,
        Kind::Wire => {
            if !is_wire_id(&target) {
                return Err(NOT_THE_REMOVAL_FORM.to_owned());
            }
        }
    }
    Ok((kind, target))
}

/// **The grant, before the agent is resolved**, as a loop's save reads it,
/// its refusal one record naming the row minted for the act.
async fn granted(
    store: &Store,
    session: &Session,
    id: &AgentId,
    target: Target<'_>,
    act: &str,
) -> Result<(), Response> {
    let roles = store
        .roles_on(&session.person_id, id)
        .await
        .map_err(fault)?;
    let refused = if roles.is_empty() {
        Some((StatusCode::NOT_FOUND, "no grant on the agent"))
    } else if !roles.iter().any(|r| r == "operator") {
        Some((
            StatusCode::FORBIDDEN,
            "only a person holding operator on the agent draws its loop",
        ))
    } else {
        None
    };
    let Some((status, why)) = refused else {
        return Ok(());
    };
    let principal = Principal::Person {
        person_id: &session.person_id,
        method: PersonMethod::Session,
    };
    Err(
        match store.audit_refusal(principal, target, act, why).await {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        },
    )
}

/// **What a route writes**: its row's prefix, its audit target and the
/// action a refusal names.
#[derive(Clone, Copy)]
enum Writes {
    Wire,
    Removal,
    Undo,
    Proposal,
}

impl Writes {
    fn prefix(self) -> &'static str {
        match self {
            Writes::Wire => "bw",
            Writes::Removal => "br",
            Writes::Undo => "bu",
            Writes::Proposal => "pa",
        }
    }

    fn target(self, id: &str) -> Target<'_> {
        match self {
            Writes::Wire => Target::Wire(id),
            Writes::Removal => Target::Removal(id),
            Writes::Undo => Target::Undo(id),
            Writes::Proposal => Target::Proposal(id),
        }
    }

    fn action(self) -> &'static str {
        match self {
            Writes::Wire => "board wire",
            Writes::Removal => "board removal",
            Writes::Undo => "board undo",
            Writes::Proposal => "board proposal",
        }
    }
}

/// The steps a route takes before its write, each the same.
struct Ready {
    id: AgentId,
    session: Session,
    htmx: bool,
}

/// **Steps 1 to 4**: the agent's identity, the session, the grant and the
/// agent resolved, the form parsed between the first two by the caller.
async fn ready(
    store: &Store,
    seams: &Seams,
    headers: &HeaderMap,
    agent: &str,
    act: Writes,
) -> Result<(Ready, String), Response> {
    let id: AgentId = agent
        .parse()
        .map_err(|e: String| fault(anyhow::Error::msg(e)))?;
    let session = session_of(store, &seams.policy, headers).await?;
    let minted = store.mint_key(act.prefix()).await.map_err(fault)?;
    granted(store, &session, &id, act.target(&minted), act.action()).await?;
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return Err(not_found()),
        Err(e) => return Err(fault(e)),
    }
    let htmx = headers.get("hx-request").is_some_and(|v| v == "true");
    Ok((Ready { id, session, htmx }, minted))
}

/// **A write's answer**: 204 to htmx, 303 to the board otherwise.
fn done(agent: &str, htmx: bool) -> Response {
    if htmx {
        StatusCode::NO_CONTENT.into_response()
    } else {
        (
            StatusCode::SEE_OTHER,
            [(
                header::LOCATION,
                format!("{}#board", super::loop_grid::board_href(agent)),
            )],
        )
            .into_response()
    }
}

/// **What an accept of the whole wrote and left**, in words: the rows
/// written, then each piece left with its reason, then the board's path.
pub fn accepted_said(agent: &str, written: usize, left: &[String]) -> String {
    format!(
        "Accepted: {written} row{} of the proposal written. Left: {} Read the board again at /agents/{agent}/loop.",
        if written == 1 { "" } else { "s" },
        left.join(" ")
    )
}

/// The agent's identity checked before anything is read: its refusal,
/// where it is not of its shape.
fn misshaped(agent: &str) -> Option<Response> {
    (!is_agent_id(agent)).then(|| {
        (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response()
    })
}

/// **A wire's addition**, in a save's order (the module's).
pub async fn add_wire(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if let Some(answer) = misshaped(&agent) {
        return answer;
    }
    let form = match parse_wire(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let (r, wire_id) = match ready(&store, seams, &headers, &agent, Writes::Wire).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    match store.ends_stand(&r.id, &form.from, &form.to).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNPROCESSABLE_ENTITY, END_NOT_STANDING).into_response(),
        Err(e) => return fault(e),
    }
    if let Some(old) = &form.replaces {
        match store.removable(&r.id, Kind::Wire, old).await {
            Ok(true) => {}
            Ok(false) => {
                return (StatusCode::UNPROCESSABLE_ENTITY, END_NOT_STANDING).into_response();
            }
            Err(e) => return fault(e),
        }
    }
    super::admin::step_four(&seams.policy, async move {
        let first = match store
            .wire_first(
                &r.session.person_id,
                &wire_id,
                &form.from,
                &form.to,
                form.label.as_deref(),
                form.replaces.as_deref(),
            )
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let acted = store
            .add_wire(
                r.session.session_id,
                &r.session.person_id,
                &r.id,
                &wire_id,
                &form.from,
                &form.to,
                form.label.as_deref(),
                form.replaces.as_deref(),
                &first,
            )
            .await;
        answer_acted(&store, &first, acted, &agent, r.htmx, END_NOT_STANDING).await
    })
    .await
}

/// **The answer to an addition or a removal**, the refusal's outcome
/// recorded failed.
async fn answer_acted(
    store: &Store,
    first: &str,
    acted: anyhow::Result<Acted>,
    agent: &str,
    htmx: bool,
    gone: &'static str,
) -> Response {
    let unknown = crate::store::commit::outcome_unknown(&acted);
    match acted {
        Ok(Acted::Done) => done(agent, htmx),
        Ok(Acted::AuthorityGone) => {
            let _ = store.audit_outcome(first, false).await;
            (
                StatusCode::FORBIDDEN,
                "your session or your operator grant ended before the write",
            )
                .into_response()
        }
        Ok(Acted::NotStanding) => {
            let _ = store.audit_outcome(first, false).await;
            (StatusCode::UNPROCESSABLE_ENTITY, gone).into_response()
        }
        Ok(Acted::Refused(said)) => {
            let _ = store.audit_outcome(first, false).await;
            (StatusCode::BAD_REQUEST, said).into_response()
        }
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(first, false).await;
            }
            fault(e)
        }
    }
}

/// **A removal**, in a save's order (the module's).
pub async fn remove(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if let Some(answer) = misshaped(&agent) {
        return answer;
    }
    let (kind, target) = match parse_removal(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let (r, removal_id) = match ready(&store, seams, &headers, &agent, Writes::Removal).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    match store.removable(&r.id, kind, &target).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNPROCESSABLE_ENTITY, NOT_STANDING).into_response(),
        Err(e) => return fault(e),
    }
    super::admin::step_four(&seams.policy, async move {
        let first = match store
            .removal_first(&r.session.person_id, &removal_id, kind, &target)
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let acted = store
            .remove(
                r.session.session_id,
                &r.session.person_id,
                &r.id,
                &removal_id,
                kind,
                &target,
                &first,
            )
            .await;
        answer_acted(&store, &first, acted, &agent, r.htmx, NOT_STANDING).await
    })
    .await
}

/// **An undo**, in a save's order (the module's).
pub async fn undo(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if let Some(answer) = misshaped(&agent) {
        return answer;
    }
    if let Err(why) = fields(&body, [], NOT_THE_UNDO_FORM) {
        return (StatusCode::BAD_REQUEST, why).into_response();
    }
    let (r, undo_id) = match ready(&store, seams, &headers, &agent, Writes::Undo).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    let asked = match store.last_act(&r.id, &r.session.person_id).await {
        Ok(Some(act)) => act,
        Ok(None) => return (StatusCode::UNPROCESSABLE_ENTITY, NOTHING_TO_UNDO).into_response(),
        Err(e) => return fault(e),
    };
    super::admin::step_four(&seams.policy, async move {
        let first = match store
            .undo_first(&r.session.person_id, &undo_id, &asked)
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let undone = store
            .undo(
                r.session.session_id,
                &r.session.person_id,
                &r.id,
                &undo_id,
                &asked,
                &first,
            )
            .await;
        let unknown = crate::store::commit::outcome_unknown(&undone);
        let refused = |status, why: &'static str| (status, why).into_response();
        match undone {
            Ok(Undone::Done) => done(&agent, r.htmx),
            Ok(other) => {
                let _ = store.audit_outcome(&first, false).await;
                match other {
                    Undone::AuthorityGone => refused(
                        StatusCode::FORBIDDEN,
                        "your session or your operator grant ended before the undo",
                    ),
                    Undone::Stale => refused(StatusCode::CONFLICT, UNDO_STALE),
                    Undone::NothingEarlier => refused(StatusCode::CONFLICT, NOTHING_EARLIER),
                    Undone::NameIsAnObject => refused(StatusCode::CONFLICT, UNDO_NAME_IS_AN_OBJECT),
                    Undone::Done => unreachable!(),
                }
            }
            Err(e) => {
                if !unknown {
                    let _ = store.audit_outcome(&first, false).await;
                }
                fault(e)
            }
        }
    })
    .await
}

/// **The proposal's form, parsed with no record**: `proposal`, a `pd-`
/// identity, `piece`, and `act`, `accept` or `discard`, each once; a
/// discard takes the whole.
pub fn parse_proposal(body: &[u8]) -> Result<(String, Piece, Act), String> {
    let refused = || NOT_THE_PROPOSAL_FORM.to_owned();
    let [Some(proposal), Some(piece), Some(act)] =
        fields(body, [b"proposal", b"piece", b"act"], NOT_THE_PROPOSAL_FORM)?
    else {
        return Err(refused());
    };
    let shaped = proposal.len() == 19
        && proposal.starts_with("pd-")
        && proposal[3..]
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if !shaped {
        return Err(refused());
    }
    let piece = Piece::of(&piece).ok_or_else(refused)?;
    let act = match act.as_str() {
        "accept" => Act::Accept,
        "discard" if piece == Piece::All => Act::Discard,
        _ => return Err(refused()),
    };
    Ok((proposal, piece, act))
}

/// **Whether a piece is in a standing proposal and not yet accepted.**
pub fn piece_open(standing: &Standing, piece: &Piece) -> bool {
    match piece {
        Piece::All => true,
        Piece::Step(name) => {
            standing.proposed.steps.iter().any(|s| &s.name == name)
                && !standing.accepted_steps.contains(name)
        }
        Piece::Wire(n) => {
            *n <= standing.proposed.wires.len() && !standing.accepted_wires.contains(n)
        }
    }
}

/// **An act on Claude Code's proposal**, in a save's order (the module's).
pub async fn act_on_proposal(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if let Some(answer) = misshaped(&agent) {
        return answer;
    }
    let (proposal, piece, act) = match parse_proposal(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let (r, act_id) = match ready(&store, seams, &headers, &agent, Writes::Proposal).await {
        Ok(ready) => ready,
        Err(answer) => return answer,
    };
    match store.standing_proposal(&r.id).await {
        Ok(Some(s)) if s.proposal_id == proposal && piece_open(&s, &piece) => {}
        Ok(_) => {
            return (StatusCode::UNPROCESSABLE_ENTITY, PROPOSAL_NOT_STANDING).into_response();
        }
        Err(e) => return fault(e),
    }
    super::admin::step_four(&seams.policy, async move {
        let first = match store
            .proposal_first(&r.session.person_id, &act_id, act, &piece, &proposal)
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let acted = store
            .act_on_proposal(
                r.session.session_id,
                &r.session.person_id,
                &r.id,
                &act_id,
                &proposal,
                &piece,
                act,
                &first,
            )
            .await;
        let unknown = crate::store::commit::outcome_unknown(&acted);
        match acted {
            // **The whole says what it left** (Spec 6.3; CodeRabbit on
            // #370): a written whole that left a piece answers 200 with the
            // rows written and each piece left in words, a success and never
            // a refusal; a whole that left nothing answers as any write.
            Ok(ProposalActed::Done { written, left }) if !left.is_empty() => {
                (StatusCode::OK, accepted_said(&agent, written, &left)).into_response()
            }
            Ok(ProposalActed::Done { .. }) => done(&agent, r.htmx),
            Ok(other) => {
                let _ = store.audit_outcome(&first, false).await;
                match other {
                    ProposalActed::AuthorityGone => (
                        StatusCode::FORBIDDEN,
                        "your session or your operator grant ended before the write",
                    )
                        .into_response(),
                    ProposalActed::Stale => (StatusCode::CONFLICT, PROPOSAL_STALE).into_response(),
                    ProposalActed::Nothing(why) => {
                        (StatusCode::UNPROCESSABLE_ENTITY, why).into_response()
                    }
                    ProposalActed::Done { .. } => unreachable!(),
                }
            }
            Err(e) => {
                if !unknown {
                    let _ = store.audit_outcome(&first, false).await;
                }
                fault(e)
            }
        }
    })
    .await
}

/// **The ends a wire from a step may go to in a form**: turn ends, the
/// decoder's port (a call), state (a write), then the other steps.
pub fn to_ends<'a>(steps: impl Iterator<Item = &'a str>) -> Vec<(String, String)> {
    let mut ends: Vec<(String, String)> = [TURN_ENDS, DECODER, STATE]
        .iter()
        .map(|e| ((*e).to_owned(), end_said(e).to_owned()))
        .collect();
    ends.extend(steps.map(|s| (s.to_owned(), s.to_owned())));
    ends
}

/// **The ends a wire to a step may come from in a form**: turn in, state
/// (a read), then the other steps.
pub fn from_ends<'a>(steps: impl Iterator<Item = &'a str>) -> Vec<(String, String)> {
    let mut ends: Vec<(String, String)> = [TURN_IN, STATE]
        .iter()
        .map(|e| ((*e).to_owned(), end_said(e).to_owned()))
        .collect();
    ends.extend(steps.map(|s| (s.to_owned(), s.to_owned())));
    ends
}

/// The end a wire's from-end may name besides the steps: turn in.
pub const FROM_TURN_IN: &str = TURN_IN;

#[cfg(test)]
mod tests {
    use super::*;

    /// **The three forms parse with no record**: a wire's ends by the pass's
    /// rule and a step's, its label a way out's or empty; a removal's kind
    /// and target by their shapes; the undo takes no field. A missing,
    /// repeated or extra field is refused.
    #[test]
    fn the_drawings_forms_parse_with_no_record() {
        use crate::store::loop_diagram::{
            CALL_FROM_A_STEP, NOT_CALLABLE_YET, NOT_THE_HARNESS, NOT_THE_SPU, READ_TO_A_STEP,
            TEE_TO_STATE, WRITE_FROM_A_STEP,
        };
        // **A wire joins the ends its kind admits** (the board as the
        // harness, child 3): each kind parses; each refusal is its sentence,
        // before any record.
        for body in [
            &b"from=check_room&to=spu.decoder&label="[..],
            b"from=check_room&to=state&label=",
            b"from=state&to=check_room&label=",
            b"from=tee&to=state&label=",
        ] {
            assert!(
                parse_wire(body).is_ok(),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        for (body, said) in [
            (&b"from=check_room&to=spu&label="[..], NOT_THE_SPU),
            (b"from=harness&to=check_room&label=", NOT_THE_HARNESS),
            (b"from=check_room&to=spu.adapter&label=", NOT_CALLABLE_YET),
            (b"from=check_room&to=spu.ste100&label=", NOT_CALLABLE_YET),
            (b"from=turn-in&to=spu.decoder&label=", CALL_FROM_A_STEP),
            (b"from=state&to=spu.decoder&label=", CALL_FROM_A_STEP),
            (b"from=tee&to=check_room&label=", TEE_TO_STATE),
            (b"from=tee&to=turn-ends&label=", TEE_TO_STATE),
            (b"from=turn-in&to=state&label=", WRITE_FROM_A_STEP),
            (b"from=state&to=turn-ends&label=", READ_TO_A_STEP),
        ] {
            assert_eq!(
                parse_wire(body),
                Err(said.to_owned()),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        for body in [
            &b"from=check_room&to=tee&label="[..],
            b"from=spu.decoder&to=check_room&label=",
            b"from=state&to=state&label=",
        ] {
            assert!(
                parse_wire(body).is_err(),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        assert_eq!(
            parse_wire(b"from=turn-in&to=put_turn&label="),
            Ok(WireForm {
                from: "turn-in".into(),
                to: "put_turn".into(),
                label: None,
                replaces: None,
            })
        );
        assert_eq!(
            parse_wire(b"from=check_room&to=spu.decoder&label=&replaces=bw-00000000000000ab")
                .map(|f| f.replaces),
            Ok(Some("bw-00000000000000ab".into()))
        );
        assert_eq!(
            parse_wire(b"from=check_room&to=state&label=&replaces=").map(|f| f.replaces),
            Ok(None)
        );
        assert_eq!(
            parse_wire(b"from=check_room&to=turn-ends&label=yes").map(|f| f.label),
            Ok(Some("yes".into()))
        );
        for body in [
            &b"from=turn-in&to=put_turn"[..],
            b"from=turn-in&to=put_turn&label=&label=",
            b"from=turn-in&to=put_turn&label=&x=1",
            b"from=turn-in&to=put_turn&label=&replaces=put_turn",
            b"from=turn-in&to=put_turn&label=&replaces=&replaces=",
        ] {
            assert_eq!(parse_wire(body), Err(NOT_THE_WIRE_FORM.to_owned()));
        }
        for body in [
            &b"from=turn-ends&to=put_turn&label="[..],
            b"from=put_turn&to=turn-in&label=",
            b"from=put_turn&to=put_turn&label=",
            b"from=Put&to=put_turn&label=",
            b"from=put_turn&to=turn-ends&label=%21",
        ] {
            assert!(
                parse_wire(body).is_err(),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        // **Turn in straight to turn ends passes every step by** (CodeRabbit
        // on #370), refused by its own words.
        assert_eq!(
            parse_wire(b"from=turn-in&to=turn-ends&label="),
            Err(crate::store::loop_diagram::WIRE_PAST_EVERY_STEP.to_owned())
        );
        assert_eq!(
            parse_removal(b"kind=step&target=put_turn"),
            Ok((Kind::Step, "put_turn".into()))
        );
        assert_eq!(
            parse_removal(b"kind=wire&target=bw-00000000000000ab"),
            Ok((Kind::Wire, "bw-00000000000000ab".into()))
        );
        for body in [
            &b"kind=step"[..],
            b"kind=object&target=put_turn",
            b"kind=wire&target=put_turn",
            b"kind=step&target=bw-00000000000000ab",
        ] {
            assert!(
                parse_removal(body).is_err(),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        assert_eq!(
            parse_proposal(b"proposal=pd-00000000000000ab&piece=step%3Agreet&act=accept"),
            Ok((
                "pd-00000000000000ab".into(),
                Piece::Step("greet".into()),
                Act::Accept
            ))
        );
        assert_eq!(
            parse_proposal(b"proposal=pd-00000000000000ab&piece=all&act=discard").map(|f| f.2),
            Ok(Act::Discard)
        );
        for body in [
            &b"proposal=pd-00000000000000ab&piece=all"[..],
            b"proposal=bp-00000000000000ab&piece=all&act=accept",
            b"proposal=pd-00000000000000ab&piece=wire%3A1&act=discard",
            b"proposal=pd-00000000000000ab&piece=both&act=accept",
            b"proposal=pd-00000000000000ab&piece=all&act=edit",
            b"proposal=pd-00000000000000ab&piece=all&act=accept&x=1",
        ] {
            assert!(
                parse_proposal(body).is_err(),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
        assert!(fields(b"", [], NOT_THE_UNDO_FORM).is_ok());
        assert!(fields(b"x=1", [], NOT_THE_UNDO_FORM).is_err());
    }
}
