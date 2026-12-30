//! conforms: web-a-staged-request-is-carried-out-by-a-persons-click-alone
//!
//! **A session stages, and a person installs** (Spec 2.17, 2.8 and 6.5; the
//! operator's ruling of 2026-12-24): the request's table and its one end,
//! the person's Install, Remove and Dismiss on the agent page tied to the
//! request, the drops at a switch and a retirement, and the Agents list's
//! count, against the real store and listener and a fake admin-con at the
//! frame level. A request is staged here through the store's own write, as
//! the door's staging makes it, under the hooks' principal. No test reaches
//! an agent or Claude Code.

use axum::http::StatusCode;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::host;
use crate::link::admin_service::sha256_hex;
use crate::link::frames::{FromClient, Plane, ToClient, VerbOutcome, capability};
use crate::page_words::decoded;
use crate::passkeys_tests::authenticator;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::hooks::Path as HeldPath;
use crate::store::key::AgentId;
use crate::store::loop_request::{Kind, Refused, STAGE_ACTION, Stage, Staged};
use crate::store::test_rows::{saved, session_of};
use crate::surfaces::cycle_loops::{DISMISS_NOT_GRANTED, NO_SUCH_REQUEST, NOT_THE_REQUEST, RAN_ON};
use crate::verbs_tests::{Operated, operated_saying, operated_saying_with};

const CEILING: [&str; 4] = ["show", "install-loop", "read-loop", "remove-loop"];
const SESSION: &str = "0f8e3c2a-1b4d-4e5f-9a6b-7c8d9e0f1a2b";
const TEXT: &str = "# triage\nloop = 3\n";

async fn rig() -> Option<Operated> {
    operated_saying(&CEILING, &[capability::LOOP, capability::NAMED]).await
}

fn karl(o: &Operated) -> AgentId {
    o.karl.parse().unwrap()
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

/// **Admin's answer to the staged install of `TEXT`**, in the shape the
/// listener's landing reads.
fn installed() -> serde_json::Value {
    serde_json::json!({"kind": "loop_installed", "sha256": sha256_hex(TEXT.as_bytes()),
        "bytes": TEXT.len(), "name": "triage", "max_decodes": 3})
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

/// **The agent switched to the hooks by ada**, through the switch's own
/// write, ada granted `operator` for it.
async fn on_hooks(o: &Operated) {
    let s = o.rig.store();
    let granted = host::grant_add(s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let first = s
        .audit_first(ada(o), Target::Agent(&o.karl), "agent path")
        .await
        .unwrap();
    let written = s
        .agent_path_write(
            &o.ada,
            session_of(s, &o.ada).await,
            &first,
            &karl(o),
            HeldPath::Hooks,
            0,
        )
        .await
        .unwrap();
    assert!(written.is_ok(), "{written:?}");
}

fn ada(o: &Operated) -> Principal<'_> {
    Principal::Person {
        person_id: &o.ada,
        method: PersonMethod::Session,
    }
}

/// **A staging as the door writes it**: its first record as `person` by
/// the hooks, then the store's write.
async fn stage(
    o: &Operated,
    person: &str,
    kind: Kind,
    name: &str,
    install: Option<(u64, &str)>,
) -> Result<Staged, Refused> {
    let s = o.rig.store();
    let target = match install {
        Some((_, loop_id)) => Target::Loop(loop_id),
        None => Target::Agent(&o.karl),
    };
    let first = s
        .audit_first(
            Principal::Hooks {
                person_id: person,
                session: SESSION,
            },
            target,
            STAGE_ACTION,
        )
        .await
        .unwrap();
    s.stage_loop_request(&Stage {
        agent: &karl(o),
        person,
        session: SESSION,
        kind,
        name,
        max_decodes: install.map(|(cap, _)| cap),
        loop_id: install.map(|(_, id)| id),
        first: &first,
    })
    .await
    .unwrap()
}

/// The saved head's identity, a version saved first where none is.
async fn version(o: &Operated, text: &str) -> String {
    let s = o.rig.store();
    let read = s
        .loop_head(&karl(o))
        .await
        .unwrap()
        .map_or(0, |h| h.version);
    saved(s, &o.bea, &karl(o), read, text).await;
    s.loop_head(&karl(o)).await.unwrap().unwrap().loop_id
}

/// An install request of `triage` at 3 staged by bea.
async fn install_request(o: &Operated) -> (String, String) {
    let loop_id = version(o, TEXT).await;
    let staged = stage(o, &o.bea, Kind::Install, "triage", Some((3, &loop_id)))
        .await
        .unwrap();
    (staged.request_id, loop_id)
}

fn posted(
    o: &Operated,
    session: &str,
    path: &str,
    form: String,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri) = (
        o.rig.app.clone(),
        session.to_owned(),
        format!("/agents/{}/cycle/loops/{path}", o.karl),
    );
    tokio::spawn(async move { send_as(&app, "POST", &uri, Some(form), &session).await })
}

async fn staged_column(o: &Operated, session: &str) -> (StatusCode, String) {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/cycle?open=staged", o.karl),
        None,
        session,
    )
    .await;
    (status, decoded(&page))
}

async fn end_of(o: &Operated, request: &str) -> Option<(String, Option<String>)> {
    sqlx::query_as("SELECT ended, ended_by FROM loop_request WHERE request_id = $1")
        .bind(request)
        .fetch_one(&o.rig.store().pool)
        .await
        .map(|(ended, by): (Option<String>, Option<String>)| ended.map(|e| (e, by)))
        .unwrap()
}

async fn count(o: &Operated, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap()
}

/// The error of `statement` on the request `id`, rolled back.
async fn refused_sql(o: &Operated, statement: &str, id: &str) -> Option<String> {
    let mut tx = o.rig.store().pool.begin().await.unwrap();
    let result = sqlx::query(sqlx::AssertSqlSafe(statement.to_owned()))
        .bind(id)
        .execute(&mut *tx)
        .await;
    tx.rollback().await.unwrap();
    result.err().map(|e| e.to_string())
}

/// **One request of an agent and a loop name is open at a time, and each
/// ends once** (Spec 2.17; migration `0086`): a later staging of the name,
/// of the other kind, ends the open one `replaced`, naming its successor,
/// in its own write; an ended request's end is never written again; no
/// request is deleted; a second open request of the name is refused by the
/// store; and a request naming no saved version of the agent is refused.
///
/// Perturbation: end no open request at a staging, and the store's index
/// refuses the second staging of the name.
#[tokio::test]
async fn one_request_of_a_name_is_open_and_each_ends_once() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let (first, _) = install_request(&o).await;
    let second = stage(&o, &o.bea, Kind::Removal, "triage", None)
        .await
        .unwrap();
    let replaced = second.replaced.expect("the install is replaced");
    assert_eq!(replaced.request_id, first);
    let (ended, replaced_by): (Option<String>, Option<String>) =
        sqlx::query_as("SELECT ended, replaced_by FROM loop_request WHERE request_id = $1")
            .bind(&first)
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap();
    assert_eq!(ended.as_deref(), Some("replaced"));
    assert_eq!(replaced_by.as_deref(), Some(second.request_id.as_str()));
    let open = o.rig.store().open_loop_requests(&karl(&o)).await.unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].kind, Kind::Removal);
    // Another name stands beside it.
    stage(&o, &o.bea, Kind::Removal, "other", None)
        .await
        .unwrap();
    assert_eq!(
        o.rig
            .store()
            .open_loop_requests(&karl(&o))
            .await
            .unwrap()
            .len(),
        2
    );
    let again = refused_sql(
        &o,
        "UPDATE loop_request SET ended = 'dismissed', ended_at = now(), \
         ended_by = 'au-0000000000000000' WHERE request_id = $1",
        &first,
    )
    .await;
    assert!(
        again
            .as_deref()
            .is_some_and(|e| e.contains("never written again")),
        "{again:?}"
    );
    let deleted = refused_sql(&o, "DELETE FROM loop_request WHERE request_id = $1", &first).await;
    assert!(
        deleted.as_deref().is_some_and(|e| e.contains("is kept")),
        "{deleted:?}"
    );
    let twice = refused_sql(
        &o,
        "INSERT INTO loop_request (request_id, agent_id, kind, name, person_id, \
         claimed_session, first_record) SELECT 'lq-00000000000000aa', agent_id, 'removal', \
         name, person_id, claimed_session, 'au-00000000000000aa' FROM loop_request \
         WHERE request_id = $1",
        &second.request_id,
    )
    .await;
    assert!(
        twice
            .as_deref()
            .is_some_and(|e| e.contains("loop_request_one_open")),
        "{twice:?}"
    );
    // **A version of no agent's or another's is no request.**
    assert_eq!(
        stage(
            &o,
            &o.bea,
            Kind::Install,
            "triage",
            Some((3, "lp-0000000000000000"))
        )
        .await,
        Err(Refused::NoSuchVersion)
    );
    let unsaved = refused_sql(
        &o,
        "INSERT INTO loop_request (request_id, agent_id, kind, name, max_decodes, loop_id, \
         person_id, claimed_session, first_record) SELECT 'lq-00000000000000ab', agent_id, \
         'install', 'fresh', 3, 'lp-0000000000000000', person_id, claimed_session, \
         'au-00000000000000ab' FROM loop_request WHERE request_id = $1",
        &second.request_id,
    )
    .await;
    assert!(
        unsaved
            .as_deref()
            .is_some_and(|e| e.contains("names a saved version")),
        "{unsaved:?}"
    );
}

/// **A staging writes nothing where the hooks do not hold the agent, or
/// its person holds no `operator`** (Spec 2.17), its own check under its
/// transaction.
#[tokio::test]
async fn a_staging_is_refused_off_the_hooks_and_without_operator() {
    let Some(o) = rig().await else { return };
    assert_eq!(
        stage(&o, &o.bea, Kind::Removal, "triage", None).await,
        Err(Refused::NotHooks)
    );
    on_hooks(&o).await;
    let removed = host::grant_remove(o.rig.store(), &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    assert_eq!(
        stage(&o, &o.bea, Kind::Removal, "triage", None).await,
        Err(Refused::AuthorityGone)
    );
    assert!(
        o.rig
            .store()
            .open_loop_requests(&karl(&o))
            .await
            .unwrap()
            .is_empty()
    );
}

/// **A try names its request and asks its stored fields** (Spec 2.17;
/// migration `0086`): an install's record naming a request whose version,
/// name or cap differ is refused by the store, as a removal's naming
/// another name, and a matching one stands.
#[tokio::test]
async fn a_try_asks_its_requests_stored_fields() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let s = o.rig.store();
    let (request, loop_id) = install_request(&o).await;
    let sha = sha256_hex(TEXT.as_bytes());
    let mut tried = 0;
    for (name, cap, ok) in [
        ("triage", 4, false),
        ("other", 3, false),
        ("triage", 3, true),
    ] {
        tried += 1;
        let first = format!("au-00000000000001{tried:02x}");
        let written = s
            .record_requested_loop_install(
                &first,
                &karl(&o),
                &o.bea,
                &loop_id,
                &sha,
                TEXT.len(),
                Some(name),
                Some(cap),
                Some(&request),
            )
            .await;
        assert_eq!(written.is_ok(), ok, "{name} {cap}: {written:?}");
    }
    let removal = stage(&o, &o.bea, Kind::Removal, "gone", None)
        .await
        .unwrap();
    let wrong = s
        .record_loop_removal(
            "au-0000000000000201",
            &karl(&o),
            &o.bea,
            "other",
            Some(&removal.request_id),
        )
        .await;
    assert!(
        wrong
            .as_ref()
            .is_err_and(|e| format!("{e:#}").contains("asks its stored name")),
        "{wrong:?}"
    );
}

/// **A staged install is carried out by a person's click alone, and its
/// post is tied to its request** (Spec 2.17, 6.5): the column draws the
/// request with Install and Dismiss for bea, who holds `install-loop`; the
/// post naming the request asks the stored version, name and cap; the
/// try's row names the request; admin's `ok` ends it `installed`, naming
/// the try's first record; and a post naming it again is 409 with nothing
/// sent.
///
/// Perturbation: end the request at any outcome, or at none, and the
/// refused install below ends it.
#[tokio::test]
async fn a_staged_install_is_installed_by_a_persons_click_and_ends_installed() {
    let Some(mut o) = rig().await else { return };
    on_hooks(&o).await;
    let (request, loop_id) = install_request(&o).await;
    let (status, page) = staged_column(&o, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(&request), "{page}");
    assert!(
        page.contains(&format!("name=\"request\" value=\"{request}\"")),
        "{page}"
    );
    assert!(page.contains(">Install</button>"), "{page}");
    assert!(page.contains(">Dismiss</button>"), "{page}");
    let form = format!("request={request}&loop_id={loop_id}&name=triage&max_decodes=3");
    // **A refusal leaves it open.**
    let asked = posted(&o, &o.bea_session, "install", form.clone());
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer(
                "install-loop",
                1,
                serde_json::json!({"kind": "refused_by_this_test"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(end_of(&o, &request).await, None, "a refusal ends nothing");
    // **The stored fields asked, and `ok` ends it.**
    let asked = posted(&o, &o.bea_session, "install", form.clone());
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop {
            id,
            name,
            max_decodes,
            sha256,
            ..
        } => {
            assert_eq!((name.as_deref(), max_decodes), (Some("triage"), Some(3)));
            assert_eq!(sha256, sha256_hex(TEXT.as_bytes()));
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer("install-loop", 0, installed())),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let (ended, by) = end_of(&o, &request).await.expect("the request ended");
    assert_eq!(ended, "installed");
    let tries: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT i.first_record, o.outcome FROM loop_install i \
         LEFT JOIN audit o ON o.answers = i.first_record \
         WHERE i.request_id = $1 ORDER BY i.asked_at",
    )
    .bind(&request)
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap();
    assert_eq!(tries.len(), 2, "both tries name the request");
    assert_eq!(tries[0].1.as_deref(), Some("failed"));
    assert_eq!(
        (Some(tries[1].0.clone()), tries[1].1.as_deref()),
        (by, Some("ok"))
    );
    let (status, _, page) = posted(&o, &o.bea_session, "install", form).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(decoded(&page).contains("ended installed"), "{page}");
    nothing_asked(&mut o.admin_con).await;
}

/// **A post whose request is not open, or whose fields differ from the
/// stored ones, sends nothing** (Spec 2.17): a request replaced by a later
/// staging is 409 saying so, a cap or a version other than the stored one
/// is 409, and an identity no request of the agent holds is 404, each with
/// no frame and no record.
///
/// Perturbation: ask the posted fields where they differ, and the install
/// at another cap is sent.
#[tokio::test]
async fn a_post_off_its_request_sends_nothing() {
    let Some(mut o) = rig().await else { return };
    on_hooks(&o).await;
    let (request, loop_id) = install_request(&o).await;
    let before = count(&o, "SELECT count(*) FROM audit").await;
    for (form, status, said) in [
        (
            format!("request={request}&loop_id={loop_id}&name=triage&max_decodes=4"),
            StatusCode::CONFLICT,
            NOT_THE_REQUEST,
        ),
        (
            format!("request={request}&loop_id={loop_id}&name=other&max_decodes=3"),
            StatusCode::CONFLICT,
            NOT_THE_REQUEST,
        ),
        (
            format!("request=lq-00000000000000ff&loop_id={loop_id}&name=triage&max_decodes=3"),
            StatusCode::NOT_FOUND,
            NO_SUCH_REQUEST,
        ),
    ] {
        let (got, _, page) = posted(&o, &o.bea_session, "install", form).await.unwrap();
        assert_eq!(got, status, "{page}");
        assert!(decoded(&page).contains(said), "{page}");
    }
    let later = version(&o, "# triage\nloop = 4\n").await;
    stage(&o, &o.bea, Kind::Install, "triage", Some((3, &later)))
        .await
        .unwrap();
    let before = before + 2;
    let (got, _, page) = posted(
        &o,
        &o.bea_session,
        "install",
        format!("request={request}&loop_id={loop_id}&name=triage&max_decodes=3"),
    )
    .await
    .unwrap();
    assert_eq!(got, StatusCode::CONFLICT, "{page}");
    assert!(decoded(&page).contains("ended replaced"), "{page}");
    // The save's two records and the staging's two stand; the posts wrote
    // none.
    assert_eq!(
        count(&o, "SELECT count(*) FROM audit").await,
        before + 2,
        "the posts wrote no record"
    );
    nothing_asked(&mut o.admin_con).await;
}

/// **An install past the page's wait ends its request at admin's answer**
/// (Spec 2.17): the page answers 202, and the listener's outcome write,
/// which nobody waits for, ends the request `installed`.
#[tokio::test]
async fn an_install_answered_after_a_202_ends_its_request() {
    let Some(mut o) = operated_saying_with(
        &CEILING,
        &[capability::LOOP, capability::NAMED],
        std::time::Duration::from_secs(4),
    )
    .await
    else {
        return;
    };
    on_hooks(&o).await;
    let (request, loop_id) = install_request(&o).await;
    let mut asked = posted(
        &o,
        &o.bea_session,
        "install",
        format!("request={request}&loop_id={loop_id}&name=triage&max_decodes=3"),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    let (status, _, page) = loop {
        tokio::select! {
            done = &mut asked => break done.unwrap(),
            _ = tokio::time::sleep(std::time::Duration::from_millis(500)) => {
                o.admin_con.send(FromClient::Heartbeat).await;
            }
        }
    };
    assert_eq!(status, StatusCode::ACCEPTED, "{page}");
    assert_eq!(end_of(&o, &request).await, None);
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer("install-loop", 0, installed())),
            error: None,
        })
        .await;
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        if let Some((ended, _)) = end_of(&o, &request).await {
            assert_eq!(ended, "installed");
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the request stays open"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// **A staged removal is carried out by a person's click alone** (Spec
/// 2.17, 6.5): Remove and Dismiss stand beside it for bea, who holds
/// `remove-loop`, and for an observer neither; the post asks the stored
/// name, its row names the request, and admin's `ok` ends it `removed`.
#[tokio::test]
async fn a_staged_removal_is_removed_by_a_persons_click_and_ends_removed() {
    let Some(mut o) = rig().await else { return };
    on_hooks(&o).await;
    let s = o.rig.store().clone();
    let request = stage(&o, &o.bea, Kind::Removal, "triage", None)
        .await
        .unwrap()
        .request_id;
    let (_, page) = staged_column(&o, &o.bea_session).await;
    assert!(page.contains(">Remove</button>"), "{page}");
    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, page) = staged_column(&o, &cat_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&request),
        "drawn to every grant holder: {page}"
    );
    assert!(!page.contains(">Remove</button>"), "{page}");
    assert!(!page.contains(">Dismiss</button>"), "{page}");
    let asked = posted(
        &o,
        &o.bea_session,
        "remove",
        format!("request={request}&name=triage"),
    );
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
    assert_eq!(
        end_of(&o, &request).await.map(|(e, _)| e).as_deref(),
        Some("removed")
    );
    assert_eq!(
        count(
            &o,
            &format!("SELECT count(*) FROM laid_loop_removal WHERE request_id = '{request}'")
        )
        .await,
        1
    );
    let (status, _, page) = posted(
        &o,
        &o.bea_session,
        "remove",
        format!("request={request}&name=other"),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    nothing_asked(&mut o.admin_con).await;
}

/// **A Dismiss is a person's audited write** (Spec 2.17): with no grant,
/// 404 as an unknown agent with one refusal record; an unknown request 404
/// with none; a holder of no `install-loop` who did not stage it, 403 with
/// one; the stager without the grant, and bea with it, dismiss, the first
/// record `loop dismiss` on the staged version and its `ok` with the end;
/// and a request no longer open is 409, its first record `failed`. A
/// Dismiss sends nothing.
///
/// Perturbation: drop the stager's exception, and cat's Dismiss of the
/// request cat staged is refused 403.
#[tokio::test]
async fn a_dismiss_is_a_persons_audited_write() {
    let Some(mut o) = rig().await else { return };
    on_hooks(&o).await;
    let s = o.rig.store().clone();
    let (request, loop_id) = install_request(&o).await;
    let refusals = |who: String| {
        let s = s.clone();
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM audit WHERE action = 'loop dismiss' \
                 AND refusal IS NOT NULL AND person_id = $1",
            )
            .bind(who)
            .fetch_one(&s.pool)
            .await
            .unwrap()
        }
    };
    let (dan, dan_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "dan").await;
    let (status, _, _) = posted(&o, &dan_session, "dismiss", format!("request={request}"))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(refusals(dan).await, 1);
    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, _) = posted(
        &o,
        &cat_session,
        "dismiss",
        "request=lq-00000000000000ff".into(),
    )
    .await
    .unwrap();
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        refusals(cat.clone()).await,
        0,
        "an unknown request: no record"
    );
    let (status, _, page) = posted(&o, &cat_session, "dismiss", format!("request={request}"))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(decoded(&page).contains(DISMISS_NOT_GRANTED), "{page}");
    assert_eq!(refusals(cat.clone()).await, 1);
    // **The stager dismisses without the grant.**
    let granted = host::grant_add(&s, &cat, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let other = stage(&o, &cat, Kind::Install, "other", Some((2, &loop_id)))
        .await
        .unwrap()
        .request_id;
    let removed = host::grant_remove(&s, &cat, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    let (_, page) = staged_column(&o, &cat_session).await;
    assert!(
        page.contains(&format!(
            "action=\"/agents/{}/cycle/loops/dismiss\"><input type=\"hidden\" name=\"request\" value=\"{other}\"",
            o.karl
        )),
        "{page}"
    );
    let (status, headers, page) = posted(&o, &cat_session, "dismiss", format!("request={other}"))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    assert!(
        headers[axum::http::header::LOCATION]
            .to_str()
            .unwrap()
            .ends_with("?open=staged")
    );
    assert_eq!(
        end_of(&o, &other).await.map(|(e, _)| e).as_deref(),
        Some("dismissed")
    );
    // **bea's Dismiss, recorded, and a second one 409.**
    let (status, _, page) = posted(&o, &o.bea_session, "dismiss", format!("request={request}"))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    let (ended, by) = end_of(&o, &request).await.unwrap();
    assert_eq!(ended, "dismissed");
    let (target, outcome): (String, Option<String>) = sqlx::query_as(
        "SELECT f.target_id, o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
         WHERE f.audit_id = $1",
    )
    .bind(by.unwrap())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        (target.as_str(), outcome.as_deref()),
        (loop_id.as_str(), Some("ok"))
    );
    let (status, _, page) = posted(&o, &o.bea_session, "dismiss", format!("request={request}"))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(decoded(&page).contains("ended dismissed"), "{page}");
    let failed: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
         WHERE f.action = 'loop dismiss' AND f.person_id = $1 AND f.answers IS NULL \
         AND f.refusal IS NULL ORDER BY f.at, f.audit_id",
    )
    .bind(&o.bea)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(failed, [Some("ok".to_owned()), Some("failed".to_owned())]);
    nothing_asked(&mut o.admin_con).await;
}

/// **A request is listed once, whatever ends as it is read** (Spec 2.17;
/// CodeRabbit's review of #531): forty requests ended one after another
/// while the lists are read again and again, and every read holds each of
/// the forty in one list alone, open or ended. `brief` and the staged
/// column both read them here.
///
/// Perturbation: read the open and the ended by a statement each in
/// `Store::loop_requests_listed`, and a read holds one in both.
#[tokio::test]
async fn a_request_that_ends_as_the_lists_are_read_is_in_one_alone() {
    const MANY: usize = 40;
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let (s, agent) = (o.rig.store(), karl(&o));
    let name = |n: usize| format!("gone-{n:02}");
    for n in 0..MANY {
        stage(&o, &o.bea, Kind::Removal, &name(n), None)
            .await
            .unwrap();
    }
    let done = std::cell::Cell::new(false);
    let ends = async {
        for n in 0..MANY {
            let first = s
                .audit_first(
                    Principal::Hooks {
                        person_id: &o.bea,
                        session: SESSION,
                    },
                    Target::Agent(&o.karl),
                    "loop withdraw",
                )
                .await
                .unwrap();
            s.withdraw_loop_request(&agent, &o.bea, &name(n), &first)
                .await
                .unwrap()
                .unwrap();
        }
        done.set(true);
    };
    let reads = async {
        let mut between = 0;
        while !done.get() {
            let (open, ended) = s
                .loop_requests_listed(&agent, i64::try_from(MANY).unwrap())
                .await
                .unwrap();
            assert!(open.iter().all(|r| r.end.is_none()));
            assert!(ended.iter().all(|r| r.end.is_some()));
            let ids: std::collections::BTreeSet<&str> = open
                .iter()
                .chain(&ended)
                .map(|r| r.request_id.as_str())
                .collect();
            assert_eq!(open.len() + ended.len(), ids.len(), "one in both lists");
            assert_eq!(ids.len(), MANY, "one in neither list");
            between += usize::from(!open.is_empty() && !ended.is_empty());
        }
        between
    };
    let ((), between) = tokio::join!(ends, reads);
    assert!(between > 0, "no read fell among the ends");
}

/// **A try in flight when its request ends runs on, and the lane says so**
/// (Spec 2.17): an install asked from a request a Dismiss ends before
/// admin answers lands `ok`, ends nothing, and the ended request on the
/// column says its try ran on. **Before that outcome the column says the
/// try has none, and no more** (CodeRabbit's review of #531), since nothing
/// recorded says it outlived the request.
///
/// Perturbations: say a try with no outcome ran on, and the column says so
/// before the answer; say it of no try, and the line is missing after it.
#[tokio::test]
async fn a_try_whose_request_ended_runs_on_and_the_lane_says_so() {
    let Some(mut o) = rig().await else { return };
    on_hooks(&o).await;
    let (request, loop_id) = install_request(&o).await;
    let asked = posted(
        &o,
        &o.bea_session,
        "install",
        format!("request={request}&loop_id={loop_id}&name=triage&max_decodes=3"),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    let (status, _, page) = posted(&o, &o.bea_session, "dismiss", format!("request={request}"))
        .await
        .unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    let (_, page) = staged_column(&o, &o.bea_session).await;
    assert!(page.contains("UTC: no outcome yet"), "{page}");
    assert!(!page.contains(RAN_ON), "{page}");
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer("install-loop", 0, installed())),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(
        end_of(&o, &request).await.map(|(e, _)| e).as_deref(),
        Some("dismissed")
    );
    let (_, page) = staged_column(&o, &o.bea_session).await;
    assert!(page.contains(RAN_ON), "{page}");
}

/// **The requests are dropped when the agent leaves the hooks or is
/// retired** (Spec 2.17): a switch to `column` ends every open request
/// `dropped` in its version's write, naming the switch's first record; a
/// retirement on the web, and the host's revocation of the last live
/// plane, end them `dropped` in their own write, naming theirs; and a write
/// that would retire the agent naming no record is refused while a request
/// stands open.
///
/// Perturbation: drop nothing at the switch, and its requests stay open.
#[tokio::test]
async fn the_requests_drop_at_a_switch_and_at_a_retirement() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let s = o.rig.store().clone();
    let one = stage(&o, &o.bea, Kind::Removal, "one", None)
        .await
        .unwrap()
        .request_id;
    let first = s
        .audit_first(ada(&o), Target::Agent(&o.karl), "agent path")
        .await
        .unwrap();
    let written = s
        .agent_path_write(
            &o.ada,
            session_of(&s, &o.ada).await,
            &first,
            &karl(&o),
            HeldPath::Column,
            1,
        )
        .await
        .unwrap();
    assert!(written.is_ok(), "{written:?}");
    assert_eq!(
        end_of(&o, &one).await,
        Some(("dropped".to_owned(), Some(first)))
    );
    // **The host's revocation of the last live plane.**
    let first = s
        .audit_first(ada(&o), Target::Agent(&o.karl), "agent path")
        .await
        .unwrap();
    let written = s
        .agent_path_write(
            &o.ada,
            session_of(&s, &o.ada).await,
            &first,
            &karl(&o),
            HeldPath::Hooks,
            2,
        )
        .await
        .unwrap();
    assert!(written.is_ok(), "{written:?}");
    let two = stage(&o, &o.bea, Kind::Removal, "two", None)
        .await
        .unwrap()
        .request_id;
    // An unrecorded write that would retire the agent is refused.
    let row = s.agent(&karl(&o)).await.unwrap().unwrap();
    s.revoke_credential(&row, Plane::Gate, None).await.unwrap();
    let row = s.agent(&karl(&o)).await.unwrap().unwrap();
    let refused = s.revoke_credential(&row, Plane::Admin, None).await;
    assert!(
        refused
            .as_ref()
            .is_err_and(|e| format!("{e:#}").contains("names no first record")),
        "{refused:?}"
    );
    assert_eq!(end_of(&o, &two).await, None);
    let answer = crate::link::verbs::revoke(&s, &o.karl, Plane::Admin, Some("lab")).await;
    assert!(answer.ok, "{}", answer.value);
    let (ended, by) = end_of(&o, &two).await.expect("dropped");
    assert_eq!(ended, "dropped");
    assert_eq!(
        answer.value["audit"].as_str(),
        by.as_deref(),
        "the revocation's first record names the drop"
    );
}

/// **A retirement on the web drops the requests in its own write** (Spec
/// 2.17).
#[tokio::test]
async fn a_web_retirement_drops_the_open_requests() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let request = stage(&o, &o.bea, Kind::Removal, "one", None)
        .await
        .unwrap()
        .request_id;
    let (status, _, page) = send_as(
        &o.rig.app,
        "POST",
        "/admin/agents/retire",
        Some(format!("agent={}", o.karl)),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    let (ended, by) = end_of(&o, &request).await.expect("dropped");
    assert_eq!(ended, "dropped");
    let action: String = sqlx::query_scalar("SELECT action FROM audit WHERE audit_id = $1")
        .bind(by.unwrap())
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(action, "retire");
}

/// **What came of a staging is told on the Agents list** (Spec 2.8): bea,
/// who may carry the request out, is counted it beside karl's word, linking
/// to the lane; once no enabled person holds the grant its kind takes,
/// every admin is told a staged request stands that no one here can carry
/// out.
///
/// Perturbation: count every open request whatever the grants, and the
/// observer is counted one.
#[tokio::test]
async fn the_agents_list_counts_the_requests_a_person_may_carry_out() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let s = o.rig.store().clone();
    stage(&o, &o.bea, Kind::Removal, "one", None).await.unwrap();
    let list = |session: String| {
        let app = o.rig.app.clone();
        async move { decoded(&send_as(&app, "GET", "/agents", None, &session).await.2) }
    };
    let page = list(o.bea_session.clone()).await;
    assert!(page.contains("1 staged for you to carry out"), "{page}");
    assert!(
        page.contains(&format!("href=\"/agents/{}/cycle?open=staged\"", o.karl)),
        "{page}"
    );
    let (cat, cat_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cat").await;
    let granted = host::grant_add(&s, &cat, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = list(cat_session).await;
    assert!(!page.contains("staged for you"), "{page}");
    assert!(
        !list(o.ada_session.clone())
            .await
            .contains(crate::surfaces::reading::STRANDED)
    );
    for who in [&o.bea, &o.ada] {
        let removed = host::grant_remove(&s, who, "operator", Some(&o.karl), None).await;
        assert!(removed.ok, "{}", removed.value);
    }
    let page = list(o.ada_session.clone()).await;
    assert!(page.contains(crate::surfaces::reading::STRANDED), "{page}");
}

/// **A person reads what they are asked to install** (Spec 6.5; the
/// Planner's review of #531): the column holds the staged version's own
/// text, closed until it is opened and escaped, and where a later version
/// is saved it says so and holds none of that one's text; a removal holds
/// no text, and an ended request none.
///
/// Perturbation: read the head's text for the request, and the column holds
/// the later version's; drop the line of a later version, and it is
/// missing; drop the line of what does not show, and it is missing; in
/// `cycle.js`, drop the keep of an open details element, and the script
/// does not hold it.
///
/// conforms: web-a-staged-request-is-carried-out-by-a-persons-click-alone
/// conforms: web-a-loops-text-says-the-characters-that-do-not-show
#[tokio::test]
async fn the_staged_column_holds_the_staged_versions_own_text() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    let staged_text = "# the staged one <b>&\nx = 1\ny\u{202e} = 2\u{200b}\n";
    let loop_id = version(&o, staged_text).await;
    let request = stage(&o, &o.bea, Kind::Install, "triage", Some((3, &loop_id)))
        .await
        .unwrap()
        .request_id;
    let raw = async || {
        let (status, _, page) = send_as(
            &o.rig.app,
            "GET",
            &format!("/agents/{}/cycle?open=staged", o.karl),
            None,
            &o.ada_session,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        page
    };
    let page = raw().await;
    let shown = "<details><summary>Version 1's text</summary><pre class=\"raw\">\n";
    assert!(page.contains(shown), "{page}");
    assert!(!page.contains("<b>&"), "escaped: {page}");
    assert!(decoded(&page).contains(staged_text), "{page}");
    assert!(!page.contains("is saved after it"), "{page}");
    // What does not show is counted beside the text, before it is opened,
    // and the Install stands as it did.
    let unshown =
        "2 characters of this text do not show, the first of them U+202E, on line 3.</p><details>";
    assert!(page.contains(unshown), "{page}");
    assert!(page.contains(">Install</button>"), "{page}");
    // A turn drawn in place keeps the column while the text is open.
    assert!(
        include_str!("../assets/surfaces/cycle.js")
            .contains("if (drawn.querySelector(\"details[open]\")) return true;")
    );

    let later = version(&o, "# the later one\nx = 2\n").await;
    assert_ne!(later, loop_id);
    let page = raw().await;
    assert!(page.contains(shown), "{page}");
    assert!(decoded(&page).contains(staged_text), "{page}");
    assert!(!page.contains("# the later one"), "{page}");
    assert!(
        page.contains(
            "Version 2 is saved after it. This request installs version 1, whose text is here, and not the latest."
        ),
        "{page}"
    );

    // A removal of the same name replaces it: no text of either stands.
    let removal = stage(&o, &o.bea, Kind::Removal, "triage", None)
        .await
        .unwrap()
        .request_id;
    let page = raw().await;
    assert!(page.contains(&request) && page.contains(&removal), "{page}");
    assert!(!page.contains("'s text</summary>"), "{page}");
    assert!(!page.contains("is saved after it"), "{page}");
}

/// **The facts name the newest installs, oldest first, and say that older
/// ones are left out** (Spec 2.17; the Planner's review of #531): with no
/// load in the window and one install past the bound, the first is left
/// out, the newest is the last line, and one line says so; at the bound
/// exactly, every one is named and nothing is said.
///
/// Perturbation: order the tries oldest first in `Store::loop_tries`, and
/// the note names the first and leaves the newest out.
#[tokio::test]
async fn facts_names_the_newest_installs_and_says_older_ones_are_left_out() {
    let Some(o) = rig().await else { return };
    on_hooks(&o).await;
    version(&o, TEXT).await;
    let s = o.rig.store();
    let head = s.loop_head(&karl(&o)).await.unwrap().unwrap();
    let most = usize::try_from(crate::hooks::notes::TRIES_MOST).unwrap();
    let install = async |n: usize| {
        let first = s
            .audit_first(
                Principal::Person {
                    person_id: &o.bea,
                    method: PersonMethod::Session,
                },
                Target::Agent(&o.karl),
                "install-loop",
            )
            .await
            .unwrap();
        s.record_named_loop_install(
            &first,
            &karl(&o),
            &o.bea,
            &head.loop_id,
            &head.sha256,
            TEXT.len(),
            Some(&format!("loop-{n:03}")),
            Some(3),
        )
        .await
        .unwrap();
        s.audit_outcome(&first, true).await.unwrap();
    };
    let named = async || {
        let windows = o.rig.listener.windows().clone();
        let note = crate::hooks::notes::facts(s, &windows, &karl(&o), "karl")
            .await
            .unwrap();
        let names: Vec<String> = note
            .lines()
            .filter_map(|l| l.strip_prefix("- the install of the loop "))
            .map(|l| l.split(',').next().unwrap().to_owned())
            .collect();
        (note, names)
    };
    let left_out = format!("These are the newest {most}; older ones are left out.");
    for n in 0..most {
        install(n).await;
    }
    let (note, names) = named().await;
    let all: Vec<String> = (0..=most).map(|n| format!("loop-{n:03}")).collect();
    assert_eq!(names, all[..most], "{note}");
    assert!(!note.contains(&left_out), "{note}");
    install(most).await;
    let (note, names) = named().await;
    assert_eq!(names, all[1..], "{note}");
    assert!(note.contains(&left_out), "{note}");
}

/// **`facts` says what Weaver Web installed and removed, and what is
/// staged** (Spec 2.17): with no load in the window, every install and
/// removal recorded `ok`, by its loop's name, version and cap, and the
/// open requests; with a load after them, none since it.
#[tokio::test]
async fn facts_names_the_installs_since_the_latest_load_and_the_open_requests() {
    let Some(mut o) = rig().await else { return };
    on_hooks(&o).await;
    let (request, loop_id) = install_request(&o).await;
    let asked = posted(
        &o,
        &o.bea_session,
        "install",
        format!("request={request}&loop_id={loop_id}&name=triage&max_decodes=3"),
    );
    let id = match next_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer("install-loop", 0, installed())),
            error: None,
        })
        .await;
    assert_eq!(asked.await.unwrap().0, StatusCode::OK);
    let open = stage(&o, &o.bea, Kind::Removal, "gone", None)
        .await
        .unwrap()
        .request_id;
    let windows = o.rig.listener.windows().clone();
    let note = crate::hooks::notes::facts(o.rig.store(), &windows, &karl(&o), "karl")
        .await
        .unwrap();
    assert!(
        note.contains("## Installed and removed through Weaver Web\n\n- the install of the loop triage, version 1, max_decodes 3 at "),
        "{note}"
    );
    assert!(
        note.contains(&format!(
            "- {open}: the removal of the loop gone, staged by bea"
        )),
        "{note}"
    );
    let later = chrono::Utc::now().timestamp_millis() + 60_000;
    let raw = serde_json::json!({ "run": "r1", "sequence": 1, "kind": "load",
        "wall_ms": later, "payload": { "loops": [] } });
    windows.ingest(
        &o.karl,
        crate::traceview::TraceEvent {
            seq: 1,
            mark: None,
            run: Some("r1".into()),
            turn: None,
            kind: Some("load".into()),
            raw,
            replayed: false,
        },
    );
    let note = crate::hooks::notes::facts(o.rig.store(), &windows, &karl(&o), "karl")
        .await
        .unwrap();
    assert!(
        note.contains("## Installed and removed since that load\n\nNone.\n"),
        "{note}"
    );
}
