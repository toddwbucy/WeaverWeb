//! conforms: web-the-transfer-lays-the-picks-into-models-dir-on-the-steps-of-setup-pull
//!
//! **The transfer end to end on the box's side** (Spec 8.3): the real
//! listener and store, a box enrolled for a setup whose picks the real
//! puller verified into the console's cache, and admin-con run in-process
//! on the box's config with `models_dir` naming a temporary directory. The
//! server asks the transfer as Confirm will; admin-con lays the files over
//! ticketed pulls. No test reaches an agent: admin-con names no
//! `admin_socket`, so no agent is laid and its door reads closed.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use tokio::sync::watch;

use crate::enrollment_tests::{Enrolling, version_of};
use crate::link::admin_con::{self, AdminConConfig, NoVerbs};
use crate::link::client::{Backoff, LinkStatus};
use crate::link::frames::{TransferFile, no_transfer};
use crate::link::listener::TransferOffer;
use crate::link::setup_pull::Pace;
use crate::link::transfers::TransferEnd;
use crate::link::verified::Verified;
use crate::setup_models_tests::{ended, pick, post_pick, pull_of};
use crate::setup_pull_tests::{
    PACE, blob_at, decoder_commit, decoder_files, ready, split, through_snapshot,
};
use crate::store::AgentId;

const BACKOFF: Backoff = Backoff {
    base: Duration::from_millis(20),
    cap: Duration::from_millis(400),
};

/// admin-con run in-process, stopped by its watch.
struct Running {
    stop: watch::Sender<bool>,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

impl Running {
    async fn stop(self) {
        let _ = self.stop.send(true);
        let _ = tokio::time::timeout(Duration::from_secs(10), self.task).await;
    }
}

/// **admin-con on the enrolled box's config**, `models_dir` appended where
/// given, run until the listener holds its admin connection.
async fn admin_con_on(
    rig: &crate::setup_tests::Rig,
    on_box: &Path,
    models: Option<&Path>,
) -> (Running, AgentId, String) {
    admin_con_on_paced(rig, on_box, models, PACE).await
}

/// As [`admin_con_on`], its transfer at `pace`.
async fn admin_con_on_paced(
    rig: &crate::setup_tests::Rig,
    on_box: &Path,
    models: Option<&Path>,
    pace: Pace,
) -> (Running, AgentId, String) {
    let path = on_box.join("admin-con.toml");
    if let Some(models) = models {
        use std::io::Write;
        let mut text = std::fs::read_to_string(&path).unwrap();
        if !text.contains("models_dir") {
            text.push_str(&format!(
                "models_dir = {}\n",
                toml::Value::String(models.display().to_string())
            ));
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&path)
                .unwrap();
            file.write_all(text.as_bytes()).unwrap();
        }
    }
    let mut cfg = AdminConConfig::load_by(&path, &crate::link::client::Trust::invoking()).unwrap();
    cfg.stop_grace = Duration::from_secs(5);
    cfg.transfer_pace = pace;
    let agent: AgentId = cfg.link.agent_id.parse().unwrap();
    let fingerprint: String =
        sqlx::query_scalar("SELECT admin_fingerprint FROM agent WHERE agent_id = $1")
            .bind(agent.as_str())
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
    let (stop, shutdown) = watch::channel(false);
    let (status_tx, _status) = watch::channel(LinkStatus::default());
    let invoker = Arc::new(NoVerbs);
    let task = tokio::spawn(async move {
        admin_con::run(cfg, invoker, None, BACKOFF, shutdown, &status_tx).await
    });
    let until = tokio::time::Instant::now() + Duration::from_secs(10);
    while rig.listener().transfer_offer(&agent) == TransferOffer::NotConnected {
        assert!(
            tokio::time::Instant::now() < until,
            "admin-con never held its link"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    (Running { stop, task }, agent, fingerprint)
}

/// **A transfer asked as Confirm asks it**, and its end.
async fn transferred(
    rig: &crate::setup_tests::Rig,
    agent: &AgentId,
    fingerprint: &str,
    setup: &str,
) -> (String, Option<String>, Vec<TransferFile>) {
    transferred_within(rig, agent, fingerprint, setup, Duration::from_secs(60)).await
}

/// As [`transferred`], waiting at most `bound` for its end.
async fn transferred_within(
    rig: &crate::setup_tests::Rig,
    agent: &AgentId,
    fingerprint: &str,
    setup: &str,
    bound: Duration,
) -> (String, Option<String>, Vec<TransferFile>) {
    let s = rig.store();
    let transfer = s.mint_key("tr").await.unwrap();
    let ada: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'ada'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    s.begin_transfer(&transfer, setup, &ada)
        .await
        .unwrap()
        .unwrap();
    let described = s.described(agent, fingerprint).await.unwrap().unwrap();
    let end = rig
        .listener()
        .ask_transfer(agent, setup, &transfer, described)
        .unwrap();
    match tokio::time::timeout(bound, end).await {
        Ok(Ok(TransferEnd::Done {
            outcome,
            reason,
            files,
        })) => (outcome, reason, files),
        other => panic!("the transfer did not end: {other:?}"),
    }
}

fn mode(path: &Path) -> u32 {
    std::fs::symlink_metadata(path)
        .unwrap()
        .permissions()
        .mode()
        & 0o7777
}

/// Every path's result, by its path's last part.
fn results(files: &[TransferFile]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = files
        .iter()
        .map(|f| {
            (
                f.path.rsplit('/').next().unwrap().to_owned(),
                f.result.clone(),
            )
        })
        .collect();
    out.sort();
    out
}

async fn adapter_picked(rig: &crate::setup_tests::Rig, ada: &str, setup: &str) {
    let s = rig.store();
    let (status, body) = post_pick(
        rig,
        ada,
        setup,
        pick(
            &version_of(s, setup).await,
            "adapter",
            "org/adapter",
            "adapter.gguf",
            Some("0.5"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        ended(s, &pull_of(s, setup, "adapter").await).await,
        "verified"
    );
}

/// **The transfer fills the models place, with no adapter and with one**
/// (Spec 8.3): admin-con's hello offers the transfer; the decoder's two
/// parts are pulled into `models_dir` in Hugging Face's layout, each
/// snapshot path reading the console's bytes, every folder made 0755 and
/// every blob 0644 whatever the umask, and names outside the plan
/// (`lost+found`, a stray file in a blobs folder) left as they stood. Once
/// an adapter is picked, the next transfer pulls its file alone and finds
/// the decoder's; once everything stands, a transfer moves no byte. The
/// verified blobs are remembered in `.weaver-verified`, 0644.
///
/// Perturbations: set no mode on the partial before its rename, and the
/// blobs stand 0600; set none on a folder made, and it stands 0700; skip
/// the found blob's check, and the second transfer pulls the decoder again.
#[tokio::test]
async fn the_transfer_fills_the_models_place_with_no_adapter_and_with_one() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let models = crate::test_dir::tempdir().unwrap();
    std::fs::create_dir(models.path().join("lost+found")).unwrap();
    std::fs::create_dir_all(models.path().join("models--org--split/blobs")).unwrap();
    std::fs::write(models.path().join("models--org--split/blobs/stray"), b"x").unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::Offered
    );

    let (outcome, reason, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!((outcome.as_str(), reason), ("done", None), "{files:?}");
    let decoder = decoder_files(s, &setup).await;
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.result == "pulled"), "{files:?}");
    assert_eq!(rig.listener().transfers_served(), 2);
    let commit = decoder_commit(s, &setup).await;
    for (path, blob, _, _) in &decoder {
        let in_snapshot = path
            .rsplit_once(&format!("{commit}/"))
            .map_or(path.as_str(), |p| p.1);
        assert_eq!(
            through_snapshot(models.path(), &commit, in_snapshot),
            through_snapshot(cache.path(), &commit, in_snapshot),
            "{path}"
        );
        assert_eq!(mode(&blob_at(models.path(), blob)), 0o644, "{blob}");
    }
    for folder in [
        format!("models--org--split/snapshots/{commit}"),
        "models--org--split/snapshots".to_owned(),
    ] {
        assert_eq!(mode(&models.path().join(&folder)), 0o755, "{folder}");
    }
    assert!(models.path().join("lost+found").is_dir());
    assert_eq!(
        std::fs::read(models.path().join("models--org--split/blobs/stray")).unwrap(),
        b"x"
    );
    assert_eq!(
        mode(&models.path().join(crate::link::verified::NAME)),
        0o644
    );

    adapter_picked(&rig, &ada, &setup).await;
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done", "{files:?}");
    let by_result = results(&files);
    assert_eq!(by_result.len(), 3, "{by_result:?}");
    for (name, result) in &by_result {
        let want = if name == "adapter.gguf" {
            "pulled"
        } else {
            "found"
        };
        assert_eq!(result, want, "{name}");
    }
    assert_eq!(
        rig.listener().transfers_served(),
        3,
        "the adapter's file alone"
    );
    assert_eq!(mode(&models.path().join("models--org--adapter")), 0o755);

    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done");
    assert!(files.iter().all(|f| f.result == "found"), "{files:?}");
    assert_eq!(rig.listener().transfers_served(), 3, "nothing moves again");
    admin_con.stop().await;
}

/// **A second transfer over a laid tree changes nothing under it** (Spec
/// 8.3, the pull's duty; WeaverAgent #750's section 4 step 2): a transfer
/// asked again over a models place the first laid, every file `found`,
/// leaves every entry's inode, change time, mode and link target as the
/// first left them, the snapshot links and the verified memory among them.
///
/// Perturbation (measured 2026-12-10): rewrite a link that already names
/// its target, as `link_at` did before this act, and each snapshot link's
/// inode and change time move.
#[tokio::test]
async fn a_second_transfer_over_a_laid_tree_changes_nothing_under_it() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let (outcome, reason, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!((outcome.as_str(), reason), ("done", None), "{files:?}");
    assert!(files.iter().all(|f| f.result == "pulled"), "{files:?}");
    let before = crate::setup_pull_tests::stood(models.path());
    assert!(
        before.contains_key(Path::new(crate::link::verified::NAME)),
        "the memory stands: {before:?}"
    );

    let (outcome, reason, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!((outcome.as_str(), reason), ("done", None), "{files:?}");
    assert!(files.iter().all(|f| f.result == "found"), "{files:?}");
    assert_eq!(
        crate::setup_pull_tests::stood(models.path()),
        before,
        "the second transfer wrote under the place"
    );
    admin_con.stop().await;
}

/// **A cut transfer resumes, and a wrong byte is never placed** (Spec
/// 8.3): a file the console cuts after seven bytes is asked again from its
/// partial and the transfer ends `done`; a byte flipped in the console's
/// cache file fails its SHA-256, the path is reported `failed` saying so,
/// no blob is renamed into place, no partial stays, and the transfer ends
/// `failed`.
///
/// Perturbations: rename on the length alone, and the flipped blob stands
/// and is reported `pulled`.
#[tokio::test]
async fn a_cut_transfer_resumes_and_a_wrong_byte_is_never_placed() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let decoder = decoder_files(s, &setup).await;

    rig.listener().cut_next_transfer_at(7);
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done", "{files:?}");
    assert_eq!(
        rig.listener().transfers_served(),
        decoder.len() + 1,
        "the cut file was asked again"
    );

    // The first part taken off the disk, and a byte of it flipped in the
    // console's cache.
    let (_, blob, _, _) = decoder[0].clone();
    std::fs::remove_file(blob_at(models.path(), &blob)).unwrap();
    let in_cache = rig.puller.cache().blob(&split(), &blob).unwrap();
    let mut flipped = std::fs::read(&in_cache).unwrap();
    let at = flipped.len() - 1;
    flipped[at] ^= 0xff;
    std::fs::write(&in_cache, &flipped).unwrap();
    let (outcome, reason, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "failed", "{files:?}");
    let failed = files.iter().find(|f| f.blob == blob).unwrap();
    assert_eq!(failed.result, "failed");
    assert!(
        failed.reason.as_deref().unwrap().contains("do not hash"),
        "{failed:?}"
    );
    assert!(reason.unwrap().contains("do not hash"));
    assert!(!blob_at(models.path(), &blob).exists(), "no blob is placed");
    assert!(
        !models
            .path()
            .join(format!("models--org--split/blobs/{blob}.incomplete"))
            .exists(),
        "the partial is removed"
    );
    admin_con.stop().await;
}

/// **A partial gone with its folder starts again from zero** (#258's fourth
/// review, carried to the transfer): after a transfer, the decoder's second
/// blob is made a partial of half its bytes in the same blobs folder, and
/// the folder is removed before step 4 looks at either blob again. The
/// present blob is found missing and fetched, its folder made again, and
/// the partial, looked at again, is found gone and fetched from offset zero
/// with a fresh hasher: every path `pulled`, the transfer `done`, each
/// path reading its part's bytes.
///
/// Perturbation: resume a partial without looking at it again, and its
/// fetch asks for an offset no partial holds and fails.
#[tokio::test]
async fn a_partial_gone_with_its_folder_starts_again_from_zero() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done", "{files:?}");
    let decoder = decoder_files(s, &setup).await;
    let served = rig.listener().transfers_served();

    let (_, second, _, size) = decoder[1].clone();
    let whole = blob_at(models.path(), &second);
    let partial = whole.with_file_name(format!("{second}.incomplete"));
    std::fs::rename(&whole, &partial).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&partial)
        .unwrap()
        .set_len(size / 2)
        .unwrap();
    let folder = whole.parent().unwrap().to_path_buf();
    crate::link::setup_pull::before_recheck_into(models.path(), move || {
        std::fs::remove_dir_all(&folder).unwrap();
    });
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done", "{files:?}");
    assert!(files.iter().all(|f| f.result == "pulled"), "{files:?}");
    assert_eq!(
        rig.listener().transfers_served() - served,
        decoder.len(),
        "every blob again"
    );
    let commit = decoder_commit(s, &setup).await;
    for (path, _, _, _) in &decoder {
        let in_snapshot = path
            .rsplit_once(&format!("{commit}/"))
            .map_or(path.as_str(), |p| p.1);
        assert_eq!(
            through_snapshot(models.path(), &commit, in_snapshot),
            through_snapshot(cache.path(), &commit, in_snapshot),
            "{path}"
        );
    }
    admin_con.stop().await;
}

/// **A remembered blob is found without reading it, and a found blob of
/// another mode is set 0644** (Spec 8.3): after a transfer, the first part's
/// bytes are changed to others of the same length, so a read and hash of it
/// would not match, and it is set 0000; the memory is then written to hold it
/// as it stands, since both moved its times. The proof rests on the changed
/// bytes, which hold for any user that runs the test, root among them, and
/// not on the mode. The second part is set 0600 and its modification time
/// moved, so the memory no longer knows it. The next transfer finds both, the
/// first from the memory, the second by its hash, sets both 0644, and moves
/// no byte.
///
/// Perturbation: write nothing into the memory, or hash a blob the memory
/// knows, and the first part is reported `failed`.
#[tokio::test]
async fn a_remembered_blob_is_found_unread_and_a_wrong_mode_is_set() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let (outcome, _, _) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done");
    let decoder = decoder_files(s, &setup).await;
    let first = blob_at(models.path(), &decoder[0].1);
    let second = blob_at(models.path(), &decoder[1].1);
    let others: Vec<u8> = std::fs::read(&first).unwrap().iter().map(|b| !b).collect();
    assert!(!others.is_empty(), "no byte to change");
    std::fs::write(&first, &others).unwrap();
    std::fs::set_permissions(&first, std::fs::Permissions::from_mode(0o000)).unwrap();
    std::fs::set_permissions(&second, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut memory = Verified::read(models.path());
    let stands = std::fs::metadata(&first).unwrap();
    memory.remember(&first, &stands, &decoder[0].1);
    memory.write().unwrap();
    std::fs::File::options()
        .write(true)
        .open(&second)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    let served = rig.listener().transfers_served();

    let (outcome, reason, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!((outcome.as_str(), reason), ("done", None), "{files:?}");
    assert!(files.iter().all(|f| f.result == "found"), "{files:?}");
    assert_eq!((mode(&first), mode(&second)), (0o644, 0o644));
    assert_eq!(rig.listener().transfers_served(), served, "no byte moved");
    admin_con.stop().await;
}

/// **A transfer takes the place's one writer, as `setup pull` does**
/// (#258's review): with `models_dir` locked as a running `setup pull` holds
/// it, a transfer ends `failed` saying another pull runs, with no file
/// asked of the console; once the lock goes, the next transfer is `done`.
///
/// Perturbation: take no lock in the transfer, and it runs beside the pull.
#[tokio::test]
async fn a_transfer_beside_a_pull_into_its_place_is_refused() {
    use std::os::fd::AsRawFd;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let held = std::fs::File::open(models.path()).unwrap();
    // SAFETY: `flock` on a descriptor this test owns.
    assert_eq!(
        unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    let (outcome, reason, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "failed", "{files:?}");
    let reason = reason.unwrap_or_default();
    assert!(reason.contains("another pull runs into"), "{reason}");
    assert_eq!(rig.listener().transfers_served(), 0);
    drop(held);
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done", "{files:?}");
    admin_con.stop().await;
}

/// **A linked folder on the way to a blob fails its paths before any
/// partial is touched** (#258's review, carried to the transfer): with the
/// decoder's repository folder under `models_dir` a link to a folder
/// outside it, holding an oversized partial at the first part's name, the
/// transfer ends `failed`, each decoder path failed naming the folder, and
/// the partial outside stands whole.
///
/// Perturbation: drop the transfer's folder check, and the partial outside
/// is removed.
#[tokio::test]
async fn a_linked_folder_in_the_place_fails_its_paths_before_any_partial_is_touched() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let models = crate::test_dir::tempdir().unwrap();
    let outside = crate::test_dir::tempdir().unwrap();
    let (_, blob, _, size) = decoder_files(s, &setup).await[0].clone();
    std::fs::create_dir(outside.path().join("blobs")).unwrap();
    let partial = outside
        .path()
        .join("blobs")
        .join(format!("{blob}.incomplete"));
    std::fs::write(&partial, vec![0u8; size as usize + 1]).unwrap();
    let repository = crate::hugging_face::cache::Cache::at(models.path())
        .unwrap()
        .blobs(&crate::setup_pull_tests::split());
    std::os::unix::fs::symlink(outside.path(), repository.parent().unwrap()).unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "failed", "{files:?}");
    assert!(
        files
            .iter()
            .filter(|f| f.blob == blob)
            .all(|f| f.result == "failed"
                && f.reason
                    .as_deref()
                    .unwrap_or_default()
                    .contains("is not a directory")),
        "{files:?}"
    );
    assert_eq!(
        std::fs::metadata(&partial).unwrap().len(),
        size + 1,
        "the partial outside the place stands whole"
    );
    admin_con.stop().await;
}

/// **admin-con offers the transfer only where `models_dir` stands as its
/// own directory, and says why where it does not** (Spec 8.3): none named,
/// a path not absolute, a place missing, a file, and a link each read their
/// word; a place admin-con's user does not own reads `not_own`, which a
/// test running as one user cannot make; a place reached through a linked
/// parent reads `a_link` and is not locked, though the same place named
/// directly is offered and locked. Run with no `models_dir`, its hello
/// offers none and the listener holds `not_configured`.
///
/// Perturbations: offer the transfer whatever the place, and the missing
/// place is offered; check the last component alone, and the place through
/// the linked parent is offered; open the lock's place by its path, and it
/// is locked through the link.
#[tokio::test]
async fn admin_con_offers_the_transfer_only_where_its_place_stands() {
    use crate::link::transfer_box::offer;
    let dir = crate::test_dir::tempdir().unwrap();
    let file = dir.path().join("file");
    std::fs::write(&file, b"").unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(dir.path(), &link).unwrap();
    let word = |at: Option<&Path>| offer(at).err();
    assert_eq!(word(None), Some(no_transfer::NOT_CONFIGURED));
    assert_eq!(
        word(Some(Path::new("relative"))),
        Some(no_transfer::NOT_CONFIGURED)
    );
    assert_eq!(
        word(Some(&dir.path().join("missing"))),
        Some(no_transfer::MISSING)
    );
    assert_eq!(word(Some(&file)), Some(no_transfer::NOT_A_DIRECTORY));
    assert_eq!(word(Some(&link)), Some(no_transfer::A_LINK));
    assert_eq!(word(Some(dir.path())), None);
    assert!(offer(Some(dir.path())).unwrap().modes());
    // **A place reached through a linked parent is not offered, nor locked**
    // (#276's review): the place behind the link is admin-con's own and
    // offered when it is named directly.
    let real = dir.path().join("real");
    std::fs::create_dir_all(real.join("models")).unwrap();
    let through = dir.path().join("through");
    std::os::unix::fs::symlink(&real, &through).unwrap();
    assert_eq!(word(Some(&real.join("models"))), None);
    assert_eq!(
        word(Some(&through.join("models"))),
        Some(no_transfer::A_LINK)
    );
    assert!(crate::link::setup_pull::lock_place(&real.join("models")).is_ok());
    let refused = crate::link::setup_pull::lock_place(&through.join("models"))
        .expect_err("a place through a linked parent is not locked");
    assert!(refused.contains("through"), "{refused}");
    // **A trailing slash names the same place** (#276's review): a link is
    // a link with it, a place that does not stand is missing with it, and
    // the place itself is offered with it. A place named through `..` counts
    // as none named, even where it resolves to the place itself.
    //
    // Perturbation (measured 2026-12-01): read the last component's status
    // by its whole path, which follows a link that a slash ends, and the
    // slashed link is offered.
    let slashed = |p: &Path| std::path::PathBuf::from(format!("{}/", p.display()));
    assert_eq!(word(Some(&slashed(&link))), Some(no_transfer::A_LINK));
    assert_eq!(
        word(Some(&slashed(&dir.path().join("missing")))),
        Some(no_transfer::MISSING)
    );
    assert_eq!(word(Some(&slashed(&real.join("models")))), None);
    assert_eq!(
        word(Some(&real.join("models").join("..").join("models"))),
        Some(no_transfer::NOT_CONFIGURED)
    );

    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, _setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let (admin_con, agent, _) = admin_con_on(&rig, on_box.path(), None).await;
    assert_eq!(
        rig.listener().transfer_offer(&agent),
        TransferOffer::NotOffered(Some(no_transfer::NOT_CONFIGURED.to_owned()))
    );
    admin_con.stop().await;
}

/// **What stands is looked at off the runtime** (#276's review): after a
/// transfer, the next one's step 2 and its step 4 each take 1.5 s on the
/// thread that runs them, as a cold part's hash would; the test's runtime,
/// which runs the listener and admin-con on one thread, is never stalled
/// half that long while they run, and the transfer finds every blob.
///
/// Perturbations: look at what stands on the runtime, and the runtime
/// stalls 1.5 s at step 2; look again at a found blob on the runtime, and
/// it stalls 1.5 s at step 4.
#[tokio::test]
async fn what_stands_is_looked_at_off_the_runtime() {
    const HELD: Duration = Duration::from_millis(1500);
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    assert_eq!(outcome, "done", "{files:?}");

    crate::link::setup_pull::before_scan_into(models.path(), || std::thread::sleep(HELD));
    crate::link::setup_pull::before_recheck_into(models.path(), || std::thread::sleep(HELD));
    let beats = Arc::new(std::sync::Mutex::new(Vec::new()));
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let ticker = {
        let (beats, stop) = (beats.clone(), stop.clone());
        tokio::spawn(async move {
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                beats.lock().unwrap().push(std::time::Instant::now());
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
    };
    let (outcome, _, files) = transferred(&rig, &agent, &fingerprint, &setup).await;
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    ticker.await.unwrap();
    assert_eq!(outcome, "done", "{files:?}");
    assert!(files.iter().all(|f| f.result == "found"), "{files:?}");
    let stall = {
        let beats = beats.lock().unwrap();
        beats
            .windows(2)
            .map(|w| w[1] - w[0])
            .max()
            .expect("the ticker beat")
    };
    assert!(
        stall < HELD / 2,
        "the runtime stalled {stall:?} while the transfer looked at what stands"
    );
    admin_con.stop().await;
}

/// **An aborted transfer's write holds the place until it lands** (#276's
/// review): a transfer's partial writes each take 6 s on the thread that
/// runs them; with the first in flight, admin-con stops, which ends the
/// transfer with its connection; the place stays locked until that write
/// has landed, so no later run measures a partial a late write then grows.
///
/// Perturbation: write the partial with no clone of the place's lock, and
/// the place is free as soon as the transfer is aborted, the write still in
/// flight.
#[tokio::test]
async fn an_aborted_transfers_write_holds_the_place_until_it_lands() {
    const WRITE: Duration = Duration::from_secs(6);
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let models = crate::test_dir::tempdir().unwrap();
    let entered = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    crate::link::setup_pull::slow_writes_into(models.path(), WRITE, entered.clone());
    let (admin_con, agent, fingerprint) =
        admin_con_on(&rig, on_box.path(), Some(models.path())).await;
    let transfer = s.mint_key("tr").await.unwrap();
    let ada: String = sqlx::query_scalar("SELECT person_id FROM person WHERE name = 'ada'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    s.begin_transfer(&transfer, &setup, &ada)
        .await
        .unwrap()
        .unwrap();
    let described = s.described(&agent, &fingerprint).await.unwrap().unwrap();
    let _end = rig
        .listener()
        .ask_transfer(&agent, &setup, &transfer, described)
        .unwrap();
    let until = tokio::time::Instant::now() + Duration::from_secs(30);
    while entered.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(
            tokio::time::Instant::now() < until,
            "no partial write began"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let in_flight = std::time::Instant::now();
    admin_con.stop().await;
    assert!(
        in_flight.elapsed() < WRITE / 2,
        "admin-con took {:?} to stop",
        in_flight.elapsed()
    );
    let freed = loop {
        match crate::link::setup_pull::lock_place(models.path()) {
            Ok(_) => break in_flight.elapsed(),
            Err(why) => {
                assert!(why.contains("another pull runs"), "{why}");
                assert!(in_flight.elapsed() < WRITE * 3, "the place never came free");
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    };
    assert!(
        freed + Duration::from_millis(500) >= WRITE,
        "the place came free {freed:?} after the write began, before it landed"
    );
}

/// The process's peak resident set, in KiB (`VmHWM`).
fn peak_kib() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|l| l.strip_prefix("VmHWM:"))
        .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
        .unwrap()
}

/// **A large part transfers whole, and its throughput and peak memory are
/// measured** (Spec 8.3, the brief's child 5): the decoder's first part is
/// replaced, in the store and in the console's cache, by `WWT_TRANSFER_MIB`
/// MiB (64 by default) of pseudo-random bytes, and the transfer is asked as
/// Confirm asks it, through the real listener and the real admin-con with
/// the default pace. The part lands whole under its SHA-256 and is read
/// back through its snapshot link. The process's peak resident set is
/// reset before the transfer (`clear_refs`) and read after it; the run
/// prints the time, the throughput and the peak's growth: this machine's
/// loopback through TLS, the console and the box in one process, not an
/// appliance's. Where `WWT_TRANSFER_MIB` is set, the run is a measurement
/// run alone, and the peak's growth must stay under 256 MiB, whatever the
/// part's size: the bytes stream and are never held whole.
#[tokio::test]
async fn a_large_part_transfers_whole_and_its_throughput_and_peak_are_measured() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let measuring = std::env::var("WWT_TRANSFER_MIB").ok();
    let mib: u64 = measuring
        .as_deref()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64);
    let size = mib << 20;
    let (path, sha256) = crate::setup_pull_tests::replace_part(
        &rig,
        &setup,
        0,
        size,
        crate::setup_pull_tests::pseudo_random(mib),
    )
    .await;
    let models = crate::test_dir::tempdir().unwrap();
    let (admin_con, agent, fingerprint) =
        admin_con_on_paced(&rig, on_box.path(), Some(models.path()), Pace::default()).await;

    std::fs::write("/proc/self/clear_refs", b"5").unwrap();
    let before = peak_kib();
    let started = std::time::Instant::now();
    let (outcome, reason, files) = transferred_within(
        &rig,
        &agent,
        &fingerprint,
        &setup,
        Duration::from_secs(1800),
    )
    .await;
    let took = started.elapsed();
    let grew = peak_kib().saturating_sub(before);
    assert_eq!((outcome.as_str(), reason), ("done", None), "{files:?}");
    assert!(files.iter().all(|f| f.result == "pulled"), "{files:?}");
    let blob = blob_at(models.path(), &sha256);
    assert_eq!(std::fs::metadata(&blob).unwrap().len(), size);
    // **Its bytes, not its length alone** (the fix round of 2026-11-30):
    // the placed blob hashes to its name, read in 1 MiB pieces.
    {
        use sha2::{Digest, Sha256};
        use std::io::Read;
        let mut placed = std::fs::File::open(&blob).unwrap();
        let mut hasher = Sha256::new();
        let mut piece = vec![0u8; 1 << 20];
        loop {
            let n = placed.read(&mut piece).unwrap();
            if n == 0 {
                break;
            }
            hasher.update(&piece[..n]);
        }
        let hashed: String = hasher
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hashed, sha256, "the placed blob does not hash to its name");
    }
    let commit = decoder_commit(rig.store(), &setup).await;
    let in_snapshot = path
        .rsplit_once(&format!("{commit}/"))
        .map_or(path.as_str(), |p| p.1);
    let linked = models.path().join(format!(
        "models--org--split/snapshots/{commit}/{in_snapshot}"
    ));
    assert_eq!(
        std::fs::canonicalize(&linked).unwrap(),
        std::fs::canonicalize(&blob).unwrap()
    );
    eprintln!(
        "measured: the transfer took {:.3} s for {mib} MiB and the small part, {:.1} MiB/s, \
         the peak resident set grew {:.1} MiB, over loopback TLS, the console and the box in \
         one process",
        took.as_secs_f64(),
        mib as f64 / took.as_secs_f64(),
        grew as f64 / 1024.0
    );
    if measuring.is_some() {
        assert!(
            grew < 256 << 10,
            "the peak grew {grew} KiB for {mib} MiB: the part was held, not streamed"
        );
    }
    admin_con.stop().await;
}
