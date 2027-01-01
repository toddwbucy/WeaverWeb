//! conforms: web-authorization-goes-to-hugging-face-alone
//! conforms: web-every-download-names-the-commit
//! conforms: web-no-file-takes-its-blobs-name-before-its-digest-matches
//! conforms: web-a-pull-asked-through-an-account-never-runs-without-its-token
//! conforms: web-the-free-space-is-checked-against-what-the-run-has-yet-to-write
//! conforms: web-a-server-that-answers-a-range-with-the-whole-body-restarts-the-file
//! conforms: web-an-admins-cancel-stops-the-running-pull-and-keeps-its-partial
//!
//! **The puller** (Spec 2.15): one task that runs the pull the store names
//! `running`, file after file, then takes the oldest `queued` one, and waits
//! for the next ask where none waits. One pull runs at a time, so a pull of
//! one model fills the link alone and the free-space check stays true, and
//! an ask never waits for the one that runs. **A pull running when the server stops resumes at the
//! next start**: the task's first act is to read the running pull, and a
//! file's partial resumes by range after its bytes are hashed again. **The
//! account is read again before each file and each retry**, so a pull
//! whose account is disconnected or replaced stops there. **An admin's
//! cancel stops the running pull** at its next read or wait, its partial
//! kept for a later pull to resume.
//!
//! **A file's pull takes six steps.** Its names are checked. A blob that
//! stands and hashes right is recorded as found. The free space is checked
//! against what remains. The file is fetched through the commit, with
//! `Authorization` on Hugging Face's own origin alone (`Client::authorized`),
//! every redirect followed by this module and none by the client. The
//! partial is written while it is hashed. The digest is compared, and only
//! a match renames the partial to its blob and links the snapshot.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{CONTENT_RANGE, LOCATION, RANGE};
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio::sync::{Notify, watch};

use super::cache::{Cache, Hasher, hash_from_start};
use super::seal::SealKey;
use super::{Client, RepoFile, RepoId, Token, is_commit, is_repo_path};
use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::model_pull::{Pull, PullFile, Source};
use crate::surfaces::hugging_face::bytes;

/// The bound on a fetch's answer and on each read of its body: past it the
/// read is a stall, retried by range.
pub const STALL: Duration = Duration::from_secs(60);

/// How many stalls or cuts a file survives before its pull fails.
pub const RETRIES: u32 = 5;

/// The pause before a file's next fetch after a stall, a cut or an answer
/// asking for one later, times the setbacks so far.
pub const BACKOFF: Duration = Duration::from_secs(5);

/// **How long an idle puller waits before it reads the store again**,
/// woken or not: a pull whose ask's commit answer was lost may land with
/// nothing to wake the puller for it.
pub const IDLE_RECHECK: Duration = Duration::from_secs(15);

/// **How many pulls download at once by default** (Spec 2.15; the
/// operator's ruling of 2026-11-29), `model_pulls_at_once` in the config.
pub const PULLS_AT_ONCE: usize = 3;

/// The most `model_pulls_at_once` may be, as the queue holds eight.
pub const MAX_PULLS_AT_ONCE: usize = 8;

/// How many redirects a fetch follows.
const REDIRECTS: usize = 5;

/// How often a file's progress is written: every this many bytes.
const PROGRESS_EVERY: u64 = 8 << 20;

/// The puller's bounds and its free-space seam.
#[derive(Clone)]
pub struct Settings {
    pub stall: Duration,
    pub retries: u32,
    pub backoff: Duration,
    /// The bytes free where a repository's blobs are written.
    pub free_space: fn(&Path) -> io::Result<u64>,
    /// How long an idle puller waits before it reads the store again.
    pub idle_recheck: Duration,
    /// **How many pulls download at once**, and how many checks run at
    /// once apart from them, 1 to [`MAX_PULLS_AT_ONCE`].
    pub at_once: usize,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            stall: STALL,
            retries: RETRIES,
            backoff: BACKOFF,
            free_space: Cache::free_space,
            idle_recheck: IDLE_RECHECK,
            at_once: PULLS_AT_ONCE,
        }
    }
}

struct Inner {
    store: Store,
    client: Client,
    cache: Cache,
    authority_dir: PathBuf,
    settings: Settings,
    wake: Notify,
    /// **The word that a pull was verified**, which the base's identity
    /// waits on (Spec 6.2): a word left with no waiter is kept for the
    /// next wait.
    verified: Arc<Notify>,
    /// **Every pull an admin's cancel ended, or may have ended where its
    /// answer was lost**, that the puller may still be in, which the running
    /// pull watches. A set, so a later cancel never undoes an earlier one.
    /// An id is removed when the puller leaves its pull, and every id when
    /// the store shows nothing running: the page signals a cancel only for a
    /// pull it read running, and a pull that no longer runs never runs
    /// again, so the clear drops no id of a pull the puller may yet take.
    cancel: watch::Sender<HashSet<String>>,
    task: std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// **The pulls a task of the puller's holds**, each at its stage: a
    /// pull is held by one task at a time.
    held: std::sync::Mutex<HashMap<String, Stage>>,
    /// The tasks the dispatcher spawned, stopped with it.
    tasks: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>>,
    /// **The puller stopped**: set before its tasks are aborted, and read
    /// under `tasks`' lock before a task is spawned, so no task spawned
    /// after the stop's drain outlives it.
    stopped: std::sync::atomic::AtomicBool,
    /// **The blobs whose check failed**, by repository and identity, with
    /// the fingerprint the check read: a blob standing as it stood then is
    /// not hashed again, since its bytes are still the wrong ones, and one
    /// renamed into place since, a new file, is.
    failed_checks: std::sync::Mutex<HashMap<(String, String), String>>,
    /// How many cancels were signalled, for the tests: a signal the worker
    /// has already acted on leaves no id in `cancel`, and this count stays.
    #[cfg(test)]
    cancels_signalled: std::sync::atomic::AtomicUsize,
}

/// **What a task of the puller's does with its pull** (Spec 2.15): checks
/// its found parts, apart from the download slots, or downloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Checking,
    Downloading,
}

/// The puller: its task and the seam an ask wakes it through.
#[derive(Clone)]
pub struct Puller {
    inner: Arc<Inner>,
}

/// Why a pull ended before its last file, or why its run paused.
enum Ended {
    /// The pull failed, for the reason given, written on its row.
    Failed(String),
    /// The store could not be reached: the pull stays `running`, and the
    /// task tries again after a pause.
    Store(anyhow::Error),
    /// An admin's cancel ended the pull, whose row says so already.
    Cancelled,
    /// **Another download holds the file's partial**: the pull stays
    /// `running`, and the task takes it again after a pause, never writing
    /// beside the other.
    Waits(String),
}

impl From<anyhow::Error> for Ended {
    fn from(e: anyhow::Error) -> Ended {
        Ended::Store(e)
    }
}

fn failed(reason: impl Into<String>) -> Ended {
    Ended::Failed(reason.into())
}

/// Why a fetch did not answer with its body.
enum Fetch {
    Failed(String),
    Retry,
}

impl Puller {
    /// **The puller started**: its task reads the running pull first, so
    /// one the server's stop interrupted resumes here.
    ///
    /// **Its cache is a value** (Spec 2.15): the server always holds one,
    /// so a puller with none is not built, and the compiler says so:
    ///
    /// ```compile_fail,E0308
    /// use weaver_web::hugging_face::{Client, pull::{Puller, Settings}};
    /// # fn f(store: weaver_web::store::Store, client: Client) {
    /// Puller::start(store, client, None, "/authority".into(), Settings::default());
    /// # }
    /// ```
    ///
    /// The same call with a cache compiles, which is the pin's other half:
    ///
    /// ```no_run
    /// use weaver_web::hugging_face::{Client, cache::Cache, pull::{Puller, Settings}};
    /// # fn f(store: weaver_web::store::Store, client: Client, cache: Cache) {
    /// Puller::start(store, client, cache, "/authority".into(), Settings::default());
    /// # }
    /// ```
    pub fn start(
        store: Store,
        client: Client,
        cache: Cache,
        authority_dir: PathBuf,
        settings: Settings,
    ) -> Puller {
        let inner = Arc::new(Inner {
            store,
            client,
            cache,
            authority_dir,
            settings,
            wake: Notify::new(),
            verified: Arc::new(Notify::new()),
            cancel: watch::Sender::new(HashSet::new()),
            task: std::sync::Mutex::new(None),
            held: std::sync::Mutex::new(HashMap::new()),
            tasks: std::sync::Mutex::new(Vec::new()),
            stopped: std::sync::atomic::AtomicBool::new(false),
            failed_checks: std::sync::Mutex::new(HashMap::new()),
            #[cfg(test)]
            cancels_signalled: std::sync::atomic::AtomicUsize::new(0),
        });
        let task = tokio::spawn(work(inner.clone()));
        *inner.task.lock().unwrap() = Some(task);
        Puller { inner }
    }

    /// **The cache** (Spec 2.15): the directory `model_cache` names, or
    /// its default. A value: the server always holds one, checked at its
    /// start.
    pub fn cache(&self) -> &Cache {
        &self.inner.cache
    }

    /// **How many pulls download at once**, as the dispatcher bounds them.
    pub fn at_once(&self) -> usize {
        self.inner.settings.at_once.clamp(1, MAX_PULLS_AT_ONCE)
    }

    /// **The word each verified pull leaves**, for the base's identity to
    /// wait on (Spec 6.2).
    pub fn verified(&self) -> Arc<Notify> {
        self.inner.verified.clone()
    }

    /// The task stopped where it stands, as the server's stop stops it. A
    /// partial stays on disk for the next start.
    pub fn stop(&self) {
        self.inner
            .stopped
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(task) = self.inner.task.lock().unwrap().take() {
            task.abort();
        }
        for task in self.inner.tasks.lock().unwrap().drain(..) {
            task.abort();
        }
    }

    /// **The running pull told of its cancel**, once the cancel's row is
    /// written or where the write's answer was lost, since it may have
    /// landed: it stops at its next read or wait, and its partial stays. A
    /// pull the store still runs is taken again from its partial.
    pub fn cancel(&self, pull_id: &str) {
        #[cfg(test)]
        self.inner
            .cancels_signalled
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.cancel.send_modify(|ids| {
            ids.insert(pull_id.to_owned());
        });
    }

    /// How many cancelled pulls the puller holds, for the pull's tests,
    /// which build with the `passkeys` feature alone.
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn cancels_held(&self) -> usize {
        self.inner.cancel.borrow().len()
    }

    /// How many cancels were ever signalled to the puller, for the pull's
    /// tests: unlike [`Puller::cancels_held`], a signal the worker already
    /// acted on and cleared still counts.
    #[cfg(all(test, feature = "passkeys"))]
    pub(crate) fn cancels_signalled(&self) -> usize {
        self.inner
            .cancels_signalled
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// **An admin's ask of a pull**, after its first record: the rows
    /// written in the admin's transaction with the `ok` outcome, then the
    /// task woken. Refused where a file's path is out of its shape or no
    /// file is asked, and where the queue is full.
    #[allow(clippy::too_many_arguments)]
    pub async fn ask(
        &self,
        admin: &str,
        session_id: i64,
        first: &str,
        pull_id: &str,
        repo: &RepoId,
        commit: &str,
        account: Option<&str>,
        files: &[RepoFile],
    ) -> anyhow::Result<Result<(), Refusal>> {
        self.ask_with(commit, files, None, || {
            self.inner.store.ask_pull(
                admin, session_id, first, pull_id, repo, commit, account, files,
            )
        })
        .await
    }

    /// **An ask of a pull whose rows `write` lands**, after its first
    /// record: the setup's pick writes its pull with its role's row in one
    /// transaction (Spec 6.2), and the cache's page writes it alone.
    /// Refused before `write` where a file's path is out of its shape or no
    /// file is asked, and by `write` where the queue is full. Every answer of `write` wakes the puller. **A pull the
    /// write replaced** is told of its cancel before the wake, so its task
    /// stops before the new pull is dispatched: where the write landed and
    /// the row reads `cancelled`, or the row could not be read back (#263's
    /// review); and **where the write's outcome is unknown, without a
    /// read-back** (#282's review), since its COMMIT may still be in
    /// flight, a read-back could read the row as it stood, and the commit
    /// would land after it with no cancel sent. A cancel of a
    /// pull that still runs stops its task once, and the pull is taken
    /// again from its partial, so a read that fails costs a resume where a
    /// skipped cancel would leave a replaced download running to its end.
    pub async fn ask_with<F, Fut>(
        &self,
        commit: &str,
        files: &[RepoFile],
        replaced: Option<&str>,
        write: F,
    ) -> anyhow::Result<Result<(), Refusal>>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = anyhow::Result<Result<(), Refusal>>>,
    {
        if !is_commit(commit) {
            return Ok(Err(Refusal::Name(
                "a pull names a 40-hex commit and never a branch".into(),
            )));
        }
        if files.is_empty() {
            return Ok(Err(Refusal::Name("a pull names at least one file".into())));
        }
        if let Some(file) = files.iter().find(|f| !is_repo_path(&f.path)) {
            return Ok(Err(Refusal::Name(format!(
                "{:?} is not a file's path in a repository",
                file.path
            ))));
        }
        let written = write().await;
        if let Some(replaced) = replaced
            && !matches!(written, Ok(Err(_)))
        {
            let cancelled = if crate::store::commit::outcome_unknown(&written) {
                true
            } else {
                match read_back(&self.inner.store, replaced).await {
                    Ok(pull) => pull.is_some_and(|p| p.state == "cancelled"),
                    Err(e) => {
                        tracing::warn!(
                            "the pull {replaced} a pick replaced could not be read back, so its task is told of a cancel: {e:#}"
                        );
                        true
                    }
                }
            };
            if cancelled {
                self.cancel(replaced);
            }
        }
        // Every answer wakes the puller, which acts on the store's rows
        // alone: a commit whose answer was lost may have landed.
        self.inner.wake.notify_one();
        written
    }
}

/// **The dispatcher** (Spec 2.15; the operator's ruling of 2026-11-29 that
/// several downloads run at once): each round takes up a running pull no
/// task holds, as a restart finds one, while fewer than `at_once`
/// download, starts the checks of the queued
/// pulls, at most `at_once` at once and apart from the download slots, and
/// gives the oldest checked pulls a download slot each, while fewer than
/// `at_once` download and the free space allows. Woken by an ask and by
/// every task's end, or within `idle_recheck`.
async fn work(inner: Arc<Inner>) {
    loop {
        if let Err(e) = dispatch(&inner).await {
            tracing::error!("the puller could not read its pulls: {e:#}");
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        if let Err(e) = prune_cancels(&inner).await {
            tracing::error!("the puller could not read its cancelled pulls: {e:#}");
        }
        // Woken, or the store read again within `idle_recheck`: a pull
        // whose ask's commit outlasted its read-back lands after the ask's
        // wake, with nothing else to wake the puller.
        let _ = tokio::time::timeout(inner.settings.idle_recheck, inner.wake.notified()).await;
    }
}

/// **The replaced pull read back** after a pick's write, failing where a
/// test asks it to.
async fn read_back(store: &Store, pull_id: &str) -> anyhow::Result<Option<Pull>> {
    #[cfg(test)]
    if READ_BACK_FAILS.with(|f| f.get()) {
        anyhow::bail!("the read-back failed, as the test asked");
    }
    store.pull(pull_id).await
}

#[cfg(test)]
thread_local! {
    /// A test's read-back of a replaced pull made to fail, on its thread.
    pub(crate) static READ_BACK_FAILS: std::cell::Cell<bool> =
        const { std::cell::Cell::new(false) };
}

/// How many pulls the puller's tasks hold at `stage`.
fn holding(inner: &Inner, stage: Stage) -> usize {
    inner
        .held
        .lock()
        .unwrap()
        .values()
        .filter(|s| **s == stage)
        .count()
}

/// `pull_id` held at `stage`, where no task holds it: whether it was.
fn hold(inner: &Inner, pull_id: &str, stage: Stage) -> bool {
    let mut held = inner.held.lock().unwrap();
    if held.contains_key(pull_id) {
        return false;
    }
    held.insert(pull_id.to_owned(), stage);
    true
}

/// **A task leaves its pull**: the hold and any cancel of it dropped, and
/// the dispatcher woken to fill the place.
fn leave(inner: &Inner, pull_id: &str) {
    inner.held.lock().unwrap().remove(pull_id);
    inner.cancel.send_if_modified(|ids| ids.remove(pull_id));
    inner.wake.notify_one();
}

/// **A task spawned for a pull**, where the puller is not stopped; the
/// stop reads under the same lock, so it aborts every task it does not
/// keep from starting.
fn spawn(inner: &Arc<Inner>, task: impl std::future::Future<Output = ()> + Send + 'static) {
    let mut tasks = inner.tasks.lock().unwrap();
    if inner.stopped.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    tasks.retain(|t| !t.is_finished());
    tasks.push(tokio::spawn(task));
}

/// **A task's hold on its pull, given back however the task ends**: a
/// panic included, which would otherwise keep the pull and its slot held
/// until the server restarts.
struct Leaving {
    inner: Arc<Inner>,
    pull_id: String,
}

impl Drop for Leaving {
    fn drop(&mut self) {
        leave(&self.inner, &self.pull_id);
    }
}

/// Why a pull waits whose folder, free space or row could not be read.
pub(crate) const CANNOT_START: &str =
    "waits: this server could not make ready for it, and its log says why. It is tried again";

/// One round of the dispatcher (its doc on [`work`]).
async fn dispatch(inner: &Arc<Inner>) -> anyhow::Result<()> {
    let at_once = inner.settings.at_once.clamp(1, MAX_PULLS_AT_ONCE);
    // **A running pull is taken up only within `at_once`** (#263's
    // review): a restart with fewer slots than pulls left running resumes
    // the oldest and leaves the rest to later rounds. Their rows still run,
    // so `start_pull` takes no queued pull past them.
    for pull in inner.store.running_pulls().await? {
        if holding(inner, Stage::Downloading) >= at_once {
            break;
        }
        if hold(inner, &pull.pull_id, Stage::Downloading) {
            spawn(inner, download_task(inner.clone(), pull));
        }
    }
    for pull in inner.store.unchecked_pulls().await? {
        if holding(inner, Stage::Checking) >= at_once {
            break;
        }
        if hold(inner, &pull.pull_id, Stage::Checking) {
            spawn(inner, check_task(inner.clone(), pull));
        }
    }
    // **A waiting pull holds no other back** (the fix round of
    // 2026-11-29): one that waits for space or for another's file says so
    // and is passed over, and the next checked pull that can run takes the
    // slot.
    for pull in inner.store.checked_pulls().await? {
        if holding(inner, Stage::Downloading) >= at_once {
            break;
        }
        if inner.held.lock().unwrap().contains_key(&pull.pull_id) {
            continue;
        }
        // **An error of one pull is that pull's own reason to wait** (#699): its
        // folder that cannot be made holds no other back. A store that fails
        // here fails the write below too, which ends the round.
        let why = match wants_space(inner, &pull).await {
            Ok(why) => why,
            Err(e) => {
                tracing::warn!("the pull {} cannot start yet: {e:#}", pull.pull_id);
                Some(CANNOT_START.to_owned())
            }
        };
        if why != pull.waiting_for {
            inner
                .store
                .pull_waits(&pull.pull_id, why.as_deref())
                .await?;
        }
        if why.is_some() || !hold(inner, &pull.pull_id, Stage::Downloading) {
            continue;
        }
        match inner.store.start_pull(&pull.pull_id, at_once).await {
            Ok(true) => spawn(inner, download_task(inner.clone(), pull)),
            Ok(false) => {
                inner.held.lock().unwrap().remove(&pull.pull_id);
                break;
            }
            Err(e) => {
                inner.held.lock().unwrap().remove(&pull.pull_id);
                return Err(e);
            }
        }
    }
    Ok(())
}

/// **Cancels of pulls that have ended dropped**: an id no task holds whose
/// row no longer waits or runs. One whose row still waits or runs, its
/// cancel's write lost, stays, so the task that takes it stops once and
/// leaves it, and the pull is taken again from where it stands.
async fn prune_cancels(inner: &Inner) -> anyhow::Result<()> {
    let ids: Vec<String> = inner.cancel.borrow().iter().cloned().collect();
    for id in ids {
        if inner.held.lock().unwrap().contains_key(&id) {
            continue;
        }
        let live = inner
            .store
            .pull(&id)
            .await?
            .is_some_and(|p| matches!(p.state.as_str(), "queued" | "running"));
        if !live {
            inner.cancel.send_if_modified(|ids| ids.remove(&id));
        }
    }
    Ok(())
}

/// **The bytes a pull still owes the cache**: each file not yet verified,
/// less what its partial holds, a blob two paths share counted once.
fn still_owed(cache: &Cache, repo: &RepoId, files: &[PullFile]) -> u64 {
    let mut counted = HashSet::new();
    files
        .iter()
        .filter(|f| f.source.is_none() && counted.insert(f.file.blob().to_owned()))
        .map(|f| {
            let held = cache
                .incomplete(repo, f.file.blob())
                .ok()
                .and_then(|p| std::fs::symlink_metadata(p).ok())
                .filter(|m| m.is_file())
                .map_or(0, |m| m.len());
            f.file.size.saturating_sub(held)
        })
        .fold(0, u64::saturating_add)
}

/// **Why `pull` waits for its download slot**, or none (Spec 2.15):
///
/// - **a file another pull still downloads**, its row running or its task
///   still holding it, the same blob of the same
///   repository, since its partial is the one file both would write: the
///   pull waits for that one to end, then finds the blob by its kept check;
/// - **the space**: a pull takes a download slot only where the free space,
///   less the bytes the running pulls still owe, covers its own. With
///   nothing running it is never held back here: its step 3 refuses it
///   with its reason where the disk is too small.
async fn wants_space(inner: &Inner, pull: &Pull) -> anyhow::Result<Option<String>> {
    let cache = &inner.cache;
    let Some(repo) = RepoId::parse(&pull.repository) else {
        return Ok(None);
    };
    let mine = inner.store.pull_files(&pull.pull_id).await?;
    let blobs_of = |files: &[PullFile]| -> HashSet<String> {
        files
            .iter()
            .filter(|f| f.source.is_none())
            .map(|f| f.file.blob().to_owned())
            .collect()
    };
    let wanted = blobs_of(&mine);
    // **Every download a task still holds**, not only the rows that run
    // (the fix round of 2026-11-29): a re-pick writes the pull it replaces
    // `cancelled` before its task hears the cancel, and that task may still
    // write the partial this pull would open.
    let mut downloading = inner.store.running_pulls().await?;
    let held: Vec<String> = inner
        .held
        .lock()
        .unwrap()
        .iter()
        .filter(|(id, stage)| **stage == Stage::Downloading && **id != pull.pull_id)
        .map(|(id, _)| id.clone())
        .collect();
    for id in held {
        if !downloading.iter().any(|p| p.pull_id == id)
            && let Some(still) = inner.store.pull(&id).await?
        {
            downloading.push(still);
        }
    }
    let mut owed = 0u64;
    for running in downloading {
        let Some(theirs) = RepoId::parse(&running.repository) else {
            continue;
        };
        let files = inner.store.pull_files(&running.pull_id).await?;
        if theirs == repo && !blobs_of(&files).is_disjoint(&wanted) {
            return Ok(Some(format!(
                "waits for the download {} of the same file to end, then finds it in the cache",
                running.pull_id
            )));
        }
        owed = owed.saturating_add(still_owed(cache, &theirs, &files));
    }
    if owed == 0 {
        return Ok(None);
    }
    let need = still_owed(cache, &repo, &mine);
    let blobs = cache.blobs(&repo);
    cache.ensure_dir(&blobs)?;
    let free = (inner.settings.free_space)(&blobs)?;
    Ok((free.saturating_sub(owed) < need).then(|| {
        format!(
            "waits for space: {} still owed to the downloads that run, and it needs {} of the {} free",
            bytes(owed),
            bytes(need),
            bytes(free)
        )
    }))
}

/// **A pull's check stage**, on a task of its own: its found parts checked
/// and recorded, and each other part marked to be fetched. A pull whose
/// every part was found ends verified here and takes no download slot.
async fn check_task(inner: Arc<Inner>, pull: Pull) {
    let _leaving = Leaving {
        inner: inner.clone(),
        pull_id: pull.pull_id.clone(),
    };
    match check(&inner, &pull).await {
        Ok(true) => finish(&inner, &pull, None).await,
        Ok(false) => {
            while let Err(e) = inner.store.pull_checked(&pull.pull_id).await {
                tracing::error!(
                    "the check of the pull {} was not written: {e:#}",
                    pull.pull_id
                );
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
        }
        Err(Ended::Failed(reason)) => {
            tracing::warn!("the pull {} failed: {reason}", pull.pull_id);
            finish(&inner, &pull, Some(&reason)).await;
        }
        Err(Ended::Store(e)) => {
            tracing::error!(
                "the check of the pull {} paused on the store: {e:#}",
                pull.pull_id
            );
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        Err(Ended::Cancelled) => {
            tracing::info!("the pull {} stopped at an admin's cancel", pull.pull_id);
        }
        Err(Ended::Waits(why)) => {
            tracing::info!("the pull {} waits: {why}", pull.pull_id);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

/// **A pull's download**, on a task of its own holding a download slot.
async fn download_task(inner: Arc<Inner>, pull: Pull) {
    let _leaving = Leaving {
        inner: inner.clone(),
        pull_id: pull.pull_id.clone(),
    };
    #[cfg(test)]
    {
        let mut panics = PANIC_NEXT_DOWNLOAD.lock().unwrap();
        if let Some(at) = panics.iter().position(|root| root == inner.cache.root()) {
            panics.remove(at);
            drop(panics);
            panic!("a test's panic in the pull {}'s download", pull.pull_id);
        }
    }
    match run(&inner, &pull).await {
        Ok(()) => finish(&inner, &pull, None).await,
        Err(Ended::Failed(reason)) => {
            tracing::warn!("the pull {} failed: {reason}", pull.pull_id);
            finish(&inner, &pull, Some(&reason)).await;
        }
        Err(Ended::Store(e)) => {
            tracing::error!("the pull {} paused on the store: {e:#}", pull.pull_id);
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        Err(Ended::Cancelled) => {
            tracing::info!("the pull {} stopped at an admin's cancel", pull.pull_id);
        }
        Err(Ended::Waits(why)) => {
            tracing::info!("the pull {} waits: {why}", pull.pull_id);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
}

/// **A test's panic in the next download task over a cache**, by the
/// cache's root, once, to show its hold is given back. Each test's cache is
/// a directory of its own, so a test panics its own task alone.
#[cfg(test)]
pub(crate) static PANIC_NEXT_DOWNLOAD: std::sync::Mutex<Vec<PathBuf>> =
    std::sync::Mutex::new(Vec::new());

/// The cache and the repository a pull runs against, and its commit
/// checked.
fn prepared<'a>(inner: &'a Inner, pull: &Pull) -> Result<(&'a Cache, RepoId), Ended> {
    let cache = &inner.cache;
    let repo = RepoId::parse(&pull.repository)
        .ok_or_else(|| failed("the pull's repository is not of its shape"))?;
    if !is_commit(&pull.commit) {
        return Err(failed("the pull names no commit"));
    }
    Ok((cache, repo))
}

/// **The check stage's work**: step 1 and step 2 for each file not yet
/// verified. Whether every part was found.
async fn check(inner: &Inner, pull: &Pull) -> Result<bool, Ended> {
    let (cache, repo) = prepared(inner, pull)?;
    let cancel = inner.cancel.subscribe();
    let files = inner.store.pull_files(&pull.pull_id).await?;
    let mut every = true;
    for done in files.iter().filter(|f| f.source.is_none()) {
        let file = &done.file;
        still_live(inner, &cancel, pull).await?;
        if !is_repo_path(&file.path) {
            return Err(failed(format!(
                "{:?} is not a file's path in a repository",
                file.path
            )));
        }
        let blobs = cache.blobs(&repo);
        cache
            .ensure_dir(&blobs)
            .map_err(|e| failed(format!("{}: {e:#}", file.path)))?;
        if done.fetching {
            every = false;
            continue;
        }
        match found(inner, cache, &repo, pull, file, &cancel).await? {
            Some(sha256) => {
                inner
                    .store
                    .pull_file_done(&pull.pull_id, &file.path, &sha256, Source::Found)
                    .await?;
            }
            None => {
                inner
                    .store
                    .pull_file_fetching(&pull.pull_id, &file.path)
                    .await?;
                every = false;
            }
        }
    }
    Ok(every)
}

async fn finish(inner: &Inner, pull: &Pull, reason: Option<&str>) {
    while let Err(e) = inner.store.pull_finished(&pull.pull_id, reason).await {
        tracing::error!(
            "the end of the pull {} was not written: {e:#}",
            pull.pull_id
        );
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
    if reason.is_none() {
        inner.verified.notify_one();
    }
}

/// The account's token, where one is connected and its seal opens.
/// **The token the pull runs with**: none for a pull asked without an
/// account, and for one asked with an account, that account's token, or the
/// pull fails, since a pull whose record names an account never runs
/// without its token.
async fn token(inner: &Inner, pull: &Pull) -> Result<Option<Token>, Ended> {
    let Some(asked) = &pull.account else {
        return Ok(None);
    };
    let Some(row) = inner.store.hugging_face_account().await? else {
        return Err(failed(format!(
            "the pull was asked through the account {asked}, which is disconnected"
        )));
    };
    if row.account != *asked {
        return Err(failed(format!(
            "the pull was asked through the account {asked}, and {} is connected",
            row.account
        )));
    }
    let key = SealKey::load(&inner.authority_dir)
        .map_err(|e| failed(format!("the seal key could not be read: {e:#}")))?
        .ok_or_else(|| failed("the console holds no seal key, so the token cannot be opened"))?;
    key.open(&row.sealed).map(Some).ok_or_else(|| {
        failed("the account's token does not open under the seal key, so connect it again")
    })
}

async fn run(inner: &Inner, pull: &Pull) -> Result<(), Ended> {
    let (cache, repo) = prepared(inner, pull)?;
    let mut cancel = inner.cancel.subscribe();
    let files = inner.store.pull_files(&pull.pull_id).await?;
    let pending: Vec<&PullFile> = files.iter().filter(|f| f.source.is_none()).collect();
    for (at, done) in pending.iter().enumerate() {
        let file = &done.file;
        still_live(inner, &cancel, pull).await?;
        // The account read again before each file.
        let token = token(inner, pull).await?;
        // Step 1: every name checked before any write.
        if !is_repo_path(&file.path) {
            return Err(failed(format!(
                "{:?} is not a file's path in a repository",
                file.path
            )));
        }
        let blobs = cache.blobs(&repo);
        cache
            .ensure_dir(&blobs)
            .map_err(|e| failed(format!("{}: {e:#}", file.path)))?;
        // Step 2: a blob that stands and hashes right is found. **A
        // standing blob of the file's size is checked even where the check
        // stage found it wanting** (the fix round of 2026-11-29): a blob
        // another pull renamed into place while this one waited, whose
        // kept check was never written, is found and not fetched from
        // zero. A blob of another size, or none, is never hashed, and one
        // standing as it stood at a failed check is not hashed again.
        if let Some(sha256) = found(inner, cache, &repo, pull, file, &cancel).await? {
            inner
                .store
                .pull_file_done(&pull.pull_id, &file.path, &sha256, Source::Found)
                .await?;
            continue;
        }
        if !done.fetching {
            inner
                .store
                .pull_file_fetching(&pull.pull_id, &file.path)
                .await?;
        }
        // Step 3: the free space against every byte that remains.
        let remaining = remaining(cache, &repo, &pending[at..]);
        let free = (inner.settings.free_space)(&blobs)
            .map_err(|e| failed(format!("the cache's free space could not be read: {e}")))?;
        if free < remaining {
            return Err(failed(format!(
                "the cache needs {} free for what remains and has {}",
                bytes(remaining),
                bytes(free)
            )));
        }
        // Steps 4 to 6.
        let sha256 = download(inner, cache, &repo, pull, file, token, &mut cancel).await?;
        inner
            .store
            .pull_file_done(&pull.pull_id, &file.path, &sha256, Source::Downloaded)
            .await?;
    }
    Ok(())
}

/// **The bytes that remain**, over the file at hand and the files after
/// it, the ones this run has yet to verify: each less what its partial
/// holds, and a later file whose blob stands at its size counting nothing,
/// since step 2 finds it. The file at hand counts whole less its partial,
/// since step 2 has just found its blob missing or not hashing right. **A
/// blob two paths share counts once**, since the blob and its partial are
/// named by its identity and step 2 finds it for the second path.
fn remaining(cache: &Cache, repo: &RepoId, rest: &[&PullFile]) -> u64 {
    let regular = |path: anyhow::Result<PathBuf>| {
        path.ok()
            .and_then(|p| std::fs::symlink_metadata(p).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
    };
    let mut counted = HashSet::new();
    rest.iter()
        .enumerate()
        .map(|(at, f)| {
            let id = f.file.blob();
            if !counted.insert(id) {
                return 0;
            }
            if at > 0 && regular(cache.blob(repo, id)) == Some(f.file.size) {
                return 0;
            }
            let held = regular(cache.incomplete(repo, id)).unwrap_or(0);
            f.file.size.saturating_sub(held)
        })
        .sum()
}

/// Whether an admin's cancel has ended `pull`.
fn is_cancelled(cancel: &watch::Receiver<HashSet<String>>, pull: &Pull) -> bool {
    cancel.borrow().contains(&pull.pull_id)
}

/// **Whether `pull` may go on**: no cancel signalled and its row still queued or
/// running. **The row is read before each file and each retry**, as the account
/// is, since a cancel whose answer was lost may land after the puller took the
/// pull again, with no further signal (#132).
async fn still_live(
    inner: &Inner,
    cancel: &watch::Receiver<HashSet<String>>,
    pull: &Pull,
) -> Result<(), Ended> {
    if is_cancelled(cancel, pull) {
        return Err(Ended::Cancelled);
    }
    let live = inner
        .store
        .pull(&pull.pull_id)
        .await?
        .is_some_and(|p| matches!(p.state.as_str(), "queued" | "running"));
    if live { Ok(()) } else { Err(Ended::Cancelled) }
}

/// **Answers once an admin's cancel ends `pull`**, and never where the
/// puller is gone.
async fn cancelled(cancel: &mut watch::Receiver<HashSet<String>>, pull: &Pull) {
    let ended = cancel
        .wait_for(|ids| ids.contains(&pull.pull_id))
        .await
        .is_ok();
    if !ended {
        std::future::pending::<()>().await;
    }
}

/// **A blob's fingerprint**: its device, inode, size, modification time
/// and change time, which any write to the file, its replacement or its
/// rename moves (migration `0036`).
fn fingerprint(meta: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    format!(
        "{}:{}:{}:{}.{}:{}.{}",
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.mtime(),
        meta.mtime_nsec(),
        meta.ctime(),
        meta.ctime_nsec()
    )
}

/// **The blobs step 2 hashed**, for the tests alone, by path: a test reads
/// whether a found blob was read again or its kept check served.
#[cfg(test)]
pub(crate) static HASHED_BLOBS: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// **Step 2**: the file's blob, where it stands as a regular file of the
/// file's size and hashes to its identity, linked from the snapshot and
/// answered with its SHA-256. **A blob whose fingerprint is the one its
/// kept check read is not read again** (the operator's walk notes of
/// 2026-11-29): the kept SHA-256 answers, so a model a second setup picks
/// costs one stat and one row. Any other fingerprint hashes the blob and
/// keeps its check. A blob that does not hash right is not trusted, and the
/// file is fetched again. A cancel that lands during the check stops the
/// file once the check finishes, before the link.
async fn found(
    inner: &Inner,
    cache: &Cache,
    repo: &RepoId,
    pull: &Pull,
    file: &RepoFile,
    cancel: &watch::Receiver<HashSet<String>>,
) -> Result<Option<String>, Ended> {
    let store = &inner.store;
    let id = file.blob().to_owned();
    let mut blob = match cache.open(repo, &id) {
        Ok(blob) => blob,
        Err(_) => return Ok(None),
    };
    let print = match blob.metadata() {
        Ok(meta) if meta.len() == file.size => fingerprint(&meta),
        _ => return Ok(None),
    };
    let kept = store.blob_check(&repo.to_string(), &id).await?;
    if let Some((_, sha256)) = kept.filter(|(was, sha256)| {
        *was == print && file.sha256.as_ref().is_none_or(|want| want == sha256)
    }) {
        if is_cancelled(cancel, pull) {
            return Err(Ended::Cancelled);
        }
        cache
            .link(repo, &pull.commit, &file.path, &id)
            .map_err(|e| failed(format!("{}: {e:#}", file.path)))?;
        return Ok(Some(sha256));
    }
    let failed_key = (repo.to_string(), id.clone());
    if inner.failed_checks.lock().unwrap().get(&failed_key) == Some(&print) {
        return Ok(None);
    }
    let (size, in_git) = (file.size, file.in_git());
    #[cfg(test)]
    let checked = cache
        .blob(repo, &id)
        .map_err(|e| failed(format!("{e:#}")))?;
    #[cfg(test)]
    HASHED_BLOBS.lock().unwrap().push(checked.clone());
    let hashed = tokio::task::spawn_blocking(move || {
        let digest = hash_from_start(&mut blob, size, in_git);
        #[cfg(test)]
        hold_after_hash(&checked);
        digest
    })
    .await
    .map_err(|e| failed(format!("a blob's check stopped: {e}")))?;
    // A cancel that landed while the check ran stops the file before its
    // link is written or it is recorded (Spec 2.15).
    if is_cancelled(cancel, pull) {
        return Err(Ended::Cancelled);
    }
    let Ok((hasher, _)) = hashed else {
        return Ok(None);
    };
    match hasher.verify(file) {
        Ok(sha256) => {
            cache
                .link(repo, &pull.commit, &file.path, &id)
                .map_err(|e| failed(format!("{}: {e:#}", file.path)))?;
            keep_check(store, repo, &id, &print, &sha256).await;
            inner.failed_checks.lock().unwrap().remove(&failed_key);
            Ok(Some(sha256))
        }
        Err(_) => {
            inner
                .failed_checks
                .lock()
                .unwrap()
                .insert(failed_key, print);
            Ok(None)
        }
    }
}

/// **A blob's check kept**, the fingerprint the check read before it
/// hashed, so a write during the hash leaves a fingerprint the next check
/// does not match. A failure to keep it costs a later read, never this
/// file, so it is logged and the file stands.
async fn keep_check(store: &Store, repo: &RepoId, id: &str, print: &str, sha256: &str) {
    if let Err(e) = store
        .keep_blob_check(&repo.to_string(), id, print, sha256)
        .await
    {
        tracing::warn!("the check of {repo}'s blob {id} was not kept: {e:#}");
    }
}

/// **The partials this process re-hashed**, for the tests alone, as
/// `link::authority`'s faults are: a fixture hashes too fast for a test to
/// time a cancel into it, so a test reads whether a partial was hashed after
/// a cancel. Each test's cache is a directory of its own, so a test reads
/// its own paths whatever runs beside it.
#[cfg(test)]
pub(crate) static HASHED_PARTIALS: std::sync::Mutex<Vec<PathBuf>> =
    std::sync::Mutex::new(Vec::new());

/// **The hashes a test holds once they finish**, by the path hashed or a
/// directory above it: whether the hold was reached, and whether the test
/// has released it. A
/// fixture hashes too fast for a test to time a cancel into it, so a test
/// holds the hash's end as a long hash would, on the blocking thread the
/// hash runs on, within ten seconds.
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub(crate) static HOLD_AFTER_HASH: std::sync::Mutex<
    Vec<(
        PathBuf,
        Arc<(std::sync::atomic::AtomicBool, std::sync::atomic::AtomicBool)>,
    )>,
> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn hold_after_hash(path: &Path) {
    use std::sync::atomic::Ordering;
    let held = HOLD_AFTER_HASH
        .lock()
        .unwrap()
        .iter()
        .find(|(hashed, _)| path.starts_with(hashed))
        .map(|(_, held)| held.clone());
    if let Some(held) = held {
        held.0.store(true, Ordering::SeqCst);
        for _ in 0..1000 {
            if held.1.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// **Steps 4 to 6 for one file**: the partial opened without following a
/// symbolic link and hashed again, fetched by range from what it holds,
/// written while it is hashed, and renamed to its blob only on a match.
/// **Before each retry the account is read again**, and **a cancel stops
/// the file at its next read or wait**, or once a hash under way finishes,
/// before its blob takes its name, the partial flushed and kept.
async fn download(
    inner: &Inner,
    cache: &Cache,
    repo: &RepoId,
    pull: &Pull,
    file: &RepoFile,
    token: Option<Token>,
    cancel: &mut watch::Receiver<HashSet<String>>,
) -> Result<String, Ended> {
    // A cancel that landed during step 2's blob check, or since the loop's
    // own check, starts no partial's hash: only a hash already under way
    // finishes after a cancel (Spec 2.15).
    if is_cancelled(cancel, pull) {
        return Err(Ended::Cancelled);
    }
    let named = |e: &dyn std::fmt::Display| failed(format!("{}: {e}", file.path));
    let partial = cache.incomplete(repo, file.blob()).map_err(|e| named(&e))?;
    let out = open_partial(&partial).map_err(|e| named(&e))?;
    // **One writer per partial** (the fix round of 2026-11-29): an
    // exclusive lock, never waited for, held to the rename by a descriptor
    // of its own, so a second download of the blob waits and never writes
    // beside this one.
    if !lock_partial(&out).map_err(|e| named(&e))? {
        return Err(Ended::Waits(format!(
            "{}: another download writes its partial",
            file.path
        )));
    }
    let locked = out.try_clone().map_err(|e| named(&e))?;
    let done = filled(
        inner,
        cache,
        (repo, pull, file),
        token,
        cancel,
        (partial, out),
    )
    .await;
    // **Freed by its own word and not by the close alone** (#646): a program
    // begun at this moment holds a copy of the open file until it runs, and
    // the lock with it. Every read and write of this download has ended here.
    // One that is dropped on its way closes alone, since a write of it may
    // still be under way.
    if let Err(e) = locked.unlock() {
        tracing::error!("{}: its partial could not be unlocked: {e}", file.path);
    }
    done
}

/// **The partial `out` of `file`, filled and renamed**, by the one that holds
/// its lock. Nothing of it is under way once this answers.
async fn filled(
    inner: &Inner,
    cache: &Cache,
    (repo, pull, file): (&RepoId, &Pull, &RepoFile),
    mut token: Option<Token>,
    cancel: &mut watch::Receiver<HashSet<String>>,
    (partial, out): (PathBuf, std::fs::File),
) -> Result<String, Ended> {
    let id = file.blob().to_owned();
    let named = |e: &dyn std::fmt::Display| failed(format!("{}: {e}", file.path));
    let blob = cache.blob(repo, &id).map_err(|e| named(&e))?;
    let (size, in_git) = (file.size, file.in_git());
    let mut reading = out.try_clone().map_err(|e| named(&e))?;
    #[cfg(test)]
    HASHED_PARTIALS.lock().unwrap().push(partial.clone());
    #[cfg(test)]
    let hashed = partial.clone();
    let (mut hasher, mut have) = tokio::task::spawn_blocking(move || {
        let digest = hash_from_start(&mut reading, size, in_git);
        #[cfg(test)]
        hold_after_hash(&hashed);
        digest
    })
    .await
    .map_err(|e| named(&e))?
    .map_err(|e| named(&e))?;
    let mut out = tokio::fs::File::from_std(out);
    if have > size {
        out.set_len(0).await.map_err(|e| named(&e))?;
        (hasher, have) = (Hasher::new(size, in_git), 0);
    }
    out.seek(io::SeekFrom::Start(have))
        .await
        .map_err(|e| named(&e))?;
    let mut setbacks = 0u32;
    let mut written_at = have;
    let mut first = true;
    while have < size {
        if !first {
            // A retry: the cancel, the row and the account read again first.
            still_live(inner, cancel, pull).await?;
            token = self::token(inner, pull).await?;
        }
        first = false;
        // The wait for the response's headers, every redirect's included,
        // ends at a cancel as the reads do.
        let fetched = tokio::select! {
            fetched = fetch(inner, repo, &pull.commit, &file.path, have, token.as_ref()) => fetched,
            () = cancelled(cancel, pull) => {
                out.flush().await.map_err(|e| named(&e))?;
                inner.store.pull_progress(&pull.pull_id, &file.path, have).await?;
                return Err(Ended::Cancelled);
            }
        };
        match fetched {
            Ok((mut response, start)) => {
                if start == 0 && have > 0 {
                    out.set_len(0).await.map_err(|e| named(&e))?;
                    out.seek(io::SeekFrom::Start(0))
                        .await
                        .map_err(|e| named(&e))?;
                    (hasher, have, written_at) = (Hasher::new(size, in_git), 0, 0);
                }
                // The body's end, a cut or a stall ends the reads, and what
                // is short of the size is fetched again by range. A cancel
                // ends them too, the partial flushed and kept.
                loop {
                    let read = tokio::select! {
                        read = tokio::time::timeout(inner.settings.stall, response.chunk()) => read,
                        () = cancelled(cancel, pull) => {
                            out.flush().await.map_err(|e| named(&e))?;
                            inner.store.pull_progress(&pull.pull_id, &file.path, have).await?;
                            return Err(Ended::Cancelled);
                        }
                    };
                    let Ok(Ok(Some(chunk))) = read else { break };
                    if have + chunk.len() as u64 > size {
                        drop(out);
                        let _ = std::fs::remove_file(&partial);
                        return Err(failed(format!(
                            "{}: Hugging Face sent more than its {size} bytes",
                            file.path
                        )));
                    }
                    out.write_all(&chunk).await.map_err(|e| named(&e))?;
                    hasher.update(&chunk);
                    have += chunk.len() as u64;
                    if have - written_at >= PROGRESS_EVERY {
                        out.flush().await.map_err(|e| named(&e))?;
                        // A row that no longer runs takes no progress, and a
                        // body that keeps flowing never reaches a retry.
                        if !inner
                            .store
                            .pull_progress(&pull.pull_id, &file.path, have)
                            .await?
                        {
                            return Err(Ended::Cancelled);
                        }
                        written_at = have;
                    }
                }
                if have < size {
                    setbacks += 1;
                }
            }
            Err(Fetch::Failed(reason)) => {
                return Err(failed(format!("{}: {reason}", file.path)));
            }
            Err(Fetch::Retry) => setbacks += 1,
        }
        out.flush().await.map_err(|e| named(&e))?;
        inner
            .store
            .pull_progress(&pull.pull_id, &file.path, have)
            .await?;
        written_at = have;
        if have < size && setbacks > inner.settings.retries {
            return Err(failed(format!(
                "{}: the download stalled or was cut {setbacks} times, at {have} of {size} bytes",
                file.path
            )));
        }
        if have < size && setbacks > 0 {
            tokio::select! {
                () = tokio::time::sleep(inner.settings.backoff * setbacks) => {}
                () = cancelled(cancel, pull) => return Err(Ended::Cancelled),
            }
        }
    }
    // A cancel that landed while the partial's hash ran, which a partial
    // holding every byte never follows with a read, or after the last read,
    // stops the file before its blob takes its name: the partial stays
    // (Spec 2.15).
    if is_cancelled(cancel, pull) {
        out.flush().await.map_err(|e| named(&e))?;
        inner
            .store
            .pull_progress(&pull.pull_id, &file.path, have)
            .await?;
        return Err(Ended::Cancelled);
    }
    out.sync_all().await.map_err(|e| named(&e))?;
    drop(out);
    // Step 6: the digest compared, and only a match takes the blob's name.
    let sha256 = match hasher.verify(file) {
        Ok(sha256) => sha256,
        Err(reason) => {
            let _ = std::fs::remove_file(&partial);
            return Err(failed(reason));
        }
    };
    std::fs::rename(&partial, &blob).map_err(|e| named(&e))?;
    if let Some(blobs) = blob.parent() {
        // Opened as a directory and never through a link, so a FIFO at the
        // name is refused at once.
        use std::os::unix::fs::OpenOptionsExt;
        let _ = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(blobs)
            .and_then(|d| d.sync_all());
    }
    cache
        .link(repo, &pull.commit, &file.path, &id)
        .map_err(|e| named(&e))?;
    // The blob's check kept, as step 2 keeps a found blob's: the renamed
    // file's fingerprint, read without following a link.
    if let Ok(meta) = std::fs::symlink_metadata(&blob) {
        keep_check(&inner.store, repo, &id, &fingerprint(&meta), &sha256).await;
    }
    Ok(sha256)
}

/// **The partial opened to read and write**, created where it is missing,
/// never truncated, and never through a symbolic link: a link planted at
/// its name refuses the file.
fn open_partial(path: &Path) -> anyhow::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| match e.raw_os_error() {
            Some(libc::ELOOP) => {
                anyhow::anyhow!(
                    "a symbolic link stands at the partial's name, so nothing is written"
                )
            }
            _ => anyhow::anyhow!("the partial could not be opened: {e}"),
        })?;
    anyhow::ensure!(
        file.metadata()?.is_file(),
        "the partial's name is not a regular file"
    );
    Ok(file)
}

/// **The partial's exclusive lock taken, never waited for**: whether it
/// was, false where another descriptor holds it.
fn lock_partial(file: &std::fs::File) -> std::io::Result<bool> {
    use std::os::fd::AsRawFd;
    // SAFETY: `flock` on a descriptor `file` owns, open for the call.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
        return Ok(true);
    }
    let e = std::io::Error::last_os_error();
    if e.raw_os_error() == Some(libc::EWOULDBLOCK) {
        Ok(false)
    } else {
        Err(e)
    }
}

/// **Step 4: the fetch through the commit**, from byte `from`, following
/// each redirect itself: the token on Hugging Face's own origin alone, and
/// a redirect to another scheme than the base's refused.
async fn fetch(
    inner: &Inner,
    repo: &RepoId,
    commit: &str,
    path: &str,
    from: u64,
    token: Option<&Token>,
) -> Result<(reqwest::Response, u64), Fetch> {
    let client = &inner.client;
    let mut url = client
        .resolve(repo, commit, path)
        .map_err(|e| Fetch::Failed(format!("{e:#}")))?;
    for _ in 0..=REDIRECTS {
        let mut request = client.authorized(client.http().get(url.clone()), &url, token);
        if from > 0 {
            request = request.header(RANGE, format!("bytes={from}-"));
        }
        let response = match tokio::time::timeout(inner.settings.stall, request.send()).await {
            Ok(Ok(response)) => response,
            Ok(Err(_)) | Err(_) => return Err(Fetch::Retry),
        };
        let status = response.status();
        if status.is_redirection() {
            let next = response
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|location| url.join(location).ok())
                .ok_or_else(|| Fetch::Failed("a redirect named no place".into()))?;
            if next.scheme() != client.base().scheme() {
                return Err(Fetch::Failed(format!(
                    "a redirect to {} is refused",
                    next.scheme()
                )));
            }
            url = next;
            continue;
        }
        let code = response
            .headers()
            .get("x-error-code")
            .and_then(|v| v.to_str().ok());
        return match status {
            StatusCode::OK => Ok((response, 0)),
            StatusCode::PARTIAL_CONTENT => {
                let starts = response
                    .headers()
                    .get(CONTENT_RANGE)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|range| range.starts_with(&format!("bytes {from}-")));
                if starts {
                    Ok((response, from))
                } else {
                    Err(Fetch::Failed(
                        "a range answered from another byte than asked".into(),
                    ))
                }
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN if code == Some("GatedRepo") => {
                Err(Fetch::Failed(format!(
                    "{repo} is gated, and the account has not been granted it"
                )))
            }
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                Err(Fetch::Failed("Hugging Face refused the fetch".into()))
            }
            StatusCode::NOT_FOUND => Err(Fetch::Failed(format!(
                "the file does not stand at {commit}"
            ))),
            StatusCode::TOO_MANY_REQUESTS => Err(Fetch::Retry),
            status if status.is_server_error() => Err(Fetch::Retry),
            status => Err(Fetch::Failed(format!("Hugging Face answered {status}"))),
        };
    }
    Err(Fetch::Failed(format!("more than {REDIRECTS} redirects")))
}
