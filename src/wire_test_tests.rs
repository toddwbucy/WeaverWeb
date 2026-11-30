//! **`weaver-wire-test`'s tests** (Spec 2.16, 8.4 and section 9's rows owed
//! to child 2). Each runs the real service on a socket in a temporary
//! folder, over drafts the test plants, with the Python found first on the
//! test's own `PATH` as the one expected. A draft that dials out dials a
//! listener the test holds on loopback, so even a runner that failed to take
//! the network away would reach nothing past this machine.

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
    _stop: watch::Sender<bool>,
}

fn limits() -> Limits {
    Limits {
        test: Duration::from_secs(30),
        grace: Duration::from_secs(2),
        python: version_of(&python3()),
    }
}

/// A config for a rig rooted at `root`.
fn config(root: &Path, socket: &Path, python: PathBuf, offset: u32) -> TesterConfig {
    TesterConfig {
        socket: socket.to_path_buf(),
        // SAFETY: `getuid` reads this process's uid and cannot fail.
        server_uid: unsafe { libc::getuid() } + offset,
        drafts: root.join("drafts"),
        scratch: root.join("scratch"),
        python,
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
        for d in ["drafts", "scratch"] {
            std::fs::create_dir(root.join(d)).unwrap();
        }
        let sockets = crate::test_dir::socket_dir().unwrap();
        let socket = sockets.path().join(crate::test_dir::SOCKET);
        let mut cfg = config(&root, &socket, python3(), offset);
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

    async fn ask(&self, line: &str) -> Answer {
        let mut stream = UnixStream::connect(&self.socket).await.unwrap();
        stream.write_all(line.as_bytes()).await.unwrap();
        stream.write_all(b"\n").await.unwrap();
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer).await.unwrap();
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
    board.turn_context()
    board.flush(0)
    board.turn([{"role": "user", "content": [{"type": "text", "text": text}]}])
"#;

/// **A draft that passes runs with the two fixtures beside it**, in
/// isolated mode, its environment built from nothing, and its folder is
/// removed after.
///
/// Perturbation: start the child without clearing its environment, and the
/// test's own variables reach it.
#[tokio::test]
async fn a_draft_that_passes_runs_with_the_fixtures_beside_it() {
    let rig = Rig::new(limits()).await;
    rig.plant(
        "wire",
        WIRE,
        r#"import hashlib, os, sys
import fake_harness
import wire

r = fake_harness.run_pass(wire.on_turn, "hello")
assert r.ended_by == "turn", r
assert r.asks == ["seated", "turn_context", "flush", "turn"], r
assert r.delta[0]["content"][0]["text"] == "hello"
print("ENV", sorted(os.environ))
print("ISOLATED", sys.flags.isolated)
for name in ("weaver_board.py", "fake_harness.py"):
    with open(name, "rb") as f:
        print("PIN", name, hashlib.sha256(f.read()).hexdigest())
print("FILES", sorted(os.listdir(".")))
"#,
    );
    let (state, exit, _, output, bytes) = tested(rig.test("wire").await);
    assert_eq!((state, exit), (TestState::Passed, Some(0)), "{output}");
    assert!(output.contains("ENV ['HOME', 'LC_ALL']"), "{output}");
    assert!(output.contains("ISOLATED 1"), "{output}");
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
assert r.asks == ["turn"], "the wire asked %r" % (r.asks,)
"#,
    );
    let (state, exit, _, output, _) = tested(rig.test("wire").await);
    assert_eq!((state, exit), (TestState::Failed, Some(1)), "{output}");
    assert!(
        output
            .contains("AssertionError: the wire asked ['seated', 'turn_context', 'flush', 'turn']"),
        "{output}"
    );
    assert!(rig.scratch_empty());
}

/// **A draft that loops is cut at the bound**, its whole group ended, a
/// process ignoring `SIGTERM` among them, and a second test meanwhile is
/// `busy`.
///
/// Perturbation: end the group only where the test exits, and the forked
/// process outlives the cut.
#[tokio::test]
async fn a_draft_that_loops_is_cut_and_its_group_ended() {
    let rig = Rig::new(Limits {
        test: Duration::from_secs(2),
        ..limits()
    })
    .await;
    rig.plant(
        "spin",
        "def on_turn(board, text):\n    board.refuse()\n",
        r#"import os, signal, sys, time
pid = os.fork()
if pid == 0:
    signal.signal(signal.SIGTERM, signal.SIG_IGN)
    os.close(1)
    os.close(2)
    time.sleep(600)
    os._exit(0)
print("CHILD", pid, flush=True)
while True:
    pass
"#,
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
    let pid: i32 = output
        .lines()
        .find_map(|l| l.strip_prefix("CHILD "))
        .unwrap_or_else(|| panic!("no child named: {output}"))
        .trim()
        .parse()
        .unwrap();
    assert!(gone(pid).await, "the forked process outlived the cut");
    assert!(rig.scratch_empty());
}

/// Whether `pid` is gone, or a zombie, within 5 s.
async fn gone(pid: i32) -> bool {
    for _ in 0..100 {
        match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            Err(_) => return true,
            Ok(stat)
                if stat
                    .rsplit(')')
                    .next()
                    .is_some_and(|s| s.trim_start().starts_with('Z')) =>
            {
                return true;
            }
            Ok(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
    false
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

/// **The two fixtures are their pins**: the board WeaverAgent's byte for
/// byte, by the brief's figure, and the fake harness end by its own; the
/// bytes the binary carries are the files in `tests/fixtures/`.
///
/// Perturbation: change one byte of either file, and its pin fails.
#[test]
fn the_fixtures_are_their_pins() {
    assert_eq!(
        fixtures::BOARD_SHA256,
        "9cf95f62b54a3d8ec4028b429653ffb63c750760962b61827874bbd36814b3c7",
        "the board's pin is the brief's"
    );
    for (name, bytes, pin) in fixtures::FIXTURES {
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

/// **A Python not the one expected is refused**, at the start and at a test
/// where it changed since.
///
/// Perturbation: drop the check at a test, and the changed Python runs it.
#[tokio::test]
async fn a_wrong_python_is_refused() {
    let dir = crate::test_dir::tempdir().unwrap();
    let root = dir.path();
    for d in ["drafts", "scratch"] {
        std::fs::create_dir(root.join(d)).unwrap();
    }
    let other = Limits {
        python: "2.7".to_owned(),
        ..limits()
    };
    let cfg = config(root, &root.join("unused"), python3(), 0);
    let refused_at_start = Tester::new(cfg, other).await.err().expect("a start");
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
/// folder.
#[tokio::test]
async fn a_tests_folder_a_stop_left_is_swept_at_start() {
    let rig = Rig::with(limits(), 0, |cfg| {
        let old = cfg.scratch.join("wt-0011223344556677");
        std::fs::create_dir_all(old.join("locked")).unwrap();
        std::fs::write(old.join("locked/f"), "x").unwrap();
        std::fs::set_permissions(old.join("locked"), std::fs::Permissions::from_mode(0o500))
            .unwrap();
        std::fs::write(cfg.scratch.join("kept"), "x").unwrap();
    })
    .await;
    let left: Vec<String> = std::fs::read_dir(&rig.scratch)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(left, ["kept"]);
}

/// **The config's locations are absolute.**
#[test]
fn the_runners_config_is_absolute() {
    let dir = crate::test_dir::tempdir().unwrap();
    let good = "socket = \"/a/s.sock\"\nserver_uid = 1000\ndrafts = \"/a/drafts\"\nscratch = \"/a/scratch\"\npython = \"/a/python3\"\n";
    let path = dir.path().join("c.toml");
    std::fs::write(&path, good).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(TesterConfig::load(&path).is_ok());
    for (from, to) in [
        ("\"/a/python3\"", "\"python3\""),
        ("server_uid = 1000", "server_uid = 1000\nextra = 1"),
    ] {
        std::fs::write(&path, good.replace(from, to)).unwrap();
        assert!(TesterConfig::load(&path).is_err(), "{to}");
    }
}
