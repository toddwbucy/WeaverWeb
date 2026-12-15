//! conforms: web-a-loop-is-assembled-from-the-heads-named-each-passed
//!
//! **Assemble and save on today's Loop page** (Spec 6.3; the checkpoint's
//! act C4): an operator names objects in order and the heads are assembled
//! and saved as the next version, its record naming them, and the page then
//! names the objects that made the saved head and the loop that ran; a head
//! with no passed test, an unknown name or a board breaking the end rule is
//! refused with nothing saved; a person without `operator` is refused before
//! anything is read. No service is asked, and no name is a real one.

use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::host;
use crate::loop_tests::decoded;
use crate::store::AgentId;
use crate::store::loop_assembly::assemble;
use crate::store::loop_assembly_tests::{object, object_for_version_1};
use crate::verbs_tests::{Operated, operated};

async fn post_assemble(
    o: &Operated,
    session: &str,
    version: i32,
    order: &str,
) -> (StatusCode, String) {
    let order: String = order
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'0'..=b'9' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let (status, _, body) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/assemble", o.karl),
        Some(format!("version={version}&order={order}")),
        session,
    )
    .await;
    (status, body)
}

/// **An operator assembles the heads named, in order, and the page names
/// the objects that made the head and the loop that ran**: the head holds
/// the file the assembler builds from those heads, the record names them in
/// order, the objects pane lists each head with its pass, and once the
/// row's loop that ran names the file's digest, Which loop ran names the
/// same object versions.
///
/// Perturbation: assemble the heads in name order rather than the form's,
/// and the head is not the file of the order given; say nothing of the
/// assembly of the loop that ran, and the page names the objects once.
#[tokio::test]
async fn an_operator_assembles_the_heads_named_and_the_page_names_them() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let room = object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    // The form's order is not the names' order.
    let late = object(&s, &o.bea, &karl, "a_note", "shape", true).await;
    let (status, body) = post_assemble(&o, &o.bea_session, 0, "check_room\nput_turn\na_note").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let head = s.loop_head(&karl).await.unwrap().expect("saved");
    let parts = [room.clone(), put.clone(), late.clone()];
    assert_eq!(head.text, assemble(&parts).unwrap());
    let (sha256, objects) = s
        .assembly_of(&head.loop_id)
        .await
        .unwrap()
        .expect("its record");
    assert_eq!(sha256, head.sha256);
    assert_eq!(
        objects,
        vec![
            room.object_id.clone(),
            put.object_id.clone(),
            late.object_id.clone()
        ]
    );

    sqlx::query("UPDATE agent SET loop_ran = $1, loop_ran_at = now() WHERE agent_id = $2")
        .bind(&head.sha256)
        .bind(karl.as_str())
        .execute(&s.pool)
        .await
        .unwrap();
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    let said = format!(
        "Assembled from check_room version 1 ({}), put_turn version 1 ({}), a_note version 1 ({}).",
        room.object_id, put.object_id, late.object_id
    );
    assert_eq!(
        page.matches(&said).count(),
        2,
        "the head and the loop that ran: {page}"
    );
    assert!(page.contains("the saved version 1."), "{page}");
    assert!(page.contains("Passed under Python 3.15"), "{page}");
    assert!(
        page.contains("always | ask | fullness | fullness | none"),
        "{page}"
    );
    assert!(
        page.contains("check_room\nput_turn\na_note</textarea>"),
        "the order kept: {page}"
    );
}

/// **A head with no passed test, an unknown name or a list breaking the
/// end rule (no object reaching `end`) is not assembled**: each 422 naming what failed, nothing saved.
///
/// Perturbation: drop the route's check of each head's pass, and the save
/// reaches the record's trigger and is answered 500, not 422.
#[tokio::test]
async fn a_head_with_no_pass_is_not_assembled() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let _ = object(&s, &o.bea, &karl, "check_room", "fullness", false).await;
    let _ = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    for (order, said) in [
        (
            "check_room\nput_turn",
            "The object check_room version 1 has no passed test",
        ),
        (
            "put_turn\nno_such",
            "No object of this agent is named no_such.",
        ),
    ] {
        let (status, body) = post_assemble(&o, &o.bea_session, 0, order).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            body.contains(said) && body.contains("Nothing was saved."),
            "{body}"
        );
    }
    let _ = object(&s, &o.bea, &karl, "read_room", "fullness", true).await;
    let (status, body) = post_assemble(&o, &o.bea_session, 0, "read_room").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("No object reaches end"), "{body}");
    assert!(s.loop_head(&karl).await.unwrap().is_none(), "nothing saved");
}

/// **An object stored for version 1 of the loop contract is marked and
/// never assembled** (the Planner's answer of 2026-12-03): a version stored
/// before version 2, its card naming `turn`, its test passed, is marked on
/// the objects pane as written for version 1, and Assemble naming it is
/// refused 422 naming the version, nothing saved and nothing migrated.
///
/// Perturbation: drop the mark from the pane, and the page says nothing
/// of the version; drop the assembler's version check, and the refusal is
/// the list's, the version unnamed.
#[tokio::test]
async fn an_object_stored_for_version_1_is_marked_and_not_assembled() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let version = object_for_version_1(&s, &o.bea, &karl, "put_old").await;
    let object_id = version.object_id.clone();
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert_eq!(
        page.matches(crate::surfaces::loop_page::VERSION_1_MARK)
            .count(),
        1,
        "{page}"
    );
    let (status, body) = post_assemble(&o, &o.bea_session, 0, "put_old").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        decoded(&body).contains(
            "The object put_old version 1 is written for version 1 of the loop contract: a leg names turn"
        ),
        "{body}"
    );
    assert!(s.loop_head(&karl).await.unwrap().is_none(), "nothing saved");
    let still = s.object_version(&karl, &object_id).await.unwrap().unwrap();
    assert_eq!(still.card, version.card, "nothing migrated");
}

/// **An object written for version 3 of the loop contract is assembled
/// and marked** (the Planner's answer of 2026-12-04): a head whose card
/// names `write`, its test passed, is assembled with the others named, and
/// the objects pane and the board's panel mark it, in the same words, as
/// needing an agent whose loop runner is at `weaver-loop/3`; a version 2
/// object of the same head carries no mark.
///
/// Perturbation: read a card naming `write` as version 2, and neither the
/// pane nor the panel says what agent it needs; have the assembler take
/// version 2 alone, and the order is refused.
#[tokio::test]
async fn an_object_written_for_version_3_is_assembled_and_marked() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let keep = object(&s, &o.bea, &karl, "keep_count", "write", true).await;
    let put = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    assert_eq!(keep.card.contract_version(), 3);
    let (status, body) = post_assemble(&o, &o.bea_session, 0, "keep_count\nput_turn").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let head = s.loop_head(&karl).await.unwrap().expect("saved");
    assert_eq!(head.text, assemble(&[keep.clone(), put.clone()]).unwrap());

    let mark = crate::surfaces::loop_page::VERSION_3_MARK;
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert_eq!(page.matches(mark).count(), 1, "{page}");
    assert!(
        !page.contains(crate::surfaces::loop_page::VERSION_1_MARK),
        "{page}"
    );

    for (id, marked) in [(&keep.object_id, true), (&put.object_id, false)] {
        let uri = format!("/agents/{}/loop?object={id}", o.karl);
        let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.bea_session).await;
        assert_eq!(status, StatusCode::OK);
        let panel = decoded(&page[page.find("id=\"panel\"").expect("the panel")..]);
        assert_eq!(panel.contains(mark), marked, "{id}: {panel}");
    }
}

/// **Without `operator`, assembly is refused before anything is read**: no
/// grant answers as an unknown agent, `observer` alone 403, each one
/// refusal record of the loop's kind naming the action `loop save
/// assembled`.
///
/// Perturbation: drop the route's `operator` check, and the observer's
/// assembly is refused only by the save's own re-check inside its
/// transaction, with no refusal record before the heads are read.
#[tokio::test]
async fn assembling_without_operator_is_refused_with_one_record() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let _ = object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let (status, body) = post_assemble(&o, &o.ada_session, 0, "put_turn").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let granted = host::grant_add(&s, &o.ada, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, body) = post_assemble(&o, &o.ada_session, 0, "put_turn").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(s.loop_head(&karl).await.unwrap().is_none());
    let refusals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE target_kind = 'loop' AND action = 'loop save assembled' \
         AND refusal IS NOT NULL",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(refusals, 2);
}

/// **A removed step is never assembled** (CodeRabbit on #370): with two
/// passed heads, the Assemble form offers both; once one's step is removed
/// from the drawing, its object stands on the board but the form offers the
/// other alone, and a post naming the removed one is refused 422 with
/// nothing saved; restored by an undo, it is offered again.
///
/// Perturbations: offer a removed step, and the form names it; drop the
/// route's check, and the post saves.
#[tokio::test]
async fn a_removed_step_is_not_assembled() {
    use crate::admin_tests::form;
    use crate::verbs_tests::send_hx;
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    object(&s, &o.bea, &karl, "check_room", "fullness", true).await;
    object(&s, &o.bea, &karl, "put_turn", "turn", true).await;
    let page = |o: &Operated| {
        let uri = format!("/agents/{}/loop?board=open", o.karl);
        let app = o.rig.app.clone();
        let session = o.bea_session.clone();
        async move {
            let (status, _, page) = send_as(&app, "GET", &uri, None, &session).await;
            assert_eq!(status, StatusCode::OK, "{page}");
            decoded(&page)
        }
    };
    let offered = |page: &str| {
        let at = page
            .find("name=\"order\" value=\"")
            .expect("the Assemble form")
            + 20;
        page[at..at + page[at..].find('"').unwrap()].to_owned()
    };
    assert_eq!(offered(&page(&o).await), "check_room put_turn");

    let remove = |target: &'static str| form(&[("kind", "step"), ("target", target)]);
    let uri = format!("/agents/{}/loop/remove", o.karl);
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &uri,
        Some(remove("check_room")),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let after = page(&o).await;
    assert!(
        after.contains("data-name=\"check_room\""),
        "its object stands: {after}"
    );
    assert_eq!(offered(&after), "put_turn");

    let (status, body) = post_assemble(&o, &o.bea_session, 0, "check_room put_turn").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(
        body.contains("check_room is removed from the drawing"),
        "{body}"
    );
    assert!(s.loop_head(&karl).await.unwrap().is_none(), "nothing saved");

    let undo = format!("/agents/{}/loop/undo", o.karl);
    let (status, _, body) = send_hx(
        &o.rig.app,
        "POST",
        &undo,
        Some(String::new()),
        &o.bea_session,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(offered(&page(&o).await), "check_room put_turn");
}
