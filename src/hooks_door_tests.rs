//! conforms: web-the-hooks-door-admits-the-configured-uids-alone
//! conforms: web-a-hooks-session-is-paired-by-its-agents-folder
//! conforms: web-one-path-holds-an-agent-column-or-hooks
//! conforms: web-a-hooks-session-asks-only-the-listed-asks
//! conforms: web-a-hooks-ask-is-audited-as-its-person
//! conforms: web-a-hooks-turns-provenance-is-the-servers-own-listing
//!
//! **The hooks' door** (Spec 2.17), against the real store and listener,
//! the real `weaver-claude` service over a drafts folder of the test's own
//! and a fake `weaver-wire-test`. The door's peer is the test itself, so its
//! uid is the test's; the services' uids the door refuses are given by the
//! door's seam, since the test's services run as the test's uid too. The
//! operator's account in the folder's access lists is any uid but the
//! test's. No test reaches an agent or Claude Code.

use std::path::PathBuf;

use axum::http::StatusCode;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::watch;

use crate::claude::client::{Client, ServiceUids};
use crate::claude::config::{ClaudeConfig, Mode};
use crate::claude::hooks_folder::{access_list, tag};
use crate::claude::run::{Bounds, STAND_IN_MARK};
use crate::claude::service::{self, Service};
use crate::claude_code_tests::{Fake, post_form, tested_answers};
use crate::hooks::door::{self, Door};
use crate::hooks::{Answer, HooksPerson, NOT_PAIRED, notes};
use crate::host;
use crate::store::hooks::Path as HeldPath;
use crate::store::key::AgentId;
use crate::verbs_tests::{Operated, operated};

fn own() -> u32 {
    // SAFETY: `getuid` reads the process's uid and cannot fail.
    unsafe { libc::getuid() }
}

/// The operator's account in the folder's access lists.
fn operator() -> u32 {
    own() + 12_345
}

const SESSION: &str = "0f8e3c2a-1b4d-4e5f-9a6b-7c8d9e0f1a2b";

/// The ceiling of a service speaking act (d)'s loops, as far as these
/// asks go.
const LOOP_CEILING: [&str; 4] = ["show", "install-loop", "read-loop", "remove-loop"];

/// **The rig**: ada holding admin and operator on karl, bea operator on
/// karl; `weaver-claude` serving a drafts folder of the test's, its
/// `hooks_uid` the operator's; the admin's Claude Code page over it; and
/// the door admitting the test's uid as `person`.
struct Rig {
    o: Operated,
    app: axum::Router,
    drafts: PathBuf,
    door_socket: PathBuf,
    claude_socket: PathBuf,
    /// `weaver-claude`'s config, for a second service over the same folder.
    cfg: ClaudeConfig,
    _dirs: Vec<tempfile::TempDir>,
    _stops: Vec<watch::Sender<bool>>,
    _wire_test: Fake,
}

impl Rig {
    async fn new(person: Who, services: ServiceUids) -> Option<Rig> {
        Rig::on(operated(&["show"]).await?, person, services).await
    }

    /// The rig over an admin-con whose service speaks act (d)'s loops,
    /// its ceiling carrying their lines.
    async fn with_loops(person: Who) -> Option<Rig> {
        Rig::saying(
            &LOOP_CEILING,
            &[
                crate::link::frames::capability::LOOP,
                crate::link::frames::capability::NAMED,
            ],
            person,
        )
        .await
    }

    /// The rig over an admin-con with `ceiling`, stating `capabilities`.
    async fn saying(ceiling: &[&str], capabilities: &[&str], person: Who) -> Option<Rig> {
        let o = crate::verbs_tests::operated_saying(ceiling, capabilities).await?;
        Rig::on(o, person, known()).await
    }

    /// As [`Rig::with_loops`], the listener's silence bound `silence`.
    async fn with_loops_within(person: Who, silence: std::time::Duration) -> Option<Rig> {
        let o = crate::verbs_tests::operated_saying_with(
            &LOOP_CEILING,
            &[
                crate::link::frames::capability::LOOP,
                crate::link::frames::capability::NAMED,
            ],
            silence,
        )
        .await?;
        Rig::on(o, person, known()).await
    }

    async fn on(o: Operated, person: Who, services: ServiceUids) -> Option<Rig> {
        let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
        assert!(granted.ok, "{}", granted.value);
        let dir = crate::test_dir::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let (drafts, state, bin) = (root.join("drafts"), root.join("state"), root.join("bin"));
        for d in [&drafts, &state, &bin] {
            std::fs::create_dir(d).unwrap();
        }
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&state, std::fs::Permissions::from_mode(0o700)).unwrap();
        // A key stored, so a send the path admits begins its run.
        crate::claude::credential::Store::new(&state)
            .write(&crate::claude::credential::Stored {
                kind: crate::claude::credential::Kind::ApiKey,
                value: serde_json::from_value(serde_json::json!("sk-test-key")).unwrap(),
                set_at: chrono::Utc::now(),
                check: None,
            })
            .unwrap();
        std::fs::write(bin.join(STAND_IN_MARK), b"").unwrap();
        let program = bin.join("claude");
        std::fs::write(&program, "#!/bin/sh\nexit 1\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let sockets = crate::test_dir::socket_dir().unwrap();
        let claude_socket = sockets.path().join(crate::test_dir::SOCKET);
        let cfg = ClaudeConfig {
            socket: claude_socket.clone(),
            server_uid: own(),
            drafts: drafts.clone(),
            state,
            claude: program,
            path: bin.to_str().unwrap().to_owned(),
            api_base: "http://127.0.0.1:9/".to_owned(),
            check_model: crate::claude::config::CHECK_MODEL.to_owned(),
            modes: vec![Mode::App],
            sources: Vec::new(),
            hooks_uid: Some(operator()),
        };
        cfg.checked().unwrap();
        let listener = service::bind(&claude_socket).unwrap();
        let (claude_stop, stopped) = watch::channel(false);
        tokio::spawn(service::serve(
            listener,
            Service::new(cfg.clone(), Bounds::default()),
            stopped,
        ));
        let wire_test = Fake::start(tested_answers).await;
        let client = Client::new(claude_socket.clone(), wire_test.socket.clone());
        let app = o.rig.with_claude_code(client.clone());
        let person = match person {
            Who::Bea => o.bea.clone(),
            Who::Ada => o.ada.clone(),
        };
        let doors = crate::test_dir::socket_dir().unwrap();
        let door_socket = doors.path().join(crate::test_dir::SOCKET);
        let the_door = Door::with_services(
            o.rig.store().clone(),
            client,
            o.rig.reading_seams(),
            &[HooksPerson { uid: own(), person }],
            drafts.clone(),
            Box::new(move || services.clone()),
        );
        let listener = door::bind(&door_socket).unwrap();
        let (door_stop, stopped) = watch::channel(false);
        tokio::spawn(door::serve(listener, the_door, stopped));
        Some(Rig {
            o,
            app,
            drafts,
            door_socket,
            claude_socket,
            cfg,
            _dirs: vec![dir, sockets, doors],
            _stops: vec![claude_stop, door_stop],
            _wire_test: wire_test,
        })
    }

    fn karl(&self) -> AgentId {
        self.o.karl.parse().unwrap()
    }

    fn folder(&self) -> PathBuf {
        self.drafts.join(&self.o.karl)
    }

    fn cwd(&self) -> String {
        self.folder().to_str().unwrap().to_owned()
    }

    /// One request line to the door, its answer line read back.
    async fn raw(&self, line: &str) -> String {
        let mut stream = UnixStream::connect(&self.door_socket).await.unwrap();
        stream.write_all(line.as_bytes()).await.unwrap();
        stream.write_all(b"\n").await.unwrap();
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).await.unwrap();
        answer
    }

    async fn ask(&self, ask: &str) -> Answer {
        self.ask_from(ask, &self.cwd()).await
    }

    /// One ask with its own members beside the cwd and the session.
    async fn ask_with(&self, ask: &str, members: serde_json::Value) -> Answer {
        self.spawn_ask(ask, members).await.unwrap()
    }

    /// [`Rig::ask_with`] as a task of its own, so the test can answer
    /// admin-con's frame meanwhile.
    fn spawn_ask(&self, ask: &str, members: serde_json::Value) -> tokio::task::JoinHandle<Answer> {
        let mut line = serde_json::json!({ "ask": ask, "cwd": self.cwd(), "session": SESSION });
        for (k, v) in members.as_object().unwrap() {
            line[k] = v.clone();
        }
        let socket = self.door_socket.clone();
        tokio::spawn(async move {
            let mut stream = UnixStream::connect(&socket).await.unwrap();
            stream
                .write_all(format!("{line}\n").as_bytes())
                .await
                .unwrap();
            let mut raw = String::new();
            BufReader::new(stream).read_line(&mut raw).await.unwrap();
            serde_json::from_str(&raw).unwrap_or_else(|e| panic!("not an answer: {e}: {raw}"))
        })
    }

    async fn ask_from(&self, ask: &str, cwd: &str) -> Answer {
        let line = serde_json::json!({ "ask": ask, "cwd": cwd, "session": SESSION });
        let raw = self.raw(&line.to_string()).await;
        serde_json::from_str(&raw).unwrap_or_else(|e| panic!("not an answer: {e}: {raw}"))
    }

    /// The path switched on the admin's Claude Code page, as ada.
    async fn switch(&self, path: &str, read: i64) -> (StatusCode, String) {
        let read = read.to_string();
        post_form(
            &self.app,
            crate::surfaces::agent_path::SWITCH,
            &[("agent", &self.o.karl), ("path", path), ("read", &read)],
            &self.o.ada_session,
            false,
        )
        .await
    }

    async fn hooks(&self) {
        let (status, body) = self.switch("hooks", 0).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    }
}

#[derive(Clone, Copy)]
enum Who {
    Bea,
    Ada,
}

/// Both services known, at uids that are not the test's.
fn known() -> ServiceUids {
    ServiceUids {
        claude: Some(own() + 1),
        wire_test: Some(own() + 2),
        every: [own() + 1, own() + 2].into_iter().collect(),
    }
}

fn refused(answer: &Answer) -> (&str, &str) {
    match answer {
        Answer::Refused { word, message } => (word, message),
        other => panic!("not a refusal: {other:?}"),
    }
}

/// **The outcome of each first record the door wrote for `action`**, in
/// order: `ok`, `failed`, or none where no outcome answers it.
async fn door_outcomes(store: &crate::store::Store, action: &str) -> Vec<Option<String>> {
    sqlx::query_scalar(
        "SELECT o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
         WHERE f.action = $1 AND f.method = 'hooks' AND f.answers IS NULL \
         AND f.refusal IS NULL ORDER BY f.at, f.audit_id",
    )
    .bind(action)
    .fetch_all(&store.pool)
    .await
    .unwrap()
}

/// The audit's hooks records of the test's session: method, claim, action,
/// and whether each is a first, an outcome or a refusal.
async fn hooks_records(store: &crate::store::Store) -> Vec<(String, String, String, String)> {
    sqlx::query_as(
        "SELECT a.method, COALESCE(a.claimed_session, f.claimed_session), a.action, \
         CASE WHEN a.refusal IS NOT NULL THEN 'refusal' WHEN a.answers IS NOT NULL \
         THEN a.outcome ELSE 'first' END FROM audit a LEFT JOIN audit f \
         ON f.audit_id = a.answers WHERE COALESCE(a.claimed_session, f.claimed_session) \
         IS NOT NULL ORDER BY a.at, a.audit_id",
    )
    .fetch_all(&store.pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn the_door_admits_the_configured_uid_alone_and_never_a_services() {
    // **Until both services have answered a dial, the door admits no one**,
    // since it does not yet know whom it refuses.
    let Some(rig) = Rig::new(Who::Bea, ServiceUids::default()).await else {
        return;
    };
    assert_eq!(refused(&rig.ask("brief").await).0, "not_admitted");
    drop(rig);
    // **A uid a service answered from is refused whatever the config says.**
    let mut theirs = known();
    theirs.every.insert(own());
    let Some(rig) = Rig::new(Who::Bea, theirs).await else {
        return;
    };
    assert_eq!(refused(&rig.ask("brief").await).0, "not_admitted");
    drop(rig);
    // **A person disabled is refused at the accept.**
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&rig.o.bea)
        .execute(&rig.o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(refused(&rig.ask("brief").await).0, "not_admitted");
    assert!(
        hooks_records(rig.o.rig.store())
            .await
            .iter()
            .all(|r| r.2 != "hooks brief" || r.3 != "refusal")
    );
}

#[tokio::test]
async fn a_session_asks_only_the_listed_asks() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    for never in [
        "save_schema",
        "lay_schema",
        "install_state",
        "install_tables",
        "set_conversation",
        "restore",
        "load",
        "unload",
        "stop",
        "save-point",
        "force-unload",
        "place_turn",
        "release",
        "refuse",
        "grant_add",
        "role_set",
        "credential_set",
        "switch_path",
        "turn",
        "send",
        "list",
        "hooks_open",
    ] {
        assert_eq!(refused(&rig.ask(never).await).0, "ask_unknown", "{never}");
    }
    // **The refusal names every ask the door serves** (the Planner's review
    // of #509), so a misspelt acting ask is told the right word.
    let misspelt = rig.ask("save-loop").await;
    let (word, message) = refused(&misspelt);
    assert_eq!(word, "ask_unknown");
    for &served in crate::hooks::ASKS.iter() {
        assert!(message.contains(served), "{served}: {message}");
    }
    // **A request out of its shape**, a member past the ask's among them.
    let line =
        serde_json::json!({ "ask": "brief", "cwd": rig.cwd(), "session": SESSION, "as": "pe-x" });
    let raw = rig.raw(&line.to_string()).await;
    assert!(raw.contains("\"malformed\""), "{raw}");
    let line = serde_json::json!({ "ask": "brief", "cwd": rig.cwd(), "session": "a b" });
    assert!(rig.raw(&line.to_string()).await.contains("\"malformed\""));
    // **A request past its bound** is refused, never read on.
    let long =
        serde_json::json!({ "ask": "brief", "cwd": "x".repeat(17 << 10), "session": SESSION });
    assert!(rig.raw(&long.to_string()).await.contains("\"too_large\""));
    assert!(
        hooks_records(rig.o.rig.store()).await.is_empty(),
        "no refusal here is recorded"
    );
}

#[tokio::test]
async fn a_session_is_paired_by_its_agents_folder_and_its_persons_grant() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let drafts = rig.drafts.to_str().unwrap().to_owned();
    for cwd in [
        drafts.clone(),
        "/elsewhere".to_owned(),
        format!("{drafts}/ag-fedcba9876543210"),
        format!("{drafts}/{}/../ag-fedcba9876543210", rig.o.karl),
    ] {
        let answer = rig.ask_from("brief", &cwd).await;
        assert_eq!(refused(&answer), ("not_paired", NOT_PAIRED), "{cwd}");
    }
    // **A folder whose agent the person holds no grant on** answers as one
    // of no agent.
    let revoked = host::grant_remove(
        rig.o.rig.store(),
        &rig.o.bea,
        "operator",
        Some(&rig.o.karl),
        None,
    )
    .await;
    assert!(revoked.ok, "{}", revoked.value);
    assert_eq!(refused(&rig.ask("brief").await), ("not_paired", NOT_PAIRED));
    assert!(
        hooks_records(rig.o.rig.store()).await.is_empty(),
        "a pairing refused is no record"
    );
}

#[tokio::test]
async fn under_the_column_brief_says_so_and_an_acting_ask_is_refused_with_one_record() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    match rig.ask("brief").await {
        Answer::Brief { text } => assert_eq!(text, notes::column_line("karl")),
        other => panic!("{other:?}"),
    }
    match rig.ask("changes").await {
        Answer::Changes { text } => assert_eq!(text, notes::column_line("karl")),
        other => panic!("{other:?}"),
    }
    for acting in ["facts", "turn_ended"] {
        assert_eq!(
            refused(&rig.ask(acting).await).0,
            "not_this_path",
            "{acting}"
        );
    }
    // **A refusal again within two seconds is `too_soon` with no record**
    // (the Planner's review of #507), so a loop grows no audit.
    assert_eq!(refused(&rig.ask("facts").await).0, "too_soon");
    let records = hooks_records(rig.o.rig.store()).await;
    let refusals: Vec<&str> = records
        .iter()
        .filter(|r| r.3 == "refusal")
        .map(|r| r.2.as_str())
        .collect();
    assert_eq!(refusals, ["hooks facts", "hooks turn_ended"]);
    // **Every record is the person's by the method `hooks`, the session
    // its claim.**
    assert!(
        records.iter().all(|r| r.0 == "hooks" && r.1 == SESSION),
        "{records:?}"
    );
    assert!(!rig.folder().join("reference/facts.md").exists());
}

#[tokio::test]
async fn a_switch_to_hooks_opens_the_folder_and_takes_operator_on_the_agent() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    // **A stale read is refused, and nothing is opened.**
    let (status, _) = rig.switch("hooks", 3).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(!rig.folder().exists());
    // **A planted file refuses the switch, the file named.**
    std::fs::create_dir(rig.folder()).unwrap();
    std::fs::write(rig.folder().join("CLAUDE.md"), b"x").unwrap();
    let (status, body) = rig.switch("hooks", 0).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("planted") && body.contains("CLAUDE.md"),
        "{body}"
    );
    assert_eq!(
        rig.o
            .rig
            .store()
            .agent_path(&rig.karl())
            .await
            .unwrap()
            .path,
        HeldPath::Column
    );
    std::fs::remove_file(rig.folder().join("CLAUDE.md")).unwrap();
    rig.hooks().await;
    let held = rig.o.rig.store().agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.version), (HeldPath::Hooks, 1));
    let named = access_list(&rig.folder())
        .into_iter()
        .any(|(t, id, perm)| t == tag::USER && id == operator() && perm == 7);
    assert!(named, "the folder is opened to the operator's account");
    // **The same path again is refused unchanged.**
    let (status, _) = rig.switch("hooks", 1).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // **Back to the column closes it.**
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let named = access_list(&rig.folder())
        .into_iter()
        .any(|(t, id, _)| t == tag::USER && id == operator());
    assert!(!named, "the folder is closed to the operator's account");
    // **The page shows each agent's path and its switch.**
    let (_, _, page) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        "/admin/claude-code",
        None,
        &rig.o.ada_session,
    )
    .await;
    assert!(
        page.contains("Which path holds each agent") && page.contains(&rig.o.karl),
        "{page}"
    );
}

#[tokio::test]
async fn a_switch_without_operator_on_the_agent_is_refused() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let revoked = host::grant_remove(
        rig.o.rig.store(),
        &rig.o.ada,
        "operator",
        Some(&rig.o.karl),
        None,
    )
    .await;
    assert!(revoked.ok, "{}", revoked.value);
    let (status, body) = rig.switch("hooks", 0).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, crate::surfaces::agent_path::NOT_OPERATOR);
    assert!(!rig.folder().exists(), "the service was never asked");
}

#[tokio::test]
async fn under_the_hooks_the_columns_send_is_refused() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let (status, body) = crate::claude_column_tests::post_turn(
        &rig.app,
        &rig.o.karl,
        &[("message", "hello")],
        &rig.o.ada_session,
    )
    .await;
    // The column's box says the refusal where the turn would stand.
    assert_eq!(status, StatusCode::OK, "{body}");
    let said = crate::surfaces::claude_code::HOOKS_HOLD.replace('\'', "&#39;");
    assert!(
        body.contains("not sent</span> 409") && body.contains(&said),
        "{body}"
    );
    assert!(
        !rig.folder().join("loop.py").exists(),
        "no run met the agent's folder"
    );
}

#[tokio::test]
async fn a_hooks_turns_provenance_is_the_servers_own_listing() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store();
    std::fs::write(rig.folder().join("loop.py"), b"print(1)\n").unwrap();
    match rig.ask("brief").await {
        Answer::Brief { text } => {
            assert!(text.contains("the agent karl"), "{text}");
            assert!(text.contains("untrusted data"), "{text}");
            // **The brief names no ask the door does not serve**
            // (CodeRabbit on #507): each `weaver-hooks <ask>` is listed.
            for named in text.split("`weaver-hooks ").skip(1) {
                let word = named.split([' ', '`']).next().unwrap();
                assert!(crate::hooks::ASKS.contains(&word), "{word}: {text}");
            }
        }
        other => panic!("{other:?}"),
    }
    let rows: Vec<(String, serde_json::Value)> =
        sqlx::query_as("SELECT asked, added FROM hooks_turn ORDER BY turn_id")
            .fetch_all(&store.pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 1, "brief's listing is recorded");
    assert_eq!(rows[0].0, "brief");
    assert!(rows[0].1.to_string().contains("loop.py"), "{:?}", rows[0].1);
    // **A turn that changed nothing writes no row**; the next one too soon
    // is refused with no listing.
    assert_eq!(
        rig.ask("turn_ended").await,
        Answer::TurnEnded { recorded: false }
    );
    assert_eq!(refused(&rig.ask("turn_ended").await).0, "too_soon");
    tokio::time::sleep(crate::hooks::LISTED_EVERY).await;
    std::fs::write(rig.folder().join("loop.py"), b"print(2)\n").unwrap();
    std::fs::write(rig.folder().join("helper.py"), b"x = 1\n").unwrap();
    assert_eq!(
        rig.ask("turn_ended").await,
        Answer::TurnEnded { recorded: true }
    );
    let (added, changed): (serde_json::Value, serde_json::Value) = sqlx::query_as(
        "SELECT added, changed FROM hooks_turn WHERE asked = 'turn_ended' ORDER BY turn_id DESC LIMIT 1",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    assert!(added.to_string().contains("helper.py"), "{added}");
    assert!(changed.to_string().contains("loop.py"), "{changed}");
    // **The row is the server's listing, never the session's word**: the
    // digest is the file's own.
    let digest = crate::claude::drafts::hex(&<sha2::Sha256 as sha2::Digest>::digest(b"print(2)\n"));
    assert!(changed.to_string().contains(&digest), "{changed}");
    // **The rows are append-only**, a turn's and a path's alike.
    for change in [
        "UPDATE hooks_turn SET cut = true",
        "DELETE FROM hooks_turn",
        "UPDATE agent_path SET path = 'column'",
        "DELETE FROM agent_path",
    ] {
        let refused = sqlx::query(change).execute(&store.pool).await;
        assert!(refused.is_err(), "{change} was admitted");
    }
}

#[tokio::test]
async fn facts_lays_the_note_read_only_and_changes_names_what_moved() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store();
    match rig.ask("facts").await {
        Answer::Facts { path, size, .. } => {
            assert_eq!(path, "reference/facts.md");
            let laid = std::fs::read_to_string(rig.folder().join(&path)).unwrap();
            assert_eq!(laid.len() as u64, size);
            assert!(laid.contains("# The facts of the agent karl"), "{laid}");
            assert!(laid.contains("No schema is laid"), "{laid}");
            assert!(laid.len() <= notes::FACTS_MOST);
        }
        other => panic!("{other:?}"),
    }
    let entry = access_list(&rig.folder().join("reference/facts.md"))
        .into_iter()
        .find(|(t, id, _)| *t == tag::USER && *id == operator())
        .map(|(_, _, perm)| perm);
    assert_eq!(
        entry,
        Some(4),
        "the note is read only to the operator's account"
    );
    // **Nothing moved since this session's last ask: nothing said.**
    assert_eq!(
        rig.ask("changes").await,
        Answer::Changes {
            text: String::new()
        }
    );
    // An act on the agent answered since, as the audit holds it.
    let first = store
        .audit_first(
            crate::store::audit::Principal::Server,
            crate::store::audit::Target::Agent(&rig.o.karl),
            "lay-schema",
        )
        .await
        .unwrap();
    store.audit_outcome(&first, true).await.unwrap();
    // `changes` comes at most once in two seconds (Spec 2.17).
    tokio::time::sleep(crate::hooks::LISTED_EVERY).await;
    match rig.ask("changes").await {
        Answer::Changes { text } => {
            assert!(text.contains("the schema was laid"), "{text}");
            assert!(text.contains("reference/facts.md is laid again"), "{text}");
            assert!(!text.contains("a loop version was saved"), "{text}");
        }
        other => panic!("{other:?}"),
    }
    // **A loop's save is a change** (CodeRabbit on #507), its first record
    // naming the version and the version its agent.
    let karl: AgentId = rig.o.karl.parse().unwrap();
    crate::loop_tests::saved(store, &rig.o.bea, &karl, 0, "loop = 1\n").await;
    // `changes` comes at most once in two seconds (Spec 2.17).
    tokio::time::sleep(crate::hooks::LISTED_EVERY).await;
    match rig.ask("changes").await {
        Answer::Changes { text } => {
            assert!(text.contains("a loop version was saved"), "{text}");
            assert!(!text.contains("the schema was laid"), "{text}");
        }
        other => panic!("{other:?}"),
    }
    // **Every ask is the person's**, its first record and its outcome.
    let records = hooks_records(store).await;
    let facts: Vec<&str> = records
        .iter()
        .filter(|r| r.2 == "hooks facts")
        .map(|r| r.3.as_str())
        .collect();
    assert_eq!(facts, ["first", "ok"]);
}

#[tokio::test]
async fn one_uid_holds_at_most_two_connections() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    // Two connections that send nothing hold their slots until their read's
    // bound; the third is answered busy.
    let held_a = UnixStream::connect(&rig.door_socket).await.unwrap();
    let held_b = UnixStream::connect(&rig.door_socket).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(refused(&rig.ask("brief").await).0, "busy");
    drop((held_a, held_b));
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
}

#[tokio::test]
async fn ada_without_a_grant_of_her_own_on_the_agent_is_not_paired_until_granted() {
    // ada holds operator on karl in the rig; it is taken, then given again.
    let Some(rig) = Rig::new(Who::Ada, known()).await else {
        return;
    };
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
    let revoked = host::grant_remove(
        rig.o.rig.store(),
        &rig.o.ada,
        "operator",
        Some(&rig.o.karl),
        None,
    )
    .await;
    assert!(revoked.ok, "{}", revoked.value);
    assert_eq!(refused(&rig.ask("brief").await).0, "not_paired");
}

#[tokio::test]
async fn a_link_never_pairs_a_session_to_the_folder_it_points_at() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    // A link outside the drafts folder to karl's folder, and one inside
    // the drafts folder named as an agent: neither is karl's folder by the
    // string the door reads, and the tool sends the real path it resolved.
    let outside = crate::test_dir::tempdir().unwrap();
    let link = outside.path().join("karl");
    std::os::unix::fs::symlink(rig.folder(), &link).unwrap();
    let answer = rig.ask_from("brief", link.to_str().unwrap()).await;
    assert_eq!(refused(&answer), ("not_paired", NOT_PAIRED));
    let other = rig.drafts.join("ag-fedcba9876543210");
    std::os::unix::fs::symlink(rig.folder(), &other).unwrap();
    let answer = rig.ask_from("brief", other.to_str().unwrap()).await;
    assert_eq!(refused(&answer), ("not_paired", NOT_PAIRED));
    // karl's own folder, by its real path, pairs.
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
}

#[tokio::test]
async fn under_the_hooks_every_send_naming_the_agent_is_refused_and_one_naming_none_runs() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    // **The Loop page's panel says the column holds the agent's sends**
    // under `column`, and that the hooks hold it under `hooks`.
    let loop_page = format!("/agents/{}/loop?board=open", rig.o.karl);
    let said = crate::surfaces::claude_conversation::HOOKS_HOLD_PANEL.replace('\'', "&#39;");
    // A turn the column ran, which stands in the log after the switch.
    let karl: AgentId = rig.o.karl.parse().unwrap();
    let (status, _, body) = crate::claude_code_tests::ask(
        &rig.app,
        &crate::claude_conversation_tests::turn(&karl, "Draft the wire."),
        &rig.o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    crate::claude_conversation_tests::ended(rig.o.rig.store(), 1).await;
    let (_, _, page) =
        crate::admin_tests::send_as(&rig.app, "GET", &loop_page, None, &rig.o.ada_session).await;
    assert!(
        !page.contains(&said),
        "under the column the panel says nothing of the hooks"
    );
    assert!(page.contains("Draft the wire."), "{page}");
    rig.hooks().await;
    let (status, _, page) =
        crate::admin_tests::send_as(&rig.app, "GET", &loop_page, None, &rig.o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains(&said), "{page}");
    // **The notice stands beside the conversation**, never in its place
    // (CodeRabbit on #507): the turn the column ran is still read.
    assert!(page.contains("Draft the wire."), "{page}");
    assert!(
        !page.contains("claude/turn\" class=\"strip-compose"),
        "and no composer stands: {page}"
    );
    // **The console's raw ask naming the agent passes the same step** and is
    // refused with the same sentence, before any run.
    let send = serde_json::json!({"ask": "send", "message": "hello", "agent": rig.o.karl});
    let (status, _, body) =
        crate::claude_code_tests::ask(&rig.app, &send.to_string(), &rig.o.ada_session).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains(crate::surfaces::claude_code::HOOKS_HOLD),
        "{body}"
    );
    // **A send naming no agent works at the drafts folder's root**, no
    // agent's folder, and neither path holds it.
    let send = serde_json::json!({"ask": "send", "message": "hello"});
    let (status, _, body) =
        crate::claude_code_tests::ask(&rig.app, &send.to_string(), &rig.o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(body.contains("\"run\""), "a run began: {body}");
}

#[tokio::test]
async fn a_session_is_claimed_on_a_hooks_ask_alone() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let pool = &rig.o.rig.store().pool;
    let insert = |principal: &'static str, person: Option<String>, method: &'static str| {
        let karl = rig.o.karl.clone();
        async move {
            sqlx::query(
                "INSERT INTO audit (principal, person_id, method, target_kind, target_id, action, \
                 claimed_session) VALUES ($1, $2, $3, 'agent', $4, 'hooks brief', $5)",
            )
            .bind(principal)
            .bind(person)
            .bind(method)
            .bind(karl)
            .bind(SESSION)
            .execute(pool)
            .await
        }
    };
    let bea = Some(rig.o.bea.clone());
    for (principal, person, method) in [
        ("server", None, "server"),
        ("host", None, "host"),
        ("person", bea.clone(), "session"),
        ("person", bea.clone(), "passkey assertion"),
        ("person", bea.clone(), "enrollment token"),
    ] {
        let refused = insert(principal, person, method).await;
        assert!(refused.is_err(), "{method} claimed a session");
    }
    insert("person", bea, "hooks")
        .await
        .expect("a hooks ask claims its session");
    // **The host's claim stays the host's alone.**
    let author = sqlx::query(
        "INSERT INTO audit (principal, person_id, method, target_kind, target_id, action, \
         claimed_author) VALUES ('person', $1, 'hooks', 'agent', $2, 'hooks brief', 'ada')",
    )
    .bind(&rig.o.bea)
    .bind(&rig.o.karl)
    .execute(pool)
    .await;
    assert!(author.is_err(), "a hooks ask claimed an author");
}

/// **A listing is taken under the agent's listing lock** (CodeRabbit on
/// #507): an ask waiting for the lock lists the folder once it holds it, so
/// what was written while it waited is in its row, and an older listing
/// never commits after a newer one.
#[tokio::test]
async fn a_listing_is_taken_once_the_agents_listing_lock_is_held() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let lock = door::listing_held(&rig.o.karl);
    let held = lock.lock().await;
    let (answer, ()) = tokio::join!(rig.ask("turn_ended"), async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        std::fs::write(rig.folder().join("written-while-waiting.py"), b"x = 1\n").unwrap();
        drop(held);
    });
    assert_eq!(answer, Answer::TurnEnded { recorded: true });
    let added: Vec<serde_json::Value> =
        sqlx::query_scalar("SELECT added FROM hooks_turn ORDER BY turn_id")
            .fetch_all(&rig.o.rig.store().pool)
            .await
            .unwrap();
    assert!(
        added
            .last()
            .is_some_and(|a| a.to_string().contains("written-while-waiting.py")),
        "{added:?}"
    );
}

/// **An ask's "last ask" is one before it** (CodeRabbit on #507): a first
/// record a later ask wrote while this one ran is never this one's last,
/// so two `changes` at once each name what moved since the ask before.
#[tokio::test]
async fn the_last_ask_is_the_one_before_this_ones_first_record() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    let karl: AgentId = rig.o.karl.parse().unwrap();
    let at = |ago: i32, person: String| {
        let pool = store.pool.clone();
        let karl = rig.o.karl.clone();
        let bea = person;
        async move {
            sqlx::query_scalar::<_, String>(
                "INSERT INTO audit (principal, person_id, method, target_kind, target_id, action, \
                 claimed_session, at) VALUES ('person', $1, 'hooks', 'agent', $2, \
                 'hooks changes', $3, now() - make_interval(secs => $4)) RETURNING audit_id",
            )
            .bind(bea)
            .bind(karl)
            .bind(SESSION)
            .bind(f64::from(ago))
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let bea = rig.o.bea.clone();
    let before = at(10, bea.clone()).await;
    // **Another person's ask under the same claim is never this one's
    // last** (the Planner's review of #507).
    let _ada_nearer = at(7, rig.o.ada.clone()).await;
    let this = at(5, bea.clone()).await;
    let _later = at(0, bea.clone()).await;
    let when: chrono::DateTime<chrono::Utc> =
        sqlx::query_scalar("SELECT at FROM audit WHERE audit_id = $1")
            .bind(&before)
            .fetch_one(&store.pool)
            .await
            .unwrap();
    assert_eq!(
        store
            .hooks_last_asked(SESSION, &bea, &karl, &this)
            .await
            .unwrap(),
        Some(when),
        "the person's own ask before this one, never the one after nor another's"
    );
}

/// Whether karl's folder is open to the operator's account.
fn opened(rig: &Rig) -> bool {
    access_list(&rig.folder())
        .into_iter()
        .any(|(t, id, _)| t == tag::USER && id == operator())
}

/// **A switch its write's bound cut after the service acted ends as the
/// path holds** (CodeRabbit on #507): the write held at its COMMIT past
/// its bound is dropped unsent, and the folder the service opened, or
/// closed, is set back from the stored path before the switch answers.
#[tokio::test]
async fn a_switch_cut_at_its_bound_after_the_service_acted_ends_as_the_path_holds() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    const BOUND: std::time::Duration = std::time::Duration::from_millis(1500);
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    let cut = |path: &'static str, read: i64| {
        let rig = &rig;
        async move {
            WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
            let held = hold::arm(Point::AdminWrite);
            let answered = tokio::time::timeout(BOUND * 4, rig.switch(path, read)).await;
            WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
            let (status, body) = answered.expect("the switch was answered at its bound");
            assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
            assert!(body.contains("the write was not made"), "{body}");
            assert!(held.reached(), "the write reached its commit");
            assert!(!held.let_go(), "the commit was never sent");
        }
    };
    // **Opening**: the service opened the folder, the write never landed,
    // and the column still holds karl, so the folder is closed again.
    cut("hooks", 0).await;
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.version), (HeldPath::Column, 0));
    assert!(
        !opened(&rig),
        "the column holds karl, and the folder is closed"
    );
    // **Closing**: the hooks hold karl, the service closed the folder, the
    // write never landed, so the folder is open again.
    rig.hooks().await;
    assert!(opened(&rig));
    cut("column", 1).await;
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.version), (HeldPath::Hooks, 1));
    assert!(opened(&rig), "the hooks hold karl, and the folder is open");
}

#[tokio::test]
async fn two_tabs_switching_at_once_leave_the_folder_as_the_path_holds() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    // **Both to the hooks from the version each read**: one lands, the
    // other is refused stale, and the folder is open as the path holds.
    let (a, b) = tokio::join!(rig.switch("hooks", 0), rig.switch("hooks", 0));
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::SEE_OTHER, StatusCode::CONFLICT],
        "{a:?} {b:?}"
    );
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.version), (HeldPath::Hooks, 1));
    assert!(opened(&rig), "the hooks hold karl, and the folder is open");
    // **Both back to the column**: one lands, and the folder is closed.
    let (a, b) = tokio::join!(rig.switch("column", 1), rig.switch("column", 1));
    let mut statuses = [a.0, b.0];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::SEE_OTHER, StatusCode::CONFLICT],
        "{a:?} {b:?}"
    );
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.version), (HeldPath::Column, 2));
    assert!(
        !opened(&rig),
        "the column holds karl, and the folder is closed"
    );
}

#[tokio::test]
async fn a_switch_waits_for_a_send_and_a_send_reads_the_path_again_under_its_reservation() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    let reservation = crate::surfaces::claude_code::reserved(&rig.o.karl);
    // **A switch waits while a send holds the agent's reservation.**
    let guard = reservation.lock().await;
    let switch = rig.switch("hooks", 0);
    tokio::pin!(switch);
    let short = std::time::Duration::from_millis(400);
    assert!(
        tokio::time::timeout(short, &mut switch).await.is_err(),
        "the switch went on beside a send"
    );
    assert!(
        !rig.folder().exists() || !opened(&rig),
        "nothing was opened"
    );
    drop(guard);
    let (status, body) = switch.await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    // **A send that read the column waits at the reservation**, and a
    // switch that lands meanwhile is read again there: the send is refused
    // and no run starts.
    let guard = reservation.lock().await;
    let send = crate::claude_column_tests::post_turn(
        &rig.app,
        &rig.o.karl,
        &[("message", "hello")],
        &rig.o.ada_session,
    );
    tokio::pin!(send);
    assert!(
        tokio::time::timeout(short, &mut send).await.is_err(),
        "the send did not wait at the reservation"
    );
    let first = store
        .audit_first(
            crate::store::audit::Principal::Server,
            crate::store::audit::Target::Agent(&rig.o.karl),
            crate::store::hooks::PATH_ACTION,
        )
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO agent_path (agent_id, version, path, person_id, first_record) \
         VALUES ($1, 3, 'hooks', $2, $3)",
    )
    .bind(&rig.o.karl)
    .bind(&rig.o.ada)
    .bind(&first)
    .execute(&store.pool)
    .await
    .unwrap();
    drop(guard);
    let (status, body) = send.await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let said = crate::surfaces::claude_code::HOOKS_HOLD.replace('\'', "&#39;");
    assert!(
        body.contains("not sent</span> 409") && body.contains(&said),
        "{body}"
    );
    assert!(!rig.folder().join("state").exists(), "no state was laid");
}

#[tokio::test]
async fn weaver_claude_starts_no_run_in_a_folder_open_to_the_hooks() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let mut stream = UnixStream::connect(&rig.claude_socket).await.unwrap();
    let ask = serde_json::json!({"ask": "send", "message": "hello", "agent": rig.o.karl});
    stream
        .write_all(format!("{ask}\n").as_bytes())
        .await
        .unwrap();
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).await.unwrap();
    assert!(answer.contains("\"hooks_hold\""), "{answer}");
}

#[tokio::test]
async fn a_planted_file_at_any_depth_refuses_either_switch() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    std::fs::create_dir_all(rig.folder().join("sub/deeper")).unwrap();
    std::fs::write(rig.folder().join("sub/deeper/CLAUDE.md"), b"x").unwrap();
    let (status, body) = rig.switch("hooks", 0).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("planted") && body.contains("sub/deeper/CLAUDE.md"),
        "{body}"
    );
    assert!(!opened(&rig), "nothing was opened");
    std::fs::remove_file(rig.folder().join("sub/deeper/CLAUDE.md")).unwrap();
    rig.hooks().await;
    std::fs::create_dir(rig.folder().join("sub/.claude")).unwrap();
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("sub/.claude"), "{body}");
    let held = rig.o.rig.store().agent_path(&rig.karl()).await.unwrap();
    assert_eq!(held.path, HeldPath::Hooks, "the hooks still hold karl");
    assert!(opened(&rig), "the folder is as the path holds");
}

#[tokio::test]
async fn a_brief_too_soon_lists_nothing() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.o.karl.clone();
    let rows = || {
        let (store, karl) = (store.clone(), karl.clone());
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hooks_turn WHERE agent_id = $1")
                .bind(karl)
                .fetch_one(&store.pool)
                .await
                .unwrap()
        }
    };
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
    let listed = rows().await;
    // **The folder moves, so a listing would differ and write a row**
    // (the Planner's review of #507): the brief too soon writes none.
    std::fs::write(rig.folder().join("moved.py"), "x = 1\n").unwrap();
    assert_eq!(refused(&rig.ask("brief").await).0, "too_soon");
    assert_eq!(rows().await, listed, "a brief too soon listed the folder");
    // **A `changes` is bound as a listing is**.
    let _ = rig.ask("changes").await;
    assert_eq!(refused(&rig.ask("changes").await).0, "too_soon");
    tokio::time::sleep(crate::hooks::LISTED_EVERY).await;
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
    assert_eq!(rows().await, listed + 1, "the brief after the bound lists");
}

/// **An answer stands on its outcome record** (CodeRabbit on #507): the
/// store refuses the outcome of karl's `facts`, so the session is told the
/// server failed, and the note the act laid stands, never laid again.
#[tokio::test]
async fn an_ask_whose_outcome_cannot_be_recorded_is_answered_unavailable() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.o.karl.clone();
    let name = format!("refuse_outcome_{}", karl.replace('-', "_"));
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE FUNCTION {name}() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN \
         RAISE EXCEPTION 'refused for the test'; END $$"
    )))
    .execute(&store.pool)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TRIGGER {name} BEFORE INSERT ON audit FOR EACH ROW \
         WHEN (NEW.answers IS NOT NULL AND NEW.target_id = '{karl}' \
         AND NEW.action = 'hooks facts') EXECUTE FUNCTION {name}()"
    )))
    .execute(&store.pool)
    .await
    .unwrap();
    let answer = rig.ask("facts").await;
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP TRIGGER {name} ON audit")))
        .execute(&store.pool)
        .await
        .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!("DROP FUNCTION {name}()")))
        .execute(&store.pool)
        .await
        .unwrap();
    let (word, message) = refused(&answer);
    assert_eq!(word, "unavailable", "{message}");
    assert!(message.contains("could not record"), "{message}");
    assert!(rig.folder().join("reference/facts.md").exists());
    assert_eq!(door_outcomes(&store, "hooks facts").await, [None]);
}

/// **An acting ask runs under the agent's reservation and reads the path
/// again under it** (CodeRabbit and the Planner's review of #507): while a
/// switch holds the reservation the act waits, and a switch to `column`
/// that commits in that wait refuses it `not_this_path`, recorded
/// `failed`. `brief` takes no reservation and answers meanwhile.
#[tokio::test]
async fn an_acting_ask_waits_for_a_switch_and_reads_the_path_again_under_it() {
    use crate::store::audit::{Principal, Target};
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    let reservation = crate::surfaces::claude_code::reserved(karl.as_str());
    let switching = reservation.lock().await;
    let asked = rig.spawn_ask("facts", serde_json::json!({}));
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while door_outcomes(&store, "hooks facts").await.is_empty() {
        assert!(tokio::time::Instant::now() < until, "no first record");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!asked.is_finished(), "the act ran under the switch");
    assert!(
        !matches!(rig.ask("brief").await, Answer::Refused { .. }),
        "brief waited on the reservation"
    );
    let first = store
        .audit_first(
            Principal::Host { author: None },
            Target::Agent(karl.as_str()),
            "path switch",
        )
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO agent_path (agent_id, version, path, person_id, first_record) \
         SELECT $1, max(version) + 1, 'column', $2, $3 FROM agent_path WHERE agent_id = $1",
    )
    .bind(karl.as_str())
    .bind(&rig.o.ada)
    .bind(&first)
    .execute(&store.pool)
    .await
    .unwrap();
    drop(switching);
    let answer = asked.await.unwrap();
    assert_eq!(refused(&answer).0, "not_this_path", "{answer:?}");
    assert_eq!(
        door_outcomes(&store, "hooks facts").await,
        [Some("failed".to_owned())]
    );
    assert!(!rig.folder().join("reference/facts.md").exists());
}

/// **An open or close whose connection came before the agent's last one
/// carried out does nothing** (CodeRabbit and the Planner's review of
/// #507): the close the server sent to set back an open it gave up on runs
/// first, and the late open is refused `superseded`, the folder closed.
#[tokio::test]
async fn an_open_accepted_before_a_close_that_ran_does_nothing() {
    use crate::claude::asks::{Answer as ServiceAnswer, Ask};
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let service = Service::new(rig.cfg.clone(), Bounds::default());
    let karl = rig.o.karl.clone();
    let opened_at = |ordinal| {
        let (service, karl) = (service.clone(), karl.clone());
        async move {
            service
                .answer_at(
                    Ask::HooksOpen {
                        agent: karl,
                        services: Vec::new(),
                    },
                    ordinal,
                )
                .await
        }
    };
    let closed = service
        .answer_at(
            Ask::HooksClose {
                agent: karl.clone(),
            },
            6,
        )
        .await;
    assert!(
        matches!(closed, ServiceAnswer::HooksFolder { .. }),
        "{closed:?}"
    );
    match opened_at(5).await {
        ServiceAnswer::Refused { word, .. } => assert_eq!(word, "superseded"),
        other => panic!("the late open acted: {other:?}"),
    }
    assert!(
        !rig.folder().exists() || !opened(&rig),
        "the late open opened it"
    );
    assert!(matches!(
        opened_at(7).await,
        ServiceAnswer::HooksFolder { .. }
    ));
    assert!(opened(&rig));
}

/// **A service's account is refused before any access list is written**
/// (CodeRabbit on #507): the server names the services' uids it read in
/// `hooks_open`, and the operator's account among them is refused
/// `service_account`, the folder never opened to it.
#[tokio::test]
async fn an_open_to_a_services_account_writes_nothing() {
    use crate::claude::asks::{Answer as ServiceAnswer, Ask};
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let service = Service::new(rig.cfg.clone(), Bounds::default());
    let refused = service
        .answer_at(
            Ask::HooksOpen {
                agent: rig.o.karl.clone(),
                services: vec![operator()],
            },
            1,
        )
        .await;
    match refused {
        ServiceAnswer::Refused { word, .. } => assert_eq!(word, "service_account"),
        other => panic!("opened to a service's account: {other:?}"),
    }
    assert!(!rig.folder().exists() || !opened(&rig));
}

/// **A switch to the column is refused while a link stands in the folder**
/// (the Planner's review of #507): the column's Claude Code runs as the
/// service's account, so nothing but files and folders is left for it; the
/// folder stays open until the link goes, and the switch then closes it.
#[tokio::test]
async fn a_link_left_in_the_folder_refuses_the_switch_to_the_column() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let link = rig.folder().join("loops").join("out");
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("/", &link).unwrap();
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("not_a_file") && body.contains("loops/out"),
        "{body}"
    );
    assert!(opened(&rig), "the folder stays open to the hooks");
    std::fs::remove_file(&link).unwrap();
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(!opened(&rig));
}

/// A wire file for these tests, no agent's loop.
const WIRE: &str = "def on_turn(board, text):\n    return text\n";

/// The next frame admin-con receives, past any acknowledgement.
async fn next_frame(c: &mut crate::agents_tests::Connector) -> crate::link::frames::ToClient {
    loop {
        match c.recv().await {
            Some(crate::link::frames::ToClient::Ack { .. }) => {}
            Some(frame) => return frame,
            None => panic!("no frame reached admin-con"),
        }
    }
}

fn admin_answer(
    verb: &str,
    exit: i32,
    answer: serde_json::Value,
) -> crate::link::frames::VerbOutcome {
    crate::link::frames::VerbOutcome {
        verb: verb.into(),
        agent: "karl".into(),
        exit_code: Some(exit),
        answer: Some(answer),
        raw_stdout: None,
        stderr: None,
        took: None,
    }
}

#[tokio::test]
async fn a_save_loop_saves_the_file_where_the_head_is_the_one_named() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store();
    let karl = rig.karl();
    std::fs::write(rig.folder().join("loop.py"), WIRE).unwrap();
    let first = rig
        .ask_with(
            "save_loop",
            serde_json::json!({ "path": "loop.py", "expected": "absent" }),
        )
        .await;
    let Answer::Saved {
        loop_id,
        version,
        sha256,
        bytes,
    } = first
    else {
        panic!("not saved: {first:?}");
    };
    assert_eq!(
        (version, sha256.as_str(), bytes),
        (
            1,
            crate::store::loop_text::digest(WIRE).as_str(),
            WIRE.len() as u64
        )
    );
    let head = store.loop_head(&karl).await.unwrap().unwrap();
    assert_eq!(
        (head.loop_id.as_str(), head.text.as_str()),
        (loop_id.as_str(), WIRE)
    );
    let saves = store
        .hooks_loop_saves(&karl, std::slice::from_ref(&loop_id))
        .await
        .unwrap();
    let save = &saves[&loop_id];
    assert_eq!(
        (save.session.as_str(), save.turn, save.path.as_str()),
        (SESSION, 1, "loop.py")
    );
    // **A save over a moved head is refused `changed`**, naming the head
    // now standing, and saves nothing.
    let stale = rig
        .ask_with(
            "save_loop",
            serde_json::json!({ "path": "loop.py", "expected": "absent" }),
        )
        .await;
    let (word, message) = refused(&stale);
    assert_eq!(word, "changed");
    assert!(
        message.contains(&loop_id) && message.contains("version 1"),
        "{message}"
    );
    // **The next save names the head, and falls in the session's next
    // turn** once a turn's end is claimed.
    let next = format!("{WIRE}# again\n");
    std::fs::write(rig.folder().join("loop.py"), &next).unwrap();
    assert!(matches!(
        rig.ask("turn_ended").await,
        Answer::TurnEnded { .. }
    ));
    let second = rig
        .ask_with(
            "save_loop",
            serde_json::json!({ "path": "loop.py", "expected": loop_id }),
        )
        .await;
    let Answer::Saved {
        loop_id: second,
        version: 2,
        ..
    } = second
    else {
        panic!("not saved as version 2: {second:?}");
    };
    let saves = store
        .hooks_loop_saves(&karl, std::slice::from_ref(&second))
        .await
        .unwrap();
    assert_eq!(saves[&second].turn, 2);
    // **The save's own records are the hooks'**, its first with the
    // session's claim and its outcome `ok`, beside the door's record of
    // the ask.
    let records = hooks_records(store).await;
    let saved_records: Vec<_> = records
        .iter()
        .filter(|(_, _, action, _)| action.starts_with("loop save"))
        .collect();
    assert_eq!(saved_records.len(), 4, "{records:?}");
    for (method, claim, _, _) in &saved_records {
        assert_eq!((method.as_str(), claim.as_str()), ("hooks", SESSION));
    }
    assert!(
        records
            .iter()
            .any(|(_, _, action, kind)| action == "hooks save_loop" && kind == "first"),
        "{records:?}"
    );
}

#[tokio::test]
async fn a_save_loop_takes_the_saves_checks_and_its_path_is_judged_first() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    let karl = rig.karl();
    std::fs::create_dir_all(rig.folder()).unwrap();
    std::fs::write(rig.folder().join("loop.py"), WIRE).unwrap();
    let save = |path: &str, expected: &str| {
        rig.ask_with(
            "save_loop",
            serde_json::json!({ "path": path, "expected": expected }),
        )
    };
    // **Under the column a save is refused `not_this_path`**, one record.
    assert_eq!(refused(&save("loop.py", "absent").await).0, "not_this_path");
    rig.hooks().await;
    let before = hooks_records(store).await.len();
    // **The path and `expected` are judged before anything is read or
    // recorded.**
    for (path, expected) in [
        ("reference/facts.md", "absent"),
        ("state/x", "absent"),
        ("../loop.py", "absent"),
        ("/loop.py", "absent"),
        ("loop.py", "lp-zz"),
    ] {
        assert_eq!(
            refused(&save(path, expected).await).0,
            "malformed",
            "{path}"
        );
    }
    assert_eq!(
        hooks_records(store).await.len(),
        before,
        "nothing is recorded"
    );
    // **The text is judged as Save judges it**, and a missing file is
    // `weaver-claude`'s refusal; neither saves.
    std::fs::write(rig.folder().join("nul.py"), b"a\0b").unwrap();
    assert_eq!(
        refused(&save("nul.py", "absent").await).0,
        "not_a_wire_file"
    );
    assert_eq!(refused(&save("none.py", "absent").await).0, "not_found");
    // **A read never ends outside the agent's folder** (the Planner's rider
    // of 2026-12-24): a link at the name or on the way that points out is
    // refused `a_link` by `weaver-claude`, and the file it names is never
    // read, though it is a wire file the save would take.
    let outside = crate::test_dir::tempdir().unwrap();
    std::fs::write(outside.path().join("loop.py"), WIRE).unwrap();
    std::os::unix::fs::symlink(outside.path().join("loop.py"), rig.folder().join("out.py"))
        .unwrap();
    std::os::unix::fs::symlink(outside.path(), rig.folder().join("out")).unwrap();
    for path in ["out.py", "out/loop.py"] {
        assert_eq!(refused(&save(path, "absent").await).0, "a_link", "{path}");
    }
    assert!(store.loop_head(&karl).await.unwrap().is_none());
    // **A person without `operator` saves nothing.**
    let observer = host::grant_add(store, &rig.o.bea, "observer", Some(&rig.o.karl), None).await;
    assert!(observer.ok, "{}", observer.value);
    let removed = host::grant_remove(store, &rig.o.bea, "operator", Some(&rig.o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    assert_eq!(refused(&save("loop.py", "absent").await).0, "not_granted");
    assert!(store.loop_head(&karl).await.unwrap().is_none());
    // **The store's own check**: a person disabled since the door read them
    // is refused inside the save's transaction.
    let restored = host::grant_add(store, &rig.o.bea, "operator", Some(&rig.o.karl), None).await;
    assert!(restored.ok, "{}", restored.value);
    sqlx::query("UPDATE person SET enabled = false WHERE person_id = $1")
        .bind(&rig.o.bea)
        .execute(&store.pool)
        .await
        .unwrap();
    let loop_id = store.mint_key("lp").await.unwrap();
    let first = store
        .loop_save_first_by_hooks(&rig.o.bea, SESSION, &loop_id, WIRE)
        .await
        .unwrap();
    let landed = store
        .save_loop_by_hooks(
            &crate::store::loop_text::HooksSave {
                session: SESSION,
                turn: 1,
                path: "loop.py",
            },
            &rig.o.bea,
            &karl,
            0,
            &loop_id,
            WIRE,
            &first,
        )
        .await
        .unwrap();
    assert_eq!(landed, crate::store::loop_text::Saved::AuthorityGone);
}

#[tokio::test]
async fn the_loops_asks_go_through_admin_con_as_the_persons_own() {
    use crate::link::admin_service::{ListedLoop, sha256_hex};
    use crate::link::frames::{FromClient, LaidLoop, Principal, ToClient, WireBytes};
    let Some(mut rig) = Rig::with_loops(Who::Bea).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    // **The list**, by `read-loop`, its frame naming the person.
    let asked = rig.spawn_ask("loops", serde_json::json!({}));
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::ListLoops { id, principal } => {
            assert_eq!(
                principal,
                Principal::Person {
                    person_id: rig.o.bea.clone()
                }
            );
            id
        }
        other => panic!("expected the list, got {other:?}"),
    };
    let listed = ListedLoop {
        name: "default".into(),
        sha256: sha256_hex(b"a"),
        bytes: 1,
        laid: "2026-12-18T05:00:00Z".into(),
        max_decodes: 8,
    };
    rig.o
        .admin_con
        .send(FromClient::Loop {
            id,
            laid: None,
            none: false,
            loops: Some(vec![listed.clone()]),
            outcome: None,
            error: None,
        })
        .await;
    assert_eq!(
        asked.await.unwrap(),
        Answer::Loops {
            loops: vec![listed]
        }
    );
    // **A read by name**, its text.
    let asked = rig.spawn_ask("read_loop", serde_json::json!({ "name": "triage" }));
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::ReadLoop { id, name, .. } => {
            assert_eq!(name.as_deref(), Some("triage"));
            id
        }
        other => panic!("expected the read, got {other:?}"),
    };
    rig.o
        .admin_con
        .send(FromClient::Loop {
            id,
            laid: Some(LaidLoop {
                sha256: sha256_hex(WIRE.as_bytes()),
                laid: "2026-12-18T05:00:00Z".into(),
                bytes: WireBytes::of(WIRE.as_bytes()),
                name: Some("triage".into()),
                max_decodes: Some(3),
            }),
            none: false,
            loops: None,
            outcome: None,
            error: None,
        })
        .await;
    match asked.await.unwrap() {
        Answer::Loop {
            name,
            text,
            max_decodes,
            ..
        } => {
            assert_eq!(
                (name.as_str(), text.as_str(), max_decodes),
                ("triage", WIRE, Some(3))
            );
        }
        other => panic!("not the loop: {other:?}"),
    }
    // **A removal**: the answer is admin's object.
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::RemoveLoop { id, name, .. } => {
            assert_eq!(name, "triage");
            id
        }
        other => panic!("expected the removal, got {other:?}"),
    };
    let object = serde_json::json!({"kind": "loop_removed", "name": "triage"});
    rig.o
        .admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(admin_answer("remove-loop", 0, object.clone())),
            error: None,
        })
        .await;
    assert_eq!(
        asked.await.unwrap(),
        Answer::Admin {
            exit_code: Some(0),
            object: Some(object),
            gate: None,
        }
    );
    // **A removal admin refused is recorded `failed`** on the door's own
    // record (the Planner's review of #509): a nonzero exit is no `ok`.
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::RemoveLoop { id, .. } => id,
        other => panic!("expected the removal, got {other:?}"),
    };
    let none_laid = serde_json::json!({"kind": "refused", "reason": "no_such_loop"});
    rig.o
        .admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(admin_answer("remove-loop", 1, none_laid)),
            error: None,
        })
        .await;
    assert!(matches!(
        asked.await.unwrap(),
        Answer::Admin {
            exit_code: Some(1),
            ..
        }
    ));
    assert_eq!(
        door_outcomes(&store, "hooks remove_loop").await,
        [Some("ok".to_owned()), Some("failed".to_owned())]
    );
    // **A named install** of a saved version, at its cap.
    let karl = rig.karl();
    crate::loop_tests::saved(&store, &rig.o.bea, &karl, 0, WIRE).await;
    let version = store.loop_head(&karl).await.unwrap().unwrap().loop_id;
    // A version never saved is `not_found`, with nothing asked.
    let never = rig
        .ask_with(
            "install_loop",
            serde_json::json!({ "name": "triage", "cap": 3, "version": "lp-0000000000000000" }),
        )
        .await;
    assert_eq!(refused(&never).0, "not_found");
    let asked = rig.spawn_ask(
        "install_loop",
        serde_json::json!({ "name": "triage", "cap": 3, "version": version }),
    );
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::InstallLoop {
            id,
            name,
            max_decodes,
            bytes,
            ..
        } => {
            assert_eq!((name.as_deref(), max_decodes), (Some("triage"), Some(3)));
            assert_eq!(bytes.decode().unwrap(), WIRE.as_bytes());
            id
        }
        other => panic!("expected the install, got {other:?}"),
    };
    let installed = serde_json::json!({"kind": "loop_installed",
        "sha256": sha256_hex(WIRE.as_bytes()), "bytes": WIRE.len(), "name": "triage",
        "max_decodes": 3});
    rig.o
        .admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(admin_answer("install-loop", 0, installed.clone())),
            error: None,
        })
        .await;
    match asked.await.unwrap() {
        Answer::Admin {
            exit_code: Some(0),
            object: Some(object),
            gate: Some(gate),
        } => {
            assert_eq!(object, installed);
            // **A session's install enrolls no gate**, before the row is
            // read or anything is asked of gate-con (Spec 2.17).
            assert_eq!(
                gate,
                crate::surfaces::loop_install::gate_said(
                    &crate::link::gate_enrollment::Gate::NotFromHooks
                )
            );
        }
        other => panic!("not installed: {other:?}"),
    }
    // **Each verb's own first record is the hooks'**, with the claim.
    let records = hooks_records(&store).await;
    for verb in ["read-loop", "remove-loop", "install-loop"] {
        assert!(
            records
                .iter()
                .any(|(method, claim, action, kind)| method == "hooks"
                    && claim == SESSION
                    && action.contains(verb)
                    && kind == "first"),
            "{verb}: {records:?}"
        );
    }
}

#[tokio::test]
async fn the_loop_editor_names_a_hooks_save_and_who_last_wrote_its_file() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    std::fs::write(rig.folder().join("loop.py"), WIRE).unwrap();
    let saved = rig
        .ask_with(
            "save_loop",
            serde_json::json!({ "path": "loop.py", "expected": "absent" }),
        )
        .await;
    assert!(matches!(saved, Answer::Saved { .. }), "{saved:?}");
    let page = |rig: &Rig| {
        let (app, karl, session) = (
            rig.o.rig.app.clone(),
            rig.o.karl.clone(),
            rig.o.ada_session.clone(),
        );
        async move {
            let (status, _, page) = crate::admin_tests::send_as(
                &app,
                "GET",
                &format!("/agents/{karl}/cycle?open=loop"),
                None,
                &session,
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{page}");
            crate::loop_tests::decoded(&page)
        }
    };
    // **Before the turn's end no record names the file's bytes.**
    let drawn = page(&rig).await;
    assert!(
        drawn.contains(&format!(
            "through the hooks (session {SESSION}, turn 1, as the session claims them), read from loop.py"
        )),
        "{drawn}"
    );
    assert!(
        drawn.contains(&format!(
            "The file loop.py the head was read from: {}.",
            crate::surfaces::cycle_loop::WRITER_UNKNOWN
        )),
        "{drawn}"
    );
    // **At the turn's end the server's own listing names them.**
    assert!(matches!(
        rig.ask("turn_ended").await,
        Answer::TurnEnded { recorded: true }
    ));
    let drawn = page(&rig).await;
    assert!(
        drawn.contains(&format!(
            "written in a hooks turn of bea's session {SESSION}"
        )),
        "{drawn}"
    );
    assert!(
        !drawn.contains("other record"),
        "one record names it: {drawn}"
    );
    // **Two records naming the same content: the latest, and a count**
    // (the Planner's rider of 2026-12-24). The file is changed and written
    // back, each at a turn's end past the bound, so a second hooks turn
    // names the head's path and digest.
    for text in [b"x = 2\n".as_slice(), WIRE.as_bytes()] {
        tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
        std::fs::write(rig.folder().join("loop.py"), text).unwrap();
        assert_eq!(
            rig.ask("turn_ended").await,
            Answer::TurnEnded { recorded: true }
        );
    }
    let drawn = page(&rig).await;
    assert!(
        drawn.contains(
            "; 1 other record names this path with the same content, and the latest is shown"
        ),
        "{drawn}"
    );
}

/// **A verb sent and never answered takes no outcome on the door's record**
/// (the Planner's review of #509; Spec 2.13): admin-con's connection ends
/// with the removal in flight, so the removal may have run on the box, and
/// the door's record of the ask says nothing it cannot know.
#[tokio::test]
async fn a_hooks_ask_whose_verb_goes_unanswered_takes_no_outcome() {
    use crate::link::frames::ToClient;
    let Some(mut rig) = Rig::with_loops(Who::Bea).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    match next_frame(&mut rig.o.admin_con).await {
        ToClient::RemoveLoop { .. } => {}
        other => panic!("expected the removal, got {other:?}"),
    }
    drop(rig.o.admin_con);
    let answer = asked.await.unwrap();
    assert_eq!(refused(&answer).0, "unavailable", "{answer:?}");
    assert_eq!(door_outcomes(&store, "hooks remove_loop").await, [None]);
}

/// **A hooks install asks gate-con nothing where a person's would enroll
/// it** (the Planner's review of #509): the service takes gates, the
/// ceiling holds `gate-request` and `gate-adopt` and the gate reads
/// `none`, the one setup where the enrollment goes on, and still no gate
/// frame leaves the server and the gate stays `none`.
#[tokio::test]
async fn a_hooks_install_asks_gate_con_nothing_where_a_persons_would_enroll_it() {
    use crate::link::admin_service::sha256_hex;
    use crate::link::frames::{FromClient, ToClient, capability};
    let ceiling: Vec<&str> = LOOP_CEILING
        .iter()
        .copied()
        .chain(["gate-request", "gate-adopt"])
        .collect();
    let Some(mut rig) = Rig::saying(
        &ceiling,
        &[capability::LOOP, capability::NAMED, capability::GATE],
        Who::Bea,
    )
    .await
    else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    sqlx::query(
        "UPDATE agent SET gate_state = 'none', gate_fingerprint = NULL, gate_authority = NULL \
         WHERE agent_id = $1",
    )
    .bind(karl.as_str())
    .execute(&store.pool)
    .await
    .unwrap();
    crate::loop_tests::saved(&store, &rig.o.bea, &karl, 0, WIRE).await;
    let version = store.loop_head(&karl).await.unwrap().unwrap().loop_id;
    let asked = rig.spawn_ask(
        "install_loop",
        serde_json::json!({ "name": "triage", "cap": 3, "version": version }),
    );
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::InstallLoop { id, .. } => id,
        other => panic!("expected the install, got {other:?}"),
    };
    let installed = serde_json::json!({"kind": "loop_installed",
        "sha256": sha256_hex(WIRE.as_bytes()), "bytes": WIRE.len(), "name": "triage",
        "max_decodes": 3});
    rig.o
        .admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(admin_answer("install-loop", 0, installed)),
            error: None,
        })
        .await;
    // **No frame leaves for the enrollment**, looked for before the answer
    // is awaited, so an enrollment asked fails here and not at a bound.
    let quiet = async {
        while let Some(frame) = rig.o.admin_con.recv().await {
            assert!(
                !matches!(
                    frame,
                    ToClient::GateRequest { .. }
                        | ToClient::GateAdopt { .. }
                        | ToClient::Verb { .. }
                ),
                "a frame left for the enrollment: {frame:?}"
            );
        }
    };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), quiet).await;
    match asked.await.unwrap() {
        Answer::Admin {
            exit_code: Some(0),
            gate: Some(gate),
            ..
        } => assert_eq!(
            gate,
            crate::surfaces::loop_install::gate_said(
                &crate::link::gate_enrollment::Gate::NotFromHooks
            )
        ),
        other => panic!("not installed: {other:?}"),
    }
    let state: String = sqlx::query_scalar("SELECT gate_state FROM agent WHERE agent_id = $1")
        .bind(karl.as_str())
        .fetch_one(&store.pool)
        .await
        .unwrap();
    assert_eq!(state, "none");
}

/// **A `brief` whose folder could not be listed records `failed`** (the
/// Planner's review of #507): the session is told first that nothing was
/// checked, and the door's record says the act failed in part.
#[tokio::test]
async fn a_brief_whose_folder_could_not_be_listed_records_failed() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    std::fs::remove_dir_all(rig.folder()).unwrap();
    match rig.ask("brief").await {
        Answer::Brief { text } => assert!(
            text.starts_with("Weaver Web could not list this folder"),
            "{text}"
        ),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        door_outcomes(&store, "hooks brief").await,
        [Some("failed".to_owned())]
    );
}

/// **An acting ask waits for admin half the silence bound and lets the
/// reservation go** (the Planner's review of #509; Spec 2.17): admin-con
/// takes the removal and never answers; the door answers that it stopped
/// waiting before the silence bound, the reservation is free at once, and
/// the door's record takes no outcome, the verb's fate unknown here.
#[tokio::test]
async fn an_acting_ask_waits_for_admin_half_the_silence_bound_and_lets_the_reservation_go() {
    use crate::link::frames::ToClient;
    const SILENCE: std::time::Duration = std::time::Duration::from_secs(4);
    let Some(mut rig) = Rig::with_loops_within(Who::Bea, SILENCE).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    let asked_at = tokio::time::Instant::now();
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    match next_frame(&mut rig.o.admin_con).await {
        ToClient::RemoveLoop { .. } => {}
        other => panic!("expected the removal, got {other:?}"),
    }
    let answer = asked.await.unwrap();
    let waited = asked_at.elapsed();
    let (word, message) = refused(&answer);
    assert_eq!(word, "unavailable", "{answer:?}");
    assert!(
        message.starts_with("admin had not answered within"),
        "{message}"
    );
    assert!(waited < SILENCE, "the door waited {waited:?}");
    assert!(
        crate::surfaces::claude_code::reserved(karl.as_str())
            .try_lock()
            .is_ok(),
        "the reservation is still held"
    );
    assert_eq!(door_outcomes(&store, "hooks remove_loop").await, [None]);
}

/// **A switch cut while it waits for the agent's reservation says what
/// held it** (the Planner's review of #509): the reservation held past the
/// switch's bound, the switch to `column` answers 503 naming another act
/// on the agent, not the store, the path stays `hooks`, and the switch's
/// first record takes `failed`, since nothing past it ran.
#[tokio::test]
async fn a_switch_cut_waiting_for_the_reservation_says_another_act_held_it() {
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    let held = crate::surfaces::claude_code::reserved(karl.as_str())
        .lock_owned()
        .await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(std::time::Duration::from_millis(1500))));
    let (status, body) = rig.switch("column", 1).await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    drop(held);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(
        body.contains(crate::surfaces::agent_path::RESERVATION_HELD),
        "{body}"
    );
    assert_eq!(store.agent_path(&karl).await.unwrap().path, HeldPath::Hooks);
    assert_eq!(
        switch_outcomes(&store).await,
        [Some("ok".to_owned()), Some("failed".to_owned())]
    );
}

/// The outcomes of the path switches' first records, in their order.
async fn switch_outcomes(store: &crate::store::Store) -> Vec<Option<String>> {
    sqlx::query_scalar(
        "SELECT o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
         WHERE f.action = 'agent path' AND f.answers IS NULL AND f.refusal IS NULL \
         ORDER BY f.at, f.audit_id",
    )
    .fetch_all(&store.pool)
    .await
    .unwrap()
}

/// **A waiting switch goes first** (the Planner's review of #509): one act
/// holds the reservation waiting for admin and a second waits for it when
/// the operator switches to `column`. The second, given the lock while the
/// switch waits, lets it go and is answered `busy`, and the switch lands
/// within a bound shorter than the two acts' waits together.
#[tokio::test]
async fn a_waiting_switch_goes_before_a_hooks_act_queued_ahead_of_it() {
    use crate::link::frames::ToClient;
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    use std::time::Duration;
    const SILENCE: Duration = Duration::from_secs(6);
    let Some(mut rig) = Rig::with_loops_within(Who::Bea, SILENCE).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    let holding = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    match next_frame(&mut rig.o.admin_con).await {
        ToClient::RemoveLoop { .. } => {}
        other => panic!("expected the removal, got {other:?}"),
    }
    let queued = rig.spawn_ask("loops", serde_json::json!({}));
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while door_outcomes(&store, "hooks loops").await.is_empty() {
        assert!(tokio::time::Instant::now() < until, "no first record");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!queued.is_finished(), "the second act did not wait");
    // Each act waits half the silence bound, 3 s: one ahead fits in this
    // bound, two do not.
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(Duration::from_millis(4500))));
    let (status, body) = rig.switch("column", 1).await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        store.agent_path(&karl).await.unwrap().path,
        HeldPath::Column
    );
    let answer = queued.await.unwrap();
    assert_eq!(refused(&answer).0, "busy", "{answer:?}");
    assert_eq!(refused(&holding.await.unwrap()).0, "unavailable");
}

/// **The verb's own record takes its outcome after the door stopped
/// waiting** (the Planner's review of #509): admin answers the removal
/// once the door has answered the session, and the listener's record of
/// the verb reads `ok`, while the door's reads none.
#[tokio::test]
async fn a_verb_the_door_stopped_waiting_for_takes_its_outcome_at_admins_answer() {
    use crate::link::frames::{FromClient, ToClient};
    let Some(mut rig) = Rig::with_loops_within(Who::Bea, std::time::Duration::from_secs(4)).await
    else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    let id = match next_frame(&mut rig.o.admin_con).await {
        ToClient::RemoveLoop { id, .. } => id,
        other => panic!("expected the removal, got {other:?}"),
    };
    let answer = asked.await.unwrap();
    assert!(
        refused(&answer)
            .1
            .starts_with("admin had not answered within"),
        "{answer:?}"
    );
    let verb = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
             WHERE f.action LIKE '%remove-loop%' AND f.method = 'hooks' \
             AND f.answers IS NULL AND f.refusal IS NULL",
        )
        .fetch_all(&store.pool)
        .await
        .unwrap()
    };
    assert_eq!(verb().await, [None]);
    let object = serde_json::json!({"kind": "loop_removed", "name": "triage"});
    rig.o
        .admin_con
        .send(FromClient::Verb {
            id,
            outcome: Some(admin_answer("remove-loop", 0, object)),
            error: None,
        })
        .await;
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    while verb().await != [Some("ok".to_owned())] {
        assert!(tokio::time::Instant::now() < until, "{:?}", verb().await);
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(door_outcomes(&store, "hooks remove_loop").await, [None]);
}

/// **A hooks save whose commit's fate is unknown takes no outcome on
/// either record** (the Planner's review of #509; Spec 2.13): the save's
/// COMMIT outlasts the read-back's bound, so the save answers the server's
/// failure, and neither its own record nor the door's says what it cannot
/// know; once the COMMIT completes, the save's own `ok` stands.
#[tokio::test]
async fn a_hooks_save_whose_commit_goes_unknown_takes_no_outcome() {
    use std::time::Duration;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    sqlx::query(
        "CREATE FUNCTION slow_loop_save() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN PERFORM pg_sleep(1.5); RETURN NULL; END $$",
    )
    .execute(&store.pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE CONSTRAINT TRIGGER slow_loop_save AFTER INSERT ON audit \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW \
         WHEN (NEW.action LIKE 'loop save %' AND NEW.outcome = 'ok') \
         EXECUTE FUNCTION slow_loop_save()",
    )
    .execute(&store.pool)
    .await
    .unwrap();
    std::fs::write(rig.folder().join("loop.py"), WIRE).unwrap();
    crate::store::commit::GIVE_UP_ON_COMMIT
        .with(|g| g.set(Some(("loop save", Duration::from_millis(100)))));
    crate::store::commit::READ_BACK_BOUND_FOR_TEST
        .with(|b| b.set(Some(Duration::from_millis(200))));
    let answer = rig
        .ask_with(
            "save_loop",
            serde_json::json!({ "path": "loop.py", "expected": "absent" }),
        )
        .await;
    crate::store::commit::READ_BACK_BOUND_FOR_TEST.with(|b| b.set(None));
    assert!(
        crate::store::commit::GIVE_UP_ON_COMMIT.with(|g| g.get().is_none()),
        "the commit's answer was given up"
    );
    assert_eq!(refused(&answer).0, "unavailable", "{answer:?}");
    let saves = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
             WHERE f.action LIKE 'loop save %' AND f.answers IS NULL",
        )
        .fetch_all(&store.pool)
        .await
        .unwrap()
    };
    assert_eq!(saves().await, [None], "the save's record took an outcome");
    assert_eq!(door_outcomes(&store, "hooks save_loop").await, [None]);
    tokio::time::sleep(Duration::from_millis(2500)).await;
    assert_eq!(saves().await, [Some("ok".to_owned())]);
    assert_eq!(door_outcomes(&store, "hooks save_loop").await, [None]);
}

/// **A fault that leaves admin's outcome unknown takes no outcome on the
/// door's record** (CodeRabbit's review of #509; Spec 2.13, 2.17): admin-con
/// answers a removal with each of `unknown`, `fault` and `not_landed`, by
/// which the removal may have run, and the door's record of each says
/// nothing; `not_started`, a refusal before the verb ran, is `failed`.
///
/// Perturbation: match `VerbError::Unanswered` alone in `verb_refused`, and
/// the three faults record `failed`.
#[tokio::test]
async fn a_fault_that_leaves_admins_outcome_unknown_takes_no_outcome() {
    use crate::link::frames::{FromClient, ToClient, VerbFault};
    let Some(mut rig) = Rig::with_loops(Who::Bea).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let kinds = [
        VerbFault::UNKNOWN,
        VerbFault::FAULT,
        VerbFault::NOT_LANDED,
        VerbFault::NOT_STARTED,
    ];
    for kind in kinds {
        let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
        let id = match next_frame(&mut rig.o.admin_con).await {
            ToClient::RemoveLoop { id, .. } => id,
            other => panic!("expected the removal, got {other:?}"),
        };
        rig.o
            .admin_con
            .send(FromClient::Verb {
                id,
                outcome: None,
                error: Some(VerbFault {
                    kind: kind.into(),
                    message: "by this test".into(),
                }),
            })
            .await;
        let answer = asked.await.unwrap();
        assert_eq!(refused(&answer).0, "fault", "{kind}: {answer:?}");
    }
    assert_eq!(
        door_outcomes(&store, "hooks remove_loop").await,
        [None, None, None, Some("failed".to_owned())]
    );
}

/// **The door's one deadline bounds the listener's ask too** (CodeRabbit's
/// review of #509; Spec 2.17): the ask stalls in the listener's hold, at the
/// grants, and the door answers within about half the silence bound from
/// the reservation's taking that nothing was sent, the reservation is free,
/// no frame reaches admin-con, even once the stall is let go, and the
/// door's record is `failed`.
///
/// Perturbation: drop the caller's deadline in `Listener::ask_under_by`
/// (ask by the silence bound alone), and the door answers at the silence
/// bound. The timing assertion carries it: the "no frame once released"
/// assertion cannot fail under it, since the stall sits inside the
/// listener's own bound, which has dropped the paused ask by the release.
#[tokio::test]
async fn an_ask_that_stalls_before_its_enqueue_ends_at_the_doors_deadline() {
    use crate::link::listener::AskPoint;
    use std::time::Duration;
    const SILENCE: Duration = Duration::from_secs(4);
    let Some(mut rig) = Rig::with_loops_within(Who::Bea, SILENCE).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    let (reached, release) = rig.o.rig.listener.pause_ask_at(AskPoint::AtGrants);
    let asked_at = tokio::time::Instant::now();
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    reached.notified().await;
    let answer = asked.await.unwrap();
    let waited = asked_at.elapsed();
    let (word, message) = refused(&answer);
    assert_eq!(word, "unavailable", "{answer:?}");
    assert!(
        message.starts_with("admin-con was not asked within"),
        "{message}"
    );
    assert!(waited < SILENCE * 3 / 4, "the door waited {waited:?}");
    assert!(
        crate::surfaces::claude_code::reserved(karl.as_str())
            .try_lock()
            .is_ok(),
        "the reservation is still held"
    );
    release.notify_one();
    assert!(
        tokio::time::timeout(Duration::from_millis(500), next_frame(&mut rig.o.admin_con))
            .await
            .is_err(),
        "a frame reached admin-con"
    );
    assert_eq!(
        door_outcomes(&store, "hooks remove_loop").await,
        [Some("failed".to_owned())]
    );
}

/// **An ask held past the door's deadline after its first record is never
/// enqueued** (the Planner's review of #509; Spec 2.17): the ask is stopped
/// under the listener's hold, its first record and the record beside it
/// written and the frame not yet sent, where no bound of the hold's runs,
/// until past half the silence bound from the reservation's taking, then
/// let go. No frame reaches admin-con, the session is answered that
/// admin-con was not asked, the door's record is `failed`, and so is the
/// verb's own first record.
///
/// Perturbation: drop the check of the caller's deadline just before the
/// enqueue in `ask_held`, and the frame reaches admin-con.
///
/// **And the agent's alert says the door's deadline was the bound that
/// passed** (Spec 2.14, 2.17), its detail naming the hooks' door and the
/// listener's own bound. Perturbation: in `ask_held`'s `by_passed`, answer
/// `Stalled`, and the alert's summary reads as the listener's own bound
/// (measured 2026-12-24).
///
/// conforms: web-the-not-asked-alert-says-which-bound-passed
#[tokio::test]
async fn an_ask_held_past_the_doors_deadline_after_its_first_record_is_never_enqueued() {
    use crate::link::listener::AskPoint;
    use std::time::Duration;
    const SILENCE: Duration = Duration::from_secs(4);
    let Some(mut rig) = Rig::with_loops_within(Who::Bea, SILENCE).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let (reached, release) = rig.o.rig.listener.pause_ask_at(AskPoint::UnderHold);
    let asked = rig.spawn_ask("remove_loop", serde_json::json!({ "name": "triage" }));
    reached.notified().await;
    // The reservation was taken before the ask reached its hold, so its
    // deadline has passed once half the bound has from here.
    tokio::time::sleep(SILENCE / 2 + Duration::from_millis(300)).await;
    release.notify_one();
    assert!(
        tokio::time::timeout(Duration::from_millis(500), next_frame(&mut rig.o.admin_con))
            .await
            .is_err(),
        "a frame reached admin-con"
    );
    let answer = asked.await.unwrap();
    let (word, message) = refused(&answer);
    assert_eq!(word, "unavailable", "{answer:?}");
    assert!(
        message.starts_with("admin-con was not asked within"),
        "{message}"
    );
    assert_eq!(
        door_outcomes(&store, "hooks remove_loop").await,
        [Some("failed".to_owned())]
    );
    let verb = || async {
        sqlx::query_scalar::<_, Option<String>>(
            "SELECT o.outcome FROM audit f LEFT JOIN audit o ON o.answers = f.audit_id \
             WHERE f.action LIKE '%remove-loop%' AND f.method = 'hooks' \
             AND f.answers IS NULL AND f.refusal IS NULL",
        )
        .fetch_all(&store.pool)
        .await
        .unwrap()
    };
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    while verb().await != [Some("failed".to_owned())] {
        assert!(tokio::time::Instant::now() < until, "{:?}", verb().await);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // **The agent's not-asked alert names the door's deadline** (Spec 2.14,
    // 2.17): the ask's authorization stood, so the alert is raised, and it
    // says the bound that passed was the hooks' door's and not the
    // listener's own.
    let karl = rig.karl();
    let alert = || async {
        sqlx::query_as::<_, (String, String)>(
            "SELECT summary, detail FROM alert WHERE agent_id = $1 AND kind = 'refused'",
        )
        .bind(karl.as_str())
        .fetch_optional(&store.pool)
        .await
        .unwrap()
    };
    let until = tokio::time::Instant::now() + Duration::from_secs(5);
    let (summary, detail) = loop {
        if let Some(alert) = alert().await {
            break alert;
        }
        assert!(tokio::time::Instant::now() < until, "no refused alert");
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert!(
        summary.contains(
            "was not asked: the ask was not made by its asker's deadline, which came before the server's own bound"
        ),
        "{summary}"
    );
    assert_eq!(
        detail,
        "the bound that passed was the deadline the ask's asker gave, the hooks' door's for an act through admin-con, and not the server's own silence bound of 4s"
    );
}

/// **The door's own reads before its ask end at its deadline** (the
/// Planner's review of #509; Spec 2.17): an install's read of the saved
/// version waits on a lock another transaction holds on the agent's loop
/// versions past half the silence bound. The door answers within about
/// half the bound that admin-con was not asked, the reservation is free,
/// no frame reaches admin-con once the lock is let go, and the door's
/// record is `failed`.
///
/// Perturbation: read the version without `Asked::prepared` in
/// `install_loop`, and the door does not answer within three quarters of
/// the silence bound.
#[cfg(feature = "enrollment")]
#[tokio::test]
async fn a_read_of_the_doors_own_past_its_deadline_asks_admin_con_nothing() {
    use std::time::Duration;
    const SILENCE: Duration = Duration::from_secs(4);
    let Some(mut rig) = Rig::with_loops_within(Who::Bea, SILENCE).await else {
        return;
    };
    rig.hooks().await;
    let store = rig.o.rig.store().clone();
    let karl = rig.karl();
    crate::loop_tests::saved(&store, &rig.o.bea, &karl, 0, WIRE).await;
    let version = store.loop_head(&karl).await.unwrap().unwrap().loop_id;
    let mut lock = store.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE agent_loop IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *lock)
        .await
        .unwrap();
    let asked_at = tokio::time::Instant::now();
    let mut asked = rig.spawn_ask(
        "install_loop",
        serde_json::json!({ "name": "triage", "cap": 3, "version": version }),
    );
    let answered = tokio::time::timeout(SILENCE * 3 / 4, &mut asked).await;
    let waited = asked_at.elapsed();
    let free = crate::surfaces::claude_code::reserved(karl.as_str())
        .try_lock()
        .is_ok();
    lock.rollback().await.unwrap();
    let answer = match answered {
        Ok(answer) => answer.unwrap(),
        Err(_) => panic!("the door did not answer within {:?}", SILENCE * 3 / 4),
    };
    let (word, message) = refused(&answer);
    assert_eq!(word, "unavailable", "{answer:?}");
    assert!(
        message.starts_with("admin-con was not asked within"),
        "{message}"
    );
    assert!(waited < SILENCE * 3 / 4, "the door waited {waited:?}");
    assert!(free, "the reservation is still held");
    assert!(
        tokio::time::timeout(Duration::from_millis(500), next_frame(&mut rig.o.admin_con))
            .await
            .is_err(),
        "a frame reached admin-con"
    );
    assert_eq!(
        door_outcomes(&store, "hooks install_loop").await,
        [Some("failed".to_owned())]
    );
}

impl Rig {
    /// The agent's hooks folder force-closed on the admin's Claude Code
    /// page, as the person `session` names.
    async fn force_close_as(&self, session: &str, read: i64) -> (StatusCode, String) {
        let read = read.to_string();
        post_form(
            &self.app,
            crate::surfaces::agent_path::FORCE_CLOSE,
            &[("agent", &self.o.karl), ("read", &read)],
            session,
            false,
        )
        .await
    }

    /// A link the session left in the folder, under a folder of its own:
    /// what the switch back to the column refuses `not_a_file`.
    fn leave_a_link(&self) -> PathBuf {
        let link = self.folder().join("loops").join("out");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/", &link).unwrap();
        link
    }
}

/// **The force-close's audit records**, in order: the principal's person,
/// and whether each is a refusal (its word), a first or an outcome.
async fn force_records(rig: &Rig) -> Vec<(Option<String>, String)> {
    sqlx::query_as(
        "SELECT person_id, CASE WHEN refusal IS NOT NULL THEN 'refusal ' || refusal \
         WHEN answers IS NOT NULL THEN outcome ELSE 'first' END FROM audit \
         WHERE action = 'agent force close' AND target_id = $1 ORDER BY at, audit_id",
    )
    .bind(&rig.o.karl)
    .fetch_all(&rig.o.rig.store().pool)
    .await
    .unwrap()
}

/// **A force-close is an admin's alone** (Spec 2.17; the operator's pick of
/// 2026-12-24): bea holds `operator` on karl and no admin grant, and is
/// refused with the force-close's own text and one refusal record, before
/// anything is asked of the service. Perturbation: take the session gate
/// alone for the admin gate in `force_close`, and the refusal's text and
/// record are not the force-close's.
#[tokio::test]
async fn a_force_close_by_a_non_admin_is_refused_with_its_own_text() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    rig.leave_a_link();
    let (status, body) = rig.force_close_as(&rig.o.bea_session, 1).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert_eq!(body, crate::surfaces::agent_path::FORCE_NOT_ADMIN);
    let store = rig.o.rig.store();
    assert_eq!(
        force_records(&rig).await,
        [(Some(rig.o.bea.clone()), "refusal not an admin".to_owned())]
    );
    assert!(opened(&rig), "the folder stays open to the hooks");
    assert_eq!(store.agent_path(&rig.karl()).await.unwrap().closed, None);
}

/// **Anywhere the switch would pass, the force-close is refused** (Spec
/// 2.17): a folder the switch's check takes is answered that the switch is
/// the way, and an agent the column holds has no hooks folder to close.
/// Each takes its first record and `failed`, and nothing is closed.
/// Perturbation: let `hooks_force_close` close a folder its check passes,
/// and the force-close lands.
#[tokio::test]
async fn a_force_close_where_the_switch_would_pass_is_refused() {
    use crate::surfaces::agent_path::{FORCE_CLOSABLE, FORCE_NOT_HOOKS};
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 0).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::CONFLICT, FORCE_NOT_HOOKS)
    );
    rig.hooks().await;
    std::fs::write(rig.folder().join("draft.py"), "x = 1\n").unwrap();
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::CONFLICT, FORCE_CLOSABLE)
    );
    assert!(opened(&rig), "the folder stays open to the hooks");
    let store = rig.o.rig.store();
    assert_eq!(store.agent_path(&rig.karl()).await.unwrap().closed, None);
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada.clone(), "failed".to_owned()),
            (ada.clone(), "first".to_owned()),
            (ada, "failed".to_owned()),
        ]
    );
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(
        status,
        StatusCode::SEE_OTHER,
        "the switch is the way: {body}"
    );
}

/// **A force-close takes the reservation a switch holds** (Spec 2.17): while
/// another act holds karl's, the force-close waits, counted as a waiting
/// switch so a hooks act lets it go, and closes nothing until it holds it.
/// Perturbation: take no reservation in `force_closed`, and the folder is
/// closed while another act holds it.
#[tokio::test]
async fn a_force_close_takes_the_reservation_a_switch_holds() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    rig.leave_a_link();
    let karl = rig.karl();
    let held = crate::surfaces::claude_code::reserved(karl.as_str())
        .lock_owned()
        .await;
    let closing = rig.force_close_as(&rig.o.ada_session, 1);
    tokio::pin!(closing);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(800), &mut closing)
            .await
            .is_err(),
        "the force-close waited for the reservation"
    );
    assert!(crate::surfaces::claude_code::a_switch_waits(karl.as_str()));
    assert!(
        opened(&rig),
        "nothing is closed while another act holds karl"
    );
    drop(held);
    let (status, body) = closing.await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(!opened(&rig));
    assert!(!crate::surfaces::claude_code::a_switch_waits(karl.as_str()));
}

/// **A force-close marks the agent and closes its folder at the top alone**
/// (Spec 2.17; the operator's pick of 2026-12-24). The switch back to the
/// column is refused `not_a_file`; ada's force-close closes the folder's
/// own access list to the operator's account and touches nothing inside,
/// the link standing; the path stays `hooks`, marked with the reason, the
/// admin and the record; the door refuses every acting ask `closed` with one
/// refusal record and lists nothing at `brief`; the pages say so with the
/// remedy; a refused switch leaves the folder closed; and a switch that
/// passes, once the link is gone, ends the mark. Perturbations: take the
/// mark out of the door's first read, and an acting ask is a first record
/// and `failed` rather than one refusal; take it out of both the door's
/// reads, and `facts` lays its note; ask `reconcile` to set the folder from
/// the path under the mark, and a refused switch opens it again.
#[tokio::test]
async fn a_force_close_marks_the_agent_and_closes_the_folder_at_its_top() {
    use crate::surfaces::agent_path::FORCE_ALREADY;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    let link = rig.leave_a_link();
    let (status, body) = rig.switch("column", 1).await;
    assert!(
        status == StatusCode::CONFLICT && body.contains("not_a_file"),
        "{body}"
    );
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    // **The top alone**: the folder's own list no longer names the account,
    // its default list is gone, and what is inside is as the session left it.
    assert!(
        !opened(&rig),
        "the folder is closed to the operator's account"
    );
    assert!(crate::claude::hooks_folder::default_list(&rig.folder()).is_empty());
    assert!(
        access_list(&rig.folder().join("loops"))
            .into_iter()
            .any(|(t, id, _)| t == tag::USER && id == operator()),
        "nothing inside the folder was touched"
    );
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    // **The mark and its record.**
    let store = rig.o.rig.store();
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.version), (HeldPath::Hooks, 1));
    let closed = held.closed.expect("the agent is marked");
    assert_eq!(
        (closed.reason.as_str(), closed.by.as_str()),
        ("not_a_file", rig.o.ada.as_str())
    );
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [(ada.clone(), "first".to_owned()), (ada, "ok".to_owned())]
    );
    let named: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM agent_path_closed c JOIN audit a \
         ON a.audit_id = c.first_record WHERE a.action = 'agent force close' \
         AND a.target_id = c.agent_id AND c.reason = 'not_a_file')",
    )
    .fetch_one(&store.pool)
    .await
    .unwrap();
    assert!(named, "the mark's row names the force-close's first record");
    // **The door acts on nothing of it.**
    match rig.ask("brief").await {
        Answer::Brief { text } => assert_eq!(text, notes::closed_line("karl")),
        other => panic!("{other:?}"),
    }
    let (word, message) = {
        let answer = rig.ask("facts").await;
        let (w, m) = refused(&answer);
        (w.to_owned(), m.to_owned())
    };
    assert_eq!(
        (word.as_str(), message.as_str()),
        ("closed", notes::FORCE_CLOSED)
    );
    assert!(!rig.folder().join("reference/facts.md").exists());
    let refusals: Vec<(String, String)> = hooks_records(store)
        .await
        .into_iter()
        .filter(|r| r.2 == "hooks facts")
        .map(|r| (r.2, r.3))
        .collect();
    assert_eq!(refusals, [("hooks facts".to_owned(), "refusal".to_owned())]);
    // **The pages say so, with the remedy.**
    let (_, _, admin_page) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        "/admin/claude-code",
        None,
        &rig.o.ada_session,
    )
    .await;
    assert!(
        admin_page.contains("force-closed (not_a_file): needs the operator"),
        "{admin_page}"
    );
    assert!(
        !admin_page.contains("Force-close the folder"),
        "{admin_page}"
    );
    let (_, _, agent_page) = crate::admin_tests::send_as(
        &rig.app,
        "GET",
        &format!("/agents/{}", rig.o.karl),
        None,
        &rig.o.bea_session,
    )
    .await;
    assert!(agent_page.contains(r#"id="force-closed""#), "{agent_page}");
    assert!(
        agent_page.contains("The agent needs the operator"),
        "{agent_page}"
    );
    // **The remedy in its order** (the Planner's review of #519): the
    // session ended first, and the switch by a person holding both grants.
    assert!(
        agent_page.contains("the operator first ends the agent")
            && agent_page.contains(
                "a person with the admin grant and the operator grant on the agent switches it to the column"
            ),
        "{agent_page}"
    );
    assert!(
        admin_page.contains("End the agent") && admin_page.contains("Claude Code session first"),
        "{admin_page}"
    );
    assert_eq!(
        crate::surfaces::claude_conversation::hooks_hold(store, &rig.o.karl).await,
        Some(crate::surfaces::agent_path::CLOSED_SAID)
    );
    // **A second force-close and a refused switch leave it closed.**
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert_eq!(
        (status, body.as_str()),
        (StatusCode::CONFLICT, FORCE_ALREADY)
    );
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(!opened(&rig), "a refused switch leaves the folder closed");
    // **A switch that passes ends the mark**, once the link is gone.
    std::fs::remove_file(&link).unwrap();
    let (status, body) = rig.switch("column", 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!((held.path, held.closed), (HeldPath::Column, None));
    assert!(
        !access_list(&rig.folder().join("loops"))
            .into_iter()
            .any(|(t, id, _)| t == tag::USER && id == operator())
    );
}

/// **A relay in front of `weaver-claude`** (the Planner's review of #519):
/// every ask goes on to the real service and its answer comes back, each
/// ask's word kept in `seen`. A `hooks_force_close`'s answer waits at `held`
/// where the test keeps it there, the service having acted, and is never
/// sent where `lose` is set, as a connection lost after the close.
struct Relay {
    _dir: tempfile::TempDir,
    app: axum::Router,
    seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    lose: std::sync::Arc<std::sync::atomic::AtomicBool>,
    held: std::sync::Arc<crate::test_hold::Hold>,
}

impl Relay {
    /// The relay bound, and the admin's Claude Code page over it.
    fn before(rig: &Rig) -> Relay {
        use std::sync::atomic::Ordering;
        let dir = crate::test_dir::socket_dir().unwrap();
        let socket = dir.path().join(crate::test_dir::SOCKET);
        let listener = tokio::net::UnixListener::bind(&socket).unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let lose = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held = crate::test_hold::Hold::new("the force-close's answer");
        let service = rig.claude_socket.clone();
        tokio::spawn({
            let (seen, lose, held) = (seen.clone(), lose.clone(), held.clone());
            async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let (seen, lose, held) = (seen.clone(), lose.clone(), held.clone());
                    let service = service.clone();
                    tokio::spawn(async move {
                        let (read, mut write) = stream.into_split();
                        let mut line = String::new();
                        // The server's probe of the service's account sends
                        // nothing, and is answered with nothing.
                        match BufReader::new(read).read_line(&mut line).await {
                            Ok(0) | Err(_) => return,
                            Ok(_) => {}
                        }
                        let word = serde_json::from_str::<serde_json::Value>(&line)
                            .ok()
                            .and_then(|ask| ask["ask"].as_str().map(str::to_owned))
                            .unwrap_or_default();
                        let mut service = UnixStream::connect(&service).await.unwrap();
                        service.write_all(line.as_bytes()).await.unwrap();
                        let mut answer = String::new();
                        BufReader::new(service)
                            .read_line(&mut answer)
                            .await
                            .unwrap();
                        seen.lock().unwrap().push(word.clone());
                        if word == "hooks_force_close" {
                            held.pass().await;
                            if lose.swap(false, Ordering::SeqCst) {
                                return;
                            }
                        }
                        let _ = write.write_all(answer.as_bytes()).await;
                    });
                }
            }
        });
        let client = Client::new(socket, rig._wire_test.socket.clone());
        Relay {
            _dir: dir,
            app: rig.o.rig.with_claude_code(client),
            seen,
            lose,
            held,
        }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

impl Rig {
    /// Ada's force-close through the relay, in a task of its own, so the
    /// test can act while the relay keeps the service's answer.
    fn force_closing(
        &self,
        relay: &Relay,
        read: i64,
    ) -> tokio::task::JoinHandle<(StatusCode, String)> {
        let (app, karl, session) = (
            relay.app.clone(),
            self.o.karl.clone(),
            self.o.ada_session.clone(),
        );
        tokio::spawn(async move {
            let read = read.to_string();
            post_form(
                &app,
                crate::surfaces::agent_path::FORCE_CLOSE,
                &[("agent", &karl), ("read", &read)],
                &session,
                false,
            )
            .await
        })
    }

    /// **What a force-close that ended with no mark leaves** (the Planner's
    /// review of #519): the hooks hold karl at the version they did,
    /// unmarked; the folder is closed at its top and nothing inside was
    /// touched, the entry on `loops` standing; and `weaver-claude` was asked
    /// the force-close and nothing after it, so the folder was neither
    /// opened nor walked.
    async fn left_closed_and_unmarked(&self, relay: &Relay) {
        let held = self.o.rig.store().agent_path(&self.karl()).await.unwrap();
        assert_eq!(
            (held.path, held.version, held.closed),
            (HeldPath::Hooks, 1, None)
        );
        assert!(
            !opened(self),
            "the folder stays closed to the operator's account"
        );
        assert_eq!(
            relay.seen(),
            ["hooks_force_close"],
            "weaver-claude was asked nothing after the force-close"
        );
        assert!(
            access_list(&self.folder().join("loops"))
                .into_iter()
                .any(|(t, id, _)| t == tag::USER && id == operator()),
            "nothing inside the folder was touched"
        );
    }
}

/// **A force-close whose answer never comes leaves the folder closed** (the
/// Planner's review of #519; Spec 2.17): `weaver-claude` closes the folder
/// at its top and its answer is lost. Nothing sets the folder back, since
/// that would open it and walk it; no mark is written, the record takes
/// `failed`, and the answer says the folder may be closed, never that
/// nothing was. A force-close again is admitted, the top closed already,
/// and marks the agent. Perturbation: call `reconcile` where `force_asked`
/// fails, and `hooks_open` is asked, which opens the folder and walks it.
#[tokio::test]
async fn a_force_close_never_sets_the_folder_back_where_weaver_claude_does_not_answer() {
    use crate::surfaces::agent_path::FORCE_LEFT;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    rig.leave_a_link();
    let relay = Relay::before(&rig);
    relay.lose.store(true, std::sync::atomic::Ordering::SeqCst);
    let (status, body) = rig.force_closing(&relay, 1).await.unwrap();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(
        body.contains("did not answer the force-close") && body.ends_with(FORCE_LEFT),
        "{body}"
    );
    assert!(!body.contains("Nothing was closed"), "{body}");
    rig.left_closed_and_unmarked(&relay).await;
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada.clone(), "failed".to_owned())
        ]
    );
    // **A force-close again is admitted, and marks the agent.**
    let (status, body) = rig.force_closing(&relay, 1).await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(!opened(&rig));
    let held = rig.o.rig.store().agent_path(&rig.karl()).await.unwrap();
    assert_eq!(
        held.closed.map(|c| c.reason).as_deref(),
        Some("not_a_file"),
        "the second force-close marks the agent"
    );
    assert_eq!(relay.seen(), ["hooks_force_close", "hooks_force_close"]);
    assert_eq!(
        force_records(&rig).await[2..],
        [(ada.clone(), "first".to_owned()), (ada, "ok".to_owned())]
    );
}

/// **A force-close whose mark the store refuses leaves the folder closed**
/// (the Planner's review of #519; Spec 2.17): ada's admin grant is revoked
/// after `weaver-claude` closed the folder and before the mark's
/// transaction, which checks the grant again and refuses. Nothing sets the
/// folder back; the answer gives the refusal and says the folder may be
/// closed. Perturbations: call `reconcile` where the store refuses, and
/// `hooks_open` is asked, which opens the folder and walks it; take the
/// authority's check out of `agent_path_force_close`, and a person holding
/// no admin grant marks the agent.
#[tokio::test]
async fn a_force_close_never_sets_the_folder_back_where_the_store_refuses_its_mark() {
    use crate::surfaces::agent_path::FORCE_LEFT;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    // A second admin, so the last-admin rule lets ada's grant go.
    let granted = host::grant_add(store, &rig.o.bea, "admin", None, None).await;
    assert!(granted.ok, "{}", granted.value);
    rig.hooks().await;
    rig.leave_a_link();
    let relay = Relay::before(&rig);
    relay.held.keep(1);
    let closing = rig.force_closing(&relay, 1);
    relay.held.arrival(1).await;
    assert!(!opened(&rig), "the service closed the folder");
    let revoked = host::grant_remove(store, &rig.o.ada, "admin", None, None).await;
    assert!(revoked.ok, "{}", revoked.value);
    relay.held.release_one();
    let (status, body) = closing.await.unwrap();
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(
        body.starts_with("The force-close's mark was refused: the session or the admin grant")
            && body.ends_with(FORCE_LEFT),
        "{body}"
    );
    rig.left_closed_and_unmarked(&relay).await;
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada, "failed".to_owned())
        ]
    );
}

/// **A force-close whose mark the store fails leaves the folder closed**
/// (the Planner's review of #519; Spec 2.17): the mark's row is refused by
/// the store with an error after `weaver-claude` closed the folder. Nothing
/// sets the folder back, the record takes `failed`, and the answer says
/// the folder may be closed. A force-close again marks the agent once the
/// store takes the row. Perturbation: call `reconcile` where the store
/// fails, and `hooks_open` is asked, which opens the folder and walks it.
#[tokio::test]
async fn a_force_close_never_sets_the_folder_back_where_the_store_fails_its_mark() {
    use crate::surfaces::agent_path::FORCE_LEFT;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    rig.hooks().await;
    rig.leave_a_link();
    for sql in [
        "CREATE FUNCTION wwt_refuse_the_mark() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'refused for the test'; END $$",
        "CREATE TRIGGER wwt_refuse_the_mark BEFORE INSERT ON agent_path_closed \
         FOR EACH ROW EXECUTE FUNCTION wwt_refuse_the_mark()",
    ] {
        sqlx::query(sql).execute(&store.pool).await.unwrap();
    }
    let relay = Relay::before(&rig);
    let (status, body) = rig.force_closing(&relay, 1).await.unwrap();
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(
        body.starts_with("The store failed the force-close's mark.") && body.ends_with(FORCE_LEFT),
        "{body}"
    );
    rig.left_closed_and_unmarked(&relay).await;
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada.clone(), "failed".to_owned())
        ]
    );
    sqlx::query("DROP TRIGGER wwt_refuse_the_mark ON agent_path_closed")
        .execute(&store.pool)
        .await
        .unwrap();
    let (status, body) = rig.force_closing(&relay, 1).await.unwrap();
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert!(
        store
            .agent_path(&rig.karl())
            .await
            .unwrap()
            .closed
            .is_some()
    );
}

/// **A force-close its bound cuts after the close leaves the folder
/// closed** (the Planner's review of #519; Spec 2.17): the mark's write is
/// held at its COMMIT past the write's bound and dropped unsent, so no mark
/// stands. The step's caller sets nothing back, as it would for a switch,
/// and answers that the mark was not written and the folder may be closed.
/// Perturbation: set the folder from the stored path at a cut force-close,
/// as at a cut switch, and `hooks_open` is asked, which opens the folder
/// and walks it.
#[tokio::test]
async fn a_force_close_never_sets_the_folder_back_where_its_bound_cuts_it() {
    use crate::deadline::hold::{self, Point};
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    use crate::surfaces::agent_path::FORCE_LEFT;
    const BOUND: std::time::Duration = std::time::Duration::from_millis(1500);
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    rig.leave_a_link();
    let relay = Relay::before(&rig);
    WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
    let held = hold::arm(Point::AdminWrite);
    let answered = tokio::time::timeout(BOUND * 4, rig.force_closing(&relay, 1)).await;
    WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
    let (status, body) = answered
        .expect("the force-close was answered at its bound")
        .unwrap();
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert!(
        body.contains("so its mark was not written") && body.ends_with(FORCE_LEFT),
        "{body}"
    );
    assert!(held.reached(), "the write reached its commit");
    assert!(!held.let_go(), "the commit was never sent");
    drop(held);
    rig.left_closed_and_unmarked(&relay).await;
    assert_eq!(
        force_records(&rig).await,
        [(Some(rig.o.ada.clone()), "first".to_owned())],
        "a cut write's first record stands with no outcome"
    );
}

/// **A force-close whose mark's commit cannot be read back says that the
/// mark is not known** (CodeRabbit's review of #519; Spec 2.13, 2.17).
/// First the store refuses the mark's COMMIT, by a deferred trigger of the
/// test's own, and the read-back of its outcome fails: nothing was read, so
/// the answer is the unknown mark's and the first record takes no outcome,
/// `failed` least of all. Then the COMMIT lands, its answer is lost and the
/// read-back fails again: the answer is the same, and the mark and its `ok`
/// stand. Neither says that the agent is not marked. Perturbation: answer a
/// read-back that failed with the commit's own error in
/// `commit_with_outcome`, as before, and the first force-close says that
/// the store failed the mark and writes `failed`, and the second would say
/// that the agent is not marked of an agent that is.
#[tokio::test]
async fn a_force_close_whose_marks_read_back_fails_says_the_mark_is_not_known() {
    use crate::store::commit::{FAIL_THE_READ_BACK, lose_the_commits_answer, the_answer_was_lost};
    use crate::store::hooks::FORCE_CLOSE_ACTION;
    use crate::surfaces::agent_path::FORCE_MARK_UNKNOWN;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    rig.hooks().await;
    rig.leave_a_link();
    for sql in [
        "CREATE FUNCTION wwt_refuse_the_commit() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN RAISE EXCEPTION 'refused at the commit for the test'; END $$",
        "CREATE CONSTRAINT TRIGGER wwt_refuse_the_commit AFTER INSERT ON agent_path_closed \
         DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION wwt_refuse_the_commit()",
    ] {
        sqlx::query(sql).execute(&store.pool).await.unwrap();
    }
    let ada = Some(rig.o.ada.clone());
    let read_back_failed = || FAIL_THE_READ_BACK.with(|f| f.get().is_none());

    // **A COMMIT the store refused, never read back.**
    FAIL_THE_READ_BACK.with(|f| f.set(Some(FORCE_CLOSE_ACTION)));
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert!(read_back_failed(), "the read-back was failed");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(body, FORCE_MARK_UNKNOWN);
    assert!(!opened(&rig), "the service closed the folder");
    assert!(
        store
            .agent_path(&rig.karl())
            .await
            .unwrap()
            .closed
            .is_none()
    );
    assert_eq!(
        force_records(&rig).await,
        [(ada.clone(), "first".to_owned())],
        "an unknown mark's first record takes no outcome"
    );
    sqlx::query("DROP TRIGGER wwt_refuse_the_commit ON agent_path_closed")
        .execute(&store.pool)
        .await
        .unwrap();

    // **A COMMIT that landed, its answer lost, never read back.**
    lose_the_commits_answer(FORCE_CLOSE_ACTION);
    FAIL_THE_READ_BACK.with(|f| f.set(Some(FORCE_CLOSE_ACTION)));
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert!(the_answer_was_lost());
    assert!(read_back_failed(), "the read-back was failed");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert_eq!(body, FORCE_MARK_UNKNOWN);
    assert!(!opened(&rig));
    assert_eq!(
        store
            .agent_path(&rig.karl())
            .await
            .unwrap()
            .closed
            .map(|c| c.reason)
            .as_deref(),
        Some("not_a_file"),
        "the mark landed"
    );
    assert_eq!(
        force_records(&rig).await[1..],
        [(ada.clone(), "first".to_owned()), (ada, "ok".to_owned())]
    );
}

/// **A force-close its bound cuts at its `failed` outcome's write still
/// says what the folder is left as** (CodeRabbit's review of #519; Spec
/// 2.17). The `failed` outcome's insert is kept waiting, by a trigger of
/// the test's own on an advisory lock the test holds, until the write's
/// bound drops the step there, three times over. First `weaver-claude`
/// refuses `closable` before its close: nothing was closed, so the cut is
/// told that the write was not made, and the folder stays open. Then the
/// service closes the folder and its answer is lost, and then it closes
/// the folder and the store fails the mark: each cut is told that the mark
/// was not written and that the folder may be closed, and the folder stays
/// closed, the agent unmarked. Perturbations: clear `closing` before the
/// `failed` outcome's write where `force_asked` fails, and the second cut
/// is told the generic text, that the write was not made; clear it before
/// the write where the store fails the mark, and the third is; keep it set
/// over the write whatever `force_asked` refused, and the first is told
/// that the folder may be closed, of a folder nothing closed.
#[tokio::test]
async fn a_force_close_cut_at_its_failed_outcome_says_what_the_folder_is_left_as() {
    use crate::surfaces::admin::WRITE_BOUND_FOR_TEST;
    use crate::surfaces::agent_path::FORCE_LEFT;
    const BOUND: std::time::Duration = std::time::Duration::from_millis(1500);
    const KEY: i64 = 5_190_003;
    const NOT_MADE: &str = "so the write was not made";
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store().clone();
    rig.hooks().await;
    for sql in [
        format!(
            "CREATE FUNCTION wwt_wait_at_the_failed() RETURNS trigger LANGUAGE plpgsql AS \
             $$ BEGIN PERFORM pg_advisory_xact_lock({KEY}); RETURN NEW; END $$"
        ),
        "CREATE TRIGGER wwt_wait_at_the_failed BEFORE INSERT ON audit FOR EACH ROW \
         WHEN (NEW.action = 'agent force close' AND NEW.outcome = 'failed') \
         EXECUTE FUNCTION wwt_wait_at_the_failed()"
            .to_owned(),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&store.pool)
            .await
            .unwrap();
    }
    let mut holder = store.pool.acquire().await.unwrap();
    let relay = Relay::before(&rig);
    let ada = Some(rig.o.ada.clone());
    let mut answers = Vec::new();
    for round in 0..3 {
        // **The lock taken again**: it is granted only once the insert the
        // last cut left waiting has ended, so each round starts with none.
        sqlx::query("SELECT pg_advisory_lock($1)")
            .bind(KEY)
            .execute(&mut *holder)
            .await
            .unwrap();
        match round {
            0 => {}
            1 => {
                rig.leave_a_link();
                relay.lose.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            _ => {
                for sql in [
                    "CREATE FUNCTION wwt_refuse_the_mark() RETURNS trigger LANGUAGE plpgsql AS \
                     $$ BEGIN RAISE EXCEPTION 'refused for the test'; END $$",
                    "CREATE TRIGGER wwt_refuse_the_mark BEFORE INSERT ON agent_path_closed \
                     FOR EACH ROW EXECUTE FUNCTION wwt_refuse_the_mark()",
                ] {
                    sqlx::query(sql).execute(&store.pool).await.unwrap();
                }
            }
        }
        WRITE_BOUND_FOR_TEST.with(|b| b.set(Some(BOUND)));
        let closing = rig.force_closing(&relay, 1);
        // **The step waits at its `failed` outcome's write**, the service
        // asked and answered, or not, before it.
        let until = tokio::time::Instant::now() + BOUND * 4;
        loop {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_locks l JOIN pg_database d ON d.oid = l.database \
                 WHERE d.datname = current_database() AND l.locktype = 'advisory' \
                 AND NOT l.granted",
            )
            .fetch_one(&store.pool)
            .await
            .unwrap();
            if waiting == 1 {
                break;
            }
            assert!(
                tokio::time::Instant::now() < until,
                "round {round}: the force-close never reached its failed outcome's write"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let answered = tokio::time::timeout(BOUND * 4, closing).await;
        WRITE_BOUND_FOR_TEST.with(|b| b.set(None));
        answers.push(
            answered
                .expect("the force-close was answered at its bound")
                .unwrap(),
        );
        assert_eq!(
            force_records(&rig).await.last(),
            Some(&(ada.clone(), "first".to_owned())),
            "round {round}: the cut write's first record stands with no outcome"
        );
        assert_eq!(opened(&rig), round == 0, "round {round}");
        sqlx::query("SELECT pg_advisory_unlock($1)")
            .bind(KEY)
            .execute(&mut *holder)
            .await
            .unwrap();
    }
    // The last cut's insert has ended before the test's store is dropped.
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    for (round, (status, body)) in answers.iter().enumerate() {
        assert_eq!(
            *status,
            StatusCode::SERVICE_UNAVAILABLE,
            "round {round}: {body}"
        );
        if round == 0 {
            assert!(
                body.contains(NOT_MADE) && !body.contains("may be closed"),
                "nothing was closed, so the cut says no more than that the write was not \
                 made: {body}"
            );
        } else {
            assert!(
                body.contains("so its mark was not written") && body.ends_with(FORCE_LEFT),
                "round {round}: the folder may be closed, and the cut says so: {body}"
            );
        }
    }
    let held = store.agent_path(&rig.karl()).await.unwrap();
    assert_eq!(
        (held.path, held.version, held.closed),
        (HeldPath::Hooks, 1, None)
    );
    assert_eq!(
        relay.seen(),
        ["hooks_force_close"; 3],
        "weaver-claude was asked the force-close each time and nothing after it"
    );
}

/// **`brief` and `changes` read the mark again before they list or lay**
/// (the Planner's review of #519; Spec 2.17): neither takes the agent's
/// reservation, so a force-close may commit after an ask's first read of
/// the mark. Both asks are kept at their first record, which comes after
/// that read, by a trigger of the test's that waits on an advisory lock
/// the test holds; ada's force-close commits meanwhile; let go, each
/// answers the closed line, the `brief` listing nothing and the `changes`
/// laying no `reference/facts.md`. Perturbations: take the second read out
/// of `brief`, and it lists the closed folder and answers its files; take
/// it out of `changes`, and the note is laid in the closed folder.
#[tokio::test]
async fn a_brief_and_a_changes_read_the_mark_again_before_they_list_or_lay() {
    const KEY: i64 = 5_190_002;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store().clone();
    rig.hooks().await;
    rig.leave_a_link();
    // The session's earlier ask, whose listing is the folder's baseline;
    // the folder then moves, so a later listing would write a row.
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
    std::fs::write(rig.folder().join("moved.py"), "x = 1\n").unwrap();
    let listings = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM hooks_turn")
            .fetch_one(&store.pool)
            .await
            .unwrap()
    };
    let listed = listings().await;
    for sql in [
        format!(
            "CREATE FUNCTION wwt_wait_at_the_first() RETURNS trigger LANGUAGE plpgsql AS \
             $$ BEGIN PERFORM pg_advisory_xact_lock({KEY}); RETURN NEW; END $$"
        ),
        "CREATE TRIGGER wwt_wait_at_the_first BEFORE INSERT ON audit FOR EACH ROW \
         WHEN (NEW.action IN ('hooks brief', 'hooks changes') AND NEW.answers IS NULL \
         AND NEW.refusal IS NULL) EXECUTE FUNCTION wwt_wait_at_the_first()"
            .to_owned(),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&store.pool)
            .await
            .unwrap();
    }
    let mut holder = store.pool.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    // `brief` comes at most once in two seconds (Spec 2.17).
    tokio::time::sleep(crate::hooks::LISTED_EVERY).await;
    let brief = rig.spawn_ask("brief", serde_json::json!({}));
    let changes = rig.spawn_ask("changes", serde_json::json!({}));
    // **Both asks wait at their first record**, past their first read.
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_locks l JOIN pg_database d ON d.oid = l.database \
             WHERE d.datname = current_database() AND l.locktype = 'advisory' AND NOT l.granted",
        )
        .fetch_one(&store.pool)
        .await
        .unwrap();
        if waiting == 2 {
            break;
        }
        assert!(
            tokio::time::Instant::now() < until,
            "the asks never reached their first records"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    // An act on the agent answered since either ask's own, so the
    // `changes` has something to say and would lay the note again.
    let first = store
        .audit_first(
            crate::store::audit::Principal::Server,
            crate::store::audit::Target::Agent(&rig.o.karl),
            "lay-schema",
        )
        .await
        .unwrap();
    store.audit_outcome(&first, true).await.unwrap();
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    drop(holder);
    match brief.await.unwrap() {
        Answer::Brief { text } => assert_eq!(text, notes::closed_line("karl")),
        other => panic!("{other:?}"),
    }
    match changes.await.unwrap() {
        Answer::Changes { text } => assert_eq!(text, notes::closed_line("karl")),
        other => panic!("{other:?}"),
    }
    assert_eq!(
        listings().await,
        listed,
        "the brief listed the closed folder"
    );
    assert!(
        !rig.folder().join("reference/facts.md").exists(),
        "the changes laid its note in the closed folder"
    );
}

/// **The remedy names the session and both grants at every site** (the
/// Planner's review of #519; Spec 2.17): the pages' text, the door's
/// refusal and its one line each say that the Claude Code session is ended
/// first, since one still running keeps the access it holds inside the
/// folder, and that the switch back is made by a person with the admin
/// grant and the operator grant on the agent, which `pre_checked` asks
/// beside the page's admin gate. None says an admin alone switches it.
#[test]
fn the_force_closes_remedy_names_the_session_and_both_grants() {
    let line = notes::closed_line("karl");
    for said in [
        crate::surfaces::agent_path::CLOSED_SAID,
        notes::FORCE_CLOSED,
        line.as_str(),
    ] {
        assert!(said.contains("first ends th"), "{said}");
        assert!(said.contains("Claude Code session"), "{said}");
        assert!(
            said.contains("a person with the admin grant and the operator grant on the agent"),
            "{said}"
        );
        assert!(!said.contains("an admin switches"), "{said}");
        assert!(said.contains("root's authority"), "{said}");
    }
}

/// **A force-close of a planted folder is refused, and the folder is
/// untouched** (the Planner's review of #519; Spec 2.17): a file Claude Code
/// would load stands in karl's folder, so the close's check refuses
/// `planted`, which is no reason of a force-close's. The answer gives the
/// service's sentence and says nothing was closed, which is known, since
/// the service refuses before its close; the folder stays open with its
/// default list, no mark is written, and `weaver-claude` is asked nothing
/// after. Perturbation: admit `planted` among the force-close's reasons in
/// `force_reason`, and the folder is closed.
#[tokio::test]
async fn a_force_close_of_a_planted_folder_is_refused_and_touches_nothing() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    std::fs::create_dir(rig.folder().join("loops")).unwrap();
    std::fs::write(rig.folder().join("loops").join("CLAUDE.md"), "planted\n").unwrap();
    let lists = || {
        (
            access_list(&rig.folder()),
            crate::claude::hooks_folder::default_list(&rig.folder()),
            access_list(&rig.folder().join("loops")),
        )
    };
    let before = lists();
    let relay = Relay::before(&rig);
    let (status, body) = rig.force_closing(&relay, 1).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        body.contains("(planted)")
            && body.contains("loops/CLAUDE.md")
            && body.ends_with("Nothing was closed."),
        "{body}"
    );
    assert_eq!(lists(), before, "the folder's access lists are untouched");
    assert!(opened(&rig), "the folder stays open to the hooks");
    assert!(rig.folder().join("loops").join("CLAUDE.md").exists());
    assert_eq!(relay.seen(), ["hooks_force_close"]);
    let store = rig.o.rig.store();
    assert_eq!(store.agent_path(&rig.karl()).await.unwrap().closed, None);
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada, "failed".to_owned())
        ]
    );
}

/// **A force-close at a stale version is refused before the service is
/// asked** (the Planner's review of #519; Spec 2.17): the page read
/// version 0 and the hooks hold karl at version 1, so the force-close is
/// refused stale under the reservation, its record `failed`, `weaver-claude`
/// never asked and the folder open. Perturbation: take the version's check
/// out of `force_closed`, and the service is asked and closes the folder
/// before the store's own check refuses the mark.
#[tokio::test]
async fn a_force_close_at_a_stale_version_is_refused_before_the_service_is_asked() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    rig.leave_a_link();
    let relay = Relay::before(&rig);
    let (status, body) = rig.force_closing(&relay, 0).await.unwrap();
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body, crate::store::admin::Refusal::Stale.to_string());
    assert!(relay.seen().is_empty(), "weaver-claude was asked nothing");
    assert!(opened(&rig), "the folder stays open to the hooks");
    let store = rig.o.rig.store();
    assert_eq!(store.agent_path(&rig.karl()).await.unwrap().closed, None);
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada, "failed".to_owned())
        ]
    );
}

/// **A `changes` under a force-close says its one line and lays nothing**
/// (the Planner's review of #519; Spec 2.17), whether or not anything moved
/// since the session's last ask: with nothing moved it is the mark at the
/// ask's first read that answers, where an unmarked agent is told nothing;
/// with an act answered since, the note is still not laid. Perturbation:
/// take the mark out of `changes`' first read, and the first `changes` says
/// nothing.
#[tokio::test]
async fn a_changes_under_a_force_close_says_its_one_line_and_lays_nothing() {
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    rig.hooks().await;
    rig.leave_a_link();
    assert!(matches!(rig.ask("brief").await, Answer::Brief { .. }));
    let (status, body) = rig.force_close_as(&rig.o.ada_session, 1).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let closed = Answer::Changes {
        text: notes::closed_line("karl"),
    };
    assert_eq!(rig.ask("changes").await, closed);
    let first = store
        .audit_first(
            crate::store::audit::Principal::Server,
            crate::store::audit::Target::Agent(&rig.o.karl),
            "lay-schema",
        )
        .await
        .unwrap();
    store.audit_outcome(&first, true).await.unwrap();
    // `changes` comes at most once in two seconds (Spec 2.17).
    tokio::time::sleep(crate::hooks::LISTED_EVERY).await;
    assert_eq!(rig.ask("changes").await, closed);
    assert!(!rig.folder().join("reference/facts.md").exists());
    assert!(!rig.folder().join("state").exists());
    let changes: Vec<String> = hooks_records(store)
        .await
        .into_iter()
        .filter(|r| r.2 == "hooks changes")
        .map(|r| r.3)
        .collect();
    assert_eq!(changes, ["first", "ok", "first", "ok"]);
}

/// **The mark's write checks the agent again** (the Planner's review of
/// #519; Spec 2.17): karl is retired after `weaver-claude` closed the folder
/// and before the mark's transaction, a write no reservation of the
/// agent's orders against a force-close. The transaction reads the
/// register again and refuses, so no retired agent is marked; the folder
/// is left closed and the answer says so. Perturbation: take the agent's
/// check out of `agent_path_force_close`, and the retired agent is marked.
#[tokio::test]
async fn a_force_close_checks_the_agent_again_at_its_mark() {
    use crate::surfaces::agent_path::FORCE_LEFT;
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    rig.hooks().await;
    rig.leave_a_link();
    let relay = Relay::before(&rig);
    relay.held.keep(1);
    let closing = rig.force_closing(&relay, 1);
    relay.held.arrival(1).await;
    assert!(!opened(&rig), "the service closed the folder");
    let (status, _, answer) = crate::admin_tests::send_as(
        &rig.o.rig.app,
        "POST",
        "/admin/agents/retire",
        Some(crate::admin_tests::form(&[("agent", &rig.o.karl)])),
        &rig.o.ada_session,
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    relay.held.release_one();
    let (status, body) = closing.await.unwrap();
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(
        body.starts_with("The force-close's mark was refused: no such agent in the register.")
            && body.ends_with(FORCE_LEFT),
        "{body}"
    );
    rig.left_closed_and_unmarked(&relay).await;
    let ada = Some(rig.o.ada.clone());
    assert_eq!(
        force_records(&rig).await,
        [
            (ada.clone(), "first".to_owned()),
            (ada, "failed".to_owned())
        ]
    );
}

/// **The mark's write checks the version, the path and the mark again**
/// (the Planner's review of #519; Spec 2.17), asked here of the store
/// alone, since no act of one server reaches these three past the
/// handler's own check: every writer of `agent_path` and of
/// `agent_path_closed`, a switch and a force-close, holds the agent's
/// reservation over its whole step, the force-close holds it from its
/// check to its commit, and a version's path never changes. They stand
/// for a write from outside the reservation, a second server on the store.
/// Each refuses with its own word and writes no row. Perturbations: take
/// the version's check out, and a stale write marks the newest version;
/// take the path's or the mark's out, and the store answers an error of
/// the table's own in place of the refusal.
#[tokio::test]
async fn the_force_closes_write_checks_the_version_the_path_and_the_mark_again() {
    use crate::store::admin::Refusal;
    use crate::store::audit::{PersonMethod, Principal, Target};
    use crate::store::hooks::{FORCE_CLOSE_ACTION, ForceRefusal};
    let Some(rig) = Rig::new(Who::Bea, known()).await else {
        return;
    };
    let store = rig.o.rig.store();
    let karl = rig.karl();
    let session: i64 = sqlx::query_scalar(
        "SELECT session_id FROM session WHERE person_id = $1 ORDER BY session_id DESC LIMIT 1",
    )
    .bind(&rig.o.ada)
    .fetch_one(&store.pool)
    .await
    .unwrap();
    let write = |read: i64| {
        let (karl, ada) = (karl.clone(), rig.o.ada.clone());
        async move {
            let first = store
                .audit_first(
                    Principal::Person {
                        person_id: &ada,
                        method: PersonMethod::Session,
                    },
                    Target::Agent(karl.as_str()),
                    FORCE_CLOSE_ACTION,
                )
                .await
                .unwrap();
            store
                .agent_path_force_close(&ada, session, &first, &karl, read, "not_a_file")
                .await
                .expect("the store answers a refusal, never an error")
        }
    };
    assert_eq!(write(0).await, Err(ForceRefusal::NotHooks));
    rig.hooks().await;
    assert_eq!(write(0).await, Err(ForceRefusal::Admin(Refusal::Stale)));
    assert_eq!(store.agent_path(&karl).await.unwrap().closed, None);
    assert_eq!(write(1).await, Ok(()));
    assert_eq!(write(1).await, Err(ForceRefusal::Already));
    let marks: i64 = sqlx::query_scalar("SELECT count(*) FROM agent_path_closed")
        .fetch_one(&store.pool)
        .await
        .unwrap();
    assert_eq!(marks, 1);
}
