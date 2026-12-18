//! conforms: web-the-loop-lane-lays-reads-and-removes-loops-by-name
//!
//! **The Loop lane's loops** (Spec 6.5, act d): the left column's forms by
//! the person's grants, drawn with nothing asked; the list, a read by name,
//! a named install of the saved head and a removal, each asked of a fake
//! admin-con at the frame level through the real listener, and each laid
//! loop said against the latest load the window holds. No test reaches an
//! agent.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::cycle::{LOOP_LAID_SINCE, LOOP_NO_LOAD, LOOP_NOT_LOADED, LOOP_RUNS};
use crate::host;
use crate::link::admin_service::{ListedLoop, sha256_hex};
use crate::link::frames::{FromClient, LaidLoop, ToClient, VerbOutcome, WireBytes, capability};
use crate::loop_tests::{decoded, saved};
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::surfaces::cycle_loops::{
    CAP_OUTSIDE, LOOPS_NOTE, NO_LOOP_GRANT, NO_SUCH_LOOP, NOT_THE_FORM,
};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, operated_saying};

/// The ceiling of a service at version 10, as far as these asks go.
const CEILING: [&str; 4] = ["show", "install-loop", "read-loop", "remove-loop"];
const LAID: &str = "2026-12-18T05:00:00Z";

async fn rig() -> Option<Operated> {
    operated_saying(&CEILING, &[capability::LOOP, capability::NAMED]).await
}

/// The next frame admin-con receives, past any acknowledgement.
async fn next_frame(c: &mut Connector) -> ToClient {
    loop {
        match c.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// No frame but acknowledgements reaches admin-con within its bound.
async fn nothing_asked(c: &mut Connector) {
    while let Some(frame) = c.recv().await {
        assert!(
            matches!(frame, ToClient::Ack { .. }),
            "a frame left the server: {frame:?}"
        );
    }
}

/// The audit's rows naming the agent.
async fn audited(o: &Operated) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM audit WHERE target_id = $1")
        .bind(&o.karl)
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

fn answer(verb: &str, exit: i32, answer: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: "karl".into(),
        exit_code: Some(exit),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

fn listed(name: &str, sha256: &str, cap: u64) -> ListedLoop {
    ListedLoop {
        name: name.into(),
        sha256: sha256.into(),
        bytes: 9,
        laid: LAID.into(),
        max_decodes: cap,
    }
}

/// A `load` event naming the agent's loops, at version 10.
fn load(seq: u64, loops: serde_json::Value) -> TraceEvent {
    let raw = serde_json::json!({ "run": "r1", "sequence": seq, "kind": "load",
        "wall_ms": 900, "payload": { "loops": loops } });
    TraceEvent {
        seq,
        mark: None,
        run: Some("r1".into()),
        turn: None,
        kind: Some("load".into()),
        raw,
        replayed: false,
    }
}

/// `session`'s post to the loops' `path`, as its own task.
fn posted(
    o: &Operated,
    session: &str,
    path: &str,
    form: Option<String>,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri) = (
        o.rig.app.clone(),
        session.to_owned(),
        format!("/agents/{}/cycle/loops/{path}", o.karl),
    );
    tokio::spawn(async move { send_as(&app, "POST", &uri, form, &session).await })
}

async fn column(o: &Operated, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/cycle?open=loops", o.karl),
        None,
        session,
    )
    .await;
    (status, decoded(&page))
}

fn form(o: &Operated, path: &str) -> String {
    format!("action=\"/agents/{}/cycle/loops/{path}\"", o.karl)
}

/// **The loops' column draws each form where its grant carries it** (Spec
/// 6.5, act d): the operator's four (the install's by the saved head, and
/// disabled with its reason where none is saved), the observer's list and
/// read alone, and an agent without a grant answered as an unknown one.
///
/// Perturbation (measured 2026-12-18): draw the removal whatever the
/// grants, and the observer's column offers it.
#[tokio::test]
async fn the_loops_column_draws_each_form_where_its_grant_carries_it() {
    let Some(o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();

    let (status, page) = column(&o, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    for path in ["list", "read", "remove"] {
        assert!(page.contains(&form(&o, path)), "{path}: {page}");
    }
    assert!(
        page.contains(crate::surfaces::loop_install::NOTHING_SAVED),
        "{page}"
    );
    assert!(page.contains(LOOPS_NOTE), "{page}");
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;
    let (_, page) = column(&o, &o.bea_session).await;
    assert!(page.contains("Install the saved version 1"), "{page}");

    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, page) = column(&o, &cat_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(&form(&o, "list")), "{page}");
    assert!(page.contains(&form(&o, "read")), "{page}");
    assert!(!page.contains(&form(&o, "remove")), "{page}");
    assert!(!page.contains(&form(&o, "install")), "{page}");
    assert!(!page.contains(NO_LOOP_GRANT), "{page}");

    let (_dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let (status, _) = column(&o, &dan_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **Opening the loops asks nothing** (Spec 6.5, act d): the column is
/// drawn with no frame sent and no record written.
///
/// Perturbation (measured 2026-12-18): ask the list as the column is
/// drawn, and a frame leaves the server.
#[tokio::test]
async fn opening_the_loops_asks_nothing() {
    let Some(mut o) = rig().await else { return };
    let before = audited(&o).await;
    let (status, page) = column(&o, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    nothing_asked(&mut o.admin_con).await;
    assert_eq!(audited(&o).await, before);
}

/// **The list says each laid loop against the load** (Spec 6.5, act d), by
/// its name and digest together: the load's own, one laid again under the
/// load's name, one the load does not name; and with no load in the
/// window, that there is none to compare with.
///
/// Perturbation (measured 2026-12-18): compare by the name alone, and the
/// loop laid again is said to run.
#[tokio::test]
async fn the_list_says_each_loops_status_against_the_load() {
    let Some(mut o) = rig().await else { return };
    let (aa, bb, cc) = (sha256_hex(b"a"), sha256_hex(b"b"), sha256_hex(b"c"));
    let list = |o: &mut Operated| posted(o, &o.bea_session.clone(), "list", None);

    let asked = list(&mut o);
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::ListLoops { id, .. } => id,
        other => panic!("expected the list, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: false,
            loops: Some(vec![listed("default", &aa, 8)]),
            outcome: None,
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains(LOOP_NO_LOAD), "{page}");

    o.rig.listener.windows().ingest(
        &o.karl,
        load(
            0,
            serde_json::json!([
                {"name": "default", "file": "a.lua", "sha256": aa, "max_decodes": 8},
                {"name": "triage", "file": "b.lua", "sha256": bb, "max_decodes": 3},
            ]),
        ),
    );
    let asked = list(&mut o);
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::ListLoops { id, .. } => id,
        other => panic!("expected the list, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: false,
            loops: Some(vec![
                listed("default", &aa, 8),
                listed("extra", &cc, 5),
                listed("triage", &cc, 3),
            ]),
            outcome: None,
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    for (name, sha, said) in [
        ("default", &aa, LOOP_RUNS),
        ("extra", &cc, LOOP_NOT_LOADED),
        ("triage", &cc, LOOP_LAID_SINCE),
    ] {
        assert!(
            page.contains(&format!(
                "<td>{name}</td><td>{}</td><td class=\"mono\">{sha}</td><td>9</td><td>{LAID}</td><td>{said}</td>",
                if name == "default" { 8 } else if name == "extra" { 5 } else { 3 }
            )),
            "{name}: {page}"
        );
    }
    assert!(page.contains("admin lists 3 laid loops."), "{page}");
}

/// **A read by name draws its text and status** (Spec 6.5, act d): the
/// frame names the loop, the page draws the file, its digest, cap and
/// status; a read admin answers `none` says no such loop is laid.
///
/// Perturbation (measured 2026-12-18): ask the read of `default` whatever
/// the form names, and the frame names no loop.
#[tokio::test]
async fn a_read_by_name_draws_its_text_and_status() {
    let Some(mut o) = rig().await else { return };
    let bytes = b"triage = 1\n";
    let session = o.bea_session.clone();
    let asked = posted(&o, &session, "read", Some("name=triage".into()));
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::ReadLoop { id, name, .. } => {
            assert_eq!(name.as_deref(), Some("triage"));
            id
        }
        other => panic!("expected the read, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: Some(LaidLoop {
                sha256: sha256_hex(bytes),
                laid: LAID.into(),
                bytes: WireBytes::of(bytes),
                name: Some("triage".into()),
                max_decodes: Some(3),
            }),
            none: false,
            loops: None,
            outcome: None,
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    let page = decoded(&page);
    assert!(page.contains("triage = 1"), "{page}");
    assert!(
        page.contains(&format!(
            "<td>triage</td><td>3</td><td class=\"mono\">{}</td><td>{}</td><td>{LAID}</td><td>{LOOP_NO_LOAD}</td>",
            sha256_hex(bytes),
            bytes.len()
        )),
        "{page}"
    );

    let asked = posted(&o, &session, "read", Some("name=ghost".into()));
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::ReadLoop { id, .. } => id,
        other => panic!("expected the read, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: true,
            loops: None,
            outcome: None,
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains(NO_SUCH_LOOP), "{page}");
}

/// **A named install sends the saved head with its name and cap** (Spec
/// 6.5, act d): the frame's bytes are the saved head's, it names the loop
/// and the cap the form asked, its record keeps both, and the page draws
/// admin's answer.
///
/// Perturbation (measured 2026-12-18): install at the default cap whatever
/// the form asks, and the frame's cap is not 3.
#[tokio::test]
async fn a_named_install_sends_the_saved_head_with_its_name_and_cap() {
    let Some(mut o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let text = "# triage\nloop = 3\n";
    saved(&s, &o.bea, &karl, 0, text).await;
    let session = o.bea_session.clone();
    let asked = posted(
        &o,
        &session,
        "install",
        Some("name=triage&max_decodes=3".into()),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop {
            id,
            name,
            max_decodes,
            sha256,
            bytes,
            ..
        } => {
            assert_eq!((name.as_deref(), max_decodes), (Some("triage"), Some(3)));
            assert_eq!(sha256, sha256_hex(text.as_bytes()));
            assert_eq!(bytes.decode().unwrap(), text.as_bytes());
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer(
                "install-loop",
                0,
                serde_json::json!({"kind": "loop_installed", "sha256": sha256_hex(text.as_bytes()),
                    "bytes": text.len(), "name": "triage", "max_decodes": 3}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "admin laid the loop triage at max_decodes 3: sha256 {}, {} bytes, the saved head.",
            sha256_hex(text.as_bytes()),
            text.len()
        )),
        "{page}"
    );
    assert!(page.contains(LOOPS_NOTE), "{page}");
    let names: Vec<(String, u64)> = s
        .loop_install_names(&karl)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, name, cap)| (name, cap))
        .collect();
    assert_eq!(names, [("triage".to_owned(), 3)]);
}

/// **A bad name or cap is refused before any record** (Spec 6.5, act d;
/// the contract's section 8.9): a name out of the grammar, `wires`, a cap
/// outside 1 to 63, and a form of another shape are each 400, with no
/// frame and no record.
#[tokio::test]
async fn a_bad_name_or_cap_is_refused_before_any_record() {
    let Some(mut o) = rig().await else { return };
    let before = audited(&o).await;
    let session = o.bea_session.clone();
    for (path, body, said) in [
        ("read", "name=Bad+Name", None),
        ("remove", "name=wires", None),
        ("install", "name=triage&max_decodes=64", Some(CAP_OUTSIDE)),
        ("install", "name=triage&max_decodes=0", Some(CAP_OUTSIDE)),
        ("install", "name=triage", Some(NOT_THE_FORM)),
        ("read", "loop=triage", Some(NOT_THE_FORM)),
    ] {
        let (status, _, page) = posted(&o, &session, path, Some(body.into())).await.unwrap();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {body}: {page}");
        if let Some(said) = said {
            assert!(page.contains(said), "{path} {body}: {page}");
        }
    }
    nothing_asked(&mut o.admin_con).await;
    assert_eq!(audited(&o).await, before);
}

/// **A removal names the loop, and without its grant is refused** (Spec
/// 6.5, act d): the frame names the loop and the page draws admin's
/// answer; an observer's post is refused at the grant with its one
/// record, and nothing is sent.
#[tokio::test]
async fn a_removal_names_the_loop_and_without_its_grant_is_refused() {
    let Some(mut o) = rig().await else { return };
    let s = o.rig.store().clone();
    let session = o.bea_session.clone();
    let asked = posted(&o, &session, "remove", Some("name=triage".into()));
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::RemoveLoop { id, name, .. } => {
            assert_eq!(name, "triage");
            id
        }
        other => panic!("expected the removal, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer(
                "remove-loop",
                0,
                serde_json::json!({"kind": "loop_removed", "name": "triage"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        decoded(&page).contains("admin removed the loop triage."),
        "{page}"
    );

    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, page) = posted(&o, &cat_session, "remove", Some("name=triage".into()))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    nothing_asked(&mut o.admin_con).await;
    let refused: Vec<String> = sqlx::query_scalar(
        "SELECT refusal FROM audit WHERE target_id = $1 AND principal = 'person' \
         AND person_id = $2 AND action = 'remove-loop'",
    )
    .bind(&o.karl)
    .bind(&cat)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(refused.len(), 1, "{refused:?}");
}
