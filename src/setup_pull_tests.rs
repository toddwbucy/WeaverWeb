//! conforms: web-the-console-serves-only-a-verified-blob-of-the-linked-setups-picks
//!
//! **A pull end to end** (Spec 8.3): a box enrolled against the real
//! listener asks the console for the picks' files, which the real puller
//! filled from a fake Hugging Face into the console's cache, through the
//! real store.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;

use crate::enrollment_tests::{Enrolling, enrolled_on_box, enrolled_on_box_as, version_of};
use crate::hugging_face::RepoId;
use crate::hugging_face::cache::Hasher;
use crate::link::client::{Asked, Pulled};
use crate::link::frames::{FromClient, Plane, Refusal, SetupAsk, ToClient};
use crate::link::listener::TRANSFERS_IN_FLIGHT;
use crate::setup_models_tests::{ended, pick, post_pick, pull_of, setup_unpaired_of};
use crate::store::Store;

/// A rig with the listener serving pulls from the puller's cache, a setup
/// whose decoder (`org/split`, two parts) is picked and verified, and a box
/// enrolled for it. Answers the rig, the session, the setup, the box's
/// folder (whose `admin-con.toml` is the config) and the cache's folder.
async fn ready(
    fake_base: &str,
) -> Option<(
    crate::setup_tests::Rig,
    String,
    String,
    tempfile::TempDir,
    tempfile::TempDir,
)> {
    let cache = crate::test_dir::tempdir().unwrap();
    let rig = crate::setup_tests::rig_full_with(
        None,
        Some(cache.path().to_path_buf()),
        fake_base,
        Arc::new(crate::box_report::Kept),
    )
    .await?;
    rig.listener()
        .serve_models_from(rig.puller.cache().cloned());
    let (ada, setup) = setup_unpaired_of(&rig, "karl").await;
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let s = rig.store();
    crate::setup_place_tests::decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await)
        .await;
    let pull = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull).await, "verified");
    Some((rig, ada, setup, on_box, cache))
}

/// The decoder's files as the store holds them: each path in its snapshot,
/// its blob, its SHA-256 and its bytes.
async fn decoder_files(s: &Store, setup: &str) -> Vec<(String, String, String, u64)> {
    let pull = pull_of(s, setup, "decoder").await;
    let rows: Vec<(String, String, Option<String>, bool, i64)> = sqlx::query_as(
        "SELECT path, blob_id, sha256, lfs, size FROM model_pull_file WHERE pull_id = $1 \
         ORDER BY ordinal",
    )
    .bind(&pull)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(path, blob_id, sha256, lfs, size)| {
            let sha256 = sha256.expect("a verified file carries its SHA-256");
            let blob = if lfs { sha256.clone() } else { blob_id };
            (path, blob, sha256, size as u64)
        })
        .collect()
}

fn split() -> RepoId {
    RepoId::parse("org/split").unwrap()
}

/// **The decoder's part at `index` replaced**, in the console's cache and
/// in the store's row, by the `size` bytes `write` writes, hashed as they
/// are written, so no file is held in memory. Answers the part's path in
/// its snapshot and its new SHA-256, the blob's name.
async fn replace_part(
    rig: &crate::setup_tests::Rig,
    setup: &str,
    index: usize,
    size: u64,
    write: impl FnOnce(&mut std::fs::File, &mut Hasher),
) -> (String, String) {
    let cache = rig.puller.cache().unwrap();
    let staged = cache.root().join("part.staged");
    let sha256 = {
        let mut file = std::fs::File::create(&staged).unwrap();
        let mut hasher = Hasher::new(size, false);
        write(&mut file, &mut hasher);
        file.sync_all().unwrap();
        assert_eq!(file.metadata().unwrap().len(), size);
        hasher.finish().0
    };
    std::fs::rename(&staged, cache.blob(&split(), &sha256).unwrap()).unwrap();
    let s = rig.store();
    let pull = pull_of(s, setup, "decoder").await;
    let path = decoder_files(s, setup).await[index].0.clone();
    sqlx::query(
        "UPDATE model_pull_file SET size = $1, bytes_done = $1, sha256 = $2, lfs = true \
         WHERE pull_id = $3 AND path = $4",
    )
    .bind(size as i64)
    .bind(&sha256)
    .bind(&pull)
    .bind(&path)
    .execute(&s.pool)
    .await
    .unwrap();
    (path, sha256)
}

/// A pull ask on the box's link, answered.
async fn ask_pull(config: &Path, blob: &str, offset: u64) -> Pulled {
    let link = crate::link::box_commands::setup_link(config).unwrap();
    let ask = FromClient::Setup {
        agent: link.config().agent.clone(),
        plane: Plane::Admin,
        ask: SetupAsk::Pull {
            blob: blob.to_owned(),
            offset,
        },
    };
    link.pull_within(ask, Duration::from_secs(10)).await
}

fn refusal(pulled: Pulled) -> Refusal {
    match pulled {
        Pulled::Asked(Asked::Answer(ToClient::Refusal { reason })) => reason,
        Pulled::Serving(s) => panic!("served {} from {}", s.blob, s.offset),
        Pulled::Asked(_) => panic!("not answered with a refusal"),
    }
}

/// **The console serves a verified pick's blob from the offset asked**
/// (Spec 8.3): a pull from byte five answers `serving` naming the blob, its
/// bytes and the offset, then the cache file's bytes from the fifth to its
/// end, and the stream ends. A transfer cut after seven bytes ends the
/// stream there. **A file's bytes are never read as frames**: a part whose
/// bytes are frame lines, refusals among them, and a line cut off at its
/// end, reads back as those bytes, served whole, and no frame lands inside
/// them, since the bytes read are the file's to the last.
///
/// Perturbation: seek to the file's start whatever the offset, and the
/// bytes read are the file's first.
#[tokio::test]
async fn the_console_serves_a_verified_picks_blob_from_the_offset_asked() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let (_, blob, _, size) = decoder_files(s, &setup).await[0].clone();
    let whole = std::fs::read(rig.puller.cache().unwrap().blob(&split(), &blob).unwrap()).unwrap();
    assert_eq!(whole.len() as u64, size);

    let body = served(ask_pull(&config, &blob, 5).await, &blob, size, 5).await;
    assert_eq!(body, whole[5..], "the file from its fifth byte");

    rig.listener().cut_next_transfer_at(7);
    let body = served(ask_pull(&config, &blob, 0).await, &blob, size, 0).await;
    assert_eq!(body, whole[..7], "the cut ends the stream");
    assert_eq!(rig.listener().transfers_served(), 2);

    let mut framed = Vec::new();
    for _ in 0..64 {
        framed.extend(
            serde_json::to_vec(&ToClient::Refusal {
                reason: Refusal::Busy,
            })
            .unwrap(),
        );
        framed.push(b'\n');
    }
    framed.extend(br#"{"svc":"#);
    let bytes = framed.len() as u64;
    let written = framed.clone();
    let (_, sha256) = replace_part(&rig, &setup, 1, bytes, move |file, hasher| {
        use std::io::Write;
        hasher.update(&written);
        file.write_all(&written).unwrap();
    })
    .await;
    let body = served(ask_pull(&config, &sha256, 0).await, &sha256, bytes, 0).await;
    assert_eq!(body, framed, "frame lines cross as bytes");
}

/// The stream of a pull served, checked against what was asked, read to
/// its end.
async fn served(pulled: Pulled, blob: &str, bytes: u64, offset: u64) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let Pulled::Serving(mut serving) = pulled else {
        panic!("not served: {}", refusal(pulled));
    };
    assert_eq!(
        (serving.blob.as_str(), serving.bytes, serving.offset),
        (blob, bytes, offset)
    );
    let mut body = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let read = tokio::time::timeout(Duration::from_secs(10), serving.body.read(&mut buffer))
            .await
            .expect("the stream ends");
        match read {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&buffer[..n]),
        }
    }
    body
}

/// **At most four transfers run at once** (Spec 8.3), across every box,
/// since one box holds one setup connection at a time: with three of the
/// transfers' permits held, as three transfers in flight hold them, a pull
/// is served; with four held, a pull is refused `busy`; once they are let
/// go, a pull is served again.
///
/// Perturbation: allow eight transfers, and the pull beside four held is
/// served.
#[tokio::test]
async fn at_most_four_transfers_run_at_once() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let (_, blob, _, size) = decoder_files(rig.store(), &setup).await[0].clone();

    let three = rig.listener().hold_transfer_permits(3);
    served(ask_pull(&config, &blob, 0).await, &blob, size, 0).await;
    let four = rig.listener().hold_transfer_permits(1);
    assert_eq!(refusal(ask_pull(&config, &blob, 0).await), Refusal::Busy);
    drop((three, four));
    served(ask_pull(&config, &blob, 0).await, &blob, size, 0).await;
}

/// `size` zero bytes, a MiB at a time.
fn zeros(size: u64) -> impl FnOnce(&mut std::fs::File, &mut Hasher) {
    move |file, hasher| {
        use std::io::Write;
        let chunk = vec![0u8; 1 << 20];
        let mut left = size;
        while left > 0 {
            let n = left.min(chunk.len() as u64) as usize;
            hasher.update(&chunk[..n]);
            file.write_all(&chunk[..n]).unwrap();
            left -= n as u64;
        }
    }
}

/// A transfer of a 32 MiB part the box does not read, so the console's
/// writer waits on the socket with its permit held. Answers the rig, the
/// box's and the cache's folders, and the box's open stream.
async fn transfer_in_flight(
    base: &str,
) -> Option<(
    crate::setup_tests::Rig,
    [tempfile::TempDir; 2],
    crate::link::client::Serving,
)> {
    let (rig, _ada, setup, on_box, cache) = ready(base).await?;
    let config = on_box.path().join("admin-con.toml");
    let size = 32u64 << 20;
    let (_, blob) = replace_part(&rig, &setup, 0, size, zeros(size)).await;
    let Pulled::Serving(serving) = ask_pull(&config, &blob, 0).await else {
        panic!("the large part was not served");
    };
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT - 1);
    Some((rig, [on_box, cache], serving))
}

/// **A halt ends a transfer in flight** (Spec 8.3): with a box holding a
/// transfer open and reading nothing, the listener's orderly stop returns
/// well within its grace and short of the silence bound, the transfer's
/// permit free when it does, so no transfer streams on past the claim.
///
/// Perturbation: wait for the writer whatever the halt, and the stop waits
/// for the writer's silence bound.
#[tokio::test]
async fn a_halt_ends_a_transfer_in_flight_and_lets_its_permit_go() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let started = std::time::Instant::now();
    rig.listener().stop().await;
    let took = started.elapsed();
    assert!(took < Duration::from_secs(2), "the stop took {took:?}");
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT);
    drop(serving);
}

/// **A connection aborted takes its writer with it** (Spec 8.3): with a
/// box holding a transfer open and reading nothing, the listener's abort of
/// every connection task, with no halt signalled, frees the transfer's
/// permit within a second, far short of the writer's silence bound.
///
/// Perturbation: let the writer's handle go without aborting it, and the
/// permit is held until the writer's write meets the silence bound.
#[tokio::test]
async fn an_aborted_connection_takes_its_transfer_with_it() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    rig.listener().stop_now();
    let until = std::time::Instant::now() + Duration::from_secs(1);
    while rig.listener().transfers_free() < TRANSFERS_IN_FLIGHT {
        assert!(
            std::time::Instant::now() < until,
            "the transfer's permit is still held a second after the abort"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(serving);
}

/// **What the console refuses** (Spec 8.3): a blob no pick of the
/// linked setup names, the dropped adapter's among them, whose file stays in
/// the cache, is refused `not_picked`; a blob of a pick whose pull is not
/// verified is refused `not_verified`; another box's
/// credential, linked to a setup of its own, is refused `not_picked` for
/// this setup's blob; an offset past the file and a blob out of its shape
/// are refused `malformed`. A link at a blob's name, a cache file short of
/// the row's bytes and a console serving no cache are each refused
/// `cache_fault`, and a lookup held past the setup's one deadline
/// `store_unavailable`. No refusal serves a byte.
///
/// Perturbations: drop the check against the linked setup's picks, and the
/// other box is served; drop the check of the pull's state, and the
/// unverified blob is served; open the cache file following a link, and
/// the link's target is served; drop the length check, and the short file
/// is served; drop the deadline, and the box's ask meets its own bound
/// unanswered.
#[tokio::test]
async fn the_console_refuses_a_blob_outside_the_picks_unverified_or_to_another_box() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let want = decoder_files(s, &setup).await;
    let (_, blob, _, size) = want[0].clone();

    // The adapter picked, verified and dropped: its blob stays in the cache.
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
    let adapter_pull = pull_of(s, &setup, "adapter").await;
    assert_eq!(ended(s, &adapter_pull).await, "verified");
    let adapter_blob: String = sqlx::query_scalar(
        "SELECT CASE WHEN lfs THEN sha256 ELSE blob_id END FROM model_pull_file WHERE pull_id = $1",
    )
    .bind(&adapter_pull)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "models/drop",
        &[("version", &version_of(s, &setup).await)],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        refusal(ask_pull(&config, &adapter_blob, 0).await),
        Refusal::NotPicked
    );

    // Another box, enrolled for a setup of its own with no pick.
    let (_, _, other_setup) = crate::setup_tests::begin(s, &ada, "otto").await;
    let other_setup = other_setup.unwrap();
    let other_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box_as(
        &rig,
        &ada,
        &other_setup,
        other_box.path(),
        "box-b",
        None,
        "otto",
    )
    .await;
    let other_config = other_box.path().join("admin-con.toml");
    assert_eq!(
        refusal(ask_pull(&other_config, &blob, 0).await),
        Refusal::NotPicked
    );

    // Out of shape.
    assert_eq!(
        refusal(ask_pull(&config, &blob, size + 1).await),
        Refusal::Malformed
    );
    assert_eq!(
        refusal(ask_pull(&config, "../../etc", 0).await),
        Refusal::Malformed
    );

    // The second part's cache file a link to its bytes, then one byte
    // short of them.
    let (_, other_blob, _, _) = want[1].clone();
    let at = rig
        .puller
        .cache()
        .unwrap()
        .blob(&split(), &other_blob)
        .unwrap();
    let aside = at.with_extension("aside");
    std::fs::rename(&at, &aside).unwrap();
    std::os::unix::fs::symlink(&aside, &at).unwrap();
    assert_eq!(
        refusal(ask_pull(&config, &other_blob, 0).await),
        Refusal::CacheFault,
        "a link at the blob's name"
    );
    std::fs::remove_file(&at).unwrap();
    let whole = std::fs::read(&aside).unwrap();
    std::fs::write(&at, &whole[..whole.len() - 1]).unwrap();
    assert_eq!(
        refusal(ask_pull(&config, &other_blob, 0).await),
        Refusal::CacheFault,
        "a file short of the row's bytes"
    );
    std::fs::rename(&aside, &at).unwrap();

    // The store's answer held past the setup's one deadline.
    rig.listener()
        .set_setup_answer_bound(Duration::from_millis(300));
    rig.listener().stall_next_setup_ask();
    assert_eq!(
        refusal(ask_pull(&config, &blob, 0).await),
        Refusal::StoreUnavailable
    );
    rig.listener().set_setup_answer_bound(Duration::from_secs(
        crate::link::listener::SETUP_ANSWER_SECS,
    ));

    // A console serving no cache refuses by name.
    rig.listener().serve_models_from(None);
    assert_eq!(
        refusal(ask_pull(&config, &blob, 0).await),
        Refusal::CacheFault
    );
    rig.listener()
        .serve_models_from(rig.puller.cache().cloned());

    // The pick's pull no longer verified.
    let pull = pull_of(s, &setup, "decoder").await;
    sqlx::query("UPDATE model_pull SET state = 'running', finished_at = NULL WHERE pull_id = $1")
        .bind(&pull)
        .execute(&s.pool)
        .await
        .unwrap();
    assert_eq!(
        refusal(ask_pull(&config, &blob, 0).await),
        Refusal::NotVerified
    );
    assert_eq!(rig.listener().transfers_served(), 0);
}
