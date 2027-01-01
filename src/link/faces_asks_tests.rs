//! conforms: web-the-faces-asks-are-carried-from-the-server
//!
//! **The faces' asks at the server** (the operator contract's sections 8.9,
//! 8.18 and 8.19, versions 9 and 10, at WeaverAgent main `1d869a61`): a loop
//! read by name, the list of the laid loops, a loop's removal, a channel's
//! conversation set and the tables' install, each asked only where the
//! person's grants on the agent carry its line, the connection's ceiling
//! grants it and the connection stated the capability the frame needs
//! (`named`, `conversation`, `hold`); each with its first record before its
//! frame, its record beside that first, and its outcome when its answer
//! lands; and each answer checked at the door against the ask. Fake
//! admin-cons drive a real listener, as `link::tests` does.
//!
//! Every perturbation below names its guard, and was measured with the guard
//! removed.

use super::admin_service::{self, ListedLoop, sha256_hex};
use super::frames::{
    FromClient, LaidLoop, Plane, Principal, Refusal, ToClient, VerbOutcome, WireBytes, capability,
};
use super::listener::{ConversationSet, LoopBack, LoopsBack, VerbError};
use super::state_install::TablesInstall;
use super::tests::{Fake, Lab, Registered, SOON, person_as, position, saved_install, show_answer};
use crate::store::AgentId;
use crate::store::audit::SavePointOf;
use crate::store::faces::KeptConversation;
use serde_json::json;
use std::time::Duration;

const LAID: &str = "2026-12-01T03:00:00Z";

/// admin-con with `ceiling` and `capabilities` beside the ones every
/// version 9 service states, admitted: its admission's `show` answered and
/// landed, the replay caught up.
async fn admitted(lab: &Lab, agent: &Registered, ceiling: &[&str], extra: &[&str]) -> Fake {
    let stated: Vec<&str> = STATED.iter().chain(extra).copied().collect();
    admitted_stating(lab, agent, ceiling, &stated).await
}

/// The capabilities every version 9 service states.
const STATED: [&str; 8] = [
    capability::CLOSE_SHOW,
    capability::LOOP,
    capability::GATE,
    capability::PROMPT,
    capability::CHECK,
    capability::SEED,
    capability::MOVE,
    capability::HOLD,
];

/// admin-con with `ceiling` and exactly `stated`, admitted as `admitted`'s.
async fn admitted_stating(
    lab: &Lab,
    agent: &Registered,
    ceiling: &[&str],
    stated: &[&str],
) -> Fake {
    let mut fake = lab.connect(&agent.admin).await;
    let capabilities: Vec<String> = stated.iter().map(|c| (*c).to_owned()).collect();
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
        outcome: Some(show_answer(&agent.name, "unloaded", None)),
        error: None,
    })
    .await;
    assert!(matches!(fake.recv().await, Some(ToClient::Landed { id: landed }) if landed == id));
    fake.send(FromClient::CaughtUp).await;
    lab.wait_for(&agent.id, "connected", |a| a.admin.connected)
        .await;
    fake
}

/// The next frame, within the wait.
async fn next(fake: &mut Fake) -> ToClient {
    tokio::time::timeout(SOON, fake.recv())
        .await
        .expect("a frame")
        .expect("the connection open")
}

/// Nothing arrives on the fake within a short wait.
async fn nothing_sent(fake: &mut Fake) {
    if let Ok(frame) = tokio::time::timeout(Duration::from_millis(300), fake.recv()).await {
        panic!("nothing was to reach admin-con, got {frame:?}");
    }
}

/// admin's answer to `verb` at exit `code`, its object `answer`.
/// An ask refused before anything is sent answers at once; one that was
/// sent waits for an answer the fake never gives, so the test fails here
/// rather than hanging.
async fn at_once<T>(asked: impl std::future::Future<Output = T>) -> T {
    tokio::time::timeout(SOON, asked)
        .await
        .expect("a refused ask answers at once, with nothing sent")
}

/// Template 1's latest version laid, which declares `routes` (`0077`), and
/// one route of `agent`'s approved by `approver`, stored.
struct Routes {
    version: String,
    route: String,
    row_id: String,
    file: crate::schema_file::SchemaFile,
    rows: std::collections::BTreeMap<String, Vec<crate::store::state_row::StateRow>>,
}

impl Routes {
    async fn stored(lab: &Lab, agent: &AgentId, approver: &str) -> Routes {
        let (version, text): (String, String) = sqlx::query_as(
            "SELECT version_id, text FROM schema_version WHERE schema_id = $1 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(crate::store::schema::TEMPLATE_1_SCHEMA)
        .fetch_one(&lab.store.pool)
        .await
        .unwrap();
        let route = format!(
            r#"{{"position":0,"caller_kind":"uid","caller":1001,"loop":"main","approved_by":"{approver}","approved_at":"2026-12-17T01:02:03Z"}}"#
        );
        let row_id = lab.store.mint_key("sr").await.unwrap();
        let first = lab.store.mint_key("au").await.unwrap();
        sqlx::query(
            "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, \
             bytes, removed, version_id, source, person_id, first_record) \
             VALUES ($1, 1, $2, 'routes', '0', $3, encode(sha256(convert_to($3, 'UTF8')), 'hex'), \
             octet_length($3), false, $4, 'approve', $5, $6)",
        )
        .bind(&row_id)
        .bind(agent.as_str())
        .bind(&route)
        .bind(&version)
        .bind(approver)
        .bind(&first)
        .execute(&lab.store.pool)
        .await
        .unwrap();
        let file = crate::schema_file::parse(text.as_bytes()).unwrap();
        let mut rows = std::collections::BTreeMap::new();
        rows.insert(
            "routes".to_owned(),
            lab.store.state_rows(agent, "routes").await.unwrap(),
        );
        Routes {
            version,
            route,
            row_id,
            file,
            rows,
        }
    }

    fn install(&self) -> TablesInstall {
        TablesInstall::new(&self.version, &self.file, &self.rows).unwrap()
    }
}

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

/// Every audit record of `lines` on the agent by a person, oldest first:
/// its identity, action, what it answers, outcome and refusal.
async fn records(
    lab: &Lab,
    agent: &AgentId,
    lines: &[&str],
) -> Vec<(
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
)> {
    sqlx::query_as(
        "SELECT audit_id, action, answers, outcome, refusal FROM audit \
         WHERE target_id = $1 AND principal = 'person' AND action = ANY($2) \
         ORDER BY at, audit_id",
    )
    .bind(agent.as_str())
    .bind(lines)
    .fetch_all(&lab.store.pool)
    .await
    .unwrap()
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

/// A laid loop named `name` at cap `cap`, its bytes `bytes`.
fn laid(bytes: &[u8], name: Option<&str>, cap: Option<u64>) -> LaidLoop {
    LaidLoop {
        sha256: sha256_hex(bytes),
        laid: LAID.into(),
        bytes: WireBytes::of(bytes),
        name: name.map(str::to_owned),
        max_decodes: cap,
    }
}

fn listed(name: &str, cap: u64) -> ListedLoop {
    ListedLoop {
        name: name.into(),
        sha256: sha256_hex(name.as_bytes()),
        bytes: name.len() as u64,
        laid: LAID.into(),
        max_decodes: cap,
    }
}

/// **The faces' asks are sent only where the capability, the ceiling and
/// the grant carry them** (Spec 7.12, 2.13): to an admin-con that stated
/// no `named`, a loop's install or read by name, the list and a removal
/// are refused outside the ceiling, and to one that stated no
/// `conversation` a channel's set is, while a read of `default` still
/// goes; to a ceiling at version 9, which names no `remove-loop`, the
/// removal is refused outside the ceiling; to one that stated no `hold`
/// the tables' install is; to the seeded `observer` a removal, a set and
/// the tables' install are refused as not granted, and the list is sent,
/// `read-loop`'s grant carrying it. No refusal writes a first record; each
/// is its one record, and each answers at once.
///
/// Perturbations (each measured 2026-12-18): drop the `named` check in the
/// listener, and the read by name is not refused for the admin-con that
/// stated none; drop the `conversation` check, and the set is not refused;
/// drop the tables' install's need of `hold`, and it is not refused.
#[tokio::test]
async fn the_faces_asks_are_sent_only_where_the_capability_the_ceiling_and_the_grant_carry_them() {
    let Some(lab) = Lab::open().await else { return };
    let ten = admin_service::lines(10);
    let lines = [
        "install-loop",
        "read-loop",
        "remove-loop",
        "set-conversation",
    ];

    let karl = lab.register("karl").await;
    let mut fake = admitted(&lab, &karl, &ten, &[]).await;
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    let refused = at_once(
        lab.listener
            .read_named_loop_for_person(&operator, &karl.id, "triage"),
    )
    .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "read-loop"),
        "{refused:?}"
    );
    let refused = at_once(lab.listener.list_loops_for_person(&operator, &karl.id)).await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { .. })),
        "{refused:?}"
    );
    let refused = at_once(
        lab.listener
            .remove_loop_for_person(&operator, &karl.id, "triage"),
    )
    .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "remove-loop"),
        "{refused:?}"
    );
    let install =
        super::listener::LoopInstall::new("lp-0000000000000001", &sha256_hex(b"x"), b"x".to_vec())
            .unwrap()
            .named("triage", Some(3))
            .unwrap();
    let refused = at_once(
        lab.listener
            .install_loop_for_person(&operator, &karl.id, install),
    )
    .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "install-loop"),
        "{refused:?}"
    );
    let refused = at_once(lab.listener.set_conversation_for_person(
        &operator,
        &karl.id,
        ConversationSet::new(0, Some("c-1")).unwrap(),
    ))
    .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "set-conversation"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;
    let named = "admin-con did not state the named capability";
    let conversation = "admin-con did not state the conversation capability";
    let refusals: Vec<(String, Option<String>)> = records(&lab, &karl.id, &lines)
        .await
        .into_iter()
        .map(|r| (r.1, r.4))
        .collect();
    assert_eq!(
        refusals,
        [
            ("read-loop", named),
            ("read-loop", named),
            ("remove-loop", named),
            ("install-loop", named),
            ("set-conversation", conversation),
        ]
        .map(|(l, w)| (l.to_owned(), Some(w.to_owned())))
    );
    // The plain read of `default` still goes.
    let read = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move { listener.read_loop_for_person(&person, &agent).await })
    };
    let id = match next(&mut fake).await {
        ToClient::ReadLoop { id, name, .. } => {
            assert_eq!(name, None);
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

    let otto = lab.register("otto").await;
    let mut fake = admitted(
        &lab,
        &otto,
        &admin_service::lines(9),
        &[capability::NAMED, capability::CONVERSATION],
    )
    .await;
    let operator = person_as(&lab.store, &otto.id, Some("operator")).await;
    let refused = at_once(
        lab.listener
            .remove_loop_for_person(&operator, &otto.id, "triage"),
    )
    .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "remove-loop"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;

    // An admin-con that stated no `hold` is asked no tables' install.
    let hana = lab.register("hana").await;
    let stated: Vec<&str> = STATED
        .iter()
        .copied()
        .filter(|c| *c != capability::HOLD)
        .chain([capability::NAMED, capability::CONVERSATION])
        .collect();
    let mut fake = admitted_stating(&lab, &hana, &ten, &stated).await;
    let operator = person_as(&lab.store, &hana.id, Some("operator")).await;
    let routes = Routes::stored(&lab, &hana.id, &operator.person_id).await;
    let refused = at_once(lab.listener.install_tables_for_person(
        &operator,
        &hana.id,
        routes.install(),
    ))
    .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "install-tables"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;
    let refusals: Vec<(String, Option<String>)> = records(&lab, &hana.id, &["install-tables"])
        .await
        .into_iter()
        .map(|r| (r.1, r.4))
        .collect();
    assert_eq!(
        refusals,
        [(
            "install-tables".to_owned(),
            Some("admin-con did not state the hold capability".to_owned())
        )]
    );

    let ada = lab.register("ada").await;
    let mut fake = admitted(
        &lab,
        &ada,
        &ten,
        &[capability::NAMED, capability::CONVERSATION],
    )
    .await;
    let observer = person_as(&lab.store, &ada.id, Some("observer")).await;
    let refused = at_once(
        lab.listener
            .remove_loop_for_person(&observer, &ada.id, "triage"),
    )
    .await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "remove-loop"),
        "{refused:?}"
    );
    let refused = at_once(lab.listener.set_conversation_for_person(
        &observer,
        &ada.id,
        ConversationSet::new(0, None).unwrap(),
    ))
    .await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "set-conversation"),
        "{refused:?}"
    );
    let routes = Routes::stored(&lab, &ada.id, &observer.person_id).await;
    let refused = at_once(lab.listener.install_tables_for_person(
        &observer,
        &ada.id,
        routes.install(),
    ))
    .await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "install-tables"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;
    let list = {
        let (listener, agent, person) = (lab.listener.clone(), ada.id.clone(), observer.clone());
        tokio::spawn(async move { listener.list_loops_for_person(&person, &agent).await })
    };
    let id = match next(&mut fake).await {
        ToClient::ListLoops { id, .. } => id,
        other => panic!("expected the list, got {other:?}"),
    };
    fake.send(FromClient::Loop {
        id,
        laid: None,
        none: false,
        loops: Some(vec![listed("default", 8)]),
        outcome: None,
        error: None,
    })
    .await;
    assert!(matches!(
        tokio::time::timeout(SOON, list).await.unwrap().unwrap(),
        Ok(LoopsBack::Listed(loops)) if loops == vec![listed("default", 8)]
    ));
}

/// **A loop's name, a cap and a channel's conversation are judged when the
/// ask is made** (the contract's sections 8.9 and 8.19): a name out of the
/// grammar or `wires`, a cap outside 1 to 63, a channel past 2^53 - 1 and a
/// conversation out of its grammar are refused before any record.
#[test]
fn a_name_a_cap_and_a_conversation_are_judged_when_the_ask_is_made() {
    let install = || {
        super::listener::LoopInstall::new("lp-0000000000000001", &sha256_hex(b"x"), b"x".to_vec())
            .unwrap()
    };
    assert!(install().named("triage", Some(63)).is_ok());
    for (name, cap) in [
        ("wires", None),
        ("Triage", None),
        ("", None),
        ("a", Some(0)),
        ("a", Some(64)),
    ] {
        assert!(install().named(name, cap).is_err(), "{name} {cap:?}");
    }
    assert!(super::listener::LoopName::new(&"a".repeat(65)).is_err());
    assert!(super::listener::LoopName::new("wires").is_err());
    assert!(ConversationSet::new(9_007_199_254_740_991, Some("a.b_c-1")).is_ok());
    assert!(ConversationSet::new(9_007_199_254_740_992, None).is_err());
    for bad in ["", "a b", "a/b", &"c".repeat(65)] {
        assert!(ConversationSet::new(0, Some(bad)).is_err(), "{bad:?}");
    }
}

/// **A named install, a read by name, the list and a removal reach
/// admin-con, and their records stand** (Spec 7.12): the install's frame
/// carries the name and the cap, and its record keeps them; the read's
/// frame names the loop and its laid loop answers with the name and the
/// cap; the list's frame answers the loops; the removal's frame names the
/// loop, its record keeps the name, and its outcome lands `ok` on
/// `loop_removed` naming it; the removal's record is append-only. An
/// install naming no loop, as every install before version 10, is recorded
/// with no name and no cap and read as `default` at 8.
///
/// Perturbations (each measured 2026-12-18): write no removal's record
/// beside its first, and the record is missing; read a record naming no
/// loop as naming none, and its name is not `default`; drop
/// `laid_loop_removal`'s update trigger in `0079`, and its row is
/// rewritten.
#[tokio::test]
async fn a_named_install_a_read_the_list_and_a_removal_reach_admin_con_and_their_records_stand() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = admitted(
        &lab,
        &karl,
        &admin_service::lines(10),
        &[capability::NAMED, capability::CONVERSATION],
    )
    .await;
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    let bytes = b"loop = 1\n".to_vec();
    let sha = sha256_hex(&bytes);

    // An install naming no loop, as every install before version 10: its
    // record names none, and is read as `default` at 8.
    let plain = b"loop = 0\n".to_vec();
    let install = saved_install(&lab.store, &karl.id, &operator.person_id, &plain).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .install_loop_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match next(&mut fake).await {
        ToClient::InstallLoop {
            id,
            name,
            max_decodes,
            ..
        } => {
            assert_eq!((name, max_decodes), (None, None));
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "install-loop",
            0,
            json!({"kind": "loop_installed", "sha256": sha256_hex(&plain), "bytes": plain.len()}),
        )),
        error: None,
    })
    .await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_ok(), "{answered:?}");
    let (unnamed, cap): (Option<String>, Option<i32>) =
        sqlx::query_as("SELECT name, max_decodes FROM loop_install WHERE agent_id = $1")
            .bind(karl.id.as_str())
            .fetch_one(&lab.store.pool)
            .await
            .unwrap();
    assert_eq!((unnamed, cap), (None, None));

    // A named install.
    let install = saved_install(&lab.store, &karl.id, &operator.person_id, &bytes)
        .await
        .named("triage", Some(3))
        .unwrap();
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .install_loop_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match next(&mut fake).await {
        ToClient::InstallLoop {
            id,
            name,
            max_decodes,
            sha256,
            ..
        } => {
            assert_eq!((name.as_deref(), max_decodes), (Some("triage"), Some(3)));
            assert_eq!(sha256, sha);
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "install-loop",
            0,
            json!({"kind": "loop_installed", "sha256": sha, "bytes": bytes.len(),
                   "name": "triage", "max_decodes": 3}),
        )),
        error: None,
    })
    .await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_ok(), "{answered:?}");
    assert_eq!(
        lab.store
            .loop_install_names(&karl.id)
            .await
            .unwrap()
            .into_iter()
            .map(|(_, name, cap)| (name, cap))
            .collect::<Vec<_>>(),
        [("default".to_owned(), 8), ("triage".to_owned(), 3)]
    );

    // A read by name.
    let read = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .read_named_loop_for_person(&person, &agent, "triage")
                .await
        })
    };
    let id = match next(&mut fake).await {
        ToClient::ReadLoop { id, name, .. } => {
            assert_eq!(name.as_deref(), Some("triage"));
            id
        }
        other => panic!("expected the read, got {other:?}"),
    };
    fake.send(FromClient::Loop {
        id,
        laid: Some(laid(&bytes, Some("triage"), Some(3))),
        none: false,
        loops: None,
        outcome: None,
        error: None,
    })
    .await;
    match tokio::time::timeout(SOON, read).await.unwrap().unwrap() {
        Ok(LoopBack::Laid {
            name,
            max_decodes,
            bytes: back,
            ..
        }) => {
            assert_eq!((name.as_deref(), max_decodes), (Some("triage"), Some(3)));
            assert_eq!(back, bytes);
        }
        other => panic!("{other:?}"),
    }

    // The list.
    let list = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move { listener.list_loops_for_person(&person, &agent).await })
    };
    let id = match next(&mut fake).await {
        ToClient::ListLoops { id, principal } => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: operator.person_id.clone()
                }
            );
            id
        }
        other => panic!("expected the list, got {other:?}"),
    };
    let loops = vec![listed("default", 8), listed("triage", 3)];
    fake.send(FromClient::Loop {
        id,
        laid: None,
        none: false,
        loops: Some(loops.clone()),
        outcome: None,
        error: None,
    })
    .await;
    assert!(matches!(
        tokio::time::timeout(SOON, list).await.unwrap().unwrap(),
        Ok(LoopsBack::Listed(back)) if back == loops
    ));

    // A removal.
    let removed = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .remove_loop_for_person(&person, &agent, "triage")
                .await
        })
    };
    let id = match next(&mut fake).await {
        ToClient::RemoveLoop { id, name, .. } => {
            assert_eq!(name, "triage");
            id
        }
        other => panic!("expected the removal, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "remove-loop",
            0,
            json!({"kind": "loop_removed", "name": "triage"}),
        )),
        error: None,
    })
    .await;
    let answered = tokio::time::timeout(SOON, removed).await.unwrap().unwrap();
    assert!(answered.is_ok(), "{answered:?}");
    let removals = lab.store.loop_removals(&karl.id).await.unwrap();
    assert_eq!(removals.len(), 1);
    assert_eq!(removals[0].1, "triage");
    assert_eq!(
        outcome_of(&lab, &removals[0].0).await.as_deref(),
        Some("ok")
    );
    for statement in [
        "UPDATE laid_loop_removal SET name = 'x'",
        "DELETE FROM laid_loop_removal",
    ] {
        assert!(
            sqlx::query(statement)
                .execute(&lab.store.pool)
                .await
                .is_err(),
            "{statement}"
        );
    }
}

/// **The loop door judges a read and a list by the ask** (Spec 7.12): a
/// read of `triage` answered with another loop, an unnamed read, which
/// asks `default`, answered with a laid loop naming `triage`, a read
/// answered with a list, a list answered with a laid loop, a list out of name order, a
/// removal's `loop_removed` naming another loop, a laid loop whose cap is
/// outside 1 to 63, and an install's `loop_installed` naming another cap
/// are each the server's refusal of the frame, and the ask's outcome is
/// never written.
///
/// Perturbations (each measured 2026-12-18): drop the name check at the
/// door, and the read of `triage` answered with `default` draws no refusal
/// frame; drop it for an unnamed read (measured 2026-12-18), and the read
/// answered with `triage` draws none; drop the list's judging, and the answers draw none either; drop
/// the laid loop's check of its name and cap, and the cap of 64 draws none;
/// drop the cap from `loop_installed`'s check, and the cap of 4 draws none.
#[tokio::test]
async fn the_loop_door_judges_a_read_and_a_list_by_the_ask() {
    let Some(lab) = Lab::open().await else { return };
    let bytes = b"loop = 1\n".to_vec();
    let answers: Vec<(&str, FromClient)> = vec![
        (
            "read",
            FromClient::Loop {
                id: 0,
                laid: Some(laid(&bytes, Some("default"), Some(8))),
                none: false,
                loops: None,
                outcome: None,
                error: None,
            },
        ),
        (
            "read-default",
            FromClient::Loop {
                id: 0,
                laid: Some(laid(&bytes, Some("triage"), Some(3))),
                none: false,
                loops: None,
                outcome: None,
                error: None,
            },
        ),
        (
            "read",
            FromClient::Loop {
                id: 0,
                laid: None,
                none: false,
                loops: Some(vec![listed("triage", 3)]),
                outcome: None,
                error: None,
            },
        ),
        (
            "list",
            FromClient::Loop {
                id: 0,
                laid: Some(laid(&bytes, Some("triage"), Some(3))),
                none: false,
                loops: None,
                outcome: None,
                error: None,
            },
        ),
        (
            "list",
            FromClient::Loop {
                id: 0,
                laid: None,
                none: false,
                loops: Some(vec![listed("triage", 3), listed("default", 8)]),
                outcome: None,
                error: None,
            },
        ),
        (
            "remove",
            FromClient::Verb {
                id: 0,
                outcome: Some(ran(
                    "x",
                    "remove-loop",
                    0,
                    json!({"kind": "loop_removed", "name": "default"}),
                )),
                error: None,
            },
        ),
        (
            "read",
            FromClient::Loop {
                id: 0,
                laid: Some(laid(&bytes, Some("triage"), Some(64))),
                none: false,
                loops: None,
                outcome: None,
                error: None,
            },
        ),
        (
            "install",
            FromClient::Verb {
                id: 0,
                outcome: Some(ran(
                    "x",
                    "install-loop",
                    0,
                    json!({"kind": "loop_installed", "sha256": sha256_hex(&bytes),
                           "bytes": bytes.len(), "name": "triage", "max_decodes": 4}),
                )),
                error: None,
            },
        ),
    ];
    for (n, (ask, answer)) in answers.into_iter().enumerate() {
        let agent = lab.register(&format!("a{n}")).await;
        let mut fake = admitted(
            &lab,
            &agent,
            &admin_service::lines(10),
            &[capability::NAMED],
        )
        .await;
        let person = person_as(&lab.store, &agent.id, Some("operator")).await;
        let install = saved_install(&lab.store, &agent.id, &person.person_id, &bytes)
            .await
            .named("triage", Some(3))
            .unwrap();
        let (listener, id_, person_) = (lab.listener.clone(), agent.id.clone(), person.clone());
        let asked = tokio::spawn(async move {
            match ask {
                "install" => listener
                    .install_loop_for_person(&person_, &id_, install)
                    .await
                    .map(|_| ()),
                "read" => listener
                    .read_named_loop_for_person(&person_, &id_, "triage")
                    .await
                    .map(|_| ()),
                "read-default" => listener
                    .read_loop_for_person(&person_, &id_)
                    .await
                    .map(|_| ()),
                "list" => listener
                    .list_loops_for_person(&person_, &id_)
                    .await
                    .map(|_| ()),
                _ => listener
                    .remove_loop_for_person(&person_, &id_, "triage")
                    .await
                    .map(|_| ()),
            }
        });
        let id = match next(&mut fake).await {
            ToClient::ReadLoop { id, .. }
            | ToClient::ListLoops { id, .. }
            | ToClient::RemoveLoop { id, .. }
            | ToClient::InstallLoop { id, .. } => id,
            other => panic!("{n}: {other:?}"),
        };
        let answer = match answer {
            FromClient::Loop {
                laid,
                none,
                loops,
                outcome,
                error,
                ..
            } => FromClient::Loop {
                id,
                laid,
                none,
                loops,
                outcome,
                error,
            },
            FromClient::Verb {
                mut outcome, error, ..
            } => {
                if let Some(o) = outcome.as_mut() {
                    o.agent = agent.name.clone();
                }
                FromClient::Verb { id, outcome, error }
            }
            other => other,
        };
        fake.send(answer).await;
        fake.expect_refusal_frame(Refusal::Malformed).await;
        let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
        assert!(answered.is_err(), "{n}: {answered:?}");
        let recorded = records(
            &lab,
            &agent.id,
            &["read-loop", "remove-loop", "install-loop"],
        )
        .await;
        assert_eq!(recorded.len(), 1, "{n}: the first alone: {recorded:?}");
    }
}

/// Each channel's last kept conversation, as the channels' page reads it.
async fn kept_of(lab: &Lab, agent: &AgentId) -> Vec<KeptConversation> {
    let read = lab.store.kept_and_emptying(agent).await.unwrap();
    read.kept.into_iter().map(|(kept, _)| kept).collect()
}

/// **A channel's conversation set reaches admin-con, and the last kept
/// value is read from the sets their outcomes kept** (Spec 7.12; the
/// operator's ruling of 2026-12-18, Q2): the frame carries the channel and
/// the conversation, or none to clear it; the set's record keeps both;
/// a set admin refused is not kept, so the channel keeps the earlier
/// value; a later set kept wins, later by its answer, so of two people's
/// sets in flight at once the one answered last is kept; a `conversation_kept` naming
/// another conversation is refused at the door, with no outcome; and the
/// set's record is append-only.
///
/// Perturbations (each measured 2026-12-18): read the latest set without
/// its kept outcome, and the refused set is taken as the channel's value;
/// drop the conversation from `conversation_kept`'s check, and the answer
/// naming another conversation draws no refusal frame; order the kept sets
/// by when they were asked, and the set answered first is taken; drop
/// `conversation_set`'s update trigger in `0079`, and its row is rewritten.
#[tokio::test]
async fn a_conversation_set_reaches_admin_con_and_the_kept_value_is_the_latest_kept() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let mut fake = admitted(
        &lab,
        &karl,
        &admin_service::lines(9),
        &[capability::CONVERSATION],
    )
    .await;
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    let set = |channel: u64, conversation: Option<&'static str>| {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .set_conversation_for_person(
                    &person,
                    &agent,
                    ConversationSet::new(channel, conversation).unwrap(),
                )
                .await
        })
    };
    for (channel, conversation, code, answer) in [
        (
            0,
            Some("c-1"),
            0,
            json!({"kind": "conversation_kept", "channel": 0, "conversation": "c-1", "at": "next_turn"}),
        ),
        (
            0,
            Some("c-2"),
            1,
            json!({"refused": {"word": "agent_running"}}),
        ),
        (
            1,
            Some("x"),
            0,
            json!({"kind": "conversation_kept", "channel": 1, "conversation": "x", "at": "next_load"}),
        ),
        (
            2,
            Some("y"),
            0,
            json!({"kind": "conversation_kept", "channel": 2, "conversation": "y", "at": "next_turn"}),
        ),
        (
            2,
            None,
            0,
            json!({"kind": "conversation_kept", "channel": 2, "conversation": null, "at": "next_turn"}),
        ),
    ] {
        let asked = set(channel, conversation);
        let id = match next(&mut fake).await {
            ToClient::SetConversation {
                id,
                channel: sent,
                conversation: sent_conversation,
                ..
            } => {
                assert_eq!(
                    (sent, sent_conversation.as_deref()),
                    (channel, conversation)
                );
                id
            }
            other => panic!("expected the set, got {other:?}"),
        };
        fake.send(FromClient::Verb {
            id,
            outcome: Some(ran(&karl.name, "set-conversation", code, answer)),
            error: None,
        })
        .await;
        let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
        assert!(answered.is_ok(), "{answered:?}");
    }
    let firsts = records(&lab, &karl.id, &["set-conversation"]).await;
    for first in firsts.iter().filter(|r| r.2.is_none()) {
        assert!(outcome_of(&lab, &first.0).await.is_some(), "{first:?}");
    }
    assert_eq!(
        kept_of(&lab, &karl.id).await,
        [
            KeptConversation {
                channel: 0,
                conversation: Some("c-1".into())
            },
            KeptConversation {
                channel: 1,
                conversation: Some("x".into())
            },
            KeptConversation {
                channel: 2,
                conversation: None
            },
        ]
    );

    // Two people's sets of one channel in flight at once (one person's
    // second is refused as already asked): the one answered last is the
    // one kept, whatever order they were asked in.
    let set_by = |person: super::listener::Asker, conversation: &'static str| {
        let (listener, agent) = (lab.listener.clone(), karl.id.clone());
        tokio::spawn(async move {
            listener
                .set_conversation_for_person(
                    &person,
                    &agent,
                    ConversationSet::new(4, Some(conversation)).unwrap(),
                )
                .await
        })
    };
    let first_asked = set_by(person_as(&lab.store, &karl.id, Some("operator")).await, "a");
    let first_id = match next(&mut fake).await {
        ToClient::SetConversation { id, .. } => id,
        other => panic!("expected the set, got {other:?}"),
    };
    let second_asked = set_by(person_as(&lab.store, &karl.id, Some("operator")).await, "b");
    let second_id = match next(&mut fake).await {
        ToClient::SetConversation { id, .. } => id,
        other => panic!("expected the set, got {other:?}"),
    };
    for (id, conversation, asked) in [(second_id, "b", second_asked), (first_id, "a", first_asked)]
    {
        fake.send(FromClient::Verb {
            id,
            outcome: Some(ran(
                &karl.name,
                "set-conversation",
                0,
                json!({"kind": "conversation_kept", "channel": 4, "conversation": conversation,
                       "at": "next_turn"}),
            )),
            error: None,
        })
        .await;
        let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
        assert!(answered.is_ok(), "{answered:?}");
    }
    assert_eq!(
        kept_of(&lab, &karl.id)
            .await
            .into_iter()
            .find(|k| k.channel == 4)
            .and_then(|k| k.conversation),
        Some("a".to_owned())
    );

    let asked = set(3, Some("z"));
    let id = match next(&mut fake).await {
        ToClient::SetConversation { id, .. } => id,
        other => panic!("expected the set, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "set-conversation",
            0,
            json!({"kind": "conversation_kept", "channel": 3, "conversation": "w", "at": "next_turn"}),
        )),
        error: None,
    })
    .await;
    fake.expect_refusal_frame(Refusal::Malformed).await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_err(), "{answered:?}");
    assert!(!kept_of(&lab, &karl.id).await.iter().any(|k| k.channel == 3));

    for statement in [
        "UPDATE conversation_set SET conversation = 'q'",
        "DELETE FROM conversation_set",
    ] {
        assert!(
            sqlx::query(statement)
                .execute(&lab.store.pool)
                .await
                .is_err(),
            "{statement}"
        );
    }
}

/// **The tables' install reaches admin-con with its records** (Spec 7.12;
/// the contract's section 8.18): asked of a connection that stated `hold`,
/// its frame carries the digest and the bytes judged, its record names the
/// version laid and each table sent with its rows, never a value, and its
/// outcome lands `ok` on `tables_installed` naming the digest, the length
/// and a save point, which the connection keeps beside its record with the
/// outcome; one answering another digest is refused at the door. The
/// records are append-only.
///
/// Perturbations (each measured 2026-12-18): drop `tables_install_answer`'s
/// update trigger in migration `0079`, and its save point is rewritten;
/// give the connection's `record_outcome` no save point, and none stands
/// beside the record.
#[tokio::test]
async fn the_tables_install_reaches_admin_con_with_its_records() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    let routes = Routes::stored(&lab, &karl.id, &operator.person_id).await;
    let (version, route, row_id) = (
        routes.version.as_str(),
        routes.route.as_str(),
        routes.row_id.clone(),
    );
    let install = routes.install();
    let (sha, size) = (install.sha256().to_owned(), install.size());

    let mut fake = admitted(&lab, &karl, &admin_service::lines(9), &[]).await;
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .install_tables_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match next(&mut fake).await {
        ToClient::InstallTables {
            id, sha256, bytes, ..
        } => {
            assert_eq!(sha256, sha);
            let sent = bytes.decode().unwrap();
            assert_eq!(sent.len(), size);
            let frame: serde_json::Value = serde_json::from_slice(&sent).unwrap();
            assert_eq!(
                frame,
                json!({"entries": [{"key": "routes",
                    "value": [serde_json::from_str::<serde_json::Value>(route).unwrap()]}]})
            );
            id
        }
        other => panic!("expected the tables, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "install-tables",
            0,
            json!({"kind": "tables_installed", "sha256": sha, "bytes": size,
                   "save_point": "d0c0ffee"}),
        )),
        error: None,
    })
    .await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_ok(), "{answered:?}");
    let installs = lab.store.tables_installs(&karl.id).await.unwrap();
    assert_eq!(installs.len(), 1);
    assert_eq!(
        (installs[0].1.as_str(), installs[0].2.clone()),
        (version, vec!["routes".to_owned()])
    );
    assert_eq!(
        outcome_of(&lab, &installs[0].0).await.as_deref(),
        Some("ok")
    );
    let kept: (i32, Vec<String>) = sqlx::query_as(
        "SELECT e.table_rows, array_agg(r.row_id ORDER BY r.place) \
         FROM tables_install_entry e JOIN tables_install_row r USING (first_record, table_name) \
         WHERE e.first_record = $1 GROUP BY e.table_rows",
    )
    .bind(&installs[0].0)
    .fetch_one(&lab.store.pool)
    .await
    .unwrap();
    assert_eq!(kept, (1, vec![row_id]));
    // The ask kept the save point beside the record, once, and the rows
    // are append-only.
    let save_point: Option<String> =
        sqlx::query_scalar("SELECT save_point FROM tables_install_answer WHERE first_record = $1")
            .bind(&installs[0].0)
            .fetch_optional(&lab.store.pool)
            .await
            .unwrap();
    assert_eq!(save_point.as_deref(), Some("d0c0ffee"));
    assert!(
        sqlx::query("INSERT INTO tables_install_answer (first_record, save_point) VALUES ($1, $2)")
            .bind(&installs[0].0)
            .bind("d0c0ffef")
            .execute(&lab.store.pool)
            .await
            .is_err()
    );
    for statement in [
        "UPDATE tables_install_answer SET save_point = 'x'",
        "DELETE FROM tables_install_row",
        "UPDATE tables_install_entry SET table_rows = 2",
        "DELETE FROM tables_install",
    ] {
        assert!(
            sqlx::query(statement)
                .execute(&lab.store.pool)
                .await
                .is_err(),
            "{statement}"
        );
    }

    let install = routes.install();
    let asked = {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .install_tables_for_person(&person, &agent, install)
                .await
        })
    };
    let id = match next(&mut fake).await {
        ToClient::InstallTables { id, .. } => id,
        other => panic!("expected the tables, got {other:?}"),
    };
    fake.send(FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "install-tables",
            0,
            json!({"kind": "tables_installed", "sha256": "a".repeat(64), "bytes": size,
                   "save_point": "d0c0ffee"}),
        )),
        error: None,
    })
    .await;
    fake.expect_refusal_frame(Refusal::Malformed).await;
    let answered = tokio::time::timeout(SOON, asked).await.unwrap().unwrap();
    assert!(answered.is_err(), "{answered:?}");
}

/// **The tables' save point is kept with its outcome, whatever became of
/// the waiter** (Spec 7.12; #472): a waiter dropped once the frame is sent
/// still leaves, when admin answers, the `ok` outcome and the save point
/// beside the record, both written by the connection that took the answer;
/// and a save point the store refuses (one already beside the record) takes
/// the `ok` with it, so no `ok` stands without the save point it answered.
///
/// Perturbations (each measured 2026-12-18): give `record_outcome` no save
/// point on the answer's path, and the dropped waiter's record stands `ok`
/// with none beside it; write the outcome and the save point in two
/// transactions, and the refused save point leaves an `ok` alone.
#[tokio::test]
async fn the_tables_save_point_is_kept_with_its_outcome_whatever_became_of_the_waiter() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    let routes = Routes::stored(&lab, &karl.id, &operator.person_id).await;
    let mut fake = admitted(&lab, &karl, &admin_service::lines(9), &[]).await;
    let ask = |install: TablesInstall| {
        let (listener, agent, person) = (lab.listener.clone(), karl.id.clone(), operator.clone());
        tokio::spawn(async move {
            listener
                .install_tables_for_person(&person, &agent, install)
                .await
        })
    };
    let answer = |id: u64, sha: &str, size: usize| FromClient::Verb {
        id,
        outcome: Some(ran(
            &karl.name,
            "install-tables",
            0,
            json!({"kind": "tables_installed", "sha256": sha, "bytes": size,
                   "save_point": "d0c0ffee"}),
        )),
        error: None,
    };
    let latest = || async {
        let installs = lab.store.tables_installs(&karl.id).await.unwrap();
        installs.last().unwrap().0.clone()
    };

    // The waiter dropped once the frame is sent.
    let install = routes.install();
    let (sha, size) = (install.sha256().to_owned(), install.size());
    let asked = ask(install);
    let id = match next(&mut fake).await {
        ToClient::InstallTables { id, .. } => id,
        other => panic!("expected the tables, got {other:?}"),
    };
    asked.abort();
    assert!(asked.await.unwrap_err().is_cancelled());
    let first = latest().await;
    fake.send(answer(id, &sha, size)).await;
    assert_eq!(outcome_of(&lab, &first).await.as_deref(), Some("ok"));
    assert_eq!(
        lab.store
            .save_point_kept(SavePointOf::Tables, &first)
            .await
            .unwrap()
            .as_deref(),
        Some("d0c0ffee")
    );

    // A save point the store refuses: none `ok` stands without it.
    let asked = ask(routes.install());
    let id = match next(&mut fake).await {
        ToClient::InstallTables { id, .. } => id,
        other => panic!("expected the tables, got {other:?}"),
    };
    let first = latest().await;
    sqlx::query("INSERT INTO tables_install_answer (first_record, save_point) VALUES ($1, $2)")
        .bind(&first)
        .bind("beef0000")
        .execute(&lab.store.pool)
        .await
        .unwrap();
    fake.send(answer(id, &sha, size)).await;
    let answered = tokio::time::timeout(lab.silence, asked)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(answered.unwrap().exit_code, Some(0));
    assert_eq!(outcome_of(&lab, &first).await, None);
    assert_eq!(
        lab.store
            .save_point_kept(SavePointOf::Tables, &first)
            .await
            .unwrap()
            .as_deref(),
        Some("beef0000")
    );
}
