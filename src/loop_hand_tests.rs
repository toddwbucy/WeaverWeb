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
use crate::page_words::decoded;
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
    /// Where set, a write is refused with this word; `no_write` answers
    /// it with a file, not a write.
    refuse: Arc<Mutex<Option<&'static str>>>,
    /// While set, a read is answered with a line that is not an answer.
    reads_fail: Arc<Mutex<bool>>,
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
            Some("read") if *self.reads_fail.lock().unwrap() => "not an answer".to_owned(),
            Some("write") if self.refuse.lock().unwrap().is_some() => {
                match self.refuse.lock().unwrap().unwrap() {
                    "no_write" => serde_json::json!({"file": {
                        "path": path, "size": 0, "bytes": "",
                    }})
                    .to_string(),
                    "mute" => "not an answer".to_owned(),
                    word => refused(word, "the file could not be written"),
                }
            }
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

    // Changed to bytes the page cannot edit: the text is kept read-only.
    drafts.put("put_turn.py", "since\0 = 2\n");
    let (status, _, page) = save(&app, &o, "wire", &shown, "mine = 3\n").await;
    assert_eq!(status, StatusCode::CONFLICT, "{page}");
    assert!(page.contains("mine = 3"), "{page}");
    assert!(page.contains("shown read-only"), "{page}");
    assert!(!page.contains("Save your text over put_turn.py"), "{page}");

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
    assert!(page.contains("a carriage return or a NUL"), "{page}");
    assert!(page.contains(&sha256(b"binary\0bytes\n")), "{page}");
    assert!(!page.contains(r#"name="file" value="test""#), "{page}");
    assert!(page.contains(r#"name="file" value="wire""#), "{page}");

    // A carriage return, which a save would fold unseen, is offered no
    // editor either.
    drafts.put("put_turn.py", "a = 1\r\nb = 2\n");
    let (_, page) = get(&app, &o, &page_path(&o)).await;
    assert!(!page.contains(r#"name="file" value="wire""#), "{page}");
    drafts.put("test_put_turn.py", &"\u{ff}".repeat(3));
    let (_, page) = get(&app, &o, &page_path(&o)).await;
    assert!(
        page.contains(r#"name="file" value="test""#),
        "UTF-8 text keeps its editor: {page}"
    );
}

/// **A save that wrote nothing keeps the person's text**: refused by the
/// service (422), answered with no write (502), and with the files' reads
/// then failing too, the page draws the text, savable over the file as it
/// stands where its editor stands; nothing is recorded.
///
/// Perturbation (measured 2026-12-12): answer the service's other
/// refusals as plain text, as before the round on #440, and the text is
/// gone.
#[tokio::test]
async fn a_save_that_wrote_nothing_keeps_the_persons_text() {
    let drafts = Drafts::default();
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;

    *drafts.refuse.lock().unwrap() = Some("failed");
    let (status, _, page) = save(&app, &o, "wire", "absent", "kept = 1\n").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(
        page.contains("Your text for put_turn.py, not saved"),
        "{page}"
    );
    assert!(page.contains("kept = 1"), "{page}");
    assert!(page.contains("refused the save (failed)"), "{page}");
    assert!(page.contains("Save your text over put_turn.py"), "{page}");

    *drafts.refuse.lock().unwrap() = Some("no_write");
    let (status, _, page) = save(&app, &o, "wire", "absent", "kept = 2\n").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(page.contains("kept = 2"), "{page}");
    assert!(page.contains("nothing is known to be saved"), "{page}");

    *drafts.reads_fail.lock().unwrap() = true;
    *drafts.refuse.lock().unwrap() = Some("failed");
    let (status, _, page) = save(&app, &o, "wire", "absent", "kept = 3\n").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{page}");
    assert!(page.contains("kept = 3"), "{page}");
    assert!(page.contains("could not be read again"), "{page}");
    assert!(page.contains("shown read-only"), "{page}");
    assert!(writes(&o).await.is_empty());
    assert_eq!(drafts.get("put_turn.py"), None);
}

/// **A save without an answer keeps the person's text** (#701): where the
/// service was asked and gave no answer that can be read, the page says that the
/// file may have been written, and where it could not be reached, that nothing
/// was saved. The text is on the page both times.
#[tokio::test]
async fn a_save_without_an_answer_keeps_the_persons_text() {
    use crate::surfaces::loop_hand::{NOT_SENT, SENT_NO_ANSWER};
    let drafts = Drafts::default();
    let Some((o, app, fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    *drafts.refuse.lock().unwrap() = Some("mute");
    let (status, _, page) = save(&app, &o, "wire", "absent", "kept = 4\n").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(page.contains("kept = 4"), "{page}");
    assert!(page.contains(SENT_NO_ANSWER), "{page}");
    assert!(page.contains("Save your text over put_turn.py"), "{page}");

    drop(fake);
    let (status, _, page) = save(&app, &o, "wire", "absent", "kept = 5\n").await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(page.contains("kept = 5"), "{page}");
    assert!(page.contains(NOT_SENT), "{page}");
    assert!(!page.contains(SENT_NO_ANSWER), "{page}");
}

/// **A person whose `operator` ended while a save ran gets the refusal that
/// the page itself gives, and no file** (Spec 6.3; #398's class): the grant
/// is taken away as the service answers the write.
///
/// Perturbation: in `loop_hand::both_read`, admit nobody again as the page is
/// drawn, and it holds the file's text.
#[tokio::test(flavor = "multi_thread")]
async fn a_grant_ended_during_a_save_shows_no_file() {
    let drafts = Drafts::default();
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let answering = drafts.clone();
    let (store, ada, karl) = (o.rig.store().clone(), o.ada.clone(), o.karl.clone());
    let fake = Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        if asked["ask"] == "write" {
            let removed = tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(host::grant_remove(
                    &store,
                    &ada,
                    "operator",
                    Some(&karl),
                    None,
                ))
            });
            assert!(removed.ok, "{}", removed.value);
        }
        answering.answer(line)
    })
    .await;
    let app = o
        .rig
        .with_drafts(Client::new(fake.socket.clone(), fake.socket.clone()));
    step_drawn(&o, "put_turn", LEGS).await;
    drafts.put("put_turn.py", "standing = 1\n");

    *drafts.refuse.lock().unwrap() = Some("failed");
    let (status, _, page) = save(&app, &o, "wire", "absent", "kept = 1\n").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{page}");
    assert!(!page.contains("standing = 1"), "{page}");
}

/// **A save made while a column turn runs is the person's, never the
/// turn's**: while the turn runs, bytes no record names are said to be
/// its, running; a person's save meanwhile is named theirs; and at the
/// turn's end the file is taken out of the turn's files, so no test runs
/// after it for the pair and the page still names the person.
///
/// Perturbations (measured 2026-12-12): name no running turn, and the
/// bytes read as changed outside; keep the turn's files whole, and the
/// person's file is listed as the turn's.
#[tokio::test]
async fn a_save_while_a_turn_runs_is_the_persons() {
    use crate::claude_column_tests::{post_turn, rigged_testing};
    use crate::claude_conversation_tests::{Turns, ended};
    let turns = Turns::new();
    *turns.files.lock().unwrap() = vec!["put_turn.py", "test_put_turn.py"];
    *turns.hold.lock().unwrap() = true;
    let Some((o, app, _claude, _tester)) =
        rigged_testing(&turns, |line| panic!("no test runs after the turn: {line}")).await
    else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    post_turn(
        &app,
        &o.karl,
        &[("message", "Draft put_turn."), ("context", "")],
        &o.ada_session,
    )
    .await;
    let karl: AgentId = o.karl.parse().unwrap();
    let mine = sha256(b"mine = 1\n");
    let writer = o
        .rig
        .store()
        .draft_last_writer(&karl, "put_turn.py", &mine)
        .await
        .unwrap();
    assert!(
        matches!(writer, LastWriter::Running { sequence: 1, .. }),
        "{writer:?}"
    );

    let (status, _, said) = save(&app, &o, "wire", "absent", "mine = 1\n").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    *turns.digest.lock().unwrap() = Some(mine.clone());
    *turns.hold.lock().unwrap() = false;
    ended(o.rig.store(), 1).await;

    let files: serde_json::Value = sqlx::query_scalar("SELECT files FROM claude_turn_end")
        .fetch_one(&o.rig.store().pool)
        .await
        .unwrap();
    let paths: Vec<&str> = files
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, ["test_put_turn.py"], "{files}");
    let writer = o
        .rig
        .store()
        .draft_last_writer(&karl, "put_turn.py", &mine)
        .await
        .unwrap();
    assert!(
        matches!(writer, LastWriter::Person { ref name, .. } if name == "ada"),
        "{writer:?}"
    );
    let writer = o
        .rig
        .store()
        .draft_last_writer(&karl, "test_put_turn.py", &mine)
        .await
        .unwrap();
    assert!(
        matches!(writer, LastWriter::Turn { sequence: 1, .. }),
        "{writer:?}"
    );
}

/// **A person's save names only its own write ask's facts**: for a write
/// whose answer named other bytes, so no row was recorded, the database
/// takes a `draft_write` row of exactly that ask's agent, path, digest,
/// size and person, and refuses one naming any other, or naming a read's
/// ask; and the page's reads name the agent whose folder they read.
///
/// Perturbation (measured 2026-12-12): drop the composite reference from
/// migration `0071`, and a row naming a read's ask is taken.
#[tokio::test]
async fn a_draft_write_row_names_only_its_own_writes_facts() {
    let drafts = Drafts::default();
    let Some((o, app, _fake)) = rigged(true, &drafts).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    *drafts.lie.lock().unwrap() = Some(sha256(b"other bytes\n"));
    let (status, _, said) = save(&app, &o, "wire", "absent", "x = 1\n").await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{said}");
    assert!(writes(&o).await.is_empty());
    let (status, _) = get(&app, &o, &page_path(&o)).await;
    assert_eq!(status, StatusCode::OK);
    let pool = &o.rig.store().pool;
    let reads: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM claude_ask WHERE ask = 'read' AND agent_id::text = $1",
    )
    .bind(&o.karl)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(reads, 2);
    let (write_ask,): (String,) =
        sqlx::query_as("SELECT ask_id FROM claude_ask WHERE ask = 'write'")
            .fetch_one(pool)
            .await
            .unwrap();
    let (read_ask,): (String,) =
        sqlx::query_as("SELECT ask_id FROM claude_ask WHERE ask = 'read' LIMIT 1")
            .fetch_one(pool)
            .await
            .unwrap();
    let insert = |ask: String, path: &'static str, digest: String, bytes: i32| {
        sqlx::query(
            "INSERT INTO draft_write (ask_id, agent_id, path, sha256, bytes, person_id) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(ask)
        .bind(o.karl.clone())
        .bind(path)
        .bind(digest)
        .bind(bytes)
        .bind(o.ada.clone())
        .execute(pool)
    };
    let (sha, other) = (sha256(b"x = 1\n"), sha256(b"y\n"));
    for (ask, path, digest, bytes) in [
        (&read_ask, "put_turn.py", &sha, 6),
        (&write_ask, "put_turn.py", &other, 6),
        (&write_ask, "put_turn.py", &sha, 7),
        (&write_ask, "test_put_turn.py", &sha, 6),
    ] {
        let inserted = insert(ask.clone(), path, digest.clone(), bytes).await;
        assert!(inserted.is_err(), "{ask} {path} {digest} {bytes}");
    }
    insert(write_ask, "put_turn.py", sha, 6)
        .await
        .expect("the write ask's own facts are taken");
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
/// column's do not**: the draft page answers, and the column's page and
/// its stop post answer 404.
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
    let form = crate::admin_tests::form(&[("run", "cr-0123456789abcdef")]);
    let uri = "/admin/claude-code/stop";
    let (status, _, _) =
        crate::admin_tests::send_as(&app, "POST", uri, Some(form), &o.ada_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// **A write is the draft page's own ask**: no path takes an ask as JSON,
/// so with the column on a write posted as one answers 404 and nothing is
/// dialed, and every person's write passes the drawn step's check and
/// leaves its record.
#[tokio::test]
async fn no_path_takes_an_ask_as_json_and_a_long_path_is_read() {
    let drafts = Drafts::default();
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let granted =
        crate::host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let answering = drafts.clone();
    let fake = Fake::start(move |line| answering.answer(line)).await;
    let app = o
        .rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()));
    let body = serde_json::json!({
        "ask": "write", "agent": o.karl, "path": "put_turn.py", "text": "x\n", "expected": "absent",
    })
    .to_string();
    let uri = "/admin/claude-code/ask";
    let (status, _, said) =
        crate::admin_tests::send_as(&app, "POST", uri, Some(body), &o.ada_session).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{said}");
    assert!(fake.seen().is_empty());

    // **A read of a long path is recorded and answered** (the self-check
    // of 2026-12-12): the write's key holds a write's path alone, so a
    // 4,000-byte path that does not compress never meets an index entry's
    // bound. Perturbation (measured 2026-12-12): key the path of every
    // ask, and the read answers 500 with no row.
    let mut seed = [0u8; 3000];
    getrandom::fill(&mut seed).unwrap();
    let long: String =
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(seed)[..4000].to_owned();
    let form = crate::admin_tests::form(&[("path", &long), ("agent", &o.karl)]);
    let uri = "/admin/claude-code/read";
    let (status, _, said) =
        crate::admin_tests::send_as(&app, "POST", uri, Some(form), &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let recorded: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM claude_ask WHERE ask = 'read' AND path = $1 AND agent_id::text = $2",
    )
    .bind(&long)
    .bind(&o.karl)
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap();
    assert_eq!(recorded, 1);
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
    crate::store::test_rows::save(o.rig.store(), &o.ada, &karl, 0, &other).await;
    let (_, _, page) = send_as(&app, "POST", &path, Some(String::new()), &o.ada_session).await;
    assert!(decoded(&page).contains(NOT_A_VERSIONS));
    assert_eq!(tests().await, 0);

    let own = NewObject { python, ..other };
    crate::store::test_rows::save(o.rig.store(), &o.ada, &karl, 1, &own).await;
    let (_, _, page) = send_as(&app, "POST", &path, Some(String::new()), &o.ada_session).await;
    assert!(
        decoded(&page).contains("Recorded against put_turn version 2."),
        "{}",
        decoded(&page)
    );
    assert_eq!(tests().await, 1);
}
