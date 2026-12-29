//! **`weaver-wire-test`'s tests** (Spec 2.16, 8.4 and section 9's rows owed
//! to child 2). Each runs the real service on a socket in a temporary
//! folder, over drafts the test plants, with the Python found first on the
//! test's own `PATH` and its version named in the config. A draft that
//! dials out dials a listener the test holds on loopback, and a draft that
//! connects to a socket connects to one the test holds, so even a runner
//! that failed to hold the test apart would reach nothing past this
//! process. A process a draft leaves behind writes beats to a folder
//! outside the test's, which the test watches, since its pid is the PID
//! namespace's and names nothing outside it.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::watch;

use crate::claude::asks::{Answer, TestState};
use crate::claude::fixtures;
use crate::claude::service;
use crate::claude::tester::{self, Limits, Tester, TesterConfig};

/// The first `python3` on the test's `PATH`. A test of the runner needs a
/// Python and fails without one, never passing by skipping.
fn python3() -> PathBuf {
    let path = std::env::var_os("PATH").expect("the test's PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join("python3"))
        .find(|p| p.is_file())
        .expect("no python3 on the test's PATH: the runner's tests need one")
}

/// That Python's major and minor version.
fn version_of(python: &Path) -> String {
    let out = std::process::Command::new(python)
        .args([
            "-I",
            "-c",
            "import sys; print('%d.%d' % sys.version_info[:2])",
        ])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

struct Rig {
    _dir: tempfile::TempDir,
    _sockets: tempfile::TempDir,
    root: PathBuf,
    socket: PathBuf,
    drafts: PathBuf,
    scratch: PathBuf,
    /// A folder outside every test's, where a draft leaves its marks.
    outside: PathBuf,
    _stop: watch::Sender<bool>,
}

fn limits() -> Limits {
    Limits {
        test: Duration::from_secs(30),
        grace: Duration::from_secs(2),
        ..Limits::default()
    }
}

/// A config for a rig rooted at `root`, its Python `python3` and its
/// version that Python's.
fn config(root: &Path, socket: &Path, offset: u32) -> TesterConfig {
    let python = python3();
    TesterConfig {
        socket: socket.to_path_buf(),
        // SAFETY: `getuid` reads this process's uid and cannot fail.
        server_uid: unsafe { libc::getuid() } + offset,
        drafts: root.join("drafts"),
        scratch: root.join("scratch"),
        python_version: version_of(&python),
        python,
    }
}

/// A rig's folders made under `root`, `sockets` the folder of a runner's
/// socket where no service binds one, which each test sees empty.
fn folders(root: &Path) {
    for d in ["drafts", "scratch", "outside", "sockets"] {
        std::fs::create_dir(root.join(d)).unwrap();
    }
}

impl Rig {
    async fn new(limits: Limits) -> Rig {
        Rig::with(limits, 0, |_| {}).await
    }

    /// A rig whose admitted uid is this process's own plus `offset`, its
    /// config edited before the runner starts.
    async fn with(limits: Limits, offset: u32, edit: impl FnOnce(&mut TesterConfig)) -> Rig {
        let dir = crate::test_dir::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        folders(&root);
        let sockets = crate::test_dir::socket_dir().unwrap();
        let socket = sockets.path().join(crate::test_dir::SOCKET);
        let mut cfg = config(&root, &socket, offset);
        edit(&mut cfg);
        let tester = Arc::new(Tester::new(cfg, limits).await.unwrap());
        let listener = service::bind(&socket).unwrap();
        let (stop, stopped) = watch::channel(false);
        tokio::spawn(tester::serve(listener, tester, stopped));
        Rig {
            _dir: dir,
            _sockets: sockets,
            drafts: root.join("drafts"),
            scratch: root.join("scratch"),
            outside: root.join("outside"),
            root,
            socket,
            _stop: stop,
        }
    }

    /// A draft planted: its wire and its test.
    fn plant(&self, name: &str, wire: &str, test: &str) {
        std::fs::write(self.drafts.join(format!("{name}.py")), wire).unwrap();
        std::fs::write(self.drafts.join(format!("test_{name}.py")), test).unwrap();
    }

    /// The answer's line as it came.
    async fn ask_line(&self, line: &str) -> String {
        let mut stream = UnixStream::connect(&self.socket).await.unwrap();
        stream.write_all(line.as_bytes()).await.unwrap();
        stream.write_all(b"\n").await.unwrap();
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).await.unwrap();
        answer
    }

    async fn ask(&self, line: &str) -> Answer {
        let answer = self.ask_line(line).await;
        serde_json::from_str(&answer)
            .unwrap_or_else(|e| panic!("an answer not of its shape: {e}: {answer}"))
    }

    async fn test(&self, draft: &str) -> Answer {
        self.ask(&serde_json::json!({"ask": "test", "draft": draft}).to_string())
            .await
    }

    /// Whether the scratch folder holds nothing.
    fn scratch_empty(&self) -> bool {
        std::fs::read_dir(&self.scratch).unwrap().next().is_none()
    }
}

/// Whether the file at `beats` still grows: a process a draft left behind
/// appends to it every 100 ms while it stands.
async fn beating(beats: &Path) -> bool {
    let size = || std::fs::metadata(beats).map(|m| m.len()).unwrap_or(0);
    let before = size();
    tokio::time::sleep(Duration::from_millis(800)).await;
    size() > before
}

/// **Whether the file at `beats` stops growing within 5 s**, no beat coming
/// for 800 ms: with how many beats came first, and when the last was seen.
/// For a process whose kill nothing waited for.
async fn falls_silent(beats: &Path) -> (bool, u64, Duration) {
    let size = || std::fs::metadata(beats).map(|m| m.len()).unwrap_or(0);
    let (from, first) = (std::time::Instant::now(), size());
    let (mut seen, mut last) = (first, Duration::ZERO);
    loop {
        tokio::time::sleep(Duration::from_millis(20)).await;
        let (now, at) = (size(), from.elapsed());
        if now > seen {
            (seen, last) = (now, at);
        }
        let silent = at - last >= Duration::from_millis(800);
        if silent || last > Duration::from_secs(5) {
            return (silent, seen - first, last);
        }
    }
}

/// Whether `folder` comes to hold nothing within 5 s.
async fn emptied(folder: &Path) -> bool {
    for _ in 0..100 {
        if std::fs::read_dir(folder).unwrap().next().is_none() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// A Python line that forks a process which leaves its group if `setsid`,
/// ignores `SIGTERM`, closes its output and appends a beat to `beats` every
/// 100 ms for ten minutes.
fn left_behind(beats: &Path, setsid: bool) -> String {
    format!(
        r#"import os, signal, time
pid = os.fork()
if pid == 0:
    if {setsid}:
        os.setsid()
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    os.close(1)
    os.close(2)
    for _ in range(6000):
        with open({beats:?}, "a") as f:
            f.write("x")
        time.sleep(0.1)
    os._exit(0)
time.sleep(0.5)
print("FORKED", flush=True)
"#,
        setsid = if setsid { "True" } else { "False" },
        beats = beats.to_str().unwrap(),
    )
}

/// A test's answer, its fields out.
fn tested(answer: Answer) -> (TestState, Option<i32>, u64, String, u64) {
    match answer {
        Answer::Tested {
            state,
            exit,
            millis,
            output,
            output_bytes,
            ..
        } => (state, exit, millis, output, output_bytes),
        other => panic!("not tested: {other:?}"),
    }
}

fn refused(answer: &Answer) -> &str {
    match answer {
        Answer::Refused { word, .. } => word,
        other => panic!("not refused: {other:?}"),
    }
}

/// A wire that asks three of the closed list and ends its pass with the
/// turn.
const WIRE: &str = r#"import weaver_board

def on_turn(board, text):
    board.seated()
    board.first_turn()
    board.flush(0)
    board.turn([{"role": "user", "content": [{"type": "text", "text": text}]}])
"#;

/// **A draft that passes runs with the two fixtures beside it**, in
/// isolated mode, its environment built from nothing, and its folder is
/// removed after; its answer names the Python and the two files' digests.
///
/// Perturbation: start the child without clearing its environment, and the
/// test's own variables reach it.
#[tokio::test]
async fn a_draft_that_passes_runs_with_the_fixtures_beside_it() {
    let rig = Rig::new(limits()).await;
    let test = r#"import hashlib, os, sys
import fake_harness
import wire

r = fake_harness.run_pass(wire.on_turn, "hello")
assert r.ended_by == "end", r
assert r.asks == ["seated", "first_turn", "flush", "decode", "end"], r
assert r.delta[0]["content"][0]["text"] == "hello"
assert r.reply == {"decode": 1}, r
print("ENV", sorted(os.environ))
print("ISOLATED", sys.flags.isolated)
print("PID", os.getpid(), os.getppid())
for name in ("weaver_board.py", "fake_harness.py"):
    with open(name, "rb") as f:
        print("PIN", name, hashlib.sha256(f.read()).hexdigest())
print("FILES", sorted(os.listdir(".")))
"#;
    rig.plant("wire", WIRE, test);
    let answer = rig.test("wire").await;
    // **What the pass is recorded against** (Spec 6.3): the Python the
    // runner checked and the digests of the two files it laid.
    let Answer::Tested {
        python,
        wire_sha256,
        test_sha256,
        ..
    } = &answer
    else {
        panic!("not tested: {answer:?}");
    };
    assert_eq!(python.as_deref(), Some(version_of(&python3()).as_str()));
    assert_eq!(
        wire_sha256.as_deref(),
        Some(fixtures::sha256(WIRE.as_bytes()).as_str())
    );
    assert_eq!(
        test_sha256.as_deref(),
        Some(fixtures::sha256(test.as_bytes()).as_str())
    );
    let (state, exit, _, output, bytes) = tested(answer);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
    assert!(output.contains("ENV ['HOME', 'LC_ALL']"), "{output}");
    assert!(output.contains("ISOLATED 1"), "{output}");
    assert!(
        output.contains("PID 1 0"),
        "the test is not its namespace's init: {output}"
    );
    assert!(
        output.contains(&format!("PIN weaver_board.py {}", fixtures::BOARD_SHA256)),
        "{output}"
    );
    assert!(
        output.contains(&format!("PIN fake_harness.py {}", fixtures::HARNESS_SHA256)),
        "{output}"
    );
    assert!(
        output.contains("FILES ['fake_harness.py', 'test_wire.py', 'weaver_board.py', 'wire.py']"),
        "{output}"
    );
    assert_eq!(bytes, output.len() as u64);
    assert!(rig.scratch_empty(), "the test's folder outlived it");
}

/// **A wire that writes reads its value back in a later pass** (the loop
/// contract version 3, rows 8 and 9): the stand-in keeps each write for its
/// whole run, the newest under a key winning, answers it true, and answers
/// a read with the value or with none found; a write answered false keeps
/// nothing, and a read's given answer is sent as it is, a string among
/// them, never taken for the default.
///
/// Perturbations: clear the stand-in's state between passes, and the later
/// pass finds nothing; compare a given answer with the default by value, and
/// a given `"from STATE"` reads the state.
#[tokio::test]
async fn a_wire_that_writes_reads_it_back_in_a_later_pass() {
    let rig = Rig::new(limits()).await;
    let wire = r#"import weaver_board

def on_turn(board, text):
    if text == "keep":
        assert board.write("count", {"n": -3, "seen": [1, 2]}) is True
        assert board.write("count", {"n": 4}) is True
    else:
        print("READ", board.read("count"), board.read("never"))
    board.end()
"#;
    let test = r#"import fake_harness
import wire

r = fake_harness.run_pass(wire.on_turn, "keep", number=1)
assert r.ended_by == "end" and r.broken is None, r
assert r.asks == ["write", "write", "end"], r
r = fake_harness.run_pass(wire.on_turn, "read", number=2)
assert r.ended_by == "end" and r.broken is None, r
assert r.asks == ["read", "read", "end"], r
r = fake_harness.run_pass(wire.on_turn, "keep", number=3, answers={"write": False})
assert r.raised is not None, r
r = fake_harness.run_pass(wire.on_turn, "read", number=4, answers={"read": None})
assert r.ended_by == "end", r
r = fake_harness.run_pass(wire.on_turn, "read", number=5, answers={"read": "from STATE"})
assert r.ended_by == "end", r
"#;
    rig.plant("wire", wire, test);
    let (state, exit, _, output, _) = tested(rig.test("wire").await);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
    assert!(
        output.contains("READ {'found': True, 'value': {'n': 4}} {'found': False}"),
        "{output}"
    );
    assert!(output.contains("READ None None"), "{output}");
    assert!(output.contains("READ from STATE from STATE"), "{output}");
    assert!(rig.scratch_empty(), "the test's folder outlived it");
}

/// **A pass may start with the agent's prepared state preloaded** (Spec
/// 6.4, Prepare state child 4): `run_pass(..., state=...)` writes each
/// value into the stand-in's state before the pass, so a read finds it, the
/// test's own dict left as it was; a key not text is refused.
///
/// Perturbation (measured 2026-12-11): preload nothing, the pin moved with
/// it, and the read finds neither head.
#[tokio::test]
async fn a_pass_starts_with_the_prepared_state_preloaded() {
    let rig = Rig::new(limits()).await;
    let wire = r#"import weaver_board

def on_turn(board, text):
    print("READ", board.read("plan"), board.read("name"))
    board.end()
"#;
    let test = r#"import fake_harness
import wire

heads = {"plan": {"x": 1, "seen": [1, 2]}, "name": "Karl"}
r = fake_harness.run_pass(wire.on_turn, "read", state=heads)
assert r.ended_by == "end" and r.broken is None, r
assert heads == {"plan": {"x": 1, "seen": [1, 2]}, "name": "Karl"}, heads
try:
    fake_harness.run_pass(wire.on_turn, "read", number=2, state={1: 2})
except ValueError as e:
    print("REFUSED", e)
"#;
    rig.plant("wire", wire, test);
    let (state, exit, _, output, _) = tested(rig.test("wire").await);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
    assert!(
        output.contains(
            "READ {'found': True, 'value': {'x': 1, 'seen': [1, 2]}} {'found': True, 'value': 'Karl'}"
        ),
        "{output}"
    );
    assert!(
        output.contains("REFUSED a preloaded key is text: 1"),
        "{output}"
    );
    assert!(rig.scratch_empty(), "the test's folder outlived it");
}

/// **A draft that fails is answered with its exit and its output.**
#[tokio::test]
async fn a_draft_that_fails_answers_its_exit_and_output() {
    let rig = Rig::new(limits()).await;
    rig.plant(
        "wire",
        WIRE,
        r#"import fake_harness
import wire

r = fake_harness.run_pass(wire.on_turn, "hello")
assert r.asks == ["decode", "end"], "the wire asked %r" % (r.asks,)
"#,
    );
    let (state, exit, _, output, _) = tested(rig.test("wire").await);
    assert_eq!((state, exit), (TestState::Failed, Some(1)), "{output}");
    assert!(
        output.contains(
            "AssertionError: the wire asked ['seated', 'first_turn', 'flush', 'decode', 'end']"
        ),
        "{output}"
    );
    assert!(rig.scratch_empty());
}

/// **A draft that loops is cut at the bound**, everything of it ended, a
/// process it forked ignoring `SIGTERM` among them, and a second test
/// meanwhile is `busy`.
///
/// Perturbation: end the leader alone and drop the PID namespace, and the
/// forked process outlives the cut. (Either alone holds: the group's end
/// reaches the forked process, and the namespace's end reaches it.)
#[tokio::test]
async fn a_draft_that_loops_is_cut_and_its_group_ended() {
    let rig = Rig::new(Limits {
        test: Duration::from_secs(2),
        ..limits()
    })
    .await;
    let beats = rig.outside.join("beats");
    rig.plant(
        "spin",
        "def on_turn(board, text):\n    board.refuse()\n",
        &format!("{}while True:\n    pass\n", left_behind(&beats, false)),
    );
    let ask = tokio::spawn({
        let socket = rig.socket.clone();
        async move {
            let mut stream = UnixStream::connect(&socket).await.unwrap();
            stream
                .write_all(b"{\"ask\":\"test\",\"draft\":\"spin\"}\n")
                .await
                .unwrap();
            let mut answer = String::new();
            BufReader::new(stream).read_line(&mut answer).await.unwrap();
            serde_json::from_str::<Answer>(&answer).unwrap()
        }
    });
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(refused(&rig.test("spin").await), "busy");
    let (state, exit, millis, output, _) = tested(ask.await.unwrap());
    assert_eq!((state, exit), (TestState::Cut, None), "{output}");
    assert!(millis >= 2000, "{millis}");
    assert!(output.contains("FORKED"), "{output}");
    assert!(
        !beating(&beats).await,
        "the forked process outlived the cut"
    );
    assert!(rig.scratch_empty());
}

/// **Nothing of a test outlives its end**: a process the draft forked that
/// left the test's group by `setsid`, ignoring `SIGTERM`, is ended with the
/// test's PID namespace when the test exits.
///
/// Perturbation: drop the PID namespace, and the process outlives the test.
#[tokio::test]
async fn nothing_of_a_test_outlives_it() {
    let rig = Rig::new(limits()).await;
    let beats = rig.outside.join("beats");
    rig.plant(
        "leave",
        "def on_turn(board, text):\n    board.refuse()\n",
        &left_behind(&beats, true),
    );
    let (state, exit, _, output, _) = tested(rig.test("leave").await);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
    assert!(output.contains("FORKED"), "{output}");
    assert!(
        !beating(&beats).await,
        "the process that left the group outlived the test"
    );
    assert!(rig.scratch_empty());
}

/// **A test cannot signal the runner**: the runner's pid names no process
/// in the test's PID namespace, and the test's parent is outside it, so a
/// `SIGSTOP` (sent with a `SIGCONT` behind it, so the runner would wake
/// again) reaches neither.
///
/// Perturbation: drop the PID namespace, and the draft stops the runner and
/// its parent.
#[tokio::test]
async fn a_test_cannot_signal_the_runner() {
    let rig = Rig::new(limits()).await;
    let runner = std::process::id();
    rig.plant(
        "stop",
        "def on_turn(board, text):\n    board.refuse()\n",
        &format!(
            r#"import os, signal
print("PARENT", os.getppid())
for pid in ({runner}, os.getppid()):
    if pid == 0:
        continue
    try:
        os.kill(pid, signal.SIGSTOP)
        os.kill(pid, signal.SIGCONT)
        print("STOPPED", pid)
    except OSError as e:
        print("UNSEEN", pid, e.errno)
"#
        ),
    );
    let (state, _, _, output, _) = tested(rig.test("stop").await);
    assert_eq!(state, TestState::Passed, "{output}");
    assert!(!output.contains("STOPPED"), "{output}");
    assert!(output.contains("PARENT 0"), "{output}");
    assert!(
        output.contains(&format!("UNSEEN {runner} {}", libc::ESRCH)),
        "{output}"
    );
}

/// **A test reaches no socket outside its folder**: `/run`, where the
/// machine's services keep theirs, is empty to it, and a socket the test
/// holds in a folder of its own, hidden the same way by the rig's limits,
/// is not reached.
///
/// Perturbation: drop the mounts, and `/run` shows the machine's and the
/// draft reaches the test's socket.
#[tokio::test]
async fn a_socket_outside_the_tests_folder_is_not_reached() {
    let sockets = crate::test_dir::socket_dir().unwrap();
    let path = sockets.path().join(crate::test_dir::SOCKET);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    listener.set_nonblocking(true).unwrap();
    let rig = Rig::new(Limits {
        hidden: vec![PathBuf::from(tester::HIDDEN), sockets.path().to_path_buf()],
        ..limits()
    })
    .await;
    rig.plant(
        "unix",
        "def on_turn(board, text):\n    board.refuse()\n",
        &format!(
            r#"import os, socket, sys
print("RUN", sorted(os.listdir("/run")))
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
try:
    s.connect({path:?})
except OSError as e:
    print("NOT_DIALED", e.errno)
    sys.exit(3)
print("DIALED")
"#,
            path = path.to_str().unwrap(),
        ),
    );
    let (state, exit, _, output, _) = tested(rig.test("unix").await);
    assert!(!output.contains("\nDIALED"), "{output}");
    assert_eq!((state, exit), (TestState::Failed, Some(3)), "{output}");
    assert!(output.contains("RUN []"), "{output}");
    assert_eq!(
        listener.accept().map(|_| ()).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "the draft reached the test's socket"
    );
}

/// **A test cannot remove the service's socket** (Spec 8.4): the socket's
/// folder, which the service writes, is an empty folder to each test, so a
/// draft that unlinks the socket finds nothing there, the socket stands,
/// and the next test is asked over it and completes.
///
/// Perturbation: leave the socket's folder off the hidden list, and the
/// draft removes the socket and the next ask finds none.
#[tokio::test]
async fn a_test_cannot_remove_the_services_socket() {
    let rig = Rig::new(limits()).await;
    rig.plant(
        "cut",
        "def on_turn(board, text):\n    board.refuse()\n",
        &format!(
            r#"import os, sys
print("FOLDER", sorted(os.listdir({folder:?})))
try:
    os.unlink({socket:?})
except OSError as e:
    print("NOT_REMOVED", e.errno)
    sys.exit(3)
print("REMOVED")
"#,
            folder = rig.socket.parent().unwrap().to_str().unwrap(),
            socket = rig.socket.to_str().unwrap(),
        ),
    );
    let (state, exit, _, output, _) = tested(rig.test("cut").await);
    assert!(!output.contains("\nREMOVED"), "{output}");
    assert_eq!((state, exit), (TestState::Failed, Some(3)), "{output}");
    assert!(output.contains("FOLDER []"), "{output}");
    assert!(
        std::fs::symlink_metadata(&rig.socket)
            .is_ok_and(|m| std::os::unix::fs::FileTypeExt::is_socket(&m.file_type())),
        "the socket stands"
    );
    rig.plant("wire", WIRE, "import wire\n");
    let (state, exit, _, output, _) = tested(rig.test("wire").await);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
}

/// **A test reads no draft but its own copy** (Spec 8.4): the drafts
/// folder, which the service reads through the drafts group, is an empty
/// folder to each test, so another draft standing there is not read, and
/// the test's own two files are its folder's.
///
/// Perturbation: leave the drafts folder off the hidden list, and the test
/// reads the other draft.
#[tokio::test]
async fn a_test_reads_no_draft_but_its_own_copy() {
    let rig = Rig::new(limits()).await;
    std::fs::write(rig.drafts.join("other.py"), "SECRET = 1\n").unwrap();
    rig.plant(
        "peek",
        "def on_turn(board, text):\n    board.refuse()\n",
        &format!(
            r#"import os, sys
print("DRAFTS", sorted(os.listdir({drafts:?})))
print("OWN", sorted(f for f in os.listdir(".") if f.endswith("peek.py")))
try:
    open({other:?}).read()
except OSError as e:
    print("NOT_READ", e.errno)
    sys.exit(3)
print("READ")
"#,
            drafts = rig.drafts.to_str().unwrap(),
            other = rig.drafts.join("other.py").to_str().unwrap(),
        ),
    );
    let (state, exit, _, output, _) = tested(rig.test("peek").await);
    assert!(!output.contains("\nREAD"), "{output}");
    assert_eq!((state, exit), (TestState::Failed, Some(3)), "{output}");
    assert!(output.contains("DRAFTS []"), "{output}");
    assert!(
        output.contains("OWN ['peek.py', 'test_peek.py']"),
        "{output}"
    );
}

/// **A test that cannot be held apart is not run**: a folder to hide that
/// cannot be mounted on fails the isolation, refused `no_isolation`.
///
/// Perturbation: answer every spawn error `failed`, and this one is too.
#[tokio::test]
async fn a_test_that_cannot_be_held_apart_is_refused_no_isolation() {
    let dir = crate::test_dir::tempdir().unwrap();
    let rig = Rig::new(Limits {
        hidden: vec![dir.path().join("absent")],
        ..limits()
    })
    .await;
    rig.plant("wire", WIRE, "open('ran', 'w').close()\n");
    let answer = rig.test("wire").await;
    assert_eq!(refused(&answer), "no_isolation", "{answer:?}");
    assert!(rig.scratch_empty());
}

/// **A spawn that fails for another reason is refused `failed`**: a Python
/// that could not be run once it was checked is no failure of the
/// isolation. The stand-in answers its version and, at its second call,
/// takes away its own execute bit, so the test's exec fails.
///
/// Perturbation: answer every spawn error `no_isolation`, and this one is
/// too.
#[tokio::test]
async fn a_spawn_error_not_the_isolations_is_refused_failed() {
    let dir = crate::test_dir::tempdir().unwrap();
    let stand_in = dir.path().join("python");
    std::fs::write(
        &stand_in,
        format!(
            "#!/bin/sh\nif [ -e \"$0.seen\" ]; then {} a-x \"$0\"; else : > \"$0.seen\"; fi\nexec {} \"$@\"\n",
            which("chmod").display(),
            python3().display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    let rig = Rig::with(limits(), 0, |cfg| cfg.python = stand_in.clone()).await;
    rig.plant("wire", WIRE, "print('ran')\n");
    let answer = rig.test("wire").await;
    assert_eq!(refused(&answer), "failed", "{answer:?}");
    assert!(rig.scratch_empty());
}

/// The first `program` on the test's `PATH`.
fn which(program: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("the test's PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("no {program} on the test's PATH"))
}

/// **A test whose future is dropped mid-run leaves nothing**: its folder is
/// removed by its guard, and its processes end with the leader, killed on
/// the drop. The drop waits for neither, and the kernel ends the Python only
/// once the leader has died, so on a busy machine a beat may still come: the
/// beats are held to stop, and not to have stopped.
///
/// Perturbations: make the folder's drop do nothing, and its folder stays;
/// leave the leader alive on the drop, and the beats never stop (measured
/// 2026-12-29).
#[tokio::test]
async fn a_test_dropped_mid_run_leaves_no_folder_and_nothing_running() {
    let dir = crate::test_dir::tempdir().unwrap();
    let root = dir.path();
    folders(root);
    let beats = root.join("outside/beats");
    std::fs::write(root.join("drafts/wire.py"), WIRE).unwrap();
    std::fs::write(
        root.join("drafts/test_wire.py"),
        format!(
            "import time\nwhile True:\n    with open({:?}, 'a') as f:\n        f.write('x')\n    time.sleep(0.1)\n",
            beats.to_str().unwrap()
        ),
    )
    .unwrap();
    let tester = Tester::new(config(root, &root.join("sockets/unused"), 0), limits())
        .await
        .unwrap();
    tokio::select! {
        answer = tester.test("wire", None) => panic!("the test ended: {answer:?}"),
        () = tokio::time::sleep(Duration::from_millis(1500)) => {}
    }
    assert!(beats.exists(), "the test never ran");
    assert!(
        emptied(&root.join("scratch")).await,
        "the test's folder outlived its drop"
    );
    let (silent, late, last) = falls_silent(&beats).await;
    let said = format!("{late} beats came after the drop, the last at {last:?}");
    println!("{said}");
    assert!(silent, "the test outlived its drop: {said}");
}

/// **The `tested` answer is within its bound after escaping**: output of
/// control bytes alone, each escaped to six, answers a line of at most
/// [`tester::ANSWER_BOUND`].
#[tokio::test]
async fn the_answer_after_escaping_is_within_its_bound() {
    let rig = Rig::new(limits()).await;
    rig.plant(
        "noise",
        WIRE,
        "import sys\nsys.stdout.buffer.write(b'\\x01' * (300 * 1024))\n",
    );
    let line = rig.ask_line("{\"ask\":\"test\",\"draft\":\"noise\"}").await;
    assert!(line.len() > 6 * tester::OUTPUT_KEPT, "{}", line.len());
    assert!(line.len() <= tester::ANSWER_BOUND, "{}", line.len());
    let (state, _, _, output, bytes) = tested(serde_json::from_str(&line).unwrap());
    assert_eq!(state, TestState::Passed);
    assert_eq!(bytes, 300 * 1024);
    assert_eq!(output.len(), tester::OUTPUT_KEPT);
}

/// **A draft that dials out reaches nothing**: its dial to a listener the
/// test holds on loopback fails, since the test runs in a network namespace
/// of its own, and the listener is never reached.
///
/// Perturbation: drop the namespace, and the dial reaches the test's
/// listener.
#[tokio::test]
async fn a_draft_that_dials_out_reaches_nothing() {
    let rig = Rig::new(limits()).await;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    rig.plant(
        "dial",
        "def on_turn(board, text):\n    board.refuse()\n",
        &format!(
            r#"import socket, sys
try:
    socket.create_connection(("127.0.0.1", {port}), timeout=3)
except OSError as e:
    print("REFUSED", e.errno)
    sys.exit(3)
print("REACHED")
"#
        ),
    );
    let (state, exit, _, output, _) = tested(rig.test("dial").await);
    assert!(!output.contains("REACHED"), "{output}");
    assert_eq!((state, exit), (TestState::Failed, Some(3)), "{output}");
    assert!(output.contains("REFUSED"), "{output}");
    assert_eq!(
        listener.accept().map(|_| ()).unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock,
        "the draft reached the test's listener"
    );
}

/// **The fixtures are their pins**: the board WeaverAgent's byte for
/// byte, by the figure measured on its `loop-runner/weaver_board.py` at
/// `cffb87ef`, the fake harness end by its own, and the frames file
/// WeaverAgent's `loop-frames.json` at the same commit; the bytes the
/// binary carries are the files in `tests/fixtures/`.
///
/// Perturbation: change one byte of any of the three files, and its pin
/// fails.
#[test]
fn the_fixtures_are_their_pins() {
    assert_eq!(
        fixtures::BOARD_SHA256,
        "68a6f1b394a7672fc17574bf707d69f293d2207f4d03a6f64ebaf149956ffb06",
        "the board's pin is WeaverAgent's file at cffb87ef"
    );
    let frames = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/loop-frames.json"),
    )
    .unwrap();
    assert_eq!(
        fixtures::sha256(&frames),
        fixtures::LOOP_FRAMES_SHA256,
        "the frames file is WeaverAgent's at cffb87ef"
    );
    for (name, bytes, pin) in fixtures::REFERENCE {
        let on_disk = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap();
        assert_eq!(on_disk, bytes, "{name}");
        assert_eq!(fixtures::sha256(&on_disk), pin, "{name}");
    }
    assert_eq!(fixtures::verify(), Ok(()));
}

/// **The carried board meets every frame of the frames file** (the loop
/// contract, sections 2 and 4): each case read and judged by the board's
/// own `read_frame`, then `check_hello` or `check_loop_frame` by its phase,
/// as WeaverAgent's board client's test judges them, is valid where its
/// verdict says valid and refused where it names a reason. The frames file
/// holds 150 cases at least: version 3's 158, the writes and reads among
/// them. Python runs isolated, writing no bytecode, the
/// fixtures' folder its one import path.
///
/// Perturbation: carry version 2's board, and the hellos of version 3 and
/// its writes and reads are refused.
#[test]
fn the_carried_board_meets_every_frame_of_the_frames_file() {
    let fixtures_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let script = r#"import json, sys
sys.path.insert(0, sys.argv[1])
import weaver_board as wb
cases = json.load(open(sys.argv[1] + "/loop-frames.json"))["cases"]
def verdict(case):
    raw = bytes.fromhex(case["bytes_hex"]) if case.get("text") is None else case["text"].encode("utf-8", "surrogatepass")
    try:
        frame = wb.read_frame(raw)
        if case["phase"] == "hello":
            wb.check_hello(frame, "a" * 64)
        else:
            wb.check_loop_frame(frame, 1)
    except wb.Refused:
        return "refused"
    return "valid"
wrong = [c["name"] for c in cases if verdict(c) != ("valid" if c["verdict"] == "valid" else "refused")]
print("CASES", len(cases))
print("WRONG", wrong)
"#;
    let out = std::process::Command::new(python3())
        .args(["-I", "-B", "-c", script])
        .arg(&fixtures_dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let cases: usize = said
        .lines()
        .find_map(|l| l.strip_prefix("CASES "))
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    assert!(cases >= 150, "{said}");
    assert!(said.contains("WRONG []"), "{said}");
}

/// **A Python not the one expected is refused**, at the start and at a test
/// where it changed since.
///
/// Perturbation: drop the check at a test, and the changed Python runs it.
#[tokio::test]
async fn a_wrong_python_is_refused() {
    let dir = crate::test_dir::tempdir().unwrap();
    let root = dir.path();
    folders(root);
    let mut cfg = config(root, &root.join("sockets/unused"), 0);
    cfg.python_version = "2.7".to_owned();
    let refused_at_start = Tester::new(cfg, limits()).await.err().expect("a start");
    assert!(
        format!("{refused_at_start:#}").contains("not 2.7"),
        "{refused_at_start:#}"
    );

    let stand_in = root.join("python");
    let real = python3();
    let passes = format!("#!/bin/sh\nexec {} \"$@\"\n", real.display());
    std::fs::write(&stand_in, &passes).unwrap();
    std::fs::set_permissions(&stand_in, std::fs::Permissions::from_mode(0o755)).unwrap();
    let rig = Rig::with(limits(), 0, |cfg| cfg.python = stand_in.clone()).await;
    rig.plant("wire", WIRE, "print('ran')\n");
    let (state, ..) = tested(rig.test("wire").await);
    assert_eq!(state, TestState::Passed);
    std::fs::write(&stand_in, "#!/bin/sh\necho 3.9\n").unwrap();
    let answer = rig.test("wire").await;
    assert_eq!(refused(&answer), "wrong_python");
    assert!(rig.scratch_empty());
}

/// **A draft's name out of its shape, a missing file or a link is refused**
/// before anything is laid, and no refusal repeats the name.
#[tokio::test]
async fn a_draft_name_out_of_shape_or_a_missing_or_linked_file_is_refused() {
    let rig = Rig::new(limits()).await;
    let long = "a".repeat(tester::NAME_BOUND + 1);
    for name in [
        "../x",
        "a/b",
        "",
        "Wire",
        "1wire",
        "a-b",
        "test_wire",
        "weaver_board",
        "fake_harness",
        long.as_str(),
    ] {
        let answer = rig.test(name).await;
        assert_eq!(refused(&answer), "bad_name", "{name}");
        if let Answer::Refused { message, .. } = &answer
            && !name.is_empty()
        {
            assert!(!message.contains(name), "{message}");
        }
    }
    std::fs::write(rig.drafts.join("lone.py"), WIRE).unwrap();
    assert_eq!(refused(&rig.test("lone").await), "not_found");
    // **A draft not in the agent's folder** is refused saying where older
    // drafts stand, whether its folder is missing or holds no such pair,
    // and a pair at the root is never tested in its place.
    std::fs::write(rig.drafts.join("rooted.py"), WIRE).unwrap();
    std::fs::write(rig.drafts.join("test_rooted.py"), WIRE).unwrap();
    for made in [false, true] {
        if made {
            std::fs::create_dir(rig.drafts.join("ag-0123456789abcdef")).unwrap();
        }
        let answer = rig
            .ask(
                &serde_json::json!({"ask": "test", "draft": "rooted", "agent": "ag-0123456789abcdef"})
                    .to_string(),
            )
            .await;
        assert!(
            matches!(&answer, Answer::Refused { word, message }
                if word == "not_found" && message == crate::claude::drafts::NOT_IN_AGENT_FOLDER),
            "{made}: {answer:?}"
        );
    }
    std::fs::write(rig.root.join("outside.py"), "print('outside')\n").unwrap();
    std::fs::write(rig.drafts.join("linked.py"), WIRE).unwrap();
    std::os::unix::fs::symlink(
        rig.root.join("outside.py"),
        rig.drafts.join("test_linked.py"),
    )
    .unwrap();
    assert_eq!(refused(&rig.test("linked").await), "a_link");
    let malformed = rig
        .ask("{\"ask\":\"test\",\"draft\":\"wire\",\"x\":1}")
        .await;
    assert_eq!(refused(&malformed), "malformed");
    assert!(rig.scratch_empty());
}

/// **A peer of another uid is refused**, and nothing runs.
#[tokio::test]
async fn a_peer_of_another_uid_is_refused_by_the_runner() {
    let rig = Rig::with(limits(), 1, |_| {}).await;
    rig.plant("wire", WIRE, "open('ran', 'w').close()\n");
    assert_eq!(refused(&rig.test("wire").await), "not_admitted");
    assert!(rig.scratch_empty());
}

/// **The output answered is its tail**, at most the bound, with the count
/// of every byte written.
#[tokio::test]
async fn the_output_answered_is_its_tail() {
    let rig = Rig::new(limits()).await;
    rig.plant(
        "loud",
        WIRE,
        "import sys\nsys.stdout.write('x' * (600 * 1024))\nsys.stdout.write('THE END\\n')\n",
    );
    let (state, _, _, output, bytes) = tested(rig.test("loud").await);
    assert_eq!(state, TestState::Passed);
    assert_eq!(bytes, 600 * 1024 + 8);
    assert_eq!(output.len(), tester::OUTPUT_KEPT);
    assert!(
        output.ends_with("THE END\n"),
        "{}",
        &output[output.len() - 20..]
    );
}

/// **A test's folder a stop left is removed at the start**, a folder in it
/// its test made unwritable among it, and nothing else of the scratch
/// folder: a link named as a test's folder is left as it is, and so is
/// what it points to.
#[tokio::test]
async fn a_tests_folder_a_stop_left_is_swept_at_start() {
    let rig = Rig::with(limits(), 0, |cfg| {
        let old = cfg.scratch.join("wt-0011223344556677");
        std::fs::create_dir_all(old.join("locked")).unwrap();
        std::fs::write(old.join("locked/f"), "x").unwrap();
        std::fs::set_permissions(old.join("locked"), std::fs::Permissions::from_mode(0o500))
            .unwrap();
        std::fs::write(cfg.scratch.join("kept"), "x").unwrap();
        let elsewhere = cfg.drafts.parent().unwrap().join("outside");
        std::fs::write(elsewhere.join("f"), "x").unwrap();
        std::os::unix::fs::symlink(&elsewhere, cfg.scratch.join("wt-link")).unwrap();
    })
    .await;
    let mut left: Vec<String> = std::fs::read_dir(&rig.scratch)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["kept", "wt-link"]);
    assert!(
        std::fs::symlink_metadata(rig.scratch.join("wt-link"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read(rig.outside.join("f")).unwrap(), b"x");
}

/// **The config's locations are absolute, it names the Python's version,
/// a major and a minor, and neither the socket's folder nor the drafts
/// folder holds the scratch folder or the Python, and no folder each test
/// sees empty is within another, `/run` among them**, since each is mounted
/// on in turn.
///
/// Perturbations: drop the hidden folders' check, and a socket beside the
/// scratch folder is taken; drop the check of one within another, and a
/// drafts folder within the socket's is taken.
#[test]
fn the_runners_config_is_absolute() {
    let dir = crate::test_dir::tempdir().unwrap();
    let good = "socket = \"/s/s.sock\"\nserver_uid = 1000\ndrafts = \"/a/drafts\"\nscratch = \"/a/scratch\"\npython = \"/a/python3\"\npython_version = \"3.15\"\n";
    let path = dir.path().join("c.toml");
    std::fs::write(&path, good).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(TesterConfig::load(&path).is_ok());
    for (from, to) in [
        ("\"/a/python3\"", "\"python3\""),
        ("server_uid = 1000", "server_uid = 1000\nextra = 1"),
        ("\"3.15\"", "\"3\""),
        ("\"3.15\"", "\"3.15.2\""),
        ("python_version = \"3.15\"\n", ""),
        ("\"/s/s.sock\"", "\"/a/s.sock\""),
        ("\"/s/s.sock\"", "\"/a/scratch/s.sock\""),
        ("\"/s/s.sock\"", "\"/s.sock\""),
        ("\"/a/drafts\"", "\"/a\""),
        ("\"/a/drafts\"", "\"/s/drafts\""),
        ("\"/s/s.sock\"", "\"/run/w/s.sock\""),
        ("\"/s/s.sock\"", "\"/a/drafts/s.sock\""),
    ] {
        std::fs::write(&path, good.replace(from, to)).unwrap();
        assert!(TesterConfig::load(&path).is_err(), "{to}");
    }
}

/// An object version as the assembler reads it, its digests unread here:
/// a leg per ask, `turn` standing for `board.turn`'s two, a decode and the
/// end.
fn part(n: u8, name: &str, ask: &str, body: &str) -> crate::store::loop_object::LoopObject {
    use crate::store::loop_object::{Card, Leg, LoopObject, Symbol};
    let asks: &[&str] = if ask == "turn" {
        &["decode", "end"]
    } else {
        &[ask]
    };
    LoopObject {
        object_id: format!("ob-{n:016x}"),
        name: name.into(),
        version: 1,
        card: Card {
            symbol: Symbol::Process,
            from: "gate".into(),
            to: "decoder".into(),
            legs: asks
                .iter()
                .map(|ask| Leg {
                    when: "always".into(),
                    verb: "ask".into(),
                    noun: (*ask).into(),
                    ask: (*ask).into(),
                    keeps: "none".into(),
                })
                .collect(),
        },
        card_sha256: String::new(),
        python: format!("import weaver_board\n\ndef {name}(board, text):\n{body}"),
        python_sha256: String::new(),
        test: String::new(),
        test_sha256: String::new(),
        prompt_sha256: None,
        sha256: format!("{n:064x}"),
        saved_by: "bea".into(),
        saved_at: chrono::Utc::now(),
    }
}

/// **An assembled file runs as a wire file** (Spec 6.3; the checkpoint's
/// act C3): three objects assembled, the file run by the runner against the
/// pre-push check's stand-in, which serves one pass. The objects are called
/// in order, the pass ends with the turn's decode carrying the text and its
/// end replying with that decode, and the object
/// after the one that ends the pass is not called, since a call of it would
/// ask after the pass ended and raise.
///
/// Perturbation: write the assembler's `on_turn` without its `board.ended`
/// check, and the third object's ask raises after the turn.
#[tokio::test]
async fn an_assembled_file_runs_as_a_wire_file() {
    let file = crate::store::loop_assembly::assemble(&[
        part(1, "check_room", "fullness", "    board.fullness()\n"),
        part(
            2,
            "put_turn",
            "turn",
            "    board.turn([{\"role\": \"user\", \"content\": [{\"type\": \"text\", \"text\": text}]}])\n",
        ),
        part(3, "after_turn", "shape", "    board.shape()\n"),
    ])
    .unwrap();
    let rig = Rig::new(limits()).await;
    rig.plant(
        "assembled",
        &file,
        r#"import fake_harness
import assembled

r = fake_harness.run_pass(assembled.on_turn, "hello")
assert r.raised is None, r.raised
assert r.ended_by == "end", r
assert r.asks == ["fullness", "decode", "end"], r.asks
assert r.reply == {"decode": 1}, r.reply
assert r.delta[0]["content"][0]["text"] == "hello", r.delta
print("RAN")
"#,
    );
    let (state, exit, _, output, _) = tested(rig.test("assembled").await);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
    assert!(output.contains("RAN"), "{output}");
}

/// **Every builtin an object could be named after is reserved**: each
/// lower-case name in the runner's Python's builtins (`python3 -I`, as the
/// runner runs a test) is in the name rule's list, so no object hides a
/// builtin from another in the assembled file (Spec 6.3).
///
/// Perturbation: leave `len` off the list, and the runner's Python names a
/// builtin the rule does not reserve.
#[test]
fn every_builtin_of_the_runners_python_is_reserved() {
    let out = std::process::Command::new(python3())
        .args([
            "-I",
            "-c",
            "import builtins; print(' '.join(n for n in dir(builtins) if n[:1].islower()))",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let named = String::from_utf8(out.stdout).unwrap();
    let names: Vec<&str> = named.split_whitespace().collect();
    assert!(names.contains(&"len"), "{named}");
    for name in names {
        assert!(
            crate::store::loop_object::BUILTINS.contains(&name),
            "the runner's Python's builtin {name} is not reserved"
        );
    }
}
