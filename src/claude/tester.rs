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
//! **No network.** The unit's namespace holds none (section 8.4), and the
//! runner takes its child's network away itself as well: the child enters
//! a user and a network namespace of its own before it runs Python, so its
//! only interface is a loopback that is down and every dial fails. Where
//! the namespace cannot be made, the test is not run.
//!
//! **The appliance's Python.** The runner refuses to start, and refuses a
//! test, where the configured Python's major and minor version is not
//! [`PROFILE_PYTHON`], so a result on the console stands for the appliance.

use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::net::{UnixListener, UnixStream};
use tokio::process::Command;
use tokio::sync::{Semaphore, watch};

use super::asks::{Answer, Refusal, TestAsk, TestState};
use super::service::{admit, read_ask, write_answer};
use super::{drafts, fixtures, run};

/// **The appliance's Python, major and minor**: the `python` package of the
/// Arch Linux Archive's snapshot of 2026-11-15, which the appliance profile
/// pins its packages to (3.14.10, measured from the snapshot's `core`
/// database on 2026-11-30). The profile names the snapshot, not the
/// version; this constant moves with the snapshot.
pub const PROFILE_PYTHON: &str = "3.14";
/// A test's wall clock.
pub const TEST_BOUND: Duration = Duration::from_secs(120);
/// The most of a test's output kept: its tail.
pub const OUTPUT_KEPT: usize = 256 << 10;
/// The largest draft file copied.
pub const DRAFT_BOUND: u64 = 1 << 20;
/// How long a test's group is given to end after `SIGTERM`, before
/// `SIGKILL`.
pub const STOP_GRACE: Duration = Duration::from_secs(5);
/// The Python's version, read within this.
pub const VERSION_BOUND: Duration = Duration::from_secs(10);
/// How long the output is read past the test's end, for a writer that left
/// the group: past it, the tail read so far is answered.
pub const OUTPUT_DRAIN: Duration = Duration::from_secs(2);
/// The longest ask line: a draft's name.
pub const REQUEST_BOUND: usize = 4 << 10;
/// Connections served at once.
pub const CONNECTIONS: usize = 8;
/// The longest draft name.
pub const NAME_BOUND: usize = 64;
/// A test's scratch folder's prefix, in the scratch folder.
const RUN_PREFIX: &str = "wt-";

/// **The fixed launcher**: the run's folder first on the module path, which
/// `-I` leaves off, and the draft's test run as `__main__`, named by the one
/// argument after it. Nothing of an ask enters it.
pub const LAUNCHER: &str = "import os, runpy, sys\n\
sys.argv = sys.argv[1:]\n\
sys.path.insert(0, os.getcwd())\n\
runpy.run_path(sys.argv[0], run_name='__main__')\n";

/// The names a draft may not take: the fixtures' modules, which stand beside
/// it in the run's folder.
const FIXTURE_MODULES: [&str; 2] = ["weaver_board", "fake_harness"];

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
    /// The Python, absolute.
    pub python: PathBuf,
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

    /// Every location absolute.
    pub fn checked(&self) -> anyhow::Result<()> {
        for (name, path) in [
            ("socket", &self.socket),
            ("drafts", &self.drafts),
            ("scratch", &self.scratch),
            ("python", &self.python),
        ] {
            anyhow::ensure!(path.is_absolute(), "`{name}` is not an absolute path");
        }
        Ok(())
    }
}

/// The bounds and the Python expected, a seam the tests set.
#[derive(Debug, Clone)]
pub struct Limits {
    pub test: Duration,
    pub grace: Duration,
    /// The major and minor version the Python must be.
    pub python: String,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            test: TEST_BOUND,
            grace: STOP_GRACE,
            python: PROFILE_PYTHON.to_owned(),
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
    /// Python the one expected, and any test's folder a stop left removed.
    pub async fn new(cfg: TesterConfig, limits: Limits) -> anyhow::Result<Tester> {
        cfg.checked()?;
        fixtures::verify().map_err(anyhow::Error::msg)?;
        let found = python_version(&cfg.python).await?;
        anyhow::ensure!(
            found == limits.python,
            "the Python is {found}, not {}, the appliance's: a result here would not stand for the appliance",
            limits.python
        );
        sweep(&cfg.scratch);
        Ok(Tester {
            cfg,
            limits,
            one: tokio::sync::Mutex::new(()),
        })
    }

    /// **`test`**: the draft's test run, or the refusal that says why not.
    pub async fn test(&self, draft: &str) -> Result<Answer, Refusal> {
        named(draft)?;
        let Ok(_one) = self.one.try_lock() else {
            return Err(Refusal::new(
                "busy",
                "a test is running, and one runs at a time",
            ));
        };
        let found = python_version(&self.cfg.python)
            .await
            .map_err(|e| Refusal::new("wrong_python", format!("{e:#}")))?;
        if found != self.limits.python {
            return Err(Refusal::new(
                "wrong_python",
                format!(
                    "the Python is {found}, not {}, the appliance's",
                    self.limits.python
                ),
            ));
        }
        let wire = format!("{draft}.py");
        let test = format!("test_{draft}.py");
        let (root, w, t) = (self.cfg.drafts.clone(), wire.clone(), test.clone());
        let (wire_bytes, test_bytes) = tokio::task::spawn_blocking(move || {
            Ok::<_, Refusal>((
                drafts::read(&root, &w, DRAFT_BOUND)?,
                drafts::read(&root, &t, DRAFT_BOUND)?,
            ))
        })
        .await
        .map_err(|e| Refusal::new("failed", e.to_string()))??;
        let folder = made(&self.cfg.scratch)
            .map_err(|e| Refusal::new("failed", format!("the test's folder: {e}")))?;
        let laid = lay(
            &folder,
            &[
                (wire.as_str(), wire_bytes.as_slice()),
                (test.as_str(), test_bytes.as_slice()),
                (fixtures::BOARD_NAME, fixtures::BOARD),
                (fixtures::HARNESS_NAME, fixtures::HARNESS),
            ],
        );
        let answer = match laid {
            Ok(()) => self.run(draft, &folder, &test).await,
            Err(e) => Err(Refusal::new(
                "failed",
                format!("the test's folder could not be laid: {e}"),
            )),
        };
        let gone = folder.clone();
        let _ = tokio::task::spawn_blocking(move || removed(&gone)).await;
        answer
    }

    /// The test run in `folder`, its group ended on every end.
    async fn run(&self, draft: &str, folder: &Path, test: &str) -> Result<Answer, Refusal> {
        let (reader, writer) = std::io::pipe()
            .map_err(|e| Refusal::new("failed", format!("the output's pipe: {e}")))?;
        let error = writer
            .try_clone()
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
            no_network(&mut command);
            // The command, and with it this process's ends of the pipe, is
            // dropped at the block's end, so the reader meets its end of
            // file once the test's last writer closes.
            command.spawn().map_err(|e| {
                Refusal::new(
                    "no_isolation",
                    format!(
                        "the test could not start in a namespace with no network, so it is not run: {e}"
                    ),
                )
            })?
        };
        let group = child.id().and_then(|pid| libc::pid_t::try_from(pid).ok());
        let started = Instant::now();
        let output = tokio::task::spawn_blocking(move || tail(reader));
        let (state, exit) = tokio::select! {
            status = child.wait() => match status {
                Ok(status) if status.code() == Some(0) => (TestState::Passed, Some(0)),
                Ok(status) => (TestState::Failed, status.code()),
                Err(_) => (TestState::Failed, None),
            },
            () = tokio::time::sleep(self.limits.test) => (TestState::Cut, None),
        };
        let millis = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        run::end_group(&mut child, group, self.limits.grace).await;
        let (kept, bytes) = match tokio::time::timeout(OUTPUT_DRAIN, output).await {
            Ok(Ok(read)) => read,
            _ => {
                tracing::warn!(
                    draft,
                    "a test's output was still held open past its end, so none is answered"
                );
                (Vec::new(), 0)
            }
        };
        tracing::info!(draft, state = ?state, exit = ?exit, millis, "a draft's test ran");
        Ok(Answer::Tested {
            draft: draft.to_owned(),
            state,
            exit,
            millis,
            output: String::from_utf8_lossy(&kept).into_owned(),
            output_bytes: bytes,
        })
    }
}

/// **The child's network taken away**: before it runs Python it enters a
/// user namespace of its own, which needs no privilege, and a network
/// namespace in it, whose one interface is a loopback that is down. Its
/// uid and gid are unchanged on every file it touches.
fn no_network(command: &mut Command) {
    // SAFETY: the closure runs in the child between fork and exec and calls
    // `unshare` alone, which is async-signal-safe and touches no memory of
    // the parent's.
    unsafe {
        command.pre_exec(|| {
            if libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNET) == 0 {
                Ok(())
            } else {
                Err(std::io::Error::last_os_error())
            }
        });
    }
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
    let shaped = said.len() <= 16
        && said.split_once('.').is_some_and(|(a, b)| {
            !a.is_empty()
                && !b.is_empty()
                && a.bytes().all(|c| c.is_ascii_digit())
                && b.bytes().all(|c| c.is_ascii_digit())
        });
    anyhow::ensure!(
        out.status.success() && shaped,
        "the Python did not say a version"
    );
    Ok(said)
}

/// **A fresh folder for one test** in the scratch folder, 0700.
fn made(scratch: &Path) -> std::io::Result<PathBuf> {
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| std::io::Error::other(e.to_string()))?;
    let folder = scratch.join(format!("{RUN_PREFIX}{}", drafts::hex(&nonce)));
    std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
    Ok(folder)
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

/// **Every test's folder a stop left**, removed at the start.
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

/// **The output's tail**: every byte read to its end of file, at most
/// [`OUTPUT_KEPT`] of the last kept, and the count of all.
fn tail(mut reader: std::io::PipeReader) -> (Vec<u8>, u64) {
    let mut kept: Vec<u8> = Vec::new();
    let mut total = 0u64;
    let mut buf = vec![0u8; 64 << 10];
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                total += n as u64;
                kept.extend_from_slice(&buf[..n]);
                if kept.len() > 2 * OUTPUT_KEPT {
                    kept.drain(..kept.len() - OUTPUT_KEPT);
                }
            }
        }
    }
    if kept.len() > OUTPUT_KEPT {
        kept.drain(..kept.len() - OUTPUT_KEPT);
    }
    (kept, total)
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
        Ok(TestAsk::Test { draft }) => {
            tracing::info!(ask = "test", "an ask");
            tester.test(&draft).await.unwrap_or_else(Answer::from)
        }
        Err(refusal) => refusal.into(),
    };
    write_answer(&mut stream, &answer).await;
}
