//! **Claude Code's asks through the server** (`src/surfaces/claude_code.rs`,
//! `src/claude/client.rs`, `src/store/claude.rs`; Spec 2.16): the switch
//! off answering 404 and dialing nothing, an ask without a live admin grant
//! refused with one record, a grant gone after the gate refused inside the
//! ask's transaction, each ask one first record and its outcome, the
//! message recorded whole and bounded, the credential's value in no record,
//! and the client reading an answer at the tester's bound and refusing one
//! past its own. The two services are fakes at their sockets that answer
//! one line for each line asked; no test starts a service or Claude Code.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use axum::response::IntoResponse;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;
use tower::ServiceExt;

use crate::admin_tests::{admin, hold, send_as, signed_in};
use crate::claude::asks::{Answer, ConsoleAsk, TestState};
use crate::claude::client::{ANSWER_LINE_BOUND, Client, Unanswered};
use crate::claude::tester;
use crate::claude_conversation_tests::agent;
use crate::config::ServerConfig;
use crate::host;
use crate::passkeys_tests::{ORIGIN, app, authenticator, passkeys};
use crate::store::Store;
use crate::store::read::tests::{Fresh, fresh_store};
use crate::surfaces::admin::READ_HOLD;
use crate::surfaces::claude_code::{Seams, asked, routes, routes_for};
use crate::surfaces::gate;

/// A run's identity as a fake `weaver-claude` answers it.
const RUN: &str = "cr-0123456789abcdef";
/// A credential's value no real account holds, long enough to be found
/// anywhere it lands. **It is shaped like no provider's key**: built from
/// two pieces held apart, with no key's prefix, so no string in the tree
/// matches a key pattern (`tests/no_key_shaped_literal.rs`). Nothing here
/// reads a key's shape, so the canary needs none; it needs only to be a
/// fixed, known value of its own, 56 bytes as before.
const VALUE: &str = concat!(
    "weaver-web-canary-credential-",
    "0123456789abcdef0123456789a"
);
const _: () = assert!(VALUE.len() == 56);

/// **A fake service at a socket**: each connection's one line kept, and
/// answered with what `answer` makes of it.
pub(crate) struct Fake {
    _dir: tempfile::TempDir,
    pub(crate) socket: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    pub(crate) async fn start(answer: impl Fn(&str) -> String + Send + Sync + 'static) -> Fake {
        let dir = crate::test_dir::socket_dir().unwrap();
        let socket = dir.path().join(crate::test_dir::SOCKET);
        let listener = UnixListener::bind(&socket).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(answer);
        tokio::spawn({
            let seen = seen.clone();
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let (seen, answer) = (seen.clone(), answer.clone());
                    tokio::spawn(async move {
                        let (read, mut write) = stream.into_split();
                        let mut line = String::new();
                        // A dial that sends nothing, as the server's probe of
                        // a service's account, is answered with nothing.
                        match BufReader::new(read).read_line(&mut line).await {
                            Ok(0) | Err(_) => return,
                            Ok(_) => {}
                        }
                        let line = line.trim_end().to_owned();
                        let mut answered = answer(&line).into_bytes();
                        answered.push(b'\n');
                        seen.lock().unwrap().push(line);
                        let _ = write.write_all(&answered).await;
                    });
                }
            }
        });
        Fake {
            _dir: dir,
            socket,
            seen,
        }
    }

    pub(crate) fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

/// A fake's answer to a turn's laying, which goes before its send.
const LAID: &str = r#"{"laid":{"written":0,"removed":0}}"#;

/// Whether `line` is the ask of `word`.
fn is_ask(line: &str, word: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).unwrap()["ask"] == word
}

/// The words of every ask a fake was given, in order, but `run`: the server
/// itself asks that as it follows a turn, at times of its own.
fn words_of(fake: &Fake) -> Vec<String> {
    let word = |line: &String| {
        let line: serde_json::Value = serde_json::from_str(line).unwrap();
        line["ask"].as_str().unwrap().to_owned()
    };
    let words = fake.seen();
    words.iter().map(word).filter(|w| w != "run").collect()
}

/// What `weaver-claude` is asked for one turn: its laying, then its send.
const A_TURN: [&str; 2] = ["lay_state", "send"];

/// `weaver-claude` as a fake: a `send` answered with a run, its laying as
/// laid, a status with none set, a `stop` refused, anything else with an empty listing.
fn claude_answers(line: &str) -> String {
    let ask: serde_json::Value = serde_json::from_str(line).unwrap();
    match ask["ask"].as_str().unwrap() {
        "send" => format!(r#"{{"sent":{{"run":"{RUN}"}}}}"#),
        "lay_state" => LAID.into(),
        "credential_status" | "credential_set" => r#"{"credential":{"state":"not_set"}}"#.into(),
        "stop" => r#"{"refused":{"word":"not_found","message":"no such run"}}"#.into(),
        _ => r#"{"missing":{"missing":[]}}"#.into(),
    }
}

/// `weaver-wire-test` as a fake: every draft passes.
fn wire_test_answers(_line: &str) -> String {
    r#"{"tested":{"draft":"board","state":"passed","exit":0,"millis":5,"output":"","output_bytes":0}}"#
        .into()
}

pub(crate) fn policy() -> gate::Policy {
    gate::Policy {
        origin: Some(ORIGIN.to_owned()),
        idle: Duration::from_secs(3600),
        absolute: Duration::from_secs(12 * 3600),
        write_bound: Duration::from_secs(60),
        standing: None,
        steps: Default::default(),
    }
}

pub(crate) struct Rig {
    pub(crate) fresh: Fresh,
    pub(crate) web: axum::Router,
    pub(crate) claude: Fake,
    pub(crate) wire_test: Fake,
}

async fn rig() -> Option<Rig> {
    let fresh = fresh_store().await?;
    let web = app(&fresh.store, Some(passkeys()));
    Some(Rig {
        fresh,
        web,
        claude: Fake::start(claude_answers).await,
        wire_test: Fake::start(wire_test_answers).await,
    })
}

impl Rig {
    pub(crate) fn store(&self) -> &Store {
        &self.fresh.store
    }

    /// The app with Claude Code's surface over the two fakes, as the
    /// server mounts it where the switch is on.
    pub(crate) fn surface(&self) -> axum::Router {
        self.mounted(Some(routes(Seams {
            policy: policy(),
            client: Client::new(self.claude.socket.clone(), self.wire_test.socket.clone()),
        })))
    }

    pub(crate) fn mounted(&self, claude_code: Option<axum::Router<Store>>) -> axum::Router {
        let instrument = match claude_code {
            Some(routes) => crate::surfaces::script_policy(routes),
            None => axum::Router::new(),
        };
        self.web.clone().merge(gate::guard(
            instrument.with_state(self.fresh.store.clone()),
            policy(),
        ))
    }

    /// A signed-in admin who holds `operator` on every agent of the register
    /// too, as an ask of an agent takes.
    pub(crate) async fn admin(&self, name: &str) -> (String, String) {
        let made = admin(&self.web, self.store(), &mut authenticator(), name).await;
        for agent in self.store().agents().await.unwrap() {
            let agent = Some(agent.agent_id.as_str());
            let granted = crate::host::grant_add(self.store(), &made.0, "operator", agent, None);
            let granted = granted.await;
            assert!(granted.ok, "{}", granted.value);
        }
        made
    }

    /// The person's audit records of asks: first records, `ok` outcomes,
    /// `failed` outcomes and refusals.
    async fn audited(&self, person: &str) -> (i64, i64, i64, i64) {
        let count = |clause: &'static str| {
            let query = format!(
                "SELECT count(*) FROM audit WHERE principal = 'person' AND person_id = $1 \
                 AND method = 'session' AND target_kind = 'ask' AND {clause}"
            );
            async move {
                sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(query))
                    .bind(person)
                    .fetch_one(&self.store().pool)
                    .await
                    .unwrap()
            }
        };
        (
            count("answers IS NULL AND refusal IS NULL").await,
            count("outcome = 'ok'").await,
            count("outcome = 'failed'").await,
            count("refusal IS NOT NULL").await,
        )
    }

    /// The asks' rows, oldest first: word, message, value's size.
    async fn rows(&self) -> Vec<(String, Option<String>, Option<i32>)> {
        sqlx::query_as("SELECT ask, message, value_bytes FROM claude_ask ORDER BY asked_at, ask_id")
            .fetch_all(&self.store().pool)
            .await
            .unwrap()
    }
}

/// **A message posted to an agent's Claude Code page** by its composer's
/// form, without htmx: a turn sent answers 303, and a refusal or a failure
/// its words at its status.
pub(crate) async fn say(
    app: &axum::Router,
    agent: &str,
    message: &str,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    say_with(app, agent, message, "", session).await
}

/// [`say`], with the composer's files to read, one a line.
pub(crate) async fn say_with(
    app: &axum::Router,
    agent: &str,
    message: &str,
    files: &str,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let uri = format!("/agents/{agent}/claude/turn");
    let form = crate::admin_tests::form(&[("message", message), ("context", files)]);
    send_as(app, "POST", &uri, Some(form), session).await
}

/// **An ask given to the core as the pages give it**, for what no form can
/// say: a send naming no agent, a session, mode or app prompt of its own,
/// or one of the server's own asks. An answer of the service is drawn as
/// its JSON line.
pub(crate) async fn core_ask(
    store: &Store,
    claude: &Path,
    wire_test: &Path,
    body: &str,
    session: &str,
) -> (StatusCode, HeaderMap, String) {
    let mut headers = HeaderMap::new();
    let cookie = format!("__Host-weaver_session={session}");
    headers.insert(header::COOKIE, cookie.parse().unwrap());
    let seams = Seams {
        policy: policy(),
        client: client(claude, wire_test),
    };
    let ask: ConsoleAsk = serde_json::from_str(body).unwrap();
    let response = asked(store.clone(), &seams, &headers, ask, |answer| {
        (StatusCode::OK, serde_json::to_string(&answer).unwrap()).into_response()
    })
    .await;
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 4 << 20)
        .await
        .unwrap();
    (status, headers, String::from_utf8(bytes.to_vec()).unwrap())
}

/// A server config read from `extra` beneath the three settings every
/// config names.
fn config(extra: &str) -> anyhow::Result<ServerConfig> {
    let dir = crate::test_dir::tempdir().unwrap();
    let path = dir.path().join("server.toml");
    std::fs::write(
        &path,
        format!(
            "listen = \"127.0.0.1:0\"\ndatabase = \"postgres:///x\"\nauthority_dir = \"/a\"\n{extra}"
        ),
    )
    .unwrap();
    ServerConfig::load(&path)
}

/// **The switch is off unless the config turns it on, and on it names
/// both sockets, each absolute**, or the start is refused.
#[test]
fn the_switch_is_off_by_default_and_on_names_both_sockets() {
    let off = config("claude_socket = \"/c\"\n").unwrap();
    assert!(!off.claude_code);
    assert!(off.claude_code_sockets().unwrap().is_none());
    let on =
        config("claude_code = true\nclaude_socket = \"/c\"\nwire_test_socket = \"/w\"\n").unwrap();
    assert_eq!(
        on.claude_code_sockets().unwrap(),
        Some((PathBuf::from("/c"), PathBuf::from("/w")))
    );
    for (extra, named) in [
        (
            "claude_code = true\nwire_test_socket = \"/w\"\n",
            "claude_socket",
        ),
        (
            "claude_code = true\nclaude_socket = \"/c\"\n",
            "wire_test_socket",
        ),
        (
            "claude_code = true\nclaude_socket = \"c\"\nwire_test_socket = \"/w\"\n",
            "claude_socket",
        ),
    ] {
        let why = config(extra).unwrap_err().to_string();
        assert!(why.contains(named), "{extra}: {why}");
    }
}

/// **With `claude_code` off, the column's posts answer 404 and no socket
/// is opened by them**, for an admin as for anyone, though a config naming
/// both sockets mounts the drafts' paths alone (the operator's ruling 2 of
/// 2026-12-12; `loop_hand_tests`); the same config with the switch on
/// mounts the column over the same sockets, and an ask reaches the service.
#[tokio::test]
async fn with_the_switch_off_every_path_answers_404_and_no_socket_is_opened() {
    let Some(rig) = rig().await else {
        return;
    };
    let karl = agent(rig.store(), "karl").await;
    let (ada, session) = rig.admin("ada").await;
    let mut cfg = config("").unwrap();
    cfg.claude_socket = Some(rig.claude.socket.clone());
    cfg.wire_test_socket = Some(rig.wire_test.socket.clone());
    let off = rig.mounted(routes_for(&cfg, policy()).unwrap());
    let turn = format!("/agents/{}/claude/turn", karl.as_str());
    let memory = format!("/admin/claude-code/memory/{}", karl.as_str());
    for (uri, fields) in [
        (turn.as_str(), vec![("message", "hello")]),
        ("/admin/claude-code/run", vec![("run", RUN)]),
        ("/admin/claude-code/stop", vec![("run", RUN)]),
        ("/admin/claude-code/read", vec![("path", "board.py")]),
        ("/admin/claude-code/test", vec![("draft", "board")]),
        ("/admin/claude-code/missing", vec![]),
        ("/admin/claude-code/memory", vec![]),
        (memory.as_str(), vec![]),
        ("/admin/claude-code/credential/status", vec![]),
        ("/admin/claude-code/credential/check", vec![]),
        ("/admin/claude-code/credential/clear", vec![]),
        (
            "/admin/claude-code/credential/set",
            vec![("kind", "api_key"), ("value", VALUE)],
        ),
    ] {
        let form = crate::admin_tests::form(&fields);
        let (status, _, answer) = send_as(&off, "POST", uri, Some(form), &session).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {answer}");
    }
    assert!(rig.claude.seen().is_empty(), "nothing dialed weaver-claude");
    assert!(rig.wire_test.seen().is_empty(), "nothing dialed the tester");
    assert_eq!(rig.audited(&ada).await, (0, 0, 0, 0), "nothing recorded");

    cfg.claude_code = true;
    let on = rig.mounted(routes_for(&cfg, policy()).unwrap());
    let uri = "/admin/claude-code/credential/status";
    let (status, answer) = post_form(&on, uri, &[], &session, false).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(rig.claude.seen().len(), 1);
}

/// **An ask from a session whose person holds no live admin grant is
/// refused with one record**, carrying the refusal, and no socket dialed;
/// a request with no session reaches no service either.
#[tokio::test]
async fn an_ask_without_the_admin_grant_is_refused_with_one_record() {
    let Some(rig) = rig().await else {
        return;
    };
    let (_ada, _) = rig.admin("ada").await;
    let (bea, session) = signed_in(&rig.web, rig.store(), &mut authenticator(), "bea").await;
    let app = rig.surface();
    // Of no registered agent: the admin gate refuses before one is read.
    const NOBODY: &str = "ag-0123456789abcdef";
    let (status, _, answer) = say(&app, NOBODY, "hello", &session).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    for (uri, fields) in [
        (
            "/admin/claude-code/credential/set",
            vec![("kind", "api_key"), ("value", "sk-x")],
        ),
        ("/admin/claude-code/test", vec![("draft", "board")]),
    ] {
        let (status, answer) = post_form(&app, uri, &fields, &session, false).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}: {answer}");
    }
    assert_eq!(rig.audited(&bea).await, (0, 0, 0, 3), "one refusal each");
    let (status, _, _) = say(&app, NOBODY, "hello", "no-such-session").await;
    assert!(!status.is_success() && !status.is_redirection(), "{status}");
    assert!(rig.claude.seen().is_empty() && rig.wire_test.seen().is_empty());
    assert!(rig.rows().await.is_empty());
}

/// **A grant removed after the gate read it is refused in the ask's own
/// transaction**: the first record stands with its `failed` outcome, no
/// row is written and no socket is dialed.
#[tokio::test]
async fn a_grant_gone_after_the_gate_is_refused_and_dials_nothing() {
    let Some(rig) = rig().await else {
        return;
    };
    let karl = agent(rig.store(), "karl").await;
    let (ada, session) = rig.admin("ada").await;
    let (bea, _) = rig.admin("bea").await;
    let app = rig.surface();
    let (read, release) = hold(&READ_HOLD, &ada);
    let asked = tokio::spawn({
        let (app, session, karl) = (app.clone(), session.clone(), karl.clone());
        async move { say(&app, karl.as_str(), "hello", &session).await }
    });
    read.notified().await;
    let removed = host::grant_remove(rig.store(), &ada, "admin", None, None).await;
    assert!(removed.ok, "{}", removed.value);
    release.notify_one();
    let (status, _, answer) = asked.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{answer}");
    assert_eq!(rig.audited(&ada).await, (1, 0, 1, 0));
    assert!(rig.claude.seen().is_empty(), "nothing dialed");
    assert!(rig.rows().await.is_empty(), "no row");
    assert!(rig.store().is_admin(&bea).await.unwrap());
}

/// **Each ask is one first record and its outcome**: `ok` where the
/// service answered, a `send`'s run kept with it; `failed` where the
/// service refused or could not be reached; each ask to the service that
/// serves it; a body not of the vocabulary refused before any record.
/// **A stop never depends on the mode** (Spec 2.16): the mode and its app
/// prompt are read for a send alone, so with a stored mode the server does
/// not know (written past its check here) a `stop` still reaches the
/// service and carries its answer back.
///
/// Perturbation (measured 2026-12-05): read the send's start for every
/// ask, and the stop is answered as a fault and never sent.
#[tokio::test]
async fn a_stop_never_depends_on_the_mode() {
    let Some(rig) = rig().await else {
        return;
    };
    let (ada, session) = rig.admin("ada").await;
    let app = rig.surface();
    let pool = &rig.store().pool;
    sqlx::query("ALTER TABLE claude_mode DROP CONSTRAINT claude_mode_mode_check")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO claude_mode (version, mode, person_id, first_record) \
         VALUES (1, 'other', $1, 'au-00000000000000ff')",
    )
    .bind(&ada)
    .execute(pool)
    .await
    .unwrap();
    let stop = format!(r#"{{"ask":"stop","run":"{RUN}"}}"#);
    let uri = "/admin/claude-code/stop";
    let (status, answer) = post_form(&app, uri, &[("run", RUN)], &session, false).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer.contains("not_found"), "{answer}");
    assert_eq!(rig.claude.seen(), [stop]);
}

#[tokio::test]
async fn each_ask_is_one_first_record_and_its_outcome() {
    let Some(rig) = rig().await else {
        return;
    };
    let karl = agent(rig.store(), "karl").await;
    let jane = agent(rig.store(), "jane").await;
    let (ada, session) = rig.admin("ada").await;
    let app = rig.surface();

    let (status, headers, answer) = say(&app, karl.as_str(), "draft the board", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    let (run_ask, run_person): (String, String) =
        sqlx::query_as("SELECT ask_id, person_id FROM claude_run WHERE run_id = $1")
            .bind(RUN)
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
    assert_eq!(run_person, ada);
    let first: String = sqlx::query_scalar(
        "SELECT target_id FROM audit WHERE target_kind = 'ask' AND outcome = 'ok'",
    )
    .fetch_one(&rig.store().pool)
    .await
    .unwrap();
    assert_eq!(first, run_ask, "the outcome names the ask the run answered");
    assert_eq!(rig.audited(&ada).await, (1, 1, 0, 0));

    let uri = "/admin/claude-code/credential/status";
    let (status, answer) = post_form(&app, uri, &[], &session, false).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let uri = "/admin/claude-code/test";
    let (status, answer) = post_form(&app, uri, &[("draft", "board")], &session, false).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer.contains("passed"), "{answer}");
    assert_eq!(rig.audited(&ada).await, (3, 3, 0, 0));
    assert_eq!(
        words_of(&rig.claude),
        ["lay_state", "send", "credential_status"]
    );
    assert_eq!(rig.wire_test.seen(), [r#"{"ask":"test","draft":"board"}"#]);

    // Refused by the service: its answer carried back, the outcome failed.
    let uri = "/admin/claude-code/stop";
    let (status, answer) = post_form(&app, uri, &[("run", RUN)], &session, false).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(answer.contains("not_found"), "{answer}");
    assert_eq!(rig.audited(&ada).await, (4, 3, 1, 0));

    // Not reached: not sent, the outcome failed. A turn stops at its laying
    // there, so the send is one that names no agent, which no form makes.
    let gone = rig.claude.socket.with_file_name("gone");
    let send = r#"{"ask":"send","message":"hello"}"#;
    let (status, _, answer) = core_ask(rig.store(), &gone, &gone, send, &session).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{answer}");
    assert_eq!(rig.audited(&ada).await, (5, 3, 2, 0));

    // Sent and answered with no readable line: the outcome unknown, so
    // none is written.
    let mute = Fake::start(|line| {
        if is_ask(line, "lay_state") {
            LAID.to_owned()
        } else {
            String::new()
        }
    })
    .await;
    let unread = rig.mounted(Some(routes(Seams {
        policy: policy(),
        client: Client::new(mute.socket.clone(), mute.socket.clone()),
    })));
    let (status, _, answer) = say(&unread, jane.as_str(), "hello", &session).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{answer}");
    assert!(answer.contains("unknown"), "{answer}");
    assert_eq!(words_of(&mute), A_TURN);
    assert_eq!(rig.audited(&ada).await, (6, 3, 2, 0));

    // A post not of its form's fields: refused before any record.
    for uri in [
        "/admin/claude-code/run",
        "/admin/claude-code/read",
        "/admin/claude-code/test",
        "/admin/claude-code/credential/set",
    ] {
        let (status, answer) = post_form(&app, uri, &[], &session, false).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {answer}");
    }
    // The server's own ask before a turn (Spec 6.4), which no form makes:
    // the core refuses it before any record.
    let (status, _, answer) = core_ask(
        rig.store(),
        &rig.claude.socket,
        &rig.wire_test.socket,
        r#"{"ask":"lay_state","agent":"ag-0123456789abcdef","live":[]}"#,
        &session,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert_eq!(rig.audited(&ada).await, (6, 3, 2, 0));
    let words: Vec<String> = rig.rows().await.into_iter().map(|(w, ..)| w).collect();
    assert_eq!(words.len(), 6);
    for word in ["send", "credential_status", "test", "stop"] {
        assert!(words.iter().any(|w| w == word), "{word} in {words:?}");
    }
}

/// **A run the service acknowledged is never `failed`** where its record
/// cannot be written: the service acted, so the outcome is left unwritten
/// and the answer says the service acknowledged the ask and the server
/// could not record it. The fake answers every `send` with one run, so the
/// second's run is already kept and its write is refused.
///
/// Perturbation: write `failed` for a run whose record failed, as for an
/// ask not sent, and the second send's outcome is `failed`.
#[tokio::test]
async fn a_run_acknowledged_and_unrecorded_is_never_failed() {
    let Some(rig) = rig().await else {
        return;
    };
    let karl = agent(rig.store(), "karl").await;
    let jane = agent(rig.store(), "jane").await;
    let (ada, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, answer) = say(&app, karl.as_str(), "draft the board", &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    assert_eq!(rig.audited(&ada).await, (1, 1, 0, 0));

    // Another agent's, since karl's next waits for this turn's end.
    let (status, _, answer) = say(&app, jane.as_str(), "draft it again", &session).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{answer}");
    assert!(
        answer.contains("acknowledged") && answer.contains(RUN),
        "the answer says the service acted: {answer}"
    );
    assert_eq!(
        rig.audited(&ada).await,
        (2, 1, 0, 0),
        "the second's first record stands with no outcome"
    );
    assert_eq!(words_of(&rig.claude), [A_TURN, A_TURN].concat());
}

/// **A `send` answered with a run not of its shape has an unknown
/// outcome**, as an ask given no readable answer has: the service may have
/// started a run, so no outcome is written and the 502 says it is unknown.
///
/// Perturbation: write `failed` for it, and its outcome is `failed`.
#[tokio::test]
async fn a_run_not_of_its_shape_is_an_unknown_outcome() {
    let Some(rig) = rig().await else {
        return;
    };
    let karl = agent(rig.store(), "karl").await;
    let (ada, session) = rig.admin("ada").await;
    let bogus = Fake::start(|line| {
        if is_ask(line, "lay_state") {
            LAID.to_owned()
        } else {
            r#"{"sent":{"run":"bogus"}}"#.to_owned()
        }
    })
    .await;
    let app = rig.mounted(Some(routes(Seams {
        policy: policy(),
        client: Client::new(bogus.socket.clone(), bogus.socket.clone()),
    })));
    let (status, _, answer) = say(&app, karl.as_str(), "draft the board", &session).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{answer}");
    assert!(answer.contains("unknown"), "{answer}");
    assert_eq!(
        rig.audited(&ada).await,
        (1, 0, 0, 0),
        "the first record stands with no outcome"
    );
}

/// **A `send`'s message is recorded whole, and one past 64 KiB is refused
/// before any record**, nothing dialed.
#[tokio::test]
async fn a_message_is_recorded_whole_and_one_past_its_bound_is_refused() {
    let Some(rig) = rig().await else {
        return;
    };
    let karl = agent(rig.store(), "karl").await;
    let (ada, session) = rig.admin("ada").await;
    let app = rig.surface();
    let whole = "m".repeat(crate::claude::run::MESSAGE_BOUND);
    let (status, _, answer) = say(&app, karl.as_str(), &whole, &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let past = "m".repeat(crate::claude::run::MESSAGE_BOUND + 1);
    let (status, _, answer) = say(&app, karl.as_str(), &past, &session).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{answer}");
    let rows = rig.rows().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].1.as_deref(),
        Some(whole.as_str()),
        "the message whole"
    );
    assert_eq!(rig.audited(&ada).await, (1, 1, 0, 0));
    assert_eq!(words_of(&rig.claude), A_TURN);
}

/// **No record carries the credential's value**: the service is given it,
/// and no audit row, ask row or answer holds it; the row keeps its size.
#[tokio::test]
async fn no_record_carries_the_credentials_value() {
    let Some(rig) = rig().await else {
        return;
    };
    let (ada, session) = rig.admin("ada").await;
    let app = rig.surface();
    let fields = [("kind", "api_key"), ("value", VALUE)];
    let uri = "/admin/claude-code/credential/set";
    let (status, answer) = post_form(&app, uri, &fields, &session, false).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(!answer.contains(VALUE));
    assert!(
        rig.claude.seen()[0].contains(VALUE),
        "the service was given it"
    );
    assert_eq!(rig.audited(&ada).await, (1, 1, 0, 0));
    for table in ["audit", "claude_ask", "claude_run"] {
        let query = format!("SELECT count(*) FROM {table} t WHERE row_to_json(t)::text LIKE $1");
        let found: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
            .bind(format!("%{VALUE}%"))
            .fetch_one(&rig.store().pool)
            .await
            .unwrap();
        assert_eq!(found, 0, "the value in {table}");
    }
    let rows = rig.rows().await;
    assert_eq!(rows[0].0, "credential_set");
    assert_eq!(rows[0].2, Some(VALUE.len() as i32));
}

/// A client whose `weaver-claude` is `claude` and whose tester is
/// `wire_test`.
fn client(claude: &Path, wire_test: &Path) -> Client {
    Client::new(claude.to_owned(), wire_test.to_owned())
}

fn test_ask() -> ConsoleAsk {
    serde_json::from_str(r#"{"ask":"test","draft":"board"}"#).unwrap()
}

/// **The client reads a `tested` answer at the tester's own bound**: its
/// output's kept tail every byte a control byte, each escaped to six, the
/// Python and the two digests beside it, the line within
/// `tester::ANSWER_BOUND` and read whole.
#[tokio::test]
async fn the_client_reads_an_answer_at_the_testers_bound() {
    let tested = Answer::Tested {
        draft: "board".into(),
        state: TestState::Failed,
        exit: Some(1),
        millis: u64::MAX,
        output: "\u{1}".repeat(tester::OUTPUT_KEPT),
        output_bytes: u64::MAX,
        python: Some("3.15".into()),
        wire_sha256: Some("a".repeat(64)),
        test_sha256: Some("b".repeat(64)),
    };
    let line = serde_json::to_string(&tested).unwrap();
    assert!(line.len() > 6 * tester::OUTPUT_KEPT && line.len() < tester::ANSWER_BOUND);
    let fake = Fake::start(move |_| line.clone()).await;
    let answer = client(Path::new("/nowhere"), &fake.socket)
        .ask(&test_ask())
        .await
        .unwrap();
    match answer {
        Answer::Tested { output, .. } => assert_eq!(output.len(), tester::OUTPUT_KEPT),
        other => panic!("{other:?}"),
    }
}

/// **An answer past the client's line bound is refused, never cut**, and
/// a socket nothing listens at is unreachable.
#[tokio::test]
async fn an_answer_past_the_line_bound_is_refused_and_no_listener_is_unreachable() {
    let fake = Fake::start(|_| {
        let output = "x".repeat(ANSWER_LINE_BOUND);
        format!(
            r#"{{"tested":{{"draft":"board","state":"passed","exit":0,"millis":1,"output":"{output}","output_bytes":0}}}}"#
        )
    })
    .await;
    let refused = client(Path::new("/nowhere"), &fake.socket)
        .ask(&test_ask())
        .await
        .unwrap_err();
    assert!(matches!(refused, Unanswered::TooLong), "{refused}");
    let gone = fake.socket.with_file_name("gone");
    let refused = client(&gone, &gone).ask(&test_ask()).await.unwrap_err();
    assert!(matches!(refused, Unanswered::Unreachable(_)), "{refused}");
}

/// A form posted to one of the pages' paths under a session's cookie,
/// through the page's htmx or as a bare post.
pub(crate) async fn post_form(
    app: &axum::Router,
    uri: &str,
    fields: &[(&str, &str)],
    session: &str,
    htmx: bool,
) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method("POST")
        .uri(uri)
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    if htmx {
        request = request.header("hx-request", "true");
    }
    let body = crate::admin_tests::form(fields);
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body)).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let cache = response.headers().get(header::CACHE_CONTROL).cloned();
    let bytes = axum::body::to_bytes(response.into_body(), 4 << 20)
        .await
        .unwrap();
    assert_eq!(
        cache.as_ref().map(|v| v.as_bytes()),
        Some(&b"no-store"[..]),
        "{uri}: every answer of the pages is kept by no cache"
    );
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

/// A page read under a session's cookie.
async fn get_page(app: &axum::Router, uri: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .uri(uri)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 4 << 20)
        .await
        .unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

/// `weaver-claude` as the panel's fake: a run that wrote a draft, its
/// test, and a note; each file's bytes; one missing primitive; and the
/// credential's status as the test sets it.
pub(crate) fn panel_answers(
    status: Arc<Mutex<String>>,
) -> impl Fn(&str) -> String + Send + Sync + 'static {
    move |line| {
        let ask: serde_json::Value = serde_json::from_str(line).unwrap();
        match ask["ask"].as_str().unwrap() {
            "send" => format!(r#"{{"sent":{{"run":"{RUN}"}}}}"#),
            "run" => format!(
                r#"{{"run":{{"run":"{RUN}","state":"done","exit":0,"files":[{{"path":"board.py","size":12,"sha256":"{d}"}},{{"path":"test_board.py","size":30,"sha256":"{d}"}},{{"path":"notes.md","size":4,"sha256":null}}]}}}}"#,
                d = "ab".repeat(32)
            ),
            "read" => {
                let text = "print('<hi>')\n";
                serde_json::json!({"file": {
                    "path": ask["path"],
                    "size": text.len(),
                    "bytes": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, text),
                }})
                .to_string()
            }
            "missing" => {
                r#"{"missing":{"missing":[{"primitive":"board_post","why":"the wire posts to the board"}]}}"#
                    .into()
            }
            "stop" => r#"{"refused":{"word":"not_found","message":"no such run"}}"#.into(),
            _ => status.lock().unwrap().clone(),
        }
    }
}

/// `weaver-wire-test` as the panel's fake: the draft passes, its output's
/// tail shown of more it wrote.
pub(crate) fn tested_answers(line: &str) -> String {
    let ask: serde_json::Value = serde_json::from_str(line).unwrap();
    serde_json::json!({"tested": {
        "draft": ask["draft"], "state": "passed", "exit": 0, "millis": 42,
        "output": "ok <3 tests>", "output_bytes": 4096,
    }})
    .to_string()
}

/// The rig with the panel's fakes.
async fn panel_rig(status: &Arc<Mutex<String>>) -> Option<Rig> {
    let fresh = fresh_store().await?;
    let web = app(&fresh.store, Some(passkeys()));
    Some(Rig {
        fresh,
        web,
        claude: Fake::start(panel_answers(status.clone())).await,
        wire_test: Fake::start(tested_answers).await,
    })
}

const NOT_SET: &str = r#"{"credential":{"state":"not_set"}}"#;

/// **The pages stand with the switch alone, for an admin alone, and their
/// load asks nothing**: off, both answer 404; on, a person without an
/// admin grant is refused 403; an admin reads both, the bar naming Claude
/// Code under IAM, and neither service is dialed. The panel says the switch
/// is on, read from the config, and that Claude Code is asked from each
/// agent's talk page, and holds no form.
#[tokio::test]
async fn the_pages_stand_for_an_admin_where_the_switch_is_on_and_ask_nothing_at_load() {
    let status = Arc::new(Mutex::new(NOT_SET.to_owned()));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let (_, ada) = rig.admin("ada").await;
    let (_, bea) = signed_in(&rig.web, rig.store(), &mut authenticator(), "bea").await;
    let (off, on) = (rig.mounted(None), rig.surface());
    for uri in [
        crate::surfaces::claude_code_pages::PANEL,
        crate::surfaces::claude_code_pages::CREDENTIAL,
    ] {
        assert_eq!(
            get_page(&off, uri, &ada).await.0,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
        assert_eq!(
            get_page(&on, uri, &bea).await.0,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
        let (code, page) = get_page(&on, uri, &ada).await;
        assert_eq!(code, StatusCode::OK, "{uri}: {page}");
        assert!(
            page.contains(r#"<a href="/admin/claude-code" class="here">Claude Code</a>"#),
            "{uri}: the bar names the page: {page}"
        );
    }
    // **The page says the switch is on and where Claude Code is asked**
    // (act J4): the asks moved to each agent's own page, so this one holds
    // no form that asks, and keeps the credential's link.
    let (_, panel) = get_page(&on, crate::surfaces::claude_code_pages::PANEL, &ada).await;
    let said = crate::page_words::decoded(&panel);
    for words in [
        crate::surfaces::claude_code_pages::SWITCH_ON,
        crate::surfaces::claude_code_pages::ASKS_WHERE,
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
    // The app prompt's editor posts to the console's store, never to
    // Claude Code.
    for asks in ["send", "run", "stop", "read", "test", "missing"] {
        assert!(
            !panel.contains(&format!(r#"action="/admin/claude-code/{asks}""#)),
            "the page holds no form that asks: {panel}"
        );
    }
    assert!(
        panel.contains(r#"<a href="/admin/claude-code/credential">"#),
        "{panel}"
    );
    let (_, credential) = get_page(&on, crate::surfaces::claude_code_pages::CREDENTIAL, &ada).await;
    assert!(
        credential.contains(
            r#"hx-post="/admin/claude-code/credential/status" hx-trigger="load, submit""#
        ),
        "the status is the page's own post at its load: {credential}"
    );
    assert!(rig.claude.seen().is_empty(), "{:?}", rig.claude.seen());
    assert!(
        rig.wire_test.seen().is_empty(),
        "{:?}",
        rig.wire_test.seen()
    );
    assert_eq!(rig.rows().await.len(), 0, "a page's load records no ask");
}

/// **A turn's files to read are one path a line**, trimmed and the empty
/// lines dropped, and its answer through htmx is the turn's box, a fragment.
#[tokio::test]
async fn a_sends_files_are_one_path_a_line() {
    use crate::claude_conversation_tests::{Turns, rigged};
    let turns = Turns::new();
    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, ada) = rig.admin("ada").await;
    let web = rig.surface();

    let uri = format!("/agents/{}/claude/turn", karl.as_str());
    let (code, sent) = post_form(
        &web,
        &uri,
        &[
            ("message", "draft a board wire"),
            ("context", "board.py\n\n  notes.md \n"),
        ],
        &ada,
        true,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{sent}");
    assert!(!sent.contains("<html"), "a fragment, not a page: {sent}");
    assert!(sent.contains("id=\"turn-ct-"), "{sent}");
    let seen = rig.claude.seen();
    let line = seen.iter().find(|l| is_ask(l, "send")).expect("a send");
    let line: serde_json::Value = serde_json::from_str(line).unwrap();
    let files: Vec<_> = line["context"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|part| part.get("file").is_some())
        .cloned()
        .collect();
    assert_eq!(
        serde_json::Value::Array(files),
        serde_json::json!([{"file": "board.py"}, {"file": "notes.md"}]),
        "one path a line, trimmed, the empty lines dropped"
    );
}

/// **The panel's flow end to end against the two fakes**: a run and its
/// files with a test offered for the draft alone, a file read as text and
/// escaped, the draft's test with its output's tail, and the missing
/// report; each drawn in the pane that asked, each one first record and its
/// outcome; and a bare post drawn as the answer's page.
#[tokio::test]
async fn the_panels_flow_runs_end_to_end_against_the_fake_services() {
    let status = Arc::new(Mutex::new(NOT_SET.to_owned()));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let (ada_id, ada) = rig.admin("ada").await;
    let web = rig.surface();

    let (code, run) = post_form(&web, "/admin/claude-code/run", &[("run", RUN)], &ada, true).await;
    assert_eq!(code, StatusCode::OK, "{run}");
    assert!(!run.contains("<html"), "a fragment, not a page: {run}");
    assert!(run.contains("done"), "{run}");
    for path in ["board.py", "test_board.py", "notes.md"] {
        assert!(
            run.contains(&format!(r#"name="path" value="{path}""#)),
            "{path} is offered to read: {run}"
        );
    }
    assert_eq!(
        run.matches(r#"name="draft""#).count(),
        1,
        "a test is offered for the draft alone: {run}"
    );
    assert!(run.contains(r#"name="draft" value="board""#), "{run}");
    assert!(run.contains("past the listing's bound"), "{run}");
    assert!(
        !run.contains(r#"action="/admin/claude-code/stop""#),
        "a run done offers no stop: {run}"
    );

    let (code, read) = post_form(
        &web,
        "/admin/claude-code/read",
        &[("path", "board.py")],
        &ada,
        true,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{read}");
    assert!(
        read.contains("print(&#39;&#60;hi&#62;&#39;)"),
        "the file as text, escaped: {read}"
    );

    let (code, tested) = post_form(
        &web,
        "/admin/claude-code/test",
        &[("draft", "board")],
        &ada,
        true,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{tested}");
    assert!(
        tested.contains("passed") && tested.contains("42 ms"),
        "{tested}"
    );
    assert!(tested.contains("ok &#60;3 tests&#62;"), "{tested}");
    assert!(tested.contains("of the 4.00 KiB it wrote"), "{tested}");
    assert_eq!(rig.wire_test.seen().len(), 1);

    let (code, missing) = post_form(&web, "/admin/claude-code/missing", &[], &ada, true).await;
    assert_eq!(code, StatusCode::OK, "{missing}");
    assert!(
        missing.contains("board_post") && missing.contains("posts to the board"),
        "{missing}"
    );

    let (code, page) =
        post_form(&web, "/admin/claude-code/run", &[("run", RUN)], &ada, false).await;
    assert_eq!(code, StatusCode::OK, "{page}");
    assert!(
        page.contains("<html") && page.contains(r#"<a href="/admin/claude-code">Back</a>"#),
        "{page}"
    );

    assert_eq!(rig.audited(&ada_id).await, (5, 5, 0, 0));
    let words: Vec<String> = rig.rows().await.into_iter().map(|r| r.0).collect();
    assert_eq!(words, ["run", "read", "test", "missing", "run"]);
}

/// **A refusal or a failure is drawn in the pane that asked**, naming its
/// status, since the page's htmx swaps no 413 or 502; a bare post's is its
/// words at its status; and the service's own refusal is drawn with its
/// word.
#[tokio::test]
async fn a_refusal_is_drawn_in_the_pane_that_asked() {
    let status = Arc::new(Mutex::new(NOT_SET.to_owned()));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let (ada_id, ada) = rig.admin("ada").await;
    let web = rig.surface();
    let long = "x".repeat(crate::claude::run::MESSAGE_BOUND + 1);
    // Of no registered agent: a message's bound is measured before one is
    // read.
    let turn = "/agents/ag-0123456789abcdef/claude/turn";
    let set = "/admin/claude-code/credential/set";
    let large = "v".repeat(crate::claude::credential::VALUE_BOUND + 1);
    for (uri, fields, said) in [
        (turn, vec![("message", long.as_str())], "at most 64 KiB"),
        (
            set,
            vec![("kind", "api_key"), ("value", large.as_str())],
            "at most 8 KiB",
        ),
    ] {
        let (code, drawn) = post_form(&web, uri, &fields, &ada, true).await;
        assert_eq!(code, StatusCode::OK, "{uri}: {drawn}");
        assert!(
            drawn.contains("413") && drawn.contains(said),
            "{uri}: {drawn}"
        );
        let (code, bare) = post_form(&web, uri, &fields, &ada, false).await;
        assert_eq!(code, StatusCode::PAYLOAD_TOO_LARGE, "{uri}: {bare}");
        assert!(!bare.contains("<html"), "{uri}: {bare}");
    }

    let (code, stopped) =
        post_form(&web, "/admin/claude-code/stop", &[("run", RUN)], &ada, true).await;
    assert_eq!(code, StatusCode::OK, "{stopped}");
    assert!(
        stopped.contains("not_found") && stopped.contains("no such run"),
        "{stopped}"
    );

    let (code, unread) = post_form(&web, "/admin/claude-code/read", &[], &ada, true).await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{unread}");
    assert!(
        rig.claude.seen().iter().all(|l| is_ask(l, "stop")),
        "{:?}",
        rig.claude.seen()
    );
    // Those refused before the ask record nothing; the stop is one first
    // record and its failed outcome.
    assert_eq!(rig.audited(&ada_id).await, (1, 0, 1, 0));
}

/// **The credential's page reads its status, and a token's check says it
/// spends one turn**: a token eleven months old is warned of and offered
/// "Check by one turn"; a key is offered "Check" with "accepted", never
/// "works"; and the value set is in the fake's line alone, never in an
/// answer, a row or a record.
#[tokio::test]
async fn the_credential_page_offers_a_tokens_check_by_one_turn_and_never_shows_the_value() {
    let status = Arc::new(Mutex::new(
        r#"{"credential":{"state":"set","kind":"oauth_token","set_at":"2025-12-01T00:00:00Z","check":{"outcome":"accepted","at":"2026-11-01T00:00:00Z"},"warn":true}}"#
            .to_owned(),
    ));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let (_, ada) = rig.admin("ada").await;
    let web = rig.surface();

    let (code, token) = post_form(
        &web,
        "/admin/claude-code/credential/status",
        &[],
        &ada,
        true,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{token}");
    assert!(
        token.contains("long-lived token") && token.contains("2025-12-01"),
        "{token}"
    );
    assert!(token.contains(">Check by one turn</button>"), "{token}");
    assert!(
        token.contains("spends one turn of the subscription"),
        "{token}"
    );
    assert!(token.contains("eleven months"), "{token}");

    *status.lock().unwrap() =
        r#"{"credential":{"state":"set","kind":"api_key","set_at":"2026-11-30T00:00:00Z","check":null,"warn":false}}"#
            .to_owned();
    let (code, key) = post_form(
        &web,
        "/admin/claude-code/credential/set",
        &[("kind", "api_key"), ("value", VALUE)],
        &ada,
        true,
    )
    .await;
    assert_eq!(code, StatusCode::OK, "{key}");
    assert!(
        key.contains("API key") && key.contains(">Check</button>"),
        "{key}"
    );
    assert!(
        !key.contains("Check by one turn") && !key.contains("eleven months"),
        "{key}"
    );
    assert!(
        key.contains("Accepted means the API took the key, not that it works"),
        "{key}"
    );
    assert!(!key.contains(VALUE), "{key}");
    assert!(
        rig.claude.seen().iter().any(|l| l.contains(VALUE)),
        "the value reached the service"
    );

    let (code, bare) = post_form(
        &web,
        "/admin/claude-code/credential/set",
        &[("kind", "a_password"), ("value", VALUE)],
        &ada,
        true,
    )
    .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "{bare}");
    assert!(!bare.contains(VALUE), "{bare}");

    let rows = rig.rows().await;
    assert!(
        rows.iter()
            .all(|r| r.1.as_deref().is_none_or(|m| !m.contains(VALUE)))
    );
    let audit: Vec<String> = sqlx::query_scalar("SELECT row_to_json(audit)::text FROM audit")
        .fetch_all(&rig.store().pool)
        .await
        .unwrap();
    assert!(audit.iter().all(|r| !r.contains(VALUE)), "{audit:?}");
}

/// The app prompt's audit records: first records, `ok` outcomes, refusals.
async fn app_prompt_audited(store: &Store) -> (i64, i64, i64) {
    let count = |clause: &'static str| {
        let query = format!(
            "SELECT count(*) FROM audit WHERE target_kind = 'app_prompt' \
             AND action = 'claude-code app-prompt' AND {clause}"
        );
        async move {
            sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(query))
                .fetch_one(&store.pool)
                .await
                .unwrap()
        }
    };
    (
        count("answers IS NULL AND refusal IS NULL").await,
        count("outcome = 'ok'").await,
        count("refusal IS NOT NULL").await,
    )
}

/// **The app prompt is edited on IAM's Claude Code page, in audited
/// versions, for an admin alone** (Spec 2.16): the page shows the shipped
/// text in use with no version saved; a save is version 1, one first record
/// and its outcome naming the admin, its line breaks kept as line feeds; a
/// save of a page read before it is stale; a save of the text in use is
/// refused unchanged; a text past its bound, empty or holding a NUL is
/// refused in words with no record; an earlier version is made current as a
/// new version naming it; Back to the shipped text is a version holding no
/// text, after which the shipped text is in use; a restore of a version
/// that does not stand is 404 with no record; a person without an admin
/// grant is refused with one record and writes nothing; and the rows refuse
/// an update.
///
/// Perturbations (measured 2026-12-05): skip the version check, and the
/// stale save lands; keep the text the browser sent, and the stored text
/// holds its carriage returns; draw the text in use apart from the
/// versions' read (the shipped text always), and the saved text is not in
/// the field.
#[tokio::test]
async fn the_app_prompt_is_edited_on_the_page_in_audited_versions() {
    use crate::claude::run::{APP_PROMPT, APP_PROMPT_BOUND};
    use crate::surfaces::claude_code_pages::PANEL;
    let status = Arc::new(Mutex::new(NOT_SET.to_owned()));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = rig.admin("ada").await;
    let (_, bea) = signed_in(&rig.web, s, &mut authenticator(), "bea").await;
    let web = rig.surface();
    const SAVE: &str = "/admin/claude-code/app-prompt";

    let (code, page) = get_page(&web, PANEL, &ada).await;
    assert_eq!(code, StatusCode::OK, "{page}");
    let said = crate::page_words::decoded(&page);
    assert!(
        said.contains("The shipped text of this release is in use: no version has been saved."),
        "{said}"
    );
    assert!(
        said.contains(&format!("\n{APP_PROMPT}</textarea>")),
        "the field holds the shipped text, after the line feed the browser drops"
    );
    assert!(
        !page.contains(r#"action="/admin/claude-code/app-prompt/shipped""#),
        "no way back where the shipped text is in use: {page}"
    );
    let in_use = s
        .app_prompt_in_use(crate::claude::config::Mode::App)
        .await
        .unwrap();
    assert_eq!(
        (in_use.version, in_use.shipped, in_use.text.as_str()),
        (0, true, APP_PROMPT)
    );

    // A save: version 1, its line breaks line feeds, audited as ada's.
    let (code, body) = post_form(
        &web,
        SAVE,
        &[
            ("mode", "app"),
            ("text", "First.\r\nSecond line.\r\n"),
            ("read", "0"),
        ],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let in_use = s
        .app_prompt_in_use(crate::claude::config::Mode::App)
        .await
        .unwrap();
    assert_eq!(
        (in_use.version, in_use.shipped, in_use.text.as_str()),
        (1, false, "First.\nSecond line.\n")
    );
    assert_eq!(
        in_use.sha256,
        crate::claude::fixtures::sha256(b"First.\nSecond line.\n")
    );
    assert_eq!(app_prompt_audited(s).await, (1, 1, 0));
    let author: String = sqlx::query_scalar(
        "SELECT person_id FROM audit WHERE target_kind = 'app_prompt' AND method = 'session' \
         AND answers IS NULL AND refusal IS NULL",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(author, ada_id);
    let (_, page) = get_page(&web, PANEL, &ada).await;
    assert!(
        crate::page_words::decoded(&page).contains("Version 1 is in use, saved by ada at "),
        "{page}"
    );
    assert!(page.contains(r#"action="/admin/claude-code/app-prompt/shipped""#));

    // Stale, unchanged, and the parse's refusals: nothing written, and
    // only the unchanged and stale saves reach a record.
    let (code, body) = post_form(
        &web,
        SAVE,
        &[("mode", "app"), ("text", "Late."), ("read", "0")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    let (code, body) = post_form(
        &web,
        SAVE,
        &[
            ("mode", "app"),
            ("text", "First.\nSecond line.\n"),
            ("read", "1"),
        ],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("already this text"), "{body}");
    let audited = app_prompt_audited(s).await;
    let large = "z".repeat(APP_PROMPT_BOUND + 1);
    for (text, status, words) in [
        (
            large.as_str(),
            StatusCode::PAYLOAD_TOO_LARGE,
            "is at most 65536 bytes (64 KiB)",
        ),
        ("", StatusCode::BAD_REQUEST, "never empty"),
        ("a\0b", StatusCode::BAD_REQUEST, "no NUL"),
    ] {
        let (code, body) = post_form(
            &web,
            SAVE,
            &[("mode", "app"), ("text", text), ("read", "1")],
            &ada,
            false,
        )
        .await;
        assert_eq!(code, status, "{body}");
        assert!(body.contains(words), "{words}: {body}");
    }
    assert_eq!(
        app_prompt_audited(s).await,
        audited,
        "a parse refusal is no record"
    );
    let at_bound = "w".repeat(APP_PROMPT_BOUND);
    let (code, body) = post_form(
        &web,
        SAVE,
        &[("mode", "app"), ("text", &at_bound), ("read", "1")],
        &ada,
        false,
    )
    .await;
    assert_eq!(
        code,
        StatusCode::SEE_OTHER,
        "a text at its bound saves: {body}"
    );
    assert_eq!(
        s.app_prompt_in_use(crate::claude::config::Mode::App)
            .await
            .unwrap()
            .version,
        2
    );

    // Make version 1 current again, then back to the shipped text.
    let (code, body) = post_form(
        &web,
        "/admin/claude-code/app-prompt/restore",
        &[("mode", "app"), ("version", "1"), ("read", "2")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let in_use = s
        .app_prompt_in_use(crate::claude::config::Mode::App)
        .await
        .unwrap();
    assert_eq!(
        (in_use.version, in_use.text.as_str()),
        (3, "First.\nSecond line.\n")
    );
    let (code, body) = post_form(
        &web,
        "/admin/claude-code/app-prompt/shipped",
        &[("mode", "app"), ("read", "3")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let in_use = s
        .app_prompt_in_use(crate::claude::config::Mode::App)
        .await
        .unwrap();
    assert_eq!(
        (in_use.version, in_use.shipped, in_use.text.as_str()),
        (4, true, APP_PROMPT)
    );
    let rows: Vec<(i64, String, Option<i64>, Option<String>)> = sqlx::query_as(
        "SELECT version, source, restored_from, text FROM claude_app_prompt ORDER BY version",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(v, source, from, text)| (v, source, from, text.map(|t| t.len())))
        .collect();
    assert_eq!(
        rows,
        [
            (1, "edited".to_owned(), None, Some(20)),
            (2, "edited".to_owned(), None, Some(APP_PROMPT_BOUND)),
            (3, "restored".to_owned(), Some(1), Some(20)),
            (4, "shipped".to_owned(), None, None),
        ]
    );
    let (_, page) = get_page(&web, PANEL, &ada).await;
    let said = crate::page_words::decoded(&page);
    assert!(
        said.contains(
            "The shipped text of this release is in use, since version 4, chosen by ada at "
        ),
        "{said}"
    );
    assert!(said.contains("version 1 made current again"), "{said}");
    assert!(said.contains("Version 1's text"), "{said}");

    // A version that does not stand; a person without the admin grant.
    let audited = app_prompt_audited(s).await;
    let (code, body) = post_form(
        &web,
        "/admin/claude-code/app-prompt/restore",
        &[("mode", "app"), ("version", "99"), ("read", "4")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(app_prompt_audited(s).await, audited, "no record");
    let (code, _) = post_form(
        &web,
        SAVE,
        &[("mode", "app"), ("text", "Bea's."), ("read", "4")],
        &bea,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (first, ok, refusals) = app_prompt_audited(s).await;
    assert_eq!((first, ok, refusals), (audited.0, audited.1, audited.2 + 1));
    assert_eq!(
        s.app_prompt_in_use(crate::claude::config::Mode::App)
            .await
            .unwrap()
            .version,
        4
    );
    assert_eq!(get_page(&web, PANEL, &bea).await.0, StatusCode::FORBIDDEN);

    let updated = sqlx::query("UPDATE claude_app_prompt SET source = 'edited' WHERE version = 4")
        .execute(&s.pool)
        .await;
    assert!(
        updated.unwrap_err().to_string().contains("append-only"),
        "the versions refuse an update"
    );
    assert!(rig.claude.seen().is_empty(), "no write asks Claude Code");
}

/// **Claude Code's mode is switched on IAM's Claude Code page, audited,
/// for an admin alone, and each mode keeps its own app prompt** (Spec
/// 2.16): a fresh install is in app, which the page says; a switch is
/// version 1, one first record and its outcome of the kind `claude_mode`
/// naming no row; a switch of a page read before it is stale; a switch to
/// the mode in use is refused unchanged; a person without an admin grant
/// is refused with one record and switches nothing; the development
/// mode's app prompt is saved, numbered and restored within its mode,
/// leaving app's as it stands; a restore of a version of the other mode is
/// 404 with no record; and the switches refuse an update.
///
/// Perturbations (measured 2026-12-05): skip the switch's version check,
/// and the stale switch lands; number the versions across modes, and the
/// development mode's first save is not version 1.
#[tokio::test]
async fn the_mode_is_switched_on_the_page_and_each_mode_keeps_its_app_prompt() {
    use crate::claude::config::Mode;
    use crate::claude::run::DEVELOPMENT_APP_PROMPT;
    use crate::store::claude_mode::ACTION;
    use crate::surfaces::app_prompt::SWITCH;
    use crate::surfaces::claude_code_pages::PANEL;
    let status = Arc::new(Mutex::new(NOT_SET.to_owned()));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = rig.admin("ada").await;
    let (_, bea) = signed_in(&rig.web, s, &mut authenticator(), "bea").await;
    let web = rig.surface();
    let audited = || async {
        let count = |clause: &'static str| {
            let query = format!(
                "SELECT count(*) FROM audit WHERE target_kind = 'claude_mode' \
                 AND target_id IS NULL AND action = '{ACTION}' AND {clause}"
            );
            async move {
                sqlx::query_scalar::<_, i64>(sqlx::AssertSqlSafe(query))
                    .fetch_one(&s.pool)
                    .await
                    .unwrap()
            }
        };
        (
            count("answers IS NULL AND refusal IS NULL").await,
            count("outcome = 'ok'").await,
            count("refusal IS NOT NULL").await,
        )
    };

    let (code, page) = get_page(&web, PANEL, &ada).await;
    assert_eq!(code, StatusCode::OK, "{page}");
    let said = crate::page_words::decoded(&page);
    assert!(
        said.contains(
            "Claude Code is in app mode, as a fresh install starts: no switch has been made."
        ),
        "{said}"
    );
    assert!(said.contains("Switch to development mode"), "{said}");
    assert!(
        said.contains(&format!("\n{DEVELOPMENT_APP_PROMPT}</textarea>")),
        "the development editor holds its shipped text"
    );
    assert_eq!(s.claude_mode_in_use().await.unwrap().mode, Mode::App);

    let (code, body) = post_form(
        &web,
        SWITCH,
        &[("mode", "development"), ("read", "0")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let in_use = s.claude_mode_in_use().await.unwrap();
    assert_eq!((in_use.version, in_use.mode), (1, Mode::Development));
    assert_eq!(in_use.set.unwrap().0, ada_id);
    assert_eq!(audited().await, (1, 1, 0));
    let (_, page) = get_page(&web, PANEL, &ada).await;
    let said = crate::page_words::decoded(&page);
    assert!(
        said.contains("Claude Code is in development mode, switched by ada at "),
        "{said}"
    );
    assert!(said.contains("Switch to app mode"), "{said}");

    let (code, body) =
        post_form(&web, SWITCH, &[("mode", "app"), ("read", "0")], &ada, false).await;
    assert_eq!(code, StatusCode::CONFLICT, "stale: {body}");
    let (code, body) = post_form(
        &web,
        SWITCH,
        &[("mode", "development"), ("read", "1")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::CONFLICT, "unchanged: {body}");
    assert!(body.contains("already in that mode"), "{body}");
    let (code, _) = post_form(&web, SWITCH, &[("mode", "app"), ("read", "1")], &bea, false).await;
    assert_eq!(code, StatusCode::FORBIDDEN);
    let (code, _) = post_form(
        &web,
        SWITCH,
        &[("mode", "open"), ("read", "1")],
        &ada,
        false,
    )
    .await;
    assert!(code.is_client_error(), "{code}");
    assert_eq!(s.claude_mode_in_use().await.unwrap().version, 1);
    let (first, ok, refusals) = audited().await;
    assert_eq!(
        (first, ok),
        (3, 1),
        "a stale and an unchanged switch each record, not ok"
    );
    assert_eq!(refusals, 1, "the person without the grant");

    // Each mode's app prompt on its own: app's version 1 first, so the
    // development mode's first save is its own version 1 read at 0.
    const SAVE: &str = "/admin/claude-code/app-prompt";
    let (code, body) = post_form(
        &web,
        SAVE,
        &[("mode", "app"), ("text", "App's own.\n"), ("read", "0")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let (code, body) = post_form(
        &web,
        SAVE,
        &[
            ("mode", "development"),
            ("text", "Development's own.\n"),
            ("read", "0"),
        ],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let dev = s.app_prompt_in_use(Mode::Development).await.unwrap();
    assert_eq!(
        (dev.version, dev.text.as_str()),
        (1, "Development's own.\n")
    );
    let app = s.app_prompt_in_use(Mode::App).await.unwrap();
    assert_eq!((app.version, app.text.as_str()), (1, "App's own.\n"));
    let (code, body) = post_form(
        &web,
        "/admin/claude-code/app-prompt/shipped",
        &[("mode", "development"), ("read", "1")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let dev = s.app_prompt_in_use(Mode::Development).await.unwrap();
    assert_eq!(
        (dev.version, dev.shipped, dev.text.as_str()),
        (2, true, DEVELOPMENT_APP_PROMPT)
    );
    let (code, body) = post_form(
        &web,
        "/admin/claude-code/app-prompt/restore",
        &[("mode", "app"), ("version", "2"), ("read", "1")],
        &ada,
        false,
    )
    .await;
    assert_eq!(
        code,
        StatusCode::NOT_FOUND,
        "the app mode holds no version 2: {body}"
    );
    let (code, body) = post_form(
        &web,
        "/admin/claude-code/app-prompt/restore",
        &[("mode", "development"), ("version", "1"), ("read", "2")],
        &ada,
        false,
    )
    .await;
    assert_eq!(code, StatusCode::SEE_OTHER, "{body}");
    let dev = s.app_prompt_in_use(Mode::Development).await.unwrap();
    assert_eq!(
        (dev.version, dev.text.as_str()),
        (3, "Development's own.\n")
    );
    assert_eq!(s.app_prompt_in_use(Mode::App).await.unwrap().version, 1);

    let updated = sqlx::query("UPDATE claude_mode SET mode = 'app' WHERE version = 1")
        .execute(&s.pool)
        .await;
    assert!(
        updated.unwrap_err().to_string().contains("append-only"),
        "the switches refuse an update"
    );
    assert!(rig.claude.seen().is_empty(), "no write asks Claude Code");
}

/// **Each write of the app prompt, and the mode's switch, runs from its
/// first record to its outcome in a task the request cannot cancel** (Spec
/// 2.13): a save, a restore, the way back to the shipped text and a switch, each dropped while its first record is
/// held, each landing, its first record answered by `ok`, and the page
/// reading the state it left.
#[tokio::test]
async fn each_app_prompt_write_lands_when_its_request_is_dropped() {
    use crate::admin_tests::{dropped_at_the_hold, form, outcome_of};
    use crate::store::app_prompt::ACTION;
    let status = Arc::new(Mutex::new(NOT_SET.to_owned()));
    let Some(rig) = panel_rig(&status).await else {
        return;
    };
    let s = rig.store();
    let (ada_id, ada) = rig.admin("ada").await;
    let web = rig.surface();
    let ok = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM audit WHERE person_id = $1 AND action = $2 AND outcome = 'ok'",
        )
        .bind(&ada_id)
        .bind(ACTION)
        .fetch_one(&s.pool)
        .await
        .unwrap()
    };
    for (n, uri, fields) in [
        (
            1i64,
            "/admin/claude-code/app-prompt",
            vec![("mode", "app"), ("text", "Dropped."), ("read", "0")],
        ),
        (
            2,
            "/admin/claude-code/app-prompt/shipped",
            vec![("mode", "app"), ("read", "1")],
        ),
        (
            3,
            "/admin/claude-code/app-prompt/restore",
            vec![("mode", "app"), ("version", "1"), ("read", "2")],
        ),
    ] {
        dropped_at_the_hold(&web, &ada_id, &ada, uri, form(&fields)).await;
        assert_eq!(outcome_of(s, &ada_id, ACTION).await, "ok");
        let polled = async {
            while ok().await < n {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), polled)
            .await
            .expect("each write's outcome");
        assert_eq!(
            s.app_prompt_in_use(crate::claude::config::Mode::App)
                .await
                .unwrap()
                .version,
            n,
            "{uri}"
        );
    }
    // **The mode's switch alike.**
    let switch = crate::store::claude_mode::ACTION;
    dropped_at_the_hold(
        &web,
        &ada_id,
        &ada,
        crate::surfaces::app_prompt::SWITCH,
        form(&[("mode", "development"), ("read", "0")]),
    )
    .await;
    assert_eq!(outcome_of(s, &ada_id, switch).await, "ok");
    let polled = async {
        while s.claude_mode_in_use().await.unwrap().version < 1 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), polled)
        .await
        .expect("the switch's outcome");
    let (_, page) = get_page(&web, crate::surfaces::claude_code_pages::PANEL, &ada).await;
    assert!(
        crate::page_words::decoded(&page).contains("Version 3 is in use, saved by ada at "),
        "{page}"
    );
}

/// **A turn whose own message and context fit the service's request line is
/// sent** (#365): the agent's facts are cut to the room the line has as it
/// is encoded, and the turn is not refused for them.
/// Perturbation: take `fit_line` out of the send, and the turn is refused
/// 413.
#[tokio::test]
async fn the_servers_additions_are_fitted_to_the_line_as_encoded() {
    use crate::claude::service::REQUEST_BOUND;
    use crate::claude_conversation_tests::{Turns, rigged};
    use crate::surfaces::claude_context::AGENT_TEXT;

    // A quote is one byte raw and two in the line.
    let message = "\"".repeat(crate::claude::run::MESSAGE_BOUND);
    // The person's own part is a file's path: a control byte is one byte of
    // it, three in the form's post and six in the line, so a post within the
    // body's limit fills the line.
    let path = |bytes: usize| "\u{1}".repeat(bytes);
    let turns = Turns::new();
    // The line of a small turn, which measures what the server adds.
    let Some((measured, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = measured.admin("ada").await;
    let app = measured.surface();
    let (status, _, answer) = say_with(&app, karl.as_str(), &message, &path(1), &session).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    let line = measured
        .claude
        .seen()
        .into_iter()
        .find(|line| line.starts_with('{') && line.contains(r#""send""#))
        .expect("the send's line");
    let sent: serde_json::Value = serde_json::from_str(&line).unwrap();
    let facts = sent["context"]
        .as_array()
        .unwrap()
        .iter()
        .find(|part| part["text"]["name"] == AGENT_TEXT)
        .expect("the agent's facts ride with the turn");
    let facts = serde_json::to_vec(facts).unwrap().len() + 1;
    let without_facts = line.len() + 1 - facts;
    // Without the facts the line has half their size to spare.
    let context = 1 + (REQUEST_BOUND - without_facts - facts / 2) / 6;
    assert!(without_facts + 6 * (context - 1) <= REQUEST_BOUND);
    assert!(without_facts + 6 * (context - 1) + facts > REQUEST_BOUND);

    let Some((rig, karl)) = rigged(&turns).await else {
        return;
    };
    let (_, session) = rig.admin("ada").await;
    let app = rig.surface();
    let (status, _, answer) =
        say_with(&app, karl.as_str(), &message, &path(context), &session).await;
    assert_eq!(
        status,
        StatusCode::SEE_OTHER,
        "the person's parts fit the line, and the turn was refused for the {facts} bytes the \
         server added: {answer}"
    );
}
