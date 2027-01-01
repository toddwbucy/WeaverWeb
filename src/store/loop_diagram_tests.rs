//! conforms: web-a-wire-joins-the-ends-its-kind-admits
//! conforms: web-every-wire-has-a-number-never-reused
//! conforms: web-a-removal-is-a-recorded-act-never-a-deletion
//!
//! The loop's drawing, read (Spec 6.3, migrations `0059`, `0060` and `0063`,
//! `src/store/loop_diagram.rs`): the wires that stand in their order with
//! their numbers, those whose ends stand, a removal that the reads honour
//! and an object's code survives, and every record never changed or removed.
//! Nothing in the server draws any more, so the rows are laid as the old
//! board's writes laid them (`store::test_rows`). Each test runs on a store
//! of its own with the verbs' rig: an admin, the agent `karl`, and `bea`
//! holding `operator` on it.

use crate::store::loop_diagram::{TURN_ENDS, TURN_IN, Wire};
use crate::store::loop_object::NewObject;
use crate::store::loop_text::Saved;
use crate::store::test_rows::{card, draw, removal, save, wire, wire_replacing};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// Each wire, as its ends and label.
fn ends(wires: Vec<Wire>) -> Vec<(String, String, Option<String>)> {
    wires.into_iter().map(|w| (w.from, w.to, w.label)).collect()
}

/// Each wire standing, as its number and the number it replaced.
async fn numbers_of(s: &Store, agent: &AgentId) -> Vec<(i32, Option<i32>)> {
    s.wires(agent)
        .await
        .unwrap()
        .into_iter()
        .map(|w| (w.number, w.replaced))
        .collect()
}

/// **A way out's label keeps its rule**: a letter or digit first, then
/// letters, digits, spaces, `_` and `-`, at most 32, by the check in the code
/// and by the table's own, which answer alike.
///
/// Perturbation: take one byte more in the code's check, and the two differ.
#[tokio::test]
async fn a_way_outs_label_keeps_its_rule_in_the_code_and_in_the_table() {
    use crate::store::loop_diagram::check_label;
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (longest, longer) = ("y".repeat(32), "y".repeat(33));
    for (label, good) in [
        ("yes", true),
        ("no room-left 2", true),
        (longest.as_str(), true),
        ("", false),
        (" yes", false),
        ("yes!", false),
        (longer.as_str(), false),
    ] {
        assert_eq!(check_label(label).is_ok(), good, "{label}");
        let laid = sqlx::query(
            "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, label, saved_by) \
             VALUES (weaver_key('bw'), $1, 'put_turn', $2, $3, $4)",
        )
        .bind(karl.as_str())
        .bind(TURN_ENDS)
        .bind(label)
        .bind(&o.bea)
        .execute(&s.pool)
        .await;
        assert_eq!(laid.is_ok(), good, "{label}: {laid:?}");
    }
}

/// **The wires are read in the order they were drawn, and a wire whose end
/// does not stand is left out**: a fixed piece's end always stands; a step's
/// stands while a drawn card or an object bears its name and no removal is
/// its latest act. A removed wire leaves both reads.
///
/// Perturbations: check a fixed piece's end as a step, and the wires of
/// `turn-in` and state are left out; let an end that is no step stand, and
/// the wire to `nothing_here` is read.
#[tokio::test]
async fn the_wires_whose_ends_stand_are_read_in_their_order() {
    use crate::store::loop_diagram::{DECODER, STATE, TEE};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, "put_turn", &card("none")).await;
    assert!(s.wires(&karl).await.unwrap().is_empty());
    let mut yes = String::new();
    for (from, to, label) in [
        (TURN_IN, "check_room", None),
        ("check_room", "put_turn", Some("yes")),
        ("check_room", TURN_ENDS, Some("no")),
        ("check_room", DECODER, None),
        (STATE, "check_room", None),
        (TEE, STATE, None),
        ("check_room", "nothing_here", None),
    ] {
        let id = wire(&s, &o.bea, &karl, from, to, label).await;
        if label == Some("yes") {
            yes = id;
        }
    }
    let of = |from: &str, to: &str, label: Option<&str>| {
        (from.to_owned(), to.to_owned(), label.map(str::to_owned))
    };
    let mut want = vec![
        of(TURN_IN, "check_room", None),
        of("check_room", "put_turn", Some("yes")),
        of("check_room", TURN_ENDS, Some("no")),
        of("check_room", DECODER, None),
        of(STATE, "check_room", None),
        of(TEE, STATE, None),
    ];
    assert_eq!(ends(s.wires_whose_ends_stand(&karl).await.unwrap()), want);
    want.push(of("check_room", "nothing_here", None));
    assert_eq!(ends(s.wires(&karl).await.unwrap()), want);

    // The step removed: its wire stands, and its end does not.
    removal(&s, &o.bea, &karl, "removed", "step", "put_turn").await;
    assert_eq!(ends(s.wires(&karl).await.unwrap()), want);
    let stands = ends(s.wires_whose_ends_stand(&karl).await.unwrap());
    assert!(!stands.contains(&want[1]), "{stands:?}");
    assert_eq!(stands.len(), 5);
    removal(&s, &o.bea, &karl, "restored", "step", "put_turn").await;
    let stands = ends(s.wires_whose_ends_stand(&karl).await.unwrap());
    assert!(stands.contains(&want[1]), "{stands:?}");

    removal(&s, &o.bea, &karl, "removed", "wire", &yes).await;
    want.remove(1);
    assert_eq!(ends(s.wires(&karl).await.unwrap()), want);
}

/// **A removed drawn card leaves the drawing, and a removed object's code
/// stays**: the drawn cards' read leaves out a step whose latest act is a
/// removal and takes it back once restored; a removed step an object bears
/// keeps its object; the drawn card's row stands throughout.
///
/// Perturbation: let the drawn cards' read ignore removals, and the removed
/// card stays.
#[tokio::test]
async fn a_removed_drawn_card_leaves_the_drawing_and_code_stays() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, "put_turn", &card("none")).await;
    draw(&s, &o.bea, &karl, "check_room", &card("none")).await;
    assert!(s.step_stands(&karl, "put_turn").await.unwrap());
    removal(&s, &o.bea, &karl, "removed", "step", "put_turn").await;
    let names: Vec<String> = s
        .sketch_heads(&karl)
        .await
        .unwrap()
        .into_iter()
        .map(|k| k.name)
        .collect();
    assert_eq!(names, ["check_room"]);
    assert_eq!(s.removed_steps(&karl).await.unwrap(), ["put_turn"]);
    assert!(!s.step_stands(&karl, "put_turn").await.unwrap());
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_sketch WHERE name = 'put_turn'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(rows, 1, "nothing deleted");

    removal(&s, &o.bea, &karl, "restored", "step", "put_turn").await;
    assert!(s.removed_steps(&karl).await.unwrap().is_empty(), "restored");
    assert!(s.step_stands(&karl, "put_turn").await.unwrap());
    assert_eq!(s.sketch_heads(&karl).await.unwrap().len(), 2);

    // An object's step removed: the object stands, its step does not.
    let kept = card("none");
    let object = NewObject {
        name: "check_room",
        card: &kept,
        python: "def check_room(board, text):\n    return None\n",
        test: "import check_room\n",
        prompt_sha256: None,
    };
    assert_eq!(
        save(&s, &o.bea, &karl, 0, &object).await.2,
        Saved::Done { version: 1 }
    );
    removal(&s, &o.bea, &karl, "removed", "step", "check_room").await;
    assert_eq!(s.object_heads(&karl).await.unwrap().len(), 1, "code stays");
    assert!(!s.step_stands(&karl, "check_room").await.unwrap());
}

/// **The drawing's records are never changed or removed**: an update, a
/// delete and a truncate of a wire, a removal or an undo are refused by the
/// schema.
///
/// Perturbation: let `0060`'s row trigger refuse a delete alone, and the
/// removal's update lands.
#[tokio::test]
async fn the_drawings_records_are_never_changed_or_removed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let w = wire(&s, &o.bea, &karl, TURN_IN, "put_turn", None).await;
    let gone = removal(&s, &o.bea, &karl, "removed", "wire", &w).await;
    let back = removal(&s, &o.bea, &karl, "restored", "wire", &w).await;
    sqlx::query(
        "INSERT INTO loop_undo (undo_id, agent_id, undone_kind, undone_id, wrote_kind, wrote_id, \
         undone_by) VALUES (weaver_key('bu'), $1, 'removal', $2, 'removal', $3, $4)",
    )
    .bind(karl.as_str())
    .bind(&gone)
    .bind(&back)
    .bind(&o.bea)
    .execute(&s.pool)
    .await
    .unwrap();
    for statement in [
        "UPDATE loop_wire SET label = 'x'",
        "DELETE FROM loop_wire",
        // With its numbers (`0063`), which name its rows: a truncate of
        // the wires alone is refused first by that reference.
        "TRUNCATE loop_wire, loop_wire_number",
        "UPDATE loop_removal SET act = 'restored'",
        "DELETE FROM loop_removal",
        "TRUNCATE loop_removal",
        "UPDATE loop_undo SET wrote_kind = NULL, wrote_id = NULL",
        "DELETE FROM loop_undo",
        "TRUNCATE loop_undo",
    ] {
        let refused = sqlx::query(statement)
            .execute(&s.pool)
            .await
            .expect_err(statement);
        assert!(refused.to_string().contains("append-only"), "{refused}");
    }
}

/// **Every wire has a number, never changed and never reused** (Spec 6.3,
/// the board as the harness, child 3): a wire reads back with its number and
/// the one it replaced; a removed wire keeps its number and is undrawn, and a
/// restored one comes back with it; no second wire of the agent takes a
/// number that stands, a removed wire's among them; the numbers' table
/// refuses an update, a delete and a truncate.
///
/// Perturbations: read no replaced number, and the changed end names no
/// wire; drop the table's uniqueness, and the second wire takes the number.
#[tokio::test]
async fn every_wire_has_a_number_never_reused() {
    use crate::store::loop_diagram::DECODER;
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let w1 = wire(&s, &o.bea, &karl, TURN_IN, "check_room", None).await;
    let w2 = wire(&s, &o.bea, &karl, "check_room", "put_turn", None).await;
    let w3 = wire(&s, &o.bea, &karl, "put_turn", TURN_ENDS, None).await;
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (3, None)]
    );
    removal(&s, &o.bea, &karl, "removed", "wire", &w2).await;
    assert_eq!(numbers_of(&s, &karl).await, [(1, None), (3, None)]);
    removal(&s, &o.bea, &karl, "restored", "wire", &w2).await;
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (3, None)],
        "the same wire comes back with its number"
    );
    // A changed end, as the board wrote one.
    removal(&s, &o.bea, &karl, "removed", "wire", &w3).await;
    wire_replacing(&s, &o.bea, &karl, "put_turn", DECODER, None, Some(3)).await;
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (4, Some(3))]
    );

    // **A removed wire's number is taken still.**
    let mut tx = s.pool.begin().await.unwrap();
    let id: String = sqlx::query_scalar(
        "INSERT INTO loop_wire (wire_id, agent_id, from_end, to_end, saved_by) \
         VALUES (weaver_key('bw'), $1, 'check_room', 'state', $2) RETURNING wire_id",
    )
    .bind(karl.as_str())
    .bind(&o.bea)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let refused =
        sqlx::query("INSERT INTO loop_wire_number (wire_id, agent_id, number) VALUES ($1, $2, 3)")
            .bind(&id)
            .bind(karl.as_str())
            .execute(&mut *tx)
            .await
            .expect_err("a number that a removed wire holds");
    assert!(
        refused
            .to_string()
            .contains("loop_wire_number_once_per_agent"),
        "{refused}"
    );
    drop(tx);

    for refused in [
        "UPDATE loop_wire_number SET number = 9 WHERE wire_id = $1",
        "DELETE FROM loop_wire_number WHERE wire_id = $1",
    ] {
        let e = sqlx::query(refused)
            .bind(&w1)
            .execute(&s.pool)
            .await
            .expect_err(refused);
        assert!(e.to_string().contains("append-only"), "{e}");
    }
    let e = sqlx::query("TRUNCATE loop_wire_number")
        .execute(&s.pool)
        .await
        .expect_err("truncate");
    assert!(e.to_string().contains("append-only"), "{e}");
}

/// **Each pair of ends is admitted as its one kind or refused** (Spec 6.3,
/// the board as the harness, child 3): a flow between two steps and the
/// gate's two ends, never turn in straight to turn ends; a call from a
/// step to the decoder's port; a write from a step to state and a read
/// back; the tee's wire to state; nothing else, and no wire to itself. Each
/// refusal says its sentence. A from-end is a step, `turn-in`, `tee` or
/// `state` and a to-end a step, `turn-ends`, `spu.decoder` or `state`, as
/// the table admits them.
///
/// Perturbations: let a call start at turn in, or a flow run from turn in
/// to turn ends, and its pair is admitted.
#[test]
fn each_pair_of_ends_is_its_one_kind_or_refused() {
    use crate::store::loop_diagram::{
        CALL_FROM_A_STEP, DECODER, READ_TO_A_STEP, STATE, TEE, TEE_TO_STATE, WIRE_PAST_EVERY_STEP,
        WIRE_TO_ITSELF, WRITE_FROM_A_STEP, WireKind, kind_of,
    };
    let step = |end: &str| end == "check_room" || end == "put_turn";
    for from in ["check_room", "put_turn", TURN_IN, TEE, STATE] {
        for to in ["check_room", "put_turn", TURN_ENDS, DECODER, STATE] {
            let want = if from == to {
                None
            } else if (step(from) || from == TURN_IN)
                && (step(to) || to == TURN_ENDS)
                && !(from == TURN_IN && to == TURN_ENDS)
            {
                Some(WireKind::Flow)
            } else if step(from) && to == DECODER {
                Some(WireKind::Call)
            } else if step(from) && to == STATE {
                Some(WireKind::Write)
            } else if from == STATE && step(to) {
                Some(WireKind::Read)
            } else if from == TEE && to == STATE {
                Some(WireKind::Keeps)
            } else {
                None
            };
            assert_eq!(kind_of(from, to).ok(), want, "{from} to {to}");
        }
    }
    for (from, to, said) in [
        (TURN_IN, DECODER, CALL_FROM_A_STEP),
        (TEE, "check_room", TEE_TO_STATE),
        (TURN_IN, STATE, WRITE_FROM_A_STEP),
        (STATE, TURN_ENDS, READ_TO_A_STEP),
        (TURN_IN, TURN_ENDS, WIRE_PAST_EVERY_STEP),
        ("put_turn", "put_turn", WIRE_TO_ITSELF),
    ] {
        assert_eq!(kind_of(from, to), Err(said.to_owned()), "{from} to {to}");
    }
}
