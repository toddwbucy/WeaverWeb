//! conforms: web-the-pairing-page-reads-an-entry-in-crockfords-form-and-a-malformed-entry-is-no-miss
//! conforms: web-a-pairing-naming-a-live-box-and-name-is-refused-and-retires-nothing
//! conforms: web-a-lost-word-writes-no-row
//! conforms: web-on-unknown-the-pairing-page-shows-what-the-write-made
//! conforms: web-a-rows-box-changes-only-through-the-replace-box-write
//! conforms: web-setup-describe-answers-replacement-true-after-a-replace-box-write-alone
//! conforms: web-a-setup-ask-is-refused-while-its-credentials-connection-stands-and-counts-for-nothing-in-presence
//! conforms: web-the-setup-keeps-the-latest-report-of-each-stage-verbatim
//! conforms: web-an-adopted-pair-connects
//! conforms: web-a-setup-with-no-adapters-pick-confirms-a-tuple-with-none
//! conforms: web-describes-laying-names-an-adapter-only-where-the-tuple-holds-one
//!
//! **An appliance's enrollment, the exchange** (Spec 8.2): a code's entry on
//! the pairing page, against the real listener, with the box's half
//! (`link::pair_client`) as the box and an admin's session as the operator,
//! and the commands on the box (`link::box_commands`) end to end, with the
//! setup connection's two asks (Spec 8.3) under the config `adopt` completed.
//! Each test runs on a store of its own with an authority in a temporary
//! directory. No name, address or key is a real one.

use std::sync::Arc;
use std::time::Duration;

use axum::http::{StatusCode, header};
use rcgen::{CertificateParams, KeyPair};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::admin_tests::{admin, form, send_as};
use crate::link::authority::{Authority, client_tls, fingerprint};
use crate::link::frames::{FromClient, Plane, ToClient};
use crate::link::listener::Listener;
use crate::link::pair_client::{self, Answer, Claim, Dialed, Heard, LastWord};
use crate::link::pair_code::grouped;
use crate::link::register::CredentialState;
use crate::passkeys_tests::{ORIGIN, app, authenticator, passkeys};
use crate::setup_tests::{begin, page};
use crate::store::read::tests::{Fresh, fresh_store};
use crate::store::{AgentId, Store};
use crate::surfaces::gate;
use crate::surfaces::setup::{Enrollment, Seams, routes};

/// The least silence bound the link takes: a cadence of one second.
const SILENCE: Duration = Duration::from_secs(4);
const SOON: Duration = Duration::from_secs(15);

struct Rig {
    fresh: Fresh,
    _dir: tempfile::TempDir,
    listener: Listener,
    authority: Arc<Authority>,
    app: axum::Router,
}

impl Drop for Rig {
    fn drop(&mut self) {
        self.listener.stop_now();
    }
}

impl Rig {
    fn store(&self) -> &Store {
        &self.fresh.store
    }
}

async fn rig() -> Option<Rig> {
    let fresh = fresh_store().await?;
    let dir = crate::test_dir::tempdir().unwrap();
    let authority =
        Arc::new(Authority::init(&dir.path().join("authority"), "weaver-web", &[]).unwrap());
    let listener = Listener::start_with(
        fresh.store.clone(),
        &authority,
        "127.0.0.1:0",
        SILENCE,
        Some(dir.path().join("operations.log")),
    )
    .await
    .unwrap();
    let cfg = crate::agents_tests::server_config(dir.path(), listener.address());
    let policy = gate::Policy {
        origin: Some(ORIGIN.to_owned()),
        idle: Duration::from_secs(3600),
        absolute: Duration::from_secs(12 * 3600),
        write_bound: Duration::from_secs(60),
        standing: None,
    };
    let client = crate::hugging_face::Client::with_base("http://127.0.0.1:9/").unwrap();
    let puller = crate::hugging_face::pull::Puller::start(
        fresh.store.clone(),
        client.clone(),
        None,
        dir.path().join("authority"),
        crate::hugging_face::pull::Settings::default(),
    );
    let surface = gate::guard(
        crate::surfaces::script_policy(routes(Seams {
            policy: policy.clone(),
            cfg: Arc::new(cfg),
            client,
            puller,
            authority_dir: dir.path().join("authority"),
            headers: crate::hugging_face::headers::Headers::new(),
            boxes: Arc::new(crate::box_report::Kept),
            enrollment: Some(Enrollment {
                listener: listener.clone(),
                authority: authority.clone(),
            }),
            transfers: crate::confirm_transfer_tests::Stand::new(&fresh.store, None),
            checks: crate::confirm_check_tests::CheckStand::new(),
            checking: crate::link::checks::Checking::new(),
        }))
        // The register page, for its label.
        .merge(crate::surfaces::script_policy(
            crate::surfaces::agents::routes(crate::surfaces::agents::Seams {
                policy: policy.clone(),
                cfg: Arc::new(crate::agents_tests::server_config(
                    dir.path(),
                    listener.address(),
                )),
                authority: authority.clone(),
                handover: crate::surfaces::agents::Handover::default(),
            }),
        ))
        .with_state(fresh.store.clone()),
        policy,
    );
    let app = app(&fresh.store, Some(passkeys())).merge(surface);
    Some(Rig {
        fresh,
        _dir: dir,
        listener,
        authority,
        app,
    })
}

/// A box's two keys, made inside it, and its claim with their requests.
struct BoxKeys {
    admin: KeyPair,
    claim: Claim,
}

/// A `pairing` stage report naming the box, which no page draws before
/// the box's code matches. Its `format` reads as `weaver-survey/2`, the
/// one member the first frame reads.
fn report_claimed(r#box: &str) -> String {
    format!("{{\"format\":\"weaver-survey/2\",\"claimed\":\"report-of-{box}\"}}")
}

fn request_of(key: &KeyPair) -> String {
    CertificateParams::new(Vec::<String>::new())
        .unwrap()
        .serialize_request(key)
        .unwrap()
        .pem()
        .unwrap()
}

fn box_keys(r#box: &str) -> BoxKeys {
    let admin = KeyPair::generate().unwrap();
    let claim = Claim {
        r#box: r#box.into(),
        admin_request: request_of(&admin),
        reports: vec![crate::link::frames::PairReport {
            stage: crate::link::frames::Stage::Pairing,
            report: report_claimed(r#box),
        }],
    };
    BoxKeys { admin, claim }
}

async fn dial(rig: &Rig, claim: &Claim) -> Dialed {
    pair_client::dial(&rig.listener.address().to_string(), claim)
        .await
        .unwrap()
}

/// **A rig a box enrolls against**: the app serving the pairing page, and
/// the real listener with its authority.
pub(crate) trait Enrolling {
    fn app(&self) -> &axum::Router;
    fn listener(&self) -> &Listener;
    fn authority(&self) -> &Authority;
}

impl Enrolling for Rig {
    fn app(&self) -> &axum::Router {
        &self.app
    }

    fn listener(&self) -> &Listener {
        &self.listener
    }

    fn authority(&self) -> &Authority {
        &self.authority
    }
}

impl Enrolling for crate::setup_tests::Rig {
    fn app(&self) -> &axum::Router {
        &self.app
    }

    fn listener(&self) -> &Listener {
        &self
            .enrollment
            .as_ref()
            .expect("the rig serves the enrollment")
            .0
    }

    fn authority(&self) -> &Authority {
        &self
            .enrollment
            .as_ref()
            .expect("the rig serves the enrollment")
            .1
    }
}

/// The code's entry as the page posts it, the comparison confirmed.
async fn enter(
    rig: &impl Enrolling,
    session: &str,
    setup: &str,
    code: &str,
    replace: Option<&AgentId>,
) -> (StatusCode, axum::http::HeaderMap, String) {
    let mut fields = vec![("compared", "on"), ("code", code)];
    if let Some(id) = replace {
        fields.push(("replace", id.as_str()));
    }
    send_as(
        rig.app(),
        "POST",
        &format!("/pair/{setup}/code"),
        Some(form(&fields)),
        session,
    )
    .await
}

/// **What the box does with the answer**: the box's word, then the last
/// word, or, for the tests of a lost word and an unknown, less.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Box {
    /// Send the word and read the last word.
    Whole,
    /// Close before the word.
    NoWord,
    /// Send the word and close, reading no last word: the box's unknown.
    WordThenGone,
}

/// The box's side of one exchange, run beside the entry: what it heard,
/// and the last word where it read one.
async fn the_box(mut dialed: Dialed, does: Box) -> (Heard, Option<LastWord>) {
    let heard = tokio::time::timeout(SOON, dialed.next())
        .await
        .expect("the box heard the console");
    if !matches!(heard, Heard::Answer(_)) {
        return (heard, None);
    }
    match does {
        Box::NoWord => (heard, None),
        Box::WordThenGone => {
            dialed.written().await.unwrap();
            (heard, None)
        }
        Box::Whole => {
            dialed.written().await.unwrap();
            let last = dialed.last_word().await;
            (heard, Some(last))
        }
    }
}

fn answer_of(heard: &Heard) -> &Answer {
    match heard {
        Heard::Answer(answer) => answer,
        other => panic!("the box heard no answer: {other:?}"),
    }
}

fn fingerprint_of(pem: &str) -> String {
    let mut bytes = pem.as_bytes();
    let der = rustls_pemfile::certs(&mut bytes).next().unwrap().unwrap();
    fingerprint(der.as_ref())
}

/// A live row for `box`/`name`, registered as the host's `register` writes
/// one, its fingerprints made up.
async fn registered(s: &Store, r#box: &str, name: &str, authority: &Authority) -> AgentId {
    let id: AgentId = s.mint_key("ag").await.unwrap().parse().unwrap();
    let mut conn = s.pool.acquire().await.unwrap();
    Store::register_agent_on(
        &mut conn,
        &id,
        r#box,
        name,
        None,
        &"1".repeat(64),
        &"2".repeat(64),
        &authority.fingerprint(),
    )
    .await
    .unwrap();
    id
}

async fn pair_audit(s: &Store, action: &str) -> (i64, i64, i64) {
    let count = |clause: &'static str| {
        let query = format!("SELECT count(*) FROM audit WHERE action = $1 AND {clause}");
        async move {
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(query))
                .bind(action)
                .fetch_one(&s.pool)
                .await
                .unwrap()
        }
    };
    (
        count("answers IS NULL AND refusal IS NULL").await,
        count("outcome = 'ok'").await,
        count("refusal IS NOT NULL").await,
    )
}

async fn rows_named(s: &Store, name: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM agent WHERE name = $1")
        .bind(name)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// **The Pair page shows Weaver Web's fingerprint in four rows of four
/// groups**, as the appliance's setup script shows it, so the two are
/// compared row by row: the sixteen groups the box's `waiting` line
/// carries, four to a row, in order.
#[tokio::test]
async fn the_pair_page_shows_the_fingerprint_in_four_rows_of_four_groups() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let pairing = page(&rig.app, &format!("/pair/{}", setup.unwrap()), &ada).await;
    let grouped = grouped(&rig.authority.fingerprint());
    let groups: Vec<&str> = grouped.split(' ').collect();
    assert_eq!(groups.len(), 16);
    let rows: Vec<String> = groups.chunks(4).map(|row| row.join(" ")).collect();
    assert!(
        pairing.contains(&format!(
            r#"<tr><th>Weaver Web's fingerprint</th><td class="mono">{}</td></tr>"#,
            rows.join("<br>")
        )),
        "{pairing}"
    );
    assert!(!pairing.contains(&grouped), "not one line: {pairing}");
}

/// **The Pair page lists the waiting box as it claims**: with none
/// waiting, it says so and draws no table; with a box dialed, a row of the
/// name the box claims, its peer address and its wait, under the table's
/// three headings, and the code's field beside it.
#[tokio::test]
async fn the_pair_page_lists_the_waiting_box_as_it_claims() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let uri = format!("/pair/{}", setup.unwrap());
    let none = page(&rig.app, &uri, &ada).await;
    assert!(
        none.contains("<p>No box is waiting. The appliance's setup script dials Weaver Web's address, above, and shows a short code and Weaver Web's fingerprint.</p>"),
        "{none}"
    );
    assert!(!none.contains("<th>Peer address</th>"), "{none}");
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let waiting = page(&rig.app, &uri, &ada).await;
    assert!(
        waiting.contains(
            "<thead><tr><th>Box, as it claims</th><th>Peer address</th><th>Waited</th></tr></thead>"
        ),
        "{waiting}"
    );
    assert!(
        waiting.contains(
            r#"<tr><td class="mono">box-a</td><td class="mono">127.0.0.1</td><td>0 min "#
        ),
        "{waiting}"
    );
    assert!(!waiting.contains("No box is waiting"), "{waiting}");
    assert!(waiting.contains(r#"name="code""#), "{waiting}");
    drop(dialed);
}

/// **A pairing issues one certificate and leaves the gate not enrolled**
/// (Spec 2.12, 8.2): the row's admin plane live, signed over the box's own
/// key, its gate plane `none` with no fingerprint and no authority, its
/// author the admin who entered the code, the setup linked, and the label
/// "paired, setup running" until admin-con is first admitted, then "admin
/// alone" and never present; the box hears its answer, the console's
/// authority among it and no gate certificate, and then `paired`. **The
/// Pair page leads into the declaration**: once paired, its way on is the
/// declaration's first page, and New agent
/// no longer does. Its paired line says the appliance's setup script now
/// lays the agent's account and its folder under the agent's name (the
/// operator's ruling of 2026-11-26).
///
/// Perturbation: write a gate fingerprint with the row, and its gate plane
/// reads live; count a gate not enrolled as connected in `Agent::present`,
/// and the admitted row reads present (each measured 2026-11-25); the
/// paired line's old sentence put back, "The appliance's setup script
/// finishes the box's side." (measured 2026-11-26).
#[tokio::test]
async fn a_pairing_issues_one_certificate_and_leaves_the_gate_not_enrolled() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, headers, body) = enter(&rig, &ada, &setup, &code, None).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(headers[header::LOCATION], format!("/pair/{setup}"));
    let (heard, last) = the_box.await.unwrap();
    assert_eq!(last, Some(LastWord::Paired));
    let answer = answer_of(&heard);
    assert_eq!(answer.agent, "karl");
    assert_eq!(answer.r#box, "box-a");
    assert_eq!(answer.server_name, "weaver-web");
    assert_eq!(answer.authority, rig.authority.certificate_pem());

    let id: AgentId = answer.agent_id.parse().unwrap();
    let row = s.agent(&id).await.unwrap().expect("the row stands");
    assert_eq!((row.name.as_str(), row.r#box.as_str()), ("karl", "box-a"));
    assert_eq!(
        row.gate.state,
        CredentialState::None,
        "the gate is not enrolled"
    );
    assert_eq!(
        (
            row.gate.fingerprint.as_deref(),
            row.gate.authority.as_deref()
        ),
        (None, None)
    );
    assert_eq!(
        row.admin.fingerprint.as_deref(),
        Some(fingerprint_of(&answer.admin).as_str())
    );
    assert_eq!(row.admin.state, CredentialState::Live);
    assert_eq!(row.author.as_deref(), Some(ada_id.as_str()));
    assert!(row.setup_running);
    // The certificate is over the box's own key.
    let mut bytes = answer.admin.as_bytes();
    let der = rustls_pemfile::certs(&mut bytes).next().unwrap().unwrap();
    let point = keys.admin.public_key_raw();
    assert!(
        der.windows(point.len()).any(|w| w == point),
        "the certificate is not over the box's key"
    );
    let linked = s.setup(&setup).await.unwrap().unwrap();
    assert_eq!(
        linked.paired,
        Some((id.as_str().to_owned(), "pair".to_owned()))
    );
    assert_eq!(pair_audit(s, "pair").await, (1, 1, 0));
    let pairing = page(&rig.app, &format!("/pair/{setup}"), &ada).await;
    assert!(
        pairing.contains(r#"<span class="status ok">paired, setup running</span>"#),
        "{pairing}"
    );
    assert!(
        pairing.contains(&format!(
            r#"<p>Paired: <span class="mono">{}</span>, by pair. The appliance's setup script now lays the agent's account and its folder under this name, then finishes the box's side.</p>"#,
            id.as_str()
        )),
        "{pairing}"
    );
    assert!(
        pairing.contains(&grouped(row.admin.fingerprint.as_deref().unwrap())),
        "{pairing}"
    );
    assert!(pairing.contains("not enrolled"), "{pairing}");
    assert!(
        pairing.contains(&format!(
            r#"<a class="btn primary" href="/setup/{setup}/models">Next: Models</a>"#
        )),
        "{pairing}"
    );
    let pair = page(&rig.app, "/pair", &ada).await;
    assert!(!pair.contains(&setup), "{pair}");
    let register = page(&rig.app, "/admin/agents", &ada).await;
    assert!(
        register.contains(r#"<span class="status ok">paired, setup running</span>"#),
        "{register}"
    );

    // **The first admission clears the label**: admin-con's hello with the
    // answer's certificate and the box's own key.
    let tls = client_tls(
        rig.authority.certificate_pem(),
        &answer.admin,
        &keys.admin.serialize_pem(),
    )
    .unwrap();
    let tcp = tokio::net::TcpStream::connect(rig.listener.address())
        .await
        .unwrap();
    let name = rustls::pki_types::ServerName::try_from("weaver-web".to_string()).unwrap();
    let stream = tokio_rustls::TlsConnector::from(tls)
        .connect(name, tcp)
        .await
        .unwrap();
    let (read, mut write) = tokio::io::split(stream);
    let mut hello = serde_json::to_string(&hello(Plane::Admin)).unwrap();
    hello.push('\n');
    write.write_all(hello.as_bytes()).await.unwrap();
    write.flush().await.unwrap();
    let mut line = String::new();
    tokio::time::timeout(SOON, BufReader::new(read).read_line(&mut line))
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(
            serde_json::from_str(line.trim_end()),
            Ok(ToClient::HelloAnswer { .. })
        ),
        "{line}"
    );
    let row = s.agent(&id).await.unwrap().unwrap();
    assert!(!row.setup_running, "the first admission clears the label");
    assert!(row.admin.connected);
    assert!(
        row.admin_alone() && !row.present(),
        "admin alone, never present"
    );
    let register = page(&rig.app, "/admin/agents", &ada).await;
    assert!(
        register.contains(r#"<span class="status ok">admin alone</span>"#),
        "{register}"
    );
    assert!(register.contains("<td>not enrolled</td>"), "{register}");
}

/// **The page reads an entry in Crockford's form, and a malformed entry is
/// no miss** (Spec 8.2): answered as malformed, no record and no count. A
/// well-formed code that matches no waiting box is one refusal record
/// naming the setup and never the code, and a miss; five close the field,
/// kept on the setup row, so the right code is refused while it is closed.
///
/// Perturbation: count a malformed entry as a miss, and the count moves.
#[tokio::test]
async fn a_malformed_entry_is_no_miss_and_five_misses_close_the_field() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();

    let (status, _, body) = enter(&rig, &ada, &setup, "HWX5U0F74A", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        pair_audit(s, "pair").await,
        (0, 0, 0),
        "a malformed entry wrote a record"
    );
    assert_eq!(s.setup(&setup).await.unwrap().unwrap().code_misses, 0);

    // No confirmation of the fingerprints: refused before anything.
    let (status, _, _) = send_as(
        &rig.app,
        "POST",
        &format!("/pair/{setup}/code"),
        Some(form(&[("code", "HWX5R 0F74A")])),
        &ada,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 0));

    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let right = dialed.code().to_string();
    let wrong = if right.starts_with('0') {
        "1111111111"
    } else {
        "0000000000"
    };
    for miss in 1..=5 {
        let (status, _, body) = enter(&rig, &ada, &setup, wrong, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert_eq!(
            pair_audit(s, "pair").await,
            (0, 0, miss),
            "one refusal record per miss"
        );
    }
    let refusals: Vec<String> = sqlx::query_scalar(
        "SELECT refusal FROM audit WHERE action = 'pair' AND refusal IS NOT NULL",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    assert!(refusals.iter().all(|r| !r.contains(wrong)), "{refusals:?}");
    let closed = s.setup(&setup).await.unwrap().unwrap();
    assert!(
        closed.code_closed(chrono::Utc::now()),
        "five misses close the field"
    );
    assert_eq!(closed.code_misses, 0, "the count starts again");
    let (status, _, body) = enter(&rig, &ada, &setup, &right, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("five misses"), "{body}");
    assert_eq!(rows_named(s, "karl").await, 0);
    let pairing = page(&rig.app, &format!("/pair/{setup}"), &ada).await;
    assert!(
        pairing.contains("Five misses closed the code field"),
        "{pairing}"
    );
    assert!(!pairing.contains(r#"name="code""#), "{pairing}");
    drop(dialed);
}

/// Whether the authority lock is free, taken and given back at once on
/// one connection.
async fn authority_lock_free(s: &Store) -> bool {
    let mut conn = s.pool.acquire().await.unwrap();
    let free: bool = sqlx::query_scalar("SELECT pg_try_advisory_lock($1)")
        .bind(crate::link::listener::AUTHORITY_LOCK_KEY)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    if free {
        sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(crate::link::listener::AUTHORITY_LOCK_KEY)
            .execute(&mut *conn)
            .await
            .unwrap();
    }
    free
}

/// **The authority lock is held across the box's word** (Spec 8.2): from
/// step 1 through step 6, so no rotation or registration runs between the
/// answer the box holds and the row that names it, and it is given back
/// at the end.
///
/// Perturbation: give the lock back before step 5, and it is free while
/// the box holds its answer.
#[tokio::test]
async fn the_authority_lock_is_held_across_the_boxs_word() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let mut dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = async {
        let heard = tokio::time::timeout(SOON, dialed.next()).await.unwrap();
        let free = authority_lock_free(s).await;
        dialed.written().await.unwrap();
        (heard, free, dialed.last_word().await)
    };
    let ((status, _, body), (heard, free, last)) =
        tokio::join!(enter(&rig, &ada, &setup, &code, None), the_box);
    assert!(matches!(heard, Heard::Answer(_)), "{heard:?}");
    assert!(!free, "the lock was free while the box held its answer");
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(last, LastWord::Paired);
    assert!(
        authority_lock_free(s).await,
        "the lock outlived the exchange"
    );
}

/// **Entries at once for one setup compare one at a time, and none past
/// the fifth miss** (Spec 8.2): twelve wrong entries sent together count
/// exactly five misses, each one record, and close the field; the seven
/// after the fifth find it closed and compare nothing; and the box's own
/// code is then refused while the field is closed.
///
/// Perturbation: read the field without the setup row's lock, and every
/// entry compares, so the count runs past five.
#[tokio::test]
async fn entries_at_once_count_five_misses_and_compare_none_past_them() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let right = dialed.code().to_string();
    let wrong = if right.starts_with('0') {
        "1111111111"
    } else {
        "0000000000"
    };
    let mut entries = tokio::task::JoinSet::new();
    for _ in 0..12 {
        let (app, ada, setup) = (rig.app.clone(), ada.clone(), setup.clone());
        entries.spawn(async move {
            send_as(
                &app,
                "POST",
                &format!("/pair/{setup}/code"),
                Some(form(&[("compared", "on"), ("code", wrong)])),
                &ada,
            )
            .await
        });
    }
    while let Some(answer) = entries.join_next().await {
        let (status, _, body) = answer.unwrap();
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
    }
    let refusals = |why: &'static str| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE action = 'pair' AND refusal = $1",
        )
        .bind(why)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    assert_eq!(
        refusals("the code matches no waiting box").await,
        5,
        "exactly five misses compare"
    );
    assert_eq!(refusals("the code field is closed").await, 7);
    let closed = s.setup(&setup).await.unwrap().unwrap();
    assert!(closed.code_closed(chrono::Utc::now()));
    assert_eq!(closed.code_misses, 0, "the count runs past five");
    let (status, _, body) = enter(&rig, &ada, &setup, &right, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("five misses"), "{body}");
    assert_eq!(rows_named(s, "karl").await, 0);
    drop(dialed);
}

/// **The exchange's first step refuses a field five misses closed**
/// (Spec 8.2), a second guard beside the entry's lock: the box would read
/// `setup_closed`.
///
/// Perturbation: drop the field from step 1's check, and the pairing
/// stands.
#[tokio::test]
async fn the_first_step_refuses_a_closed_field() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let id: AgentId = s.mint_key("ag").await.unwrap().parse().unwrap();
    let act = crate::link::register::PairingAct::Pair(id);
    let pairing = crate::link::register::Pairing {
        setup_id: &setup,
        act: &act,
        r#box: "box-a",
        name: "karl",
        begun_by: None,
    };
    let mut conn = s.pool.acquire().await.unwrap();
    let open = Store::pairing_check_on(&mut conn, &pairing).await.unwrap();
    assert_eq!(open, Ok(()));
    sqlx::query("UPDATE agent_setup SET code_closed_until = now() + interval '10 minutes' WHERE setup_id = $1")
        .bind(&setup)
        .execute(&s.pool)
        .await
        .unwrap();
    let closed = Store::pairing_check_on(&mut conn, &pairing).await.unwrap();
    assert_eq!(
        closed,
        Err(crate::link::register::PairingRefusal::FieldClosed)
    );
    assert_eq!(closed.unwrap_err().reason(), "setup_closed");
}

/// **A matched box hears heartbeats while its exchange waits on the
/// authority lock, and pairs once the lock is free** (Spec 8.2): another
/// write holds the lock past four of the box's cadences, the box's silence.
///
/// Perturbation: send no heartbeat while the connection is kept, and the box
/// hears silence and spends its code with no answer.
#[tokio::test]
async fn a_box_whose_exchange_waits_on_the_authority_lock_hears_heartbeats() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let held = s.authority_lock().await.unwrap();
    let ((status, _, body), ()) = tokio::join!(enter(&rig, &ada, &setup, &code, None), async {
        // Past four cadences of the box's, the silence bound itself.
        tokio::time::sleep(SILENCE + Duration::from_secs(2)).await;
        drop(held);
    });
    let (heard, last) = the_box.await.unwrap();
    assert!(matches!(heard, Heard::Answer(_)), "the box heard {heard:?}");
    assert_eq!(last, Some(LastWord::Paired));
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(rows_named(s, "karl").await, 1);
}

/// **An exchange that cannot take the authority lock within the box's life
/// refuses the box `busy`** (Spec 8.2), rather than leaving it waiting, and
/// writes nothing.
///
/// Perturbation: wait for the lock past the box's life, and the entry is
/// still waiting when the test gives up.
#[tokio::test]
async fn a_box_whose_exchange_waits_past_its_life_is_refused_busy() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    rig.listener
        .set_pairing_bounds(crate::link::pairing::Bounds {
            life: Duration::from_secs(8),
            ..Default::default()
        });
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let held = s.authority_lock().await.unwrap();
    let entered = tokio::time::timeout(SOON, enter(&rig, &ada, &setup, &code, None)).await;
    drop(held);
    let (status, _, body) = entered.expect("the entry is answered within the box's life");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(body.contains("refused busy"), "{body}");
    let (heard, _) = the_box.await.unwrap();
    assert!(
        matches!(&heard, Heard::Refused(reason) if reason == "busy"),
        "the box heard {heard:?}"
    );
    assert_eq!(rows_named(s, "karl").await, 0);
    assert!(s.setup(&setup).await.unwrap().unwrap().in_pairing_step());
}

/// **The box hears heartbeats while the pairing's write runs** (Spec 8.2,
/// step 6), so a write that waits on the store past four of its cadences
/// still reaches the box as `paired`.
///
/// Perturbation: send no heartbeat while the write runs, and the box hears
/// silence after its word and prints unknown.
#[tokio::test]
async fn a_box_whose_pairings_write_waits_hears_heartbeats_and_paired() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let mut dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = async {
        let heard = tokio::time::timeout(SOON, dialed.next()).await.unwrap();
        assert!(matches!(heard, Heard::Answer(_)), "the box heard {heard:?}");
        // Step 6 reads the setup's row under its lock, so it waits on this
        // one.
        let mut held = s.pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM agent_setup WHERE setup_id = $1 FOR UPDATE")
            .bind(&setup)
            .execute(&mut *held)
            .await
            .unwrap();
        dialed.written().await.unwrap();
        let (last, ()) = tokio::join!(dialed.last_word(), async {
            tokio::time::sleep(SILENCE + Duration::from_secs(2)).await;
            held.rollback().await.unwrap();
        });
        last
    };
    let ((status, _, body), last) = tokio::join!(enter(&rig, &ada, &setup, &code, None), the_box);
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(last, LastWord::Paired);
}

/// **A pairing naming a live box and name is refused and retires
/// nothing** (Spec 8.2, step 1): the box hears `box_and_name_live`, the
/// live row keeps its credentials and its version, and no row is added.
///
/// Perturbation: write the pairing's row through registration's insert,
/// which retires the live row of the same box and name.
#[tokio::test]
async fn a_pairing_naming_a_live_box_and_name_is_refused_and_retires_nothing() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let live = registered(s, "box-a", "karl", &rig.authority).await;
    let before = s.agent(&live).await.unwrap().unwrap();
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains(r#"retire it on <a href="/admin/agents">the register</a>"#),
        "the register's retire is offered: {body}"
    );
    let (heard, _) = the_box.await.unwrap();
    assert!(
        matches!(&heard, Heard::Refused(reason) if reason == "box_and_name_live"),
        "{heard:?}"
    );
    let after = s.agent(&live).await.unwrap().unwrap();
    assert_eq!(
        after.gate.state,
        CredentialState::Live,
        "the live row was retired"
    );
    assert_eq!(after.admin.state, CredentialState::Live);
    assert_eq!(after.version, before.version);
    assert_eq!(rows_named(s, "karl").await, 1);
    assert!(s.setup(&setup).await.unwrap().unwrap().paired.is_none());
}

/// **A certificate is signed only over a request whose own signature
/// verifies** (Spec 8.2, step 2): a request naming the box's key and
/// carrying another key's signature is refused, the box told
/// `request_refused`, nothing signed and nothing written.
///
/// Perturbation: take the request's key without its signature's
/// verification, and the box is answered with a certificate over it.
#[tokio::test]
async fn a_request_whose_signature_is_another_keys_is_refused_at_the_exchange() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let mut keys = box_keys("box-a");
    keys.claim.admin_request = crate::link::request::tests::signed_by_another_key(&keys.admin);
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, None).await;
    let (heard, _) = the_box.await.unwrap();
    assert!(
        matches!(&heard, Heard::Refused(reason) if reason == "request_refused"),
        "a request whose signature is another key's was signed: {heard:?}"
    );
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(rows_named(s, "karl").await, 0);
    let (first, ok, _) = pair_audit(s, "pair").await;
    assert_eq!((first, ok), (1, 0), "the act is recorded and did not land");
}

/// **A request of another kind is refused at the exchange**: a P-384
/// request verifies under its own key and is still not the kind the
/// console signs.
#[tokio::test]
async fn a_request_of_another_kind_is_refused_at_the_exchange() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let mut keys = box_keys("box-a");
    keys.claim.admin_request =
        request_of(&KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384).unwrap());
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    let (heard, _) = the_box.await.unwrap();
    assert!(
        matches!(&heard, Heard::Refused(reason) if reason == "request_refused"),
        "{heard:?}"
    );
    assert_eq!(rows_named(s, "karl").await, 0);
}

/// **A lost word writes no row** (Spec 8.2, step 5): a box that closes
/// before its word leaves no row, no link, no report and a failed outcome.
///
/// Perturbation: write the row without the box's word, and a row stands
/// for an answer no box adopted; write the reports before the row's
/// transaction, and a report stands for a pairing that wrote no row.
#[tokio::test]
async fn a_lost_word_writes_no_row() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::NoWord));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, None).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("nothing was written"), "{body}");
    assert!(
        !body.contains("The register's live rows holding this name"),
        "the page draws a row for a pair that wrote none: {body}"
    );
    let (heard, _) = the_box.await.unwrap();
    assert!(matches!(heard, Heard::Answer(_)), "{heard:?}");
    assert_eq!(
        rows_named(s, "karl").await,
        0,
        "a row stands for an answer no box adopted"
    );
    assert!(s.setup(&setup).await.unwrap().unwrap().paired.is_none());
    assert!(
        s.setup_reports(&setup).await.unwrap().is_empty(),
        "a report stands for a pairing that wrote no row"
    );
    let failed: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action = 'pair' AND outcome = 'failed'",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(failed, 1);
}

/// **On unknown the pairing page shows what the write made** (Spec 8.2):
/// after a committed `replace box` whose last word the box never read, the
/// page shows the row's new box and the new certificates' fingerprints;
/// after a write that did not commit, the old box and its credentials, and
/// never the answer's fingerprints, which the box's unknown line carries
/// whether the write committed or not.
///
/// Perturbation: draw the answer's fingerprints in the rows' place.
#[tokio::test]
async fn on_unknown_the_pairing_page_shows_what_the_write_made() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let mut key = authenticator();
    let (ada_id, ada) = admin(&rig.app, s, &mut key, "ada").await;

    // A write that does not commit: the admin's session ends between the
    // answer and the box's word, so step 6's re-check refuses.
    let karl = registered(s, "box-old", "karl", &rig.authority).await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-new");
    let mut dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let store = s.clone();
    let person = ada_id.clone();
    let lost = tokio::spawn(async move {
        let heard = tokio::time::timeout(SOON, dialed.next()).await.unwrap();
        sqlx::query(
            "UPDATE session SET closed_at = now() WHERE person_id = $1 AND closed_at IS NULL",
        )
        .bind(&person)
        .execute(&store.pool)
        .await
        .unwrap();
        dialed.written().await.unwrap();
        (heard, dialed.last_word().await)
    });
    let (status, _, body) = enter(&rig, &ada, &setup, &code, Some(&karl)).await;
    let (heard, last) = lost.await.unwrap();
    assert_eq!(last, LastWord::Unknown, "the box heard a last word");
    let answer = answer_of(&heard);
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(body.contains("nothing was written"), "{body}");
    assert!(
        body.contains(&grouped(&"1".repeat(64))),
        "the old box's credential: {body}"
    );
    assert!(body.contains("box-old"), "{body}");
    assert!(
        !body.contains(&grouped(&fingerprint_of(&answer.admin))),
        "the page shows the answer's fingerprint: {body}"
    );
    let row = s.agent(&karl).await.unwrap().unwrap();
    assert_eq!(row.r#box, "box-old");

    // A committed replacement whose last word the box never read.
    let (status, headers, _) = crate::sign_in_tests::sign_in(&rig.app, &mut key, "ada").await;
    assert_eq!(status, StatusCode::OK);
    let ada = crate::sign_in_tests::bearer(&headers);
    let keys = box_keys("box-new");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::WordThenGone));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, Some(&karl)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (heard, _) = the_box.await.unwrap();
    let answer = answer_of(&heard);
    let pairing = page(&rig.app, &format!("/pair/{setup}"), &ada).await;
    assert!(
        pairing.contains(&grouped(&fingerprint_of(&answer.admin))),
        "{pairing}"
    );
    assert!(pairing.contains("box-new"), "{pairing}");
    assert!(!pairing.contains(&grouped(&"1".repeat(64))), "{pairing}");
}

/// **A row's box changes only through the replace-box write, and the row
/// keeps the box it held** (Spec 2.12, 8.2): the replacement keeps the
/// row's identity, sets its box, revokes the old box's credentials and
/// keeps the old box in the history; any other write moving a box is
/// refused by the schema.
///
/// Perturbation: write the new box without the history's row, and the old
/// box leaves the record.
#[tokio::test]
async fn a_replacement_keeps_the_box_the_row_held() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let karl = registered(s, "box-old", "karl", &rig.authority).await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let pairing = page(&rig.app, &format!("/pair/{setup}"), &ada).await;
    assert!(
        pairing.contains(&format!(r#"name="replace" value="{}""#, karl.as_str())),
        "the page asks whether to replace the live row's box: {pairing}"
    );
    assert!(pairing.contains("that box's credentials end"), "{pairing}");
    let keys = box_keys("box-new");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, Some(&karl)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (heard, last) = the_box.await.unwrap();
    assert_eq!(last, Some(LastWord::Paired));
    let answer = answer_of(&heard);
    assert_eq!(answer.agent_id, karl.as_str(), "the row keeps its identity");
    let row = s.agent(&karl).await.unwrap().unwrap();
    assert_eq!(row.r#box, "box-new");
    assert_eq!(
        row.admin.fingerprint.as_deref(),
        Some(fingerprint_of(&answer.admin).as_str())
    );
    assert_eq!(row.gate.state, CredentialState::None);
    assert!(row.setup_running);
    let held = s.boxes_held(&karl).await.unwrap();
    assert_eq!(
        held.iter().map(|(b, _)| b.as_str()).collect::<Vec<_>>(),
        ["box-old"],
        "the old box left the record"
    );
    assert_eq!(rows_named(s, "karl").await, 1);
    assert_eq!(
        s.setup(&setup).await.unwrap().unwrap().paired,
        Some((karl.as_str().to_owned(), "replace box".to_owned()))
    );
    assert_eq!(pair_audit(s, "replace box").await, (1, 1, 0));
    let moved = sqlx::query("UPDATE agent SET box = 'box-other' WHERE agent_id = $1")
        .bind(karl.as_str())
        .execute(&s.pool)
        .await;
    assert!(moved.is_err(), "a box moved outside the replace-box write");
}

// ---------------------------------------------------------------------------
// The commands on the box (Spec 8.2, 8.3): `request`, `pair` and `adopt`
// against the real listener with the code entered through the page, and the
// setup connection's two asks under the config `adopt` completed.
// ---------------------------------------------------------------------------

use crate::link::box_commands::{self, AdoptArgs, PairArgs, RequestArgs};
use crate::link::box_line::{Printer, Status};
use crate::link::client::{Asked, Connect, Link, LinkConfig};
use crate::link::frames::{REPORT_BOUND, Refusal, SetupAsk, Stage};
use crate::link::key_config::AnswerFile;

/// A printer's standard output, sent line by line to the test while the
/// command runs.
struct Piped {
    lines: tokio::sync::mpsc::UnboundedSender<String>,
    partial: Vec<u8>,
}

impl std::io::Write for Piped {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        for b in buf {
            if *b == b'\n' {
                let line = String::from_utf8(std::mem::take(&mut self.partial)).unwrap();
                let _ = self.lines.send(line);
            } else {
                self.partial.push(*b);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn captured() -> Printer<Vec<u8>, Vec<u8>> {
    Printer::new("test", Vec::new(), Vec::new())
}

/// The command's one line on standard output, parsed, and its standard
/// error.
fn outcome_of(p: Printer<Vec<u8>, Vec<u8>>) -> (serde_json::Value, String) {
    let (out, err) = p.into_inner();
    let out = String::from_utf8(out).unwrap();
    let mut lines = out.lines();
    let line = serde_json::from_str(lines.next().expect("a line")).unwrap();
    assert_eq!(lines.next(), None, "one line: {out}");
    (line, String::from_utf8(err).unwrap())
}

/// **The box's three steps**, in `dir`: `admin-con request`, `pair`
/// against the rig's listener with its code entered through the page, and
/// `admin-con adopt`. Answers the answer `pair` wrote.
pub(crate) async fn enrolled_on_box(
    rig: &impl Enrolling,
    session: &str,
    setup: &str,
    dir: &std::path::Path,
    r#box: &str,
    replace: Option<&AgentId>,
) -> AnswerFile {
    enrolled_on_box_as(rig, session, setup, dir, r#box, replace, "karl").await
}

/// `enrolled_on_box` for a setup whose agent is named `agent`.
pub(crate) async fn enrolled_on_box_as(
    rig: &impl Enrolling,
    session: &str,
    setup: &str,
    dir: &std::path::Path,
    r#box: &str,
    replace: Option<&AgentId>,
    agent: &str,
) -> AnswerFile {
    let mut p = captured();
    let config = dir.join("admin-con.toml");
    assert_eq!(
        box_commands::request(&mut p, &requesting(&dir.join("admin-con.key"))),
        Status::Done
    );
    let (out, _) = p.into_inner();
    std::fs::write(dir.join("admin.request"), out).unwrap();
    std::fs::write(dir.join("pairing.json"), report_claimed(r#box)).unwrap();
    let args = PairArgs {
        console: rig.listener().address().to_string(),
        admin_request: dir.join("admin.request"),
        report: dir.join("pairing.json"),
        local_address: None,
        answer: dir.join("answer.json"),
        r#box: Some(r#box.into()),
    };
    let (lines, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let pair = tokio::spawn(async move {
        let mut p = Printer::new(
            "admin-con pair",
            Piped {
                lines,
                partial: Vec::new(),
            },
            Vec::new(),
        );
        box_commands::pair(&mut p, &args).await
    });
    let waiting: serde_json::Value = serde_json::from_str(
        &tokio::time::timeout(SOON, heard.recv())
            .await
            .expect("the box waits")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(waiting["event"], "waiting", "{waiting}");
    assert_eq!(
        waiting["fingerprint"],
        grouped(&rig.authority().fingerprint()),
        "the box shows the console's authority"
    );
    assert!(waiting["expires_in_secs"].as_u64().unwrap() > 0);
    let code = waiting["code"].as_str().unwrap().to_owned();
    let (status, _, body) = enter(rig, session, setup, &code, replace).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let ended = tokio::time::timeout(SOON, pair).await.unwrap().unwrap();
    assert_eq!(ended, Status::Done);
    let paired: serde_json::Value = serde_json::from_str(&heard.recv().await.unwrap()).unwrap();
    assert_eq!(paired["event"], "paired", "{paired}");
    assert_eq!(
        (paired["agent"].as_str(), paired["box"].as_str()),
        (Some(agent), Some(r#box))
    );
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.join("answer.json"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o7777, 0o644, "the answer holds certificates alone");
    let answer = AnswerFile::read(&dir.join("answer.json")).unwrap();
    assert_eq!(paired["agent_id"].as_str(), Some(answer.agent_id.as_str()));
    assert_eq!(answer.gate, None, "the answer carries no gate certificate");
    let mut p = captured();
    let status = box_commands::adopt(
        &mut p,
        Plane::Admin,
        &AdoptArgs {
            request: dir.join("admin.request"),
            answer: dir.join("answer.json"),
            key_file: dir.join("admin-con.key"),
            out: config.clone(),
        },
    );
    let (line, err) = outcome_of(p);
    assert_eq!(status, Status::Done, "{line} {err}");
    assert_eq!(line["event"], "adopted");
    assert_eq!(line["plane"], "admin");
    // Laid as the install's root program lays it: the connector's group,
    // 0640 (the test's own group standing for it).
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o640)).unwrap();
    answer
}

/// `request`'s arguments for a key file at `key_file`, in the test's own
/// group.
fn requesting(key_file: &std::path::Path) -> RequestArgs {
    RequestArgs {
        key_file: key_file.to_owned(),
        group: crate::link::box_commands::tests::own_group(),
    }
}

/// The link a connector would build from the config `adopt` wrote, its key
/// read from the file the config names under the key's trust rule.
fn link_of(config: &std::path::Path) -> Link {
    let mut cfg: LinkConfig = toml::from_str(&std::fs::read_to_string(config).unwrap()).unwrap();
    cfg.load_key(config, &crate::link::client::Trust::connector())
        .unwrap();
    Link::new(cfg).unwrap()
}

/// A connector's hello: admin-con's with its trace door closed and a
/// ceiling naming no verb, so the listener asks it nothing.
fn hello(plane: Plane) -> FromClient {
    let admin = plane == Plane::Admin;
    FromClient::Hello {
        agent: "karl".into(),
        plane,
        tail: None,
        door: admin.then_some(false),
        ceiling: admin.then(Vec::new),
        no_transfer: None,
        capabilities: None,
    }
}

async fn describe(config: &std::path::Path) -> (Status, serde_json::Value) {
    let mut p = captured();
    let status = box_commands::setup_describe(&mut p, config).await;
    let (line, err) = outcome_of(p);
    if status != Status::Done {
        eprintln!("setup describe: {line} {err}");
    }
    (status, line)
}

async fn report(
    config: &std::path::Path,
    stage: Stage,
    text: &[u8],
) -> (Status, serde_json::Value) {
    let mut p = captured();
    let status = box_commands::setup_report(&mut p, config, stage, text).await;
    let (line, err) = outcome_of(p);
    if status != Status::Done {
        eprintln!("setup report: {line} {err}");
    }
    (status, line)
}

/// A setup set confirmed at the schema, as Confirm leaves it. Confirm's
/// own path is `setup_place_tests`'.
async fn confirmed_at_the_schema(s: &Store, setup: &str) {
    sqlx::query("UPDATE agent_setup SET state = 'confirmed' WHERE setup_id = $1")
        .bind(setup)
        .execute(&s.pool)
        .await
        .unwrap();
}

/// **An adopted admin-con connects, and its row reads admin alone** (Spec
/// 8, 8.2): `admin-con request`, `pair` against the real listener with the
/// code the box's `waiting` line shows entered through the page, `admin-con
/// adopt`, and admin-con is admitted on the row the pairing wrote, which
/// reads admin alone and never present. `gate-con adopt` of the same answer
/// is refused as `usage`, since the answer carries no gate certificate.
#[tokio::test]
async fn an_adopted_admin_con_connects_and_its_row_reads_admin_alone() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let id: AgentId = answer.agent_id.parse().unwrap();
    let link = link_of(&on_box.path().join("admin-con.toml"));
    let connection = match link.connect(hello(Plane::Admin)).await {
        Connect::Admitted(connection) => connection,
        Connect::Refused(r) => panic!("admin-con refused: {}", r.as_str()),
        Connect::Untrusted(why) | Connect::Failed(why) => panic!("admin-con: {why}"),
    };
    let row = s.agent(&id).await.unwrap().unwrap();
    assert!(row.admin.connected, "admin-con on the row");
    assert!(
        row.admin_alone() && !row.present(),
        "admin alone, never present"
    );
    assert_eq!(rows_named(s, "karl").await, 1);
    // gate-con's own steps refuse an answer that carries no gate.
    let gate_config = on_box.path().join("gate-con.toml");
    let gate_key = on_box.path().join("gate-con.key");
    let mut p = captured();
    assert_eq!(
        box_commands::request(&mut p, &requesting(&gate_key)),
        Status::Done
    );
    let (out, _) = p.into_inner();
    std::fs::write(on_box.path().join("gate.request"), out).unwrap();
    let mut p = captured();
    let status = box_commands::adopt(
        &mut p,
        Plane::Gate,
        &AdoptArgs {
            request: on_box.path().join("gate.request"),
            answer: on_box.path().join("answer.json"),
            key_file: gate_key,
            out: gate_config.clone(),
        },
    );
    let (line, err) = outcome_of(p);
    assert_eq!(status, Status::Usage, "{line} {err}");
    connection.close().await;
}

/// **`setup describe` answers `replacement` true after a replace-box
/// write alone** (Spec 8.3): false after a `pair` and true after a
/// `replace box`, under the replacement's own credential, and the replaced
/// box's credential is refused. The drive setup reads no `replacement`
/// (the operator's ruling of 2026-11-24).
///
/// Perturbation: answer false after a replacement, and the test fails.
#[tokio::test]
async fn setup_describe_answers_replacement_after_replace_box_alone() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, first) = begin(rig.store(), &ada, "karl").await;
    let first = first.unwrap();
    let old_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &first, old_box.path(), "box-a", None).await;
    let old_admin = old_box.path().join("admin-con.toml");
    let (status, described) = describe(&old_admin).await;
    assert_eq!(status, Status::Done, "{described}");
    assert_eq!(described["event"], "described");
    assert_eq!(described["replacement"], false);
    assert_eq!(described["agent"], "karl");
    assert_eq!(described["agent_id"], answer.agent_id.as_str());
    assert_eq!(described["bytes"], 0);
    assert!(described.get("models").is_none(), "{described}");
    assert!(described.get("laying").is_none(), "{described}");

    confirmed_at_the_schema(s, &first).await;
    let (_, _, second) = begin(rig.store(), &ada, "karl").await;
    let second = second.unwrap();
    let karl: AgentId = answer.agent_id.parse().unwrap();
    let new_box = crate::test_dir::tempdir().unwrap();
    let replaced = enrolled_on_box(&rig, &ada, &second, new_box.path(), "box-b", Some(&karl)).await;
    assert_eq!(
        replaced.agent_id, answer.agent_id,
        "the row keeps its identity"
    );
    let (status, described) = describe(&new_box.path().join("admin-con.toml")).await;
    assert_eq!(status, Status::Done, "{described}");
    assert_eq!(described["replacement"], true);
    let (status, refused) = describe(&old_admin).await;
    assert_eq!(status, Status::Refused, "{refused}");
}

/// **A setup ask is refused while its credential's connection stands, but
/// a describe, and counts for nothing in presence** (Spec 8.3): two asks in
/// turn are each answered, the row never reading the admin plane
/// connected; beside the standing admin connection a describe is answered
/// and leaves it standing (the Planner's grade of 2026-12-12), and a report
/// and a pull are refused `already_connected`, no report landing.
///
/// Perturbations: drop the live connection from the setup's admission, and
/// the pull and the report beside it are answered; take the describe
/// through the claim again, and the describe beside it is refused
/// `already_connected` (measured 2026-12-12).
#[tokio::test]
async fn a_setup_ask_beside_a_standing_connection_is_refused_but_a_describe_and_counts_for_nothing()
{
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let id: AgentId = answer.agent_id.parse().unwrap();
    let admin_config = on_box.path().join("admin-con.toml");
    for _ in 0..2 {
        let (status, line) = describe(&admin_config).await;
        assert_eq!(status, Status::Done, "{line}");
        let row = s.agent(&id).await.unwrap().unwrap();
        assert!(
            !row.admin.connected,
            "a setup connection is no admin connection"
        );
        assert_eq!(row.admin.link_at, None);
        assert!(!row.present());
        assert!(row.setup_running, "a setup ask is no first admission");
    }
    let Connect::Admitted(standing) = link_of(&admin_config).connect(hello(Plane::Admin)).await
    else {
        panic!("the admin connection is admitted");
    };
    let link = box_commands::setup_link(&admin_config).unwrap();
    let pulled = link
        .pull_within(
            FromClient::Setup {
                agent: link.config().agent.clone(),
                plane: Plane::Admin,
                ask: crate::link::frames::SetupAsk::Pull {
                    blob: "0".repeat(64),
                    offset: 0,
                },
            },
            SOON,
        )
        .await;
    assert!(
        matches!(
            pulled,
            crate::link::client::Pulled::Asked(crate::link::client::Asked::Answer(
                ToClient::Refusal {
                    reason: crate::link::frames::Refusal::AlreadyConnected
                }
            ))
        ),
        "a pull beside the standing connection is refused already_connected"
    );
    let (status, line) = describe(&admin_config).await;
    assert_eq!(
        status,
        Status::Done,
        "a describe beside it is answered: {line}"
    );
    assert_eq!(line["agent_id"], answer.agent_id.as_str());
    let row = s.agent(&id).await.unwrap().unwrap();
    assert!(
        row.admin.connected,
        "the standing connection stands beside the describe"
    );
    let (status, line) = report(&admin_config, Stage::Pairing, b"{}").await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "already_connected");
    let kept: Vec<String> = s
        .setup_reports(&setup)
        .await
        .unwrap()
        .into_iter()
        .map(|(_, report, _)| report)
        .collect();
    assert_eq!(
        kept,
        [report_claimed("box-a")],
        "the setup holds the pairing's own report alone"
    );
    standing.close().await;
}

/// **A describe is one per row at a time, and never holds admin-con off**
/// (Spec 8.3; the Planner's grade of 2026-12-12): a describe held at the
/// store beside the standing admin connection makes a second describe of
/// the row `busy`; with no connection standing, a describe held at the
/// store leaves admin-con's own connection admitted, at once; and a held
/// describe answered at its bound gives its place back, so the next is
/// answered.
///
/// Perturbations: never give the place back, and the describe after the
/// held one is `busy`; refuse admin-con's admission while a describe of the
/// row is answered, and its connection beside the held describe is refused
/// `already_connected` (measured 2026-12-12).
#[tokio::test]
async fn a_describe_is_one_per_row_and_never_holds_admin_con_off() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let id: AgentId = answer.agent_id.parse().unwrap();
    let admin_config = on_box.path().join("admin-con.toml");
    rig.listener.set_setup_answer_bound(Duration::from_secs(3));
    let stalls = rig.listener.setup_stalls();

    // **Beside the standing connection**: one describe held, the next busy.
    let Connect::Admitted(standing) = link_of(&admin_config).connect(hello(Plane::Admin)).await
    else {
        panic!("the admin connection is admitted");
    };
    rig.listener.stall_next_setup_ask();
    let held = {
        let config = admin_config.clone();
        tokio::spawn(async move { describe(&config).await })
    };
    stalls.arrival(1).await;
    let (status, line) = describe(&admin_config).await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("busy")),
        "a second describe of the row: {line}"
    );
    let (status, line) = held.await.unwrap();
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "the held describe, at its bound: {line}"
    );
    let (status, line) = describe(&admin_config).await;
    assert_eq!(status, Status::Done, "the place given back: {line}");
    standing.close().await;
    let row_of = || async { s.agent(&id).await.unwrap().unwrap() };
    for _ in 0..500 {
        if !row_of().await.admin.connected {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(
        !row_of().await.admin.connected,
        "the standing connection ended"
    );

    // **With none standing**: admin-con's connection beside a held
    // describe is admitted at once.
    rig.listener.stall_next_setup_ask();
    let held = {
        let config = admin_config.clone();
        tokio::spawn(async move { describe(&config).await })
    };
    stalls.arrival(2).await;
    let connection = match link_of(&admin_config).connect(hello(Plane::Admin)).await {
        Connect::Admitted(connection) => connection,
        Connect::Refused(r) => panic!("admin-con beside a held describe: {}", r.as_str()),
        Connect::Untrusted(why) | Connect::Failed(why) => panic!("admin-con: {why}"),
    };
    assert!(!held.is_finished(), "admitted while the describe was held");
    assert!(row_of().await.admin.connected);
    let (status, _) = held.await.unwrap();
    assert_eq!(status, Status::Refused);
    connection.close().await;
}

/// **The setup keeps its one report, verbatim** (Spec 8.3): a report, and
/// a second run's report, which replaces the row (the operator's ruling of
/// 2026-11-25). A report past the bound is refused `too_large` on the box
/// before any dial and at the listener too, a confirmed setup's
/// `setup_closed`, and a row no pairing linked `no_setup`.
///
/// Perturbation: insert a row per report, and the second run's leaves the
/// first beside it.
#[tokio::test]
async fn the_setup_keeps_its_one_report_verbatim_a_second_run_replacing_it() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let admin_config = on_box.path().join("admin-con.toml");
    let first = "{ \"cards\" : [1,  2] }\n";
    let again = "{\"cards\":[],\"disks\":[{\"model\":\"\\u00e9\"}]}";
    for text in [first, again] {
        let (status, line) = report(&admin_config, Stage::Pairing, text.as_bytes()).await;
        assert_eq!(status, Status::Done, "{line}");
        assert_eq!(line["event"], "accepted");
    }
    let kept: Vec<(String, String)> = s
        .setup_reports(&setup)
        .await
        .unwrap()
        .into_iter()
        .map(|(stage, text, _)| (stage, text))
        .collect();
    assert_eq!(kept, [("pairing".into(), again.into())]);

    // Past the bound: refused on the box, and at the listener for a client
    // that skips the box's check, the kept report unchanged.
    let large = format!("{{\"x\":\"{}\"}}", "a".repeat(REPORT_BOUND));
    let (status, line) = report(&admin_config, Stage::Pairing, large.as_bytes()).await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("too_large"))
    );
    let asked = link_of(&admin_config)
        .ask(FromClient::Setup {
            agent: "karl".into(),
            plane: Plane::Admin,
            ask: SetupAsk::Report {
                stage: Stage::Pairing,
                report: large,
            },
        })
        .await;
    assert!(
        matches!(
            asked,
            Asked::Answer(ToClient::Refusal {
                reason: Refusal::TooLarge
            })
        ),
        "the listener refuses a report past the bound"
    );
    let (status, line) = report(&admin_config, Stage::Pairing, b"[1]").await;
    assert_eq!(
        (status, line["event"].as_str()),
        (Status::Usage, Some("usage"))
    );
    assert_eq!(s.setup_reports(&setup).await.unwrap().len(), 1);
    assert_eq!(s.setup_reports(&setup).await.unwrap()[0].1, again);

    // A confirmed setup never changes, and its describe still answers.
    confirmed_at_the_schema(s, &setup).await;
    let (status, line) = report(&admin_config, Stage::Pairing, b"{}").await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("setup_closed"))
    );
    let (status, line) = describe(&admin_config).await;
    assert_eq!(status, Status::Done, "{line}");
    assert_eq!(line["agent_id"], answer.agent_id.as_str());

    // A row the host's `register` wrote has no setup.
    let out = crate::test_dir::tempdir().unwrap();
    let cfg = crate::agents_tests::server_config(rig._dir.path(), rig.listener.address());
    let registered =
        crate::link::verbs::register(s, &cfg, &rig.authority, "box-z", "zed", out.path(), None)
            .await;
    assert!(registered.ok, "{}", registered.value);
    let zed = out.path().join("box-z").join("zed").join("admin-con.toml");
    // The key file's box fact, as the install adds it.
    std::io::Write::write_all(
        &mut std::fs::OpenOptions::new().append(true).open(&zed).unwrap(),
        format!(
            "key_file = {}\n",
            toml::Value::String(registered.value["keys"][1].as_str().unwrap().to_owned())
        )
        .as_bytes(),
    )
    .unwrap();
    let (status, line) = describe(&zed).await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("no_setup"))
    );
    let (status, line) = report(&zed, Stage::Pairing, b"{}").await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("no_setup"))
    );
}

/// **A `pair` whose `waiting` line is not delivered ends at once**: its code
/// cannot be read, so nobody can enter it, and `pair` answers `fault`, writes
/// no answer and closes, the console holding no box for it, rather than
/// waiting out the box's ten minutes.
///
/// Perturbation: ignore the `waiting` line's failure, and `pair` is still
/// waiting when the test gives up.
#[tokio::test]
async fn a_pair_whose_waiting_line_is_not_delivered_ends_at_once() {
    let Some(rig) = rig().await else { return };
    let dir = crate::test_dir::tempdir().unwrap();
    let mut p = captured();
    assert_eq!(
        box_commands::request(&mut p, &requesting(&dir.path().join("admin-con.key"))),
        Status::Done
    );
    let (out, _) = p.into_inner();
    std::fs::write(dir.path().join("admin.request"), out).unwrap();
    std::fs::write(
        dir.path().join("pairing.json"),
        r#"{"format":"weaver-survey/2"}"#,
    )
    .unwrap();
    let args = PairArgs {
        console: rig.listener.address().to_string(),
        admin_request: dir.path().join("admin.request"),
        report: dir.path().join("pairing.json"),
        local_address: None,
        answer: dir.path().join("answer.json"),
        r#box: Some("box-a".into()),
    };
    let refusing = crate::link::box_line::tests::Refusing { at_flush: false };
    let mut p = Printer::new("admin-con pair", refusing, Vec::new());
    let status = tokio::time::timeout(SOON, box_commands::pair(&mut p, &args))
        .await
        .expect("pair ends at once, not at the box's life");
    assert_eq!(status, Status::Fault);
    let (_, err) = p.into_inner();
    let err = String::from_utf8(err).unwrap();
    assert!(err.contains("so its code cannot be read"), "{err}");
    assert!(
        !dir.path().join("answer.json").exists(),
        "no answer written"
    );
    let by = tokio::time::Instant::now() + SOON;
    while !rig.listener.waiting().is_empty() {
        assert!(
            tokio::time::Instant::now() < by,
            "the console still holds the box"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// **The fifth miss closes the field for ten minutes from the miss** (Spec
/// 8.2), not from the moment its entry began waiting: an entry that holds
/// the field two seconds before its miss still leaves the field closed ten
/// minutes past the store's clock at the miss.
///
/// Perturbation: take the transaction's start, `now()`, as the miss's
/// time, and the closure ends two seconds short.
#[tokio::test]
async fn the_fifth_miss_closes_the_field_for_ten_minutes_from_the_miss() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    sqlx::query("UPDATE agent_setup SET code_misses = 4 WHERE setup_id = $1")
        .bind(&setup)
        .execute(&s.pool)
        .await
        .unwrap();
    let (field, state) = s.code_field(&setup).await.unwrap();
    assert!(matches!(state, crate::store::setup::Field::Open));
    tokio::time::sleep(Duration::from_secs(2)).await;
    let at_the_miss: chrono::DateTime<chrono::Utc> = sqlx::query_scalar("SELECT clock_timestamp()")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert!(
        field.missed().await.unwrap(),
        "the fifth miss closes the field"
    );
    let until: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT code_closed_until FROM agent_setup WHERE setup_id = $1")
            .bind(&setup)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(
        until >= at_the_miss + chrono::Duration::minutes(10),
        "closed until {until}, the miss at {at_the_miss}"
    );
}

/// **The field is read as it stands once its lock is held**: a closure
/// that ends while another transaction holds the setup's row reads as open
/// to the entry that waited for it. The test waits until the entry's
/// transaction is seen waiting on the row's lock, reads that it began
/// before the closure ended, and lets the row go once the closure has
/// passed, so the transaction's start falls inside the closure.
///
/// Perturbation: read the closure against the transaction's start, `now()`,
/// and the waiting entry reads the field closed.
#[tokio::test]
async fn a_closure_that_ends_while_the_entry_waits_reads_open() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let mut holder = s.pool.begin().await.unwrap();
    sqlx::query(
        "UPDATE agent_setup SET code_closed_until = clock_timestamp() + interval '2 seconds' \
         WHERE setup_id = $1",
    )
    .bind(&setup)
    .execute(&mut *holder)
    .await
    .unwrap();
    holder.commit().await.unwrap();
    let mut holder = s.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM agent_setup WHERE setup_id = $1 FOR UPDATE")
        .bind(&setup)
        .execute(&mut *holder)
        .await
        .unwrap();
    let waiting = {
        let (s, setup) = (s.clone(), setup.clone());
        tokio::spawn(async move { s.code_field(&setup).await.unwrap() })
    };
    let began_inside = tokio::time::timeout(SOON, async {
        loop {
            let began: Option<bool> = sqlx::query_scalar(
                "SELECT a.xact_start < s.code_closed_until \
                 FROM pg_stat_activity a, agent_setup s \
                 WHERE a.datname = current_database() AND a.wait_event_type = 'Lock' \
                 AND s.setup_id = $1",
            )
            .bind(&setup)
            .fetch_optional(&s.pool)
            .await
            .unwrap();
            if let Some(began) = began {
                return began;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the entry waits on the setup's row");
    assert!(
        began_inside,
        "the entry's transaction began after the closure ended"
    );
    loop {
        let passed: bool = sqlx::query_scalar(
            "SELECT clock_timestamp() > code_closed_until FROM agent_setup WHERE setup_id = $1",
        )
        .bind(&setup)
        .fetch_one(&s.pool)
        .await
        .unwrap();
        if passed {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    holder.rollback().await.unwrap();
    let (field, state) = tokio::time::timeout(SOON, waiting).await.unwrap().unwrap();
    assert!(
        matches!(state, crate::store::setup::Field::Open),
        "the closure ended while the entry waited"
    );
    field.release().await.unwrap();
}

/// **The authority lock is waited for by the box's end alone** (Spec 8.2):
/// one deadline spans the pool's checkout and the store's wait, so an end
/// already past answers no lock though the lock is free, and the box is
/// refused `busy` rather than taken past its life. An end ahead takes the
/// free lock.
///
/// Perturbation: drop the end's check after the checkout, and a free lock
/// is taken past the end.
#[tokio::test]
async fn the_authority_lock_is_not_taken_past_the_boxs_end() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let past = tokio::time::Instant::now() - Duration::from_millis(1);
    assert!(
        s.authority_lock_by(past).await.unwrap().is_none(),
        "a free lock was taken past the box's end"
    );
    // A checkout ready at its first poll, an idle connection taken with no
    // ping, is handed over by tokio's bound although the end has passed:
    // the end read once the connection is held answers it.
    let ready = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .test_before_acquire(false)
        .connect_with((*s.pool.connect_options()).clone())
        .await
        .unwrap();
    drop(ready.acquire().await.unwrap());
    let prompt = Store {
        pool: ready.clone(),
    };
    let past = tokio::time::Instant::now() - Duration::from_millis(1);
    assert!(
        prompt.authority_lock_by(past).await.unwrap().is_none(),
        "a connection ready at once took a free lock past the box's end"
    );
    ready.close().await;
    let ahead = tokio::time::Instant::now() + SOON;
    let lock = s.authority_lock_by(ahead).await.unwrap();
    assert!(lock.is_some(), "a free lock within the end");
    drop(lock);

    // A pool with no connection to give answers by the end, not at the
    // pool's own 30 s.
    let one = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*s.pool.connect_options()).clone())
        .await
        .unwrap();
    let held = one.acquire().await.unwrap();
    let narrow = Store { pool: one.clone() };
    let end = tokio::time::Instant::now() + Duration::from_millis(300);
    let answered = tokio::time::timeout(SOON, narrow.authority_lock_by(end))
        .await
        .expect("the checkout is bounded by the box's end");
    assert!(answered.unwrap().is_none(), "no connection, no lock");
    drop(held);
    one.close().await;
}

/// `setup report` bounded at `bound`, its status and line.
async fn report_within(
    config: &std::path::Path,
    text: &[u8],
    bound: Duration,
) -> (Status, serde_json::Value) {
    let mut p = captured();
    let status =
        box_commands::setup_report_within(&mut p, config, Stage::Pairing, text, bound).await;
    let (line, err) = outcome_of(p);
    if status != Status::Done {
        eprintln!("setup report: {line} {err}");
    }
    (status, line)
}

/// **A setup ask the store does not answer within its bound is refused
/// `store_unavailable` and lets its claim go** (Spec 8.3), as every store
/// wait on a connection's path is bounded: a report held behind the
/// setup's row, locked by another transaction, and a describe whose store
/// call stalls are each answered at the bound, well within the box's own,
/// and the next ask, the hold gone, is answered, not refused
/// `already_connected` (the report's claim) or `busy` (the describe's
/// place). The report held past the bound lands nothing, read
/// once the hold is gone and before the next report replaces it.
///
/// Perturbations: await the store with no bound, and the box gives up
/// first, the console still holding the claim. Land the report outside its
/// transaction before its checks, and the held report lands once the hold
/// goes, though its ask was refused.
#[tokio::test]
async fn a_setup_ask_the_store_holds_past_the_bound_is_refused_and_lets_its_claim_go() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    // A row paired before the report crossed with the pairing: its setup
    // holds none, so the held report is the only one that could land.
    sqlx::query("DELETE FROM agent_setup_report WHERE setup_id = $1")
        .bind(&setup)
        .execute(&s.pool)
        .await
        .unwrap();
    let config = on_box.path().join("admin-con.toml");
    let the_box = SILENCE * 3;

    let mut holder = s.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM agent_setup WHERE setup_id = $1 FOR UPDATE")
        .bind(&setup)
        .execute(&mut *holder)
        .await
        .unwrap();
    let (status, line) = report_within(&config, br#"{"held": true}"#, the_box).await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "{line}"
    );
    holder.rollback().await.unwrap();
    // The held report never sent its commit: a settle after the hold goes,
    // the setup holds no report, read before the next ask replaces it.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let held: i64 =
        sqlx::query_scalar("SELECT count(*) FROM agent_setup_report WHERE setup_id = $1")
            .bind(&setup)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(held, 0, "the report held past the bound landed");
    let (status, line) = report_within(&config, br#"{"after": true}"#, the_box).await;
    assert_eq!(status, Status::Done, "{line}");
    let kept: Vec<String> =
        sqlx::query_scalar("SELECT report FROM agent_setup_report WHERE setup_id = $1")
            .bind(&setup)
            .fetch_all(&s.pool)
            .await
            .unwrap();
    assert_eq!(
        kept,
        [r#"{"after": true}"#],
        "the held report landed nothing"
    );

    rig.listener.stall_next_setup_ask();
    let mut p = captured();
    let status = box_commands::setup_describe_within(&mut p, &config, the_box).await;
    let (line, _) = outcome_of(p);
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "{line}"
    );
    let (status, line) = describe(&config).await;
    assert_eq!(
        (status, line["event"].as_str()),
        (Status::Done, Some("described"))
    );
}

/// **An entry whose request is dropped once its code matched still pairs
/// the box** (Spec 8.2): the match, its first record, the exchange and the
/// outcome run in one task a dropped request cannot cut. The request is
/// dropped while its first record is held, and the box still hears its
/// answer and `paired`, one row standing for the name.
///
/// Perturbation: run the continuation from the match in the request's own
/// future, and the dropped request takes the box's connection with it.
#[tokio::test]
async fn an_entry_dropped_once_its_code_matched_still_pairs_the_box() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (person, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (read, release) = crate::admin_tests::hold(&crate::surfaces::admin::READ_HOLD, &person);
    let entry = {
        let (app, session, setup) = (rig.app.clone(), ada.clone(), setup.clone());
        tokio::spawn(async move {
            send_as(
                &app,
                "POST",
                &format!("/pair/{setup}/code"),
                Some(form(&[("compared", "on"), ("code", &code)])),
                &session,
            )
            .await
        })
    };
    tokio::time::timeout(SOON, read.notified())
        .await
        .expect("the entry matched and reached its first record");
    entry.abort();
    assert!(entry.await.unwrap_err().is_cancelled());
    release.notify_one();
    let (heard, last) = tokio::time::timeout(SOON, the_box).await.unwrap().unwrap();
    assert!(matches!(heard, Heard::Answer(_)), "{heard:?}");
    assert!(matches!(last, Some(LastWord::Paired)), "{last:?}");
    assert_eq!(rows_named(s, "karl").await, 1);
}

/// **One deadline from the setup frame spans the admission and the store's
/// answer, at the silence bound or `SETUP_ANSWER_SECS`, whichever is
/// shorter** (Spec 8.3), so the box hears the refusal before it gives the
/// ask up: a describe whose admission waits on the agent's row, held by
/// another transaction, is refused `store_unavailable` within a box's
/// bound shorter than the silence bound, the defaults' shape at a test's
/// scale, and the next ask, the hold gone, is answered.
///
/// Perturbations: run the admission outside the deadline, and the box gives
/// up first. Bound the ask by the silence bound alone, and the box gives up
/// first.
#[tokio::test]
async fn a_setup_ask_whose_admission_waits_is_refused_within_the_boxs_bound() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let config = on_box.path().join("admin-con.toml");
    rig.listener.set_setup_answer_bound(Duration::from_secs(1));
    let the_box = SILENCE / 2;

    let mut holder = s.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM agent WHERE agent_id = $1 FOR UPDATE")
        .bind(answer.agent_id.as_str())
        .execute(&mut *holder)
        .await
        .unwrap();
    let mut p = captured();
    let status = box_commands::setup_describe_within(&mut p, &config, the_box).await;
    let (line, _) = outcome_of(p);
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "{line}"
    );
    holder.rollback().await.unwrap();
    let (status, line) = describe(&config).await;
    assert_eq!(
        (status, line["event"].as_str()),
        (Status::Done, Some("described")),
        "{line}"
    );
}

/// Every connection of the store's pool that comes free within 300 ms,
/// held, so the listener's next checkout waits until they are given back.
async fn hold_the_pool(s: &Store) -> Vec<sqlx::pool::PoolConnection<sqlx::Postgres>> {
    let mut held = Vec::new();
    while let Ok(c) = tokio::time::timeout(Duration::from_millis(300), s.pool.acquire()).await {
        held.push(c.unwrap());
    }
    assert!(!held.is_empty(), "the pool had a free connection to hold");
    held
}

/// **The setup ask's deadline is made at the accept and bounds the
/// register's lookup** (Spec 8 and 8.3): the box writes its frame once its
/// handshake completes, so a lookup that waits spends the box's own bound.
/// A describe whose lookup waits for a connection, every connection of the
/// store's pool held past the box's bound, is refused `store_unavailable`
/// within that bound, and the next ask, the pool given back, is answered.
///
/// Perturbations: make the deadline after the lookup, the lookup unbounded,
/// and the box gives up first. Leave the deadline at the accept and run the
/// lookup outside it, and the box gives up first.
#[tokio::test]
async fn a_setup_ask_whose_lookup_waits_is_refused_within_the_boxs_bound() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let config = on_box.path().join("admin-con.toml");
    rig.listener.set_setup_answer_bound(Duration::from_secs(1));
    let the_box = SILENCE / 2;

    let held = hold_the_pool(s).await;
    let gives_back = tokio::spawn(async move {
        tokio::time::sleep(the_box + Duration::from_millis(500)).await;
        drop(held);
    });
    let mut p = captured();
    let status = box_commands::setup_describe_within(&mut p, &config, the_box).await;
    let (line, _) = outcome_of(p);
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "{line}"
    );
    gives_back.await.unwrap();
    let (status, line) = describe(&config).await;
    assert_eq!(
        (status, line["event"].as_str()),
        (Status::Done, Some("described")),
        "{line}"
    );
}

/// **The lookup's wait and the admission's share the one deadline** (Spec
/// 8.3): a describe whose lookup waits for a connection, the store's pool
/// given back at 0.8 s, and whose admission then waits on the agent's row,
/// held by another transaction, is refused `store_unavailable` at the
/// deadline from the accept, within the box's bound of 1.4 s, and the next
/// ask, the holds gone, is answered.
///
/// Perturbation: make the admission's deadline after the lookup, and the
/// refusal comes at about 1.8 s, after the box has given up.
#[tokio::test]
async fn a_setup_ask_whose_lookup_and_admission_wait_is_refused_within_the_boxs_bound() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let config = on_box.path().join("admin-con.toml");
    rig.listener.set_setup_answer_bound(Duration::from_secs(1));
    let the_box = Duration::from_millis(1400);

    let mut holder = s.pool.begin().await.unwrap();
    sqlx::query("SELECT 1 FROM agent WHERE agent_id = $1 FOR UPDATE")
        .bind(answer.agent_id.as_str())
        .execute(&mut *holder)
        .await
        .unwrap();
    let held = hold_the_pool(s).await;
    let gives_back = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        drop(held);
    });
    let mut p = captured();
    let status = box_commands::setup_describe_within(&mut p, &config, the_box).await;
    let (line, _) = outcome_of(p);
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "{line}"
    );
    gives_back.await.unwrap();
    holder.rollback().await.unwrap();
    let (status, line) = describe(&config).await;
    assert_eq!(
        (status, line["event"].as_str()),
        (Status::Done, Some("described")),
        "{line}"
    );
}

/// **A lookup that fails is refused `store_unavailable`** (Spec 8 and
/// 8.3): the box hears a definite refusal, not a connection that ends, and
/// the next ask is answered.
///
/// Perturbation: end the connection with no refusal where the register
/// cannot be read, and the box reads `fault`.
#[tokio::test]
async fn a_setup_ask_whose_lookup_fails_is_refused_store_unavailable() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let config = on_box.path().join("admin-con.toml");

    rig.listener.fail_next_lookup();
    let (status, line) = describe(&config).await;
    assert_eq!(
        (status, line["reason"].as_str()),
        (Status::Refused, Some("store_unavailable")),
        "{line}"
    );
    let (status, line) = describe(&config).await;
    assert_eq!(
        (status, line["event"].as_str()),
        (Status::Done, Some("described")),
        "{line}"
    );
}

/// **An entry whose request is dropped still logs what the box was
/// answered** (Spec 8.2): the exchange's diagnostics are written in the
/// task that runs it, not in the request's answer. The request is dropped
/// while the matched entry's first record is held, the box closes before
/// its word, and the console's log names the two fingerprints the box was
/// answered with and no row confirmed.
///
/// Perturbation: write the diagnostics in the request's answer, and a
/// dropped request logs nothing of them.
#[tokio::test]
async fn an_entry_dropped_once_matched_still_logs_what_the_box_was_answered() {
    let logs = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (person, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let mark = logs.mark();
    let the_box = tokio::spawn(the_box(dialed, Box::NoWord));
    let (read, release) = crate::admin_tests::hold(&crate::surfaces::admin::READ_HOLD, &person);
    let entry = {
        let (app, session, setup) = (rig.app.clone(), ada.clone(), setup.clone());
        tokio::spawn(async move {
            send_as(
                &app,
                "POST",
                &format!("/pair/{setup}/code"),
                Some(form(&[("compared", "on"), ("code", &code)])),
                &session,
            )
            .await
        })
    };
    tokio::time::timeout(SOON, read.notified())
        .await
        .expect("the entry matched and reached its first record");
    entry.abort();
    assert!(entry.await.unwrap_err().is_cancelled());
    release.notify_one();
    let (heard, _) = tokio::time::timeout(SOON, the_box).await.unwrap().unwrap();
    assert!(matches!(heard, Heard::Answer(_)), "{heard:?}");
    assert!(
        logs.logged(
            mark,
            &[
                setup.as_str(),
                "ended with no row confirmed",
                "the box was answered admin"
            ],
            SOON
        )
        .await,
        "the answered fingerprint was not logged"
    );
    assert_eq!(rows_named(s, "karl").await, 0);
}

/// A report sent by the box's `setup report` through the real listener,
/// accepted.
pub(crate) async fn sent(config: &std::path::Path, stage: Stage, text: &str) {
    let (status, line) = report(config, stage, text.as_bytes()).await;
    assert_eq!(status, Status::Done, "{line}");
    assert_eq!(line["event"], "accepted", "{line}");
}

/// A report's text with one edit made.
fn edited_report(text: String, edit: impl FnOnce(&mut serde_json::Value)) -> String {
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    edit(&mut value);
    value.to_string()
}

pub(crate) async fn version_of(s: &Store, setup: &str) -> String {
    s.setup(setup).await.unwrap().unwrap().version.to_string()
}

/// **The reports a box sends feed the setup's pages, end to end** (Spec
/// 6.2, 8.3): a box enrolled against the real listener sends `setup report`
/// through it, a second run's replacing the first, and the pages read the
/// kept report through the survey's reader. The placement page offers the
/// first report's one card, then the second's two. Confirm holds for a drive not
/// mounted, for a state drive one byte under 9 GiB of filesystem, and for a
/// kept device a later report lacks, naming each, and its post writes
/// nothing; the Pair page's directories as mounted draw the first two on
/// the drive, and the placement page names the lacking card. Once a laid
/// report stands, its models drive short of the picks' need a warning on
/// the Pair page
/// and no hold, Confirm writes the tuple with the box's members typed as
/// ruled, and the box's `setup describe` reads the laying back with the
/// adapter's members.
#[tokio::test]
async fn the_reports_a_box_sends_feed_placement_and_confirm() {
    let cache = crate::test_dir::tempdir().unwrap();
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some(rig) = crate::setup_tests::rig_full_with(
        None,
        Some(cache.path().to_path_buf()),
        &base,
        Arc::new(crate::box_report::Kept),
    )
    .await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (ada, setup) = crate::setup_models_tests::setup_unpaired_of(&rig, "karl").await;
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let admin_config = on_box.path().join("admin-con.toml");
    let placement = format!("/setup/{setup}/placement");
    let confirm = format!("/setup/{setup}/confirm");
    let action = format!(r#"<form method="post" action="{confirm}" "#);
    let read = |uri: String| {
        let app = rig.app.clone();
        let ada = ada.clone();
        async move { crate::setup_place_tests::read(&app, &uri, &ada).await }
    };
    let card =
        |n: u32, model: &str| format!(r#"name="device" value="{n}"> Card {n}: {model}</label>"#);

    // The report, one card: the placement page offers it.
    let pairing = edited_report(crate::setup_place_tests::pairing_report(), |v| {
        v["cards"] = serde_json::json!([v["cards"][0].clone()]);
    });
    sent(&admin_config, Stage::Pairing, &pairing).await;
    let offered = read(placement.clone()).await;
    assert!(offered.contains(&card(0, "card-a")), "{offered}");
    assert!(!offered.contains("Card 1:"), "{offered}");

    // A second run's report, the models drive not mounted: its two cards
    // are offered, and Confirm holds naming the drive.
    let unmounted = edited_report(crate::setup_place_tests::laid_pairing_report(), |v| {
        v["drives"][1] = serde_json::json!(
            {"role": "models", "mount_point": "/srv/weaver-models", "mounted": false}
        );
    });
    sent(&admin_config, Stage::Pairing, &unmounted).await;
    let offered = read(placement.clone()).await;
    assert!(offered.contains(&card(0, "card-a")), "{offered}");
    assert!(offered.contains(&card(1, "card-b")), "{offered}");

    crate::setup_place_tests::decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await)
        .await;
    let pull = crate::setup_models_tests::pull_of(s, &setup, "decoder").await;
    assert_eq!(crate::setup_models_tests::ended(s, &pull).await, "verified");
    let (status, body) = crate::setup_models_tests::post_pick(
        &rig,
        &ada,
        &setup,
        crate::setup_models_tests::pick(
            &version_of(s, &setup).await,
            "adapter",
            "org/adapter",
            "adapter.gguf",
            Some("0.5"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let pull = crate::setup_models_tests::pull_of(s, &setup, "adapter").await;
    assert_eq!(crate::setup_models_tests::ended(s, &pull).await, "verified");
    // The pages as served carry every input on the stylesheet's field rule
    // (the operator's walk of 2026-11-19).
    let models = read(format!("/setup/{setup}/models")).await;
    crate::surfaces::assert_inputs_drawn(&models);
    assert!(
        models.contains(r#"<input type="text" name="repository""#),
        "{models}"
    );
    // The field the operator calls a branch is named so, its posted name
    // unchanged, with the note that a tag or a commit is taken too.
    assert!(
        models.contains(r#"<label>Branch <input type="text" name="revision" placeholder="main""#),
        "{models}"
    );
    assert!(
        models.contains("<p>A tag or a 40-hex commit is taken in the branch's place too. The model's pick is offered here, and the adapter's step follows it.</p>"),
        "{models}"
    );
    let offered = read(placement.clone()).await;
    crate::surfaces::assert_inputs_drawn(&offered);
    assert!(
        offered.contains(r#"<input name="context_length" type="text" inputmode="numeric""#),
        "{offered}"
    );
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "placement",
        &[
            ("version", &version_of(s, &setup).await),
            ("context_length", "4096"),
            ("turn_context", "independent"),
            ("device", "1"),
            ("device", "0"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::setup_place_tests::identity_kept(s).await;

    let held_for = |reason: &'static str| {
        let confirm = confirm.clone();
        let action = action.clone();
        let rig = &rig;
        let ada = ada.clone();
        let setup = setup.clone();
        async move {
            let held = read(confirm.clone()).await;
            assert!(held.contains(reason), "{reason}: {held}");
            assert!(!held.contains(&action), "{held}");
            let version = version_of(rig.store(), &setup).await;
            let (status, body, _) = crate::setup_place_tests::post(
                rig,
                &ada,
                &setup,
                "confirm",
                &[("version", &version)],
            )
            .await;
            assert_eq!(status, StatusCode::CONFLICT, "{body}");
            assert!(
                crate::setup_refusal_tests::refusal_of(&body).contains(reason),
                "{reason}: {body}"
            );
            assert_eq!(rig.store().deployment_tuple(&setup).await.unwrap(), None);
        }
    };
    held_for("the models drive at /srv/weaver-models is not mounted").await;
    let drives = read(format!("/pair/{setup}")).await;
    assert!(
        drives.contains(
            r#"<span class="status fail">not mounted</span> Confirm holds until the box mounts it."#
        ),
        "{drives}"
    );

    // The state drive one byte under the figure holds Confirm.
    let small_state = edited_report(crate::setup_place_tests::laid_pairing_report(), |v| {
        v["drives"][0]["bytes"] = serde_json::json!(crate::box_report::STATE_DRIVE_FLOOR - 1);
    });
    sent(&admin_config, Stage::Pairing, &small_state).await;
    held_for("under 9 GiB").await;
    let drives = read(format!("/pair/{setup}")).await;
    assert!(
        drives.contains(&format!(
            r#"<span class="status fail">under 9 GiB</span> Its filesystem is {} bytes"#,
            crate::box_report::STATE_DRIVE_FLOOR - 1
        )),
        "{drives}"
    );

    // A later report lacking a kept device holds Confirm, naming its ordinal.
    let one_card = edited_report(crate::setup_place_tests::laid_pairing_report(), |v| {
        v["cards"] = serde_json::json!([v["cards"][0].clone()]);
    });
    sent(&admin_config, Stage::Pairing, &one_card).await;
    held_for("card 1 is not among the survey's cards").await;
    let offered = read(placement.clone()).await;
    assert!(
        offered.contains(
            r#"<span class="status fail">lacking</span> Card 1 is kept, and the report lacks it"#
        ),
        "{offered}"
    );

    // The laid report as it stands but for the models drive's free space,
    // 1 byte, under the picks' need: a warning, and Confirm stands and
    // writes the tuple.
    let short = edited_report(crate::setup_place_tests::laid_pairing_report(), |v| {
        v["drives"][1]["free_bytes"] = serde_json::json!(1);
    });
    sent(&admin_config, Stage::Pairing, &short).await;
    let drives = read(format!("/pair/{setup}")).await;
    assert!(
        drives.contains(
            r#"<span class="status hold">warning</span> Its free space is under the picks' need"#
        ),
        "{drives}"
    );
    let ready = read(confirm.clone()).await;
    assert!(ready.contains(&action), "{ready}");
    assert!(ready.contains("card-b, 0000:07:00.0, 23.99 GiB"), "{ready}");
    // The Build page says what lays the agent, and then that Confirm
    // stands; what it does not offer stands in its one note (the
    // operator's walk of 2026-11-19 and design of 2026-11-29).
    let build = format!("/setup/{setup}/build");
    let waiting = read(build.clone()).await;
    assert!(
        waiting.contains("from the deployment tuple once Confirm stands.</p>")
            && waiting.contains("<li>The board and the prompt tuple panel, held by the rulings."),
        "{waiting}"
    );
    assert!(crate::setup_tests::walk(&waiting).is_empty());
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version_of(s, &setup).await)],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::confirm_transfer_tests::tuple_written(s, &setup).await;
    let built = read(build).await;
    assert!(
        built.contains("from the deployment tuple once Confirm stands, and Confirm stands.</p>")
            && built.contains("<li>The board and the prompt tuple panel, held by the rulings."),
        "{built}"
    );
    assert!(!built.contains("Waits on Confirm"), "{built}");
    assert!(
        crate::setup_tests::walk(&built).is_empty(),
        "{:?}",
        crate::setup_tests::walk(&built)
    );
    let confirmed = s.deployment_tuple(&setup).await.unwrap().unwrap();
    let members = &confirmed.tuple.box_members;
    assert_eq!(members.report.stage, "pairing");
    assert_eq!(members.image.version, "2.0");
    assert_eq!(members.driver_version, "620.70.06");
    assert_eq!(members.cuda_runtime_version, "13.4.92");
    let cards: Vec<_> = members
        .cards
        .iter()
        .map(|c| (c.ordinal, c.model.as_str(), c.pci_address.as_str()))
        .collect();
    assert_eq!(
        cards,
        vec![(0, "card-a", "0000:06:00.0"), (1, "card-b", "0000:07:00.0")]
    );
    assert_eq!(members.cpu.model_name, "cpu-1");
    assert_eq!(members.machine.product, "machine-1");
    assert_eq!(members.machine.kernel_release, "7.3.4-arch1-2");
    assert_eq!(
        members
            .drives
            .iter()
            .map(|d| (d.role.as_str(), d.bytes))
            .collect::<Vec<_>>(),
        vec![("state", 25_191_575_552), ("models", 135_089_524_736)]
    );
    assert_eq!(confirmed.tuple.devices, vec![0, 1]);
    let stored: serde_json::Value =
        sqlx::query_scalar("SELECT box_members FROM deployment_tuple WHERE setup_id = $1")
            .bind(&setup)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert!(!stored.to_string().contains("free_bytes"), "{stored}");

    // The box reads the laying back with the adapter's members.
    let (status, line) = describe(&admin_config).await;
    assert_eq!(status, Status::Done, "{line}");
    let adapter = confirmed.tuple.adapter.as_ref().unwrap();
    assert_eq!(
        line["laying"]["adapter"],
        serde_json::json!({
            "artifact": adapter.model.parts[0].path,
            "sha256": adapter.model.parts[0].sha256,
            "base_blake3": confirmed.tuple.base_blake3,
            "scale": 0.5,
        }),
        "{line}"
    );
}

/// **A setup with no adapter confirms a tuple with none, end to end** (Spec
/// 6.2, 8.3): a box enrolled against the real listener sends its report
/// through it, then a second run's report with its drives mounted, which
/// replaces the first. The adapter picked is named among the
/// models the box's `setup describe` reads, and once dropped it is not, the
/// decoder named alone. Confirm stands with the adapter's place reading none
/// picked and no scale row, the tuple holds no adapter and the base's
/// identity, and the box's `setup describe` reads the laying back with no
/// `adapter` member: a base-only load.
///
/// Perturbation: answer the laying's `adapter` member always (the frame's
/// `skip_serializing_if` removed), and the box reads `adapter: null`.
#[tokio::test]
async fn a_setup_with_no_adapter_confirms_a_tuple_with_none() {
    let cache = crate::test_dir::tempdir().unwrap();
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some(rig) = crate::setup_tests::rig_full_with(
        None,
        Some(cache.path().to_path_buf()),
        &base,
        Arc::new(crate::box_report::Kept),
    )
    .await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (ada, setup) = crate::setup_models_tests::setup_unpaired_of(&rig, "karl").await;
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let admin_config = on_box.path().join("admin-con.toml");
    sent(
        &admin_config,
        Stage::Pairing,
        &crate::setup_place_tests::pairing_report(),
    )
    .await;
    sent(
        &admin_config,
        Stage::Pairing,
        &crate::setup_place_tests::laid_pairing_report(),
    )
    .await;
    let models_of = |line: &serde_json::Value| -> Vec<String> {
        line["models"]
            .as_object()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    };

    crate::setup_place_tests::decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await)
        .await;
    let pull = crate::setup_models_tests::pull_of(s, &setup, "decoder").await;
    assert_eq!(crate::setup_models_tests::ended(s, &pull).await, "verified");
    let (status, body) = crate::setup_models_tests::post_pick(
        &rig,
        &ada,
        &setup,
        crate::setup_models_tests::pick(
            &version_of(s, &setup).await,
            "adapter",
            "org/adapter",
            "adapter.gguf",
            Some("0.5"),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (status, line) = describe(&admin_config).await;
    assert_eq!(status, Status::Done, "{line}");
    assert_eq!(models_of(&line), vec!["adapter", "decoder"], "{line}");

    // The adapter dropped: the box reads the decoder alone.
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "models/drop",
        &[("version", &version_of(s, &setup).await)],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (status, line) = describe(&admin_config).await;
    assert_eq!(status, Status::Done, "{line}");
    assert_eq!(models_of(&line), vec!["decoder"], "{line}");
    assert!(line["laying"].is_null(), "no laying before Confirm: {line}");

    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "placement",
        &[
            ("version", &version_of(s, &setup).await),
            ("context_length", "4096"),
            ("turn_context", "continuous"),
            ("device", "0"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let blake3 = crate::setup_place_tests::identity_kept(s).await;
    let confirm = format!("/setup/{setup}/confirm");
    let ready = crate::setup_place_tests::read(&rig.app, &confirm, &ada).await;
    assert!(
        ready.contains(&format!(r#"<form method="post" action="{confirm}" "#)),
        "{ready}"
    );
    assert!(
        ready.contains("none picked: the agent loads its base alone"),
        "{ready}"
    );
    assert!(!ready.contains("The adapter's scale"), "{ready}");
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version_of(s, &setup).await)],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::confirm_transfer_tests::tuple_written(s, &setup).await;
    let confirmed = s.deployment_tuple(&setup).await.unwrap().unwrap();
    assert_eq!(confirmed.tuple.adapter, None);
    assert_eq!(confirmed.tuple.base_blake3, blake3);

    // The box reads the laying back with no adapter: a base-only load.
    let (status, line) = describe(&admin_config).await;
    assert_eq!(status, Status::Done, "{line}");
    assert_eq!(models_of(&line), vec!["decoder"], "{line}");
    let laid = line["laying"]
        .as_object()
        .expect("the laying once confirmed");
    assert!(!laid.contains_key("adapter"), "{line}");
    assert_eq!(laid["tuple"], serde_json::json!(confirmed.tuple_id));
    assert_eq!(
        laid["artifact"],
        serde_json::json!(confirmed.tuple.decoder.parts[0].path)
    );
    assert_eq!(laid["devices"], serde_json::json!([0]));
    assert_eq!(laid["turn_context"], "continuous");
}

/// The lines of `logs` since `mark` that log a refused setup report.
fn refusals_logged(logs: &crate::test_log::Captured, mark: usize) -> Vec<String> {
    let bytes = logs.0.lock().unwrap();
    String::from_utf8_lossy(&bytes[mark.min(bytes.len())..])
        .lines()
        .filter(|line| line.contains("the survey's reader refused a setup report"))
        .map(str::to_owned)
        .collect()
}

/// **A refused report is logged once, at its arrival** (Spec 8.3): a box
/// enrolled against the real listener sends a report whose `format` holds
/// an ESC byte, and the console's log holds exactly one line naming the
/// setup, the stage, cause 4 and the detail with the byte written `\x1b`,
/// and no ESC byte at all. Two page views log nothing more, and a report
/// the reader reads logs nothing.
///
/// Perturbation: log at the page's read of the reports, and each view adds
/// a line.
#[tokio::test]
async fn a_refused_reports_arrival_is_logged_once_with_its_detail_escaped() {
    let logs = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let Some(rig) = rig().await else { return };
    let (_, ada) = admin(&rig.app, rig.store(), &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let config = on_box.path().join("admin-con.toml");
    let mark = logs.mark();

    let escaped = serde_json::json!({
        "format": format!("weaver-survey/1{}[2J", char::from(0x1b_u8)),
    })
    .to_string();
    sent(&config, Stage::Pairing, &escaped).await;
    let lines = refusals_logged(&logs, mark);
    assert_eq!(lines.len(), 1, "{lines:?}");
    for needle in [
        setup.as_str(),
        "pairing",
        "cause=4",
        "weaver-survey/1\\x1b[2J",
    ] {
        assert!(lines[0].contains(needle), "{needle}: {}", lines[0]);
    }
    assert!(
        !logs.0.lock().unwrap()[mark..].contains(&0x1b),
        "no ESC byte reaches the log"
    );

    for _ in 0..2 {
        let page = crate::setup_place_tests::read(&rig.app, &format!("/pair/{setup}"), &ada).await;
        assert!(page.contains("Refused for cause 4: "), "{page}");
    }
    assert_eq!(
        refusals_logged(&logs, mark).len(),
        1,
        "a page view logs nothing"
    );

    sent(
        &config,
        Stage::Pairing,
        &crate::setup_place_tests::laid_pairing_report(),
    )
    .await;
    assert_eq!(
        refusals_logged(&logs, mark).len(),
        1,
        "a report the reader reads logs nothing"
    );
}

/// **The panes a box's reports feed are served in each status, end to end**
/// (Spec 6.2): a box enrolled against the real listener sends `setup report`
/// through it, and the pages read the kept reports. Before any report the
/// pairing stage's report on the Pair page, read only, the directories as
/// mounted at the Pair page's end (the operator's second walk of
/// 2026-12-03), and the placement page's devices, each wait. A refused pairing report is drawn refused by its cause on
/// the Pair page, and the devices are refused naming it. A pairing report whose
/// machine's product holds a script element is drawn read, the value
/// escaped, and the devices are read from it. A refused report sent again
/// is drawn refused in the Pair page's directories, and Confirm holds naming it.
/// A report with its drives mounted that reads is drawn with each drive and
/// its judgments.
#[tokio::test]
async fn the_panes_are_served_in_each_status_as_the_box_reports() {
    use crate::setup_panes_tests::{pane, status};
    let Some(rig) = rig().await else { return };
    let (_, ada) = admin(&rig.app, rig.store(), &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    // A row paired before the report crossed with the pairing: its setup
    // holds none, which is the pane's waiting state.
    sqlx::query("DELETE FROM agent_setup_report WHERE setup_id = $1")
        .bind(&setup)
        .execute(&rig.store().pool)
        .await
        .unwrap();
    let config = on_box.path().join("admin-con.toml");
    let page_of = |name: &str| {
        let (app, ada, uri) = (
            rig.app.clone(),
            ada.clone(),
            if name == "pair" {
                format!("/pair/{setup}")
            } else {
                format!("/setup/{setup}/{name}")
            },
        );
        async move { crate::setup_place_tests::read(&app, &uri, &ada).await }
    };
    let mark = |class: &str, word: &str| format!(r#"<span class="status {class}">{word}</span>"#);
    let pairing = "The box's report at the pairing stage";
    let drives = "The directories as mounted";
    let devices = "The devices";

    for (page, heading) in [("pair", pairing), ("pair", drives), ("placement", devices)] {
        let shown = page_of(page).await;
        crate::surfaces::assert_inputs_drawn(&shown);
        assert_eq!(
            status(pane(&shown, heading)),
            mark("blocked", "Blocked"),
            "{page}"
        );
        assert!(crate::setup_tests::walk(&shown).is_empty(), "{page}");
    }

    // Weaver Web's own address, stated as information for the box to dial
    // (the operator's walk of 2026-11-19), its data the same table.
    let shown = page_of("pair").await;
    assert!(
        pane(&shown, pairing).contains(
            "No report has arrived at the pairing stage. A box brings its report with the pairing; this row was paired before the report crossed with it, and the appliance's setup script sends one with admin-con setup report."
        ),
        "{shown}"
    );
    let address = pane(&shown, "Weaver Web's address");
    assert!(
        address.contains("<p>This is Weaver Web's own address, for the box to dial. It is never the box's address, and nothing here is filled in.</p>"),
        "{address}"
    );
    assert!(address.contains("<tr><th>Address</th>"), "{address}");
    assert!(!shown.contains("The console's link"), "{shown}");

    let refused = r#"{"format":"weaver-survey/9"}"#;
    sent(&config, Stage::Pairing, refused).await;
    let shown = page_of("pair").await;
    crate::surfaces::assert_inputs_drawn(&shown);
    let report = pane(&shown, pairing);
    assert_eq!(status(report), mark("fail", "refused"));
    assert!(report.contains("Refused for cause 4: "), "{report}");
    assert!(!shown.contains("weaver-survey/9"), "{shown}");
    let shown = page_of("placement").await;
    crate::surfaces::assert_inputs_drawn(&shown);
    let held = pane(&shown, devices);
    assert_eq!(status(held), mark("fail", "refused"));
    assert!(
        held.contains("The report is refused for cause 4: "),
        "{held}"
    );

    let script = edited_report(crate::setup_place_tests::pairing_report(), |v| {
        v["machine"]["product"] = serde_json::json!("<script>alert(1)</script>");
    });
    sent(&config, Stage::Pairing, &script).await;
    let shown = page_of("pair").await;
    crate::surfaces::assert_inputs_drawn(&shown);
    let report = pane(&shown, pairing);
    assert_eq!(status(report), mark("ok", "read"));
    assert!(
        report.contains(
            "<tr><th>Product</th><td>&#60;script&#62;alert(1)&#60;/script&#62;</td></tr>"
        ),
        "{report}"
    );
    assert!(!shown.contains("<script>alert"), "{shown}");
    assert!(crate::setup_tests::walk(&shown).is_empty());
    let shown = page_of("placement").await;
    crate::surfaces::assert_inputs_drawn(&shown);
    let offered = pane(&shown, devices);
    assert_eq!(status(offered), mark("ok", "read"));
    assert!(
        offered.contains(r#"<span class="source">the report</span>"#),
        "{offered}"
    );

    sent(&config, Stage::Pairing, refused).await;
    let shown = page_of("pair").await;
    crate::surfaces::assert_inputs_drawn(&shown);
    let report = pane(&shown, drives);
    assert_eq!(status(report), mark("fail", "refused"));
    assert!(report.contains("Refused for cause 4: "), "{report}");
    let confirm = page_of("confirm").await;
    crate::surfaces::assert_inputs_drawn(&confirm);
    assert!(
        confirm.contains("the report is refused for cause 4"),
        "{confirm}"
    );

    sent(
        &config,
        Stage::Pairing,
        &crate::setup_place_tests::laid_pairing_report(),
    )
    .await;
    let shown = page_of("pair").await;
    crate::surfaces::assert_inputs_drawn(&shown);
    let report = pane(&shown, drives);
    assert_eq!(status(report), mark("ok", "read"));
    assert!(
        report.contains("<td class=\"mono\">weaver-state</td>"),
        "{report}"
    );
    assert!(report.contains(&mark("ok", "at least 9 GiB")), "{report}");
    assert!(
        report.contains("No model is picked, so its free space is not judged."),
        "{report}"
    );
    // No SSH key goes down: the appliance ships with SSH off (the Planner's
    // brief of 2026-11-28, part 5).
    assert!(!shown.contains("/admin/ssh-key"), "{shown}");
    assert!(crate::setup_tests::walk(&shown).is_empty());
}

/// **The reports land with the row in one transaction** (Spec 8.2, section
/// 9): a pairing whose first frame carries its `pairing` stage report
/// leaves it on the setup byte for byte once the box hears `paired`, and
/// the Pair page shows the report, not the pane that waits for one.
///
/// Perturbation: drop the reports' insert from `pairing_write_on`, and the
/// setup holds none.
#[tokio::test]
async fn the_report_lands_with_the_row_in_one_transaction() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let mut keys = box_keys("box-a");
    let pairing = "{ \"format\": \"weaver-survey/2\", \"cards\" : [1,  2], \"disks\":[{\"model\":\"\\u00e9\"}] }\n";
    keys.claim.reports = vec![crate::link::frames::PairReport {
        stage: Stage::Pairing,
        report: pairing.into(),
    }];
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = enter(&rig, &ada, &setup, &code, None).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (_, last) = the_box.await.unwrap();
    assert_eq!(last, Some(LastWord::Paired));
    let kept: Vec<(String, String)> = s
        .setup_reports(&setup)
        .await
        .unwrap()
        .into_iter()
        .map(|(stage, report, _)| (stage, report))
        .collect();
    assert_eq!(kept, [("pairing".to_owned(), pairing.to_owned())]);
    let page = page(&rig.app, &format!("/pair/{setup}"), &ada).await;
    assert!(
        !page.contains("No report has arrived at the pairing stage"),
        "{page}"
    );
}

/// **Nothing of a report is drawn before the code matches** (Spec 6.2,
/// 8.2, section 9): while two boxes wait, each with a `pairing` stage
/// report naming it, neither the start page nor the agent's Pair page,
/// which lists the waiting boxes, draws a member of either.
///
/// Perturbation: draw a waiting box's report on its row (its report's text
/// joined to the name it claims as its slot is listed), and the Pair page
/// carries its member (measured 2026-11-25).
#[tokio::test]
async fn nothing_of_a_report_is_drawn_before_the_code_matches() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let first = dial(&rig, &box_keys("box-a").claim).await;
    let second = dial(&rig, &box_keys("box-b").claim).await;
    let until = tokio::time::Instant::now() + SOON;
    while rig.listener.waiting().len() < 2 {
        assert!(tokio::time::Instant::now() < until, "both boxes wait");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    for uri in ["/pair".to_owned(), format!("/pair/{setup}")] {
        let shown = page(&rig.app, &uri, &ada).await;
        for r#box in ["box-a", "box-b"] {
            assert!(
                !shown.contains(&format!("report-of-{box}")),
                "{uri} draws {box}'s report: {shown}"
            );
        }
    }
    for uri in ["/pair".to_owned(), format!("/pair/{setup}")] {
        let pair = page(&rig.app, &uri, &ada).await;
        assert!(
            pair.contains("box-a") && pair.contains("box-b"),
            "{uri} lists both appliances: {pair}"
        );
    }
    drop((first, second));
}

/// New agent's post as its form sends it: the agent's name, the appliance
/// chosen by its handle and the code, the comparison confirmed.
async fn finalize(
    rig: &impl Enrolling,
    session: &str,
    name: &str,
    appliance: &str,
    code: &str,
) -> (StatusCode, axum::http::HeaderMap, String) {
    send_as(
        rig.app(),
        "POST",
        "/pair",
        Some(form(&[
            ("compared", "on"),
            ("name", name),
            ("appliance", appliance),
            ("code", code),
        ])),
        session,
    )
    .await
}

/// The handle of the waiting appliance claiming `box`, once it is listed.
async fn handle_of(rig: &impl Enrolling, r#box: &str) -> String {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        if let Some(w) = rig
            .listener()
            .waiting()
            .into_iter()
            .find(|w| w.r#box == r#box)
        {
            return w.handle;
        }
        assert!(tokio::time::Instant::now() < until, "{box} is listed");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn setups_named(s: &Store, name: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM agent_setup WHERE name = $1")
        .bind(name)
        .fetch_one(&s.pool)
        .await
        .unwrap()
}

/// A code that is neither `a`'s nor `b`'s.
fn neither(a: &str, b: &str) -> &'static str {
    ["0000000000", "1111111111", "2222222222"]
        .into_iter()
        .find(|c| *c != a && *c != b)
        .unwrap()
}

/// **An appliance that dialed before its agent was named is listed on New
/// agent, and pairs** (Spec 8.2; the operator's words of 2026-11-25: "The
/// operator pastes the code into Weaver Web, picks the appliance, names the
/// agent, and finalizes the pairing"): with no setup standing, the box
/// dials and waits; New agent lists it by the name it claims, a choice by
/// its handle; one post names the agent and enters its code; the exchange
/// makes the setup with the row, a virtual machine begun by the admin and
/// linked to the row as `pair`, and the box hears `paired`. The answer
/// leads to the agent's Pair page, whose way on is the declaration.
///
/// Perturbation: run the exchange as for a setup that stands (`begun`
/// false, so `begun_by` none), and the post makes no setup and pairs
/// nothing (measured 2026-11-25).
#[tokio::test]
async fn an_appliance_that_dialed_before_its_agent_was_named_is_listed_and_pairs() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let keys = box_keys("box-a");
    let dialed = dial(&rig, &keys.claim).await;
    let code = dialed.code().to_string();
    let handle = handle_of(&rig, "box-a").await;
    assert_eq!(setups_named(s, "karl").await, 0, "no setup before the post");
    let first = page(&rig.app, "/pair", &ada).await;
    assert!(
        first.contains(&format!(
            r#"<label><input type="radio" name="appliance" value="{handle}" required> <span class="mono">box-a</span>, from <span class="mono">127.0.0.1</span>, waiting 0 min "#
        )),
        "{first}"
    );
    assert!(!first.contains(&code), "the page never holds the code");
    assert!(
        first.contains(r#"<button type="submit" class="primary">Finalize the pairing</button>"#),
        "one appliance waits, the button offered: {first}"
    );
    assert!(
        crate::setup_tests::walk(&first).is_empty(),
        "{:?}",
        crate::setup_tests::walk(&first)
    );

    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, headers, body) = finalize(&rig, &ada, "karl", &handle, &code).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (heard, last) = the_box.await.unwrap();
    assert_eq!(last, Some(LastWord::Paired));
    let answer = answer_of(&heard);
    assert_eq!(
        (answer.agent.as_str(), answer.r#box.as_str()),
        ("karl", "box-a")
    );
    let location = headers[header::LOCATION].to_str().unwrap().to_owned();
    let setup = location.strip_prefix("/pair/").unwrap().to_owned();
    assert!(crate::store::identity::is_setup_id(&setup), "{location}");
    let made = s
        .setup(&setup)
        .await
        .unwrap()
        .expect("the exchange made the setup");
    assert_eq!(
        (
            made.name.as_str(),
            made.state.as_str(),
            made.virtual_machine
        ),
        ("karl", "open", true)
    );
    assert_eq!(
        made.paired,
        Some((answer.agent_id.clone(), "pair".to_owned()))
    );
    let begun_by: String =
        sqlx::query_scalar("SELECT begun_by FROM agent_setup WHERE setup_id = $1")
            .bind(&setup)
            .fetch_one(&s.pool)
            .await
            .unwrap();
    assert_eq!(begun_by, ada_id);
    assert_eq!(setups_named(s, "karl").await, 1);
    assert_eq!(rows_named(s, "karl").await, 1);
    assert_eq!(pair_audit(s, "pair").await, (1, 1, 0));
    let pairing = page(&rig.app, &location, &ada).await;
    assert!(
        pairing.contains(&format!(
            r#"<a class="btn primary" href="/setup/{setup}/models">Next: Models</a>"#
        )),
        "{pairing}"
    );
    let first = page(&rig.app, "/pair", &ada).await;
    assert!(
        !first.contains("box-a"),
        "a paired appliance waits no more: {first}"
    );
}

/// **A code that matches another waiting appliance and not the chosen one
/// is a miss, and pairs nothing** (Spec 8.2, plan A of 2026-11-25): two
/// appliances wait; a post choosing the first with the second's code is
/// refused 409, one refusal record and no setup, no row, the page drawn
/// back with the name and the choice kept and the tries left on the first;
/// both still wait, and the second's code pairs the second when it is the
/// one chosen.
///
/// Perturbation: match the code across the table (`Waiting::take`) in
/// place of the chosen connection, and the first post pairs the second
/// appliance (measured 2026-11-25).
#[tokio::test]
async fn a_code_of_another_waiting_appliance_is_a_miss_and_pairs_nothing() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let first = dial(&rig, &box_keys("box-a").claim).await;
    let second = dial(&rig, &box_keys("box-b").claim).await;
    let (a, b) = (
        handle_of(&rig, "box-a").await,
        handle_of(&rig, "box-b").await,
    );
    let code_b = second.code().to_string();

    let (status, _, body) = finalize(&rig, &ada, "karl", &a, &code_b).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("That code does not match the appliance you chose. 2 tries are left on it."),
        "{body}"
    );
    assert!(
        body.contains(r#"name="name" value="karl""#),
        "the name is kept: {body}"
    );
    assert!(
        body.contains(&format!(r#"value="{a}" required checked>"#)),
        "the choice is kept: {body}"
    );
    assert_eq!(setups_named(s, "karl").await, 0, "a miss writes no setup");
    assert_eq!(rows_named(s, "karl").await, 0);
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 1));
    assert_eq!(rig.listener.waiting().len(), 2, "both still wait");

    let the_box = tokio::spawn(the_box(second, Box::Whole));
    let (status, _, body) = finalize(&rig, &ada, "karl", &b, &code_b).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (heard, _) = the_box.await.unwrap();
    assert_eq!(answer_of(&heard).r#box, "box-b");
    drop(first);
}

/// **Three misses close the chosen connection alone** (Spec 8.2, plan A of
/// 2026-11-25): each miss says the tries left, the third says the
/// connection is closed, the box hears `code_missed`, and the other
/// appliance still waits under its handle. A post choosing the closed one
/// is answered as gone, with no record.
///
/// Perturbations: send the last try's miss as any other and keep the
/// connection, and it still waits after the third; count no miss on the
/// connection, and the third still leaves a try (each measured
/// 2026-11-25).
#[tokio::test]
async fn three_misses_close_the_chosen_connection_alone() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let mut first = dial(&rig, &box_keys("box-a").claim).await;
    let second = dial(&rig, &box_keys("box-b").claim).await;
    let (a, b) = (
        handle_of(&rig, "box-a").await,
        handle_of(&rig, "box-b").await,
    );
    let wrong = neither(&first.code().to_string(), &second.code().to_string());
    assert_eq!(crate::link::pairing::TRIES, 3, "the sentences count three");
    for said in [
        "2 tries are left on it.",
        "1 try is left on it.",
        "That code missed three times, so the appliance&#39;s connection is closed. Run the setup script again to dial anew.",
    ] {
        let (status, _, body) = finalize(&rig, &ada, "karl", &a, wrong).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(body.contains(said), "{said}: {body}");
    }
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 3));
    let heard = match tokio::time::timeout(SOON, first.next()).await.unwrap() {
        Heard::Refused(reason) => reason,
        other => panic!("the box heard no refusal: {other:?}"),
    };
    assert_eq!(heard, crate::link::frames::pair_reason::CODE_MISSED);
    let until = tokio::time::Instant::now() + SOON;
    while rig.listener.waiting().len() != 1 {
        assert!(
            tokio::time::Instant::now() < until,
            "the closed one leaves the list"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let waiting = rig.listener.waiting();
    assert_eq!(
        (waiting[0].r#box.as_str(), waiting[0].handle.as_str()),
        ("box-b", b.as_str())
    );
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, wrong).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(body.contains("is no longer waiting"), "{body}");
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 3), "gone is no record");
    assert_eq!(setups_named(s, "karl").await, 0);
    drop(second);
}

/// **Misses on one appliance leave another's tries whole** (Spec 8.2; the
/// fix round of 2026-11-25, point 5): two misses on one appliance, then the
/// other's first miss still says two tries are left, three records, both
/// still waiting.
///
/// Perturbation: count the misses in one counter shared by every waiting
/// connection, and the other's first miss closes it (measured 2026-11-25).
#[tokio::test]
async fn misses_on_one_appliance_leave_anothers_tries_whole() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let first = dial(&rig, &box_keys("box-a").claim).await;
    let second = dial(&rig, &box_keys("box-b").claim).await;
    let (a, b) = (
        handle_of(&rig, "box-a").await,
        handle_of(&rig, "box-b").await,
    );
    let wrong = neither(&first.code().to_string(), &second.code().to_string());
    for said in ["2 tries are left on it.", "1 try is left on it."] {
        let (status, _, body) = finalize(&rig, &ada, "karl", &a, wrong).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(body.contains(said), "{said}: {body}");
    }
    let (status, _, body) = finalize(&rig, &ada, "karl", &b, wrong).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("2 tries are left on it."),
        "the other's first miss: {body}"
    );
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 3));
    assert_eq!(rig.listener.waiting().len(), 2, "both still wait");
    drop((first, second));
}

/// **Every compared miss New agent learns of leaves its record** (Spec 8.2;
/// the fix round of 2026-11-25, point 1): the chosen connection compares,
/// misses, and ends as it answers, its place given back before the answer
/// is sent (`pairing::Lever::EndOnMiss`); the post still says two tries
/// are left and leaves one refusal record, writing no setup.
///
/// Perturbation: count the miss at the entry, on the table's slot, as
/// before the fix round, and the ended connection's miss is answered as
/// gone with no record (measured 2026-11-25).
#[tokio::test]
async fn a_miss_compared_as_its_connection_ends_still_leaves_its_record() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let a = handle_of(&rig, "box-a").await;
    rig.listener
        .set_pairing_lever(Some(crate::link::pairing::Lever::EndOnMiss));
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, neither(&code, &code)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("2 tries are left on it."), "{body}");
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 1), "the miss's record");
    assert_eq!(setups_named(s, "karl").await, 0);
    assert!(rig.listener.waiting().is_empty(), "the connection ended");
    drop(dialed);
}

/// **On an unknown outcome New agent draws the register's rows holding the
/// name** (Spec 8.2; the review of pull request 214, finding 8): the
/// pairing's COMMIT outlasts the read-back's bound, so whether its write
/// landed cannot be said; the page says "the rows below" and draws the
/// live row already holding the name, its agent, its box and its admin
/// fingerprint, as the old Pair page does, each as read when the page was
/// drawn, since a row this write makes may land a moment later. The commit
/// then completes on its own. With no earlier row of the name, the page
/// says the register held none when it was drawn, that the write may still
/// land, and to load New agent again before dialing anew (the Planner's
/// second round of 2026-11-26, point 1).
///
/// Perturbations: draw no rows on the unknown outcome, and the row and its
/// fingerprint are absent; say the register holds no row, as before, and
/// the empty case fails (each measured 2026-11-26).
#[tokio::test]
async fn on_an_unknown_outcome_new_agent_draws_the_registers_rows_holding_the_name() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let karl = registered(s, "box-old", "karl", &rig.authority).await;
    // The pairing's `ok` outcome holds its COMMIT for 1.5 s, past the
    // read-back's bound of 200 ms, and the server gives up on the
    // COMMIT's answer at 100 ms.
    sqlx::query(
        "CREATE FUNCTION slow_commit() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN PERFORM pg_sleep(1.5); RETURN NULL; END $$",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE CONSTRAINT TRIGGER slow_commit AFTER INSERT ON audit \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW \
         WHEN (NEW.action = 'pair' AND NEW.outcome = 'ok') \
         EXECUTE FUNCTION slow_commit()",
    )
    .execute(&s.pool)
    .await
    .unwrap();
    let dialed = dial(&rig, &box_keys("box-new").claim).await;
    let code = dialed.code().to_string();
    let a = handle_of(&rig, "box-new").await;
    let first_box = tokio::spawn(the_box(dialed, Box::Whole));
    crate::store::commit::GIVE_UP_ON_COMMIT
        .with(|g| g.set(Some(("pair", Duration::from_millis(100)))));
    crate::store::commit::READ_BACK_BOUND_FOR_TEST
        .with(|b| b.set(Some(Duration::from_millis(200))));
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, &code).await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert!(
        crate::store::commit::GIVE_UP_ON_COMMIT.with(|g| g.get().is_none()),
        "the answer was given up"
    );
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(
        body.contains("The rows below are the register&#39;s live rows holding karl as read when this page was drawn, and a row this write makes may appear a moment later"),
        "{body}"
    );
    assert!(!body.contains("register page lists"), "{body}");
    assert!(
        body.contains("<caption>The register's live rows holding karl, as read when this page was drawn; a row this write makes may appear a moment later</caption>"),
        "{body}"
    );
    assert!(
        body.contains(&format!(
            r#"<tr><td class="mono">{}</td><td class="mono">box-old</td>"#,
            karl.as_str()
        )),
        "the row, by its agent and its box: {body}"
    );
    assert!(
        body.contains(&format!(
            r#"<td class="mono">{}</td>"#,
            grouped(&"2".repeat(64))
        )),
        "the row's admin fingerprint: {body}"
    );
    let _ = tokio::time::timeout(SOON, first_box).await;
    // The commit completes on its own, its outcome standing.
    let until = tokio::time::Instant::now() + SOON;
    while pair_audit(s, "pair").await.1 != 1 {
        assert!(tokio::time::Instant::now() < until, "the commit completes");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    // **With no earlier row of the name**, the page never says nothing was
    // written: the register held none when it was drawn, and the write may
    // still land.
    let dialed = dial(&rig, &box_keys("box-two").claim).await;
    let code = dialed.code().to_string();
    let b = handle_of(&rig, "box-two").await;
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    crate::store::commit::GIVE_UP_ON_COMMIT
        .with(|g| g.set(Some(("pair", Duration::from_millis(100)))));
    crate::store::commit::READ_BACK_BOUND_FOR_TEST
        .with(|b| b.set(Some(Duration::from_millis(200))));
    let (status, _, body) = finalize(&rig, &ada, "otto", &b, &code).await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(
        body.contains("The register held no live row named otto when this page was drawn. The write may still land: load New agent again before dialing anew."),
        "{body}"
    );
    assert!(!body.contains("The register holds no live row"), "{body}");
    assert!(!body.contains("<caption>"), "no table: {body}");
    let _ = tokio::time::timeout(SOON, the_box).await;
    let until = tokio::time::Instant::now() + SOON;
    while pair_audit(s, "pair").await.1 != 2 {
        assert!(tokio::time::Instant::now() < until, "the commit completes");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// **A malformed entry on New agent is drawn back into the form** (Spec
/// 8.2; the review of pull request 214, finding 7): a refused name, no
/// appliance's handle, a code not of its alphabet and an unticked
/// comparison each answer New agent drawn again at 400, with the words,
/// the name as typed and the chosen appliance kept, and the code's field
/// empty. Each is still no miss: no record, no setup, the appliance still
/// listed with every try left. Whoever is not an admin is answered as New
/// agent's own page answers them, with no record. **Each refusal stands at
/// the top of the form, in a fail status**, the form posting to
/// `/pair#finalize` so the browser lands there, **and each is logged** with
/// its refusal and the admin who posted, the code never (the Planner's brief
/// of 2026-11-28, part 2), the code's miss after them too.
///
/// Perturbation: answer the four with bare text, as before, and the first
/// post's body is the words alone, with no form (measured 2026-11-26); draw
/// the refusal above the panes again, or post to `/pair` with no fragment,
/// and the first fails at the form's top; drop the log line, and the first
/// is not logged (each measured 2026-11-28).
#[tokio::test]
async fn a_malformed_entry_on_new_agent_is_drawn_back_into_the_form() {
    let logs = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(logs.clone())
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .finish(),
    );
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (ada_id, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, bea) = crate::admin_tests::signed_in(&rig.app, s, &mut authenticator(), "bea").await;
    let dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let a = handle_of(&rig, "box-a").await;
    let refused_name = crate::store::setup::agent_name("9karl").unwrap_err();
    let logged = |refusal: &str| {
        let text = String::from_utf8_lossy(&logs.0.lock().unwrap()).into_owned();
        text.lines()
            .filter(|line| {
                line.contains("WARN")
                    && line.contains("New agent's Finalize was refused")
                    && line.contains(&format!("refusal=\"{refusal}\""))
                    && line.contains(&format!("by={ada_id}"))
            })
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    for (name, appliance, typed, compared, words, kept) in [
        ("9karl", a.as_str(), code.as_str(), "on", refused_name, true),
        (
            "karl",
            "not-a-handle",
            code.as_str(),
            "on",
            "choose the appliance from the appliances awaiting final initialization",
            false,
        ),
        (
            "karl",
            a.as_str(),
            "abc",
            "on",
            "the code is ten characters of 0-9 and A-Z without I, L, O and U, as the appliance&#39;s console shows it: check it and type it again",
            true,
        ),
        (
            "karl",
            a.as_str(),
            code.as_str(),
            "",
            "Compare Weaver Web&#39;s fingerprint with the one the appliance shows, and tick the box.",
            true,
        ),
    ] {
        let mut fields = vec![("name", name), ("appliance", appliance), ("code", typed)];
        if !compared.is_empty() {
            fields.push(("compared", compared));
        }
        let (status, _, body) = send_as(&rig.app, "POST", "/pair", Some(form(&fields)), &ada).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{words}: {body}");
        assert!(body.contains("<h1>New agent</h1>"), "{words}: {body}");
        assert!(
            body.contains(&format!(
                "<form method=\"post\" action=\"/pair#finalize\" id=\"finalize\" class=\"stack\">\n<p class=\"note\" role=\"alert\"><span class=\"status fail\">fail</span> {words}</p>"
            )),
            "{words}: at the top of the form: {body}"
        );
        assert_eq!(body.matches(r#"role="alert""#).count(), 1, "{words}");
        assert!(
            body.contains(&format!(r#"name="name" value="{name}""#)),
            "{words}: the name kept: {body}"
        );
        assert_eq!(
            body.contains(&format!(r#"value="{a}" required checked>"#)),
            kept,
            "{words}: the choice kept where it was a handle: {body}"
        );
        assert!(
            body.contains(r#"<input type="text" name="code" autocomplete="off""#),
            "{words}: the code's field empty: {body}"
        );
        assert!(!body.contains(&code), "{words}: the code never drawn back");
    }
    let (status, _, body) = send_as(
        &rig.app,
        "POST",
        "/pair",
        Some(form(&[
            ("name", "9karl"),
            ("appliance", &a),
            ("code", &code),
        ])),
        &bea,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(
        crate::setup_refusal_tests::refusal_of(&body),
        crate::surfaces::admin::NOT_AN_ADMIN
    );
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 0), "no record of any");
    assert_eq!(setups_named(s, "karl").await, 0);
    assert_eq!(rig.listener.waiting().len(), 1, "the appliance still waits");
    // No probe counted a miss: the next miss leaves two tries.
    let wrong = neither(&code, &code);
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, wrong).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("2 tries are left on it."), "{body}");
    for refusal in [
        "malformed name",
        "no appliance",
        "malformed code",
        "not compared",
        "code missed",
    ] {
        let lines = logged(refusal);
        assert_eq!(lines.len(), 1, "{refusal}: {lines:?}");
        assert!(!lines[0].contains(&code), "the code is never logged");
    }
    assert!(logged("malformed name")[0].contains(r#"name="9karl""#));
    drop(dialed);
}

/// **An appliance whose wait ended leaves the list before its close**
/// (Spec 8.2; the review of pull request 214, finding 4): the close to a
/// box that stopped reading may wait the write bound twice, held here by
/// `pairing::Lever::HoldClose`; a post choosing the appliance while the
/// close is held answers at once that its wait ended, with no record, and
/// the list no longer shows it. The box hears `expired` once the close goes
/// on.
///
/// Perturbation: give the place back at the return, after the close, and
/// the post finds the appliance still listed, its probe unread, and
/// answers 503 "did not answer in time" past the probe's bound.
#[tokio::test]
async fn an_appliance_whose_wait_ended_leaves_the_list_before_its_close() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    rig.listener
        .set_pairing_bounds(crate::link::pairing::Bounds {
            life: Duration::from_secs(2),
            ..crate::link::pairing::Bounds::default()
        });
    rig.listener
        .set_pairing_lever(Some(crate::link::pairing::Lever::HoldClose));
    let mut dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let handle = handle_of(&rig, "box-a").await;
    let until = tokio::time::Instant::now() + SOON;
    while !rig.listener.wait_ended(&handle) {
        assert!(tokio::time::Instant::now() < until, "the wait ends");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, _, body) = finalize(&rig, &ada, "karl", &handle, &code).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("The appliance&#39;s wait ended. Run the setup script again to dial anew."),
        "{body}"
    );
    assert!(rig.listener.waiting().is_empty(), "no longer listed");
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 0), "no record");
    assert_eq!(setups_named(s, "karl").await, 0);
    rig.listener.release_pairing_close();
    let heard = tokio::time::timeout(SOON, dialed.next()).await.unwrap();
    assert!(matches!(heard, Heard::Expired), "{heard:?}");
}

/// **A connection its last miss closes leaves the list before its close**
/// (Spec 8.2; the review of pull request 214, as the Planner found it
/// beside finding 4): the third miss is answered closed, and while the close
/// is held (`pairing::Lever::HoldClose`) a post choosing the same appliance
/// answers at once that it is no longer waiting, with no record. The box
/// hears `code_missed` once the close goes on.
///
/// Perturbation: give the place back at the return, after the close, and
/// the post finds the appliance still listed, its probe unread, and
/// answers 503 "did not answer in time" past the probe's bound.
#[tokio::test]
async fn a_connection_its_last_miss_closes_leaves_the_list_before_its_close() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    rig.listener
        .set_pairing_lever(Some(crate::link::pairing::Lever::HoldClose));
    let mut dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let a = handle_of(&rig, "box-a").await;
    let wrong = neither(&code, &code);
    for _ in 0..crate::link::pairing::TRIES {
        let (status, _, body) = finalize(&rig, &ada, "karl", &a, wrong).await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
    }
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, &code).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(
        body.contains("The appliance you chose is no longer waiting. Refresh the list."),
        "{body}"
    );
    assert!(rig.listener.waiting().is_empty(), "no longer listed");
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 3), "the misses alone");
    assert_eq!(setups_named(s, "karl").await, 0);
    rig.listener.release_pairing_close();
    let heard = match tokio::time::timeout(SOON, dialed.next()).await.unwrap() {
        Heard::Refused(reason) => reason,
        other => panic!("the box heard no refusal: {other:?}"),
    };
    assert_eq!(heard, crate::link::frames::pair_reason::CODE_MISSED);
}

/// **A chosen appliance that does not answer is said so, and never called
/// gone** (Spec 8.2; the fix round of 2026-11-25, point 2): the chosen
/// connection reads the probe and answers none (`pairing::Lever::Silent`),
/// so the entry's bound passes; the post answers 503 "The appliance you
/// chose did not answer in time. Enter the code again.", the name and the
/// choice kept, with no record, the appliance still listed; its code then
/// pairs it.
///
/// Perturbation: answer a silent appliance as gone, and the post says "no
/// longer waiting" while the list still shows it (measured 2026-11-25).
#[tokio::test]
async fn a_chosen_appliance_that_does_not_answer_is_said_so_and_never_called_gone() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let a = handle_of(&rig, "box-a").await;
    rig.listener
        .set_pairing_lever(Some(crate::link::pairing::Lever::Silent));
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, &code).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(
        body.contains("The appliance you chose did not answer in time. Enter the code again."),
        "{body}"
    );
    assert!(!body.contains("no longer waiting"), "{body}");
    assert!(
        body.contains(r#"name="name" value="karl""#),
        "the name kept: {body}"
    );
    assert!(
        body.contains(&format!(r#"value="{a}" required checked>"#)),
        "the choice kept: {body}"
    );
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 0), "no record");
    assert_eq!(setups_named(s, "karl").await, 0);
    assert_eq!(rig.listener.waiting().len(), 1, "still listed");
    rig.listener.set_pairing_lever(None);
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = finalize(&rig, &ada, "karl", &a, &code).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (_, last) = the_box.await.unwrap();
    assert_eq!(last, Some(LastWord::Paired));
}

/// **New agent's entry dropped once its code matched still pairs, and makes
/// its setup** (Spec 8.2, 2.13): the comparison, the match, the first
/// record, the exchange and the outcome run in one task a dropped request
/// cannot cut. The request is dropped while its first record is held, and
/// the box still hears `paired`, one row and one setup standing for the
/// name, the setup linked to the row as `pair`.
///
/// Perturbation: run `continue_finalize` in the request's own future, and
/// the dropped request takes the box's connection with it (measured
/// 2026-11-25).
#[tokio::test]
async fn new_agents_entry_dropped_once_matched_still_pairs_and_makes_its_setup() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (person, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let handle = handle_of(&rig, "box-a").await;
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (read, release) = crate::admin_tests::hold(&crate::surfaces::admin::READ_HOLD, &person);
    let entry = {
        let (app, session) = (rig.app.clone(), ada.clone());
        tokio::spawn(async move {
            send_as(
                &app,
                "POST",
                "/pair",
                Some(form(&[
                    ("compared", "on"),
                    ("name", "karl"),
                    ("appliance", &handle),
                    ("code", &code),
                ])),
                &session,
            )
            .await
        })
    };
    tokio::time::timeout(SOON, read.notified())
        .await
        .expect("the entry matched and reached its first record");
    entry.abort();
    assert!(entry.await.unwrap_err().is_cancelled());
    release.notify_one();
    let (heard, last) = tokio::time::timeout(SOON, the_box).await.unwrap().unwrap();
    assert!(matches!(heard, Heard::Answer(_)), "{heard:?}");
    assert!(matches!(last, Some(LastWord::Paired)), "{last:?}");
    assert_eq!(rows_named(s, "karl").await, 1);
    assert_eq!(setups_named(s, "karl").await, 1);
    // The link itself: the setup of the name names the row of the name, as
    // `pair`.
    let agent: String = sqlx::query_scalar("SELECT agent_id::text FROM agent WHERE name = 'karl'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let setup: String = sqlx::query_scalar("SELECT setup_id FROM agent_setup WHERE name = 'karl'")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    let linked = s.setup(&setup).await.unwrap().unwrap();
    assert_eq!(linked.paired, Some((agent, "pair".to_owned())));
}

/// **A name an open setup holds is refused before any code is compared**
/// (Spec 8.2): one refusal record naming the setup the post would make,
/// 409 with the store's sentence, the page drawn back; the appliance still
/// waits with no miss counted on it, and its code then pairs it under
/// another name.
///
/// Perturbation: drop the name's check before the comparison, and the code
/// is spent on an exchange the store's insert refuses, the appliance's
/// connection closed (measured 2026-11-25).
#[tokio::test]
async fn a_name_an_open_setup_holds_is_refused_before_any_code_is_compared() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, held) = begin(rig.store(), &ada, "karl").await;
    held.unwrap();
    let dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let handle = handle_of(&rig, "box-a").await;
    let (status, _, body) = finalize(&rig, &ada, "karl", &handle, &code).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("an open setup holds the name karl"), "{body}");
    // **A holder never paired is pointed to its own Pair page**, listed
    // below the form (the review of pull request 214, findings 5 and 6).
    assert!(
        body.contains("its appliance is not paired, so choose another name, or pair it on its own Pair page, listed below"),
        "{body}"
    );
    assert!(body.contains("<h2>Setups not yet paired</h2>"), "{body}");
    assert!(body.contains("<h1>New agent</h1>"), "{body}");
    assert_eq!(pair_audit(s, "pair").await, (0, 0, 1));
    assert_eq!(setups_named(s, "karl").await, 1);
    assert_eq!(rig.listener.waiting().len(), 1, "the appliance still waits");
    let the_box = tokio::spawn(the_box(dialed, Box::Whole));
    let (status, _, body) = finalize(&rig, &ada, "otto", &handle, &code).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (_, last) = the_box.await.unwrap();
    assert_eq!(last, Some(LastWord::Paired));
    // A paired holder keeps the sentence that continues from the Agents list.
    let dialed = dial(&rig, &box_keys("box-b").claim).await;
    let code = dialed.code().to_string();
    let handle = handle_of(&rig, "box-b").await;
    let (status, _, body) = finalize(&rig, &ada, "otto", &handle, &code).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("so choose another name, or continue that agent from the Agents list</p>"),
        "{body}"
    );
    assert!(!body.contains("its appliance is not paired"), "{body}");
    drop(dialed);
}

/// **A chosen appliance whose wait ended is said so, apart from one gone**
/// (Spec 8.2; the brief of 2026-11-25, point 4): an appliance listed, its
/// ten minutes then passed, the post choosing it answers "The appliance's
/// wait ended." with no record and no setup; a handle that was never listed
/// answers "The appliance you chose is no longer waiting. Refresh the
/// list."
///
/// Perturbation: keep no handle when a wait ends, and the ended wait is
/// answered as gone (measured 2026-11-25).
#[tokio::test]
async fn a_chosen_appliance_whose_wait_ended_is_said_so_apart_from_one_gone() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    rig.listener
        .set_pairing_bounds(crate::link::pairing::Bounds {
            life: Duration::from_secs(2),
            ..crate::link::pairing::Bounds::default()
        });
    let mut dialed = dial(&rig, &box_keys("box-a").claim).await;
    let code = dialed.code().to_string();
    let handle = handle_of(&rig, "box-a").await;
    let heard = tokio::time::timeout(SOON, dialed.next()).await.unwrap();
    assert!(matches!(heard, Heard::Expired), "{heard:?}");
    let until = tokio::time::Instant::now() + SOON;
    while !rig.listener.waiting().is_empty() {
        assert!(tokio::time::Instant::now() < until, "the wait ends");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (status, _, body) = finalize(&rig, &ada, "karl", &handle, &code).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("The appliance&#39;s wait ended. Run the setup script again to dial anew."),
        "{body}"
    );
    let (status, _, body) = finalize(&rig, &ada, "karl", "0123456789abcdef", &code).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(
        body.contains("The appliance you chose is no longer waiting. Refresh the list."),
        "{body}"
    );
    assert_eq!(
        pair_audit(s, "pair").await,
        (0, 0, 0),
        "no record of either"
    );
    assert_eq!(setups_named(s, "karl").await, 0);
}

/// `report` with standard error kept: the status, the outcome line and
/// what the command said before it.
async fn report_said(
    config: &std::path::Path,
    stage: Stage,
    text: &[u8],
) -> (Status, serde_json::Value, String) {
    let mut p = captured();
    let status = box_commands::setup_report(&mut p, config, stage, text).await;
    let (line, err) = outcome_of(p);
    (status, line, err)
}

/// **A laid report lands beside the live link once Confirm stands, and each
/// one is kept** (Spec 8.3; act 2, the laid stage): against the real
/// listener with the box's own `setup report --stage laid`, a laid report
/// for an open setup is refused `not_confirmed`, its reason said, and
/// nothing kept; once confirmed, a laid report and a refused one beside the
/// standing admin connection are each `accepted` and leave it standing,
/// while a pairing report beside it is still refused `already_connected`
/// and, without it, `setup_closed`; both are kept in the order they arrived,
/// and the refused one sent again, as a box does after an answer it did not
/// hear, is `accepted` and kept once; at 64 kept the next is refused
/// `report_refused`, naming the bound, and nothing is written; the table
/// refuses a change, a removal and a report of an open setup.
///
/// Perturbations (measured 2026-12-12): take the laid report through the
/// claim, and the one beside the standing connection is refused
/// `already_connected`; drop the store's `not_confirmed`, and the report on
/// the open setup is refused `store_unavailable`, the table's trigger
/// refusing it behind the store; drop the store's bound, and the 65th is
/// refused `store_unavailable`, the table's CHECK refusing it.
#[tokio::test]
async fn a_laid_report_lands_beside_the_live_link_once_confirmed_and_each_is_kept() {
    let Some(rig) = rig().await else { return };
    let s = rig.store();
    let (_, ada) = admin(&rig.app, s, &mut authenticator(), "ada").await;
    let (_, _, setup) = begin(rig.store(), &ada, "karl").await;
    let setup = setup.unwrap();
    let on_box = crate::test_dir::tempdir().unwrap();
    let answer = enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let id: AgentId = answer.agent_id.parse().unwrap();
    let admin_config = on_box.path().join("admin-con.toml");
    let tuple = "dt-0123456789abcdef";
    let laid = crate::laid_report_tests::laid_report_of(tuple, "laid", Some(0));
    let refused = crate::laid_report_tests::laid_report_of(tuple, "refused", Some(1));

    let (status, line, err) = report_said(&admin_config, Stage::Laid, laid.as_bytes()).await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "not_confirmed", "{line}");
    assert!(
        err.contains("the agent is laid once Confirm stands in Weaver Web"),
        "{err}"
    );
    assert!(s.laid_reports(&setup).await.unwrap().is_empty());

    confirmed_at_the_schema(s, &setup).await;
    let Connect::Admitted(standing) = link_of(&admin_config).connect(hello(Plane::Admin)).await
    else {
        panic!("the admin connection is admitted");
    };
    sent(&admin_config, Stage::Laid, &laid).await;
    sent(&admin_config, Stage::Laid, &refused).await;
    sent(&admin_config, Stage::Laid, &refused).await;
    assert_eq!(
        s.laid_reports(&setup).await.unwrap().len(),
        2,
        "a retry of the latest is kept once"
    );
    let row = s.agent(&id).await.unwrap().unwrap();
    assert!(
        row.admin.connected,
        "the standing connection stands beside the laid reports"
    );
    let (status, line) = report(&admin_config, Stage::Pairing, b"{}").await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "already_connected", "{line}");
    standing.close().await;
    let (status, line) = report(&admin_config, Stage::Pairing, b"{}").await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "setup_closed", "{line}");

    let kept = s.laid_reports(&setup).await.unwrap();
    let read: Vec<(i32, crate::laid_report::Outcome)> = kept
        .iter()
        .map(|k| (k.seq, k.read.as_ref().unwrap().outcome))
        .collect();
    assert_eq!(
        read,
        [
            (1, crate::laid_report::Outcome::Laid),
            (2, crate::laid_report::Outcome::Refused)
        ]
    );
    assert_eq!(
        crate::laid_report::standing(&kept, tuple).map(|k| k.seq),
        Some(1),
        "the later refusal is shown beside the laying, never in its place"
    );

    for _ in 2..crate::link::frames::LAID_BOUND {
        crate::laid_report_tests::laid(s, &setup).await;
    }
    assert_eq!(s.laid_reports(&setup).await.unwrap().len(), 64);
    let (status, line, err) = report_said(&admin_config, Stage::Laid, refused.as_bytes()).await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "report_refused", "{line}");
    assert!(err.contains("at most 64 laid reports"), "{err}");
    assert_eq!(s.laid_reports(&setup).await.unwrap().len(), 64);

    for sql in [
        "UPDATE agent_setup_laid SET report = '{}'",
        "DELETE FROM agent_setup_laid",
        "TRUNCATE agent_setup_laid",
    ] {
        let refused = sqlx::query(sql).execute(&s.pool).await.expect_err(sql);
        assert!(
            refused.to_string().contains("append-only"),
            "{sql}: {refused}"
        );
    }
    let (_, _, open) = begin(rig.store(), &ada, "otto").await;
    let refused = sqlx::query(
        "INSERT INTO agent_setup_laid (setup_id, seq, report, arrived_at) VALUES ($1, 1, '{}', now())",
    )
    .bind(open.unwrap())
    .execute(&s.pool)
    .await
    .expect_err("a laid report of an open setup");
    assert!(refused.to_string().contains("follows Confirm"), "{refused}");
}

/// **After a refused laid report, describe offers the laying again, and a
/// later laid report stands** (Spec 6.2, 8.3; the Planner's note of
/// 2026-12-12 on act 2, the refused report): end to end, a box enrolled
/// against the real listener, its setup confirmed through its pages. Before
/// any report, Confirm's pane draws the Laid step waiting, re-fetched while
/// it waits, and Check the model is held, its post refused 409; the box's
/// describe offers the laying. A `refused` report of the tuple is kept, the
/// pane says it is not laid and the check stays held, and describe still
/// offers the laying, so the setup script's next run asks for it again. A
/// later `laid` report then stands: the pane draws it laid, the refused one
/// beside it, the check no longer waits on the laying and the fragment
/// stops re-fetching, and describe still offers the laying. A report of
/// another tuple and an unread one are each shown as what they are and
/// change nothing that stands. At 63 kept, the last place is kept for a
/// report that stands: a refused one is refused `report_refused`, a laid one
/// of the tuple lands 64th, and the next is refused.
///
/// Perturbations (measured 2026-12-12): withdraw the laying from describe
/// once a refused report is kept, and the box reads no laying; let any
/// report of the tuple stand, and the check is offered after the refused
/// one; keep no last place, and the 64th, refused, is `accepted`.
#[tokio::test]
async fn after_a_refused_laid_report_describe_offers_the_laying_and_a_later_laid_one_stands() {
    let cache = crate::test_dir::tempdir().unwrap();
    let (_fake, base) = crate::setup_models_tests::fake().await;
    let Some(rig) = crate::setup_tests::rig_full_with(
        None,
        Some(cache.path().to_path_buf()),
        &base,
        Arc::new(crate::box_report::Kept),
    )
    .await
    else {
        return;
    };
    let s = rig.store();
    let _identities = crate::hugging_face::base_identity::BaseIdentities::start(
        s.clone(),
        rig.puller.cache().cloned(),
        rig.puller.verified(),
    );
    let (ada, setup) = crate::setup_models_tests::setup_unpaired_of(&rig, "karl").await;
    let on_box = crate::test_dir::tempdir().unwrap();
    enrolled_on_box(&rig, &ada, &setup, on_box.path(), "box-a", None).await;
    let admin_config = on_box.path().join("admin-con.toml");
    sent(
        &admin_config,
        Stage::Pairing,
        &crate::setup_place_tests::laid_pairing_report(),
    )
    .await;
    crate::setup_place_tests::decoder_picked(&rig, &ada, &setup, &version_of(s, &setup).await)
        .await;
    let pull = crate::setup_models_tests::pull_of(s, &setup, "decoder").await;
    assert_eq!(crate::setup_models_tests::ended(s, &pull).await, "verified");
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "placement",
        &[
            ("version", &version_of(s, &setup).await),
            ("context_length", "4096"),
            ("turn_context", "continuous"),
            ("device", "0"),
        ],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::setup_place_tests::identity_kept(s).await;
    let (status, body, _) = crate::setup_place_tests::post(
        &rig,
        &ada,
        &setup,
        "confirm",
        &[("version", &version_of(s, &setup).await)],
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    crate::confirm_transfer_tests::tuple_written(s, &setup).await;
    let confirmed = s.deployment_tuple(&setup).await.unwrap().unwrap();
    assert!(
        confirmed.laid_follows,
        "a tuple written from 0071 is followed by its laying"
    );
    let tuple = confirmed.tuple_id;
    let confirm = format!("/setup/{setup}/confirm");
    let action = format!(r#"action="/setup/{setup}/confirm/check""#);
    let waits = "Check the model waits on the laying";
    let fragment = || async {
        let (status, _, body) = crate::admin_tests::send_as(
            &rig.app,
            "GET",
            &format!("/setup/{setup}/confirm/check"),
            None,
            &ada,
        )
        .await;
        (status, body)
    };
    let laying_offered = || async {
        let (status, line) = describe(&admin_config).await;
        assert_eq!(status, Status::Done, "{line}");
        assert_eq!(line["laying"]["tuple"], serde_json::json!(tuple), "{line}");
    };

    // No report yet: waiting, the check held, the fragment re-fetched.
    let page = crate::setup_place_tests::read(&rig.app, &confirm, &ada).await;
    assert!(page.contains("<h3>Laid</h3>"), "{page}");
    assert!(
        page.contains(r#"<span class="status hold">waiting</span>"#),
        "{page}"
    );
    assert!(page.contains(waits), "{page}");
    assert!(!page.contains(&action), "{page}");
    assert!(
        page.contains(&format!(
            r#"hx-get="/setup/{setup}/confirm/check" hx-trigger="every 15s""#
        )),
        "{page}"
    );
    let (status, body, _) =
        crate::setup_place_tests::post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains(waits), "{body}");
    assert_eq!(
        fragment().await.0,
        StatusCode::OK,
        "re-fetched while it waits"
    );
    laying_offered().await;

    // A refused report: kept, not laid, the check held, the laying offered.
    sent(
        &admin_config,
        Stage::Laid,
        &crate::laid_report_tests::laid_report_of(&tuple, "refused", Some(1)),
    )
    .await;
    let page = crate::setup_place_tests::read(&rig.app, &confirm, &ada).await;
    assert!(
        page.contains(r#"<span class="status fail">not laid</span>"#),
        "{page}"
    );
    assert!(
        page.contains(r#"<span class="status fail">refused</span>"#),
        "{page}"
    );
    assert!(page.contains(waits), "{page}");
    assert!(!page.contains(&action), "{page}");
    let (status, body, _) =
        crate::setup_place_tests::post(&rig, &ada, &setup, "confirm/check", &[]).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    laying_offered().await;

    // A later laid report stands, the refused one beside it.
    sent(
        &admin_config,
        Stage::Laid,
        &crate::laid_report_tests::laid_report_of(&tuple, "laid", Some(0)),
    )
    .await;
    // Another tuple's report and an unread one change nothing that stands.
    sent(
        &admin_config,
        Stage::Laid,
        &crate::laid_report_tests::laid_report_of("dt-fedcba9876543210", "refused", Some(1)),
    )
    .await;
    sent(&admin_config, Stage::Laid, "{}").await;
    let page = crate::setup_place_tests::read(&rig.app, &confirm, &ada).await;
    assert!(
        page.contains(
            r#"<span class="status ok">laid</span> The appliance's setup script laid the agent from this tuple, under <span class="mono">/mnt/weaver/state</span>"#
        ),
        "{page}"
    );
    let rows = page.split("<h3>Check the model</h3>").next().unwrap();
    // The latest first: each row found after the one before it.
    let mut at = 0;
    for row in [
        "unread</span> refused by weaver-laid/1's cause 4",
        "another tuple's",
        r#"<span class="status ok">laid</span></td>"#,
        r#"<span class="status fail">refused</span></td>"#,
    ] {
        at += rows[at..]
            .find(row)
            .unwrap_or_else(|| panic!("{row} after {at}: {rows}"));
    }
    assert!(!page.contains(waits), "{page}");
    assert_eq!(
        fragment().await.0.as_u16(),
        286,
        "the fragment stops re-fetching once the laying stands"
    );
    laying_offered().await;

    // The last place is kept for a report that stands.
    let refused = crate::laid_report_tests::laid_report_of(&tuple, "refused", Some(1));
    while s.laid_reports(&setup).await.unwrap().len() < 63 {
        let seq = s.laid_reports(&setup).await.unwrap().len() + 1;
        sqlx::query(
            "INSERT INTO agent_setup_laid (setup_id, seq, report, arrived_at) \
             VALUES ($1, $2, $3, now())",
        )
        .bind(&setup)
        .bind(i32::try_from(seq).unwrap())
        .bind(&refused)
        .execute(&s.pool)
        .await
        .unwrap();
    }
    let other = crate::laid_report_tests::laid_report_of(&tuple, "refused", Some(2));
    let (status, line) = report(&admin_config, Stage::Laid, other.as_bytes()).await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "report_refused", "{line}");
    let laid = crate::laid_report_tests::laid_report_of(&tuple, "laid", Some(0));
    sent(&admin_config, Stage::Laid, &laid).await;
    assert_eq!(s.laid_reports(&setup).await.unwrap().len(), 64);
    let (status, line) = report(&admin_config, Stage::Laid, other.as_bytes()).await;
    assert_eq!(status, Status::Refused, "{line}");
    assert_eq!(line["reason"], "report_refused", "{line}");
}
