//! conforms: web-a-build-runs-its-parts-in-order-and-stops-at-the-first-failure
//! conforms: web-the-workbenchs-state-step-stages-and-then-lays-one-schema
//!
//! The Workbench's Build and State (Spec 6.6): Build over the setup rig,
//! its copy and its check stand-ins; State over the real listener and a
//! fake admin-con.

use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::http::{StatusCode, header};
use serde_json::json;

use crate::admin_tests::{form, send_as};
use crate::confirm_check_tests::Answering;
use crate::confirm_transfer_tests::Mode;
use crate::hugging_face::base_identity::BaseIdentities;
use crate::link::frames::{FromClient, ToClient, VerbOutcome, capability};
use crate::page_words::decoded;
use crate::setup_models_tests::setup_of;
use crate::setup_place_tests::to_confirm;
use crate::store::AgentId;
use crate::store::schema::{TEMPLATE_1_V2_VERSION, TEMPLATE_1_VERSION};
use crate::verbs_tests::{Operated, operated_saying};
use crate::workbench_tests::{drawn, open_step, reporting_rig};

/// The Build step of `setup`, once it reads `words`, within ten seconds.
pub(crate) async fn until(app: &axum::Router, setup: &str, session: &str, words: &str) -> String {
    let mut page = String::new();
    for _ in 0..200 {
        page = decoded(&drawn(app, &format!("/workbench/make/{setup}"), session).await);
        if page.contains(words) {
            return page;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the step never read {words:?}: {page}");
}

/// Until the appliance was asked for `n` copies: the step says the copy
/// runs a moment before the ask goes out.
async fn copies_asked(rig: &crate::setup_tests::Rig, n: usize) {
    for _ in 0..200 {
        if rig.transfers.holds() {
            assert_eq!(rig.transfers.asked(), n);
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the copy was never asked for");
}

/// The parts of Build as the page draws them, each its state's word.
pub(crate) fn parts(page: &str) -> Vec<String> {
    let list = &page[page.find(r#"class="bench-parts""#).expect("the parts")..];
    let list = &list[..list.find("</ol>").expect("their end")];
    list.split("<li>")
        .skip(1)
        .map(|part| {
            let word = &part[part.find("<span class=\"status").expect("a state")..];
            let word = &word[word.find('>').unwrap() + 1..];
            word[..word.find('<').unwrap()].to_owned()
        })
        .collect()
}

/// The step's read again, and where it leads if it leads anywhere.
pub(crate) async fn read_again(
    app: &axum::Router,
    setup: &str,
    session: &str,
    step: &str,
) -> (StatusCode, Option<String>, String) {
    let uri = format!("/workbench/make/{setup}/now?step={step}");
    let (status, headers, body) = send_as(app, "GET", &uri, None, session).await;
    let to = headers
        .get("hx-redirect")
        .map(|to| to.to_str().unwrap().to_owned());
    (status, to, decoded(&body))
}

/// The button pressed with the version the form holds, which is the one its
/// page was drawn with: the step's own reads redraw no form.
async fn press(
    app: &axum::Router,
    setup: &str,
    session: &str,
    version: &str,
) -> (StatusCode, String) {
    let uri = format!("/workbench/make/{setup}/build");
    let fields = form(&[("version", version)]);
    let (status, _, body) = send_as(app, "POST", &uri, Some(fields), session).await;
    (status, decoded(&body))
}

/// The version the step's form holds.
fn version_held(page: &str) -> String {
    let after = r#"name="version" value=""#;
    let rest = &page[page.find(after).expect("the form's version") + after.len()..];
    rest[..rest.find('"').unwrap()].to_owned()
}

/// **A build runs its parts in order and stops at its first failure** (Spec
/// 6.6, 2.14). One press copies the model, waits for the appliance to make
/// the agent, and asks the check, each only once the one before it ended;
/// a second press meanwhile is refused and asks nothing. Once the check
/// passed the step leads on. A copy that fails, an agent not made in the
/// wait and a check that does not pass each stop the build in their own
/// words, ask nothing after, and leave the button to ask what is left, with
/// the version the page was first drawn with.
///
/// Perturbations (each measured 2026-12-28): in `run`, ask the check before
/// the agent is made, and the check is asked early; in `made`, answer once
/// the wait is over, and a check of no agent is asked; in `check`, ask
/// again where one did not pass, and it is asked twice; in `Builds::start`,
/// take the place whatever holds it, and the second press begins another;
/// in `build_pressed`, hold a confirmed setup to the page's version, and the
/// press after a stop is refused.
#[tokio::test]
async fn a_build_runs_its_parts_in_order_and_stops_at_the_first_failure() {
    let Some((rig, reported, _cache)) = reporting_rig().await else {
        return;
    };
    let s = rig.store();
    let _identities =
        BaseIdentities::start(s.clone(), rig.puller.cache().clone(), rig.puller.verified());
    let app = &rig.app;
    let asked = || rig.checks.asked.load(Ordering::SeqCst);
    let (ada, _) = setup_of(&rig, "otto").await;

    // **The whole of it, in order.**
    let (karl, _) = to_confirm(&rig, &reported, &ada, "karl", false, true).await;
    let page = drawn(app, &format!("/workbench/make/{karl}"), &ada).await;
    assert_eq!(open_step(&page), "Build");
    assert_eq!(parts(&page), ["done", "waits", "waits", "waits"], "{page}");
    assert!(
        page.contains(r#"class="primary">Build it</button>"#),
        "{page}"
    );
    assert!(!page.contains("/now?step="), "nothing moves: {page}");
    rig.transfers.set(Mode::Held);
    rig.checks.carries_as(false);
    rig.checks.hold();
    let held = version_held(&page);
    let (status, body) = press(app, &karl, &ada, "0").await;
    assert_eq!(status, StatusCode::CONFLICT, "another version's: {body}");
    assert_eq!(rig.transfers.asked(), 0);
    let (status, body) = press(app, &karl, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let page = until(app, &karl, &ada, "The appliance copies each file").await;
    assert_eq!(parts(&page), ["done", "now", "waits", "waits"], "{page}");
    assert!(page.contains("/now?step=build"), "{page}");
    assert!(page.contains("disabled"), "{page}");
    let (status, body) = press(app, &karl, &ada, &held).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("This agent's build runs already"), "{body}");
    copies_asked(&rig, 1).await;
    // A copy with no word of its files yet draws no bar, and one with a word
    // does.
    rig.transfers.say_nothing_of_the_files();
    let page = drawn(app, &format!("/workbench/make/{karl}"), &ada).await;
    assert!(!page.contains("<progress"), "{page}");
    rig.transfers.report_progress(3);
    let page = drawn(app, &format!("/workbench/make/{karl}"), &ada).await;
    assert!(page.contains("<progress"), "{page}");

    rig.transfers.release(None).await;
    let page = until(app, &karl, &ada, "Its console shows each part of it").await;
    assert_eq!(parts(&page), ["done", "done", "now", "waits"], "{page}");
    let looked = || rig.checks.soon.lock().unwrap().len();
    for _ in 0..200 {
        if looked() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(looked(), 1, "its ceiling is read again soon");
    assert_eq!(asked(), 0, "no agent is made yet");
    rig.checks.carries_as(true);
    let page = until(app, &karl, &ada, "The appliance reads the copy").await;
    assert_eq!(parts(&page), ["done", "done", "done", "now"], "{page}");
    assert_eq!(looked(), 0, "and no longer once it is made");
    let (status, to, body) = read_again(app, &karl, &ada, "build").await;
    assert_eq!((status, to), (StatusCode::OK, None), "{body}");
    assert!(!body.contains("<html"), "{body}");
    assert_eq!(parts(&body), ["done", "done", "done", "now"], "{body}");
    assert!(body.contains(r#"hx-swap-oob="true""#), "{body}");
    assert_eq!(asked(), 1);
    rig.checks.release();
    let page = until(app, &karl, &ada, "Lay this schema").await;
    assert_eq!(open_step(&page), "State");
    let (_, to, body) = read_again(app, &karl, &ada, "build").await;
    assert_eq!(to, Some(format!("/workbench/make/{karl}")), "{body}");
    assert_eq!((asked(), rig.transfers.asked()), (1, 1));

    // **A copy that fails** asks for no agent and no check.
    let (lena, _) = to_confirm(&rig, &reported, &ada, "lena", false, true).await;
    let held = version_held(&drawn(app, &format!("/workbench/make/{lena}"), &ada).await);
    let (status, body) = press(app, &lena, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    until(app, &lena, &ada, "The appliance copies each file").await;
    copies_asked(&rig, 2).await;
    rig.transfers.release(Some("the disk is full")).await;
    let page = until(app, &lena, &ada, ">stopped<").await;
    assert_eq!(
        parts(&page),
        ["done", "stopped", "waits", "waits"],
        "{page}"
    );
    assert!(
        page.contains(r#"class="primary">Build it</button>"#),
        "{page}"
    );
    let next = "m-00001-of-00002.gguf: the disk is full. Press Build it again";
    assert!(page.contains(next), "{page}");
    // A server started again remembers no build: the row says the same.
    rig.builds.forget(&lena);
    let page = decoded(&drawn(app, &format!("/workbench/make/{lena}"), &ada).await);
    assert_eq!(parts(&page), ["done", "stopped", "waits", "waits"]);
    assert!(page.contains(next), "{page}");
    assert_eq!(asked(), 1);

    // **An agent not made in the wait**: the copy stands, and the button
    // asks what is left.
    rig.transfers.set(Mode::Instant);
    rig.checks.carries_as(false);
    rig.builds.wait_for_the_agent(Duration::from_millis(200));
    let (status, body) = press(app, &lena, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let page = until(app, &lena, &ada, "The appliance has not made the agent").await;
    assert_eq!(parts(&page), ["done", "done", "stopped", "waits"], "{page}");
    assert!(
        page.contains(r#"class="primary">Check the model</button>"#),
        "{page}"
    );
    assert_eq!(asked(), 1);

    // **What no wait can bring** ends the build at once.
    rig.builds.wait_for_the_agent(Duration::from_secs(60));
    rig.checks.takes_as(Some(false));
    let (status, body) = press(app, &lena, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    until(app, &lena, &ada, "Start or update that service").await;
    rig.checks.takes_as(Some(true));
    assert_eq!(asked(), 1);

    // **A check that does not pass** is asked once, and again on a press. It
    // is said in a plain sentence first, the appliance's own words last.
    rig.checks.carries_as(true);
    rig.checks.answer(Answering::Outcome(
        1,
        json!({"kind": "model_unread", "path": "m-00002-of-00002.gguf",
               "reason": "no such file"}),
    ));
    let (status, body) = press(app, &lena, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let page = until(app, &lena, &ada, "no such file").await;
    assert_eq!(parts(&page), ["done", "done", "done", "stopped"], "{page}");
    assert!(
        page.contains("<p>The appliance could not read the model's copy. Press Check the model")
            && page.contains("words: model_unread (no such file).</p>"),
        "{page}"
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(asked(), 2);
    rig.checks.answer(Answering::Outcome(
        1,
        json!({"kind": "model_mismatch", "check": "file-type", "declared": "bf16",
               "found": "absent", "path": "m-00001-of-00002.gguf"}),
    ));
    let (status, body) = press(app, &lena, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let page = until(app, &lena, &ada, "is not the one you picked").await;
    assert!(
        page.contains("<p>The model's copy on the appliance is not the one you picked")
            && page.contains("make another agent")
            && page.contains("words: model_mismatch (file-type).</p>"),
        "{page}"
    );
    rig.checks.answer(Answering::Outcome(
        0,
        json!({"kind": "model_checked", "file_type": "bf16", "files": 2, "artifact": "m"}),
    ));
    let (status, body) = press(app, &lena, &ada, &held).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    until(app, &lena, &ada, "Lay this schema").await;
    assert_eq!(asked(), 4);

    // The reads and the press hold to the page's gates.
    let (_, bea) =
        crate::admin_tests::signed_in(app, s, &mut crate::passkeys_tests::authenticator(), "bea")
            .await;
    assert_eq!(
        read_again(app, &lena, &bea, "build").await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        press(app, &lena, &bea, &held).await.0,
        StatusCode::FORBIDDEN
    );
    let uri = format!("/workbench/make/{lena}/state");
    let (status, _, _) = send_as(app, "POST", &uri, Some(String::new()), &bea).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let refused: Vec<String> = sqlx::query_scalar(
        "SELECT action FROM audit WHERE target_id = $1 AND refusal = 'not an admin' ORDER BY action",
    )
    .bind(&lena)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert_eq!(refused, ["schema lay", "setup confirm"]);
    let (status, _, _) = read_again(app, &lena, "no-session", "build").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// **karl's setup, built**: confirmed, with its tuple and a check that
/// passed, by SQL, since a test of a later step is not of Build.
pub(crate) async fn built(o: &Operated) -> String {
    let s = o.rig.store();
    let mut conn = s.pool.acquire().await.unwrap();
    for sql in [
        "INSERT INTO model_pull (pull_id, repository, commit_id, asked_by, state, finished_at) \
         VALUES ('mp-00000000000000c1', 'org/m', repeat('c', 40), $1, 'verified', now())",
        "INSERT INTO base_identity (repository, commit_id, choice, blake3, bytes, pull_id) \
         SELECT 'org/m', repeat('c', 40), 'm.gguf', repeat('b', 64), 1, 'mp-00000000000000c1' \
         WHERE $1 <> ''",
        "INSERT INTO agent_setup (setup_id, name, begun_by, state, context_length, turn_context, \
         devices, agent_id, paired_as, paired_at) \
         SELECT 'st-00000000000000c1', 'karl', $1, 'confirmed', 4096, 'continuous', '{0}', \
         agent_id, 'pair', now() FROM agent WHERE name = 'karl'",
        "INSERT INTO deployment_tuple (tuple_id, setup_id, confirmed_by, decoder_pull, \
         decoder_repository, decoder_commit, decoder_choice, decoder_parts, base_blake3, \
         context_length, max_tokens_per_turn, turn_context, virtual_machine, devices, \
         box_members, decoder_file_type) \
         VALUES ('dt-00000000000000c1', 'st-00000000000000c1', $1, 'mp-00000000000000c1', \
         'org/m', repeat('c', 40), 'm.gguf', $2, repeat('b', 64), 4096, 4096, 'continuous', \
         true, '{0}', $3, 'f16')",
    ] {
        let mut query = sqlx::query(sql).bind(&o.ada);
        if sql.contains("$2") {
            query = query.bind(json!([{
                "path": "m.gguf", "blob": "b".repeat(64), "sha256": "b".repeat(64), "bytes": 1,
            }]));
            query = query.bind(json!(crate::setup_place_tests::box_members()));
        }
        query
            .execute(&mut *conn)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    drop(conn);
    crate::workbench_tests::checked(s, "st-00000000000000c1").await;
    "st-00000000000000c1".to_owned()
}

/// **The agent's page says who confirmed its parts, and when** (Spec 2.13,
/// #704), in its pane that is read again too, and says nothing of it for an
/// agent that was not made on this server.
///
/// Perturbations (each tried 2027-01-01): say nothing of it for any agent, or
/// say it for an agent that nobody confirmed here.
#[tokio::test]
async fn the_agents_page_says_who_confirmed_its_parts_and_when() {
    let Some(o) = operated_saying(&["show"], &[capability::MOVE]).await else {
        return;
    };
    let pages = ["", "/run"].map(|to| format!("/agents/{}{to}", o.karl));
    for uri in &pages {
        let page = drawn(&o.rig.app, uri, &o.bea_session).await;
        assert!(!page.contains("<th>Parts</th>"), "{uri}: {page}");
    }
    built(&o).await;
    let at: String = sqlx::query_scalar(
        "SELECT to_char(confirmed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS') \
         FROM deployment_tuple",
    )
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap();
    let said = format!("<th>Parts</th><td>confirmed by ada, {at} UTC</td>");
    for uri in &pages {
        let page = drawn(&o.rig.app, uri, &o.bea_session).await;
        assert_eq!(page.matches(&said).count(), 1, "{uri}: {page}");
    }
}

/// The next lay admin-con is asked: its id, its origin and its digest.
async fn lay_asked(o: &mut Operated) -> (u64, String, String) {
    loop {
        match o.admin_con.recv().await {
            Some(ToClient::Ack { .. }) => {}
            Some(ToClient::LaySchema {
                id, origin, sha256, ..
            }) => return (id, origin, sha256),
            other => panic!("expected the lay, got {other:?}"),
        }
    }
}

async fn no_lay_asked(o: &mut Operated) {
    while let Some(frame) = o.admin_con.recv().await {
        assert!(matches!(frame, ToClient::Ack { .. }), "{frame:?}");
    }
}

fn answer(id: u64, answer: serde_json::Value, exit: i32) -> FromClient {
    FromClient::Verb {
        id,
        outcome: Some(VerbOutcome {
            verb: "lay-schema".into(),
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

/// The fields State's own form posts, as the page draws them.
fn state_fields(page: &str) -> (String, String) {
    let value = |after: &str| {
        let rest = &page[page
            .find(after)
            .unwrap_or_else(|| panic!("{after}: {page}"))..];
        let rest = &rest[rest.find("value=\"").unwrap() + 7..];
        rest[..rest.find('"').unwrap()].to_owned()
    };
    (value(r#"name="staged""#), value(r#"name="schema""#))
}

/// The list's value for the saved version `version_id`.
fn offered(page: &str, version_id: &str) -> String {
    let after = format!("value=\"{version_id}@");
    let at = page
        .find(&after)
        .unwrap_or_else(|| panic!("{version_id} is offered: {page}"));
    let value = &page[at + 7..];
    value[..value.find('"').unwrap()].to_owned()
}

/// What a press says that met the same person's own, not yet answered.
pub(crate) const ASKED_ALREADY: &str = "This press sent nothing. Load the page again in a few seconds, and press once more if it is still to do.";

/// **The version picked from State's list laid on karl**, as a person picks
/// it.
pub(crate) async fn lay_picked(o: &mut Operated, setup: &str, picked: &str) {
    let (app, ada) = (o.rig.app.clone(), o.ada_session.clone());
    let at = format!("/workbench/make/{setup}");
    let page = decoded(&drawn(&app, &at, &ada).await);
    let (staged, schema) = (state_fields(&page).0, offered(&page, picked));
    let fields = form(&[("staged", staged.as_str()), ("schema", schema.as_str())]);
    let pressed = tokio::spawn(async move {
        send_as(&app, "POST", &format!("{at}/state"), Some(fields), &ada).await
    });
    let (id, origin, sha256) = lay_asked(o).await;
    let version = o
        .rig
        .store()
        .schema_version(&origin)
        .await
        .unwrap()
        .unwrap();
    let laid = json!({"kind": "schema_laid", "sha256": sha256, "bytes": version.text.len(),
                      "version": version.version, "origin": origin, "again": false});
    o.admin_con.send(answer(id, laid, 0)).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **State stages the schema picked and then lays it** (Spec 6.6, 6.4,
/// 7.9): the first of the list stands picked, each with its digest, and Basic
/// is picked here; one press stages it over another version staged before
/// and asks one lay of it, as the person; admin's refusal is drawn on the
/// step and the step stays; the next press stages nothing again; and once
/// laid the step is done, by its name in the strip, and Loop opens. A second
/// press before the answer says to load the page again (Spec 2.13). A
/// version outside the list, and a staging that moved since the page was
/// read, ask no lay. A person whose grants carry no lay finds the button
/// held with its reason.
///
/// Perturbations (each measured 2026-12-28): in `state::lay`, drop the
/// staging, and the lay is refused as stale; drop the list's check, and a
/// version outside it is staged; ask the lay whatever the staging answered,
/// and the moved staging's press sends it.
#[tokio::test]
async fn state_stages_the_schema_picked_and_then_lays_it() {
    let o = operated_saying(&["show", "seed", "lay-schema"], &[capability::MOVE]).await;
    let Some(mut o) = o else { return };
    let s = o.rig.store().clone();
    sqlx::query("UPDATE agent SET load_state = 'unloaded' WHERE agent_id = $1")
        .bind(&o.karl)
        .execute(&s.pool)
        .await
        .unwrap();
    let karl: AgentId = o.karl.parse().unwrap();
    let app = o.rig.app.clone();
    let setup = built(&o).await;
    let page_at = format!("/workbench/make/{setup}");
    let post_at = format!("{page_at}/state");
    let (ada, ada_id) = (o.ada_session.clone(), o.ada.clone());

    // ada is an admin and holds no role on karl yet.
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(open_step(&page), "State");
    assert!(
        page.contains("disabled aria-describedby=\"bench-why\""),
        "{page}"
    );
    assert!(page.contains("/now?step=state"), "it is read again: {page}");
    let granted = crate::host::grant_add(&s, &ada_id, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);

    // Grants that carry the lay and not the staging before it hold it too.
    const GIVES: &str = "UPDATE role SET verbs = verbs || '{seed}' WHERE name = 'operator'";
    const TAKES: &str =
        "UPDATE role SET verbs = array_remove(verbs, 'seed') WHERE name = 'operator'";
    let roles = |verbs: &'static str| {
        let pool = s.pool.clone();
        async move {
            sqlx::query(verbs).execute(&pool).await.unwrap();
        }
    };
    roles(TAKES).await;
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert!(page.contains("do not carry seed"), "{page}");
    // **With one of the list staged already, that one can be laid**, and the
    // others are held.
    roles(GIVES).await;
    crate::prepare_rows_tests::stage(&s, &ada_id, &karl, TEMPLATE_1_V2_VERSION, None).await;
    roles(TAKES).await;
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert!(
        page.contains(r#"class="primary">Lay this schema</button>"#),
        "{page}"
    );
    assert!(page.contains("lay the one that is staged"), "{page}");
    roles("UPDATE role SET verbs = array_remove(verbs, 'lay-schema') WHERE name = 'operator'")
        .await;
    let held = decoded(&drawn(&app, &page_at, &ada).await);
    assert!(!held.contains("lay the one that is staged"), "{held}");
    roles("UPDATE role SET verbs = verbs || '{lay-schema}' WHERE name = 'operator'").await;
    let picks: Vec<&str> = page.split("<input type=\"radio\"").skip(1).collect();
    for pick in picks {
        let pick = &pick[..pick.find('>').unwrap()];
        let staged = pick.contains(TEMPLATE_1_V2_VERSION);
        assert_eq!(pick.contains(" checked"), staged, "{pick}");
        assert_eq!(pick.contains(" disabled"), !staged, "{pick}");
    }
    let chats = offered(&page, crate::template_library::TEMPLATES[0].version_id);
    let fields = form(&[("staged", TEMPLATE_1_V2_VERSION), ("schema", &chats)]);
    let (status, _, body) = send_as(&app, "POST", &post_at, Some(fields), &ada).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let now = s.staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(now.version.version_id, TEMPLATE_1_V2_VERSION);
    let basic = offered(&page, TEMPLATE_1_V2_VERSION);
    let fields = form(&[("staged", TEMPLATE_1_V2_VERSION), ("schema", &basic)]);
    let (as_ada, uri, session) = (app.clone(), post_at.clone(), ada.clone());
    let pressed =
        tokio::spawn(async move { send_as(&as_ada, "POST", &uri, Some(fields), &session).await });
    let (id, origin, _) = lay_asked(&mut o).await;
    assert_eq!(origin, TEMPLATE_1_V2_VERSION);
    let refusal = json!({"kind": "refused", "refusal": "storage"});
    o.admin_con.send(answer(id, refusal, 1)).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    roles(GIVES).await;

    let first = TEMPLATE_1_VERSION;
    let over = Some(TEMPLATE_1_V2_VERSION);
    crate::prepare_rows_tests::stage(&s, &ada_id, &karl, first, over).await;
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert!(
        page.contains(r#"class="primary">Lay this schema</button>"#),
        "{page}"
    );
    // **The first of the list stands picked**, and this press picks Basic.
    let (staged, first_offered) = state_fields(&page);
    let chat = &crate::template_library::TEMPLATES[0];
    assert_eq!(first_offered, offered(&page, chat.version_id));
    let context = s
        .setup_of_agent(&o.karl)
        .await
        .unwrap()
        .and_then(|setup| setup.context_length)
        .unwrap();
    assert!(context < chat.context);
    let short = format!("made for a context of 32768 tokens, and this agent has {context}.");
    assert!(page.contains(&short), "{page}");
    let schema = offered(&page, TEMPLATE_1_V2_VERSION);
    let digest = crate::link::admin_service::sha256_hex(
        s.schema_version(TEMPLATE_1_V2_VERSION)
            .await
            .unwrap()
            .unwrap()
            .text
            .as_bytes(),
    );
    assert_eq!(staged, first);
    assert_eq!(schema, format!("{TEMPLATE_1_V2_VERSION}@{digest}"));

    // What asks no lay: nothing picked, a version outside the list, and a
    // staging that moved since the page was read.
    let outside = format!("{first}@{digest}");
    for (staged, schema, want) in [
        (first, "", StatusCode::BAD_REQUEST),
        (first, outside.as_str(), StatusCode::BAD_REQUEST),
        ("", schema.as_str(), StatusCode::CONFLICT),
    ] {
        let fields = form(&[("staged", staged), ("schema", schema)]);
        let (status, _, body) = send_as(&app, "POST", &post_at, Some(fields), &ada).await;
        assert_eq!(status, want, "{body}");
        assert_eq!(open_step(&body), "State");
    }
    no_lay_asked(&mut o).await;
    let now = s.staged_schema(&karl).await.unwrap().unwrap();
    assert_eq!(now.version.version_id, first);

    let post = |staged: String| {
        let (app, uri, ada) = (app.clone(), post_at.clone(), ada.clone());
        let fields = form(&[("staged", staged.as_str()), ("schema", schema.as_str())]);
        tokio::spawn(async move { send_as(&app, "POST", &uri, Some(fields), &ada).await })
    };
    let pressed = post(staged);
    let (id, origin, sent) = lay_asked(&mut o).await;
    assert_eq!((origin.as_str(), &sent), (TEMPLATE_1_V2_VERSION, &digest));
    let refusal = json!({"kind": "refused", "refusal": "storage"});
    o.admin_con.send(answer(id, refusal, 1)).await;
    let (status, _, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(open_step(&body), "State");
    let (staged, _) = state_fields(&body);
    assert_eq!(staged, TEMPLATE_1_V2_VERSION, "it is staged already");

    // **The next press stages nothing again**, from the page the refusal
    // left as it was, which names the version staged before.
    let karl_id = o.karl.clone();
    let staged_by = || async {
        let sql = "SELECT count(*) FROM audit WHERE target_id = $1 AND person_id = $2 \
                   AND action = $3 AND answers IS NULL";
        let count: i64 = sqlx::query_scalar(sql)
            .bind(&karl_id)
            .bind(&ada_id)
            .bind(crate::store::schema::STAGE)
            .fetch_one(&s.pool)
            .await
            .unwrap();
        count
    };
    let before = staged_by().await;
    assert!(before > 0, "the staging has its record");
    let pressed = post(first.to_owned());
    let (id, _, _) = lay_asked(&mut o).await;
    assert_eq!(staged_by().await, before);
    // A second press before the answer sends nothing, and says what to do.
    let (status, _, body) = post(first.to_owned()).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains(ASKED_ALREADY), "{body}");
    let bytes = s
        .schema_version(TEMPLATE_1_V2_VERSION)
        .await
        .unwrap()
        .unwrap()
        .text
        .len();
    let laid = json!({"kind": "schema_laid", "sha256": digest, "bytes": bytes, "version": 2,
                      "origin": TEMPLATE_1_V2_VERSION, "again": false});
    o.admin_con.send(answer(id, laid, 0)).await;
    let (status, headers, body) = pressed.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(headers[header::LOCATION], page_at.as_str());
    let page = decoded(&drawn(&app, &page_at, &ada).await);
    assert_eq!(open_step(&page), "Loop");
    assert!(page.contains("Basic"), "the strip names it: {page}");
    let kept = decoded(&drawn(&app, &format!("{page_at}?step=state"), &ada).await);
    assert!(kept.contains("<dd>Basic</dd>"), "{kept}");
    assert!(!kept.contains(r#"id="bench-form""#), "{kept}");
}
