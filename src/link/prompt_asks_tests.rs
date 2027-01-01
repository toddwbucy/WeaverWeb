//! conforms: web-a-persons-prompt-asks-go-through-the-held-ask
//!
//! **The prompt box's four asks at the server** (Spec 7.5, 2.13; the prompt
//! box, child 2): a person's `install_prompt`, `read_prompt`, the save
//! points' listing and `restore_named` are asked only where the person's
//! grants on the agent, the connection's ceiling and its `prompt` capability
//! all carry them. Each has its first record before its frame and its
//! outcome when its answer lands; a seed its digest and length beside the
//! first and never the prompt's text, a named restore its save point; and
//! every answer is checked at the door against what was sent and the
//! contract's shape. Fake admin-cons drive a real listener, as
//! `link::tests` does.
//!
//! Every perturbation below names its guard, and was measured with the
//! guard removed, per Spec section 9.

use super::admin_service::{self, PromptUnfit};
use super::frames::{
    FromClient, KeptPrompt, Plane, Principal, Refusal, ToClient, UnkeptPrompt, UnknownPrompt,
    VerbFault, VerbOutcome, WireBytes, capability,
};
use super::listener::VerbError;
use super::prompt_box::{PromptBack, PromptInstall, SaveHow, SaveName, SavePoints, SavePointsBack};
use super::tests::{Fake, Lab, Registered, SOON, person_as, position, show_answer};
use crate::store::AgentId;
use serde_json::json;
use std::time::Duration;

/// The fifteen lines of the operator contract's version 4.
const FIFTEEN: [&str; 15] = [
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
    "seed",
    "read-prompt",
    "list-save-points",
];

/// A save point's published name, of the transcript's shape.
const SAVE_POINT: &str = "0003-20261204T231500Z.save-point";
/// The save point's digest, as admin's `RestoreNamed` names it.
const DIGEST: &str = "3f0a5c1e9b7d24680acebd13579f2468ace0bdf13579bdf2468ace013579bdf2";

/// admin-con with `ceiling`, stating `prompt` where `prompts` says so,
/// admitted: its admission's `show` answered and landed, the replay caught
/// up.
async fn admitted(lab: &Lab, agent: &Registered, ceiling: &[&str], prompts: bool) -> Fake {
    let mut fake = lab.connect(&agent.admin).await;
    let mut capabilities = vec![
        capability::CLOSE_SHOW.to_owned(),
        capability::LOOP.to_owned(),
        capability::GATE.to_owned(),
    ];
    if prompts {
        capabilities.push(capability::PROMPT.to_owned());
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

/// One audit record, as the tests read it.
#[derive(Debug, Clone)]
struct Record {
    audit_id: String,
    person_id: Option<String>,
    action: String,
    answers: Option<String>,
    refusal: Option<String>,
}

/// An audit row as read: identity, person, action, what it answers, refusal.
type Row = (
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
);

/// Every audit record of the prompt box's lines on the agent, oldest first.
async fn records(lab: &Lab, agent: &AgentId) -> Vec<Record> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT audit_id, person_id, action, answers, refusal FROM audit \
             WHERE target_id = $1 AND principal = 'person' \
             AND action IN ('seed', 'read-prompt', 'list-save-points', 'restore') \
             ORDER BY at, audit_id",
    )
    .bind(agent.as_str())
    .fetch_all(&lab.store.pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(audit_id, person_id, action, answers, refusal)| Record {
            audit_id,
            person_id,
            action,
            answers,
            refusal,
        })
        .collect()
}

/// The first records alone: neither a refusal nor an outcome.
fn firsts(records: &[Record]) -> Vec<&Record> {
    records
        .iter()
        .filter(|r| r.answers.is_none() && r.refusal.is_none())
        .collect()
}

/// The outcome answering `first`, once written, or `None` where none is
/// written within the wait.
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

/// admin's answer to `verb` at exit `code`, its object `answer`.
fn ran(agent: &str, verb: &str, code: i32, answer: serde_json::Value) -> VerbOutcome {
    VerbOutcome {
        verb: verb.into(),
        agent: agent.into(),
        exit_code: Some(code),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

/// A listing of two lines: an older one published and loadable, holding no
/// prompt, and the latest named, holding a prompt, not loadable.
fn listing(prompt: &str) -> serde_json::Value {
    json!({
        "kind": "save_points",
        "lines": [
            {"name": "0001-20261201T100000Z.save-point", "sha256": "a".repeat(64),
             "ordinal": 1, "taken": "2026-12-01T10:00:00Z", "how": "published",
             "prompt": null, "loadable": true},
            {"name": SAVE_POINT, "sha256": "b".repeat(64), "ordinal": 3,
             "taken": "2026-12-04T23:15:00Z", "how": "named", "prompt": prompt,
             "loadable": "its file does not digest to its line"}
        ],
        "cut": 3
    })
}

/// A prompt frame of exactly one member, answering `id`.
fn prompt_frame(id: u64, member: PromptMember) -> FromClient {
    let mut frame = FromClient::Prompt {
        id,
        kept: None,
        none: false,
        unkept: None,
        unknown: None,
        outcome: None,
        error: None,
    };
    if let FromClient::Prompt {
        kept,
        none,
        unkept,
        unknown,
        outcome,
        error,
        ..
    } = &mut frame
    {
        match member {
            PromptMember::Kept(k) => *kept = Some(Box::new(k)),
            PromptMember::None => *none = true,
            PromptMember::Unkept(u) => *unkept = Some(Box::new(u)),
            PromptMember::Unknown(u) => *unknown = Some(Box::new(u)),
            PromptMember::Outcome(o) => *outcome = Some(o),
            PromptMember::Fault(f) => *error = Some(f),
        }
    }
    frame
}

enum PromptMember {
    Kept(KeptPrompt),
    None,
    Unkept(UnkeptPrompt),
    Unknown(UnknownPrompt),
    Outcome(VerbOutcome),
    Fault(VerbFault),
}

/// The id of the next frame, which must be of `what`'s shape.
async fn next_id(fake: &mut Fake, what: &str) -> u64 {
    match tokio::time::timeout(SOON, fake.recv())
        .await
        .unwrap_or_else(|_| panic!("expected the {what} in time"))
    {
        Some(ToClient::InstallPrompt { id, .. }) if what == "install" => id,
        Some(ToClient::ReadPrompt { id, .. }) if what == "read" => id,
        Some(ToClient::RestoreNamed { id, .. }) if what == "restore" => id,
        Some(ToClient::Verb { id, verb, .. }) if what == verb => id,
        other => panic!("expected the {what}, got {other:?}"),
    }
}

/// **A prompt ask is sent only where the ceiling, the capability and the
/// grant carry it** (Spec 7.5, 8, 2.13): a connection that did not state
/// `prompt` is asked none of the four though its ceiling names their lines,
/// and still a plain `restore`; a ceiling of the twelve is asked no seed
/// though the connection stated `prompt`; a person with no grant is refused
/// as for an unknown agent, an observer's seed and named restore as not
/// granted, while an observer's read and listing are sent. Each refusal is
/// one record naming its reason.
///
/// Perturbations (each measured 2026-12-05): drop the `prompt` capability's
/// check in `connection_check`, and the first connection is sent the seed;
/// ask a named restore without needing `prompt`, and the first connection
/// is sent it; let a seed's grant be `read-prompt`'s, and the observer's
/// seed is sent.
#[tokio::test]
async fn a_prompt_ask_is_sent_only_where_the_ceiling_the_capability_and_the_grant_carry_it() {
    let Some(lab) = Lab::open().await else { return };
    let install = || PromptInstall::new("You are careful.\n").unwrap();
    let name = || SaveName::new(SAVE_POINT).unwrap();

    // No `prompt` stated: none of the four is asked, a plain restore is.
    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &FIFTEEN, false).await;
    assert_eq!(lab.listener.takes_prompts(&karl.id), Some(false));
    let person = person_as(&lab.store, &karl.id, Some("operator")).await;
    let l = &lab.listener;
    let refusals = [
        (
            l.install_prompt_for_person(&person, &karl.id, install())
                .await
                .err(),
            "seed",
        ),
        (
            l.read_prompt_for_person(&person, &karl.id).await.err(),
            "read-prompt",
        ),
        (
            l.save_points_for_person(&person, &karl.id).await.err(),
            "list-save-points",
        ),
        (
            l.restore_named_for_person(&person, &karl.id, name())
                .await
                .err(),
            "restore",
        ),
    ];
    for (refused, line) in refusals {
        assert!(
            matches!(&refused, Some(VerbError::OutsideCeiling { verb, .. }) if verb == line),
            "{line}: {refused:?}"
        );
    }
    nothing_sent(&mut fake).await;
    let recorded = records(&lab, &karl.id).await;
    assert_eq!(recorded.len(), 4, "{recorded:?}");
    for record in &recorded {
        assert_eq!(
            record.refusal.as_deref(),
            Some("admin-con did not state the prompt capability"),
            "{record:?}"
        );
        assert_eq!(record.person_id.as_deref(), Some(person.person_id.as_str()));
    }
    let restore = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), person.clone());
        tokio::spawn(async move { listener.verb_for_person(&person, &agent, "restore").await })
    };
    match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the plain restore")
    {
        Some(ToClient::Verb { id, verb, .. }) if verb == "restore" => {
            fake.send(FromClient::Verb {
                id,
                outcome: Some(ran(&karl.name, "restore", 0, json!({"kind": "restored"}))),
                error: None,
            })
            .await;
        }
        other => panic!("expected the plain restore as a verb, got {other:?}"),
    }
    let done = tokio::time::timeout(SOON, restore)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.exit_code, Some(0), "a plain restore needs no prompt");

    // `prompt` stated, the ceiling the twelve: no seed is asked.
    let otto = lab.register("otto").await;
    let mut fake = admitted(&lab, &otto, &FIFTEEN[..12], true).await;
    assert_eq!(lab.listener.takes_prompts(&otto.id), Some(true));
    let person = person_as(&lab.store, &otto.id, Some("operator")).await;
    let seeded = lab
        .listener
        .install_prompt_for_person(&person, &otto.id, install())
        .await;
    assert!(
        matches!(&seeded, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "seed"),
        "{seeded:?}"
    );
    nothing_sent(&mut fake).await;
    assert_eq!(
        records(&lab, &otto.id).await[0].refusal.as_deref(),
        Some("outside the connection's ceiling")
    );

    // All carried: a person's grants decide.
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &FIFTEEN, true).await;
    let nobody = person_as(&lab.store, &ada.id, None).await;
    let seeded = lab
        .listener
        .install_prompt_for_person(&nobody, &ada.id, install())
        .await;
    assert!(matches!(seeded, Err(VerbError::NoGrant)), "{seeded:?}");
    let observer = person_as(&lab.store, &ada.id, Some("observer")).await;
    let seeded = lab
        .listener
        .install_prompt_for_person(&observer, &ada.id, install())
        .await;
    assert!(
        matches!(&seeded, Err(VerbError::NotGranted { verb }) if verb == "seed"),
        "{seeded:?}"
    );
    let named = lab
        .listener
        .restore_named_for_person(&observer, &ada.id, name())
        .await;
    assert!(
        matches!(&named, Err(VerbError::NotGranted { verb }) if verb == "restore"),
        "{named:?}"
    );
    nothing_sent(&mut fake).await;
    let read = {
        let (listener, agent, observer) = (lab.listener.clone(), ada.id.clone(), observer.clone());
        tokio::spawn(async move { listener.read_prompt_for_person(&observer, &agent).await })
    };
    let id = match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the read")
    {
        Some(ToClient::ReadPrompt { id, principal }) => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: observer.person_id.clone()
                }
            );
            id
        }
        other => panic!("expected the read, got {other:?}"),
    };
    fake.send(prompt_frame(id, PromptMember::None)).await;
    assert!(matches!(
        tokio::time::timeout(SOON, read).await.unwrap().unwrap(),
        Ok(PromptBack::None)
    ));
    let listed = {
        let (listener, agent, observer) = (lab.listener.clone(), ada.id.clone(), observer.clone());
        tokio::spawn(async move { listener.save_points_for_person(&observer, &agent).await })
    };
    let id = next_id(&mut fake, "list-save-points").await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "list-save-points",
            0,
            json!({"kind": "save_points", "lines": []}),
        )),
        error: None,
    })
    .await;
    match tokio::time::timeout(SOON, listed).await.unwrap().unwrap() {
        Ok(SavePointsBack::Listed(listed)) => {
            assert!(
                listed.lines.is_empty() && listed.cut.is_none(),
                "{listed:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    let recorded = records(&lab, &ada.id).await;
    let refused: Vec<_> = recorded
        .iter()
        .filter_map(|r| r.refusal.as_deref())
        .collect();
    assert_eq!(
        refused,
        [
            "no grant on the agent",
            "the roles held on the agent do not carry the verb",
            "the roles held on the agent do not carry the verb"
        ]
    );
    for first in firsts(&recorded) {
        assert_eq!(
            outcome_of(&lab, &first.audit_id).await.as_deref(),
            Some("ok"),
            "{first:?}"
        );
    }
}

/// **A seed reaches admin-con as written, and its record names the digest
/// and the length alone** (Spec 7.5, 2.13; the Planner's ruling of
/// 2026-12-05): the frame carries the person, the digest and the bytes,
/// line breaks as received; admin's `prompt_seeded` naming what was sent is
/// the answer, `ok`; beside the first record stands the seed's record, and
/// no record, no seed row and no log line carries the prompt's text or its
/// base64.
///
/// Perturbation (measured 2026-12-05): write no record beside a seed's
/// first, and the record is missing.
#[tokio::test]
async fn a_seed_reaches_admin_con_as_written_and_its_record_names_digest_and_length_alone() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let text = "You are MARKER-of-the-prompts-text.\r\nAnswer \"briefly\".\r\n";
    let bytes = text.as_bytes().to_vec();
    let sha = admin_service::sha256_hex(&bytes);
    let base64 = WireBytes::of(&bytes).0;
    #[cfg(feature = "passkeys")]
    let mark = crate::test_log::global_capture().mark();
    let install = PromptInstall::new(text).unwrap();
    assert_eq!(
        (install.sha256(), install.size()),
        (sha.as_str(), bytes.len())
    );
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .install_prompt_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the seed")
    {
        Some(ToClient::InstallPrompt {
            id,
            principal,
            sha256,
            bytes: sent,
        }) => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: person.person_id.clone()
                }
            );
            assert_eq!(sha256, sha);
            assert_eq!(sent.decode().unwrap(), bytes, "the bytes as written");
            id
        }
        other => panic!("expected the seed, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "seed",
            0,
            json!({"kind": "prompt_seeded", "sha256": sha, "bytes": bytes.len(), "save_point": SAVE_POINT}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.answer.unwrap()["kind"], "prompt_seeded");

    let recorded = records(&lab, &ada.id).await;
    let first = firsts(&recorded)[0].clone();
    assert_eq!(first.action, "seed");
    assert_eq!(
        outcome_of(&lab, &first.audit_id).await.as_deref(),
        Some("ok")
    );
    let rows = lab.store.prompt_installs(&ada.id).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].first_record, first.audit_id);
    assert_eq!(rows[0].sha256, sha);
    assert_eq!(rows[0].bytes as usize, bytes.len());
    assert_eq!(rows[0].person_id, person.person_id);
    for needle in ["MARKER-of-the-prompts-text", base64.as_str()] {
        let found: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM audit WHERE row_to_json(audit)::text LIKE '%' || $1 || '%') \
             + (SELECT count(*) FROM prompt_install WHERE row_to_json(prompt_install)::text LIKE '%' || $1 || '%')",
        )
        .bind(needle)
        .fetch_one(&lab.store.pool)
        .await
        .unwrap();
        assert_eq!(found, 0, "no record carries the prompt's text or base64");
    }
    #[cfg(feature = "passkeys")]
    {
        let capture = crate::test_log::global_capture();
        for needle in ["MARKER-of-the-prompts-text", base64.as_str()] {
            assert!(
                !capture
                    .logged(mark, &[needle], Duration::from_millis(300))
                    .await,
                "no log line carries the prompt's text or base64"
            );
        }
    }
}

/// **A named restore reaches admin-con, and its record names the save
/// point** (Spec 7.5, 2.13): the frame carries the person and the name; its
/// first record's action is `restore`, the line it runs, and beside it the
/// named restore's record says which save point was asked for; admin's
/// `restore_named` is the answer, `ok`, naming the line asked by its name
/// and its digest, so one asked by either is taken.
///
/// Perturbations (measured 2026-12-05): write no record beside a named
/// restore's first, and the record is missing; compare the value asked to
/// the answer's name alone, and the restore asked by digest is refused.
#[tokio::test]
async fn a_named_restore_reaches_admin_con_and_its_record_names_the_save_point() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .restore_named_for_person(&person, &agent, SaveName::new(SAVE_POINT).unwrap())
                .await
        })
    };
    let id = match tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("the restore")
    {
        Some(ToClient::RestoreNamed {
            id,
            principal,
            save_point,
        }) => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: person.person_id.clone()
                }
            );
            assert_eq!(save_point, SAVE_POINT);
            id
        }
        other => panic!("expected the restore, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "restore",
            0,
            json!({"kind": "restore_named", "save_point": DIGEST, "name": SAVE_POINT}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(done.exit_code, Some(0));
    let recorded = records(&lab, &ada.id).await;
    let first = firsts(&recorded)[0].clone();
    assert_eq!(first.action, "restore");
    assert_eq!(
        outcome_of(&lab, &first.audit_id).await.as_deref(),
        Some("ok")
    );
    let rows = lab.store.restores_named(&ada.id).await.unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].first_record, first.audit_id);
    assert_eq!(rows[0].save_point, SAVE_POINT);
    assert_eq!(rows[0].person_id, person.person_id);

    // **Asked by its digest**, the same answer names the value asked as
    // its `save_point`, and is taken.
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .restore_named_for_person(&person, &agent, SaveName::new(DIGEST).unwrap())
                .await
        })
    };
    let id = next_id(&mut fake, "restore").await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "restore",
            0,
            json!({"kind": "restore_named", "save_point": DIGEST, "name": SAVE_POINT}),
        )),
        error: None,
    })
    .await;
    let done = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        done.exit_code,
        Some(0),
        "a restore asked by digest is taken"
    );
}

/// **One companion table closed to writes** by `lock`, until the returned
/// transaction ends: an insert into it waits, and reads of it go on. Of
/// this module's tables only the listener's own asks write, and one lab runs
/// at a time, so no other test waits on it.
async fn writes_held(lab: &Lab, lock: &'static str) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut held = lab.store.pool.begin().await.unwrap();
    sqlx::query(lock).execute(&mut *held).await.unwrap();
    held
}

/// Wait until a write of `table` stands at its lock, not granted: the ask
/// has reached the record beside its first.
async fn write_waits(lab: &Lab, table: &str) {
    let until = tokio::time::Instant::now() + SOON;
    loop {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks l JOIN pg_database d ON d.oid = l.database \
             WHERE d.datname = current_database() AND l.locktype = 'relation' \
             AND l.relation = $1::text::regclass AND NOT l.granted",
        )
        .bind(table)
        .fetch_one(&lab.store.pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "no write of {table} ever waited for the lock"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **A seed's record stands before its frame reaches admin-con** (Spec 7.5,
/// 2.13): while the write of the record beside the first is held at its
/// table's lock, no frame reaches admin-con; once it is let go the seed
/// arrives, and the record stands as the frame is received, before any
/// answer.
///
/// Perturbation: send the frame before the record beside the first is
/// written, or write that record without waiting for it, and the seed
/// arrives while the write is held.
#[tokio::test]
async fn a_seeds_record_stands_before_its_frame_reaches_admin_con() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let install = PromptInstall::new("You are careful.\n").unwrap();
    let (sha, size) = (install.sha256().to_owned(), install.size());
    let held = writes_held(
        &lab,
        "LOCK TABLE prompt_install IN SHARE ROW EXCLUSIVE MODE",
    )
    .await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .install_prompt_for_person(&person, &agent, install)
                .await
        })
    };
    write_waits(&lab, "prompt_install").await;
    nothing_sent(&mut fake).await;
    held.rollback().await.unwrap();

    let id = next_id(&mut fake, "install").await;
    let rows = lab.store.prompt_installs(&ada.id).await.unwrap();
    assert_eq!(rows.len(), 1, "the record stands at the frame: {rows:?}");
    assert_eq!(rows[0].sha256, sha);
    assert_eq!(rows[0].person_id, person.person_id);
    let recorded = records(&lab, &ada.id).await;
    assert_eq!(rows[0].first_record, firsts(&recorded)[0].audit_id);

    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "seed",
            0,
            json!({"kind": "prompt_seeded", "sha256": sha, "bytes": size, "save_point": SAVE_POINT}),
        )),
        error: None,
    })
    .await;
    tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

/// **A named restore's record stands before its frame reaches admin-con**
/// (Spec 7.5, 2.13): while the write of the record beside the first is held
/// at its table's lock, no frame reaches admin-con; once it is let go the
/// restore arrives, and the record stands as the frame is received, before
/// any answer.
///
/// Perturbation: send the frame before the record beside the first is
/// written, or write that record without waiting for it, and the restore
/// arrives while the write is held.
#[tokio::test]
async fn a_named_restores_record_stands_before_its_frame_reaches_admin_con() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let held = writes_held(&lab, "LOCK TABLE restore_named IN SHARE ROW EXCLUSIVE MODE").await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move {
            listener
                .restore_named_for_person(&person, &agent, SaveName::new(SAVE_POINT).unwrap())
                .await
        })
    };
    write_waits(&lab, "restore_named").await;
    nothing_sent(&mut fake).await;
    held.rollback().await.unwrap();

    let id = next_id(&mut fake, "restore").await;
    let rows = lab.store.restores_named(&ada.id).await.unwrap();
    assert_eq!(rows.len(), 1, "the record stands at the frame: {rows:?}");
    assert_eq!(rows[0].save_point, SAVE_POINT);
    assert_eq!(rows[0].person_id, person.person_id);
    let recorded = records(&lab, &ada.id).await;
    assert_eq!(rows[0].first_record, firsts(&recorded)[0].audit_id);

    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &ada.name,
            "restore",
            0,
            json!({"kind": "restore_named", "save_point": DIGEST, "name": SAVE_POINT}),
        )),
        error: None,
    })
    .await;
    tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}

/// **An answer outside the contract or what was sent is refused at the
/// door** (Spec 7.5): a `prompt_seeded` naming another digest, a kept
/// prompt whose bytes are not the digest it names, a listing whose ordinals
/// do not rise, a `restore_named` naming no save point or another save
/// point than the one asked, and a read of the prompt answered by a `verb`
/// frame are each the peer's protocol
/// violation, refused as malformed, the connection closed and the ask's
/// first record left without an outcome.
///
/// Perturbations (each measured 2026-12-05): take a seed's answer without
/// checking it names what was sent, and the first is answered; drop the
/// kept prompt's digest check at the door, and the second is; drop the
/// ordinals' order, and the third is; take a verb frame as a read's
/// answer, and the fifth is; take any save point a `restore_named` names,
/// and the sixth is.
#[tokio::test]
async fn an_answer_outside_the_contract_or_what_was_sent_is_refused_at_the_door() {
    let Some(lab) = Lab::open().await else { return };
    let text = "You are careful.\n";
    let other = admin_service::sha256_hex(b"You are not.\n");
    let mut misordered = listing(&other);
    misordered["lines"][1]["ordinal"] = json!(1);

    for (name, case) in [
        ("karl", 0),
        ("otto", 1),
        ("ada", 2),
        ("bea", 3),
        ("cid", 4),
        ("dov", 5),
    ] {
        let agent = lab.register(name).await;
        let mut fake = admitted(&lab, &agent, &FIFTEEN, true).await;
        let person = person_as(&lab.store, &agent.id, Some("operator")).await;
        let (listener, id_, person_) = (lab.listener.clone(), agent.id.clone(), person.clone());
        let asked = tokio::spawn(async move {
            match case {
                0 => listener
                    .install_prompt_for_person(&person_, &id_, PromptInstall::new(text).unwrap())
                    .await
                    .map(|_| ()),
                1 | 4 => listener
                    .read_prompt_for_person(&person_, &id_)
                    .await
                    .map(|_| ()),
                2 => listener
                    .save_points_for_person(&person_, &id_)
                    .await
                    .map(|_| ()),
                _ => listener
                    .restore_named_for_person(&person_, &id_, SaveName::new(SAVE_POINT).unwrap())
                    .await
                    .map(|_| ()),
            }
        });
        let answer = match case {
            0 => {
                let id = next_id(&mut fake, "install").await;
                FromClient::Verb {
                    id,
                    outcome: Some(ran(
                        &agent.name,
                        "seed",
                        0,
                        json!({"kind": "prompt_seeded", "sha256": other, "bytes": text.len(), "save_point": SAVE_POINT}),
                    )),
                    error: None,
                }
            }
            1 => {
                let id = next_id(&mut fake, "read").await;
                prompt_frame(
                    id,
                    PromptMember::Kept(KeptPrompt {
                        sha256: other.clone(),
                        save_point: SAVE_POINT.into(),
                        bytes: WireBytes::of(text.as_bytes()),
                    }),
                )
            }
            2 => {
                let id = next_id(&mut fake, "list-save-points").await;
                FromClient::Verb {
                    id,
                    outcome: Some(ran(&agent.name, "list-save-points", 0, misordered.clone())),
                    error: None,
                }
            }
            // **A read of the prompt answered by a verb frame**: a read is
            // answered by its own frame alone.
            4 => {
                let id = next_id(&mut fake, "read").await;
                FromClient::Verb {
                    id,
                    outcome: Some(ran(
                        &agent.name,
                        "read-prompt",
                        0,
                        json!({"kind": "no_prompt"}),
                    )),
                    error: None,
                }
            }
            // **A named restore answered naming another save point**:
            // admin's `RestoreNamed` (WeaverAgent's
            // `crates/weaver-types/src/wire.rs` at `b3ab595b`) names the
            // line asked by its name and its digest.
            5 => {
                let id = next_id(&mut fake, "restore").await;
                FromClient::Verb {
                    id,
                    outcome: Some(ran(
                        &agent.name,
                        "restore",
                        0,
                        json!({"kind": "restore_named", "save_point": other, "name": "0001-other.save-point"}),
                    )),
                    error: None,
                }
            }
            _ => {
                let id = next_id(&mut fake, "restore").await;
                FromClient::Verb {
                    id,
                    outcome: Some(ran(
                        &agent.name,
                        "restore",
                        0,
                        json!({"kind": "restore_named"}),
                    )),
                    error: None,
                }
            }
        };
        fake.send(answer).await;
        fake.expect_refusal_frame(Refusal::Malformed).await;
        let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
        assert!(answered.is_err(), "case {case}: {answered:?}");
        let recorded = records(&lab, &agent.id).await;
        assert_eq!(
            recorded.len(),
            1,
            "case {case}: the first alone: {recorded:?}"
        );
    }
}

/// **The door reads a kept prompt within the read's bound** (the Planner's
/// ruling of 2026-12-05): a prompt the agent keeps past what this server
/// installs, 40,000 bytes, is taken whole; the read's bound is 262,144.
///
/// Perturbation (measured 2026-12-05): judge a kept prompt by the install's
/// bound at the door, and the read is refused as malformed.
#[tokio::test]
async fn the_door_reads_a_kept_prompt_within_the_reads_bound() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &karl.id, Some("operator")).await;
    let text = "k".repeat(40_000);
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), person.clone());
        tokio::spawn(async move { listener.read_prompt_for_person(&person, &agent).await })
    };
    let id = next_id(&mut fake, "read").await;
    fake.send(prompt_frame(
        id,
        PromptMember::Kept(KeptPrompt {
            sha256: admin_service::sha256_hex(text.as_bytes()),
            save_point: SAVE_POINT.into(),
            bytes: WireBytes::of(text.as_bytes()),
        }),
    ))
    .await;
    let read = tokio::time::timeout(SOON, asked)
        .await
        .unwrap()
        .unwrap()
        .expect("the kept prompt is read");
    assert!(
        matches!(&read, PromptBack::Kept { text: kept, .. } if *kept == text),
        "{read:?}"
    );
}

/// **`seed`, `read-prompt` and `list-save-points` go only as their own
/// acts** (Spec 7.5), as version 8's `lay-schema` and `install-state` do
/// (Spec 7.9): asked as a plain verb, each is refused before any
/// record or frame, so none skips the capability or the answer's check; a
/// plain `restore` still goes as a verb.
///
/// Perturbations: drop the refusal of a typed line as a plain verb
/// (measured 2026-12-05), and the seed is not refused; drop the move's two
/// from it (measured 2026-12-15), and `lay-schema` is not refused.
#[tokio::test]
async fn the_prompt_lines_are_never_asked_as_plain_verbs() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &karl.id, Some("operator")).await;
    for line in [
        "seed",
        "read-prompt",
        "list-save-points",
        "lay-schema",
        "install-state",
    ] {
        let refused =
            tokio::time::timeout(SOON, lab.listener.verb_for_person(&person, &karl.id, line))
                .await
                .expect("answered at once");
        assert!(
            matches!(&refused, Err(VerbError::Server(why)) if why.contains("its own act")),
            "{line}: {refused:?}"
        );
    }
    nothing_sent(&mut fake).await;
    assert!(records(&lab, &karl.id).await.is_empty(), "no record");
}

/// **A read of the prompt answers its four shapes, and the listing its
/// lines, audited as `show` is** (Spec 7.5): the prompt kept is read back
/// as its text, digest and save point; none, unkept and unknown as
/// themselves; each `ok`. admin's refusal is carried as the refusal,
/// `failed`, and the service's `not_granted` as a fault, `failed`. A
/// listing is read line by line, its order, `how`, prompt, reasons and
/// `cut` kept.
///
/// Perturbation (measured 2026-12-05): audit a read's refusal as what it
/// found, and the refusal is recorded `ok`.
#[tokio::test]
async fn a_read_of_the_prompt_answers_its_four_shapes_and_the_listing_its_lines() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let mut fake = admitted(&lab, &ada, &FIFTEEN, true).await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let text = "You are careful.\r\n";
    let sha = admin_service::sha256_hex(text.as_bytes());
    let members = [
        PromptMember::Kept(KeptPrompt {
            sha256: sha.clone(),
            save_point: SAVE_POINT.into(),
            bytes: WireBytes::of(text.as_bytes()),
        }),
        PromptMember::None,
        PromptMember::Unkept(UnkeptPrompt {
            sha256: sha.clone(),
            save_point: SAVE_POINT.into(),
        }),
        PromptMember::Unknown(UnknownPrompt {
            save_point: SAVE_POINT.into(),
        }),
        PromptMember::Outcome(ran(
            &ada.name,
            "read-prompt",
            1,
            json!({"kind": "config_invalid", "member": "prompt"}),
        )),
        PromptMember::Fault(VerbFault {
            kind: VerbFault::NOT_GRANTED.into(),
            message: "the service's grant does not carry read-prompt".into(),
        }),
    ];
    let mut read = Vec::new();
    for member in members {
        let asked = {
            let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
            tokio::spawn(async move { listener.read_prompt_for_person(&person, &agent).await })
        };
        let id = next_id(&mut fake, "read").await;
        fake.send(prompt_frame(id, member)).await;
        read.push(tokio::time::timeout(SOON, asked).await.unwrap().unwrap());
    }
    assert!(
        matches!(&read[0], Ok(PromptBack::Kept { sha256, save_point, text: back })
            if sha256 == &sha && save_point == SAVE_POINT && back == text),
        "{:?}",
        read[0]
    );
    assert!(matches!(&read[1], Ok(PromptBack::None)), "{:?}", read[1]);
    assert!(
        matches!(&read[2], Ok(PromptBack::Unkept { sha256, .. }) if sha256 == &sha),
        "{:?}",
        read[2]
    );
    assert!(
        matches!(&read[3], Ok(PromptBack::Unknown { save_point }) if save_point == SAVE_POINT),
        "{:?}",
        read[3]
    );
    assert!(
        matches!(&read[4], Ok(PromptBack::Refused(o)) if o.exit_code == Some(1)),
        "{:?}",
        read[4]
    );
    assert!(
        matches!(&read[5], Err(VerbError::Fault(f)) if f.kind == VerbFault::NOT_GRANTED),
        "{:?}",
        read[5]
    );

    let listed = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), person.clone());
        tokio::spawn(async move { listener.save_points_for_person(&person, &agent).await })
    };
    let id = next_id(&mut fake, "list-save-points").await;
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(&ada.name, "list-save-points", 0, listing(&sha))),
        error: None,
    })
    .await;
    let Ok(SavePointsBack::Listed(listed)) =
        tokio::time::timeout(SOON, listed).await.unwrap().unwrap()
    else {
        panic!("the listing was not read");
    };
    assert_eq!(listed.cut, Some(3));
    assert_eq!(listed.lines.len(), 2);
    let (older, latest) = (&listed.lines[0], &listed.lines[1]);
    assert_eq!(
        (older.ordinal, older.how, older.prompt.as_deref()),
        (1, SaveHow::Published, None)
    );
    assert_eq!(older.loadable, Ok(()));
    assert_eq!(latest.name, SAVE_POINT);
    assert_eq!((latest.ordinal, latest.how), (3, SaveHow::Named));
    assert_eq!(latest.prompt.as_deref(), Some(sha.as_str()));
    assert_eq!(
        latest.loadable,
        Err("its file does not digest to its line".to_owned())
    );
    assert_eq!(latest.taken.to_rfc3339(), "2026-12-04T23:15:00+00:00");

    let mut outcomes = Vec::new();
    for first in firsts(&records(&lab, &ada.id).await) {
        outcomes.push(outcome_of(&lab, &first.audit_id).await);
    }
    let ok = || Some("ok".to_owned());
    let failed = || Some("failed".to_owned());
    assert_eq!(outcomes, [ok(), ok(), ok(), ok(), failed(), failed(), ok()]);
}

/// **The two records hold their shapes and are append-only** (Spec 7.5;
/// migration `0051`): a seed past 32,768 bytes, a digest of another shape,
/// and a save point holding a control character are each refused by the
/// store; an update, a delete and a truncate of either table are refused.
///
/// Perturbation (measured 2026-12-05): drop the save point's control
/// character check from the migration, and a save point holding U+0085 is
/// written.
#[tokio::test]
async fn the_two_records_hold_their_shapes_and_are_append_only() {
    let Some(lab) = Lab::open().await else { return };
    let ada = lab.register("ada").await;
    let person = person_as(&lab.store, &ada.id, Some("operator")).await;
    let s = &lab.store;
    let first = |n: u32| format!("au-{n:016x}");
    let sha = "c".repeat(64);
    assert!(
        s.record_prompt_install(&first(1), &ada.id, &person.person_id, &sha, 32_768)
            .await
            .is_ok()
    );
    assert!(
        s.record_prompt_install(&first(2), &ada.id, &person.person_id, &sha, 32_769)
            .await
            .is_err()
    );
    assert!(
        s.record_prompt_install(&first(3), &ada.id, &person.person_id, &sha, 0)
            .await
            .is_err()
    );
    assert!(
        s.record_prompt_install(
            &first(4),
            &ada.id,
            &person.person_id,
            "C".repeat(64).as_str(),
            9
        )
        .await
        .is_err()
    );
    assert!(
        s.record_restore_named(&first(5), &ada.id, &person.person_id, SAVE_POINT)
            .await
            .is_ok()
    );
    for bad in ["", "a\u{1b}b", "a\u{85}b", &"n".repeat(256)] {
        assert!(
            s.record_restore_named(&first(6), &ada.id, &person.person_id, bad)
                .await
                .is_err(),
            "{bad:?}"
        );
    }
    for statement in [
        "UPDATE prompt_install SET bytes = 1",
        "DELETE FROM prompt_install",
        "TRUNCATE prompt_install",
        "UPDATE restore_named SET save_point = 'x'",
        "DELETE FROM restore_named",
        "TRUNCATE restore_named",
    ] {
        let refused = sqlx::query(statement).execute(&s.pool).await;
        assert!(refused.is_err(), "{statement}");
    }
    assert_eq!(s.prompt_installs(&ada.id).await.unwrap().len(), 1);
    assert_eq!(s.restores_named(&ada.id).await.unwrap().len(), 1);
}

/// **What the server asks and reads is judged when it is made** (Spec 7.5):
/// a prompt is checked by the carried length's rule, a save point's name by
/// its shape, and a listing's lines by the contract's; neither an install's
/// nor a read's `Debug` carries the prompt's text.
///
/// Perturbation (measured 2026-12-05): print the kept text in
/// `PromptBack`'s `Debug`, and the marker is found; bound a reason a line
/// is not loadable to 4096 bytes, and the long reason is refused.
#[test]
fn what_the_server_asks_and_reads_is_judged_when_it_is_made() {
    assert_eq!(PromptInstall::new("").unwrap_err(), PromptUnfit::Empty);
    assert_eq!(
        PromptInstall::new("a\u{1b}b").unwrap_err(),
        PromptUnfit::ControlCharacter
    );
    assert_eq!(
        PromptInstall::new(&"\n".repeat(16_385)).unwrap_err(),
        PromptUnfit::PastBound { carried: 32_770 }
    );
    let install = PromptInstall::new("MARKER-of-the-prompts-text").unwrap();
    assert!(!format!("{install:?}").contains("MARKER"));
    let back = PromptBack::Kept {
        sha256: install.sha256().to_owned(),
        save_point: SAVE_POINT.into(),
        text: "MARKER-of-the-prompts-text".into(),
    };
    assert!(!format!("{back:?}").contains("MARKER"), "{back:?}");

    assert!(SaveName::new(SAVE_POINT).is_ok());
    assert!(SaveName::new(&"f".repeat(64)).is_ok());
    for bad in ["", "a\nb", "a\u{9f}b", &"n".repeat(256)] {
        assert!(SaveName::new(bad).is_err(), "{bad:?}");
    }

    let good = listing(&"d".repeat(64));
    assert!(SavePoints::of(&good).is_ok());
    let spoil = |path: &[&str], value: serde_json::Value| {
        let mut spoiled = good.clone();
        let mut at = &mut spoiled;
        for key in &path[..path.len() - 1] {
            at = match key.parse::<usize>() {
                Ok(i) => &mut at[i],
                Err(_) => &mut at[*key],
            };
        }
        at[path[path.len() - 1]] = value;
        SavePoints::of(&spoiled)
    };
    for (path, value) in [
        (&["kind"][..], json!("loop")),
        (&["cut"][..], json!("yes")),
        (&["cut"][..], json!(true)),
        (&["lines"][..], json!({})),
        (&["lines", "0", "name"][..], json!("")),
        (&["lines", "0", "sha256"][..], json!("short")),
        (&["lines", "0", "ordinal"][..], json!(-1)),
        (&["lines", "1", "ordinal"][..], json!(1)),
        (
            &["lines", "0", "taken"][..],
            json!("2026-12-01T10:00:00.5Z"),
        ),
        (&["lines", "0", "taken"][..], json!("2026-12-01 10:00:00")),
        (&["lines", "0", "how"][..], json!("taken")),
        (&["lines", "0", "prompt"][..], json!("short")),
        (&["lines", "0", "loadable"][..], json!(false)),
        (&["lines", "0", "loadable"][..], json!("")),
    ] {
        assert!(spoil(path, value.clone()).is_err(), "{path:?} = {value}");
    }
    // **A reason has no bound of its own** (contract section 8.12): the
    // answer object's 64 KiB is the one bound, so a long reason is listed.
    let long = "r".repeat(8192);
    let listed = spoil(&["lines", "0", "loadable"], json!(long)).unwrap();
    assert_eq!(listed.lines[0].loadable.as_ref().err(), Some(&long));
}
