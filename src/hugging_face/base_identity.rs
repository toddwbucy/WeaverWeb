//! conforms: web-the-base-identity-is-blake3-over-the-parts-in-split-order
//! conforms: web-a-base-outside-the-closed-list-is-refused-at-confirm-naming-its-file-type-and-the-list
//!
//! **The base's identity, computed from the cache** (Spec 6.2). An adapter
//! binds to its base by `base-blake3`, which weaver-spu takes as one BLAKE3
//! hasher over every byte of the first part, then of each later part in
//! split order (its `weights_hash` at WeaverAgent's `6b91747e`). Once a
//! decoder's pull is verified, the hasher hashes its cached parts the same
//! way and keeps the digest in one immutable row per repository, commit and
//! choice (`src/store/base_identity.rs`).
//!
//! **One hash at a time, on a thread of its own**: the task reads the owed
//! choices, hashes each on a blocking thread and waits for it before the
//! next, then waits for the puller's word that a pull was verified, or
//! `IDLE_RECHECK`, before it reads again. A start finds every verified pull
//! with no row, so a hash the server's stop cut short runs again: the stop
//! sets a flag the hash reads between its reads, so a stop never waits on a
//! hash of a large model's parts. A drift
//! between this hash and the agent's fails closed, since admission computes
//! the hash again and refuses a mismatch.
//!
//! **The base's file type is read here too** (Spec 6.2, migration `0065`):
//! `general.file_type` from the header of the verified pull's own first part
//! in the cache, never Hugging Face's, kept per repository, commit and
//! choice, or kept refused with the reason where the header names none or
//! cannot be read. Confirm reads it as a member.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::Notify;

use crate::hugging_face::cache::Cache;
use crate::hugging_face::choice::in_split_order;
use crate::hugging_face::pull::IDLE_RECHECK;
use crate::hugging_face::{RepoFile, RepoId};
use crate::store::Store;
use crate::store::base_identity::{KeptFileType, Owed};

/// **The identity of one choice's cached parts**: one BLAKE3 hasher over
/// every byte of each part's blob in split order, whatever order the files
/// are given in, each blob of its file's size. The digest as 64 lowercase
/// hex, and every byte hashed. Ended without a digest where `stop` is set
/// between two reads.
pub fn identity_of(
    cache: &Cache,
    repo: &RepoId,
    files: &[RepoFile],
    stop: &AtomicBool,
) -> anyhow::Result<(String, u64)> {
    let parts = in_split_order(files).map_err(anyhow::Error::msg)?;
    let mut hasher = blake3::Hasher::new();
    let mut hashed = 0u64;
    let mut buffer = vec![0u8; 1 << 20];
    for part in &parts {
        let mut blob = cache.open(repo, part.blob())?;
        anyhow::ensure!(
            blob.metadata()?.len() == part.size,
            "{}'s blob is not of its size",
            part.path
        );
        loop {
            anyhow::ensure!(!stop.load(Ordering::Relaxed), "the server stopped");
            let n = blob.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
            hashed += n as u64;
        }
    }
    Ok((hasher.finalize().to_hex().to_string(), hashed))
}

/// **The file type of one choice's cached first part** (Spec 6.2): its
/// header read from the blob's start, at most `gguf::BOUND` bytes, as the
/// models page reads a header. A header naming no `general.file_type`, or
/// one the reader refuses, is kept refused with the reason; a blob that
/// cannot be opened or read is an error, kept nowhere, and read again at
/// the next pass.
pub fn file_type_of(
    cache: &Cache,
    repo: &RepoId,
    files: &[RepoFile],
) -> anyhow::Result<KeptFileType> {
    let parts = in_split_order(files).map_err(anyhow::Error::msg)?;
    let first = parts
        .first()
        .ok_or_else(|| anyhow::anyhow!("the choice has no part"))?;
    let blob = cache.open(repo, first.blob())?;
    let mut head = Vec::new();
    blob.take(crate::gguf::BOUND as u64)
        .read_to_end(&mut head)?;
    Ok(match crate::gguf::read(&head) {
        Ok(header) => match header.file_type {
            // **The column holds a u32** (migration `0065`), as llama.cpp's
            // header does; a wider value is no file type it names, kept
            // refused so Confirm names it rather than waiting on a read.
            Some(n) if n > u64::from(u32::MAX) => KeptFileType::Refused(refusal(
                &first.path,
                &format!(
                    "'s header names general.file_type {n}, past any file type llama.cpp names"
                ),
            )),
            Some(n) => KeptFileType::Read(n),
            None => {
                KeptFileType::Refused(refusal(&first.path, "'s header names no general.file_type"))
            }
        },
        Err(crate::gguf::Refused::Short { needed }) => KeptFileType::Refused(refusal(
            &first.path,
            &format!("'s header runs past {} bytes, to {needed}", head.len()),
        )),
        Err(crate::gguf::Refused::Malformed(why)) => KeptFileType::Refused(refusal(
            &first.path,
            &format!("'s header is not read: {why}"),
        )),
    })
}

/// The store's bound on a refusal's reason, in bytes (migration `0065`).
const REFUSAL_BOUND: usize = 1024;

/// **A refusal's reason within the store's bound**: the path, then what
/// is wrong with it. A choice's path may itself run to the bound, so a
/// reason too long loses the path's start, marked `...`, and keeps the
/// cause whole; a cause too long for the bound alone is cut at a
/// character boundary and says so.
fn refusal(path: &str, cause: &str) -> String {
    let whole = format!("{path}{cause}");
    if whole.len() <= REFUSAL_BOUND {
        return whole;
    }
    let room = REFUSAL_BOUND.saturating_sub(cause.len() + 3);
    let mut start = path.len() - room.min(path.len());
    while !path.is_char_boundary(start) {
        start += 1;
    }
    let shortened = format!("...{}{cause}", &path[start..]);
    if shortened.len() <= REFUSAL_BOUND {
        return shortened;
    }
    let mut end = REFUSAL_BOUND - 3;
    while !shortened.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &shortened[..end])
}

/// **The hasher**: its task and its stop, which the last clone's drop
/// sets, so the server's return from `main` stops it on every path.
#[derive(Clone)]
pub struct BaseIdentities {
    /// Held for its drop alone.
    _stopper: Arc<Stopper>,
}

struct Stopper {
    stop: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Stopper {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.task.abort();
    }
}

impl BaseIdentities {
    /// **The hasher started**: it reads the owed choices at once, so a
    /// verified pull with no row is hashed at every start, then each time
    /// `verified` wakes it.
    pub fn start(store: Store, cache: Option<Cache>, verified: Arc<Notify>) -> BaseIdentities {
        let stop = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(work(store, cache, verified, stop.clone()));
        BaseIdentities {
            _stopper: Arc::new(Stopper { stop, task }),
        }
    }
}

async fn work(store: Store, cache: Option<Cache>, verified: Arc<Notify>, stop: Arc<AtomicBool>) {
    loop {
        // **The file type first**: one bounded read of a header, so a pass
        // keeps it before the identity's whole read of the parts, and a
        // reader that sees the identity kept sees the type kept too.
        match store.base_file_types_owed().await {
            Ok(owed) => {
                for one in &owed {
                    if let Err(e) = read_file_type(&store, cache.as_ref(), one).await {
                        tracing::warn!(
                            "the base file type of {} at {} ({}) was not read: {e:#}",
                            one.repository,
                            one.commit,
                            one.choice
                        );
                    }
                }
            }
            Err(e) => {
                tracing::error!("the hasher could not read the owed file types: {e:#}");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
        match store.base_identities_owed().await {
            Ok(owed) => {
                for one in &owed {
                    if let Err(e) = hash(&store, cache.as_ref(), one, &stop).await {
                        tracing::warn!(
                            "the base identity of {} at {} ({}) was not computed: {e:#}",
                            one.repository,
                            one.commit,
                            one.choice
                        );
                    }
                }
            }
            Err(e) => {
                tracing::error!("the hasher could not read the owed identities: {e:#}");
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
        // A pull verified while the hashes ran left its word, so this wait
        // ends at once and the owed choices are read again.
        let _ = tokio::time::timeout(IDLE_RECHECK, verified.notified()).await;
    }
}

/// One owed choice hashed on a blocking thread and its row kept.
async fn hash(
    store: &Store,
    cache: Option<&Cache>,
    owed: &Owed,
    stop: &Arc<AtomicBool>,
) -> anyhow::Result<()> {
    let cache = cache
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("no model_cache is set, so no part can be read"))?;
    let repo = RepoId::parse(&owed.repository)
        .ok_or_else(|| anyhow::anyhow!("the repository is not of its shape"))?;
    // Each part opened by its blob's name, which `RepoFile::blob()` reads
    // from the row's `lfs` flag (#138).
    let files: Vec<RepoFile> = store
        .pull_files(&owed.pull_id)
        .await?
        .into_iter()
        .map(|f| f.file)
        .collect();
    let stop = stop.clone();
    let (digest, bytes) =
        tokio::task::spawn_blocking(move || identity_of(&cache, &repo, &files, &stop)).await??;
    store.keep_base_identity(owed, &digest, bytes).await
}

/// One owed choice's file type read on a blocking thread and its row kept.
async fn read_file_type(store: &Store, cache: Option<&Cache>, owed: &Owed) -> anyhow::Result<()> {
    let cache = cache
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("no model_cache is set, so no part can be read"))?;
    let repo = RepoId::parse(&owed.repository)
        .ok_or_else(|| anyhow::anyhow!("the repository is not of its shape"))?;
    let files: Vec<RepoFile> = store
        .pull_files(&owed.pull_id)
        .await?
        .into_iter()
        .map(|f| f.file)
        .collect();
    let kept = tokio::task::spawn_blocking(move || file_type_of(&cache, &repo, &files)).await??;
    store.keep_base_file_type(owed, &kept).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sha256(bytes: &[u8]) -> String {
        crate::store::identity::hex(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref())
    }

    /// Each part's bytes written as its blob, named by its SHA-256, and
    /// the files as a listing names them.
    fn cached(cache: &Cache, repo: &RepoId, parts: &[(&str, &[u8])]) -> Vec<RepoFile> {
        let blobs = cache.blobs(repo);
        cache.ensure_dir(&blobs).unwrap();
        parts
            .iter()
            .map(|(path, bytes)| {
                let id = sha256(bytes);
                std::fs::write(cache.blob(repo, &id).unwrap(), bytes).unwrap();
                RepoFile {
                    path: (*path).to_owned(),
                    size: bytes.len() as u64,
                    blob_id: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                    sha256: Some(id),
                    lfs: true,
                }
            })
            .collect()
    }

    /// **The identity of a two-part base is BLAKE3 over part 1's bytes,
    /// then part 2's**, from a listing that names part 2 first, and
    /// differs from part 1's alone and from the parts in the listing's
    /// order. No byte here is a real model's.
    #[test]
    fn the_identity_is_blake3_over_the_parts_in_split_order() {
        let dir = crate::test_dir::tempdir().unwrap();
        let cache = Cache::at(dir.path()).unwrap();
        let repo = RepoId::parse("org/split").unwrap();
        let one: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let two: Vec<u8> = (0..200_000u32).map(|i| (i % 241) as u8).collect();
        let listed = cached(
            &cache,
            &repo,
            &[
                ("m-00002-of-00002.gguf", &two),
                ("m-00001-of-00002.gguf", &one),
            ],
        );
        let (digest, bytes) = identity_of(&cache, &repo, &listed, &AtomicBool::new(false)).unwrap();
        let mut both = blake3::Hasher::new();
        both.update(&one);
        both.update(&two);
        assert_eq!(digest, both.finalize().to_hex().to_string());
        assert_eq!(bytes, (one.len() + two.len()) as u64);
        assert_ne!(
            digest,
            blake3::hash(&one).to_hex().to_string(),
            "part 1's alone"
        );
        let mut listing = blake3::Hasher::new();
        listing.update(&two);
        listing.update(&one);
        assert_ne!(
            digest,
            listing.finalize().to_hex().to_string(),
            "the listing's order"
        );
    }

    /// **The file type is read from part 1's header, whatever the listing's
    /// order, and a header that names none or does not parse is kept
    /// refused with its reason** (Spec 6.2, migration `0065`): a split
    /// listed part 2 first, part 1 naming file type 32 and part 2 naming 15,
    /// reads 32; a header with no `general.file_type` is refused naming the
    /// key; bytes that are no GGUF are refused naming the part.
    ///
    /// Perturbation (measured 2026-12-10): read the listing's first file
    /// rather than part 1, and the split reads 15.
    #[test]
    fn the_file_type_is_part_ones_and_a_header_naming_none_is_refused() {
        use crate::gguf::build::Gguf;
        let dir = crate::test_dir::tempdir().unwrap();
        let cache = Cache::at(dir.path()).unwrap();
        let repo = RepoId::parse("org/split").unwrap();
        let one = Gguf::model("llama").bytes();
        let two = Gguf::new().u32("general.file_type", 15).bytes();
        let listed = cached(
            &cache,
            &repo,
            &[
                ("m-00002-of-00002.gguf", &two),
                ("m-00001-of-00002.gguf", &one),
            ],
        );
        assert_eq!(
            file_type_of(&cache, &repo, &listed).unwrap(),
            KeptFileType::Read(32)
        );
        let none = Gguf::new().string("general.architecture", "llama").bytes();
        let listed = cached(&cache, &repo, &[("none.gguf", &none)]);
        match file_type_of(&cache, &repo, &listed).unwrap() {
            KeptFileType::Refused(why) => {
                assert!(
                    why.contains("none.gguf") && why.contains("general.file_type"),
                    "{why}"
                )
            }
            other => panic!("{other:?}"),
        }
        let listed = cached(&cache, &repo, &[("junk.gguf", b"not a gguf at all")]);
        match file_type_of(&cache, &repo, &listed).unwrap() {
            KeptFileType::Refused(why) => assert!(why.starts_with("junk.gguf"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    /// **A refusal is kept within the store's bound, and a file type past
    /// a u32 is kept refused** (Spec 6.2, migration `0065`): a header
    /// naming `general.file_type` as a UINT64 of 2^32 is refused naming the
    /// value, not read; a path of 1001 bytes whose header names no file
    /// type gives a reason of at most 1024 bytes that keeps the cause whole
    /// and the path's end; a cause longer than the bound alone is cut and
    /// says so.
    ///
    /// Perturbation: read the wide value as a file type, and its outcome is
    /// `Read`; drop the bound, and the reason is 1037 bytes.
    #[test]
    fn a_refusal_stays_within_the_bound_and_a_type_past_a_u32_is_refused() {
        use crate::gguf::build::Gguf;
        let dir = crate::test_dir::tempdir().unwrap();
        let cache = Cache::at(dir.path()).unwrap();
        let repo = RepoId::parse("org/wide").unwrap();
        // 10 is GGUF's UINT64.
        let wide = Gguf::new()
            .raw("general.file_type", 10, &(1u64 << 32).to_le_bytes())
            .bytes();
        let listed = cached(&cache, &repo, &[("wide.gguf", &wide)]);
        match file_type_of(&cache, &repo, &listed).unwrap() {
            KeptFileType::Refused(why) => {
                assert!(
                    why.starts_with("wide.gguf") && why.contains("4294967296"),
                    "{why}"
                );
                assert!(why.len() <= REFUSAL_BOUND, "{why}");
            }
            other => panic!("{other:?}"),
        }
        let path = format!("{}/model.gguf", "d".repeat(990));
        assert_eq!(path.len(), 1001);
        let none = Gguf::new().string("general.architecture", "llama").bytes();
        let listed = cached(&cache, &repo, &[(path.as_str(), &none)]);
        match file_type_of(&cache, &repo, &listed).unwrap() {
            KeptFileType::Refused(why) => {
                assert!(why.len() <= REFUSAL_BOUND, "{} bytes", why.len());
                assert!(
                    why.starts_with("...")
                        && why.ends_with("/model.gguf's header names no general.file_type"),
                    "{why}"
                );
            }
            other => panic!("{other:?}"),
        }
        let long_cause = format!("'s header is not read: {}", "\u{e9}".repeat(700));
        let cut = refusal("short.gguf", &long_cause);
        assert!(
            cut.len() <= REFUSAL_BOUND && cut.ends_with("..."),
            "{} bytes",
            cut.len()
        );
        assert_eq!(refusal("a.gguf", "'s cause"), "a.gguf's cause");
    }

    /// **A blob not of its file's size is refused**, and so is a part
    /// missing from the split, and a hash the stop ends gives no digest.
    #[test]
    fn a_blob_not_of_its_size_or_a_part_missing_is_refused() {
        let dir = crate::test_dir::tempdir().unwrap();
        let cache = Cache::at(dir.path()).unwrap();
        let repo = RepoId::parse("org/split").unwrap();
        let mut listed = cached(&cache, &repo, &[("lone.gguf", b"abc")]);
        listed[0].size = 4;
        assert!(identity_of(&cache, &repo, &listed, &AtomicBool::new(false)).is_err());
        let half = cached(&cache, &repo, &[("m-00001-of-00002.gguf", b"abc")]);
        assert!(identity_of(&cache, &repo, &half, &AtomicBool::new(false)).is_err());
        let whole = cached(&cache, &repo, &[("lone.gguf", b"abc")]);
        let stopped = identity_of(&cache, &repo, &whole, &AtomicBool::new(true));
        assert!(stopped.is_err(), "a stop ends the hash");
    }
}
