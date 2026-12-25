//! conforms: web-a-drawn-card-is-saved-before-any-python
//! conforms: web-a-step-stands-on-its-name-and-symbol-alone
//! conforms: web-a-card-dropped-on-the-board-is-saved-at-its-place
//!
//! **A drawn card saved from the Loop page's panel** (Spec 6.3; act J3,
//! child 1): `POST /agents/{agent}/loop/sketches` saves the card the form
//! declares, its symbol, its ends and its legs (a step may leave its ends
//! to its wires and its legs for later, `Card::check_step`), as the next version of
//! the drawn card of its name, before any Python exists. It stands beside
//! the loop's own routes whatever Claude Code's switch, since drawing asks
//! no service. Its order is an object save's:
//! 1. the agent's identity and the form parsed, the name and the card
//!    checked, with no record (400);
//! 2. the session;
//! 3. the grant on the agent, as a loop's save reads it: none answers as an
//!    unknown agent (404), one without `operator` is 403, each one refusal
//!    record, before the agent is resolved;
//! 4. the agent resolved (404);
//! 5. a name an object of the agent bears refused, 422 with no record,
//!    since the object's card changes with the object's next version;
//! 6. the save, its first record naming the card's name, its digest and its
//!    byte count, landing only where the version the person read of that
//!    name is still its head (stale 409, authority gone 403, an object of
//!    the name saved since 422), then 303 to the board with the new version
//!    selected.
//! 7. **A place given with it** (the editor, child 4 of the board as the
//!    business process: a symbol dropped on the board fills the form's `x`
//!    and `y`), written after the card as a move of its own, through the
//!    move's own write, its own first record and outcome
//!    (`surfaces::loop_place`); a move refused leaves the card saved and
//!    the card drawn in its row.

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_object::{Card, Symbol, check_step_name};
use crate::store::loop_sketch::SketchSaved;
use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::cycle_loop::{landed_answer, percent_decoded, version_of};
use crate::surfaces::gate::Session;
use crate::surfaces::loop_object::legs_of;
use crate::surfaces::reading::{Seams, not_found, session_of};

/// The path a drawn card is saved through.
pub const SKETCHES_PATH: &str = "/agents/{agent}/loop/sketches";

/// The form's refusal: not exactly its six fields, each once, and its
/// place's two or neither.
pub const NOT_THE_SKETCH_FORM: &str = "The form names the drawn card, its symbol, its two ends, its legs and the version you read, each once, and its place's two coordinates or neither.";

/// A save refused for a name an object of the agent bears.
pub const NAME_IS_AN_OBJECT: &str = "An object of that name is saved: its card changes with the object's next version, saved from Claude Code's drafts. Nothing was saved.";

/// A save refused before its card is checked under the grant.
pub const SKETCH_REFUSED_ACTION: &str = "drawn card save";

/// The most bytes the legs' field holds.
const LEGS_FIELD_MOST: usize = 64 << 10;

/// **The drawn card's form, parsed and checked with no record.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SketchForm {
    pub name: String,
    pub card: Card,
    pub version: i32,
    /// **Where the card is placed**, where the form gives it: the centre of
    /// its symbol in the board's units, as a move gives it.
    pub place: Option<(i32, i32)>,
}

/// **The drawn card's form, parsed with no record**: `name`, `symbol`,
/// `from`, `to`, `legs` and `version`, each once and no other, each value
/// UTF-8, and `x` and `y` both or neither, both empty for no place; the
/// name and the card checked, the legs written as an object's form writes
/// them ([`legs_of`]), each coordinate as a move's.
pub fn parse_sketch(body: &[u8]) -> Result<SketchForm, String> {
    const FIELDS: [&[u8]; 8] = [
        b"name", b"symbol", b"from", b"to", b"legs", b"version", b"x", b"y",
    ];
    let mut values: [Option<String>; 8] = Default::default();
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let Some(slot) = FIELDS.iter().position(|f| *f == name) else {
            return Err(NOT_THE_SKETCH_FORM.to_owned());
        };
        if values[slot].is_some() {
            return Err(NOT_THE_SKETCH_FORM.to_owned());
        }
        let decoded = percent_decoded(value).ok_or_else(|| NOT_THE_SKETCH_FORM.to_owned())?;
        let text = String::from_utf8(decoded).map_err(|_| NOT_THE_SKETCH_FORM.to_owned())?;
        values[slot] = Some(text);
    }
    let [
        Some(name),
        Some(symbol),
        Some(from),
        Some(to),
        Some(legs),
        Some(version),
        x,
        y,
    ] = values
    else {
        return Err(NOT_THE_SKETCH_FORM.to_owned());
    };
    let place = match (x.as_deref(), y.as_deref()) {
        (None, None) | (Some(""), Some("")) => None,
        (Some(x), Some(y)) => {
            let (Some(x), Some(y)) = (
                super::loop_place::coordinate(x),
                super::loop_place::coordinate(y),
            ) else {
                return Err(format!(
                    "Each coordinate of its place is a whole number from 0 to {}.",
                    crate::store::loop_place::PLACE_MOST
                ));
            };
            Some((x, y))
        }
        _ => return Err(NOT_THE_SKETCH_FORM.to_owned()),
    };
    check_step_name(&name).map_err(|e| e.0)?;
    let Some(symbol) = Symbol::of(&symbol) else {
        return Err("The symbol is not process, decision or in_out.".to_owned());
    };
    if legs.len() > LEGS_FIELD_MOST {
        return Err("The legs are longer than 64 KiB.".to_owned());
    }
    let card = Card {
        symbol,
        from,
        to,
        legs: legs_of(&legs.replace("\r\n", "\n"))?,
    };
    card.check_step().map_err(|e| e.0)?;
    let version = version_of(version.as_bytes())?;
    Ok(SketchForm {
        name,
        card,
        version,
        place,
    })
}

/// **The grant, before the agent is resolved**, as a loop's save reads it:
/// none answers as an unknown agent, one without `operator` is 403, each
/// with one refusal record naming the drawn card's version.
async fn granted(
    store: &Store,
    session: &Session,
    id: &AgentId,
    sketch_id: &str,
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
            "only a person holding operator on the agent draws its objects",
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
        match store
            .audit_refusal(
                principal,
                Target::Sketch(sketch_id),
                SKETCH_REFUSED_ACTION,
                why,
            )
            .await
        {
            Ok(_) if status == StatusCode::NOT_FOUND => not_found(),
            Ok(_) => (status, why).into_response(),
            Err(e) => fault(e.context("the refusal could not be recorded")),
        },
    )
}

/// **A drawn card's save**, in an object save's order (the module's).
pub async fn save(
    store: Store,
    seams: &Seams,
    headers: HeaderMap,
    agent: String,
    body: Bytes,
) -> Response {
    if !is_agent_id(&agent) {
        return (
            StatusCode::BAD_REQUEST,
            "the agent asked for is not of its identity's shape",
        )
            .into_response();
    }
    let form = match parse_sketch(&body) {
        Ok(form) => form,
        Err(why) => return (StatusCode::BAD_REQUEST, why).into_response(),
    };
    let id: AgentId = match agent.parse() {
        Ok(id) => id,
        Err(e) => return fault(anyhow::Error::msg(e)),
    };
    let session = match session_of(&store, &seams.policy, &headers).await {
        Ok(session) => session,
        Err(answer) => return answer,
    };
    let sketch_id = match store.mint_key("dr").await {
        Ok(sketch_id) => sketch_id,
        Err(e) => return fault(e),
    };
    if let Err(answer) = granted(&store, &session, &id, &sketch_id).await {
        return answer;
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    match store.object_named(&id, &form.name).await {
        Ok(false) => {}
        Ok(true) => return (StatusCode::UNPROCESSABLE_ENTITY, NAME_IS_AN_OBJECT).into_response(),
        Err(e) => return fault(e),
    }
    // **From its first record to its outcome in a task the request cannot
    // cut, bounded until its COMMIT is sent** (Spec 2.13), as the loop's
    // save runs (the review of 2026-12-04): a closed tab leaves no first
    // record without its outcome.
    super::admin::step_four(&seams.policy, async move {
        let first = match store
            .sketch_save_first(&session.person_id, &sketch_id, &form.name, &form.card)
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let saved = store
            .save_sketch(
                session.session_id,
                &session.person_id,
                &id,
                form.version,
                &sketch_id,
                &form.name,
                &form.card,
                &first,
            )
            .await;
        match saved {
            Ok(SketchSaved::Saved(Saved::Done { .. })) => {
                if let Some((x, y)) = form.place {
                    placed_with(&store, &session, &id, &form.name, x, y).await;
                }
                (
                    StatusCode::SEE_OTHER,
                    [(
                        header::LOCATION,
                        format!("/agents/{agent}/loop?object={sketch_id}#board"),
                    )],
                )
                    .into_response()
            }
            Ok(SketchSaved::NameIsAnObject) => {
                let _ = store.audit_outcome(&first, false).await;
                (StatusCode::UNPROCESSABLE_ENTITY, NAME_IS_AN_OBJECT).into_response()
            }
            Ok(SketchSaved::Saved(other)) => landed_answer(&store, &agent, &first, Ok(other)).await,
            Err(e) => landed_answer(&store, &agent, &first, Err(e)).await,
        }
    })
    .await
}

/// **The place given with a card, written as a move** after the card
/// lands: its own `bp-` row, first record and outcome, the move's own write
/// re-checking the session and the grant. A move that fails is recorded
/// failed and leaves the card in its row; the card's answer stands.
async fn placed_with(store: &Store, session: &Session, id: &AgentId, name: &str, x: i32, y: i32) {
    let Ok(place_id) = store.mint_key("bp").await else {
        return;
    };
    let Ok(first) = store
        .place_first(&session.person_id, &place_id, name, x, y, false)
        .await
    else {
        return;
    };
    let placed = store
        .place(
            session.session_id,
            &session.person_id,
            id,
            &place_id,
            name,
            x,
            y,
            false,
            &first,
        )
        .await;
    let unknown = crate::store::commit::outcome_unknown(&placed);
    match placed {
        Ok(crate::store::loop_place::Placed::Done) => {}
        Ok(_) => {
            let _ = store.audit_outcome(&first, false).await;
        }
        Err(e) => {
            if !unknown {
                let _ = store.audit_outcome(&first, false).await;
            }
            tracing::warn!("a drawn card's place was not written: {e:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(pairs: &[(&str, &str)]) -> Vec<u8> {
        pairs
            .iter()
            .map(|(k, v)| {
                format!(
                    "{k}={}",
                    v.replace('\n', "%0A").replace(' ', "+").replace('|', "%7C")
                )
            })
            .collect::<Vec<_>>()
            .join("&")
            .into_bytes()
    }

    const LEGS: &str = "always | put | turn | decode | none\nalways | end | pass | end | none";

    fn whole() -> Vec<(&'static str, &'static str)> {
        vec![
            ("name", "put_turn"),
            ("symbol", "process"),
            ("from", "gate"),
            ("to", "decoder"),
            ("legs", LEGS),
            ("version", "0"),
        ]
    }

    /// **The form parses to a card with no Python**: the six fields each
    /// once; a missing, repeated or extra field, a bad name, an ask outside
    /// version 2's list, a leg without its five members or an end with a
    /// space at either end is refused. **A step stands on a name and a
    /// symbol alone** (the Planner's headless drive of 2026-12-08): its ends
    /// and its legs may be empty.
    ///
    /// Perturbation: check a drawn card as an object's card, and the step
    /// with no ends and no legs is refused.
    #[test]
    fn the_drawn_cards_form_parses_to_its_card() {
        let form = parse_sketch(&body(&whole())).unwrap();
        assert_eq!(form.name, "put_turn");
        assert_eq!(form.version, 0);
        assert_eq!(form.card.symbol, Symbol::Process);
        assert_eq!(
            (form.card.from.as_str(), form.card.to.as_str()),
            ("gate", "decoder")
        );
        let asks: Vec<&str> = form.card.legs.iter().map(|l| l.ask.as_str()).collect();
        assert_eq!(asks, ["decode", "end"]);

        let mut missing = whole();
        missing.pop();
        let mut repeated = whole();
        repeated.push(("name", "other"));
        let mut extra = whole();
        extra.push(("python", "def put_turn(board, text):"));
        for b in [missing, repeated, extra] {
            assert_eq!(parse_sketch(&body(&b)), Err(NOT_THE_SKETCH_FORM.to_owned()));
        }
        for (field, value) in [
            ("name", "test_put"),
            ("name", "Put"),
            ("symbol", "box"),
            ("legs", "always | put | turn | turn | none"),
            ("legs", "always | put | turn | decode"),
            ("from", " gate"),
            ("to", "decoder "),
        ] {
            let b: Vec<_> = whole()
                .into_iter()
                .map(|(k, v)| if k == field { (k, value) } else { (k, v) })
                .collect();
            assert!(parse_sketch(&body(&b)).is_err(), "{field}={value}");
        }
        let bare: Vec<_> = whole()
            .into_iter()
            .map(|(k, v)| match k {
                "from" | "to" | "legs" => (k, ""),
                _ => (k, v),
            })
            .collect();
        let step = parse_sketch(&body(&bare)).expect("a step on a name and a symbol");
        assert!(step.card.no_ends() && step.card.legs.is_empty());
        assert!(step.card.check().is_err(), "no object's card");
    }
}
