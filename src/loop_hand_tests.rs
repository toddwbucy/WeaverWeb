//! conforms: web-a-draft-is-written-by-hand-only-over-the-bytes-shown
//! conforms: web-a-drafts-file-names-who-last-wrote-it
//!
//! **A step's code and its test by hand** (Spec 6.3; the operator's
//! rulings 2 and 3 of 2026-12-12): the draft page read through two `read`
//! asks, a save through the `write` ask over the digest shown, a file
//! changed since answered 409 with it as it stands, the test run and
//! recorded only against the head version's own files, and who last wrote
//! each file named from the server's own records. The services are one
//! fake at its socket keeping the files in memory; no test starts a
//! service, Claude Code or a Python.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::http::{StatusCode, header};
use base64::Engine;

use crate::admin_tests::send_as;
use crate::claude::asks::{Answer, TestState};
use crate::claude::client::Client;
use crate::claude::fixtures::sha256;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::loop_object_surface_tests::{LEGS, step_drawn, url_encoded};
use crate::loop_tests::decoded;
use crate::store::AgentId;
use crate::store::draft_write::LastWriter;
use crate::surfaces::loop_hand::{
    CHANGED_OUTSIDE, DRAFT_REFUSED_ACTION, NO_FILE_YET, NO_STEP_DRAWN, NOT_A_VERSIONS,
};
use crate::verbs_tests::{Operated, operated};

/// The files the fake keeps, by path in the agent's folder.
#[derive(Clone, Default)]
struct Drafts {
    files: Arc<Mutex<HashMap<String, String>>>,
    /// Where set, a write is answered with this digest, not the text's.
    lie: Arc<Mutex<Option<String>>>,
    /// The runner's answer to `test`.
    tested: Arc<Mutex<Option<Answer>>>,
}

impl Drafts {
    fn put(&self, path: &str, text: &str) {
        self.files
            .lock()
            .unwrap()
            .insert(path.to_owned(), text.to_owned());
    }

    fn get(&self, path: &str) -> Option<String> {
        self.files.lock().unwrap().get(path).cloned()
    }

    /// One ask answered as the two services would, over the kept files.
    fn answer(&self, line: &str) -> String {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        let path = asked["path"].as_str().unwrap_or_default().to_owned();
        let refused = |word: &str, message: &str| {
            serde_json::json!({"refused": {"word": word, "message": message}}).to_string()
        };
        match asked["ask"].as_str() {
            Some("read") => match self.get(&path) {
                Some(text) => serde_json::json!({"file": {
                    "path": path, "size": text.len(),
                    "bytes": base64::engine::general_purpose::STANDARD.encode(&text),
                }})
                .to_string(),
                None => refused("not_found", "no file stands at that path"),
            },
            Some("write") => {
                let text = asked["text"].as_str().unwrap().to_owned();
                let expected = asked["expected"].as_str().unwrap();
                let previous = self.get(&path).map(|t| sha256(t.as_bytes()));
                let holds = match &previous {
                    None => expected == "absent",
                    Some(now) => expected == now,
                };
                if !holds {
                    return refused("changed", "the file changed since it was shown");
                }
                let sha = self
                    .lie
                    .lock()
                    .unwrap()
                    .clone()
                    .unwrap_or_else(|| sha256(text.as_bytes()));
                let size = text.len();
                self.put(&path, &text);
                serde_json::json!({"written": {
                    "path": path, "size": size, "sha256": sha, "previous": previous,
                }})
                .to_string()
            }
            Some("test") => {
                serde_json::to_string(self.tested.lock().unwrap().as_ref().unwrap()).unwrap()
            }
            _ => panic!("an ask the fake does not answer: {line}"),
        }
    }
}

/// The rig, ada holding admin and, where `operator`, operator on karl; the
/// drafts' paths mounted with Claude Code's column off.
async fn rigged(operator: bool, drafts: &Drafts) -> Option<(Operated, axum::Router, Fake)> {
    let o = operated(&["show"]).await?;
    if operator {
        let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
        assert!(granted.ok, "{}", granted.value);
    }
    let answering = drafts.clone();
    let fake = Fake::start(move |line| answering.answer(line)).await;
    let app = o
        .rig
        .with_drafts(Client::new(fake.socket.clone(), fake.socket.clone()));
    Some((o, app, fake))
}

fn page_path(o: &Operated) -> String {
    format!("/agents/{}/loop/drafts/put_turn", o.karl)
}

async fn get(app: &axum::Router, o: &Operated, path: &str) -> (StatusCode, String) {
    let (status, _, body) = send_as(app, "GET", path, None, &o.ada_session).await;
    (status, decoded(&body))
}

async fn save(
    app: &axum::Router,
    o: &Operated,
    file: &str,
    expected: &str,
    text: &str,
) -> (StatusCode, Option<String>, String) {
    let body = format!("file={file}&expected={expected}&text={}", url_encoded(text));
    let (status, headers, body) =
        send_as(app, "POST", &page_path(o), Some(body), &o.ada_session).await;
    let location = headers
        .get(header::LOCATION)
        .map(|l| l.to_str().unwrap().to_owned());
    (status, location, decoded(&body))
}

/// The person's saves recorded: path, digest, previous, bytes, person.
async fn writes(o: &Operated) -> Vec<(String, String, Option<String>, i32, String)> {
    sqlx::query_as(
        "SELECT path, sha256, previous, bytes, person_id FROM draft_write ORDER BY written_at",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap()
}

/// **A first save makes the file, and the page names who wrote it**: both
/// files shown absent; the code saved as `absent`, its browser line breaks
/// folded to line feeds; the write recorded with the person and the
/// digest, its ask's row naming the text's digest and length and never
/// the text; the page read again names the person.
///
/// Perturbation (measured 2026-12-12): drop the fold of CRLF, and the save
/// is refused for its carriage returns.
#[tokio::test]
async fn a_first_save_makes_the_file_and_the_page_names_its_writer() {
    let drafts = Drafts::default();
    let Some((o, app, fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let (status, page) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert_eq!(page.matches(NO_FILE_YET).count(), 2, "{page}");
    assert_eq!(
        page.matches(r#"name="expected" value="absent""#).count(),
        2,
        "{page}"
    );

    let (status, location, said) = save(
        &app,
        &o,
        "wire",
        "absent",
        "def put_turn(board, text):\r\n    pass\r\n",
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    assert_eq!(location, Some(format!("{}#wire", page_path(&o))));
    let text = "def put_turn(board, text):\n    pass\n";
    assert_eq!(drafts.get("put_turn.py").as_deref(), Some(text));
    assert_eq!(
        writes(&o).await,
        vec![(
            "put_turn.py".to_owned(),
            sha256(text.as_bytes()),
            None,
            text.len() as i32,
            o.ada.clone(),
        )]
    );
    let (ask_agent, expected, text_sha, text_bytes): (String, String, String, i32) =
        sqlx::query_as(
            "SELECT agent_id, expected, text_sha256, text_bytes FROM claude_ask WHERE ask = 'write'",
        )
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap();
    assert_eq!(
        (ask_agent, expected, text_sha, text_bytes),
        (
            o.karl.clone(),
            "absent".to_owned(),
            sha256(text.as_bytes()),
            text.len() as i32
        )
    );

    let (status, page) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Last written: saved here by ada, "), "{page}");
    assert!(page.contains(&sha256(text.as_bytes())), "{page}");
    assert_eq!(
        page.matches(NO_FILE_YET).count(),
        1,
        "the test stands not yet"
    );
    let reads = fake
        .seen()
        .iter()
        .filter(|l| l.contains(r#""ask":"read""#))
        .count();
    assert_eq!(reads, 4, "each page reads both files");
}

/// **A file changed since it was shown is never overwritten unseen**: a
/// save over the digest the page showed, the file since written outside
/// Weaver Web, answers 409 with the file as it stands and the person's
/// text beside it, nothing written and nothing recorded; the person's text
/// saved over the file as it stands then lands.
///
/// Perturbation (measured 2026-12-12): answer a `changed` refusal 422 as
/// the service's other refusals, and the conflict draws nothing.
#[tokio::test]
async fn a_file_changed_since_shown_is_answered_409_with_it_as_it_stands() {
    let drafts = Drafts::default();
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    drafts.put("put_turn.py", "shown = 1\n");
    let (_, page) = get(&app, &o, &page_path(&o)).await;
    assert!(page.contains(CHANGED_OUTSIDE), "{page}");
    let shown = sha256(b"shown = 1\n");
    assert!(page.contains(&format!(r#"value="{shown}""#)), "{page}");

    drafts.put("put_turn.py", "since = 2\n");
    let (status, _, page) = save(&app, &o, "wire", &shown, "mine = 3\n").await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(
        page.contains("Your text for put_turn.py, not saved"),
        "{page}"
    );
    assert!(page.contains("mine = 3"), "{page}");
    assert!(page.contains("since = 2"), "{page}");
    let since = sha256(b"since = 2\n");
    assert!(page.contains(&format!(r#"value="{since}""#)), "{page}");
    assert_eq!(drafts.get("put_turn.py").as_deref(), Some("since = 2\n"));
    assert!(writes(&o).await.is_empty());

    let (status, _, said) = save(&app, &o, "wire", &since, "mine = 3\n").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    assert_eq!(drafts.get("put_turn.py").as_deref(), Some("mine = 3\n"));
    assert_eq!(writes(&o).await[0].2, Some(since));
    let (_, page) = get(&app, &o, &page_path(&o)).await;
    assert!(page.contains("Last written: saved here by ada, "), "{page}");

    // Written outside again: the person's save names other bytes.
    drafts.put("put_turn.py", "outside = 4\n");
    let (_, page) = get(&app, &o, &page_path(&o)).await;
    assert!(page.contains(CHANGED_OUTSIDE), "{page}");
    assert!(!page.contains("saved here by"), "{page}");
}

/// **Code needs a drawn step, and the drafts need `operator`**: a name no
/// step bears is refused 422 before any ask, read or write; a person
/// with no grant answers as for an unknown agent (404), and one holding
/// `observer` alone is refused 403, each with one refusal record and no
/// ask;
/// a name not of a step's shape is 400.
#[tokio::test]
async fn a_draft_needs_a_drawn_step_and_operator() {
    let drafts = Drafts::default();
    let Some((o, app, fake)) = rigged(true, &drafts).await else {
        return;
    };
    let (status, said) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, NO_STEP_DRAWN)
    );
    let (status, _, said) = save(&app, &o, "wire", "absent", "x = 1\n").await;
    assert_eq!(
        (status, said.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, NO_STEP_DRAWN)
    );
    for bad in ["Put_Turn", "gate", "a-b"] {
        let (status, _) = get(&app, &o, &format!("/agents/{}/loop/drafts/{bad}", o.karl)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert!(fake.seen().is_empty(), "nothing was asked");

    let drafts = Drafts::default();
    let Some((o, app, fake)) = rigged(false, &drafts).await else {
        return;
    };
    // The grant is read before the name, so no step need stand. No grant
    // answers as an unknown agent; `observer` alone is refused 403.
    let (status, _) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let granted = host::grant_add(o.rig.store(), &o.ada, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, _, _) = save(&app, &o, "wire", "absent", "x = 1\n").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(fake.seen().is_empty(), "nothing was asked");
    let refusals: i64 =
        sqlx::query_scalar("SELECT count(*) FROM audit WHERE action = $1 AND refusal IS NOT NULL")
            .bind(DRAFT_REFUSED_ACTION)
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap();
    assert_eq!(refusals, 2, "one record each");
}

/// **Only text is offered for editing**: a file holding a NUL is shown
/// with its digest and without an editor, so no save empties it unseen;
/// the other file of the pair keeps its editor.
///
/// Perturbation (measured 2026-12-12): offer an editor for a file that is
/// not text, and its form stands.
#[tokio::test]
async fn a_file_that_is_not_text_is_offered_no_editor() {
    let drafts = Drafts::default();
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    drafts.put("test_put_turn.py", "binary\0bytes\n");
    let (status, page) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("it is not text"), "{page}");
    assert!(page.contains(&sha256(b"binary\0bytes\n")), "{page}");
    assert!(!page.contains(r#"name="file" value="test""#), "{page}");
    assert!(page.contains(r#"name="file" value="wire""#), "{page}");
}

/// **A save whose answer names other bytes records no person**: the write
/// stands, since the service made it, but the record names only bytes the
/// person sent.
#[tokio::test]
async fn a_write_answered_with_other_bytes_records_no_person() {
    let drafts = Drafts::default();
    *drafts.lie.lock().unwrap() = Some("0".repeat(64));
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let (status, _, said) = save(&app, &o, "test", "absent", "import put_turn\n").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    assert!(writes(&o).await.is_empty());
}

/// **The drafts' paths stand with Claude Code's column off, and the
/// column's do not**: the draft page answers, the column's page and the
/// ask path answer 404, and the board links a drawn step to its draft
/// page and offers its pair's save as its object.
#[tokio::test]
async fn the_drafts_paths_stand_with_the_column_off() {
    let drafts = Drafts::default();
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let (status, _) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = get(&app, &o, "/admin/claude-code").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) =
        crate::claude_code_tests::ask(&app, r#"{"ask":"status"}"#, &o.ada_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let sketch: String =
        sqlx::query_scalar("SELECT sketch_id FROM loop_sketch WHERE name = 'put_turn'")
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap();
    let (status, board) = get(
        &app,
        &o,
        &format!("/agents/{}/loop?object={sketch}", o.karl),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{board}");
    assert!(
        board.contains(&format!(
            r#"<a href="/agents/{}/loop/drafts/put_turn">Write its code and test by hand</a>"#,
            o.karl
        )),
        "{board}"
    );
    assert!(
        board.contains("Save put_turn.py and test_put_turn.py as put_turn"),
        "the pair is saved as its object with the column off: {board}"
    );
}

/// **A write is the draft page's own ask**: posted to the ask path with
/// the column on, it is refused 400 and nothing is dialed, so every
/// person's write passes the drawn step's check and leaves its record.
#[tokio::test]
async fn the_ask_path_refuses_a_write() {
    let drafts = Drafts::default();
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let answering = drafts.clone();
    let fake = Fake::start(move |line| answering.answer(line)).await;
    let app = o
        .rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()));
    let body = serde_json::json!({
        "ask": "write", "agent": o.karl, "path": "put_turn.py", "text": "x\n", "expected": "absent",
    })
    .to_string();
    let (status, _, said) = crate::claude_code_tests::ask(&app, &body, &o.ada_session).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{said}");
    assert!(fake.seen().is_empty());
}

/// **A test from the page is recorded only against the head's own
/// files**: with no object saved, nothing is recorded and the page says
/// so; with the head saved over other bytes, nothing either; with the
/// drafts the head's own, the pass is recorded against it.
///
/// Perturbation (measured 2026-12-12): record against the head whatever
/// the digests, and the second test records a row.
#[tokio::test]
async fn a_test_from_the_page_is_recorded_only_against_the_heads_own_files() {
    use crate::store::loop_object::NewObject;
    let drafts = Drafts::default();
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let (python, test) = (
        "def put_turn(board, text):\n    pass\n",
        "import put_turn\n",
    );
    drafts.put("put_turn.py", python);
    drafts.put("test_put_turn.py", test);
    let answer = |python: &str| Answer::Tested {
        draft: "put_turn".to_owned(),
        state: TestState::Passed,
        exit: Some(0),
        millis: 90,
        output: "ok\n".to_owned(),
        output_bytes: 3,
        python: Some("3.12".to_owned()),
        wire_sha256: Some(sha256(python.as_bytes())),
        test_sha256: Some(sha256(test.as_bytes())),
    };
    *drafts.tested.lock().unwrap() = Some(answer(python));
    let path = format!("{}/test", page_path(&o));
    let tests = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM loop_object_test")
            .fetch_one(&o.rig.store().pool)
            .await
            .unwrap()
    };
    let (status, _, page) = send_as(&app, "POST", &path, Some(String::new()), &o.ada_session).await;
    let page = decoded(&page);
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(
        page.contains("No object put_turn is saved yet, so nothing was recorded"),
        "{page}"
    );
    assert_eq!(tests().await, 0);

    let karl: AgentId = o.karl.parse().unwrap();
    let card = crate::store::loop_object_tests::card("none");
    let other = NewObject {
        name: "put_turn",
        card: &card,
        python: "def put_turn(board, text):\n    return\n",
        test,
        prompt_sha256: None,
    };
    crate::store::loop_object_tests::save(o.rig.store(), &o.ada, &karl, 0, &other).await;
    let (_, _, page) = send_as(&app, "POST", &path, Some(String::new()), &o.ada_session).await;
    assert!(decoded(&page).contains(NOT_A_VERSIONS));
    assert_eq!(tests().await, 0);

    let own = NewObject { python, ..other };
    crate::store::loop_object_tests::save(o.rig.store(), &o.ada, &karl, 1, &own).await;
    let (_, _, page) = send_as(&app, "POST", &path, Some(String::new()), &o.ada_session).await;
    assert!(
        decoded(&page).contains("Recorded against put_turn version 2."),
        "{}",
        decoded(&page)
    );
    assert_eq!(tests().await, 1);
}

/// **A column turn's files name the turn**: the bytes a turn's run listed
/// are said written by that turn; bytes no record names are said changed
/// outside Weaver Web.
#[tokio::test]
async fn a_column_turns_files_name_the_turn() {
    use crate::claude_column_tests::{post_turn, rigged_testing};
    use crate::claude_conversation_tests::{Turns, ended};
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec!["put_turn.py"];
    let Some((o, app, _claude, _tester)) = rigged_testing(&turns, |_| String::new()).await else {
        return;
    };
    post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    ended(o.rig.store(), 1).await;
    let karl: AgentId = o.karl.parse().unwrap();
    // The fake lists every file at the digest "ab".
    let writer = o
        .rig
        .store()
        .draft_last_writer(&karl, "put_turn.py", "ab")
        .await
        .unwrap();
    assert!(
        matches!(writer, LastWriter::Turn { sequence: 1, .. }),
        "{writer:?}"
    );
    for (path, sha) in [("put_turn.py", "cd"), ("test_put_turn.py", "ab")] {
        assert_eq!(
            o.rig
                .store()
                .draft_last_writer(&karl, path, sha)
                .await
                .unwrap(),
            LastWriter::Outside,
            "{path}"
        );
    }
}
