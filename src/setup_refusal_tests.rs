//! **A refusal on a setup page stays on the page** (Spec 6.2;
//! `surfaces::setup::refusal`): for each write posted from a setup page or
//! a Workbench step,
//! a refusal answered to a plain post is the page the form was posted
//! from, its notice in the page's notice region at the refusal's own
//! status, and to an htmx post the notice alone, swapped into that region;
//! never a bare body.
//!
//! Perturbation, for every test here: answer the write's own answer as it
//! stands, and each refusal is the bare text again.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::{admin, form, person_named, send_as, signed_in};
use crate::box_report::Kept;
use crate::enrollment_tests::version_of;
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::setup_models_tests::{pick, rig_boxed, setup_of};
use crate::setup_place_tests::{Reported, decoder_picked, pairing_report};
use crate::setup_tests::{begin, rig};

const REGION_OPEN: &str = r#"<div id="refusal" class="refusal" aria-live="polite">"#;
const NOTICE_OPEN: &str = r#"<p class="note" role="alert"><span class="status fail">"#;

fn unescape(s: &str) -> String {
    s.replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&#34;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The words of a notice, unescaped, where `html` opens with one.
fn words_of(html: &str) -> Option<String> {
    let rest = html.strip_prefix(NOTICE_OPEN)?;
    let rest = &rest[rest.find("</span> ")? + "</span> ".len()..];
    Some(unescape(&rest[..rest.find("</p>")?]))
}

/// **The words a page's notice says**, unescaped, or none where the page
/// draws no notice in its notice region.
pub(crate) fn notice_of(page: &str) -> Option<String> {
    let at = page.find(REGION_OPEN)? + REGION_OPEN.len();
    words_of(&page[at..])
}

/// **The words of the refusal a page draws in its notice region**, for a
/// test that reads a refused write's words: fails where the page draws
/// none, as where the refusal came back a bare body.
pub(crate) fn refusal_of(page: &str) -> String {
    notice_of(page).unwrap_or_else(|| panic!("no refusal drawn on the page: {page}"))
}

/// A post as htmx makes it.
pub(crate) async fn send_htmx(
    app: &axum::Router,
    uri: &str,
    body: String,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header("hx-request", "true")
        .body(Body::from(body))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

/// **A plain post's refusal is its page**: a whole document at the
/// refusal's status, carrying `marker`, whose notice says `words`.
pub(crate) fn on_its_page(
    status: StatusCode,
    body: &str,
    want: StatusCode,
    marker: &str,
    words: &str,
) {
    assert_eq!(status, want, "{body}");
    assert!(body.starts_with("<!doctype html>"), "a bare body: {body}");
    assert!(body.contains(marker), "not the page {marker}: {body}");
    let said = notice_of(body).unwrap_or_else(|| panic!("no notice: {body}"));
    assert!(said.contains(words), "{said}");
}

/// **An htmx post's refusal is its notice alone**, retargeted to the
/// page's notice region.
pub(crate) fn in_place(status: StatusCode, headers: &HeaderMap, body: &str, words: &str) {
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(headers.get("hx-retarget").unwrap(), "#refusal");
    assert_eq!(headers.get("hx-reswap").unwrap(), "innerHTML");
    assert!(!body.contains("<html"), "a whole page: {body}");
    let said = words_of(body).unwrap_or_else(|| panic!("no notice: {body}"));
    assert!(said.contains(words), "{said}");
}

fn step_here(setup: &str, slug: &str) -> String {
    format!(r#"<a class="step here" href="/setup/{setup}/{slug}">"#)
}

/// The mark of the Workbench's open step, as its strip draws it.
fn bench_here(tab: &str) -> String {
    format!(r#"<span aria-current="step"><b>{tab}</b>"#)
}

/// **The pick refused past a full queue** (the operator's walk of
/// 2026-11-29; a pick made while work runs is queued, so a full queue is
/// the one way a pick meets other downloads as a refusal): the adapter's
/// pick is the Adapter page again with its notice saying the queue holds
/// its most; to htmx, that notice alone.
#[tokio::test]
async fn a_pick_past_a_full_queue_stays_on_the_adapter_page() {
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await).await;
    // The puller stops, so the rows held below wait for as long as the
    // test asks: a running puller would take each and, with no parts, end
    // it.
    rig.puller.stop();
    let ada_id = person_named(s, "ada").await;
    let queued: i64 =
        sqlx::query_scalar("SELECT count(*) FROM model_pull WHERE state IN ('queued', 'running')")
            .fetch_one(&s.pool)
            .await
            .unwrap();
    for _ in queued..crate::store::model_pull::QUEUE_BOUND as i64 {
        sqlx::query(
            "INSERT INTO model_pull (pull_id, repository, commit_id, asked_by, state) \
             VALUES ($1, 'org/other', $2, $3, 'queued')",
        )
        .bind(s.mint_key("mp").await.unwrap())
        .bind("27b350a791e81d9a4d1ddca1c49282e9ec533768")
        .bind(&ada_id)
        .execute(&s.pool)
        .await
        .unwrap();
    }
    let uri = format!("/setup/{setup}/models");
    let ask = || pick("2", "adapter", "org/adapter", "adapter.gguf", Some("0.5"));
    let words = "downloads already wait or run, the most the queue holds";
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(ask()), &ada).await;
    on_its_page(
        status,
        &body,
        StatusCode::CONFLICT,
        &step_here(&setup, "adapter"),
        words,
    );
    let (status, headers, body) = send_htmx(&rig.app, &uri, ask(), &ada).await;
    in_place(status, &headers, &body, words);
}

/// **A pick that may have landed is said so in the page's own notice**
/// (Spec 2.13; issue #527), and not as one that failed.
///
/// Perturbation: in `refusal::on_the_page`, label by the status alone, and
/// the notice says "failed".
#[tokio::test]
async fn a_pick_whose_outcome_is_not_known_is_not_said_to_have_failed() {
    use crate::store::commit::{FAIL_THE_READ_BACK, lose_the_commits_answer};
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    lose_the_commits_answer("setup pick");
    FAIL_THE_READ_BACK.with(|f| f.set(Some("setup pick")));
    let version = version_of(rig.store(), &setup).await;
    let choice = format!(
        "org/split@{}:m-00001-of-00002.gguf",
        crate::setup_models_tests::COMMIT
    );
    let ask = form(&[("version", &version), ("pick", &choice)]);
    let uri = format!("/workbench/make/{setup}/model");
    let (status, headers, body) = send_htmx(&rig.app, &uri, ask, &ada).await;
    in_place(status, &headers, &body, crate::fault::UNKNOWN);
    assert!(body.contains(">not known</span>"), "{body}");
}

/// **The drop refused** with no adapter picked: the Adapter page again,
/// its notice; to htmx, the notice alone.
#[tokio::test]
async fn a_drop_refused_stays_on_the_adapter_page() {
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let uri = format!("/setup/{setup}/models/drop");
    let ask = || form(&[("version", "1")]);
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(ask()), &ada).await;
    on_its_page(
        status,
        &body,
        StatusCode::CONFLICT,
        &step_here(&setup, "adapter"),
        "adapter",
    );
    let (status, headers, body) = send_htmx(&rig.app, &uri, ask(), &ada).await;
    in_place(status, &headers, &body, "adapter");
}

/// **A pick refused on the Workbench's Model step** for a form naming no
/// model: the Model step again, its notice; to htmx, the notice alone.
#[tokio::test]
async fn a_pick_refused_stays_on_the_model_step() {
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let uri = format!("/workbench/make/{setup}/model");
    let ask = || form(&[("version", "1")]);
    let words = "Pick a model from the list first.";
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(ask()), &ada).await;
    on_its_page(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        &bench_here("2 Model"),
        words,
    );
    let (status, headers, body) = send_htmx(&rig.app, &uri, ask(), &ada).await;
    in_place(status, &headers, &body, words);
}

/// **Placement refused** for a form short of its fields: the Workbench's
/// Place step again, its notice; to htmx, the notice alone.
#[tokio::test]
async fn a_placement_refused_stays_on_the_place_step() {
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    // The step is reached once a model is picked.
    decoder_picked(&rig, &ada, &setup, &version_of(rig.store(), &setup).await).await;
    let uri = format!("/workbench/make/{setup}/place");
    let ask = || form(&[("version", "1")]);
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(ask()), &ada).await;
    let words = notice_of(&body).unwrap_or_default();
    assert!(!words.is_empty(), "{body}");
    on_its_page(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        &bench_here("3 Place"),
        &words,
    );
    let (status, headers, body) = send_htmx(&rig.app, &uri, ask(), &ada).await;
    in_place(status, &headers, &body, &words);
}

/// **A build pressed on a page that went stale** is refused: the
/// Workbench's Build step again, its notice; to htmx, the notice alone.
/// Confirm's own handler refuses a setup with no decoder picked, in words.
#[tokio::test]
async fn a_build_press_refused_stays_on_the_build_step() {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(pairing_report());
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, reported).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let confirm = format!("/test/setup/{setup}/confirm");
    let (status, _, body) = send_as(
        &rig.app,
        "POST",
        &confirm,
        Some(form(&[("version", "1")])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(!body.trim().is_empty(), "the refusal says why");
    // The step is reached once a model is picked and placed.
    decoder_picked(&rig, &ada, &setup, "1").await;
    let version = version_of(rig.store(), &setup).await;
    let (status, _, body) = send_as(
        &rig.app,
        "POST",
        &format!("/workbench/make/{setup}/place"),
        Some(form(&[
            ("version", &version),
            ("context_length", "4096"),
            ("turn_context", "independent"),
            ("device", "0"),
        ])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let uri = format!("/workbench/make/{setup}/build");
    let stale = || form(&[("version", "1")]);
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(stale()), &ada).await;
    on_its_page(
        status,
        &body,
        StatusCode::CONFLICT,
        &bench_here("4 Build"),
        "reload it",
    );
    let (status, headers, body) = send_htmx(&rig.app, &uri, stale(), &ada).await;
    in_place(status, &headers, &body, "reload it");
}

/// **The Pair page's checkbox refused** at a stale version: the Pair page
/// again, its notice; to htmx, the notice alone, and a write that lands
/// answers htmx with the page to load.
#[tokio::test]
async fn a_pairing_refused_stays_on_the_pair_page() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(s, &ada, "karl").await;
    let setup = setup.unwrap();
    let uri = format!("/pair/{setup}");
    let (status, headers, body) = send_htmx(
        &rig.app,
        &uri,
        form(&[("version", "1"), ("virtual_machine", "on")]),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(headers.get("hx-redirect").unwrap(), uri.as_str());
    let stale = || form(&[("version", "1")]);
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(stale()), &ada).await;
    on_its_page(
        status,
        &body,
        StatusCode::CONFLICT,
        "<h1>Pair karl</h1>",
        "reload it",
    );
    let (status, headers, body) = send_htmx(&rig.app, &uri, stale(), &ada).await;
    in_place(status, &headers, &body, "reload it");
}

/// **The Pair page's code refused** for a code of the wrong shape: the
/// Pair page again, its notice.
#[cfg(feature = "enrollment")]
#[tokio::test]
async fn a_code_refused_stays_on_the_pair_page() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(s, &ada, "karl").await;
    let setup = setup.unwrap();
    let uri = format!("/pair/{setup}/code");
    let entry = form(&[("compared", "on"), ("code", "x")]);
    let (status, _, body) = send_as(&rig.app, "POST", &uri, Some(entry), &ada).await;
    on_its_page(
        status,
        &body,
        StatusCode::BAD_REQUEST,
        "<h1>Pair karl</h1>",
        "the code is ten characters",
    );
}

/// **The Pair step's Finalize refused** where the console serves no pairing:
/// the Pair step again, its notice. A person without the admin grant, whose
/// page cannot be drawn, has the notice on a page of its own with the way
/// back.
#[cfg(feature = "enrollment")]
#[tokio::test]
async fn a_finalize_refused_stays_on_the_pair_step() {
    let Some(rig) = rig().await else {
        return;
    };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let (status, body) = crate::setup_tests::finalize_named(&rig.app, &ada, "otto").await;
    on_its_page(
        status,
        &body,
        StatusCode::SERVICE_UNAVAILABLE,
        "<h1>Make an agent</h1>",
        "this build of Weaver Web serves no pairing",
    );
    let (status, body) = crate::setup_tests::finalize_named(&rig.app, &bea, "otto").await;
    on_its_page(
        status,
        &body,
        StatusCode::FORBIDDEN,
        r#"<a href="/workbench/make">Back to the page</a>"#,
        crate::surfaces::admin::NOT_AN_ADMIN,
    );
}
