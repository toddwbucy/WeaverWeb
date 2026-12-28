//! conforms: web-the-loop-goes-in-and-out-at-version-2
//!
//! **The loop's two asks at the server** (Spec 7.4, 2.13; the loop's carry,
//! child 3): a person's `install_loop` and `read_loop` are asked only where
//! the person's grants on the agent, the connection's ceiling and its `loop`
//! capability all carry them; each has its first record before its frame
//! and its outcome when its answer lands, an install its record of the
//! version, the digest and the size beside the first and never the wire
//! file's text; and every answer is checked at the door against what was
//! sent. Fake admin-cons drive a real listener, as `link::tests` does.
//!
//! Every perturbation below names its guard, and the child that landed it
//! showed the test failing with the guard removed, per Spec section 9.

use super::frames::{
    FromClient, LaidLoop, Plane, Principal, Refusal, ToClient, VerbFault, VerbOutcome, WireBytes,
    capability,
};
use super::listener::{LoopBack, LoopInstall, VerbError};
use super::tests::{Fake, Lab, Registered, SOON, person_as, position, saved_install, show_answer};
use crate::store::AgentId;
use serde_json::json;
use std::time::Duration;

/// A saved version's identity, of the Loop page's shape.
const LOOP_ID: &str = "lp-0123456789abcdef";

/// The ten lines of the operator contract's version 2.
const TEN: [&str; 10] = [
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
];

/// A wire file and its digest.
fn wire(text: &str) -> (Vec<u8>, String) {
    let bytes = text.as_bytes().to_vec();
    let sha = super::admin_service::sha256_hex(&bytes);
    (bytes, sha)
}

/// admin-con with `ceiling`, stating `capabilities`, admitted: its
/// admission's `show` answered and landed, the replay caught up.
async fn admitted(lab: &Lab, agent: &Registered, ceiling: &[&str], loops: bool) -> Fake {
    let mut fake = lab.connect(&agent.admin).await;
    let mut capabilities = vec![capability::CLOSE_SHOW.to_owned()];
    if loops {
        capabilities.push(capability::LOOP.to_owned());
    }
    fake.send(FromClient::Hello {
        agent: agent.name.clone(),
        plane: Plane::Admin,
        tail: Some(position(100)),
        ceiling: Some(ceiling.iter().map(|v| (*v).to_owned()).collect()),
        door: Some(true),
        capabilities: Some(capabilities),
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
    fake.send(FromClient::CaughtUp).await;
    lab.wait_for(&agent.id, "connected", |a| a.admin.connected)
        .await;
    fake
}

/// One audit record of a loop's line, as the tests read it.
#[derive(Debug, Clone)]
struct Record {
    audit_id: String,
    person_id: Option<String>,
    action: String,
    answers: Option<String>,
    outcome: Option<String>,
    refusal: Option<String>,
}

type Row = (
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

/// Every audit record of a loop's line on the agent, oldest first.
async fn loop_records(lab: &Lab, agent: &AgentId) -> Vec<Record> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT audit_id, person_id, action, answers, outcome, refusal FROM audit \
         WHERE target_id = $1 AND action IN ('install-loop', 'read-loop') ORDER BY at, audit_id",
    )
    .bind(agent.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(
            |(audit_id, person_id, action, answers, outcome, refusal)| Record {
                audit_id,
                person_id,
                action,
                answers,
                outcome,
                refusal,
            },
        )
        .collect()
}

/// The outcome answering `first`, once written, or `None` where none is
/// written within the wait: an outcome lands just after its answer.
async fn outcome_of(lab: &Lab, first: &str) -> Option<String> {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let outcome: Option<String> =
            sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
                .bind(first)
                .fetch_optional(&lab.store.pool)
                .await
                .unwrap();
        if outcome.is_some() || tokio::time::Instant::now() >= until {
            return outcome;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// Nothing arrives on the fake within a short wait.
async fn nothing_sent(fake: &mut Fake) {
    if let Ok(frame) = tokio::time::timeout(Duration::from_millis(300), fake.recv()).await {
        panic!("nothing was to reach admin-con, got {frame:?}");
    }
}

/// admin's `loop_installed`, exit 0, naming `sha256` and `bytes`.
fn installed(agent: &str, sha256: &str, bytes: usize) -> VerbOutcome {
    VerbOutcome {
        verb: "install-loop".into(),
        agent: agent.into(),
        exit_code: Some(0),
        answer: Some(json!({"kind": "loop_installed", "sha256": sha256, "bytes": bytes})),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

/// **A loop ask is sent only where the ceiling, the capability and the
/// grant carry it** (Spec 7.4, 8, 2.13): a connection that did not state
/// `loop` is asked neither line though its ceiling names both; a ceiling of
/// the eight is asked neither though the connection stated `loop`; a person
/// with no grant on the agent is refused as for an unknown agent, and an
/// observer's install as not granted, while an observer's read is sent.
/// Each refusal is one record naming its reason, and nothing reaches
/// admin-con but the read.
///
/// Perturbations (each measured 2026-12-01): drop the `loop` capability's
/// check in `connection_check`, and the first connection is sent the
/// install; let an install's grant be `read-loop`'s, and the observer's
/// install is sent; leave a loop's line out of the ceiling's check, and the
/// second connection is sent the install.
#[tokio::test]
async fn a_loop_ask_is_sent_only_where_the_ceiling_the_capability_and_the_grant_carry_it() {
    let Some(lab) = Lab::open().await else { return };
    let (bytes, sha) = wire("loop = compose()\n");
    let ask = |lab: &Lab, agent: AgentId, role: Option<&'static str>| {
        let (listener, store, bytes, sha) = (
            lab.listener.clone(),
            lab.store.clone(),
            bytes.clone(),
            sha.clone(),
        );
        async move {
            let person = person_as(&store, &agent, role).await;
            let install = saved_install(&store, &agent, &person.person_id, &bytes).await;
            assert_eq!(install.sha256(), sha);
            let installed = tokio::time::timeout(
                SOON,
                listener.install_loop_for_person(&person, &agent, install),
            )
            .await
            .expect("the install was answered in time");
            (person, installed)
        }
    };

    // No `loop` stated: neither line is asked, though the ceiling names both.
    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &TEN, false).await;
    assert_eq!(lab.listener.takes_loops(&karl.id), Some(false));
    let (person, installed) = ask(&lab, karl.id.clone(), Some("operator")).await;
    assert!(
        matches!(&installed, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "install-loop"),
        "{installed:?}"
    );
    let read = tokio::time::timeout(SOON, lab.listener.read_loop_for_person(&person, &karl.id))
        .await
        .expect("the read was answered in time");
    assert!(
        matches!(&read, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "read-loop"),
        "{read:?}"
    );
    nothing_sent(&mut fake).await;
    let records = loop_records(&lab, &karl.id).await;
    assert_eq!(records.len(), 2, "{records:?}");
    for record in &records {
        assert_eq!(
            record.refusal.as_deref(),
            Some("admin-con did not state the loop capability"),
            "{record:?}"
        );
        assert_eq!(record.person_id.as_deref(), Some(person.person_id.as_str()));
    }

    // `loop` stated, the ceiling the eight: neither is asked.
    let otto = lab.register("otto").await;
    let mut fake = admitted(&lab, &otto, &TEN[..8], true).await;
    assert_eq!(lab.listener.takes_loops(&otto.id), Some(true));
    let (_, installed) = ask(&lab, otto.id.clone(), Some("operator")).await;
    assert!(
        matches!(&installed, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "install-loop"),
        "{installed:?}"
    );
    nothing_sent(&mut fake).await;
    let records = loop_records(&lab, &otto.id).await;
    assert_eq!(
        records[0].refusal.as_deref(),
        Some("outside the connection's ceiling")
    );

    // Both carried: a person's grants decide.
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &TEN, true).await;
    let (_, installed) = ask(&lab, ada.id.clone(), None).await;
    assert!(
        matches!(installed, Err(VerbError::NoGrant)),
        "{installed:?}"
    );
    let (observer, installed) = ask(&lab, ada.id.clone(), Some("observer")).await;
    assert!(
        matches!(&installed, Err(VerbError::NotGranted { verb }) if verb == "install-loop"),
        "{installed:?}"
    );
    nothing_sent(&mut fake).await;
    let read = {
        let (listener, agent) = (lab.listener.clone(), ada.id.clone());
        tokio::spawn(async move { listener.read_loop_for_person(&observer, &agent).await })
    };
    let id = match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the read")
    {
        Some(ToClient::ReadLoop { id, principal, .. }) => {
            assert!(matches!(principal, Principal::Person { .. }));
            id
        }
        other => panic!("expected the read, got {other:?}"),
    };
    fake.send(FromClient::Loop {
        id,
        laid: None,
        none: true,
        loops: None,
        outcome: None,
        error: None,
    })
    .await;
    assert!(matches!(
        tokio::time::timeout(SOON, read).await.unwrap().unwrap(),
        Ok(LoopBack::None)
    ));
    let records = loop_records(&lab, &ada.id).await;
    let refusals: Vec<_> = records
        .iter()
        .filter_map(|r| r.refusal.as_deref())
        .collect();
    assert_eq!(
        refusals,
        [
            "no grant on the agent",
            "the roles held on the agent do not carry the verb"
        ]
    );
    let read_first = records
        .iter()
        .find(|r| r.action == "read-loop" && r.answers.is_none() && r.refusal.is_none())
        .expect("the read's first record");
    let outcome = records
        .iter()
        .find(|r| r.answers.as_deref() == Some(read_first.audit_id.as_str()))
        .expect("the read's outcome, as a show's");
    assert_eq!(outcome.outcome.as_deref(), Some("ok"));
}

/// **An install reaches admin-con as saved, and its record names the
/// version, the digest and the size alone** (Spec 7.4, 2.13): the frame
/// carries the person, the digest and the bytes; admin's `loop_installed`
/// naming what was sent is the answer, `ok`; beside the first record stands
/// the install's record, and no record, no install row and no log line
/// carries the wire file's text or its base64.
///
/// Perturbation (measured 2026-12-01): write no install record beside the
/// first, and the record is missing.
#[tokio::test]
async fn an_install_reaches_admin_con_as_saved_and_its_record_names_digest_and_size_alone() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &TEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let (bytes, sha) = wire("# MARKER-of-the-loops-text\nloop = compose()\n");
    let base64 = WireBytes::of(&bytes).0;
    #[cfg(feature = "passkeys")]
    let mark = crate::test_log::global_capture().mark();
    let install = saved_install(&lab.store, &ada.id, &person.person_id, &bytes).await;
    let loop_id = install.loop_id().to_owned();
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .install_loop_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the install")
    {
        Some(ToClient::InstallLoop {
            id,
            principal,
            sha256,
            bytes: sent,
            ..
        }) => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: person.person_id.clone()
                }
            );
            assert_eq!(sha256, sha);
            assert_eq!(sent.decode().unwrap(), bytes, "the bytes as saved");
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(installed(&ada.name, &sha, bytes.len())),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.answer.unwrap()["kind"], "loop_installed");

    let records = loop_records(&lab, &ada.id).await;
    let first = records
        .iter()
        .find(|r| r.answers.is_none() && r.refusal.is_none())
        .expect("the install's first record");
    assert_eq!(first.action, "install-loop");
    let outcome = outcome_of(&lab, &first.audit_id)
        .await
        .expect("the install's outcome");
    assert_eq!(outcome, "ok");
    let rows = lab.store.loop_installs(&ada.id).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].first_record, first.audit_id);
    assert_eq!(rows[0].loop_id, loop_id);
    assert_eq!(rows[0].sha256, sha);
    assert_eq!(rows[0].bytes as usize, bytes.len());
    assert_eq!(rows[0].person_id, person.person_id);
    for needle in ["MARKER-of-the-loops-text", base64.as_str()] {
        let found: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM audit WHERE row_to_json(audit)::text LIKE '%' || $1 || '%') \
             + (SELECT count(*) FROM loop_install WHERE row_to_json(loop_install)::text LIKE '%' || $1 || '%')",
        )
        .bind(needle)
        .fetch_one(&lab.store.pool)
        .await
        .unwrap();
        assert_eq!(found, 0, "no record carries the wire file's text or base64");
    }
    #[cfg(feature = "passkeys")]
    {
        let capture = crate::test_log::global_capture();
        for needle in ["MARKER-of-the-loops-text", base64.as_str()] {
            assert!(
                !capture
                    .logged(mark, &[needle], Duration::from_millis(300))
                    .await,
                "no log line carries the wire file's text or base64"
            );
        }
    }
}

/// **An answer that disagrees with what was sent is refused at the door**
/// (Spec 7.4): a `loop_installed` naming another digest, and a laid loop
/// whose bytes are not the digest it names, are each the peer's protocol
/// violation, refused as malformed, the connection closed and the ask's
/// first record left without an outcome.
///
/// Perturbations (each measured 2026-12-01): take an install's answer
/// without checking it names what was sent, and the first row is answered;
/// drop the read's digest check at the door, and the second is.
#[tokio::test]
async fn an_answer_that_disagrees_with_what_was_sent_is_refused_at_the_door() {
    let Some(lab) = Lab::open().await else { return };
    let (bytes, _) = wire("loop = 1\n");
    let (_, other) = wire("loop = 2\n");

    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &TEN, true).await;
    let person = person_as(&lab.store, &karl.id, Some("operator")).await;
    let install = saved_install(&lab.store, &karl.id, &person.person_id, &bytes).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .install_loop_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match tokio::time::timeout(SOON, fake.recv()).await.unwrap() {
        Some(ToClient::InstallLoop { id, .. }) => id,
        other => panic!("expected the install, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(installed(&karl.name, &other, bytes.len())),
        error: None,
    })
    .await;
    fake.expect_refusal_frame(Refusal::Malformed).await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_err(), "{answered:?}");
    let records = loop_records(&lab, &karl.id).await;
    assert_eq!(records.len(), 1, "the first alone, no outcome: {records:?}");

    let otto = lab.register("otto").await;
    let mut fake = admitted(&lab, &otto, &TEN, true).await;
    let person = person_as(&lab.store, &otto.id, Some("operator")).await;
    let asked = {
        let (listener, agent) = (lab.listener.clone(), otto.id.clone());
        tokio::spawn(async move { listener.read_loop_for_person(&person, &agent).await })
    };
    let id = match tokio::time::timeout(SOON, fake.recv()).await.unwrap() {
        Some(ToClient::ReadLoop { id, .. }) => id,
        other => panic!("expected the read, got {other:?}"),
    };
    fake.send(FromClient::Loop {
        id,
        laid: Some(LaidLoop {
            sha256: other.clone(),
            laid: "2026-12-01T03:00:00Z".into(),
            bytes: WireBytes::of(&bytes),
            name: None,
            max_decodes: None,
        }),
        none: false,
        loops: None,
        outcome: None,
        error: None,
    })
    .await;
    fake.expect_refusal_frame(Refusal::Malformed).await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_err(), "{answered:?}");
    let records = loop_records(&lab, &otto.id).await;
    assert_eq!(records.len(), 1, "the first alone, no outcome: {records:?}");
}

/// **A read answers what is laid, or admin's refusal, audited as `show`
/// is** (Spec 7.4): a laid loop is read back with its bytes, digest and
/// `laid`, `ok`; admin's refusal is carried as the refusal, `failed`; a
/// fault the service's `not_granted` is carried as a fault, `failed`.
/// Perturbation (measured 2026-12-01): audit a read's refusal as what it
/// found, and the refusal is recorded `ok`.
#[tokio::test]
async fn a_read_answers_what_is_laid_or_the_refusal_audited_as_show_is() {
    let Some(lab) = Lab::open().await else { return };
    let (bytes, sha) = wire("loop = 1\n");
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &TEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let refusal = VerbOutcome {
        verb: "read-loop".into(),
        agent: ada.name.clone(),
        exit_code: Some(1),
        answer: Some(json!({"kind": "config_invalid", "member": "loop"})),
        raw_stdout: None,
        stderr: None,
        took: None,
    };
    let fault = VerbFault {
        kind: VerbFault::NOT_GRANTED.into(),
        message: "the service's grant does not carry read-loop".into(),
    };
    let answers = [
        FromClient::Loop {
            id: 0,
            laid: Some(LaidLoop {
                sha256: sha.clone(),
                laid: "2026-12-01T03:00:00Z".into(),
                bytes: WireBytes::of(&bytes),
                name: None,
                max_decodes: None,
            }),
            none: false,
            loops: None,
            outcome: None,
            error: None,
        },
        FromClient::Loop {
            id: 0,
            laid: None,
            none: false,
            loops: None,
            outcome: Some(refusal),
            error: None,
        },
        FromClient::Loop {
            id: 0,
            laid: None,
            none: false,
            loops: None,
            outcome: None,
            error: Some(fault),
        },
    ];
    let mut read = Vec::new();
    for answer in answers {
        let asked = {
            let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
            tokio::spawn(async move { listener.read_loop_for_person(&person, &agent).await })
        };
        let id = match tokio::time::timeout(SOON, fake.recv()).await.unwrap() {
            Some(ToClient::ReadLoop { id, .. }) => id,
            other => panic!("expected the read, got {other:?}"),
        };
        let FromClient::Loop {
            laid,
            none,
            outcome,
            error,
            ..
        } = answer
        else {
            unreachable!()
        };
        fake.send(FromClient::Loop {
            id,
            laid,
            none,
            loops: None,
            outcome,
            error,
        })
        .await;
        read.push(tokio::time::timeout(SOON, asked).await.unwrap().unwrap());
    }
    match &read[0] {
        Ok(LoopBack::Laid {
            sha256,
            laid,
            bytes: back,
            ..
        }) => {
            assert_eq!(sha256, &sha);
            assert_eq!(laid, "2026-12-01T03:00:00Z");
            assert_eq!(back, &bytes);
        }
        other => panic!("{other:?}"),
    }
    assert!(
        matches!(&read[1], Ok(LoopBack::Refused(o)) if o.exit_code == Some(1)),
        "{:?}",
        read[1]
    );
    assert!(
        matches!(&read[2], Err(VerbError::Fault(f)) if f.kind == VerbFault::NOT_GRANTED),
        "{:?}",
        read[2]
    );
    let mut outcomes = Vec::new();
    for first in loop_records(&lab, &ada.id)
        .await
        .into_iter()
        .filter(|r| r.answers.is_none() && r.refusal.is_none())
    {
        outcomes.push(outcome_of(&lab, &first.audit_id).await);
    }
    assert_eq!(
        outcomes,
        [
            Some("ok".to_owned()),
            Some("failed".to_owned()),
            Some("failed".to_owned())
        ]
    );
}

/// **No frame or install logged by `Debug` carries the wire file's text**
/// (Spec 7.4): the bytes on the link name their length alone, and an
/// install its version, digest and size.
///
/// Perturbation (measured 2026-12-01): derive `Debug` on `WireBytes`, and
/// the frame's `Debug` carries the base64.
#[test]
fn no_frame_or_install_logged_by_debug_carries_the_wire_text() {
    let (bytes, sha) = wire("# MARKER-of-the-loops-text\n");
    let base64 = WireBytes::of(&bytes).0;
    let frames = [
        format!(
            "{:?}",
            ToClient::InstallLoop {
                id: 1,
                principal: Principal::Server,
                sha256: sha.clone(),
                bytes: WireBytes::of(&bytes),
                name: None,
                max_decodes: None,
            }
        ),
        format!(
            "{:?}",
            FromClient::Loop {
                id: 1,
                laid: Some(LaidLoop {
                    sha256: sha.clone(),
                    laid: "2026-12-01T03:00:00Z".into(),
                    bytes: WireBytes::of(&bytes),
                    name: None,
                    max_decodes: None,
                }),
                none: false,
                loops: None,
                outcome: None,
                error: None,
            }
        ),
        format!(
            "{:?}",
            LoopInstall::new(LOOP_ID, &sha, bytes.clone()).unwrap()
        ),
    ];
    for line in &frames {
        assert!(!line.contains("MARKER"), "{line}");
        assert!(!line.contains(&base64), "{line}");
    }
    assert!(LoopInstall::new("lp-short", &sha, bytes.clone()).is_err());
    assert!(LoopInstall::new(LOOP_ID, &"0".repeat(64), bytes).is_err());
    assert!(LoopInstall::new(LOOP_ID, &sha, Vec::new()).is_err());
}
