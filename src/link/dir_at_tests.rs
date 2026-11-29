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
