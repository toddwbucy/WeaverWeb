//! The drawn cards, read (Spec 6.3, migration `0049`,
//! `src/store/loop_sketch.rs`): each name's latest version with its card, its
//! digest and its author, a name an object bears left out, and a version
//! never changed or removed. Nothing in the server draws a card any more, so
//! the rows are laid as the old board's save laid them
//! (`store::test_rows::draw`). Each test runs on a store of its own with the
//! verbs' rig: an admin, the agent `karl`, and `bea` holding `operator` on
//! it. No name is a real one.

use crate::store::AgentId;
use crate::store::loop_object::NewObject;
use crate::store::loop_text::{Saved, digest};
use crate::store::test_rows::save as save_object;
use crate::store::test_rows::{card, draw};
use crate::verbs_tests::operated;

/// **Each name is read at its latest version**, by name, with its card, its
/// digest and its author's name.
///
/// Perturbation: read the earliest version, and `put_turn` reads back with
/// the card it had first.
#[tokio::test]
async fn a_drawn_card_reads_back_at_its_head() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty());
    draw(&s, &o.bea, &karl, "put_turn", &card("none")).await;
    let kept = card("the turn's text");
    let two = draw(&s, &o.bea, &karl, "put_turn", &kept).await;
    draw(&s, &o.bea, &karl, "check_room", &card("none")).await;

    let heads = s.sketch_heads(&karl).await.unwrap();
    let names: Vec<(&str, i32)> = heads.iter().map(|h| (h.name.as_str(), h.version)).collect();
    assert_eq!(names, vec![("check_room", 1), ("put_turn", 2)]);
    let head = &heads[1];
    assert_eq!(head.sketch_id, two);
    assert_eq!(head.card, kept);
    assert_eq!(head.card_sha256, digest(&kept.text().unwrap()));
    assert_eq!(head.saved_by, "bea");
}

/// **A drawn card stands until an object of its name is saved**: the read
/// leaves the name out once an object version bears it, its row kept.
///
/// Perturbation: read every name, and `put_turn` is a drawn card still.
#[tokio::test]
async fn a_drawn_card_gives_way_to_an_object_of_its_name() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let drawn = card("none");
    draw(&s, &o.bea, &karl, "put_turn", &drawn).await;
    assert_eq!(s.sketch_heads(&karl).await.unwrap().len(), 1);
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
    let id = draw(&s, &o.bea, &karl, "put_turn", &card("none")).await;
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
