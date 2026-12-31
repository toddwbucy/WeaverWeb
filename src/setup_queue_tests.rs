//! **A pick is queued, a found model is checked in the background, and
//! Confirm waits** (Spec 2.15, 6.2; the operator's rulings of 2026-11-29):
//! a part found on this server is marked at once, provisionally, while its
//! SHA-256 is checked; a pick made while that check runs is taken and
//! queued; Confirm says it waits while a pull is queued or runs, and names
//! a failed check with its reason.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as};
use crate::box_report::Kept;
use crate::enrollment_tests::version_of;
use crate::hugging_face::RepoId;
use crate::setup_models_tests::{ended, pick, post_pick, rig_boxed, setup_of};
use crate::setup_place_tests::{decoder_picked, read};
use crate::setup_tests::{Rig, begin, paired};
use crate::store::Store;

/// The setup's pull for `role`.
async fn pull_of(s: &Store, setup: &str, role: &str) -> String {
    s.setup_models(setup)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.role == role)
        .unwrap_or_else(|| panic!("no {role} picked"))
        .pull_id
}

/// **A found blob's check held once it finishes**, by the blob's path, as
/// a 58.6 GB check would hold the puller (`pull::HOLD_AFTER_HASH`).
fn hold_check(path: PathBuf) -> Arc<(AtomicBool, AtomicBool)> {
    let held = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    crate::hugging_face::pull::HOLD_AFTER_HASH
        .lock()
        .unwrap()
        .push((path, held.clone()));
    held
}

async fn reached(held: &(AtomicBool, AtomicBool)) {
    for _ in 0..200 {
        if held.0.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the found blob's check never ran");
}

/// The setup's downloads pane as the page re-fetches it.
async fn fragment(rig: &Rig, setup: &str, session: &str) -> String {
    let uri = format!("/setup/{setup}/models/pull");
    let (status, _, body) = send_as(&rig.app, "GET", &uri, None, session).await;
    assert!(status.is_success(), "{status}: {body}");
    body.replace("&#39;", "'")
}

/// Confirm's own answer to a press at the setup's version: its status and
/// its words.
async fn confirm(rig: &Rig, setup: &str, session: &str) -> (StatusCode, String) {
    let version = version_of(rig.store(), setup).await;
    let (status, _, body) = send_as(
        &rig.app,
        "POST",
        &format!("/test/setup/{setup}/confirm"),
        Some(form(&[("version", &version)])),
        session,
    )
    .await;
    (status, body)
}

/// A second setup by the same admin, its box paired.
async fn second_setup(rig: &Rig, ada: &str, name: &str) -> String {
    let (_, _, setup) = begin(rig.store(), ada, name).await;
    let setup = setup.unwrap();
    paired(rig.store(), &setup).await;
    setup
}

/// **A found model is marked at once, and the next pick is taken while
/// its check runs; Confirm waits for the check and stands once it passes**
/// (the operator's rulings of 2026-11-29): a second setup's pick of a
/// decoder the cache holds shows its parts found, provisionally, while the
/// first part's check is held, and no download's bar, the decoder's pull
/// waiting queued since a check takes no download slot; the adapter's pick
/// is taken (303) and downloads beside the check; Confirm names the
/// decoder's check and the adapter's download as what it waits on. Once
/// both end, the marks read checked and Confirm waits on neither.
///
/// Perturbations: refuse an ask while a pull runs, and the adapter's pick
/// is refused; read no blob's metadata for the mark, and the found parts
/// show a download's bar; let a running pull's model be read, and Confirm
/// no longer names the check it waits on.
#[tokio::test]
async fn a_found_model_is_marked_at_once_and_the_next_pick_is_queued_while_its_check_runs() {
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, first) = setup_of(&rig, "karl").await;
    decoder_picked(&rig, &ada, &first, &version_of(s, &first).await).await;
    let downloaded = pull_of(s, &first, "decoder").await;
    assert_eq!(ended(s, &downloaded).await, "verified");
    // The second setup's pick finds the cached parts, and the first one's
    // check is held.
    let files = s.pull_files(&downloaded).await.unwrap();
    let cache = rig.puller.cache();
    let repo = RepoId::parse("org/split").unwrap();
    let held = hold_check(cache.blob(&repo, files[0].file.blob()).unwrap());
    // A cache this server keeps no check of, as one filled before it ran:
    // the download's kept checks cleared, so step 2 hashes the blobs
    // (migration `0036`).
    sqlx::query("DELETE FROM blob_check")
        .execute(&s.pool)
        .await
        .unwrap();
    let setup = second_setup(&rig, &ada, "otto").await;
    decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await).await;
    reached(&held).await;
    let decoder = pull_of(s, &setup, "decoder").await;
    // A check takes no download slot: the pull waits queued while its
    // found parts are checked (Spec 2.15).
    assert_eq!(s.pull(&decoder).await.unwrap().unwrap().state, "queued");
    let pane = fragment(&rig, &setup, &ada).await;
    assert!(
        pane.contains("provisional: on this server, its SHA-256 being checked"),
        "{pane}"
    );
    assert!(pane.contains(">checking</span>"), "{pane}");
    assert!(
        pane.contains("found on this server, nothing to download"),
        "{pane}"
    );
    for f in &files {
        assert!(
            !pane.contains(&format!(
                r#"<tr><td class="mono">{}</td><td></td>"#,
                f.file.path
            )),
            "a found part drawn as a download: {pane}"
        );
    }
    // The adapter's pick is taken while the check runs, and downloads
    // beside it, since a check takes no download slot (Spec 2.15): held at
    // its download's start.
    let downloading = hold_check(
        cache
            .blobs(&RepoId::parse("org/adapter").unwrap())
            .parent()
            .unwrap()
            .to_path_buf(),
    );
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick(
            &version_of(s, &setup).await,
            "adapter",
            "org/adapter",
            "adapter.gguf",
            Some("0.5"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let adapter = pull_of(s, &setup, "adapter").await;
    reached(&downloading).await;
    assert_eq!(s.pull(&adapter).await.unwrap().unwrap().state, "running");
    assert_eq!(s.pull(&decoder).await.unwrap().unwrap().state, "queued");
    // Confirm waits on both, and says so.
    let (status, said) = confirm(&rig, &setup, &ada).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(
        said.contains(&format!(
            "the decoder's files are still being downloaded or checked ({decoder}), and the build waits until every check has passed"
        )),
        "{said}"
    );
    assert!(
        said.contains(&format!(
            "the adapter's files are still being downloaded or checked ({adapter}), and the build waits until every check has passed"
        )),
        "{said}"
    );
    // The check passes, the adapter's download ends, and Confirm waits on
    // neither.
    held.1.store(true, Ordering::SeqCst);
    downloading.1.store(true, Ordering::SeqCst);
    assert_eq!(ended(s, &decoder).await, "verified");
    assert_eq!(ended(s, &adapter).await, "verified");
    let pane = fragment(&rig, &setup, &ada).await;
    assert!(
        pane.contains("on this server, its SHA-256 checked"),
        "{pane}"
    );
    assert!(!pane.contains("provisional"), "{pane}");
    let (_, said) = confirm(&rig, &setup, &ada).await;
    assert!(
        !said.contains("still being downloaded or checked"),
        "{said}"
    );
    assert!(!said.contains("waits in the queue"), "{said}");
}

/// **A failed check is named at Confirm**, with the pull's reason, which
/// names the part: Confirm's press is refused naming it. The Model step
/// says the download failed and to pick again.
///
/// Perturbation: read the pull's state alone, and Confirm says the pull is
/// failed without the part.
#[tokio::test]
async fn a_failed_check_is_named_at_confirm() {
    let Some((rig, _fake, _base, _cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    rig.puller.stop();
    decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await).await;
    let decoder = pull_of(s, &setup, "decoder").await;
    let reason = "m-00001-of-00002.gguf: its SHA-256 is not the one Hugging Face lists";
    sqlx::query(
        "UPDATE model_pull SET state = 'failed', finished_at = now(), reason = $2 \
         WHERE pull_id = $1",
    )
    .bind(&decoder)
    .bind(reason)
    .execute(&s.pool)
    .await
    .unwrap();
    let named = format!("the decoder's pull {decoder} failed: {reason}");
    let (status, said) = confirm(&rig, &setup, &ada).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    assert!(said.contains(&named), "{said}");
    let step = read(
        &rig.app,
        &format!("/workbench/make/{setup}?step=model"),
        &ada,
    )
    .await;
    assert!(
        step.contains("its download failed: pick it again to try once more"),
        "{step}"
    );
}
