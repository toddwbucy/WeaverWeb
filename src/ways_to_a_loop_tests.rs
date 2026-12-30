//! conforms: web-three-ways-to-a-loop-are-held-end-to-end
//!
//! **Three ways to a loop, each from end to end** (Spec 6.3; the operator's
//! word of 2026-12-30: no page draws a step, so these are the ways left):
//! a template of the library's, a wire file written by hand, and the objects
//! a loop already has, changed by hand. Each goes through the pages a person
//! uses, against the real listener, a fake admin-con and a fake at the
//! services' socket. No test reaches an agent. No name is a real one.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use base64::Engine;

use crate::admin_tests::{form, send_as};
use crate::claude::asks::TestState;
use crate::claude::client::Client;
use crate::claude::fixtures::sha256;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::link::frames::{FromClient, LaidLoop, ToClient, VerbOutcome, capability};
use crate::loop_library::LOOPS;
use crate::loop_object_surface_tests::{LEGS, PYTHON, TEST, tested, url_encoded};
use crate::page_words::{decoded, save_form};
use crate::store::AgentId;
use crate::store::loop_object::{Card, NewObject, Symbol};
use crate::store::loop_text::{Saved, digest};
use crate::store::test_rows::save as save_object;
use crate::template_library::TEMPLATES;
use crate::verbs_tests::{operated, operated_saying};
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
/// digest the text's; installed from the Loop page, admin-con handed those
/// bytes; and read back, what is laid said to be the saved version.
///
/// Perturbations: let the save's check pass a NUL, and the post is answered as
/// a fault and not as the check refuses it; hand admin-con the head's digest
/// with other bytes, and the bytes asserted differ.
#[tokio::test]
async fn a_wire_file_is_saved_checked_installed_and_read_back() {
    const CEILING: [&str; 3] = ["show", "install-loop", "read-loop"];
    let Some(mut o) = operated_saying(&CEILING, &[capability::LOOP]).await else {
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

    let under = format!("/agents/{}/loop", o.karl);
    let posted = |path: &str, body: Option<String>| {
        let (app, bea) = (app.clone(), bea.clone());
        let uri = format!("{under}/{path}");
        tokio::spawn(async move { send_as(&app, "POST", &uri, body, &bea).await })
    };
    let asked = posted("install", Some(format!("loop={}", head.loop_id)));
    let (id, laid) = match frame(&mut o).await {
        ToClient::InstallLoop {
            id, sha256, bytes, ..
        } => {
            assert_eq!(sha256, digest(text));
            assert_eq!(bytes.decode().unwrap(), text.as_bytes());
            (id, bytes)
        }
        other => panic!("expected the install, got {other:?}"),
    };
    let done = serde_json::json!({
        "kind": "loop_installed", "sha256": digest(text), "bytes": text.len(),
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
        decoded(&page).contains("the saved version 1's digest"),
        "{page}"
    );

    let asked = posted("read", None);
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
    let page = decoded(&page);
    let row = format!(
        "<tr><td>laid on the appliance</td><td class=\"mono\">{}</td><td>the saved version 1</td>",
        digest(text)
    );
    assert!(page.contains(&row), "{page}");
    assert!(page.contains(&format!("{text}</textarea>")), "{page}");
}

/// The agent's drafts folder and both services at one socket: a file is read
/// and written over the digest named, and a test passes on the files as they
/// stand.
async fn drafts(files: Arc<Mutex<HashMap<String, String>>>) -> Fake {
    Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        let path = asked["path"].as_str().unwrap_or_default().to_owned();
        let mut files = files.lock().unwrap();
        match asked["ask"].as_str() {
            Some("read") => {
                let text = &files[&path];
                let bytes = base64::engine::general_purpose::STANDARD.encode(text);
                serde_json::json!({"file": {"path": path, "size": text.len(), "bytes": bytes}})
                    .to_string()
            }
            Some("write") => {
                let text = asked["text"].as_str().unwrap().to_owned();
                let previous = files.get(&path).map(|t| sha256(t.as_bytes()));
                assert_eq!(asked["expected"].as_str(), previous.as_deref(), "{line}");
                let (size, sha) = (text.len(), sha256(text.as_bytes()));
                files.insert(path.clone(), text);
                serde_json::json!({"written": {
                    "path": path, "size": size, "sha256": sha, "previous": previous,
                }})
                .to_string()
            }
            Some("test") => {
                let test = files["test_put_turn.py"].clone();
                let mut answer = tested(TestState::Passed, 0, Some("3.13"), &test);
                if let crate::claude::asks::Answer::Tested { wire_sha256, .. } = &mut answer {
                    *wire_sha256 = Some(sha256(files["put_turn.py"].as_bytes()));
                }
                serde_json::to_string(&answer).unwrap()
            }
            _ => panic!("an ask the fake does not answer: {line}"),
        }
    })
    .await
}

/// **Way three, the objects a loop has**: a loop of one object, with no step
/// drawn for it, is read on the drafts page, changed and tested there, saved
/// anew as version 2 of the object, tested as an object and assembled; the
/// loop's new head holds version 2's code.
///
/// Perturbations: take a step with no code alone as a name's standing
/// (`loop_object::drawn`), and the drafts page is refused; read each object's
/// first version as its head, and version 2 is not the head.
#[tokio::test]
async fn an_object_of_a_loop_is_changed_and_assembled_again() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let card = Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: crate::surfaces::loop_object::legs_of(LEGS).unwrap(),
    };
    let first = NewObject {
        name: "put_turn",
        card: &card,
        python: PYTHON,
        test: TEST,
        prompt_sha256: None,
    };
    let (object_1, _, done) = save_object(&s, &o.bea, &karl, 0, &first).await;
    assert_eq!(done, Saved::Done { version: 1 });

    let files = Arc::new(Mutex::new(HashMap::from([
        ("put_turn.py".to_owned(), PYTHON.to_owned()),
        ("test_put_turn.py".to_owned(), TEST.to_owned()),
    ])));
    let fake = drafts(files.clone()).await;
    let app = o
        .rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()));
    let ada = o.ada_session.clone();
    let post = async |uri: String, body: Option<String>| {
        let (status, _, answer) = send_as(&app, "POST", &uri, body, &ada).await;
        (status, decoded(&answer))
    };
    let under = format!("/agents/{}/loop", o.karl);
    // The loop as it stands, of version 1.
    let (status, said) = post(format!("{under}/objects/{object_1}/test"), None).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (status, said) = post(
        format!("{under}/assemble"),
        Some("version=0&order=put_turn".to_owned()),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let marker = "# changed by hand";
    assert!(
        !s.loop_head(&karl)
            .await
            .unwrap()
            .unwrap()
            .text
            .contains(marker)
    );

    // Read.
    let page_at = format!("{under}/drafts/put_turn");
    let (status, _, page) = send_as(&app, "GET", &page_at, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(decoded(&page).contains(PYTHON.trim_end()), "{page}");

    // Changed by hand, and tested there.
    let changed = format!("{PYTHON}    {marker}\n");
    let body = format!(
        "file=wire&expected={}&text={}",
        sha256(PYTHON.as_bytes()),
        url_encoded(&changed)
    );
    let (status, said) = post(page_at.clone(), Some(body)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (status, said) = post(format!("{page_at}/test"), None).await;
    assert_eq!(status, StatusCode::OK, "{said}");

    // Saved anew as version 2, tested, assembled.
    let body = form(&[
        ("name", "put_turn"),
        ("symbol", "process"),
        ("from", "gate"),
        ("to", "decoder"),
        ("legs", LEGS),
        ("version", "1"),
        ("run", ""),
    ]);
    let (status, said) = post(format!("{under}/objects"), Some(body)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let heads = s.object_heads(&karl).await.unwrap();
    assert_eq!((heads.len(), heads[0].version), (1, 2));
    let object_2 = heads[0].object_id.clone();
    let (status, said) = post(format!("{under}/objects/{object_2}/test"), None).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let (status, said) = post(
        format!("{under}/assemble"),
        Some("version=1&order=put_turn".to_owned()),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!(head.version, 2);
    assert!(head.text.contains(marker), "{}", head.text);
}
