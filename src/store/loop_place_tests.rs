//! Where an object stands on the board (Spec 6.3, migration `0050`,
//! `src/store/loop_place.rs`; act J3, child 2): a move kept and the latest
//! standing, a name nothing on the board bears refused, the audit naming
//! the name and the place, a move never changed or removed and its
//! coordinates bounded by the schema, and the authority re-checked inside
//! the write. Each test runs on a store of its own with the verbs' rig: an
//! admin, the agent `karl`, and `bea` holding `operator` on it.

use crate::host;
use crate::store::loop_object_tests::session_of;
use crate::store::loop_place::{Place, Placed, action};
use crate::store::loop_sketch_tests::{card, draw};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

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

/// **A move is kept and the latest stands**: each name's latest place is
/// read, by name; a move of a name no object or drawn card bears is
/// refused, its first record failed; the audit names the name and the
/// place, its outcome `ok`. **The latest is the last appended, not the
/// latest time** (the review of 2026-12-04): a row whose time stands ahead
/// of a later move's, as a step of the clock back leaves it, gives way to
/// that move.
///
/// Perturbations: read the earliest move, and the board stands the name at
/// its first place; read by the time, and the row ahead of the clock
/// stands over the later move.
#[tokio::test]
async fn a_move_is_kept_and_the_latest_stands() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    assert!(s.places(&karl).await.unwrap().is_empty());
    assert!(s.on_board(&karl, "put_turn").await.unwrap());
    assert!(!s.on_board(&karl, "nothing_here").await.unwrap());

    assert_eq!(
        move_to(&s, &o.bea, &karl, "put_turn", 100, 200).await.1,
        Placed::Done
    );
    let (first, placed) = move_to(&s, &o.bea, &karl, "put_turn", 300, 400).await;
    assert_eq!(placed, Placed::Done);
    assert_eq!(
        move_to(&s, &o.bea, &karl, "check_room", 0, 8000).await.1,
        Placed::Done
    );
    assert_eq!(
        s.places(&karl).await.unwrap(),
        vec![
            Place {
                name: "check_room".into(),
                x: 0,
                y: 8000
            },
            Place {
                name: "put_turn".into(),
                x: 300,
                y: 400
            },
        ]
    );
    let said: String = sqlx::query_scalar("SELECT action FROM audit WHERE audit_id = $1")
        .bind(&first)
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(said, action("put_turn", 300, 400));
    let outcome: Option<String> =
        sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
            .bind(&first)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(outcome.as_deref(), Some("ok"));

    let (first, placed) = move_to(&s, &o.bea, &karl, "nothing_here", 5, 5).await;
    assert_eq!(placed, Placed::NotOnBoard);
    let outcome: Option<String> =
        sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
            .bind(&first)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(outcome.as_deref(), Some("failed"));
    assert_eq!(s.places(&karl).await.unwrap().len(), 2);

    sqlx::query(
        "INSERT INTO loop_place (place_id, agent_id, name, x, y, placed_by, placed_at) \
         VALUES ($1, $2, 'put_turn', 1, 1, $3, clock_timestamp() + interval '1 day')",
    )
    .bind(s.mint_key("bp").await.unwrap())
    .bind(karl.as_str())
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        move_to(&s, &o.bea, &karl, "put_turn", 500, 600).await.1,
        Placed::Done
    );
    let put = s.places(&karl).await.unwrap();
    let put = put.iter().find(|p| p.name == "put_turn").unwrap();
    assert_eq!((put.x, put.y), (500, 600), "the last appended stands");
}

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
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    move_to(&s, &o.bea, &karl, "put_turn", 10, 20).await;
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

/// **The authority is re-checked inside the write**: once the person's
/// `operator` grant is removed, a move made with a first record already
/// written lands nothing.
///
/// Perturbation: skip the re-check, and the move lands after the grant is
/// removed.
#[tokio::test]
async fn a_move_rechecks_the_operator_grant() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let place_id = s.mint_key("bp").await.unwrap();
    let first = s
        .place_first(&o.bea, &place_id, "put_turn", 1, 2, false)
        .await
        .unwrap();
    let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    let session = session_of(&s, &o.bea).await;
    let placed = s
        .place(
            session, &o.bea, &karl, &place_id, "put_turn", 1, 2, false, &first,
        )
        .await
        .unwrap();
    assert_eq!(placed, Placed::AuthorityGone);
    assert!(s.places(&karl).await.unwrap().is_empty());
}
