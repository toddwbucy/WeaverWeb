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
use crate::agents_tests::{next_frame, nothing_asked};
use crate::cycle::{
    LATEST_LOAD_RAN, LOAD_NAMES_NO_LOOPS, LOOP_LAID_SINCE, LOOP_NO_LOAD, LOOP_NOT_LOADED, LOOP_RUNS,
};
use crate::host;
use crate::link::admin_service::{ListedLoop, sha256_hex};
use crate::link::frames::{
    FromClient, LaidLoop, ToClient, VerbFault, VerbOutcome, WireBytes, capability,
};
use crate::link::gate_enrollment::Gate;
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::test_rows::saved;
use crate::surfaces::cycle_loops::{
    CAP_OUTSIDE, FORM_REFUSED, INSTALL_HEADS, INSTALL_REPLACES, LIST_HEADS, LOOPS_NOTE,
    NO_LOOP_GRANT, NO_SUCH_LOOP, NOT_THE_FORM, PAST_THE_WAIT, REMOVE_HEADS,
};

/// The heading as the page draws it.
fn heading(what: &str) -> String {
    format!("<h1>{what}</h1>")
}
use crate::surfaces::cycle_loops::{
    GATE_NOT_ASKED_UNCONFIRMED, NO_SUCH_VERSION, NOT_CONFIRMED, gate_said,
};
use crate::traceview::TraceEvent;
use crate::verbs_tests::{Operated, audited, operated_saying, operated_saying_with};

/// The ceiling of a service at version 10, as far as these asks go.
const CEILING: [&str; 4] = ["show", "install-loop", "read-loop", "remove-loop"];
const LAID: &str = "2026-12-18T05:00:00Z";

async fn rig() -> Option<Operated> {
    operated_saying(&CEILING, &[capability::LOOP, capability::NAMED]).await
}

pub(crate) fn answer(verb: &str, exit: i32, answer: serde_json::Value) -> VerbOutcome {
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

/// The saved version the install form carries, read from the column.
fn offered(page: &str) -> String {
    let at = page
        .find("name=\"loop_id\" value=\"")
        .unwrap_or_else(|| panic!("no install form carries a version: {page}"));
    let rest = &page[at + "name=\"loop_id\" value=\"".len()..];
    rest[..rest.find('"').unwrap()].to_owned()
}

/// What gate-con's step said, for karl as it is registered.
async fn gate_now(o: &Operated) -> String {
    let karl: AgentId = o.karl.parse().unwrap();
    let row = o.rig.store().agent(&karl).await.unwrap().unwrap();
    gate_said(&Gate::AlreadyEnrolled(row.gate.state))
}

/// admin's refusal of an ask, as a verb's outcome.
fn refusal(verb: &str) -> VerbOutcome {
    answer(
        verb,
        1,
        serde_json::json!({"kind": "refused_by_this_test", "why": "it was asked to"}),
    )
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
        page.contains(crate::surfaces::cycle_loops::NOTHING_SAVED),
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
/// loop laid again is said to run. Read the latest load before the ask's
/// wait, and a load landing during the ask is not the one compared with
/// (CodeRabbit on #475).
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

    // **A load landing during the ask is the one compared with**.
    let asked = list(&mut o);
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::ListLoops { id, .. } => id,
        other => panic!("expected the list, got {other:?}"),
    };
    o.rig.listener.windows().ingest(
        &o.karl,
        load(
            1,
            serde_json::json!([
                {"name": "triage", "file": "c.lua", "sha256": cc, "max_decodes": 3},
            ]),
        ),
    );
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: false,
            loops: Some(vec![listed("triage", &cc, 3)]),
            outcome: None,
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "<td>triage</td><td>3</td><td class=\"mono\">{cc}</td><td>9</td><td>{LAID}</td><td>{LOOP_RUNS}</td>"
        )),
        "{page}"
    );
}

/// **A read by name draws its text and status** (Spec 6.5, act d): the
/// frame names the loop, the page draws the file, its digest, cap and
/// status, and counts the characters of the file that do not show; a read
/// admin answers `none` says no such loop is laid.
///
/// Perturbation (measured 2026-12-27): draw the page without the count, and
/// its line is missing.
///
/// conforms: web-a-loops-text-says-the-characters-that-do-not-show
///
/// Perturbation (measured 2026-12-18): ask the read of `default` whatever
/// the form names, and the frame names no loop.
#[tokio::test]
async fn a_read_by_name_draws_its_text_and_status() {
    let Some(mut o) = rig().await else { return };
    let bytes = "triage = 1\n# a\u{200b}b\n".as_bytes();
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
        page.contains("One character of this text does not show: U+200B, on line 2."),
        "{page}"
    );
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
/// 6.5, act d): the frame's bytes are the version the form carries, it
/// names the loop and the cap the form asked, its record keeps both, and
/// the page draws admin's answer with the version laid, what came of
/// gate-con and that a name already laid is replaced.
///
/// Perturbation (measured 2026-12-18, on the Planner's review of #475):
/// leave gate-con's step off the answer, and the page does not say it.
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
    let (_, column_page) = column(&o, &session).await;
    let loop_id = offered(&column_page);
    assert!(column_page.contains(INSTALL_REPLACES), "{column_page}");
    let asked = posted(
        &o,
        &session,
        "install",
        Some(format!("name=triage&max_decodes=3&loop_id={loop_id}")),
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
            "admin laid the loop triage at max_decodes 3: sha256 {}, {} bytes, the saved version 1.",
            sha256_hex(text.as_bytes()),
            text.len()
        )),
        "{page}"
    );
    assert!(page.contains(LOOPS_NOTE), "{page}");
    assert!(page.contains(INSTALL_REPLACES), "{page}");
    assert!(page.contains(&heading(INSTALL_HEADS.landed)), "{page}");
    assert!(page.contains(&gate_now(&o).await), "{page}");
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
/// outside 1 to 63, and a form of another shape are each 400 on the framed
/// page with the way back, with no frame and no record, from a person with
/// no grant too.
///
/// Perturbation (measured 2026-12-18, on the Planner's review of #475):
/// judge the form after the grant, and the person with no grant meets 404
/// and a refusal record. Take any body on the list, or a field the named
/// forms do not carry, and the list is asked or the read and install are
/// (CodeRabbit on #475).
#[tokio::test]
async fn a_bad_name_or_cap_is_refused_before_any_record() {
    let Some(mut o) = rig().await else { return };
    let before = audited(&o).await;
    let session = o.bea_session.clone();
    let (_dan, dan_session) = signed_in(
        &o.rig.app,
        &o.rig.store().clone(),
        &mut authenticator(),
        "dan",
    )
    .await;
    let lp = "lp-0123456789abcdef";
    for (who, path, body, said) in [
        (&session, "read", "name=Bad+Name".to_owned(), None),
        (&session, "remove", "name=wires".to_owned(), None),
        (
            &session,
            "install",
            format!("name=wires&max_decodes=3&loop_id={lp}"),
            None,
        ),
        (
            &session,
            "install",
            format!("name=triage&max_decodes=64&loop_id={lp}"),
            Some(CAP_OUTSIDE),
        ),
        (
            &session,
            "install",
            format!("name=triage&max_decodes=0&loop_id={lp}"),
            Some(CAP_OUTSIDE),
        ),
        (
            &session,
            "install",
            "name=triage&max_decodes=3&loop_id=lp-no".to_owned(),
            Some(NOT_THE_FORM),
        ),
        (
            &session,
            "install",
            "name=triage".to_owned(),
            Some(NOT_THE_FORM),
        ),
        (
            &session,
            "read",
            "loop=triage".to_owned(),
            Some(NOT_THE_FORM),
        ),
        // **A field the form does not carry** is another shape, and so is
        // any body on the list, whose form carries none (CodeRabbit on
        // #475).
        (
            &session,
            "read",
            "name=triage&extra=1".to_owned(),
            Some(NOT_THE_FORM),
        ),
        (
            &session,
            "remove",
            "name=triage&extra=1".to_owned(),
            Some(NOT_THE_FORM),
        ),
        (
            &session,
            "install",
            format!("name=triage&max_decodes=3&loop_id={lp}&extra=1"),
            Some(NOT_THE_FORM),
        ),
        (
            &session,
            "list",
            "name=wires".to_owned(),
            Some(NOT_THE_FORM),
        ),
        // **A person with no grant meets the same 400** and writes no
        // record: the form is judged before the grant is looked at.
        (&dan_session, "read", "name=Bad+Name".to_owned(), None),
        (&dan_session, "list", "name=wires".to_owned(), None),
        (
            &dan_session,
            "install",
            format!("name=wires&max_decodes=3&loop_id={lp}"),
            None,
        ),
    ] {
        let (status, _, page) = posted(&o, who, path, Some(body.clone())).await.unwrap();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path} {body}: {page}");
        crate::surfaces::assert_framed(&page);
        let page = decoded(&page);
        assert!(page.contains(FORM_REFUSED), "{path} {body}: {page}");
        assert!(page.contains("?open=loops"), "{path} {body}: {page}");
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
    assert!(
        decoded(&page).contains(&heading(REMOVE_HEADS.landed)),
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

/// **An install lays the version its button named** (Spec 6.5, act d; the
/// Planner's review of #475): a version saved after the column was drawn
/// is not the one laid, and the answer names the version laid; an
/// identity no saved version of the agent holds is 404 on the framed
/// page, with nothing sent.
///
/// Perturbation (measured 2026-12-18): install the head at post time, and
/// the frame carries the later version's bytes.
#[tokio::test]
async fn an_install_lays_the_version_its_button_named() {
    let Some(mut o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let (first, later) = ("# first\nloop = 1\n", "# later\nloop = 2\n");
    saved(&s, &o.bea, &karl, 0, first).await;
    let session = o.bea_session.clone();
    let (_, column_page) = column(&o, &session).await;
    assert!(
        column_page.contains("Install the saved version 1"),
        "{column_page}"
    );
    let loop_id = offered(&column_page);
    saved(&s, &o.bea, &karl, 1, later).await;

    let asked = posted(
        &o,
        &session,
        "install",
        Some(format!("name=triage&max_decodes=8&loop_id={loop_id}")),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, bytes, .. } => {
            assert_eq!(bytes.decode().unwrap(), first.as_bytes());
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
                serde_json::json!({"kind": "loop_installed", "sha256": sha256_hex(first.as_bytes()),
                    "bytes": first.len(), "name": "triage", "max_decodes": 8}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        decoded(&page).contains("bytes, the saved version 1."),
        "{page}"
    );

    let (status, _, page) = posted(
        &o,
        &session,
        "install",
        Some("name=triage&max_decodes=8&loop_id=lp-0123456789abcdef".into()),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::NOT_FOUND, "{page}");
    crate::surfaces::assert_framed(&page);
    assert!(decoded(&page).contains(NO_SUCH_VERSION), "{page}");
    nothing_asked(&mut o.admin_con).await;
}

/// **The column lists the latest load's loops** (Spec 6.5, act d): with no
/// load in the window it says so; a load naming loops is listed under its
/// head, each loop's name, file, digest and cap; a later load naming none
/// says its service speaks below version 10.
#[tokio::test]
async fn the_column_lists_the_latest_loads_loops() {
    let Some(o) = rig().await else { return };
    let session = o.bea_session.clone();
    let (status, page) = column(&o, &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(LOOP_NO_LOAD), "{page}");

    let bb = sha256_hex(b"b");
    o.rig.listener.windows().ingest(
        &o.karl,
        load(
            0,
            serde_json::json!([{"name": "triage", "file": "b.lua", "sha256": bb, "max_decodes": 3}]),
        ),
    );
    let (_, page) = column(&o, &session).await;
    assert!(page.contains(LATEST_LOAD_RAN), "{page}");
    assert!(
        page.contains(&format!("triage: b.lua, sha256 {bb}, max_decodes 3")),
        "{page}"
    );

    o.rig
        .listener
        .windows()
        .ingest(&o.karl, load(1, serde_json::json!([])));
    let (_, page) = column(&o, &session).await;
    assert!(page.contains(LOAD_NAMES_NO_LOOPS), "{page}");
    assert!(!page.contains(LATEST_LOAD_RAN), "{page}");
}

/// **admin's refusal is said in its words** (Spec 6.5, act d) on the
/// list, a removal and an install, and an install's answer says gate-con
/// was not asked; each is headed as answered, never as the ask done.
///
/// Perturbation (measured 2026-12-20): head every answer by its ask's
/// own heading, as before, and the refused install is headed installed.
#[tokio::test]
async fn admins_refusal_is_said_in_its_words() {
    let Some(mut o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;
    let session = o.bea_session.clone();
    let words = "admin's refusal, in its words: refused_by_this_test";

    let asked = posted(&o, &session, "list", None);
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::ListLoops { id, .. } => id,
        other => panic!("expected the list, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: false,
            loops: None,
            outcome: Some(refusal("read-loop")),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains(words), "{page}");
    // **An answer that refused is never headed as the ask done** (#486's
    // review round 2).
    assert!(
        decoded(&page).contains(&heading(LIST_HEADS.answered)),
        "{page}"
    );

    let asked = posted(&o, &session, "remove", Some("name=triage".into()));
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::RemoveLoop { id, .. } => id,
        other => panic!("expected the removal, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(refusal("remove-loop")),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains(words), "{page}");
    assert!(
        decoded(&page).contains(&heading(REMOVE_HEADS.answered)),
        "{page}"
    );

    let (_, column_page) = column(&o, &session).await;
    let loop_id = offered(&column_page);
    let asked = posted(
        &o,
        &session,
        "install",
        Some(format!("name=triage&max_decodes=8&loop_id={loop_id}")),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(refusal("install-loop")),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(page.contains(words), "{page}");
    assert!(page.contains(&gate_said(&Gate::NotAsked)), "{page}");
    assert!(page.contains(&heading(INSTALL_HEADS.answered)), "{page}");
    assert!(!page.contains(&heading(INSTALL_HEADS.landed)), "{page}");
}

/// **Sent and not confirmed is 502, and no refusal** (Spec 6.5, act d):
/// an install admin-con answers `unknown` says it may have laid the file
/// and that gate-con was not asked; a removal says it was sent and not
/// confirmed.
#[tokio::test]
async fn sent_and_not_confirmed_is_said_as_such() {
    let Some(mut o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;
    let session = o.bea_session.clone();
    let unknown = || {
        Some(VerbFault {
            kind: VerbFault::UNKNOWN.into(),
            message: "the answer was lost".into(),
        })
    };

    let (_, column_page) = column(&o, &session).await;
    let loop_id = offered(&column_page);
    let asked = posted(
        &o,
        &session,
        "install",
        Some(format!("name=triage&max_decodes=8&loop_id={loop_id}")),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: None,
            error: unknown(),
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    let page = decoded(&page);
    assert!(page.contains(NOT_CONFIRMED), "{page}");
    assert!(page.contains(GATE_NOT_ASKED_UNCONFIRMED), "{page}");
    assert!(page.contains(&heading(INSTALL_HEADS.unanswered)), "{page}");

    let asked = posted(&o, &session, "remove", Some("name=triage".into()));
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::RemoveLoop { id, .. } => id,
        other => panic!("expected the removal, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: None,
            error: unknown(),
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(decoded(&page).contains("sent and not confirmed"), "{page}");
    assert!(
        decoded(&page).contains(&heading(REMOVE_HEADS.unanswered)),
        "{page}"
    );
}

/// **An ask past the page's wait is 202** (Spec 6.5, act d): the page
/// answers at the silence bound and says the ask runs on.
#[tokio::test]
async fn an_ask_past_the_pages_wait_is_accepted() {
    let Some(mut o) = operated_saying_with(
        &CEILING,
        &[capability::LOOP, capability::NAMED],
        std::time::Duration::from_secs(4),
    )
    .await
    else {
        return;
    };
    let session = o.bea_session.clone();
    let mut asked = posted(&o, &session, "list", None);
    match next_frame(&mut o.admin_con).await {
        ToClient::ListLoops { .. } => {}
        other => panic!("expected the list, got {other:?}"),
    }
    // admin-con kept alive past the bound, so the page's wait ends first.
    let (status, _, page) = loop {
        tokio::select! {
            done = &mut asked => break done.unwrap(),
            _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                o.admin_con.send(FromClient::Heartbeat).await;
            }
        }
    };
    assert_eq!(status, StatusCode::ACCEPTED, "{page}");
    assert!(decoded(&page).contains(PAST_THE_WAIT), "{page}");
    assert!(
        decoded(&page).contains(&heading(LIST_HEADS.unanswered)),
        "{page}"
    );
}

/// **An ask refused before it reaches admin-con is headed not asked**
/// (Spec 6.5, act d; #486's review round 2): a removal outside the
/// ceiling admin-con declared is refused by the listener, 403, and the
/// page says the loop was not removed, never that it was or that its
/// answer was not read.
///
/// Perturbation (measured 2026-12-20): head every answer by its ask's
/// own heading, as before, and this page says the loop was removed.
#[tokio::test]
async fn an_ask_refused_before_admin_con_is_headed_not_asked() {
    let Some(mut o) = operated_saying(&["show"], &[capability::LOOP, capability::NAMED]).await
    else {
        return;
    };
    let session = o.bea_session.clone();
    let (status, _, page) = posted(&o, &session, "remove", Some("name=triage".into()))
        .await
        .unwrap();
    let page = decoded(&page);
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(page.contains("not asked: "), "{page}");
    assert!(page.contains(&heading(REMOVE_HEADS.not_asked)), "{page}");
    assert!(!page.contains(&heading(REMOVE_HEADS.landed)), "{page}");
    nothing_asked(&mut o.admin_con).await;
}

/// **The grant of `install-loop` is judged before the version** (Spec 6.5,
/// act d; #489): an observer, whose roles on the agent do not carry the
/// line, posting an install of a version never saved and of one saved is
/// refused 403 on the framed page with one refusal record each, saying the
/// grant's lack and nothing of the version; nothing is asked.
///
/// Perturbation (measured 2026-12-20): judge the grant on `show`, a line
/// the observer holds, and the version never saved is answered 404.
#[tokio::test]
async fn the_grant_of_install_loop_is_judged_before_the_version() {
    let Some(mut o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;
    let head = s.loop_head(&karl).await.unwrap().unwrap().loop_id;
    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    for version in ["lp-0123456789abcdef".to_owned(), head] {
        let before = audited(&o).await;
        let (status, _, page) = posted(
            &o,
            &cat_session,
            "install",
            Some(format!("name=triage&max_decodes=8&loop_id={version}")),
        )
        .await
        .unwrap();
        assert_eq!(status, StatusCode::FORBIDDEN, "{version}: {page}");
        crate::surfaces::assert_framed(&page);
        let page = decoded(&page);
        assert!(
            page.contains(crate::surfaces::cycle_loops::INSTALL_NOT_GRANTED),
            "{page}"
        );
        assert!(!page.contains(NO_SUCH_VERSION), "{page}");
        assert_eq!(audited(&o).await, before + 1, "{version}");
    }
    nothing_asked(&mut o.admin_con).await;
}

/// **The store refuses an install that names no saved version** (Spec 7.4,
/// migration `0045`), past the page's own look: an identity never saved, and
/// a saved version named with another digest, write no row.
///
/// Perturbation: drop the migration's trigger in the test's own store, and
/// both rows land.
#[tokio::test]
async fn the_store_refuses_an_install_that_names_no_saved_version() {
    let Some(o) = rig().await else { return };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let text = "loop = 1\n";
    saved(&s, &o.bea, &karl, 0, text).await;
    let head = s.loop_head(&karl).await.unwrap().unwrap().loop_id;
    let never = s.mint_key("lp").await.unwrap();
    for (version, of) in [(&never, text), (&head, "loop = 9\n")] {
        let first = s.mint_key("au").await.unwrap();
        let sha256 = sha256_hex(of.as_bytes());
        let refused = s
            .record_named_loop_install(
                &first,
                &karl,
                &o.bea,
                version,
                &sha256,
                9,
                Some("triage"),
                Some(3),
            )
            .await
            .expect_err("the install's row landed");
        assert!(
            format!("{refused:#}").contains("an install names a saved version"),
            "{refused:#}"
        );
    }
}
