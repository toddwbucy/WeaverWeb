//! Where a card stood on the old Loop page's board (Spec 6.3, migration
//! `0050`): its table keeps every move, never changed or removed, each within
//! the board. Nothing in the server writes or reads a move any more.

use crate::store::AgentId;
use crate::verbs_tests::operated;

/// **A move is never changed or removed, and its place is bounded**: an
/// update, a delete and a truncate are refused by the schema, and a
/// coordinate past 8000 or under 0 is refused.
///
/// Perturbation: let `0050`'s row trigger refuse a delete alone, and the
/// update lands.
#[tokio::test]
async fn a_move_is_never_changed_or_removed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    sqlx::query(
        "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by) \
         VALUES (weaver_key('bp'), $1, 'put_turn', 10, 20, $2)",
    )
    .bind(karl.as_str())
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .unwrap();
    for statement in [
        "UPDATE loop_place SET x = 9",
        "DELETE FROM loop_place",
        "TRUNCATE loop_place",
    ] {
        let refused = sqlx::query(statement)
            .execute(&s.pool)
            .await
            .expect_err(statement);
        assert!(refused.to_string().contains("append-only"), "{refused}");
    }
    for (x, y) in [(8001, 0), (0, -1)] {
        let refused = sqlx::query(
            "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by) \
             VALUES ('bp-00000000000000ff', $1, 'put_turn', $2, $3, $4)",
        )
        .bind(karl.as_str())
        .bind(x)
        .bind(y)
        .bind(&o.bea)
        .execute(&s.pool)
        .await
        .expect_err("a place off the board");
        assert!(refused.to_string().contains("loop_place_"), "{refused}");
    }
}
