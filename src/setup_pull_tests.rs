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

/// The test's pace: the real bounds on an answer and a stall, and a short
/// backoff, so a retried cut costs milliseconds.
const PACE: Pace = Pace {
    ask: Duration::from_secs(10),
    stall: Duration::from_secs(10),
    backoff: Duration::from_millis(10),
    setbacks: 6,
};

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
    let mut p = Printer::new("test", Vec::new(), Vec::new());
    let status = setup_pull_paced(&mut p, config, into, PACE).await;
    let (lines, err) = lines_of(p);
    (status, lines, err)
}

/// The `file` lines, by path.
fn files(lines: &[serde_json::Value]) -> Vec<&serde_json::Value> {
    lines.iter().filter(|l| l["event"] == "file").collect()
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

/// The commit `org/split` resolves to in the fake.
async fn decoder_commit(s: &Store, setup: &str) -> String {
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
fn through_snapshot(root: &Path, commit: &str, path: &str) -> Vec<u8> {
    std::fs::read(root.join(format!("models--org--split/snapshots/{commit}/{path}"))).unwrap()
}

fn blob_at(root: &Path, blob: &str) -> PathBuf {
    root.join(format!("models--org--split/blobs/{blob}"))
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
    for (line, (path, _, _, size)) in files(&lines).iter().zip(&want) {
        let _ = path;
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
    let in_cache = rig.puller.cache().unwrap().blob(&split(), &blob).unwrap();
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
fn pseudo_random(mib: u64) -> impl FnOnce(&mut std::fs::File, &mut Hasher) {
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
