//! conforms: web-the-service-transcript-is-its-pin
//!
//! **The service's kept transcript** (`weaver-admin-operator-contract`
//! section 8.10): `tests/fixtures/service-transcript.ndjson` is WeaverAgent's
//! own transcript of its service, versions 1 to 11, carried byte for byte
//! from its main at `3d54fb6d`, and pinned here by SHA-256. admin-con speaks
//! version 11, as the transcript does: its one opening refused
//! `version_unknown` asks 12 and names 1 to 11. Each line is one JSON
//! object: the `case`, who sent the line (`connector`, `service`, or, for
//! the one intake, `root` and `worker`), and the `line` itself.
//!
//! It is read four ways: every line a connector sends that this
//! repository's types can say is said byte for byte; every line the service
//! sends parses to this repository's type for it, version 5's answers to the
//! model's check read as the check's outcomes, version 6's to the seed as
//! the seed's, version 7's final lines with the run's time, version 8's
//! as the schema's lay and the state's install, version 9's as a held
//! turn's answer, the tables' install and a channel's conversation,
//! version 10's as the loops by name, listed and removed, and version 11's
//! as the trace's settings; admin-con's own invoker, asking a verb at
//! version 7, asking the model's check, the state's seed, version 4's three
//! reads and a restore, and at version 8 the schema's lay, the state's
//! install and the seed on its alias, at version 9 a held turn's answer, the
//! tables' install and a channel's conversation, at version 10 a loop
//! installed, read, listed and removed by name, and at version 11 the
//! trace's settings, of a server that answers from the transcript alone,
//! sends exactly the transcript's lines and the frames of the digests its
//! lines name; and admin-con's own client of the feed, of the same server,
//! sends the transcript's `from` and `taken` and reads its feed whole. The
//! listener's catch keeps the same feed in `catch_tests`.
//!
//! **The transcript's service is WeaverAgent's under test**, whose buffer
//! runs from 32768 to 65536 bytes, below the contract's least of 33554432
//! (section 8.5.2), so its `trace_full` answer is one this repository reads
//! and does not take.

use super::admin_con::{Invoker, TraceFullBack};
use super::admin_service::{
    self, Ask, ControlLine, OnFull, OpeningAnswer, OpeningLine, PromptAnswer, TraceFull, to_line,
    word,
};
use super::fake_feed::Served;
use super::fake_service::FakeService;
use super::feed::{self, Dial, Got, Untaken};
use super::frames::{Principal, TraceFullRefused, VerbFault};
use super::service_invoker::{LoopRead, LoopsRead, PromptRead, ServiceInvoker};
use super::tests::SOON;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

/// The transcript, as carried.
const TRANSCRIPT: &[u8] = include_bytes!("../../tests/fixtures/service-transcript.ndjson");

/// **The transcript's SHA-256**, compared with WeaverAgent's at every push
/// word. A change on WeaverAgent's side moves it in a commit of its own.
pub(crate) const TRANSCRIPT_SHA256: &str =
    "e151b42a35c953644eef317b651c1a1859feca8f518f3b5e3e1d952264f8da3b";

/// The connector's lines no type of this repository can say, in the
/// transcript's order: the contract's deliberate refusals (a purpose it does
/// not have, an ask it does not have, an ask naming `length` that frames no
/// bytes, a seed naming no frame, `lay_schema` asked at version 7 naming no
/// frame, and a held turn naming its turn as a number).
const UNSAYABLE: [&str; 10] = [
    "opening refused: purpose",
    "ask unknown",
    "length outside install_loop",
    "length outside install_loop and gate_adopt",
    "length outside the three framed asks",
    "length outside the four framed asks",
    "seed state at version 5",
    "length outside the six framed asks",
    "lay schema at version 7",
    "held turn malformed",
];

/// The connector's lines on the feed's connection, in the transcript's
/// order. They are no control ask: the feed's own client says them, driven
/// in [`the_feeds_client_speaks_the_transcripts_feed`], but the last, a
/// `taken` above the highest line sent, which the client never writes.
const FEED_ASKS: [&str; 4] = ["feed", "feed taken", "feed again", "feed taken malformed"];

/// The instance the transcript's service names.
pub(crate) const INSTANCE: &str = "0123456789abcdef";

/// One line of the transcript.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Said {
    case: String,
    from: String,
    line: String,
}

fn said() -> Vec<Said> {
    TRANSCRIPT
        .split(|b| *b == b'\n')
        .filter(|l| !l.is_empty())
        .map(|l| serde_json::from_slice(l).expect("a transcript line parses"))
        .collect()
}

/// **The feed's connection of the transcript**: what the service sent after
/// `open`, in order, and its `open` first.
fn feed_lines() -> Vec<Said> {
    let said = said();
    let from = said
        .iter()
        .position(|s| s.case == "feed")
        .expect("the feed's opening");
    said[from..]
        .iter()
        .filter(|s| s.from == "service")
        .cloned()
        .collect()
}

/// **The numbered lines of the transcript's feed**, 1 to 4, as the service
/// sent them: `feed`, `run`, `event` and `end`.
pub(crate) fn numbered() -> Vec<Vec<u8>> {
    feed_lines()
        .iter()
        .filter(|s| s.case != "feed again" && s.line.starts_with("{\"n\":"))
        .map(|s| s.line.clone().into_bytes())
        .collect()
}

/// **The transcript is its pin**, 228 lines, each from the connector or the
/// service, but the intake's two, admin's opening and the worker's line,
/// which are no connector's.
///
/// Perturbation (measured 2026-12-05): one byte of the fixture changed, and
/// the pin fails.
#[test]
fn the_transcript_is_its_pin() {
    assert_eq!(admin_service::sha256_hex(TRANSCRIPT), TRANSCRIPT_SHA256);
    let said = said();
    assert_eq!(said.len(), 228);
    let others: Vec<(&str, &str)> = said
        .iter()
        .filter(|s| s.from != "connector" && s.from != "service")
        .map(|s| (s.case.as_str(), s.from.as_str()))
        .collect();
    assert_eq!(others, [("intake", "root"), ("intake", "worker")]);
}

/// **Every connector line this repository's types can say is said byte for
/// byte**: parsed to the opening's type or to an ask and written again by
/// the one writer the connector uses, it is the transcript's line; the lines
/// no type can say are exactly the contract's deliberate refusals. So the
/// member order, the names and the nesting of every ask of versions 1 to 8,
/// `install_prompt`, `prompt`, `save_points`, `restore_named`,
/// `check_model`, `seed_state`, `lay_schema` and `install_state` among them,
/// are the service's, and so are those of version 9's `held_turn`,
/// `install_tables` and `set_conversation`, version 10's `install_loop`
/// and `loop` by name, `loops` and `remove_loop`, and version 11's
/// `trace_full`. The feed's own lines are no control ask and are listed.
///
/// Perturbation (measured 2026-12-05): order `restore_named`'s members
/// principal first, and its line is named. Perturbation (measured
/// 2026-12-18): order `install_loop`'s `name` after `principal`, and the
/// named install's line is named.
#[test]
fn every_connector_line_our_types_can_say_is_said_byte_for_byte() {
    let mut unsaid = Vec::new();
    let mut asks = Vec::new();
    let mut fed = Vec::new();
    let mut feed = false;
    for s in said().into_iter().filter(|s| s.from == "connector") {
        if let Ok(opening) = serde_json::from_str::<OpeningLine>(&s.line) {
            feed = opening.weaver_admin.purpose == admin_service::Purpose::Trace
                && opening.weaver_admin.version == admin_service::FEED_VERSION;
        } else if feed {
            fed.push(s.case);
            continue;
        }
        let want = format!("{}\n", s.line);
        let again = if let Ok(opening) = serde_json::from_str::<OpeningLine>(&s.line) {
            Some(to_line(&opening))
        } else if let Ok(ask) = serde_json::from_str::<Ask>(&s.line) {
            asks.push(ask.clone());
            Some(to_line(&ask))
        } else {
            None
        };
        if again.as_deref() != Some(want.as_bytes()) {
            unsaid.push(s.case);
        }
    }
    unsaid.dedup();
    assert_eq!(unsaid, UNSAYABLE.to_vec());
    assert_eq!(fed, FEED_ASKS.to_vec());
    for (name, found) in [
        (
            "install_prompt",
            asks.iter().any(|a| matches!(a, Ask::InstallPrompt { .. })),
        ),
        (
            "prompt",
            asks.iter().any(|a| matches!(a, Ask::Prompt { .. })),
        ),
        (
            "save_points",
            asks.iter().any(|a| matches!(a, Ask::SavePoints { .. })),
        ),
        (
            "restore_named",
            asks.iter().any(|a| matches!(a, Ask::RestoreNamed { .. })),
        ),
        (
            "check_model",
            asks.iter().any(|a| matches!(a, Ask::CheckModel { .. })),
        ),
        (
            "seed_state",
            asks.iter().any(|a| matches!(a, Ask::SeedState { .. })),
        ),
        (
            "lay_schema",
            asks.iter().any(|a| matches!(a, Ask::LaySchema { .. })),
        ),
        (
            "install_state",
            asks.iter().any(|a| matches!(a, Ask::InstallState { .. })),
        ),
        (
            "held_turn",
            asks.iter().any(|a| matches!(a, Ask::HeldTurn { .. })),
        ),
        (
            "install_tables",
            asks.iter().any(|a| matches!(a, Ask::InstallTables { .. })),
        ),
        (
            "set_conversation",
            asks.iter()
                .any(|a| matches!(a, Ask::SetConversation { .. })),
        ),
        (
            "install_loop by name",
            asks.iter()
                .any(|a| matches!(a, Ask::InstallLoop { name: Some(n), .. } if n == "triage")),
        ),
        (
            "loop by name",
            asks.iter()
                .any(|a| matches!(a, Ask::Loop { name: Some(n), .. } if n == "triage")),
        ),
        ("loops", asks.iter().any(|a| matches!(a, Ask::Loops { .. }))),
        (
            "remove_loop",
            asks.iter().any(|a| matches!(a, Ask::RemoveLoop { .. })),
        ),
        (
            "trace_full",
            asks.iter().any(|a| matches!(a, Ask::TraceFull { .. })),
        ),
    ] {
        assert!(found, "the transcript's {name} was said");
    }
}

/// **Every service line parses to this repository's type for it**: an
/// answer to an opening as the opening's answer, a log connection's lines as
/// log lines, and every other as a control line; version 4's lines read as
/// what they are: the versions spoken up to 4, the grants within the
/// fifteen, `prompt` answering none, the listing a `ran` of
/// `list-save-points`, and the restore a `ran` of `restore` at exit 1; and
/// version 5's: the grants within the sixteen, the model's check a `ran` of
/// `check-model` read as the check's outcome (checked, a mismatch and an
/// unread base, its reason one of the contract's words), and the check
/// asked at version 4 refused as an ask unknown; and version 11's: what
/// stands for the agent and the two refusals of `trace_full`. The feed's
/// lines are its client's to read, below.
///
/// Perturbation (measured 2026-12-05): spell `ControlLine::Prompt` under
/// another tag, and the prompt's none fails to parse.
#[test]
fn every_service_line_parses() {
    let mut opening = false;
    let mut log = false;
    let mut feed = false;
    let mut by_case: Vec<(String, ControlLine)> = Vec::new();
    for s in said() {
        // **The intake is admin's and the worker's**, no connector's: its
        // `open` is the same answer.
        if s.from == "root" {
            opening = true;
            continue;
        }
        if s.from == "worker" {
            continue;
        }
        if s.from == "connector" {
            if let Ok(line) = serde_json::from_str::<OpeningLine>(&s.line) {
                opening = true;
                log = line.weaver_admin.purpose == admin_service::Purpose::Log;
                feed = line.weaver_admin.purpose == admin_service::Purpose::Trace;
            } else {
                log = false;
            }
            continue;
        }
        if opening {
            opening = false;
            let answer: OpeningAnswer = serde_json::from_str(&s.line)
                .unwrap_or_else(|e| panic!("{}: {e}: {}", s.case, s.line));
            // **The transcript is of a version 11 service**, so the one
            // opening refused, which asked 12, names 11 as the highest, the
            // version admin-con asks.
            if let OpeningAnswer::Refused(r) = &answer
                && let Some(versions) = &r.versions
            {
                assert_eq!(versions.iter().max(), Some(&admin_service::VERSION));
                assert_eq!(*versions, (1..=11).collect::<Vec<u64>>());
            }
            continue;
        }
        if log {
            admin_service::log_line(s.line.as_bytes())
                .unwrap_or_else(|e| panic!("{}: {e}: {}", s.case, s.line));
            continue;
        }
        if feed {
            continue;
        }
        let line: ControlLine =
            serde_json::from_str(&s.line).unwrap_or_else(|e| panic!("{}: {e}: {}", s.case, s.line));
        by_case.push((s.case, line));
    }
    let of = |case: &str| -> Vec<&ControlLine> {
        by_case
            .iter()
            .filter(|(c, _)| c == case)
            .map(|(_, l)| l)
            .collect()
    };
    match of("grants at version 4")[..] {
        [ControlLine::Grants { verbs }] => {
            let lines = admin_service::lines(4);
            assert!(
                verbs.iter().all(|v| lines.contains(&v.as_str())),
                "{verbs:?}"
            );
        }
        ref other => panic!("{other:?}"),
    }
    assert!(matches!(
        of("prompt none")[..],
        [
            ControlLine::Started { .. },
            ControlLine::Prompt(PromptAnswer::None(_))
        ]
    ));
    match of("save points")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("list-save-points", 0));
            assert_eq!(ran.answer["kind"], "save_points");
        }
        ref other => panic!("{other:?}"),
    }
    match of("restore named")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("restore", 1));
        }
        ref other => panic!("{other:?}"),
    }
    assert!(matches!(
        of("install prompt not granted")[..],
        [ControlLine::Refused(r)] if r.word == admin_service::word::NOT_GRANTED
    ));
    match of("grants at version 5")[..] {
        [ControlLine::Grants { verbs }] => {
            let lines = admin_service::lines(5);
            assert!(
                verbs.iter().all(|v| lines.contains(&v.as_str())),
                "{verbs:?}"
            );
            assert!(verbs.iter().any(|v| v == "check-model"), "{verbs:?}");
        }
        ref other => panic!("{other:?}"),
    }
    use crate::store::model_check::{CheckOutcome, reason_said};
    let checked = |case: &str| -> CheckOutcome {
        match of(case)[..] {
            [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
                assert_eq!(ran.verb, "check-model", "{case}");
                let outcome = crate::link::frames::VerbOutcome {
                    verb: ran.verb.clone(),
                    agent: "a1".into(),
                    exit_code: Some(ran.exit_code),
                    answer: Some(ran.answer.clone()),
                    raw_stdout: None,
                    stderr: Some(ran.stderr.clone()),
                    took: None,
                };
                CheckOutcome::of(&Ok(outcome)).1
            }
            ref other => panic!("{case}: {other:?}"),
        }
    };
    assert!(
        matches!(
            checked("model checked"),
            CheckOutcome::Checked { files: 1, .. }
        ),
        "{:?}",
        checked("model checked")
    );
    assert!(
        matches!(
            checked("model mismatch"),
            CheckOutcome::Mismatch { ref check, .. } if check == "file-type"
        ),
        "{:?}",
        checked("model mismatch")
    );
    match checked("model unread") {
        CheckOutcome::Unread { reason, .. } => {
            assert!(reason_said(&reason).is_some(), "{reason}")
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        of("check model at version 4")[..],
        [ControlLine::Refused(r)] if r.word == admin_service::word::ASK_UNKNOWN
    ));
    match of("grants at version 6")[..] {
        [ControlLine::Grants { verbs }] => {
            let lines = admin_service::lines(6);
            assert!(
                verbs.iter().all(|v| lines.contains(&v.as_str())),
                "{verbs:?}"
            );
            assert!(verbs.iter().any(|v| v == "seed"), "{verbs:?}");
        }
        ref other => panic!("{other:?}"),
    }
    // **The seed's answer names the contract's example as this server
    // writes it**: the prompt's digest and length, and each entry's key,
    // digest and length in the order sent, as the door checks them.
    let seed = super::state_seed::tests::example();
    match of("state seeded")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("seed", 0));
            let answer = &ran.answer;
            assert_eq!(answer["kind"], "state_seeded");
            let (_, sha256, bytes) = seed.prompt();
            assert_eq!(answer["sha256"], sha256);
            assert_eq!(answer["bytes"], bytes);
            assert!(admin_service::is_save_point(
                answer["save_point"].as_str().unwrap()
            ));
            let entries: Vec<(String, String, i64)> = answer["entries"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| {
                    (
                        e["key"].as_str().unwrap().to_owned(),
                        e["sha256"].as_str().unwrap().to_owned(),
                        e["bytes"].as_i64().unwrap(),
                    )
                })
                .collect();
            let sent: Vec<(String, String, i64)> = seed
                .entries()
                .iter()
                .map(|e| (e.key.clone(), e.sha256.clone(), i64::from(e.bytes)))
                .collect();
            assert_eq!(entries, sent);
        }
        ref other => panic!("{other:?}"),
    }
    match of("state refused: entries")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("seed", 1));
            let outcome = crate::link::frames::VerbOutcome {
                verb: ran.verb.clone(),
                agent: "a1".into(),
                exit_code: Some(ran.exit_code),
                answer: Some(ran.answer.clone()),
                raw_stdout: None,
                stderr: Some(ran.stderr.clone()),
                took: None,
            };
            assert_eq!(
                crate::surfaces::prepare::seed_refusal_said(&outcome),
                crate::surfaces::prepare::ENTRIES_REFUSED
            );
        }
        ref other => panic!("{other:?}"),
    }
    assert!(matches!(
        of("length outside the four framed asks")[..],
        [ControlLine::Refused(r)] if r.word == admin_service::word::ASK_MALFORMED
    ));
    assert!(matches!(
        of("seed state at version 5")[..],
        [ControlLine::Refused(r)] if r.word == admin_service::word::ASK_UNKNOWN
    ));
    // **Version 7's final lines carry the run's time** (WeaverAgent's
    // #771): `ran` and `fault` name `started_ms` and `elapsed_ms`, a `run`
    // answer's `ended` at 7 names them, and the same `ended` at 6 names
    // neither, rendered at the asking connection's version.
    match of("verb ran with its time")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!(
                (ran.verb.as_str(), ran.started_ms, ran.elapsed_ms),
                ("load", Some(1795651200000), Some(1840))
            );
        }
        ref other => panic!("{other:?}"),
    }
    match of("verb fault with its time")[..] {
        [ControlLine::Started { .. }, ControlLine::Fault(fault)] => {
            assert_eq!(
                (fault.verb.as_str(), fault.started_ms, fault.elapsed_ms),
                ("unload", Some(1795651200000), Some(1840))
            );
        }
        ref other => panic!("{other:?}"),
    }
    match of("run ended at version 7")[..] {
        [ControlLine::Run(run)] => match &run.ended {
            Some(admin_service::Final::Fault(f)) => {
                assert_eq!(
                    (f.started_ms, f.elapsed_ms),
                    (Some(1795651200000), Some(1840))
                )
            }
            other => panic!("{other:?}"),
        },
        ref other => panic!("{other:?}"),
    }
    // **Version 8's lines read as the schema's lay and the state's
    // install** (section 8.16): the grants within the eighteen, a lay laid
    // and a lay refused, each a `ran` of `lay-schema`, the install a `ran`
    // of `install-state`, and the seed on its alias a `ran` of `seed`.
    match of("grants at version 8")[..] {
        [ControlLine::Grants { verbs }] => {
            let lines = admin_service::lines(8);
            assert_eq!(lines.len(), 18);
            assert!(
                verbs.iter().all(|v| lines.contains(&v.as_str())),
                "{verbs:?}"
            );
        }
        ref other => panic!("{other:?}"),
    }
    for (case, exit, kind) in [
        ("schema laid", 0, "schema_laid"),
        ("schema refused: grammar", 1, "schema_refused"),
    ] {
        match of(case)[..] {
            [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
                assert_eq!((ran.verb.as_str(), ran.exit_code), ("lay-schema", exit));
                assert_eq!(ran.answer["kind"], kind);
            }
            ref other => panic!("{case}: {other:?}"),
        }
    }
    for (case, verb) in [
        ("state installed", "install-state"),
        ("seed state as the alias", "seed"),
    ] {
        match of(case)[..] {
            [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
                assert_eq!((ran.verb.as_str(), ran.exit_code), (verb, 0));
                assert_eq!(ran.answer["kind"], "state_seeded");
            }
            ref other => panic!("{case}: {other:?}"),
        }
    }
    match of("run ended at version 6")[..] {
        [ControlLine::Run(run)] => match &run.ended {
            Some(admin_service::Final::Fault(f)) => {
                assert_eq!((f.started_ms, f.elapsed_ms), (None, None))
            }
            other => panic!("{other:?}"),
        },
        ref other => panic!("{other:?}"),
    }
    // **Version 9's lines read as a held turn's answer, the tables'
    // install and a channel's conversation** (sections 8.17 to 8.19): the
    // grants within the twenty-two, each answer a `ran` of its line, and a
    // conversation holding a space refused `ask_malformed`.
    match of("grants at version 9")[..] {
        [ControlLine::Grants { verbs }] => {
            let lines = admin_service::lines(9);
            assert_eq!(lines.len(), 22);
            assert!(
                verbs.iter().all(|v| lines.contains(&v.as_str())),
                "{verbs:?}"
            );
            assert!(verbs.iter().any(|v| v == "set-conversation"), "{verbs:?}");
        }
        ref other => panic!("{other:?}"),
    }
    for (case, verb, exit, kind) in [
        ("held turn released", "release-turn", 0, "turn_released"),
        ("held turn not held", "release-turn", 1, "not_held"),
        ("tables installed", "install-tables", 0, "tables_installed"),
        (
            "tables refused: a row",
            "install-tables",
            1,
            "tables_refused",
        ),
        (
            "conversation kept",
            "set-conversation",
            0,
            "conversation_kept",
        ),
    ] {
        match of(case)[..] {
            [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
                assert_eq!((ran.verb.as_str(), ran.exit_code), (verb, exit), "{case}");
                assert_eq!(ran.answer["kind"], kind, "{case}");
            }
            ref other => panic!("{case}: {other:?}"),
        }
    }
    for case in [
        "held turn malformed",
        "conversation malformed",
        "loop installed malformed",
    ] {
        assert!(
            matches!(
                of(case)[..],
                [ControlLine::Refused(r)] if r.word == admin_service::word::ASK_MALFORMED
            ),
            "{case}"
        );
    }
    // **Version 10's lines read as the loops by name** (section 8.9): the
    // named install a `ran` of `install-loop` naming the loop and its cap,
    // the read's header naming the loop asked and framing bytes, a loop not
    // laid `none`, the list in name order within the contract's shapes, and
    // the removal and the removal of a loop not laid each a `ran` of
    // `remove-loop`.
    match of("loop installed by name")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("install-loop", 0));
            assert_eq!(ran.answer["kind"], "loop_installed");
            assert_eq!(
                (&ran.answer["name"], &ran.answer["max_decodes"]),
                (&serde_json::json!("triage"), &serde_json::json!(8))
            );
        }
        ref other => panic!("{other:?}"),
    }
    match of("loop read by name")[..] {
        [
            ControlLine::Started { .. },
            ControlLine::Loop(admin_service::LoopAnswer::Laid(header)),
        ] => {
            assert_eq!(header.judge_at(10, "triage"), Ok(WIRES.len()));
            assert_eq!(header.sha256, admin_service::sha256_hex(WIRES));
            assert!(header.judge_at(10, "default").is_err());
            assert!(header.judge_at(9, "triage").is_err());
        }
        ref other => panic!("{other:?}"),
    }
    assert!(matches!(
        of("loop not laid")[..],
        [
            ControlLine::Started { .. },
            ControlLine::Loop(admin_service::LoopAnswer::None(_))
        ]
    ));
    match of("loops listed")[..] {
        [ControlLine::Started { .. }, ControlLine::Loops(loops)] => {
            assert_eq!(admin_service::judge_loops(loops), Ok(()));
            let named: Vec<(&str, u64)> = loops
                .iter()
                .map(|l| (l.name.as_str(), l.max_decodes))
                .collect();
            assert_eq!(named, [("default", 8), ("triage", 3)]);
        }
        ref other => panic!("{other:?}"),
    }
    for (case, kind) in [
        ("loop removed", "loop_removed"),
        ("loop to remove not laid", "no_loop"),
    ] {
        match of(case)[..] {
            [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
                assert_eq!((ran.verb.as_str(), ran.exit_code), ("remove-loop", 0));
                assert_eq!(ran.answer["kind"], kind, "{case}");
            }
            ref other => panic!("{case}: {other:?}"),
        }
    }
    // **Version 11's control lines read as the trace's settings** (section
    // 8.5.4): what stands, whose sizes are the test service's own and so
    // outside the contract's shape; a size refused, naming the ceiling; and
    // an agent with no entry.
    match of("trace_full read")[..] {
        [ControlLine::TraceFull(answer)] => {
            assert_eq!(
                *answer,
                TraceFull {
                    on_full: OnFull::Hold,
                    buffer: 65536,
                    ceiling: 65536
                }
            );
            assert!(!answer.holds(), "below the contract's least buffer");
        }
        ref other => panic!("{other:?}"),
    }
    for (case, want, ceiling) in [
        ("trace_full refused", word::BUFFER_REFUSED, Some(65536)),
        ("trace_full of no agent", word::AGENT_UNKNOWN, None),
    ] {
        match of(case)[..] {
            [ControlLine::Refused(r)] => {
                assert_eq!((r.word.as_str(), r.ceiling), (want, ceiling), "{case}")
            }
            ref other => panic!("{case}: {other:?}"),
        }
    }
    // **The seed's line names the example's frame**: its length and digest
    // are those of the frame this server writes for the example.
    let line = said()
        .into_iter()
        .find(|s| s.case == "state seeded" && s.from == "connector")
        .unwrap();
    match serde_json::from_str::<Ask>(&line.line).unwrap() {
        Ask::SeedState { length, sha256, .. } => {
            assert_eq!(length as usize, seed.size());
            assert_eq!(sha256, seed.sha256());
        }
        other => panic!("{other:?}"),
    }
}

/// **The schema file the transcript's `lay_schema` carries**: WeaverAgent's
/// own example, 100 bytes of the digest its line names.
pub(crate) const SCHEMA_EXAMPLE: &[u8] = b"[[table]]\nname = \"entries\"\nkey = \"key\"\n\n[[table.column]]\nname = \"key\"\ntype = \"text\"\nrequired = true\n";

/// A schema of `routes` alone, in its fixed shape.
pub(crate) const ROUTED: &str = r#"
[[table]]
name = "routes"
key = "position"
[[table.column]]
name = "position"
type = "integer"
required = true
[[table.column]]
name = "caller_kind"
type = "text"
required = true
[[table.column]]
name = "caller"
type = "integer"
required = true
[[table.column]]
name = "loop"
type = "text"
required = true
[[table.column]]
name = "approved_by"
type = "text"
required = true
[[table.column]]
name = "approved_at"
type = "text"
required = true
"#;

/// A schema of `routes` and a table `note` its one named append names.
pub(crate) fn appended() -> String {
    format!(
        "{ROUTED}\n[[table]]\nname = \"note\"\nkey = \"id\"\n\
         [[table.column]]\nname = \"id\"\ntype = \"integer\"\nrequired = true\n\
         [[table.column]]\nname = \"origin\"\ntype = \"text\"\nrequired = true\n\
         [[table.column]]\nname = \"body\"\ntype = \"text\"\nrequired = true\n\
         [[append]]\nname = \"keep\"\ntable = \"note\"\n\
         binding = [{{ column = \"origin\", input = \"origin\" }}, {{ column = \"body\", input = \"received\" }}]\n"
    )
}

/// **The wire file the transcript's version 10 loop asks carry**:
/// WeaverAgent's own example, 41 bytes of the digest their lines name.
const WIRES: &[u8] = b"{\"grants\":{}}\nRECALL_TURNS = 4\n# the end\n";

/// **The tables the transcript's `install_tables` carries**: WeaverAgent's
/// own example, 152 bytes of the digest its line names.
const TABLES: &[u8] = br#"{"entries":{"routes":[{"position":0,"caller_kind":"uid","caller":4000,"loop":"ste-default","approved_by":"pe-1","approved_at":"2026-12-17T00:00:00Z"}]}}"#;

/// **admin-con's invoker speaks version 8's lines**: against the same
/// server, opened at 8 as below a service of version 8, it reads the
/// eighteen's grants (the transcript's four
/// at 8), states `move`, lays the example schema (`schema_laid`, its
/// version 3 and origin as the line names them), installs the seed's
/// example as the state (`state_seeded`, run on `install-state`) and seeds
/// it on its alias, and every line it sent is one of the transcript's.
///
/// Perturbation (measured 2026-12-15): order `lay_schema`'s members
/// version after origin, and the server holds no such line, closes, and the
/// lay is not answered.
#[tokio::test]
async fn the_invoker_speaks_version_8s_lines() {
    let (_dir, socket, strays) = replay_server();
    let invoker = ServiceInvoker::new(&socket, "a1", SOON);
    invoker.opens_below("0123456789abcdef", 8);
    let grants = tokio::time::timeout(SOON, invoker.grants())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        grants,
        ["seed", "check-model", "lay-schema", "install-state"]
    );
    assert_eq!(invoker.version(), Some(8));
    assert!(invoker.speaks_seed());
    assert!(invoker.speaks_move());
    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    let laid = tokio::time::timeout(
        SOON,
        invoker.lay_schema(
            "a1",
            &admin_service::sha256_hex(SCHEMA_EXAMPLE),
            3,
            "sv-0123456789abcdef",
            SCHEMA_EXAMPLE,
            &person,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(laid.exit_code, Some(0), "{laid:?}");
    let answer = laid.answer.unwrap();
    assert_eq!(answer["kind"], "schema_laid");
    assert_eq!(
        (answer["version"].as_u64(), answer["again"].as_bool()),
        (Some(3), Some(false))
    );
    let seed = super::state_seed::tests::example();
    let installed = tokio::time::timeout(
        SOON,
        invoker.install_state("a1", seed.sha256(), &seed.bytes, &person),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(installed.exit_code, Some(0), "{installed:?}");
    assert_eq!(installed.answer.unwrap()["kind"], "state_seeded");
    let seeded = tokio::time::timeout(
        SOON,
        invoker.seed_state("a1", seed.sha256(), &seed.bytes, &person),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(seeded.exit_code, Some(0), "{seeded:?}");
    assert!(
        strays.lock().unwrap().is_empty(),
        "{:?}",
        strays.lock().unwrap()
    );
}

/// **A server that answers from the transcript alone**: each line a
/// connection sends is found among the transcript's connector lines, first
/// under the version its connection opened at and then under any, and is
/// answered by the service lines that follow it there; a `loop` header is
/// followed by the bytes of the example of its digest, which the transcript
/// does not keep. A line naming
/// `length` has exactly that many bytes read after it, which must be of the
/// digest it names. A line the transcript does not hold, or bytes short or
/// of another digest, is recorded and the connection closed.
fn replay_server() -> (
    tempfile::TempDir,
    std::path::PathBuf,
    Arc<Mutex<Vec<String>>>,
) {
    let mut table: Vec<(u64, String, Vec<String>)> = Vec::new();
    let mut version = 1;
    let said = said();
    for (at, s) in said.iter().enumerate() {
        if s.from != "connector" {
            continue;
        }
        if let Ok(opening) = serde_json::from_str::<OpeningLine>(&s.line) {
            version = opening.weaver_admin.version;
        }
        let answers = said[at + 1..]
            .iter()
            .take_while(|n| n.from == "service")
            .map(|n| n.line.clone())
            .collect();
        table.push((version, s.line.clone(), answers));
    }
    let dir = crate::test_dir::socket_dir().unwrap();
    let socket = dir.path().join(crate::test_dir::SOCKET);
    let listener = UnixListener::bind(&socket).unwrap();
    let strays = Arc::new(Mutex::new(Vec::new()));
    let unheard = strays.clone();
    tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let table = table.clone();
            let strays = unheard.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(stream);
                let mut opened = 0;
                // **A line asked twice of one connection** is answered in
                // the transcript's order: the search starts past the last
                // line found, and from the first where none follows.
                let mut past = 0;
                loop {
                    let Ok(Some(line)) = admin_service::read_line(&mut reader, 4096).await else {
                        return;
                    };
                    let mut line = String::from_utf8(line).unwrap();
                    if line.ends_with('\n') {
                        line.pop();
                    }
                    if let Ok(opening) = serde_json::from_str::<OpeningLine>(&line) {
                        opened = opening.weaver_admin.version;
                    }
                    // **A framed ask's bytes** (section 8.9): read to the
                    // count its line names and checked against its digest.
                    let framed = serde_json::from_str::<serde_json::Value>(&line)
                        .ok()
                        .and_then(|v| v.as_object().and_then(|o| o.values().next().cloned()))
                        .filter(|body| body.get("length").is_some());
                    if let Some(body) = framed {
                        let length = body["length"].as_u64().unwrap_or(0) as usize;
                        let mut bytes = vec![0u8; length];
                        let read = reader.read_exact(&mut bytes).await;
                        if read.is_err()
                            || body["sha256"].as_str() != Some(&admin_service::sha256_hex(&bytes))
                        {
                            strays.lock().unwrap().push(format!("{line}: its bytes"));
                            return;
                        }
                    }
                    let at = |from: usize, version: Option<u64>| {
                        table[from..]
                            .iter()
                            .position(|(v, l, _)| version.is_none_or(|w| *v == w) && *l == line)
                            .map(|i| from + i)
                    };
                    let found = at(past, Some(opened))
                        .or_else(|| at(0, Some(opened)))
                        .or_else(|| at(0, None));
                    let Some(found) = found else {
                        strays.lock().unwrap().push(line);
                        return;
                    };
                    past = found + 1;
                    let answers = &table[found].2;
                    for answer in answers {
                        let stream = reader.get_mut();
                        let _ = stream.write_all(format!("{answer}\n").as_bytes()).await;
                        // **A read's frame follows its header** (section
                        // 8.9): the transcript keeps the header alone, so
                        // the example whose digest it names is sent after.
                        let named = serde_json::from_str::<serde_json::Value>(answer)
                            .ok()
                            .and_then(|v| v["loop"]["sha256"].as_str().map(str::to_owned));
                        if let Some(sha256) = named
                            && let Some(frame) = [WIRES]
                                .into_iter()
                                .find(|f| admin_service::sha256_hex(f) == sha256)
                        {
                            let _ = stream.write_all(frame).await;
                        }
                    }
                }
            });
        }
    });
    (dir, socket, strays)
}

/// **admin-con's invoker speaks the transcript's lines**: against a server
/// answering from the transcript alone, opened at 7 as below a service of
/// version 7, it reads the grants
/// (`load` and `unload`, the transcript's grant at 7), asks a `load` that
/// ran and an `unload` that faulted, each with the run's time (the `load`'s
/// carried beside its answer, the `unload`'s said in its fault), asks the
/// model's check
/// (`model_checked` at exit 0), seeds the contract's example
/// (`state_seeded` at exit 0, its frame of the digest its line names),
/// reads the prompt (none), lists the
/// save points (empty), and names a save point (`restore_unnamed`, after the
/// baseline every verb takes), and every line it sent is one of the
/// transcript's.
///
/// Perturbation (measured 2026-12-05): send the listing as a `verb` ask of
/// `list-save-points`, and the server finds no such line of the transcript
/// and the stray is named.
#[tokio::test]
async fn the_invoker_speaks_the_transcripts_lines() {
    let (_dir, socket, strays) = replay_server();
    let invoker = ServiceInvoker::new(&socket, "a1", SOON);
    // **As after a service of version 7 refused 8**: the transcript holds
    // version 7's verbs with the run's time, and no verb at version 8.
    invoker.opens_below("0123456789abcdef", 7);
    let grants = tokio::time::timeout(SOON, invoker.grants())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(grants, ["load", "unload"]);
    assert_eq!(invoker.version(), Some(7));
    assert!(invoker.speaks_prompt());
    assert!(invoker.speaks_seed());
    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    let loaded = tokio::time::timeout(SOON, invoker.run("a1", "load", &person))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.exit_code, Some(0), "{loaded:?}");
    assert_eq!(
        loaded.took,
        Some(crate::link::frames::Took {
            started_ms: 1795651200000,
            elapsed_ms: 1840
        })
    );
    let unloaded = tokio::time::timeout(SOON, invoker.run("a1", "unload", &person))
        .await
        .unwrap();
    match unloaded {
        Err(fault) => {
            assert_eq!(fault.kind, VerbFault::FAULT, "{fault:?}");
            assert!(
                fault.message.starts_with("unload ran 1.84 s and ended"),
                "{fault:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    let checked = tokio::time::timeout(SOON, invoker.check_model("a1", &person))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(checked.exit_code, Some(0), "{checked:?}");
    assert_eq!(checked.answer.unwrap()["kind"], "model_checked");
    let seed = super::state_seed::tests::example();
    let seeded = tokio::time::timeout(
        SOON,
        invoker.seed_state("a1", seed.sha256(), &seed.bytes, &person),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(seeded.exit_code, Some(0), "{seeded:?}");
    assert_eq!(seeded.answer.unwrap()["kind"], "state_seeded");
    let read = tokio::time::timeout(SOON, invoker.read_prompt("a1", &Principal::Server))
        .await
        .unwrap();
    assert!(matches!(read, Ok(PromptRead::None)), "{read:?}");
    let listed = tokio::time::timeout(SOON, invoker.save_points("a1", &Principal::Server))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(listed.exit_code, Some(0), "{listed:?}");
    assert_eq!(listed.answer.unwrap()["kind"], "save_points");
    let named = tokio::time::timeout(
        SOON,
        invoker.restore_named("a1", "0003-20261204T231500Z.save-point", &Principal::Server),
    )
    .await
    .unwrap();
    let named: Result<_, VerbFault> = named;
    let named = named.unwrap();
    assert_eq!(named.exit_code, Some(1), "{named:?}");
    assert_eq!(named.answer.unwrap()["kind"], "restore_unnamed");
    assert!(
        strays.lock().unwrap().is_empty(),
        "{:?}",
        strays.lock().unwrap()
    );
}

/// **admin-con's invoker speaks versions 9 and 10's lines**: against the
/// same server, opened at 9 as below a service of version 9, it reads the
/// four lines the transcript grants at 9, releases a held turn
/// (`turn_released` naming the run and turn sent), installs the tables
/// (`tables_installed`, its frame of the digest its line names) and sets
/// channel 0's conversation (`conversation_kept` at `next_load`); then,
/// opened at 10 as below a service of version 10, it installs the loop `triage` with no cap
/// (`loop_installed` naming its cap of 8), reads it back by name (its
/// bytes), reads a loop not laid (none), lists the laid loops (two, in name
/// order), and removes `triage` (`loop_removed`) and a loop not laid
/// (`no_loop`); and every line it sent is one of the transcript's.
///
/// Perturbation (measured 2026-12-18): send the named install's ask with
/// no `name` at version 10, and the server holds no such line, closes, and
/// the install did not run.
#[tokio::test]
async fn the_invoker_speaks_version_9_and_10s_lines() {
    let (_dir, socket, strays) = replay_server();
    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    let at9 = ServiceInvoker::new(&socket, "a1", SOON);
    at9.opens_below("0123456789abcdef", 9);
    let grants = tokio::time::timeout(SOON, at9.grants())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        grants,
        [
            "release-turn",
            "refuse-turn",
            "install-tables",
            "set-conversation"
        ]
    );
    assert_eq!(at9.version(), Some(9));
    let released = tokio::time::timeout(
        SOON,
        at9.held_turn(
            "a1",
            admin_service::HeldAnswer::Release,
            "r-1",
            "7",
            &person,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        released.answer,
        Some(serde_json::json!({"kind": "turn_released", "run": "r-1", "turn": "7"}))
    );
    let tables = tokio::time::timeout(
        SOON,
        at9.install_tables("a1", &admin_service::sha256_hex(TABLES), TABLES, &person),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(tables.exit_code, Some(0), "{tables:?}");
    assert_eq!(tables.answer.unwrap()["kind"], "tables_installed");
    let kept = tokio::time::timeout(
        SOON,
        at9.set_conversation("a1", 0, Some("c-2026-12-16-a"), &person),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        kept.answer,
        Some(serde_json::json!({
            "kind": "conversation_kept",
            "channel": 0,
            "conversation": "c-2026-12-16-a",
            "at": "next_load",
        }))
    );

    let at10 = ServiceInvoker::new(&socket, "a1", SOON);
    at10.opens_below(INSTANCE, 10);
    let installed = tokio::time::timeout(
        SOON,
        at10.install_named_loop(
            "a1",
            "triage",
            None,
            &admin_service::sha256_hex(WIRES),
            WIRES,
            &person,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(at10.version(), Some(10));
    let answer = installed.answer.unwrap();
    assert_eq!(
        (answer["kind"].as_str(), answer["max_decodes"].as_u64()),
        (Some("loop_installed"), Some(8))
    );
    let read = tokio::time::timeout(
        SOON,
        at10.read_named_loop("a1", "triage", &Principal::Server),
    )
    .await
    .unwrap()
    .unwrap();
    match read {
        LoopRead::Laid { bytes, .. } => assert_eq!(bytes, WIRES),
        other => panic!("{other:?}"),
    }
    let absent = tokio::time::timeout(
        SOON,
        at10.read_named_loop("a1", "absent", &Principal::Server),
    )
    .await
    .unwrap();
    assert!(matches!(absent, Ok(LoopRead::None)), "{absent:?}");
    let listed = tokio::time::timeout(SOON, at10.list_loops("a1", &Principal::Server))
        .await
        .unwrap()
        .unwrap();
    match listed {
        LoopsRead::Listed(loops) => {
            let names: Vec<&str> = loops.iter().map(|l| l.name.as_str()).collect();
            assert_eq!(names, ["default", "triage"]);
        }
        other => panic!("{other:?}"),
    }
    for (name, kind) in [("triage", "loop_removed"), ("absent", "no_loop")] {
        let removed = tokio::time::timeout(SOON, at10.remove_loop("a1", name, &Principal::Server))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(removed.exit_code, Some(0), "{removed:?}");
        assert_eq!(removed.answer.unwrap()["kind"], kind, "{name}");
    }
    assert!(
        strays.lock().unwrap().is_empty(),
        "{:?}",
        strays.lock().unwrap()
    );
}

/// **admin-con's invoker speaks version 11's settings**: against the same
/// server, opened at admin-con's own version, a read is answered
/// `unknown`, since the transcript's service is one under test whose sizes
/// are below the contract's least and the answer is not taken; a size it
/// refuses comes back `buffer_refused` naming the ceiling; an agent it holds
/// no entry for comes back `agent_unknown`; and every line sent is one of
/// the transcript's.
///
/// Perturbation (measured 2026-12-27): write an unset `buffer` as null, and
/// the server holds no such line and the stray is named.
#[tokio::test]
async fn the_invoker_speaks_version_11s_settings() {
    let (_dir, socket, strays) = replay_server();
    let a1 = ServiceInvoker::new(&socket, "a1", SOON);
    let read = tokio::time::timeout(SOON, a1.trace_full(None, None))
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(a1.version(), Some(admin_service::VERSION));
    assert_eq!(read.kind, VerbFault::UNKNOWN, "{read:?}");
    assert!(read.message.contains("buffer: 65536"), "{read:?}");
    let refused = tokio::time::timeout(SOON, a1.trace_full(None, Some(1)))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        refused,
        TraceFullBack::Refused(TraceFullRefused {
            word: word::BUFFER_REFUSED.into(),
            ceiling: Some(65536),
        })
    );
    let nobody = ServiceInvoker::new(&socket, "nobody", SOON);
    let unknown = tokio::time::timeout(SOON, nobody.trace_full(Some(OnFull::MarkGap), None))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        unknown,
        TraceFullBack::Refused(TraceFullRefused {
            word: word::AGENT_UNKNOWN.into(),
            ceiling: None,
        })
    );
    assert!(
        strays.lock().unwrap().is_empty(),
        "{:?}",
        strays.lock().unwrap()
    );
}

/// **admin-con's client of the feed speaks the transcript's feed**: of the
/// same server it opens the trace at version 11, asks from line 1, reads
/// lines 1 to 3 as their bytes, each naming the digest of the line before
/// it, reports line 3 taken, reads the `idle` and line 4, the run's end, and
/// asking from line 1 again reads `gone` from line 4 and line 4 again; a
/// `taken` above the highest line sent, which the transcript's service
/// refuses, is never written; and every line sent is one of the
/// transcript's. The refusal itself, served whole with the lines before it,
/// is read as the service's word.
///
/// Perturbation (measured 2026-12-27): spell the client's `taken` ask `took`,
/// and the server holds no such line and the stray is named.
#[tokio::test]
async fn the_feeds_client_speaks_the_transcripts_feed() {
    async fn next(client: &mut feed::Feed) -> Got {
        tokio::time::timeout(SOON, client.next())
            .await
            .expect("a line of the transcript")
    }
    async fn line(client: &mut feed::Feed, at: u64, want: &[u8]) {
        match next(client).await {
            Got::Line { n, bytes, .. } => assert_eq!((n, bytes.as_slice()), (at, want)),
            other => panic!("line {at}: {other:?}"),
        }
    }
    let lines = numbered();
    assert_eq!(lines.len(), 4);
    let mut before = super::catch::ZEROS.to_owned();
    for line in &lines {
        let value: serde_json::Value = serde_json::from_slice(line).unwrap();
        assert_eq!(value["prev"], before);
        before = admin_service::sha256_hex(line);
    }

    let (_dir, socket, strays) = replay_server();
    let Dial::Open(mut client) = feed::dial(&socket, "a1").await else {
        panic!("the trace's opening was not answered open");
    };
    assert_eq!(client.instance, INSTANCE);
    client.from(1).await.unwrap();
    for (i, want) in lines[..3].iter().enumerate() {
        line(&mut client, i as u64 + 1, want).await;
    }
    client.taken(3).await.unwrap();
    assert!(matches!(next(&mut client).await, Got::Idle { next: 4 }));
    line(&mut client, 4, &lines[3]).await;
    client.from(1).await.unwrap();
    assert!(matches!(next(&mut client).await, Got::Gone { oldest: 4 }));
    line(&mut client, 4, &lines[3]).await;
    assert_eq!(client.taken(9).await, Err(Untaken::NotCarried));
    assert!(
        strays.lock().unwrap().is_empty(),
        "{:?}",
        strays.lock().unwrap()
    );

    let mut whole = feed_lines()
        .into_iter()
        .map(|s| format!("{}\n", s.line).into_bytes());
    let fake = FakeService::start(&["show"], "idle");
    fake.with(|s| {
        s.speaks = admin_service::FEED_VERSION;
        s.feeds.push_back(Served {
            open: whole.next().unwrap(),
            lines: whole.collect(),
            closes: true,
        });
    });
    let Dial::Open(mut client) = feed::dial(&fake.socket, "a1").await else {
        panic!("the trace's opening was not answered open");
    };
    client.from(1).await.unwrap();
    let refused = loop {
        match next(&mut client).await {
            Got::Refused { word, .. } => break word,
            Got::Ended(why) => panic!("ended before the refusal: {why}"),
            _ => {}
        }
    };
    assert_eq!(refused, word::ASK_MALFORMED);
}
