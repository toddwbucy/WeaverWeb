//! **The adapter's step** (the operator's walk notes and addendum of
//! 2026-11-29): the adapter's page has its own title, names the model
//! picked and offers a plain way on with no adapter; the scale's field says
//! what the scale is; and the adapters this server already holds for the
//! model picked are offered, each picked with no download.

use std::sync::Arc;

use axum::http::StatusCode;

use crate::box_report::Kept;
use crate::enrollment_tests::version_of;
use crate::setup_models_tests::{ended, pick, post_pick, rig_boxed, setup_of};
use crate::setup_tests::{Rig, begin, page, paired, walk};
use crate::store::Store;

/// The commit the fake resolves every revision to.
use crate::setup_models_tests::COMMIT;

const TITLE: &str = "<h2>Choose an adapter for this model, or none</h2>";
const NO_ADAPTER: &str = "No adapter, go on";
const SCALE: &str = "The scale is a volume knob on the adapter&#39;s change to the model: 1.0 is the adapter as trained, 0 is the base alone. No default: every adapter pick sets it.";
const CACHED: &str = "<h2>Adapters already on this server for this model</h2>";

async fn pull_of(s: &Store, setup: &str, role: &str) -> String {
    s.setup_models(setup)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.role == role)
        .unwrap_or_else(|| panic!("no {role} picked"))
        .pull_id
}

/// A second setup of the same admin, its box paired.
async fn another_setup(rig: &Rig, ada: &str, name: &str) -> String {
    let (_, _, setup) = begin(rig.store(), ada, name).await;
    let setup = setup.unwrap();
    paired(rig.store(), &setup).await;
    setup
}

/// `role` of `setup` picked from `repository` as `choice`, at the setup's
/// version, its pull ended verified.
async fn picked(rig: &Rig, ada: &str, setup: &str, role: &str, repository: &str, choice: &str) {
    let version = version_of(rig.store(), setup).await.to_string();
    let scale = (role == "adapter").then_some("0.5");
    let (status, body) = post_pick(
        rig,
        ada,
        setup,
        pick(&version, role, repository, choice, scale),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull = pull_of(rig.store(), setup, role).await;
    assert_eq!(ended(rig.store(), &pull).await, "verified");
}

/// The page's pane under the heading `h2`.
fn pane<'a>(page: &'a str, h2: &str) -> &'a str {
    let at = page.find(h2).unwrap_or_else(|| panic!("{h2}: {page}"));
    &page[at..at + page[at..].find("</section>").unwrap()]
}

/// **The adapter's page looks like its own step once the model is
/// picked**: its own title, a line naming the model picked by choice,
/// repository and commit, and a plain "No adapter, go on" that leads to
/// Placement; the models page carries none of them. Before the model's pick
/// the page says none is picked and lists no cached adapters. Once an
/// adapter is picked, the way on with none is no longer offered. **The
/// scale's field carries its one line** on the adapter's header and on no
/// decoder's header.
///
/// Perturbations: drop the title, the model's line, the way on or the
/// scale's line, and this test fails.
#[tokio::test]
async fn the_adapters_page_names_the_model_and_offers_no_adapter_and_the_scale_says_what_it_is() {
    let Some((rig, _fake, _, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let adapter = format!("/setup/{setup}/adapter?repository=org/adapter&revision=main");
    let before = page(&rig.app, &adapter, &ada).await;
    let lead = pane(&before, TITLE);
    assert!(lead.contains("No model is picked yet"), "{lead}");
    assert!(!before.contains(CACHED), "{before}");

    picked(&rig, &ada, &setup, "decoder", "org/lone", "lone.gguf").await;
    let shown = page(&rig.app, &adapter, &ada).await;
    assert!(walk(&shown).is_empty(), "{:?}", walk(&shown));
    let lead = pane(&shown, TITLE);
    assert!(
        lead.contains(&format!(
            r#"The model picked: <span class="mono">lone.gguf, org/lone at commit {COMMIT}</span>."#
        )),
        "{lead}"
    );
    assert!(
        lead.contains(&format!(
            r#"<form method="get" action="/setup/{setup}/placement"><button type="submit">{NO_ADAPTER}</button></form>"#
        )),
        "{lead}"
    );
    let models = page(&rig.app, &format!("/setup/{setup}/models"), &ada).await;
    for absent in [TITLE, NO_ADAPTER, "The model picked:", CACHED] {
        assert!(!models.contains(absent), "the models page: {absent}");
    }

    let header = |role: &str, repository: &str, choice: &str| {
        format!(
            "/setup/{setup}/models/header?repository={repository}&commit={COMMIT}&choice={choice}&role={role}"
        )
    };
    let (status, _, adapters) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &header("adapter", "org/adapter", "adapter.gguf"),
        None,
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{adapters}");
    assert!(adapters.contains(SCALE), "{adapters}");
    let (_, _, decoders) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &header("decoder", "org/lone", "lone.gguf"),
        None,
        &ada,
    )
    .await;
    assert!(!decoders.contains("volume knob"), "{decoders}");

    picked(&rig, &ada, &setup, "adapter", "org/adapter", "adapter.gguf").await;
    let shown = page(&rig.app, &adapter, &ada).await;
    assert!(pane(&shown, TITLE).contains("The model picked:"), "{shown}");
    assert!(!shown.contains(NO_ADAPTER), "{shown}");
}

/// **An adapter this server holds is offered for its base and not for
/// another** (the operator's addendum of 2026-11-29): once one setup has
/// picked `org/adapter` for the decoder `org/lone`, a second setup with
/// the same decoder lists it under the adapters already on this server,
/// with a pick form carrying its repository, commit and choice and the
/// scale's line, and its pick is taken (303) and verified with every file
/// found in the cache, none downloaded. A third setup whose decoder is
/// another lists none, and the first setup does not offer back the adapter
/// it has picked, **even once its own decoder is re-picked to the third's**
/// (the adapter's row names the base it was picked with).
///
/// Perturbations: drop the decoder's match from the read, and the third
/// setup is offered the adapter; match on the setup's current decoder, as
/// before migration `0038`, and the third setup is offered it too; drop the cache's check, and an adapter
/// whose files are gone is still offered.
#[tokio::test]
async fn a_cached_adapter_is_offered_for_its_base_and_not_for_another() {
    let Some((rig, _fake, _, cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, first) = setup_of(&rig, "karl").await;
    picked(&rig, &ada, &first, "decoder", "org/lone", "lone.gguf").await;
    picked(&rig, &ada, &first, "adapter", "org/adapter", "adapter.gguf").await;
    let adapter_of = |setup: &str| format!("/setup/{setup}/adapter");

    let own = page(&rig.app, &adapter_of(&first), &ada).await;
    let offered = pane(&own, CACHED);
    assert!(!offered.contains("org/adapter"), "{offered}");

    let second = another_setup(&rig, &ada, "otto").await;
    picked(&rig, &ada, &second, "decoder", "org/lone", "lone.gguf").await;
    let shown = page(&rig.app, &adapter_of(&second), &ada).await;
    assert!(walk(&shown).is_empty(), "{:?}", walk(&shown));
    let offered = pane(&shown, CACHED);
    for field in [
        r#"<input type="hidden" name="role" value="adapter">"#.to_owned(),
        r#"<input type="hidden" name="repository" value="org/adapter">"#.to_owned(),
        format!(r#"<input type="hidden" name="commit" value="{COMMIT}">"#),
        r#"<input type="hidden" name="choice" value="adapter.gguf">"#.to_owned(),
        SCALE.to_owned(),
        "Pick this adapter".to_owned(),
    ] {
        assert!(offered.contains(&field), "{field}: {offered}");
    }
    picked(
        &rig,
        &ada,
        &second,
        "adapter",
        "org/adapter",
        "adapter.gguf",
    )
    .await;
    let pull = pull_of(s, &second, "adapter").await;
    let files = s.pull_files(&pull).await.unwrap();
    assert!(!files.is_empty());
    for f in &files {
        assert_eq!(f.source.as_deref(), Some("found"), "{}", f.file.path);
    }

    // The first setup's decoder re-picked: its adapter's row stays, and
    // still names the base it was picked with, so a setup with the new
    // decoder is not offered it.
    picked(
        &rig,
        &ada,
        &first,
        "decoder",
        "org/split",
        "m-00001-of-00002.gguf",
    )
    .await;
    let third = another_setup(&rig, &ada, "lena").await;
    picked(
        &rig,
        &ada,
        &third,
        "decoder",
        "org/split",
        "m-00001-of-00002.gguf",
    )
    .await;
    let shown = page(&rig.app, &adapter_of(&third), &ada).await;
    let offered = pane(&shown, CACHED);
    assert!(!offered.contains("org/adapter"), "{offered}");
    assert!(
        offered.contains("holds no adapter picked before for this model"),
        "{offered}"
    );

    // The cache's check: the adapter's blob gone, a fourth setup with the
    // first's decoder is offered nothing.
    let blobs = cache.path().join("models--org--adapter").join("blobs");
    std::fs::remove_dir_all(&blobs).unwrap();
    let fourth = another_setup(&rig, &ada, "nina").await;
    picked(&rig, &ada, &fourth, "decoder", "org/lone", "lone.gguf").await;
    let shown = page(&rig.app, &adapter_of(&fourth), &ada).await;
    let offered = pane(&shown, CACHED);
    assert!(!offered.contains("org/adapter"), "{offered}");
}
