//! Rows the tests write: a person's open session, a saved loop and an
//! object's save, each through the store as a surface writes them; and the
//! rows of the old board's drawing, which nothing in the server writes any
//! more, laid as its writes laid them: a drawn card, a wire with its number,
//! a removal and a restore.

use crate::store::loop_object::{Card, Leg, NewObject, Symbol};
use crate::store::loop_text::{Saved, digest};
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

/// **A drawn card's next version**, at its name's head plus one; its row's
/// identity.
pub(crate) async fn draw(
    s: &Store,
    person: &str,
    agent: &AgentId,
    name: &str,
    card: &Card,
) -> String {
    let text = card.step_text().unwrap();
    sqlx::query_scalar(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         SELECT weaver_key('dr'), $1, $2, coalesce(max(version), 0) + 1, $3, $4, $5 \
         FROM loop_sketch WHERE agent_id = $1 AND name = $2 RETURNING sketch_id",
    )
    .bind(agent.as_str())
    .bind(name)
    .bind(&text)
    .bind(digest(&text))
    .bind(person)
    .fetch_one(&s.pool)
    .await
    .unwrap()
}

/// **A wire**, with the agent's highest number plus one; its row's identity.
pub(crate) async fn wire(
    s: &Store,
    person: &str,
    agent: &AgentId,
    from: &str,
    to: &str,
    label: Option<&str>,
) -> String {
    wire_replacing(s, person, agent, from, to, label, None).await
}

/// **A wire whose number names the one it replaced**, as a changed end left
/// it, the old wire's removal a row of its own ([`removal`]).
pub(crate) async fn wire_replacing(
    s: &Store,
    person: &str,
    agent: &AgentId,
    from: &str,
    to: &str,
    label: Option<&str>,
    replaced: Option<i32>,
) -> String {
    let mut tx = s.pool.begin().await.unwrap();
    let wire_id: String = sqlx::query_scalar(
        "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, label, saved_by) \
         VALUES (weaver_key('bw'), $1, $2, $3, $4, $5) RETURNING wire_id",
    )
    .bind(agent.as_str())
    .bind(from)
    .bind(to)
    .bind(label)
    .bind(person)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO loop_wire_number (wire_id, agent_id, number, replaced) \
         SELECT $1, $2, coalesce(max(number), 0) + 1, $3 FROM loop_wire_number \
         WHERE agent_id = $2",
    )
    .bind(&wire_id)
    .bind(agent.as_str())
    .bind(replaced)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    wire_id
}

/// **A removal, or the restore that an undo of it wrote**: `act` of a `step`
/// by its name or a `wire` by its row; the row's identity.
pub(crate) async fn removal(
    s: &Store,
    person: &str,
    agent: &AgentId,
    act: &str,
    kind: &str,
    target: &str,
) -> String {
    sqlx::query_scalar(
        "INSERT INTO loop_removal (removal_id, agent_id, kind, target, act, acted_by) \
         VALUES (weaver_key('br'), $1, $2, $3, $4, $5) RETURNING removal_id",
    )
    .bind(agent.as_str())
    .bind(kind)
    .bind(target)
    .bind(act)
    .bind(person)
    .fetch_one(&s.pool)
    .await
    .unwrap()
}
