//! **The suite's temporary directories** are `weaver_link::test_dir`'s, one
//! shape and one sweep for the server's tests and the connectors'. What reads
//! the server's sources stands here: [`rust_sources`] and the guards that every
//! test makes its directories and names its sockets through that module.
//!
//! **A test makes a program it runs only through [`script`].** A file this
//! process holds open for writing is inherited by every child another
//! test's thread starts, until that child execs, and the kernel refuses to
//! run a file anyone holds open so ("Text file busy"). So a short child
//! writes the program, and this process never opens it.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) use weaver_link::test_dir::{SOCKET, socket_dir, tempdir};

/// **A test that counts by the day begins clear of midnight**: the store's day
/// is UTC's, so a test that midnight falls into counts in two. Within the
/// day's last minute it waits for the next one.
#[cfg(feature = "passkeys")]
pub(crate) async fn clear_of_midnight() {
    use chrono::Timelike;
    let left = 86_400 - chrono::Utc::now().num_seconds_from_midnight();
    if left <= 60 {
        tokio::time::sleep(std::time::Duration::from_secs(u64::from(left) + 1)).await;
    }
}

/// **A stand-in program** at `path`: a shell script of `body` under the
/// `#!` line, mode 0755, written over what stands there. A child process
/// writes it from its standard input and is waited for, so this process
/// never holds it open for writing; the mode is set after. The guard below
/// holds that no other test source writes a `#!` line.
pub(crate) fn script(path: &Path, body: &str) {
    use std::io::Write;
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "exec /bin/cat >\"$1\"", "sh"])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("start the program's writer");
    let mut input = writer.stdin.take().expect("the writer's input");
    write!(input, "#!/bin/sh\n{body}").expect("send the program's text");
    drop(input);
    let written = writer.wait().expect("wait for the program's writer");
    assert!(written.success(), "{}: {written}", path.display());
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
        .expect("set the program's mode");
}

/// Every Rust source of the server, with its text, for the suite's
/// guards, each path relative to the repository's root.
pub(crate) fn rust_sources() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, found: &mut Vec<(PathBuf, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("read a source directory")
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.is_dir() {
                walk(&path, found);
            } else if meta.is_file() && path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("read a source");
                found.push((path, text));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    walk(&root.join("src"), &mut found);
    found
        .into_iter()
        .map(|(path, text)| (path.strip_prefix(root).unwrap_or(&path).to_owned(), text))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A test names a socket only through [`SOCKET`]** (#170), so no path
    /// passes the 107 bytes Linux holds one in.
    #[test]
    fn a_socket_is_named_only_through_this_module() {
        let named: Vec<String> = rust_sources()
            .into_iter()
            .filter(|(path, _)| !path.ends_with("src/test_dir.rs"))
            .flat_map(|(path, text)| {
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| {
                        line.contains(".sock\")")
                            && (line.contains("join(") || line.contains("with_file_name("))
                    })
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(named.is_empty(), "a socket named past the bound: {named:?}");
    }

    /// **A test makes a temporary directory only through [`tempdir`]**, so
    /// no directory a killed run leaves goes unswept.
    ///
    /// Perturbation: make one with `tempfile` directly in any test file,
    /// and this names it.
    #[test]
    fn a_temporary_directory_is_made_only_through_this_module() {
        let calls = ["tempfile::tempdir", "TempDir::new", "tempfile::Builder"];
        let found: Vec<String> = rust_sources()
            .into_iter()
            .filter(|(path, _)| !path.ends_with("src/test_dir.rs"))
            .flat_map(|(path, text)| {
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| calls.iter().any(|call| line.contains(call)))
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(
            found.is_empty(),
            "made through `test_dir::tempdir`: {found:?}"
        );
    }

    /// **A stand-in runs while other threads start programs**: four threads
    /// start a short program over and over, each by a fork, while this one
    /// writes a stand-in over itself and runs it, for one and a half
    /// seconds, and no run is refused as busy.
    ///
    /// Perturbation: write the stand-in in [`script`] with `std::fs::write`,
    /// and runs are refused "Text file busy" (measured 2026-12-29: 67 to 84
    /// of about 900 runs).
    #[test]
    fn a_stand_in_runs_while_other_threads_start_programs() {
        use std::os::unix::process::CommandExt;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};

        /// Stops the starters however the test ends, so the scope can join.
        struct Stop<'a>(&'a AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Relaxed);
            }
        }

        let dir = tempdir().unwrap();
        let stand_in = dir.path().join("stand-in");
        let stop = AtomicBool::new(false);
        let (mut runs, mut busy) = (0, 0);
        std::thread::scope(|scope| {
            let _stop = Stop(&stop);
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(Ordering::Relaxed) {
                        let mut short = Command::new("/bin/true");
                        // SAFETY: the closure does nothing. It makes the
                        // start a fork, whose child holds every open file
                        // until it execs.
                        unsafe { short.pre_exec(|| Ok(())) };
                        short.status().expect("start a short program");
                    }
                });
            }
            let began = Instant::now();
            while began.elapsed() < Duration::from_millis(1500) {
                script(&stand_in, "exit 0\n");
                match Command::new(&stand_in).status() {
                    Ok(status) => assert!(status.success(), "{status}"),
                    Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) => busy += 1,
                    Err(e) => panic!("the stand-in did not run: {e}"),
                }
                runs += 1;
            }
        });
        assert_eq!(busy, 0, "{busy} of {runs} runs were refused as busy");
        println!("{runs} runs, none refused");
    }

    /// **A test makes a program only through [`script`]**: no other source,
    /// of `src/` or `tests/`, has a `#!` line in its code, which a stand-in run
    /// by its path needs. A test that copies a built program and runs it is not
    /// seen; none does. An integration test cannot call [`script`], and none
    /// writes a program.
    ///
    /// Perturbation: give any test a stand-in of its own with `std::fs::write`
    /// and a `#!` line, and this names it.
    #[test]
    fn a_stand_in_is_made_only_through_this_module() {
        let shebang = ["#", "!/"].concat();
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut sources = rust_sources();
        for entry in std::fs::read_dir(root.join("tests")).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                sources.push((path.strip_prefix(root).unwrap().to_owned(), text));
            }
        }
        let found: Vec<String> = sources
            .into_iter()
            .filter(|(path, _)| path != Path::new("src/test_dir.rs"))
            .flat_map(|(path, text)| {
                text.lines()
                    .enumerate()
                    .filter(|(_, line)| {
                        !line.trim_start().starts_with("//") && line.contains(&shebang)
                    })
                    .map(|(at, _)| format!("{}:{}", path.display(), at + 1))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(
            found.is_empty(),
            "made through `test_dir::script`: {found:?}"
        );
    }
}
