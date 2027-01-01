//! conforms: web-claude-code-has-a-page-per-agent-for-its-one-conversation
//!
//! **An agent's conversation with Claude Code** (`src/store/claude_conversation.rs`,
//! `src/claude/follow.rs`, the turn in `src/surfaces/claude_code.rs`; Spec
//! 2.16, migration `0052`): a send naming an agent is a turn of that agent's
//! one conversation, the session the server's, begun and then continued; the
//! server follows the turn and copies its events, its end and the follow's
//! outcome written together; a lost session opens the next; a lost run ends
//! the turn lost; a server's start takes up a turn with no end; a grant
//! holder reads the transcript and nobody else learns it exists; every table
//! is append-only. weaver-claude is a fake at its socket; no test starts a
//! service or Claude Code.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::StatusCode;
use serde_json::json;

use crate::claude::client::Client;
use crate::claude_code_tests::{Fake, Rig, core_ask, say};
use crate::host;
use crate::passkeys_tests::{app, authenticator, passkeys};
use crate::store::audit::{PersonMethod, Principal, Target};
use crate::store::hooks::Path as HeldPath;
use crate::store::read::tests::fresh_store;
use crate::store::test_rows::session_of;
use crate::store::{AgentId, Store};
use crate::surfaces::claude_conversation::{
    HOOKS_HOLD_PANEL, MEMORY, NO_TURN_YET, READ_ONLY, talk_href,
};
use crate::verbs_tests::Operated;

/// How long a test waits for a follow to end its turn.
const ENDED_WITHIN: Duration = Duration::from_secs(10);

/// **weaver-claude as a fake that runs turns**: each send answered with a
/// run of its own, unless `refuse_continued` and the send continues a
/// session; each run's three events answered one a page, the run running
/// at the first and ended from the second, two events still to be read; or
/// every run unknown, or every read answered with another kind of answer,
/// as `runs` says.
#[derive(Clone)]
pub(crate) struct Turns {
    next_run: Arc<AtomicU64>,
    pub(crate) refuse_continued: Arc<Mutex<bool>>,
    runs: Arc<Mutex<Runs>>,
    /// The modes the fake service's config admits.
    pub(crate) modes: Arc<Mutex<Vec<&'static str>>>,
    /// The provenance a send's answer carries, where set.
    pub(crate) provenance: Arc<Mutex<Option<serde_json::Value>>>,
    /// The files an ended run lists.
    pub(crate) files: Arc<Mutex<Vec<&'static str>>>,
    /// The digest an ended run lists each file at, `ab` where unset.
    pub(crate) digest: Arc<Mutex<Option<String>>>,
    /// Each `lay_state` ask, in order.
    pub(crate) laid: Arc<Mutex<Vec<serde_json::Value>>>,
    /// While set, a laying is refused.
    pub(crate) refuse_lay: Arc<Mutex<bool>>,
    /// While set, a run past its first event answers running, with none.
    pub(crate) hold: Arc<Mutex<bool>>,
    /// Each run ask's run and `since`, in order.
    pub(crate) asked: Arc<Mutex<Vec<(String, u64)>>>,
    /// Each `lay_state` ask's arrival (`lay_begun`) and answer, and each
    /// `send`, in order.
    pub(crate) order: Arc<Mutex<Vec<&'static str>>>,
    /// Where set, how long a laying takes before it is answered.
    pub(crate) lay_delay: Arc<Mutex<Option<std::time::Duration>>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Runs {
    Kept,
    Unknown,
    Other,
}

impl Turns {
    pub(crate) fn new() -> Turns {
        Turns {
            next_run: Arc::new(AtomicU64::new(1)),
            refuse_continued: Arc::new(Mutex::new(false)),
            runs: Arc::new(Mutex::new(Runs::Kept)),
            modes: Arc::new(Mutex::new(vec!["app"])),
            provenance: Arc::new(Mutex::new(None)),
            files: Arc::new(Mutex::new(vec!["put_turn.py"])),
            digest: Arc::new(Mutex::new(None)),
            laid: Arc::new(Mutex::new(Vec::new())),
            refuse_lay: Arc::new(Mutex::new(false)),
            hold: Arc::new(Mutex::new(false)),
            asked: Arc::new(Mutex::new(Vec::new())),
            order: Arc::new(Mutex::new(Vec::new())),
            lay_delay: Arc::new(Mutex::new(None)),
        }
    }

    pub(crate) fn answer(&self, line: &str) -> String {
        let ask: serde_json::Value = serde_json::from_str(line).unwrap();
        match ask["ask"].as_str().unwrap() {
            "send" => {
                self.order.lock().unwrap().push("send");
                let mode = ask["mode"].as_str().unwrap_or("app");
                if !self.modes.lock().unwrap().contains(&mode) {
                    return json!({"refused": {"word": "mode_not_admitted", "message": "not admitted"}}).to_string();
                }
                if ask["continues"] == true && *self.refuse_continued.lock().unwrap() {
                    return json!({"refused": {"word": "session_lost", "message": "gone"}})
                        .to_string();
                }
                let run = format!("cr-{:016x}", self.next_run.fetch_add(1, Ordering::SeqCst));
                match self.provenance.lock().unwrap().clone() {
                    Some(provenance) => {
                        json!({"sent": {"run": run, "provenance": provenance}}).to_string()
                    }
                    None => json!({"sent": {"run": run}}).to_string(),
                }
            }
            "run" => {
                let run = ask["run"].as_str().unwrap();
                let since = ask["since"].as_u64().unwrap_or(0);
                self.asked.lock().unwrap().push((run.to_owned(), since));
                match *self.runs.lock().unwrap() {
                    Runs::Unknown => {
                        return json!({"refused": {"word": "unknown_run", "message": "none"}})
                            .to_string();
                    }
                    Runs::Other => return json!({"missing": {"missing": []}}).to_string(),
                    Runs::Kept => {}
                }
                let all = [
                    json!({"type": "system", "subtype": "init"}),
                    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "Drafting."}]}}),
                    json!({"type": "result", "subtype": "success"}),
                ];
                // One event a page: running at the first, ended from the
                // second while two are still to be read.
                let (state, events): (&str, Vec<_>) = match since {
                    0 => ("running", all[..1].to_vec()),
                    _ if *self.hold.lock().unwrap() => ("running", Vec::new()),
                    1 | 2 => ("done", all[since as usize..since as usize + 1].to_vec()),
                    _ => ("done", Vec::new()),
                };
                let next = since + events.len() as u64;
                json!({"run": {
                    "run": run, "state": state, "exit": if state == "done" { Some(0) } else { None },
                    "files": if state == "done" {
                        self.files
                            .lock()
                            .unwrap()
                            .iter()
                            .map(|path| {
                                let digest = self.digest.lock().unwrap().clone();
                                json!({"path": path, "size": 120, "sha256": digest.as_deref().unwrap_or("ab")})
                            })
                            .collect::<Vec<_>>()
                    } else {
                        Vec::new()
                    },
                    "events": events, "events_next": next, "events_dropped": 1,
                }})
                .to_string()
            }
            // A person's save from the draft page, written as asked.
            "write" => {
                let text = ask["text"].as_str().unwrap();
                json!({"written": {
                    "path": ask["path"], "size": text.len(),
                    "sha256": crate::claude::fixtures::sha256(text.as_bytes()), "previous": null,
                }})
                .to_string()
            }
            "memory" => {
                let agent = if ask["agent"].is_string() {
                    json!([
                        {"name": "MEMORY.md", "bytes": 21, "sha256": "c".repeat(64), "text": "<b>kept</b> for karl"},
                        {"name": "linked.md", "bytes": 9, "sha256": null, "text": null}
                    ])
                } else {
                    json!([])
                };
                json!({"memory": {
                    "shared": {"name": "CLAUDE.md", "bytes": 6, "sha256": "e".repeat(64), "text": "Shared"},
                    "agent": agent,
                    "shared_sha256": "e".repeat(64),
                    "agent_sha256": if ask["agent"].is_string() { json!("d".repeat(64)) } else { json!(null) },
                    "cut": false,
                }})
                .to_string()
            }
            // **The prepared state laid before each turn** (Spec 6.4): each
            // ask kept, so a test reads what was laid.
            "lay_state" => {
                self.order.lock().unwrap().push("lay_begun");
                let delay = *self.lay_delay.lock().unwrap();
                if let Some(delay) = delay {
                    // Set only on a multi-threaded runtime: the worker's
                    // other tasks (the fake's accept among them) move off
                    // it while the laying takes its time.
                    tokio::task::block_in_place(|| std::thread::sleep(delay));
                }
                self.order.lock().unwrap().push("lay_state");
                self.laid.lock().unwrap().push(ask.clone());
                if *self.refuse_lay.lock().unwrap() {
                    return json!({"refused": {"word": "busy", "message": "a run is in flight"}})
                        .to_string();
                }
                json!({"laid": {"written": ask["heads"].as_array().map_or(0, Vec::len), "removed": 0}})
                    .to_string()
            }
            "credential_status" => json!({"credential": {
                "state": "not_set", "modes": *self.modes.lock().unwrap(),
            }})
            .to_string(),
            _ => json!({"missing": {"missing": []}}).to_string(),
        }
    }
}

/// A test after a turn that passed, as the follow writes one.
fn passed_row(draft: &str) -> crate::store::claude_conversation::TestRow {
    crate::store::claude_conversation::TestRow {
        draft: draft.to_owned(),
        state: "passed".to_owned(),
        exit: Some(0),
        millis: 12,
        output: "1 passed\n".to_owned(),
        output_bytes: 9,
        said: String::new(),
    }
}

/// The rig over a fake weaver-claude that runs turns, with one agent in the
/// register.
pub(crate) async fn rigged(turns: &Turns) -> Option<(Rig, AgentId)> {
    let fresh = fresh_store().await?;
    let web = app(&fresh.store, Some(passkeys()));
    let answering = turns.clone();
    let rig = Rig {
        fresh,
        web,
        claude: Fake::start(move |line| answering.answer(line)).await,
        wire_test: Fake::start(|_| json!({"missing": {"missing": []}}).to_string()).await,
    };
    let agent = agent(rig.store(), "karl").await;
    Some((rig, agent))
}

/// An agent in the register, its credentials' fingerprints made up.
pub(crate) async fn agent(store: &Store, name: &str) -> AgentId {
    let fingerprint = |seed: &[u8]| crate::link::authority::fingerprint(seed);
    let id: String = sqlx::query_scalar(
        "INSERT INTO agent (name, box, author, gate_fingerprint, admin_fingerprint, \
         gate_authority, admin_authority) VALUES ($1, 'box-a', NULL, $2, $3, $3, $3) \
         RETURNING agent_id",
    )
    .bind(name)
    .bind(fingerprint(name.as_bytes()))
    .bind(fingerprint(format!("{name}-admin").as_bytes()))
    .fetch_one(&store.pool)
    .await
    .unwrap();
    id.parse().unwrap()
}

pub(crate) fn turn(agent: &AgentId, message: &str) -> String {
    json!({
        "ask": "send",
        "message": message,
        "agent": agent.as_str(),
        // A session of the client's own, which the server never takes.
        "session": "00000000-0000-4000-8000-000000000000",
        "continues": true,
    })
    .to_string()
}

/// The sends weaver-claude was given, as JSON.
fn sends(rig: &Rig) -> Vec<serde_json::Value> {
    rig.claude
        .seen()
        .iter()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|ask| ask["ask"] == "send")
        .collect()
}

/// Wait until `count` turns have ended.
pub(crate) async fn ended(store: &Store, count: i64) {
    let waited = tokio::time::timeout(ENDED_WITHIN, async {
        loop {
            let ended: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn_end")
                .fetch_one(&store.pool)
                .await
                .unwrap();
            if ended >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(
        waited.is_ok(),
        "{count} turns did not end within {ENDED_WITHIN:?}"
    );
}

/// The follow's records of a turn: its first's principal and action, and
/// its outcome.
async fn follow_records(store: &Store, turn: &str) -> (String, String, Option<String>) {
    let (principal, action): (String, String) = sqlx::query_as(
        "SELECT principal, action FROM audit WHERE target_kind = 'turn' AND target_id = $1 \
         AND answers IS NULL",
    )
    .bind(turn)
    .fetch_one(&store.pool)
    .await
    .unwrap();
    let outcome: Option<String> = sqlx::query_scalar(
        "SELECT outcome FROM audit WHERE target_kind = 'turn' AND target_id = $1 \
         AND answers IS NOT NULL",
    )
    .bind(turn)
    .fetch_optional(&store.pool)
    .await
    .unwrap();
    (principal, action, outcome)
}

/// **A send naming an agent is a turn of its one conversation** (Spec
/// 2.16): the session is the server's, never the client's, begun at the
/// first turn and continued at the second; the server follows each turn,
/// copies its events once each under weaver-claude's count, and writes its
/// end with the follow's `ok` outcome, the server the follow's principal.
///
/// Perturbations (measured 2026-12-05): fill in no session, and the first
/// send carries none; keep a send's own session, and the loose send carries
/// it; continue every send, and the first continues; write the end at the
/// run's end with events still to be read, and the last two are missing.
#[tokio::test]
async fn a_send_naming_an_agent_is_a_turn_and_its_events_are_copied() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let surface = rig.surface();
    // A session and `continues` of the client's own are more than the form
    // carries, so the first and the loose send are given to the core.
    let (claude, tester) = (&rig.claude.socket, &rig.wire_test.socket);
    let own = turn(&karl, "Draft the wire.");
    let (status, _, body) = core_ask(rig.store(), claude, tester, &own, &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    ended(rig.store(), 1).await;
    let (status, _, body) = say(&surface, karl.as_str(), "Now its test.", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    ended(rig.store(), 2).await;
    // A send naming no agent is no turn, and the session it carries is
    // never sent.
    let loose = json!({
        "ask": "send", "message": "loose",
        "session": "00000000-0000-4000-8000-000000000000", "continues": true,
    });
    let loose = loose.to_string();
    let (status, _, body) = core_ask(rig.store(), claude, tester, &loose, &session).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let sent = sends(&rig);
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[2]["session"], json!(null), "{}", sent[2]);
    assert_eq!(sent[2]["continues"], json!(null), "{}", sent[2]);
    let ours: String =
        sqlx::query_scalar("SELECT session_id::text FROM claude_session WHERE ordinal = 1")
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
    assert_eq!(sent[0]["session"], ours.as_str(), "the server's session");
    assert_eq!(sent[1]["session"], ours.as_str());
    assert_eq!(
        sent[0]["continues"],
        json!(null),
        "the first turn begins it"
    );
    assert_eq!(sent[1]["continues"], true, "the second continues it");
    assert_eq!(sent[0]["agent"], karl.as_str());

    let rows: Vec<(String, i32, String, i64, i64)> = sqlx::query_as(
        "SELECT t.turn_id, t.sequence, x.state, x.events, x.dropped FROM claude_turn t \
         JOIN claude_turn_end x ON x.turn_id = t.turn_id ORDER BY t.sequence",
    )
    .fetch_all(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    let turns_written: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    assert_eq!(turns_written, 2, "the loose send is no turn");
    for (at, (turn, sequence, state, events, dropped)) in rows.iter().enumerate() {
        assert_eq!(*sequence, at as i32 + 1);
        assert_eq!((state.as_str(), *events, *dropped), ("done", 3, 1));
        let kinds: Vec<String> = sqlx::query_scalar(
            "SELECT kind FROM claude_event WHERE turn_id = $1 ORDER BY sequence",
        )
        .bind(turn)
        .fetch_all(&rig.store().pool)
        .await
        .unwrap();
        assert_eq!(kinds, ["system", "assistant", "result"]);
        let (principal, action, outcome) = follow_records(rig.store(), turn).await;
        assert_eq!(
            (principal.as_str(), action.as_str(), outcome.as_deref()),
            ("server", "claude-code follow", Some("ok"))
        );
    }
}

/// **A session Claude Code lost opens the next**, and the next turn begins
/// it; the conversation and its turns stand.
///
/// Perturbation (measured 2026-12-05): open no session at the loss, and the
/// next send continues the lost one.
#[tokio::test]
async fn a_lost_session_opens_the_next_and_the_next_turn_begins_it() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let surface = rig.surface();
    let (status, _, _) = say(&surface, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    *turns.refuse_continued.lock().unwrap() = true;
    let (status, _, body) = say(&surface, karl.as_str(), "two", &session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body, crate::surfaces::claude_conversation::SEND_AGAIN);
    let (status, _, body) = say(&surface, karl.as_str(), "three", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    ended(rig.store(), 2).await;

    let sessions: Vec<(i32, String)> =
        sqlx::query_as("SELECT ordinal, session_id::text FROM claude_session ORDER BY ordinal")
            .fetch_all(&rig.store().pool)
            .await
            .unwrap();
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    let sent = sends(&rig);
    assert_eq!(sent[1]["session"], sessions[0].1.as_str());
    assert_eq!(
        sent[2]["session"],
        sessions[1].1.as_str(),
        "the next session"
    );
    assert_eq!(sent[2]["continues"], json!(null), "begun");
    let placed: Vec<(i32, i32)> =
        sqlx::query_as("SELECT sequence, session_ordinal FROM claude_turn ORDER BY sequence")
            .fetch_all(&rig.store().pool)
            .await
            .unwrap();
    assert_eq!(placed, [(1, 1), (2, 2)]);
}

/// **A run weaver-claude no longer holds ends its turn lost**, the follow's
/// outcome `failed`.
///
/// Perturbations (measured 2026-12-05): read `unknown_run` as another
/// answer, and the turn never ends; write a lost turn's follow `ok`, and
/// its outcome is not `failed`.
#[tokio::test]
async fn a_run_weaver_claude_lost_ends_its_turn_lost() {
    let turns = Turns::new();
    *turns.runs.lock().unwrap() = Runs::Unknown;
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    let (turn_id, state): (String, String) =
        sqlx::query_as("SELECT turn_id, state FROM claude_turn_end")
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
    assert_eq!(state, "lost");
    let (_, _, outcome) = follow_records(rig.store(), &turn_id).await;
    assert_eq!(outcome.as_deref(), Some("failed"));
}

/// **A server's start takes up a turn with no end**, from its events
/// already copied, and its end is written once though two follows read it.
///
/// Perturbations (measured 2026-12-05): list ended turns as open too, and
/// the ended turn is taken up; copy an event without its conflict clause,
/// and the event read again is refused; take up a turn from 0, and no run
/// is asked from 1.
#[tokio::test]
async fn a_turn_with_no_end_is_taken_up_and_ended_once() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "ended", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    *turns.runs.lock().unwrap() = Runs::Other;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "open", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let open = rig.store().claude_open_turns().await.unwrap();
    assert_eq!(open.len(), 1, "{open:?}");
    assert_eq!(open[0].events, 0);
    rig.store()
        .claude_events(
            &open[0].turn_id,
            0,
            &[json!({"type": "system", "subtype": "init"})],
        )
        .await
        .unwrap();
    // An event read twice lands once.
    rig.store()
        .claude_events(
            &open[0].turn_id,
            0,
            &[json!({"type": "system", "subtype": "init"})],
        )
        .await
        .expect("an event read again is taken");
    assert_eq!(rig.store().claude_open_turns().await.unwrap()[0].events, 1);
    // **The follow taken up reads from the stored count**: the send's own
    // follow, given no event, still asks from 0, so a run asked from 1 is
    // the one taken up, read before any run is answered.
    let client = Client::new(rig.claude.socket.clone(), rig.wire_test.socket.clone());
    let taken =
        crate::claude::follow::resume(rig.store(), &client, crate::claude::follow::FOLLOW_EVERY)
            .await
            .unwrap();
    assert_eq!(taken, 1, "the ended turn is not taken up");
    let run = open[0].run_id.clone();
    let mut waited = 0;
    while !turns.asked.lock().unwrap().contains(&(run.clone(), 1)) {
        assert!(waited < 200, "the follow taken up never asked from 1");
        waited += 1;
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        !turns
            .asked
            .lock()
            .unwrap()
            .iter()
            .any(|(r, since)| *r == run && *since > 1),
        "nothing is read past the stored count before the run is answered"
    );
    *turns.runs.lock().unwrap() = Runs::Kept;
    ended(rig.store(), 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (ends, events): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM claude_turn_end), (SELECT count(*) FROM claude_event)",
    )
    .fetch_one(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(
        (ends, events),
        (2, 6),
        "each turn ended once, each event copied once"
    );
    assert!(rig.store().claude_open_turns().await.unwrap().is_empty());
}

/// **A grant holder reads the conversation, and nobody else learns it
/// exists** (Spec 2.13, 2.16): an observer on the agent reads every turn
/// with its writer, message and events; a person holding no grant on it,
/// and any person asking of an agent not in the register, are answered
/// alike; an agent with no turn has no conversation to read.
///
/// Perturbation (measured 2026-12-05): skip the grant check, and the person
/// holding none reads the transcript.
#[tokio::test]
async fn a_grant_holder_reads_the_conversation_and_nobody_else_learns_it_exists() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let jane = agent(rig.store(), "jane").await;
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "Draft the wire.", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    let mut key = authenticator();
    let (bea, _) = crate::admin_tests::signed_in(&rig.web, rig.store(), &mut key, "bea").await;
    let (cid, _) =
        crate::admin_tests::signed_in(&rig.web, rig.store(), &mut authenticator(), "cid").await;
    for agent in [&karl, &jane] {
        let granted =
            host::grant_add(rig.store(), &bea, "observer", Some(agent.as_str()), None).await;
        assert!(granted.ok, "{}", granted.value);
    }

    let read = rig.store().claude_transcript(&bea, &karl).await.unwrap();
    let transcript = read.expect("a grant holder reads").expect("a conversation");
    assert_eq!(transcript.turns.len(), 1);
    let first = &transcript.turns[0];
    assert_eq!(first.writer, "ada");
    assert_eq!(first.message, "Draft the wire.");
    assert_eq!(first.events.len(), 3);
    assert_eq!(first.end.as_ref().map(|e| e.state.as_str()), Some("done"));
    assert_eq!(transcript.sessions.len(), 1);
    assert!(!transcript.earlier);

    assert!(
        rig.store()
            .claude_transcript(&bea, &jane)
            .await
            .unwrap()
            .expect("readable")
            .is_none(),
        "an agent with no turn has no conversation"
    );
    assert!(
        rig.store()
            .claude_transcript(&cid, &karl)
            .await
            .unwrap()
            .is_none()
    );
    let unknown: AgentId = "ag-0000000000000000".parse().unwrap();
    assert!(
        rig.store()
            .claude_transcript(&bea, &unknown)
            .await
            .unwrap()
            .is_none()
    );
}

/// **A send naming an agent not of its shape, or not in the register, is
/// refused before any record**, and nothing reaches weaver-claude.
#[tokio::test]
async fn a_send_naming_no_registered_agent_is_refused_before_any_record() {
    let turns = Turns::new();
    let Some((rig, _)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let surface = rig.surface();
    let (status, _, _) = say(&surface, "karl", "x", &session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    // The core holds the shape too, for whatever gives it an ask.
    let malformed = json!({"ask": "send", "message": "x", "agent": "karl"}).to_string();
    let (claude, tester) = (&rig.claude.socket, &rig.wire_test.socket);
    let (status, _, _) = core_ask(rig.store(), claude, tester, &malformed, &session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let unknown: AgentId = "ag-0000000000000000".parse().unwrap();
    let (status, _, _) = say(&surface, unknown.as_str(), "x", &session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let asks: i64 = sqlx::query_scalar("SELECT count(*) FROM audit WHERE target_kind = 'ask'")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    assert_eq!(asks, 0);
    assert!(sends(&rig).is_empty());
}

/// **A test's result written again after it landed ends**: a write whose
/// commit answer was lost is written again, finds its row and its outcome
/// standing, and answers that it landed nothing, writing no second outcome.
///
/// Perturbation (measured 2026-12-05): write the failed outcome whenever
/// the row stood, and the second write errs on the one-outcome index.
#[tokio::test]
async fn a_tests_result_written_again_after_it_landed_ends() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    let turn_id: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    let first = rig.store().claude_test_first(&turn_id).await.unwrap();
    let row = passed_row("put_turn");
    assert!(
        rig.store()
            .claude_test_end(&turn_id, &first, &row)
            .await
            .unwrap()
    );
    assert!(
        !rig.store()
            .claude_test_end(&turn_id, &first, &row)
            .await
            .unwrap()
    );
    let outcomes: Vec<String> = sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
        .bind(&first)
        .fetch_all(&rig.store().pool)
        .await
        .unwrap();
    assert_eq!(outcomes, ["ok"]);
    // A second follow's write, under a first of its own, finds the row
    // and answers its own first failed.
    let other = rig.store().claude_test_first(&turn_id).await.unwrap();
    assert!(
        !rig.store()
            .claude_test_end(&turn_id, &other, &row)
            .await
            .unwrap()
    );
    let outcomes: Vec<String> = sqlx::query_scalar("SELECT outcome FROM audit WHERE answers = $1")
        .bind(&other)
        .fetch_all(&rig.store().pool)
        .await
        .unwrap();
    assert_eq!(outcomes, ["failed"]);
}

/// **The tests run and the send's wait count one set**: the pairs among
/// the files a turn's end keeps, however many the run listed.
///
/// Perturbation (measured 2026-12-05): schedule the pairs of every file
/// listed, and 257 pairs are scheduled where the end keeps 256.
#[test]
fn the_tests_run_and_the_wait_count_one_set() {
    let file = |path: String| crate::claude::asks::Written {
        path,
        size: 1,
        sha256: None,
    };
    let files: Vec<_> = (0..257)
        .flat_map(|n| [file(format!("d{n}.py")), file(format!("test_d{n}.py"))])
        .collect();
    let kept = crate::store::claude_conversation::end_files(&files);
    assert!(kept.len() < files.len());
    let scheduled = crate::claude::follow::scheduled(&files);
    assert_eq!(scheduled, crate::claude::follow::pairs(kept));
    assert_eq!(scheduled, crate::claude::follow::scheduled(kept));
    assert_eq!(scheduled.len(), 256);
}

/// **Every table of the conversation is append-only**, by trigger.
///
/// Perturbation (measured 2026-12-05): drop the events' row trigger, and
/// their delete is taken.
#[tokio::test]
async fn the_conversations_tables_are_append_only() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    // A test after the turn, written as the follow writes one.
    let turn_id: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    let first = rig.store().claude_test_first(&turn_id).await.unwrap();
    assert!(
        rig.store()
            .claude_test_end(&turn_id, &first, &passed_row("put_turn"))
            .await
            .unwrap()
    );
    for table in [
        "claude_conversation",
        "claude_session",
        "claude_turn",
        "claude_event",
        "claude_turn_end",
        "claude_turn_test",
    ] {
        for statement in [
            format!("DELETE FROM {table}"),
            format!("TRUNCATE {table} CASCADE"),
        ] {
            let refused = sqlx::query(sqlx::AssertSqlSafe(statement.clone()))
                .execute(&rig.store().pool)
                .await
                .unwrap_err()
                .to_string();
            assert!(refused.contains("append-only"), "{statement}: {refused}");
        }
    }
    for statement in [
        "UPDATE claude_session SET ordinal = 9",
        "UPDATE claude_turn_test SET state = 'failed'",
    ] {
        let refused = sqlx::query(statement)
            .execute(&rig.store().pool)
            .await
            .unwrap_err()
            .to_string();
        assert!(refused.contains("append-only"), "{statement}: {refused}");
    }
}

/// **The store holds what PostgreSQL would refuse, never stalling on it**:
/// a NUL in an event's strings and keys, and in a test's output and words,
/// held as U+FFFD; an event whose text as `jsonb` writes it passes the
/// store's bound held as a stand-in naming its kind and size; a turn's
/// files kept within their bound as `jsonb` writes them.
///
/// Perturbations (measured 2026-12-05): bind the event as read, and the
/// NUL refuses its batch; hold every event as read, and the long one
/// refuses its batch; keep 512 files whatever their length, and their text
/// passes the bound; bind a test's output as answered, and its NUL refuses
/// the write.
#[tokio::test]
async fn the_store_holds_what_postgres_would_refuse() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, _) = say(&app, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    ended(rig.store(), 1).await;
    let turn_id: String = sqlx::query_scalar("SELECT turn_id FROM claude_turn")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    rig.store()
        .claude_events(
            &turn_id,
            3,
            &[
                json!({"type": "assistant", "text": "a\u{0}b", "k\u{0}": 1}),
                json!({"type": "result", "n": vec![1e100; 6000]}),
            ],
        )
        .await
        .expect("both are held");
    let held: Vec<(String, String)> = sqlx::query_as(
        "SELECT kind, body::text FROM claude_event WHERE turn_id = $1 AND sequence >= 3 \
         ORDER BY sequence",
    )
    .bind(&turn_id)
    .fetch_all(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(held.len(), 2);
    assert!(
        held[0].1.contains("a\u{fffd}b") && held[0].1.contains("k\u{fffd}"),
        "{}",
        held[0].1
    );
    let stand_in: serde_json::Value = serde_json::from_str(&held[1].1).unwrap();
    assert_eq!(held[1].0, "result");
    assert_eq!(
        stand_in["type"],
        crate::store::claude_conversation::TOO_LARGE
    );
    assert_eq!(stand_in["kind"], "result");
    assert!(stand_in["bytes"].as_i64().unwrap() > crate::store::claude_conversation::EVENT_STORED);

    let files: Vec<crate::claude::asks::Written> = (0..4096)
        .map(|n| crate::claude::asks::Written {
            path: format!("{}{n}.py", "a/".repeat(200)),
            size: 1,
            sha256: Some("0".repeat(64)),
        })
        .collect();
    let kept = crate::store::claude_conversation::end_files(&files);
    assert!(!kept.is_empty() && kept.len() < crate::store::claude_conversation::END_FILES);
    let text: i64 = sqlx::query_scalar("SELECT octet_length($1::jsonb::text)::bigint")
        .bind(serde_json::to_value(kept).unwrap())
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    assert!(text <= 262_144, "{text}");

    let first = rig.store().claude_test_first(&turn_id).await.unwrap();
    let mut test = passed_row("put_turn");
    test.output = "ok\u{0}\n".to_owned();
    test.said = "w\u{0}".to_owned();
    assert!(
        rig.store()
            .claude_test_end(&turn_id, &first, &test)
            .await
            .unwrap()
    );
    let (output, said): (String, String) =
        sqlx::query_as("SELECT output, said FROM claude_turn_test WHERE turn_id = $1")
            .bind(&turn_id)
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
    assert_eq!(
        (output.as_str(), said.as_str()),
        ("ok\u{fffd}\n", "w\u{fffd}")
    );
}

/// The talk page's log, from its list's id to the list's end.
fn log_of(page: &str) -> &str {
    let from = page.find("id=\"conversation\"").expect("the log");
    &page[from..from + page[from..].find("</ol>").expect("the log's end")]
}

/// A page of `app` as `session` reads it, its status and its words.
async fn read(app: &axum::Router, uri: &str, session: &str) -> (StatusCode, String) {
    let (status, _, page) = crate::admin_tests::send_as(app, "GET", uri, None, session).await;
    (status, crate::page_words::decoded(&page))
}

/// **The talk page is read by a grant and written by the admin grant** (Spec
/// 2.16): bea, without the admin grant, reads the log with no form; ada has
/// the composer; a person with no grant is answered as for an unknown agent.
///
/// Perturbation: in `talk`, give `ClaudePanel::of` `true` for `admin`, and
/// bea's page holds the composer.
#[tokio::test]
async fn the_talk_page_is_read_by_a_grant_and_written_by_the_admin_grant() {
    let turns = Turns::new();
    let Some((o, app, claude, _tester)) = crate::claude_column_tests::rigged(&turns).await else {
        return;
    };
    let (_, cara) =
        crate::admin_tests::signed_in(&o.rig.app, o.rig.store(), &mut authenticator(), "cara")
            .await;
    let uri = talk_href(&o.karl);
    let composer = format!("action=\"/agents/{}/claude/turn\"", o.karl);
    let (status, headers, page) =
        crate::admin_tests::send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(headers["cache-control"], "no-store");
    assert!(page.contains(&composer), "{page}");
    assert!(page.contains("Claude Code for "), "{page}");
    assert!(page.contains("href=\"/admin/claude-code\""), "{page}");
    assert!(
        page.contains(&format!("href=\"/agents/{}\"", o.karl)),
        "{page}"
    );
    let (status, page) = read(&app, &uri, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(READ_ONLY), "{page}");
    assert!(page.contains(NO_TURN_YET), "{page}");
    assert!(!page.contains(&composer), "{page}");
    assert!(!page.contains("href=\"/admin/claude-code\""), "{page}");
    let none = read(&app, &uri, &cara).await;
    let unknown = read(&app, &talk_href("ag-0000000000000000"), &o.ada_session).await;
    assert_eq!(none.0, StatusCode::NOT_FOUND);
    assert_eq!(none, unknown);
    let (status, _) = read(&app, &talk_href("karl"), &o.ada_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(claude.seen().is_empty(), "a page's load asks nothing");
}

/// A turn posted by ada, whose box has ended and re-reads itself no more.
async fn one_ended_turn(o: &Operated, app: &axum::Router) -> String {
    let (status, answer) = crate::claude_column_tests::post_turn(
        app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let turn = crate::claude_column_tests::turn_of(&answer);
    ended(o.rig.store(), 1).await;
    // The draft pair's test is awaited after the end: read once it landed.
    tokio::time::timeout(ENDED_WITHIN, async {
        let uri = format!("/agents/{}/claude/turns/{turn}", o.karl);
        while read(app, &uri, &o.ada_session)
            .await
            .1
            .contains("hx-trigger=\"every")
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the box stops re-reading");
    turn
}

/// **The talk page draws the conversation whole**: a sent turn's log holds
/// its box and its Read forms.
///
/// Perturbation: in `talk`, give `conversation_of` `false` for `writes`, and
/// the talk page's box holds no Read.
#[tokio::test]
async fn the_talk_page_draws_the_turns_log() {
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = crate::claude_column_tests::rigged(&turns).await else {
        return;
    };
    let turn = one_ended_turn(&o, &app).await;
    let (_, talk) = read(&app, &talk_href(&o.karl), &o.ada_session).await;
    assert!(
        log_of(&talk).contains(&format!("id=\"turn-{turn}\"")),
        "{talk}"
    );
    assert!(log_of(&talk).contains("/admin/claude-code/read"), "{talk}");
}

/// **A send made without htmx lands on the talk page**, and the memory
/// view's way back leads there.
///
/// Perturbation: give `post_turn`'s Loop arm the Board's address again, and
/// the send lands on the Board.
#[tokio::test]
async fn a_send_without_htmx_lands_on_the_talk_page() {
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = crate::claude_column_tests::rigged(&turns).await else {
        return;
    };
    let form = crate::admin_tests::form(&[("message", "Draft put_turn."), ("context", "")]);
    let (status, headers, body) = crate::admin_tests::send_as(
        &app,
        "POST",
        &format!("/agents/{}/claude/turn", o.karl),
        Some(form),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        headers["location"],
        format!("{}#claude", talk_href(&o.karl))
    );
    ended(o.rig.store(), 1).await;
    let (status, _, page) = crate::admin_tests::send_as(
        &app,
        "POST",
        &format!("{MEMORY}/{}", o.karl),
        Some(String::new()),
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains(&format!("<a href=\"{}\">Back</a>", talk_href(&o.karl))),
        "{page}"
    );
}

/// **Under the hooks the talk page says so and holds no composer** (Spec
/// 2.17), and an earlier turn's Read still has its place to answer in.
///
/// Perturbation: in `talk`, drop `held_by_hooks`, and the composer stands;
/// in `held_by_hooks`, set `answers` false, and Read answers nowhere.
#[tokio::test]
async fn under_the_hooks_the_talk_page_holds_no_composer() {
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = crate::claude_column_tests::rigged(&turns).await else {
        return;
    };
    one_ended_turn(&o, &app).await;
    let store = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let ada = Principal::Person {
        person_id: &o.ada,
        method: PersonMethod::Session,
    };
    let first = store
        .audit_first(ada, Target::Agent(&o.karl), "agent path")
        .await
        .unwrap();
    let written = store
        .agent_path_write(
            &o.ada,
            session_of(store, &o.ada).await,
            &first,
            &karl,
            HeldPath::Hooks,
            0,
        )
        .await
        .unwrap();
    assert!(written.is_ok(), "{written:?}");
    let (status, page) = read(&app, &talk_href(&o.karl), &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(HOOKS_HOLD_PANEL), "{page}");
    assert!(!page.contains("/claude/turn\""), "{page}");
    let read = "hx-post=\"/admin/claude-code/read\" hx-target=\"#read-answer\"";
    assert!(page.contains(read), "{page}");
    for place in ["run-answer", "read-answer"] {
        assert!(page.contains(&format!("<div id=\"{place}\">")), "{page}");
    }
}

/// **The admin's page lists the agents the person holds a grant on**, each
/// by its talk page, and the agent's page links it, where the Claude Code
/// pages are mounted, for a reader whom the admin's page does not admit.
///
/// Perturbation: list every registered agent on the admin's page, and jane,
/// on whom ada holds no grant, is linked. Draw the agent's page's link for
/// nobody, and bea has no way to the talk; draw it for an admin too, and ada
/// has it twice.
#[tokio::test]
async fn the_admins_page_and_the_agents_page_link_the_talk_page() {
    let turns = Turns::new();
    let Some((o, app, _claude, _tester)) = crate::claude_column_tests::rigged(&turns).await else {
        return;
    };
    let jane = agent(o.rig.store(), "jane").await;
    let (status, page) = read(
        &app,
        crate::surfaces::claude_code_pages::PANEL,
        &o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let link = format!("<a href=\"{}\">", talk_href(&o.karl));
    assert!(page.contains(&link), "{page}");
    assert!(!page.contains(&talk_href(jane.as_str())), "{page}");
    // A retired agent of the same name is not in the list (Spec 2.8).
    let store = o.rig.store();
    let retired: String = sqlx::query_scalar(
        "INSERT INTO agent (name, box, author, gate_fingerprint, admin_fingerprint, \
         gate_authority, admin_authority, gate_state, admin_state) \
         SELECT name, box, author, repeat('1', 64), repeat('2', 64), gate_authority, \
         admin_authority, 'revoked', 'revoked' FROM agent WHERE agent_id = $1 \
         RETURNING agent_id",
    )
    .bind(&o.karl)
    .fetch_one(&store.pool)
    .await
    .unwrap();
    let granted = crate::host::grant_add(store, &o.ada, "operator", Some(&retired), None);
    assert!(granted.await.ok);
    let panel = crate::surfaces::claude_code_pages::PANEL;
    let (_, page) = read(&app, panel, &o.ada_session).await;
    let link = format!("<a href=\"{}\">box-a/karl</a>", talk_href(&o.karl));
    assert!(page.contains(&link), "{page}");
    assert!(!page.contains(&talk_href(&retired)), "{page}");
    let agent_page = format!("/agents/{}", o.karl);
    let words = format!(
        "<a href=\"{}\">Its talk with Claude Code</a>",
        talk_href(&o.karl)
    );
    let (status, page) = read(&app, &agent_page, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(!page.contains(&words), "not mounted: {page}");
    crate::surfaces::claude_code::MOUNTED_HERE.set(true);
    let (_, page) = read(&app, &agent_page, &o.bea_session).await;
    let (_, admins) = read(&app, &agent_page, &o.ada_session).await;
    crate::surfaces::claude_code::MOUNTED_HERE.set(false);
    assert!(page.contains(&words), "{page}");
    assert!(admins.contains("id=\"change-agent\""), "{admins}");
    assert!(!admins.contains(&words), "{admins}");
}

/// Wait until `sends` sends wait for the agent's reservation, which this test
/// holds: each takes its own share of it just before it waits.
async fn waits_for(reservation: &Arc<tokio::sync::Mutex<()>>, sends: usize) {
    let until = tokio::time::Instant::now() + ENDED_WITHIN;
    // The server's own and this test's.
    while Arc::strong_count(reservation) < 2 + sends {
        assert!(
            tokio::time::Instant::now() < until,
            "the send never came to the agent's reservation"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// **A send's row holds the size of the line that is sent** (#773): the
/// conversation moves while the send waits for the agent, so the send opens a
/// session in place of going on with one, and its line is another than it was.
/// A send that waits has no record yet.
///
/// Perturbations: measure the line before the conversation is read again; or
/// write the send's first record before the agent is reserved.
#[tokio::test]
async fn a_sends_row_holds_the_size_of_the_line_that_is_sent() {
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let surface = rig.surface();
    let (status, _, body) = say(&surface, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    ended(rig.store(), 1).await;

    let reservation = crate::surfaces::claude_code::reserved(karl.as_str());
    let held = reservation.lock().await;
    let waiting = tokio::spawn({
        let (app, karl, session) = (surface.clone(), karl.clone(), session.clone());
        async move { say(&app, karl.as_str(), "two", &session).await }
    });
    waits_for(&reservation, 1).await;
    let firsts: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE action = 'claude-code send' AND answers IS NULL",
    )
    .fetch_one(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(firsts, 1, "the send that waits has a record");
    // The latest session is of the other mode now.
    let now = rig.store().claude_conversation(&karl).await.unwrap();
    let now = now.unwrap();
    let other = crate::claude::config::Mode::Development;
    let moved = rig.store();
    moved
        .claude_session_lost(&karl, &now.conversation_id, now.ordinal, other)
        .await
        .unwrap();
    drop(held);
    let (status, _, body) = waiting.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");

    let lines: Vec<String> = (rig.claude.seen().into_iter())
        .filter(|line| line.starts_with(r#"{"ask":"send""#))
        .collect();
    let rows: Vec<i32> = sqlx::query_scalar(
        "SELECT line_bytes FROM claude_ask WHERE ask = 'send' ORDER BY asked_at",
    )
    .fetch_all(&rig.store().pool)
    .await
    .unwrap();
    // The service reads a line with its newline.
    let sent: Vec<i32> = lines.iter().map(|l| l.len() as i32 + 1).collect();
    assert_eq!((rows.len(), &rows), (2, &sent), "{lines:?}");
    assert_ne!(
        sends(&rig)[0]["session"],
        sends(&rig)[1]["session"],
        "the second send went on in the first one's session"
    );
}

/// **A send waits for the agent for as long as another holds it** (#773): the
/// bound of a write counts no wait, so the send goes once the agent is free.
///
/// Perturbation: wait for the agent inside the step that records the send, and
/// it answers 503.
#[tokio::test]
async fn a_send_that_waits_past_the_writes_bound_still_goes() {
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: Duration = Duration::from_secs(3);
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let surface = rig.surface();
    let reservation = crate::surfaces::claude_code::reserved(karl.as_str());
    let held = reservation.lock().await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
    let waiting = tokio::spawn({
        let (app, karl) = (surface.clone(), karl.clone());
        async move { say(&app, karl.as_str(), "one", &session).await }
    });
    waits_for(&reservation, 1).await;
    let past = tokio::time::Instant::now() + BOUND;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    tokio::time::sleep_until(past).await;
    drop(held);
    let (status, _, body) = waiting.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
}

/// **A send held before dispatch while a later send opens and fills a new
/// session reads the conversation again** (#366), so it resumes none that
/// was superseded, and the next turn never says Claude Code lost its memory.
/// Perturbation: take the second read of the conversation out of the send,
/// and the talk page says a session was lost.
#[tokio::test]
async fn a_delayed_send_leaves_no_false_lost_memory_notice() {
    let turns = Turns::new();
    *turns.modes.lock().unwrap() = vec!["app", "development"];
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let surface = rig.surface();
    let (status, _, body) = say(&surface, karl.as_str(), "one", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    ended(rig.store(), 1).await;
    let switch = |mode: &'static str, read: &'static str| {
        let (app, session) = (&surface, &session);
        async move {
            let (status, body) = crate::claude_code_tests::post_form(
                app,
                crate::surfaces::app_prompt::SWITCH,
                &[("mode", mode), ("read", read)],
                session,
                false,
            )
            .await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        }
    };
    // Both sends read the conversation before either holds the agent: the one
    // that reads last is let go last, after a whole run of the other, in a
    // session of its own.
    let reservation = crate::surfaces::claude_code::reserved(karl.as_str());
    let first = reservation.lock().await;
    let sent = |message: &'static str| {
        let (app, karl, session) = (surface.clone(), karl.clone(), session.clone());
        tokio::spawn(async move { say(&app, karl.as_str(), message, &session).await })
    };
    switch("development", "0").await;
    let later = sent("later");
    waits_for(&reservation, 1).await;
    let mut between = Box::pin(reservation.lock());
    assert!(
        tokio::time::timeout(Duration::ZERO, &mut between)
            .await
            .is_err()
    );
    switch("app", "1").await;
    let delayed = sent("delayed");
    waits_for(&reservation, 2).await;
    drop(first);
    let between = between.await;
    let (status, _, body) = later.await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    ended(rig.store(), 2).await;
    drop(between);
    let (status, _, body) = delayed.await.unwrap();
    // A mend may refuse the delayed send; where it ran, its turn ends first.
    let ran: i64 = sqlx::query_scalar("SELECT count(*) FROM claude_turn")
        .fetch_one(&rig.store().pool)
        .await
        .unwrap();
    ended(rig.store(), ran).await;
    let delayed_said = format!("{status}: {body}");
    // No session was ever lost.
    let (status, _, body) = say(&surface, karl.as_str(), "next", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    ended(rig.store(), ran + 1).await;
    let (status, page) = read(&surface, &talk_href(karl.as_str()), &session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let placed: Vec<(i32, i32, String)> =
        sqlx::query_as("SELECT sequence, session_ordinal, mode FROM claude_turn ORDER BY sequence")
            .fetch_all(&rig.store().pool)
            .await
            .unwrap();
    assert!(
        !page.contains(crate::surfaces::claude_conversation::SESSION_LOST),
        "no session was lost, and the talk page says one was; the turns (sequence, session, \
         mode): {placed:?}; the delayed send answered {delayed_said}"
    );
}
