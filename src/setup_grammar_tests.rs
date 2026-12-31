//! conforms: web-build-status-stands-behind-a-switch-off-by-default
//!
//! **The grammar of the operator's design of 2026-11-29**, items 2 to 5
//! (item 1, the stage once, is walked in `setup_tests`, `reading_tests` and
//! `agents_tests`): build status behind a switch, off by default; what this
//! version does not offer gathered in one note below a page's panes; a
//! confirmed setup's pages drawn as its record. Each test runs on a store of its own. No name or
//! address is a real one.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::{form, send_as};
use crate::box_report::Kept;
use crate::passkeys_tests::ORIGIN;
use crate::setup_models_tests::{rig_boxed, setup_of};
use crate::setup_place_tests::{Reported, confirmed, pairing_report, read};
use crate::setup_tests::between;

/// The stylesheet's rule that hides every backing mark under a root not
/// marked shown.
const HIDDEN: &str = r#":root:not([data-build-status="shown"]) .backing { display: none; }"#;

/// The switch's box as the template draws it, before the server marks it.
const SWITCH: &str = r#"<input type="checkbox" name="show" value="on""#;

/// A post to the switch, with the headers htmx sends or without them.
async fn post_switch(
    app: &axum::Router,
    fields: &[(&str, &str)],
    htmx: bool,
) -> axum::response::Response {
    let mut request = axum::http::Request::builder()
        .method("POST")
        .uri("/build-status")
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if htmx {
        request = request.header("HX-Request", "true");
    }
    app.clone()
        .oneshot(request.body(axum::body::Body::from(form(fields))).unwrap())
        .await
        .unwrap()
}

/// **Build status stands behind a switch, off by default** (the operator's
/// design of 2026-11-29, grammar item 2, ratified the same day; Spec 2.8):
/// a page drawn for a browser without the cookie leaves with no attribute
/// on its root and the masthead's box unchecked, its panes' backing marks
/// still in its text and the served stylesheet hiding them under such a
/// root; `show=on` keeps `shown` in the browser's cookie, answering htmx
/// with a reload, a post without `show` clears it, and any other value is
/// refused keeping nothing; a page drawn with the cookie leaves with the
/// attribute on its root and the box checked.
///
/// Perturbations: draw every page shown, and the page without the cookie
/// carries the attribute; drop the stylesheet's rule, and the stylesheet
/// hides nothing.
#[tokio::test]
async fn build_status_stands_behind_a_switch_off_by_default() {
    let Some((rig, _fake, _, _cache)) = rig_boxed(false, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let uri = format!("/setup/{setup}/adapter");

    let (status, _, page) = send_as(&rig.app, "GET", &uri, None, &ada).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(r#"<html lang="en">"#), "{page}");
    assert!(!page.contains("data-build-status"), "{page}");
    assert!(
        page.contains(&format!("{SWITCH} hx-post")),
        "unchecked: {page}"
    );
    assert!(page.contains("> Show build status</label>"), "{page}");
    assert!(
        page.contains(r#"<span class="backing built">built</span>"#),
        "the marks stay in the text: {page}"
    );
    let (_, _, sheet) = send_as(
        &rig.app,
        "GET",
        "/assets/surfaces/instrument.css",
        None,
        &ada,
    )
    .await;
    assert!(sheet.contains(HIDDEN), "the stylesheet hides them");

    let answer = post_switch(&rig.app, &[("show", "on")], true).await;
    assert_eq!(answer.status(), StatusCode::NO_CONTENT);
    assert_eq!(answer.headers()["hx-refresh"], "true");
    assert_eq!(
        answer.headers()[header::SET_COOKIE],
        "__Host-weaver_build_status=shown; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=31536000"
    );
    let answer = post_switch(&rig.app, &[], false).await;
    assert_eq!(answer.status(), StatusCode::SEE_OTHER);
    assert_eq!(answer.headers()[header::LOCATION], "/");
    assert_eq!(
        answer.headers()[header::SET_COOKIE],
        "__Host-weaver_build_status=; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age=0"
    );
    for odd in ["yes", "", "on; Path=/x"] {
        let answer = post_switch(&rig.app, &[("show", odd)], true).await;
        assert_eq!(answer.status(), StatusCode::BAD_REQUEST, "{odd}");
        assert!(!answer.headers().contains_key(header::SET_COOKIE), "{odd}");
    }

    let shown = format!("{ada}; __Host-weaver_build_status=shown");
    let (_, _, page) = send_as(&rig.app, "GET", &uri, None, &shown).await;
    assert!(
        page.contains(r#"<html lang="en" data-build-status="shown">"#),
        "{page}"
    );
    assert!(
        page.contains(&format!("{SWITCH} checked hx-post")),
        "{page}"
    );
}

/// **What this version does not offer is gathered in one note below the
/// panes** (the operator's design of 2026-11-29, grammar item 3; Spec
/// 6.2): no page of an open setup holds an unbuilt
/// pane; the paired Pair page holds one
/// "Not in this version" note, after every pane and before the page's
/// foot, naming what the page would offer; the Adapter page
/// holds none.
#[tokio::test]
async fn what_this_version_does_not_offer_is_one_note_below_the_panes() {
    let Some((rig, _fake, _, _cache)) = rig_boxed(false, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let note = r#"<aside class="not-in-version" aria-label="Not in this version">"#;
    for (page, names) in [
        (
            "pair",
            vec!["<li>An agent on a host rather than an appliance."],
        ),
        ("adapter", vec![]),
    ] {
        let uri = if page == "pair" {
            format!("/pair/{setup}")
        } else {
            format!("/setup/{setup}/{page}")
        };
        let shown = read(&rig.app, &uri, &ada).await;
        assert!(
            !shown.contains(r#"<span class="backing unbuilt">"#),
            "{page}: {shown}"
        );
        if names.is_empty() {
            assert!(!shown.contains(note), "{page}: {shown}");
            continue;
        }
        assert_eq!(shown.matches(note).count(), 1, "{page}: {shown}");
        let at = shown.find(note).unwrap();
        if let Some(last) = shown.rfind(r#"<section class="pane">"#) {
            assert!(last < at, "{page}: the note after every pane");
        }
        assert!(at < shown.find(r#"<nav class="pager""#).unwrap(), "{page}");
        let aside = between(&shown, note, "</aside>").unwrap();
        assert!(
            aside.contains("<h2>Not in this version</h2>"),
            "{page}: {aside}"
        );
        for name in names {
            assert!(aside.contains(name), "{page}: {name}: {aside}");
        }
    }
}

/// A confirmed setup with the fake's adapter, on a rig whose base identity
/// is computed: the rig, the setup and the admin's session.
async fn confirmed_setup() -> Option<(
    crate::setup_tests::Rig,
    String,
    String,
    crate::hugging_face::base_identity::BaseIdentities,
    impl Sized,
    impl Sized,
)> {
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(pairing_report());
    let (rig, fake, _, cache) = rig_boxed(true, reported.clone()).await?;
    let identities = crate::hugging_face::base_identity::BaseIdentities::start(
        rig.store().clone(),
        rig.puller.cache().clone(),
        rig.puller.verified(),
    );
    let (ada, _) = setup_of(&rig, "bob").await;
    let setup = confirmed(&rig, &reported, &ada, "karl", true).await;
    Some((rig, ada, setup, identities, fake, cache))
}

/// **A confirmed setup's pages are its record** (the operator's design of
/// 2026-11-29, grammar item 4; Spec 6.2): the Adapter page and the Pair
/// page of a confirmed setup hold no form, input, select, text area or
/// button in their workspace and no "no pick" mark, and the Workbench's
/// Model and Place steps hold none in their stage; the Adapter page shows
/// the adapter's pick with its scale as a record, the Model step the
/// decoder's repository, and the Place step the context length, the turn
/// context and the card kept.
#[tokio::test]
async fn a_confirmed_setups_pages_are_its_record() {
    let Some((rig, ada, setup, _identities, _fake, _cache)) = confirmed_setup().await else {
        return;
    };
    for (uri, open, close) in [
        (format!("/setup/{setup}/adapter"), "<main", "</main>"),
        (format!("/pair/{setup}"), "<main", "</main>"),
        (
            format!("/workbench/make/{setup}?step=model"),
            r#"<section class="bench-stage""#,
            "</section>",
        ),
        (
            format!("/workbench/make/{setup}?step=place"),
            r#"<section class="bench-stage""#,
            "</section>",
        ),
    ] {
        let page = read(&rig.app, &uri, &ada).await;
        let main = between(&page, open, close).unwrap();
        for control in ["<form", "<input", "<select", "<textarea", "<button"] {
            assert!(!main.contains(control), "{uri}: {control}: {main}");
        }
        assert!(!main.contains("no pick"), "{uri}: {main}");
    }
    let models = read(
        &rig.app,
        &format!("/workbench/make/{setup}?step=model"),
        &ada,
    )
    .await;
    assert!(models.contains("<dd>org/split at "), "{models}");
    let adapter = read(&rig.app, &format!("/setup/{setup}/adapter"), &ada).await;
    assert!(
        adapter.contains(r#"<tr><th>Repository</th><td class="mono">org/adapter</td></tr>"#)
            && adapter.contains(r#"<tr><th>Scale</th><td class="mono">0.5</td></tr>"#),
        "{adapter}"
    );
    let placement = read(
        &rig.app,
        &format!("/workbench/make/{setup}?step=place"),
        &ada,
    )
    .await;
    for record in [
        "<dt>Context length</dt><dd>4096 tokens</dd>",
        "<dt>Turn context</dt><dd>independent</dd>",
        "<dt>Cards</dt><dd>card 0</dd>",
    ] {
        assert!(placement.contains(record), "{record}: {placement}");
    }
}
