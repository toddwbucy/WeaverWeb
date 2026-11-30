//! **A blob's check is remembered by blob** (the operator's walk notes of
//! 2026-11-29: "Cut the reads ... once per blob and remembered by blob, not
//! once per pull"; migration `0036`).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use axum::http::StatusCode;

use crate::box_report::Kept;
use crate::enrollment_tests::version_of;
use crate::hugging_face::pull::HASHED_BLOBS;
use crate::setup_models_tests::{ended, pick, post_pick, rig_boxed, setup_of};
use crate::setup_tests::{Rig, begin, paired};

/// A setup of `ada`'s, its box paired, whose decoder is `org/lone`, its
/// pull ended verified: the pull's files' sources and the blob's path.
async fn lone_picked(
    rig: &Rig,
    ada: &str,
    setup: &str,
    cache: &std::path::Path,
) -> (Vec<String>, PathBuf) {
    let s = rig.store();
    let version = version_of(s, setup).await;
    let (status, body) = post_pick(
        rig,
        ada,
        setup,
        pick(&version, "decoder", "org/lone", "lone.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull = s
        .setup_models(setup)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.role == "decoder")
        .unwrap()
        .pull_id;
    assert_eq!(ended(s, &pull).await, "verified");
    let files = s.pull_files(&pull).await.unwrap();
    assert_eq!(files.len(), 1);
    let blob = cache
        .join("models--org--lone")
        .join("blobs")
        .join(files[0].file.blob());
    (
        files
            .iter()
            .map(|f| f.source.clone().unwrap_or_default())
            .collect(),
        blob,
    )
}

async fn another_setup(rig: &Rig, ada: &str, name: &str) -> String {
    let (_, _, setup) = begin(rig.store(), ada, name).await;
    let setup = setup.unwrap();
    paired(rig.store(), &setup).await;
    setup
}

fn hashed(blob: &std::path::Path) -> usize {
    HASHED_BLOBS
        .lock()
        .unwrap()
        .iter()
        .filter(|p| p.as_path() == blob)
        .count()
}

/// **A downloaded blob's check is kept, and the next pull of it reads no
/// byte of it**: a first setup's pick downloads the decoder and keeps its
/// blob's check; a second setup's pick of the same decoder finds it with no
/// hash of the blob. A blob whose modification time moved is hashed again
/// once and found, and a blob whose bytes changed at its size is hashed,
/// refused and fetched again.
///
/// Perturbation: drop the kept check's use in step 2, and the second pick
/// hashes the blob; drop the fingerprint's comparison, and the changed
/// blob is found from its stale check.
#[tokio::test]
async fn a_blobs_check_is_kept_and_the_next_pull_reads_none_of_it() {
    let Some((rig, _fake, _, cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, first) = setup_of(&rig, "karl").await;
    let (sources, blob) = lone_picked(&rig, &ada, &first, cache.path()).await;
    assert_eq!(sources, ["downloaded"]);
    let kept = s
        .blob_check("org/lone", blob.file_name().unwrap().to_str().unwrap())
        .await
        .unwrap();
    assert!(kept.is_some(), "the download keeps its blob's check");
    assert_eq!(hashed(&blob), 0);

    let second = another_setup(&rig, &ada, "otto").await;
    let (sources, _) = lone_picked(&rig, &ada, &second, cache.path()).await;
    assert_eq!(sources, ["found"]);
    assert_eq!(hashed(&blob), 0, "the kept check serves: no byte read");

    let touched = std::fs::OpenOptions::new().write(true).open(&blob).unwrap();
    touched
        .set_modified(SystemTime::now() - Duration::from_secs(3600))
        .unwrap();
    drop(touched);
    let third = another_setup(&rig, &ada, "lena").await;
    let (sources, _) = lone_picked(&rig, &ada, &third, cache.path()).await;
    assert_eq!(sources, ["found"]);
    assert_eq!(hashed(&blob), 1, "a moved fingerprint is hashed again");
    let fourth = another_setup(&rig, &ada, "nina").await;
    let (sources, _) = lone_picked(&rig, &ada, &fourth, cache.path()).await;
    assert_eq!(sources, ["found"]);
    assert_eq!(hashed(&blob), 1, "and its new check kept");

    let mut bytes = std::fs::read(&blob).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&blob, &bytes).unwrap();
    let fifth = another_setup(&rig, &ada, "olga").await;
    let (sources, _) = lone_picked(&rig, &ada, &fifth, cache.path()).await;
    assert_eq!(sources, ["downloaded"], "a changed blob is fetched again");
    assert_eq!(hashed(&blob), 2);
}
