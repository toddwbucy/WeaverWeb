//! conforms: web-authorization-goes-to-hugging-face-alone
//! conforms: web-every-download-names-the-commit
//! conforms: web-no-file-takes-its-blobs-name-before-its-digest-matches
//! conforms: web-a-repositorys-file-names-write-nothing-outside-the-cache
//! conforms: web-a-pull-asked-through-an-account-never-runs-without-its-token
//! conforms: web-the-free-space-is-checked-against-what-the-run-has-yet-to-write
//! conforms: web-a-server-that-answers-a-range-with-the-whole-body-restarts-the-file
//! conforms: web-an-admins-cancel-stops-the-running-pull-and-keeps-its-partial
//! conforms: web-the-hugging-face-token-is-held-sealed
//!
//! The model pulls (Spec 2.15, `src/hugging_face/pull.rs`,
//! `src/hugging_face/cache.rs`, `src/store/model_pull.rs`): a pull writes
//! each blob under its identity and its snapshot as a relative link, and
//! keeps the rulings' record. Every request names the commit. The token
//! reaches Hugging Face's own listener and never the CDN's. A body whose
//! digest differs takes no name. A cut download resumes by range. A blob in
//! the cache is found, and one that hashes wrong is fetched again. Too
//! little space, a path out of its shape and a link planted at a partial
//! each refuse before any write. A pull running at the stop resumes at the
//! next start. One pull runs at a time. Every test runs against a fake
//! Hugging Face and a fake CDN on two listeners of their own, and on a
//! store and a cache of its own. No token, account or digest is a real one.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::admin_tests::{admin, send_as, signed_in};
use crate::hugging_face::cache::Cache;
use crate::hugging_face::pull::{Puller, Settings};
use crate::hugging_face::{Client, RepoFile, RepoId};
use crate::passkeys_tests::{ORIGIN, app, authenticator, passkeys};
use crate::store::Store;
use crate::store::admin::Refusal;
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::model_pull::QUEUE_BOUND;
use crate::store::read::tests::{Fresh, fresh_store};
use crate::surfaces::gate;

const COMMIT: &str = "27b350a791e81d9a4d1ddca1c49282e9ec533768";
const TOKEN: &str = "test-token-read-0001";
const CONFIG: &[u8] = b"{\"model_type\": \"test\"}\n";
const MODEL_LEN: usize = 3 * 1024 * 1024 + 17;

fn model_bytes() -> Vec<u8> {
    (0..MODEL_LEN)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect()
}

fn hex(d: ring::digest::Digest) -> String {
    crate::store::identity::hex(d.as_ref())
}

fn sha256(bytes: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, bytes))
}

fn git_blob_id(bytes: &[u8]) -> String {
    let mut c = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    c.update(format!("blob {}\0", bytes.len()).as_bytes());
    c.update(bytes);
    hex(c.finish())
}

/// What a fake was asked: its path, whether `Authorization` came, and the
/// range.
#[derive(Debug, Clone)]
struct Seen {
    path: String,
    authorized: bool,
    range: Option<String>,
}

/// How the CDN answers its next fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Whole,
    /// The body cut after half its bytes.
    Cut,
    /// The body stalls after half its bytes.
    Stall,
    /// Bytes of the right length that are not the file's.
    Wrong,
    /// The whole body, `200`, whatever range was asked, as a server that
    /// does not take ranges answers.
    IgnoreRange,
    /// The whole body, once the test releases it (`Fakes::release`).
    Held,
}

#[derive(Default)]
struct Fakes {
    hub: Mutex<Vec<Seen>>,
    cdn: Mutex<Vec<Seen>>,
    modes: Mutex<VecDeque<Mode>>,
    cdn_base: Mutex<String>,
    fetched: AtomicUsize,
    /// What a `Held` fetch waits for.
    release: tokio::sync::Notify,
}

fn seen(path: &str, headers: &HeaderMap) -> Seen {
    Seen {
        path: path.to_owned(),
        authorized: headers.contains_key(header::AUTHORIZATION),
        range: headers
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned),
    }
}

/// **Hugging Face's resolve**: the commit alone, an LFS file redirected to
/// the CDN's host, a file kept in git redirected to a relative path on its
/// own host, as measured on 2026-11-16.
async fn resolve(
    State(fakes): State<Arc<Fakes>>,
    headers: HeaderMap,
    UrlPath((owner, name, revision, path)): UrlPath<(String, String, String, String)>,
) -> Response {
    fakes.hub.lock().unwrap().push(seen(
        &format!("/{owner}/{name}/resolve/{revision}/{path}"),
        &headers,
    ));
    if revision != COMMIT {
        return (
            StatusCode::NOT_FOUND,
            [("x-error-code", "RevisionNotFound")],
            "",
        )
            .into_response();
    }
    match path.as_str() {
        "model.gguf" => {
            let cdn = fakes.cdn_base.lock().unwrap().clone();
            (
                StatusCode::FOUND,
                [(
                    header::LOCATION,
                    format!("{cdn}blob/{}", sha256(&model_bytes())),
                )],
            )
                .into_response()
        }
        "config.json" => (
            StatusCode::TEMPORARY_REDIRECT,
            [(
                header::LOCATION,
                format!("/api/resolve-cache/{revision}/config.json"),
            )],
        )
            .into_response(),
        _ => (
            StatusCode::NOT_FOUND,
            [("x-error-code", "EntryNotFound")],
            "",
        )
            .into_response(),
    }
}

async fn resolve_cache(
    State(fakes): State<Arc<Fakes>>,
    headers: HeaderMap,
    UrlPath((revision, path)): UrlPath<(String, String)>,
) -> Response {
    fakes.hub.lock().unwrap().push(seen(
        &format!("/api/resolve-cache/{revision}/{path}"),
        &headers,
    ));
    serve(&headers, CONFIG.to_vec(), Mode::Whole)
}

async fn blob(
    State(fakes): State<Arc<Fakes>>,
    headers: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Response {
    fakes
        .cdn
        .lock()
        .unwrap()
        .push(seen(&format!("/blob/{id}"), &headers));
    fakes.fetched.fetch_add(1, Ordering::SeqCst);
    let mode = fakes
        .modes
        .lock()
        .unwrap()
        .pop_front()
        .unwrap_or(Mode::Whole);
    let mut bytes = model_bytes();
    match mode {
        Mode::Wrong => bytes.iter_mut().for_each(|b| *b = b.wrapping_add(1)),
        Mode::IgnoreRange => return serve(&HeaderMap::new(), bytes, Mode::Whole),
        Mode::Held => fakes.release.notified().await,
        _ => {}
    }
    serve(&headers, bytes, mode)
}

/// A body from the range asked, whole or cut or stalled after half.
fn serve(headers: &HeaderMap, bytes: Vec<u8>, mode: Mode) -> Response {
    let len = bytes.len();
    let from = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|v| v.strip_suffix('-'))
        .and_then(|v| v.parse::<usize>().ok());
    let start = from.unwrap_or(0);
    let body = bytes[start..].to_vec();
    let half = body.len() / 2;
    let stream: std::pin::Pin<
        Box<dyn tokio_stream::Stream<Item = Result<Bytes, std::io::Error>> + Send>,
    > = match mode {
        Mode::Whole | Mode::Wrong | Mode::IgnoreRange | Mode::Held => Box::pin(tokio_stream::iter(
            body.chunks(64 * 1024)
                .map(|c| Ok(Bytes::copy_from_slice(c)))
                .collect::<Vec<_>>(),
        )),
        Mode::Cut => Box::pin(tokio_stream::iter(vec![
            Ok(Bytes::copy_from_slice(&body[..half])),
            Err(std::io::Error::other("cut")),
        ])),
        Mode::Stall => {
            use tokio_stream::StreamExt;
            Box::pin(
                tokio_stream::iter(vec![Ok(Bytes::copy_from_slice(&body[..half]))])
                    .chain(tokio_stream::pending()),
            )
        }
    };
    let mut response = Response::new(Body::from_stream(stream));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_LENGTH, body.len().into());
    headers.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    if from.is_some() {
        *response.status_mut() = StatusCode::PARTIAL_CONTENT;
        response.headers_mut().insert(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{len}", len - 1).parse().unwrap(),
        );
    }
    response
}

async fn listen(router: axum::Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    base
}

/// The two fakes, each on a listener of its own, and Hugging Face's base.
async fn fakes() -> (Arc<Fakes>, String) {
    let fakes = Arc::new(Fakes::default());
    let hub = axum::Router::new()
        .route("/{owner}/{name}/resolve/{revision}/{*path}", get(resolve))
        .route("/api/resolve-cache/{revision}/{*path}", get(resolve_cache))
        .with_state(fakes.clone());
    let cdn = axum::Router::new()
        .route("/blob/{id}", get(blob))
        .with_state(fakes.clone());
    let hub_base = listen(hub).await;
    *fakes.cdn_base.lock().unwrap() = listen(cdn).await;
    (fakes, hub_base)
}

struct Rig {
    fresh: Fresh,
    dir: tempfile::TempDir,
    fakes: Arc<Fakes>,
    base: String,
    admin: String,
    session_id: i64,
    /// The admin's session cookie, for the page's tests.
    cookie: String,
    /// The app the admin signed in through, for a second person's sign-in.
    web: axum::Router,
}

fn no_space(_: &Path) -> std::io::Result<u64> {
    Ok(10)
}

fn plenty(_: &Path) -> std::io::Result<u64> {
    Ok(u64::MAX / 2)
}

/// **A disk that holds the model and the config and nothing more**: its
/// free space is that capacity less every regular file in the blobs
/// directory, so it shrinks as the pull writes.
fn room_for_both(dir: &Path) -> std::io::Result<u64> {
    let capacity = (MODEL_LEN + CONFIG.len()) as u64;
    let mut held = 0;
    for entry in std::fs::read_dir(dir)? {
        let meta = entry?.metadata()?;
        if meta.is_file() {
            held += meta.len();
        }
    }
    Ok(capacity.saturating_sub(held))
}

/// **A disk that holds the model and nothing more**, shrinking as the pull
/// writes, as `room_for_both` does.
fn room_for_the_model(dir: &Path) -> std::io::Result<u64> {
    let mut held = 0;
    for entry in std::fs::read_dir(dir)? {
        let meta = entry?.metadata()?;
        if meta.is_file() {
            held += meta.len();
        }
    }
    Ok((MODEL_LEN as u64).saturating_sub(held))
}

/// **The pulls a test holds at step 3**, by the blobs directory of the
/// test's own cache: whether the hold was reached, and whether the test has
/// released it.
#[allow(clippy::type_complexity)]
static HOLD_AT_STEP_THREE: Mutex<Vec<(std::path::PathBuf, Arc<(AtomicBool, AtomicBool)>)>> =
    Mutex::new(Vec::new());

/// **A free-space read that holds the pull at step 3** until the test
/// releases it, within ten seconds, as a long hash holds the one worker.
/// Plenty of room. It blocks its thread through `block_in_place`, which
/// hands the runtime's other work to another thread, so the test's own
/// timers run while it holds. Its tests run on a runtime of more than one
/// thread, which `block_in_place` needs.
fn hold_at_step_three(dir: &Path) -> std::io::Result<u64> {
    let held = HOLD_AT_STEP_THREE
        .lock()
        .unwrap()
        .iter()
        .find(|(blobs, _)| blobs.as_path() == dir)
        .map(|(_, held)| held.clone());
    if let Some(held) = held {
        held.0.store(true, Ordering::SeqCst);
        tokio::task::block_in_place(|| {
            for _ in 0..1000 {
                if held.1.load(Ordering::SeqCst) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        });
    }
    Ok(u64::MAX / 2)
}

impl Rig {
    fn store(&self) -> &Store {
        &self.fresh.store
    }

    fn root(&self) -> std::path::PathBuf {
        self.dir.path().join("cache")
    }

    fn puller(&self, settings: Settings) -> Puller {
        Puller::start(
            self.fresh.store.clone(),
            Client::with_base(&self.base).unwrap(),
            Cache::at(&self.root()).unwrap(),
            self.dir.path().join("authority"),
            settings,
        )
    }

    /// An ask of `files`, its first record written first, as an admin's
    /// write does.
    async fn ask(&self, puller: &Puller, files: &[RepoFile]) -> (String, Result<(), Refusal>) {
        self.ask_of(puller, &repo(), files).await
    }

    /// As [`Rig::ask`], of a repository named.
    async fn ask_of(
        &self,
        puller: &Puller,
        repo: &RepoId,
        files: &[RepoFile],
    ) -> (String, Result<(), Refusal>) {
        let s = self.store();
        let pull_id = s.mint_key("mp").await.unwrap();
        let first = s
            .audit_first(
                Principal::Person {
                    person_id: &self.admin,
                    method: PersonMethod::Session,
                },
                Target::ModelPull(&pull_id),
                "model pull",
            )
            .await
            .unwrap();
        let asked = puller
            .ask(
                &self.admin,
                self.session_id,
                &first,
                &pull_id,
                repo,
                COMMIT,
                Some("ada-hf"),
                files,
            )
            .await
            .unwrap();
        (pull_id, asked)
    }

    /// The pull's state once it is no longer `running`, within ten seconds.
    async fn ended(&self, pull_id: &str) -> (String, Option<String>) {
        for _ in 0..200 {
            let pull = self.store().pull(pull_id).await.unwrap().unwrap();
            if !matches!(pull.state.as_str(), "queued" | "running") {
                return (pull.state, pull.reason);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the pull {pull_id} still runs");
    }

    /// The Hugging Face page over `puller`, behind the session gate, with
    /// the app the admin signed in through.
    fn surface(&self, puller: &Puller) -> axum::Router {
        let policy = gate::Policy {
            origin: Some(ORIGIN.to_owned()),
            idle: Duration::from_secs(3600),
            absolute: Duration::from_secs(12 * 3600),
            write_bound: Duration::from_secs(60),
            standing: None,
            steps: Default::default(),
        };
        let surface = gate::guard(
            crate::surfaces::script_policy(crate::surfaces::hugging_face::routes(
                crate::surfaces::hugging_face::Seams {
                    policy: policy.clone(),
                    client: Client::with_base(&self.base).unwrap(),
                    authority_dir: self.dir.path().join("authority"),
                    puller: puller.clone(),
                },
            ))
            .with_state(self.fresh.store.clone()),
            policy,
        );
        self.web.clone().merge(surface)
    }

    fn hub(&self) -> Vec<Seen> {
        self.fakes.hub.lock().unwrap().clone()
    }

    fn cdn(&self) -> Vec<Seen> {
        self.fakes.cdn.lock().unwrap().clone()
    }

    fn blobs(&self) -> std::path::PathBuf {
        self.root().join("models--org--open").join("blobs")
    }

    fn snapshot(&self, path: &str) -> std::path::PathBuf {
        self.root()
            .join("models--org--open")
            .join("snapshots")
            .join(COMMIT)
            .join(path)
    }
}

fn repo() -> RepoId {
    RepoId::parse("org/open").unwrap()
}

fn model_file() -> RepoFile {
    let bytes = model_bytes();
    RepoFile {
        path: "model.gguf".into(),
        size: bytes.len() as u64,
        blob_id: git_blob_id(&bytes),
        sha256: Some(sha256(&bytes)),
        lfs: true,
    }
}

fn config_file() -> RepoFile {
    RepoFile {
        path: "config.json".into(),
        size: CONFIG.len() as u64,
        blob_id: git_blob_id(CONFIG),
        sha256: None,
        lfs: false,
    }
}

async fn rig() -> Option<Rig> {
    let fresh = fresh_store().await?;
    let dir = crate::test_dir::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("cache")).unwrap();
    crate::link::authority::Authority::init(&dir.path().join("authority"), "weaver-web", &[])
        .unwrap();
    let (fakes, base) = fakes().await;
    let web = app(&fresh.store, Some(passkeys()));
    let (person, cookie) = admin(&web, &fresh.store, &mut authenticator(), "ada").await;
    let session_id: i64 = sqlx::query_scalar("SELECT session_id FROM session WHERE person_id = $1")
        .bind(&person)
        .fetch_one(&fresh.store.pool)
        .await
        .unwrap();
    // The account, so the puller holds a token to send.
    let key = crate::hugging_face::seal::SealKey::load(&dir.path().join("authority"))
        .unwrap()
        .unwrap();
    let sealed = key.seal(&crate::hugging_face::Token::parse(TOKEN).unwrap());
    sqlx::query(
        "INSERT INTO hugging_face_account (account, role, sealed, nonce, set_by) \
         VALUES ('ada-hf', 'read', $1, $2, $3)",
    )
    .bind(&sealed.ciphertext)
    .bind(&sealed.nonce)
    .bind(&person)
    .execute(&fresh.store.pool)
    .await
    .unwrap();
    Some(Rig {
        fresh,
        dir,
        fakes,
        base,
        admin: person,
        session_id,
        cookie,
        web,
    })
}

fn quick() -> Settings {
    Settings {
        stall: Duration::from_millis(500),
        retries: 3,
        backoff: Duration::from_millis(10),
        free_space: plenty,
        idle_recheck: crate::hugging_face::pull::IDLE_RECHECK,
        at_once: crate::hugging_face::pull::PULLS_AT_ONCE,
    }
}

/// **A pull writes each blob under its identity and links its snapshot**,
/// and keeps the rulings' record: the commit, every file's SHA-256 and
/// size, the account and the time, each file `downloaded`. A file kept in
/// git follows the relative redirect, is verified by its git blob id, has
/// its SHA-256 recorded and is named by its blob id. **The token reaches
/// Hugging Face's own listener and never the CDN's**, and every resolve
/// names the commit. The ask is a first record and its `ok` outcome.
#[tokio::test]
async fn a_pull_writes_its_blobs_and_links_and_keeps_its_record() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let (pull_id, asked) = rig.ask(&puller, &[config_file(), model_file()]).await;
    assert_eq!(asked, Ok(()));
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));

    let model = model_file();
    let blob = rig.blobs().join(model.sha256.as_ref().unwrap());
    assert_eq!(std::fs::read(&blob).unwrap(), model_bytes());
    assert_eq!(
        std::fs::read_link(rig.snapshot("model.gguf")).unwrap(),
        Path::new(&format!("../../blobs/{}", model.sha256.as_ref().unwrap()))
    );
    let config = config_file();
    assert_eq!(
        std::fs::read(rig.blobs().join(&config.blob_id)).unwrap(),
        CONFIG
    );
    assert_eq!(std::fs::read(rig.snapshot("config.json")).unwrap(), CONFIG);
    assert!(
        !rig.blobs()
            .join(format!("{}.incomplete", model.sha256.as_ref().unwrap()))
            .exists()
    );

    let pull = rig.store().pull(&pull_id).await.unwrap().unwrap();
    assert_eq!(
        (
            pull.repository.as_str(),
            pull.commit.as_str(),
            pull.account.as_deref()
        ),
        ("org/open", COMMIT, Some("ada-hf"))
    );
    assert!(pull.finished_at.is_some());
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(
        files[0].file.sha256.as_deref(),
        Some(sha256(CONFIG).as_str())
    );
    assert_eq!(files[1].file.sha256, model.sha256);
    for f in &files {
        assert_eq!(f.source.as_deref(), Some("downloaded"));
        assert_eq!(f.bytes_done as u64, f.file.size);
    }

    let (hub, cdn) = (rig.hub(), rig.cdn());
    assert!(!hub.is_empty() && !cdn.is_empty());
    assert!(hub.iter().all(|s| s.authorized), "{hub:?}");
    assert!(
        cdn.iter().all(|s| !s.authorized),
        "the CDN saw the token: {cdn:?}"
    );
    assert!(
        hub.iter()
            .filter(|s| s.path.contains("/resolve/"))
            .all(|s| s.path.contains(COMMIT)),
        "{hub:?}"
    );
    let audited: (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE answers IS NULL AND refusal IS NULL), \
         count(*) FILTER (WHERE outcome = 'ok') FROM audit \
         WHERE target_kind = 'model_pull' AND target_id = $1",
    )
    .bind(&pull_id)
    .fetch_one(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(audited, (1, 1));
    puller.stop();
}

/// **Every download names the commit and never a branch**: an ask naming
/// a branch is refused before any row or request, and the fake, which
/// answers the commit alone, is never asked another revision.
#[tokio::test]
async fn every_download_names_the_commit() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let pull_id = rig.store().mint_key("mp").await.unwrap();
    let asked = puller
        .ask(
            &rig.admin,
            rig.session_id,
            "au-0000000000000000",
            &pull_id,
            &repo(),
            "main",
            None,
            &[model_file()],
        )
        .await
        .unwrap();
    assert!(matches!(asked, Err(Refusal::Name(_))), "{asked:?}");
    assert!(rig.store().pull(&pull_id).await.unwrap().is_none());
    assert!(rig.hub().is_empty());

    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await.0, "verified");
    assert!(rig.hub().iter().all(|s| s.path.contains(COMMIT)));
    puller.stop();
}

/// **No file takes its blob's name before its digest matches**: a body of
/// the right length whose digest differs leaves nothing under the blob's
/// name, the snapshot's path or the partial's, and the pull fails saying
/// so.
#[tokio::test]
async fn a_body_whose_digest_differs_takes_no_name() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Wrong);
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    let (state, reason) = rig.ended(&pull_id).await;
    assert_eq!(state, "failed");
    assert!(reason.unwrap().contains("digest differs"));
    let id = model_file().sha256.unwrap();
    assert!(!rig.blobs().join(&id).exists());
    assert!(!rig.blobs().join(format!("{id}.incomplete")).exists());
    assert!(std::fs::symlink_metadata(rig.snapshot("model.gguf")).is_err());
    puller.stop();
}

/// **A cut download resumes by range** and verifies whole: the second
/// fetch asks from the bytes the first wrote.
#[tokio::test]
async fn a_cut_download_resumes_by_range() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Cut);
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    let cdn = rig.cdn();
    assert_eq!(cdn.len(), 2, "{cdn:?}");
    assert_eq!(cdn[0].range, None);
    assert_eq!(cdn[1].range, Some(format!("bytes={}-", MODEL_LEN / 2)));
    puller.stop();
}

/// **A blob in the cache is found and not fetched**, linked from the
/// snapshot and recorded `found`. **One that hashes wrong is fetched
/// again** and replaced.
#[tokio::test]
async fn a_blob_in_the_cache_is_found_and_one_that_hashes_wrong_is_fetched() {
    let Some(rig) = rig().await else { return };
    let id = model_file().sha256.unwrap();
    std::fs::create_dir_all(rig.blobs()).unwrap();
    std::fs::write(rig.blobs().join(&id), model_bytes()).unwrap();
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await.0, "verified");
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 0);
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("found"));
    assert!(std::fs::read_link(rig.snapshot("model.gguf")).is_ok());

    let mut wrong = model_bytes();
    wrong[7] ^= 0xff;
    std::fs::write(rig.blobs().join(&id), wrong).unwrap();
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await.0, "verified");
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 1);
    assert_eq!(std::fs::read(rig.blobs().join(&id)).unwrap(), model_bytes());
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("downloaded"));
    puller.stop();
}

/// **Too little space refuses before any byte**: the pull fails naming
/// the bytes needed, and the CDN is asked nothing.
#[tokio::test]
async fn too_little_space_refuses_before_any_byte() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(Settings {
        free_space: no_space,
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    let (state, reason) = rig.ended(&pull_id).await;
    assert_eq!(state, "failed");
    assert!(
        reason
            .unwrap()
            .contains("needs 3.00 MiB free for what remains")
    );
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 0);
    assert!(
        !rig.blobs()
            .join(format!("{}.incomplete", model_file().sha256.unwrap()))
            .exists()
    );
    puller.stop();
}

/// **A verified git-kept file names its blob by its git id** (#138): its
/// row holds the SHA-256 the console computed, and the file read back still
/// names its blob by its git blob id, as the cache holds it, and reads as
/// kept in git. Whether a file is kept in LFS is Hugging Face's flag,
/// carried on the file, and never read from whether a SHA-256 is set.
#[tokio::test]
async fn a_verified_git_kept_file_names_its_blob_by_its_git_id() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[config_file()]).await;
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    let file = &files[0].file;
    assert_eq!(file.sha256.as_deref(), Some(sha256(CONFIG).as_str()));
    assert_eq!(file.blob(), git_blob_id(CONFIG));
    assert!(file.in_git());
    assert!(rig.blobs().join(file.blob()).is_file());
    puller.stop();
}

/// **A repository's file names write nothing outside the cache**: an ask
/// naming `..` is refused before any row, and a row that names one all the
/// same (written past the ask) fails at the first step, nothing written
/// outside the cache's root.
#[tokio::test]
async fn a_path_out_of_its_shape_writes_nothing_outside_the_cache() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let escaping = RepoFile {
        path: "../../../../escaped".into(),
        ..config_file()
    };
    let (pull_id, asked) = rig.ask(&puller, std::slice::from_ref(&escaping)).await;
    assert!(matches!(asked, Err(Refusal::Name(_))), "{asked:?}");
    assert!(rig.store().pull(&pull_id).await.unwrap().is_none());

    // The pull and its file in one transaction, as the store's ask writes
    // them: the first puller, still running, sees both rows or neither, and
    // never a running pull with no file, which it would verify (#136).
    let mut tx = rig.store().pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO model_pull (pull_id, repository, commit_id, asked_by, state) \
         VALUES ('mp-00000000000000aa', 'org/open', $1, $2, 'running')",
    )
    .bind(COMMIT)
    .bind(&rig.admin)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO model_pull_file (pull_id, ordinal, path, size, blob_id, lfs) \
         VALUES ('mp-00000000000000aa', 0, $1, $2, $3, false)",
    )
    .bind(&escaping.path)
    .bind(escaping.size as i64)
    .bind(&escaping.blob_id)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    puller.stop();
    let puller = rig.puller(quick());
    let (state, reason) = rig.ended("mp-00000000000000aa").await;
    assert_eq!(state, "failed");
    assert!(reason.unwrap().contains("is not a file's path"));
    let outside: Vec<_> = std::fs::read_dir(rig.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert!(!outside.contains(&"escaped".to_owned()), "{outside:?}");
    assert!(rig.hub().is_empty());
    puller.stop();
}

/// **A symbolic link planted at a partial's name refuses the file**, and
/// the file it points to is untouched.
#[tokio::test]
async fn a_link_planted_at_the_partial_refuses() {
    let Some(rig) = rig().await else { return };
    let id = model_file().sha256.unwrap();
    std::fs::create_dir_all(rig.blobs()).unwrap();
    let elsewhere = rig.dir.path().join("elsewhere");
    std::fs::write(&elsewhere, b"untouched").unwrap();
    std::os::unix::fs::symlink(&elsewhere, rig.blobs().join(format!("{id}.incomplete"))).unwrap();
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    let (state, reason) = rig.ended(&pull_id).await;
    assert_eq!(state, "failed");
    assert!(reason.unwrap().contains("symbolic link"));
    assert_eq!(std::fs::read(&elsewhere).unwrap(), b"untouched");
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 0);
    puller.stop();
}

/// **A pull running at the server's stop resumes at the next start**: the
/// partial keeps what was written, a new puller reads the running pull
/// first, and its fetch asks from that byte.
#[tokio::test]
async fn a_pull_running_at_the_stop_resumes_at_the_next_start() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Stall);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    let partial = rig
        .blobs()
        .join(format!("{}.incomplete", model_file().sha256.unwrap()));
    let mut held = 0;
    for _ in 0..200 {
        held = std::fs::metadata(&partial).map_or(0, |m| m.len());
        if held as usize >= MODEL_LEN / 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(held as usize, MODEL_LEN / 2);
    puller.stop();
    assert_eq!(
        rig.store().pull(&pull_id).await.unwrap().unwrap().state,
        "running"
    );

    let puller = rig.puller(quick());
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    let cdn = rig.cdn();
    assert_eq!(
        cdn.last().unwrap().range,
        Some(format!("bytes={}-", MODEL_LEN / 2))
    );
    puller.stop();
}

/// The pull's state as the store holds it.
async fn state_of(rig: &Rig, pull_id: &str) -> String {
    rig.store().pull(pull_id).await.unwrap().unwrap().state
}

/// Waits until the puller has taken `pull_id` from the queue, within ten
/// seconds.
async fn taken(rig: &Rig, pull_id: &str) {
    for _ in 0..200 {
        if state_of(rig, pull_id).await != "queued" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the puller never took {pull_id}");
}

/// **A pull asked while one runs is queued, and runs when the one before
/// it ends** (the operator's words of 2026-11-29: a pick made while work
/// runs is acknowledged and queued, never refused), with one download
/// slot (`at_once` 1): the ask is taken and
/// its row is `queued`, one ahead of it, and the one that runs still runs
/// alone; once it ends, the queued one runs and is verified.
///
/// Perturbation: refuse an ask while one runs, as before migration
/// `0035`, and the second ask is refused.
#[tokio::test]
async fn a_pull_asked_while_one_runs_is_queued_and_runs_next() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    // The stall past any wait the test takes, so the held fetch is held
    // until `release` and never retried while the assertions run.
    let puller = rig.puller(Settings {
        at_once: 1,
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (running, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    taken(&rig, &running).await;
    let (second, asked) = rig.ask(&puller, &[config_file()]).await;
    asked.unwrap();
    assert_eq!(state_of(&rig, &second).await, "queued");
    assert_eq!(rig.store().pulls_running().await.unwrap(), 1);
    assert_eq!(state_of(&rig, &running).await, "running");
    rig.fakes.release.notify_one();
    assert_eq!(rig.ended(&running).await, ("verified".into(), None));
    assert_eq!(rig.ended(&second).await, ("verified".into(), None));
    puller.stop();
}

/// **Pulls left running at a stop resume no more than `at_once` at once**
/// (#263's review): two pulls the store holds `running` and a start with one
/// download slot take up the older alone, its fetch held, and the younger
/// is not fetched until the older ends; then it runs and is verified.
///
/// Perturbation: drop the slot's check from the resume, and the younger's
/// file is fetched while the older is held.
#[tokio::test]
async fn pulls_left_running_resume_no_more_than_at_once() {
    let Some(rig) = rig().await else { return };
    // A puller stopped before it takes anything, so the two rows are the
    // test's to set as a stop leaves them.
    let stopped = rig.puller(quick());
    stopped.stop();
    let (older, asked) = rig.ask(&stopped, &[model_file()]).await;
    asked.unwrap();
    let (younger, asked) = rig.ask(&stopped, &[config_file()]).await;
    asked.unwrap();
    let set = sqlx::query(
        "UPDATE model_pull SET state = 'running', checked = true WHERE pull_id IN ($1, $2)",
    )
    .bind(&older)
    .bind(&younger)
    .execute(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(set.rows_affected(), 2);
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        at_once: 1,
        stall: Duration::from_secs(60),
        ..quick()
    });
    for _ in 0..200 {
        if rig.fakes.fetched.load(Ordering::SeqCst) >= 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        rig.fakes.fetched.load(Ordering::SeqCst),
        1,
        "the older is held"
    );
    // **Another round has passed the younger by** once a pull asked now ends: a
    // round takes up what runs before it checks what was asked, and this one's
    // file is in the cache already, so it is checked and never fetched.
    let other = RepoId::parse("org/other").unwrap();
    let blobs = rig.root().join("models--org--other").join("blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    std::fs::write(blobs.join(config_file().blob_id), CONFIG).unwrap();
    let (found, asked) = rig.ask_of(&puller, &other, &[config_file()]).await;
    asked.unwrap();
    assert_eq!(rig.ended(&found).await, ("verified".into(), None));
    let config = |seen: &[Seen]| seen.iter().any(|s| s.path.ends_with("config.json"));
    assert!(!config(&rig.hub()), "the younger waits: {:?}", rig.hub());
    rig.fakes.release.notify_one();
    assert_eq!(rig.ended(&older).await, ("verified".into(), None));
    assert_eq!(rig.ended(&younger).await, ("verified".into(), None));
    assert!(config(&rig.hub()));
    puller.stop();
}

/// **A pick's replaced pull is told of its cancel wherever its row may read
/// `cancelled`** (#263's review): where the write's answer was lost but it
/// landed, the row read back `cancelled` signals the cancel; where the
/// read-back fails, the cancel is signalled all the same; and where the
/// write landed but left the pull live, as when another role still names
/// it, no cancel is signalled.
///
/// Perturbations: signal only after a write answered `ok`, as before, and
/// the lost answer's cancel is never signalled; skip the cancel where the
/// read-back fails, as before, and that one is never signalled.
#[tokio::test]
async fn a_replaced_pull_is_told_of_its_cancel_where_its_row_may_read_cancelled() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    puller.stop();
    let mut pulls = Vec::new();
    for _ in 0..3 {
        let (pull_id, asked) = rig.ask(&puller, &[model_file()]).await;
        asked.unwrap();
        pulls.push(pull_id);
    }
    // A pick's write: the replaced pull's row written `cancelled` as a
    // re-pick writes it (or left live), then answered, or its outcome left
    // unknown as `store::commit` leaves it.
    let replace = |write: Option<String>, answer_lost: bool| {
        let rig = &rig;
        move || async move {
            if let Some(pull_id) = write {
                cancelled_unsignalled(rig, &pull_id).await;
            }
            if answer_lost {
                return Err(anyhow::Error::new(crate::store::commit::OutcomeUnknown)
                    .context("the commit's answer was lost"));
            }
            Ok(Ok(()))
        }
    };

    // The write landed, its answer lost: read back `cancelled`, signalled.
    let lost = puller
        .ask_with(
            COMMIT,
            &[model_file()],
            Some(&pulls[0]),
            replace(Some(pulls[0].clone()), true),
        )
        .await;
    assert!(lost.is_err());
    assert_eq!(
        state_of(&rig, &pulls[0]).await,
        "cancelled",
        "the write landed"
    );
    assert_eq!(puller.cancels_signalled(), 1);

    // The write landed and the read-back failed: signalled.
    crate::hugging_face::pull::READ_BACK_FAILS.with(|f| f.set(true));
    let failed_read = puller
        .ask_with(
            COMMIT,
            &[model_file()],
            Some(&pulls[1]),
            replace(Some(pulls[1].clone()), false),
        )
        .await;
    crate::hugging_face::pull::READ_BACK_FAILS.with(|f| f.set(false));
    assert!(matches!(failed_read, Ok(Ok(()))));
    assert_eq!(puller.cancels_signalled(), 2);

    // The write landed and left the pull live: nothing signalled.
    let live = puller
        .ask_with(
            COMMIT,
            &[model_file()],
            Some(&pulls[2]),
            replace(None, false),
        )
        .await;
    assert!(matches!(live, Ok(Ok(()))));
    assert_eq!(puller.cancels_signalled(), 2);
    assert_eq!(state_of(&rig, &pulls[2]).await, "queued");

    // The outcome unknown and the row still live, as a COMMIT still in
    // flight leaves it to a read-back: signalled without reading (#282's
    // review), since the commit may land after.
    let in_flight = puller
        .ask_with(
            COMMIT,
            &[model_file()],
            Some(&pulls[2]),
            replace(None, true),
        )
        .await;
    assert!(crate::store::commit::outcome_unknown(&in_flight));
    assert_eq!(
        state_of(&rig, &pulls[2]).await,
        "queued",
        "nothing was written"
    );
    assert_eq!(puller.cancels_signalled(), 3);
}

/// **A queued pull is cancelled as a running one is, and never runs**: the
/// admin's cancel through the page ends it `cancelled`, naming the admin,
/// and once the one before it ends nothing of it is fetched.
///
/// Perturbation: cancel only a running pull, as before, and the queued
/// one's cancel is refused.
#[tokio::test]
async fn a_queued_pull_is_cancelled_and_never_runs() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    // The stall past any wait the test takes, so the held fetch is held
    // until `release` and never retried while the assertions run.
    let puller = rig.puller(Settings {
        at_once: 1,
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (running, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    taken(&rig, &running).await;
    let (second, asked) = rig.ask(&puller, &[config_file()]).await;
    asked.unwrap();
    cancel_through_the_page(&rig, &puller, &second).await;
    let pull = rig.store().pull(&second).await.unwrap().unwrap();
    assert_eq!(pull.state, "cancelled");
    assert!(pull.cancelled_by.is_some(), "{pull:?}");
    rig.fakes.release.notify_one();
    assert_eq!(rig.ended(&running).await, ("verified".into(), None));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(state_of(&rig, &second).await, "cancelled");
    let files = rig.store().pull_files(&second).await.unwrap();
    assert_eq!(files[0].source, None, "{files:?}");
    puller.stop();
}

/// **The queue holds [`QUEUE_BOUND`] pulls, and an ask past them is
/// refused**, naming the bound, and writes no row.
///
/// Perturbation: drop the bound, and the ask past it is queued.
#[tokio::test]
async fn an_ask_past_the_queues_bound_is_refused_writing_nothing() {
    let Some(rig) = rig().await else { return };
    // The puller stops, so no pull it takes can end while the queue fills.
    let puller = rig.puller(quick());
    puller.stop();
    let mut asked_ids = Vec::new();
    for _ in 0..QUEUE_BOUND {
        let (pull_id, asked) = rig.ask(&puller, &[model_file()]).await;
        asked.unwrap();
        asked_ids.push(pull_id);
    }
    let (past, asked) = rig.ask(&puller, &[config_file()]).await;
    match asked {
        Err(Refusal::QueueFull(held)) => assert_eq!(held, QUEUE_BOUND),
        other => panic!("{other:?}"),
    }
    assert!(rig.store().pull(&past).await.unwrap().is_none());
    assert_eq!(asked_ids.len(), QUEUE_BOUND);
}

/// **The cache's section shows each pull with the rulings' record**: the
/// repository, the commit, every file's SHA-256 and size, its source, the
/// account and who asked, on the page and in the fragment the page
/// re-fetches, both kept by no cache.
#[tokio::test]
async fn the_cache_section_shows_each_pull_with_its_record() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[config_file(), model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await.0, "verified");
    let web = rig.surface(&puller);
    for uri in ["/admin/hugging-face", "/admin/hugging-face/pulls"] {
        let (status, headers, body) = send_as(&web, "GET", uri, None, &rig.cookie).await;
        assert_eq!(status, StatusCode::OK, "{uri}: {body}");
        assert_eq!(headers[header::CACHE_CONTROL], "no-store", "{uri}");
        for shown in [
            pull_id.as_str(),
            "org/open",
            COMMIT,
            model_file().sha256.as_deref().unwrap(),
            sha256(CONFIG).as_str(),
            "verified",
            "downloaded",
            "ada-hf",
            "config.json",
            "model.gguf",
            "The model cache is set",
        ] {
            assert!(body.contains(shown), "{uri} lacks {shown}: {body}");
        }
    }
    puller.stop();
}

/// **The section's re-fetch is an admin's**: no session answers 401, and a
/// person holding no admin grant 403, with no pull shown.
#[tokio::test]
async fn the_sections_refetch_is_an_admins() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[config_file()]).await;
    assert_eq!(rig.ended(&pull_id).await.0, "verified");
    let web = rig.surface(&puller);
    let (_, bea) = signed_in(&rig.web, rig.store(), &mut authenticator(), "bea").await;
    let (status, _, body) = send_as(&web, "GET", "/admin/hugging-face/pulls", None, &bea).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(!body.contains(&pull_id));
    let (status, _, body) = send_as(
        &web,
        "GET",
        "/admin/hugging-face/pulls",
        None,
        "no-such-session",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!body.contains(&pull_id));
    puller.stop();
}

/// **A pull asked through an account never runs without its token**: where
/// the account's seal no longer opens, the pull fails saying so, and
/// neither Hugging Face nor the CDN is asked anything.
#[tokio::test]
async fn a_pull_through_an_account_never_runs_without_its_token() {
    let Some(rig) = rig().await else { return };
    let key = rig
        .dir
        .path()
        .join("authority")
        .join(crate::hugging_face::seal::SEAL_KEY);
    std::fs::remove_file(&key).unwrap();
    crate::hugging_face::seal::write_key(&key, &crate::hugging_face::seal::mint()).unwrap();
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    let (state, reason) = rig.ended(&pull_id).await;
    assert_eq!(state, "failed");
    assert!(reason.unwrap().contains("does not open"));
    assert!(rig.hub().is_empty() && rig.cdn().is_empty());
    puller.stop();
}

/// **The free space counts only what this run has yet to verify**: on a
/// disk with room for the model and the config exactly, the config is
/// checked against its own size once the model is written, never against
/// the model's again.
#[tokio::test]
async fn free_space_counts_only_the_files_this_run_has_yet_to_verify() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(Settings {
        free_space: room_for_both,
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file(), config_file()]).await;
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    puller.stop();
}

/// **A blob that already stands needs no free space**: a pull of a commit
/// whose model the cache holds checks the config against its own size,
/// and the model is found and not fetched.
#[tokio::test]
async fn a_blob_already_standing_needs_no_free_space() {
    let Some(rig) = rig().await else { return };
    std::fs::create_dir_all(rig.blobs()).unwrap();
    std::fs::write(
        rig.blobs().join(model_file().sha256.unwrap()),
        model_bytes(),
    )
    .unwrap();
    let puller = rig.puller(Settings {
        free_space: room_for_both,
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[config_file(), model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 0);
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[1].source.as_deref(), Some("found"));
    puller.stop();
}

/// **A blob two paths share counts once**: a pull of two paths holding the
/// same bytes, on a disk with room for one copy, fetches the blob once and
/// links both paths to it, the second found.
#[tokio::test]
async fn a_blob_two_paths_share_counts_once_in_the_free_space() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(Settings {
        free_space: room_for_the_model,
        ..quick()
    });
    let copy = RepoFile {
        path: "copy/model.gguf".into(),
        ..model_file()
    };
    let (pull_id, _) = rig.ask(&puller, &[model_file(), copy]).await;
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 1);
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("downloaded"));
    assert_eq!(files[1].source.as_deref(), Some("found"));
    for path in ["model.gguf", "copy/model.gguf"] {
        assert_eq!(std::fs::read(rig.snapshot(path)).unwrap(), model_bytes());
    }
    puller.stop();
}

/// **A server that answers a range with the whole body restarts the
/// file**: after a cut, the resume asks from the bytes held, the server
/// answers `200` from byte zero, and the file is written again from its
/// start and verifies.
#[tokio::test]
async fn a_server_that_ignores_the_range_restarts_the_file() {
    let Some(rig) = rig().await else { return };
    rig.fakes
        .modes
        .lock()
        .unwrap()
        .extend([Mode::Cut, Mode::IgnoreRange]);
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    let cdn = rig.cdn();
    assert_eq!(cdn.len(), 2, "{cdn:?}");
    assert_eq!(cdn[1].range, Some(format!("bytes={}-", MODEL_LEN / 2)));
    assert_eq!(
        std::fs::read(rig.blobs().join(model_file().sha256.unwrap())).unwrap(),
        model_bytes()
    );
    puller.stop();
}

/// Waits until the CDN has been asked `n` times, within five seconds.
async fn cdn_asked(rig: &Rig, n: usize) {
    for _ in 0..100 {
        if rig.fakes.fetched.load(Ordering::SeqCst) >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "the CDN was asked {} times",
        rig.fakes.fetched.load(Ordering::SeqCst)
    );
}

/// **A disconnected account stops the pull before its next retry**: the
/// fetch stalls, the account is disconnected, and the retry is never
/// asked. The pull fails saying so.
#[tokio::test]
async fn a_disconnected_account_stops_the_pull_before_its_next_retry() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Stall);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(2),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    sqlx::query("DELETE FROM hugging_face_account")
        .execute(&rig.store().pool)
        .await
        .unwrap();
    let (state, reason) = rig.ended(&pull_id).await;
    assert_eq!(state, "failed");
    assert!(reason.unwrap().contains("disconnected"));
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 1);
    puller.stop();
}

/// **A replaced account stops the pull before its next file**: the model's
/// fetch is held, the account is replaced by another, the model finishes,
/// and the config is never asked for.
#[tokio::test]
async fn a_replaced_account_stops_the_pull_before_its_next_file() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[model_file(), config_file()]).await;
    cdn_asked(&rig, 1).await;
    sqlx::query("UPDATE hugging_face_account SET account = 'bea-hf'")
        .execute(&rig.store().pool)
        .await
        .unwrap();
    rig.fakes.release.notify_one();
    let (state, reason) = rig.ended(&pull_id).await;
    assert_eq!(state, "failed");
    assert!(reason.unwrap().contains("bea-hf is connected"));
    assert!(
        rig.hub()
            .iter()
            .all(|seen| !seen.path.contains("config.json")),
        "{:?}",
        rig.hub()
    );
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("downloaded"));
    assert_eq!(files[1].source, None);
    puller.stop();
}

/// The audit's records of `action` on the pull: (first records, `ok`
/// outcomes, refusals).
async fn pull_records(rig: &Rig, pull_id: &str, action: &str) -> (i64, i64, i64) {
    sqlx::query_as(
        "WITH firsts AS (SELECT audit_id FROM audit \
             WHERE action = $1 AND target_id = $2 AND answers IS NULL AND refusal IS NULL) \
         SELECT (SELECT count(*) FROM firsts), \
                (SELECT count(*) FROM audit WHERE outcome = 'ok' \
                   AND answers IN (SELECT audit_id FROM firsts)), \
                (SELECT count(*) FROM audit \
                   WHERE action = $1 AND target_id = $2 AND refusal IS NOT NULL)",
    )
    .bind(action)
    .bind(pull_id)
    .fetch_one(&rig.store().pool)
    .await
    .unwrap()
}

/// **An admin's cancel stops the running pull at once and keeps its
/// partial**: the fetch stalls past any wait the test takes, the cancel is
/// a first record and its `ok` outcome, the pull ends `cancelled` naming
/// the admin, the partial stands, and the next ask of the file resumes by
/// range from it and verifies.
#[tokio::test]
async fn an_admins_cancel_stops_the_running_pull_and_keeps_its_partial() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Stall);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let partial = rig
        .blobs()
        .join(format!("{}.incomplete", model_file().sha256.unwrap()));
    let mut held = 0;
    for _ in 0..100 {
        held = std::fs::metadata(&partial).map_or(0, |m| m.len());
        if held > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(held > 0, "the partial holds nothing");
    let web = rig.surface(&puller);
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &rig.cookie).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull = rig.store().pull(&pull_id).await.unwrap().unwrap();
    assert_eq!(pull.state, "cancelled");
    assert_eq!(pull.cancelled_by.as_deref(), Some("ada"));
    assert_eq!(pull.reason, None);
    assert_eq!(
        pull_records(&rig, &pull_id, "model pull cancel").await,
        (1, 1, 0)
    );
    let kept = std::fs::metadata(&partial).unwrap().len();
    assert!(kept > 0);
    assert!(!rig.blobs().join(model_file().sha256.unwrap()).exists());

    let (again, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(rig.ended(&again).await, ("verified".into(), None));
    let cdn = rig.cdn();
    assert_eq!(cdn.len(), 2, "{cdn:?}");
    assert_eq!(cdn[1].range, Some(format!("bytes={kept}-")));
    let (_, _, body) = send_as(&web, "GET", "/admin/hugging-face/pulls", None, &rig.cookie).await;
    assert!(body.contains("cancelled by ada"), "{body}");
    puller.stop();
}

/// **A cancel stops a pull waiting for its response's headers**: the CDN
/// holds its answer past any wait the test takes, the cancel ends the pull,
/// and the next ask runs and verifies at once, never waiting out the stall.
#[tokio::test]
async fn a_cancel_stops_a_pull_waiting_for_its_headers() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let web = rig.surface(&puller);
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &rig.cookie).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(rig.ended(&pull_id).await, ("cancelled".into(), None));

    let (again, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(rig.ended(&again).await, ("verified".into(), None));
    assert_eq!(rig.cdn().len(), 2, "{:?}", rig.cdn());
    rig.fakes.release.notify_one();
    puller.stop();
}

/// **A cancel whose COMMIT answers past its bound still reaches the
/// puller** (Spec 2.13): the CDN holds the pull's headers, and the admin's
/// cancel is held just after its COMMIT answered until a moment past the
/// bound. The step runs on to the puller's signal, so the request is
/// answered 303 past the deadline, the pull ends `cancelled` with its
/// `ok` outcome, and the next ask runs and verifies at once, the held pull
/// having stopped.
///
/// Perturbation: bound step four with `deadline::before`, and the request
/// is answered 503 "not made" for a cancel that landed, and the puller,
/// never told, stays in the held pull, so the next ask never runs.
#[tokio::test]
async fn a_cancel_whose_commit_answers_past_its_bound_reaches_the_puller() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let web = rig.surface(&puller);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let signalled = puller.cancels_signalled();
    let held = hold::arm(Point::AdminWriteAnswered);
    let asked = tokio::time::Instant::now();
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &rig.cookie).await;
    let took = asked.elapsed();
    assert_eq!(status, StatusCode::SEE_OTHER, "answered as made: {body}");
    assert!(took >= BOUND, "answered past the bound: {took:?}");
    assert!(
        held.reached() && held.let_go(),
        "held after its commit until past the deadline"
    );
    drop(held);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    assert_eq!(puller.cancels_signalled(), signalled + 1, "signalled once");
    assert_eq!(rig.ended(&pull_id).await, ("cancelled".into(), None));
    assert_eq!(
        pull_records(&rig, &pull_id, "model pull cancel").await,
        (1, 1, 0)
    );

    let (again, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(
        rig.ended(&again).await,
        ("verified".into(), None),
        "the puller was told, so the held pull stopped"
    );
    assert_eq!(rig.cdn().len(), 2, "{:?}", rig.cdn());
    rig.fakes.release.notify_one();
    puller.stop();
}

/// **A cancel stalled before its COMMIT is not made, and says so**: the
/// admin's cancel is held just before its COMMIT until the very deadline,
/// the converse of the cancel that reaches the puller past its bound. The
/// request is answered 503 "not made", the COMMIT was never sent, the pull
/// still runs, the puller holds no cancel, and the first record stands
/// with no outcome. The count of signals is read, not the set the puller
/// holds, since a worker that acted on a signal clears its id.
///
/// Perturbation: await step four with no bound, and the held COMMIT goes
/// out, the pull cancelled while the admin is told nothing was made. Send
/// the puller's signal before the COMMIT, and the count moves.
#[tokio::test]
async fn a_cancel_stalled_before_its_commit_is_not_made() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_millis(1500);
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let web = rig.surface(&puller);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));

    let signalled = puller.cancels_signalled();
    let held = hold::arm(Point::AdminWrite);
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &rig.cookie).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body.contains("the write was not made"), "{body}");
    assert!(!held.let_go(), "the COMMIT was never sent");
    let state = held
        .settled(
            || async { rig.store().pull(&pull_id).await.unwrap().unwrap().state },
            |state| state != "running",
        )
        .await;
    assert_eq!(state, "running", "the pull still runs");
    drop(held);
    assert_eq!(
        puller.cancels_signalled(),
        signalled,
        "the puller was told nothing"
    );
    assert_eq!(puller.cancels_held(), 0);
    assert_eq!(
        pull_records(&rig, &pull_id, "model pull cancel").await,
        (1, 0, 0)
    );
    rig.fakes.release.notify_one();
    puller.stop();
}

/// **A cancel that lands during a blob's check starts no partial's hash**:
/// step 2 hashes a blob that does not match, the pull is held at step 3 as
/// the check's end would hold it, an admin's cancel lands there, and once
/// released the download stops before its partial is opened or hashed, so
/// the hash under way is the only one that finishes after the cancel.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_during_a_blobs_check_starts_no_partials_hash() {
    let Some(rig) = rig().await else { return };
    std::fs::create_dir_all(rig.blobs()).unwrap();
    let wrong: Vec<u8> = model_bytes().iter().map(|b| b.wrapping_add(1)).collect();
    std::fs::write(rig.blobs().join(model_file().sha256.unwrap()), wrong).unwrap();
    let held = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    HOLD_AT_STEP_THREE
        .lock()
        .unwrap()
        .push((rig.blobs(), held.clone()));
    let puller = rig.puller(Settings {
        free_space: hold_at_step_three,
        ..quick()
    });
    let (pull_id, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    for _ in 0..200 {
        if held.0.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        held.0.load(Ordering::SeqCst),
        "the pull never reached step 3"
    );
    // The admin's cancel, written and signalled as the surface does it.
    let web = rig.surface(&puller);
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &rig.cookie).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    held.1.store(true, Ordering::SeqCst);
    // The next ask verifies once the puller has left the cancelled pull.
    let (again, asked) = rig.ask(&puller, &[config_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(rig.ended(&again).await, ("verified".into(), None));

    let partial = rig
        .blobs()
        .join(format!("{}.incomplete", model_file().sha256.unwrap()));
    let hashed = crate::hugging_face::pull::HASHED_PARTIALS
        .lock()
        .unwrap()
        .contains(&partial);
    assert!(!hashed, "a partial was hashed after the cancel");
    assert!(!partial.exists(), "a partial was opened after the cancel");
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 0);
    puller.stop();
}

/// **A later cancel never undoes an earlier one**: pull A is held where a
/// hash would hold it, an admin cancels A, asks pull B and cancels B, and
/// once A is released it stops before its download. The worker is free for
/// the next ask, and A records no file it fetched.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_later_cancel_never_undoes_an_earlier_one() {
    let Some(rig) = rig().await else { return };
    let held = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    HOLD_AT_STEP_THREE
        .lock()
        .unwrap()
        .push((rig.blobs(), held.clone()));
    let puller = rig.puller(Settings {
        free_space: hold_at_step_three,
        ..quick()
    });
    let web = rig.surface(&puller);
    let cancel = |pull_id: String| {
        let (web, cookie) = (web.clone(), rig.cookie.clone());
        async move {
            let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
            let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &cookie).await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        }
    };

    let (first, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    for _ in 0..200 {
        if held.0.load(Ordering::SeqCst) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        held.0.load(Ordering::SeqCst),
        "the pull never reached step 3"
    );
    cancel(first.clone()).await;
    let (second, asked) = rig.ask(&puller, &[config_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    cancel(second).await;
    held.1.store(true, Ordering::SeqCst);

    let (third, asked) = rig.ask(&puller, &[config_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(rig.ended(&third).await, ("verified".into(), None));
    assert_eq!(
        rig.fakes.fetched.load(Ordering::SeqCst),
        0,
        "the cancelled pull fetched its file"
    );
    let files = rig.store().pull_files(&first).await.unwrap();
    assert_eq!(files[0].source, None, "{files:?}");
    // B was cancelled before the puller took it, so leaving a pull never
    // removes its id: the puller drops every id once nothing runs.
    for _ in 0..200 {
        if puller.cancels_held() == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(
        puller.cancels_held(),
        0,
        "a cancelled id outlived the pulls"
    );
    puller.stop();
}

/// **A hash the test holds once it finishes**, by the path hashed, as a
/// long hash would hold the one worker.
fn hold_after_hash(path: &Path) -> Arc<(AtomicBool, AtomicBool)> {
    let held = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    crate::hugging_face::pull::HOLD_AFTER_HASH
        .lock()
        .unwrap()
        .push((path.to_owned(), held.clone()));
    held
}

/// Waits until the pull reaches the hold, within five seconds.
async fn reached(held: &(AtomicBool, AtomicBool), place: &str) {
    for _ in 0..200 {
        if held.0.load(Ordering::SeqCst) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the pull never reached {place}");
}

/// The admin's cancel of `pull_id` through the page, answered `303`.
async fn cancel_through_the_page(rig: &Rig, puller: &Puller, pull_id: &str) {
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(
        &rig.surface(puller),
        "POST",
        &uri,
        Some(String::new()),
        &rig.cookie,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **A cancel during a complete partial's hash names no blob**: the
/// partial holds every byte, its hash is held as a long one would be, an
/// admin's cancel lands, and once the hash finishes the file stops: the
/// partial stays whole, no blob takes its name, no link is written and the
/// file is not recorded.
#[tokio::test]
async fn a_cancel_during_a_complete_partials_hash_names_no_blob() {
    let Some(rig) = rig().await else { return };
    std::fs::create_dir_all(rig.blobs()).unwrap();
    let id = model_file().sha256.unwrap();
    let partial = rig.blobs().join(format!("{id}.incomplete"));
    std::fs::write(&partial, model_bytes()).unwrap();
    let held = hold_after_hash(&partial);
    let puller = rig.puller(quick());
    let (pull_id, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    reached(&held, "its partial's hash").await;
    cancel_through_the_page(&rig, &puller, &pull_id).await;
    held.1.store(true, Ordering::SeqCst);
    // The next ask verifies once the puller has left the cancelled pull.
    let (again, asked) = rig.ask(&puller, &[config_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(rig.ended(&again).await, ("verified".into(), None));

    assert!(
        !rig.blobs().join(&id).exists(),
        "a blob took its name after the cancel"
    );
    assert!(
        std::fs::symlink_metadata(rig.snapshot("model.gguf")).is_err(),
        "a link was written after the cancel"
    );
    assert_eq!(
        std::fs::metadata(&partial).unwrap().len(),
        MODEL_LEN as u64,
        "the partial did not stay"
    );
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[0].source, None, "{files:?}");
    puller.stop();
}

/// **A cancel during a blob's check links nothing**: the blob stands and
/// hashes right, its check is held as a long one would be, an admin's
/// cancel lands, and once the check finishes the file stops: the blob
/// stands as it was, no snapshot link is written and the file is not
/// recorded `found`.
#[tokio::test]
async fn a_cancel_during_a_blobs_check_links_nothing() {
    let Some(rig) = rig().await else { return };
    std::fs::create_dir_all(rig.blobs()).unwrap();
    let blob = rig.blobs().join(model_file().sha256.unwrap());
    std::fs::write(&blob, model_bytes()).unwrap();
    let held = hold_after_hash(&blob);
    let puller = rig.puller(quick());
    let (pull_id, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    reached(&held, "its blob's check").await;
    cancel_through_the_page(&rig, &puller, &pull_id).await;
    held.1.store(true, Ordering::SeqCst);
    let (again, asked) = rig.ask(&puller, &[config_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(rig.ended(&again).await, ("verified".into(), None));

    assert!(
        std::fs::symlink_metadata(rig.snapshot("model.gguf")).is_err(),
        "a link was written after the cancel"
    );
    assert_eq!(std::fs::read(&blob).unwrap(), model_bytes());
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(files[0].source, None, "{files:?}");
    assert_eq!(rig.fakes.fetched.load(Ordering::SeqCst), 0);
    puller.stop();
}

/// **A FIFO at a blob's name is refused and never waited on**: step 2
/// opens the blob without waiting, finds no regular file and fetches the
/// file, whose blob then takes the name. An open that waited would hold the
/// one worker in `open(2)` until a writer came, where no cancel reaches it.
/// A watchdog thread, outside the runtime the open would hold, opens the
/// FIFO's writing end after five seconds, so the test fails rather than
/// hangs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_fifo_at_a_blobs_name_is_refused_and_never_waited_on() {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(rig) = rig().await else { return };
    std::fs::create_dir_all(rig.blobs()).unwrap();
    let blob = rig.blobs().join(model_file().sha256.unwrap());
    let name = std::ffi::CString::new(blob.as_os_str().as_bytes()).unwrap();
    // SAFETY: `name` is a NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    let watch = Arc::new((AtomicBool::new(false), AtomicBool::new(false)));
    let watchdog = {
        let (watch, fifo) = (watch.clone(), blob.clone());
        std::thread::spawn(move || {
            for _ in 0..50 {
                if watch.0.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            // An open that waits for a writer returns once one opens.
            let writer = std::fs::OpenOptions::new()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&fifo);
            watch.1.store(writer.is_ok(), Ordering::SeqCst);
        })
    };
    let puller = rig.puller(quick());
    let (pull_id, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    let ended = rig.ended(&pull_id).await;
    watch.0.store(true, Ordering::SeqCst);
    watchdog.join().unwrap();
    assert!(
        !watch.1.load(Ordering::SeqCst),
        "the puller waited on the FIFO until the watchdog opened it"
    );
    assert_eq!(ended, ("verified".into(), None));
    assert!(std::fs::symlink_metadata(&blob).unwrap().is_file());
    assert_eq!(std::fs::read(&blob).unwrap(), model_bytes());
    puller.stop();
}

/// **A commit that outlasts the read-back's bound**, by a deferred trigger
/// on the act's `ok` outcome, as `admin_tests` slows a disable's.
async fn slow_the_commit_of(s: &Store, action: &str, secs: f64) {
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE OR REPLACE FUNCTION slow_commit() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN PERFORM pg_sleep({secs}); RETURN NULL; END $$"
    )))
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE CONSTRAINT TRIGGER slow_commit AFTER INSERT ON audit \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW \
         WHEN (NEW.action = '{action}' AND NEW.outcome = 'ok') \
         EXECUTE FUNCTION slow_commit()"
    )))
    .execute(&s.pool)
    .await
    .unwrap();
}

/// Gives up on the answer of the next commit of `kind` at 100 ms, with
/// the read-back bounded at 200 ms, so a commit slowed past both answers
/// with its outcome unknown and lands after.
fn lose_the_next_commit_of(kind: &'static str) {
    crate::store::commit::GIVE_UP_ON_COMMIT
        .with(|g| g.set(Some((kind, Duration::from_millis(100)))));
    crate::store::commit::READ_BACK_BOUND_FOR_TEST
        .with(|b| b.set(Some(Duration::from_millis(200))));
}

/// **A pull whose ask's answer was lost still runs**: the ask's commit
/// outlasts the read-back's bound, so the ask answers with its outcome
/// unknown, and the pull lands after the ask has returned, with nothing to
/// wake the puller for it. The idle puller reads the store again within
/// `idle_recheck` and runs it.
#[tokio::test]
async fn a_pull_whose_asks_answer_was_lost_still_runs() {
    let Some(rig) = rig().await else { return };
    slow_the_commit_of(rig.store(), "model pull", 1.5).await;
    let puller = rig.puller(Settings {
        idle_recheck: Duration::from_millis(200),
        ..quick()
    });
    let s = rig.store();
    let pull_id = s.mint_key("mp").await.unwrap();
    let first = s
        .audit_first(
            Principal::Person {
                person_id: &rig.admin,
                method: PersonMethod::Session,
            },
            Target::ModelPull(&pull_id),
            "model pull",
        )
        .await
        .unwrap();
    lose_the_next_commit_of("model pull");
    let asked = puller
        .ask(
            &rig.admin,
            rig.session_id,
            &first,
            &pull_id,
            &repo(),
            COMMIT,
            Some("ada-hf"),
            &[model_file()],
        )
        .await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert!(crate::store::commit::outcome_unknown(&asked), "{asked:?}");
    for _ in 0..100 {
        if s.pull(&pull_id).await.unwrap().is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(rig.ended(&pull_id).await, ("verified".into(), None));
    puller.stop();
}

/// **A cancel whose answer was lost still reaches the puller**: the
/// cancel's commit outlasts the read-back's bound, so the page says
/// that it is not known, and the running file stops at once all the same.
/// While the store still calls the pull running, the puller takes it again
/// and resumes by range from its partial, so a signal for a cancel that has
/// not landed costs one fetch again. The cancel then lands.
#[tokio::test]
async fn a_cancel_whose_answer_was_lost_still_reaches_the_puller() {
    let Some(rig) = rig().await else { return };
    {
        let mut modes = rig.fakes.modes.lock().unwrap();
        modes.push_back(Mode::Stall);
        modes.push_back(Mode::Stall);
    }
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let partial = rig
        .blobs()
        .join(format!("{}.incomplete", model_file().sha256.unwrap()));
    for _ in 0..100 {
        if std::fs::metadata(&partial).map_or(0, |m| m.len()) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    slow_the_commit_of(rig.store(), "model pull cancel", 3.0).await;
    lose_the_next_commit_of("model pull cancel");
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(
        &rig.surface(&puller),
        "POST",
        &uri,
        Some(String::new()),
        &rig.cookie,
    )
    .await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::SERVICE_UNAVAILABLE, crate::fault::UNKNOWN)
    );
    // The stalled read ended at the signal, before the cancel landed.
    cdn_asked(&rig, 2).await;
    assert_eq!(
        rig.store().pull(&pull_id).await.unwrap().unwrap().state,
        "running"
    );
    assert_eq!(
        rig.cdn()[1].range,
        Some(format!("bytes={}-", MODEL_LEN / 2))
    );
    assert_eq!(rig.ended(&pull_id).await, ("cancelled".into(), None));
    puller.stop();
}

/// A cancel of unknown outcome that lands after the puller took the pull
/// again stops it before its next retry (#132).
///
/// Perturbation: at a retry, check the signalled cancel alone and never the
/// pull's row, and the cancelled pull asks the CDN a third time.
#[tokio::test]
async fn a_cancel_that_lands_late_stops_the_pull_before_its_retry() {
    let Some(rig) = rig().await else { return };
    {
        let mut modes = rig.fakes.modes.lock().unwrap();
        modes.push_back(Mode::Stall);
        modes.push_back(Mode::Stall);
    }
    // The second fetch stalls for longer than the cancel takes to land.
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(8),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let partial = rig
        .blobs()
        .join(format!("{}.incomplete", model_file().sha256.unwrap()));
    for _ in 0..100 {
        if std::fs::metadata(&partial).map_or(0, |m| m.len()) > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    slow_the_commit_of(rig.store(), "model pull cancel", 3.0).await;
    lose_the_next_commit_of("model pull cancel");
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, _) = send_as(
        &rig.surface(&puller),
        "POST",
        &uri,
        Some(String::new()),
        &rig.cookie,
    )
    .await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    cdn_asked(&rig, 2).await;
    assert_eq!(
        rig.store().pull(&pull_id).await.unwrap().unwrap().state,
        "running",
        "the puller took the pull again before the cancel landed"
    );
    assert_eq!(rig.ended(&pull_id).await, ("cancelled".into(), None));
    // Past the second fetch's stall, where a retry would be asked.
    for _ in 0..240 {
        if rig.fakes.fetched.load(Ordering::SeqCst) > 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let files = rig.store().pull_files(&pull_id).await.unwrap();
    assert_eq!(
        rig.fakes.fetched.load(Ordering::SeqCst),
        2,
        "a cancelled pull asked the CDN again: {files:?}"
    );
    puller.stop();
}

/// **A cancel takes the admin writes' order**: an identity out of its
/// shape is the ask's fault, recorded nowhere; a person holding no admin
/// grant is refused with one record; an unknown pull is not found and a
/// pull that has ended is the ask's fault, each recorded nowhere.
#[tokio::test]
async fn a_cancel_takes_the_admin_writes_order() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let (pull_id, _) = rig.ask(&puller, &[config_file()]).await;
    assert_eq!(rig.ended(&pull_id).await.0, "verified");
    let web = rig.surface(&puller);
    let cancel = |id: &str| format!("/admin/hugging-face/pulls/{id}/cancel");
    let (status, _, _) = send_as(
        &web,
        "POST",
        &cancel("mp-nothex"),
        Some(String::new()),
        &rig.cookie,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, bea) = signed_in(&rig.web, rig.store(), &mut authenticator(), "bea").await;
    let (status, _, _) = send_as(&web, "POST", &cancel(&pull_id), Some(String::new()), &bea).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _, _) = send_as(
        &web,
        "POST",
        &cancel("mp-0123456789abcdef"),
        Some(String::new()),
        &rig.cookie,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, body) = send_as(
        &web,
        "POST",
        &cancel(&pull_id),
        Some(String::new()),
        &rig.cookie,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        pull_records(&rig, &pull_id, "model pull cancel").await,
        (0, 0, 1)
    );
    assert_eq!(
        pull_records(&rig, "mp-0123456789abcdef", "model pull cancel").await,
        (0, 0, 0)
    );
    assert_eq!(
        rig.store().pull(&pull_id).await.unwrap().unwrap().state,
        "verified"
    );
    puller.stop();
}

/// **The token enters no log line, page or error of a pull**: a pull
/// through the account that verifies and one whose body's digest differs,
/// with every log line at every level captured, the cache's section and
/// every pull's reason, and the audit, none of them carries the token.
#[tokio::test]
async fn a_pull_carries_its_token_into_no_log_line_page_or_error() {
    let captured = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    let (verified, _) = rig.ask(&puller, &[config_file(), model_file()]).await;
    assert_eq!(rig.ended(&verified).await.0, "verified");
    std::fs::remove_file(rig.blobs().join(model_file().sha256.unwrap())).unwrap();
    rig.fakes.modes.lock().unwrap().push_back(Mode::Wrong);
    let (failed, _) = rig.ask(&puller, &[model_file()]).await;
    let (state, reason) = rig.ended(&failed).await;
    assert_eq!(state, "failed");
    let web = rig.surface(&puller);
    let (_, _, section) =
        send_as(&web, "GET", "/admin/hugging-face/pulls", None, &rig.cookie).await;
    assert!(section.contains(&failed), "{section}");
    let audit = sqlx::query_scalar::<_, Option<String>>(
        "SELECT string_agg(row_to_json(a)::text, E'\\n') FROM audit a",
    )
    .fetch_one(&rig.store().pool)
    .await
    .unwrap()
    .unwrap_or_default();
    let logged = String::from_utf8_lossy(&captured.0.lock().unwrap()).into_owned();
    assert!(
        logged.contains(&format!("the pull {failed} failed")),
        "the capture missed the puller's line: {logged}"
    );
    assert!(!logged.contains(TOKEN), "a log line holds the token");
    assert!(!section.contains(TOKEN), "the section holds the token");
    assert!(!reason.unwrap().contains(TOKEN), "a reason holds the token");
    assert!(!audit.contains(TOKEN), "the audit holds the token");
    puller.stop();
}

/// **A cancel runs from its first record to its outcome in a task the
/// request cannot cancel** (Spec 2.13, #150): the cancel's request is
/// dropped while its first record is held, and the cancel still lands, its
/// first record answered by its `ok` outcome, and the puller is still
/// told: the pull held on its headers ends, the next ask runs and verifies
/// at once rather than waiting out the stall, and the section reads the
/// pull cancelled.
///
/// Perturbation: run step four in the request's own future
/// (`admin::step_four` awaiting it in place), and the first write's
/// outcome never comes.
#[tokio::test]
async fn a_cancel_dropped_at_its_first_record_still_lands_and_tells_the_puller() {
    use crate::admin_tests::{dropped_at_the_hold, outcome_of};
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let web = rig.surface(&puller);
    dropped_at_the_hold(
        &web,
        &rig.admin,
        &rig.cookie,
        &format!("/admin/hugging-face/pulls/{pull_id}/cancel"),
        String::new(),
    )
    .await;
    assert_eq!(
        outcome_of(rig.store(), &rig.admin, "model pull cancel").await,
        "ok"
    );
    assert_eq!(rig.ended(&pull_id).await, ("cancelled".into(), None));

    let (again, asked) = rig.ask(&puller, &[model_file()]).await;
    assert!(asked.is_ok(), "{asked:?}");
    assert_eq!(
        rig.ended(&again).await,
        ("verified".into(), None),
        "the puller was told, so the next pull ran at once"
    );
    let (_, _, body) = send_as(&web, "GET", "/admin/hugging-face/pulls", None, &rig.cookie).await;
    assert!(body.contains("cancelled by ada"), "{body}");
    rig.fakes.release.notify_one();
    puller.stop();
}

/// **A disk one byte short of the model and the config together**, its
/// free space fixed whatever is written.
fn short_of_both(_: &Path) -> std::io::Result<u64> {
    Ok((MODEL_LEN + CONFIG.len() - 1) as u64)
}

/// **A pull the running ones' owed bytes would overrun waits for space,
/// and starts when one ends** (the operator's ruling of 2026-11-29, Spec
/// 2.15): with the model's pull held at its fetch, still owing every byte,
/// a pull of the config on a disk one byte short of both waits queued,
/// checked, saying it waits for space and what the running ones still owe;
/// once the model's pull ends, the config's runs and is verified.
///
/// Perturbation: count no running pull's owed bytes, and the config's pull
/// runs beside the model's.
#[tokio::test]
async fn a_pull_waits_for_the_space_the_running_ones_still_owe() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        free_space: short_of_both,
        ..quick()
    });
    let (model, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    taken(&rig, &model).await;
    let (config, asked) = rig.ask(&puller, &[config_file()]).await;
    asked.unwrap();
    let mut why = None;
    for _ in 0..200 {
        let pull = rig.store().pull(&config).await.unwrap().unwrap();
        if pull.waiting_for.is_some() {
            why = Some(pull);
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let waiting = why.expect("the config's pull says why it waits");
    assert_eq!(waiting.state, "queued");
    assert!(waiting.checked);
    let why = waiting.waiting_for.unwrap();
    assert!(
        why.starts_with("waits for space: ")
            && why.contains("still owed to the downloads that run"),
        "{why}"
    );
    assert_eq!(state_of(&rig, &model).await, "running");
    rig.fakes.release.notify_one();
    assert_eq!(rig.ended(&model).await, ("verified".into(), None));
    assert_eq!(rig.ended(&config).await, ("verified".into(), None));
    assert_eq!(
        rig.store()
            .pull(&config)
            .await
            .unwrap()
            .unwrap()
            .waiting_for,
        None
    );
    puller.stop();
}

/// The free space of `org/other` cannot be read; every other has plenty.
fn none_read_of_other(dir: &Path) -> std::io::Result<u64> {
    match dir.to_string_lossy().contains("models--org--other") {
        true => Err(std::io::Error::other("not read")),
        false => plenty(dir),
    }
}

/// **A download that cannot start holds no other back** (#699, Spec 2.15):
/// with the model's pull held at its fetch, one whose free space cannot be read
/// waits and says so, and the next behind it runs and is verified.
#[tokio::test]
async fn a_pull_that_cannot_start_holds_no_other_back() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    let puller = rig.puller(Settings {
        at_once: 3,
        stall: Duration::from_secs(60),
        free_space: none_read_of_other,
        ..quick()
    });
    let (model, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    taken(&rig, &model).await;
    let [other, behind] = ["org/other", "org/behind"].map(|r| RepoId::parse(r).unwrap());
    let (stuck, asked) = rig.ask_of(&puller, &other, &[config_file()]).await;
    asked.unwrap();
    let (next, asked) = rig.ask_of(&puller, &behind, &[config_file()]).await;
    asked.unwrap();
    assert_eq!(rig.ended(&next).await, ("verified".into(), None));
    assert_eq!(state_of(&rig, &model).await, "running");
    let by = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let stuck = rig.store().pull(&stuck).await.unwrap().unwrap();
        assert_eq!(stuck.state, "queued");
        if stuck.waiting_for.as_deref() == Some(crate::hugging_face::pull::CANNOT_START) {
            break;
        }
        assert!(tokio::time::Instant::now() < by, "{stuck:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    rig.fakes.release.notify_one();
    assert_eq!(rig.ended(&model).await, ("verified".into(), None));
    puller.stop();
}

/// **A found part's check takes no download slot** (the operator's ruling
/// of 2026-11-29, Spec 2.15): with one download slot, held by the model's
/// pull at its fetch, a pull of the config, whose blob the cache already
/// holds, is checked, found and verified while the model's pull still
/// runs, and nothing of the config is fetched.
///
/// Perturbation: start no check while every download slot is taken, and
/// the config's pull waits for the model's.
#[tokio::test]
async fn a_found_parts_check_runs_while_a_download_runs() {
    let Some(rig) = rig().await else { return };
    std::fs::create_dir_all(rig.blobs()).unwrap();
    std::fs::write(rig.blobs().join(config_file().blob_id), CONFIG).unwrap();
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    // The stall past any wait the test takes, so the held fetch is held
    // until `release` and never retried while the assertions run.
    let puller = rig.puller(Settings {
        at_once: 1,
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (model, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    taken(&rig, &model).await;
    let (config, asked) = rig.ask(&puller, &[config_file()]).await;
    asked.unwrap();
    assert_eq!(rig.ended(&config).await, ("verified".into(), None));
    assert_eq!(state_of(&rig, &model).await, "running");
    let files = rig.store().pull_files(&config).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("found"));
    rig.fakes.release.notify_one();
    assert_eq!(rig.ended(&model).await, ("verified".into(), None));
    puller.stop();
}

/// A pull's row written `cancelled` as a re-pick writes the pull it
/// replaces, with no word to the puller: the gap before the cancel's
/// signal, in which the pull's task still downloads.
async fn cancelled_unsignalled(rig: &Rig, pull_id: &str) {
    sqlx::query(
        "UPDATE model_pull SET state = 'cancelled', finished_at = now(), cancelled_by = $2, \
         waiting_for = NULL WHERE pull_id = $1",
    )
    .bind(pull_id)
    .bind(&rig.admin)
    .execute(&rig.store().pool)
    .await
    .unwrap();
}

/// Waits until `pull_id` says why it waits, within ten seconds.
async fn waits(rig: &Rig, pull_id: &str) -> String {
    for _ in 0..200 {
        let pull = rig.store().pull(pull_id).await.unwrap().unwrap();
        if let Some(why) = pull.waiting_for {
            return why;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the pull {pull_id} never said why it waits");
}

/// **A pull of a file another download still writes waits for it, even
/// once that download's row is cancelled, and holds no other pull back**
/// (the fix round of 2026-11-29): with the model's pull held at its fetch,
/// a second pull of the model waits, saying it waits for the first's
/// download of the same file. With the first's row written `cancelled` and
/// no word yet to the puller, as a re-pick leaves it, a pull of the config
/// asked after it runs and is verified, and the second still waits, the
/// file asked of the CDN once. Once the first hears its cancel and stops,
/// the second runs and is verified.
///
/// Perturbations: count only the rows that run, and the second pull
/// fetches the file beside the first; stop the dispatcher at the oldest
/// checked pull that waits, and the config's pull never runs.
#[tokio::test]
async fn a_pull_of_a_file_another_still_writes_waits_and_holds_no_other_back() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    // The header's wait held past any the test takes, so the first never
    // retries its fetch while it holds the file.
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (first, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    cdn_asked(&rig, 1).await;
    let (second, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    let why = waits(&rig, &second).await;
    assert_eq!(
        why,
        format!(
            "waits for the download {first} of the same file to end, then finds it in the cache"
        )
    );
    cancelled_unsignalled(&rig, &first).await;
    let (config, asked) = rig.ask(&puller, &[config_file()]).await;
    asked.unwrap();
    assert_eq!(rig.ended(&config).await, ("verified".into(), None));
    let still = rig.store().pull(&second).await.unwrap().unwrap();
    assert_eq!(still.state, "queued");
    assert_eq!(still.waiting_for.as_deref(), Some(why.as_str()));
    assert_eq!(rig.cdn().len(), 1, "{:?}", rig.cdn());
    puller.cancel(&first);
    assert_eq!(rig.ended(&second).await, ("verified".into(), None));
    puller.stop();
}

/// **A blob standing whole is found, never fetched from zero, where its
/// part was marked to be fetched** (the fix round of 2026-11-29): a second
/// pull of the model, checked while the first's download held the file and
/// so marked to fetch it, waits; the blob then stands whole with no kept
/// check, as a download whose kept check was never written leaves it, and
/// once the first is cancelled the second finds the blob by its hash,
/// recorded `found`, and asks the CDN nothing.
///
/// Perturbation: hash no part the check stage marked to fetch, and the
/// second pull fetches the file from zero.
#[tokio::test]
async fn a_standing_blob_is_found_where_its_part_was_marked_to_fetch() {
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Held);
    // The header's wait held past any the test takes, so the first never
    // retries its fetch while it holds the file.
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (first, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    cdn_asked(&rig, 1).await;
    let (second, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    waits(&rig, &second).await;
    let files = rig.store().pull_files(&second).await.unwrap();
    assert!(files[0].fetching, "the second's part is marked to fetch");
    std::fs::write(
        rig.blobs().join(model_file().sha256.unwrap()),
        model_bytes(),
    )
    .unwrap();
    cancel_through_the_page(&rig, &puller, &first).await;
    assert_eq!(rig.ended(&second).await, ("verified".into(), None));
    let files = rig.store().pull_files(&second).await.unwrap();
    assert_eq!(files[0].source.as_deref(), Some("found"));
    assert_eq!(rig.cdn().len(), 1, "{:?}", rig.cdn());
    puller.stop();
}

/// **A panic in a download gives its pull back** (the fix round of
/// 2026-11-29): the first download task of a pull panics, and the
/// dispatcher takes the pull up again and it is verified.
///
/// Perturbation: give the hold back after the task's match alone, as
/// before, and the pull is held until a restart.
#[tokio::test]
async fn a_panic_in_a_download_gives_its_pull_back() {
    let Some(rig) = rig().await else { return };
    let puller = rig.puller(quick());
    crate::hugging_face::pull::PANIC_NEXT_DOWNLOAD
        .lock()
        .unwrap()
        .push(rig.root());
    let (pull, asked) = rig.ask(&puller, &[model_file()]).await;
    asked.unwrap();
    assert_eq!(rig.ended(&pull).await, ("verified".into(), None));
    assert!(
        crate::hugging_face::pull::PANIC_NEXT_DOWNLOAD
            .lock()
            .unwrap()
            .iter()
            .all(|root| *root != rig.root()),
        "the panic was taken"
    );
    puller.stop();
}

/// This process's descriptors that are open on `path`.
fn descriptors_of(path: &Path) -> Vec<i32> {
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let on_it = std::fs::read_link(entry.path()).ok()? == path;
            on_it.then(|| entry.file_name().to_str()?.parse().ok())?
        })
        .collect()
}

/// **A download that has ended holds its partial's lock no longer**, though a
/// copy of the open file still stands, as in a program that was just started
/// (#646).
///
/// Perturbation: let the lock go by the close alone.
#[tokio::test]
async fn an_ended_download_lets_its_lock_go_past_a_copy() {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let Some(rig) = rig().await else { return };
    rig.fakes.modes.lock().unwrap().push_back(Mode::Stall);
    let puller = rig.puller(Settings {
        stall: Duration::from_secs(60),
        ..quick()
    });
    let (pull_id, _) = rig.ask(&puller, &[model_file()]).await;
    cdn_asked(&rig, 1).await;
    let partial = rig
        .blobs()
        .join(format!("{}.incomplete", model_file().sha256.unwrap()));
    let mut held = 0;
    for _ in 0..200 {
        held = std::fs::metadata(&partial).map_or(0, |m| m.len());
        if held > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(held > 0, "the partial holds nothing");
    let partial = std::fs::canonicalize(&partial).unwrap();
    let theirs = *descriptors_of(&partial)
        .first()
        .expect("the download holds its partial open");
    // SAFETY: `theirs` is open on the partial, and the download waits on its fetch.
    let copy = unsafe { libc::dup(theirs) };
    assert!(copy >= 0, "the descriptor was not copied");
    // SAFETY: `copy` is a new descriptor that nothing else owns.
    let copy = unsafe { OwnedFd::from_raw_fd(copy) };

    let web = rig.surface(&puller);
    let uri = format!("/admin/hugging-face/pulls/{pull_id}/cancel");
    let (status, _, body) = send_as(&web, "POST", &uri, Some(String::new()), &rig.cookie).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let mine = vec![copy.as_raw_fd()];
    let mut open = descriptors_of(&partial);
    for _ in 0..200 {
        if open == mine {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        open = descriptors_of(&partial);
    }
    assert_eq!(open, mine, "the download closed its own descriptors");

    let next = std::fs::File::open(&partial).unwrap();
    // SAFETY: `flock` on a descriptor `next` owns, open for the call.
    let taken = unsafe { libc::flock(next.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    assert_eq!(
        taken, 0,
        "the ended download's lock still stands on the copy, so the next is refused"
    );
    puller.stop();
}
