//! conforms: web-the-workbench-opens-on-the-step-the-stored-facts-say-comes-next
//! conforms: web-a-workbench-steps-answer-stays-on-the-workbench
//! conforms: web-every-workbench-step-has-one-main-button-at-its-foot
//!
//! The Workbench (Spec 6.6, `src/surfaces/setup/workbench.rs`): the page
//! where an agent is made. It opens on the step the stored facts say comes
//! next, a step's post is answered on it, and every step holds one main
//! button at its foot. Each DB-backed test runs on a store of its own. No
//! name or address here is a real one.

use std::sync::Arc;

use axum::http::{StatusCode, header};

use crate::admin_tests::{admin, form, send_as, signed_in};
use crate::hugging_face::base_identity::BaseIdentities;
use crate::passkeys_tests::authenticator;
use crate::setup_models_tests::{COMMIT, ended, pull_of, rig_boxed, setup_of};
use crate::setup_place_tests::{Reported, confirmed, decoder_picked, laid_pairing_report, post};
use crate::setup_refusal_tests::{in_place, on_its_page, send_htmx};
use crate::setup_tests::{Rig, begin};
use crate::store::Store;

const FILE: &str = "m-00001-of-00002.gguf";

/// The value of the split model's radio, `owner/name@commit:path`.
fn pick_value() -> String {
    format!("org/split@{COMMIT}:{FILE}")
}

/// A rig over the fake Hugging Face, the appliance having reported its
/// cards.
pub(crate) async fn reporting_rig() -> Option<(Rig, Arc<Reported>, tempfile::TempDir)> {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(laid_pairing_report());
    let (rig, _fake, _, cache) = rig_boxed(true, reported.clone()).await?;
    Some((rig, reported, cache))
}

/// A page answered 200 under a session.
pub(crate) async fn drawn(app: &axum::Router, uri: &str, session: &str) -> String {
    let (status, _, body) = send_as(app, "GET", uri, None, session).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    body
}

/// The status of a `GET`, and where it leads.
async fn led(app: &axum::Router, uri: &str, session: &str) -> (StatusCode, Option<String>) {
    let (status, headers, _) = send_as(app, "GET", uri, None, session).await;
    let to = headers
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    (status, to)
}

/// The name of the step the strip marks as open.
pub(crate) fn open_step(page: &str) -> String {
    const MARK: &str = r#"<span aria-current="step"><b>"#;
    let at = page
        .find(MARK)
        .unwrap_or_else(|| panic!("no step marked open: {page}"));
    let item = &page[at + MARK.len()..];
    let item = &item[..item.find("</b>").unwrap()];
    item.split_once(' ')
        .expect("a number and a name")
        .1
        .to_owned()
}

/// The pick's pull, verified, so the model is held on this server.
async fn verified(s: &Store, setup: &str) {
    assert_eq!(
        ended(s, &pull_of(s, setup, "decoder").await).await,
        "verified"
    );
}

/// A confirmed setup's model as its appliance checked it.
pub(crate) async fn checked(s: &Store, setup: &str) {
    sqlx::query(
        "INSERT INTO model_check (first_record, tuple_id, agent_id, person_id, asked_at, \
         exit_code, kind, file_type, files, artifact) \
         SELECT 'au-' || right(t.tuple_id, 16), t.tuple_id, a.agent_id, t.confirmed_by, now(), \
         0, 'model_checked', 'f16', 1, 'm' \
         FROM deployment_tuple t JOIN agent_setup a USING (setup_id) WHERE t.setup_id = $1",
    )
    .bind(setup)
    .execute(&s.pool)
    .await
    .unwrap();
}

/// A placement saved on the older page: card 0 and 4096 tokens.
async fn placed(rig: &Rig, session: &str, setup: &str, version: &str) {
    let (status, body, _) = post(
        rig,
        session,
        setup,
        "placement",
        &[
            ("version", version),
            ("context_length", "4096"),
            ("turn_context", "continuous"),
            ("device", "0"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **The Workbench opens on the step the stored facts say comes next**
/// (Spec 6.6). `/workbench` leads to Make an agent. A setup not paired
/// leads to its Pair page. A paired setup with no model opens Model, and a
/// step not yet reached opens it too, while a name that is no step's is
/// refused. A picked decoder opens Place, a saved placement Build, and a
/// step done opens again with what it kept. A confirmed setup opens Build,
/// and its Model step shows the facts with no form. A person with no
/// session or no admin grant is refused.
///
/// Perturbation: in `next_step`, answer Build for an open setup with a
/// decoder and no placement, and Place does not open after the pick.
#[tokio::test]
async fn the_workbench_opens_on_the_step_the_stored_facts_say_comes_next() {
    let Some((rig, reported, _cache)) = reporting_rig().await else {
        return;
    };
    let s = rig.store();
    let _identities =
        BaseIdentities::start(s.clone(), rig.puller.cache().clone(), rig.puller.verified());
    let (ada, setup) = setup_of(&rig, "karl").await;
    let (_, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let uri = format!("/workbench/make/{setup}");

    assert_eq!(
        led(&rig.app, "/workbench", &ada).await,
        (StatusCode::SEE_OTHER, Some("/workbench/make".to_owned()))
    );
    let (_, _, unpaired) = begin(s, &ada, "otto").await;
    let unpaired = unpaired.expect("a setup opens");
    assert_eq!(
        led(&rig.app, &format!("/workbench/make/{unpaired}"), &ada).await,
        (StatusCode::SEE_OTHER, Some(format!("/pair/{unpaired}")))
    );

    assert_eq!(open_step(&drawn(&rig.app, &uri, &ada).await), "Model");
    let early = drawn(&rig.app, &format!("{uri}?step=place"), &ada).await;
    assert_eq!(open_step(&early), "Model", "not yet reached: {early}");
    let (status, _, body) =
        send_as(&rig.app, "GET", &format!("{uri}?step=nonsense"), None, &ada).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    decoder_picked(&rig, &ada, &setup, "1").await;
    verified(s, &setup).await;
    assert_eq!(open_step(&drawn(&rig.app, &uri, &ada).await), "Place");

    placed(&rig, &ada, &setup, "2").await;
    assert_eq!(open_step(&drawn(&rig.app, &uri, &ada).await), "Build");
    let again = drawn(&rig.app, &format!("{uri}?step=model"), &ada).await;
    assert_eq!(open_step(&again), "Model");
    assert!(
        again.contains(&format!(r#"value="{}" required checked>"#, pick_value())),
        "the kept decoder is checked: {again}"
    );

    // **Pair lists what is paired and not yet built**: an open setup, and
    // a confirmed one until its model's check passed. A retired one is
    // built no more.
    let done = confirmed(&rig, &reported, &ada, "lena", false).await;
    let uri = format!("/workbench/make/{done}");
    let listed = |page: &str, setup: &str| page.contains(&format!("/workbench/make/{setup}\""));
    let pair = drawn(&rig.app, "/workbench/make", &ada).await;
    assert!(listed(&pair, &setup) && listed(&pair, &done), "{pair}");
    assert!(!listed(&pair, &unpaired), "{pair}");
    checked(s, &done).await;
    let pair = drawn(&rig.app, "/workbench/make", &ada).await;
    assert!(listed(&pair, &setup) && !listed(&pair, &done), "{pair}");
    sqlx::query(
        "UPDATE agent SET gate_state = 'revoked', admin_state = 'revoked' \
         WHERE agent_id = (SELECT agent_id FROM agent_setup WHERE setup_id = $1)",
    )
    .bind(&setup)
    .execute(&s.pool)
    .await
    .unwrap();
    let pair = drawn(&rig.app, "/workbench/make", &ada).await;
    assert!(!listed(&pair, &setup), "{pair}");
    assert_eq!(open_step(&drawn(&rig.app, &uri, &ada).await), "State");
    let kept = drawn(&rig.app, &format!("{uri}?step=model"), &ada).await;
    assert_eq!(open_step(&kept), "Model");
    assert!(kept.contains(&format!("<dd>{FILE}</dd>")), "{kept}");
    assert!(
        kept.contains(&format!("<dd>org/split at {COMMIT}</dd>")),
        "{kept}"
    );
    assert!(!kept.contains(r#"id="bench-form""#), "{kept}");

    for uri in ["/workbench/make", uri.as_str()] {
        let (status, _, body) = send_as(&rig.app, "GET", uri, None, "no-session").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{uri}: {body}");
        let (status, _, body) = send_as(&rig.app, "GET", uri, None, &bea).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
    }
}

/// A refused post, both ways: a plain post draws the step it was posted
/// from again at the refusal's status, and htmx takes the notice alone.
async fn refused_on_the_workbench(
    rig: &Rig,
    session: &str,
    uri: &str,
    fields: &[(&str, &str)],
    want: StatusCode,
    words: &str,
) {
    let (status, _, body) = send_as(&rig.app, "POST", uri, Some(form(fields)), session).await;
    on_its_page(
        status,
        &body.replace("&#39;", "'"),
        want,
        r#"id="bench-form""#,
        words,
    );
    let step = open_step(&body).to_lowercase();
    assert!(uri.ends_with(&format!("/{step}")), "{uri} drew {step}");
    let (status, headers, body) = send_htmx(&rig.app, uri, form(fields), session).await;
    in_place(status, &headers, &body, words);
}

/// A post that lands, both ways: each answer leads to the setup's address
/// with no step named. The fields are given for the version each post
/// names.
async fn lands(rig: &Rig, session: &str, setup: &str, step: &str, fields: &[(&str, &str)]) {
    let uri = format!("/workbench/make/{setup}/{step}");
    let to = format!("/workbench/make/{setup}");
    let version = || async {
        rig.store()
            .setup(setup)
            .await
            .unwrap()
            .unwrap()
            .version
            .to_string()
    };
    let now = version().await;
    let mut all = vec![("version", now.as_str())];
    all.extend_from_slice(fields);
    let (status, headers, body) = send_as(&rig.app, "POST", &uri, Some(form(&all)), session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{uri}: {body}");
    assert_eq!(headers[header::LOCATION], to.as_str(), "{uri}");

    let now = version().await;
    all[0] = ("version", now.as_str());
    let (status, headers, body) = send_htmx(&rig.app, &uri, form(&all), session).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    assert_eq!(headers["hx-redirect"], to.as_str(), "{uri}");
}

/// **A Workbench step's answer stays on the Workbench** (Spec 6.6). A pick
/// and a placement that land lead to the setup's Workbench address. No
/// pick, a stale version, a context length under the floor or over the
/// model's most, and no card are each drawn on the step they were posted
/// from, with nothing written.
///
/// Perturbation: in `answered`, leave a redirect as the older handler gave
/// it, and a post that lands leads to the setup page.
#[tokio::test]
async fn a_workbench_steps_answer_stays_on_the_workbench() {
    let Some((rig, _reported, _cache)) = reporting_rig().await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let model = format!("/workbench/make/{setup}/model");
    let place = format!("/workbench/make/{setup}/place");
    let value = pick_value();

    let listed = drawn(
        &rig.app,
        &format!("/workbench/make/{setup}?step=model&repository=org/split&revision=main"),
        &ada,
    )
    .await;
    assert!(
        listed.contains(&format!(r#"name="pick" value="{value}""#)),
        "{listed}"
    );

    refused_on_the_workbench(
        &rig,
        &ada,
        &model,
        &[("version", "1")],
        StatusCode::BAD_REQUEST,
        "Pick a model from the list first.",
    )
    .await;
    refused_on_the_workbench(
        &rig,
        &ada,
        &model,
        &[("version", "7"), ("pick", &value)],
        StatusCode::CONFLICT,
        "reload it",
    )
    .await;
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 1);
    assert!(s.setup_models(&setup).await.unwrap().is_empty());

    lands(&rig, &ada, &setup, "model", &[("pick", &value)]).await;
    // **The second of the two posts named the model already picked**, so it
    // wrote nothing: one version on, one pull asked.
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 2);
    assert_eq!(crate::setup_models_tests::count(s, "model_pull").await, 1);
    // **The list looked up again checks the one picked**, once on the page,
    // and Place, open and not yet done, is not marked done.
    let again = drawn(
        &rig.app,
        &format!("/workbench/make/{setup}?step=model&repository=org/split&revision=main"),
        &ada,
    )
    .await;
    assert_eq!(again.matches(" checked>").count(), 1, "{again}");
    let list = &again[again.find("org/split at main").expect("the list")..];
    assert!(
        list.contains(&format!(r#"value="{value}" required checked>"#)),
        "{again}"
    );
    assert_eq!(again.matches(r#"<li class="done">"#).count(), 1, "{again}");
    verified(s, &setup).await;

    let before = s.setup(&setup).await.unwrap().unwrap().version;
    let version = before.to_string();
    let stale = (before + 5).to_string();
    let fields = |version: &str, length: &str, card: bool| {
        let mut fields = vec![
            ("version", version.to_owned()),
            ("context_length", length.to_owned()),
            ("turn_context", "continuous".to_owned()),
        ];
        if card {
            fields.push(("device", "0".to_owned()));
        }
        fields
    };
    for (version, length, card, words) in [
        (&stale, "4096", true, "reload it"),
        (&version, "4095", true, "and 4095 is below it"),
        (&version, "131073", true, "and 131073 is above it"),
        (&version, "4096", false, "one card at least"),
    ] {
        let fields = fields(version, length, card);
        let fields: Vec<(&str, &str)> = fields.iter().map(|(n, v)| (*n, v.as_str())).collect();
        refused_on_the_workbench(&rig, &ada, &place, &fields, StatusCode::CONFLICT, words).await;
    }
    let kept = s.setup(&setup).await.unwrap().unwrap();
    assert_eq!((kept.version, kept.context_length), (before, None));

    lands(
        &rig,
        &ada,
        &setup,
        "place",
        &[
            ("context_length", "4096"),
            ("turn_context", "continuous"),
            ("device", "0"),
        ],
    )
    .await;
}

/// How many elements of `page` carry `class` among their classes.
fn carrying(page: &str, class: &str) -> usize {
    page.split(r#"class=""#)
        .skip(1)
        .filter(|rest| {
            let classes = &rest[..rest.find('"').unwrap()];
            classes.split_whitespace().any(|c| c == class)
        })
        .count()
}

/// One main button in the foot, and one step marked open.
fn one_main_button(page: &str, step: &str) {
    assert_eq!(open_step(page), step, "{page}");
    assert_eq!(
        page.matches(r#"aria-current="step""#).count(),
        1,
        "{step}: {page}"
    );
    assert_eq!(
        page.matches(r#"id="bench-go""#).count(),
        1,
        "{step}: {page}"
    );
    assert_eq!(carrying(page, "primary"), 1, "{step}: {page}");
    let foot = page.find(r#"id="bench-foot""#).expect("a foot");
    let go = page.find(r#"id="bench-go""#).unwrap();
    assert!(foot < go, "{step}: the button stands in the foot: {page}");
    let button = page
        .find(r#"class="primary""#)
        .or_else(|| page.find(r#"class="btn primary""#));
    assert!(
        button.is_some_and(|at| at > go),
        "{step}: the primary one is the foot's: {page}"
    );
}

/// **Every Workbench step has one main button at its foot** (Spec 6.6):
/// Pair, Model, Place, Build and a confirmed setup's kept Model each hold
/// one `bench-go`, after the foot begins, with the page's one primary
/// element in it, and one step marked open.
///
/// Perturbation: give the Model step's look-up button the class `primary`,
/// and the page holds two.
#[tokio::test]
async fn every_workbench_step_has_one_main_button_at_its_foot() {
    let Some((rig, reported, _cache)) = reporting_rig().await else {
        return;
    };
    let s = rig.store();
    let _identities =
        BaseIdentities::start(s.clone(), rig.puller.cache().clone(), rig.puller.verified());
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    one_main_button(&drawn(&rig.app, "/workbench/make", &ada).await, "Pair");

    let (_, _, setup) = begin(s, &ada, "karl").await;
    let setup = setup.expect("a setup opens");
    crate::setup_tests::paired(s, &setup).await;
    let uri = format!("/workbench/make/{setup}");
    one_main_button(&drawn(&rig.app, &uri, &ada).await, "Model");
    decoder_picked(&rig, &ada, &setup, "1").await;
    verified(s, &setup).await;
    one_main_button(&drawn(&rig.app, &uri, &ada).await, "Place");
    placed(&rig, &ada, &setup, "2").await;
    one_main_button(&drawn(&rig.app, &uri, &ada).await, "Build");

    let done = confirmed(&rig, &reported, &ada, "lena", false).await;
    let kept = drawn(
        &rig.app,
        &format!("/workbench/make/{done}?step=model"),
        &ada,
    )
    .await;
    one_main_button(&kept, "Model");
}

/// **"The agent so far" leads to what the appliance reported** (Spec 6.2,
/// 6.6): every step of a paired setup links its Pair page there, which
/// answers. The Pair step of a new agent, with no setup, links none.
///
/// Perturbation: name no setup to the panel, and no step links the page.
#[tokio::test]
async fn the_agent_so_far_links_what_the_appliance_reported() {
    let Some((rig, reported, _cache)) = reporting_rig().await else {
        return;
    };
    let s = rig.store();
    let _identities =
        BaseIdentities::start(s.clone(), rig.puller.cache().clone(), rig.puller.verified());
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    const SAID: &str = "What the appliance reported</a>";
    let first = drawn(&rig.app, "/workbench/make", &ada).await;
    assert!(!first.contains(SAID), "{first}");
    let setup = confirmed(&rig, &reported, &ada, "karl", false).await;
    let link = format!(r#"<a href="/pair/{setup}">{SAID}"#);
    for step in ["model", "place", "build"] {
        let page = drawn(
            &rig.app,
            &format!("/workbench/make/{setup}?step={step}"),
            &ada,
        )
        .await;
        assert_eq!(page.matches(&link).count(), 1, "{step}: {page}");
    }
    let page = drawn(&rig.app, &format!("/pair/{setup}"), &ada).await;
    assert!(page.contains("The directories"), "{page}");
}

#[cfg(feature = "enrollment")]
mod pairing {
    use axum::http::{StatusCode, header};

    use super::{drawn, open_step};
    use crate::admin_tests::{admin, form, send_as, signed_in};
    use crate::enrollment_tests::{
        Box as Does, Enrolling, box_keys, dial, handle_of, rig, the_box,
    };
    use crate::link::pair_client::LastWord;
    use crate::passkeys_tests::authenticator;
    use crate::setup_refusal_tests::send_htmx;

    async fn setup_named(s: &crate::store::Store, name: &str) -> String {
        sqlx::query_scalar("SELECT setup_id FROM agent_setup WHERE name = $1")
            .bind(name)
            .fetch_one(&s.pool)
            .await
            .unwrap()
    }

    /// **A pairing from the Workbench leads to its Model step** (Spec 6.6,
    /// 8.2): a waiting appliance is listed on Pair. A malformed name is
    /// drawn on the Workbench to a plain post, and alone to htmx. A right
    /// code leads to the new setup's Workbench address, which opens Model.
    ///
    /// Perturbation: in `pair_route`, hand on the finalize's answer as it
    /// stands, and the right code leads to the setup's Pair page.
    #[tokio::test]
    async fn a_pairing_from_the_workbench_leads_to_its_model_step() {
        let Some(rig) = rig().await else { return };
        let s = rig.store();
        let (_, ada) = admin(rig.app(), s, &mut authenticator(), "ada").await;
        let keys = box_keys("box-a");
        let dialed = dial(&rig, &keys.claim).await;
        let code = dialed.code().to_string();
        let handle = handle_of(&rig, "box-a").await;

        let listed = drawn(rig.app(), "/workbench/make", &ada).await;
        assert!(
            listed.contains(&format!(r#"name="appliance" value="{handle}""#)),
            "{listed}"
        );
        assert!(listed.contains("box-a"), "{listed}");

        let fields = |name: &str| {
            form(&[
                ("compared", "on"),
                ("name", name),
                ("appliance", &handle),
                ("code", &code),
            ])
        };
        let words = "a name begins with a lowercase letter";
        let (status, _, body) = send_as(
            rig.app(),
            "POST",
            "/workbench/make",
            Some(fields("Karl")),
            &ada,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.starts_with("<!doctype html>"), "{body}");
        assert!(body.contains(r#"id="bench-form""#), "{body}");
        assert!(body.contains(words), "{body}");

        let (status, headers, body) =
            send_htmx(rig.app(), "/workbench/make", fields("Karl"), &ada).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(headers["hx-retarget"], "#refusal");
        assert_eq!(headers["hx-reswap"], "innerHTML");
        assert!(!body.contains("<html"), "a whole page: {body}");
        assert!(!body.contains("bench-form"), "the fields stand: {body}");
        assert!(body.contains(words), "{body}");

        let appliance = tokio::spawn(the_box(dialed, Does::Whole));
        let (status, headers, body) = send_as(
            rig.app(),
            "POST",
            "/workbench/make",
            Some(fields("karl")),
            &ada,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        assert_eq!(appliance.await.unwrap().1, Some(LastWord::Paired));
        let to = format!("/workbench/make/{}", setup_named(s, "karl").await);
        assert_eq!(headers[header::LOCATION], to.as_str());
        assert_eq!(open_step(&drawn(rig.app(), &to, &ada).await), "Model");
    }

    /// **A name taken is said as it is typed, and at the press beside it**
    /// (Spec 6.6, 8.2): the read a typed name makes says that an agent of
    /// that name stands on the chosen appliance's machine, and nothing for
    /// another name, for a name not typed to its end, or with no appliance
    /// chosen; the list says it where the appliance dials after the name was
    /// typed, and takes it back where that appliance waits no longer. A press
    /// says beside the name that it is taken and above the step what the
    /// press came to, to htmx and to a plain post.
    ///
    /// Perturbations: say nothing of a name as it is typed; say nothing as
    /// the appliance arrives; leave what is said beside the name out of the
    /// press's answer; leave it standing where the appliance is gone.
    #[tokio::test]
    async fn a_name_taken_is_said_beside_it_as_it_is_typed_and_at_the_press() {
        let Some(rig) = rig().await else { return };
        let s = rig.store();
        let (_, ada) = admin(rig.app(), s, &mut authenticator(), "ada").await;
        let (_, bea) = signed_in(rig.app(), s, &mut authenticator(), "bea").await;
        crate::enrollment_tests::registered(s, "box-a", "karl", rig.authority()).await;
        let dialed = dial(&rig, &box_keys("box-a").claim).await;
        let code = dialed.code().to_string();
        let handle = handle_of(&rig, "box-a").await;
        let said =
            "An agent named karl on the machine box-a exists already. Give this one another name.";

        let typed =
            |name: &str, handle: &str| format!("/workbench/name?name={name}&appliance={handle}");
        assert!(
            drawn(rig.app(), &typed("karl", &handle), &ada)
                .await
                .contains(said)
        );
        for (name, handle) in [("otto", handle.as_str()), ("k", &handle), ("karl", "")] {
            let page = drawn(rig.app(), &typed(name, handle), &ada).await;
            assert_eq!(page.trim(), "", "{name} on {handle}");
        }
        let (status, _, body) =
            send_as(rig.app(), "GET", &typed("karl", &handle), None, &bea).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        let list = drawn(rig.app(), "/workbench/waiting?seen=&name=karl", &ada).await;
        assert!(
            list.contains(r#"<div id="name-said" hx-swap-oob="innerHTML">"#),
            "{list}"
        );
        assert!(list.contains(said), "{list}");
        let list = drawn(rig.app(), "/workbench/waiting?seen=&name=otto", &ada).await;
        assert!(!list.contains("name taken"), "{list}");
        // The appliance it was about waits no longer: nothing is said of the
        // name any more.
        let gone = "/workbench/waiting?appliance=0000&name=karl";
        let list = drawn(rig.app(), gone, &ada).await;
        assert!(list.contains("waits no longer"), "{list}");
        assert!(
            list.contains(r#"<div id="name-said" hx-swap-oob="innerHTML"></div>"#),
            "{list}"
        );

        let page = drawn(rig.app(), "/workbench/make", &ada).await;
        let field = page.split(r#"name="name""#).nth(1).unwrap();
        let field = field.split_once('>').unwrap().0;
        assert!(field.contains(r#"hx-get="/workbench/name""#), "{field}");
        assert!(!page.contains("name taken"), "{page}");

        let fields = || {
            form(&[
                ("compared", "on"),
                ("name", "karl"),
                ("appliance", &handle),
                ("code", &code),
            ])
        };
        let top = "The name is taken, so nothing was sent to the appliance. The code on its console still counts.";
        let (status, headers, body) = send_htmx(rig.app(), "/workbench/make", fields(), &ada).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(headers["hx-retarget"], "#refusal");
        assert!(body.contains(top), "{body}");
        let beside = body
            .split(r#"<div id="name-said" hx-swap-oob="innerHTML">"#)
            .nth(1);
        assert!(beside.is_some_and(|b| b.contains(said)), "{body}");
        let (status, _, body) =
            send_as(rig.app(), "POST", "/workbench/make", Some(fields()), &ada).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(body.contains(top), "{body}");
        assert_eq!(body.matches(said).count(), 1, "{body}");
        let beside = body.split(r#"id="name-said""#).nth(1).unwrap();
        assert!(
            beside.split_once("</div>").unwrap().0.contains(said),
            "{body}"
        );
        assert_eq!(
            rig.listener().waiting().len(),
            1,
            "the appliance still waits"
        );
        drop(dialed);
    }

    /// **The list of appliances is read again, and an unchanged one is
    /// 204** (Spec 6.6). With none waiting and none held by the page, the
    /// read answers 204. After a dial it answers the radio and the main
    /// button, swapped out of band. A read naming what it lists answers
    /// 204. No session and no admin grant are refused.
    ///
    /// The form around the read hands it none of its attributes.
    ///
    /// Perturbation: in `waiting`, drop the comparison with `seen`, and an
    /// unchanged list answers 200.
    #[tokio::test]
    async fn the_list_of_appliances_is_read_again_and_an_unchanged_one_is_204() {
        let Some(rig) = rig().await else { return };
        let s = rig.store();
        let (_, ada) = admin(rig.app(), s, &mut authenticator(), "ada").await;
        let (_, bea) = signed_in(rig.app(), s, &mut authenticator(), "bea").await;
        let read = |seen: &str| format!("/workbench/waiting?seen={seen}");

        let (status, _, body) = send_as(rig.app(), "GET", &read(""), None, &ada).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

        let keys = box_keys("box-a");
        let dialed = dial(&rig, &keys.claim).await;
        let handle = handle_of(&rig, "box-a").await;
        let listed = drawn(rig.app(), &read(""), &ada).await;
        assert!(
            listed.contains(&format!(r#"name="appliance" value="{handle}""#)),
            "{listed}"
        );
        assert!(
            listed.contains(r#"<div id="bench-go" class="bench-go" hx-swap-oob="true">"#),
            "{listed}"
        );
        let page = drawn(rig.app(), "/workbench/make", &ada).await;
        super::one_main_button(&page, "Pair");
        // **The read stands inside the form and inherits nothing of it**:
        // the form's target would draw the list in the refusal's place.
        let form = page.split(r#"<form id="bench-form""#).nth(1);
        let form = form.and_then(|f| f.split_once('>')).expect("the form").0;
        assert!(form.contains(r##"hx-target="#refusal""##), "{form}");
        assert!(form.contains(r#"hx-disinherit="*""#), "{form}");

        let (status, _, body) = send_as(rig.app(), "GET", &read(&handle), None, &ada).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

        // **A page that holds no list is always answered one**, and one
        // alone is chosen already.
        let alone = drawn(rig.app(), "/workbench/waiting", &ada).await;
        assert!(
            alone.contains(&format!(r#"value="{handle}" required checked>"#)),
            "{alone}"
        );
        // **The appliance chosen waits no longer**: the one left is not
        // chosen in its place, and what was typed is cleared.
        let gone = drawn(rig.app(), "/workbench/waiting?appliance=0000", &ada).await;
        for (page, lost) in [(&gone, true), (&alone, false)] {
            assert_eq!(page.contains("waits no longer"), lost, "{page}");
            assert_eq!(page.contains(r#"id="bench-code""#), lost, "{page}");
            assert_eq!(page.contains(r#"id="bench-compared""#), lost, "{page}");
        }
        assert!(
            gone.contains(&format!(r#"value="{handle}" required>"#)),
            "{gone}"
        );

        // A second appliance changes the list, and the one chosen stays so.
        let other = box_keys("box-b");
        let second = dial(&rig, &other.claim).await;
        let beside = handle_of(&rig, "box-b").await;
        let uri = format!("{}&appliance={handle}", read(&handle));
        let both = drawn(rig.app(), &uri, &ada).await;
        assert!(
            both.contains(&format!(r#"value="{handle}" required checked>"#)),
            "{both}"
        );
        assert!(
            both.contains(&format!(r#"value="{beside}" required>"#)),
            "{both}"
        );
        drop(second);

        let (status, _, body) = send_as(rig.app(), "GET", &read(""), None, "no-session").await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
        let (status, _, body) = send_as(rig.app(), "GET", &read(""), None, &bea).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
        drop(dialed);
    }
}
