//! **`weaver-wire-test` makes itself not dumpable at its start** (Spec 8.4):
//! the real binary, started on a config in a temporary folder with the
//! Python first on the test's `PATH`, answers no read of its environment
//! through `/proc` to a process of its own uid, this test's, which a test
//! it runs would be. The read is the one a debugger's attach would need
//! the same permission for.
//!
//! Perturbation: drop the binary's `not_dumpable` call, and the read
//! succeeds.
//!
//! **A runner holding `CAP_SYS_PTRACE` reads any process's environment**,
//! dumpable or not, as root does, so there the read proves nothing: the
//! test prints `skipped:` with its reason and asserts nothing.

use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The first `program` on the test's `PATH`; the test fails without one.
fn which(program: &str) -> PathBuf {
    let path = std::env::var_os("PATH").expect("the test's PATH");
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("no {program} on the test's PATH"))
}

/// That Python's major and minor version.
fn version_of(python: &Path) -> String {
    let out = Command::new(python)
        .args([
            "-I",
            "-c",
            "import sys; print('%d.%d' % sys.version_info[:2])",
        ])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// `CAP_SYS_PTRACE`'s bit in a capability set (`linux/capability.h`).
const CAP_SYS_PTRACE: u32 = 19;

/// **Whether a `/proc/<pid>/status` text's effective set holds
/// `CAP_SYS_PTRACE`**; a text naming no `CapEff` holds nothing.
fn holds_cap_sys_ptrace(status: &str) -> bool {
    status
        .lines()
        .find_map(|line| line.strip_prefix("CapEff:"))
        .and_then(|set| u64::from_str_radix(set.trim(), 16).ok())
        .is_some_and(|set| set & (1 << CAP_SYS_PTRACE) != 0)
}

/// **The capability's parse**: root's full set and the one bit alone hold
/// it; an empty set, its neighbouring bit and no `CapEff` line do not.
///
/// Perturbation: read bit 18, and the one bit alone is not held.
#[test]
fn the_capability_is_read_from_the_effective_set() {
    assert!(holds_cap_sys_ptrace(
        "Name:\tx\nCapEff:\t000001ffffffffff\n"
    ));
    assert!(holds_cap_sys_ptrace("CapEff:\t0000000000080000\n"));
    assert!(!holds_cap_sys_ptrace("CapEff:\t0000000000040000\n"));
    assert!(!holds_cap_sys_ptrace("CapEff:\t0000000000000000\n"));
    assert!(!holds_cap_sys_ptrace("CapPrm:\t000001ffffffffff\n"));
}

#[test]
fn the_runner_is_not_dumpable() {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    if holds_cap_sys_ptrace(&status) {
        eprintln!(
            "skipped: this runner holds CAP_SYS_PTRACE, which reads any process's environment, so not being dumpable was not tested"
        );
        return;
    }
    let dir = tempfile::Builder::new()
        .prefix("wwt-start-")
        .tempdir()
        .unwrap();
    let root = dir.path();
    for d in ["drafts", "scratch", "sockets"] {
        std::fs::create_dir(root.join(d)).unwrap();
    }
    let python = which("python3");
    let socket = root.join("sockets/s.sock");
    let config = root.join("weaver-wire-test.toml");
    std::fs::write(
        &config,
        format!(
            "socket = {:?}\nserver_uid = {}\ndrafts = {:?}\nscratch = {:?}\npython = {:?}\npython_version = {:?}\n",
            socket.to_str().unwrap(),
            // SAFETY: `getuid` reads this process's uid and cannot fail.
            unsafe { libc::getuid() },
            root.join("drafts").to_str().unwrap(),
            root.join("scratch").to_str().unwrap(),
            python.to_str().unwrap(),
            version_of(&python),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_weaver-wire-test"))
        .arg("--config")
        .arg(&config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("weaver-wire-test runs");
    let until = Instant::now() + Duration::from_secs(20);
    while !socket.exists() {
        if let Some(status) = child.try_wait().unwrap() {
            let mut err = String::new();
            let _ = child.stderr.take().unwrap().read_to_string(&mut err);
            panic!("weaver-wire-test stopped at its start, {status}: {err}");
        }
        assert!(Instant::now() < until, "weaver-wire-test never listened");
        std::thread::sleep(Duration::from_millis(50));
    }
    let read = std::fs::read(format!("/proc/{}/environ", child.id()));
    // SAFETY: `kill` signals the child this test spawned and touches no
    // memory.
    unsafe {
        libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
    }
    let status = child.wait().unwrap();
    assert_eq!(
        read.map(|_| ()).unwrap_err().kind(),
        std::io::ErrorKind::PermissionDenied,
        "a process of the runner's uid read its environment"
    );
    assert!(status.success(), "{status}");
}
