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
use crate::store::faces::KeptConversation;
use serde_json::json;
use std::time::Duration;

const LAID: &str = "2026-12-01T03:00:00Z";

/// admin-con with `ceiling` and `capabilities` beside the ones every
/// version 9 service states, admitted: its admission's `show` answered and
/// landed, the replay caught up.
async fn admitted(lab: &Lab, agent: &Registered, ceiling: &[&str], extra: &[&str]) -> Fake {
    let mut fake = lab.connect(&agent.admin).await;
    let mut capabilities: Vec<String> = [
        capability::CLOSE_SHOW,
        capability::LOOP,
        capability::GATE,
        capability::PROMPT,
        capability::CHECK,
        capability::SEED,
        capability::MOVE,
        capability::HOLD,
    ]
    .iter()
    .map(|c| (*c).to_owned())
    .collect();
    capabilities.extend(extra.iter().map(|c| (*c).to_owned()));
    fake.send(FromClient::Hello {
        agent: agent.name.clone(),
        plane: Plane::Admin,
        tail: Some(position(100)),
        ceiling: Some(ceiling.iter().map(|v| (*v).to_owned()).collect()),
        door: Some(true),
        capabilities: Some(capabilities),
        no_transfer: None,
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
/// removal is refused outside the ceiling; to the seeded `observer` a
/// removal, a set and the tables' install are refused as not granted, and
/// the list is sent, `read-loop`'s grant carrying it. No refusal writes a
/// first record; each is its one record.
///
/// Perturbations (each measured 2026-12-18): drop the `named` check in the
/// listener, and the read by name is not refused for the admin-con that
/// stated none; drop the `conversation` check, and the set is not refused.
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
    let refused = lab
        .listener
        .read_named_loop_for_person(&operator, &karl.id, "triage")
        .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "read-loop"),
        "{refused:?}"
    );
    let refused = lab
        .listener
        .list_loops_for_person(&operator, &karl.id)
        .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { .. })),
        "{refused:?}"
    );
    let refused = lab
        .listener
        .remove_loop_for_person(&operator, &karl.id, "triage")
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
    let refused = lab
        .listener
        .install_loop_for_person(&operator, &karl.id, install)
        .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "install-loop"),
        "{refused:?}"
    );
    let refused = lab
        .listener
        .set_conversation_for_person(
            &operator,
            &karl.id,
            ConversationSet::new(0, Some("c-1")).unwrap(),
        )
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
    let refused = lab
        .listener
        .remove_loop_for_person(&operator, &otto.id, "triage")
        .await;
    assert!(
        matches!(&refused, Err(VerbError::OutsideCeiling { verb, .. }) if verb == "remove-loop"),
        "{refused:?}"
    );
    nothing_sent(&mut fake).await;

    let ada = lab.register("ada").await;
    let mut fake = admitted(
        &lab,
        &ada,
        &ten,
        &[capability::NAMED, capability::CONVERSATION],
    )
    .await;
    let observer = person_as(&lab.store, &ada.id, Some("observer")).await;
    let refused = lab
        .listener
        .remove_loop_for_person(&observer, &ada.id, "triage")
        .await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "remove-loop"),
        "{refused:?}"
    );
    let refused = lab
        .listener
        .set_conversation_for_person(&observer, &ada.id, ConversationSet::new(0, None).unwrap())
        .await;
    assert!(
        matches!(&refused, Err(VerbError::NotGranted { verb }) if verb == "set-conversation"),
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
    assert!(super::listener::loop_name(&"a".repeat(65)).is_err());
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
/// `loop_removed` naming it.
///
/// Perturbation (measured 2026-12-18): write no removal's record beside its
/// first, and the record is missing.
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
        [("triage".to_owned(), 3)]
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
}

/// **The loop door judges a read and a list by the ask** (Spec 7.12): a
/// read of `triage` answered with another loop, a read answered with a
/// list, a list answered with a laid loop, a list out of name order, and a
/// removal's `loop_removed` naming another loop are each the server's
/// refusal of the frame, and the ask's outcome is never written.
///
/// Perturbations (each measured 2026-12-18): drop the name check at the
/// door, and the read of `triage` answered with `default` draws no refusal
/// frame; drop the list's judging, and the answers draw none either.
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
        let (listener, id_, person_) = (lab.listener.clone(), agent.id.clone(), person.clone());
        let asked = tokio::spawn(async move {
            match ask {
                "read" => listener
                    .read_named_loop_for_person(&person_, &id_, "triage")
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
            | ToClient::RemoveLoop { id, .. } => id,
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
        let recorded = records(&lab, &agent.id, &["read-loop", "remove-loop"]).await;
        assert_eq!(recorded.len(), 1, "{n}: the first alone: {recorded:?}");
    }
}

/// **A channel's conversation set reaches admin-con, and the last kept
/// value is read from the sets their outcomes kept** (Spec 7.12; the
/// operator's ruling of 2026-12-18, Q2): the frame carries the channel and
/// the conversation, or none to clear it; the set's record keeps both;
/// a set admin refused is not kept, so the channel keeps the earlier
/// value; a later set kept wins; and a `conversation_kept` naming another
/// conversation is refused at the door, with no outcome.
///
/// Perturbations (each measured 2026-12-18): read the latest set without
/// its kept outcome, and the refused set is taken as the channel's value;
/// drop the conversation from `conversation_kept`'s check, and the answer
/// naming another conversation draws no refusal frame.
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
        lab.store.kept_conversations(&karl.id).await.unwrap(),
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
    assert!(
        !lab.store
            .kept_conversations(&karl.id)
            .await
            .unwrap()
            .iter()
            .any(|k| k.channel == 3)
    );
}

/// **The tables' install reaches admin-con with its records** (Spec 7.12;
/// the contract's section 8.18): asked of a connection that stated `hold`,
/// its frame carries the digest and the bytes judged, its record names the
/// version laid and each table sent with its rows, never a value, and its
/// outcome lands `ok` on `tables_installed` naming the digest, the length
/// and a save point; one answering another digest is refused at the door.
/// The records are append-only.
///
/// Perturbation (measured 2026-12-18): drop `tables_install_answer`'s
/// update trigger in migration `0079`, and its save point is rewritten.
#[tokio::test]
async fn the_tables_install_reaches_admin_con_with_its_records() {
    let Some(lab) = Lab::open().await else { return };
    let karl = lab.register("karl").await;
    let operator = person_as(&lab.store, &karl.id, Some("operator")).await;
    // Template 1's latest version, the one that declares `routes` (0077).
    let (version, text): (String, String) = sqlx::query_as(
        "SELECT version_id, text FROM schema_version WHERE schema_id = $1 \
         ORDER BY version DESC LIMIT 1",
    )
    .bind(crate::store::schema::TEMPLATE_1_SCHEMA)
    .fetch_one(&lab.store.pool)
    .await
    .unwrap();
    let version = version.as_str();
    let route = format!(
        r#"{{"position":0,"caller_kind":"uid","caller":1001,"loop":"main","approved_by":"{}","approved_at":"2026-12-17T01:02:03Z"}}"#,
        operator.person_id
    );
    let row_id = lab.store.mint_key("sr").await.unwrap();
    let first = lab.store.mint_key("au").await.unwrap();
    sqlx::query(
        "INSERT INTO state_row (row_id, version, agent_id, table_name, key, value, sha256, bytes, \
         removed, version_id, source, person_id, first_record) \
         VALUES ($1, 1, $2, 'routes', '0', $3, encode(sha256(convert_to($3, 'UTF8')), 'hex'), \
         octet_length($3), false, $4, 'approve', $5, $6)",
    )
    .bind(&row_id)
    .bind(karl.id.as_str())
    .bind(&route)
    .bind(version)
    .bind(&operator.person_id)
    .bind(&first)
    .execute(&lab.store.pool)
    .await
    .unwrap();
    let file = crate::schema_file::parse(text.as_bytes()).unwrap();
    let mut rows = std::collections::BTreeMap::new();
    rows.insert(
        "routes".to_owned(),
        lab.store.state_rows(&karl.id, "routes").await.unwrap(),
    );
    let install = TablesInstall::new(version, &file, &rows).unwrap();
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
                    "value": [serde_json::from_str::<serde_json::Value>(&route).unwrap()]}]})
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
    // The save point is kept once beside the record, and the row is
    // append-only.
    lab.store
        .tables_install_answered(&installs[0].0, "d0c0ffee")
        .await
        .unwrap();
    assert!(
        lab.store
            .tables_install_answered(&installs[0].0, "d0c0ffef")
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

    let install = TablesInstall::new(version, &file, &rows).unwrap();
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
