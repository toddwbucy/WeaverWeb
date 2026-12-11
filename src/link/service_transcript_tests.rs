//! conforms: web-the-service-transcript-is-its-pin
//!
//! **The service's kept transcript** (`weaver-admin-operator-contract`
//! section 8.10): `tests/fixtures/service-transcript.ndjson` is WeaverAgent's
//! own transcript of its service, versions 1 to 5, carried byte for byte from
//! its commit `59b9eb01`, the merge of `toddwbucy/WeaverAgent#757`, and pinned
//! here by SHA-256. Each line is one JSON object: the `case`, who
//! sent the line (`connector` or `service`), and the `line` itself.
//!
//! It is read three ways: every line a connector sends that this
//! repository's types can say is said byte for byte; every line the service
//! sends parses to this repository's type for it, version 5's answers to the
//! model's check read as the check's outcomes; and admin-con's own invoker,
//! asking version 4's three reads and a restore of a server that answers
//! from the transcript alone, sends exactly the transcript's lines.

use super::admin_con::Invoker;
use super::admin_service::{
    self, Ask, ControlLine, OpeningAnswer, OpeningLine, PromptAnswer, to_line,
};
use super::frames::{Principal, VerbFault};
use super::service_invoker::{PromptRead, ServiceInvoker};
use super::tests::SOON;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

/// The transcript, as carried.
const TRANSCRIPT: &[u8] = include_bytes!("../../tests/fixtures/service-transcript.ndjson");

/// **The transcript's SHA-256**, compared with WeaverAgent's at every push
/// word. A change on WeaverAgent's side moves it in a commit of its own.
pub(crate) const TRANSCRIPT_SHA256: &str =
    "2855e7c7b054f0ff1dba6a537631bce20635cd9f02df197a650f4c62953ea980";

/// The connector's lines the contract writes to be refused, which no type
/// of this repository can say: a purpose it does not have, an ask it does
/// not have, and an ask naming `length` that frames no bytes.
const UNSAYABLE: [&str; 5] = [
    "opening refused: purpose",
    "ask unknown",
    "length outside install_loop",
    "length outside install_loop and gate_adopt",
    "length outside the three framed asks",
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

/// **The transcript is its pin**, 98 lines, each from the connector or the
/// service.
///
/// Perturbation (measured 2026-12-05): one byte of the fixture changed, and
/// the pin fails.
#[test]
fn the_transcript_is_its_pin() {
    assert_eq!(admin_service::sha256_hex(TRANSCRIPT), TRANSCRIPT_SHA256);
    let said = said();
    assert_eq!(said.len(), 98);
    assert!(
        said.iter()
            .all(|s| s.from == "connector" || s.from == "service")
    );
}

/// **Every connector line this repository's types can say is said byte for
/// byte**: parsed to the opening's type or to an ask and written again by
/// the one writer the connector uses, it is the transcript's line; the lines
/// no type can say are exactly the contract's deliberate refusals. So the
/// member order, the names and the nesting of every ask of versions 1 to 5,
/// `install_prompt`, `prompt`, `save_points`, `restore_named` and
/// `check_model` among them, are the service's.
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
            // **The transcript is of a version 5 service** (WeaverAgent's
            // `59b9eb01`), so a refusal here names 5, the model's check, as
            // the highest.
            if let OpeningAnswer::Refused(r) = &answer
                && let Some(versions) = &r.versions
            {
                assert_eq!(versions.iter().max(), Some(&5), "{versions:?}");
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
}

/// **A server that answers from the transcript alone**: each line a
/// connection sends is found among the transcript's connector lines, first
/// under the version its connection opened at and then under any, and is
/// answered by the service lines that follow it there. A line the
/// transcript does not hold is recorded and the connection closed.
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
/// answering from the transcript alone, it opens at 5, reads the grants
/// (`check-model` alone, the transcript's grant at 5), asks the model's
/// check (`model_checked` at exit 0), reads the prompt (none), lists the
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
    assert_eq!(grants, ["check-model"]);
    assert_eq!(invoker.version(), Some(5));
    assert!(invoker.speaks_prompt());
    let person = Principal::Person {
        person_id: "pe-0123456789abcdef".into(),
    };
    let checked = tokio::time::timeout(SOON, invoker.check_model("a1", &person))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(checked.exit_code, Some(0), "{checked:?}");
    assert_eq!(checked.answer.unwrap()["kind"], "model_checked");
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
