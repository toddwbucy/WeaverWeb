//! `link::dir_at` and the partial's open on it (#258's second review, the
//! Planner's points of 2026-11-30): a FIFO raced in at a partial's name is
//! refused without waiting, and a folder gone again each time it is made
//! ends the walk with a refusal naming it.

use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

use crate::link::dir_at::{Dir, Make, vanish_made_folders};
use crate::link::setup_pull::open_partial;

fn dir(at: &Path) -> Dir {
    Dir::of(&std::fs::File::open(at).unwrap()).unwrap()
}

/// **A FIFO at a partial's name is refused without waiting**: with a FIFO
/// standing where the partial is opened and no reader on it, the open
/// returns within two seconds, an error, and blocks no thread.
///
/// Perturbation: open the partial without `O_NONBLOCK`, and the open waits
/// for a reader past the two seconds.
#[test]
fn a_fifo_at_a_partials_name_is_refused_without_waiting() {
    let place = crate::test_dir::tempdir().unwrap();
    let fifo = place.path().join("blob.incomplete");
    let c = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    // SAFETY: `mkfifo` on a NUL-terminated path in the test's own folder.
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    let at = dir(place.path());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(open_partial(&at, "blob.incomplete", 0, false).map(|_| ()));
    });
    let got = rx.recv_timeout(Duration::from_secs(2));
    // A reader lets any open still waiting go, so no thread is left.
    let _reader = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&fifo)
        .unwrap();
    let got = got.expect("the partial's open returned within two seconds");
    assert!(got.is_err(), "a FIFO was opened as the partial");
}

/// **A folder gone again each time it is made ends the walk**: with every
/// folder the walk makes removed again at once, ten times over, the walk
/// refuses naming the folder, after its three tries; with none removed, the
/// same walk makes both folders.
///
/// Perturbation: try a hundred times, and the walk outlasts the removals
/// and stands.
#[test]
fn a_folder_gone_again_each_time_ends_the_walk_with_a_refusal() {
    let place = crate::test_dir::tempdir().unwrap();
    let at = dir(place.path());
    vanish_made_folders(10);
    let refused = at.walk(Path::new("a/b"), Make::Yes);
    vanish_made_folders(0);
    let err = format!("{:#}", refused.err().expect("the walk refused"));
    assert!(
        err.contains("a was made and was gone again 3 times"),
        "{err}"
    );
    assert!(at.walk(Path::new("a/b"), Make::Yes).unwrap().is_some());
    assert!(place.path().join("a").join("b").is_dir());
}

/// The variable a child of [`a_shared_folder_stands_0755_under_a_umask_taking_the_owners_read`]
/// reads: the folder it walks in.
const UMASK_CHILD: &str = "WWT_DIR_AT_UMASK_CHILD";

/// **A shared folder stands 0755 whatever the umask** (#276's review): a
/// folder the walk makes as `Make::Shared` is made 0700 and set 0755
/// through a descriptor of its own. Under a umask that takes the owner's
/// read (0477) it is made 0300, so the descriptor must be one that needs no
/// permission on it. The umask is the process's, so the walk runs in a
/// child, this test binary again with this test alone, started under that
/// umask; the parent reads the modes the child left.
///
/// Perturbation: open the made folder `O_RDONLY` to set its mode, and the
/// child's walk is refused with `EACCES` and leaves `a` at 0300.
#[test]
fn a_shared_folder_stands_0755_under_a_umask_taking_the_owners_read() {
    use std::os::unix::fs::PermissionsExt;
    if let Some(place) = std::env::var_os(UMASK_CHILD) {
        dir(Path::new(&place))
            .walk(Path::new("a/b"), Make::Shared)
            .expect("the walk stands under the umask")
            .expect("the walk makes its folders");
        return;
    }
    let place = crate::test_dir::tempdir().unwrap();
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args([
            "--exact",
            "link::dir_at_tests::a_shared_folder_stands_0755_under_a_umask_taking_the_owners_read",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(UMASK_CHILD, place.path())
        .stdin(std::process::Stdio::null());
    // SAFETY: `umask` is async-signal-safe and touches no memory.
    unsafe {
        use std::os::unix::process::CommandExt;
        child.pre_exec(|| {
            libc::umask(0o477);
            Ok(())
        });
    }
    let out = child.output().unwrap();
    let mode = |rel: &str| {
        std::fs::symlink_metadata(place.path().join(rel))
            .map(|m| m.permissions().mode() & 0o7777)
            .ok()
    };
    assert!(
        out.status.success(),
        "the child's walk: {}\n{}\na stands {:?}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
        mode("a").map(|m| format!("{m:o}"))
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("1 passed"),
        "the child ran the test: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(mode("a"), Some(0o755));
    assert_eq!(mode("a/b"), Some(0o755));
}

/// **A private partial resumed is made 0600 before a byte is appended**
/// (#276's review): a partial a plain pull left 0644 under its umask, opened
/// by the transfer to resume at its length, stands 0600 once opened, and
/// one opened by a plain pull keeps its mode.
///
/// Perturbation: set no mode on a resumed private partial, and it stands
/// 0644 while the transfer appends.
#[test]
fn a_private_partial_resumed_is_made_0600_before_a_byte_is_appended() {
    use std::os::unix::fs::PermissionsExt;
    let place = crate::test_dir::tempdir().unwrap();
    let partial = place.path().join("blob.incomplete");
    for (private, after) in [(false, 0o644), (true, 0o600)] {
        std::fs::write(&partial, b"abc").unwrap();
        std::fs::set_permissions(&partial, std::fs::Permissions::from_mode(0o644)).unwrap();
        let file = open_partial(&dir(place.path()), "blob.incomplete", 3, private).unwrap();
        assert_eq!(
            file.metadata().unwrap().permissions().mode() & 0o777,
            after,
            "private {private}"
        );
    }
}

/// **A link's target is read without following it** (Spec 8.3, the pull's
/// duty): a link answers its target as written, a dangling one too; a
/// regular file, a folder and a missing name answer none; the longest
/// target the system makes, one byte short of `PATH_MAX`, is read whole.
///
/// Perturbation (measured 2026-12-10): read into a buffer of 256 bytes, and
/// the long link is read as none.
#[test]
fn a_links_target_is_read_without_following_it() {
    let place = crate::test_dir::tempdir().unwrap();
    std::fs::write(place.path().join("file"), b"x").unwrap();
    std::fs::create_dir(place.path().join("folder")).unwrap();
    std::os::unix::fs::symlink("../../blobs/abc", place.path().join("link")).unwrap();
    std::os::unix::fs::symlink("nowhere", place.path().join("dangling")).unwrap();
    let long = "a".repeat(libc::PATH_MAX as usize - 1);
    std::os::unix::fs::symlink(&long, place.path().join("long")).unwrap();
    let at = dir(place.path());
    assert_eq!(
        at.read_link("link").unwrap().as_deref(),
        Some(&b"../../blobs/abc"[..])
    );
    assert_eq!(
        at.read_link("dangling").unwrap().as_deref(),
        Some(&b"nowhere"[..])
    );
    for none in ["file", "folder", "missing"] {
        assert_eq!(at.read_link(none).unwrap(), None, "{none}");
    }
    assert_eq!(
        at.read_link("long").unwrap().as_deref(),
        Some(long.as_bytes())
    );
}
