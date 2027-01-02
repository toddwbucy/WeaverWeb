//! conforms: web-gate-con-is-enrolled-at-the-loops-install
//! conforms: web-every-enrollment-of-one-agent-is-serialized
//!
//! **Gate-con at the loop's install, at the server** (Spec 7.4, 2.12, 2.13;
//! the loop's carry, child 5): the two enrollment asks are the installing
//! person's, carried by `install-loop` and sent only where the connection's
//! ceiling and its `gate` capability carry them; their answers are checked
//! at the door; the console asks them only after an install answered
//! `loop_installed` and only where the row's gate reads `none`; and the
//! gate moves from `none` to `live` once, before the certificate leaves.
//! Fake admin-cons drive a real listener, as `link::tests` does; the whole
//! path through admin-con and its service is `admin_con_tests`'.
//!
//! **One enrollment of an agent at a time** (Spec 8.2; issue #522): two
//! installs of one agent asked at once, against a fake that keeps one
//! request as the box does ([`OneRequest`]), send one `gate_request`
//! between them; one that does not get the agent's lock within its wait
//! asks nothing and says so; and two agents never wait for each other.
//!
//! Every perturbation below names its guard, and the child that landed it
//! showed the test failing with the guard removed, per Spec section 9.

use super::frames::{FromClient, Plane, Principal, Refusal, ToClient, VerbFault, VerbOutcome};
use super::gate_enrollment::{
    AFTER_NEXT_DROP, Console, EnrollmentLock, Gate, NEXT_LOCK_WAIT, Step,
};
use super::key_config::{AdoptRefused, Adopting, AnswerFile};
use super::listener::{Act, LoopInstall, VerbError};
use super::register::{CredentialState, Enrolling, GateNotEnrolled};
use super::tests::{
    Fake, Lab, Registered, SOON, lab_config, nothing_sent, person_as, saved_install, show_answer,
};
use crate::store::AgentId;
use crate::store::audit::{PersonMethod, Principal as AuditPrincipal, Target};
use crate::surfaces::cycle_loops::{GATE_ANOTHER_ENROLLING, gate_said};
use futures::FutureExt;
use serde_json::json;
use std::time::Duration;

/// The twelve lines of the operator contract's version 3.
const TWELVE: [&str; 12] = [
    "show",
    "validate",
    "load",
    "unload",
    "stop",
    "save-point",
    "restore",
    "force-unload",
    "install-loop",
    "read-loop",
    "gate-request",
    "gate-adopt",
];

/// **The row's gate as an appliance's pairing leaves it**: not enrolled,
/// no fingerprint and no authority (migration `0033`).
async fn gate_none(lab: &Lab, agent: &AgentId) {
    sqlx::query(
        "UPDATE agent SET gate_state = 'none', gate_fingerprint = NULL, gate_authority = NULL \
         WHERE agent_id = $1",
    )
    .bind(agent.as_str())
    .execute(&lab.store.pool)
    .await
    .unwrap();
}

/// admin-con with `ceiling`, stating `close_show` and `capabilities`,
/// admitted: its admission's `show` answered and landed, the replay caught
/// up.
async fn admitted(lab: &Lab, agent: &Registered, ceiling: &[&str], capabilities: &[&str]) -> Fake {
    let mut fake = lab.connect(&agent.admin).await;
    fake.feeds(&agent.name);
    let mut stated = vec!["close_show".to_owned(), "feed".to_owned()];
    stated.extend(capabilities.iter().map(|c| (*c).to_owned()));
    fake.send(FromClient::Hello {
        agent: agent.name.clone(),
        plane: Plane::Admin,
        ceiling: Some(ceiling.iter().map(|v| (*v).to_owned()).collect()),
        door: Some(false),
        capabilities: Some(stated),
        no_transfer: None,
        uid: None,
    })
    .await;
    match fake.recv().await {
        Some(ToClient::HelloAnswer { .. }) => {}
        other => panic!("expected the hello answer, got {other:?}"),
    }
    let id = match fake.recv().await {
        Some(ToClient::Verb { id, verb, .. }) if verb == "show" => id,
        other => panic!("expected the server's show, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(show_answer(&agent.name, "idle", None)),
        error: None,
    })
    .await;
    assert!(matches!(fake.recv().await, Some(ToClient::Landed { id: landed }) if landed == id));
    lab.wait_for(&agent.id, "connected", |a| a.admin.connected)
        .await;
    fake
}

/// **An install and the fake's drive, ended within `SOON`**, so an
/// enrollment that asks what the drive does not answer fails, not hangs.
async fn in_time<T>(both: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(SOON, both)
        .await
        .expect("the install and its enrollment ended in time")
}

/// admin's answer to `verb` on `agent`, exiting `exit_code` with `answer`.
fn answered(verb: &str, agent: &str, exit_code: i32, answer: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: agent.into(),
        exit_code: Some(exit_code),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

/// A wire file's install, and its digest and size.
async fn install(lab: &Lab, agent: &AgentId, person: &str) -> (LoopInstall, String, usize) {
    let bytes = b"loop = compose()\n";
    let install = saved_install(&lab.store, agent, person, bytes).await;
    let sha = install.sha256().to_owned();
    (install, sha, bytes.len())
}

/// **A box's gate-con key and request**, made by this repository's own
/// `request` in `dir`: the key file, the file holding the request line as
/// the box keeps it, and the request's PEM.
fn box_request(dir: &std::path::Path) -> (std::path::PathBuf, std::path::PathBuf, String) {
    let key = dir.join("gate-con.key");
    // SAFETY: getegid takes nothing and cannot fail.
    let pem = super::key_config::request(&key, unsafe { libc::getegid() }).unwrap();
    let line = dir.join("gate-con.key.request");
    std::fs::write(
        &line,
        format!("{}\n", json!({"event": "request", "request": pem})),
    )
    .unwrap();
    (key, line, pem)
}

/// One audit record of an enrollment's act, as the tests read it:
/// `(action, person, answers, outcome, refusal)`.
type Record = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Every audit record of the enrollment's lines and write on the agent,
/// oldest first.
async fn gate_records(lab: &Lab, agent: &AgentId) -> Vec<Record> {
    sqlx::query_as(
        "SELECT action, person_id, answers, outcome, refusal FROM audit WHERE target_id = $1 \
         AND action IN ('gate-request', 'gate-adopt', 'enroll-gate') ORDER BY at, audit_id",
    )
    .bind(agent.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap()
}

/// The next frame, which must be an install, and its ask's id.
async fn next_install(fake: &mut Fake) -> u64 {
    match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("a frame")
    {
        Some(ToClient::InstallLoop { id, .. }) => id,
        other => panic!("expected the install, got {other:?}"),
    }
}

/// The next frame, which must be a `gate_request` for `person`, and its
/// ask's id.
async fn next_request(fake: &mut Fake, person: &str) -> u64 {
    match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("a frame")
    {
        Some(ToClient::GateRequest { id, principal }) => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: person.to_owned()
                },
                "the installing person's ask"
            );
            id
        }
        other => panic!("expected the gate request, got {other:?}"),
    }
}

/// **The two enrollment asks are carried by `install-loop` and sent only
/// where the ceiling carries them** (Spec 7.4,
/// 2.13): an observer's `gate_request` is refused as not granted, naming
/// `install-loop`; an operator's on a connection whose ceiling is the ten,
/// outside the ceiling; each is one record
/// of the line asked, naming its reason. An operator's on a connection
/// carrying both is sent, framed with the person's principal, though no
/// role names `gate-request`.
///
/// Perturbations: let the grant an enrollment's line needs be the line
/// itself, and the operator's ask is refused as not granted; drop the
/// ceiling's check, and the second connection is sent the ask.
#[tokio::test]
async fn the_enrollment_asks_are_carried_by_install_loop_and_sent_only_where_the_ceiling_has_them()
{
    let Some(lab) = Lab::open().await else { return };
    let ask = |agent: AgentId, role: &'static str| {
        let (listener, store) = (lab.listener.clone(), lab.store.clone());
        async move {
            let person = person_as(&store, &agent, Some(role)).await;
            let admission = listener.admit_ask(&person.person_id).unwrap();
            let asked = listener
                .ask_as_person(admission, &person, &agent, Act::GateRequest)
                .await
                .map(|enqueued| enqueued.first);
            (person, asked)
        }
    };

    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    let (_, refused) = ask(ada.id.clone(), "observer").await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "install-loop"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;
    let (operator, sent) = ask(ada.id.clone(), "operator").await;
    assert!(sent.is_ok(), "{sent:?}");
    let id = next_request(&mut fake, &operator.person_id).await;
    fake.send(FromClient::Verb {
        id,
        outcome: None,
        error: Some(VerbFault {
            kind: VerbFault::NOT_STARTED.into(),
            message: "a test's end".into(),
        }),
    })
    .await;
    let records = gate_records(&lab, &ada.id).await;
    assert!(records.iter().all(|r| r.0 == "gate-request"), "{records:?}");
    assert_eq!(
        records[0].4.as_deref(),
        Some("the roles held on the agent do not carry the verb")
    );

    let otto = lab.register("otto").await;
    let mut fake = admitted(&lab, &otto, &TWELVE[..10], &["loop", "gate"]).await;
    let (_, refused) = ask(otto.id.clone(), "operator").await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "gate-request"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;
    let records = gate_records(&lab, &otto.id).await;
    assert_eq!(
        records[0].4.as_deref(),
        Some("outside the connection's ceiling")
    );
}

/// **An enrollment's answer not of its shape is refused at the door**
/// (Spec 7.4): a `gate_request` at exit 0 naming no certificate request,
/// and a `gate_adopted` naming another agent than the connection's, are
/// each the peer's protocol violation, refused as malformed; the console's
/// enrollment stops at that step.
///
/// Perturbations: take a `gate_request` without checking it names a
/// request, and the first is answered; take a `gate_adopted` without
/// checking its agent, and the second is.
#[tokio::test]
async fn an_enrollment_answer_not_of_its_shape_is_refused_at_the_door() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };

    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let mut fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 0, ok)),
            error: None,
        })
        .await;
        let id = next_request(&mut fake, &person.person_id).await;
        let bad = json!({"kind": "gate_request", "request": "not a request"});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-request", &ada.name, 0, bad)),
            error: None,
        })
        .await;
        fake.expect_refusal_frame(Refusal::Malformed).await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(
            installed.gate,
            Gate::Stopped {
                step: Step::Request,
                ..
            }
        ),
        "{installed:?}"
    );
    assert_eq!(lab.agent(&ada.id).await.gate.state, CredentialState::None);

    let karl = lab.register("karl").await;
    gate_none(&lab, &karl.id).await;
    let mut fake = admitted(&lab, &karl, &TWELVE, &["loop", "gate"]).await;
    let person = person_as(&lab.store, &karl.id, Some("operator")).await;
    let dir = crate::test_dir::tempdir().unwrap();
    let (_, _, pem) = box_request(dir.path());
    let (loop_install, sha, size) = install(&lab, &karl.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &karl.name, 0, ok)),
            error: None,
        })
        .await;
        let id = next_request(&mut fake, &person.person_id).await;
        let request = json!({"kind": "gate_request", "request": pem});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-request", &karl.name, 0, request)),
            error: None,
        })
        .await;
        let id = match tokio::time::timeout(SOON, fake.recv()).await.unwrap() {
            Some(ToClient::GateAdopt { id, .. }) => id,
            other => panic!("expected the adopt, got {other:?}"),
        };
        let other = json!({
            "kind": "gate_adopted", "agent": "otto", "agent_id": karl.id.as_str(),
            "sha256": "0".repeat(64),
        });
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-adopt", &karl.name, 0, other)),
            error: None,
        })
        .await;
        fake.expect_refusal_frame(Refusal::Malformed).await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &karl.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(&installed.gate, Gate::Stopped { step: Step::Adopt, why } if why.text().contains("reads live")),
        "{installed:?}"
    );
}

/// **The console asks gate-con's enrollment only after `loop_installed`,
/// and signs before the certificate leaves** (Spec 7.4, 8.2, 2.12): an
/// install admin refused asks nothing more and the gate stays `none`; a
/// request admin refused stops there, the gate `none` and nothing signed
/// or recorded beyond the ask; a request answered is signed under the
/// authority, the row's gate `live` with the certificate's fingerprint and
/// the authority's before the adopt's frame arrives, by one `enroll-gate`
/// write recorded `ok` as the person's; the frame's bytes are the gate
/// plane's answer, the gate's address, the agent's name, identity and box,
/// the authority's certificate and gate-con's, no admin-con certificate,
/// which this repository's own `adopt` takes against the box's request. An
/// adopt admin refused leaves the gate `live` and says so; a later install
/// asks nothing of gate-con.
///
/// Perturbations: ask the enrollment after any install, and the refused
/// install is followed by a request; carry the admin plane's certificate
/// in the answer, and the answer is found carrying it; enroll a gate reading `revoked`
/// or `live` as one reading `none`, and the later install asks again.
#[tokio::test]
async fn the_enrollment_follows_loop_installed_and_signs_before_the_certificate_leaves() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let mut fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;

    // An install admin refused: nothing more is asked.
    let (loop_install, _, _) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let refused = json!({"kind": "loop_refused", "cause": "digest"});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 1, refused)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert_eq!(installed.outcome.exit_code, Some(1));
    assert!(matches!(installed.gate, Gate::NotAsked), "{installed:?}");
    nothing_sent(&mut fake).await;

    // A request admin refused: the gate stays `none`.
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 0, ok)),
            error: None,
        })
        .await;
        let id = next_request(&mut fake, &person.person_id).await;
        let refused = json!({"kind": "boundary_unverified", "member": "gate-con-key"});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-request", &ada.name, 1, refused)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(&installed.gate, Gate::Stopped { step: Step::Refused, why } if why.text().contains("boundary_unverified")),
        "{installed:?}"
    );
    nothing_sent(&mut fake).await;
    let row = lab.agent(&ada.id).await;
    assert_eq!(row.gate.state, CredentialState::None);
    assert!(
        gate_records(&lab, &ada.id)
            .await
            .iter()
            .all(|r| r.0 == "gate-request"),
        "no enrollment write was recorded"
    );

    // A request answered: signed and written before the adopt's frame.
    let dir = crate::test_dir::tempdir().unwrap();
    let (key, line, pem) = box_request(dir.path());
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let version_before = lab.agent(&ada.id).await.version;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 0, ok)),
            error: None,
        })
        .await;
        let id = next_request(&mut fake, &person.person_id).await;
        let request = json!({"kind": "gate_request", "request": pem});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-request", &ada.name, 0, request)),
            error: None,
        })
        .await;
        let (id, bytes) = match tokio::time::timeout(SOON, fake.recv()).await.unwrap() {
            Some(ToClient::GateAdopt {
                id,
                principal,
                sha256,
                bytes,
            }) => {
                assert_eq!(
                    principal,
                    Principal::Person {
                        person_id: person.person_id.clone()
                    }
                );
                let bytes = bytes.decode().unwrap();
                assert_eq!(super::admin_service::sha256_hex(&bytes), sha256);
                (id, bytes)
            }
            other => panic!("expected the adopt, got {other:?}"),
        };
        // **Written before the certificate left.**
        let row = lab.agent(&ada.id).await;
        assert_eq!(row.gate.state, CredentialState::Live);
        assert_eq!(row.version, version_before + 1);
        assert_eq!(row.author.as_deref(), Some(person.person_id.as_str()));
        // The gate plane's answer, adopted by this repository's `adopt`.
        let answer: AnswerFile = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(answer.admin, None, "no admin-con certificate");
        assert_eq!(answer.server, cfg.gate_address());
        assert_eq!(answer.server_name, lab.authority.server_name());
        assert_eq!(
            (
                answer.agent.as_str(),
                answer.agent_id.as_str(),
                answer.r#box.as_str()
            ),
            (ada.name.as_str(), ada.id.as_str(), ada.r#box.as_str())
        );
        assert_eq!(answer.authority, lab.authority.certificate_pem());
        let answer_file = dir.path().join("answer.json");
        std::fs::write(&answer_file, &bytes).unwrap();
        super::key_config::adopt(&Adopting {
            plane: Plane::Gate,
            request: &line,
            answer: &answer_file,
            key_file: &key,
            out: &dir.path().join("gate-con.toml"),
        })
        .expect("the box's own adopt takes the console's answer");
        let certificate = answer.gate.expect("gate-con's certificate");
        let der = rustls_pemfile::certs(&mut certificate.as_bytes())
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(
            row.gate.fingerprint.as_deref(),
            Some(super::authority::fingerprint(der.as_ref()).as_str()),
            "the row holds the fingerprint of the certificate sent"
        );
        let refused = json!({"kind": "gate_refused", "cause": "laying"});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-adopt", &ada.name, 1, refused)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(&installed.gate, Gate::Stopped { step: Step::Adopt, why } if why.text().contains("gate_refused") && why.text().contains("reads live")),
        "{installed:?}"
    );
    let row = lab.agent(&ada.id).await;
    assert_eq!(
        row.gate.state,
        CredentialState::Live,
        "an adopt refused leaves it live"
    );
    assert_eq!(
        row.gate.authority.as_deref(),
        Some(lab.authority.fingerprint().as_str())
    );
    let records = gate_records(&lab, &ada.id).await;
    let enroll: Vec<_> = records.iter().filter(|r| r.0 == "enroll-gate").collect();
    assert_eq!(
        enroll.len(),
        2,
        "a first record and its outcome: {records:?}"
    );
    assert_eq!(enroll[0].1.as_deref(), Some(person.person_id.as_str()));
    assert_eq!(enroll[1].3.as_deref(), Some("ok"));

    // Enrolled once: a later install asks nothing of gate-con.
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 0, ok)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(installed.gate, Gate::AlreadyEnrolled(CredentialState::Live)),
        "{installed:?}"
    );
    nothing_sent(&mut fake).await;
}

/// **The gate moves from `none` to `live` once, by a person who may
/// install** (Spec 2.12, 2.13): the write refuses a person whose grants
/// carry no `install-loop` and a row whose admin plane is not live,
/// writing nothing; a person who may install moves it with the
/// fingerprint, the authority, the person as author and the version moved,
/// its outcome `ok`; a second write refuses the gate enrolled.
///
/// Perturbations: drop the write's re-read of the gate, and the second
/// write fails as a moved row rather than refusing; drop the grant's check,
/// and the observer's write moves the gate.
#[tokio::test]
async fn the_gate_moves_from_none_to_live_once_by_a_person_who_may_install() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    // **Of this agent's identity**, since the link's tests share one store
    // and a fingerprint is unique across the register.
    let fingerprint = super::admin_service::sha256_hex(ada.id.as_str().as_bytes());
    let authority = lab.authority.fingerprint();
    let write = |person: super::listener::Asker, agent: AgentId| {
        let (store, fingerprint, authority) =
            (lab.store.clone(), fingerprint.clone(), authority.clone());
        async move {
            let asked_over = store
                .agent(&agent)
                .await
                .unwrap()
                .unwrap()
                .admin
                .fingerprint
                .unwrap();
            write_over(&store, person, agent, &fingerprint, &authority, &asked_over).await
        }
    };

    let observer = person_as(&lab.store, &ada.id, Some("observer")).await;
    assert_eq!(
        write(observer, ada.id.clone()).await,
        Err(GateNotEnrolled::AuthorityGone)
    );
    let before = lab.agent(&ada.id).await;
    assert_eq!(before.gate.state, CredentialState::None);

    let operator = person_as(&lab.store, &ada.id, Some("operator")).await;
    assert_eq!(write(operator.clone(), ada.id.clone()).await, Ok(()));
    let row = lab.agent(&ada.id).await;
    assert_eq!(row.gate.state, CredentialState::Live);
    assert_eq!(row.gate.fingerprint.as_deref(), Some(fingerprint.as_str()));
    assert_eq!(row.gate.authority.as_deref(), Some(authority.as_str()));
    assert_eq!(row.author.as_deref(), Some(operator.person_id.as_str()));
    assert_eq!(row.version, before.version + 1);
    let outcomes: Vec<Option<String>> = sqlx::query_scalar(
        "SELECT outcome FROM audit WHERE target_id = $1 AND action = 'enroll-gate' \
         AND answers IS NOT NULL",
    )
    .bind(ada.id.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap();
    assert_eq!(outcomes, [Some("ok".to_owned())]);

    assert_eq!(
        write(operator, ada.id.clone()).await,
        Err(GateNotEnrolled::NotNone),
        "a gate is enrolled once"
    );
    assert_eq!(lab.agent(&ada.id).await.version, row.version);

    let karl = lab.register("karl").await;
    gate_none(&lab, &karl.id).await;
    sqlx::query("UPDATE agent SET admin_state = 'revoked' WHERE agent_id = $1")
        .bind(karl.id.as_str())
        .execute(&lab.store.pool)
        .await
        .unwrap();
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    assert_eq!(
        write(operator, karl.id.clone()).await,
        Err(GateNotEnrolled::AdminNotLive)
    );
    assert_eq!(lab.agent(&karl.id).await.gate.state, CredentialState::None);

    // **A box paired again since the request** holds another admin
    // credential: the write names the one the request was asked over.
    let lea = lab.register("lea").await;
    gate_none(&lab, &lea.id).await;
    let operator = person_as(&lab.store, &lea.id, Some("operator")).await;
    let replaced = "0".repeat(64);
    assert_eq!(
        write_over(
            &lab.store,
            operator,
            lea.id.clone(),
            &super::admin_service::sha256_hex(lea.id.as_str().as_bytes()),
            &authority,
            &replaced,
        )
        .await,
        Err(GateNotEnrolled::AdminReplaced)
    );
    assert_eq!(lab.agent(&lea.id).await.gate.state, CredentialState::None);
}

/// **The enrollment's write, as `sign` makes it**, over the admin
/// credential `asked_over`.
async fn write_over(
    store: &crate::store::Store,
    person: super::listener::Asker,
    agent: AgentId,
    fingerprint: &str,
    authority: &str,
    asked_over: &str,
) -> Result<(), GateNotEnrolled> {
    let first = store
        .audit_first(
            AuditPrincipal::Person {
                person_id: &person.person_id,
                method: PersonMethod::Session,
            },
            Target::Agent(agent.as_str()),
            "enroll-gate",
        )
        .await
        .unwrap();
    let mut lock = store.authority_lock().await.unwrap();
    crate::store::Store::enroll_gate_on(
        lock.connection(),
        Enrolling {
            session_id: person.session_id().unwrap(),
            person: &person.person_id,
            first: &first,
            store,
        },
        &agent,
        fingerprint,
        authority,
        asked_over,
    )
    .await
    .unwrap()
}

/// **Nothing is asked where the ceiling lacks either enrollment line**
/// (Spec 7.4): a ceiling carrying `gate-request` and not `gate-adopt`
/// would see the gate written `live` and no config laid, so the
/// enrollment stops before its request, the gate stays `none`, and nothing
/// of the enrollment is recorded.
///
/// Perturbation: drop the check of both lines, and the request is framed.
#[tokio::test]
async fn the_enrollment_asks_nothing_where_the_ceiling_lacks_either_line() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let eleven: Vec<&str> = TWELVE.into_iter().filter(|v| *v != "gate-adopt").collect();
    let mut fake = admitted(&lab, &ada, &eleven, &["loop", "gate"]).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 0, ok)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(&installed.gate, Gate::Stopped { step: Step::Ceiling, why } if why.text().contains("gate-adopt")),
        "{installed:?}"
    );
    nothing_sent(&mut fake).await;
    assert_eq!(lab.agent(&ada.id).await.gate.state, CredentialState::None);
    assert!(gate_records(&lab, &ada.id).await.is_empty());
}

/// **With no admin connection admitted, an enrollment asks nothing** (Spec
/// 8.2): no ceiling is known, so a connection that came between could carry
/// the request and not the adoption, and leave the gate live with no config.
///
/// Perturbation: go on where no ceiling is known, and the request's refusal
/// stands in the audit.
#[tokio::test]
async fn the_enrollment_asks_nothing_where_no_admin_connection_stands() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let ok = json!({"kind": "loop_installed", "sha256": "s", "bytes": 1});
    let landed = answered("install-loop", &ada.name, 0, ok);
    let installed = in_time(console.installed(None, &person, &ada.id, landed)).await;
    assert!(
        matches!(
            installed.gate,
            Gate::Stopped {
                step: Step::Request,
                ..
            }
        ),
        "{installed:?}"
    );
    assert_eq!(lab.agent(&ada.id).await.gate.state, CredentialState::None);
    assert!(gate_records(&lab, &ada.id).await.is_empty());
}

/// **A pairing that replaced the box before the row's read**, while the
/// replaced box's admin connection still stands, writes nothing: the
/// request is answered over the old credential, and the write compares
/// that connection's fingerprint, not the row's, with the row.
#[tokio::test]
async fn a_request_answered_over_a_replaced_admin_credential_writes_nothing() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let mut fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    // The replacement's commit, as the row holds it before the listener
    // has closed the old connection. Its fingerprint is drawn for this run,
    // as the register's are: the link's tests keep their rows on the shared
    // database, and `agent_admin_fingerprint` is unique, so a fixed value
    // collides with the row an earlier run left (#308).
    sqlx::query("UPDATE agent SET admin_fingerprint = $2 WHERE agent_id = $1")
        .bind(ada.id.as_str())
        .bind(drawn_fingerprint())
        .execute(&lab.store.pool)
        .await
        .unwrap();
    let dir = crate::test_dir::tempdir().unwrap();
    let (_key, _line, pem) = box_request(dir.path());
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("install-loop", &ada.name, 0, ok)),
            error: None,
        })
        .await;
        let id = next_request(&mut fake, &person.person_id).await;
        let request = json!({"kind": "gate_request", "request": pem});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-request", &ada.name, 0, request)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert!(
        matches!(&installed.gate, Gate::Stopped { step: Step::Moved, why } if why.text().contains("admin_replaced")),
        "{installed:?}"
    );
    nothing_sent(&mut fake).await;
    let row = lab.agent(&ada.id).await;
    assert_eq!(row.gate.state, CredentialState::None);
    assert_eq!(row.gate.fingerprint, None);
}

/// **A fingerprint drawn for one run**: 64 lower-case hex digits from the
/// operating system's random source, the shape the register mints.
fn drawn_fingerprint() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system's random source answers");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// **The box's half of gate-con's enrollment, keeping one request as the
/// box does** (`weaver-admin-operator-contract` section 8.11, as
/// `fake_service` runs the two lines): a request asked again removes the
/// key and the request no adopt took and makes new ones, and an adopt is
/// this repository's own `adopt` against the request kept, refused with
/// its reason where the certificate is over a key since replaced.
struct OneRequest {
    dir: tempfile::TempDir,
}

impl OneRequest {
    fn new() -> Self {
        OneRequest {
            dir: crate::test_dir::tempdir().unwrap(),
        }
    }

    /// gate-con's config, which an adopt lays.
    fn config(&self) -> std::path::PathBuf {
        self.dir.path().join("gate-con.toml")
    }

    /// `gate-request`: a new key in the place of any kept, and its
    /// request's PEM.
    fn request(&self) -> String {
        let _ = std::fs::remove_file(self.dir.path().join("gate-con.key"));
        let _ = std::fs::remove_file(self.dir.path().join("gate-con.key.request"));
        box_request(self.dir.path()).2
    }

    /// `gate-adopt`: the config laid and its digest, or the refusal's
    /// reason and nothing laid.
    fn adopt(&self, bytes: &[u8]) -> Result<String, &'static str> {
        let answer = self.dir.path().join("answer.json");
        std::fs::write(&answer, bytes).unwrap();
        let adopted = super::key_config::adopt(&Adopting {
            plane: Plane::Gate,
            request: &self.dir.path().join("gate-con.key.request"),
            answer: &answer,
            key_file: &self.dir.path().join("gate-con.key"),
            out: &self.config(),
        });
        match adopted {
            Ok(_) => Ok(super::admin_service::sha256_hex(
                &std::fs::read(self.config()).unwrap(),
            )),
            Err(AdoptRefused::Refused(reason)) => Err(reason),
            Err(other) => panic!("the box's adopt failed outside its refusals: {other:?}"),
        }
    }
}

/// An install's frame answered `loop_installed`.
async fn say_installed(fake: &mut Fake, agent: &Registered, id: u64, sha: &str, size: usize) {
    let ok = json!({"kind": "loop_installed", "sha256": sha, "bytes": size});
    fake.send(FromClient::Verb {
        id,
        outcome: Some(answered("install-loop", &agent.name, 0, ok)),
        error: None,
    })
    .await;
}

/// A `gate_request` frame answered with `pem`, the box's request.
async fn say_request(fake: &mut Fake, agent: &Registered, id: u64, pem: &str) {
    let request = json!({"kind": "gate_request", "request": pem});
    fake.send(FromClient::Verb {
        id,
        outcome: Some(answered("gate-request", &agent.name, 0, request)),
        error: None,
    })
    .await;
}

/// A `gate_adopt` frame answered as `kept` takes its bytes: `gate_adopted`
/// with the laid config's digest, or `gate_refused` with the reason.
async fn say_adopt(fake: &mut Fake, agent: &Registered, kept: &OneRequest, id: u64, bytes: &[u8]) {
    let (exit_code, answer) = match kept.adopt(bytes) {
        Ok(sha256) => (
            0,
            json!({
                "kind": "gate_adopted",
                "agent": agent.name,
                "agent_id": agent.id.as_str(),
                "sha256": sha256,
            }),
        ),
        Err(reason) => (
            1,
            json!({"kind": "gate_refused", "cause": "answer", "reason": reason}),
        ),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(answered("gate-adopt", &agent.name, exit_code, answer)),
        error: None,
    })
    .await;
}

/// The fingerprint of the certificate gate-con's laid config names.
fn laid_fingerprint(kept: &OneRequest) -> String {
    let table: toml::Table = std::fs::read_to_string(kept.config())
        .unwrap()
        .parse()
        .unwrap();
    let certificate = table["certificate"].as_str().unwrap();
    let der = rustls_pemfile::certs(&mut certificate.as_bytes())
        .next()
        .unwrap()
        .unwrap();
    super::authority::fingerprint(der.as_ref())
}

/// **Two installs of one agent asked at the same time enroll its gate-con
/// once** (Spec 8.2, 7.4; issue #522), against the real listener and a
/// fake admin-con that keeps one request, as the box does. Both installs
/// are answered `loop_installed` while the first `gate_request` is held
/// unanswered, as a box at work on it holds it, and a window is left for a
/// second. Exactly one `gate_request` frame leaves the server; the gate
/// ends `live` with the fingerprint of the certificate in the config the
/// box laid; one install says it enrolled, and the other, which waited for
/// the agent's lock and then read the row, says the gate was enrolled
/// already; and the server keeps no lock for the agent after them.
///
/// Perturbation (measured 2026-12-24): take no lock in `Console::enroll`,
/// and two requests leave the server, the second replacing the first's
/// key on the box; the first's write moves the gate to `live`, the
/// second's is refused `gate_not_none`, and the first's adopt is refused
/// `gate_refused` by the box, whose own `adopt` finds the certificate over
/// a key it no longer holds, so the gate reads `live` with no config laid.
#[tokio::test]
async fn two_installs_of_one_agent_at_once_enroll_its_gate_con_once() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let mut fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    // Two people, each with a saved version of the same bytes to install.
    let one = person_as(&lab.store, &ada.id, Some("operator")).await;
    let other = person_as(&lab.store, &ada.id, Some("operator")).await;
    let (first_install, sha, size) = install(&lab, &ada.id, &one.person_id).await;
    let (second_install, _, _) = install(&lab, &ada.id, &other.person_id).await;
    let kept = OneRequest::new();
    let requests = std::cell::Cell::new(0usize);

    let drive = async {
        // Both installs answered, the first request held meanwhile.
        let (mut installs, mut held) = (0, Vec::new());
        while installs < 2 || held.is_empty() {
            match tokio::time::timeout(SOON, fake.recv())
                .await
                .expect("a frame")
            {
                Some(ToClient::InstallLoop { id, .. }) => {
                    installs += 1;
                    say_installed(&mut fake, &ada, id, &sha, size).await;
                }
                Some(ToClient::GateRequest { id, .. }) => held.push(id),
                other => panic!("expected an install or a gate request, got {other:?}"),
            }
        }
        // **The window the lock closes**: an enrollment that read the row
        // `none` beside the first asks a request of its own here.
        while let Ok(frame) = tokio::time::timeout(Duration::from_millis(300), fake.recv()).await {
            match frame {
                Some(ToClient::GateRequest { id, .. }) => held.push(id),
                other => panic!("expected a gate request or nothing, got {other:?}"),
            }
        }
        requests.set(held.len());
        // The box runs the requests it was asked in their order, each
        // replacing the key before it, and the console writes by each
        // answer before it has the next.
        let pems: Vec<String> = held.iter().map(|_| kept.request()).collect();
        for (n, (id, pem)) in held.iter().zip(&pems).enumerate() {
            if n > 0 {
                let until = tokio::time::Instant::now() + Duration::from_secs(2);
                while lab.agent(&ada.id).await.gate.state != CredentialState::Live
                    && tokio::time::Instant::now() < until
                {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            }
            say_request(&mut fake, &ada, *id, pem).await;
        }
        // Whatever follows is answered as the box answers it.
        while let Some(frame) = fake.recv().await {
            match frame {
                ToClient::GateAdopt { id, bytes, .. } => {
                    say_adopt(&mut fake, &ada, &kept, id, &bytes.decode().unwrap()).await;
                }
                ToClient::GateRequest { id, .. } => {
                    requests.set(requests.get() + 1);
                    say_request(&mut fake, &ada, id, &kept.request()).await;
                }
                other => panic!("expected an adopt or a gate request, got {other:?}"),
            }
        }
    };
    let (first, second) = in_time(async {
        tokio::select! {
            both = async {
                tokio::join!(
                    console.install_loop(&one, &ada.id, first_install),
                    console.install_loop(&other, &ada.id, second_install),
                )
            } => both,
            () = drive => panic!("the fake's connection fell silent before the installs ended"),
        }
    })
    .await;
    let (first, second) = (first.unwrap(), second.unwrap());
    assert_eq!(first.outcome.exit_code, Some(0), "{first:?}");
    assert_eq!(second.outcome.exit_code, Some(0), "{second:?}");

    let row = lab.agent(&ada.id).await;
    let laid = kept.config().exists();
    assert_eq!(
        requests.get(),
        1,
        "exactly one gate_request frame leaves the server for two installs asked at once; \
         the installs said {:?} and {:?}, the row's gate reads {:?}, and the box laid its \
         config: {laid}",
        first.gate,
        second.gate,
        row.gate.state
    );
    let (enrolled, waited) = match &first.gate {
        Gate::Enrolled { .. } => (&first.gate, &second.gate),
        _ => (&second.gate, &first.gate),
    };
    let Gate::Enrolled {
        fingerprint,
        config_sha256,
    } = enrolled
    else {
        panic!("one install enrolls gate-con: {first:?} and {second:?}");
    };
    assert!(
        matches!(waited, Gate::AlreadyEnrolled(CredentialState::Live)),
        "the install that waited reads the row the first wrote: {waited:?}"
    );
    assert_eq!(
        gate_said(waited),
        "gate-con: enrolled already, its credential live; nothing asked."
    );
    // The gate is live with its config laid, by the one certificate.
    assert_eq!(row.gate.state, CredentialState::Live);
    assert_eq!(row.gate.fingerprint.as_deref(), Some(fingerprint.as_str()));
    assert!(laid, "the box laid gate-con's config");
    assert_eq!(
        &super::admin_service::sha256_hex(&std::fs::read(kept.config()).unwrap()),
        config_sha256
    );
    assert_eq!(&laid_fingerprint(&kept), fingerprint);
    // One request, one write and one adopt were recorded, each a first
    // record and its outcome.
    let records = gate_records(&lab, &ada.id).await;
    for action in ["gate-request", "enroll-gate", "gate-adopt"] {
        assert_eq!(
            records.iter().filter(|r| r.0 == action).count(),
            2,
            "{action}: {records:?}"
        );
    }
    nothing_sent(&mut fake).await;
    assert!(
        !EnrollmentLock::kept(&ada.id),
        "no lock is kept once no enrollment of the agent holds or waits for it"
    );
}

/// **An enrollment that does not get the agent's lock within its wait asks
/// nothing and says so** (Spec 8.2, 7.4): while another enrollment of the
/// agent holds its lock, an install lands, waits its wait and ends
/// `AnotherEnrolling`, its page's line the fixed sentence; no frame
/// reached admin-con after the install's, the row's gate still reads
/// `none`, and nothing of an enrollment was recorded. The server keeps the
/// agent's lock while the other holds it and no longer. A later install
/// asks its request.
///
/// Perturbation (measured 2026-12-24): go on to the row's read where the
/// wait ended without the lock, and a `gate_request` reaches admin-con.
#[tokio::test]
async fn an_enrollment_that_does_not_get_the_lock_in_its_wait_asks_nothing() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    gate_none(&lab, &ada.id).await;
    let mut fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;

    // Another enrollment of the agent in flight, as its lock reads it.
    let another = EnrollmentLock::within(&ada.id, SOON)
        .await
        .expect("the agent's lock is free");
    let wait = Duration::from_millis(100);
    NEXT_LOCK_WAIT.with(|w| w.set(Some(wait)));
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        say_installed(&mut fake, &ada, id, &sha, size).await;
        nothing_sent(&mut fake).await;
    };
    let began = tokio::time::Instant::now();
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    let installed = installed.unwrap();
    assert_eq!(installed.outcome.exit_code, Some(0), "{installed:?}");
    assert!(
        matches!(installed.gate, Gate::AnotherEnrolling),
        "{installed:?}"
    );
    assert!(began.elapsed() >= wait, "the lock was waited for");
    let said = gate_said(&installed.gate);
    assert_eq!(said, GATE_ANOTHER_ENROLLING);
    assert!(
        said.contains("another install was enrolling") && said.contains("asked nothing"),
        "{said}"
    );
    assert_eq!(lab.agent(&ada.id).await.gate.state, CredentialState::None);
    assert!(gate_records(&lab, &ada.id).await.is_empty());
    assert!(
        EnrollmentLock::kept(&ada.id),
        "the lock is kept while the other enrollment holds it"
    );
    drop(another);
    assert!(!EnrollmentLock::kept(&ada.id), "and no longer");

    // The lock let go: a later install asks its request.
    let (loop_install, sha, size) = install(&lab, &ada.id, &person.person_id).await;
    let drive = async {
        let id = next_install(&mut fake).await;
        say_installed(&mut fake, &ada, id, &sha, size).await;
        let id = next_request(&mut fake, &person.person_id).await;
        let refused = json!({"kind": "boundary_unverified", "member": "gate-con-key"});
        fake.send(FromClient::Verb {
            id,
            outcome: Some(answered("gate-request", &ada.name, 1, refused)),
            error: None,
        })
        .await;
    };
    let (installed, ()) = in_time(async {
        tokio::join!(console.install_loop(&person, &ada.id, loop_install), drive)
    })
    .await;
    assert!(
        matches!(
            installed.unwrap().gate,
            Gate::Stopped {
                step: Step::Refused,
                ..
            }
        ),
        "a later install asks its request"
    );
    assert!(!EnrollmentLock::kept(&ada.id));
}

/// **Two enrollments of one agent that end together keep no lock** (Spec
/// 8.2): the second waits for the first's lock, takes it and ends while the
/// first's end is not yet over, its drop run and its fields not yet dropped.
/// The entry leaves with the second. The order is forced on one thread, by
/// a lever at the drop's end, with no store and no sleep.
///
/// Perturbation (measured 2026-12-25): leave the handle to the field's own
/// drop and take the entry at a count of two, and both ends count three and
/// the lock is kept.
#[tokio::test]
async fn two_enrollments_that_end_together_keep_no_lock() {
    let agent: AgentId = "ag-0ec5e27d09a1b532".parse().unwrap();
    let first = EnrollmentLock::within(&agent, SOON)
        .await
        .expect("the agent's lock is free");
    let waiting = agent.clone();
    let mut second = Box::pin(async move { EnrollmentLock::within(&waiting, SOON).await });
    assert!(
        futures::poll!(&mut second).is_pending(),
        "the second waits for the first's lock"
    );
    let ended = std::rc::Rc::new(std::cell::Cell::new(false));
    let said = ended.clone();
    AFTER_NEXT_DROP.with(|h| {
        h.set(Some(Box::new(move || {
            let second = second
                .now_or_never()
                .flatten()
                .expect("the first let its lock go");
            drop(second);
            said.set(true);
        })))
    });
    drop(first);
    assert!(ended.get(), "the second ended inside the first's end");
    assert!(
        !EnrollmentLock::kept(&agent),
        "no lock is kept once both have ended"
    );
}

/// **Two agents enroll side by side, neither waiting for the other** (Spec
/// 8.2): while one agent's enrollment is in flight, its `gate_request`
/// held unanswered and its lock held with it, another agent's install
/// lands and enrolls its gate-con whole, within the rig's bound and so
/// well inside the lock's wait. The first then ends at its request's
/// refusal, its gate still `none`.
///
/// Perturbation (measured 2026-12-24): keep one lock for every agent, and
/// the second agent's enrollment waits for the first's and does not end
/// in time.
#[tokio::test]
async fn two_agents_enroll_side_by_side_without_waiting_for_each_other() {
    let Some(lab) = Lab::open().await else { return };
    let cfg = lab_config(&lab);
    let console = Console {
        listener: &lab.listener,
        store: &lab.store,
        authority: &lab.authority,
        cfg: &cfg,
    };
    let ada = lab.register("ada").await;
    let bob = lab.register("bob").await;
    gate_none(&lab, &ada.id).await;
    gate_none(&lab, &bob.id).await;
    let mut ada_fake = admitted(&lab, &ada, &TWELVE, &["loop", "gate"]).await;
    let mut bob_fake = admitted(&lab, &bob, &TWELVE, &["loop", "gate"]).await;
    let ada_person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let bob_person = person_as(&lab.store, &bob.id, Some("operator")).await;
    let (ada_install, ada_sha, ada_size) = install(&lab, &ada.id, &ada_person.person_id).await;
    let (bob_install, bob_sha, bob_size) = install(&lab, &bob.id, &bob_person.person_id).await;
    let kept = OneRequest::new();

    let beside = async {
        // ada's enrollment in flight: its request asked and held.
        let id = next_install(&mut ada_fake).await;
        say_installed(&mut ada_fake, &ada, id, &ada_sha, ada_size).await;
        let ada_request = next_request(&mut ada_fake, &ada_person.person_id).await;

        // bob's, whole, meanwhile.
        let drive = async {
            let id = next_install(&mut bob_fake).await;
            say_installed(&mut bob_fake, &bob, id, &bob_sha, bob_size).await;
            let id = next_request(&mut bob_fake, &bob_person.person_id).await;
            say_request(&mut bob_fake, &bob, id, &kept.request()).await;
            match tokio::time::timeout(SOON, bob_fake.recv()).await.unwrap() {
                Some(ToClient::GateAdopt { id, bytes, .. }) => {
                    say_adopt(&mut bob_fake, &bob, &kept, id, &bytes.decode().unwrap()).await;
                }
                other => panic!("expected the adopt, got {other:?}"),
            }
        };
        let (bob_installed, ()) = tokio::time::timeout(SOON, async {
            tokio::join!(
                console.install_loop(&bob_person, &bob.id, bob_install),
                drive
            )
        })
        .await
        .expect("bob's enrollment ended while ada's was in flight: two agents never wait for each other");
        assert!(
            EnrollmentLock::kept(&ada.id) && !EnrollmentLock::kept(&bob.id),
            "ada's lock is still held, and bob's is let go"
        );

        // ada's request refused, which ends its enrollment.
        let refused = json!({"kind": "boundary_unverified", "member": "gate-con-key"});
        ada_fake
            .send(FromClient::Verb {
                id: ada_request,
                outcome: Some(answered("gate-request", &ada.name, 1, refused)),
                error: None,
            })
            .await;
        bob_installed
    };
    let (ada_installed, bob_installed) = tokio::time::timeout(2 * SOON, async {
        tokio::join!(
            console.install_loop(&ada_person, &ada.id, ada_install),
            beside
        )
    })
    .await
    .expect("both installs ended in time");
    let bob_installed = bob_installed.unwrap();
    let Gate::Enrolled { fingerprint, .. } = &bob_installed.gate else {
        panic!("bob's gate-con was not enrolled: {bob_installed:?}");
    };
    assert_eq!(&laid_fingerprint(&kept), fingerprint);
    assert_eq!(lab.agent(&bob.id).await.gate.state, CredentialState::Live);
    assert!(
        matches!(
            ada_installed.unwrap().gate,
            Gate::Stopped {
                step: Step::Refused,
                ..
            }
        ),
        "ada's enrollment ended at its request's refusal"
    );
    assert_eq!(lab.agent(&ada.id).await.gate.state, CredentialState::None);
    assert!(!EnrollmentLock::kept(&ada.id) && !EnrollmentLock::kept(&bob.id));
}

/// **A stop's sentence holds nothing of its error, which the log holds**
/// (Spec 7.4; issue #521): a store that fails the row's write and an
/// authority folder that cannot be read each stop the enrollment at their
/// step. `gate_said`, which every page draws, says the step's sentence with
/// no part of the error's text, and the server's log holds the text.
///
/// Perturbation: put the stop's why into `gate_said`'s line, and each page
/// line holds its telling text.
#[tokio::test]
async fn a_stops_error_is_logged_and_no_page_says_it() {
    const STORE_TEXT: &str = "telling-store-text";
    const FOLDER: &str = "telling-folder-name";
    let captured = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(captured.clone())
            .with_max_level(tracing::Level::ERROR)
            .with_ansi(false)
            .finish(),
    );
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let bob = lab.register("bob").await;
    // **ada's write fails at the store**, and ada's alone.
    let trigger = format!("fail_enrollment_{}", &ada.id.as_str()[3..]);
    for statement in [
        format!(
            "CREATE FUNCTION {trigger}() RETURNS trigger LANGUAGE plpgsql AS \
             $$ BEGIN RAISE EXCEPTION '{STORE_TEXT}'; END $$"
        ),
        format!(
            "CREATE TRIGGER {trigger} BEFORE UPDATE ON agent FOR EACH ROW \
             WHEN (NEW.agent_id = '{}' AND NEW.gate_state = 'live') \
             EXECUTE FUNCTION {trigger}()",
            ada.id.as_str()
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&lab.store.pool)
            .await
            .unwrap();
    }
    let dir = crate::test_dir::tempdir().unwrap();
    let mut said = Vec::new();
    for (agent, authority_dir, step, telling) in [
        (&ada, None, Step::Sign, STORE_TEXT),
        (&bob, Some(dir.path().join(FOLDER)), Step::Authority, FOLDER),
    ] {
        let mut cfg = lab_config(&lab);
        if let Some(authority_dir) = authority_dir {
            cfg.authority_dir = authority_dir;
        }
        let console = Console {
            listener: &lab.listener,
            store: &lab.store,
            authority: &lab.authority,
            cfg: &cfg,
        };
        gate_none(&lab, &agent.id).await;
        let mut fake = admitted(&lab, agent, &TWELVE, &["loop", "gate"]).await;
        let person = person_as(&lab.store, &agent.id, Some("operator")).await;
        let (_, _, pem) = box_request(dir.path());
        let (loop_install, sha, size) = install(&lab, &agent.id, &person.person_id).await;
        let mark = captured.mark();
        let drive = async {
            let id = next_install(&mut fake).await;
            say_installed(&mut fake, agent, id, &sha, size).await;
            let id = next_request(&mut fake, &person.person_id).await;
            say_request(&mut fake, agent, id, &pem).await;
        };
        let (installed, ()) = in_time(async {
            tokio::join!(
                console.install_loop(&person, &agent.id, loop_install),
                drive
            )
        })
        .await;
        let gate = installed.unwrap().gate;
        assert!(
            matches!(&gate, Gate::Stopped { step: at, .. } if *at == step),
            "{gate:?}"
        );
        assert!(
            captured.logged(mark, &[telling], SOON).await,
            "the log holds the error's text"
        );
        said.push((gate_said(&gate), telling));
        std::fs::remove_file(dir.path().join("gate-con.key")).unwrap();
        std::fs::remove_file(dir.path().join("gate-con.key.request")).unwrap();
    }
    for statement in [
        format!("DROP TRIGGER {trigger} ON agent"),
        format!("DROP FUNCTION {trigger}()"),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(statement))
            .execute(&lab.store.pool)
            .await
            .unwrap();
    }
    for (line, telling) in &said {
        assert!(!line.contains(telling), "{line}");
        assert!(line.contains("gate-con: not enrolled."), "{line}");
    }
    assert!(said[0].0.contains("sign and record"), "{}", said[0].0);
    assert!(
        said[1].0.contains("the authority it loaded"),
        "{}",
        said[1].0
    );
}
