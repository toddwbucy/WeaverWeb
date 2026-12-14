//! conforms: web-the-service-transcript-is-its-pin
//!
//! **The service's kept transcript** (`weaver-admin-operator-contract`
//! section 8.10): `tests/fixtures/service-transcript.ndjson` is WeaverAgent's
//! own transcript of its service, versions 1 to 8, carried byte for byte from
//! its commit `d9cb3b35`, the merge of `toddwbucy/WeaverAgent#783`, and pinned
//! here by SHA-256. admin-con speaks version 7, which a version 8 service
//! speaks too; version 8's two asks, `lay_schema` and `install_state`, are
//! not yet this repository's to say. Each line is one JSON object: the `case`, who
//! sent the line (`connector` or `service`), and the `line` itself.
//!
//! It is read three ways: every line a connector sends that this
//! repository's types can say is said byte for byte; every line the service
//! sends parses to this repository's type for it, version 5's answers to the
//! model's check read as the check's outcomes, version 6's to the seed as
//! the seed's and version 7's final lines with the run's time; and admin-con's
//! own invoker, asking a verb at version 7, asking the model's check, the
//! state's seed, version 4's three reads and a restore of a server that
//! answers from the transcript alone, sends exactly the transcript's lines
//! and the seed's frame of the digest its line names.

use super::admin_con::Invoker;
use super::admin_service::{
    self, Ask, ControlLine, OpeningAnswer, OpeningLine, PromptAnswer, to_line,
};
use super::frames::{Principal, VerbFault};
use super::service_invoker::{PromptRead, ServiceInvoker};
use super::tests::SOON;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

/// The transcript, as carried.
const TRANSCRIPT: &[u8] = include_bytes!("../../tests/fixtures/service-transcript.ndjson");

/// **The transcript's SHA-256**, compared with WeaverAgent's at every push
/// word. A change on WeaverAgent's side moves it in a commit of its own.
pub(crate) const TRANSCRIPT_SHA256: &str =
    "2bac54fa4bd5a45d972b5b6aa528807d79881eb8f0633a577d8916e36b3cba11";

/// The connector's lines no type of this repository can say, in the
/// transcript's order: the contract's deliberate refusals (a purpose it does
/// not have, an ask it does not have, an ask naming `length` that frames no
/// bytes, a seed naming no frame, and `lay_schema` asked at version 7), and
/// version 8's `lay_schema` and `install_state`, which this repository does
/// not yet say.
const UNSAYABLE: [&str; 12] = [
    "opening refused: purpose",
    "ask unknown",
    "length outside install_loop",
    "length outside install_loop and gate_adopt",
    "length outside the three framed asks",
    "length outside the four framed asks",
    "seed state at version 5",
    "schema laid",
    "schema refused: grammar",
    "state installed",
    "length outside the six framed asks",
    "lay schema at version 7",
];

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

/// **The transcript is its pin**, 152 lines, each from the connector or the
/// service.
///
/// Perturbation (measured 2026-12-05): one byte of the fixture changed, and
/// the pin fails.
#[test]
fn the_transcript_is_its_pin() {
    assert_eq!(admin_service::sha256_hex(TRANSCRIPT), TRANSCRIPT_SHA256);
    let said = said();
    assert_eq!(said.len(), 152);
    assert!(
        said.iter()
            .all(|s| s.from == "connector" || s.from == "service")
    );
}

/// **Every connector line this repository's types can say is said byte for
/// byte**: parsed to the opening's type or to an ask and written again by
/// the one writer the connector uses, it is the transcript's line; the lines
/// no type can say are exactly the contract's deliberate refusals. So the
/// member order, the names and the nesting of every ask of versions 1 to 7,
/// `install_prompt`, `prompt`, `save_points`, `restore_named`,
/// `check_model` and `seed_state` among them, are the service's.
///
/// Perturbation (measured 2026-12-05): order `restore_named`'s members
/// principal first, and its line is named.
#[test]
fn every_connector_line_our_types_can_say_is_said_byte_for_byte() {
    let mut unsaid = Vec::new();
    let mut asks = Vec::new();
    for s in said().into_iter().filter(|s| s.from == "connector") {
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
/// asked at version 4 refused as an ask unknown.
///
/// Perturbation (measured 2026-12-05): spell `ControlLine::Prompt` under
/// another tag, and the prompt's none fails to parse.
#[test]
fn every_service_line_parses() {
    let mut opening = false;
    let mut log = false;
    let mut by_case: Vec<(String, ControlLine)> = Vec::new();
    for s in said() {
        if s.from == "connector" {
            if let Ok(line) = serde_json::from_str::<OpeningLine>(&s.line) {
                opening = true;
                log = line.weaver_admin.purpose == admin_service::Purpose::Log;
            } else {
                log = false;
            }
            continue;
        }
        if opening {
            opening = false;
            let answer: OpeningAnswer = serde_json::from_str(&s.line)
                .unwrap_or_else(|e| panic!("{}: {e}: {}", s.case, s.line));
            // **The transcript is of a version 8 service** (version 8
            // since WeaverAgent's `d9cb3b35`), so a refusal here names 8,
            // the schema laid, as the highest, the one opening refused
            // asked 9, and admin-con's own version is one it speaks.
            if let OpeningAnswer::Refused(r) = &answer
                && let Some(versions) = &r.versions
            {
                assert_eq!(versions.iter().max(), Some(&8), "{versions:?}");
                assert!(versions.contains(&admin_service::VERSION), "{versions:?}");
            }
            continue;
        }
        if log {
            admin_service::log_line(s.line.as_bytes())
                .unwrap_or_else(|e| panic!("{}: {e}: {}", s.case, s.line));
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
    match of("run ended at version 6")[..] {
        [ControlLine::Run(run)] => match &run.ended {
            Some(admin_service::Final::Fault(f)) => {
                assert_eq!((f.started_ms, f.elapsed_ms), (None, None))
            }
            other => panic!("{other:?}"),
        },
        ref other => panic!("{other:?}"),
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

/// **A server that answers from the transcript alone**: each line a
/// connection sends is found among the transcript's connector lines, first
/// under the version its connection opened at and then under any, and is
/// answered by the service lines that follow it there. A line naming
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
                    let found = table
                        .iter()
                        .find(|(v, l, _)| *v == opened && *l == line)
                        .or_else(|| table.iter().find(|(_, l, _)| *l == line));
                    let Some((_, _, answers)) = found else {
                        strays.lock().unwrap().push(line);
                        return;
                    };
                    for answer in answers {
                        let stream = reader.get_mut();
                        let _ = stream.write_all(format!("{answer}\n").as_bytes()).await;
                    }
                }
            });
        }
    });
    (dir, socket, strays)
}

/// **admin-con's invoker speaks the transcript's lines**: against a server
/// answering from the transcript alone, it opens at 7, reads the grants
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
