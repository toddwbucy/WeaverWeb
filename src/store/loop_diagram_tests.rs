//! conforms: web-a-wire-joins-the-ends-its-kind-admits
//! conforms: web-every-wire-has-a-number-never-reused
//! conforms: web-a-removal-is-a-recorded-act-never-a-deletion
//! conforms: web-an-undo-reverses-the-persons-own-last-act
//!
//! The loop's drawing as records (Spec 6.3, migrations `0059` and `0060`,
//! `src/store/loop_diagram.rs`; the board as the agent's business process,
//! child 3): a wire kept between two standing ends, a removal a recorded
//! act that a drawn card's read honours and an object's code survives, an
//! undo reversing the person's own last act and walking back, every record
//! never changed or removed, and the authority re-checked inside each
//! write. Each test runs on a store of its own with the verbs' rig: an
//! admin, the agent `karl`, and `bea` holding `operator` on it.

use crate::host;
use crate::store::loop_diagram::{Acted, Kind, TURN_ENDS, TURN_IN, Undone};
use crate::store::loop_object::NewObject;
use crate::store::loop_text::Saved;
use crate::store::test_rows::wire;
use crate::store::test_rows::{card, draw};
use crate::store::test_rows::{save, session_of};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// One removal as the surface makes it.
pub(crate) async fn remove(
    s: &Store,
    person: &str,
    agent: &AgentId,
    kind: Kind,
    target: &str,
) -> Acted {
    let removal_id = s.mint_key("br").await.unwrap();
    let first = s
        .removal_first(person, &removal_id, kind, target)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let acted = s
        .remove(session, person, agent, &removal_id, kind, target, &first)
        .await
        .unwrap();
    if acted != Acted::Done {
        let _ = s.audit_outcome(&first, false).await;
    }
    acted
}

/// One undo as the surface makes it: the person's last act read, then the
/// undo of it; none where the person has no act left.
pub(crate) async fn undo(s: &Store, person: &str, agent: &AgentId) -> Option<Undone> {
    let asked = s.last_act(agent, person).await.unwrap()?;
    let undo_id = s.mint_key("bu").await.unwrap();
    let first = s.undo_first(person, &undo_id, &asked).await.unwrap();
    let session = session_of(s, person).await;
    let undone = s
        .undo(session, person, agent, &undo_id, &asked, &first)
        .await
        .unwrap();
    if undone != Undone::Done {
        let _ = s.audit_outcome(&first, false).await;
    }
    Some(undone)
}

/// Each wire standing, as its ends and label.
async fn wires_of(s: &Store, agent: &AgentId) -> Vec<(String, String, Option<String>)> {
    s.wires(agent)
        .await
        .unwrap()
        .into_iter()
        .map(|w| (w.from, w.to, w.label))
        .collect()
}

/// **A wire joins two standing ends**: from turn in or a step to a step or
/// turn ends, its label kept; an end no step bears is refused, its first
/// record failed; a removed wire leaves the drawing, and a wire to a
/// removed step is refused.
///
/// Perturbation: let an end that is no step stand, and the wire to
/// `nothing_here` is kept.
#[tokio::test]
async fn a_wire_joins_two_standing_ends() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    assert!(wires_of(&s, &karl).await.is_empty());

    assert_eq!(
        wire(&s, &o.bea, &karl, TURN_IN, "check_room", None).await.1,
        Acted::Done
    );
    let (yes, acted) = wire(&s, &o.bea, &karl, "check_room", "put_turn", Some("yes")).await;
    assert_eq!(acted, Acted::Done);
    assert_eq!(
        wire(&s, &o.bea, &karl, "check_room", TURN_ENDS, Some("no"))
            .await
            .1,
        Acted::Done
    );
    assert_eq!(
        wire(&s, &o.bea, &karl, "check_room", "nothing_here", None)
            .await
            .1,
        Acted::NotStanding
    );
    assert_eq!(
        wires_of(&s, &karl).await,
        vec![
            (TURN_IN.into(), "check_room".into(), None),
            ("check_room".into(), "put_turn".into(), Some("yes".into())),
            ("check_room".into(), TURN_ENDS.into(), Some("no".into())),
        ]
    );
    let failed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE outcome = 'failed' AND answers IN \
         (SELECT audit_id FROM audit WHERE target_kind = 'wire')",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(failed, 1, "the refused wire's first record failed");

    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Wire, &yes).await,
        Acted::Done
    );
    assert_eq!(wires_of(&s, &karl).await.len(), 2);
    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Wire, &yes).await,
        Acted::NotStanding,
        "a removed wire does not stand to be removed again"
    );
    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Step, "put_turn").await,
        Acted::Done
    );
    assert_eq!(
        wire(&s, &o.bea, &karl, "check_room", "put_turn", None)
            .await
            .1,
        Acted::NotStanding,
        "a removed step is no end"
    );
}

/// **A removed drawn card leaves the board, and a removed object's code
/// stays**: the drawn cards' read leaves out a step whose latest act is a
/// removal and takes it back once restored; a removed step an object bears
/// keeps its object; nothing is deleted, the drawn card's rows all stand.
///
/// Perturbation: let the drawn cards' read ignore removals, and the removed
/// card stays on the board.
#[tokio::test]
async fn a_removed_drawn_card_leaves_the_board_and_code_stays() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Step, "put_turn").await,
        Acted::Done
    );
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

    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    assert!(s.removed_steps(&karl).await.unwrap().is_empty(), "restored");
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
    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Step, "check_room").await,
        Acted::Done
    );
    assert_eq!(s.object_heads(&karl).await.unwrap().len(), 1, "code stays");
    assert!(!s.step_stands(&karl, "check_room").await.unwrap());
}

/// **An undo reverses the person's own last act, and undoing again walks
/// back**: an added wire is removed; a removal is restored; a move goes back
/// to the place before it, and a move with nothing before it is refused; a
/// drawn card's first version is removed as a step and a later version
/// gives way to the one before it, saved as the next; another person's act
/// is never taken; with no act left there is nothing to undo.
///
/// Perturbation: let an undo's row be the act a later undo takes, and the
/// second undo reverses the first instead of walking back.
#[tokio::test]
async fn an_undo_reverses_the_persons_own_last_act() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    draw(&s, &o.bea, &karl, 1, "put_turn", &card("kept")).await;
    wire(&s, &o.bea, &karl, TURN_IN, "put_turn", None).await;

    // The wire, then the card's second version, then its first.
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    assert!(wires_of(&s, &karl).await.is_empty(), "the wire removed");
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    let heads = s.sketch_heads(&karl).await.unwrap();
    assert_eq!(heads[0].version, 3, "the earlier card saved as the next");
    assert_eq!(heads[0].card, card("none"));
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    assert!(s.sketch_heads(&karl).await.unwrap().is_empty(), "removed");
    assert_eq!(undo(&s, &o.bea, &karl).await, None, "nothing left");

    // A move goes back; a first move has nothing before it.
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    let moved = |x: i32, y: i32| {
        let s = s.clone();
        let bea = o.bea.clone();
        let karl = karl.clone();
        async move {
            let place_id = s.mint_key("bp").await.unwrap();
            let first = s
                .place_first(&bea, &place_id, "check_room", x, y, false)
                .await
                .unwrap();
            let session = session_of(&s, &bea).await;
            s.place(
                session,
                &bea,
                &karl,
                &place_id,
                "check_room",
                x,
                y,
                false,
                &first,
            )
            .await
            .unwrap();
        }
    };
    moved(100, 100).await;
    moved(300, 300).await;
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    let at = s.places(&karl).await.unwrap();
    assert_eq!((at[0].x, at[0].y), (100, 100), "back to the place before");
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::NothingEarlier));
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
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let (w, _) = wire(&s, &o.bea, &karl, TURN_IN, "put_turn", None).await;
    remove(&s, &o.bea, &karl, Kind::Wire, &w).await;
    undo(&s, &o.bea, &karl).await;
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

/// **The authority is re-checked inside each write**: once the person's
/// `operator` grant is removed, a wire, a removal and an undo with a first
/// record already written land nothing.
///
/// Perturbation: let the re-check pass whatever the person's grants, and
/// the wire lands after the grant is removed.
#[tokio::test]
async fn each_drawing_write_rechecks_the_operator_grant() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    assert_eq!(
        wire(&s, &o.bea, &karl, TURN_IN, "put_turn", None).await.1,
        Acted::AuthorityGone
    );
    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Step, "put_turn").await,
        Acted::AuthorityGone
    );
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::AuthorityGone));
    assert!(wires_of(&s, &karl).await.is_empty());
    assert!(s.removed_steps(&karl).await.unwrap().is_empty());
}

/// A wire's change of ends as the surface makes it: the wire it replaces
/// named in the first record and in the write.
async fn change(
    s: &Store,
    person: &str,
    agent: &AgentId,
    replaces: &str,
    from: &str,
    to: &str,
) -> (String, Acted) {
    let wire_id = s.mint_key("bw").await.unwrap();
    let first = s
        .wire_first(person, &wire_id, from, to, None, Some(replaces))
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let acted = s
        .add_wire(
            session,
            person,
            agent,
            &wire_id,
            from,
            to,
            None,
            Some(replaces),
            &first,
        )
        .await
        .unwrap();
    if acted != Acted::Done {
        let _ = s.audit_outcome(&first, false).await;
    }
    (wire_id, acted)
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

/// **A wire joins the ends its kind admits** (Spec 6.3, the board as the
/// harness, child 3): a call from a step to the decoder's port, a write
/// from a step to state, a read from state to a step and the tee's wire to
/// state are kept, a fixed piece's end standing whatever the drawing; a
/// call to a step no row bears is refused as not standing.
///
/// Perturbation: check a fixed piece's end as a step, and the call to the
/// decoder's port is refused as not standing.
#[tokio::test]
async fn a_wire_joins_the_ends_its_kind_admits() {
    use crate::store::loop_diagram::{DECODER, STATE, TEE};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    for (from, to) in [
        ("check_room", DECODER),
        ("check_room", STATE),
        (STATE, "check_room"),
        (TEE, STATE),
    ] {
        assert_eq!(
            wire(&s, &o.bea, &karl, from, to, None).await.1,
            Acted::Done,
            "{from} to {to}"
        );
    }
    assert_eq!(
        wire(&s, &o.bea, &karl, STATE, "nothing_here", None).await.1,
        Acted::NotStanding
    );
    let ends: Vec<(String, String)> = wires_of(&s, &karl)
        .await
        .into_iter()
        .map(|(f, t, _)| (f, t))
        .collect();
    assert_eq!(
        ends,
        [
            ("check_room".into(), DECODER.into()),
            ("check_room".into(), STATE.into()),
            (STATE.into(), "check_room".into()),
            (TEE.into(), STATE.into()),
        ]
    );
}

/// **The tee keeps one wire** (Spec 6.3; CodeRabbit on #384): a second
/// tee wire while one stands is refused with its sentence and no row; a
/// changed end of the first takes its place, and once it is removed a new
/// one is drawn.
///
/// Perturbation: drop the standing tee wire's check, and the second tee
/// wire is drawn.
#[tokio::test]
async fn the_tee_keeps_one_wire() {
    use crate::store::loop_diagram::{ONE_TEE_WIRE, STATE, TEE};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (first, acted) = wire(&s, &o.bea, &karl, TEE, STATE, None).await;
    assert_eq!(acted, Acted::Done);
    assert_eq!(
        wire(&s, &o.bea, &karl, TEE, STATE, None).await.1,
        Acted::Refused(ONE_TEE_WIRE)
    );
    assert_eq!(wires_of(&s, &karl).await.len(), 1, "no second row");
    // A changed end replaces it.
    let changed = s.mint_key("bw").await.unwrap();
    let audit = s
        .wire_first(&o.bea, &changed, TEE, STATE, None, Some(&first))
        .await
        .unwrap();
    let session = session_of(&s, &o.bea).await;
    assert_eq!(
        s.add_wire(
            session,
            &o.bea,
            &karl,
            &changed,
            TEE,
            STATE,
            None,
            Some(&first),
            &audit
        )
        .await
        .unwrap(),
        Acted::Done
    );
    assert_eq!(wires_of(&s, &karl).await.len(), 1);
    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Wire, &changed).await,
        Acted::Done
    );
    assert_eq!(
        wire(&s, &o.bea, &karl, TEE, STATE, None).await.1,
        Acted::Done
    );
    assert_eq!(wires_of(&s, &karl).await.len(), 1);
}

/// **Every wire has a number, never changed and never reused** (Spec 6.3,
/// the board as the harness, child 3): numbers run 1, 2, 3 per agent, each
/// agent its own; a removed wire keeps its number, undrawn and listed as
/// removed; an undo of the removal brings the same wire with the same
/// number; a changed end removes the old wire and draws a new one with a
/// new number naming the one it replaced, and its two undos walk it back;
/// the next wire takes the next number, never a freed one; the numbers'
/// table refuses an update, a delete and a truncate.
///
/// Perturbations: take the agent's count of standing wires plus one, and
/// the wire after the removal takes a number already held; write the
/// replaced number as none, and the changed end names no wire.
#[tokio::test]
async fn every_wire_has_a_number_never_reused() {
    use crate::store::loop_diagram::{DECODER, STATE};
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    draw(&s, &o.bea, &karl, 0, "put_turn", &card("none")).await;
    let (w1, _) = wire(&s, &o.bea, &karl, TURN_IN, "check_room", None).await;
    let (w2, _) = wire(&s, &o.bea, &karl, "check_room", "put_turn", None).await;
    let (w3, _) = wire(&s, &o.bea, &karl, "put_turn", TURN_ENDS, None).await;
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (3, None)]
    );

    assert_eq!(
        remove(&s, &o.bea, &karl, Kind::Wire, &w2).await,
        Acted::Done
    );
    assert_eq!(numbers_of(&s, &karl).await, [(1, None), (3, None)]);
    assert_eq!(
        s.removed_wires(&karl).await.unwrap(),
        [(2, "check_room".into(), "put_turn".into())]
    );
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (3, None)],
        "the undo brings the same wire back with its number"
    );
    assert!(s.removed_wires(&karl).await.unwrap().is_empty());

    let (w4, acted) = change(&s, &o.bea, &karl, &w3, "put_turn", DECODER).await;
    assert_eq!(acted, Acted::Done);
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (4, Some(3))]
    );
    let changed = s
        .wires(&karl)
        .await
        .unwrap()
        .into_iter()
        .find(|w| w.wire_id == w4)
        .unwrap();
    assert_eq!(
        (changed.number, changed.from.as_str(), changed.to.as_str()),
        (4, "put_turn", DECODER)
    );
    assert_eq!(
        change(&s, &o.bea, &karl, &w3, "put_turn", STATE).await.1,
        Acted::NotStanding,
        "a removed wire is no wire to replace"
    );
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    assert_eq!(undo(&s, &o.bea, &karl).await, Some(Undone::Done));
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (3, None)],
        "two undos walk the change back"
    );
    let (_, _) = wire(&s, &o.bea, &karl, "check_room", STATE, None).await;
    assert_eq!(
        numbers_of(&s, &karl).await,
        [(1, None), (2, None), (3, None), (5, None)],
        "the next number, never a freed one"
    );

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

/// **Two wires added at once never take one number** (Spec 6.3): sixteen
/// wires added together each land, their numbers 1 to 16, each once.
///
/// Perturbation: drop the drawing lock, and two of the additions read one
/// highest and the second's number is refused by the table's uniqueness.
#[tokio::test]
async fn two_wires_added_at_once_take_two_numbers() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    draw(&s, &o.bea, &karl, 0, "check_room", &card("none")).await;
    let session = session_of(&s, &o.bea).await;
    let mut adds = Vec::new();
    for _ in 0..16 {
        let wire_id = s.mint_key("bw").await.unwrap();
        let first = s
            .wire_first(&o.bea, &wire_id, TURN_IN, "check_room", None, None)
            .await
            .unwrap();
        adds.push((wire_id, first));
    }
    let added = futures::future::join_all(adds.iter().map(|(wire_id, first)| {
        s.add_wire(
            session,
            &o.bea,
            &karl,
            wire_id,
            TURN_IN,
            "check_room",
            None,
            None,
            first,
        )
    }))
    .await;
    for a in &added {
        assert!(matches!(a, Ok(Acted::Done)), "{a:?}");
    }
    let mut numbers: Vec<i32> = numbers_of(&s, &karl)
        .await
        .into_iter()
        .map(|n| n.0)
        .collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=16).collect::<Vec<_>>());
}

/// **Each pair of ends is admitted as its one kind or refused** (Spec 6.3,
/// the board as the harness, child 3): a flow between two steps and the
/// gate's two ends, never turn in straight to turn ends; a call from a
/// step to the decoder's port; a write from a step to state and a read
/// back; the tee's wire to state; nothing else, and no wire to itself. The
/// words no wire ends on are each refused with their sentence.
///
/// Perturbations: let a call start at turn in, or a flow run from turn in
/// to turn ends, and its pair is admitted.
#[test]
fn each_pair_of_ends_is_its_one_kind_or_refused() {
    use crate::store::loop_diagram::{
        CALL_FROM_A_STEP, DECODER, NOT_CALLABLE_YET, NOT_THE_HARNESS, NOT_THE_SPU, STATE, TEE,
        TEE_TO_STATE, WIRE_PAST_EVERY_STEP, WIRE_TO_ITSELF, WireKind, check_ends,
    };
    let ends = [
        "check_room",
        "put_turn",
        TURN_IN,
        TURN_ENDS,
        DECODER,
        TEE,
        STATE,
    ];
    let step = |end: &str| end == "check_room" || end == "put_turn";
    for from in ends {
        for to in ends {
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
            assert_eq!(check_ends(from, to).ok(), want, "{from} to {to}");
        }
    }
    for (from, to, said) in [
        ("check_room", "spu", NOT_THE_SPU),
        ("harness", "check_room", NOT_THE_HARNESS),
        ("check_room", "spu.adapter", NOT_CALLABLE_YET),
        (TURN_IN, DECODER, CALL_FROM_A_STEP),
        (TEE, "check_room", TEE_TO_STATE),
        (TURN_IN, TURN_ENDS, WIRE_PAST_EVERY_STEP),
        ("put_turn", "put_turn", WIRE_TO_ITSELF),
    ] {
        assert_eq!(check_ends(from, to), Err(said.to_owned()), "{from} to {to}");
    }
}
