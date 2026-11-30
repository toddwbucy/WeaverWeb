//! **Several pulls at once, and the queue's fix round** (the operator's
//! ruling of 2026-11-29 that several downloads run at once; the Planner's
//! reading of child 2 of the same day; Spec 2.15).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::http::StatusCode;

use crate::admin_tests::send_as;
use crate::box_report::Kept;
use crate::enrollment_tests::version_of;
use crate::hugging_face::pull::HOLD_AFTER_HASH;
use crate::setup_models_tests::{ended, pick, post_pick, rig_boxed, setup_of};
use crate::setup_tests::{Rig, begin, paired};
use crate::store::Store;

type Held = Arc<(AtomicBool, AtomicBool)>;

/// Every hash of a path at or under `path` held once it finishes, until
/// released.
fn hold(path: PathBuf) -> Held {
    let held = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    HOLD_AFTER_HASH.lock().unwrap().push((path, held.clone()));
    held
}

fn release(held: &Held) {
    held.1.store(true, Ordering::SeqCst);
}

async fn reached(held: &Held) {
    for _ in 0..200 {
        if held.0.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the held hash never ran");
}

/// A repository's directory in the cache.
fn repository_dir(cache: &std::path::Path, repository: &str) -> PathBuf {
    cache.join(format!("models--{}", repository.replace('/', "--")))
}

async fn another_setup(rig: &Rig, ada: &str, name: &str) -> String {
    let (_, _, setup) = begin(rig.store(), ada, name).await;
    let setup = setup.unwrap();
    paired(rig.store(), &setup).await;
    setup
}

/// The decoder of `setup` picked from `repository` as `choice`: its pull.
async fn decoder(rig: &Rig, ada: &str, setup: &str, repository: &str, choice: &str) -> String {
    let version = version_of(rig.store(), setup).await;
    let (status, body) = post_pick(
        rig,
        ada,
        setup,
        pick(&version, "decoder", repository, choice, None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    pull_of(rig.store(), setup).await
}

async fn pull_of(s: &Store, setup: &str) -> String {
    s.setup_models(setup)
        .await
        .unwrap()
        .into_iter()
        .find(|r| r.role == "decoder")
        .unwrap()
        .pull_id
}

async fn state(s: &Store, pull: &str) -> String {
    s.pull(pull).await.unwrap().unwrap().state
}

/// `pull`'s state once it is `want`, within five seconds.
async fn becomes(s: &Store, pull: &str, want: &str) {
    for _ in 0..200 {
        if state(s, pull).await == want {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("{pull} is {}, never {want}", state(s, pull).await);
}

async fn fragment(rig: &Rig, setup: &str, session: &str) -> String {
    let uri = format!("/setup/{setup}/models/pull");
    let (status, _, body) = send_as(&rig.app, "GET", &uri, None, session).await;
    assert!(status.is_success(), "{status}: {body}");
    body.replace("&#39;", "'")
}

/// **Three pulls download at once at the default, and a fourth waits
/// queued** (the operator's ruling of 2026-11-29): four setups pick four
/// models while every download is held at its start; three run together,
/// never more, and the fourth waits queued, its check ended; once the
/// downloads are released, all four are verified. The fourth's pane says
/// it waits for a download slot, all three taken.
///
/// Perturbations: read `at_once` as one, and one runs alone; count the
/// downloads ahead, as before, and the pane says it waits behind three.
#[tokio::test]
async fn three_pulls_download_at_once_and_a_fourth_waits_queued() {
    let Some((rig, _fake, _, cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let picks = [
        ("org/lone", "lone.gguf"),
        ("org/split", "m-00001-of-00002.gguf"),
        ("org/short", "s.gguf"),
        ("org/in-git", "in-git.gguf"),
    ];
    let holds: Vec<Held> = picks
        .iter()
        .map(|(repository, _)| hold(repository_dir(cache.path(), repository)))
        .collect();
    let (ada, first) = setup_of(&rig, "karl").await;
    let mut setups = vec![first];
    for name in ["otto", "lena", "nina"] {
        setups.push(another_setup(&rig, &ada, name).await);
    }
    let mut pulls = Vec::new();
    for (setup, (repository, choice)) in setups.iter().zip(picks) {
        pulls.push(decoder(&rig, &ada, setup, repository, choice).await);
    }
    let mut most = 0;
    let mut settled = false;
    for _ in 0..200 {
        let mut running = 0;
        for pull in &pulls {
            if state(s, pull).await == "running" {
                running += 1;
            }
        }
        most = most.max(running);
        let fourth = s.pull(&pulls[3]).await.unwrap().unwrap();
        if running == 3 && fourth.state == "queued" && fourth.checked {
            settled = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(settled, "three running and the fourth queued, checked");
    assert_eq!(most, 3, "never more than three at once");
    // **What the fourth waits for** (the fix round of 2026-11-29): a slot,
    // all three taken, never a count of the downloads ahead.
    let shown = fragment(&rig, &setups[3], &ada).await;
    assert!(
        shown.contains("waits for a download slot: all 3 are taken, and it starts when one ends"),
        "{shown}"
    );
    assert!(!shown.contains("behind"), "{shown}");
    for held in &holds {
        release(held);
    }
    for pull in &pulls {
        assert_eq!(ended(s, pull).await, "verified");
    }
}

/// **A part whose check failed is drawn as its download, never as found**
/// (the Planner's reading of 2026-11-29): a second setup's pick of a
/// decoder whose cached blob stands at its size with a wrong byte is
/// checked, refused and downloaded again; held at the download's start,
/// its pane shows the part's download with its bar and no found mark,
/// provisional or checked. Released, the pull is verified, downloaded.
///
/// Perturbation: mark a part found wherever its blob stands at its size,
/// whatever its check said, and the pane shows the provisional mark.
#[tokio::test]
async fn a_part_whose_check_failed_is_drawn_as_its_download() {
    let Some((rig, _fake, _, cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, first) = setup_of(&rig, "karl").await;
    let pull = decoder(&rig, &ada, &first, "org/lone", "lone.gguf").await;
    assert_eq!(ended(s, &pull).await, "verified");
    let files = s.pull_files(&pull).await.unwrap();
    let blobs = repository_dir(cache.path(), "org/lone").join("blobs");
    let blob = blobs.join(files[0].file.blob());
    let mut bytes = std::fs::read(&blob).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    std::fs::write(&blob, &bytes).unwrap();
    let partial = blobs.join(format!("{}.incomplete", files[0].file.blob()));
    let held = hold(partial);
    let second = another_setup(&rig, &ada, "otto").await;
    let again = decoder(&rig, &ada, &second, "org/lone", "lone.gguf").await;
    reached(&held).await;
    assert_eq!(state(s, &again).await, "running");
    let pane = fragment(&rig, &second, &ada).await;
    assert!(!pane.contains("provisional: on this server"), "{pane}");
    assert!(!pane.contains("its SHA-256 checked"), "{pane}");
    assert!(
        pane.contains(r#"<tr><td class="mono">lone.gguf</td><td></td>"#),
        "the part drawn as its download: {pane}"
    );
    release(&held);
    assert_eq!(ended(s, &again).await, "verified");
    let files = s.pull_files(&again).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("downloaded"));
}

/// **A re-pick cancels the pull it replaces** (the Planner's reading of
/// 2026-11-29): a decoder's pull held in its check, queued, is cancelled
/// by the role's re-pick, which runs and is verified; a decoder's pull held
/// at its download, running, is cancelled by the next re-pick and stops,
/// fetching nothing more; and a pull another setup's role also names
/// stands through the re-pick and is verified.
///
/// Perturbation: cancel nothing at a re-pick, and the replaced pulls run
/// on.
#[tokio::test]
async fn a_re_pick_cancels_the_pull_it_replaces() {
    let Some((rig, _fake, _, cache)) = rig_boxed(true, Arc::new(Kept)).await else {
        return;
    };
    let s = rig.store();
    let (ada, first) = setup_of(&rig, "karl").await;
    let lone = decoder(&rig, &ada, &first, "org/lone", "lone.gguf").await;
    assert_eq!(ended(s, &lone).await, "verified");
    // The cache's lone blob checked again, not served by its kept check,
    // so its check can be held.
    sqlx::query("DELETE FROM blob_check")
        .execute(&s.pool)
        .await
        .unwrap();
    let checking = hold(repository_dir(cache.path(), "org/lone"));
    let setup = another_setup(&rig, &ada, "otto").await;
    let queued = decoder(&rig, &ada, &setup, "org/lone", "lone.gguf").await;
    reached(&checking).await;
    assert_eq!(state(s, &queued).await, "queued");
    let downloading = hold(repository_dir(cache.path(), "org/short"));
    let running = decoder(&rig, &ada, &setup, "org/short", "s.gguf").await;
    assert_eq!(state(s, &queued).await, "cancelled");
    release(&checking);
    becomes(s, &running, "running").await;
    reached(&downloading).await;
    let last = decoder(&rig, &ada, &setup, "org/split", "m-00001-of-00002.gguf").await;
    assert_eq!(state(s, &running).await, "cancelled");
    release(&downloading);
    assert_eq!(ended(s, &last).await, "verified");
    assert_eq!(state(s, &queued).await, "cancelled");
    assert_eq!(state(s, &running).await, "cancelled");
    let files = s.pull_files(&running).await.unwrap();
    assert!(files.iter().all(|f| f.source.is_none()), "{files:?}");

    // A pull another setup's role names stands.
    let shared = hold(repository_dir(cache.path(), "org/in-git"));
    let other = another_setup(&rig, &ada, "lena").await;
    let named = decoder(&rig, &ada, &other, "org/in-git", "in-git.gguf").await;
    sqlx::query(
        "UPDATE agent_setup_model SET pull_id = $1 WHERE setup_id = $2 AND role = 'decoder'",
    )
    .bind(&named)
    .bind(&first)
    .execute(&s.pool)
    .await
    .unwrap();
    let _ = decoder(&rig, &ada, &other, "org/lone", "lone.gguf").await;
    assert_ne!(state(s, &named).await, "cancelled");
    release(&shared);
    assert_eq!(ended(s, &named).await, "verified");
}
