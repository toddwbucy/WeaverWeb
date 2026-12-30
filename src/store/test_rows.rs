//! Rows the tests write through the store as a surface writes them: a
//! person's open session, a saved loop, an object's save, a drawn card, a
//! wire and a move.

use crate::store::loop_diagram::Acted;
use crate::store::loop_object::{Card, Leg, NewObject, Symbol};
use crate::store::loop_place::Placed;
use crate::store::loop_sketch::SketchSaved;
use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};

/// The open session of `person`, by its row.
pub(crate) async fn session_of(s: &Store, person: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT session_id FROM session WHERE person_id = $1 AND closed_at IS NULL \
         ORDER BY session_id DESC LIMIT 1",
    )
    .bind(person)
    .fetch_one(&s.pool)
    .await
    .expect("the person's session")
}

/// A save through the store, as the page's own write makes it.
pub(crate) async fn saved(s: &Store, person: &str, agent: &AgentId, read: i32, text: &str) {
    let loop_id = s.mint_key("lp").await.unwrap();
    let first = s.loop_save_first(person, &loop_id, text).await.unwrap();
    let session = session_of(s, person).await;
    let done = s
        .save_loop(session, person, agent, read, &loop_id, text, &first)
        .await
        .unwrap();
    assert!(matches!(done, Saved::Done { .. }), "{done:?}");
}

/// One save as a surface makes it: the identity minted, the first record
/// naming it, then the write.
pub(crate) async fn save(
    s: &Store,
    person: &str,
    agent: &AgentId,
    read: i32,
    object: &NewObject<'_>,
) -> (String, String, Saved) {
    let object_id = s.mint_key("ob").await.unwrap();
    let first = s
        .object_save_first(person, &object_id, object)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let saved = s
        .save_object(session, person, agent, read, &object_id, object, &first)
        .await
        .unwrap();
    if !matches!(saved, Saved::Done { .. }) {
        let _ = s.audit_outcome(&first, false).await;
    }
    (object_id, first, saved)
}

/// A noun no other test holds, so a search of the audit finds it only
/// where a write put it there.
pub(crate) const MARKED: &str = "noun-marked-5e2a";

/// A drawn card: a decode keeping `keeps`, then the end.
pub(crate) fn card(keeps: &str) -> Card {
    Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: vec![
            Leg {
                when: "always".into(),
                verb: "put".into(),
                noun: MARKED.into(),
                ask: "decode".into(),
                keeps: keeps.into(),
            },
            Leg {
                when: "always".into(),
                verb: "end".into(),
                noun: "pass".into(),
                ask: "end".into(),
                keeps: "none".into(),
            },
        ],
    }
}

/// One save as the surface makes it: the identity minted, the first record
/// naming it, then the write, its refusal's outcome recorded.
pub(crate) async fn draw(
    s: &Store,
    person: &str,
    agent: &AgentId,
    read: i32,
    name: &str,
    card: &Card,
) -> (String, String, SketchSaved) {
    let sketch_id = s.mint_key("dr").await.unwrap();
    let first = s
        .sketch_save_first(person, &sketch_id, name, card)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let saved = s
        .save_sketch(session, person, agent, read, &sketch_id, name, card, &first)
        .await
        .unwrap();
    if !matches!(saved, SketchSaved::Saved(Saved::Done { .. })) {
        let _ = s.audit_outcome(&first, false).await;
    }
    (sketch_id, first, saved)
}

/// One wire as the surface adds it: the identity minted, the first record,
/// then the write, a refusal's outcome recorded.
pub(crate) async fn wire(
    s: &Store,
    person: &str,
    agent: &AgentId,
    from: &str,
    to: &str,
    label: Option<&str>,
) -> (String, Acted) {
    let wire_id = s.mint_key("bw").await.unwrap();
    let first = s
        .wire_first(person, &wire_id, from, to, label, None)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let acted = s
        .add_wire(
            session, person, agent, &wire_id, from, to, label, None, &first,
        )
        .await
        .unwrap();
    if acted != Acted::Done {
        let _ = s.audit_outcome(&first, false).await;
    }
    (wire_id, acted)
}

/// One move as the surface makes it: the identity minted, the first record
/// naming it, then the write, its refusal's outcome recorded.
pub(crate) async fn move_to(
    s: &Store,
    person: &str,
    agent: &AgentId,
    name: &str,
    x: i32,
    y: i32,
) -> (String, Placed) {
    let place_id = s.mint_key("bp").await.unwrap();
    let first = s
        .place_first(person, &place_id, name, x, y, false)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let placed = s
        .place(session, person, agent, &place_id, name, x, y, false, &first)
        .await
        .unwrap();
    if placed != Placed::Done {
        let _ = s.audit_outcome(&first, false).await;
    }
    (first, placed)
}
