//! conforms: web-a-move-on-the-board-is-a-place-the-layout-takes
//! conforms: web-a-fixture-is-moved-as-a-step-is
//!
//! **A move on the Loop page's board** (Spec 6.3; act J3, child 2): `POST
//! /agents/{agent}/loop/place` stores the place a person holding
//! `operator` gave an object or a drawn card, by its name, the centre of
//! its symbol in the board's units. The board's script sends it through
//! htmx at a drag's release. It stands beside the loop's own routes
//! whatever Claude Code's switch. Its order is a save's:
//! 1. the agent's identity and the form parsed, the name by an object's
//!    rule, or a fixture's word one of [`FIXTURES`] (child 8 of the board
//!    as the agent's business process: a fixture is moved as a step is,
//!    its place layout alone), and each coordinate a whole number from 0
//!    to [`PLACE_MOST`], with no record (400);
//! 2. the session;
//! 3. the grant on the agent, as a loop's save reads it: none answers as an
//!    unknown agent (404), one without `operator` is 403, each one refusal
//!    record, before the agent is resolved;
//! 4. the agent resolved (404);
//! 5. a name no object or drawn card of the agent bears refused, 422 with
//!    no record;
//! 6. the move, its first record naming the name and the coordinates, its
//!    `ok` outcome committed with it (authority gone 403, the name gone
//!    422); then 204 to htmx, which redraws the board itself, and 303 to the
//!    board to any other client.

use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};

use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::identity::is_agent_id;
use crate::store::loop_object::check_name;
use crate::store::loop_place::{FIXTURES, PLACE_MOST, Placed};
use crate::store::{AgentId, Store};
use crate::surfaces::admin::fault;
use crate::surfaces::cycle_loop::percent_decoded;
use crate::surfaces::gate::Session;
use crate::surfaces::reading::{Seams, not_found, session_of};

/// The path a move is sent to.
pub const PLACE_PATH: &str = "/agents/{agent}/loop/place";

/// The form's refusal: not exactly its three fields, each once.
pub const NOT_THE_PLACE_FORM: &str =
    "The form names the object's name, or a fixture's, and its place's two coordinates, each once.";

/// A fixture's move refused for a word no fixture bears.
pub const NOT_A_FIXTURE: &str = "No fixture of the platform bears that word.";

/// A move refused for a name nothing on the board bears.
pub const NOT_ON_BOARD: &str =
    "No object or drawn card of this agent bears that name. Nothing was placed.";

/// A move refused before the name is resolved.
pub const PLACE_REFUSED_ACTION: &str = "board place";

/// **The move's form, parsed and checked with no record.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceForm {
    pub name: String,
    pub x: i32,
    pub y: i32,
    /// **A fixture's move**: the form named `fixture`, not `name`.
    pub fixture: bool,
}

/// One coordinate: a whole number of decimal digits alone, 0 to
/// [`PLACE_MOST`].
pub(crate) fn coordinate(text: &str) -> Option<i32> {
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: i32 = text.parse().ok()?;
    (n <= PLACE_MOST).then_some(n)
}

/// **The move's form, parsed with no record**: `name` or `fixture`, `x`
/// and `y`, each once and no other, each value UTF-8; the name by an
/// object's rule, a fixture's word one of [`FIXTURES`], and each coordinate
/// a whole number from 0 to [`PLACE_MOST`].
pub fn parse_place(body: &[u8]) -> Result<PlaceForm, String> {
    const FIELDS: [&[u8]; 4] = [b"name", b"x", b"y", b"fixture"];
    let mut values: [Option<String>; 4] = Default::default();
    for pair in body.split(|b| *b == b'&').filter(|p| !p.is_empty()) {
        let (name, value) = match pair.iter().position(|b| *b == b'=') {
            Some(at) => (&pair[..at], &pair[at + 1..]),
            None => (pair, &pair[pair.len()..]),
        };
        let Some(slot) = FIELDS.iter().position(|f| *f == name) else {
            return Err(NOT_THE_PLACE_FORM.to_owned());
        };
        if values[slot].is_some() {
            return Err(NOT_THE_PLACE_FORM.to_owned());
        }
        let decoded = percent_decoded(value).ok_or_else(|| NOT_THE_PLACE_FORM.to_owned())?;
        let text = String::from_utf8(decoded).map_err(|_| NOT_THE_PLACE_FORM.to_owned())?;
        values[slot] = Some(text);
    }
    let (name, x, y, fixture) = match values {
        [Some(name), Some(x), Some(y), None] => (name, x, y, false),
        [None, Some(x), Some(y), Some(word)] => (word, x, y, true),
        _ => return Err(NOT_THE_PLACE_FORM.to_owned()),
    };
    if fixture {
        if !FIXTURES.contains(&name.as_str()) {
            return Err(NOT_A_FIXTURE.to_owned());
        }
    } else {
        check_name(&name).map_err(|e| e.0)?;
    }
    let (Some(x), Some(y)) = (coordinate(&x), coordinate(&y)) else {
        return Err(format!(
            "Each coordinate is a whole number from 0 to {PLACE_MOST}."
        ));
    };
    Ok(PlaceForm {
        name,
        x,
        y,
        fixture,
    })
}

/// **The grant, before the agent is resolved**, as a loop's save reads it.
async fn granted(
    store: &Store,
    session: &Session,
    id: &AgentId,
    place_id: &str,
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
            "only a person holding operator on the agent places its objects",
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
                Target::Place(place_id),
                PLACE_REFUSED_ACTION,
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

/// **A move**, in a save's order (the module's).
pub async fn place(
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
    let form = match parse_place(&body) {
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
    let place_id = match store.mint_key("bp").await {
        Ok(place_id) => place_id,
        Err(e) => return fault(e),
    };
    if let Err(answer) = granted(&store, &session, &id, &place_id).await {
        return answer;
    }
    match store.agent(&id).await {
        Ok(Some(_)) => {}
        Ok(None) => return not_found(),
        Err(e) => return fault(e),
    }
    match if form.fixture {
        Ok(true)
    } else {
        store.on_board(&id, &form.name).await
    } {
        Ok(true) => {}
        Ok(false) => return (StatusCode::UNPROCESSABLE_ENTITY, NOT_ON_BOARD).into_response(),
        Err(e) => return fault(e),
    }
    let htmx = headers.get("hx-request").is_some_and(|v| v == "true");
    // **From its first record to its outcome in a task the request cannot
    // cut, bounded until its COMMIT is sent** (Spec 2.13), as the loop's
    // save runs (the review of 2026-12-04): a closed tab leaves no first
    // record without its outcome.
    super::admin::step_four(&seams.policy, async move {
        let first = match store
            .place_first(
                &session.person_id,
                &place_id,
                &form.name,
                form.x,
                form.y,
                form.fixture,
            )
            .await
        {
            Ok(first) => first,
            Err(e) => return fault(e.context("the first record could not be written")),
        };
        let placed = store
            .place(
                session.session_id,
                &session.person_id,
                &id,
                &place_id,
                &form.name,
                form.x,
                form.y,
                form.fixture,
                &first,
            )
            .await;
        let unknown = crate::store::commit::outcome_unknown(&placed);
        match placed {
            Ok(Placed::Done) if htmx => StatusCode::NO_CONTENT.into_response(),
            Ok(Placed::Done) => (
                StatusCode::SEE_OTHER,
                [(
                    header::LOCATION,
                    format!("{}#board", super::loop_grid::board_href(&agent)),
                )],
            )
                .into_response(),
            Ok(Placed::AuthorityGone) => {
                let _ = store.audit_outcome(&first, false).await;
                (
                    StatusCode::FORBIDDEN,
                    "your session or your operator grant ended before the move",
                )
                    .into_response()
            }
            Ok(Placed::NotOnBoard) => {
                let _ = store.audit_outcome(&first, false).await;
                (StatusCode::UNPROCESSABLE_ENTITY, NOT_ON_BOARD).into_response()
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

#[cfg(test)]
mod tests {
    use super::*;

    /// **The move's form parses to a name and a place**: the three fields
    /// each once; a missing, repeated or extra field, a bad name, or a
    /// coordinate that is not a whole number from 0 to the most is refused.
    #[test]
    fn the_moves_form_parses_to_a_name_and_a_place() {
        assert_eq!(
            parse_place(b"name=put_turn&x=320&y=0"),
            Ok(PlaceForm {
                name: "put_turn".to_owned(),
                x: 320,
                y: 0,
                fixture: false,
            })
        );
        // **A fixture's move** names its word under `fixture`, never with a
        // name beside it, and only a fixed piece's word.
        assert_eq!(
            parse_place(b"fixture=spu&x=900&y=80"),
            Ok(PlaceForm {
                name: "spu".to_owned(),
                x: 900,
                y: 80,
                fixture: true,
            })
        );
        // **The board as the harness retires five words** (Spec 6.3): a
        // move naming the harness or an old connector is refused, its
        // stored places kept in the record unread. Perturbation: admit the
        // nine words again, and the harness's move is taken.
        for retired in ["harness", "residency", "decoder", "classify", "ste100"] {
            assert_eq!(
                parse_place(format!("fixture={retired}&x=900&y=80").as_bytes()),
                Err(NOT_A_FIXTURE.to_owned()),
                "{retired}"
            );
        }
        assert_eq!(
            parse_place(b"fixture=put_turn&x=1&y=2"),
            Err(NOT_A_FIXTURE.to_owned())
        );
        assert_eq!(
            parse_place(b"name=gate&fixture=gate&x=1&y=2"),
            Err(NOT_THE_PLACE_FORM.to_owned())
        );
        assert_eq!(
            parse_place(b"name=put_turn&x=8000&y=8000").map(|f| (f.x, f.y)),
            Ok((8000, 8000))
        );
        for body in [
            &b"name=put_turn&x=1"[..],
            b"name=put_turn&x=1&y=2&x=3",
            b"name=put_turn&x=1&y=2&z=3",
        ] {
            assert_eq!(parse_place(body), Err(NOT_THE_PLACE_FORM.to_owned()));
        }
        for body in [
            &b"name=Put&x=1&y=2"[..],
            b"name=put_turn&x=-1&y=2",
            b"name=put_turn&x=8001&y=2",
            b"name=put_turn&x=1.5&y=2",
            b"name=put_turn&x=&y=2",
            b"name=put_turn&x=%2B1&y=2",
            b"name=put_turn&x=99999&y=2",
        ] {
            assert!(
                parse_place(body).is_err(),
                "{}",
                String::from_utf8_lossy(body)
            );
        }
    }
}
