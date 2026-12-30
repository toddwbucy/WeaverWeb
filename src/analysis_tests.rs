//! conforms: web-the-analysis-program-is-started-within-its-bounds
//!
//! **The start of the analysis program** (Spec 7.14): its bounds and what
//! each end means, against stand-ins that a test writes, and its first ask
//! against the program itself, of the commit that
//! `install/weaver-analysis.sh` pins.

use std::path::PathBuf;
use std::time::Duration;

use crate::analysis::{Failed, MarkKind, Program, Record};
use crate::test_dir::{script, tempdir};

/// The program itself, where the suite is told of one: `WEAVER_ANALYSIS`
/// names its file. Without it a test says `skipped:`, and the run on GitHub,
/// which builds the program, fails on that word.
pub(crate) fn installed(test: &str) -> Option<Program> {
    match std::env::var_os("WEAVER_ANALYSIS") {
        Some(path) => Some(Program::at(PathBuf::from(path))),
        None => {
            println!("skipped: {test}: WEAVER_ANALYSIS names no program");
            None
        }
    }
}

/// A stand-in whose body is `body`, held to `within` and `most` bytes.
fn standing(dir: &tempfile::TempDir, body: &str, within: Duration, most: usize) -> Program {
    let path = dir.path().join("weaver-analysis");
    script(&path, body);
    Program::at(path).held_to(within, most)
}

const LONG: Duration = Duration::from_secs(20);

/// **What each end means** (contract section 2.8): lines at 0 are the
/// answer, and at 1 an answer with a refusal in it; nothing at 1 is a refused
/// ask, with its word where the program gives one; and any other end, a line
/// cut short, a line that is no JSON, a refusal in an answer without its
/// total and a missing program give no answer. The log says how a failed one
/// ended and nothing that it wrote.
///
/// Perturbations (measured 2026-12-30): take an answer at any status, and the one at 2 is used;
/// leave the last newline unasked, and the cut one is; leave the total
/// unasked, and the one without it is; read a refusal's sentence and not its
/// word, and the two refusals are said alike; write no line of a failure, and
/// the log lacks it; pass the first ask's refusal on, and it says the usage.
#[tokio::test]
async fn each_end_of_the_program_is_read_as_the_contract_says() {
    let dir = tempdir().unwrap();
    let asked = async |body: &str| standing(&dir, body, LONG, 4096).ask(&["chat"], None).await;
    let answer = asked("echo '{\"line\":\"a\"}'; echo '{\"line\":\"total\"}'")
        .await
        .unwrap();
    let lines: Vec<&str> = answer.lines().collect();
    assert_eq!(lines, [r#"{"line":"a"}"#, r#"{"line":"total"}"#]);
    assert!(!answer.refuses);
    assert!(asked("exit 0").await.unwrap().lines().next().is_none());
    let answer = asked("echo '{\"line\":\"total\"}'; exit 1").await.unwrap();
    assert!(answer.refuses);

    let refusal = |reason: &str| {
        format!(
            "echo '{{\"dropped\":[1]}}' >&2; echo '{{\"analysis_refusal\":\"no <b>\"{reason}}}' >&2; exit 1"
        )
    };
    for (member, said) in [
        ("", "The analysis program refused this: no <b>"),
        (
            ",\"reason\":\"a_later_word\"",
            "The analysis program refused this: no <b>",
        ),
        (",\"reason\":\"ask_not_known\"", "older than this page"),
        (",\"reason\":\"marks_line_not_known\"", "No mark is lost."),
    ] {
        let failed = asked(&refusal(member)).await.unwrap_err();
        assert!(matches!(failed, Failed::Refused { .. }), "{failed:?}");
        assert!(failed.said().contains(said), "{member}: {}", failed.said());
    }

    // The first ask of all, refused by one that gives its usage and no word,
    // says that the program is too old.
    let old = standing(&dir, &refusal(""), LONG, 4096);
    let failed = old.mark_kinds().await.unwrap_err();
    assert!(failed.said().contains("older than this page"), "{failed:?}");
    assert!(!format!("{failed:?}").contains("<b>"), "{failed:?}");

    let log = crate::test_log::Captured::default();
    let _logging = crate::test_log::scoped(
        tracing_subscriber::fmt()
            .with_writer(log.clone())
            .with_ansi(false)
            .finish(),
    );
    for body in [
        "echo '{\"line\":\"a\"}'; exit 2",
        "echo '{\"line\":\"a\"}'; exit 1",
        "echo '{\"line\":\"a\"}'; kill -9 $$",
        "printf '{\"line\":\"a\"}'",
        "echo 'secret words'; echo 'secret words' >&2",
        "exit 1",
    ] {
        let failed = asked(body).await.unwrap_err();
        assert!(matches!(failed, Failed::Broke(_)), "{body}: {failed:?}");
        assert!(!format!("{failed:?}").contains("secret"), "{failed:?}");
    }
    let lacking = "echo '{\"line\":\"mark_kind\",\"mark\":\"secret\"}'";
    let failed = standing(&dir, lacking, LONG, 4096).mark_kinds().await;
    assert!(matches!(failed, Err(Failed::Broke(_))), "{failed:?}");
    let log = String::from_utf8(log.0.lock().unwrap().clone()).unwrap();
    assert_eq!(log.matches("failed at its ask `chat`").count(), 6, "{log}");
    let lacks = "a line `mark_kind` of its answer lacks a member";
    assert!(log.contains(lacks), "{log}");
    assert!(
        log.contains("it ended with status 2") && !log.contains("secret"),
        "{log}"
    );
    let nowhere = Program::at(dir.path().join("none"));
    assert_eq!(nowhere.ask(&["chat"], None).await, Err(Failed::NotHere));
}

/// **The program is held to its bounds**: one that does not end is killed at
/// its time, one that answers past its size at once and not at its time, and
/// a third ask waits for a place, or is told that the program is busy, which
/// starts nothing. One that says more than is kept of it still answers.
///
/// Perturbations (measured 2026-12-30): read the answer with no bound, and
/// the long one is ended only at its time; leave the time out, and the slow
/// one runs to its end; give no places, and the third ask is answered at once;
/// keep the first of what it says and read no more, and the last one hangs.
#[tokio::test]
async fn the_program_is_ended_past_its_time_and_its_size() {
    let dir = tempdir().unwrap();
    let mark = dir.path().join("ended");
    let slow = format!("/bin/sleep 1; echo x > {}", mark.display());
    let program = standing(&dir, &slow, Duration::from_millis(300), 4096);
    assert_eq!(program.ask(&["chat"], None).await, Err(Failed::PastBounds));
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!mark.exists(), "the program ran on past its end");

    let started = std::time::Instant::now();
    let long = "while :; do echo '{\"line\":\"a\"}'; done";
    let program = standing(&dir, long, LONG, 4096);
    assert_eq!(program.ask(&["chat"], None).await, Err(Failed::PastBounds));
    assert!(started.elapsed() < LONG / 2, "{:?}", started.elapsed());

    let two = Duration::from_secs(2);
    let program = standing(&dir, "exec /bin/sleep 9", two, 4096);
    let quick = dir.path().join("quick");
    script(&quick, "echo '{}'");
    let third = program.beside_it(quick).held_to(LONG, 4096);
    let args = ["chat"];
    let started = std::time::Instant::now();
    let after = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let answered = third.ask(&args, None).await;
        (answered.is_ok(), started.elapsed())
    };
    let busy = (program.ask(&args, None), program.ask(&args, None));
    let (one, other, (answered, at)) = tokio::join!(busy.0, busy.1, after);
    assert_eq!(
        (one, other),
        (Err(Failed::PastBounds), Err(Failed::PastBounds))
    );
    assert!(answered && at >= two, "it waited for a place: {at:?}");

    let ran = dir.path().join("ran");
    let marker = dir.path().join("marker");
    script(&marker, &format!("echo x > {}; echo '{{}}'", ran.display()));
    // Both places are held until the third is answered, however long it takes.
    let program = standing(&dir, "exec /bin/sleep 60", LONG * 3, 4096);
    let third = program
        .beside_it(marker)
        .waiting(Duration::from_millis(500));
    let busy = async { tokio::join!(program.ask(&args, None), program.ask(&args, None)) };
    let told = tokio::select! {
        biased;
        ended = busy => panic!("the places were given up: {ended:?}"),
        told = third.ask(&args, None) => told,
    };
    assert_eq!(told, Err(Failed::Busy));
    assert!(!ran.exists(), "nothing was started");

    let says = "/usr/bin/head -c 300000 /dev/zero >&2; echo '{}'";
    let program = standing(&dir, says, two, 4096);
    assert!(program.ask(&args, None).await.is_ok());
}

/// **What a start gives the program**: the arguments as they are, one each,
/// with no shell between; an empty environment; the root as its folder; and
/// a person's words on its standard input and in no argument. With none, its
/// standard input is at its end.
///
/// Perturbations (measured 2026-12-30): keep the environment, and its size is not what a start
/// gives; hand the words as an argument, and they stand among them.
#[tokio::test]
async fn a_start_gives_the_program_its_arguments_and_nothing_else() {
    let dir = tempdir().unwrap();
    let body = r#"/usr/bin/env | /bin/grep -v -E '^(PWD|SHLVL|_|OLDPWD)=' > "$0.env"
for one in "$@"; do printf '%s\n' "$one"; done > "$0.args"
/bin/cat > "$0.in"; pwd > "$0.pwd"; echo '{}'"#;
    let program = standing(&dir, body, LONG, 4096);
    let args = ["mark", "$(id) ; 'x' \"y\"", "--by", "a b"];
    let read = |name: &str| {
        std::fs::read_to_string(dir.path().join(format!("weaver-analysis.{name}"))).unwrap()
    };
    program
        .ask(&args, Some(b"{\"note\":\"mine\"}"))
        .await
        .unwrap();
    assert_eq!(read("env"), "");
    assert_eq!(read("args").lines().collect::<Vec<_>>(), args);
    assert_eq!(read("in"), "{\"note\":\"mine\"}");
    assert_eq!(read("pwd"), "/\n");
    program.ask(&args, None).await.unwrap();
    assert_eq!(read("in"), "");
}

/// **A record reaches the program as a pipe**, between the ask and its
/// options: its committed bytes and no more, though the file holds others
/// behind them, and more of them than a pipe holds at once. One that is
/// missing or shorter than its row starts nothing. A program that ends
/// without opening its pipe still ends the ask. No ask leaves its folder.
///
/// Perturbations (measured 2026-12-30): hand over the whole file; leave the folder; open the file
/// without its length; wait for the pipes before the program's end.
#[tokio::test]
async fn a_record_is_handed_over_as_a_pipe_up_to_its_committed_bytes() {
    let dir = tempdir().unwrap();
    let body = r#"printf '%s\n' "$@" > "$0.args"; /bin/ls -ld "${2%/*}" "$2" > "$0.ls"
/bin/cat "$2" > "$0.a"; /bin/cat "$3" > "$0.b"; echo '{}'"#;
    let program = standing(&dir, body, LONG, 4096);
    let long = "a line of the run\n".repeat(20_000);
    let run = dir.path().join("run");
    std::fs::write(&run, format!("{long}half a li")).unwrap();
    let record = |path: &std::path::Path, committed: usize| Record {
        bytes: path.to_owned().into(),
        committed: committed as u64,
    };
    let read = |name: &str| {
        std::fs::read_to_string(dir.path().join(format!("weaver-analysis.{name}"))).unwrap()
    };
    let both = vec![record(&run, long.len()), record(&run, 7)];
    let asked = program.ask_of(&["chat"], both, &["--brief"], None).await;
    asked.unwrap();
    assert!(read("a") == long, "{} bytes", read("a").len());
    assert_eq!(read("b"), "a line ");
    let args = read("args");
    let args: Vec<&str> = args.lines().collect();
    let [ask, first, second, option] = args[..] else {
        panic!("{args:?}");
    };
    assert_eq!((ask, option), ("chat", "--brief"));
    assert_ne!(first, second);
    let listed = read("ls");
    let modes: Vec<&str> = listed.lines().map(|line| &line[..10]).collect();
    assert_eq!(modes, ["drwx------", "prw-------"], "{listed}");
    let folder = std::path::Path::new(first).parent().unwrap();
    assert!(!folder.exists());

    // Neither a file that is gone nor one shorter than its row is asked of.
    for (path, committed) in [(dir.path().join("gone"), 1), (run.clone(), long.len() + 10)] {
        std::fs::remove_file(dir.path().join("weaver-analysis.args")).unwrap_or_default();
        let one = vec![record(&path, committed)];
        let failed = program.ask_of(&["chat"], one, &[], None).await.unwrap_err();
        assert!(matches!(failed, Failed::Unread), "{failed:?}");
        assert!(!dir.path().join("weaver-analysis.args").exists());
    }

    let body = r#"echo "$2" > "$0.path"; echo '{}'"#;
    let blind = standing(&dir, body, LONG, 4096);
    let one = vec![record(&run, long.len())];
    blind.ask_of(&["chat"], one, &[], None).await.unwrap();
    let path = read("path");
    let folder = std::path::Path::new(path.trim()).parent().unwrap();
    assert!(!folder.exists() && folder.is_absolute());
}

/// **The pinned program answers this server's first ask**: the marks there
/// are, each with its words, and Right taking the place of Wrong. An ask that
/// it does not know is refused by its word.
///
/// Perturbation: pin a program from before the word, and the refusal carries
/// none.
#[tokio::test]
async fn the_pinned_program_names_its_marks() {
    let Some(program) = installed("the_pinned_program_names_its_marks") else {
        return;
    };
    let kinds = program.mark_kinds().await.unwrap();
    let of = |mark: &str| -> &MarkKind { kinds.iter().find(|k| k.mark == mark).expect(mark) };
    assert_eq!(of("correct").words, "Right");
    assert!(of("correct").replaces.contains(&"incorrect".to_owned()));
    assert!(
        of("incorrect")
            .texts
            .iter()
            .any(|t| t.member == "right_answer")
    );
    assert!(kinds.iter().all(|k| !k.retired && !k.words.is_empty()));
    let failed = program.ask(&["no-such-ask"], None).await.unwrap_err();
    let Failed::Refused { reason, .. } = failed else {
        panic!("{failed:?}");
    };
    assert_eq!(reason.as_deref(), Some("ask_not_known"));
}
