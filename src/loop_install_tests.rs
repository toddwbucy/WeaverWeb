//! conforms: web-the-console-installs-a-saved-version-and-reads-it-back
//!
//! **Install and Read back on the loop page** (Spec 6.3, 7.4; the loop's
//! carry, child 4): each pane offered or disabled with its reason, an
//! install of a saved version alone, its answer and every refusal in its
//! own words, and a read set beside the saved head and what ran, against
//! the real listener and a fake admin-con at the frame level. No test
//! reaches an agent.

use axum::http::StatusCode;
use std::collections::BTreeSet;

use crate::admin_tests::{send_as, signed_in};
use crate::agents_tests::Connector;
use crate::host;
use crate::link::frames::{FromClient, LaidLoop, Principal, ToClient, VerbOutcome, WireBytes};
use crate::loop_tests::{decoded, saved};
use crate::passkeys_tests::authenticator;
use crate::store::AgentId;
use crate::store::loop_text::digest;
use crate::surfaces::cycle_loops::{
    GATE_NOT_ASKED_UNCONFIRMED, INSTALL_NOT_GRANTED, NO_SUCH_VERSION, NOT_CONFIRMED, NOTHING_SAVED,
};
use crate::surfaces::loop_install::{
    INSTALL_NOT_CEILING, NONE_LAID, NOT_CONNECTED, NOT_HERE_YET, NOT_THE_INSTALL_FORM,
    READ_NOT_CEILING, READ_NOT_GRANTED, views,
};
use crate::verbs_tests::{Operated, operated, operated_saying};

/// The ceiling of a service speaking version 2, as far as these pages ask.
const LOOP_CEILING: [&str; 3] = ["show", "install-loop", "read-loop"];

/// The next loop frame admin-con receives, past any acknowledgement.
async fn next_loop_frame(c: &mut Connector) -> ToClient {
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

/// bea's post to `path` under the loop page, as its own task.
fn posted(
    o: &Operated,
    path: &str,
    form: Option<String>,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session, uri) = (
        o.rig.app.clone(),
        o.bea_session.clone(),
        format!("/agents/{}/loop/{path}", o.karl),
    );
    tokio::spawn(async move { send_as(&app, "POST", &uri, form, &session).await })
}

async fn loop_page(o: &Operated, session: &str) -> String {
    let (status, _, page) = send_as(
        &o.rig.app,
        "GET",
        &format!("/agents/{}/loop/panes", o.karl),
        None,
        session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    decoded(&page)
}

/// The version an agent's head names, by its identity.
async fn head_id(o: &Operated) -> String {
    let karl: AgentId = o.karl.parse().unwrap();
    o.rig
        .store()
        .loop_head(&karl)
        .await
        .unwrap()
        .expect("a saved version")
        .loop_id
}

/// **The two panes, by the first condition that fails** (Spec 7.4): the
/// grant, a saved version (Install alone), the connection, its `loop`, the
/// ceiling. A service of version 1 reads "not here yet", never a failure.
///
/// Perturbation: test the ceiling before the capability, and a connection
/// that stated no `loop` reads the ceiling's reason, not "not here yet".
#[test]
fn each_pane_says_the_first_reason_it_is_not_offered() {
    let all: BTreeSet<String> = ["install-loop", "read-loop"]
        .iter()
        .map(|v| (*v).to_owned())
        .collect();
    let ceiling: Vec<String> = LOOP_CEILING.iter().map(|v| (*v).to_owned()).collect();
    let reasons = |granted: &BTreeSet<String>, saved, takes, ceiling: &[String]| {
        let (install, read) = views(granted, saved, takes, ceiling);
        (install.reason, read.reason)
    };
    assert_eq!(reasons(&all, true, Some(true), &ceiling), ("", ""));
    assert_eq!(
        reasons(&BTreeSet::new(), true, Some(true), &ceiling),
        (INSTALL_NOT_GRANTED, READ_NOT_GRANTED)
    );
    assert_eq!(
        reasons(&all, false, Some(true), &ceiling),
        (NOTHING_SAVED, "")
    );
    assert_eq!(
        reasons(&all, true, None, &ceiling),
        (NOT_CONNECTED, NOT_CONNECTED)
    );
    assert_eq!(
        reasons(&all, true, Some(false), &[]),
        (NOT_HERE_YET, NOT_HERE_YET)
    );
    assert_eq!(
        reasons(&all, true, Some(true), &[]),
        (INSTALL_NOT_CEILING, READ_NOT_CEILING)
    );
}

/// **The page offers Install and Read back or says why not** (Spec 7.4): an
/// operator on a connection that stated `loop` and whose ceiling carries
/// both lines sees both offered, Install naming the head; an observer sees
/// Install disabled for the grant and Read back offered; where admin-con
/// stated no `loop`, both read "not here yet".
///
/// Perturbation: draw Install offered whatever its reason, and the
/// observer's page carries an enabled Install button.
#[tokio::test]
async fn the_loop_page_offers_install_and_read_back_or_says_why_not() {
    let Some(o) = operated_saying(&LOOP_CEILING, &["loop"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let page = loop_page(&o, &o.bea_session).await;
    assert!(page.contains(NOTHING_SAVED), "{page}");
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;
    let page = loop_page(&o, &o.bea_session).await;
    let install = format!(
        "<form method=\"post\" action=\"/agents/{}/loop/install\"><input type=\"hidden\" name=\"loop\" value=\"{}\"><button type=\"submit\" class=\"verb\">Install</button></form>",
        o.karl,
        head_id(&o).await
    );
    assert!(page.contains(&install), "offered: {page}");
    let read = format!(
        "<form method=\"post\" action=\"/agents/{}/loop/read\"><button type=\"submit\" class=\"verb\">Read back</button></form>",
        o.karl
    );
    assert!(page.contains(&read), "offered: {page}");

    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = loop_page(&o, &cay_session).await;
    assert!(page.contains(INSTALL_NOT_GRANTED), "{page}");
    assert!(page.contains(&read), "an observer reads back: {page}");
    assert!(
        page.contains("class=\"verb\" disabled>Install</button>"),
        "{page}"
    );

    let Some(older) = operated(&LOOP_CEILING).await else {
        return;
    };
    let older_karl: AgentId = older.karl.parse().unwrap();
    saved(older.rig.store(), &older.bea, &older_karl, 0, "loop = 1\n").await;
    let page = loop_page(&older, &older.bea_session).await;
    assert_eq!(page.matches(NOT_HERE_YET).count(), 2, "{page}");
}

/// **An install lays the saved version named, and says so** (Spec 7.4): the
/// frame carries the person, that version's digest and its bytes; the
/// install's record names the version; the page names the digest laid and
/// what came of gate-con; admin's refusal is drawn in its own words; an
/// install admin-con answered `unknown` is said not confirmed, never not
/// installed.
///
/// Perturbations: install the head whatever version the form names, and the
/// frame carries the second version's digest; map an unconfirmed install
/// as a refusal, and the page answers 500 that it was not asked.
#[tokio::test]
async fn an_install_lays_the_saved_version_named_and_draws_admins_answer() {
    let Some(mut o) = operated_saying(&LOOP_CEILING, &["loop"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let first = "# the first\nloop = 1\n";
    saved(&s, &o.bea, &karl, 0, first).await;
    let first_id = head_id(&o).await;
    saved(&s, &o.bea, &karl, 1, "# the second\nloop = 2\n").await;

    let asked = posted(&o, "install", Some(format!("loop={first_id}")));
    let id = match next_loop_frame(&mut o.admin_con).await {
        ToClient::InstallLoop {
            id,
            principal,
            sha256,
            bytes,
            ..
        } => {
            assert_eq!(sha256, digest(first));
            assert_eq!(bytes.decode().unwrap(), first.as_bytes());
            assert!(
                matches!(&principal, Principal::Person { person_id } if *person_id == o.bea),
                "{principal:?}"
            );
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
                serde_json::json!({"kind": "loop_installed", "sha256": digest(first), "bytes": first.len()}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    crate::surfaces::assert_framed(&page);
    let page = decoded(&page);
    assert!(
        page.contains(&format!(
            "Installed: admin laid sha256 {}, {} bytes, the saved version 1's digest.",
            digest(first),
            first.len()
        )),
        "{page}"
    );
    assert!(page.contains("gate-con: enrolled already"), "{page}");
    let rows = s.loop_installs(&karl).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].loop_id, first_id);

    let asked = posted(&o, "install", Some(format!("loop={first_id}")));
    let id = match next_loop_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(answer(
                "install-loop",
                1,
                serde_json::json!({"kind": "loop_refused", "cause": "digest"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains("admin's refusal, in its words: loop_refused (cause digest)"),
        "{page}"
    );
    assert!(page.contains("gate-con: nothing asked"), "{page}");

    // **An install admin-con could not confirm** may have laid the file: it
    // is said not confirmed, never "not installed" or "not asked".
    let asked = posted(&o, "install", Some(format!("loop={first_id}")));
    let id = match next_loop_frame(&mut o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: None,
            error: Some(crate::link::frames::VerbFault {
                kind: crate::link::frames::VerbFault::UNKNOWN.into(),
                message: "the install's answer was lost".into(),
            }),
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    let page = decoded(&page);
    assert!(page.contains(NOT_CONFIRMED), "{page}");
    assert!(page.contains(GATE_NOT_ASKED_UNCONFIRMED), "{page}");
    assert!(!page.contains("not installed"), "{page}");

    // **A verb that ran and ended with no answer to read** (`fault`) is
    // not confirmed either; one refused before its start is not installed.
    for (kind, confirmed_not) in [
        (crate::link::frames::VerbFault::FAULT, false),
        (crate::link::frames::VerbFault::NOT_STARTED, true),
    ] {
        let asked = posted(&o, "install", Some(format!("loop={first_id}")));
        let id = match next_loop_frame(&mut o.admin_con).await {
            ToClient::InstallLoop { id, .. } => id,
            other => panic!("expected the install, got {other:?}"),
        };
        o.admin_con
            .send(FromClient::Verb {
                id,
                outcome: None,
                error: Some(crate::link::frames::VerbFault {
                    kind: kind.into(),
                    message: "by this test".into(),
                }),
            })
            .await;
        let (_, _, page) = asked.await.unwrap();
        let page = decoded(&page);
        assert_eq!(
            page.contains(NOT_CONFIRMED),
            !confirmed_not,
            "{kind}: {page}"
        );
    }
}

/// **An install names a saved version of the agent's alone** (Spec 7.4): a
/// form that does not name one is refused 400; an identity no version of
/// this agent has, another agent's version among them, is 404 with no
/// frame; a person holding no grant is answered as for an unknown agent,
/// one refusal record; and the store refuses an install's row naming no
/// saved version (migration `0045`).
///
/// Perturbations: resolve the version without its agent, and another
/// agent's version is framed; drop `0045`'s trigger, and the store's row lands.
#[tokio::test]
async fn an_install_names_a_saved_version_of_the_agents_alone() {
    let Some(mut o) = operated_saying(&LOOP_CEILING, &["loop"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;

    let (status, _, said) = posted(&o, "install", Some("text=loop+%3D+1".into()))
        .await
        .unwrap();
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::BAD_REQUEST, NOT_THE_INSTALL_FORM)
    );

    let never = s.mint_key("lp").await.unwrap();
    let (status, _, said) = posted(&o, "install", Some(format!("loop={never}")))
        .await
        .unwrap();
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::NOT_FOUND, NO_SUCH_VERSION)
    );

    let (otto, _) = o.rig.register(&o.ada_session, "box-a", "otto").await;
    let granted = host::grant_add(&s, &o.bea, "operator", Some(&otto), None).await;
    assert!(granted.ok, "{}", granted.value);
    let otto: AgentId = otto.parse().unwrap();
    saved(&s, &o.bea, &otto, 0, "loop = 2\n").await;
    let ottos = s.loop_head(&otto).await.unwrap().unwrap().loop_id;
    let (status, _, said) = posted(&o, "install", Some(format!("loop={ottos}")))
        .await
        .unwrap();
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::NOT_FOUND, NO_SUCH_VERSION)
    );
    nothing_asked(&mut o.admin_con).await;

    let (_, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let karls = head_id(&o).await;
    let (status, _, answer) = send_as(
        &o.rig.app,
        "POST",
        &format!("/agents/{}/loop/install", o.karl),
        Some(format!("loop={karls}")),
        &cay_session,
    )
    .await;
    let (unknown, _, of_unknown) = send_as(
        &o.rig.app,
        "POST",
        "/agents/ag-0000000000000000/loop/install",
        Some(format!("loop={karls}")),
        &cay_session,
    )
    .await;
    assert_eq!((status, &answer), (unknown, &of_unknown));
    assert_eq!(status, StatusCode::NOT_FOUND);
    nothing_asked(&mut o.admin_con).await;
    let refusals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE target_id = $1 AND action = 'loop install' \
         AND refusal IS NOT NULL",
    )
    .bind(&o.karl)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(refusals, 1, "the no-grant post is one refusal record");

    let first = s.mint_key("au").await.unwrap();
    let unsaved = s
        .record_loop_install(&first, &karl, &o.bea, &never, &digest("loop = 1\n"), 9)
        .await;
    assert!(
        unsaved.is_err(),
        "an install naming no saved version is refused"
    );
    let other_digest = s
        .record_loop_install(&first, &karl, &o.bea, &karls, &digest("loop = 9\n"), 9)
        .await;
    assert!(
        other_digest.is_err(),
        "an install naming a saved version with another digest is refused"
    );
}

/// **Read back sets what is laid beside the saved head and what ran**
/// (Spec 7.4): the laid file's digest names the saved version it is, the
/// head and the ran digests are marked against it, the laid text is drawn
/// read only under the count of its characters that do not show; a read
/// finding none says a serving load is refused; admin's
/// refusal is drawn in its words, and what is laid is then said unknown,
/// never none.
///
/// Perturbation (measured 2026-12-27): draw the page without the count, and
/// its line is missing.
///
/// conforms: web-a-loops-text-says-the-characters-that-do-not-show
///
/// Perturbations: mark the head against itself, and a head that differs
/// from what is laid reads "the same as laid"; draw a refused read's laid
/// state as none, and the page says no loop is laid.
#[tokio::test]
async fn read_back_sets_what_is_laid_beside_the_saved_head_and_what_ran() {
    let Some(mut o) = operated_saying(&LOOP_CEILING, &["loop"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let laid = "# MARKER laid\u{202e}\nloop = 1\n";
    saved(&s, &o.bea, &karl, 0, laid).await;
    saved(&s, &o.bea, &karl, 1, "loop = 2\n").await;
    sqlx::query("UPDATE agent SET loop_ran = $1, loop_ran_at = now() WHERE agent_id = $2")
        .bind(digest(laid))
        .bind(&o.karl)
        .execute(&s.pool)
        .await
        .unwrap();

    let asked = posted(&o, "read", None);
    let id = match next_loop_frame(&mut o.admin_con).await {
        ToClient::ReadLoop { id, .. } => id,
        other => panic!("expected the read, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: Some(LaidLoop {
                sha256: digest(laid),
                laid: "2026-12-01T17:00:00Z".into(),
                bytes: WireBytes::of(laid.as_bytes()),
                name: None,
                max_decodes: None,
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
    assert!(
        page.contains(&format!(
            "Laid 2026-12-01T17:00:00Z: sha256 {}, {} bytes.",
            digest(laid),
            laid.len()
        )),
        "{page}"
    );
    let row = |what: &str, sha: &str, note: &str, mark: &str| {
        format!(
            "<tr><td>{what}</td><td class=\"mono\">{sha}</td><td>{note}</td><td>{mark}</td></tr>"
        )
    };
    for expected in [
        row(
            "laid on the appliance",
            &digest(laid),
            "the saved version 1",
            "",
        ),
        row(
            "saved here, the head",
            &digest("loop = 2\n"),
            "version 2",
            "differs from laid",
        ),
        row(
            "ran at the last load",
            &digest(laid),
            "the wires",
            "the same as laid",
        ),
    ] {
        assert!(page.contains(&expected), "{expected}\n{page}");
    }
    assert!(
        page.contains("# MARKER laid\u{202e}\nloop = 1\n</textarea>"),
        "{page}"
    );
    assert!(
        page.contains("One character of this text does not show: U+202E, on line 1."),
        "{page}"
    );

    let asked = posted(&o, "read", None);
    let id = match next_loop_frame(&mut o.admin_con).await {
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
    assert!(decoded(&page).contains(NONE_LAID), "{page}");

    let asked = posted(&o, "read", None);
    let id = match next_loop_frame(&mut o.admin_con).await {
        ToClient::ReadLoop { id, .. } => id,
        other => panic!("expected the read, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: false,
            loops: None,
            outcome: Some(answer(
                "read-loop",
                1,
                serde_json::json!({"kind": "boundary_unverified", "piece": "loop"}),
            )),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    let page = decoded(&page);
    assert!(
        page.contains(
            "admin's refusal, in its words: boundary_unverified (piece loop). A load would refuse on the same ground."
        ),
        "{page}"
    );
    // **A refused read establishes nothing of what is laid.**
    assert!(page.contains("not read: admin refused the read"), "{page}");
    assert!(!page.contains("no loop is laid"), "{page}");
}

/// **The grant of `install-loop` is judged before the saved version**
/// (Spec 7.4; #489): an observer, whose roles on the agent do not carry the
/// line, posting a version never saved and one saved is refused 403 with
/// one refusal record each, the answer saying the grant's lack and nothing
/// of the version; nothing is asked.
///
/// Perturbation (measured 2026-12-20): judge the grant on `show`, a line
/// the observer holds, and the version never saved is answered 404.
#[tokio::test]
async fn the_grant_of_install_loop_is_judged_before_the_version() {
    let Some(mut o) = operated_saying(&LOOP_CEILING, &["loop"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    saved(&s, &o.bea, &karl, 0, "loop = 1\n").await;
    let (cay, cay_session) = signed_in(&o.rig.app, &s, &mut authenticator(), "cay").await;
    let granted = host::grant_add(&s, &cay, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let refusals = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE target_id = $1 AND action = 'loop install' \
             AND refusal = 'the roles held on the agent do not carry the verb'",
        )
        .bind(&o.karl)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    for version in [s.mint_key("lp").await.unwrap(), head_id(&o).await] {
        let before = refusals().await;
        let (status, _, said) = send_as(
            &o.rig.app,
            "POST",
            &format!("/agents/{}/loop/install", o.karl),
            Some(format!("loop={version}")),
            &cay_session,
        )
        .await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::FORBIDDEN, INSTALL_NOT_GRANTED),
            "{version}"
        );
        assert_eq!(refusals().await, before + 1, "{version}");
    }
    nothing_asked(&mut o.admin_con).await;
}
