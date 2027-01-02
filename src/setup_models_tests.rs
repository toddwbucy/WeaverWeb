//! conforms: web-the-declaration-runs-in-the-order-of-the-work
//! conforms: web-the-models-roster-is-one-decoder-and-at-most-one-adapter
//! conforms: web-a-pick-asks-hugging-face-only-after-the-admin-gate
//! conforms: web-an-adapters-pick-carries-a-finite-scale
//! conforms: web-the-base-identity-is-blake3-over-the-parts-in-split-order
//! conforms: web-an-open-setups-adapter-pick-can-be-dropped-and-a-confirmed-setups-cannot
//!
//! The model's and the adapter's picks (Spec 6.2,
//! `src/surfaces/setup/models.rs`), the decoder's on the Workbench's Model
//! step (Spec 6.6) and the adapter's on its own page, against a fake
//! Hugging Face of its own that lists repositories, answers a
//! file's `HEAD`, serves a file's bytes by range, gates one repository
//! until the test grants it, and counts what it was asked. Two parts show
//! as one choice. A header is read by range, kept, and "not read" past its
//! bound. A gated repository offers no pick until it is granted. A pick
//! asks one pull with its record, the sizes the listing's. A crafted pick
//! and an adapter's pick without a finite scale are refused, saving
//! nothing, and no pick reaches Hugging Face before the admin gate. A
//! role picked again replaces its row, and an open setup's adapter pick
//! is dropped by a write of its own. The base's identity is "not read"
//! while it is owed and computed at a start. The models drive's need
//! counts a shared blob once. At most four header reads run at once. Each
//! DB-backed test runs on a store of its own. No byte, name or address
//! here is a real model's or a real host's.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::admin_tests::{admin, form, send_as, signed_in};
use crate::box_report::{BoxReports, Kept};
use crate::gguf::build::{F32, Gguf, STRING};
use crate::hugging_face::RepoId;
use crate::hugging_face_tests::absent;
use crate::passkeys_tests::authenticator;
use crate::setup_tests::{Rig, audited, begin, page, rig_full, walk};
use crate::store::Store;
use crate::surfaces::hugging_face::bytes;

pub(crate) const COMMIT: &str = "27b350a791e81d9a4d1ddca1c49282e9ec533768";

fn hex(d: ring::digest::Digest) -> String {
    crate::store::identity::hex(d.as_ref())
}

fn sha256(bytes: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, bytes))
}

pub(crate) fn git_blob_id(bytes: &[u8]) -> String {
    let mut c = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    c.update(format!("blob {}\0", bytes.len()).as_bytes());
    c.update(bytes);
    hex(c.finish())
}

/// `n` bytes of a pattern seeded by `seed`, standing for a model's tensors.
fn filler(seed: u32, n: usize) -> Vec<u8> {
    (0..n as u32)
        .map(|i| (i.wrapping_mul(2_654_435_761).wrapping_add(seed) >> 13) as u8)
        .collect()
}

fn with_filler(header: Vec<u8>, seed: u32, n: usize) -> Vec<u8> {
    let mut bytes = header;
    bytes.extend(filler(seed, n));
    bytes
}

struct Repo {
    name: &'static str,
    gated: bool,
    files: Vec<(&'static str, Vec<u8>)>,
}

/// The split model's two parts: part 1 a model's header with its split,
/// then its tensors' stand-in, and part 2 other bytes.
pub(crate) fn split_parts() -> (Vec<u8>, Vec<u8>) {
    let header = Gguf::model("granite")
        .u16("split.no", 0)
        .u16("split.count", 2)
        .bytes();
    (with_filler(header, 1, 200_000), filler(2, 150_000))
}

/// The one part of a model kept in git: a model's header, then its
/// tensors' stand-in.
fn in_git_part() -> Vec<u8> {
    with_filler(Gguf::model("granite").bytes(), 12, 5_000)
}

fn twin_part() -> Vec<u8> {
    let header = Gguf::model("granite")
        .u16("split.no", 0)
        .u16("split.count", 2)
        .bytes();
    with_filler(header, 3, 40_000)
}

fn repos() -> Vec<Repo> {
    let (one, two) = split_parts();
    let model = |seed| with_filler(Gguf::model("granite").bytes(), seed, 1_000);
    let adapter = with_filler(
        Gguf::new()
            .string("general.architecture", "granite")
            .string("general.type", "adapter")
            .string("adapter.type", "lora")
            .bytes(),
        4,
        2_000,
    );
    // A string whose length claims 17 MiB, so the header runs past the
    // read's bound.
    let long = Gguf::new()
        .raw("general.name", STRING, &(17u64 << 20).to_le_bytes())
        .bytes();
    let mismatch = with_filler(Gguf::model("granite").u16("split.count", 3).bytes(), 5, 100);
    // A model's `general.type` followed by a float one, the last standing.
    let float_type = with_filler(
        Gguf::model("granite")
            .raw("general.type", F32, &1.5f32.to_le_bytes())
            .bytes(),
        9,
        100,
    );
    let mut many = Vec::new();
    for (at, name) in [
        "a0.gguf", "a1.gguf", "a2.gguf", "a3.gguf", "a4.gguf", "a5.gguf", "a6.gguf", "a7.gguf",
    ]
    .into_iter()
    .enumerate()
    {
        many.push((name, model(10 + at as u32)));
    }
    vec![
        Repo {
            name: "org/split",
            gated: false,
            files: vec![
                ("m-00002-of-00002.gguf", two),
                ("config.json", b"{}\n".to_vec()),
                ("m-00001-of-00002.gguf", one),
            ],
        },
        Repo {
            name: "org/lone",
            gated: false,
            files: vec![("lone.gguf", model(6))],
        },
        Repo {
            name: "org/adapter",
            gated: false,
            files: vec![("adapter.gguf", adapter)],
        },
        Repo {
            name: "org/gated",
            gated: true,
            files: vec![("g.gguf", model(7))],
        },
        Repo {
            name: "org/long",
            gated: false,
            files: vec![("long.gguf", long)],
        },
        Repo {
            name: "org/mismatch",
            gated: false,
            files: vec![
                ("x-00001-of-00002.gguf", mismatch),
                ("x-00002-of-00002.gguf", filler(8, 100)),
            ],
        },
        Repo {
            name: "org/twin",
            gated: false,
            files: vec![
                ("t-00001-of-00002.gguf", twin_part()),
                ("t-00002-of-00002.gguf", twin_part()),
            ],
        },
        Repo {
            name: "org/many",
            gated: false,
            files: many,
        },
        // A private model, which only the token `seen-token` sees.
        Repo {
            name: "org/private",
            gated: false,
            files: vec![("p.gguf", in_git_part())],
        },
        // A model whose one part is kept in git, not LFS.
        Repo {
            name: "org/in-git",
            gated: false,
            files: vec![("in-git.gguf", in_git_part())],
        },
        // A model whose maximum context, 2048, is below the box's
        // max-tokens-per-turn, the header's last value standing.
        Repo {
            name: "org/short",
            gated: false,
            files: vec![(
                "s.gguf",
                with_filler(
                    Gguf::model("granite")
                        .u32("granite.context_length", 2048)
                        .bytes(),
                    11,
                    100,
                ),
            )],
        },
        // A model of a file type the serving decode binding does not admit,
        // Q4_K_M (15), the header's last value standing (Spec 6.2).
        Repo {
            name: "org/q4",
            gated: false,
            files: vec![(
                "q4.gguf",
                with_filler(
                    Gguf::model("granite").u32("general.file_type", 15).bytes(),
                    12,
                    100,
                ),
            )],
        },
        Repo {
            name: "org/float-type",
            gated: false,
            files: vec![("f.gguf", float_type)],
        },
    ]
}

#[derive(Default)]
pub(crate) struct Fake {
    repos: Vec<Repo>,
    /// Whether the gated repository is granted to the account.
    granted: AtomicBool,
    /// Every request, of any kind.
    requests: AtomicUsize,
    /// The ranges of the header reads, each `bytes=0-<end>`.
    header_reads: Mutex<Vec<(String, String)>>,
    in_flight: AtomicUsize,
    most_in_flight: AtomicUsize,
    /// How long a header read is held before its answer.
    header_delay: Mutex<Duration>,
}

impl Fake {
    fn repo(&self, owner: &str, name: &str) -> Option<&Repo> {
        let full = format!("{owner}/{name}");
        self.repos.iter().find(|r| r.name == full)
    }

    fn header_reads(&self) -> usize {
        self.header_reads.lock().unwrap().len()
    }
}

async fn listing(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    UrlPath((owner, name, revision)): UrlPath<(String, String, String)>,
) -> Response {
    fake.requests.fetch_add(1, Ordering::SeqCst);
    let Some(repo) = fake.repo(&owner, &name) else {
        return absent(&headers);
    };
    if revision != "main" && revision != COMMIT {
        return (
            StatusCode::NOT_FOUND,
            [("x-error-code", "RevisionNotFound")],
            "",
        )
            .into_response();
    }
    let siblings: Vec<serde_json::Value> = repo
        .files
        .iter()
        .map(|(path, bytes)| {
            let mut sibling = serde_json::json!({
                "rfilename": path,
                "size": bytes.len(),
                "blobId": git_blob_id(bytes),
            });
            // A `.gguf` file is kept in LFS, but for `in-git.gguf`, which
            // stands for a small file Hugging Face keeps in git.
            if path.ends_with(".gguf") && *path != "in-git.gguf" {
                sibling["lfs"] = serde_json::json!({ "sha256": sha256(bytes) });
            }
            sibling
        })
        .collect();
    axum::Json(serde_json::json!({
        "sha": COMMIT,
        "gated": if repo.gated { serde_json::json!("manual") } else { serde_json::json!(false) },
        "private": false,
        "siblings": siblings,
    }))
    .into_response()
}

/// **A file's resolve**: gated where the repository is gated and not
/// granted, the commit alone, and the bytes from the range asked.
async fn resolve(
    State(fake): State<Arc<Fake>>,
    headers: HeaderMap,
    UrlPath((owner, name, revision, path)): UrlPath<(String, String, String, String)>,
) -> Response {
    fake.requests.fetch_add(1, Ordering::SeqCst);
    let Some(repo) = fake.repo(&owner, &name) else {
        return absent(&headers);
    };
    if repo.gated && !fake.granted.load(Ordering::SeqCst) {
        return (StatusCode::FORBIDDEN, [("x-error-code", "GatedRepo")], "").into_response();
    }
    // A private repository answers 404 to a token that cannot see it, as
    // Hugging Face answers one.
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok());
    if repo.name == "org/private" && bearer != Some("Bearer seen-token") {
        return (
            StatusCode::NOT_FOUND,
            [("x-error-code", "RepoNotFound")],
            "",
        )
            .into_response();
    }
    if revision != COMMIT {
        return (
            StatusCode::NOT_FOUND,
            [("x-error-code", "RevisionNotFound")],
            "",
        )
            .into_response();
    }
    let Some((_, bytes)) = repo.files.iter().find(|(p, _)| *p == path) else {
        return (
            StatusCode::NOT_FOUND,
            [("x-error-code", "EntryNotFound")],
            "",
        )
            .into_response();
    };
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let len = bytes.len();
    let Some(range) = range else {
        return (
            [(header::CONTENT_LENGTH, len.to_string())],
            Body::from(bytes.clone()),
        )
            .into_response();
    };
    let (from, to) = range
        .strip_prefix("bytes=")
        .and_then(|r| r.split_once('-'))
        .expect("a range of bytes");
    let start: usize = from.parse().unwrap();
    let end = if to.is_empty() {
        len - 1
    } else {
        to.parse::<usize>().unwrap().min(len - 1)
    };
    let header_read = start == 0 && !to.is_empty();
    if header_read {
        fake.header_reads
            .lock()
            .unwrap()
            .push((format!("{owner}/{name}/{path}"), range.clone()));
        let now = fake.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        fake.most_in_flight.fetch_max(now, Ordering::SeqCst);
        let delay = *fake.header_delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        fake.in_flight.fetch_sub(1, Ordering::SeqCst);
    }
    (
        StatusCode::PARTIAL_CONTENT,
        [
            (header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}")),
            (header::CONTENT_LENGTH, (end + 1 - start).to_string()),
        ],
        Body::from(bytes[start..=end].to_vec()),
    )
        .into_response()
}

/// The fake on a listener of its own, and its base.
pub(crate) async fn fake() -> (Arc<Fake>, String) {
    let fake = Arc::new(Fake {
        repos: repos(),
        ..Default::default()
    });
    let router = axum::Router::new()
        .route(
            "/api/models/{owner}/{name}/revision/{revision}",
            get(listing),
        )
        .route("/{owner}/{name}/resolve/{revision}/{*path}", get(resolve))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await });
    (fake, base)
}

/// A rig over the fake, with a model cache where `cached`, and no box
/// reporting.
async fn rig(cached: bool) -> Option<(Rig, Arc<Fake>, String, tempfile::TempDir)> {
    rig_boxed(cached, Arc::new(Kept)).await
}

/// A rig over the fake, and what the box reports answered by `boxes`: the
/// rig, the fake, its base and the cache's directory. Where `cached`, the
/// rig's model cache is that directory, which a test fills and reads;
/// otherwise it is an empty one of the rig's own, since a server always
/// holds a cache (Spec 2.15).
pub(crate) async fn rig_boxed(
    cached: bool,
    boxes: Arc<dyn BoxReports>,
) -> Option<(Rig, Arc<Fake>, String, tempfile::TempDir)> {
    let cache = crate::test_dir::tempdir().unwrap();
    let (fake, base) = fake().await;
    let rig = rig_full(
        "127.0.0.1:8081",
        Some("console.test:7443"),
        cached.then(|| cache.path().to_path_buf()),
        &base,
        boxes,
    )
    .await?;
    Some((rig, fake, base, cache))
}

/// An admin and a setup begun by them, its box not paired.
pub(crate) async fn setup_unpaired_of(rig: &Rig, name: &str) -> (String, String) {
    let (_, ada) = admin(&rig.app, rig.store(), &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, name).await;
    (ada, setup.unwrap())
}

/// An admin and a setup begun by them, its box paired, so its declaration
/// is open.
pub(crate) async fn setup_of(rig: &Rig, name: &str) -> (String, String) {
    let (_, ada) = admin(&rig.app, rig.store(), &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, name).await;
    let setup = setup.unwrap();
    crate::setup_tests::paired(rig.store(), &setup).await;
    (ada, setup)
}

/// The adapter's page, asked a repository: the step after the model's.
fn adapter(setup: &str, repository: &str) -> String {
    format!("/setup/{setup}/adapter?repository={repository}&revision=main")
}

/// The Workbench's Model step, asked a repository.
fn model_step(setup: &str, repository: &str) -> String {
    format!("/workbench/make/{setup}?step=model&repository={repository}&revision=main")
}

fn header_of(setup: &str, repository: &str, choice: &str) -> String {
    format!("/setup/{setup}/models/header?repository={repository}&commit={COMMIT}&choice={choice}")
}

/// A pick's form.
pub(crate) fn pick(
    version: &str,
    role: &str,
    repository: &str,
    choice: &str,
    scale: Option<&str>,
) -> String {
    let mut fields = vec![
        ("version", version),
        ("role", role),
        ("repository", repository),
        ("commit", COMMIT),
        ("choice", choice),
    ];
    if let Some(scale) = scale {
        fields.push(("scale", scale));
    }
    form(&fields)
}

/// **Where a pick's form is posted, and as what**, by its role. A decoder
/// is picked on the Workbench's Model step, whose form is the version and
/// `pick`, one value for the repository, the commit and the choice; any
/// other role's form is posted to the adapter's address as it stands.
fn pick_post(setup: &str, body: String) -> (String, String) {
    let fields: Vec<(String, String)> = url::form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect();
    let of = |name: &str| {
        fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or_default()
    };
    if of("role") != "decoder" {
        return (format!("/setup/{setup}/models"), body);
    }
    let value = format!("{}@{}:{}", of("repository"), of("commit"), of("choice"));
    (
        format!("/workbench/make/{setup}/model"),
        form(&[("version", of("version")), ("pick", &value)]),
    )
}

/// A pick posted where its role's is ([`pick_post`]): the answer and its
/// body.
pub(crate) async fn post_pick(
    rig: &Rig,
    session: &str,
    setup: &str,
    body: String,
) -> (StatusCode, String) {
    let (uri, body) = pick_post(setup, body);
    let (status, _, answer) = send_as(&rig.app, "POST", &uri, Some(body), session).await;
    (status, answer)
}

pub(crate) async fn count(s: &Store, table: &'static str) -> i64 {
    sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// A fragment answered 200 under a session: a part of a page, unframed.
async fn part(rig: &Rig, uri: &str, session: &str) -> String {
    let (status, _, body) = send_as(&rig.app, "GET", uri, None, session).await;
    // 286 is the pulls fragment's answer once settled, a success htmx
    // swaps and polls no more after.
    assert!(
        status == StatusCode::OK || status.as_u16() == 286,
        "{uri}: {status}: {body}"
    );
    assert!(
        !body.contains("<nav class=\"masthead\">"),
        "a fragment is unframed: {body}"
    );
    // The apostrophe as askama escapes it, read back for the assertions.
    body.replace("&#39;", "'")
}

/// The pull a setup's role names.
pub(crate) async fn pull_of(s: &Store, setup: &str, role: &str) -> String {
    sqlx::query_scalar("SELECT pull_id FROM agent_setup_model WHERE setup_id = $1 AND role = $2")
        .bind(setup)
        .bind(role)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// The pull's state once it leaves the queue and `running`, within twenty
/// seconds.
pub(crate) async fn ended(s: &Store, pull_id: &str) -> String {
    for _ in 0..400 {
        let state = s.pull(pull_id).await.unwrap().unwrap().state;
        if !matches!(state.as_str(), "queued" | "running") {
            return state;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("the pull {pull_id} still runs");
}

/// **The model page's old address leads to the Workbench's Model step and
/// writes nothing** (Spec 6.6): a read of it answers 303 there, with or
/// without a session, and to htmx 200 with `hx-redirect`; an old page's
/// post of a decoder's pick answers the same and leaves no pick, no pull,
/// no record and no request to Hugging Face. An adapter's pick posted there
/// is still taken, and lands on the adapter's page. An identity out of its
/// shape answers 400.
#[tokio::test]
async fn the_model_pages_address_leads_to_the_workbench_and_writes_nothing() {
    use tower::ServiceExt;
    let Some((rig, fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let old = format!("/setup/{setup}/models");
    let step = format!("/workbench/make/{setup}?step=model");

    for htmx in [false, true] {
        let mut read = axum::http::Request::builder().method("GET").uri(&old);
        if htmx {
            read = read.header("hx-request", "true");
        }
        let answer = rig
            .app
            .clone()
            .oneshot(read.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let (status, header_name) = if htmx {
            (StatusCode::OK, "hx-redirect")
        } else {
            (StatusCode::SEE_OTHER, "location")
        };
        assert_eq!(answer.status(), status, "htmx {htmx}");
        assert_eq!(answer.headers()[header_name], step.as_str());
    }

    let decoder = || pick("1", "decoder", "org/lone", "lone.gguf", None);
    // The role is read as the pick reads it, the spaces around it dropped.
    let spaced = pick("1", " decoder ", "org/lone", "lone.gguf", None);
    for form in [decoder(), spaced] {
        let (status, headers, body) = send_as(&rig.app, "POST", &old, Some(form), &ada).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        assert_eq!(headers[header::LOCATION], step.as_str());
    }
    let (status, headers, body) =
        crate::setup_refusal_tests::send_htmx(&rig.app, &old, decoder(), &ada).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(headers["hx-redirect"], step.as_str());
    assert_eq!(count(s, "agent_setup_model").await, 0);
    assert_eq!(count(s, "model_pull").await, 0);
    assert_eq!(audited(s, "setup pick").await, (0, 0, 0, 0));
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 1);
    assert_eq!(fake.requests.load(Ordering::SeqCst), 0);

    for body in [None, Some(decoder())] {
        let method = if body.is_some() { "POST" } else { "GET" };
        let (status, _, answer) =
            send_as(&rig.app, method, "/setup/not-a-setup/models", body, &ada).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method}: {answer}");
    }

    let (status, headers, body) = send_as(
        &rig.app,
        "POST",
        &old,
        Some(pick(
            "1",
            "adapter",
            "org/adapter",
            "adapter.gguf",
            Some("0.5"),
        )),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(headers[header::LOCATION], format!("/setup/{setup}/adapter"));
    assert_eq!(audited(s, "setup pick").await, (1, 1, 0, 0));
    assert_eq!(s.setup_models(&setup).await.unwrap()[0].role, "adapter");
}

/// **Two parts of one stem and count show as one choice with their total
/// size**, named by its first part, its header's fragment offered, the
/// revision resolved to its commit, and a file not GGUF no choice.
#[tokio::test]
async fn two_parts_show_as_one_choice_with_their_total_size() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let listed = page(&rig.app, &adapter(&setup, "org/split"), &ada).await;
    let (one, two) = split_parts();
    assert!(
        listed.contains(&format!(r#"<span class="mono">{COMMIT}</span>"#)),
        "{listed}"
    );
    assert!(
        listed.contains(
            r#"<details class="choice">
    <summary><span class="mono">m-00001-of-00002.gguf</span>, 2 parts, "#
        ),
        "{listed}"
    );
    assert!(
        !listed.contains(r#"<summary><span class="mono">m-00002-of-00002.gguf</span>"#),
        "{listed}"
    );
    // Its parts by name, inside the choice, opened on a click.
    assert!(
        listed.contains(r#"<li><span class="mono">m-00002-of-00002.gguf</span>, "#),
        "{listed}"
    );
    assert!(!listed.contains("config.json"), "{listed}");
    assert!(
        listed.contains(&format!(
            "2 parts, {}",
            bytes((one.len() + two.len()) as u64)
        )),
        "{listed}"
    );
    assert!(
        listed.contains(
            &header_of(&setup, "org%2Fsplit", "m-00001-of-00002.gguf").replace('&', "&#38;")
        ),
        "{listed}"
    );
    assert!(walk(&listed).is_empty(), "{:?}", walk(&listed));
    // The Model step offers the two parts as one pick, with the same total.
    let offered = page(&rig.app, &model_step(&setup, "org%2Fsplit"), &ada).await;
    assert!(
        offered.contains(&format!(
            r#"value="org/split@{COMMIT}:m-00001-of-00002.gguf""#
        )),
        "{offered}"
    );
    assert!(
        offered.contains(&format!(
            "{}, 2 parts",
            bytes((one.len() + two.len()) as u64)
        )),
        "{offered}"
    );
    assert!(!offered.contains("m-00002-of-00002.gguf"), "{offered}");
    // Nothing asked: the form and the panes, every pane walked.
    let bare = page(&rig.app, &format!("/setup/{setup}/adapter"), &ada).await;
    assert!(bare.contains("No model is picked yet"), "{bare}");
    assert!(!bare.contains("first agent"), "{bare}");
    assert!(
        !bare.contains(r#"<span class="backing unbuilt">"#),
        "{bare}"
    );
    assert!(walk(&bare).is_empty(), "{:?}", walk(&bare));
}

/// **A choice's header is read by range through the commit before any
/// download**, its facts shown with llama.cpp's word for the precision,
/// kept so a second fragment reads nothing, and no form for a model's file,
/// which the Workbench's Model step picks. A header past the bound is "not read" and a split
/// count the names contradict is shown with its reason, neither offering
/// a pick. **A read that fails offers to read again** (the Planner's
/// review of part 4, 2026-11-28): its fragment carries a "Read again"
/// button asking the same header, which answers in its place; a read that
/// stands offers none.
///
/// Perturbation: leave the way to read again off a failed read, and the
/// long header's fragment has none; offer it on every read, and the split
/// header's has one.
#[tokio::test]
async fn the_header_is_read_by_range_and_one_past_the_bound_is_not_read() {
    let Some((rig, fake, _, _cache)) = rig(true).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let fragment = part(
        &rig,
        &header_of(&setup, "org/split", "m-00001-of-00002.gguf"),
        &ada,
    )
    .await;
    assert!(fragment.contains("<td>BF16</td>"), "{fragment}");
    assert!(fragment.contains("<td>131072</td>"), "{fragment}");
    assert!(
        fragment.contains("<td>part 0 of 2, counted from 0</td>"),
        "{fragment}"
    );
    assert!(
        fragment.contains("this file is a model, which the Workbench's Model step picks"),
        "{fragment}"
    );
    assert!(!fragment.contains("<form"), "{fragment}");
    assert!(
        !fragment.contains("Read again"),
        "a read that stands: {fragment}"
    );
    assert_eq!(
        *fake.header_reads.lock().unwrap(),
        [(
            "org/split/m-00001-of-00002.gguf".to_owned(),
            "bytes=0-16777215".to_owned()
        )]
    );
    part(
        &rig,
        &header_of(&setup, "org/split", "m-00001-of-00002.gguf"),
        &ada,
    )
    .await;
    assert_eq!(fake.header_reads(), 1, "the header is kept");

    let long = part(&rig, &header_of(&setup, "org/long", "long.gguf"), &ada).await;
    assert!(
        long.contains("not read: the header runs past the read's bound of 16 MiB"),
        "{long}"
    );
    assert!(!long.contains("<form"), "{long}");
    assert!(!long.contains("BF16"), "{long}");
    let lead = r#"<button type="button" hx-get=""#;
    let at = long.find(lead).expect("a failed read offers to read again");
    let again = &long[at + lead.len()..];
    let (href, rest) = again.split_once('"').unwrap();
    assert!(
        rest.starts_with(
            r#" hx-target="closest .header-facts" hx-swap="outerHTML">Read again</button>"#
        ),
        "{long}"
    );
    let href = href.replace("&#38;", "&");
    assert!(
        href.starts_with(&format!("/setup/{setup}/models/header?repository="))
            && href.contains(&format!("&commit={COMMIT}&choice=long.gguf")),
        "{href}"
    );
    let reread = part(&rig, &href, &ada).await;
    assert!(
        reread.contains("not read: the header runs past the read's bound of 16 MiB")
            && reread.contains("Read again"),
        "the same ask, answered in its place: {reread}"
    );

    let mismatch = part(
        &rig,
        &header_of(&setup, "org/mismatch", "x-00001-of-00002.gguf"),
        &ada,
    )
    .await;
    assert!(
        mismatch.contains("the header's split count is 3, and the file names say 2 parts"),
        "{mismatch}"
    );
    assert!(!mismatch.contains("<form"), "{mismatch}");

    let adapter = part(
        &rig,
        &header_of(&setup, "org/adapter", "adapter.gguf"),
        &ada,
    )
    .await;
    assert!(
        adapter.contains(r#"name="role" value="adapter""#),
        "{adapter}"
    );
    assert!(
        adapter.contains(r#"<input type="text" name="scale" inputmode="decimal" required>"#),
        "{adapter}"
    );
    assert!(
        adapter.contains("<td>not read</td>"),
        "the adapter's context: {adapter}"
    );
}

/// **A gated repository the account lacks shows its accept link and a
/// check again, and offers no pick**, on the adapter's page and on the
/// Model step: no header is read and a pick is refused, saving nothing. Once
/// the fake grants it, the header and the pick are offered and the pick
/// lands.
#[tokio::test]
async fn a_gated_repository_offers_no_pick_until_it_is_granted() {
    let Some((rig, fake, base, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let gated = page(&rig.app, &adapter(&setup, "org/gated"), &ada).await;
    assert!(
        gated.contains(&format!(r#"<a href="{base}org/gated""#)),
        "{gated}"
    );
    assert!(
        gated.contains(&format!(
            r#"<a href="/setup/{setup}/adapter?repository=org%2Fgated&#38;revision=main">check again</a>"#
        )),
        "{gated}"
    );
    assert!(!gated.contains("models/header?"), "{gated}");
    assert!(walk(&gated).is_empty(), "{:?}", walk(&gated));
    let step = page(&rig.app, &model_step(&setup, "org%2Fgated"), &ada).await;
    assert!(
        step.contains(&format!(r#"<a href="{base}org/gated""#)),
        "{step}"
    );
    assert!(
        step.contains(&format!(
            r#"<a href="/workbench/make/{setup}?step=model&#38;repository=org%2Fgated&#38;revision=main">check again</a>"#
        )),
        "{step}"
    );
    assert!(!step.contains(r#"name="pick""#), "{step}");
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/gated", "g.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        crate::setup_refusal_tests::refusal_of(&body).contains("gated"),
        "{body}"
    );
    assert_eq!(fake.header_reads(), 0);
    assert_eq!(count(s, "model_pull").await, 0);
    assert_eq!(audited(s, "setup pick").await, (0, 0, 0, 0));

    fake.granted.store(true, Ordering::SeqCst);
    let granted = page(&rig.app, &adapter(&setup, "org/gated"), &ada).await;
    assert!(granted.contains("models/header?"), "{granted}");
    let step = page(&rig.app, &model_step(&setup, "org%2Fgated"), &ada).await;
    assert!(
        step.contains(&format!(r#"value="org/gated@{COMMIT}:g.gguf""#)),
        "{step}"
    );
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/gated", "g.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(count(s, "model_pull").await, 1);
}

/// **A repository that is not there is said as that, and no token is
/// blamed** (Spec 6.2), where no account is connected: Hugging Face answers
/// such an ask as it answers a bad token. On the adapter's page, on the
/// Workbench's Model step and at a pick, which saves nothing and records no
/// refusal.
///
/// Perturbation (measured 2026-12-29): in `model_at`, know such a repository
/// by its code alone, and each says that a token was refused.
#[tokio::test]
async fn a_repository_that_is_not_there_blames_no_token() {
    let Some((rig, _fake, _base, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    for uri in [
        adapter(&setup, "org/none"),
        model_step(&setup, "org%2Fnone"),
    ] {
        let said = page(&rig.app, &uri, &ada).await;
        assert!(said.contains("shows no such repository"), "{uri}: {said}");
        assert!(!said.contains("refused this token"), "{uri}: {said}");
    }
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/none", "g.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(
        crate::setup_refusal_tests::refusal_of(&body).contains("shows no such repository"),
        "{body}"
    );
    assert_eq!(count(s, "model_pull").await, 0);
    assert_eq!(audited(s, "setup pick").await, (0, 0, 0, 0));
}

/// **A pick asks one pull** of the choice's parts in split order, the sizes
/// and digests Hugging Face's listing gave, its role row naming it and
/// keeping the header's facts, a first record and its `ok` outcome, the
/// adapter's page shows the pull and the Model step the pick. A stale
/// version answers 409 and writes no pull.
#[tokio::test]
async fn a_pick_asks_one_pull_and_the_page_shows_its_record() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(count(s, "model_pull").await, 1);
    let pull_id = pull_of(s, &setup, "decoder").await;
    let files = s.pull_files(&pull_id).await.unwrap();
    let (one, two) = split_parts();
    let listed: Vec<(&str, u64, Option<String>)> = files
        .iter()
        .map(|f| (f.file.path.as_str(), f.file.size, f.file.sha256.clone()))
        .collect();
    assert_eq!(
        listed,
        [
            (
                "m-00001-of-00002.gguf",
                one.len() as u64,
                Some(sha256(&one))
            ),
            (
                "m-00002-of-00002.gguf",
                two.len() as u64,
                Some(sha256(&two))
            ),
        ]
    );
    let row = &s.setup_models(&setup).await.unwrap()[0];
    assert_eq!(
        (row.role.as_str(), row.choice.as_str()),
        ("decoder", "m-00001-of-00002.gguf")
    );
    assert_eq!(row.scale, None);
    assert_eq!(row.header["context_length"], 131_072);
    assert_eq!(audited(s, "setup pick").await, (1, 1, 0, 0));
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 2);

    let shown = page(&rig.app, &format!("/setup/{setup}/adapter"), &ada).await;
    assert!(shown.contains(&pull_id), "{shown}");
    assert!(walk(&shown).is_empty(), "{:?}", walk(&shown));
    assert_eq!(ended(s, &pull_id).await, "verified");
    let step = page(
        &rig.app,
        &format!("/workbench/make/{setup}?step=model"),
        &ada,
    )
    .await;
    assert!(
        step.contains(&format!(
            r#"value="org/split@{COMMIT}:m-00001-of-00002.gguf" required checked"#
        )),
        "{step}"
    );
    assert!(step.contains("BF16, "), "the pick keeps its facts: {step}");
    let (status, _, fragment) = send_as(
        &rig.app,
        "GET",
        &format!("/setup/{setup}/models/pull"),
        None,
        &ada,
    )
    .await;
    assert!(
        status == StatusCode::OK || status.as_u16() == 286,
        "{status}: {fragment}"
    );
    assert!(fragment.contains(&pull_id), "{fragment}");

    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/lone", "lone.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        count(s, "model_pull").await,
        1,
        "a stale pick writes no pull"
    );
    assert_eq!(audited(s, "setup pick").await, (2, 1, 1, 0));
}

/// **A crafted pick naming a second model, a second adapter role or the
/// CPU is refused, saving nothing**: answered 400 before anything is
/// looked up, so no record, no row, no pull and no request to Hugging
/// Face. A role beyond the roster and a field the pick does not take are
/// each refused in the roster's words, one decoder and at most one adapter
/// on it, naming no one agent's. The Model step's post takes one `pick` and
/// one version: with either given twice or not at all it is refused 400,
/// saving nothing.
#[tokio::test]
async fn a_crafted_pick_is_refused_saving_nothing() {
    let Some((rig, fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let base = |extra: &[(&str, &str)]| {
        let mut fields = vec![
            ("version", "1"),
            ("role", "adapter"),
            ("repository", "org/adapter"),
            ("commit", COMMIT),
            ("choice", "adapter.gguf"),
            ("scale", "1"),
        ];
        fields.extend_from_slice(extra);
        form(&fields)
    };
    for (why, crafted) in [
        (
            "a second model",
            base(&[("choice", "m-00001-of-00002.gguf")]),
        ),
        (
            "a second model's repository",
            base(&[("repository", "org/split")]),
        ),
        ("a second role", base(&[("role", "adapter")])),
        (
            "a second adapter role",
            pick("1", "adapter2", "org/adapter", "adapter.gguf", Some("1")),
        ),
        (
            "a classifier-only agent",
            pick("1", "classifier", "org/lone", "lone.gguf", None),
        ),
        ("the CPU", base(&[("device", "cpu")])),
        ("placement on the CPU", base(&[("placement", "cpu")])),
    ] {
        let (status, body) = post_pick(&rig, &ada, &setup, crafted).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{why}: {body}");
    }
    let lone = format!("org/lone@{COMMIT}:lone.gguf");
    let split = format!("org/split@{COMMIT}:m-00001-of-00002.gguf");
    for (why, fields) in [
        (
            "a second decoder",
            vec![("version", "1"), ("pick", &lone), ("pick", &split)],
        ),
        (
            "a second version",
            vec![("version", "1"), ("version", "1"), ("pick", &lone)],
        ),
        ("no pick", vec![("version", "1")]),
    ] {
        let (status, _, body) = send_as(
            &rig.app,
            "POST",
            &format!("/workbench/make/{setup}/model"),
            Some(form(&fields)),
            &ada,
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{why}: {body}");
        assert_eq!(
            crate::setup_refusal_tests::refusal_of(&body),
            "Pick a model from the list first.",
            "{why}"
        );
    }
    let beyond = |role: &str| {
        format!(
            "the roster is one decoder and at most one adapter on it, and the role {role:?} is unbuilt"
        )
    };
    let untaken = |field: &str| {
        format!(
            "a pick takes no {field:?}: the roster is one decoder and at most one adapter on it, placed on the GPU, and the rest of it is unbuilt"
        )
    };
    for (crafted, words) in [
        (
            pick("1", "adapter2", "org/adapter", "adapter.gguf", Some("1")),
            beyond("adapter2"),
        ),
        (
            pick("1", "classifier", "org/lone", "lone.gguf", None),
            beyond("classifier"),
        ),
        (base(&[("device", "cpu")]), untaken("device")),
        (base(&[("placement", "cpu")]), untaken("placement")),
    ] {
        let (status, body) = post_pick(&rig, &ada, &setup, crafted).await;
        assert_eq!(
            (
                status,
                crate::setup_refusal_tests::refusal_of(&body).as_str()
            ),
            (StatusCode::BAD_REQUEST, words.as_str())
        );
    }
    assert_eq!(
        fake.requests.load(Ordering::SeqCst),
        0,
        "no request reached Hugging Face"
    );
    assert_eq!(count(s, "agent_setup_model").await, 0);
    assert_eq!(count(s, "model_pull").await, 0);
    assert_eq!(audited(s, "setup pick").await, (0, 0, 0, 0));
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 1);
}

/// **An adapter's pick carries a finite scale**: one without a scale, or
/// with one that is not finite, below zero or past what 32 bits hold, is
/// refused, saving nothing. A decoder's
/// pick of an adapter's file and an adapter's pick of a model's are
/// refused by the header's type, saving nothing. An adapter's pick with a
/// finite scale keeps it.
#[tokio::test]
async fn an_adapters_pick_carries_a_finite_scale() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    for scale in [
        None,
        Some(""),
        Some("inf"),
        Some("NaN"),
        Some("1e400"),
        // What the appliance's walk refuses.
        Some("-0.5"),
        Some("3.5e38"),
    ] {
        let (status, body) = post_pick(
            &rig,
            &ada,
            &setup,
            pick("1", "adapter", "org/adapter", "adapter.gguf", scale),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{scale:?}: {body}");
    }
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/adapter", "adapter.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        crate::setup_refusal_tests::refusal_of(&body)
            .contains("the file is an adapter's, and the pick's role is the decoder"),
        "{body}"
    );
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "adapter", "org/lone", "lone.gguf", Some("1")),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        crate::setup_refusal_tests::refusal_of(&body)
            .contains("the file is a decoder's, and the pick's role is the adapter"),
        "{body}"
    );
    assert_eq!(count(s, "agent_setup_model").await, 0);
    assert_eq!(count(s, "model_pull").await, 0);
    assert_eq!(audited(s, "setup pick").await, (0, 0, 0, 0));

    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "adapter", "org/adapter", "adapter.gguf", Some("0.5")),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let row = &s.setup_models(&setup).await.unwrap()[0];
    assert_eq!((row.role.as_str(), row.scale), ("adapter", Some(0.5)));
    let shown = page(&rig.app, &format!("/setup/{setup}/adapter"), &ada).await;
    assert!(
        shown.contains(r#"<tr><th>Scale</th><td class="mono">0.5</td></tr>"#),
        "{shown}"
    );
}

/// **A named fact of the wrong kind refuses the pick** (Spec 6.2): a
/// model whose `general.type` is followed by a float one is shown "not
/// read" with the reason and no pick's form, and a crafted pick of it is
/// refused with nothing written, never taken as a decoder's.
#[tokio::test]
async fn a_named_fact_of_the_wrong_kind_refuses_the_pick() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let fragment = part(&rig, &header_of(&setup, "org/float-type", "f.gguf"), &ada).await;
    assert!(
        fragment.contains("not read: general.type is not a string"),
        "{fragment}"
    );
    assert!(!fragment.contains("<form"), "{fragment}");
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/float-type", "f.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        crate::setup_refusal_tests::refusal_of(&body)
            .contains("its header was not read: general.type is not a string"),
        "{body}"
    );
    assert_eq!(count(s, "agent_setup_model").await, 0);
    assert_eq!(count(s, "model_pull").await, 0);
}

/// **A pick asks Hugging Face only after the admin gate**: a person
/// without an admin grant is refused the adapter's page, the Model step,
/// the header, the pulls and the pick, the pick's refusal one record, and the fake was asked
/// nothing.
#[tokio::test]
async fn a_pick_asks_hugging_face_only_after_the_admin_gate() {
    let Some((rig, fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (_, setup) = setup_of(&rig, "karl").await;
    let (_, bea) = signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    for uri in [
        adapter(&setup, "org/lone"),
        model_step(&setup, "org%2Flone"),
        header_of(&setup, "org/lone", "lone.gguf"),
        format!("/setup/{setup}/models/pull"),
    ] {
        let (status, _, body) = send_as(&rig.app, "GET", &uri, None, &bea).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {body}");
    }
    let (status, body) = post_pick(
        &rig,
        &bea,
        &setup,
        pick("1", "decoder", "org/lone", "lone.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        crate::setup_refusal_tests::refusal_of(&body),
        crate::surfaces::admin::NOT_AN_ADMIN
    );
    assert_eq!(fake.requests.load(Ordering::SeqCst), 0);
    assert_eq!(audited(s, "setup pick").await, (0, 0, 0, 1));
    assert_eq!(count(s, "model_pull").await, 0);
}

/// **A pick for a role the setup holds replaces that role's row**, and
/// the files the earlier pick pulled stay in the cache.
#[tokio::test]
async fn a_role_picked_again_replaces_its_row() {
    let Some((rig, _fake, _, cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/lone", "lone.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let first = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &first).await, "verified");
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("2", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let rows = s.setup_models(&setup).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].repository, "org/split");
    assert_ne!(rows[0].pull_id, first);
    let lone = crate::hugging_face::cache::Cache::at(cache.path()).unwrap();
    let kept = s.pull_files(&first).await.unwrap();
    let blob = lone
        .blob(&RepoId::parse("org/lone").unwrap(), kept[0].file.blob())
        .unwrap();
    assert!(
        blob.is_file(),
        "the earlier pick's blob stays: {}",
        blob.display()
    );
    let later = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &later).await, "verified");
}

/// The pulls fragment, read until it shows `wanted`, for ten seconds at
/// most, under the hasher's idle recheck of fifteen.
async fn shows(rig: &Rig, uri: &str, session: &str, wanted: &str) -> String {
    let mut shown = String::new();
    for _ in 0..200 {
        shown = send_as(&rig.app, "GET", uri, None, session).await.2;
        if shown.contains(wanted) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    shown
}

fn split_identity() -> String {
    let (one, two) = split_parts();
    let mut hasher = blake3::Hasher::new();
    hasher.update(&one);
    hasher.update(&two);
    hasher.finalize().to_hex().to_string()
}

/// **The base's identity is computed from the cache**: once the decoder's
/// pull is verified and while no row holds its digest, the page shows it
/// "not read"; a start of the hasher that finds it, with no word of the
/// puller's pending, as after a restart, hashes the cached parts in split
/// order, BLAKE3 over part 1's bytes then part 2's, and keeps one row
/// naming the pull.
#[tokio::test]
async fn the_base_identity_is_owed_until_a_start_hashes_it() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let pulls = format!("/setup/{setup}/models/pull");
    let fragment = send_as(&rig.app, "GET", &pulls, None, &ada).await.2;
    assert!(
        fragment.contains("not read: no decoder is picked"),
        "{fragment}"
    );
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull_id = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull_id).await, "verified");
    let fragment = send_as(&rig.app, "GET", &pulls, None, &ada).await.2;
    assert!(fragment.contains("not read: its hash runs"), "{fragment}");

    let (one, two) = split_parts();
    let expected = split_identity();
    let hashing = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().clone(),
        Arc::new(tokio::sync::Notify::new()),
    );
    let shown = shows(&rig, &pulls, &ada, &expected).await;
    assert!(shown.contains(&expected), "{shown}");
    let kept = s
        .base_identity("org/split", COMMIT, "m-00001-of-00002.gguf")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.pull_id, pull_id);
    assert_eq!(kept.bytes, (one.len() + two.len()) as i64);
    assert_eq!(count(s, "base_identity").await, 1);
    drop(hashing);
}

/// **A verified pull wakes the hasher**: a hasher running before the pick
/// hashes the decoder's parts once the puller verifies them, without
/// waiting for its idle recheck.
#[tokio::test]
async fn a_verified_pull_wakes_the_hasher() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let hashing = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().clone(),
        rig.puller.verified(),
    );
    // The hasher's first read of the owed choices, at its start, finds
    // none.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull_id = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull_id).await, "verified");
    let expected = split_identity();
    let shown = shows(
        &rig,
        &format!("/setup/{setup}/models/pull"),
        &ada,
        &expected,
    )
    .await;
    assert!(shown.contains(&expected), "{shown}");
    drop(hashing);
}

/// **A 404 is never kept, so another account reads through** (Spec 6.2,
/// CodeRabbit on #129): Hugging Face answers 404 to an account that cannot
/// see a private repository, so that answer holds for the read and not for
/// the file. The header memory keeps no such answer, and the same file read
/// under a token that sees it is read. An answer the file's own bytes give,
/// a fact of the wrong kind here, is kept, and its second read asks Hugging
/// Face nothing.
#[tokio::test]
async fn a_404_is_never_kept_so_another_account_reads_through() {
    let (fake, base) = fake().await;
    let client = crate::hugging_face::Client::with_base(&base).unwrap();
    let headers = crate::hugging_face::headers::Headers::new();
    let unseen = crate::hugging_face::Token::parse("unseen-token").unwrap();
    let seen = crate::hugging_face::Token::parse("seen-token").unwrap();
    let private = RepoId::parse("org/private").unwrap();

    let first = headers
        .read(&client, Some(&unseen), &private, COMMIT, "p.gguf")
        .await
        .unwrap();
    assert!(
        !matches!(first, crate::hugging_face::HeaderRead::Read(_)),
        "{first:?}"
    );
    assert_eq!(headers.kept(&private, COMMIT, "p.gguf"), None);
    let second = headers
        .read(&client, Some(&seen), &private, COMMIT, "p.gguf")
        .await
        .unwrap();
    assert!(
        matches!(second, crate::hugging_face::HeaderRead::Read(_)),
        "{second:?}"
    );

    let float = RepoId::parse("org/float-type").unwrap();
    let malformed = headers
        .read(&client, Some(&seen), &float, COMMIT, "f.gguf")
        .await
        .unwrap();
    assert!(
        matches!(malformed, crate::hugging_face::HeaderRead::NotRead(_)),
        "{malformed:?}"
    );
    let asked = fake.requests.load(Ordering::SeqCst);
    let again = headers
        .read(&client, Some(&seen), &float, COMMIT, "f.gguf")
        .await
        .unwrap();
    assert_eq!(again, malformed);
    assert_eq!(fake.requests.load(Ordering::SeqCst), asked, "kept");
}

/// **A decoder part kept in git is hashed from its blob** (Spec 6.2, Codex
/// on #129): the cache names a file kept in git by its git blob id, and the
/// verified pull row holds the console's computed SHA-256 beside it. The
/// hasher takes the blob's name from the row's `lfs` flag, as the tuple's
/// parts do, so it opens the part's blob and keeps its identity, BLAKE3
/// over the part's bytes.
#[tokio::test]
async fn a_git_kept_decoder_part_is_hashed_from_its_blob() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/in-git", "in-git.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull_id = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull_id).await, "verified");

    // The row: kept in git, its git blob id and the computed SHA-256.
    let part = in_git_part();
    let (lfs, blob_id, digest): (bool, String, Option<String>) =
        sqlx::query_as("SELECT lfs, blob_id, sha256 FROM model_pull_file WHERE pull_id = $1")
            .bind(&pull_id)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(!lfs, "the part is kept in git");
    assert_eq!(blob_id, git_blob_id(&part));
    assert_eq!(digest, Some(sha256(&part)));
    // The cache: the blob under its git id, and none under the SHA-256.
    let cache = rig.puller.cache().clone();
    let repo = RepoId::parse("org/in-git").unwrap();
    assert!(cache.blob(&repo, &blob_id).unwrap().is_file());
    assert!(!cache.blob(&repo, &sha256(&part)).unwrap().exists());

    let expected = blake3::hash(&part).to_hex().to_string();
    let hashing = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        cache,
        Arc::new(tokio::sync::Notify::new()),
    );
    let pulls = format!("/setup/{setup}/models/pull");
    let shown = shows(&rig, &pulls, &ada, &expected).await;
    assert!(shown.contains(&expected), "{shown}");
    let kept = s
        .base_identity("org/in-git", COMMIT, "in-git.gguf")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.pull_id, pull_id);
    assert_eq!(kept.bytes, part.len() as i64);
    drop(hashing);
}

/// **The models directory's need counts a blob two paths share once**,
/// on the adapter's page: two parts with the same bytes are one blob.
#[tokio::test]
async fn the_models_drives_need_counts_a_shared_blob_once() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    let drives = format!("/setup/{setup}/adapter");
    let before = page(&rig.app, &drives, &ada).await;
    assert!(before.contains("No model is picked."), "{before}");
    assert!(walk(&before).is_empty(), "{:?}", walk(&before));
    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/twin", "t-00001-of-00002.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let after = page(&rig.app, &drives, &ada).await;
    assert!(
        after.contains(
            "<p>No report has arrived, so the need is not judged against the models directory.</p>"
        ),
        "{after}"
    );
    let one = twin_part().len() as u64;
    assert!(
        after.contains(&format!(
            "{}: the 1 distinct blob of the setup's 1 pick",
            bytes(one)
        )),
        "{after}"
    );
    assert!(walk(&after).is_empty(), "{:?}", walk(&after));
}

/// **At most four header reads run at once across the console**: eight
/// fragments asked together, each read held a while, never put more than
/// four in flight.
#[tokio::test]
async fn at_most_four_header_reads_run_at_once() {
    let Some((rig, fake, _, _cache)) = rig(true).await else {
        return;
    };
    let (ada, setup) = setup_of(&rig, "karl").await;
    *fake.header_delay.lock().unwrap() = Duration::from_millis(300);
    let asks: Vec<_> = (0..8)
        .map(|n| {
            let app = rig.app.clone();
            let uri = header_of(&setup, "org/many", &format!("a{n}.gguf"));
            let ada = ada.clone();
            tokio::spawn(async move { send_as(&app, "GET", &uri, None, &ada).await })
        })
        .collect();
    for ask in asks {
        let (status, _, body) = ask.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body.contains("<td>BF16</td>"), "{body}");
    }
    assert_eq!(fake.header_reads(), 8);
    let most = fake.most_in_flight.load(Ordering::SeqCst);
    assert!((2..=4).contains(&most), "{most} in flight at once");
}

/// The adapter's pane on the adapter's page.
fn adapter_pane(page: &str) -> &str {
    let at = page
        .find("<h2>The adapter</h2>")
        .unwrap_or_else(|| panic!("the adapter's pane: {page}"));
    &page[at..at + page[at..].find("</section>").unwrap()]
}

/// **An open setup's adapter pick is dropped by a write of its own, and a
/// confirmed setup's never is** (Spec 6.2): with an adapter picked, the
/// adapter's page draws its Drop. A drop posting a field beside the version is
/// refused 400 and records nothing, and one at a stale version is refused
/// 409 after its first record. The drop at the page's version lands: the
/// adapter's row is gone, the setup's version moves, its first record is
/// answered `ok`, and the adapter's pane is `ok`, says the agent loads its
/// base alone and draws no Drop. The dropped pick's file stays in the
/// cache. A second drop finds no adapter picked and is refused 409,
/// recording nothing. Once a setup with an adapter is confirmed, its drop
/// is refused 409, recording nothing, and its adapter's row stands.
///
/// Perturbation: drop the handler's check that the setup is open, and the
/// confirmed setup's drop writes a first record before the store refuses
/// it.
#[tokio::test]
async fn an_open_setups_adapter_pick_is_dropped_and_a_confirmed_setups_is_not() {
    use crate::setup_place_tests::{Reported, confirmed, pairing_report};
    let reported = Arc::new(Reported::default());
    *reported.pairing.lock().unwrap() = Some(pairing_report());
    let Some((rig, _fake, _, cache)) = rig_boxed(true, reported.clone()).await else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().clone(),
        rig.puller.verified(),
    );
    let (ada, setup) = setup_of(&rig, "karl").await;
    let dropping = format!("/setup/{setup}/models/drop");
    let action = format!(r#"<form method="post" action="{dropping}""#);
    let none = "No adapter is picked: the agent loads its base alone.";
    let shown = page(&rig.app, &adapter(&setup, "org/adapter"), &ada).await;
    assert!(walk(&shown).is_empty(), "{:?}", walk(&shown));
    let pane = adapter_pane(&shown);
    assert!(
        pane.contains(r#"<span class="status ok">ok</span>"#),
        "{pane}"
    );
    assert!(pane.contains(none), "{pane}");
    assert!(!pane.contains(&action), "{pane}");

    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "adapter", "org/adapter", "adapter.gguf", Some("0.5")),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull = pull_of(s, &setup, "adapter").await;
    assert_eq!(ended(s, &pull).await, "verified");
    let shown = page(&rig.app, &adapter(&setup, "org/adapter"), &ada).await;
    let pane = adapter_pane(&shown);
    assert!(pane.contains(&action), "{pane}");
    assert!(
        pane.contains(r#"<input type="hidden" name="version" value="2">"#),
        "{pane}"
    );

    let dropped = |fields: &[(&str, &str)]| {
        let (app, ada, uri) = (rig.app.clone(), ada.clone(), dropping.clone());
        let body = form(fields);
        async move {
            let (status, headers, body) = send_as(&app, "POST", &uri, Some(body), &ada).await;
            let location = headers
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            (status, body, location)
        }
    };
    let (status, body, _) = dropped(&[("version", "2"), ("role", "adapter")]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(audited(s, "setup drop").await, (0, 0, 0, 0));
    let (status, body, _) = dropped(&[("version", "1")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(audited(s, "setup drop").await, (1, 0, 1, 0));
    assert_eq!(pull_of(s, &setup, "adapter").await, pull, "nothing dropped");

    let (status, body, location) = dropped(&[("version", "2")]).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        location.as_deref(),
        Some(format!("/setup/{setup}/adapter").as_str())
    );
    assert_eq!(audited(s, "setup drop").await, (2, 1, 1, 0));
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 3);
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role FROM agent_setup_model WHERE setup_id = $1")
            .bind(&setup)
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert!(roles.is_empty(), "{roles:?}");
    let shown = page(&rig.app, &adapter(&setup, "org/adapter"), &ada).await;
    assert!(walk(&shown).is_empty(), "{:?}", walk(&shown));
    let pane = adapter_pane(&shown);
    assert!(
        pane.contains(r#"<span class="status ok">ok</span>"#),
        "{pane}"
    );
    assert!(pane.contains(none), "{pane}");
    assert!(!pane.contains(&action), "{pane}");
    let kept = crate::hugging_face::cache::Cache::at(cache.path()).unwrap();
    for file in s.pull_files(&pull).await.unwrap() {
        let blob = kept
            .blob(&RepoId::parse("org/adapter").unwrap(), file.file.blob())
            .unwrap();
        assert!(
            blob.is_file(),
            "the dropped pick's file stays: {}",
            blob.display()
        );
    }

    let (status, body, _) = dropped(&[("version", "3")]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("no adapter is picked"), "{body}");
    assert_eq!(audited(s, "setup drop").await, (2, 1, 1, 0));

    // A confirmed setup's adapter is never dropped.
    let kept = confirmed(&rig, &reported, &ada, "otto", true).await;
    let version = s.setup(&kept).await.unwrap().unwrap().version.to_string();
    let (status, _, body) = send_as(
        &rig.app,
        "POST",
        &format!("/setup/{kept}/models/drop"),
        Some(form(&[("version", &version)])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("the setup is confirmed"), "{body}");
    assert_eq!(audited(s, "setup drop").await, (2, 1, 1, 0));
    assert_ne!(pull_of(s, &kept, "adapter").await, "", "its adapter stands");
    let shown = page(&rig.app, &adapter(&kept, "org/adapter"), &ada).await;
    assert!(
        !adapter_pane(&shown).contains("/models/drop"),
        "no Drop on a confirmed setup: {shown}"
    );
}

/// **A pick and a drop each run from their first record to their outcome in
/// a task the request cannot cancel** (Spec 2.13, #150): the pick's request
/// dropped while its first record is held, the pick still lands, its first
/// record answered by its `ok` outcome, the pull it asks runs to verified,
/// and the Model step then shows the pick. The adapter's drop, its
/// request dropped at its first record likewise, still lands: its outcome
/// `ok`, the setup's version moved, the adapter's row gone and its pane
/// saying the agent loads its base alone.
///
/// Perturbation: run step four in the request's own future
/// (`admin::step_four` awaiting it in place), and the first write's
/// outcome never comes.
#[tokio::test]
async fn a_pick_and_a_drop_dropped_at_their_first_records_still_land() {
    use crate::admin_tests::{dropped_at_the_hold, outcome_of, person_named};
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let person = person_named(s, "ada").await;
    let (uri, body) = pick_post(
        &setup,
        pick("1", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    );
    dropped_at_the_hold(&rig.app, &person, &ada, &uri, body).await;
    assert_eq!(outcome_of(s, &person, "setup pick").await, "ok");
    let pull_id = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull_id).await, "verified", "the pick's pull ran");
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 2);
    let (repository, choice): (String, String) = sqlx::query_as(
        "SELECT repository, choice FROM agent_setup_model WHERE setup_id = $1 AND role = 'decoder'",
    )
    .bind(&setup)
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(
        (repository.as_str(), choice.as_str()),
        ("org/split", "m-00001-of-00002.gguf"),
        "the pick saved the choice asked"
    );
    let step = page(
        &rig.app,
        &format!("/workbench/make/{setup}?step=model"),
        &ada,
    )
    .await;
    assert!(
        step.contains(&format!(
            r#"value="org/split@{COMMIT}:m-00001-of-00002.gguf" required checked"#
        )),
        "{step}"
    );

    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("2", "adapter", "org/adapter", "adapter.gguf", Some("0.5")),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        ended(s, &pull_of(s, &setup, "adapter").await).await,
        "verified"
    );
    dropped_at_the_hold(
        &rig.app,
        &person,
        &ada,
        &format!("/setup/{setup}/models/drop"),
        form(&[("version", "3")]),
    )
    .await;
    assert_eq!(outcome_of(s, &person, "setup drop").await, "ok");
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().version, 4);
    let roles: Vec<String> =
        sqlx::query_scalar("SELECT role FROM agent_setup_model WHERE setup_id = $1")
            .bind(&setup)
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(roles, vec!["decoder"], "the drop removed the adapter's row");
    let shown = page(&rig.app, &format!("/setup/{setup}/adapter"), &ada).await;
    assert!(
        adapter_pane(&shown).contains("No adapter is picked: the agent loads its base alone."),
        "{shown}"
    );
}

/// **The declaration runs in the order of the work** (Spec 6.2, 6.6; the
/// operator's words of 2026-11-27, the Planner's brief of 2026-11-28, part
/// 4): the Model step offers the decoder's pick and no scale, and links the
/// adapter's page, which draws the adapter's role alone and goes on to Place
/// with none; on that page each choice is a `<details>` whose header is read
/// when it opens; a header offers the adapter's pick alone and says where a
/// model is picked; the decoder's pick lands on the Workbench; and the
/// downloads show each file's bytes done of its size, a whole percentage and
/// a bar, and the same in all, re-fetched every 3 s.
///
/// Perturbations: offer a model's header a pick on the adapter's page, and
/// it has a form; load each header on the page's load, and the trigger
/// fails; drop a file's row or the row in all, and each is missing. The
/// percentage's rounding and its cap at the size are
/// `models::tests::a_downloads_progress_is_bytes_a_whole_percentage_and_a_bar`'s.
#[tokio::test]
async fn the_adapters_step_follows_the_models_and_the_downloads_show_their_progress() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;

    let step = page(&rig.app, &model_step(&setup, "org%2Fsplit"), &ada).await;
    assert!(
        step.contains(&format!(
            r#"name="pick" value="org/split@{COMMIT}:m-00001-of-00002.gguf""#
        )),
        "{step}"
    );
    assert!(!step.contains(r#"name="scale""#), "{step}");
    assert!(
        step.contains(&format!(
            r#"<a href="/setup/{setup}/adapter">The Adapter page</a>"#
        )),
        "{step}"
    );

    let adapter_page = page(&rig.app, &adapter(&setup, "org/adapter"), &ada).await;
    assert!(
        adapter_page.contains("<h2>The adapter</h2>"),
        "{adapter_page}"
    );
    assert!(
        !adapter_page.contains("<h2>The decoder</h2>"),
        "{adapter_page}"
    );
    assert!(
        adapter_page.contains(
            "No adapter is picked: the agent loads its base alone. Pick one from a repository below, or go on to Place with none."
        ),
        "{adapter_page}"
    );
    assert!(
        adapter_page.contains(&format!(
            r#"<form method="get" action="/setup/{setup}/adapter" class="field">"#
        )),
        "{adapter_page}"
    );
    assert!(
        adapter_page.contains(r#"hx-trigger="toggle from:closest details""#),
        "{adapter_page}"
    );
    assert!(
        !adapter_page.contains(r#"hx-trigger="load""#),
        "{adapter_page}"
    );
    assert!(
        adapter_page.contains(r#"hx-get="/setup/"#)
            && adapter_page.contains(r#"hx-trigger="every 3s""#),
        "{adapter_page}"
    );
    assert!(
        adapter_page.contains(&format!(
            r#"<a href="/workbench/make/{setup}?step=model">Previous: Model</a>"#
        )),
        "{adapter_page}"
    );
    assert!(
        adapter_page.contains(&format!(
            r#"<a class="btn primary" href="/workbench/make/{setup}?step=place">Next: Place</a>"#
        )),
        "{adapter_page}"
    );

    let decoder_header = header_of(&setup, "org/split", "m-00001-of-00002.gguf");
    let adapter_header = header_of(&setup, "org/adapter", "adapter.gguf");
    let elsewhere = part(&rig, &decoder_header, &ada).await;
    assert!(!elsewhere.contains(r#"name="role""#), "{elsewhere}");
    assert!(
        elsewhere.contains("this file is a model, which the Workbench's Model step picks"),
        "{elsewhere}"
    );
    let offered = part(&rig, &adapter_header, &ada).await;
    assert!(
        offered.contains(r#"name="role" value="adapter""#),
        "{offered}"
    );

    let (uri, body) = pick_post(
        &setup,
        pick("1", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    );
    let (status, headers, body) = send_as(&rig.app, "POST", &uri, Some(body), &ada).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers[header::LOCATION],
        format!("/workbench/make/{setup}"),
        "the model's pick lands on the Workbench"
    );
    let pull = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull).await, "verified");

    // One file half done, so the rows read apart.
    let (one, two) = split_parts();
    let (one, two) = (one.len() as u64, two.len() as u64);
    let half = two / 2;
    sqlx::query("UPDATE model_pull_file SET bytes_done = $2 WHERE pull_id = $1 AND path = $3")
        .bind(&pull)
        .bind(i64::try_from(half).unwrap())
        .bind("m-00002-of-00002.gguf")
        .execute(&s.pool)
        .await
        .unwrap();
    let shown = part(&rig, &format!("/setup/{setup}/models/pull"), &ada).await;
    let row = |name: &str, done: u64, size: u64, percent: u64| {
        format!(
            r#"<tr><td class="mono">{name}</td><td></td><td>{} of {}, {percent}%</td><td><progress value="{done}" max="{size}">{percent}%</progress></td></tr>"#,
            bytes(done),
            bytes(size)
        )
    };
    assert!(
        shown.contains(&row("m-00001-of-00002.gguf", one, one, 100)),
        "{shown}"
    );
    assert!(
        shown.contains(&row("m-00002-of-00002.gguf", half, two, half * 100 / two)),
        "{shown}"
    );
    let (done, size) = (one + half, one + two);
    let percent = done * 100 / size;
    assert!(
        shown.contains(&format!(
            r#"<tr><th>In all</th><td></td><td>{} of {}, {percent}%</td><td><progress value="{done}" max="{size}">{percent}%</progress></td></tr>"#,
            bytes(done),
            bytes(size)
        )),
        "{shown}"
    );
    assert!(
        shown.contains(&format!(
            r#"<td>{} of {}, {percent}%</td>"#,
            bytes(done),
            bytes(size)
        )),
        "the decoder's own row: {shown}"
    );
}

/// **The downloads' poll stops once nothing on it can move** (the
/// Planner's review of part 4, 2026-11-28; Spec 6.2): the pulls fragment
/// answers 286, which htmx swaps and polls no more after, where there is no
/// pull, where every pull has ended failed or cancelled, and where the
/// decoder's pull is verified and its identity read, or still unread 30
/// minutes after its download ended, which the fragment says with the word
/// to reload; it answers 200 while a pull runs and while a verified
/// decoder's identity is still owed inside that bound. A header's read
/// that drew nothing is tried again at the next opening.
///
/// Perturbation: answer 200 always, and the first case fails; answer 286
/// once no pull runs whatever the identity, and the owed case fails; drop
/// the bound, and the stalled case answers 200; put `once` back on the
/// header's trigger, and the last assertion fails.
#[tokio::test]
async fn the_downloads_poll_stops_once_nothing_on_it_can_move() {
    let Some((rig, _fake, _, _cache)) = rig(true).await else {
        return;
    };
    let s = rig.store();
    let (ada, setup) = setup_of(&rig, "karl").await;
    let pulls = format!("/setup/{setup}/models/pull");
    let status_of = async || send_as(&rig.app, "GET", &pulls, None, &ada).await.0;
    assert_eq!(status_of().await.as_u16(), 286, "no pull");

    let (status, body) = post_pick(
        &rig,
        &ada,
        &setup,
        pick("1", "decoder", "org/split", "m-00001-of-00002.gguf", None),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull = pull_of(s, &setup, "decoder").await;
    assert_eq!(ended(s, &pull).await, "verified");
    assert_eq!(status_of().await, StatusCode::OK, "the identity is owed");

    async fn set(s: &Store, pull: &str, sql: &'static str) {
        sqlx::query(sql).bind(pull).execute(&s.pool).await.unwrap();
    }
    set(
        s,
        &pull,
        "UPDATE model_pull SET state = 'running', finished_at = NULL WHERE pull_id = $1",
    )
    .await;
    assert_eq!(status_of().await, StatusCode::OK, "a pull runs");
    set(
        s,
        &pull,
        "UPDATE model_pull SET state = 'failed', finished_at = now(), reason = 'gone' \
         WHERE pull_id = $1",
    )
    .await;
    assert_eq!(status_of().await.as_u16(), 286, "failed");
    set(
        s,
        &pull,
        "UPDATE model_pull SET state = 'cancelled', reason = NULL, cancelled_by = asked_by \
         WHERE pull_id = $1",
    )
    .await;
    assert_eq!(status_of().await.as_u16(), 286, "cancelled");
    set(
        s,
        &pull,
        "UPDATE model_pull SET state = 'verified', cancelled_by = NULL WHERE pull_id = $1",
    )
    .await;
    assert_eq!(status_of().await, StatusCode::OK, "owed again");
    set(
        s,
        &pull,
        "UPDATE model_pull SET finished_at = now() - interval '31 minutes' WHERE pull_id = $1",
    )
    .await;
    let (status, _, stalled) = send_as(&rig.app, "GET", &pulls, None, &ada).await;
    assert_eq!(status.as_u16(), 286, "past the hash's bound: {stalled}");
    assert!(
        stalled.contains(
            "not read: its hash has not finished in the 30 minutes since the download ended; reload this page to read it again"
        ),
        "{stalled}"
    );
    // The file type's read, past the same wait, says so too (CodeRabbit on
    // #400), rather than that it runs when the poll has stopped.
    assert!(
        stalled.contains(
            "not read: its read has not finished in the 30 minutes since the download ended; reload this page to read it again"
        ) && !stalled.contains("its read runs"),
        "{stalled}"
    );
    sqlx::query(
        "INSERT INTO base_identity (repository, commit_id, choice, blake3, bytes, pull_id) \
         SELECT repository, commit_id, choice, $2, 1, pull_id FROM agent_setup_model \
         WHERE pull_id = $1",
    )
    .bind(&pull)
    .bind("a".repeat(64))
    .execute(&s.pool)
    .await
    .unwrap();
    assert_eq!(status_of().await.as_u16(), 286, "verified and read");

    let listed = page(&rig.app, &adapter(&setup, "org/split"), &ada).await;
    assert!(
        listed.contains(r#"hx-trigger="toggle from:closest details""#)
            && !listed.contains("toggle once"),
        "{listed}"
    );
}
