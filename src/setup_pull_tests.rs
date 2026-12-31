//! conforms: web-the-console-serves-only-a-verified-blob-of-the-linked-setups-picks
//! conforms: web-the-box-takes-only-the-picks-files-from-the-console-and-renames-each-only-on-its-sha256
//!
//! **A pull end to end** (Spec 8.3): a box enrolled against the real
//! listener asks the console for the picks' files, which the real puller
//! filled from a fake Hugging Face into the console's cache, through the
//! real store, and `admin-con setup pull` lays them into a temporary
//! directory.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;

use crate::enrollment_tests::{Enrolling, enrolled_on_box, enrolled_on_box_as, version_of};
use crate::hugging_face::RepoId;
use crate::hugging_face::cache::Hasher;
use crate::link::box_line::{Printer, Status};
use crate::link::client::{Asked, Pulled};
use crate::link::frames::{FromClient, Plane, Refusal, SetupAsk, ToClient};
use crate::link::listener::TRANSFERS_IN_FLIGHT;
use crate::link::setup_pull::{Pace, setup_pull_paced};
use crate::setup_models_tests::{ended, pick, post_pick, pull_of, setup_unpaired_of};
use crate::store::Store;
use crate::test_hold::{CEILING, eventually};

/// The test's pace: the real bounds on an answer and a stall, and a short
/// backoff, so a retried cut costs milliseconds.
pub(crate) const PACE: Pace = Pace {
    ask: Duration::from_secs(10),
    stall: Duration::from_secs(10),
    backoff: Duration::from_millis(10),
    setbacks: 6,
    busy_pause: Duration::from_millis(10),
    busy_limit: Duration::from_secs(10),
};

/// A rig with the listener serving pulls from the puller's cache, a setup
/// whose decoder (`org/split`, two parts) is picked and verified, and a box
/// enrolled for it. Answers the rig, the session, the setup, the box's
/// folder (whose `admin-con.toml` is the config) and the cache's folder.
pub(crate) async fn ready(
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

/// The command's lines, each parsed, and its standard error.
fn lines_of(p: Printer<Vec<u8>, Vec<u8>>) -> (Vec<serde_json::Value>, String) {
    let (out, err) = p.into_inner();
    let out = String::from_utf8(out).unwrap();
    let lines = out
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (lines, String::from_utf8(err).unwrap())
}

/// `setup pull` into `into`, at the test's pace.
async fn pull_into(config: &Path, into: &Path) -> (Status, Vec<serde_json::Value>, String) {
    pull_into_paced(config, into, PACE).await
}

/// `setup pull` into `into`, at `pace`.
async fn pull_into_paced(
    config: &Path,
    into: &Path,
    pace: Pace,
) -> (Status, Vec<serde_json::Value>, String) {
    let mut p = Printer::new("test", Vec::new(), Vec::new());
    let status = setup_pull_paced(
        &mut p,
        config,
        &crate::link::client::Trust::invoking(),
        into,
        pace,
    )
    .await;
    let (lines, err) = lines_of(p);
    (status, lines, err)
}

/// The `file` lines, by path.
fn files(lines: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    lines.iter().filter(|l| l["event"] == "file").collect()
}

/// The decoder's files as the store holds them: each path in its snapshot,
/// its blob, its SHA-256 and its bytes.
pub(crate) async fn decoder_files(s: &Store, setup: &str) -> Vec<(String, String, String, u64)> {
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

pub(crate) fn split() -> RepoId {
    RepoId::parse("org/split").unwrap()
}

/// **The decoder's part at `index` replaced**, in the console's cache and
/// in the store's row, by the `size` bytes `write` writes, hashed as they
/// are written, so no file is held in memory. Answers the part's path in
/// its snapshot and its new SHA-256, the blob's name.
pub(crate) async fn replace_part(
    rig: &crate::setup_tests::Rig,
    setup: &str,
    index: usize,
    size: u64,
    write: impl FnOnce(&mut std::fs::File, &mut Hasher),
) -> (String, String) {
    let cache = rig.puller.cache();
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

/// The commit `org/split` resolves to in the fake.
pub(crate) async fn decoder_commit(s: &Store, setup: &str) -> String {
    sqlx::query_scalar(
        "SELECT commit_id FROM agent_setup_model WHERE setup_id = $1 AND role = 'decoder'",
    )
    .bind(setup)
    .fetch_one(&s.pool)
    .await
    .unwrap()
}

/// A file's bytes read through its snapshot path under `root`, the link
/// followed.
pub(crate) fn through_snapshot(root: &Path, commit: &str, path: &str) -> Vec<u8> {
    std::fs::read(root.join(format!("models--org--split/snapshots/{commit}/{path}"))).unwrap()
}

pub(crate) fn blob_at(root: &Path, blob: &str) -> PathBuf {
    root.join(format!("models--org--split/blobs/{blob}"))
}

/// A pull ask on the box's link, answered.
async fn ask_pull(config: &Path, blob: &str, offset: u64) -> Pulled {
    let link =
        crate::link::box_commands::setup_link(config, &crate::link::client::Trust::invoking())
            .unwrap();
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

pub(crate) fn refusal(pulled: Pulled) -> Refusal {
    match pulled {
        Pulled::Asked(Asked::Answer(ToClient::Refusal { reason })) => reason,
        Pulled::Serving(s) => panic!("served {} from {}", s.blob, s.offset),
        Pulled::Asked(_) => panic!("not answered with a refusal"),
    }
}

/// **Ask until an ask has got as far as `reached` says**, each refused
/// `store_unavailable` at the setup's deadline. That deadline covers the
/// row's lock and the store's approval too, so on a slow machine an ask can
/// be refused before it comes to the place a test keeps: it is asked again,
/// and no deadline decides whether the place was reached.
async fn refused_past(config: &Path, blob: &str, place: &str, reached: impl Fn() -> bool) {
    let until = tokio::time::Instant::now() + CEILING;
    loop {
        assert_eq!(
            refusal(ask_pull(config, blob, 0).await),
            Refusal::StoreUnavailable,
            "{place}"
        );
        if reached() {
            return;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "{place}: no ask came to it within {CEILING:?}"
        );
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
    let whole = std::fs::read(rig.puller.cache().blob(&split(), &blob).unwrap()).unwrap();
    assert_eq!(whole.len() as u64, size);

    let body = served(ask_pull(&config, &blob, 5).await, &blob, size, 5).await;
    assert_eq!(body, whole[5..], "the file from its fifth byte");

    rig.listener().cut_next_transfer_at(7);
    let body = served_cut(ask_pull(&config, &blob, 0).await, &blob, size, 7).await;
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
pub(crate) async fn served(pulled: Pulled, blob: &str, bytes: u64, offset: u64) -> Vec<u8> {
    read_served(pulled, blob, bytes, offset, false).await
}

/// **A transfer the console cuts**: its stream may end in an error, since
/// the cut drops the connection, and it holds exactly `cut` bytes.
async fn served_cut(pulled: Pulled, blob: &str, bytes: u64, cut: usize) -> Vec<u8> {
    let body = read_served(pulled, blob, bytes, 0, true).await;
    assert_eq!(body.len(), cut, "the cut's length");
    body
}

/// A served stream read to its end: a clean end of the stream, or where
/// `cut`, an error too (#258's review: an error is never taken for the end
/// of a whole transfer).
async fn read_served(pulled: Pulled, blob: &str, bytes: u64, offset: u64, cut: bool) -> Vec<u8> {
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
            Ok(0) => break,
            Err(_) if cut => break,
            Err(e) => panic!("the stream failed after {} bytes: {e}", body.len()),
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
pub(crate) fn zeros(size: u64) -> impl FnOnce(&mut std::fs::File, &mut Hasher) {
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
/// writer waits on the socket with its permit held, under a transfer bound
/// ten times the test's ceiling. Answers the rig, the box's and the cache's
/// folders, and the box's open stream.
async fn transfer_in_flight(
    base: &str,
) -> Option<(
    crate::setup_tests::Rig,
    [tempfile::TempDir; 2],
    crate::link::client::Serving,
)> {
    let (rig, _ada, setup, on_box, cache) = ready(base).await?;
    let config = on_box.path().join("admin-con.toml");
    // **The transfer's bound past the test's ceiling** (#258's fourth
    // review), so the writer's silence never frees the permit a test
    // watches another path free, and no elapsed time decides which did.
    rig.listener().set_transfer_bound(10 * CEILING);
    let size = 32u64 << 20;
    let (_, blob) = replace_part(&rig, &setup, 0, size, zeros(size)).await;
    let Pulled::Serving(serving) = ask_pull(&config, &blob, 0).await else {
        panic!("the large part was not served");
    };
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT - 1);
    Some((rig, [on_box, cache], serving))
}

/// **A halt ends a transfer in flight** (Spec 8.3): with a box holding a
/// transfer open and reading nothing, under a transfer bound past the
/// test's ceiling, the listener's orderly stop returns within the ceiling,
/// the transfer's permit free when it does, so no transfer streams on past
/// the claim.
///
/// Perturbation: wait for the writer whatever the halt, and the stop waits
/// for the writer's bound, past the ceiling.
#[tokio::test]
async fn a_halt_ends_a_transfer_in_flight_and_lets_its_permit_go() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    tokio::time::timeout(CEILING, rig.listener().stop())
        .await
        .expect("the stop waited on the transfer's writer");
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT);
    drop(serving);
}

/// **A connection aborted takes its writer with it** (Spec 8.3): with a
/// box holding a transfer open and reading nothing, under a transfer bound
/// past the test's ceiling, the listener's abort of every connection task,
/// with no halt signalled, frees the transfer's permit.
///
/// Perturbation: let the writer's handle go without aborting it, and the
/// permit is held past the ceiling.
#[tokio::test]
async fn an_aborted_connection_takes_its_transfer_with_it() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    rig.listener().stop_now();
    eventually("the transfer's permit free after the abort", || {
        rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT
    })
    .await;
    drop(serving);
}

/// **A revoke ends a transfer in flight** (Spec 8.3; #258's review): with
/// a box holding a transfer open and reading nothing, under a transfer
/// bound past the test's ceiling, its permit is held while the credential
/// is live, and revoking the admin credential it runs on frees the permit,
/// as the revoke closes a live connection.
///
/// Perturbation: signal no setup connection from `close_fingerprint`, and
/// the permit is held past the ceiling.
#[tokio::test]
async fn a_revoke_ends_a_transfer_in_flight_and_lets_its_permit_go() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let config = std::fs::read_to_string(dirs[0].path().join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    let agent = config["agent_id"].as_str().unwrap().to_owned();
    let s = rig.store();
    assert_eq!(
        rig.listener().transfers_free(),
        TRANSFERS_IN_FLIGHT - 1,
        "the transfer streams on while its credential is live"
    );
    let revoked = crate::link::verbs::revoke(s, &agent, Plane::Admin, None).await;
    assert!(revoked.ok, "{}", revoked.value);
    eventually(
        "the transfer's permit free after its credential's revoke",
        || rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT,
    )
    .await;
    drop(serving);
}

/// **A revoke whose notification was lost ends a transfer at the sweep**
/// (Spec 8.3; the Planner's note of 2026-11-29 on child 8): with a box
/// holding a transfer open and reading nothing, under a transfer bound past
/// the test's ceiling, its admin credential revoked behind the listener's
/// back, no notification raised, the sweep frees the permit.
///
/// Perturbation: sweep the live connections alone, and the permit is held
/// past the ceiling.
#[tokio::test]
async fn a_lost_revoke_ends_a_transfer_at_the_sweep() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let config = std::fs::read_to_string(dirs[0].path().join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    let agent = config["agent_id"].as_str().unwrap().to_owned();
    let s = rig.store();
    sqlx::query(
        "UPDATE agent SET admin_state = 'revoked', admin_state_at = now() WHERE agent_id = $1",
    )
    .bind(&agent)
    .execute(&s.pool)
    .await
    .unwrap();
    rig.listener().sweep_revoked().await;
    eventually("the transfer's permit free after the sweep", || {
        rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT
    })
    .await;
    drop(serving);
}

/// **What the console refuses** (Spec 8.3): a blob no pick of the
/// linked setup names, the dropped adapter's among them, whose file stays in
/// the cache, is refused `not_picked`; a blob of a pick whose pull is not
/// verified is refused `not_verified`; another box's
/// credential, linked to a setup of its own, is refused `not_picked` for
/// this setup's blob; an offset past the file and a blob out of its shape
/// are refused `malformed`. A link at a blob's name and a cache file short
/// of the row's bytes are each refused `cache_fault`, and a lookup or a cache open held past the setup's one
/// deadline `store_unavailable`, the open's claim gone at the bound. No
/// refusal serves a byte.
///
/// Perturbations: drop the check against the linked setup's picks, and the
/// other box is served; drop the check of the pull's state, and the
/// unverified blob is served; open the cache file following a link, and
/// the link's target is served; drop the length check, and the short file
/// is served; drop the deadline, and the box's ask meets its own bound
/// unanswered; drop the open's bound, and the stalled open is served.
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
    let at = rig.puller.cache().blob(&split(), &other_blob).unwrap();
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
    let stalls = rig.listener().setup_stalls();
    let before = stalls.arrived();
    rig.listener().stall_next_setup_ask();
    refused_past(&config, &blob, "the store's answer", || {
        stalls.arrived() > before
    })
    .await;
    // The cache open held past the same deadline (#258's review): refused
    // `store_unavailable` at the bound, and the claim is gone with it, so
    // the next ask below is answered by its own refusal while the stalled
    // thread still runs, not `already_connected`.
    let opens = rig.listener().open_hold();
    let before = opens.arrived();
    opens.keep(1);
    refused_past(&config, &blob, "the cache's open", || {
        rig.listener().opens_free() < TRANSFERS_IN_FLIGHT || opens.arrived() > before
    })
    .await;
    opens.arrival(before + 1).await;
    rig.listener().set_setup_answer_bound(Duration::from_secs(
        crate::link::listener::SETUP_ANSWER_SECS,
    ));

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
    opens.open();
}

/// **E6: a pull fills the directory, with no adapter and with one, and a
/// run with every file standing sends nothing** (Spec 8.3). With the
/// decoder picked alone, its two parts land under `--into` in Hugging
/// Face's layout, each snapshot path a link to its blob holding the cache's
/// bytes, one `file` line each with its size, its bytes sent, its SHA-256
/// and `pulled`, then `pulled` for the whole, exit 0. Once an adapter is
/// picked, the next run finds the decoder's parts `present`, sending
/// nothing for them, and pulls the adapter's file alone. A third run reads
/// every line `present` and the console serves no transfer.
///
/// Perturbation: skip the found blob's check (fetch every blob), and the
/// second run's decoder lines read `pulled` and the console serves their
/// transfers again.
#[tokio::test]
async fn a_pull_fills_the_directory_with_no_adapter_and_with_one() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let into = crate::test_dir::tempdir().unwrap();

    // The decoder alone.
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let decoder = picked_files(s, &setup).await;
    assert_eq!(decoder.len(), 2, "the split model's two parts");
    laid(&lines, &decoder, cache.path(), into.path(), |_| "pulled");
    let last = lines.last().unwrap();
    assert_eq!(last["event"], "pulled", "{last}");
    assert_eq!(last["files"], 2, "{last}");
    assert_eq!(last["pulled"], 2, "{last}");
    assert_eq!(rig.listener().transfers_served(), 2);

    // The adapter picked: its file pulled, the decoder's found.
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
    assert_eq!(
        ended(s, &pull_of(s, &setup, "adapter").await).await,
        "verified"
    );
    let both = picked_files(s, &setup).await;
    assert_eq!(both.len(), 3);
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    laid(&lines, &both, cache.path(), into.path(), |path| {
        if path.starts_with("models--org--adapter/") {
            "pulled"
        } else {
            "present"
        }
    });
    let last = lines.last().unwrap();
    assert_eq!(
        (&last["present"], &last["pulled"]),
        (&2.into(), &1.into()),
        "{last}"
    );
    assert_eq!(
        rig.listener().transfers_served(),
        3,
        "the adapter's file alone"
    );

    // Every file standing: nothing is sent.
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    laid(&lines, &both, cache.path(), into.path(), |_| "present");
    assert_eq!(lines.last().unwrap()["present"], 3);
    assert_eq!(
        rig.listener().transfers_served(),
        3,
        "nothing is sent again"
    );
}

/// **A second pull over a laid tree changes nothing under it** (Spec 8.3,
/// the pull's duty; WeaverAgent #750's section 4 step 2): from the pull's
/// end to the first load nothing along a path the model's check resolves
/// is changed, so a second `setup pull` into the same place, every file
/// `present`, leaves every entry's inode, change time, mode and link target
/// as the first left them, the snapshot links among them.
///
/// Perturbation (measured 2026-12-10): rewrite a link that already names
/// its target, as `link_at` did before this act, and each snapshot link's
/// inode and change time move.
#[tokio::test]
async fn a_second_pull_over_a_laid_tree_changes_nothing_under_it() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let decoder = picked_files(s, &setup).await;
    laid(&lines, &decoder, cache.path(), into.path(), |_| "pulled");
    let before = stood(into.path());
    assert!(
        before.values().filter(|e| e.4.is_some()).count() >= decoder.len(),
        "a link per file: {before:?}"
    );

    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    laid(&lines, &decoder, cache.path(), into.path(), |_| "present");
    assert_eq!(
        stood(into.path()),
        before,
        "the second pull wrote under the place"
    );
}

/// **A pull short of room writes nothing** (Spec 8.3): with the decoder's
/// first part's row claiming a PiB, the need passes the free space under
/// `--into`, and the command exits `fault` naming both, with no `file`
/// line, no partial written and no file asked of the console.
///
/// Perturbation: drop the space check, and the command goes on to ask the
/// console for the file, which refuses it `cache_fault`.
#[tokio::test]
async fn a_pull_short_of_room_writes_nothing() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let path = decoder_files(s, &setup).await[0].0.clone();
    sqlx::query(
        "UPDATE model_pull_file SET size = $1, bytes_done = $1 \
         WHERE pull_id = $2 AND path = $3",
    )
    .bind(1i64 << 50)
    .bind(pull_of(s, &setup, "decoder").await)
    .bind(&path)
    .execute(&s.pool)
    .await
    .unwrap();
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(err.contains("bytes free and the pull has"), "{err}");
    assert!(files(&lines).is_empty(), "{lines:?}");
    let written: Vec<_> = walk(into.path())
        .into_iter()
        .filter(|p| p.is_file())
        .collect();
    assert!(written.is_empty(), "{written:?}");
    assert_eq!(rig.listener().transfers_served(), 0);
}

/// **A file at a snapshot's place is left, and the pull refuses before
/// any byte** (Spec 8.3): a regular file standing where the decoder's
/// first part's link goes, as an operator's copy by hand would, ends the
/// command `fault` naming the place, with no `file` line and no file asked,
/// and the file stands with its bytes. A link standing there, here one
/// that leads nowhere, is the box's to replace: the next run lays the
/// parts and the place reads the part's bytes through its new link.
///
/// Perturbation: take any place as free, and the first run renames the
/// link over the operator's file and exits 0.
#[tokio::test]
async fn a_file_at_a_snapshots_place_is_left_and_refused() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let commit = decoder_commit(s, &setup).await;
    let (path, blob, _, _) = decoder_files(s, &setup).await[0].clone();
    let into = crate::test_dir::tempdir().unwrap();
    let place = into
        .path()
        .join(format!("models--org--split/snapshots/{commit}/{path}"));
    std::fs::create_dir_all(place.parent().unwrap()).unwrap();
    std::fs::write(&place, b"an operator's copy").unwrap();

    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(
        err.contains(&format!("{} stands and is not a link", place.display())),
        "{err}"
    );
    assert!(files(&lines).is_empty(), "{lines:?}");
    assert_eq!(std::fs::read(&place).unwrap(), b"an operator's copy");
    assert!(!std::fs::symlink_metadata(&place).unwrap().is_symlink());
    assert_eq!(rig.listener().transfers_served(), 0);

    std::fs::remove_file(&place).unwrap();
    std::os::unix::fs::symlink("nowhere", &place).unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert_eq!(
        through_snapshot(into.path(), &commit, &path),
        std::fs::read(blob_at(into.path(), &blob)).unwrap()
    );
}

/// **What stands under `root`, read without following a link**: for every
/// entry, `root` itself included, its inode, its change time to the
/// nanosecond, its mode, and a link's target. Two readings that agree say
/// nothing along any path under `root` was written, replaced or retargeted
/// between them (Spec 8.3, the pull's duty).
pub(crate) fn stood(
    root: &Path,
) -> std::collections::BTreeMap<PathBuf, (u64, i64, i64, u32, Option<PathBuf>)> {
    use std::os::unix::fs::MetadataExt;
    let mut out = std::collections::BTreeMap::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(path) = pending.pop() {
        let meta = std::fs::symlink_metadata(&path).unwrap();
        let target = meta
            .file_type()
            .is_symlink()
            .then(|| std::fs::read_link(&path).unwrap());
        if meta.is_dir() {
            for entry in std::fs::read_dir(&path).unwrap() {
                pending.push(entry.unwrap().path());
            }
        }
        out.insert(
            path.strip_prefix(root).unwrap().to_path_buf(),
            (
                meta.ino(),
                meta.ctime(),
                meta.ctime_nsec(),
                meta.mode(),
                target,
            ),
        );
    }
    out
}

/// Every path under `root`.
fn walk(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(root).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(walk(&path));
        }
        found.push(path);
    }
    found
}

/// Every file of the setup's picks as the store holds it: its path in its
/// snapshot, its SHA-256 and its bytes.
async fn picked_files(s: &Store, setup: &str) -> Vec<(String, String, u64)> {
    let rows: Vec<(String, Option<String>, i64)> = sqlx::query_as(
        "SELECT f.path, f.sha256, f.size FROM agent_setup_model m \
         JOIN model_pull_file f ON f.pull_id = m.pull_id WHERE m.setup_id = $1",
    )
    .bind(setup)
    .fetch_all(&s.pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(path, sha256, size)| (path, sha256.unwrap(), size as u64))
        .collect()
}

/// **Each picked file laid**: one `file` line per file, its result the
/// one `result` names for its path under `--into`, its size and SHA-256 the
/// store's, all its bytes sent where it was pulled and none where present,
/// and its bytes under `into` the cache's.
fn laid(
    lines: &[serde_json::Value],
    picked: &[(String, String, u64)],
    cache: &Path,
    into: &Path,
    result: impl Fn(&str) -> &'static str,
) {
    let file_lines = files(lines);
    assert_eq!(file_lines.len(), picked.len(), "{lines:?}");
    for (path, sha256, size) in picked {
        let line = file_lines
            .iter()
            .find(|l| l["path"].as_str().unwrap().ends_with(&format!("/{path}")))
            .unwrap_or_else(|| panic!("a line for {path}: {lines:?}"));
        let at = line["path"].as_str().unwrap();
        let want = result(at);
        assert_eq!(line["result"], want, "{line}");
        assert_eq!(line["size"], *size, "{line}");
        assert_eq!(
            line["sent"],
            if want == "pulled" { *size } else { 0 },
            "{line}"
        );
        assert_eq!(line["sha256"], sha256.as_str(), "{line}");
        // **A link, to the blob the cache's own link names** (#258's
        // review): a copy of the right bytes is not the layout.
        let target =
            std::fs::read_link(into.join(at)).unwrap_or_else(|e| panic!("{at} is not a link: {e}"));
        assert!(target.is_relative(), "{at} -> {}", target.display());
        assert_eq!(
            target,
            std::fs::read_link(cache.join(at)).unwrap(),
            "{at}'s link"
        );
        assert_eq!(
            std::fs::read(into.join(at)).unwrap(),
            std::fs::read(cache.join(at)).unwrap(),
            "{at} holds the cache's bytes"
        );
    }
}

/// **E7: a cut transfer resumes, and a wrong byte is never placed** (Spec
/// 8.3). A transfer the console cuts after seven bytes is retried from
/// the bytes written, and its file's line counts each byte once. A partial
/// left by an earlier run is resumed from its length. A byte flipped in the
/// console's cache file fails the digest: the file's line reads `mismatch`,
/// no blob and no partial stand, and the command exits `fault`.
///
/// Perturbation: retry from zero, and the cut file's line counts its first
/// seven bytes twice and the partial's resumed file sends its whole; rename
/// on the length alone, and the flipped blob stands.
#[tokio::test]
async fn a_cut_transfer_resumes_and_a_wrong_byte_is_never_placed() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let want = decoder_files(s, &setup).await;
    let commit = decoder_commit(s, &setup).await;

    // The console cuts the first transfer after seven bytes.
    let into = crate::test_dir::tempdir().unwrap();
    rig.listener().cut_next_transfer_at(7);
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    // Each line is matched to its file by path: the pull takes its files in
    // the order the box's side sorts them, not the store's ordinal.
    let lines_of = files(&lines);
    assert_eq!(lines_of.len(), want.len(), "{lines:?}");
    for (path, _, _, size) in &want {
        let line = lines_of
            .iter()
            .find(|l| {
                l["path"]
                    .as_str()
                    .is_some_and(|p| p.ends_with(&format!("/{path}")))
            })
            .unwrap_or_else(|| panic!("no line names {path}: {lines:?}"));
        assert_eq!(line["sent"], *size, "each byte counted once: {line}");
    }
    assert_eq!(
        rig.listener().transfers_served(),
        want.len() + 1,
        "the cut file was asked again"
    );
    for (path, ..) in &want {
        assert_eq!(
            through_snapshot(into.path(), &commit, path),
            through_snapshot(cache.path(), &commit, path)
        );
    }

    // A partial an earlier run left is resumed from its length.
    let into = crate::test_dir::tempdir().unwrap();
    let (path, blob, _, size) = want[0].clone();
    let whole = through_snapshot(cache.path(), &commit, &path);
    let held = (size / 2) as usize;
    std::fs::create_dir_all(into.path().join("models--org--split/blobs")).unwrap();
    std::fs::write(
        into.path()
            .join(format!("models--org--split/blobs/{blob}.incomplete")),
        &whole[..held],
    )
    .unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let line = files(&lines)
        .into_iter()
        .find(|l| l["path"].as_str().unwrap().ends_with(&format!("/{path}")))
        .unwrap();
    assert_eq!(
        line["sent"],
        size - held as u64,
        "resumed from {held}: {line}"
    );
    assert_eq!(through_snapshot(into.path(), &commit, &path), whole);

    // A byte flipped in the console's cache file.
    let into = crate::test_dir::tempdir().unwrap();
    let in_cache = rig.puller.cache().blob(&split(), &blob).unwrap();
    let mut flipped = std::fs::read(&in_cache).unwrap();
    let at = flipped.len() - 1;
    flipped[at] ^= 0xff;
    std::fs::write(&in_cache, &flipped).unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    let line = files(&lines)
        .into_iter()
        .find(|l| l["path"].as_str().unwrap().ends_with(&format!("/{path}")))
        .unwrap();
    assert_eq!(line["result"], "mismatch", "{line}");
    assert!(
        !blob_at(into.path(), &blob).exists(),
        "no blob is renamed into place"
    );
    assert!(
        !into
            .path()
            .join(format!("models--org--split/blobs/{blob}.incomplete"))
            .exists(),
        "the partial is removed"
    );
    assert!(err.contains("do not hash to describe's SHA-256"), "{err}");
    assert_eq!(lines.last().unwrap()["event"], "fault");
}

/// **A pull of a pick not verified is refused before any byte** (Spec
/// 8.3): `setup pull` reads `not_verified` from `describe`, writes no
/// `file` line and nothing under `--into`, asks the console for no file,
/// and exits `refused` (4) naming the reason.
///
/// Perturbation: pass over the pick's state in the plan, and the command
/// goes on to ask the console for the first file, which refuses it
/// `not_verified`, its `file` line written.
#[tokio::test]
async fn a_pull_of_a_pick_not_verified_is_refused_before_any_byte() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    // The pick's pull no longer verified.
    let pull = pull_of(s, &setup, "decoder").await;
    sqlx::query("UPDATE model_pull SET state = 'running', finished_at = NULL WHERE pull_id = $1")
        .bind(&pull)
        .execute(&s.pool)
        .await
        .unwrap();
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Refused, "{lines:?} {err}");
    assert_eq!(lines.last().unwrap()["reason"], "not_verified");
    assert!(files(&lines).is_empty(), "{lines:?}");
    assert_eq!(
        std::fs::read_dir(into.path()).unwrap().count(),
        0,
        "nothing written"
    );
    assert_eq!(rig.listener().transfers_served(), 0);
}

/// **E9: a large part streams whole, with no adapter and with one, and its
/// throughput is measured** (Spec 8.3). The decoder's first part is
/// replaced, in the store and in the console's cache, by `WWT_PULL_MIB` MiB
/// (64 by default) of pseudo-random bytes, written and hashed a MiB at a
/// time. `setup pull` lays it whole under its SHA-256 with the other part,
/// a line each and `pulled` for the whole, the console serving it from the
/// cache file as it reads it. Once an adapter is picked, a second run finds
/// the decoder's parts `present` and pulls the adapter's file alone. The
/// run prints its time and throughput: this machine's loopback, through
/// TLS, the console and the box in one process, not an appliance's.
///
/// The built binary is not run here: a connector's config and key must be
/// root's, and a test makes none. The usage test in
/// `tests/box_commands_usage.rs` runs the built binary on the command's
/// form.
#[tokio::test]
async fn a_large_part_streams_whole_with_no_adapter_and_with_one() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let s = rig.store();
    let config = on_box.path().join("admin-con.toml");
    let mib: u64 = std::env::var("WWT_PULL_MIB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(64);
    let size = mib << 20;
    let (path, sha256) = replace_part(&rig, &setup, 0, size, pseudo_random(mib)).await;
    let into = crate::test_dir::tempdir().unwrap();

    // The decoder alone, its first part large.
    let started = std::time::Instant::now();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    let took = started.elapsed();
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let line = files(&lines)
        .into_iter()
        .find(|l| l["path"].as_str().unwrap().ends_with(&format!("/{path}")))
        .unwrap_or_else(|| panic!("a line for {path}: {lines:?}"));
    assert_eq!(line["result"], "pulled", "{line}");
    assert_eq!(line["sent"], size, "{line}");
    assert_eq!(line["sha256"], sha256.as_str(), "{line}");
    assert_eq!(files(&lines).len(), 2, "{lines:?}");
    assert_eq!(lines.last().unwrap()["event"], "pulled");
    assert_eq!(
        std::fs::metadata(blob_at(into.path(), &sha256))
            .unwrap()
            .len(),
        size
    );
    eprintln!(
        "measured: setup pull took {:.3} s for {mib} MiB and the small part, {:.1} MiB/s, \
         over loopback TLS, the console and the box in one process",
        took.as_secs_f64(),
        mib as f64 / took.as_secs_f64()
    );

    // An adapter picked: its file pulled, the decoder's found.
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
    assert_eq!(
        ended(s, &pull_of(s, &setup, "adapter").await).await,
        "verified"
    );
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    for line in files(&lines) {
        let adapter = line["path"]
            .as_str()
            .unwrap()
            .starts_with("models--org--adapter/");
        assert_eq!(
            line["result"],
            if adapter { "pulled" } else { "present" },
            "{line}"
        );
    }
    assert_eq!(files(&lines).len(), 3, "{lines:?}");
    let last = lines.last().unwrap();
    assert_eq!(
        (&last["present"], &last["pulled"]),
        (&2.into(), &1.into()),
        "{last}"
    );
}

/// `mib` MiB of pseudo-random bytes, a MiB at a time.
pub(crate) fn pseudo_random(mib: u64) -> impl FnOnce(&mut std::fs::File, &mut Hasher) {
    move |file, hasher| {
        use std::io::Write;
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut chunk = vec![0u8; 1 << 20];
        for _ in 0..mib {
            for word in chunk.chunks_exact_mut(8) {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                word.copy_from_slice(&state.to_le_bytes());
            }
            hasher.update(&chunk);
            file.write_all(&chunk).unwrap();
        }
    }
}

/// The `--into` place's cache, for a test's paths in it.
fn place(into: &Path) -> crate::hugging_face::cache::Cache {
    crate::hugging_face::cache::Cache::at(into).unwrap()
}

/// **One writer in the place at a time** (#258's review): with the place
/// locked as a running pull holds it, a second pull exits `fault` saying
/// another pull runs, with no file line, no file written and no setup ask
/// of any kind reaching the console, its describe included; once the lock
/// goes, the same pull is `done`.
///
/// Perturbation: take no lock, and the second pull runs beside the first.
#[tokio::test]
async fn a_second_pull_into_the_place_is_refused_while_one_runs() {
    use std::os::fd::AsRawFd;
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, _setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let into = crate::test_dir::tempdir().unwrap();
    let held = std::fs::File::open(into.path()).unwrap();
    let asks = rig.listener().setup_asks();
    // SAFETY: `flock` on a descriptor this test owns.
    assert_eq!(
        unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(err.contains("another pull runs into"), "{err}");
    assert!(files(&lines).is_empty(), "{lines:?}");
    assert!(walk(into.path()).is_empty(), "nothing written");
    assert_eq!(rig.listener().transfers_served(), 0);
    assert_eq!(
        rig.listener().setup_asks(),
        asks,
        "the contending run asks the console nothing"
    );
    drop(held);
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
}

/// **A linked folder on the way to a blob is refused before any partial is
/// touched** (#258's review): with the repository's folder under `--into`
/// a link to a folder outside it, holding an oversized partial at the
/// blob's name, the pull exits `fault` naming the folder, and the partial
/// outside stands whole.
///
/// Perturbation: drop the check before `found`, and the oversized partial
/// outside is removed.
#[tokio::test]
async fn a_linked_folder_on_the_way_to_a_blob_is_refused_before_any_partial_is_touched() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let want = decoder_files(rig.store(), &setup).await;
    let (_, blob, _, size) = want[0].clone();
    let into = crate::test_dir::tempdir().unwrap();
    let outside = crate::test_dir::tempdir().unwrap();
    std::fs::create_dir(outside.path().join("blobs")).unwrap();
    let partial = outside
        .path()
        .join("blobs")
        .join(format!("{blob}.incomplete"));
    std::fs::write(&partial, vec![0u8; size as usize + 1]).unwrap();
    let repository = place(into.path()).blobs(&split());
    std::os::unix::fs::symlink(outside.path(), repository.parent().unwrap()).unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(err.contains("is not a directory"), "{err}");
    assert_eq!(
        std::fs::metadata(&partial).unwrap().len(),
        size + 1,
        "the partial outside the place stands whole"
    );
    assert_eq!(rig.listener().transfers_served(), 0);
}

/// **A digest mismatch keeps its precedence over a later refusal**
/// (#258's review): with the first blob's bytes flipped in the console's
/// cache and the second's file short of its row, the first reads
/// `mismatch`, the second is refused `cache_fault`, and the run exits
/// `fault` naming the mismatch, not `refused`.
///
/// Perturbation: return the refusal whatever came before, and the run
/// exits `refused`.
#[tokio::test]
async fn a_mismatch_keeps_its_precedence_over_a_later_refusal() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, _setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    // The blobs in the order the pull takes them, from a clean run.
    let first = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, first.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let order: Vec<String> = files(&lines)
        .iter()
        .map(|l| l["sha256"].as_str().unwrap().to_owned())
        .collect();
    assert!(order.len() >= 2, "{order:?}");
    let in_cache = |sha: &str| rig.puller.cache().blob(&split(), sha).unwrap();
    let mut flipped = std::fs::read(in_cache(&order[0])).unwrap();
    flipped[0] ^= 0xff;
    std::fs::write(in_cache(&order[0]), &flipped).unwrap();
    let whole = std::fs::read(in_cache(&order[1])).unwrap();
    std::fs::write(in_cache(&order[1]), &whole[..whole.len() - 1]).unwrap();
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(err.contains("do not hash"), "{err}");
    assert!(err.contains("then refused cache_fault"), "{err}");
}

/// **An empty verified file is placed** (#258's review): with the
/// decoder's first part an empty file, its SHA-256 the empty input's, a
/// pull into a clean place is `done`, the part a link to an empty blob, and
/// no transfer is asked for it.
///
/// Perturbation: make no partial for an empty blob, and the rename fails
/// the pull.
#[tokio::test]
async fn an_empty_verified_file_is_placed() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let (path, sha256) = replace_part(&rig, &setup, 0, 0, zeros(0)).await;
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let line = files(&lines)
        .into_iter()
        .find(|l| l["path"].as_str().unwrap().ends_with(&format!("/{path}")))
        .unwrap();
    assert_eq!(line["result"], "pulled", "{line}");
    assert_eq!(line["sent"], 0, "{line}");
    let at = into.path().join(line["path"].as_str().unwrap());
    assert!(
        std::fs::symlink_metadata(&at)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(&at).unwrap(), Vec::<u8>::new());
    assert!(
        place(into.path())
            .blob(&split(), &sha256)
            .unwrap()
            .is_file()
    );
}

/// **A partial that cannot be removed is named** (#258's review): with a
/// whole-length partial of the wrong bytes left at each blob's name and
/// every partial's unlink under the place made to fail at the call (a mode
/// would not stop a process holding `CAP_DAC_OVERRIDE`), the pull exits
/// `fault` saying the partial remains and naming it, and it stands.
///
/// Perturbation: drop the removal's error, and the reason says the partial
/// is removed.
#[tokio::test]
async fn a_partial_that_cannot_be_removed_is_named() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let want = decoder_files(rig.store(), &setup).await;
    let into = crate::test_dir::tempdir().unwrap();
    let cache = place(into.path());
    let blobs = cache.blobs(&split());
    std::fs::create_dir_all(&blobs).unwrap();
    let mut partials = Vec::new();
    for (_, blob, _, size) in &want {
        let partial = cache.incomplete(&split(), blob).unwrap();
        std::fs::write(&partial, vec![0x5au8; *size as usize]).unwrap();
        partials.push(partial);
    }
    let failing = crate::link::setup_pull::fail_unlinks_under(into.path());
    let (status, lines, err) = pull_into(&config, into.path()).await;
    drop(failing);
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(err.contains("remains"), "{err}");
    assert!(
        partials
            .iter()
            .any(|p| err.contains(&p.display().to_string())),
        "{err}"
    );
    assert!(!err.contains("the partial is removed"), "{err}");
    for partial in &partials {
        assert!(partial.is_file(), "{} stands", partial.display());
    }
    assert_eq!(rig.listener().transfers_served(), 0);
}

/// The admin credential's fingerprint of the box enrolled at `on_box`.
async fn admin_fingerprint_of(rig: &crate::setup_tests::Rig, on_box: &Path) -> String {
    let config = std::fs::read_to_string(on_box.join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    sqlx::query_scalar("SELECT admin_fingerprint FROM agent WHERE agent_id = $1")
        .bind(config["agent_id"].as_str().unwrap())
        .fetch_one(&rig.store().pool)
        .await
        .unwrap()
}

/// **A sweep that cannot read a row reads it again** (Spec 8.3; #258's
/// second review): with a box holding a transfer open and reading nothing,
/// under a transfer bound past the test's ceiling, its admin credential
/// revoked behind the listener's back and the sweep's first three reads of
/// the register failing, the sweep's later read finds the credential no
/// longer live and frees the transfer's permit.
///
/// Perturbation: skip a row the sweep cannot read, as before, and the
/// permit is held past the ceiling.
#[tokio::test]
async fn a_sweep_that_cannot_read_a_row_reads_it_again() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let config = std::fs::read_to_string(dirs[0].path().join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    let agent = config["agent_id"].as_str().unwrap().to_owned();
    sqlx::query(
        "UPDATE agent SET admin_state = 'revoked', admin_state_at = now() WHERE agent_id = $1",
    )
    .bind(&agent)
    .execute(&rig.store().pool)
    .await
    .unwrap();
    rig.listener().fail_sweep_reads(3);
    rig.listener().sweep_revoked().await;
    assert_eq!(
        rig.listener().transfers_free(),
        TRANSFERS_IN_FLIGHT - 1,
        "the sweep's first read failed, so nothing is closed on it"
    );
    eventually("the permit free after a sweep whose reads failed", || {
        rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT
    })
    .await;
    drop(serving);
}

/// **A file's ask waits out the last file's claim** (Spec 8.3; #258's
/// second review; synchronised in its fourth): with the console keeping
/// the first pull's claim past its last byte until the next file's ask has
/// been refused `already_connected`, and then letting it go, a pull of the
/// decoder's two parts is still `done`, each `pulled`, since
/// `already_connected` is a setback the box retries within its bound. The
/// pace's backoff is 500 ms, so its six setbacks span 10.5 s (the real
/// pace's span 75 s).
///
/// Perturbation: retry `busy` and `store_unavailable` alone, as before, and
/// the second file is refused `already_connected`.
#[tokio::test]
async fn a_files_ask_waits_out_the_last_files_claim() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, _setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let (claim, refused) = (
        rig.listener().claim_hold(),
        rig.listener().already_connected(),
    );
    claim.keep(1);
    let into = crate::test_dir::tempdir().unwrap();
    let pace = Pace {
        backoff: Duration::from_millis(500),
        ..PACE
    };
    let ((status, lines, err), ()) =
        tokio::join!(pull_into_paced(&config, into.path(), pace), async {
            refused.arrival(1).await;
            claim.open();
        });
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert_eq!(files(&lines).len(), 2, "{lines:?}");
    assert!(
        files(&lines).iter().all(|l| l["result"] == "pulled"),
        "{lines:?}"
    );
}

/// Lets every kept arrival go as the test ends, passed or failed.
struct LetGo(std::sync::Arc<crate::test_hold::Hold>);

impl Drop for LetGo {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// **A stalled models disk cannot pile opens past the bound** (Spec 8.3;
/// #258's second review; synchronised in its fourth): with the setup's
/// deadline at 300 ms and the next four asks' cache opens kept in their
/// threads, each is refused `store_unavailable` at the deadline while its
/// open is kept and holds its permit, so a fifth ask is refused `busy`
/// with no open started; once the kept opens are let go and return, an ask
/// is served. The first ask is stalled at the store, as a slow machine's
/// may be: it is refused with no open started, and is asked again.
///
/// Perturbations: let the open's permit go with the refusal, and permits
/// are free beside four stalled opens. Ask four times alone, whatever each
/// came to, and the fourth open never starts (GitHub, 2026-12-29).
#[tokio::test]
async fn a_stalled_disk_cannot_pile_opens_past_the_bound() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let blob = decoder_files(rig.store(), &setup).await[0].1.clone();
    rig.listener()
        .set_setup_answer_bound(Duration::from_millis(300));
    let opens = rig.listener().open_hold();
    opens.keep(TRANSFERS_IN_FLIGHT as u64);
    let _let_go = LetGo(opens.clone());
    rig.listener().stall_next_setup_ask();
    for n in 1..=TRANSFERS_IN_FLIGHT {
        refused_past(&config, &blob, "the cache's open", || {
            rig.listener().opens_free() <= TRANSFERS_IN_FLIGHT - n || opens.arrived() >= n as u64
        })
        .await;
    }
    // Each kept open is counted before the fifth ask, so no deadline
    // decides whether its thread had started.
    opens.arrival(TRANSFERS_IN_FLIGHT as u64).await;
    assert_eq!(rig.listener().opens_free(), 0, "four opens still run");
    // An ask the deadline ends before the open's permit is read is asked
    // again, so long as it started no open.
    let until = tokio::time::Instant::now() + CEILING;
    let fifth = loop {
        let fifth = refusal(ask_pull(&config, &blob, 0).await);
        if fifth != Refusal::StoreUnavailable || opens.arrived() > TRANSFERS_IN_FLIGHT as u64 {
            break fifth;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no fifth ask came to the open's permit within {CEILING:?}"
        );
    };
    assert_eq!(
        fifth,
        Refusal::Busy,
        "no open starts beside four stalled ones"
    );
    // Final, not read at one instant against an open still to come: a
    // `busy` refusal is given in place of starting an open, never beside it.
    assert_eq!(opens.arrived(), TRANSFERS_IN_FLIGHT as u64, "no fifth open");
    rig.listener().set_setup_answer_bound(Duration::from_secs(
        crate::link::listener::SETUP_ANSWER_SECS,
    ));
    opens.open();
    eventually("the kept opens returned", || {
        rig.listener().opens_free() == TRANSFERS_IN_FLIGHT
    })
    .await;
    assert!(matches!(
        ask_pull(&config, &blob, 0).await,
        Pulled::Serving(_)
    ));
}

/// **The `serving` line is written by the setup's deadline or not at all**
/// (Spec 8.3; #258's second, third and fourth reviews): with the deadline
/// at 500 ms and the line's write kept, an ask is seen reaching the
/// writer's kept write (so an approval or open that ran out the deadline
/// cannot pass the test: such an ask is refused and asked again, and the
/// first is made one, stalled at the store), and the write is let go only
/// 700 ms after that, past the deadline that began before it: the box hears
/// no `serving` line, the connection ending without one. The next ask is
/// served.
///
/// Perturbation: bound the line's write by the silence bound, as a frame's,
/// and the late line is served.
#[tokio::test]
async fn the_serving_line_is_written_by_the_setup_deadline_or_not_at_all() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let blob = decoder_files(rig.store(), &setup).await[0].1.clone();
    rig.listener()
        .set_setup_answer_bound(Duration::from_millis(500));
    let line = rig.listener().serving_hold();
    line.keep(1);
    rig.listener().stall_next_setup_ask();
    let until = tokio::time::Instant::now() + CEILING;
    let asking = loop {
        let mut asking = {
            let (config, blob) = (config.clone(), blob.clone());
            tokio::spawn(async move { ask_pull(&config, &blob, 0).await })
        };
        tokio::select! {
            biased;
            _ = line.arrival(1) => break asking,
            early = &mut asking => assert_eq!(
                refusal(early.unwrap()),
                Refusal::StoreUnavailable,
                "an ask that ended before the line's write"
            ),
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no ask came to the line's write within {CEILING:?}"
        );
    };
    tokio::time::sleep(Duration::from_millis(700)).await;
    line.open();
    let pulled = asking.await.unwrap();
    assert!(
        !matches!(pulled, Pulled::Serving(_)),
        "a serving line past the deadline was written"
    );
    rig.listener().set_setup_answer_bound(Duration::from_secs(
        crate::link::listener::SETUP_ANSWER_SECS,
    ));
    assert!(matches!(
        ask_pull(&config, &blob, 0).await,
        Pulled::Serving(_)
    ));
}

/// **A credential's close ends a pull's ask while it waits** (Spec 8.3;
/// #258's second, third and fourth reviews): with the setup's deadline at
/// a minute, past the test's ceiling, and the store's approval stalled, the
/// close, sent once the stall is seen reached, answers the ask `not_live`;
/// with the cache's open kept in its thread, the close answers it
/// `not_live` too, before the open returns and before any `serving` line.
///
/// Perturbations: wait for the approval whatever the close, and the first
/// ask waits past the ceiling; wait for the open whatever the close, and
/// the second does.
#[tokio::test]
async fn a_credentials_close_ends_a_pulls_ask_while_it_waits() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let blob = decoder_files(rig.store(), &setup).await[0].1.clone();
    let fp = admin_fingerprint_of(&rig, on_box.path()).await;
    rig.listener()
        .set_setup_answer_bound(Duration::from_secs(60));
    let (stalls, opens) = (rig.listener().setup_stalls(), rig.listener().open_hold());
    for stall in ["the approval", "the open"] {
        let reached = if stall == "the approval" {
            rig.listener().stall_next_setup_ask();
            stalls.clone()
        } else {
            opens.keep(1);
            opens.clone()
        };
        let asking = {
            let config = config.clone();
            let blob = blob.clone();
            tokio::spawn(async move { ask_pull(&config, &blob, 0).await })
        };
        reached.arrival(1).await;
        rig.listener().close_credential(&fp);
        let pulled = tokio::time::timeout(CEILING, asking)
            .await
            .unwrap_or_else(|_| panic!("{stall}: the ask was not answered on the close"))
            .unwrap();
        assert_eq!(refusal(pulled), Refusal::NotLive, "{stall}");
    }
    opens.open();
    rig.listener().set_setup_answer_bound(Duration::from_secs(
        crate::link::listener::SETUP_ANSWER_SECS,
    ));
}

/// **A folder swapped after the walk is never followed** (Spec 8.3; #258's
/// second review): with the repository's folder standing when step 2 walks
/// to its blobs folder, and swapped for a link to a folder outside `--into`
/// holding an oversized partial before step 2 reads, the pull reads in the
/// folder it walked to, never the link: it exits `fault` at the link and
/// the partial outside stands whole.
///
/// Perturbation: open the blobs folder by its path again for the read, and
/// the partial outside is removed.
#[tokio::test]
async fn a_folder_swapped_after_the_walk_is_never_followed() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let want = decoder_files(rig.store(), &setup).await;
    let (_, blob, _, size) = want[0].clone();
    let into = crate::test_dir::tempdir().unwrap();
    let outside = crate::test_dir::tempdir().unwrap();
    std::fs::create_dir(outside.path().join("blobs")).unwrap();
    let partial = outside
        .path()
        .join("blobs")
        .join(format!("{blob}.incomplete"));
    std::fs::write(&partial, vec![0u8; size as usize + 1]).unwrap();
    let blobs = place(into.path()).blobs(&split());
    std::fs::create_dir_all(&blobs).unwrap();
    let repository = blobs.parent().unwrap().to_path_buf();
    let moved = into.path().join("moved-aside");
    let target = outside.path().to_path_buf();
    crate::link::setup_pull::after_walk_into(into.path(), move || {
        std::fs::rename(&repository, &moved).unwrap();
        std::os::unix::fs::symlink(&target, &repository).unwrap();
    });
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Fault, "{lines:?} {err}");
    assert!(err.contains("is not a directory"), "{err}");
    assert_eq!(
        std::fs::metadata(&partial).unwrap().len(),
        size + 1,
        "the partial outside the place stands whole"
    );
    assert_eq!(rig.listener().transfers_served(), 0);
}

/// **An empty blob alone has its folder made** (the code review of #258's
/// second round): with both of the decoder's parts empty, so one blob of no
/// bytes and nothing left to write, a pull into an empty place makes the
/// blobs folder, places the empty blob and links both paths, `done`.
///
/// Perturbation: make the folders only where bytes are left, and the pull
/// exits `fault`.
#[tokio::test]
async fn an_empty_blob_alone_has_its_folder_made() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let (_, sha256) = replace_part(&rig, &setup, 0, 0, zeros(0)).await;
    let (_, again) = replace_part(&rig, &setup, 1, 0, zeros(0)).await;
    assert_eq!(sha256, again, "one empty blob");
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert_eq!(files(&lines).len(), 2, "{lines:?}");
    assert!(
        files(&lines).iter().all(|l| l["result"] == "pulled"),
        "{lines:?}"
    );
    let blob = place(into.path()).blob(&split(), &sha256).unwrap();
    assert_eq!(std::fs::metadata(&blob).unwrap().len(), 0);
}

/// **A panicked retry worker hands its rows to a new one** (Spec 8.3; #258's
/// third review, which supersedes the second's test that a later sweep
/// starts one): with a box holding a transfer open, under a transfer bound
/// past the test's ceiling, its admin credential revoked behind the
/// listener's back, the sweep's read failing once and its retry worker
/// panicking at its first pass, no later sweep runs, and still the permit
/// is freed: the worker's guard, finding the row waiting, starts a worker
/// of its own, which reads it.
///
/// Perturbations: let the guard lower the flag alone, as before, or leave
/// it unarmed, and the row waits while the permit is held past the ceiling.
#[tokio::test]
async fn a_panicked_retry_worker_hands_its_rows_to_a_new_one() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let config = std::fs::read_to_string(dirs[0].path().join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    let agent = config["agent_id"].as_str().unwrap().to_owned();
    sqlx::query(
        "UPDATE agent SET admin_state = 'revoked', admin_state_at = now() WHERE agent_id = $1",
    )
    .bind(&agent)
    .execute(&rig.store().pool)
    .await
    .unwrap();
    rig.listener().fail_sweep_reads(1);
    rig.listener().panic_sweep_worker();
    rig.listener().sweep_revoked().await;
    assert_eq!(rig.listener().transfers_free(), TRANSFERS_IN_FLIGHT - 1);
    eventually("the permit free after the worker panicked", || {
        rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT
    })
    .await;
    drop(serving);
}

/// **A revoke notified during a reconnect sweep closes at once** (Spec 8.3;
/// #258's third review; synchronised in its fourth): with a box holding a
/// transfer open, under a transfer bound past the test's ceiling, the
/// revocation channel taken as lost and found again, and the reconnect
/// sweep's reads kept until the test lets them go, a revoke raised while
/// the sweep is seen reading frees the transfer's permit, since the
/// channel's loop reads on beside the kept sweep. Two more losses, each
/// counted once the loop has asked its sweep, while that sweep is kept,
/// make it run once more, never a second sweep beside it.
///
/// Perturbation: await the sweep in the channel's loop, as before, and the
/// second loss is never taken while the sweep is kept.
#[tokio::test]
async fn a_revoke_notified_during_a_reconnect_sweep_closes_at_once() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let config = std::fs::read_to_string(dirs[0].path().join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    let agent = config["agent_id"].as_str().unwrap().to_owned();
    let (reads, losses) = (
        rig.listener().sweep_read_hold(),
        rig.listener().losses_taken(),
    );
    reads.keep_all();
    let passes = rig.listener().sweep_passes();
    rig.listener().lose_revocation_channel();
    losses.arrival(1).await;
    reads.arrival(1).await;
    rig.listener().lose_revocation_channel();
    losses.arrival(2).await;
    rig.listener().lose_revocation_channel();
    losses.arrival(3).await;
    let revoked = crate::link::verbs::revoke(rig.store(), &agent, Plane::Admin, None).await;
    assert!(revoked.ok, "{}", revoked.value);
    eventually(
        "the permit free after the revoke, beside the kept sweep",
        || rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT,
    )
    .await;
    assert_eq!(
        rig.listener().sweep_passes() - passes,
        1,
        "the first pass is kept"
    );
    reads.open();
    eventually("the sweeps ended", || !rig.listener().sweeping()).await;
    assert_eq!(
        rig.listener().sweep_passes() - passes,
        2,
        "three asks, the last two while one ran: two passes, one at a time"
    );
    assert_eq!(
        rig.listener().sweeps_at_once(),
        1,
        "never two sweeps at once"
    );
    drop(serving);
}

/// **A blob found present and gone before its link is pulled again** (Spec
/// 8.3; #258's third review): with the decoder's two parts pulled into the
/// place, a second pull finds both present at step 2, and the first blob is
/// removed before step 4 links its path; the pull looks at the blob again,
/// fetches it, and links a path that reads the part's bytes, `pulled`, the
/// other blob `present` and not sent.
///
/// Then the whole blobs folder is removed before step 4: the folder is made
/// again and both blobs are fetched, `done` (the code review of #258's third
/// round).
///
/// Perturbations: link a present blob without looking again, and the path
/// is linked to nothing and counted `present`; look again without making
/// the folder, and the second pull ends `fault`.
#[tokio::test]
async fn a_present_blob_gone_before_its_link_is_pulled_again() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert_eq!(rig.listener().transfers_served(), 2);
    let want = decoder_files(rig.store(), &setup).await;
    let (path, blob, _, _) = want[0].clone();
    let gone = blob_at(into.path(), &blob);
    crate::link::setup_pull::before_recheck_into(into.path(), move || {
        std::fs::remove_file(&gone).unwrap();
    });
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    let line = files(&lines)
        .into_iter()
        .find(|l| l["path"].as_str().unwrap().ends_with(&format!("/{path}")))
        .unwrap();
    assert_eq!(line["result"], "pulled", "{lines:?}");
    assert_eq!(rig.listener().transfers_served(), 3, "the gone blob alone");
    let commit = decoder_commit(rig.store(), &setup).await;
    assert_eq!(
        through_snapshot(into.path(), &commit, &path),
        through_snapshot(cache.path(), &commit, &path),
        "the path reads the part's bytes"
    );
    let folder = blob_at(into.path(), &blob).parent().unwrap().to_path_buf();
    crate::link::setup_pull::before_recheck_into(into.path(), move || {
        std::fs::remove_dir_all(&folder).unwrap();
    });
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert!(
        files(&lines).iter().all(|l| l["result"] == "pulled"),
        "{lines:?}"
    );
    assert_eq!(rig.listener().transfers_served(), 5, "both blobs again");
    for (path, _, _, _) in &want {
        assert_eq!(
            through_snapshot(into.path(), &commit, path),
            through_snapshot(cache.path(), &commit, path),
        );
    }
}

/// **The listener's stop takes a running sweep with it** (the code review of
/// #258's third round; synchronised in its fourth): with the reconnect
/// sweep seen reading and kept there, and a second loss counted once the
/// channel's loop has asked the sweep again, so a pass is pending, the stop
/// returns within the test's ceiling and the sweep's task has ended by
/// then, so no teardown of it is written after the lock goes; and no sweep
/// starts after the stop, though the aborted sweep's guard finds a pass
/// asked (the Planner's point 3 of 2026-11-30).
///
/// Perturbations: leave the sweep's task out of the stop, and it runs on
/// after the stop returns; let a sweep start whatever the stop, and the
/// guard starts one after it.
#[tokio::test]
async fn the_listeners_stop_takes_a_running_sweep_with_it() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let (reads, losses) = (
        rig.listener().sweep_read_hold(),
        rig.listener().losses_taken(),
    );
    reads.keep_all();
    rig.listener().lose_revocation_channel();
    losses.arrival(1).await;
    reads.arrival(1).await;
    assert!(rig.listener().sweeping());
    rig.listener().lose_revocation_channel();
    losses.arrival(2).await;
    let passes = rig.listener().sweep_passes();
    tokio::time::timeout(CEILING, rig.listener().stop())
        .await
        .expect("the stop waited on the kept sweep");
    assert!(!rig.listener().sweeping(), "a sweep runs past the stop");
    assert_eq!(
        rig.listener().sweep_passes(),
        passes,
        "no pass after the stop"
    );
    reads.open();
    drop(serving);
}

/// **A row a sweep fails again while the worker reads it is kept** (the
/// code review of #258's third round; synchronised in its fourth): with a
/// box holding a transfer open, under a transfer bound past the test's
/// ceiling, the sweep's read failing once so its retry worker reads the
/// row, and that worker's read answering `live` but kept before it is acted
/// on, the credential is revoked behind the listener's back and a second
/// sweep fails the row again; only then is the worker's read let go. The
/// worker settles its own read and still keeps the row the second sweep
/// failed, reads it again and frees the permit.
///
/// Perturbation: let a sweep that finds the row waiting leave it as it is,
/// as before, and the worker removes it as settled while the permit is held
/// past the ceiling.
#[tokio::test]
async fn a_row_failed_again_while_the_worker_reads_it_is_kept() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    let config = std::fs::read_to_string(dirs[0].path().join("admin-con.toml")).unwrap();
    let config: toml::Value = toml::from_str(&config).unwrap();
    let agent = config["agent_id"].as_str().unwrap().to_owned();
    // The worker's own hold, which no sweep read takes, kept for its first
    // read: its arrival can only be the worker's read of this row.
    let worker = rig.listener().worker_read_hold();
    worker.keep(1);
    rig.listener().fail_sweep_reads(1);
    rig.listener().sweep_revoked().await;
    worker.arrival(1).await;
    sqlx::query(
        "UPDATE agent SET admin_state = 'revoked', admin_state_at = now() WHERE agent_id = $1",
    )
    .bind(&agent)
    .execute(&rig.store().pool)
    .await
    .unwrap();
    rig.listener().fail_sweep_reads(1);
    rig.listener().sweep_revoked().await;
    worker.open();
    eventually("the permit free after the worker's read", || {
        rig.listener().transfers_free() == TRANSFERS_IN_FLIGHT
    })
    .await;
    drop(serving);
}

/// **A worker that panics on every pass backs off** (the Planner's point 5
/// of 2026-11-30; measured by its passes' times in #258's fourth review):
/// with a box holding a transfer open, the sweep's read failing once and
/// the retry worker panicking at every pass, its guard restarts it at the
/// backoff it had reached, so its passes come 100, 200, 400 and 800 ms
/// apart at the least, the 50 ms first step doubling. Each gap is a sleep's
/// floor, which no scheduling shortens.
///
/// Perturbation: restart each worker at the backoff's first step, and its
/// passes come 50 ms apart.
#[tokio::test]
async fn a_worker_that_panics_on_every_pass_backs_off() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _dirs, serving)) = transfer_in_flight(&base).await else {
        return;
    };
    rig.listener().panic_sweep_worker_times(u64::MAX);
    let before = rig.listener().worker_passes();
    rig.listener().fail_sweep_reads(1);
    rig.listener().sweep_revoked().await;
    rig.listener().worker_pass_hold().arrival(before + 5).await;
    rig.listener().panic_sweep_worker_times(0);
    let times = rig.listener().worker_pass_times();
    let times = &times[before as usize..before as usize + 5];
    for (k, pair) in times.windows(2).enumerate() {
        let gap = pair[1] - pair[0];
        let floor = Duration::from_millis(100 << k);
        assert!(
            gap >= floor - Duration::from_millis(2),
            "passes {k} and {} came {gap:?} apart, under {floor:?}",
            k + 1
        );
    }
    drop(serving);
}

/// **An ask is refused `busy` while stalled reads hold every read permit**
/// (the Planner's point 2 of 2026-11-30): with the four read permits held,
/// a pull's ask is refused `busy` before any `serving` line, and once they
/// are let go the next ask is served.
///
/// Perturbation: take no read permit before the line, and the ask is
/// served a line its transfer then waits a bound behind.
#[tokio::test]
async fn an_ask_is_refused_busy_while_stalled_reads_hold_every_permit() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, _cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let blob = decoder_files(rig.store(), &setup).await[0].1.clone();
    let held = rig.listener().hold_every_read();
    assert_eq!(refusal(ask_pull(&config, &blob, 0).await), Refusal::Busy);
    drop(held);
    assert!(matches!(
        ask_pull(&config, &blob, 0).await,
        Pulled::Serving(_)
    ));
}

/// **A partial gone with its folder starts again from zero** (#258's fourth
/// review): with the decoder's first blob standing whole in the place and
/// its second a partial of half its bytes in the same blobs folder, the
/// folder is removed before step 4 looks at either again. The present blob
/// is found missing and fetched, its folder made again, and the partial,
/// looked at again, is found gone and fetched from offset zero with a fresh
/// hasher, never resumed at the offset step 2 found: both `pulled`, `done`,
/// each path reading its part's bytes.
///
/// Perturbation: resume a partial without looking at it again, and its
/// fetch asks for an offset no partial holds and fails.
#[tokio::test]
async fn a_partial_gone_with_its_folder_starts_again_from_zero() {
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some((rig, _ada, setup, on_box, cache)) = ready(&base).await else {
        return;
    };
    let config = on_box.path().join("admin-con.toml");
    let into = crate::test_dir::tempdir().unwrap();
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert_eq!(rig.listener().transfers_served(), 2);
    let want = decoder_files(rig.store(), &setup).await;
    let (_, second, _, size) = want[1].clone();
    let whole = blob_at(into.path(), &second);
    let partial = whole.with_file_name(format!("{second}.incomplete"));
    std::fs::rename(&whole, &partial).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&partial)
        .unwrap()
        .set_len(size / 2)
        .unwrap();
    let folder = whole.parent().unwrap().to_path_buf();
    crate::link::setup_pull::before_recheck_into(into.path(), move || {
        std::fs::remove_dir_all(&folder).unwrap();
    });
    let (status, lines, err) = pull_into(&config, into.path()).await;
    assert_eq!(status, Status::Done, "{lines:?} {err}");
    assert!(
        files(&lines).iter().all(|l| l["result"] == "pulled"),
        "{lines:?}"
    );
    assert_eq!(rig.listener().transfers_served(), 4, "both blobs again");
    let commit = decoder_commit(rig.store(), &setup).await;
    for (path, _, _, _) in &want {
        assert_eq!(
            through_snapshot(into.path(), &commit, path),
            through_snapshot(cache.path(), &commit, path),
        );
    }
}

/// **`--into` names a place with no `..` component** (#276's review; Spec
/// 8.3): a place named through `..` is usage, refused with its own reason
/// before the config is read or anything under it touched, even where it
/// resolves to a directory that stands.
///
/// Perturbation (measured 2026-12-01): drop the refusal before the run,
/// and the place is refused later as a `fault`.
#[tokio::test]
async fn an_into_through_a_parent_is_usage() {
    let dir = crate::test_dir::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("work")).unwrap();
    std::fs::create_dir_all(dir.path().join("models")).unwrap();
    let config = dir.path().join("admin-con.toml");
    std::fs::write(&config, b"").unwrap();
    let into = dir.path().join("work").join("..").join("models");
    let (status, lines, err) = pull_into(&config, &into).await;
    assert_eq!(status, Status::Usage, "{lines:?} {err}");
    assert!(
        err.contains(&format!(
            "--into {}: a place named through `..` is not taken",
            into.display()
        )),
        "{err}"
    );
    assert!(files(&lines).is_empty(), "{lines:?}");
    assert_eq!(
        std::fs::read_dir(dir.path().join("models"))
            .unwrap()
            .count(),
        0,
        "nothing written under the place"
    );
}
