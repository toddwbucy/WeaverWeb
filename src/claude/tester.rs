//! **`weaver-wire-test`: a draft's test, run with no network** (Spec 2.16
//! and 8.4). A service of its own, run by its own unit and never by the
//! server, whose one ask is `test`: the named draft and the two fixtures
//! copied into a fresh scratch folder, `python3 -I` run on the draft's test
//! there under a wall-clock bound with its environment built from nothing,
//! and the exit, the time and the output's tail answered.
//!
//! **A draft** is two files at the drafts folder's root, named by the
//! draft's name: `<name>.py`, the wire, and `test_<name>.py`, its test. Each
//! is read as `read` reads a file, without following a link.
//!
//! **The test is held apart** (section 8.4), by namespaces that need no
//! privilege, entered between the fork and the exec ([`isolate`]): a user
//! namespace of its own, and in it a network namespace (its one interface a
//! loopback that is down, so every dial fails), a mount namespace in which
//! `/run` is an empty tmpfs (so no socket the machine's services listen on
//! there is reached), and a PID namespace whose init is the test's Python.
//! The test sees no process of the runner's, so it can neither signal nor
//! trace it, and nothing of a test outlives its end: when the init ends,
//! the kernel ends every process in the namespace. Where the namespaces
//! cannot be made, the test is refused `no_isolation` and not run. The
//! runner's own binary makes itself not dumpable at its start
//! ([`not_dumpable`]), so no process of its uid reads or traces it.
//!
//! **The agent's one Python.** The config names the Python and the major
//! and minor version it must be (the operator's ruling of 2026-11-29: an
//! agent has exactly one Python, from the distribution's default
//! repositories). The runner refuses to start, and refuses a test, where
//! the Python is another version, so a result on the console stands for the
//! agent.

use std::ffi::CString;
use std::io::Write;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe;
use tokio::net::{UnixListener, UnixStream};
use tokio::process::Command;
use tokio::sync::{Semaphore, watch};

use super::asks::{Answer, Refusal, TestAsk, TestState};
use super::service::{admit, read_ask, write_answer};
use super::{drafts, fixtures, run};

/// A test's wall clock.
pub const TEST_BOUND: Duration = Duration::from_secs(120);
/// The most of a test's output kept: its tail.
pub const OUTPUT_KEPT: usize = 256 << 10;
/// **The longest `tested` answer line**, after JSON's escaping: the kept
/// output at most six times its bytes (a control byte escapes to six, as
/// `\u0001`; an invalid byte answers as U+FFFD, three), and 1 KiB for the
/// rest. A client reads the answer within this, not within
/// [`OUTPUT_KEPT`].
pub const ANSWER_BOUND: usize = 6 * OUTPUT_KEPT + 1024;
/// The largest draft file copied.
pub const DRAFT_BOUND: u64 = 1 << 20;
/// How long a test's group is given to end after `SIGTERM`, before
/// `SIGKILL`.
pub const STOP_GRACE: Duration = Duration::from_secs(5);
/// The Python's version, read within this.
pub const VERSION_BOUND: Duration = Duration::from_secs(10);
/// How long the output is read past the test's end: past it the read is
/// dropped, its end of the pipe closed, and the tail read so far answered.
pub const OUTPUT_DRAIN: Duration = Duration::from_secs(2);
/// The longest ask line: a draft's name.
pub const REQUEST_BOUND: usize = 4 << 10;
/// Connections served at once.
pub const CONNECTIONS: usize = 8;
/// The longest draft name.
pub const NAME_BOUND: usize = 64;
/// A test's scratch folder's prefix, in the scratch folder.
const RUN_PREFIX: &str = "wt-";
/// The folder a test sees empty: where the machine's services keep their
/// sockets.
pub const HIDDEN: &str = "/run";

/// **The fixed launcher**: the run's folder first on the module path, which
/// `-I` leaves off, and the draft's test run as `__main__`, named by the one
/// argument after it. Nothing of an ask enters it.
pub const LAUNCHER: &str = "import os, runpy, sys\n\
sys.argv = sys.argv[1:]\n\
sys.path.insert(0, os.getcwd())\n\
runpy.run_path(sys.argv[0], run_name='__main__')\n";

/// The names a draft may not take: the fixtures' modules, which stand beside
/// it in the run's folder.
pub(crate) const FIXTURE_MODULES: [&str; 2] = ["weaver_board", "fake_harness"];

/// **`weaver-wire-test`'s config** (Spec 8.4). Every location is the
/// install's and has no default here, since a default would be a box path
/// in the repository. Read as `weaver-claude`'s is.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TesterConfig {
    /// The socket the service listens on, absolute.
    pub socket: PathBuf,
    /// The one uid admitted: the server's service user.
    pub server_uid: u32,
    /// The drafts folder, absolute, read and never written.
    pub drafts: PathBuf,
    /// The scratch folder, absolute: each test's folder is made in it.
    pub scratch: PathBuf,
    /// The Python, absolute: the agent's one Python.
    pub python: PathBuf,
    /// The major and minor version that Python must be, as `3.15`.
    pub python_version: String,
}

impl TesterConfig {
    /// **The config at `path`**, as `weaver-claude`'s is read.
    pub fn load(path: &Path) -> anyhow::Result<TesterConfig> {
        // SAFETY: `geteuid` reads this process's effective uid and cannot fail.
        let own = unsafe { libc::geteuid() };
        let config: TesterConfig = toml::from_str(&super::config::read_owned(path, own)?)?;
        config.checked()?;
        Ok(config)
    }

    /// Every location absolute, the version a major and a minor, neither
    /// folder hidden from each test holding the scratch folder each test
    /// runs in or the Python, and no folder hidden within another, `/run`
    /// among them, since each is mounted on in turn and one an earlier
    /// mount hid cannot be, which would refuse every test `no_isolation`.
    pub fn checked(&self) -> anyhow::Result<()> {
        anyhow::ensure!(
            version_shaped(&self.python_version),
            "`python_version` is not a major and a minor version, as 3.15"
        );
        for (name, path) in [
            ("socket", &self.socket),
            ("drafts", &self.drafts),
            ("scratch", &self.scratch),
            ("python", &self.python),
        ] {
            anyhow::ensure!(path.is_absolute(), "`{name}` is not an absolute path");
        }
        for folder in self.hidden_from_tests() {
            for (name, path) in [("scratch", &self.scratch), ("python", &self.python)] {
                anyhow::ensure!(
                    !path.starts_with(&folder),
                    "`{name}` is within {}, which each test sees empty",
                    folder.display()
                );
            }
        }
        let [socket_folder, drafts] = self.hidden_from_tests();
        let hidden = [PathBuf::from(HIDDEN), socket_folder, drafts];
        for (i, folder) in hidden.iter().enumerate() {
            for (j, other) in hidden.iter().enumerate() {
                anyhow::ensure!(
                    i == j || !folder.starts_with(other),
                    "{} is within {}, and each test sees both empty",
                    folder.display(),
                    other.display()
                );
            }
        }
        Ok(())
    }

    /// **The two folders of the config each test sees empty** (Spec 8.4):
    /// the socket's, which the service writes, so a test running under the
    /// service's account cannot unlink the socket and leave the server
    /// nothing to dial until the service restarts; and the drafts folder,
    /// which the service reads through the drafts group, so a test reads no
    /// draft but the copy laid in its own folder.
    pub fn hidden_from_tests(&self) -> [PathBuf; 2] {
        let socket_folder = self
            .socket
            .parent()
            .map_or_else(|| PathBuf::from("/"), Path::to_path_buf);
        [socket_folder, self.drafts.clone()]
    }
}

/// The bounds and the folders a test sees empty, a seam the tests set.
#[derive(Debug, Clone)]
pub struct Limits {
    pub test: Duration,
    pub grace: Duration,
    /// Each folder an empty tmpfs in the test's mount namespace: [`HIDDEN`],
    /// and always the config's two beside these ([`TesterConfig::hidden_from_tests`]).
    pub hidden: Vec<PathBuf>,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            test: TEST_BOUND,
            grace: STOP_GRACE,
            hidden: vec![PathBuf::from(HIDDEN)],
        }
    }
}

/// **The runner**: its config, its limits, and the one test at a time.
pub struct Tester {
    cfg: TesterConfig,
    limits: Limits,
    one: tokio::sync::Mutex<()>,
}

impl Tester {
    /// **The runner, once its start is sound**: both fixtures their pins, the
    /// Python the version the config names, and any test's folder a stop
    /// left removed.
    pub async fn new(cfg: TesterConfig, limits: Limits) -> anyhow::Result<Tester> {
        cfg.checked()?;
        fixtures::verify().map_err(anyhow::Error::msg)?;
        let found = python_version(&cfg.python).await?;
        anyhow::ensure!(
            found == cfg.python_version,
            "the Python is {found}, not {}, the version the config names: a result here would not stand for the agent",
            cfg.python_version
        );
        sweep(&cfg.scratch);
        let mut limits = limits;
        limits.hidden.extend(cfg.hidden_from_tests());
        Ok(Tester {
            cfg,
            limits,
            one: tokio::sync::Mutex::new(()),
        })
    }

    /// **`test`**: the draft's test run, or the refusal that says why not:
    /// the draft at the drafts folder's root, or in the agent's folder
    /// where `agent` names one, refused `not_found` where that folder is
    /// missing, `malformed` for a name not of an agent's shape and `a_link`
    /// where a link stands in its place.
    pub async fn test(&self, draft: &str, agent: Option<&str>) -> Result<Answer, Refusal> {
        named(draft)?;
        let root = match agent {
            None => self.cfg.drafts.clone(),
            Some(agent) => drafts::agent_folder(&self.cfg.drafts, agent, false)?
                .ok_or_else(|| Refusal::new("not_found", drafts::NOT_IN_AGENT_FOLDER))?,
        };
        let scoped = agent.is_some().then_some("");
        let Ok(_one) = self.one.try_lock() else {
            return Err(Refusal::new(
                "busy",
                "a test is running, and one runs at a time",
            ));
        };
        let found = python_version(&self.cfg.python)
            .await
            .map_err(|e| Refusal::new("wrong_python", format!("{e:#}")))?;
        if found != self.cfg.python_version {
            return Err(Refusal::new(
                "wrong_python",
                format!(
                    "the Python is {found}, not {}, the version the config names",
                    self.cfg.python_version
                ),
            ));
        }
        let wire = format!("{draft}.py");
        let test = format!("test_{draft}.py");
        let (w, t) = (wire.clone(), test.clone());
        let (wire_bytes, test_bytes) = tokio::task::spawn_blocking(move || {
            Ok::<_, Refusal>((
                drafts::read(&root, &w, DRAFT_BOUND)?,
                drafts::read(&root, &t, DRAFT_BOUND)?,
            ))
        })
        .await
        .map_err(|e| Refusal::new("failed", e.to_string()))?
        .map_err(|r| drafts::in_agent_folder(r, scoped))?;
        let folder = made(&self.cfg.scratch)
            .map_err(|e| Refusal::new("failed", format!("the test's folder: {e}")))?;
        let laid = lay(
            folder.path(),
            &[
                (wire.as_str(), wire_bytes.as_slice()),
                (test.as_str(), test_bytes.as_slice()),
                (fixtures::BOARD_NAME, fixtures::BOARD),
                (fixtures::HARNESS_NAME, fixtures::HARNESS),
            ],
        );
        // **What the pass is recorded against** (Spec 6.3): the Python the
        // test runs under and the digests of the two files laid.
        let ran = Ran {
            python: found,
            wire_sha256: fixtures::sha256(&wire_bytes),
            test_sha256: fixtures::sha256(&test_bytes),
        };
        let answer = match laid {
            Ok(()) => self.run(draft, folder.path(), &test, ran).await,
            Err(e) => Err(Refusal::new(
                "failed",
                format!("the test's folder could not be laid: {e}"),
            )),
        };
        folder.remove().await;
        answer
    }

    /// The test run in `folder`, held apart, its group ended on every end.
    async fn run(
        &self,
        draft: &str,
        folder: &Path,
        test: &str,
        ran: Ran,
    ) -> Result<Answer, Refusal> {
        let (reader, writer) = std::io::pipe()
            .map_err(|e| Refusal::new("failed", format!("the output's pipe: {e}")))?;
        let error = writer
            .try_clone()
            .map_err(|e| Refusal::new("failed", format!("the output's pipe: {e}")))?;
        // Read through the runtime, so a read past the test's end is
        // dropped at its bound and its end of the pipe closed with it.
        let mut receiver = pipe::Receiver::from_owned_fd(OwnedFd::from(reader))
            .map_err(|e| Refusal::new("failed", format!("the output's pipe: {e}")))?;
        let mut child = {
            let mut command = Command::new(&self.cfg.python);
            command
                .args(["-I", "-B", "-c", LAUNCHER, test])
                .current_dir(folder)
                .env_clear()
                .env("HOME", folder)
                .env("LC_ALL", "C.UTF-8")
                .stdin(Stdio::null())
                .stdout(Stdio::from(writer))
                .stderr(Stdio::from(error))
                .process_group(0)
                .kill_on_drop(true);
            let marker = isolate(&mut command, &self.limits.hidden).map_err(|e| {
                Refusal::new(
                    "no_isolation",
                    format!("the test's isolation could not be prepared, so it is not run: {e}"),
                )
            })?;
            // The command, and with it this process's ends of the pipes, is
            // dropped at the block's end, so the reader meets its end of
            // file once the test's last writer closes.
            match command.spawn() {
                Ok(child) => child,
                Err(e) => return Err(spawn_refused(&marker, &e)),
            }
        };
        let group = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok());
        let started = Instant::now();
        let mut tail = Tail::default();
        // Boxed, so dropping it after the drain ends its borrows.
        let mut reading = Box::pin(read_into(&mut receiver, &mut tail));
        let mut read = false;
        let deadline = tokio::time::sleep(self.limits.test);
        tokio::pin!(deadline);
        let (state, exit) = loop {
            tokio::select! {
                status = child.wait() => break match status {
                    Ok(status) if status.code() == Some(0) => (TestState::Passed, Some(0)),
                    Ok(status) => (TestState::Failed, status.code()),
                    Err(_) => (TestState::Failed, None),
                },
                () = &mut deadline => break (TestState::Cut, None),
                () = &mut reading, if !read => read = true,
            }
        };
        let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        run::end_group(&mut child, group, self.limits.grace).await;
        if !read
            && tokio::time::timeout(OUTPUT_DRAIN, &mut reading)
                .await
                .is_err()
        {
            tracing::warn!(
                draft,
                "a test's output was still held open past its end, so the tail read so far is answered"
            );
        }
        drop(reading);
        drop(receiver);
        let (kept, bytes) = tail.into_parts();
        tracing::info!(draft, state = ?state, exit = ?exit, millis, "a draft's test ran");
        Ok(Answer::Tested {
            draft: draft.to_owned(),
            state,
            exit,
            millis,
            output: String::from_utf8_lossy(&kept).into_owned(),
            output_bytes: bytes,
            python: Some(ran.python),
            wire_sha256: Some(ran.wire_sha256),
            test_sha256: Some(ran.test_sha256),
        })
    }
}

/// **What a test ran on**: the Python's version the runner checked, and
/// the digests of the wire and the test it laid.
struct Ran {
    python: String,
    wire_sha256: String,
    test_sha256: String,
}

/// **The runner's process made not dumpable**, at its binary's start: no
/// process of its uid, a test's among them, may then read its memory or its
/// environment through `/proc` or trace it, which would need a capability
/// no test holds. Called by the binary and not by [`Tester::new`], since it
/// is the whole process's.
pub fn not_dumpable() -> std::io::Result<()> {
    // SAFETY: `prctl(PR_SET_DUMPABLE, 0)` sets a flag of this process and
    // reads no memory.
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0 as libc::c_ulong) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The options of the tmpfs a hidden folder becomes.
const HIDDEN_OPTIONS: &std::ffi::CStr = c"mode=0755,size=64k";

/// **The child held apart**, between its fork and its exec, by namespaces
/// that need no privilege. The child (the group's leader, the runner's own
/// child) enters a user namespace of its own and in it a network, a mount
/// and a PID namespace; makes its mounts private and each of `hidden` an
/// empty tmpfs; and forks. The fork is the PID namespace's init: it asks to
/// be killed when the leader ends, and execs the Python. The leader closes
/// every descriptor, waits for the init and ends as it ended, so the
/// runner's wait and its signals to the group reach the test through it;
/// when the init ends, the kernel ends every process of the namespace.
///
/// Answers the read end of a marker pipe the child writes one byte to where
/// a namespace, a mount or the fork fails, so a spawn's error says whether
/// the isolation failed ([`spawn_refused`]). Every path is made a C string
/// here, since nothing is allocated between the fork and the exec.
fn isolate(command: &mut Command, hidden: &[PathBuf]) -> std::io::Result<OwnedFd> {
    let hidden: Vec<CString> = hidden
        .iter()
        .map(|p| CString::new(p.as_os_str().as_bytes()))
        .collect::<Result<_, _>>()
        .map_err(std::io::Error::other)?;
    let mut fds = [0; 2];
    // SAFETY: `pipe2` writes two descriptors into the array of two it is
    // given.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: `pipe2` returned these two descriptors, each owned once here.
    let (marker, mark) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    // SAFETY: the closure runs in the child between fork and exec and calls
    // only async-signal-safe functions (`unshare`, `mount`, `fork`, `prctl`,
    // `write`, and in the leader `close_range`, `signal`, `waitpid`, `kill`
    // and `_exit`), over memory made before the fork, allocating nothing.
    unsafe {
        command.pre_exec(move || {
            let failed = |mark: &OwnedFd| {
                let e = std::io::Error::last_os_error();
                libc::write(mark.as_raw_fd(), c"i".as_ptr().cast(), 1);
                Err(e)
            };
            let spaces =
                libc::CLONE_NEWUSER | libc::CLONE_NEWNET | libc::CLONE_NEWNS | libc::CLONE_NEWPID;
            if libc::unshare(spaces) != 0 {
                return failed(&mark);
            }
            let private = libc::MS_REC | libc::MS_PRIVATE;
            if libc::mount(
                c"none".as_ptr(),
                c"/".as_ptr(),
                std::ptr::null(),
                private,
                std::ptr::null(),
            ) != 0
            {
                return failed(&mark);
            }
            for folder in &hidden {
                if libc::mount(
                    c"tmpfs".as_ptr(),
                    folder.as_ptr(),
                    c"tmpfs".as_ptr(),
                    libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC,
                    HIDDEN_OPTIONS.as_ptr().cast(),
                ) != 0
                {
                    return failed(&mark);
                }
            }
            match libc::fork() {
                -1 => failed(&mark),
                0 => {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) != 0 {
                        return failed(&mark);
                    }
                    Ok(())
                }
                init => leader_waits(init),
            }
        });
    }
    Ok(marker)
}

/// **The leader's part**: every descriptor closed (the output's pipe and
/// the spawn's own among them, so neither waits on the leader), every
/// signal's handler the default (a signal to the group ends the leader, and
/// with it the init), the init waited for, and its end taken as the
/// leader's own: its exit status, or the signal that killed it.
///
/// # Safety
///
/// Called only in the child between fork and exec, where it never returns.
unsafe fn leader_waits(init: libc::pid_t) -> ! {
    // SAFETY: each call is async-signal-safe and touches only this
    // process's own state and the `status` it is given.
    unsafe {
        libc::syscall(libc::SYS_close_range, 0u32, u32::MAX, 0u32);
        for signal in 1..32 {
            if signal != libc::SIGKILL && signal != libc::SIGSTOP {
                libc::signal(signal, libc::SIG_DFL);
            }
        }
        let mut status = 0;
        loop {
            if libc::waitpid(init, &mut status, 0) == init {
                break;
            }
            if *libc::__errno_location() != libc::EINTR {
                libc::_exit(127);
            }
        }
        if libc::WIFEXITED(status) {
            libc::_exit(libc::WEXITSTATUS(status));
        }
        if libc::WIFSIGNALED(status) {
            libc::kill(libc::getpid(), libc::WTERMSIG(status));
        }
        libc::_exit(127)
    }
}

/// **A spawn's error as its refusal**: `no_isolation` where the child marked
/// that a namespace, a mount or the fork failed, else `failed`, as where the
/// Python could not be run.
fn spawn_refused(marker: &OwnedFd, e: &std::io::Error) -> Refusal {
    let mut byte = [0u8; 1];
    // SAFETY: reads at most one byte into a buffer of one, from a
    // descriptor borrowed for the call and opened non-blocking.
    let marked = unsafe { libc::read(marker.as_raw_fd(), byte.as_mut_ptr().cast(), 1) } == 1;
    if marked {
        Refusal::new(
            "no_isolation",
            format!("the test could not be held apart, so it is not run: {e}"),
        )
    } else {
        Refusal::new("failed", format!("the test could not start: {e}"))
    }
}

/// Whether `draft` is a draft's name the runner takes, as [`named`] reads
/// it: the console offers a draft's test by it.
pub fn is_draft_name(draft: &str) -> bool {
    named(draft).is_ok()
}

/// **A draft's name in its own shape**: a lower-case letter, then lower-case
/// letters, digits and `_`, at most [`NAME_BOUND`], neither a test's name
/// nor a fixture's module. The message never repeats it.
fn named(draft: &str) -> Result<(), Refusal> {
    let mut chars = draft.chars();
    let shaped = draft.len() <= NAME_BOUND
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !shaped {
        return Err(Refusal::new(
            "bad_name",
            format!(
                "a draft's name is a lower-case letter, then lower-case letters, digits and `_`, at most {NAME_BOUND}"
            ),
        ));
    }
    if draft.starts_with("test_") || FIXTURE_MODULES.contains(&draft) {
        return Err(Refusal::new(
            "bad_name",
            "a draft's name may be neither a test's nor a fixture's",
        ));
    }
    Ok(())
}

/// **The Python's major and minor version**, asked of it in isolated mode
/// with its environment cleared.
async fn python_version(python: &Path) -> anyhow::Result<String> {
    let child = Command::new(python)
        .args([
            "-I",
            "-c",
            "import sys; print('%d.%d' % sys.version_info[:2])",
        ])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| anyhow::anyhow!("the Python could not be run: {e}"))?;
    let out = tokio::time::timeout(VERSION_BOUND, child.wait_with_output())
        .await
        .map_err(|_| {
            anyhow::anyhow!("the Python did not say its version within {VERSION_BOUND:?}")
        })?
        .map_err(|e| anyhow::anyhow!("the Python's version could not be read: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    anyhow::ensure!(
        out.status.success() && version_shaped(&said),
        "the Python did not say a version"
    );
    Ok(said)
}

/// A major and a minor version, as `3.15`.
fn version_shaped(version: &str) -> bool {
    version.len() <= 16
        && version.split_once('.').is_some_and(|(a, b)| {
            !a.is_empty()
                && !b.is_empty()
                && a.bytes().all(|c| c.is_ascii_digit())
                && b.bytes().all(|c| c.is_ascii_digit())
        })
}

/// **A test's folder, removed on every end**: by [`Folder::remove`] after
/// the test, and by its drop where the test's future was dropped or
/// unwound before that.
struct Folder {
    path: PathBuf,
    removed: bool,
}

impl Folder {
    fn path(&self) -> &Path {
        &self.path
    }

    /// Removed, and awaited, so the answer follows the removal.
    async fn remove(mut self) {
        self.removed = true;
        let path = self.path.clone();
        let _ = tokio::task::spawn_blocking(move || removed(&path)).await;
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if self.removed {
            return;
        }
        self.removed = true;
        let path = self.path.clone();
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn_blocking(move || removed(&path));
            }
            Err(_) => removed(&path),
        }
    }
}

/// **A fresh folder for one test** in the scratch folder, 0700.
fn made(scratch: &Path) -> std::io::Result<Folder> {
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| std::io::Error::other(e.to_string()))?;
    let path = scratch.join(format!("{RUN_PREFIX}{}", drafts::hex(&nonce)));
    std::fs::DirBuilder::new().mode(0o700).create(&path)?;
    Ok(Folder {
        path,
        removed: false,
    })
}

/// Each file written new into `folder`, 0600.
fn lay(folder: &Path, files: &[(&str, &[u8])]) -> std::io::Result<()> {
    for (name, bytes) in files {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(folder.join(name))?;
        file.write_all(bytes)?;
    }
    Ok(())
}

/// **A test's folder removed**, every folder in it first made writable by
/// its owner where a test took that away; a link is removed, never
/// followed.
fn removed(folder: &Path) {
    if std::fs::remove_dir_all(folder).is_ok() {
        return;
    }
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&dir) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        if let Ok(entries) = std::fs::read_dir(&dir) {
            stack.extend(entries.flatten().map(|e| e.path()));
        }
    }
    if let Err(e) = std::fs::remove_dir_all(folder) {
        tracing::error!("a test's folder could not be removed, and the next start sweeps it: {e}");
    }
}

/// **Every test's folder a stop left**, removed at the start: a folder named
/// with the prefix, never a link of that name, which is left as it is.
fn sweep(scratch: &Path) {
    let Ok(entries) = std::fs::read_dir(scratch) else {
        return;
    };
    for entry in entries.flatten() {
        let is_run = entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with(RUN_PREFIX));
        if is_run && entry.file_type().is_ok_and(|t| t.is_dir()) {
            removed(&entry.path());
        }
    }
}

/// **The output's tail**: at most [`OUTPUT_KEPT`] of the last bytes kept,
/// and the count of all.
#[derive(Default)]
struct Tail {
    kept: Vec<u8>,
    total: u64,
}

impl Tail {
    fn push(&mut self, bytes: &[u8]) {
        self.total += bytes.len() as u64;
        self.kept.extend_from_slice(bytes);
        if self.kept.len() > 2 * OUTPUT_KEPT {
            self.kept.drain(..self.kept.len() - OUTPUT_KEPT);
        }
    }

    fn into_parts(mut self) -> (Vec<u8>, u64) {
        if self.kept.len() > OUTPUT_KEPT {
            self.kept.drain(..self.kept.len() - OUTPUT_KEPT);
        }
        (self.kept, self.total)
    }
}

/// Every byte of the output read into `tail`, to its end of file.
async fn read_into(receiver: &mut pipe::Receiver, tail: &mut Tail) {
    let mut buf = vec![0u8; 64 << 10];
    while let Ok(n) = receiver.read(&mut buf).await {
        if n == 0 {
            break;
        }
        tail.push(&buf[..n]);
    }
}

/// **Connections served until `stop`.**
pub async fn serve(listener: UnixListener, tester: Arc<Tester>, mut stop: watch::Receiver<bool>) {
    let slots = Arc::new(Semaphore::new(CONNECTIONS));
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    let (tester, slots) = (Arc::clone(&tester), Arc::clone(&slots));
                    tokio::spawn(async move { connection(stream, tester, slots).await });
                }
                Err(e) => {
                    tracing::warn!("an accept failed: {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            _ = stop.changed() => break,
        }
    }
}

/// One connection: admitted, one ask read, one answer written.
async fn connection(mut stream: UnixStream, tester: Arc<Tester>, slots: Arc<Semaphore>) {
    let Some(_slot) = admit(&mut stream, tester.cfg.server_uid, &slots).await else {
        return;
    };
    let answer = match read_ask::<TestAsk>(&mut stream, REQUEST_BOUND).await {
        Ok(TestAsk::Test { draft, agent }) => {
            tracing::info!(ask = "test", "an ask");
            tester
                .test(&draft, agent.as_deref())
                .await
                .unwrap_or_else(Answer::from)
        }
        Err(refusal) => refusal.into(),
    };
    write_answer(&mut stream, &answer).await;
}
