//! conforms: web-a-wire-joins-two-standing-ends-of-the-drawing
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
use crate::store::loop_object_tests::{save, session_of};
use crate::store::loop_sketch_tests::{card, draw};
use crate::store::loop_text::Saved;
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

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
        .wire_first(person, &wire_id, from, to, label)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let acted = s
        .add_wire(session, person, agent, &wire_id, from, to, label, &first)
        .await
        .unwrap();
    if acted != Acted::Done {
        let _ = s.audit_outcome(&first, false).await;
    }
    (wire_id, acted)
}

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
        "TRUNCATE loop_wire",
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
