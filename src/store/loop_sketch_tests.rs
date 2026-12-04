//! A drawn card, versioned before any Python exists (Spec 6.3, migration
//! `0049`, `src/store/loop_sketch.rs`; act J3, child 1): a save at its
//! name's head and against a stale one, the board's read leaving out a
//! name an object bears and the save refusing it, the audit holding the
//! name, the digest and the byte count and never the card's text, a
//! version never changed or removed, and the authority re-checked inside
//! the write. Each test runs on a store of its own with the verbs' rig: an
//! admin, the agent `karl`, and `bea` holding `operator` on it. No name is
//! a real one.

use crate::host;
use crate::store::loop_object::{Card, Leg, NewObject, Symbol};
use crate::store::loop_object_tests::{save as save_object, session_of};
use crate::store::loop_sketch::SketchSaved;
use crate::store::loop_text::{Saved, digest};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// A noun no other test holds, so a search of the audit finds it only
/// where a write put it there.
const MARKED: &str = "noun-marked-5e2a";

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

fn done(saved: &SketchSaved) -> Option<i32> {
    match saved {
        SketchSaved::Saved(Saved::Done { version }) => Some(*version),
        _ => None,
    }
}

/// **A drawn card lands at its name's head plus one, and reads back** with
/// its card, its digest and its author's name; the board's read holds each
/// name's latest version, by name. A save naming the version the next save
/// replaced, or one past the head, saves nothing. The audit names the
/// version and holds no text of the card.
///
/// Perturbation: drop the head check from the insert, and a save naming a
/// version past the head lands.
#[tokio::test]
async fn a_drawn_card_lands_at_its_head_and_reads_back() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
    let (_, _, saved) = draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    assert_eq!(done(&saved), Some(1));
    let kept = card("the turn's text");
    let (two, first, saved) = draw(&s, &o.bea, &karl, 1, "put_turn", &kept).await;
    assert_eq!(done(&saved), Some(2));
    let mut room = card("none");
    room.legs.truncate(1);
    room.legs[0].ask = "fullness".into();
    let (_, _, saved) = draw(&s, &o.bea, &karl, 0, "check_room", &room).await;
    assert_eq!(
        done(&saved),
        Some(1),
        "another name's versions count from 1"
    );

    for read in [1, 5] {
        let (_, _, saved) = draw(&s, &o.bea, &karl, read, "put_turn", &card("x")).await;
        assert!(
            matches!(saved, SketchSaved::Saved(Saved::Stale)),
            "read {read}: {saved:?}"
        );
    }
    let heads = s.sketch_heads(&karl).await.unwrap();
    let names: Vec<(&str, i32)> = heads.iter().map(|h| (h.name.as_str(), h.version)).collect();
    assert_eq!(names, vec![("check_room", 1), ("put_turn", 2)]);
    let head = &heads[1];
    assert_eq!(head.sketch_id, two);
    assert_eq!(head.card, kept);
    assert_eq!(head.card_sha256, digest(&kept.text().unwrap()));
    assert_eq!(head.saved_by, "bea");

    let (kind, target, action): (String, String, String) =
        sqlx::query_as("SELECT target_kind, target_id, action FROM audit WHERE audit_id = $1")
            .bind(&first)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!((kind.as_str(), target.as_str()), ("sketch", two.as_str()));
    let text = kept.text().unwrap();
    assert_eq!(
        action,
        crate::store::loop_sketch::action("put_turn", &head.card_sha256, text.len())
    );
    let outcome: Option<String> =
        sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
            .bind(&first)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(outcome.as_deref(), Some("ok"));
    let marked: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action LIKE '%' || $1 || '%' \
         OR coalesce(refusal, '') LIKE '%' || $1 || '%'",
    )
    .bind(MARKED)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(marked, 0, "no text of a card enters the audit");
}

/// **A drawn card stands until an object of its name is saved**: the
/// board's read leaves the name out once an object version bears it, and a
/// save of a card under that name is refused, its first record failed.
///
/// Perturbation: drop the object check from the save, and the card lands
/// under the object's name.
#[tokio::test]
async fn a_drawn_card_gives_way_to_an_object_of_its_name() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let drawn = card("none");
    let (_, _, saved) = draw(&s, &o.bea, &karl, 0, "put_turn", &drawn).await;
    assert_eq!(done(&saved), Some(1));
    assert!(!s.object_named(&karl, "put_turn").await.unwrap());
    let object = NewObject {
        name: "put_turn",
        card: &drawn,
        python: "def put_turn(board, text):\n    board.turn([])\n",
        test: "import put_turn\n",
        prompt_sha256: None,
    };
    assert_eq!(
        save_object(&s, &o.bea, &karl, 0, &object).await.2,
        Saved::Done { version: 1 }
    );
    assert!(s.object_named(&karl, "put_turn").await.unwrap());
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
    let (_, first, saved) = draw(&s, &o.bea, &karl, 1, "put_turn", &card("x")).await;
    assert!(matches!(saved, SketchSaved::NameIsAnObject), "{saved:?}");
    let outcome: Option<String> =
        sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
            .bind(&first)
            .fetch_optional(&s.pool)
            .await
            .unwrap()
            .flatten();
    assert_eq!(outcome.as_deref(), Some("failed"));
    let versions: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM loop_sketch WHERE agent_id = $1 AND name = 'put_turn'",
    )
    .bind(karl.as_str())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(versions, 1);
}

/// **A version is never changed or removed, and its digest is its card's**:
/// an update, a delete and a truncate are refused by the schema, and a row
/// whose digest is not its card's is refused.
///
/// Perturbation: drop `0049`'s row trigger, and the update lands.
#[tokio::test]
async fn a_drawn_card_is_never_changed_or_removed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (id, _, _) = draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    for statement in [
        "UPDATE loop_sketch SET version = 9 WHERE sketch_id = $1",
        "DELETE FROM loop_sketch WHERE sketch_id = $1",
    ] {
        let refused = sqlx::query(statement)
            .bind(&id)
            .execute(&s.pool)
            .await
            .expect_err(statement);
        assert!(refused.to_string().contains("append-only"), "{refused}");
    }
    let refused = sqlx::query("TRUNCATE loop_sketch")
        .execute(&s.pool)
        .await
        .expect_err("truncate");
    assert!(refused.to_string().contains("append-only"), "{refused}");
    let refused = sqlx::query(
        "INSERT INTO loop_sketch (sketch_id, agent_id, name, version, card, card_sha256, saved_by) \
         VALUES ('dr-00000000000000ff', $1, 'other', 1, 'symbol process\n', $2, $3)",
    )
    .bind(karl.as_str())
    .bind(digest("another card\n"))
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .expect_err("a digest not the card's");
    assert!(
        refused.to_string().contains("loop_sketch_card_digest"),
        "{refused}"
    );
}

/// **The authority is re-checked inside the write**: once the person's
/// `operator` grant is removed, a save made with a first record already
/// written lands nothing.
#[tokio::test]
async fn a_drawn_cards_save_rechecks_the_operator_grant() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let drawn = card("none");
    let sketch_id = s.mint_key("dr").await.unwrap();
    let first = s
        .sketch_save_first(&o.bea, &sketch_id, "put_turn", &drawn)
        .await
        .unwrap();
    let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    let session = session_of(&s, &o.bea).await;
    let saved = s
        .save_sketch(
            session, &o.bea, &karl, 0, &sketch_id, "put_turn", &drawn, &first,
        )
        .await
        .unwrap();
    assert!(
        matches!(saved, SketchSaved::Saved(Saved::AuthorityGone)),
        "{saved:?}"
    );
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
}
