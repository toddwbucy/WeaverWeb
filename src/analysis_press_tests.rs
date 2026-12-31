//! conforms: web-a-mark-is-one-press-and-no-words-are-lost
//!
//! **The marks beside the open turn** (Spec 6.7), against the analysis
//! program itself and the made-up talk of `analysis_tab_tests`.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use tower::ServiceExt;

use crate::admin_tests::{send_as, signed_in};
use crate::analysis_tab_tests::{FIRST, SECOND, chained, events, holds, lacks, laid, page, talked};
use crate::analysis_tab_tests::{turn, words};
use crate::host;
use crate::passkeys_tests::{ORIGIN, authenticator};
use crate::replay_ask_tests::mark_replay;
use crate::verbs_tests::Operated;

/// A form of the turn `t-1` of the second conversation.
fn form(fields: &[(&str, &str)]) -> String {
    form_of(SECOND, "t-1", fields)
}

pub(crate) fn form_of(run: &str, turn: &str, fields: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .append_pair("run", run)
        .append_pair("turn", turn)
        .extend_pairs(fields)
        .finish()
}

/// A press as the page's own script sends it: its status, and the column.
async fn pressed_by(o: &Operated, session: &str, form: String) -> (StatusCode, String) {
    let (status, _, text) = answered(o, session, form).await;
    (status, text)
}

pub(crate) async fn answered(
    o: &Operated,
    session: &str,
    form: String,
) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .method("POST")
        .uri(format!("/workbench/analysis/{}/mark", o.karl))
        .header(header::ORIGIN, ORIGIN)
        .header(header::COOKIE, format!("__Host-weaver_session={session}"))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header("hx-request", "true")
        .body(Body::from(form))
        .unwrap();
    let response = o.rig.app.clone().oneshot(request).await.unwrap();
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await;
    let text = String::from_utf8(bytes.unwrap().to_vec()).unwrap();
    (status, headers, text)
}

/// What the page is given, over `program` as the analysis program.
pub(crate) fn seams_of(
    o: &Operated,
    program: &std::path::Path,
) -> crate::surfaces::analysis::Seams {
    let policy = crate::surfaces::gate::Policy {
        origin: Some(ORIGIN.to_owned()),
        idle: std::time::Duration::from_secs(3600),
        absolute: std::time::Duration::from_secs(12 * 3600),
        write_bound: std::time::Duration::from_secs(60),
        standing: None,
    };
    crate::surfaces::analysis::Seams::new(
        policy,
        crate::analysis::Program::at(program.to_owned()),
        o.rig.trace_store(),
        crate::marks::Marks::at(o.rig.marks_dir()),
    )
}

/// The page over a program that does `body` first, and the real one's work
/// where that ends in nothing.
pub(crate) fn stood_in(o: &mut Operated, program: &std::path::Path, body: &str) {
    let real = std::env::var("WEAVER_ANALYSIS").unwrap();
    crate::test_dir::script(program, &format!("{body}\nexec '{real}' \"$@\"\n"));
    let seams = seams_of(o, program);
    o.rig.app = crate::surfaces::analysis::routes(seams, o.rig.listener.clone())
        .with_state(o.rig.store().clone());
}

pub(crate) async fn pressed(o: &Operated, fields: &[(&str, &str)]) -> String {
    let (status, column) = pressed_by(o, &o.bea_session, form(fields)).await;
    assert_eq!(status, StatusCode::OK, "{fields:?}: {column}");
    column
}

/// The lines of the agent's marks file.
pub(crate) fn kept(o: &Operated) -> Vec<serde_json::Value> {
    let file = o.rig.marks_dir().join(format!("{}.ndjson", o.karl));
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let lines = text.lines().map(serde_json::from_str);
    lines.collect::<Result<_, _>>().unwrap()
}

/// Whether the button of `mark` is drawn as pressed.
fn on(column: &str, mark: &str) -> bool {
    let button = column.split(&format!(r#"id="mark-{mark}""#)).nth(1);
    let button = button.unwrap_or_else(|| panic!("no button {mark}: {column}"));
    let state = button.split("aria-pressed=\"").nth(1).unwrap();
    state.starts_with("true")
}

/// What stands in the box of `member`.
fn boxed(column: &str, member: &str) -> String {
    let after = column.split(&format!(r#"name="text-{member}""#)).nth(1);
    let after = after.unwrap_or_else(|| panic!("no box {member}: {column}"));
    let text = after.split_once(">\n").unwrap().1;
    crate::page_words::decoded(text.split("</textarea>").next().unwrap())
}

/// What the question's form carries of the words that it shows.
fn shown(column: &str) -> String {
    let field = column.split(r#"name="shown" value=""#).nth(1);
    let field = field.unwrap_or_else(|| panic!("no question: {column}"));
    field.split('"').next().unwrap().to_owned()
}

fn yes_to<'a>(fields: &[(&'a str, &'a str)], shown: &'a str) -> Vec<(&'a str, &'a str)> {
    [fields, &[("shown", shown)]].concat()
}

/// **One press saves a mark at once**, with who made it, and the page stays
/// on the turn: the column says so, and so does the list. A second press
/// writes nothing, and one that is taken back leaves nothing in its place.
/// Without the page's script the same press answers the whole page.
#[tokio::test]
async fn one_press_saves_a_mark_and_the_page_stays_on_its_turn() {
    let Some(o) = talked("one_press").await else {
        return;
    };
    let before = page(&o, &turn(SECOND, "t-1")).await;
    holds(
        &before,
        &["Your marks 1 Right 2 Wrong 3 Should have looked From here"],
    );
    lacks(&before, &["Take back", "marked"]);
    let column = pressed(&o, &[("press", "correct")]).await;
    assert!(on(&column, "correct") && !on(&column, "incorrect"));
    holds(
        &column,
        &["Right is saved. You can add words.", "Right 1 marked"],
    );
    let lines = kept(&o);
    assert_eq!(lines.len(), 1);
    for (member, value) in [
        ("run", SECOND),
        ("turn", "t-1"),
        ("mark", "correct"),
        ("by", "bea"),
        ("by_id", o.bea.as_str()),
    ] {
        assert_eq!(lines[0][member], value, "{member}");
    }
    pressed(&o, &[("press", "correct"), ("open", "correct")]).await;
    assert_eq!(kept(&o).len(), 1, "a second press writes nothing");

    // The other turn is the reader's own next one, and it has no mark.
    let other = page(&o, &turn(SECOND, "t-2")).await;
    holds(&other, &["28 Dec, 16:40 4 turns 1 marked"]);
    lacks(&other, &["Take back"]);

    let uri = format!("/workbench/analysis/{}/mark", o.karl);
    let whole = form(&[("press", "incorrect"), ("open", "correct")]);
    let (status, _, whole) = send_as(&o.rig.app, "POST", &uri, Some(whole), &o.bea_session).await;
    assert_eq!(status, StatusCode::OK, "{whole}");
    holds(
        &whole,
        &[
            "Wrong is saved.",
            "28 December 2026, 16:40 UTC",
            "You told me so on 20 December.",
        ],
    );
    assert!(on(&whole, "incorrect") && !on(&whole, "correct"));

    // It has no words, so it is taken back unasked.
    let back = pressed(&o, &[("back", "incorrect"), ("open", "incorrect")]).await;
    holds(&back, &["Wrong is taken back."]);
    assert!(!on(&back, "incorrect") && !on(&back, "correct"));
    lacks(&back, &["marked"]);
    assert_eq!(kept(&o).len(), 3);
    let again = pressed(&o, &[("back", "incorrect")]).await;
    holds(&again, &["Wrong did not stand here any more."]);
    assert_eq!(kept(&o).len(), 3, "nothing stood to be taken back");
}

/// **No press beside the marks makes a Replay mark**, which the press that
/// begins a replay makes itself. One that stands can still be taken back, and
/// the words that came with such a press are kept.
///
/// Perturbations: draw its button where it does not stand; or let the press of
/// an old page make one.
#[tokio::test]
async fn a_replay_mark_is_made_by_no_press_beside_the_marks() {
    let Some(o) = talked("a_replay_mark_is_made").await else {
        return;
    };
    let before = page(&o, &turn(SECOND, "t-1")).await;
    assert!(!before.contains(r#"id="mark-replay""#), "{before}");
    pressed(&o, &[("press", "incorrect")]).await;
    let old = [
        ("press", "replay"),
        ("open", "incorrect"),
        ("text-note", "kept"),
        ("was-note", ""),
    ];
    for act in ["press", "sure"] {
        let mut old = old;
        old[0].0 = act;
        let (status, column) = pressed_by(&o, &o.bea_session, form(&old)).await;
        assert_eq!(status, StatusCode::CONFLICT, "{column}");
        holds(
            &column,
            &["A turn is replayed by the button under the marks"],
        );
        assert_eq!(boxed(&column, "note"), "kept");
    }
    assert!(kept(&o).iter().all(|mark| mark["mark"] == "incorrect"));
    assert_eq!(kept(&o).last().unwrap()["note"], "kept");

    assert!(mark_replay(&o, SECOND, "t-1", true).await);
    assert!(!mark_replay(&o, SECOND, "t-1", true).await, "it stands");
    let stands = page(&o, &turn(SECOND, "t-1")).await;
    assert!(on(&stands, "replay"), "{stands}");
    let back = pressed(&o, &[("back", "replay"), ("open", "replay")]).await;
    holds(&back, &["Replay is taken back."]);
    assert!(!back.contains(r#"id="mark-replay""#), "{back}");
}

/// **No press loses a word**: words typed for one mark are kept when another
/// is pressed, and one that would drop them asks first and writes nothing.
/// The note goes over to the mark that takes the place.
#[tokio::test]
async fn words_go_with_every_press_and_none_is_dropped_unasked() {
    let Some(o) = talked("words_go_with").await else {
        return;
    };
    let column = pressed(&o, &[("press", "incorrect")]).await;
    assert_eq!(boxed(&column, "right_answer"), "");
    // Typed, and then another button pressed: both are kept.
    let typed = [
        ("press", "should_have_looked"),
        ("open", "incorrect"),
        ("text-note", "  two\r\nlines"),
        ("was-note", ""),
        ("text-right_answer", "On <b>Monday</b>."),
        ("was-right_answer", ""),
    ];
    let column = pressed(&o, &typed).await;
    assert!(on(&column, "incorrect") && on(&column, "should_have_looked"));
    let again = pressed(
        &o,
        &[("press", "incorrect"), ("open", "should_have_looked")],
    )
    .await;
    assert_eq!(boxed(&again, "note"), "  two\nlines");
    assert_eq!(boxed(&again, "right_answer"), "On <b>Monday</b>.");
    let before = kept(&o).len();

    let asks = pressed(&o, &[("press", "correct"), ("open", "incorrect")]).await;
    holds(
        &asks,
        &[
            "Right takes the place of Wrong, and these words of yours would go with it:",
            "<b>Monday</b>",
            "Mark it Right",
            "Keep Wrong",
        ],
    );
    assert!(on(&asks, "incorrect") && !on(&asks, "correct"));
    assert_eq!(kept(&o).len(), before, "a question writes nothing");
    let stays = pressed(&o, &[("keep", "incorrect"), ("open", "incorrect")]).await;
    assert!(on(&stays, "incorrect"));
    assert_eq!(kept(&o).len(), before);

    let yes = [("sure", "correct"), ("open", "incorrect")];
    let right = pressed(&o, &yes_to(&yes, &shown(&asks))).await;
    assert!(on(&right, "correct") && !on(&right, "incorrect") && on(&right, "should_have_looked"));
    assert_eq!(boxed(&right, "note"), "  two\nlines");
    assert_eq!(kept(&o).last().unwrap()["note"], "  two\nlines");

    // A mark with words asks before it is taken back too, with the ones
    // that were typed and not saved among them.
    let before = kept(&o).len();
    let typed = [
        ("back", "correct"),
        ("open", "correct"),
        ("text-note", "three"),
        ("was-note", "  two\nlines"),
    ];
    let asks = pressed(&o, &typed).await;
    holds(
        &asks,
        &[
            "These words go when Right is taken back: Note three",
            "Take back Right",
            "Keep Right",
        ],
    );
    assert_eq!(boxed(&asks, "note"), "three");
    assert!(asks.contains("data-unsaved"), "{asks}");
    assert_eq!(kept(&o).len(), before);
    let mut gone = typed;
    gone[0].0 = "gone";
    let gone = pressed(&o, &yes_to(&gone, &shown(&asks))).await;
    holds(&gone, &["Right is taken back."]);
    assert!(!on(&gone, "correct"));
    assert_eq!(kept(&o).len(), before + 1);
}

/// **A page that was drawn earlier takes nothing back**: each box is sent
/// with what it was drawn with, so only what the person changed is written.
/// Words of a mark that went meanwhile stay in their box, and nothing is
/// written.
#[tokio::test]
async fn words_from_a_page_drawn_earlier_take_nothing_back() {
    let Some(o) = talked("words_from_a_page").await else {
        return;
    };
    pressed(&o, &[("press", "incorrect")]).await;
    let one = [
        ("save", "incorrect"),
        ("open", "incorrect"),
        ("text-note", "first window"),
        ("was-note", ""),
        ("text-right_answer", ""),
        ("was-right_answer", ""),
    ];
    let column = pressed(&o, &one).await;
    holds(&column, &["Wrong is saved with its words."]);
    let two = [
        ("save", "incorrect"),
        ("open", "incorrect"),
        ("text-note", ""),
        ("was-note", ""),
        ("text-right_answer", "second window"),
        ("was-right_answer", ""),
    ];
    let column = pressed(&o, &two).await;
    assert_eq!(boxed(&column, "note"), "first window");
    assert_eq!(boxed(&column, "right_answer"), "second window");

    // Two windows wrote in the same box: the later one is told what stands.
    let same = [
        ("save", "incorrect"),
        ("open", "incorrect"),
        ("text-note", "third window"),
        ("was-note", ""),
    ];
    let before = kept(&o).len();
    let (status, told) = pressed_by(&o, &o.bea_session, form(&same)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(
        &told,
        &[
            "other ones were written here in another window since",
            "Note: first window",
        ],
    );
    assert_eq!(boxed(&told, "note"), "third window");
    assert_eq!(boxed(&told, "right_answer"), "second window");
    assert_eq!(kept(&o).len(), before);
    let mut anew = same;
    anew[3].1 = "first window";
    let column = pressed(&o, &anew).await;
    assert_eq!(boxed(&column, "note"), "third window");

    let asks = pressed(&o, &[("back", "incorrect")]).await;
    pressed(&o, &yes_to(&[("gone", "incorrect")], &shown(&asks))).await;
    let before = kept(&o).len();
    let (status, gone) = pressed_by(&o, &o.bea_session, form(&one)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    holds(
        &gone,
        &["This mark was taken back or replaced in another window"],
    );
    assert_eq!(boxed(&gone, "note"), "first window");
    assert!(gone.contains("data-unsaved"), "{gone}");
    assert_eq!(kept(&o).len(), before);
    // Pressed again, the mark is made with them.
    let mut anew = one;
    anew[0] = ("press", "incorrect");
    let column = pressed(&o, &anew).await;
    assert!(on(&column, "incorrect"));
    assert_eq!(boxed(&column, "note"), "first window");

    // The other window took the mark's place meanwhile, with a note of its
    // own: that one would go, so it is asked about, and what was typed stays.
    pressed(&o, &[("press", "correct")]).await;
    let theirs = [
        ("save", "correct"),
        ("open", "correct"),
        ("text-note", "of Right"),
        ("was-note", "first window"),
    ];
    pressed(&o, &theirs).await;
    let before = kept(&o).len();
    let mut late = one;
    late[0] = ("press", "incorrect");
    late[2] = ("text-note", "of Wrong");
    let asks = pressed(&o, &late).await;
    holds(
        &asks,
        &[
            "Wrong takes the place of Right",
            "Note of Right",
            "Mark it Wrong",
        ],
    );
    assert_eq!(boxed(&asks, "note"), "of Wrong");
    assert_eq!(kept(&o).len(), before);
    late[0].0 = "sure";
    let column = pressed(&o, &yes_to(&late, &shown(&asks))).await;
    assert!(on(&column, "incorrect") && !on(&column, "correct"));
    assert_eq!(boxed(&column, "note"), "of Wrong");
}

/// **A yes is to the words that the question showed**: where another window
/// wrote others since, those are asked about first, and nothing goes. The
/// same holds for a box that was emptied over words it never showed.
///
/// Perturbations (measured 2026-12-30): take a mark back without the words that its boxes did not
/// show, and the other window's go unasked; take any yes as one to all words,
/// and the later ones go by it.
#[tokio::test]
async fn a_yes_is_to_the_words_that_were_shown() {
    let Some(o) = talked("a_yes_is_to_the_words").await else {
        return;
    };
    let writes = async |member: &str, was: &str, text: &str| {
        let (was_of, text_of) = (format!("was-{member}"), format!("text-{member}"));
        let fields = [
            ("save", "incorrect"),
            ("open", "incorrect"),
            (was_of.as_str(), was),
            (text_of.as_str(), text),
        ];
        pressed(&o, &fields).await;
    };
    pressed(&o, &[("press", "incorrect")]).await;
    writes("note", "", "old").await;
    writes("note", "old", "new").await;
    let before = kept(&o).len();
    let emptied = [
        ("back", "incorrect"),
        ("open", "incorrect"),
        ("was-note", "old"),
        ("text-note", ""),
    ];
    let asks = pressed(&o, &emptied).await;
    holds(
        &asks,
        &["These words go when Wrong is taken back: Note new"],
    );
    assert_eq!(kept(&o).len(), before);

    // Another window writes between the question and its answer.
    for (first, yes, says) in [
        ("back", "gone", "These words go when Wrong is taken back:"),
        ("press", "sure", "Right takes the place of Wrong"),
    ] {
        let mark = if first == "back" {
            "incorrect"
        } else {
            "correct"
        };
        let column = pressed(&o, &[("press", "incorrect")]).await;
        writes("right_answer", &boxed(&column, "right_answer"), "Monday").await;
        let asks = pressed(&o, &[(first, mark)]).await;
        holds(&asks, &[says, "Monday"]);
        writes("right_answer", "Monday", "Friday").await;
        let before = kept(&o).len();
        let again = pressed(&o, &yes_to(&[(yes, mark)], &shown(&asks))).await;
        holds(&again, &[says, "Friday"]);
        assert_eq!(
            kept(&o).len(),
            before,
            "{yes}: nothing goes by an older yes"
        );
        let done = pressed(&o, &yes_to(&[(yes, mark)], &shown(&again))).await;
        assert!(!on(&done, "incorrect"), "{yes}: {done}");
        assert_eq!(kept(&o).len(), before + 1);
    }
}

/// **The list counts a mark of the open conversation only where its trace
/// still bears it**, and says of the others, once, that they are not checked.
#[tokio::test]
async fn the_list_says_which_marks_are_not_checked() {
    let Some(o) = talked("the_list_says_which").await else {
        return;
    };
    const UNCHECKED: &str = "Only the marks of the open conversation are checked";
    pressed(&o, &[("press", "correct")]).await;
    let open = page(&o, &turn(SECOND, "t-1")).await;
    holds(&open, &["28 Dec, 16:40 4 turns 1 marked"]);
    lacks(&open, &[UNCHECKED]);
    let first = form_of(FIRST, "t-1", &[("press", "correct")]);
    let (status, first) = pressed_by(&o, &o.bea_session, first).await;
    assert_eq!(status, StatusCode::OK, "{first}");

    // Both turns hold other lines than their marks were made on.
    let lines = kept(&o).into_iter().map(|mut line| {
        line["turn_sha256"] = "0".repeat(64).into();
        format!("{line}\n")
    });
    let file = o.rig.marks_dir().join(format!("{}.ndjson", o.karl));
    std::fs::write(file, lines.collect::<String>()).unwrap();
    let open = page(&o, &turn(SECOND, "t-1")).await;
    holds(&open, &["20 Dec, 09:15 2 turns 1 marked", UNCHECKED]);
    lacks(&open, &["28 Dec, 16:40 4 turns 1 marked"]);

    // One that is open without a turn is held to its trace all the same.
    let other = page(&o, &turn(SECOND, "t-99")).await;
    lacks(&other, &["28 Dec, 16:40 4 turns 1 marked"]);

    // Where its trace cannot be read, no mark of the list is checked.
    let file = o
        .rig
        .trace_store()
        .join(&o.karl)
        .join("tf-00000000000000f1");
    std::fs::write(file.join("run-2.ndjson"), b"").unwrap();
    let unread = page(&o, &turn(SECOND, "t-1")).await;
    holds(
        &unread,
        &[
            "28 Dec, 16:40 1 marked",
            "20 Dec, 09:15 1 marked",
            "The marks in this list are not checked against their traces.",
        ],
    );
    lacks(&unread, &[UNCHECKED]);
}

/// **A list whose marks could not be read says so**, and draws no
/// conversation as one without a mark: the open one's are asked for apart,
/// so they may be there though the others' are not.
///
/// Perturbation (measured 2026-12-30): say nothing of an ask that failed, and the other
/// conversation reads as one without a mark.
#[tokio::test]
async fn a_list_without_the_others_marks_says_so() {
    let Some(mut o) = talked("a_list_without_the_others").await else {
        return;
    };
    pressed(&o, &[("press", "correct")]).await;
    let first = form_of(FIRST, "t-1", &[("press", "correct")]);
    pressed_by(&o, &o.bea_session, first).await;
    let dir = crate::test_dir::tempdir().unwrap();
    // The first fails at the file alone, the second at the trace as well.
    for (n, (fails, says)) in [
        (
            r#"[ "$1$#" = marks2 ]"#,
            "The marks of the other conversations could not be read,",
        ),
        (
            r#"[ "$1" = marks ]"#,
            "The marks could not be read, so this list",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let program = dir.path().join(format!("stand-in-{n}"));
        stood_in(&mut o, &program, &format!("{fails} && exit 3"));
        let open = page(&o, &turn(SECOND, "t-1")).await;
        holds(&open, &[says]);
        assert_eq!(open.contains("1 marked"), n == 0, "{open}");
    }
}

/// **A press runs to its end though nobody waits for it**: a person who
/// marks a turn and goes on at once has marked it.
#[tokio::test]
async fn a_press_whose_page_is_left_is_still_kept() {
    let Some(o) = talked("a_press_whose_page").await else {
        return;
    };
    let session = o.bea_session.clone();
    let mut left = Box::pin(pressed_by(&o, &session, form(&[("press", "correct")])));
    // Polled as far as it goes without a wait, and then dropped.
    std::future::poll_fn(|cx| {
        for _ in 0..8 {
            assert!(left.as_mut().poll(cx).is_pending());
        }
        std::task::Poll::Ready(())
    })
    .await;
    drop(left);
    let until = tokio::time::Instant::now() + std::time::Duration::from_secs(20);
    while kept(&o).is_empty() {
        assert!(tokio::time::Instant::now() < until, "the mark never came");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(kept(&o)[0]["mark"], "correct");
}

/// **Each person's marks are their own**, and everybody who may read the
/// turn sees them all. Whoever holds no grant marks nothing.
#[tokio::test]
async fn another_persons_mark_is_shown_and_never_replaced() {
    let Some(o) = talked("another_persons_mark").await else {
        return;
    };
    pressed(&o, &[("press", "incorrect")]).await;
    let store = o.rig.store().clone();
    let (cal, cal_session) = signed_in(&o.rig.app, &store, &mut authenticator(), "cal").await;
    let refused = pressed_by(&o, &cal_session, form(&[("press", "correct")])).await;
    assert_eq!(refused.0, StatusCode::NOT_FOUND);
    assert_eq!(kept(&o).len(), 1);
    let granted = host::grant_add(&store, &cal, "observer", Some(&o.karl), None).await;
    assert!(granted.ok, "{}", granted.value);
    let looks = [
        ("press", "should_have_looked"),
        ("open", "should_have_looked"),
        ("text-look_for", "bean \u{202e}watering"),
        ("was-look_for", ""),
    ];
    let (status, cals) = pressed_by(&o, &cal_session, form(&looks)).await;
    assert_eq!(status, StatusCode::OK, "{cals}");
    holds(&cals, &["bea: Wrong"]);
    assert!(!on(&cals, "incorrect"));
    let beas = page(&o, &turn(SECOND, "t-1")).await;
    assert!(on(&beas, "incorrect") && !on(&beas, "should_have_looked"));
    holds(&beas, &["cal: Should have looked", "bean watering"]);
    assert!(!beas.contains('\u{202e}'));
}

/// **A turn that takes no mark says why and offers none**, and where nothing
/// can be written the words stay in their box and the page says that they
/// are not saved.
#[tokio::test]
async fn what_cannot_be_marked_or_written_is_said() {
    let Some(o) = talked("what_cannot_be_marked").await else {
        return;
    };
    let third = "2026-12-29T08:00:00.000Z-a1-0000000000000003";
    let opened: Vec<String> = events(FIRST)[..4]
        .iter()
        .map(|event| event.replace(FIRST, third))
        .collect();
    let opened: Vec<&str> = opened.iter().map(String::as_str).collect();
    laid(&o, 3, third, &chained(third, &opened, false), "").await;
    let open = page(&o, &turn(third, "t-1")).await;
    holds(
        &open,
        &["This turn takes no mark. This turn has not ended."],
    );
    assert!(!open.contains("name=\"press\""), "{open}");
    let press = form_of(third, "t-1", &[("press", "correct")]);
    let (status, refused) = pressed_by(&o, &o.bea_session, press).await;
    assert_eq!(status, StatusCode::CONFLICT, "{refused}");
    assert!(kept(&o).is_empty(), "{}", words(&refused));

    let bad = [
        form(&[("press", "no-such-mark")]),
        form(&[]),
        "press=correct".to_owned(),
    ];
    for bad in bad {
        let (status, headers, _) = answered(&o, &o.bea_session, bad).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        // Said in its own line, so that the boxes stay.
        assert_eq!(headers["hx-retarget"], "#look-said");
        assert_eq!(headers["hx-reswap"], "textContent");
    }
    // What would be a page of its own, or no answer that the browser draws.
    let nobody = answered(&o, "nobody", form(&[("press", "correct")])).await;
    assert_eq!(nobody.0, StatusCode::UNAUTHORIZED);
    assert_eq!(nobody.1["hx-retarget"], "#look-said");
    assert!(nobody.2.starts_with("You are signed out"), "{}", nobody.2);
    let vast = "x".repeat(1024 * 1024);
    let vast = form(&[("press", "correct"), ("text-note", vast.as_str())]);
    let vast = answered(&o, &o.bea_session, vast).await;
    assert_eq!(vast.0, StatusCode::CONFLICT);
    assert!(vast.2.starts_with("These words are too long"), "{}", vast.2);
    let gone = form_of("r-gone", "t-1", &[("press", "correct")]);
    let (status, _) = pressed_by(&o, &o.bea_session, gone).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    pressed(&o, &[("press", "incorrect")]).await;
    let long = "x".repeat(16 * 1024 + 1);
    let past = [
        ("save", "incorrect"),
        ("open", "incorrect"),
        ("text-note", long.as_str()),
        ("was-note", ""),
    ];
    let (status, past) = pressed_by(&o, &o.bea_session, form(&past)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(boxed(&past, "note"), long);
    assert_eq!(kept(&o).len(), 1);

    // The folder is gone, and a file stands in its place.
    let folder = o.rig.marks_dir();
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, "").unwrap();
    let typed = [
        ("save", "incorrect"),
        ("open", "incorrect"),
        ("text-note", "kept here"),
        ("was-note", ""),
    ];
    let (status, lost) = pressed_by(&o, &o.bea_session, form(&typed)).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    holds(&lost, &["This could not be written to the disk"]);
    assert_eq!(boxed(&lost, "note"), "kept here");
    assert!(lost.contains("data-unsaved"), "{lost}");
}
