//! **Who spoke, where a program did** (Spec 2.18): Talk and the Analysis tab
//! name the program and its owner beside its own turns, and no other's.
//!
//! conforms: web-a-programs-turn-names-the-program-and-its-owner

use crate::analysis_tab_tests::{FIRST, SECOND, page, talked, turn};
use crate::page_words::decoded;
use crate::program_door_tests::made;
use crate::store::identity::digest;
use crate::verbs_tests::Operated;
use crate::workbench_tests::drawn;

const SAID: &str = "Every Tuesday and Friday, before breakfast.";
const LATER: &str = "Is it warm enough outside to water them now?";

/// A message of the program, with the turn that it had, or none yet.
pub(crate) async fn sent(
    o: &Operated,
    program: &str,
    number: i64,
    run: &str,
    text: &str,
    turn: Option<&str>,
) {
    sqlx::query(
        "INSERT INTO program_message (program_id, number, run, text_sha256, text_bytes, \
         first_record, turn, state, ended_at) VALUES ($1, $2, $3, $4, 1, $5, $6, $7, \
         CASE WHEN $6 IS NULL THEN NULL ELSE now() END)",
    )
    .bind(program)
    .bind(number)
    .bind(run)
    .bind(digest(text))
    .bind(first(o, program).await)
    .bind(turn)
    .bind(if turn.is_some() {
        "answered"
    } else {
        "not_known"
    })
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
}

async fn first(o: &Operated, program: &str) -> String {
    let of = crate::store::audit::Principal::Program {
        owner: &o.bea,
        program,
    };
    let target = crate::store::audit::Target::Agent(&o.karl);
    let first = o.rig.store().audit_first(of, target, "turn").await;
    first.unwrap()
}

/// Perturbation: leave the program out of a page, take the turn's name
/// without its run, or say a person typed what may be a program's, and it
/// fails.
#[tokio::test]
async fn a_programs_turn_names_the_program_and_its_owner() {
    let Some(o) = talked("a_programs_turn_names_the_program_and_its_owner").await else {
        return;
    };
    let talk = async || {
        let uri = format!("/workbench/talk/{}", o.karl);
        decoded(&drawn(&o.rig.app, &uri, &o.bea_session).await)
    };
    let by = |who: &str, asked: &str| format!("<b>{who}</b> <span>{asked}</span>");
    let before = talk().await;
    assert!(before.contains(&by("a person", SAID)), "{before}");
    assert!(before.contains(&by("a person", LATER)));
    assert!(
        page(&o, &turn(FIRST, "t-2"))
            .await
            .contains("A person typed")
    );

    let (program, _) = made(&o, 5).await;
    sent(&o, &program, 1, FIRST, SAID, Some("t-2")).await;
    sent(&o, &program, 2, SECOND, LATER, None).await;
    // Days after the turn it is none that may have been its message.
    let later = talk().await;
    assert!(later.contains(&by("a person", LATER)), "{later}");
    let then = "UPDATE program_message SET sent_at = to_timestamp(1798476150) WHERE number = 2";
    let then = sqlx::query(then).execute(&o.rig.store().pool).await;
    then.unwrap();
    let now = talk().await;
    assert!(
        now.contains(&by("example, a program of bea's", SAID)),
        "{now}"
    );
    assert!(now.contains(&by("a person or a program", LATER)));
    let paid = "/remember what I paid for the greenhouse";
    assert!(now.contains(&by("a person", paid)), "t-2 of the other run");
    let said = async |run, nth| decoded(&page(&o, &turn(run, nth)).await);
    let own = said(FIRST, "t-2").await;
    assert!(
        own.contains("<b>example, a program of bea's, sent this</b>"),
        "{own}"
    );
    let either = said(SECOND, "t-3").await;
    assert!(either.contains("<b>A person or a program sent this</b>"));
    assert!(said(SECOND, "t-2").await.contains("<b>A person typed</b>"));
}
