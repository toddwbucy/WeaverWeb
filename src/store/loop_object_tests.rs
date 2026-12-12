//! An agent's loop objects, versioned (Spec 6.3, migration `0046`,
//! `src/store/loop_object.rs`; the checkpoint's act C1): a save at an
//! object's head, a save against a stale or an unknown head, the audit
//! holding the name, the hash and the byte counts and never a text, a
//! version never changed or removed with every digest held by the schema,
//! and the authority re-checked inside the write. Each test runs on a store
//! of its own with the verbs' rig: an admin, the agent `karl`, and `bea`
//! holding `operator` on it. No name is a real one.

use crate::host;
use crate::store::loop_object::{Card, Leg, LoopObject, NewObject, Symbol, TestRun, object_sha256};
use crate::store::loop_text::{Saved, digest};
use crate::store::{AgentId, Store};
use crate::verbs_tests::operated;

/// A Python no other test holds, so a search of the audit finds it only
/// where a write put it there.
const PYTHON: &str = "def put_turn(board, text):\n    board.turn([{\"role\": \"user\", \"content\": [{\"type\": \"text\", \"text\": \"py-marked-71d0\"}]}])\n";

/// The test beside it, marked the same way.
const TEST: &str = "import put_turn\n\n# test-marked-71d0\n";

/// A prompt's digest, as a coding model's run would name it.
const PROMPT: &str = "5f0c6c3b1a7e8d9f0a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f6071";

/// The card of `board.turn(...)`: its decode keeping `keeps`, then the
/// end.
pub(crate) fn card(keeps: &str) -> Card {
    Card {
        symbol: Symbol::Process,
        from: "gate".into(),
        to: "decoder".into(),
        legs: vec![
            Leg {
                when: "always".into(),
                verb: "put".into(),
                noun: "turn".into(),
                ask: "decode".into(),
                keeps: keeps.into(),
            },
            Leg {
                when: "always".into(),
                verb: "end".into(),
                noun: "pass".into(),
                ask: "end".into(),
                keeps: "none".into(),
            },
        ],
    }
}

/// The open session of `person`, by its row.
pub(crate) async fn session_of(s: &Store, person: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT session_id FROM session WHERE person_id = $1 AND closed_at IS NULL \
         ORDER BY session_id DESC LIMIT 1",
    )
    .bind(person)
    .fetch_one(&s.pool)
    .await
    .expect("the person's session")
}

/// An audit record as the test reads it: target kind, target, action,
/// outcome and the first record it answers.
type Record = (
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
);

/// One save as a surface makes it: the identity minted, the first record
/// naming it, then the write.
pub(crate) async fn save(
    s: &Store,
    person: &str,
    agent: &AgentId,
    read: i32,
    object: &NewObject<'_>,
) -> (String, String, Saved) {
    let object_id = s.mint_key("ob").await.unwrap();
    let first = s
        .object_save_first(person, &object_id, object)
        .await
        .unwrap();
    let session = session_of(s, person).await;
    let saved = s
        .save_object(session, person, agent, read, &object_id, object, &first)
        .await
        .unwrap();
    if !matches!(saved, Saved::Done { .. }) {
        let _ = s.audit_outcome(&first, false).await;
    }
    (object_id, first, saved)
}

/// **A save lands at its object's head plus one, and reads back** with its
/// card, its texts, every digest, the prompt's digest and its author's
/// name; the agent's heads hold each object's latest version, by name.
#[tokio::test]
async fn a_save_lands_at_the_objects_head_and_reads_back() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    assert!(s.object_heads(&karl).await.unwrap().is_empty());
    let first_card = card("none");
    let one = NewObject {
        name: "put_turn",
        card: &first_card,
        python: PYTHON,
        test: TEST,
        prompt_sha256: Some(PROMPT),
    };
    assert_eq!(
        save(&s, &o.bea, &karl, 0, &one).await.2,
        Saved::Done { version: 1 }
    );
    let kept = card("the turn's text");
    let two = NewObject {
        card: &kept,
        prompt_sha256: None,
        ..one.clone()
    };
    let (two_id, _, saved) = save(&s, &o.bea, &karl, 1, &two).await;
    assert_eq!(saved, Saved::Done { version: 2 });
    let mut fullness = card("none");
    fullness.legs.truncate(1);
    fullness.legs[0].ask = "fullness".into();
    fullness.legs[0].verb = "read".into();
    fullness.legs[0].noun = "fullness".into();
    let other = NewObject {
        name: "check_room",
        card: &fullness,
        python: "def check_room(board, text):\n    board.fullness()\n",
        test: "import check_room\n",
        prompt_sha256: None,
    };
    assert_eq!(
        save(&s, &o.bea, &karl, 0, &other).await.2,
        Saved::Done { version: 1 },
        "another object's versions count from 1"
    );
    let heads = s.object_heads(&karl).await.unwrap();
    let names: Vec<(&str, i32)> = heads.iter().map(|h| (h.name.as_str(), h.version)).collect();
    assert_eq!(names, vec![("check_room", 1), ("put_turn", 2)]);
    let LoopObject {
        object_id,
        card,
        card_sha256,
        python,
        python_sha256,
        test,
        test_sha256,
        prompt_sha256,
        sha256,
        saved_by,
        ..
    } = s
        .object_version(&karl, &two_id)
        .await
        .unwrap()
        .expect("the version");
    assert_eq!(object_id, two_id);
    assert_eq!(card, kept);
    assert_eq!(card_sha256, digest(&kept.text().unwrap()));
    assert_eq!((python.as_str(), test.as_str()), (PYTHON, TEST));
    assert_eq!((python_sha256, test_sha256), (digest(PYTHON), digest(TEST)));
    assert_eq!(prompt_sha256, None);
    assert_eq!(sha256, two.sha256().unwrap());
    assert_eq!(saved_by, "bea");
    let v1: Option<String> = sqlx::query_scalar(
        "SELECT prompt_sha256 FROM loop_object WHERE agent_id = $1 AND name = 'put_turn' \
         AND version = 1",
    )
    .bind(karl.as_str())
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(v1.as_deref(), Some(PROMPT), "the prompt's digest kept");
    assert!(
        s.object_version(&karl, "ob-0000000000000000")
            .await
            .unwrap()
            .is_none()
    );
}

/// **A save against a stale or an unknown head refuses**: naming the
/// version the next save replaced, or one past the head, saves nothing and
/// leaves that object's head as it stood.
///
/// Perturbation: drop the head check from the insert, and a save naming a
/// version past the head lands.
#[tokio::test]
async fn an_object_save_against_a_stale_head_refuses() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let c = card("none");
    let one = NewObject {
        name: "put_turn",
        card: &c,
        python: PYTHON,
        test: TEST,
        prompt_sha256: None,
    };
    assert_eq!(
        save(&s, &o.bea, &karl, 0, &one).await.2,
        Saved::Done { version: 1 }
    );
    let changed = NewObject {
        test: "# another\n",
        ..one.clone()
    };
    assert_eq!(
        save(&s, &o.bea, &karl, 0, &changed).await.2,
        Saved::Stale,
        "the head moved past the version read"
    );
    assert_eq!(
        save(&s, &o.bea, &karl, 5, &changed).await.2,
        Saved::Stale,
        "a version past the head"
    );
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM loop_object")
        .fetch_one(&s.pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
    let heads = s.object_heads(&karl).await.unwrap();
    assert_eq!((heads[0].version, heads[0].test.as_str()), (1, TEST));
}

/// **An object's texts enter no audit record**: the save's first record and
/// its outcome name the version and carry the name, the hash and the byte
/// counts, and no record holds the Python, the test or a leg's keeps entry.
///
/// Perturbation: write the Python into the action, and the search finds it.
#[tokio::test]
async fn an_objects_text_enters_no_audit_record() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let c = card("keeps-marked-71d0");
    let one = NewObject {
        name: "put_turn",
        card: &c,
        python: PYTHON,
        test: TEST,
        prompt_sha256: None,
    };
    let (object_id, first, saved) = save(&s, &o.bea, &karl, 0, &one).await;
    assert_eq!(saved, Saved::Done { version: 1 });
    let records: Vec<Record> = sqlx::query_as(
        "SELECT target_kind, target_id, action, outcome, answers FROM audit \
         WHERE target_kind = 'object' ORDER BY at, audit_id",
    )
    .fetch_all(&s.pool)
    .await
    .unwrap();
    let said = format!(
        "object save put_turn sha256 {} python {} bytes test {} bytes",
        one.sha256().unwrap(),
        PYTHON.len(),
        TEST.len()
    );
    assert_eq!(
        records,
        vec![
            (
                "object".to_owned(),
                Some(object_id.clone()),
                said.clone(),
                None,
                None
            ),
            (
                "object".to_owned(),
                Some(object_id),
                said,
                Some("ok".to_owned()),
                Some(first)
            ),
        ]
    );
    let holding: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit WHERE position('marked-71d0' IN \
         coalesce(action, '') || coalesce(refusal, '') || coalesce(target_id, '')) > 0",
    )
    .fetch_one(&s.pool)
    .await
    .unwrap();
    assert_eq!(holding, 0, "no record holds a text");
}

/// **A version is never changed or removed** (migration `0046`): an
/// update, a delete and a truncate are refused, each in a transaction
/// rolled back whatever happens; and **the schema holds every digest to
/// its text and the object's hash to its three parts**, each refusal by the
/// constraint it names, beside one insert through the same statement that
/// lands, so a fault of the statement cannot pass for a refusal.
///
/// Perturbation: drop the row trigger, and the update of a version's test
/// lands.
#[tokio::test]
async fn an_object_version_is_never_changed_or_removed() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let c = card("none");
    let one = NewObject {
        name: "put_turn",
        card: &c,
        python: PYTHON,
        test: TEST,
        prompt_sha256: None,
    };
    let (object_id, _, _) = save(&s, &o.bea, &karl, 0, &one).await;
    for statement in [
        "UPDATE loop_object SET test = 'x', test_sha256 = encode(sha256('x'::bytea), 'hex') \
         WHERE object_id = $1",
        "DELETE FROM loop_object WHERE object_id = $1",
        "TRUNCATE loop_object",
    ] {
        let mut tx = s.pool.begin().await.unwrap();
        let mut query = sqlx::query(statement);
        if statement.contains("$1") {
            query = query.bind(object_id.clone());
        }
        let result = query.execute(&mut *tx).await;
        tx.rollback().await.unwrap();
        let e = result.expect_err(statement).to_string();
        assert!(e.contains("append-only"), "{statement}: {e}");
    }
    let card_text = c.text().unwrap();
    // The digests a row names, each overridable.
    let inserted = |card_sha: String, py_sha: String, test_sha: String, sha: String| {
        let (s, karl, bea, card_text) = (s.clone(), karl.clone(), o.bea.clone(), card_text.clone());
        async move {
            let id = s.mint_key("ob").await.unwrap();
            sqlx::query(
                "INSERT INTO loop_object (object_id, agent_id, name, version, card, \
                 card_sha256, python, python_sha256, test, test_sha256, sha256, saved_by) \
                 VALUES ($1, $2, 'other', 1, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(id)
            .bind(karl.as_str())
            .bind(card_text)
            .bind(card_sha)
            .bind(PYTHON)
            .bind(py_sha)
            .bind(TEST)
            .bind(test_sha)
            .bind(sha)
            .bind(bea)
            .execute(&s.pool)
            .await
            .map(|_| ())
            .map_err(|e| {
                e.as_database_error()
                    .and_then(|d| d.constraint())
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("no constraint named: {e}"))
            })
        }
    };
    let (cd, pd, td) = (digest(&card_text), digest(PYTHON), digest(TEST));
    let whole = object_sha256(&cd, &pd, &td);
    let wrong = digest("# not it\n");
    // **Each case breaks one constraint alone**: the hash is recomputed
    // from the digests the row names, so a digest not its text's is refused
    // by its own constraint and not by the hash's, which Postgres would
    // check first by its name.
    assert_eq!(
        inserted(
            wrong.clone(),
            pd.clone(),
            td.clone(),
            object_sha256(&wrong, &pd, &td)
        )
        .await,
        Err("loop_object_card_digest".to_owned())
    );
    assert_eq!(
        inserted(
            cd.clone(),
            wrong.clone(),
            td.clone(),
            object_sha256(&cd, &wrong, &td)
        )
        .await,
        Err("loop_object_python_digest".to_owned())
    );
    assert_eq!(
        inserted(
            cd.clone(),
            pd.clone(),
            wrong.clone(),
            object_sha256(&cd, &pd, &wrong)
        )
        .await,
        Err("loop_object_test_digest".to_owned())
    );
    assert_eq!(
        inserted(cd.clone(), pd.clone(), td.clone(), wrong).await,
        Err("loop_object_hash_is_its_parts".to_owned())
    );
    assert_eq!(
        inserted(cd, pd, td, whole).await,
        Ok(()),
        "the same statement lands with every digest its text's"
    );
}

/// **The authority is re-checked inside the write**: a save by a person
/// whose `operator` grant was removed after the page's read lands nothing.
#[tokio::test]
async fn an_object_save_after_the_grant_ends_lands_nothing() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let removed = host::grant_remove(&s, &o.bea, "operator", Some(&o.karl), None).await;
    assert!(removed.ok, "{}", removed.value);
    let c = card("none");
    let one = NewObject {
        name: "put_turn",
        card: &c,
        python: PYTHON,
        test: TEST,
        prompt_sha256: None,
    };
    assert_eq!(
        save(&s, &o.bea, &karl, 0, &one).await.2,
        Saved::AuthorityGone
    );
    assert!(s.object_heads(&karl).await.unwrap().is_empty());
}

/// A runner's answer of `state` on the files with these digests.
fn ran<'a>(state: &'a str, exit: Option<i32>, python: &'a str, test: &'a str) -> TestRun<'a> {
    TestRun {
        state,
        exit,
        millis: 120,
        python: "3.15",
        python_sha256: python,
        test_sha256: test,
    }
}

/// **A test is recorded only against its version's own files** (migration
/// `0047`): a pass on the version's two digests lands and reads back as the
/// version's last test and last pass; a test of other bytes writes no row,
/// at the store's method and again at the trigger; a pass not exit 0 is
/// refused; a recorded test is never changed or removed.
///
/// Perturbation: drop `0047`'s insert trigger, and a row naming a test
/// whose digest is not the version's lands.
#[tokio::test]
async fn a_test_is_recorded_only_against_its_versions_files() {
    let Some(o) = operated(&["show"]).await else {
        return;
    };
    let s = o.rig.store().clone();
    let karl: AgentId = o.karl.parse().unwrap();
    let c = card("none");
    let one = NewObject {
        name: "put_turn",
        card: &c,
        python: PYTHON,
        test: TEST,
        prompt_sha256: None,
    };
    let (object_id, _, saved) = save(&s, &o.bea, &karl, 0, &one).await;
    assert_eq!(saved, Saved::Done { version: 1 });
    let version = s.object_version(&karl, &object_id).await.unwrap().unwrap();
    assert_eq!(s.object_tested(&object_id).await.unwrap(), (None, None));
    let (python, test) = (digest(PYTHON), digest(TEST));
    let failed = s.mint_key("ca").await.unwrap();
    assert!(
        s.record_object_test(
            &failed,
            &karl,
            &version,
            &o.bea,
            &ran("failed", Some(1), &python, &test)
        )
        .await
        .unwrap()
    );
    let (last, passed) = s.object_tested(&object_id).await.unwrap();
    assert_eq!(last.unwrap().state, "failed");
    assert_eq!(passed, None, "a failed test is no pass");
    let pass = s.mint_key("ca").await.unwrap();
    assert!(
        s.record_object_test(
            &pass,
            &karl,
            &version,
            &o.bea,
            &ran("passed", Some(0), &python, &test)
        )
        .await
        .unwrap()
    );
    let (last, passed) = s.object_tested(&object_id).await.unwrap();
    assert_eq!(last.as_ref().map(|t| t.state.as_str()), Some("passed"));
    assert_eq!(passed.map(|t| t.python), Some("3.15".to_owned()));
    let other = digest("import put_turn\n# changed since the save\n");
    let stray = s.mint_key("ca").await.unwrap();
    assert!(
        !s.record_object_test(
            &stray,
            &karl,
            &version,
            &o.bea,
            &ran("passed", Some(0), &python, &other)
        )
        .await
        .unwrap(),
        "a test of other bytes records nothing"
    );
    let rows = |id: String| {
        let s = s.clone();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM loop_object_test WHERE ask_id = $1")
                .bind(id)
                .fetch_one(&s.pool)
                .await
                .unwrap()
        }
    };
    assert_eq!(rows(stray.clone()).await, 0);
    let insert = "INSERT INTO loop_object_test (ask_id, object_id, agent_id, state, exit, millis, \
                  python, python_sha256, test_sha256, tested_by) \
                  VALUES ($1, $2, $3, $4, $5, 1, '3.15', $6, $7, $8)";
    let direct = |state: &'static str, exit: i32, test: String| {
        let s = s.clone();
        let (object_id, karl, bea, python) = (
            object_id.clone(),
            karl.clone(),
            o.bea.clone(),
            python.clone(),
        );
        async move {
            let ask = s.mint_key("ca").await.unwrap();
            sqlx::query(insert)
                .bind(ask)
                .bind(object_id)
                .bind(karl.as_str())
                .bind(state)
                .bind(exit)
                .bind(python)
                .bind(test)
                .bind(bea)
                .execute(&s.pool)
                .await
        }
    };
    let e = direct("passed", 0, other.clone()).await.unwrap_err();
    assert!(e.to_string().contains("names its version"), "{e}");
    let e = direct("passed", 1, test.clone()).await.unwrap_err();
    assert!(e.to_string().contains("a_pass_is_exit_0"), "{e}");
    let e = direct("failed", 0, test.clone()).await.unwrap_err();
    assert!(e.to_string().contains("a_pass_is_exit_0"), "{e}");
    for sql in [
        "UPDATE loop_object_test SET state = 'failed', exit = 1 WHERE ask_id = $1",
        "DELETE FROM loop_object_test WHERE ask_id = $1",
    ] {
        let e = sqlx::query(sql)
            .bind(&pass)
            .execute(&s.pool)
            .await
            .unwrap_err();
        assert!(e.to_string().contains("append-only"), "{sql}: {e}");
    }
    let e = sqlx::query("TRUNCATE loop_object_test")
        .execute(&s.pool)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("append-only"), "{e}");
    assert_eq!(rows(pass).await, 1);
}
