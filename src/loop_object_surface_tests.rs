//! conforms: web-a-draft-pair-is-saved-as-an-object-only-where-its-asks-are-its-legs
//! conforms: web-an-objects-pass-is-recorded-only-against-its-own-files
//! conforms: web-code-needs-a-drawn-step-for-a-new-save
//!
//! **A draft pair saved as an object, and its test run** (Spec 6.3; the
//! checkpoint's act C2): the pair read through `weaver-claude`'s `read`
//! asks, the run that wrote it read through `run` for the prompt's digest,
//! the Python scanned against the card's legs, the object saved at its
//! head; the test asked of `weaver-wire-test` and recorded only against
//! the version's own files; each refused with no ask where the person
//! holds no `operator`. The services are one fake at its socket; no test
//! starts a service, Claude Code or a Python.

use std::sync::Arc;

use axum::http::StatusCode;
use base64::Engine;

use crate::admin_tests::send_as;
use crate::claude::asks::{Answer, RunState, TestState, Written};
use crate::claude::client::Client;
use crate::claude::fixtures::sha256;
use crate::claude_code_tests::Fake;
use crate::host;
use crate::page_words::decoded;
use crate::store::AgentId;
use crate::store::loop_object::LoopObject;
use crate::verbs_tests::{Operated, operated};

pub(crate) const PYTHON: &str = "import weaver_board\n\ndef put_turn(board, text):\n    board.fullness()\n    board.turn([{\"role\": \"user\", \"content\": [{\"type\": \"text\", \"text\": text}]}])\n";

pub(crate) const TEST: &str = "import fake_harness\nimport put_turn\n\nr = fake_harness.run_pass(put_turn.put_turn, \"hello\")\nassert r.ended_by == \"end\", r\n";

/// The legs the form declares for [`PYTHON`]: a read of the room, then the
/// turn's two asks, its decode and the end.
pub(crate) const LEGS: &str = "always | read | room | fullness | none\nalways | put | turn | decode | the turn's text\nalways | end | pass | end | none";

/// The run that wrote the pair, and the prompt's digest it answers.
pub(crate) const RUN: &str = "cr-0123456789abcdef";
const PROMPT: &str = "9e8d7c6b5a49382716051f2e3d4c5b6a798897a6b5c4d3e2f1001f2e3d4c5b6a";

/// What the fake answers.
struct Answers {
    python: String,
    test: String,
    /// The run's answer to `run`.
    run: Option<Answer>,
    /// The runner's answer to `test`.
    tested: Option<Answer>,
}

impl Answers {
    fn of(python: &str) -> Answers {
        Answers {
            python: python.to_owned(),
            test: TEST.to_owned(),
            run: Some(written(
                &[("put_turn.py", python), ("test_put_turn.py", TEST)],
                true,
            )),
            tested: None,
        }
    }
}

/// A run's answer that wrote `files`, naming the prompt's digest where
/// `prompt` is true.
pub(crate) fn written(files: &[(&str, &str)], prompt: bool) -> Answer {
    Answer::Run {
        run: RUN.to_owned(),
        state: RunState::Done,
        exit: Some(0),
        files: files
            .iter()
            .map(|(path, text)| Written {
                path: (*path).to_owned(),
                size: text.len() as u64,
                sha256: Some(sha256(text.as_bytes())),
            })
            .collect(),
        prompt_sha256: prompt.then(|| PROMPT.to_owned()),
        events: Vec::new(),
        events_next: 0,
        events_dropped: 0,
    }
}

/// A runner's answer of `state` on the files whose texts are given.
pub(crate) fn tested(state: TestState, exit: i32, python: Option<&str>, test: &str) -> Answer {
    Answer::Tested {
        draft: "put_turn".to_owned(),
        state,
        exit: Some(exit),
        millis: 140,
        output: "ran\n".to_owned(),
        output_bytes: 4,
        python: python.map(str::to_owned),
        wire_sha256: Some(sha256(PYTHON.as_bytes())),
        test_sha256: Some(sha256(test.as_bytes())),
    }
}

/// The fake, both services at one socket, answering from `answers`.
async fn serving(answers: Answers) -> Fake {
    let answers = Arc::new(answers);
    Fake::start(move |line| {
        let asked: serde_json::Value = serde_json::from_str(line).unwrap();
        let file = |path: &str, text: &str| {
            let encoded = base64::engine::general_purpose::STANDARD.encode(text);
            serde_json::json!({"file": {"path": path, "size": text.len(), "bytes": encoded}})
                .to_string()
        };
        match (asked["ask"].as_str(), asked["path"].as_str()) {
            (Some("read"), Some("put_turn.py")) => file("put_turn.py", &answers.python),
            (Some("read"), Some("test_put_turn.py")) => file("test_put_turn.py", &answers.test),
            (Some("run"), _) => serde_json::to_string(answers.run.as_ref().unwrap()).unwrap(),
            (Some("test"), _) => serde_json::to_string(answers.tested.as_ref().unwrap()).unwrap(),
            _ => panic!("an ask the fake does not answer: {line}"),
        }
    })
    .await
}

/// The rig, ada holding admin and, where `operator`, operator on karl.
async fn rigged(operator: bool) -> Option<Operated> {
    let o = operated(&["show"]).await?;
    if operator {
        let granted = host::grant_add(o.rig.store(), &o.ada, "operator", Some(&o.karl), None).await;
        assert!(granted.ok, "{}", granted.value);
    }
    Some(o)
}

fn switched_on(o: &Operated, fake: &Fake) -> axum::Router {
    o.rig
        .with_claude_code(Client::new(fake.socket.clone(), fake.socket.clone()))
}

fn form(legs: &str, version: i32, run: &str) -> String {
    let legs: String = url_encoded(legs);
    format!(
        "name=put_turn&symbol=process&from=gate&to=decoder&legs={legs}&version={version}&run={run}"
    )
}

pub(crate) fn url_encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

async fn post(app: &axum::Router, o: &Operated, path: &str, body: String) -> (StatusCode, String) {
    let (status, _, body) = send_as(app, "POST", path, Some(body), &o.ada_session).await;
    (status, body)
}

/// **The step drawn before its code is saved** (the board as the business
/// process, child 5): a drawn card of `name`, gate to decoder, a process,
/// with `legs` in the form's spelling, saved as ada.
pub(crate) async fn step_drawn(o: &Operated, name: &str, legs: &str) {
    use crate::store::loop_object::Card;
    use crate::store::loop_sketch::SketchSaved;
    use crate::store::loop_text::Saved;
    let mut text = "symbol process\nfrom gate\nto decoder\n".to_owned();
    for leg in legs.lines() {
        let members: Vec<&str> = leg.split(" | ").collect();
        text.push_str(&format!("leg {}\n", members.join("\t")));
    }
    let card = Card::parse(&text).expect("the step's card");
    let karl: AgentId = o.karl.parse().unwrap();
    let (_, _, saved) =
        crate::store::test_rows::draw(o.rig.store(), &o.ada, &karl, 0, name, &card).await;
    assert!(
        matches!(saved, SketchSaved::Saved(Saved::Done { .. })),
        "{saved:?}"
    );
}

/// **A step removed** as the surface removes it, as ada.
pub(crate) async fn step_removed(o: &Operated, name: &str) {
    use crate::store::loop_diagram::{Acted, Kind};
    let s = o.rig.store();
    let karl: AgentId = o.karl.parse().unwrap();
    let removal = s.mint_key("br").await.unwrap();
    let first = s
        .removal_first(&o.ada, &removal, Kind::Step, name)
        .await
        .unwrap();
    let session = crate::store::test_rows::session_of(s, &o.ada).await;
    let acted = s
        .remove(session, &o.ada, &karl, &removal, Kind::Step, name, &first)
        .await
        .unwrap();
    assert!(matches!(acted, Acted::Done), "{acted:?}");
}

fn objects(o: &Operated) -> String {
    format!("/agents/{}/loop/objects", o.karl)
}

async fn heads(o: &Operated) -> Vec<LoopObject> {
    let karl: AgentId = o.karl.parse().unwrap();
    o.rig.store().object_heads(&karl).await.unwrap()
}

/// The asks the fake was sent, as `ask` and `path` or `run` or `draft`.
fn asks(fake: &Fake) -> Vec<String> {
    fake.seen()
        .iter()
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let of = ["path", "run", "draft"]
                .iter()
                .find_map(|k| v[k].as_str())
                .unwrap_or("");
            format!("{} {of}", v["ask"].as_str().unwrap())
        })
        .collect()
}

/// **Code needs a drawn step, for a new save** (the board as the business
/// process, child 5): a pair saved under a name no standing step bears is
/// refused, 422, before anything is read, with no record and nothing
/// saved, saying the loop has no step of the name and that no new step can
/// be made here, which the Loop page says beside its objects and beside the
/// save of a draft too; a step removed is no standing step. Once the step is drawn
/// the pair saves, and an object saved before stands: its next version
/// saves with its step removed.
///
/// Perturbations: allow a save without a step, and the first post reads
/// the drafts and saves; take the sentence off one of the page's two panes,
/// and it is found once.
#[tokio::test]
async fn code_needs_a_drawn_step_for_a_new_save() {
    use crate::surfaces::loop_object::NO_STEP_DRAWN;
    let Some(o) = rigged(true).await else {
        return;
    };
    let s = o.rig.store().clone();
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let records = |s: crate::store::Store| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM audit")
            .fetch_one(&s.pool)
            .await
            .unwrap()
    };
    let before = records(s.clone()).await;
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 0, "")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body, format!("{NO_STEP_DRAWN} Nothing was saved."));
    assert!(fake.seen().is_empty(), "nothing was read");
    assert!(heads(&o).await.is_empty());
    assert_eq!(records(s.clone()).await, before, "no record");
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    let said = "No new step can be made here. Change a step that is here, or save a whole loop as a wire file.";
    assert_eq!(decoded(&page).matches(said).count(), 2, "{page}");
    assert!(NO_STEP_DRAWN.ends_with(said));

    step_drawn(&o, "put_turn", LEGS).await;
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 0, "")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(heads(&o).await.len(), 1);

    // The step removed, the object saved before stands and saves again.
    let karl: AgentId = o.karl.parse().unwrap();
    step_removed(&o, "put_turn").await;
    assert!(!s.step_stands(&karl, "put_turn").await.unwrap());
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 1, "")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(heads(&o).await[0].version, 2);
}

/// **A draft pair is saved as an object, naming its run's prompt**: the
/// Python and the test read in that order, then the run named, which wrote
/// both at the digests read; the version holds the card, the two texts and
/// the run's prompt digest; the save's record is the object's, naming its
/// hash and never a text. Without a run named, no run is read and the
/// version names no prompt.
///
/// Perturbation: read no run where one is named, and the asks are two and
/// the version names no prompt.
#[tokio::test]
async fn a_draft_pair_is_saved_as_an_object_naming_its_runs_prompt() {
    let Some(o) = rigged(true).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 0, RUN)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(
        asks(&fake),
        [
            "read put_turn.py",
            "read test_put_turn.py",
            &format!("run {RUN}")
        ]
    );
    let heads = heads(&o).await;
    assert_eq!(heads.len(), 1);
    let head = &heads[0];
    assert_eq!((head.name.as_str(), head.version), ("put_turn", 1));
    assert_eq!((head.python.as_str(), head.test.as_str()), (PYTHON, TEST));
    assert_eq!(head.prompt_sha256.as_deref(), Some(PROMPT));
    assert_eq!(head.card.legs.len(), 3);
    assert_eq!(head.card.legs[1].keeps, "the turn's text");
    let records: Vec<(Option<String>, String, Option<String>)> = sqlx::query_as(
        "SELECT target_id, action, outcome FROM audit WHERE target_kind = 'object' \
         ORDER BY at, audit_id",
    )
    .fetch_all(&o.rig.store().pool)
    .await
    .unwrap();
    assert!(
        records
            .iter()
            .any(
                |(target, action, outcome)| target.as_deref() == Some(head.object_id.as_str())
                    && action.contains(&head.sha256)
                    && outcome.as_deref() == Some("ok")
            ),
        "{records:?}"
    );
    assert!(
        !records
            .iter()
            .any(|(_, action, _)| action.contains("fullness")),
        "{records:?}"
    );

    // A second version with no run named reads no run and names no prompt.
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 1, "")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    assert_eq!(asks(&fake), ["read put_turn.py", "read test_put_turn.py"]);
    let heads = self::heads(&o).await;
    assert_eq!(heads[0].version, 2);
    assert_eq!(heads[0].prompt_sha256, None);
}

/// **A pair saves nothing where its asks are not its legs, or its run is
/// not its writer**: a Python asking what no leg names, a leg naming what
/// the Python never asks, a run that wrote other bytes, a run naming no
/// prompt, and a Python or a test holding a carriage return, which its test
/// would never match once folded, are each refused 422 with nothing saved,
/// the asks recorded.
///
/// Perturbation: skip the scan, and the Python asking `fullness` beside a
/// card naming only the turn saves; take the run's prompt without checking
/// the files it wrote, and the run that wrote other bytes saves; fold a
/// draft's CRLF as a wire file's save does, and the CRLF Python saves.
#[tokio::test]
async fn a_pair_whose_asks_are_not_its_legs_saves_nothing() {
    let Some(o) = rigged(true).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let turn_only = "always | put | turn | decode | none\nalways | end | pass | end | none";
    let only_turn = "import weaver_board\n\ndef put_turn(board, text):\n    board.turn([])\n";
    let mut other_bytes = Answers::of(PYTHON);
    other_bytes.run = Some(written(
        &[("put_turn.py", only_turn), ("test_put_turn.py", TEST)],
        true,
    ));
    let mut no_prompt = Answers::of(PYTHON);
    no_prompt.run = Some(written(
        &[("put_turn.py", PYTHON), ("test_put_turn.py", TEST)],
        false,
    ));
    let crlf_python = Answers::of(&PYTHON.replace('\n', "\r\n"));
    let mut crlf_test = Answers::of(PYTHON);
    crlf_test.test = TEST.replace('\n', "\r\n");
    for (answers, legs, run, said) in [
        (
            Answers::of(PYTHON),
            turn_only,
            "",
            "The Python asks fullness, which no leg names.",
        ),
        (
            Answers::of(only_turn),
            LEGS,
            "",
            "A leg names the ask fullness, which the Python never makes.",
        ),
        (other_bytes, LEGS, RUN, "did not write both files"),
        (no_prompt, LEGS, RUN, "names no prompt"),
        (crlf_python, LEGS, "", "The Python holds a carriage return"),
        (crlf_test, LEGS, "", "The test holds a carriage return"),
    ] {
        let fake = serving(answers).await;
        let app = switched_on(&o, &fake);
        let (status, body) = post(&app, &o, &objects(&o), form(legs, 0, run)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert!(
            body.contains(said) && body.contains("Nothing was saved."),
            "{body}"
        );
        assert!(heads(&o).await.is_empty(), "{said}");
    }
}

/// **An object's pass is recorded only against its own files**: the test
/// asked of the runner by the object's name; a pass on the version's two
/// digests is recorded and answered 303; a test whose test file is not the
/// version's records nothing and is answered 409; a runner naming no
/// Python records nothing and is answered 502.
///
/// Perturbation: record the runner's answer without comparing its digests
/// to the version's, and the test of other bytes reaches the insert, where
/// migration `0047`'s trigger refuses it and the answer is 500, not 409.
#[tokio::test]
async fn an_objects_pass_is_recorded_only_against_its_own_files() {
    let Some(o) = rigged(true).await else {
        return;
    };
    step_drawn(&o, "put_turn", LEGS).await;
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 0, "")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let object = heads(&o).await[0].object_id.clone();
    let path = format!("/agents/{}/loop/objects/{object}/test", o.karl);
    let store = o.rig.store().clone();

    let mut answers = Answers::of(PYTHON);
    answers.tested = Some(tested(
        TestState::Failed,
        1,
        Some("3.15"),
        "import put_turn\n# changed since the save\n",
    ));
    let fake = serving(answers).await;
    let app = switched_on(&o, &fake);
    let (status, body) = post(&app, &o, &path, String::new()).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(body.contains("nothing was recorded"), "{body}");
    assert_eq!(asks(&fake), ["test put_turn"]);
    assert_eq!(store.object_tested(&object).await.unwrap(), (None, None));

    let mut answers = Answers::of(PYTHON);
    answers.tested = Some(tested(TestState::Passed, 0, None, TEST));
    let fake = serving(answers).await;
    let app = switched_on(&o, &fake);
    let (status, body) = post(&app, &o, &path, String::new()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert_eq!(store.object_tested(&object).await.unwrap(), (None, None));

    let mut answers = Answers::of(PYTHON);
    answers.tested = Some(tested(TestState::Passed, 0, Some("3.15"), TEST));
    let fake = serving(answers).await;
    let app = switched_on(&o, &fake);
    let (status, body) = post(&app, &o, &path, String::new()).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
    let (last, passed) = store.object_tested(&object).await.unwrap();
    assert_eq!(last.map(|t| t.state), Some("passed".to_owned()));
    assert_eq!(passed.map(|t| t.python), Some("3.15".to_owned()));
}

/// **Without `operator` on the agent, nothing is asked**: the admin holding
/// no grant on the agent is answered as for an unknown agent, and holding
/// `observer` alone is refused 403 at the save and at the test, each with
/// one refusal record of the object's kind, and the fake is sent nothing.
///
/// Perturbation: drop the `operator` check, and the observer's save is
/// not refused 403.
#[tokio::test]
async fn an_object_save_or_test_without_operator_asks_nothing() {
    let Some(o) = rigged(false).await else {
        return;
    };
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    // No grant on the agent answers as an unknown agent.
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 0, "")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let granted = host::grant_add(o.rig.store(), &o.ada, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let (status, body) = post(&app, &o, &objects(&o), form(LEGS, 0, "")).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let path = format!("/agents/{}/loop/objects/ob-0123456789abcdef/test", o.karl);
    let (status, body) = post(&app, &o, &path, String::new()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    assert!(fake.seen().is_empty(), "{:?}", fake.seen());
    let refusals: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE target_kind = 'object' AND refusal IS NOT NULL",
    )
    .fetch_one(&o.rig.store().pool)
    .await
    .unwrap();
    assert_eq!(refusals, 3);
}

/// **The pane and its two paths stand only where Claude Code's switch is
/// on**: with it off, the page draws no pane and each path answers as no
/// path; with it on, the pane's form is offered to a person holding
/// `operator` and the admin grant, and disabled for bea, who holds no admin
/// grant; a page's load asks nothing.
///
/// Perturbation: draw the pane outside the switch's condition, and the
/// page with the switch off draws it.
#[tokio::test]
async fn the_object_pane_and_its_paths_stand_only_where_the_switch_is_on() {
    let Some(o) = rigged(true).await else {
        return;
    };
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let (status, _, page) = send_as(&o.rig.app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!page.contains("draft-as-object"), "{page}");
    for (path, body) in [
        (objects(&o), form(LEGS, 0, "")),
        (
            format!("/agents/{}/loop/objects/ob-0123456789abcdef/test", o.karl),
            String::new(),
        ),
    ] {
        let (status, _) = post(&o.rig.app, &o, &path, body).await;
        assert!(
            matches!(
                status,
                StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
            ),
            "{status}"
        );
    }

    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    let action = format!(
        "<form method=\"post\" action=\"/agents/{}/loop/objects\">",
        o.karl
    );
    assert!(page.contains(&action), "{page}");
    assert!(
        page.contains("<button type=\"submit\">Save as an object</button>"),
        "{page}"
    );
    let (status, _, page) = send_as(&app, "GET", &uri, None, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK);
    let page = decoded(&page);
    assert!(
        page.contains(" disabled>Save as an object</button>"),
        "{page}"
    );
    assert!(fake.seen().is_empty(), "a page's load asks nothing");
}

/// **The panes page offers Test, Assemble and the hand editor by grant**,
/// and a saved object links the page that edits its code: ada, admin and
/// observer, is offered none; bea, `operator` with no admin grant, is
/// offered Assemble alone; ada given `operator` is offered all three, and
/// the link answers. With the drafts switched off no link and no Test
/// stand.
///
/// Perturbations (measured 2026-12-30): leave the link out, and ada's page
/// links no draft; draw Test wherever the drafts are mounted, and the
/// observer is offered it; draw the
/// Assemble form for every grant holder, and the observer is offered it;
/// draw the link with the drafts off, and the page names a path nothing
/// serves.
#[tokio::test]
async fn the_panes_offer_test_assemble_and_the_hand_editor_by_grant() {
    let Some(o) = rigged(false).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let kept =
        crate::store::loop_assembly_tests::object(&s, &o.bea, &karl, "put_turn", "turn", true)
            .await;
    let granted = host::grant_add(&s, &o.ada, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let uri = format!("/agents/{}/loop/panes", o.karl);
    let draft = format!("/agents/{}/loop/drafts/put_turn", o.karl);
    let link = format!("<a href=\"{draft}\">Edit its code by hand</a>");
    let test = format!(
        "action=\"/agents/{}/loop/objects/{}/test\"",
        o.karl, kept.object_id
    );
    let assemble = format!("action=\"/agents/{}/loop/assemble\"", o.karl);
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let read = async |app: &axum::Router, session: &str| {
        let (status, _, page) = send_as(app, "GET", &uri, None, session).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        decoded(&page)
    };

    let page = read(&app, &o.ada_session).await;
    assert!(!page.contains(&link), "observer: {page}");
    assert!(!page.contains(&test), "observer: {page}");
    assert!(!page.contains(&assemble), "observer: {page}");
    assert!(
        page.contains("Assembling the loop is for a person holding operator"),
        "{page}"
    );

    let page = read(&app, &o.bea_session).await;
    assert!(!page.contains(&link), "no admin grant: {page}");
    assert!(!page.contains(&test), "no admin grant: {page}");
    assert!(page.contains(&assemble), "operator: {page}");

    let granted = host::grant_add(&s, &o.ada, "operator", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let page = read(&app, &o.ada_session).await;
    assert!(page.contains(&link), "{page}");
    assert!(page.contains(&test), "{page}");
    assert!(page.contains(&assemble), "{page}");
    let (status, _, drafted) = send_as(&app, "GET", &draft, None, &o.ada_session).await;
    assert_eq!(status, StatusCode::OK, "the link answers: {drafted}");

    let page = read(&o.rig.app, &o.ada_session).await;
    assert!(!page.contains(&link), "drafts off: {page}");
    assert!(!page.contains(&test), "drafts off: {page}");
    assert!(page.contains(&assemble), "drafts off: {page}");
}

/// **#332**: an object save whose request is dropped after its first record, while the
/// save waits on the objects' table, still records an outcome.
#[tokio::test]
async fn audit_332_a_dropped_object_save_records_its_outcome() {
    use std::time::Duration;
    let Some(o) = rigged(true).await else {
        return;
    };
    let s = o.rig.store().clone();
    step_drawn(&o, "put_turn", LEGS).await;
    let fake = serving(Answers::of(PYTHON)).await;
    let app = switched_on(&o, &fake);
    let before: Vec<String> = sqlx::query_scalar(
        "SELECT audit_id FROM audit WHERE target_id LIKE 'ob-%' AND answers IS NULL",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();

    // Reads of the table go on; the save's insert waits.
    let mut holder = s.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE loop_object IN EXCLUSIVE MODE")
        .execute(&mut *holder)
        .await
        .unwrap();
    let request = tokio::spawn({
        let (app, uri, session) = (app.clone(), objects(&o), o.ada_session.clone());
        let body = form(LEGS, 0, "");
        async move { send_as(&app, "POST", &uri, Some(body), &session).await }
    });
    let held = async {
        loop {
            let first: Option<String> = sqlx::query_scalar(
                "SELECT audit_id FROM audit WHERE target_id LIKE 'ob-%' AND answers IS NULL \
                 AND refusal IS NULL AND NOT (audit_id = ANY($1))",
            )
            .bind(&before)
            .fetch_optional(&s.pool)
            .await
            .unwrap();
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_locks \
                 WHERE relation = 'loop_object'::regclass AND NOT granted",
            )
            .fetch_one(&s.pool)
            .await
            .unwrap();
            match first {
                Some(first) if waiting >= 1 => return first,
                _ => tokio::time::sleep(Duration::from_millis(20)).await,
            }
        }
    };
    let first = tokio::time::timeout(Duration::from_secs(10), held)
        .await
        .expect("the first record stands and the save waits on the table");
    request.abort();
    let dropped = request
        .await
        .expect_err("the request was held, not answered");
    assert!(dropped.is_cancelled(), "{dropped}");
    holder.rollback().await.unwrap();

    let mut outcome: Option<String> = None;
    for _ in 0..500 {
        outcome = sqlx::query_scalar(
            "SELECT outcome FROM audit WHERE answers = $1 AND outcome IS NOT NULL",
        )
        .bind(&first)
        .fetch_optional(&s.pool)
        .await
        .unwrap();
        if outcome.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(
        outcome.is_some(),
        "the save's first record {first} has no outcome"
    );
}
