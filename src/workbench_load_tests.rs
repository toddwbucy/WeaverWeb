//! conforms: web-the-workbenchs-loop-step-installs-the-text-it-showed
//! conforms: web-the-workbench-loads-only-what-validated
//! conforms: web-a-refused-start-shows-the-parts-last-words
//!
//! The Workbench's Loop and Load (Spec 6.6), against the real listener and
//! a fake admin-con. No test reaches an agent.

use axum::http::{StatusCode, header};
use serde_json::json;

use crate::admin_tests::{form, send_as};
use crate::link::frames::{FromClient, ToClient, VerbOutcome, capability};
use crate::loop_library::{LOOPS, LibraryLoop};
use crate::page_words::decoded;
use crate::store::AgentId;
use crate::store::loop_text::digest;
use crate::store::schema::TEMPLATE_1_V2_VERSION;
use crate::verbs_tests::{Operated, ask, dial_gate, operated_saying, says_loaded, take_verb};
use crate::workbench_build_tests::{ASKED_ALREADY, built, lay_picked, parts, read_again, until};
use crate::workbench_tests::{drawn, open_step};

const CEILING: [&str; 5] = ["show", "lay-schema", "install-loop", "validate", "load"];

/// karl built with Basic laid, ada its operator: the setup, and its id.
pub(crate) async fn laid(o: &mut Operated) -> (String, AgentId) {
    laid_from(o, TEMPLATE_1_V2_VERSION).await
}

/// karl built with the saved version `picked` laid, ada its operator.
pub(crate) async fn laid_from(o: &mut Operated, picked: &str) -> (String, AgentId) {
    let s = o.rig.store().clone();
    let granted = crate::host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let setup = built(o).await;
    state_is(o, "unloaded").await;
    lay_picked(o, &setup, picked).await;
    (setup, o.karl.parse().unwrap())
}

async fn state_is(o: &Operated, state: &str) {
    sqlx::query("UPDATE agent SET load_state = $2 WHERE agent_id = $1")
        .bind(&o.karl)
        .bind(state)
        .execute(&o.rig.store().pool)
        .await
        .unwrap();
}

pub(crate) fn said(id: u64, verb: &str, answer: serde_json::Value, exit: i32) -> FromClient {
    FromClient::Verb {
        id,
        outcome: Some(VerbOutcome {
            verb: verb.into(),
            agent: "karl".into(),
            exit_code: Some(exit),
            answer: Some(answer),
            raw_stdout: None,
            stderr: None,
            took: None,
        }),
        error: None,
    }
}

/// No frame but an acknowledgement reaches admin-con within the receive
/// bound: neither an install nor a verb.
pub(crate) async fn nothing_asked(o: &mut Operated) {
    while let Some(frame) = o.admin_con.recv().await {
        assert!(matches!(frame, ToClient::Ack { .. }), "{frame:?}");
    }
}

/// The value of the step's hidden field `name`.
pub(crate) fn field(page: &str, name: &str) -> String {
    let after = format!(r#"name="{name}" value=""#);
    let at = page
        .find(&after)
        .unwrap_or_else(|| panic!("{name}: {page}"));
    let rest = &page[at + after.len()..];
    rest[..rest.find('"').unwrap()].to_owned()
}

pub(crate) fn posted(
    o: &Operated,
    uri: String,
    fields: String,
) -> tokio::task::JoinHandle<(StatusCode, axum::http::HeaderMap, String)> {
    let (app, session) = (o.rig.app.clone(), o.ada_session.clone());
    tokio::spawn(async move { send_as(&app, "POST", &uri, Some(fields), &session).await })
}

/// **The Loop step installs the text it showed** (Spec 6.6, 7.4): the first
/// library loop stands read, whole and with its digest, its button beside
/// it; one press saves it as the agent's version and asks one install of
/// it, as `default` at the cap shown; admin's refusal is drawn on the step,
/// and the next press saves nothing again; installed, the step is done and
/// Load opens. A press naming another digest than the library's, and a cap
/// out of its range, ask nothing and save nothing, and neither does one of a
/// person whose grants carry no install. A text pasted is saved and drawn
/// back, its characters that do not show named, and installs nothing until
/// a second press names it. An agent loaded from elsewhere with no loop of
/// this server's leads to its own page.
///
/// Perturbations (each measured 2026-12-28): in `loops::version_of`, drop
/// the digest's comparison, and the moved text's press saves a version;
/// save whatever the head holds, and the second press writes a second one;
/// in `press`, answer a paste's save as an install's end, and the text is
/// not drawn back; in `install`, save before the grant is checked, and the
/// press not granted leaves a version.
#[tokio::test]
async fn the_loop_step_installs_the_text_it_showed() {
    let Some(mut o) = operated_saying(
        &CEILING,
        &[capability::LOOP, capability::NAMED, capability::MOVE],
    )
    .await
    else {
        return;
    };
    let (setup, karl) = laid(&mut o).await;
    let s = o.rig.store().clone();
    let (app, ada) = (o.rig.app.clone(), o.ada_session.clone());
    let page_at = format!("/workbench/make/{setup}");
    let post_at = format!("{page_at}/loop");
    let bare = &LOOPS[0];

    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(open_step(&page), "Loop", "{page}");
    assert!(
        page.contains(bare.text.trim_end()),
        "the whole text: {page}"
    );
    assert!(page.contains(bare.sha256), "{page}");
    assert!(
        page.contains(r#"class="primary">Install this loop</button>"#),
        "{page}"
    );
    let fields = |sha256: &str, head: &str, cap: &str| {
        form(&[
            ("loop", bare.key),
            ("sha256", sha256),
            ("head", head),
            ("cap", cap),
        ])
    };
    for (sha256, cap, want) in [
        (digest("another"), "8", StatusCode::CONFLICT),
        (bare.sha256.to_owned(), "0", StatusCode::BAD_REQUEST),
        (bare.sha256.to_owned(), "64", StatusCode::BAD_REQUEST),
        (bare.sha256.to_owned(), "many", StatusCode::BAD_REQUEST),
    ] {
        let (status, _, body) = send_as(
            &app,
            "POST",
            &post_at,
            Some(fields(&sha256, "0", cap)),
            &ada,
        )
        .await;
        assert_eq!(status, want, "{body}");
        assert_eq!(open_step(&body), "Loop");
    }
    let role = |sql: &'static str| {
        let pool = s.pool.clone();
        async move { sqlx::query(sql).execute(&pool).await.unwrap() }
    };
    role("UPDATE role SET verbs = array_remove(verbs, 'install-loop') WHERE name = 'operator'")
        .await;
    let held = decoded(&drawn(&app, &page_at, &ada).await);
    assert!(
        held.contains(r#"disabled aria-describedby="bench-why""#),
        "{held}"
    );
    let ungranted = fields(bare.sha256, "0", "8");
    let (status, _, body) = send_as(&app, "POST", &post_at, Some(ungranted), &ada).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    role("UPDATE role SET verbs = verbs || '{install-loop}' WHERE name = 'operator'").await;
    assert!(s.loop_head(&karl).await.unwrap().is_none(), "nothing saved");

    state_is(&o, "idle").await;
    let loaded = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(open_step(&loaded), "Loop", "{loaded}");
    assert!(
        loaded.contains(&format!(r#"href="/agents/{}""#, o.karl)),
        "{loaded}"
    );
    assert!(loaded.contains("Unload the agent on its page"), "{loaded}");
    state_is(&o, "unloaded").await;
    nothing_asked(&mut o).await;

    let pressed = posted(
        &o,
        post_at.clone(),
        fields(&field(&page, "sha256"), &field(&page, "head"), "5"),
    );
    let id = install_asked(&mut o, bare.text, 5).await;
    // A second press before the answer sends nothing, and says what to do.
    let now = decoded(&drawn(&app, &page_at, &ada).await);
    let again = fields(bare.sha256, &field(&now, "head"), "5");
    let (status, _, body) = send_as(&app, "POST", &post_at, Some(again), &ada).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains(ASKED_ALREADY), "{body}");
    let refusal = json!({"kind": "loop_refused", "cause": "digest"});
    o.admin_con.send(said(id, "install-loop", refusal, 1)).await;
    let (status, _, body) = pressed.await.unwrap();
    let body = decoded(&body);
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(open_step(&body), "Loop");
    assert!(
        body.contains("The appliance's words: loop_refused (cause digest)."),
        "{body}"
    );

    let pressed = posted(
        &o,
        post_at.clone(),
        fields(bare.sha256, &field(&body, "head"), "8"),
    );
    let id = install_asked(&mut o, bare.text, 8).await;
    let done = json!({"kind": "loop_installed", "sha256": bare.sha256, "bytes": bare.text.len(),
                      "name": "default", "max_decodes": 8});
    o.admin_con.send(said(id, "install-loop", done, 0)).await;
    let (status, headers, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(headers[header::LOCATION], page_at.as_str());
    assert_eq!(s.loop_head(&karl).await.unwrap().unwrap().version, 1);
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(open_step(&page), "Load", "{page}");
    assert!(page.contains(&format!("{}, cap 8", bare.name)), "{page}");

    // **A pasted text**: saved, drawn back and not installed.
    let paste = decoded(&drawn(&app, &format!("{page_at}?step=loop&loop=paste"), &ada).await);
    assert!(
        paste.contains(r#"class="primary">Show this text</button>"#),
        "{paste}"
    );
    let own = "# mine\u{200b}\nloop = 1\n";
    let fields = form(&[("text", own), ("head", &field(&paste, "head"))]);
    let (status, headers, body) = send_as(&app, "POST", &post_at, Some(fields), &ada).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers[header::LOCATION],
        format!("{page_at}?step=loop").as_str()
    );
    nothing_asked(&mut o).await;
    let head = s.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!((head.version, head.text.as_str()), (2, own));
    let page = decoded(&drawn(&app, &format!("{page_at}?step=loop"), &ada).await);
    assert!(page.contains(&digest(own)), "{page}");
    assert!(
        page.contains(r#"<span class="status fail">hidden</span>"#),
        "{page}"
    );
    assert_eq!(field(&page, "loop"), head.loop_id);

    // **The second press installs the version it names.**
    let second = form(&[
        ("loop", head.loop_id.as_str()),
        ("sha256", &field(&page, "sha256")),
        ("head", &field(&page, "head")),
        ("cap", "3"),
    ]);
    let pressed = posted(&o, post_at.clone(), second);
    let id = install_asked(&mut o, own, 3).await;
    let done = json!({"kind": "loop_installed", "sha256": digest(own), "bytes": own.len(),
                      "name": "default", "max_decodes": 3});
    o.admin_con.send(said(id, "install-loop", done, 0)).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(s.loop_head(&karl).await.unwrap().unwrap().version, 2);
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert!(page.contains("my own, cap 3"), "{page}");
}

/// The library's first loop installed on karl by the Loop step's press.
pub(crate) async fn looped(o: &mut Operated, setup: &str) {
    looped_with(o, setup, &LOOPS[0], "default").await;
}

/// karl made on the Workbench as far as Load, with ada an operator of it.
pub(crate) async fn made_to_load() -> Option<Operated> {
    let carried = [capability::LOOP, capability::NAMED, capability::MOVE];
    let mut o = operated_saying(&CEILING, &carried).await?;
    let (setup, karl) = laid(&mut o).await;
    looped(&mut o, &setup).await;
    started(&o, &karl).await;
    Some(o)
}

/// A loop of the library's installed on karl by the Loop step's press, laid
/// under `name`.
pub(crate) async fn looped_with(o: &mut Operated, setup: &str, bare: &LibraryLoop, name: &str) {
    let at = format!("/workbench/make/{setup}/loop");
    let head = o.rig.store().loop_head(&o.karl.parse().unwrap()).await;
    let head = head.unwrap().map_or(0, |h| h.version).to_string();
    let fields = [
        ("loop", bare.key),
        ("sha256", bare.sha256),
        ("head", head.as_str()),
        ("cap", "8"),
    ];
    let pressed = posted(o, at, form(&fields));
    let id = install_asked_as(o, bare.text, name, 8).await;
    let done = json!({"kind": "loop_installed", "sha256": bare.sha256, "bytes": bare.text.len(),
                      "name": name, "max_decodes": 8});
    o.admin_con.send(said(id, "install-loop", done, 0)).await;
    assert_eq!(pressed.await.unwrap().0, StatusCode::SEE_OTHER);
}

/// karl's state installed, by its record alone (Spec 7.9): what Load's
/// first screen waits for, whose own tests press it.
pub(crate) async fn started(o: &Operated, karl: &AgentId) {
    use crate::store::audit::{PersonMethod, Principal, Target};
    let s = o.rig.store();
    let laid = s.schema_laid(karl).await.unwrap().unwrap().version_id;
    let person = Principal::Person {
        person_id: &o.ada,
        method: PersonMethod::Session,
    };
    let action = crate::surfaces::prepare_move::INSTALL_ACTION;
    let first = s
        .audit_first(person, Target::Agent(karl.as_str()), action)
        .await
        .unwrap();
    s.state_install_record(&first, karl, &o.ada, &laid, (1, &digest("p"), 1), &[])
        .await
        .unwrap();
    s.audit_outcome(&first, true).await.unwrap();
}

/// The next install admin-con is asked, whole, as `default`.
async fn install_asked(o: &mut Operated, text: &str, cap: u64) -> u64 {
    install_asked_as(o, text, "default", cap).await
}

/// The next install admin-con is asked, whole, laid under `laid_as`.
async fn install_asked_as(o: &mut Operated, text: &str, laid_as: &str, cap: u64) -> u64 {
    loop {
        match o.admin_con.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(ToClient::InstallLoop {
                id,
                sha256,
                bytes,
                name,
                max_decodes,
                ..
            }) => {
                assert_eq!(sha256, digest(text));
                assert_eq!(bytes.decode().unwrap(), text.as_bytes());
                assert_eq!((name.as_deref(), max_decodes), (Some(laid_as), Some(cap)));
                return id;
            }
            other => panic!("expected the install, got {other:?}"),
        }
    }
}

/// **Load asks `load` only of what validated, and draws an answer only once
/// it has come** (Spec 6.6): one press asks `validate` alone; while it is
/// unanswered its part reads now and Load's waits, and a second press is
/// refused; a `validate` admin refuses asks no load, its words on its part;
/// validated, one `load` is asked, and the step's part reads done only
/// after the agent's row reads loaded: between its answer and that the part
/// reads now still and no press is offered. Talk opens once gate-con is
/// connected too. A refusal is not drawn again after a load from elsewhere.
///
/// Perturbations (each measured 2026-12-28): in `load::validate_then_load`,
/// go on whatever `validate` answered, and the refused one asks a load; give
/// the place up at the load's answer, and the press is offered over it; in
/// `loading`, draw Load done once `validate` ended, and its part reads so
/// with no answer; lead on without the gate, and Talk opens early; keep a
/// failure over a loaded agent, and it is drawn again after the unload.
#[tokio::test]
async fn load_asks_only_what_validated_and_draws_an_answer_once_it_has_come() {
    let Some(mut o) = operated_saying(
        &CEILING,
        &[capability::LOOP, capability::NAMED, capability::MOVE],
    )
    .await
    else {
        return;
    };
    let (setup, karl) = laid(&mut o).await;
    looped(&mut o, &setup).await;
    started(&o, &karl).await;
    let (app, ada) = (o.rig.app.clone(), o.ada_session.clone());
    let page_at = format!("/workbench/make/{setup}");
    let post_at = format!("{page_at}/load");
    let press = || {
        let (app, uri, ada) = (app.clone(), post_at.clone(), ada.clone());
        async move { send_as(&app, "POST", &uri, Some(String::new()), &ada).await }
    };

    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(open_step(&page), "Load", "{page}");
    // Its gate-con never connected: Load says so, and no banner does, nor
    // the banner's own read (Spec 2.14).
    assert!(!page.contains("turns unavailable"), "{page}");
    let quiet = format!(r#"hx-get="/availability?agent={}&making=true""#, o.karl);
    assert!(page.contains(&quiet), "{page}");
    assert_eq!(parts(&page), ["waits", "waits", "waits"], "{page}");
    assert!(
        page.contains(r#"class="primary">Validate and load</button>"#),
        "{page}"
    );

    let (status, _, body) = press().await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "validate");
    let page = until(&app, &setup, &ada, "starts nothing").await;
    assert_eq!(parts(&page), ["now", "waits", "waits"], "{page}");
    let (status, _, body) = press().await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let refusal = json!({"kind": "invalid", "member": "model"});
    o.admin_con.send(said(id, "validate", refusal, 1)).await;
    let page = until(&app, &setup, &ada, "did not pass the agent's parts").await;
    assert_eq!(parts(&page), ["stopped", "waits", "waits"], "{page}");
    assert!(page.contains("invalid (member model)"), "{page}");
    assert!(
        page.contains("Put right what it names, then press Validate and load again."),
        "{page}"
    );
    nothing_asked(&mut o).await;
    state_is(&o, "idle").await;
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(parts(&page), ["done", "done", "now"], "{page}");
    state_is(&o, "unloaded").await;
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(parts(&page), ["waits", "waits", "waits"], "{page}");

    let (status, _, body) = press().await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "validate");
    let done = json!({"kind": "validated"});
    o.admin_con.send(said(id, "validate", done, 0)).await;
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "load");
    let page = until(&app, &setup, &ada, "moves into the cards").await;
    assert_eq!(parts(&page), ["done", "now", "waits"], "{page}");

    let state = json!({"kind": "state", "state": "idle"});
    o.admin_con.send(said(id, "load", state, 0)).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(parts(&page), ["done", "now", "waits"], "{page}");
    let (status, _, body) = press().await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    state_is(&o, "idle").await;
    let page = until(&app, &setup, &ada, "It connects by itself").await;
    assert_eq!(open_step(&page), "Load");
    assert_eq!(parts(&page), ["done", "done", "now"], "{page}");

    let _gate = dial_gate(&o).await;
    let mut to = None;
    for _ in 0..100 {
        (_, to, _) = read_again(&app, &setup, &ada, "load").await;
        if to.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(to, Some(page_at.clone()));
}

/// **A load refused says what admin wrote beside its answer, and what the
/// agent's process wrote last** (Spec 6.6), each on a line of its own: that
/// load's own fault, known by its time, whether it crossed the link before
/// the answer or after it, and never the fault of a run before. A load
/// with no fault of its own is said without one, once the wait has passed.
/// The agent's page holds the latest run's, and no longer once a later run
/// writes. **The setup's page is an admin's, and draws both to a person who
/// holds a grant on the agent alone** (Spec 2.13).
///
/// Perturbations: draw both whoever reads, and an admin with no grant reads
/// them. (Each measured 2026-12-30) take any fault in the window,
/// and the first load is said with the older run's line; read the window
/// once and never wait, and no load is seen to wait for its fault; leave
/// admin's standard error out, and it is not on the step; read every run's
/// for the agent's page, and the older line stands there still.
#[tokio::test]
async fn a_load_refused_says_what_its_parts_wrote_last() {
    use crate::entries_tests::fault_event;
    use crate::link::frames::Took;
    let Some(mut o) = operated_saying(
        &CEILING,
        &[capability::LOOP, capability::NAMED, capability::MOVE],
    )
    .await
    else {
        return;
    };
    let (setup, karl) = laid(&mut o).await;
    looped(&mut o, &setup).await;
    started(&o, &karl).await;
    let (app, ada) = (o.rig.app.clone(), o.ada_session.clone());
    let post_at = format!("/workbench/make/{setup}/load");
    let refused_at = |id: u64, verb: &str, started_ms: u64| {
        let mut refused = said(id, verb, json!({"kind": "no_residency"}), 1);
        if let FromClient::Verb { outcome, .. } = &mut refused {
            let outcome = outcome.as_mut().unwrap();
            outcome.stderr = Some(format!("weaver-admin: {started_ms} <b>\n"));
            outcome.took = Some(Took {
                started_ms,
                elapsed_ms: 100,
            });
        }
        refused
    };
    let agents = format!("/agents/{}", o.karl);

    o.admin_con
        .send(fault_event(1, "run-1", 500, "an old line"))
        .await;
    for (n, started_ms, before) in [
        (2, 1_000, None),
        (3, 2_000, Some(true)),
        (4, 3_000, Some(false)),
    ] {
        let (status, _, body) = send_as(&app, "POST", &post_at, Some(String::new()), &ada).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        let (id, _, _) = take_verb(&mut o.admin_con).await;
        let done = json!({"kind": "validated"});
        o.admin_con.send(said(id, "validate", done, 0)).await;
        let (id, verb, _) = take_verb(&mut o.admin_con).await;
        assert_eq!(verb, "load");
        let word = format!("line {n}");
        let own = fault_event(n, &format!("run-{n}"), started_ms + 50, &word);
        let answer = refused_at(id, "load", started_ms);
        match before {
            None => o.admin_con.send(answer).await,
            Some(true) => {
                o.admin_con.send(own).await;
                o.admin_con.send(answer).await;
            }
            Some(false) => {
                let windows = o.rig.listener.windows();
                let watchers = windows.watchers(&o.karl);
                o.admin_con.send(answer).await;
                // It watches the window and reads it with no wait between,
                // so once it is seen to watch, it has read a window that
                // holds no word of this load.
                let soon = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
                while windows.watchers(&o.karl) == watchers {
                    assert!(tokio::time::Instant::now() < soon, "the window is not read");
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                o.admin_con.send(own).await;
            }
        }
        let page = until(&app, &setup, &ada, &format!("weaver-admin: {started_ms}")).await;
        assert_eq!(parts(&page), ["done", "stopped", "waits"], "{page}");
        let wrote = format!(
            "The appliance's words: no_residency.\nThe appliance also wrote: weaver-admin: {started_ms} <b>"
        );
        assert!(decoded(&page).contains(&wrote), "{page}");
        let last = format!("\nThe model's process wrote last: {word}<");
        assert_eq!(page.contains(&last), before.is_some(), "{n}: {page}");
        assert!(!page.contains("an old line"), "{page}");

        let run = decoded(&drawn(&app, &agents, &ada).await);
        let (row, old) = ("<tr><th>Last words</th>", "wrote last: an old line");
        assert!(run.contains(row), "{run}");
        assert_eq!(run.contains(old), before.is_none(), "{n}: {run}");
        assert_eq!(run.contains(&word), before.is_some(), "{n}: {run}");
    }

    // **A `validate` refused starts nothing**: admin's words alone.
    let (status, _, body) = send_as(&app, "POST", &post_at, Some(String::new()), &ada).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (id, _, _) = take_verb(&mut o.admin_con).await;
    o.admin_con.send(refused_at(id, "validate", 3_000)).await;
    let page = until(&app, &setup, &ada, "did not pass the agent's parts").await;
    assert!(page.contains("also wrote: weaver-admin: 3000"), "{page}");
    assert!(!page.contains("wrote last"), "{page}");

    // **An admin with no grant on the agent** reads the refusal alone.
    let s = o.rig.store();
    let gone = crate::host::grant_remove(s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(gone.ok, "{}", gone.value);
    let page = decoded(&drawn(&app, &format!("/workbench/make/{setup}"), &ada).await);
    assert!(page.contains("did not pass the agent's parts"), "{page}");
    assert!(!page.contains("also wrote"), "{page}");
}

/// The `validate` in flight passed and the `load` after it refused since the
/// agent runs: the step's page then.
async fn refused_again(o: &mut Operated, app: &axum::Router, setup: &str, by: &str) -> String {
    let (id, _, _) = take_verb(&mut o.admin_con).await;
    let done = json!({"kind": "validated"});
    o.admin_con.send(said(id, "validate", done, 0)).await;
    let (id, verb, _) = take_verb(&mut o.admin_con).await;
    assert_eq!(verb, "load");
    let runs = json!({"kind": "agent_running"});
    o.admin_con.send(said(id, "load", runs, 1)).await;
    until(app, setup, by, "Press Unload first").await
}

/// **A load refused since the agent runs says to unload first, and offers
/// it** (Spec 6.6): the step names Unload in words before admin's own, and
/// its button beside them asks the person's `unload`, whose answer stands in
/// a place of its own. Ended well, the failure is said no more. An unload
/// that ended otherwise says to read the agent's page, and one that stopped
/// at its save point says that the page asks. Where the connection takes no
/// unload, no button stands and the words say who presses it.
///
/// Perturbations (each measured 2026-12-30): mark no load as refused so, and
/// no button stands; offer the button whatever the ceiling carries, and it
/// stands over a connection that takes none; keep the failure past the
/// unload, and the step still draws it, from the step and from the agent's
/// page alike.
#[tokio::test]
async fn a_load_refused_since_the_agent_runs_offers_the_unload() {
    let with = [&CEILING[..], &["unload"]].concat();
    for ceiling in [&with[..], &CEILING] {
        let caps = [capability::LOOP, capability::NAMED, capability::MOVE];
        let Some(mut o) = operated_saying(ceiling, &caps).await else {
            return;
        };
        let (setup, karl) = laid(&mut o).await;
        looped(&mut o, &setup).await;
        started(&o, &karl).await;
        let (app, ada) = (o.rig.app.clone(), o.ada_session.clone());
        let at = format!("/workbench/make/{setup}");
        let (status, _, body) = send_as(
            &app,
            "POST",
            &format!("{at}/load"),
            Some(String::new()),
            &ada,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        let page = refused_again(&mut o, &app, &setup, &ada).await;
        assert_eq!(parts(&page), ["done", "stopped", "waits"], "{page}");
        assert!(page.contains("words: agent_running."), "{page}");
        let button = format!(r#"hx-post="{at}/unload""#);
        let offered = ceiling.contains(&"unload");
        assert_eq!(
            page.matches(&button).count(),
            usize::from(offered),
            "{page}"
        );
        let told = page.contains("You cannot press Unload here");
        assert_eq!(told, !offered, "{page}");
        if !offered {
            continue;
        }

        // The button is for the run that the page shows as loaded, and a press
        // of an older page asks nothing.
        says_loaded(&mut o, Some("r-2")).await;
        let shown = drawn(&app, &at, &ada).await;
        let of = r#"<input type="hidden" name="run" value="r-2">"#;
        assert_eq!(shown.matches(of).count(), 1, "{shown}");
        let old = posted(&o, format!("{at}/unload"), "verb=unload&run=r-1".to_owned());
        let (status, _, body) = old.await.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        for (kind, exit, words) in [
            ("out_of_order", 1, "words: out_of_order"),
            (
                "save_point_not_taken",
                1,
                "Its page asks you what to do next",
            ),
            (
                "unloaded",
                0,
                "The agent is unloaded. Press Validate and load now.",
            ),
        ] {
            let pressed = posted(&o, format!("{at}/unload"), "verb=unload&run=r-2".to_owned());
            let (id, verb, _) = take_verb(&mut o.admin_con).await;
            assert_eq!(verb, "unload");
            let answer = json!({"kind": kind, "missed": "answer"});
            o.admin_con.send(said(id, "unload", answer, exit)).await;
            let (status, _, body) = pressed.await.unwrap();
            assert_eq!(status, StatusCode::OK, "{body}");
            assert!(decoded(&body).contains(words), "{kind}: {body}");
            let page = decoded(&drawn(&app, &at, &ada).await);
            assert_eq!(page.contains("Press Unload first"), exit != 0, "{page}");
        }

        says_loaded(&mut o, None).await;

        // The same from the agent's page: its unload ends the words too.
        let (status, _, body) = send_as(
            &app,
            "POST",
            &format!("{at}/load"),
            Some(String::new()),
            &ada,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        let page = refused_again(&mut o, &app, &setup, &ada).await;
        assert!(page.contains(&button), "{page}");
        let pressed = ask(&o.rig, &ada, &o.karl, "unload");
        let (id, _, _) = take_verb(&mut o.admin_con).await;
        let answer = json!({"kind": "unloaded"});
        o.admin_con.send(said(id, "unload", answer, 0)).await;
        assert_eq!(pressed.await.unwrap().0, StatusCode::OK);
        let page = decoded(&drawn(&app, &at, &ada).await);
        assert!(!page.contains("Press Unload first"), "{page}");

        // The person's own `validate` in flight from the agent's page: the
        // step's sends nothing, and says what to do (Spec 2.13).
        let first = ask(&o.rig, &ada, &o.karl, "validate");
        let (id, _, _) = take_verb(&mut o.admin_con).await;
        let (status, _, body) = send_as(
            &app,
            "POST",
            &format!("{at}/load"),
            Some(String::new()),
            &ada,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        let page = until(&app, &setup, &ada, ASKED_ALREADY).await;
        assert_eq!(parts(&page), ["stopped", "waits", "waits"], "{page}");
        let done = json!({"kind": "validated"});
        o.admin_con.send(said(id, "validate", done, 0)).await;
        assert_eq!(first.await.unwrap().0, StatusCode::OK);
    }
}
