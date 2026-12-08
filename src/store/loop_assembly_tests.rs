//! The assembler's record (Spec 6.3, migration `0048`,
//! `src/store/loop_assembly.rs`; the checkpoint's act C3): an assembled
//! file saved as the agent's next version with its record naming the
//! file's sha256 and every object version in order; an object version with
//! no passed test refused with the whole save; the record checked against
//! what it names and never changed or removed. Each test runs on a store of
//! its own with the verbs' rig: the agent `karl` and `bea` holding
//! `operator` on it. No name is a real one.

use crate::store::loop_assembly::{assemble, assembled_action};
use crate::store::loop_object::{Card, Leg, LoopObject, NewObject, Symbol, TestRun};
use crate::store::loop_object_tests::{save, session_of};
use crate::store::loop_text::{Saved, digest};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// A card of one leg per ask, `turn` standing for `board.turn`'s two, a
/// decode and the end.
pub(crate) fn card(ask: &str) -> Card {
    let asks: &[&str] = if ask == "turn" {
        &["decode", "end"]
    } else {
        &[ask]
    };
    Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: asks
            .iter()
            .map(|ask| Leg {
                when: "always".into(),
                verb: "ask".into(),
                noun: (*ask).into(),
                ask: (*ask).into(),
                keeps: "none".into(),
            })
            .collect(),
    }
}

/// **An object version stored as version 1's save wrote it**, its card
/// naming `turn`, its test recorded as passed. No save of today's takes
/// the card, so the row goes in by SQL, its digests the table's own: what
/// a store holds from before version 2 of the loop contract.
pub(crate) async fn object_for_version_1(
    s: &Store,
    person: &str,
    agent: &AgentId,
    name: &str,
) -> LoopObject {
    let card = "symbol process\nfrom gate\nto decoder\nleg always\tput\tturn\tturn\tnone\n";
    let object_id = s.mint_key("ob").await.unwrap();
    sqlx::query(
        "WITH d AS (SELECT $3::text AS card, $4::text AS python, $5::text AS test), \
         h AS (SELECT card, python, test, \
                 encode(sha256(convert_to(card, 'UTF8')), 'hex') AS c, \
                 encode(sha256(convert_to(python, 'UTF8')), 'hex') AS p, \
                 encode(sha256(convert_to(test, 'UTF8')), 'hex') AS t FROM d) \
         INSERT INTO loop_object (object_id, agent_id, name, version, card, card_sha256, \
           python, python_sha256, test, test_sha256, sha256, saved_by) \
         SELECT $1, $2, $7, 1, card, c, python, p, test, t, \
           encode(sha256(convert_to(c || E'\\n' || p || E'\\n' || t || E'\\n', 'UTF8')), 'hex'), $6 \
         FROM h",
    )
    .bind(&object_id)
    .bind(agent.as_str())
    .bind(card)
    .bind(format!("def {name}(board, text):\n    board.turn([])\n"))
    .bind(format!("import {name}\n"))
    .bind(person)
    .bind(name)
    .execute(&s.pool)
    .await
    .unwrap();
    let version = s.object_version(agent, &object_id).await.unwrap().unwrap();
    assert_eq!(version.card.contract_version(), 1);
    let ask_id = s.mint_key("ca").await.unwrap();
    let run = crate::store::loop_object::TestRun {
        state: "passed",
        exit: Some(0),
        millis: 10,
        python: "3.15",
        python_sha256: &version.python_sha256,
        test_sha256: &version.test_sha256,
    };
    assert!(
        s.record_object_test(&ask_id, agent, &version, person, &run)
            .await
            .unwrap()
    );
    version
}

/// An object saved, and, where `passed`, its test recorded as passed.
pub(crate) async fn object(
    s: &Store,
    person: &str,
    agent: &AgentId,
    name: &str,
    ask: &str,
    passed: bool,
) -> LoopObject {
    let c = card(ask);
    // **Its step drawn first** (the board as the business process, child
    // 5): code needs a drawn step, so the object is drawn and coded.
    crate::store::loop_sketch_tests::draw(s, person, agent, 0, name, &c).await;
    let python = format!("def {name}(board, text):\n    board.{ask}([])\n");
    let test = format!("import {name}\n");
    let new = NewObject {
        name,
        card: &c,
        python: &python,
        test: &test,
        prompt_sha256: None,
    };
    let (object_id, _, saved) = save(s, person, agent, 0, &new).await;
    assert_eq!(saved, Saved::Done { version: 1 });
    let version = s.object_version(agent, &object_id).await.unwrap().unwrap();
    if passed {
        let ask_id = s.mint_key("ca").await.unwrap();
        let run = TestRun {
            state: "passed",
            exit: Some(0),
            millis: 10,
            python: "3.15",
            python_sha256: &version.python_sha256,
            test_sha256: &version.test_sha256,
        };
        assert!(
            s.record_object_test(&ask_id, agent, &version, person, &run)
                .await
                .unwrap()
        );
    }
    version
}

/// One assembled save as a surface makes it: the identity minted, the first
/// record naming the file's digest and its objects, then the write.
pub(crate) async fn save_file(
    s: &Store,
    person: &str,
    agent: &AgentId,
    read: i32,
    text: &str,
    objects: &[String],
) -> (String, anyhow::Result<Saved>) {
    let loop_id = s.mint_key("lp").await.unwrap();
    let first = s
        .loop_save_first_as(
            person,
            &loop_id,
            &assembled_action(&digest(text), text.len(), objects),
        )
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let saved = s
        .save_assembled(
            session, person, agent, read, &loop_id, text, objects, &first,
        )
        .await;
    if !matches!(saved, Ok(Saved::Done { .. })) {
        let _ = s.audit_outcome(&first, false).await;
    }
    (loop_id, saved)
}

/// **An assembled file is the agent's next version, and its record names
/// the file's sha256 and every object version in order**: the head holds
/// the file, the record's digest is the head's, and its objects are the
/// list given; the save's action names the objects and no text.
#[tokio::test]
async fn an_assembled_file_is_saved_with_its_record() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let room = object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let parts = [room.clone(), put.clone()];
    let file = assemble(&parts).unwrap();
    let ids = vec![room.object_id.clone(), put.object_id.clone()];
    let (loop_id, saved) = save_file(&s, &o.bea, &karl, 0, &file, &ids).await;
    assert_eq!(saved.unwrap(), Saved::Done { version: 1 });
    let head = s.loop_head(&karl).await.unwrap().expect("saved");
    assert_eq!(
        (head.loop_id.as_str(), head.text.as_str()),
        (loop_id.as_str(), file.as_str())
    );
    let (sha256, objects) = s.assembly_of(&loop_id).await.unwrap().expect("the record");
    assert_eq!(sha256, head.sha256, "the record's digest is the version's");
    assert_eq!(objects, ids);
    let action: String =
        sqlx::query_scalar("SELECT action FROM audit WHERE target_id = $1 AND outcome IS NULL")
            .bind(&loop_id)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(
        action.ends_with(&format!("assembled from {} {}", ids[0], ids[1])),
        "{action}"
    );
    assert!(!action.contains("board."), "{action}");
}

/// **An object version with no passed test is not assembled**: the record's
/// trigger refuses it and the whole save with it, so no version lands; an
/// object named twice and a digest not the version's are refused too, and a
/// record is never changed or removed.
///
/// Perturbation: drop the passed test's join from `0048`'s trigger, and
/// the file of an object never passed saves.
#[tokio::test]
async fn an_object_never_passed_is_not_assembled() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let room = object(&s, &o.bea, &karl, "check_room", "fullness", false).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let file = assemble(&[room.clone(), put.clone()]).unwrap();
    let ids = vec![room.object_id.clone(), put.object_id.clone()];
    let (_, saved) = save_file(&s, &o.bea, &karl, 0, &file, &ids).await;
    let e = saved.unwrap_err();
    assert!(format!("{e:#}").contains("names passed objects"), "{e:#}");
    assert!(
        s.loop_head(&karl).await.unwrap().is_none(),
        "no version lands"
    );

    let alone = assemble(std::slice::from_ref(&put)).unwrap();
    let twice = vec![put.object_id.clone(), put.object_id.clone()];
    let (_, saved) = save_file(&s, &o.bea, &karl, 0, &alone, &twice).await;
    let e = saved.unwrap_err();
    assert!(format!("{e:#}").contains("each object once"), "{e:#}");
    assert!(s.loop_head(&karl).await.unwrap().is_none());

    let one = vec![put.object_id.clone()];
    let (loop_id, saved) = save_file(&s, &o.bea, &karl, 0, &alone, &one).await;
    assert_eq!(saved.unwrap(), Saved::Done { version: 1 });
    let e = sqlx::query(
        "INSERT INTO loop_assembly (loop_id, agent_id, sha256, objects) VALUES ($1, $2, $3, $4)",
    )
    .bind(s.mint_key("lp").await.unwrap())
    .bind(karl.as_str())
    .bind(digest(&alone))
    .bind(&one)
    .execute(&s.pool)
    .await
    .unwrap_err();
    assert!(e.to_string().contains("names its version"), "{e}");
    for sql in [
        "UPDATE loop_assembly SET objects = objects WHERE loop_id = $1",
        "DELETE FROM loop_assembly WHERE loop_id = $1",
    ] {
        let e = sqlx::query(sql)
            .bind(&loop_id)
            .execute(&s.pool)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("append-only"), "{sql}: {e}");
    }
    let e = sqlx::query("TRUNCATE loop_assembly")
        .execute(&s.pool)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("append-only"), "{e}");
}
