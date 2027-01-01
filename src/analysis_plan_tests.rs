//! conforms: web-a-replay-is-planned-and-not-started
//!
//! **The plan of a replay beside a marked turn** (Spec 6.7), and what a drop
//! says of a run's marks (Spec 7.11), against the analysis program itself
//! and the made-up talk of `analysis_tab_tests`.

use axum::http::StatusCode;

use crate::admin_tests::{form, send_as, signed_in};
use crate::analysis_press_tests::{answered, form_of, kept, pressed, seams_of, stood_in};
use crate::analysis_tab_tests::{FIRST, SECOND, chained, events, holds, lacks, laid, page};
use crate::analysis_tab_tests::{talked, turn};
use crate::passkeys_tests::authenticator;
use crate::trace_settings_tests::{catch_on, drop_records};
use crate::verbs_tests::Operated;
use crate::{host, test_dir};

const READY: &str = "This turn can be replayed. Replay to here";
pub(crate) const THIRD: &str = "2026-12-29T08:00:00.000Z-a1-0000000000000003";

/// The first run of the talk under another name, with the members that a
/// replay feeds again and the talk leaves out.
pub(crate) fn replayable(run: &str) -> String {
    let more = [
        (FIRST, run),
        (
            r#""sampling":{"temperature":0,"#,
            r#""template":"t","stop":{"max_tokens":64},"sampling":{"temperature":0,"top_k":1,"top_p":1,"repetition_penalty":1,"repetition_window":0,"#,
        ),
        (
            r#""output_tokens":"#,
            r#""weights_hash":"w","input_tokens":[1],"output_tokens":"#,
        ),
        (r#""finish":"#, r#""capacity":4096,"finish":"#),
    ];
    let of_run = events(FIRST).into_iter().map(|event| {
        more.iter().fold(event.to_owned(), |event, (from, to)| {
            event.replace(from, to)
        })
    });
    let of_run: Vec<String> = of_run.collect();
    let of_run: Vec<&str> = of_run.iter().map(String::as_str).collect();
    chained(run, &of_run, true)
}

/// **A turn marked Replay says whether it can be**, beside the press and
/// when the page is opened again, for as long as the mark stands. The
/// conversation that holds the standing instructions is handed over too, and
/// where it is not kept any more, that is why.
#[tokio::test]
async fn a_turn_marked_replay_says_whether_it_can_be() {
    let Some(o) = talked("a_turn_marked_replay").await else {
        return;
    };
    laid(&o, 3, THIRD, &replayable(THIRD), "").await;
    let replay = |run, turn| form_of(run, turn, &[("press", "replay")]);
    let (status, _, ready) = answered(&o, &o.bea_session, replay(THIRD, "t-2")).await;
    assert_eq!(status, StatusCode::OK, "{ready}");
    holds(&ready, &["Replay is saved.", READY]);
    holds(&page(&o, &turn(THIRD, "t-2")).await, &[READY]);
    // The other turn holds no such mark, and another mark asks for no plan.
    lacks(&page(&o, &turn(THIRD, "t-1")).await, &["replayed"]);
    lacks(&pressed(&o, &[("press", "correct")]).await, &["replayed"]);

    // Asked with the first conversation beside it, the program goes on to
    // what this talk lacks.
    let refused = pressed(&o, &[("press", "replay")]).await;
    holds(
        &refused,
        &[
            "This turn cannot be replayed. The analysis program says: the model.request at sequence 5 holds no template that a replay can read",
        ],
    );
    catching(&o).await;
    // The drop says so of this conversation before it is made.
    let (status, asked) = drop_of(&o, "1", None).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    holds(&asked, &[SECOND, "No turn of that one can be replayed"]);
    let (_, told) = asked.split_once(r#"name="marked" value=""#).unwrap();
    let told = told.split_once('"').unwrap().0;
    let (status, done) = drop_of(&o, "1", Some(told)).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{done}");
    holds(
        &page(&o, &turn(SECOND, "t-1")).await,
        &[
            "This turn cannot be replayed: its standing instructions were given in an earlier conversation, and the trace of that one is not kept.",
        ],
    );
    let back = pressed(&o, &[("back", "replay"), ("open", "replay")]).await;
    lacks(&back, &["replayed"]);
}

/// **A plan passes over the line of a mark that no longer counts**, and a
/// conversation that is too long names when the last turn began that is not.
/// A stand-in gives the plan, and hands every other ask to the program.
///
/// **A word that the page does not know shows the sentence that came with it.**
///
/// Perturbation: for a word that is not on the list, say that the program does not say why.
#[tokio::test]
async fn a_plan_is_found_among_its_lines_and_names_its_last_turn() {
    let Some(mut o) = talked("a_plan_is_found_among_its_lines").await else {
        return;
    };
    pressed(&o, &[("press", "replay")]).await;
    let mut old = kept(&o).remove(0);
    old["mark"] = "correct".into();
    old["by"] = "cal".into();
    let digest = old["turn_sha256"].as_str().expect("the turn's digest");
    old["turn_sha256"] = "0".repeat(digest.len()).into();
    let file = o.rig.marks_dir().join(format!("{}.ndjson", o.karl));
    let held = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{held}{old}\n")).unwrap();
    holds(&page(&o, &turn(SECOND, "t-1")).await, &["cal: Right"]);

    let dir = test_dir::tempdir().unwrap();
    let program = dir.path().join("stand-in");
    let body = r#"if [ "$1" = replay-plan ]; then
echo '{"line":"replay","state":"refused","reason":"turn_changed","why":"of the old mark"}'
echo '{"line":"replay","state":"refused","reason":"too_long","last_turn":"t-3","why":"long"}'
echo '{"line":"total"}'
exit 1
fi"#;
    stood_in(&mut o, &program, body);
    holds(
        &page(&o, &turn(SECOND, "t-1")).await,
        &[
            "This turn cannot be replayed: the conversation up to here is too long. The last turn that can be began on 28 December, 16:41 UTC.",
        ],
    );

    let body = r#"if [ "$1" = replay-plan ]; then
echo '{"line":"replay","state":"refused","reason":"a_later_word","why":"A later cause."}'
echo '{"line":"total"}'
exit 1
fi"#;
    stood_in(&mut o, &program, body);
    holds(
        &page(&o, &turn(SECOND, "t-1")).await,
        &["This turn cannot be replayed. The analysis program says: A later cause."],
    );
}

/// The talk's feed closed, and the catch open over it, so that its runs can
/// be dropped.
async fn catching(o: &Operated) {
    sqlx::query(
        "UPDATE trace.feed SET closed_at = now(), last_n = 3, last_hash = repeat('a', 64), \
         last_body = 'event' WHERE feed_id = 'tf-00000000000000f1'",
    )
    .execute(&o.rig.store().pool)
    .await
    .unwrap();
    catch_on(o, &o.rig.trace_store()).await;
}

/// The drop of the run on line `run_n`, with what the person was told.
async fn drop_of(o: &Operated, run_n: &str, marked: Option<&str>) -> (StatusCode, String) {
    let mut fields = vec![
        ("feed", "tf-00000000000000f1"),
        ("run", run_n),
        ("before", "2"),
    ];
    fields.extend(marked.map(|marked| ("marked", marked)));
    let uri = format!("/agents/{}/trace/drop", o.karl);
    let (status, _, page) = send_as(
        &o.rig.app,
        "POST",
        &uri,
        Some(form(&fields)),
        &o.bea_session,
    )
    .await;
    (status, page)
}

/// **A run with marked turns is dropped only once its person was told how
/// many**, and nothing is done or recorded before. An answer given to
/// another number is asked again.
#[tokio::test]
async fn a_drop_says_first_how_many_turns_are_marked() {
    let Some(o) = talked("a_drop_says_first").await else {
        return;
    };
    laid(&o, 3, THIRD, &replayable(THIRD), "").await;
    catching(&o).await;
    pressed(&o, &[("press", "correct")]).await;
    pressed(&o, &[("press", "replay")]).await;
    let (status, one) = drop_of(&o, "2", None).await;
    assert_eq!(status, StatusCode::OK, "{one}");
    holds(
        &one,
        &[
            "1 turn of this conversation is marked.",
            "The marks stay.",
            "Drop it",
            "Keep it",
        ],
    );
    for field in [
        r#"name="feed" value="tf-00000000000000f1""#,
        r#"name="run" value="2""#,
        r#"name="before" value="2""#,
        r#"name="marked" value="1""#,
        &format!("/agents/{}/trace/store?before=2", o.karl),
    ] {
        assert!(one.contains(field), "{field}: {one}");
    }
    // Another person's mark counts too.
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let other = form_of(SECOND, "t-3", &[("press", "correct")]);
    let (status, _, column) = answered(&o, &cal_session, other).await;
    assert_eq!(status, StatusCode::OK, "{column}");
    let (status, two) = drop_of(&o, "2", Some("1")).await;
    assert_eq!(status, StatusCode::OK, "{two}");
    holds(&two, &["2 turns of this conversation are marked."]);
    assert!(drop_records(&o).await.is_empty());
    let marks = kept(&o).len();
    let (status, done) = drop_of(&o, "2", Some("2")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{done}");
    assert_eq!(kept(&o).len(), marks, "the marks stay");
    // A run without a mark goes unasked, since the later one that stands here
    // needs nothing of it.
    let (status, done) = drop_of(&o, "1", None).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{done}");

    // Marks that cannot be read are said to be so, and asked about too.
    let file = o.rig.marks_dir().join(format!("{}.ndjson", o.karl));
    std::fs::write(&file, "{}\n").unwrap();
    let (status, unknown) = drop_of(&o, "3", None).await;
    assert_eq!(status, StatusCode::OK, "{unknown}");
    holds(
        &unknown,
        &[
            "Whether turns of this conversation are marked is not known.",
            "If there are any, they stay.",
        ],
    );
    assert!(unknown.contains(r#"name="marked" value="not-known""#));
    let (status, done) = drop_of(&o, "3", Some("not-known")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{done}");
}

/// **A drop and the deletion of a pack say which later conversations need what
/// goes** (Spec 7.13), by the program's word: the second one stands under
/// instructions whose words are in the first. The third holds its own, the very
/// same words, and is not named; the second is named all the same, since a
/// replay of it asks for the first.
///
/// Perturbations: in `analysis::stand_under`, name every later conversation; or
/// look at none; or take `runs_not_held` for it, and the second is not named.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn what_a_later_conversation_needs_is_said_before_it_goes() {
    let Some(o) = talked("what_a_later_conversation_needs").await else {
        return;
    };
    laid(&o, 3, THIRD, &replayable(THIRD), "").await;
    catching(&o).await;
    let needs =
        format!("A later conversation took its standing instructions from it: {SECOND}. No turn");
    let (status, asked) = drop_of(&o, "1", None).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    holds(&asked, &[&needs, "After the drop nobody can read"]);
    lacks(&asked, &["marked", "The marks stay", THIRD]);
    assert!(drop_records(&o).await.is_empty());

    // The same words of a pack, with the marks of every run in it.
    let press = form_of(FIRST, "t-1", &[("press", "correct")]);
    let (status, _, said) = answered(&o, &o.bea_session, press).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let pack_id = "tp-00000000000000a1";
    for laid in [
        "INSERT INTO trace.pack (pack_id, agent_id, count, state, seal, record, bytes, sha256, \
         sealed_at) SELECT 'tp-00000000000000a1', agent_id, 1, 'sealed', repeat('5', 64), \
         'au-00000000000000a1', 9, repeat('7', 64), now() FROM trace.feed",
        "INSERT INTO trace.pack_run VALUES ('tp-00000000000000a1', 'tf-00000000000000f1', 1)",
        "UPDATE trace.run SET closed = true, pack_id = 'tp-00000000000000a1', \
         packed_sha256 = repeat('6', 64), packed_last_hash = end_hash WHERE run_n = 1",
    ] {
        let done = sqlx::query(laid).execute(&o.rig.store().pool).await;
        assert_eq!(done.unwrap().rows_affected(), 1, "{laid}");
    }
    let uri = format!("/agents/{}/trace/pack", o.karl);
    let body = Some(form(&[("pack", pack_id)]));
    let (status, _, asked) = send_as(&o.rig.app, "POST", &uri, body, &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{asked}");
    holds(
        &asked,
        &["1 turn of this pack is marked.", "The marks stay.", &needs],
    );

    // With the second one gone too, nothing stands under the first.
    let (status, _) = drop_of(&o, "2", None).await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    let body = Some(form(&[("pack", pack_id)]));
    let (_, _, alone) = send_as(&o.rig.app, "POST", &uri, body, &o.bea_session).await;
    lacks(&alone, &["later conversation"]);
}

/// **A conversation that begins between the question and the drop stops it**
/// (Spec 7.11, 7.13): the drop waits for the writer's transaction, which looks
/// again, deletes nothing and says why. Asked once more, it goes. A later one
/// whose turn was read stays as it was told, whatever it says after that.
///
/// Where the program could not read them the person is told that, and where there
/// is no program here nothing is asked: one that begins then stops it all the
/// same.
///
/// Perturbations: in `Store::drop_run`, look at no later conversation. In
/// `analysis::stand_under`, keep nothing where the program gives no answer, or where
/// there is none; or hold every later one to the line that it was read to: the
/// last drop is then refused too.
///
/// conforms: web-a-pack-is-deleted-whole-by-a-person
#[tokio::test]
async fn a_conversation_that_begins_after_the_question_stops_the_drop() {
    let Some(mut o) = talked("a_conversation_that_begins_after").await else {
        return;
    };
    // Laid as a replay, which is no conversation, until the drop waits.
    laid(&o, 3, THIRD, &replayable(THIRD), "").await;
    let pool = o.rig.store().pool.clone();
    let replay = "UPDATE trace.run SET replay = 'replay' WHERE run_n = 3";
    sqlx::query(replay).execute(&pool).await.unwrap();
    catching(&o).await;
    let marked = |page: &str| {
        let (_, rest) = page.split_once(r#"name="marked" value=""#).unwrap();
        rest.split_once('"').unwrap().0.to_owned()
    };
    let folder = o.rig.trace_store().join(&o.karl);
    let second = folder.join("tf-00000000000000f1/run-2.ndjson");
    let whole = std::fs::read(&second).unwrap();
    let begins = "UPDATE trace.run SET replay = NULL WHERE run_n = 3";
    let grows = "UPDATE trace.run SET last_n = last_n + 1 WHERE run_n = 3";
    let here = o.rig.app.clone();
    let none = seams_of(&o, &folder.join("no-program"));
    let policy = o.rig.reading_seams().policy;
    let nowhere = crate::surfaces::reading::routes(o.rig.reading_seams(), none);
    let nowhere = nowhere.with_state(o.rig.store().clone());
    let nowhere = crate::surfaces::gate::guard(nowhere, policy);
    for (program, begins, answer) in [
        ("fails", begins, StatusCode::CONFLICT),
        ("is not here", begins, StatusCode::CONFLICT),
        ("reads", begins, StatusCode::CONFLICT),
        ("reads", grows, StatusCode::SEE_OTHER),
    ] {
        let laid = match program {
            "fails" => b"no trace\n",
            _ => &whole[..],
        };
        o.rig.app = match program {
            "is not here" => nowhere.clone(),
            _ => here.clone(),
        };
        std::fs::write(&second, laid).unwrap();
        if begins != grows {
            sqlx::query(replay).execute(&pool).await.unwrap();
        }
        // With no program here there is nothing to ask the person.
        let mut told = None;
        if program != "is not here" {
            let (status, asked) = drop_of(&o, "1", None).await;
            assert_eq!(status, StatusCode::OK, "{asked}");
            let unknown = "Whether a later conversation took its standing instructions";
            assert_eq!(asked.contains(unknown), program == "fails", "{asked}");
            told = Some(marked(&asked));
        }
        let mut busy = pool.begin().await.unwrap();
        sqlx::query("SELECT FROM trace.feed WHERE feed_id = 'tf-00000000000000f1' FOR UPDATE")
            .execute(&mut *busy)
            .await
            .unwrap();
        let before = drop_records(&o).await.len();
        let (dropped, ()) = tokio::join!(drop_of(&o, "1", told.as_deref()), async {
            let until = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
            while drop_records(&o).await.len() == before {
                assert!(tokio::time::Instant::now() < until, "no first record");
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            sqlx::query(begins).execute(&mut *busy).await.unwrap();
            busy.commit().await.unwrap();
        });
        assert_eq!(dropped.0, answer, "{program}: {}", dropped.1);
        let says = dropped.1.contains("Nothing was deleted.");
        assert_eq!(says, answer == StatusCode::CONFLICT, "{}", dropped.1);
    }
}

/// **No mark is made between the number and the drop**: while the writer has
/// the drop still to do, past the page's own wait too, a press on that
/// conversation is refused and says why, so no turn is marked whose person was
/// never told that its trace goes. Every other conversation takes its marks.
///
/// Perturbations (measured 2026-12-30): let the run be marked once the drop is asked, and the press
/// is kept on a trace that the writer then removes; refuse for any run that
/// goes, and the other conversation takes no mark.
#[tokio::test]
async fn no_mark_is_made_while_a_drop_is_on_its_way() {
    use crate::surfaces::trace_settings::DROP_WAIT_FOR_TEST;
    let Some(o) = talked("no_mark_is_made_while").await else {
        return;
    };
    catching(&o).await;
    let mut busy = o.rig.store().pool.begin().await.unwrap();
    sqlx::query("SELECT FROM trace.feed WHERE feed_id = 'tf-00000000000000f1' FOR UPDATE")
        .execute(&mut *busy)
        .await
        .unwrap();
    DROP_WAIT_FOR_TEST.with(|w| w.set(Some(std::time::Duration::ZERO)));
    let (status, asked) = drop_of(&o, "2", None).await;
    DROP_WAIT_FOR_TEST.with(|w| w.set(None));
    assert_eq!(status, StatusCode::ACCEPTED, "{asked}");

    let press = |run| form_of(run, "t-1", &[("press", "correct")]);
    let (status, _, said) = answered(&o, &o.bea_session, press(SECOND)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{said}");
    holds(&said, &["is being dropped, so it takes no more marks."]);
    let (status, _, other) = answered(&o, &o.bea_session, press(FIRST)).await;
    assert_eq!(status, StatusCode::OK, "{other}");
    let marks = kept(&o);
    assert_eq!(marks.len(), 1, "{marks:?}");
    assert_eq!(marks[0]["run"], FIRST);
    busy.rollback().await.unwrap();
}
