//! conforms: web-two-ways-to-a-loop-are-held-end-to-end
//!
//! **Two ways to a loop, each from end to end** (Spec 6.3; the operator's
//! words of 2026-12-30 and 2027-01-02: no page draws a step or keeps an
//! object, so these are the ways left): a template of the library's, and a
//! wire file written by hand. Each goes through the pages a person uses,
//! against the real listener and a fake admin-con. No test reaches an agent.
//! No name is a real one.

use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::link::frames::{FromClient, LaidLoop, ToClient, VerbOutcome, capability};
use crate::loop_library::LOOPS;
use crate::page_words::{decoded, save_form};
use crate::store::AgentId;
use crate::store::loop_text::digest;
use crate::template_library::TEMPLATES;
use crate::verbs_tests::operated_saying;
use crate::workbench_load_tests::{laid_from, looped_with};
use crate::workbench_tests::{drawn, open_step};

/// **Way one, a template**: for each template of the library, a new agent
/// built with its schema, its Loop step opening on the template's own loop,
/// pressed, admin-con handed that loop's bytes under its name, the version
/// saved as the agent's and the step past.
///
/// Perturbation: in the Loop step, offer the list's first loop whatever
/// schema is laid, and the press for the template's loop is not the one the
/// step shows.
#[tokio::test]
async fn every_template_takes_a_new_agent_to_an_installed_loop() {
    const CEILING: [&str; 7] = [
        "show",
        "seed",
        "lay-schema",
        "install-loop",
        "install-state",
        "validate",
        "load",
    ];
    let states = [capability::LOOP, capability::NAMED, capability::MOVE];
    for template in &TEMPLATES {
        let library = LOOPS
            .iter()
            .find(|l| l.schema == Some(template.version_id))
            .unwrap_or_else(|| panic!("{} has a loop", template.version_id));
        assert_eq!(library.sha256, template.loop_sha256);
        let Some(mut o) = operated_saying(&CEILING, &states).await else {
            return;
        };
        let (setup, karl) = laid_from(&mut o, template.version_id).await;
        let at = format!("/workbench/make/{setup}");
        let step = decoded(&drawn(&o.rig.app, &at, &o.ada_session).await);
        assert_eq!(open_step(&step), "Loop", "{step}");
        assert!(step.contains(library.text.trim_end()), "{step}");
        assert!(step.contains(library.sha256), "{step}");

        looped_with(&mut o, &setup, library, library.laid_as).await;

        let head = o
            .rig
            .store()
            .loop_head(&karl)
            .await
            .unwrap()
            .expect("saved");
        assert_eq!((head.version, head.text.as_str()), (1, library.text));
        let installs = o.rig.store().loop_installs(&karl).await.unwrap();
        assert_eq!(installs.len(), 1, "{installs:?}");
        assert_eq!(installs[0].loop_id, head.loop_id);
        let after = decoded(&drawn(&o.rig.app, &at, &o.ada_session).await);
        assert_eq!(open_step(&after), "Load", "{after}");
    }
}

/// The next frame admin-con is asked, past any acknowledgement.
async fn frame(o: &mut crate::verbs_tests::Operated) -> ToClient {
    loop {
        match o.admin_con.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

/// **Way two, a wire file**: written into the column's box, a text the
/// server's check refuses (a NUL) saving nothing; saved as version 1, its
/// digest the text's; installed by name from the data cycle, admin-con handed those
/// bytes; and read back, what is laid said to be the saved version.
///
/// Perturbations: let the save's check pass a NUL, and the post is answered as
/// a fault and not as the check refuses it; hand admin-con the head's digest
/// with other bytes, and the bytes asserted differ.
#[tokio::test]
async fn a_wire_file_is_saved_checked_installed_and_read_back() {
    const CEILING: [&str; 3] = ["show", "install-loop", "read-loop"];
    let Some(mut o) = operated_saying(&CEILING, &[capability::LOOP, capability::NAMED]).await
    else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let text = "# a wire file written for this test\ndef on_turn(board, text):\n    return text\n";
    let column = format!("/agents/{}/cycle?open=loop", o.karl);
    let save = format!("/agents/{}/cycle/loop", o.karl);
    let (app, bea) = (o.rig.app.clone(), o.bea_session.clone());

    let refused = save_form(b"def on_turn(board, text):\n    return '\0'\n", "0");
    let (status, _, page) = send_as(&app, "POST", &save, Some(refused), &bea).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
    assert!(s.loop_head(&karl).await.unwrap().is_none(), "nothing saved");

    let (status, _, page) = send_as(
        &app,
        "POST",
        &save,
        Some(save_form(text.as_bytes(), "0")),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{page}");
    let head = s.loop_head(&karl).await.unwrap().expect("saved");
    assert_eq!(
        (head.version, head.sha256.as_str()),
        (1, digest(text).as_str())
    );
    let (status, _, page) = send_as(&app, "GET", &column, None, &bea).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains("Version 1, saved "), "{page}");

    let under = format!("/agents/{}/cycle/loops", o.karl);
    let posted = |path: &str, body: Option<String>| {
        let (app, bea) = (app.clone(), bea.clone());
        let uri = format!("{under}/{path}");
        tokio::spawn(async move { send_as(&app, "POST", &uri, body, &bea).await })
    };
    let asked = posted(
        "install",
        Some(format!(
            "name=triage&max_decodes=3&loop_id={}",
            head.loop_id
        )),
    );
    let (id, laid) = match frame(&mut o).await {
        ToClient::InstallLoop {
            id,
            sha256,
            bytes,
            name,
            ..
        } => {
            assert_eq!(name.as_deref(), Some("triage"));
            assert_eq!(sha256, digest(text));
            assert_eq!(bytes.decode().unwrap(), text.as_bytes());
            (id, bytes)
        }
        other => panic!("expected the install, got {other:?}"),
    };
    let done = serde_json::json!({
        "kind": "loop_installed", "sha256": digest(text), "bytes": text.len(),
        "name": "triage", "max_decodes": 3,
    });
    o.admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(VerbOutcome {
                verb: "install-loop".into(),
                agent: "karl".into(),
                exit_code: Some(0),
                answer: Some(done),
                raw_stdout: None,
                stderr: None,
                took: None,
            }),
            error: None,
        })
        .await;
    let (status, _, page) = asked.await.unwrap();
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        decoded(&page).contains("bytes, the saved version 1."),
        "{page}"
    );

    let asked = posted("read", Some("name=triage".to_owned()));
    let id = match frame(&mut o).await {
        ToClient::ReadLoop { id, .. } => id,
        other => panic!("expected the read, got {other:?}"),
    };
    o.admin_con
        .send(FromClient::Loop {
            id,
            laid: Some(LaidLoop {
                sha256: digest(text),
                laid: "2026-12-30T17:00:00Z".into(),
                bytes: laid,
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
    let page = decoded(&page);
    assert!(page.contains(&digest(text)), "{page}");
    assert!(page.contains(text.trim_end()), "{page}");
}
