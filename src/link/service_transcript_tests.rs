//! conforms: web-the-service-transcript-is-its-pin
//!
//! **The service's kept transcript** (`weaver-admin-operator-contract`
//! section 8.10): WeaverAgent's own transcript of its service, which speaks
//! version 14 alone, as `weaver-connectors` holds it at the pin. Each line is
//! one JSON object: the `case`, who sent the line (`connector`, `service`, or,
//! for the one intake, `root` and `worker`), and the `line` itself.
//!
//! It is read two ways here, and by `weaver-connectors`' own tests for every
//! line a connector sends: every line the service sends parses to the type the
//! server reads it by, with the check of a model, the state's install and the
//! loops read as the pages read them; and admin-con's own client of the feed,
//! of a server that answers from the transcript alone, sends the transcript's
//! `from` and `taken` and reads its feed whole. The listener's catch keeps the
//! same feed in `catch_tests`.
//!
//! **The transcript's service is WeaverAgent's under test**, whose buffer
//! runs from 32768 to 65536 bytes, below the contract's least of 33554432
//! (section 8.5.2), so its `trace_full` answer is one this repository reads
//! and does not take.

use super::admin_service::{
    self, Ask, ControlLine, OnFull, OpeningAnswer, OpeningLine, PromptAnswer, TraceFull, word,
};
use super::fake_feed::Served;
use super::fake_service::FakeService;
use super::feed::{self, Dial, Got, Untaken};
use super::tests::SOON;
use weaver_connectors::link::service_transcript::*;

/// **The feed's connection of the transcript**: what the service sent after
/// `open`, in order, and its `open` first.
fn feed_lines() -> Vec<Said> {
    let feed = said().into_iter().skip_while(|s| s.case != "feed");
    feed.filter(|s| s.from == "service").collect()
}

/// **The numbered lines of the transcript's feed**, 1 to 4, as the service sent
/// them: `feed`, `run`, `event` and `end`.
pub(super) fn numbered() -> Vec<Vec<u8>> {
    feed_lines()
        .into_iter()
        .filter(|s| s.case != "feed again" && s.line.starts_with("{\"n\":"))
        .map(|s| s.line.into_bytes())
        .collect()
}

/// **Every service line parses to this repository's type for it**: an
/// answer to an opening as the opening's answer, a log connection's lines as
/// log lines, and every other as a control line, each case's answer read as
/// what it is. The feed's lines are its client's to read, below.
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
            // **The transcript's service speaks version 14 alone**, the
            // version admin-con asks, and says so to an opening of another.
            if let OpeningAnswer::Refused(r) = &answer
                && let Some(versions) = &r.versions
            {
                assert_eq!(*versions, [admin_service::VERSION]);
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
    match of("grants")[..] {
        [ControlLine::Grants { verbs }] => {
            assert!(
                verbs
                    .iter()
                    .all(|v| admin_service::lines().contains(&v.as_str())),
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
    // **The install's answer names the contract's example as this server
    // writes it**: the prompt's digest and length, and each entry's key,
    // digest and length in the order sent, as the door checks them.
    let prompt = "You are a careful assistant.";
    let kept = [
        ("approved-verbs", r#"{"verbs":["add","check"]}"#),
        ("rules", r#""Answer in one sentence.""#),
    ];
    let frame = crate::state_value::seed_frame_bytes(prompt, kept);
    let sha = |text: &str| admin_service::sha256_hex(text.as_bytes());
    match of("state installed")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("install-state", 0));
            let answer = &ran.answer;
            assert_eq!(answer["kind"], "state_seeded");
            assert_eq!(answer["sha256"], sha(prompt));
            assert_eq!(answer["bytes"], prompt.len());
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
            let sent = kept.map(|(key, value)| (key.to_owned(), sha(value), value.len() as i64));
            assert_eq!(entries, sent);
        }
        ref other => panic!("{other:?}"),
    }
    match of("state refused: entries")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!((ran.verb.as_str(), ran.exit_code), ("install-state", 1));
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
                crate::surfaces::prepare::install_refused_said(&outcome),
                crate::surfaces::prepare::ENTRIES_REFUSED
            );
        }
        ref other => panic!("{other:?}"),
    }
    // **A final line carries the run's time**: `ran` and `fault` name
    // `started_ms` and `elapsed_ms`, and a `run` answer's `ended` names them.
    let time = (1795651200000, 1840);
    match of("verb ran")[..] {
        [ControlLine::Started { .. }, ControlLine::Ran(ran)] => {
            assert_eq!(ran.verb, "load");
            assert_eq!((ran.started_ms, ran.elapsed_ms), time);
        }
        ref other => panic!("{other:?}"),
    }
    match of("verb fault")[..] {
        [ControlLine::Started { .. }, ControlLine::Fault(fault)] => {
            assert_eq!(fault.verb, "unload");
            assert_eq!((fault.started_ms, fault.elapsed_ms), time);
        }
        ref other => panic!("{other:?}"),
    }
    match of("run ended")[..] {
        [ControlLine::Run(run)] => match &run.ended {
            Some(admin_service::Final::Ran(ran)) => {
                assert_eq!((ran.started_ms, ran.elapsed_ms), time)
            }
            other => panic!("{other:?}"),
        },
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
    // **The loops read by name** (section 8.9): the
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
            assert_eq!(header.judge_for("triage"), Ok(WIRES.len()));
            assert_eq!(header.sha256, admin_service::sha256_hex(WIRES));
            assert!(header.judge_for("default").is_err());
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
    // **The trace's settings** (section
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
    // **The install's line names the example's frame**: its length and digest
    // are those of the frame this server writes for the example.
    let line = said()
        .into_iter()
        .find(|s| s.case == "state installed" && s.from == "connector")
        .unwrap();
    match serde_json::from_str::<Ask>(&line.line).unwrap() {
        Ask::InstallState { length, sha256, .. } => {
            assert_eq!(length as usize, frame.len());
            assert_eq!(sha256, admin_service::sha256_hex(&frame));
        }
        other => panic!("{other:?}"),
    }
}

/// **admin-con's client of the feed speaks the transcript's feed**: of the
/// same server it opens the trace, asks from line 1, reads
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
